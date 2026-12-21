#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "máquina de estados completa: el host usa un subconjunto y las pruebas del módulo cubren el resto"
    )
)]
//! Pure visibility state machine for the main panel.
//!
//! The panel is a floating, `keep_running` window. Its visibility is not a
//! single boolean: the X button, the auto-hide preference, capture snapshots
//! (the platform hides our windows before grabbing and restores them after)
//! and Rune's own window synchronisation all try to show or hide it. When
//! those actors are allowed to drive the window directly, a hidden panel
//! reappears "by itself" (spurious reveal after the X).
//!
//! This module owns the *intent*. [`PanelState::apply`] consumes one explicit
//! [`Event`] and answers with the only window operation the caller may perform
//! ([`Effect`]). It has no Win32, no threads, no timers and no dependencies, so
//! every rule below is testable without a window.
//!
//! Rules:
//!
//! 1. The X (`HideRequested(Reason::CloseButton)`) hides the panel and marks
//!    the hide as explicit user intent. From then on only an explicit user
//!    command (tray click, shortcut, panel open, toggle) or a legitimate state
//!    (capture finished with the opt-in preference *and* not user-hidden) may
//!    show it again.
//! 2. An [`Event::RevealAfterHide`] with a non-user reason is a spurious
//!    reveal (state sync, periodic refresh, reentrant `WM_SHOWWINDOW`). It is
//!    counted in [`PanelState::ignored_reveals`] and recorded in
//!    [`PanelState::debug_reason`], and never reopens the panel.
//! 3. Exit is not hide. [`Event::ExitRequested`] sets `exiting`, hides the
//!    intent and makes every later show/reveal a no-op.
//! 4. A capture in progress never reveals a hidden panel, and auto-hide never
//!    hides during a capture or while the settings window is open.
//! 5. Hides that are not user hides and not auto-hide (`Sync`, `Suppressed`,
//!    `Settings`, `CaptureFinished`) are ignored: platform hiding for the
//!    snapshot is a visual operation, not a change of intent, so the panel is
//!    restored afterwards exactly when it was meant to be visible.
//!
//! Integration contract (owned by the hub, see `ui.rs`):
//!
//! * Store one [`PanelState`] in `State` (it is `Copy` and `Default` = visible).
//! * Every show/hide entry point calls `apply` and performs the [`Effect`].
//! * The capture restore closures consult [`PanelState::is_visible`] for the
//!   panel window instead of restoring it unconditionally.

// Public API for `ui.rs`; the hub wires it progressively and tests exercise
// every rule even before a caller uses an accessor.

/// Why visibility changed, or why something tried to change it.
///
/// The reason is the security boundary of the machine: only
/// [`Reason::is_explicit_user`] reasons plus [`Reason::AutoHide`] may hide the
/// panel, and only explicit reasons may reopen it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The panel's own X button.
    CloseButton,
    /// Escape pressed inside the panel.
    Escape,
    /// An explicit toggle (tray entry or toggle shortcut).
    Toggle,
    /// A system-tray command that opens the panel.
    Tray,
    /// A user shortcut: capture, open panel or similar.
    Hotkey,
    /// An explicit action on another surface: save from the toast or a pinned
    /// capture, for example.
    Action,
    /// The opt-in auto-hide after the panel loses focus.
    AutoHide,
    /// A capture just finished.
    CaptureFinished,
    /// The settings window was opened or closed.
    Settings,
    /// Periodic refresh, state synchronisation or a reentrant `WM_SHOWWINDOW`.
    Sync,
    /// The platform hid our windows to take the snapshot.
    Suppressed,
}

impl Reason {
    /// Whether this reason is a direct command from the user.
    ///
    /// Only these clear the "hidden by the user" mark and are allowed to show
    /// a panel the user closed.
    pub const fn is_explicit_user(self) -> bool {
        matches!(
            self,
            Self::CloseButton
                | Self::Escape
                | Self::Toggle
                | Self::Tray
                | Self::Hotkey
                | Self::Action
        )
    }

    /// Short stable label for diagnostics (`CAPTURADOR_DIAG`, logs).
    pub const fn label(self) -> &'static str {
        match self {
            Self::CloseButton => "close-button",
            Self::Escape => "escape",
            Self::Toggle => "toggle",
            Self::Tray => "tray",
            Self::Hotkey => "hotkey",
            Self::Action => "action",
            Self::AutoHide => "auto-hide",
            Self::CaptureFinished => "capture-finished",
            Self::Settings => "settings",
            Self::Sync => "sync",
            Self::Suppressed => "suppressed",
        }
    }
}

/// One explicit event the panel can receive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Something asks for the panel to be visible.
    ShowRequested(Reason),
    /// Something asks for the panel to be hidden.
    HideRequested(Reason),
    /// Show/hide toggle (tray entry or toggle shortcut).
    Toggled,
    /// A capture or selector started; the panel must not appear meanwhile.
    CaptureStarted,
    /// A capture or selector finished.
    CaptureFinished,
    /// The panel window lost focus.
    FocusLost,
    /// The settings window was opened (it steals focus).
    SettingsOpened,
    /// The settings window was closed.
    SettingsClosed,
    /// The tray icon was clicked with the "open panel" semantics.
    TrayClicked,
    /// The app is quitting.
    ExitRequested,
    /// Something outside the user asked the window back: state sync, a
    /// periodic refresh or a reentrant `WM_SHOWWINDOW`.
    RevealAfterHide(Reason),
}

/// The only window operation the caller may perform after an [`Event`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Show the panel (place it first).
    Show,
    /// Hide the panel without exiting.
    Hide,
    /// Do nothing to the window.
    None,
    /// Hide the panel and quit the app.
    Exit,
}

/// Visibility intent of the main panel.
///
/// `visible` is the intent, not the OS state: during a capture the platform
/// hides the window while `visible` stays true so the restore can put it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelState {
    visible: bool,
    exiting: bool,
    capturing: bool,
    dialog_open: bool,
    hidden_by_user: bool,
    hidden_reason: Option<Reason>,
    auto_hide: bool,
    reveal_after_capture: bool,
    ignored_reveals: u64,
    debug_reason: Option<Reason>,
}

impl Default for PanelState {
    /// A freshly launched panel is visible, with both optional behaviours off.
    fn default() -> Self {
        Self::new(true)
    }
}

impl PanelState {
    /// Starts the machine with the panel visible or hidden.
    ///
    /// `new(false)` does not mark the hide as a user command: a panel that
    /// starts hidden may still be shown by any legitimate reveal.
    pub const fn new(visible: bool) -> Self {
        Self {
            visible,
            exiting: false,
            capturing: false,
            dialog_open: false,
            hidden_by_user: false,
            hidden_reason: None,
            auto_hide: false,
            reveal_after_capture: false,
            ignored_reveals: 0,
            debug_reason: None,
        }
    }

    /// Enables or disables the opt-in auto-hide (`preferences.auto_hide_panel`).
    pub fn set_auto_hide(&mut self, enabled: bool) {
        self.auto_hide = enabled;
    }

    /// Enables or disables "show the panel when a capture finishes".
    ///
    /// Defaults to off. It only reveals a panel that was hidden by auto-hide or
    /// that started hidden; a panel hidden by the user stays hidden.
    pub fn set_reveal_after_capture(&mut self, enabled: bool) {
        self.reveal_after_capture = enabled;
    }

    /// The intended visibility, to be consulted before restoring the window
    /// after a capture snapshot.
    pub const fn is_visible(&self) -> bool {
        self.visible
    }

    /// Whether the app is quitting. No show is possible once this is true.
    pub const fn is_exiting(&self) -> bool {
        self.exiting
    }

    /// How many spurious reveals were rejected since the machine was created.
    pub const fn ignored_reveals(&self) -> u64 {
        self.ignored_reveals
    }

    /// Reason of the last rejected reveal, for the diagnostic log.
    pub const fn debug_reason(&self) -> Option<Reason> {
        self.debug_reason
    }

    /// Whether a capture or selector is in progress.
    pub const fn is_capturing(&self) -> bool {
        self.capturing
    }

    /// Why the panel is currently hidden, if it is.
    pub const fn hidden_reason(&self) -> Option<Reason> {
        self.hidden_reason
    }

    /// Whether the current hide came from a direct user command (X, Escape,
    /// toggle). These hides survive auto-hide, capture completion and every
    /// non-user reveal.
    pub const fn was_hidden_by_user(&self) -> bool {
        self.hidden_by_user
    }

    /// Applies one event and returns the window operation the caller must do.
    pub fn apply(&mut self, event: Event) -> Effect {
        // Exit is terminal: nothing can reopen the panel afterwards.
        if self.exiting {
            return match event {
                Event::ShowRequested(reason) | Event::RevealAfterHide(reason) => {
                    self.ignore(reason)
                }
                Event::TrayClicked => self.ignore(Reason::Tray),
                Event::Toggled => self.ignore(Reason::Toggle),
                _ => Effect::None,
            };
        }

        match event {
            Event::ShowRequested(reason) => {
                // Never pop the panel up in the middle of a capture.
                if self.capturing {
                    return self.ignore(reason);
                }
                if reason.is_explicit_user() {
                    self.open();
                    Effect::Show
                } else if self.visible {
                    Effect::None
                } else {
                    self.ignore(reason)
                }
            }
            Event::HideRequested(reason) => {
                let may_hide = reason.is_explicit_user() || reason == Reason::AutoHide;
                if !may_hide || !self.visible {
                    return Effect::None;
                }
                self.close(reason);
                Effect::Hide
            }
            Event::Toggled => {
                if self.capturing {
                    return if self.visible {
                        Effect::None
                    } else {
                        self.ignore(Reason::Toggle)
                    };
                }
                if self.visible {
                    self.close(Reason::Toggle);
                    Effect::Hide
                } else {
                    self.open();
                    Effect::Show
                }
            }
            Event::TrayClicked => {
                if self.capturing {
                    return self.ignore(Reason::Tray);
                }
                self.open();
                Effect::Show
            }
            Event::CaptureStarted => {
                self.capturing = true;
                Effect::None
            }
            Event::CaptureFinished => {
                // A duplicated or unexpected finish must not reveal anything.
                if !self.capturing {
                    return Effect::None;
                }
                self.capturing = false;
                if self.visible {
                    // The platform hid the window for the snapshot: restore it.
                    Effect::Show
                } else if self.reveal_after_capture && !self.hidden_by_user {
                    self.open();
                    Effect::Show
                } else {
                    Effect::None
                }
            }
            Event::FocusLost => {
                if !self.visible || self.capturing || self.dialog_open || !self.auto_hide {
                    return Effect::None;
                }
                self.close(Reason::AutoHide);
                Effect::Hide
            }
            Event::SettingsOpened => {
                self.dialog_open = true;
                Effect::None
            }
            Event::SettingsClosed => {
                self.dialog_open = false;
                Effect::None
            }
            Event::RevealAfterHide(reason) => {
                if self.visible {
                    return Effect::None;
                }
                if self.capturing {
                    return self.ignore(reason);
                }
                if reason.is_explicit_user() {
                    self.open();
                    Effect::Show
                } else {
                    // Spurious reveal: sync, refresh or reentrant WM_SHOWWINDOW.
                    self.ignore(reason)
                }
            }
            Event::ExitRequested => {
                self.exiting = true;
                self.visible = false;
                self.capturing = false;
                Effect::Exit
            }
        }
    }

    /// Marks the panel visible and clears the hide intent.
    fn open(&mut self) {
        self.visible = true;
        self.hidden_by_user = false;
        self.hidden_reason = None;
    }

    /// Marks the panel hidden, remembering whether the user asked for it.
    fn close(&mut self, reason: Reason) {
        self.visible = false;
        self.hidden_by_user = reason.is_explicit_user();
        self.hidden_reason = Some(reason);
    }

    /// Records a rejected reveal and leaves the panel untouched.
    fn ignore(&mut self, reason: Reason) -> Effect {
        self.ignored_reveals = self.ignored_reveals.saturating_add(1);
        self.debug_reason = Some(reason);
        Effect::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel() -> PanelState {
        PanelState::new(true)
    }

    #[test]
    fn starts_with_the_requested_visibility() {
        assert!(PanelState::new(true).is_visible());
        assert!(!PanelState::new(false).is_visible());
        assert!(PanelState::default().is_visible());
        assert!(!PanelState::new(false).was_hidden_by_user());
        assert_eq!(PanelState::new(false).hidden_reason(), None);
    }

    #[test]
    fn a_hidden_start_ignores_incidental_reveals_and_opens_from_the_tray() {
        let mut state = PanelState::new(false);
        assert!(!state.is_visible());
        assert!(!state.was_hidden_by_user());
        assert_eq!(
            state.apply(Event::ShowRequested(Reason::Sync)),
            Effect::None
        );
        assert_eq!(state.apply(Event::CaptureStarted), Effect::None);
        assert_eq!(state.apply(Event::CaptureFinished), Effect::None);
        assert!(
            !state.is_visible(),
            "terminar una captura no puede abrir el panel"
        );
        assert_eq!(state.apply(Event::TrayClicked), Effect::Show);
        assert!(state.is_visible());
        assert!(!state.was_hidden_by_user());
        assert_eq!(
            state.apply(Event::ShowRequested(Reason::Hotkey)),
            Effect::Show,
            "un show del usuario mientras ya está visible no lo oculta"
        );
        assert!(state.is_visible());
    }

    #[test]
    fn close_button_hides_and_remembers_the_user_intent() {
        let mut state = panel();
        assert_eq!(
            state.apply(Event::HideRequested(Reason::CloseButton)),
            Effect::Hide
        );
        assert!(!state.is_visible());
        assert!(state.was_hidden_by_user());
        assert_eq!(state.hidden_reason(), Some(Reason::CloseButton));
        assert_eq!(state.ignored_reveals(), 0);
    }

    #[test]
    fn spurious_reveals_after_the_x_never_reopen() {
        let mut state = panel();
        state.apply(Event::HideRequested(Reason::CloseButton));
        for reason in [Reason::Sync, Reason::Settings, Reason::Suppressed] {
            assert_eq!(state.apply(Event::RevealAfterHide(reason)), Effect::None);
            assert!(!state.is_visible(), "{reason:?} must not reopen");
        }
        assert_eq!(state.ignored_reveals(), 3);
    }

    #[test]
    fn each_spurious_reason_is_recorded_for_diagnostics() {
        let mut state = panel();
        state.apply(Event::HideRequested(Reason::CloseButton));
        state.apply(Event::RevealAfterHide(Reason::Settings));
        assert_eq!(state.debug_reason(), Some(Reason::Settings));
        state.apply(Event::RevealAfterHide(Reason::Sync));
        assert_eq!(state.debug_reason(), Some(Reason::Sync));
        assert_eq!(state.debug_reason().map(Reason::label), Some("sync"));
        assert_eq!(state.ignored_reveals(), 2);
    }

    #[test]
    fn close_then_tray_shows_again() {
        let mut state = panel();
        state.apply(Event::HideRequested(Reason::CloseButton));
        assert_eq!(state.apply(Event::TrayClicked), Effect::Show);
        assert!(state.is_visible());
        assert!(!state.was_hidden_by_user());
        assert_eq!(state.hidden_reason(), None);
    }

    #[test]
    fn close_then_sync_show_requests_are_ignored() {
        let mut state = panel();
        state.apply(Event::HideRequested(Reason::CloseButton));
        for reason in [Reason::Sync, Reason::Settings, Reason::CaptureFinished] {
            assert_eq!(state.apply(Event::ShowRequested(reason)), Effect::None);
            assert!(!state.is_visible());
        }
        assert_eq!(state.ignored_reveals(), 3);
    }

    #[test]
    fn close_then_explicit_show_works() {
        let mut state = panel();
        state.apply(Event::HideRequested(Reason::CloseButton));
        assert_eq!(
            state.apply(Event::ShowRequested(Reason::Hotkey)),
            Effect::Show
        );
        assert!(state.is_visible());
        assert!(!state.was_hidden_by_user());
    }

    #[test]
    fn an_action_on_another_surface_reopens_a_panel_hidden_by_the_user() {
        let mut state = panel();
        state.apply(Event::HideRequested(Reason::CloseButton));
        assert_eq!(
            state.apply(Event::ShowRequested(Reason::Action)),
            Effect::Show
        );
        assert!(state.is_visible());
        assert!(!state.was_hidden_by_user());
    }

    #[test]
    fn close_then_exit_can_never_reopen() {
        let mut state = panel();
        state.apply(Event::HideRequested(Reason::CloseButton));
        assert_eq!(state.apply(Event::ExitRequested), Effect::Exit);
        assert!(state.is_exiting());
        assert!(!state.is_visible());
        assert_eq!(state.apply(Event::TrayClicked), Effect::None);
        assert_eq!(
            state.apply(Event::RevealAfterHide(Reason::Tray)),
            Effect::None
        );
        assert_eq!(
            state.apply(Event::ShowRequested(Reason::Hotkey)),
            Effect::None
        );
        assert_eq!(state.apply(Event::Toggled), Effect::None);
        assert!(!state.is_visible());
        assert!(state.is_exiting());
        assert_eq!(state.ignored_reveals(), 4);
    }

    #[test]
    fn exit_is_idempotent() {
        let mut state = panel();
        assert_eq!(state.apply(Event::ExitRequested), Effect::Exit);
        assert_eq!(state.apply(Event::ExitRequested), Effect::None);
        assert!(state.is_exiting());
    }

    #[test]
    fn double_close_is_harmless() {
        let mut state = panel();
        assert_eq!(
            state.apply(Event::HideRequested(Reason::CloseButton)),
            Effect::Hide
        );
        assert_eq!(
            state.apply(Event::HideRequested(Reason::CloseButton)),
            Effect::None
        );
        assert!(!state.is_visible());
        assert!(state.was_hidden_by_user());
        assert_eq!(state.ignored_reveals(), 0);
    }

    #[test]
    fn capture_started_does_not_reveal_a_hidden_panel() {
        let mut state = panel();
        state.apply(Event::HideRequested(Reason::CloseButton));
        assert_eq!(state.apply(Event::CaptureStarted), Effect::None);
        assert!(state.is_capturing());
        assert!(!state.is_visible());
        // A refresh during the selector must not pop the panel either.
        assert_eq!(
            state.apply(Event::ShowRequested(Reason::Sync)),
            Effect::None
        );
        assert!(!state.is_visible());
        assert_eq!(state.ignored_reveals(), 1);
    }

    #[test]
    fn capture_finished_does_not_override_the_x_even_with_the_preference_on() {
        let mut state = panel();
        state.set_reveal_after_capture(true);
        state.apply(Event::HideRequested(Reason::CloseButton));
        state.apply(Event::CaptureStarted);
        assert_eq!(state.apply(Event::CaptureFinished), Effect::None);
        assert!(!state.is_visible());
        assert!(state.was_hidden_by_user());
        assert_eq!(state.ignored_reveals(), 0);
    }

    #[test]
    fn capture_finished_restores_a_panel_that_was_visible() {
        let mut state = panel();
        state.apply(Event::CaptureStarted);
        assert!(state.is_visible());
        assert_eq!(state.apply(Event::CaptureFinished), Effect::Show);
        assert!(state.is_visible());
        assert!(!state.is_capturing());
    }

    #[test]
    fn capture_finished_reveals_after_auto_hide_only_with_the_preference_on() {
        let mut state = panel();
        state.set_auto_hide(true);
        assert_eq!(state.apply(Event::FocusLost), Effect::Hide);
        assert!(!state.was_hidden_by_user());

        state.apply(Event::CaptureStarted);
        assert_eq!(state.apply(Event::CaptureFinished), Effect::None);
        assert!(!state.is_visible());

        state.set_reveal_after_capture(true);
        state.apply(Event::CaptureStarted);
        assert_eq!(state.apply(Event::CaptureFinished), Effect::Show);
        assert!(state.is_visible());
    }

    #[test]
    fn duplicated_capture_finished_does_not_reveal() {
        let mut state = panel();
        state.set_reveal_after_capture(true);
        state.apply(Event::HideRequested(Reason::CloseButton));
        assert_eq!(state.apply(Event::CaptureFinished), Effect::None);
        assert!(!state.is_visible());
    }

    #[test]
    fn focus_lost_hides_only_with_auto_hide_on() {
        let mut state = panel();
        assert_eq!(state.apply(Event::FocusLost), Effect::None);
        assert!(state.is_visible());

        state.set_auto_hide(true);
        assert_eq!(state.apply(Event::FocusLost), Effect::Hide);
        assert!(!state.is_visible());
        assert_eq!(state.hidden_reason(), Some(Reason::AutoHide));
        assert!(!state.was_hidden_by_user());

        // A second blur while already hidden is a no-op.
        assert_eq!(state.apply(Event::FocusLost), Effect::None);
    }

    #[test]
    fn focus_lost_never_hides_during_a_capture() {
        let mut state = panel();
        state.set_auto_hide(true);
        state.apply(Event::CaptureStarted);
        assert_eq!(state.apply(Event::FocusLost), Effect::None);
        assert!(state.is_visible());
    }

    #[test]
    fn focus_lost_never_hides_while_settings_are_open() {
        let mut state = panel();
        state.set_auto_hide(true);
        state.apply(Event::SettingsOpened);
        assert_eq!(state.apply(Event::FocusLost), Effect::None);
        assert!(state.is_visible());
        state.apply(Event::SettingsClosed);
        assert_eq!(state.apply(Event::FocusLost), Effect::Hide);
        assert!(!state.is_visible());
    }

    #[test]
    fn toggle_flips_and_is_explicit() {
        let mut state = panel();
        assert_eq!(state.apply(Event::Toggled), Effect::Hide);
        assert!(state.was_hidden_by_user());
        assert_eq!(state.hidden_reason(), Some(Reason::Toggle));
        assert_eq!(state.apply(Event::Toggled), Effect::Show);
        assert!(state.is_visible());
        assert!(!state.was_hidden_by_user());
    }

    #[test]
    fn escape_hides_like_the_x() {
        let mut state = panel();
        assert_eq!(
            state.apply(Event::HideRequested(Reason::Escape)),
            Effect::Hide
        );
        assert!(state.was_hidden_by_user());
        assert_eq!(
            state.apply(Event::RevealAfterHide(Reason::Sync)),
            Effect::None
        );
        assert!(!state.is_visible());
        assert_eq!(state.ignored_reveals(), 1);
    }

    #[test]
    fn state_sync_and_platform_hides_are_ignored() {
        let mut state = panel();
        for reason in [
            Reason::Sync,
            Reason::Settings,
            Reason::Suppressed,
            Reason::CaptureFinished,
        ] {
            assert_eq!(state.apply(Event::HideRequested(reason)), Effect::None);
            assert!(state.is_visible(), "{reason:?} must not hide the panel");
        }
        assert_eq!(state.ignored_reveals(), 0);
    }

    #[test]
    fn tray_click_during_a_capture_is_ignored() {
        let mut state = panel();
        state.apply(Event::HideRequested(Reason::CloseButton));
        state.apply(Event::CaptureStarted);
        assert_eq!(state.apply(Event::TrayClicked), Effect::None);
        assert!(!state.is_visible());
        assert_eq!(state.ignored_reveals(), 1);
    }

    #[test]
    fn user_show_after_auto_hide_works() {
        let mut state = panel();
        state.set_auto_hide(true);
        state.apply(Event::FocusLost);
        assert_eq!(
            state.apply(Event::ShowRequested(Reason::Hotkey)),
            Effect::Show
        );
        assert!(state.is_visible());
        assert_eq!(state.ignored_reveals(), 0);
    }

    #[test]
    fn reveal_after_hide_with_a_user_reason_shows() {
        // Used by callers that route the tray or a shortcut through the same
        // "reveal" hook; an explicit reason is never treated as spurious.
        let mut state = panel();
        state.apply(Event::HideRequested(Reason::CloseButton));
        assert_eq!(
            state.apply(Event::RevealAfterHide(Reason::Tray)),
            Effect::Show
        );
        assert!(state.is_visible());
        assert_eq!(state.ignored_reveals(), 0);
    }

    #[test]
    fn spurious_reveal_while_visible_is_not_counted() {
        let mut state = panel();
        assert_eq!(
            state.apply(Event::RevealAfterHide(Reason::Sync)),
            Effect::None
        );
        assert_eq!(
            state.apply(Event::ShowRequested(Reason::Sync)),
            Effect::None
        );
        assert!(state.is_visible());
        assert_eq!(state.ignored_reveals(), 0);
        assert_eq!(state.debug_reason(), None);
    }

    #[test]
    fn explicit_show_request_raises_an_already_visible_panel() {
        let mut state = panel();
        assert_eq!(
            state.apply(Event::ShowRequested(Reason::Tray)),
            Effect::Show
        );
        assert!(state.is_visible());
    }
}
