#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "política de activación completa: el panel usa una parte y las pruebas del módulo cubren el resto"
    )
)]
//! Panel keyboard activation policy: when the floating panel may take the keyboard.
//!
//! The panel is created with `WS_EX_NOACTIVATE` (`WindowsWindowOptions::no_activate(true)` in
//! `ui.rs`), so it never takes the foreground when it appears and typing keeps going to the app
//! the user is working in. That same style means the panel never receives keys, so its local
//! `Ctrl+S` (`AppSpec::on_key` in `ui.rs`) never runs.
//!
//! This module owns the *policy*. [`PanelActivationPolicy::apply`] consumes one explicit
//! [`ActivationEvent`] and answers with the only Win32 operation the caller may perform
//! ([`ActivationEffect`]). It has no Win32, no threads, no timers and no dependencies, so every
//! rule below is testable without a window; `platform::set_panel_no_activate` and
//! `platform::activate_for_keyboard` execute the effects on the UI thread.
//!
//! Rules:
//!
//! 1. A panel that is being shown is `NoActivate`: appearing never takes the foreground, no
//!    matter how many times it was hidden and shown before.
//! 2. A deliberate primary click inside the panel arms the keyboard (`KeyboardArmed`).
//!    Arming clears `WS_EX_NOACTIVATE` and then explicitly takes the foreground and the focus,
//!    which Windows allows because the click was the user's last input.
//! 2b. An explicit user command that asks for the panel from outside it (tray "open panel",
//!    a global shortcut) is keyboard intent too: [`ActivationEvent::KeyboardRequested`] arms
//!    it without waiting for a click. Windows cannot focus a hidden window, so the request is
//!    remembered and [`ActivationEvent::Visible`] (the window's `on_visibility(true)`) retries
//!    it once the show has reached the screen.
//! 3. Hiding the panel (X, Escape, auto-hide, quit) and losing its focus return it to
//!    `NoActivate`, so a later reveal cannot steal focus because of an old click.
//! 4. `Ctrl+S` is never registered as a global shortcut: the panel only sees it through Rune's
//!    window keyboard, while it holds the keyboard after a user gesture.
//!
//! Integration contract (owned by the hub, see `ui.rs`/`panel_view.rs`):
//!
//! * Store one [`PanelActivationPolicy`] in `State` (it is `Copy` and `Default` = `NoActivate`).
//! * Attach `El::on_any_press` to the panel's root view: a primary button-down arms the panel.
//! * Every panel show/hide entry point applies the matching event and performs the effect.
//! * `on_focus(false)` applies `FocusLost`; it is optional but keeps the invariant tight.

// The hub wires this module in `main.rs` and `ui.rs`; the public surface is exercised by the
// tests below before any caller uses it.

/// Win32 `WS_EX_NOACTIVATE` (`winuser.h`, `0x08000000`).
///
/// "A top-level window created with this style does not become the foreground window when the
/// user clicks it." `SetForegroundWindow` may still activate such a window explicitly, which is
/// what [`ActivationEffect::ArmKeyboard`] relies on.
pub const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

/// Other extended styles the panel carries, repeated here so the bit tests prove they survive.
/// `WS_EX_TOOLWINDOW` (no taskbar/Alt+Tab entry) and `WS_EX_TOPMOST` (always on top).
pub const PANEL_BASELINE_EX_STYLE: u32 = 0x0000_0080 | 0x0000_0008;

/// Sets or clears `WS_EX_NOACTIVATE` in an extended-style mask, leaving every other bit alone.
pub const fn with_no_activate(ex_style: u32, no_activate: bool) -> u32 {
    if no_activate {
        ex_style | WS_EX_NOACTIVATE
    } else {
        ex_style & !WS_EX_NOACTIVATE
    }
}

/// Whether `ex_style` already has the requested `WS_EX_NOACTIVATE` state, so the caller can skip
/// `GetWindowLongPtrW`/`SetWindowLongPtrW` entirely.
pub const fn style_is_current(ex_style: u32, no_activate: bool) -> bool {
    ((ex_style & WS_EX_NOACTIVATE) != 0) == no_activate
}

/// Whether Windows can route keyboard input to a top-level window in this state.
///
/// Windows only activates and focuses a **visible**, non-minimized window. Being the foreground
/// window beforehand is *not* a requirement: `SetForegroundWindow` succeeds when the calling
/// process received the last input event, which a click inside the panel guarantees. The
/// foreground is therefore a result to verify, not a precondition.
pub const fn windows_can_focus(visible: bool, minimized: bool) -> bool {
    visible && !minimized
}

/// What the panel window should be doing with the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelActivation {
    /// `WS_EX_NOACTIVATE`: appearing, being clicked before arming, or being shown never takes the
    /// foreground or the keys.
    #[default]
    NoActivate,
    /// The user clicked inside the panel: it may take the foreground and receive `Ctrl+S`
    /// (and Escape) until it is hidden or loses focus.
    KeyboardArmed,
}

/// One explicit thing that happened to the panel window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivationEvent {
    /// A primary button went down inside the panel (any control, or the card itself).
    Clicked,
    /// The user explicitly asked for the panel from outside it: tray "open panel", a
    /// global shortcut or an equivalent command. Unlike a bare [`Self::Shown`], this is
    /// keyboard-capable intent, so the panel may take the keyboard without a click.
    KeyboardRequested,
    /// The native window became visible (`on_visibility(true)`). Windows only focuses a
    /// visible window, so this retries a pending [`Self::KeyboardRequested`] after a show.
    Visible,
    /// The panel is being shown/opened, including its first show after creation.
    Shown,
    /// The panel was hidden: X, Escape, auto-hide, quit, or a capture suppression.
    Hidden,
    /// The panel lost the keyboard focus (the user moved to another window).
    FocusLost,
}

/// The only Win32 operation the caller may perform after an [`ActivationEvent`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivationEffect {
    /// Leave the window alone.
    None,
    /// Clear `WS_EX_NOACTIVATE`, take the foreground and set the keyboard focus.
    ArmKeyboard,
    /// Put `WS_EX_NOACTIVATE` back, so a later appear or stray click never steals focus.
    RestoreNoActivate,
}

/// Keyboard policy of the panel. `Copy`, no interior state, no OS calls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PanelActivationPolicy {
    state: PanelActivation,
    /// A user show asked for the keyboard before the window was visible.
    pending_keyboard: bool,
    arms: u64,
    restores: u64,
}

impl PanelActivationPolicy {
    /// A freshly created panel starts in `NoActivate`, like its native window.
    pub const fn new() -> Self {
        Self {
            state: PanelActivation::NoActivate,
            pending_keyboard: false,
            arms: 0,
            restores: 0,
        }
    }

    /// The current state.
    pub const fn state(&self) -> PanelActivation {
        self.state
    }

    /// Whether the panel may currently take the keyboard.
    pub const fn is_armed(&self) -> bool {
        matches!(self.state, PanelActivation::KeyboardArmed)
    }

    /// Whether the window must carry `WS_EX_NOACTIVATE`. Always the opposite of
    /// [`Self::is_armed`], spelled out so callers cannot invert it by accident.
    pub const fn wants_no_activate(&self) -> bool {
        !self.is_armed()
    }

    /// Whether a [`ActivationEvent::KeyboardRequested`] is waiting for the window to be
    /// visible before the keyboard can actually be taken.
    pub const fn keyboard_pending(&self) -> bool {
        self.pending_keyboard
    }

    /// How many activation requests produced [`ActivationEffect::ArmKeyboard`], for
    /// diagnostics.
    pub const fn arms(&self) -> u64 {
        self.arms
    }

    /// How many times an arm was undone by a hide, a show or a focus loss, for diagnostics.
    pub const fn restores(&self) -> u64 {
        self.restores
    }

    /// Applies one event and returns the only window operation the caller must do.
    pub fn apply(&mut self, event: ActivationEvent) -> ActivationEffect {
        match event {
            ActivationEvent::Clicked => {
                // Every click re-issues the effect, even when already armed: Rune re-applies the
                // option's `WS_EX_NOACTIVATE` after style-changing window operations (maximize,
                // always-on-top, fullscreen, recreation), so the cleared bit can be lost silently
                // while the policy still says armed. Re-arming is cheap and idempotent.
                self.pending_keyboard = false;
                self.state = PanelActivation::KeyboardArmed;
                self.arms = self.arms.saturating_add(1);
                ActivationEffect::ArmKeyboard
            }
            ActivationEvent::KeyboardRequested => {
                // The window may still be hidden: the effect is attempted now and
                // `Visible` retries it once the show reaches the screen. Marking the
                // intent keeps the policy the single source of truth meanwhile.
                self.pending_keyboard = true;
                self.state = PanelActivation::KeyboardArmed;
                self.arms = self.arms.saturating_add(1);
                ActivationEffect::ArmKeyboard
            }
            ActivationEvent::Visible => {
                if !self.pending_keyboard {
                    return ActivationEffect::None;
                }
                self.pending_keyboard = false;
                self.state = PanelActivation::KeyboardArmed;
                self.arms = self.arms.saturating_add(1);
                ActivationEffect::ArmKeyboard
            }
            ActivationEvent::Shown | ActivationEvent::Hidden | ActivationEvent::FocusLost => {
                let was_armed = matches!(self.state, PanelActivation::KeyboardArmed);
                self.pending_keyboard = false;
                self.state = PanelActivation::NoActivate;
                if was_armed {
                    self.restores = self.restores.saturating_add(1);
                    ActivationEffect::RestoreNoActivate
                } else {
                    // Nothing to undo: a window that was never armed already carries the style
                    // (set by Rune from `no_activate(true)` and by the policy's show path).
                    ActivationEffect::None
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> PanelActivationPolicy {
        PanelActivationPolicy::new()
    }

    #[test]
    fn starts_in_no_activate() {
        let policy = policy();
        assert_eq!(policy.state(), PanelActivation::NoActivate);
        assert!(!policy.is_armed());
        assert!(policy.wants_no_activate());
        assert_eq!(policy.arms(), 0);
        assert_eq!(policy.restores(), 0);
    }

    #[test]
    fn click_arms_the_keyboard() {
        let mut policy = policy();
        assert_eq!(
            policy.apply(ActivationEvent::Clicked),
            ActivationEffect::ArmKeyboard
        );
        assert_eq!(policy.state(), PanelActivation::KeyboardArmed);
        assert!(policy.is_armed());
        assert!(!policy.wants_no_activate());
        assert_eq!(policy.arms(), 1);
    }

    #[test]
    fn every_click_rearms_even_when_already_armed() {
        // Rune can re-add `WS_EX_NOACTIVATE` after a style-changing operation; the next click
        // must fix the window instead of trusting the stale state.
        let mut policy = policy();
        policy.apply(ActivationEvent::Clicked);
        assert_eq!(
            policy.apply(ActivationEvent::Clicked),
            ActivationEffect::ArmKeyboard
        );
        assert_eq!(policy.arms(), 2);
        assert!(policy.is_armed());
    }

    #[test]
    fn showing_an_armed_panel_returns_to_no_activate() {
        let mut policy = policy();
        policy.apply(ActivationEvent::Clicked);
        assert_eq!(
            policy.apply(ActivationEvent::Shown),
            ActivationEffect::RestoreNoActivate
        );
        assert!(!policy.is_armed());
        assert!(policy.wants_no_activate());
        assert_eq!(policy.restores(), 1);
    }

    #[test]
    fn showing_a_panel_that_was_never_armed_is_a_no_op() {
        let mut policy = policy();
        assert_eq!(policy.apply(ActivationEvent::Shown), ActivationEffect::None);
        assert!(!policy.is_armed());
        assert_eq!(policy.restores(), 0);
    }

    #[test]
    fn hiding_an_armed_panel_returns_to_no_activate() {
        let mut policy = policy();
        policy.apply(ActivationEvent::Clicked);
        assert_eq!(
            policy.apply(ActivationEvent::Hidden),
            ActivationEffect::RestoreNoActivate
        );
        assert!(!policy.is_armed());
        assert_eq!(policy.restores(), 1);
    }

    #[test]
    fn hiding_a_panel_that_was_never_armed_is_a_no_op() {
        let mut policy = policy();
        assert_eq!(
            policy.apply(ActivationEvent::Hidden),
            ActivationEffect::None
        );
        assert_eq!(policy.restores(), 0);
    }

    #[test]
    fn losing_focus_returns_to_no_activate() {
        let mut policy = policy();
        policy.apply(ActivationEvent::Clicked);
        assert_eq!(
            policy.apply(ActivationEvent::FocusLost),
            ActivationEffect::RestoreNoActivate
        );
        assert!(!policy.is_armed());
        // A second blur is harmless.
        assert_eq!(
            policy.apply(ActivationEvent::FocusLost),
            ActivationEffect::None
        );
        assert_eq!(policy.restores(), 1);
    }

    #[test]
    fn hide_show_cycles_never_rearm_by_themselves() {
        let mut policy = policy();
        for _ in 0..3 {
            policy.apply(ActivationEvent::Shown);
            policy.apply(ActivationEvent::Hidden);
            assert!(!policy.is_armed());
        }
        assert_eq!(policy.arms(), 0);
    }

    #[test]
    fn each_new_show_requires_a_new_click() {
        let mut policy = policy();
        assert_eq!(policy.apply(ActivationEvent::Shown), ActivationEffect::None);
        assert_eq!(
            policy.apply(ActivationEvent::Clicked),
            ActivationEffect::ArmKeyboard
        );
        assert!(policy.is_armed());
        assert_eq!(
            policy.apply(ActivationEvent::Hidden),
            ActivationEffect::RestoreNoActivate
        );
        assert!(!policy.is_armed());
        // The panel is shown again: still no keyboard until the user clicks again.
        assert_eq!(policy.apply(ActivationEvent::Shown), ActivationEffect::None);
        assert!(!policy.is_armed());
    }

    #[test]
    fn restore_effect_is_never_emitted_without_an_arm() {
        let mut policy = policy();
        for event in [
            ActivationEvent::Shown,
            ActivationEvent::Hidden,
            ActivationEvent::FocusLost,
            ActivationEvent::Hidden,
        ] {
            assert_eq!(policy.apply(event), ActivationEffect::None);
        }
        assert_eq!(policy.restores(), 0);
    }

    #[test]
    fn style_math_sets_only_the_documented_bit() {
        let cleared = with_no_activate(PANEL_BASELINE_EX_STYLE, false);
        assert_eq!(cleared, PANEL_BASELINE_EX_STYLE);
        assert_eq!(cleared & WS_EX_NOACTIVATE, 0);

        let set = with_no_activate(cleared, true);
        assert_eq!(set & WS_EX_NOACTIVATE, WS_EX_NOACTIVATE);
        // Every other bit survives, including the ones the panel needs.
        assert_eq!(set & !WS_EX_NOACTIVATE, PANEL_BASELINE_EX_STYLE);
        assert_eq!(set, PANEL_BASELINE_EX_STYLE | WS_EX_NOACTIVATE);
    }

    #[test]
    fn style_math_is_idempotent_and_reversible() {
        let original = 0x0808_0088u32; // NOACTIVATE + TOPMOST + TOOLWINDOW + LAYERED
        let cleared = with_no_activate(original, false);
        assert_eq!(with_no_activate(cleared, false), cleared);
        let set = with_no_activate(cleared, true);
        assert_eq!(with_no_activate(set, true), set);
        assert_eq!(with_no_activate(set, false), cleared);
        assert_eq!(set & !WS_EX_NOACTIVATE, original & !WS_EX_NOACTIVATE);
    }

    #[test]
    fn style_is_current_matches_the_bit() {
        assert!(style_is_current(0, false));
        assert!(!style_is_current(0, true));
        assert!(style_is_current(WS_EX_NOACTIVATE, true));
        assert!(!style_is_current(WS_EX_NOACTIVATE, false));
        assert!(style_is_current(PANEL_BASELINE_EX_STYLE, false));
        assert!(!style_is_current(PANEL_BASELINE_EX_STYLE, true));
    }

    #[test]
    fn no_activate_bit_matches_win32() {
        // `winuser.h`: #define WS_EX_NOACTIVATE 0x08000000L.
        assert_eq!(WS_EX_NOACTIVATE, 0x0800_0000);
        assert_eq!(WS_EX_NOACTIVATE.count_ones(), 1);
        // Toolwindow and topmost, the panel's baseline, are untouched by the bit.
        assert_eq!(PANEL_BASELINE_EX_STYLE.count_ones(), 2);
        assert_eq!(PANEL_BASELINE_EX_STYLE & WS_EX_NOACTIVATE, 0);
    }

    #[test]
    fn windows_requires_visibility_but_not_prior_foreground() {
        assert!(windows_can_focus(true, false));
        assert!(!windows_can_focus(false, false));
        assert!(!windows_can_focus(true, true));
        assert!(!windows_can_focus(false, true));
    }

    #[test]
    fn full_lifecycle_keeps_the_focus_contract() {
        let mut policy = policy();
        // Appears: no focus steal.
        assert_eq!(policy.apply(ActivationEvent::Shown), ActivationEffect::None);
        assert!(policy.wants_no_activate());
        // User clicks: arm.
        assert_eq!(
            policy.apply(ActivationEvent::Clicked),
            ActivationEffect::ArmKeyboard
        );
        assert!(!policy.wants_no_activate());
        // Escape hides: back to baseline.
        assert_eq!(
            policy.apply(ActivationEvent::Hidden),
            ActivationEffect::RestoreNoActivate
        );
        assert!(policy.wants_no_activate());
        // Tray shows it again: still no focus steal.
        assert_eq!(policy.apply(ActivationEvent::Shown), ActivationEffect::None);
        assert!(policy.wants_no_activate());
        // Click, then the user switches apps: back to baseline without hiding.
        assert_eq!(
            policy.apply(ActivationEvent::Clicked),
            ActivationEffect::ArmKeyboard
        );
        assert_eq!(
            policy.apply(ActivationEvent::FocusLost),
            ActivationEffect::RestoreNoActivate
        );
        assert!(policy.wants_no_activate());
        assert_eq!(policy.arms(), 2);
        assert_eq!(policy.restores(), 2);
    }

    #[test]
    fn keyboard_request_arms_without_a_click() {
        let mut policy = policy();
        assert_eq!(
            policy.apply(ActivationEvent::KeyboardRequested),
            ActivationEffect::ArmKeyboard
        );
        assert!(policy.is_armed());
        assert!(policy.keyboard_pending());
        assert!(!policy.wants_no_activate());
        assert_eq!(policy.arms(), 1);
    }

    #[test]
    fn visibility_retries_a_pending_keyboard_request_once() {
        let mut policy = policy();
        policy.apply(ActivationEvent::KeyboardRequested);
        // The window was hidden when the request arrived: becoming visible retries it.
        assert_eq!(
            policy.apply(ActivationEvent::Visible),
            ActivationEffect::ArmKeyboard
        );
        assert!(!policy.keyboard_pending());
        assert!(policy.is_armed());
        // A second visibility event has nothing pending to retry.
        assert_eq!(
            policy.apply(ActivationEvent::Visible),
            ActivationEffect::None
        );
        assert_eq!(policy.arms(), 2);
    }

    #[test]
    fn visibility_without_a_request_does_not_take_the_keyboard() {
        let mut policy = policy();
        assert_eq!(
            policy.apply(ActivationEvent::Visible),
            ActivationEffect::None
        );
        assert!(!policy.is_armed());
        assert_eq!(policy.arms(), 0);
    }

    #[test]
    fn showing_hiding_or_a_click_clears_a_pending_keyboard_request() {
        for event in [
            ActivationEvent::Shown,
            ActivationEvent::Hidden,
            ActivationEvent::FocusLost,
            ActivationEvent::Clicked,
        ] {
            let mut policy = policy();
            policy.apply(ActivationEvent::KeyboardRequested);
            policy.apply(event);
            assert!(!policy.keyboard_pending(), "{event:?}");
            assert_eq!(
                policy.apply(ActivationEvent::Visible),
                ActivationEffect::None,
                "{event:?} dejó un pedido pendiente"
            );
        }
    }

    #[test]
    fn hiding_after_a_keyboard_request_restores_no_activate() {
        let mut policy = policy();
        policy.apply(ActivationEvent::KeyboardRequested);
        assert_eq!(
            policy.apply(ActivationEvent::Hidden),
            ActivationEffect::RestoreNoActivate
        );
        assert!(policy.wants_no_activate());
        assert_eq!(policy.restores(), 1);
    }
}
