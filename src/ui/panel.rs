//! Ventana del panel: visibilidad, activación, tamaño, anclaje y geometría.
//!
//! Movido desde `ui.rs` sin cambios de lógica.

use super::*;

impl State {
    /// Single door to panel keyboard activation: applies the policy and runs
    /// its Win32 effect (best effort, no global shortcut, no panic).
    pub(super) fn run_panel_activation_effect(
        &mut self,
        effect: crate::panel_activation::ActivationEffect,
    ) {
        let Some(window) = &self.panel else { return };
        match effect {
            crate::panel_activation::ActivationEffect::None => {}
            crate::panel_activation::ActivationEffect::ArmKeyboard => {
                if let Err(error) = platform::activate_for_keyboard(window) {
                    eprintln!("panel: no se pudo armar el teclado: {error}");
                }
            }
            crate::panel_activation::ActivationEffect::RestoreNoActivate => {
                let _ = platform::set_panel_no_activate(window, true);
            }
        }
    }
    /// A deliberate click inside the panel: it may take the keyboard so the
    /// local Ctrl+S works. Showing the panel never does this.
    pub fn arm_panel_keyboard(&mut self) {
        let effect = self
            .panel_activation
            .apply(crate::panel_activation::ActivationEvent::Clicked);
        self.run_panel_activation_effect(effect);
    }
    /// Single door to the panel window: applies the visibility machine and
    /// performs the resulting window operation.
    pub(super) fn run_panel_effect(&mut self, effect: crate::panel_state::Effect, keyboard: bool) {
        match effect {
            crate::panel_state::Effect::Show => {
                // La caché de miniaturas se recortó al ocultar: al mostrarse
                // vuelve a modo visible y se puebla bajo demanda (sin cambiar
                // el lote).
                self.thumbs.borrow_mut().warm();
                self.sync_thumbs();
                // A show always restores the non-activatable baseline; a show
                // the user asked for may then take the keyboard without a
                // click (PANEL-I18N-01).
                let activation = self
                    .panel_activation
                    .apply(crate::panel_activation::ActivationEvent::Shown);
                self.run_panel_activation_effect(activation);
                self.sync_panel_height();
                self.place_panel();
                // A Show for a window that is already visible must not reopen
                // (that is how a just-hidden panel came back).
                if let Some(handle) = &self.handle {
                    if !handle.is_visible() {
                        handle.show();
                    }
                }
                if keyboard {
                    let activation = self
                        .panel_activation
                        .apply(crate::panel_activation::ActivationEvent::KeyboardRequested);
                    // Windows solo enfoca una ventana visible: si el show aún
                    // no llegó a pantalla, `on_visibility(true)` reintenta con
                    // `Visible`.
                    if self
                        .handle
                        .as_ref()
                        .is_some_and(|handle| handle.is_visible())
                    {
                        self.run_panel_activation_effect(activation);
                    }
                }
                #[cfg(windows)]
                crate::panel_click_diag::log_visibility(true, "effect:show");
            }
            crate::panel_state::Effect::Hide => {
                let activation = self
                    .panel_activation
                    .apply(crate::panel_activation::ActivationEvent::Hidden);
                self.run_panel_activation_effect(activation);
                // Hide the native window before returning, so nothing in the
                // same turn can leave it on screen.
                if let Some(panel) = &self.panel {
                    panel.hide_now();
                }
                if let Some(handle) = &self.handle {
                    handle.hide();
                    #[cfg(windows)]
                    if handle.is_visible() {
                        crate::panel_click_diag::note("still visible after hide");
                    }
                }
                #[cfg(windows)]
                crate::panel_click_diag::log_visibility(false, "effect:hide");
                // En frío no hay nada que dibujar: suelta el RGBA decodificado
                // de las miniaturas. El lote, la selección y la sesión siguen
                // intactos; mostrar de nuevo las pide otra vez.
                self.thumbs
                    .borrow_mut()
                    .trim(crate::panel_thumbs::COLD_BUDGET);
            }
            crate::panel_state::Effect::Exit => {
                let activation = self
                    .panel_activation
                    .apply(crate::panel_activation::ActivationEvent::Hidden);
                self.run_panel_activation_effect(activation);
                if let Some(handle) = &self.handle {
                    handle.hide();
                    handle.quit();
                }
            }
            crate::panel_state::Effect::None => {}
        }
    }
    /// Panel height including the optional Print Screen notice row.
    pub(super) fn panel_window_height(&self) -> f32 {
        let base = if self.panel_secondary.is_some() {
            PANEL_SIZE_EXPANDED.1
        } else {
            PANEL_SIZE.1
        };
        crate::panel_view::panel_height(base, self.printscreen_needs_fix())
    }
    /// Sizes the panel's **client area** exactly: `PANEL_SIZE.0` wide and
    /// `panel_window_height` tall (176 compact or 208 expanded, plus the 37 pt
    /// Print Screen band: 213 / 245).
    ///
    /// Rune adds the frame of a theoretical captioned style even though the panel is
    /// borderless, so `panel.resize(...)` used to hand the panel 24 x 64 px of extra client at
    /// 175 % (SIZE-01, PNL-05). `fit_client_size` measures the window's own non-client delta
    /// instead: it is a no-op once the client is exact, and also once Rune fixes its sizing.
    /// The position is untouched; it still comes from `place_panel`.
    pub(super) fn sync_panel_height(&self) {
        let Some(panel) = &self.panel else { return };
        if let Err(error) =
            platform::fit_client_size(panel, PANEL_SIZE.0, self.panel_window_height())
        {
            eprintln!("panel: no se pudo ajustar el área de cliente: {error}");
        }
        // La región redondeada va en píxeles físicos y no sigue a la ventana:
        // se reaplica tras cada ajuste de tamaño o de DPI. Es idempotente.
        if let Err(error) = platform::round_window(panel, PANEL_WINDOW_RADIUS) {
            eprintln!("panel: no se pudo redondear la ventana: {error}");
        }
    }
    pub(super) fn apply_panel(&mut self, event: crate::panel_state::Event) {
        use crate::panel_state::Event;
        self.panel_visibility
            .set_auto_hide(self.preferences.auto_hide_panel);
        // Un show pedido por el usuario (bandeja, atajo, comando) es intención
        // de teclado: el panel puede tomarlo sin clic previo. Aparecer tras
        // una captura o un sync no lo es (PANEL-I18N-01).
        let keyboard = match event {
            Event::ShowRequested(reason) | Event::RevealAfterHide(reason) => {
                reason.is_explicit_user()
            }
            Event::TrayClicked | Event::Toggled => true,
            _ => false,
        };
        let effect = self.panel_visibility.apply(event);
        self.run_panel_effect(effect, keyboard);
    }
    /// Hides the panel without clearing the batch, ending the session or
    /// quitting the app. The tray and the shortcuts keep working.
    pub fn hide_panel(&mut self) {
        self.hide_panel_because(crate::panel_state::Reason::CloseButton);
    }
    /// Hides the panel for a specific reason (close button, Escape, auto-hide),
    /// so a later sync cannot reopen it by accident.
    pub fn hide_panel_because(&mut self, reason: crate::panel_state::Reason) {
        self.apply_panel(crate::panel_state::Event::HideRequested(reason));
    }
    /// Explicit quit from the tray: different from hiding the panel.
    ///
    /// The live shortcuts are released first: the thread host's callback holds
    /// an `AppHandle`, so leaving it running would keep the app state alive
    /// after quit and orphan the thread.
    pub fn quit(&mut self) {
        {
            let handle = self.handle.clone();
            if let Ok(mut live) = self.live_hotkeys.lock() {
                live.release_all(handle.as_ref());
            }
        }
        self.apply_panel(crate::panel_state::Event::ExitRequested);
    }
    /// Places the panel at the bottom-right corner of the display under the
    /// pointer without stealing focus.
    pub(super) fn place_panel(&self) {
        if let Some(handle) = &self.handle {
            handle.place(
                platform::active_display(),
                OverlayPlacement::Edge {
                    edge: ScreenEdge::Bottom,
                    margin: PANEL_EDGE_MARGIN,
                    align: Align::End,
                    inset: PANEL_EDGE_INSET,
                },
            );
            // A placement carries out Rune's cached content size, which right after a resize
            // is still the previous one and would undo the exact fit (SIZE-01). Queued app
            // updates drain at the end of the turn, after the placement is applied, so the fit
            // is re-issued there; it is a no-op when the placement changed nothing. The anchor
            // then re-reads the real work area, because the placement computed the position
            // from that same stale viewport (REV-09).
            handle.update(|s, _| {
                s.sync_panel_height();
                s.anchor_panel();
            });
        }
    }
    /// Re-anchors the panel to the bottom-right of its display's work area
    /// using its **final** height.
    ///
    /// Both `place_panel` and Rune's resize compute the position from Rune's
    /// cached content size, which right after a growth is still the previous
    /// height: the window grows downwards from the old top-left and can end
    /// 22-65 pt below the work area, over the taskbar (REV-09). This only moves
    /// the window; the client size is `sync_panel_height`'s job, and it is
    /// idempotent, so calling both is safe.
    pub(super) fn anchor_panel(&self) {
        let Some(panel) = &self.panel else { return };
        let Some(display) = panel.display() else {
            return;
        };
        let scale = panel
            .scale()
            .filter(|scale| scale.is_finite() && *scale > 0.0)
            .unwrap_or(display.scale);
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let dpi = (scale * 96.0).round() as u32;
        let size = platform::client_pixels(PANEL_SIZE.0, self.panel_window_height(), dpi);
        panel.set_position(bottom_right_position(display.work_area(), size, scale));
    }
    /// Shows the panel at the bottom-right corner of the display under the
    /// pointer, so it does not cover the work area.
    pub fn show_panel(&mut self) {
        self.refresh_printscreen();
        self.apply_panel(crate::panel_state::Event::ShowRequested(
            crate::panel_state::Reason::Tray,
        ));
    }
    /// Visible secondary row of the new panel, if any.
    pub fn panel_secondary(&self) -> Option<PanelSecondary> {
        self.panel_secondary
    }
    /// Opens or closes a secondary row (capture modes or combine layouts) and
    /// resizes the fixed panel so nothing is clipped.
    pub fn toggle_panel_secondary(&mut self, which: PanelSecondary, _tx: &mut Tx) {
        self.panel_secondary = if self.panel_secondary == Some(which) {
            None
        } else {
            Some(which)
        };
        // The exact client fit replaces Rune's `tx.resize_window`, which adds a borderless
        // window the frame of a captioned one (SIZE-01). The row grows upwards: the anchor
        // keeps the bottom edge where it was, inside the work area (REV-09).
        self.sync_panel_height();
        self.anchor_panel();
    }
}

pub(super) fn should_auto_hide(s: &State, focused: bool) -> bool {
    !focused && !s.busy && s.preferences.auto_hide_panel
}

pub(super) fn auto_hide_on_blur(s: &mut State, focused: bool, _tx: &mut Tx) {
    if !focused {
        let effect = s
            .panel_activation
            .apply(crate::panel_activation::ActivationEvent::FocusLost);
        s.run_panel_activation_effect(effect);
    }
    if should_auto_hide(s, focused) {
        s.apply_panel(crate::panel_state::Event::FocusLost);
    }
}

/// Re-applies the exact client fit whenever the window system reports a content size of its
/// own: creation, a placement Rune carries out after its cached size, a DPI change or the
/// Print Screen band. Covers the turn in which a stale viewport would otherwise leave the
/// panel inflated (SIZE-01). `fit_client_size` is a no-op once the client is right, so this
/// settles in one sample and stops asking; it changes no state the view reads.
pub(super) fn panel_geometry(s: &mut State, geometry: WindowGeometry, _tx: &mut Tx) -> bool {
    apply_panel_scale(s, geometry.scale_factor);
    s.sync_panel_height();
    false
}

/// Applies the scale the window system really uses to the panel state.
///
/// Thumbnails are requested at `THUMB_EDGE_PT * scale` pixels so a 112 pt
/// thumbnail stays sharp at 175/200 %; `sync_thumbs` is idempotent while the
/// effective scale does not change. An invalid scale is ignored instead of
/// discarding the last real one.
pub(super) fn apply_panel_scale(s: &mut State, scale: f64) {
    if scale.is_finite() && scale > 0.0 {
        s.thumb_scale = scale as f32;
    }
    s.sync_thumbs();
}

/// Native visibility of the panel drives the keyboard policy: a show that
/// reaches the screen retries a pending `KeyboardRequested`, and a hide
/// restores `WS_EX_NOACTIVATE` (PANEL-I18N-01).
pub(super) fn panel_visibility(s: &mut State, visible: bool, _tx: &mut Tx) {
    let event = if visible {
        crate::panel_activation::ActivationEvent::Visible
    } else {
        crate::panel_activation::ActivationEvent::Hidden
    };
    let effect = s.panel_activation.apply(event);
    s.run_panel_activation_effect(effect);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// El panel oculto no retiene miniaturas decodificadas; al mostrarse otra
    /// vez la caché se vuelve a poblar desde el lote intacto.
    #[test]
    fn hiding_the_panel_trims_thumbs_and_showing_picks_them_up_again() {
        let mut state = State::default();
        for capture in crate::screenshots::sample_batch(3) {
            state.batch.complete(capture, true);
        }
        state.apply_panel(crate::panel_state::Event::ShowRequested(
            crate::panel_state::Reason::Tray,
        ));
        assert_eq!(state.thumbs.borrow().len(), 3);

        state.apply_panel(crate::panel_state::Event::HideRequested(
            crate::panel_state::Reason::CloseButton,
        ));
        assert_eq!(
            state.thumbs.borrow().len(),
            crate::panel_thumbs::COLD_BUDGET,
            "oculto no retiene RGBA de miniaturas"
        );
        assert_eq!(state.batch.len(), 3, "el lote no se toca");

        // Un evento del lote mientras está oculto no repuebla la caché.
        state.sync_thumbs();
        assert_eq!(state.thumbs.borrow().len(), 0);

        state.apply_panel(crate::panel_state::Event::ShowRequested(
            crate::panel_state::Reason::Tray,
        ));
        assert_eq!(
            state.thumbs.borrow().len(),
            3,
            "al mostrarse se vuelven a pedir bajo demanda"
        );
    }
}

pub(super) fn bottom_right_position(
    work_area: ((i32, i32), (u32, u32)),
    size_px: (i32, i32),
    scale: f64,
) -> (i32, i32) {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let margin = (f64::from(PANEL_EDGE_MARGIN) * scale).round() as i32;
    let inset = (f64::from(PANEL_EDGE_INSET) * scale).round() as i32;
    let ((x, y), (width, height)) = work_area;
    (
        x + width as i32 - size_px.0 - inset,
        y + height as i32 - size_px.1 - margin,
    )
}
