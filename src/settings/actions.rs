//! Acciones y comandos del panel de Ajustes.
//!
//! [`SettingsAction`] es el contrato con el anfitrión; los métodos de
//! [`Settings`] aplican el cambio de forma optimista, validan lo que es puro
//! de la UI y emiten la acción por el callback.

use super::model::{chord_is_printscreen, conflict_notice, same_chord, validate_recorded_hotkey};
use super::state::{HotkeyField, Notice, NoticeKind, PrintScreenConfirm, Settings};
use crate::preferences::{HistoryRetention, Language, Preferences, Theme};

/// Cambio pedido desde el panel. El anfitrión decide qué persiste y qué registra.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsAction {
    /// Elegir tema (`dark` por defecto, `light`, `system`).
    SetTheme(Theme),
    /// Elegir idioma (`es` / `en`).
    SetLanguage(Language),
    /// Registrar o quitar Capturador del inicio de sesión de Windows para este
    /// usuario. El anfitrión escribe solo `HKCU\...\Run\Capturador`, verifica la
    /// lectura posterior y revierte el estado visible si falla. Nunca se ejecuta
    /// al arrancar.
    SetStartup(bool),
    /// Ocultar el panel automáticamente. Solo se persiste; la app decide cuándo
    /// aplicarlo.
    SetAutoHidePanel(bool),
    /// Sonido al completar una captura. Solo se persiste; `sound.rs` lo
    /// reproduce una vez por captura (con debounce) si está activado.
    SetCaptureSound(bool),
    /// Guardar junto al PNG el original HDR de las próximas capturas.
    SetKeepHdrOriginal(bool),
    /// Asignar un atajo. `value` es texto opaco (canónico si lo capturó el panel).
    SetHotkey {
        /// Atajo afectado.
        field: HotkeyField,
        /// Valor nuevo, sin normalizar.
        value: String,
    },
    /// Volver a tema del sistema, español y atajos predeterminados. El panel exige
    /// dos pulsaciones antes de emitirlo.
    ResetDefaults,
    /// Volver a leer la lista del historial local.
    RefreshHistory,
    /// Mostrar el directorio del historial local.
    OpenHistoryFolder,
    /// Guardar los límites de retención. No borra nada: solo cambia la política
    /// que una vista previa + confirmación pueden usar.
    SetHistoryRetention(HistoryRetention),
    /// Calcular una vista previa de borrado para `ids` (nunca borra). Una lista
    /// vacía significa «usa la selección actual del anfitrión».
    PreviewHistoryDelete(Vec<u64>),
    /// Ejecutar la vista previa pendiente con confirmación explícita. Sin
    /// vista previa no hace nada.
    ConfirmHistoryCleanup,
    /// Escribir el ajuste de usuario de Impr Pant para que abra Capturador. El
    /// anfitrión escribe solo el ajuste del usuario actual, verifica la lectura
    /// posterior y avisa de que puede requerir cerrar sesión. Este panel no
    /// toca el registro.
    ///
    /// Se conserva como contrato del anfitrión: la tarjeta se reintrodujo en
    /// Ajustes (Atajo de captura / Impr Pant en Windows) y `ui.rs` la consume.
    UseCapturadorForPrintScreen,
    /// Deshacer el cambio de Impr Pant y devolver el valor anterior. El
    /// anfitrión decide si aún es posible y lo verifica.
    RevertPrintScreen,
    /// Usar Ctrl+Alt+X como atajo alternativo de captura cuando Impr Pant no
    /// se puede reasignar. El anfitrión decide cómo aplicarlo.
    UseAlternateCaptureShortcut,
    /// Volver a armar la comprobación de entrega de Impr Pant (15 s). Solo
    /// tiene sentido con el atajo registrado; el anfitrión lo decide.
    CheckPrintScreenDelivery,
    /// Reintentar la lectura del ajuste de Impr Pant o su comprobación de
    /// entrega tras un fallo o un tiempo agotado.
    RetryPrintScreen,
    /// Volver a tomar Impr Pant actualizando el valor previo al actual, tras
    /// detectar que otro cambió el ajuste.
    RetakePrintScreen,
    /// Descartar el respaldo de Impr Pant sin restaurar nada (respaldo
    /// incoherente o cambiado por otro). Es destructivo: pide confirmación.
    DiscardPrintScreenBackup,
    /// El usuario quiere cerrar el panel (Esc o petición del anfitrión).
    Close,
}

impl SettingsAction {
    /// Si la acción la resuelve el anfitrión sin tocar `preferences.json`.
    /// Estas acciones no pasan por [`Settings::sync`] ni [`Settings::reject`]:
    /// su resultado llega como un [`RuntimeStatus`] nuevo.
    pub fn is_runtime(&self) -> bool {
        matches!(
            self,
            Self::SetStartup(_)
                | Self::OpenHistoryFolder
                | Self::RefreshHistory
                | Self::PreviewHistoryDelete(_)
                | Self::ConfirmHistoryCleanup
                | Self::UseCapturadorForPrintScreen
                | Self::RevertPrintScreen
                | Self::UseAlternateCaptureShortcut
                | Self::CheckPrintScreenDelivery
                | Self::RetryPrintScreen
                | Self::RetakePrintScreen
                | Self::DiscardPrintScreenBackup
        )
    }
}

impl Settings {
    /// Empieza a esperar una combinación para `field`.
    pub fn begin_capture(&mut self, field: HotkeyField) {
        self.capture = Some(field);
        self.reset_armed = false;
        self.altgr_armed = None;
        self.notice = Some(Notice::info(format!(
            "Pulsa la combinación para «{}». Esc cancela.",
            field.label()
        )));
    }

    /// Deja de esperar la combinación.
    pub fn cancel_capture(&mut self) {
        self.altgr_armed = None;
        if self.capture.take().is_some() {
            self.notice = Some(Notice::info("Cambio de atajo cancelado."));
        }
    }

    /// Cierra el diálogo de confirmación sin emitir ninguna acción.
    pub fn cancel_printscreen_confirm(&mut self) {
        self.printscreen_confirm = None;
    }

    /// Fija un aviso arbitrario (p. ej. desde el anfitrión).
    pub fn set_notice(&mut self, kind: NoticeKind, text: impl Into<String>) {
        self.notice = Some(Notice {
            kind,
            text: text.into(),
        });
    }

    /// Aplica una acción de forma optimista y la entrega al anfitrión.
    ///
    /// Reglas puras de la UI:
    /// - `ResetDefaults` exige una segunda llamada (o `reset_armed`) para
    ///   emitirse; la primera solo arma la confirmación.
    /// - `SetHotkey` con valor vacío o solo espacios se rechaza sin emitir.
    /// - Duplicados internos no bloquean el cambio: se avisan, porque quien
    ///   puede registrar y revertir es la app.
    pub fn dispatch(&mut self, action: SettingsAction) {
        // Cambiar el ajuste de Impr Pant exige una segunda pulsación: la
        // primera solo arma el diálogo de confirmación y no escribe nada.
        if let Some(which) = match &action {
            SettingsAction::UseCapturadorForPrintScreen => Some(PrintScreenConfirm::Disable),
            SettingsAction::RevertPrintScreen => Some(PrintScreenConfirm::Restore),
            SettingsAction::DiscardPrintScreenBackup => Some(PrintScreenConfirm::Discard),
            _ => None,
        } {
            if self.printscreen_confirm != Some(which) {
                self.printscreen_confirm = Some(which);
                self.pending = None;
                self.notice = Some(Notice::info(match which {
                    PrintScreenConfirm::Disable => {
                        "Pulsa otra vez para confirmar que Capturador use Impr Pant."
                    }
                    PrintScreenConfirm::Restore => {
                        "Pulsa otra vez para confirmar la restauración de Impr Pant."
                    }
                    PrintScreenConfirm::Discard => {
                        "Pulsa otra vez para descartar el respaldo de Impr Pant."
                    }
                }));
                return;
            }
            self.printscreen_confirm = None;
        }
        if let SettingsAction::SetHotkey { field, value } = &action {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                self.notice = Some(Notice::warning(
                    "El atajo no puede quedar vacío; se conserva el anterior.",
                ));
                return;
            }
            if let Err(error) = validate_recorded_hotkey(trimmed) {
                self.notice = Some(Notice::warning(error));
                return;
            }
            // La alternativa solo choca con la captura si de verdad se
            // registrará junto a ella (captura = Impr Pant).
            if *field == HotkeyField::CaptureFallback
                && self.prefs.hotkeys.capture_uses_printscreen()
                && same_chord(trimmed, &self.prefs.hotkeys.capture)
            {
                self.notice = Some(Notice::warning(
                    "La alternativa no puede ser el mismo atajo que «Capturar».",
                ));
                return;
            }
            // AltGr es Ctrl+Alt: si la combinación escribe un carácter en la
            // distribución activa, no se acepta sin una segunda pulsación.
            let altgr = crate::hotkey_host::Chord::parse(trimmed)
                .ok()
                .filter(|chord| {
                    chord.modifiers
                        & (crate::hotkey_host::MOD_CONTROL | crate::hotkey_host::MOD_ALT)
                        == (crate::hotkey_host::MOD_CONTROL | crate::hotkey_host::MOD_ALT)
                })
                .and_then(|chord| {
                    (self.layout_probe)(chord.vk).map(|character| (chord, character))
                });
            if let Some((_, character)) = altgr {
                if self.altgr_armed.as_ref() != Some(&(*field, trimmed.to_string())) {
                    self.altgr_armed = Some((*field, trimmed.to_string()));
                    let lang = match self.prefs.language {
                        Language::Es => crate::settings_texts::Lang::Es,
                        Language::En => crate::settings_texts::Lang::En,
                    };
                    let warning = crate::settings_texts::detail("settings.printscreen.altgr", lang)
                        .unwrap_or(
                            "«{chord}» escribe «{char}» (AltGr = Ctrl+Alt); confirma otra vez.",
                        )
                        .replace("{chord}", trimmed)
                        .replace("{char}", &character.to_string());
                    self.notice = Some(Notice::warning(format!(
                        "{warning} Pulsa otra vez para usarla igualmente."
                    )));
                    return;
                }
            }
            self.altgr_armed = None;
            // Elegir Impr Pant como atajo de captura también toma el ajuste de
            // Windows: se confirma antes, igual que el botón de la tarjeta.
            if *field == HotkeyField::Capture && chord_is_printscreen(trimmed) {
                if self.printscreen_confirm != Some(PrintScreenConfirm::Disable) {
                    self.printscreen_confirm = Some(PrintScreenConfirm::Disable);
                    self.pending = None;
                    self.notice = Some(Notice::info(
                        "Pulsa otra vez para confirmar que Capturador use Impr Pant.",
                    ));
                    return;
                }
                self.printscreen_confirm = None;
            } else {
                // Otro atajo deja sin sentido una confirmación de Impr Pant.
                self.printscreen_confirm = None;
            }
        }

        if let SettingsAction::SetHistoryRetention(retention) = &action
            && *retention == self.prefs.history_retention
        {
            return;
        }

        if action.is_runtime() {
            // El anfitrión resuelve estas acciones fuera de `preferences.json`;
            // su resultado llega con `set_status`, no con `sync`/`reject`.
            if self.reset_armed {
                self.notice = None;
            }
            self.reset_armed = false;
            self.capture = None;
            self.pending = None;
            (self.on_action)(action);
            return;
        }

        if matches!(&action, SettingsAction::ResetDefaults) && !self.reset_armed {
            self.reset_armed = true;
            self.notice = Some(Notice::info(
                "Restablecer valores: confirma con otra pulsación o Enter.",
            ));
            return;
        }

        self.reset_armed = false;
        self.capture = None;

        match &action {
            SettingsAction::SetTheme(theme) => self.prefs.theme = *theme,
            SettingsAction::SetLanguage(language) => self.prefs.language = *language,
            SettingsAction::SetAutoHidePanel(on) => self.prefs.auto_hide_panel = *on,
            SettingsAction::SetCaptureSound(on) => self.prefs.capture_sound = *on,
            SettingsAction::SetKeepHdrOriginal(on) => self.prefs.keep_hdr_original = *on,
            SettingsAction::SetHotkey { field, value } => {
                field.set(&mut self.prefs.hotkeys, value.clone());
            }
            SettingsAction::SetHistoryRetention(retention) => {
                self.prefs.history_retention = *retention;
            }
            SettingsAction::ResetDefaults => {
                self.prefs = self.prefs.reset_user_defaults_preserving_printscreen();
            }
            SettingsAction::SetStartup(_)
            | SettingsAction::OpenHistoryFolder
            | SettingsAction::RefreshHistory
            | SettingsAction::PreviewHistoryDelete(_)
            | SettingsAction::ConfirmHistoryCleanup
            | SettingsAction::UseCapturadorForPrintScreen
            | SettingsAction::RevertPrintScreen
            | SettingsAction::UseAlternateCaptureShortcut
            | SettingsAction::CheckPrintScreenDelivery
            | SettingsAction::RetryPrintScreen
            | SettingsAction::RetakePrintScreen
            | SettingsAction::DiscardPrintScreenBackup => {}
            SettingsAction::Close => {}
        }

        self.notice = match &action {
            SettingsAction::ResetDefaults => Some(Notice::info(
                "Valores predeterminados restablecidos: tema del sistema, español y atajos originales.",
            )),
            SettingsAction::Close => self.notice.take(),
            _ => conflict_notice(&self.prefs),
        };

        self.pending = Some(action.clone());
        (self.on_action)(action);
    }

    /// El anfitrión confirma: `prefs` pasa a ser la copia confirmada y se
    /// limpian el pendiente y la captura en curso.
    pub fn sync(&mut self, prefs: Preferences) {
        self.confirmed = prefs.clone();
        self.prefs = prefs;
        self.pending = None;
        self.capture = None;
        self.reset_armed = false;
        self.altgr_armed = None;
        self.notice = conflict_notice(&self.prefs);
    }

    /// El anfitrión rechaza el último cambio: se vuelve a la copia confirmada
    /// (por ejemplo, porque Windows no pudo registrar el atajo).
    pub fn reject(&mut self, message: impl Into<String>) {
        self.prefs = self.confirmed.clone();
        self.pending = None;
        self.capture = None;
        self.reset_armed = false;
        self.altgr_armed = None;
        self.notice = Some(Notice::error(message));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::{Hotkeys, Language, Preferences, Theme};
    use crate::settings::Section;
    use crate::settings::test_support::recorder;
    use std::sync::Arc;

    #[test]
    fn actions_apply_optimistically_and_notify_the_host() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);

        settings.dispatch(SettingsAction::SetTheme(Theme::Light));
        assert_eq!(settings.preferences().theme, Theme::Light);
        assert_eq!(
            settings.pending(),
            Some(&SettingsAction::SetTheme(Theme::Light))
        );
        assert!(!settings.is_dark(true), "claro gana al sistema oscuro");
        settings.dispatch(SettingsAction::SetLanguage(Language::En));
        settings.dispatch(SettingsAction::SetAutoHidePanel(true));
        assert_eq!(settings.preferences().language, Language::En);
        assert!(settings.preferences().auto_hide_panel);

        assert_eq!(log.lock().unwrap().len(), 3);
    }

    /// Los cuatro campos de retención se aplican de forma optimista y emiten
    /// UNA acción por cambio; la vista declarativa es la que pinta las filas.
    #[test]
    fn retention_actions_dispatch_one_action_per_change() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);

        let mut retention = settings.preferences().history_retention;
        retention.max_age_days = Some(90);
        settings.dispatch(SettingsAction::SetHistoryRetention(retention));
        assert_eq!(
            settings.preferences().history_retention.max_age_days,
            Some(90)
        );
        assert!(matches!(
            settings.pending(),
            Some(SettingsAction::SetHistoryRetention(value)) if value.max_age_days == Some(90)
        ));
        assert_eq!(log.lock().unwrap().len(), 1);

        retention.max_entries = Some(500);
        settings.dispatch(SettingsAction::SetHistoryRetention(retention));
        assert_eq!(
            settings.preferences().history_retention.max_entries,
            Some(500)
        );
        assert_eq!(log.lock().unwrap().len(), 2);

        let current = settings.preferences().clone();
        settings.sync(current);
        retention.max_total_mb = Some(2048);
        settings.dispatch(SettingsAction::SetHistoryRetention(retention));
        assert_eq!(
            settings.preferences().history_retention.max_total_mb,
            Some(2048)
        );
        assert_eq!(log.lock().unwrap().len(), 3);
    }

    #[test]
    fn empty_hotkey_is_rejected_without_emitting() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        let before = settings.preferences().hotkeys.clone();

        settings.dispatch(SettingsAction::SetHotkey {
            field: HotkeyField::Capture,
            value: "   ".into(),
        });

        assert_eq!(settings.preferences().hotkeys, before);
        assert!(log.lock().unwrap().is_empty());
        assert_eq!(
            settings.notice().map(|notice| notice.kind),
            Some(NoticeKind::Warning)
        );
    }

    #[test]
    fn duplicate_hotkeys_are_reported_but_applied() {
        let (on_action, _log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);

        settings.dispatch(SettingsAction::SetHotkey {
            field: HotkeyField::Capture,
            value: "ctrl+impr pant".into(),
        });

        assert_eq!(
            settings.preferences().hotkeys.capture,
            "ctrl+impr pant",
            "el panel no bloquea: quien registra y revierte es la app"
        );
        let conflicts = settings.conflicts();
        assert_eq!(conflicts.len(), 1);
        let notice = settings.notice().expect("aviso de conflicto");
        assert_eq!(notice.kind, NoticeKind::Warning);
        assert!(notice.text.contains("Capturar"));
        assert!(notice.text.contains("Iniciar o capturar en sesión"));
    }

    #[test]
    fn reset_defaults_needs_two_presses_and_disarms_on_navigation() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(
            Preferences {
                theme: Theme::Light,
                language: Language::En,
                ..Preferences::default()
            },
            on_action,
        );

        settings.dispatch(SettingsAction::ResetDefaults);
        assert_eq!(settings.preferences().theme, Theme::Light);
        assert!(log.lock().unwrap().is_empty());
        assert_eq!(
            settings.notice().map(|notice| notice.kind),
            Some(NoticeKind::Info)
        );

        settings.select(Section::Apariencia);
        assert_eq!(
            settings.preferences().theme,
            Theme::Light,
            "cambiar de apartado desarma la confirmación"
        );
        assert!(log.lock().unwrap().is_empty());

        settings.dispatch(SettingsAction::ResetDefaults);
        settings.dispatch(SettingsAction::ResetDefaults);
        assert_eq!(settings.preferences().theme, Theme::System);
        assert_eq!(settings.preferences().language, Language::Es);
        assert_eq!(
            log.lock().unwrap().last(),
            Some(&SettingsAction::ResetDefaults)
        );
    }

    #[test]
    fn reset_defaults_preserves_printscreen_backup_and_restores_capture_and_fallback() {
        use crate::preferences::{PrintScreenChange, PrintScreenOrigin};

        let (on_action, _log) = recorder();
        let preferences = Preferences {
            language: Language::En,
            theme: Theme::Dark,
            hotkeys: Hotkeys {
                capture: "Ctrl+Alt+C".into(),
                capture_fallback: "Ctrl+Alt+X".into(),
                session_toggle: "Ctrl+F9".into(),
                session_finish: "Ctrl+F10".into(),
                save_batch: "Ctrl+F11".into(),
            },
            printscreen_previous: Some(1),
            printscreen_was_present: true,
            printscreen_backup_active: true,
            printscreen_written_value: Some(0),
            printscreen_origin: Some(PrintScreenOrigin::Installer),
            printscreen_changed_at: Some(1_700_000_000),
            printscreen_last_change: Some(PrintScreenChange::Applied),
            ..Preferences::default()
        };
        let mut settings = Settings::with_preferences(preferences, on_action);

        settings.dispatch(SettingsAction::ResetDefaults);
        settings.dispatch(SettingsAction::ResetDefaults);

        let reset = settings.preferences();
        assert_eq!(reset.language, Language::Es);
        assert_eq!(reset.theme, Theme::System);
        assert_eq!(reset.hotkeys, Hotkeys::default());
        assert_eq!(reset.hotkeys.capture, "Impr Pant");
        assert_eq!(reset.hotkeys.capture_fallback, "Ctrl+Alt+C");
        assert_eq!(reset.printscreen_previous, Some(1));
        assert!(reset.printscreen_was_present);
        assert!(reset.printscreen_backup_active);
        assert_eq!(reset.printscreen_written_value, Some(0));
        assert_eq!(reset.printscreen_origin, Some(PrintScreenOrigin::Installer));
        assert_eq!(reset.printscreen_changed_at, Some(1_700_000_000));
        assert_eq!(
            reset.printscreen_last_change,
            Some(PrintScreenChange::Applied)
        );
    }

    #[test]
    fn sync_confirms_and_reject_reverts() {
        let (on_action, _log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);

        let confirmed = Preferences {
            theme: Theme::System,
            ..Preferences::default()
        };
        settings.dispatch(SettingsAction::SetTheme(Theme::Light));
        settings.sync(confirmed.clone());
        assert_eq!(settings.confirmed(), &confirmed);
        assert_eq!(settings.preferences(), &confirmed);
        assert!(settings.pending().is_none());

        settings.dispatch(SettingsAction::SetTheme(Theme::Dark));
        settings.reject("Windows no pudo registrar el atajo");
        assert_eq!(settings.preferences(), &confirmed);
        assert_eq!(
            settings.notice().map(|notice| notice.kind),
            Some(NoticeKind::Error)
        );
        assert_eq!(
            settings.notice().map(|notice| notice.text.as_str()),
            Some("Windows no pudo registrar el atajo")
        );
    }

    #[test]
    fn runtime_actions_are_forwarded_without_touching_preferences() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        let before = settings.preferences().clone();

        for action in [
            SettingsAction::OpenHistoryFolder,
            SettingsAction::RefreshHistory,
            SettingsAction::PreviewHistoryDelete(vec![3, 5]),
            SettingsAction::ConfirmHistoryCleanup,
        ] {
            assert!(action.is_runtime());
            settings.dispatch(action);
        }

        assert_eq!(settings.preferences(), &before);
        assert!(settings.pending().is_none());
        assert_eq!(log.lock().unwrap().len(), 4);
    }

    /// El interruptor de este panel legacy tenía el orden de hijos invertido
    /// (knob primero con on=true, a la izquierda). La prueba fija el orden
    /// correcto: knob al final cuando está activo, primero cuando no, sin
    /// tocar colores ni lógica.

    #[test]
    fn printscreen_change_needs_confirmation_before_emitting() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);

        settings.dispatch(SettingsAction::UseCapturadorForPrintScreen);
        assert!(log.lock().unwrap().is_empty(), "armar no emite");
        assert_eq!(
            settings.printscreen_confirm(),
            Some(PrintScreenConfirm::Disable)
        );
        assert!(settings.pending().is_none(), "armar no deja pendiente");

        settings.cancel_printscreen_confirm();
        assert_eq!(settings.printscreen_confirm(), None);

        settings.dispatch(SettingsAction::UseCapturadorForPrintScreen);
        settings.dispatch(SettingsAction::UseCapturadorForPrintScreen);
        assert_eq!(
            log.lock().unwrap().as_slice(),
            &[SettingsAction::UseCapturadorForPrintScreen],
            "la segunda pulsación emite una sola acción"
        );
        assert_eq!(settings.printscreen_confirm(), None);
    }

    #[test]
    fn printscreen_actions_stay_runtime_and_do_not_touch_preferences() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        settings.select(Section::Capturas);

        // Las acciones siguen siendo de runtime y no tocan preferencias.
        let before = settings.preferences().clone();
        for action in [
            SettingsAction::UseCapturadorForPrintScreen,
            SettingsAction::RevertPrintScreen,
            SettingsAction::UseAlternateCaptureShortcut,
        ] {
            assert!(action.is_runtime());
        }

        // Cambiar Impr Pant exige confirmación: armar no emite, cancelar no
        // emite y la segunda pulsación emite exactamente una vez.
        settings.dispatch(SettingsAction::UseCapturadorForPrintScreen);
        assert_eq!(
            settings.printscreen_confirm(),
            Some(PrintScreenConfirm::Disable),
            "la primera pulsación arma el diálogo"
        );
        assert!(log.lock().unwrap().is_empty(), "armar no emite");
        settings.cancel_printscreen_confirm();
        assert_eq!(settings.printscreen_confirm(), None);
        assert!(log.lock().unwrap().is_empty(), "cancelar no emite");
        settings.dispatch(SettingsAction::UseCapturadorForPrintScreen);
        settings.dispatch(SettingsAction::UseCapturadorForPrintScreen);
        assert_eq!(settings.printscreen_confirm(), None);

        // Revertir sigue el mismo flujo de doble pulsación.
        settings.dispatch(SettingsAction::RevertPrintScreen);
        assert_eq!(
            settings.printscreen_confirm(),
            Some(PrintScreenConfirm::Restore)
        );
        assert_eq!(log.lock().unwrap().len(), 1, "armar la reversión no emite");
        settings.dispatch(SettingsAction::RevertPrintScreen);

        // La alternativa no pide confirmación.
        settings.dispatch(SettingsAction::UseAlternateCaptureShortcut);

        assert_eq!(settings.preferences(), &before);
        assert!(settings.pending().is_none());
        assert_eq!(
            log.lock().unwrap().as_slice(),
            &[
                SettingsAction::UseCapturadorForPrintScreen,
                SettingsAction::RevertPrintScreen,
                SettingsAction::UseAlternateCaptureShortcut,
            ]
        );
    }

    #[test]
    fn choosing_print_screen_as_capture_needs_a_second_press() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(
            Preferences {
                hotkeys: Hotkeys {
                    capture: "Ctrl+Alt+C".into(),
                    ..Hotkeys::default()
                },
                ..Preferences::default()
            },
            on_action,
        );
        settings.set_layout_probe(Arc::new(|_| None));
        let action = SettingsAction::SetHotkey {
            field: HotkeyField::Capture,
            value: "Impr Pant".into(),
        };
        settings.dispatch(action.clone());
        assert_eq!(settings.preferences().hotkeys.capture, "Ctrl+Alt+C");
        assert_eq!(
            settings.printscreen_confirm(),
            Some(PrintScreenConfirm::Disable)
        );
        assert!(log.lock().unwrap().is_empty(), "la primera solo arma");
        settings.dispatch(action);
        assert_eq!(settings.preferences().hotkeys.capture, "Impr Pant");
        assert_eq!(settings.printscreen_confirm(), None);
        assert_eq!(log.lock().unwrap().len(), 1);
    }

    #[test]
    fn altgr_character_needs_an_explicit_second_press() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        // Tabla inyectada: no se simula entrada ni se depende del teclado real.
        settings.set_layout_probe(Arc::new(|vk| (vk == u16::from(b'E')).then_some('€')));
        let action = SettingsAction::SetHotkey {
            field: HotkeyField::CaptureFallback,
            value: "Ctrl+Alt+E".into(),
        };
        settings.dispatch(action.clone());
        assert_eq!(
            settings.preferences().hotkeys.capture_fallback,
            "Ctrl+Alt+C",
            "Ctrl+Alt+E escribe € y no se acepta a la primera"
        );
        let notice = settings.notice().expect("aviso de AltGr");
        assert_eq!(notice.kind, NoticeKind::Warning);
        assert!(notice.text.contains('€'));
        assert!(log.lock().unwrap().is_empty());
        settings.dispatch(action);
        assert_eq!(
            settings.preferences().hotkeys.capture_fallback,
            "Ctrl+Alt+E"
        );
        assert_eq!(log.lock().unwrap().len(), 1);
    }

    #[test]
    fn discarding_the_backup_needs_a_second_press() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        settings.dispatch(SettingsAction::DiscardPrintScreenBackup);
        assert_eq!(
            settings.printscreen_confirm(),
            Some(PrintScreenConfirm::Discard)
        );
        assert!(log.lock().unwrap().is_empty());
        settings.dispatch(SettingsAction::DiscardPrintScreenBackup);
        assert_eq!(settings.printscreen_confirm(), None);
        assert_eq!(
            log.lock().unwrap().as_slice(),
            &[SettingsAction::DiscardPrintScreenBackup]
        );
    }
}
