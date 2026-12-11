//! Puente entre el panel y la ventana de Ajustes, y guardado de preferencias.
//!
//! La lógica vive aquí desde el refactor de `ui.rs`; F3 añade la transacción de
//! Impr Pant cuando Ajustes cambia el atajo de captura.

use super::*;

impl State {
    pub fn is_dark(&self, system_dark: bool) -> bool {
        settings::resolve_theme_for(self.preferences.theme, system_dark).dark()
    }
    pub fn open_settings(&mut self) {
        self.refresh_printscreen();
        self.sync_settings_status();
        self.apply_panel(crate::panel_state::Event::SettingsOpened);
        if let Some(settings) = &self.settings {
            settings.open();
        }
    }
    /// Snapshot of what the settings window may show or disable. It is a
    /// best-effort copy: every action is re-validated here on the panel.
    pub(super) fn runtime_status(&self) -> settings::RuntimeStatus {
        let startup = crate::startup::status();
        let startup_enabled = startup.is_enabled();
        settings::RuntimeStatus {
            history_entries: self.history_entries.len(),
            history_selected_ids: self.history_selected.iter().copied().collect(),
            history_notice: self.history_notice.clone(),
            history_has_preview: self.history_preview.is_some(),
            hotkey_status: self.shortcut_status(),
            busy: self.busy,
            startup_enabled,
            printscreen_status: self.printscreen_status_label(),
            printscreen_summary: self
                .printscreen
                .as_ref()
                .map(printscreen::SnippingState::summary),
            printscreen_needs_fix: self.printscreen_needs_fix(),
            printscreen_can_revert: self.printscreen_can_revert(),
            printscreen_notice: self.printscreen_notice.clone(),
            // Solo se publica la alternativa si su registro real existe.
            alternate_capture: self.alternate_capture().is_some(),
            printscreen_previous: self.preferences.printscreen_previous,
            printscreen_was_present: self.preferences.printscreen_was_present,
            printscreen_written: self.preferences.printscreen_written_value,
            printscreen_current: self.printscreen_current,
            printscreen_origin: self.preferences.printscreen_origin,
            printscreen_mismatch: self.printscreen_mismatch,
            printscreen_backup_incomplete: self.printscreen_backup_incomplete(),
            printscreen_delivery: self.printscreen_delivery,
            printscreen_registration_failed: self.capture_registration_failed(),
            ..settings::RuntimeStatus::default()
        }
    }
    /// Pushes the current history state to the settings window, if it
    /// exists. Nested `AppHandle::update` calls are queued, not blocking.
    pub(super) fn sync_settings_status(&self) {
        let Some(settings) = &self.settings else {
            return;
        };
        let status = self.runtime_status();
        let policy_blocked = self.printscreen_policy_blocked();
        settings.update(move |s, _| {
            s.set_status(status);
            s.set_printscreen_policy_blocked(policy_blocked);
        });
    }
    pub(super) fn save_preferences(&mut self) -> Result<(), String> {
        let Some(path) = self.prefs_path.as_ref() else {
            return Err("No se pudo determinar la ruta de preferencias.".into());
        };
        preferences::save(path, &self.preferences).map_err(|error| error.to_string())?;
        // El panel y Ajustes comparten documento: publicar aquí lo recién
        // guardado evita que un guardado posterior de Ajustes, hecho sobre su
        // copia, borre cambios del panel (p. ej. el respaldo de Impr Pant).
        self.publish_shared_preferences();
        if let Some(settings) = &self.settings {
            let prefs = self.preferences.clone();
            settings.update(move |s, _| s.sync(prefs));
        }
        Ok(())
    }
    /// Copies the panel's preferences into the document shared with Settings.
    pub(super) fn publish_shared_preferences(&self) {
        if let Some(shared) = &self.shared_preferences
            && let Ok(mut guard) = shared.lock()
        {
            *guard = self.preferences.clone();
        }
    }
}

pub(super) fn apply_settings_action(prefs: &mut Preferences, action: &settings::SettingsAction) {
    use settings::SettingsAction as Action;
    match action {
        Action::SetTheme(theme) => prefs.theme = *theme,
        Action::SetLanguage(language) => prefs.language = *language,
        Action::SetAutoHidePanel(on) => prefs.auto_hide_panel = *on,
        Action::SetCaptureSound(on) => prefs.capture_sound = *on,
        Action::SetHistoryRetention(retention) => prefs.history_retention = *retention,
        Action::SetHotkey { field, value } => match field {
            settings::HotkeyField::Capture => prefs.hotkeys.capture = value.clone(),
            settings::HotkeyField::SessionToggle => prefs.hotkeys.session_toggle = value.clone(),
            settings::HotkeyField::SessionFinish => prefs.hotkeys.session_finish = value.clone(),
            settings::HotkeyField::SaveBatch => prefs.hotkeys.save_batch = value.clone(),
            settings::HotkeyField::CaptureFallback => {
                prefs.hotkeys.capture_fallback = value.clone()
            }
        },
        Action::ResetDefaults => {
            *prefs = prefs.reset_user_defaults_preserving_printscreen();
        }
        Action::SetStartup(_)
        | Action::RefreshHistory
        | Action::PreviewHistoryDelete(_)
        | Action::ConfirmHistoryCleanup
        | Action::UseCapturadorForPrintScreen
        | Action::RevertPrintScreen
        | Action::UseAlternateCaptureShortcut => {}
        Action::Close => {}
        #[allow(unreachable_patterns)]
        _ => {}
    }
}

fn handle_runtime_settings_action(
    action: &settings::SettingsAction,
    panel_handle: &AppHandle<State>,
) -> bool {
    match action {
        settings::SettingsAction::RefreshHistory => {
            panel_handle.update(|s, _| s.refresh_history());
            true
        }
        settings::SettingsAction::PreviewHistoryDelete(ids) => {
            let ids = ids.clone();
            panel_handle.update(move |s, _| {
                if !ids.is_empty() {
                    s.history_selected = ids.iter().copied().collect();
                }
                s.preview_history_delete();
            });
            true
        }
        settings::SettingsAction::ConfirmHistoryCleanup => {
            panel_handle.update(|s, _| s.confirm_history_cleanup());
            true
        }
        settings::SettingsAction::SetStartup(enabled) => {
            let enabled = *enabled;
            panel_handle.update(move |s, _| {
                s.message = match crate::startup::set_enabled(enabled) {
                    Ok(true) => {
                        "Inicio con Windows activado para este usuario (HKCU\\...\\Run).".into()
                    }
                    Ok(false) => "Inicio con Windows desactivado para este usuario.".into(),
                    Err(error) => format!("No se pudo cambiar el inicio con Windows: {error}"),
                };
                s.sync_settings_status();
            });
            true
        }
        settings::SettingsAction::UseCapturadorForPrintScreen => {
            panel_handle.update(|s, _| s.use_capturador_for_printscreen());
            true
        }
        settings::SettingsAction::RevertPrintScreen => {
            panel_handle.update(|s, _| s.revert_printscreen_setting());
            true
        }
        settings::SettingsAction::UseAlternateCaptureShortcut => {
            panel_handle.update(|s, _| s.use_alternate_capture_shortcut());
            true
        }
        settings::SettingsAction::CheckPrintScreenDelivery => {
            panel_handle.update(|s, _| s.check_printscreen_delivery());
            true
        }
        settings::SettingsAction::RetryPrintScreen => {
            panel_handle.update(|s, _| s.retry_printscreen());
            true
        }
        settings::SettingsAction::RetakePrintScreen => {
            panel_handle.update(|s, _| s.retake_printscreen());
            true
        }
        settings::SettingsAction::DiscardPrintScreenBackup => {
            panel_handle.update(|s, _| s.discard_printscreen_backup());
            true
        }
        _ => false,
    }
}

/// Sondea `value` registrando y soltando un id temporal en el panel.
///
/// Es la comprobación de §3.7: un `FALSE` de Windows es fallo y 1409 se
/// informa como ocupado antes de aceptar el atajo. No se usa para Impr Pant sin
/// modificadores (va a su hilo) ni para combinaciones ya vivas (una permutación
/// la decide el plan atómico).
fn probe_hotkey_in_panel(handle: &AppHandle<State>, value: &str) -> Result<(), String> {
    probe_hotkey(value, |candidate| {
        let shortcut = parse_hotkey(candidate)?;
        let id = handle
            .register_shortcut(shortcut, |_: &mut State, _: &mut Tx| {})
            .map_err(|error| registration_error(candidate, error))?;
        let _ = handle.unregister_shortcut(id);
        Ok(())
    })
}

pub(super) fn settings_callback(
    settings_handle: AppHandle<settings::Settings>,
    panel_handle: AppHandle<State>,
    shared: Arc<Mutex<Preferences>>,
    path: Option<PathBuf>,
    live_hotkeys: Arc<Mutex<LiveHotkeys>>,
) -> settings::OnAction {
    Arc::new(move |action| {
        if matches!(&action, settings::SettingsAction::Close) {
            settings_handle.hide();
            return;
        }
        // Sonda antes de aceptar un atajo nuevo: id temporal, sin dejar nada
        // registrado. Las combinaciones ya vivas se saltan porque una
        // permutación la resuelve el plan atómico.
        if let settings::SettingsAction::SetHotkey { field, value } = &action {
            let (already_live, matters_now) = match shared.lock() {
                Ok(guard) => (
                    hotkey_values(&guard)
                        .iter()
                        .any(|current| same_chord(current, value))
                        || same_chord(&guard.hotkeys.capture_fallback, value),
                    // La alternativa solo se registra mientras la captura es
                    // Impr Pant: fuera de ese caso no hace falta que esté libre.
                    *field != settings::HotkeyField::CaptureFallback
                        || guard.hotkeys.capture_uses_printscreen(),
                ),
                Err(_) => return,
            };
            if matters_now
                && !already_live
                && let Err(error) = probe_hotkey_in_panel(&panel_handle, value)
            {
                let message = format!("No se pudo usar «{value}»: {error}");
                let settings = settings_handle.clone();
                // Nunca `update` dentro del callback (reentrada): se avisa
                // desde un hilo, igual que el resto del puente.
                let _ = thread::Builder::new()
                    .name("capturador-hotkey-probe".into())
                    .spawn(move || settings.update(move |s, _| s.reject(message)));
                return;
            }
        }
        if handle_runtime_settings_action(&action, &panel_handle) {
            return;
        }
        let (before, updated) = {
            let Ok(mut guard) = shared.lock() else {
                return;
            };
            let before = guard.clone();
            apply_settings_action(&mut guard, &action);
            (before, guard.clone())
        };
        let indices = match &action {
            settings::SettingsAction::SetHotkey { field, .. } => {
                hotkey_field_index(*field).into_iter().collect()
            }
            settings::SettingsAction::ResetDefaults => (0..ACTION_COUNT).collect(),
            _ => Vec::new(),
        };
        // La alternativa de captura no ocupa ranura fija: si cambia, se
        // re-sincroniza su registro vivo tras aplicar las preferencias.
        let fallback_change = matches!(
            &action,
            settings::SettingsAction::SetHotkey {
                field: settings::HotkeyField::CaptureFallback,
                ..
            }
        );
        let mut registration = if indices.is_empty() {
            Ok(())
        } else {
            reregister_hotkeys(&panel_handle, &live_hotkeys, &before, &updated, &indices)
        };
        let mut final_prefs = updated.clone();
        if registration.is_ok() {
            let save = match path.as_ref() {
                Some(path) => preferences::save(path, &updated)
                    .map_err(|error| format!("No se pudo guardar: {error}")),
                None => Err("No se pudo determinar la ruta de preferencias.".into()),
            };
            if let Err(error) = save {
                if !indices.is_empty() {
                    let _ = reregister_hotkeys(
                        &panel_handle,
                        &live_hotkeys,
                        &updated,
                        &before,
                        &indices,
                    );
                }
                final_prefs = before.clone();
                registration = Err(error);
            }
        }
        if registration.is_err()
            && let Ok(mut guard) = shared.lock()
        {
            *guard = before.clone();
        }
        let worker_settings = settings_handle.clone();
        let panel = panel_handle.clone();
        let revert = before.clone();
        // Cambiar el atajo de captura arrastra el ajuste de Impr Pant (§4.7):
        // se resuelve en el panel, que tiene el registro vivo y los avisos.
        let capture_before = before.hotkeys.capture.clone();
        let was_capture_change = matches!(
            &action,
            settings::SettingsAction::SetHotkey {
                field: settings::HotkeyField::Capture,
                ..
            }
        );
        let worker = thread::Builder::new()
            .name("capturador-preferences".into())
            .spawn(move || match registration {
                Ok(()) => {
                    let for_settings = final_prefs.clone();
                    let for_panel = final_prefs;
                    worker_settings.update(move |s, _| s.sync(for_settings.clone()));
                    panel.update(move |s, _| {
                        s.preferences = for_panel;
                        // Dirección inversa: lo que Ajustes acaba de guardar
                        // queda también en la copia compartida del panel.
                        s.publish_shared_preferences();
                        for index in indices {
                            s.shortcuts[index] = Registration::Accepted;
                        }
                        s.sync_hud();
                        if was_capture_change {
                            s.finish_capture_hotkey_change(capture_before);
                        } else if fallback_change {
                            s.sync_alternate_capture();
                        }
                    });
                }
                Err(error) => {
                    let for_settings = error.clone();
                    let for_panel = error;
                    worker_settings.update(move |s, _| {
                        s.reject(format!("No se pudo aplicar: {for_settings}"))
                    });
                    panel.update(move |s, _| {
                        s.preferences = revert;
                        // La reversión puede fallar: la fila del atajo no debe
                        // seguir diciendo «aceptado» si ya no está registrado.
                        s.sync_registrations_from_live(&indices, Some(&for_panel));
                        s.message = format!("No se pudo aplicar: {for_panel}");
                        s.sync_hud();
                    });
                }
            });
        if let Err(error) = worker {
            eprintln!("No se pudo actualizar el panel de ajustes: {error}");
        }
    })
}
