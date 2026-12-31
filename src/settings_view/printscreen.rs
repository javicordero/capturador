//! Tarjeta de Impr Pant en Windows: estado, entrega, respaldo y acciones.
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use super::texts::{base_row, button_label, card, ui_label};
use super::*;
use crate::settings::{
    PrintScreenConfirm, PrintScreenDelivery, PrintScreenPhase, RuntimeStatus, Settings,
    SettingsAction,
};
use crate::settings_texts;
use rune_settings::Tone;
use std::borrow::Cow;

pub(super) fn printscreen_status_text(state: &SettingsViewState, status: &RuntimeStatus) -> String {
    use crate::printscreen::Summary;
    match status.printscreen_summary {
        Some(Summary::Snipping) => ui_label(
            state,
            "settings.printscreen.status.snipping",
            "Impr Pant abre Recortes",
        ),
        Some(Summary::Capturador) => ui_label(
            state,
            "settings.printscreen.status.capturador",
            "Impr Pant es de Capturador",
        ),
        Some(Summary::Undefined) => ui_label(
            state,
            "settings.printscreen.status.undefined",
            "Sin definir (usa Recortes)",
        ),
        Some(Summary::Unreadable) => {
            let raw = status.printscreen_status.trim();
            if raw.is_empty() {
                ui_label(
                    state,
                    "settings.printscreen.status.unreadable",
                    "No se pudo leer",
                )
            } else {
                raw.to_string()
            }
        }
        None => ui_label(
            state,
            "settings.printscreen.status.unknown",
            "Sin consultar",
        ),
    }
}

pub(super) fn printscreen_delivery_text(
    state: &SettingsViewState,
    status: &RuntimeStatus,
    using_printscreen: bool,
) -> String {
    if !using_printscreen {
        return ui_label(
            state,
            "settings.printscreen.delivery.not_applicable",
            "El atajo no es Impr Pant",
        );
    }
    if status.printscreen_registration_failed {
        return ui_label(
            state,
            "settings.printscreen.delivery.unregistered",
            "Atajo no registrado",
        );
    }
    match status.printscreen_delivery {
        PrintScreenDelivery::Unknown => ui_label(
            state,
            "settings.printscreen.delivery.unverified",
            "Registro aceptado; sin verificar",
        ),
        PrintScreenDelivery::Waiting => ui_label(
            state,
            "settings.printscreen.delivery.press",
            "Esperando la tecla (15 s)",
        ),
        PrintScreenDelivery::Verified => ui_label(
            state,
            "settings.printscreen.delivery.verified",
            "Entrega verificada",
        ),
        PrintScreenDelivery::Timeout => ui_label(
            state,
            "settings.printscreen.delivery.timeout",
            "No verificada en 15 s",
        ),
    }
}

pub(super) fn origin_text(state: &SettingsViewState, status: &RuntimeStatus) -> String {
    use crate::preferences::PrintScreenOrigin;
    let key = match status.printscreen_origin {
        Some(PrintScreenOrigin::Installer) => "settings.printscreen.origin.installer",
        Some(PrintScreenOrigin::AppStartup | PrintScreenOrigin::AppSettings) => {
            "settings.printscreen.origin.app"
        }
        Some(PrintScreenOrigin::LegacyInstaller) => "settings.printscreen.origin.legacy_installer",
        Some(PrintScreenOrigin::LegacyPreferences) => {
            "settings.printscreen.origin.legacy_preferences"
        }
        None => "settings.printscreen.origin.unknown",
    };
    ui_label(state, key, "origen desconocido")
}

pub(super) fn printscreen_backup_text(state: &SettingsViewState, status: &RuntimeStatus) -> String {
    if !status.printscreen_can_revert {
        return ui_label(state, "settings.printscreen.backup.none", "Sin respaldo");
    }
    if status.printscreen_backup_incomplete {
        return ui_label(
            state,
            "settings.printscreen.backup.incomplete",
            "Respaldo incompleto",
        );
    }
    let origin = origin_text(state, status);
    if status.printscreen_was_present {
        let Some(previous) = status.printscreen_previous else {
            return ui_label(
                state,
                "settings.printscreen.backup.incomplete",
                "Respaldo incompleto",
            );
        };
        format!(
            "{} · {origin}",
            ui_label(
                state,
                "settings.printscreen.backup.present",
                "Valor anterior: {value}"
            )
            .replace("{value}", &previous.to_string())
        )
    } else {
        format!(
            "{} · {origin}",
            ui_label(
                state,
                "settings.printscreen.backup.absent",
                "No existía antes"
            )
        )
    }
}

pub(super) fn printscreen_card(s: &Settings, state: &SettingsViewState) -> Card {
    let status = s.status();
    let phase = s.printscreen_phase();
    let blocked = phase == PrintScreenPhase::Blocked || s.printscreen_policy_blocked();
    let using_printscreen = s.preferences().hotkeys.capture_uses_printscreen();
    let confirm = s.printscreen_confirm();
    let backup = status.printscreen_can_revert;
    let mismatch = status.printscreen_mismatch;
    let incomplete = status.printscreen_backup_incomplete;
    let registration_failed = status.printscreen_registration_failed;
    let unreadable = status.printscreen_summary == Some(crate::printscreen::Summary::Unreadable);
    let delivery = status.printscreen_delivery;

    let state_text = if blocked {
        ui_label(
            state,
            "settings.printscreen.status.blocked",
            "Bloqueado por política",
        )
    } else {
        printscreen_status_text(state, status)
    };
    let mut rows = vec![
        base_row(
            state,
            "printscreen-estado",
            "settings.printscreen.state",
            IconRef::Monitor,
            "Estado",
        )
        .static_value(state_text),
        base_row(
            state,
            "printscreen-entrega",
            "settings.printscreen.delivery",
            IconRef::Session,
            "Entrega",
        )
        .static_value(printscreen_delivery_text(state, status, using_printscreen)),
        base_row(
            state,
            "printscreen-respaldo",
            "settings.printscreen.backup",
            IconRef::Save,
            "Respaldo",
        )
        .static_value(printscreen_backup_text(state, status)),
    ];

    if mismatch {
        let detail = settings_texts::detail("settings.printscreen.mismatch", state.lang)
            .unwrap_or("El ajuste actual no es el que escribió Capturador.");
        let detail = detail
            .replace("{current}", &describe_optional(status.printscreen_current))
            .replace("{written}", &describe_optional(status.printscreen_written));
        rows.push(
            base_row(
                state,
                "printscreen-aviso",
                "settings.printscreen.mismatch",
                IconRef::Info,
                "Cambiado por otro",
            )
            .static_value(detail),
        );
    }

    if registration_failed {
        rows.push(
            base_row(
                state,
                "printscreen-ocupado",
                "settings.printscreen.status.occupied",
                IconRef::Info,
                "Atajo ocupado",
            )
            .static_value(s.preferences().hotkeys.capture.clone()),
        );
    }

    // Tomar: solo si el valor actual no es 0, no hay respaldo propio y nada
    // bloquea el registro. Un 0 ajeno no se reclama.
    let can_take = matches!(
        status.printscreen_summary,
        Some(crate::printscreen::Summary::Snipping | crate::printscreen::Summary::Undefined)
    ) && !backup
        && !blocked
        && !registration_failed;
    if can_take {
        let label = if confirm == Some(PrintScreenConfirm::Disable) {
            Cow::Owned(ui_label(
                state,
                "settings.printscreen.action.confirm",
                "Confirmar",
            ))
        } else {
            Cow::Owned(ui_label(
                state,
                "settings.printscreen.action.take",
                "Usar Capturador",
            ))
        };
        rows.push(
            base_row(
                state,
                "printscreen-tomar",
                "settings.printscreen.action.take",
                IconRef::Camera,
                "Usar Capturador",
            )
            .button(
                label,
                SettingsAction::UseCapturadorForPrintScreen,
                true,
                Tone::Soft,
            ),
        );
    }

    if backup && !incomplete && !mismatch {
        let label = if confirm == Some(PrintScreenConfirm::Restore) {
            Cow::Owned(ui_label(
                state,
                "settings.printscreen.action.confirm",
                "Confirmar",
            ))
        } else {
            Cow::Owned(ui_label(
                state,
                "settings.printscreen.action.restore",
                "Restaurar ajuste",
            ))
        };
        rows.push(
            base_row(
                state,
                "printscreen-restaurar",
                "settings.printscreen.action.restore",
                IconRef::Spinner,
                "Restaurar ajuste",
            )
            .button(label, SettingsAction::RevertPrintScreen, true, Tone::Soft),
        );
    }

    if mismatch {
        rows.push(
            base_row(
                state,
                "printscreen-volver-tomar",
                "settings.printscreen.action.retake",
                IconRef::Camera,
                "Volver a tomar",
            )
            .button(
                Cow::Owned(ui_label(
                    state,
                    "settings.printscreen.action.retake",
                    "Volver a tomar",
                )),
                SettingsAction::RetakePrintScreen,
                true,
                Tone::Soft,
            ),
        );
    }

    if mismatch || incomplete {
        let label = if confirm == Some(PrintScreenConfirm::Discard) {
            Cow::Owned(ui_label(
                state,
                "settings.printscreen.action.confirm",
                "Confirmar",
            ))
        } else {
            Cow::Owned(ui_label(
                state,
                "settings.printscreen.action.discard",
                "Descartar respaldo",
            ))
        };
        rows.push(
            base_row(
                state,
                "printscreen-descartar",
                "settings.printscreen.action.discard",
                IconRef::Trash,
                "Descartar respaldo",
            )
            .button(
                label,
                SettingsAction::DiscardPrintScreenBackup,
                true,
                if confirm == Some(PrintScreenConfirm::Discard) {
                    Tone::Destroy
                } else {
                    Tone::Soft
                },
            ),
        );
    }

    if blocked || registration_failed || delivery == PrintScreenDelivery::Timeout {
        rows.push(
            base_row(
                state,
                "printscreen-elegir-otro",
                "settings.printscreen.action.choose_other",
                IconRef::Session,
                "Elegir otro atajo",
            )
            .button(
                Cow::Owned(ui_label(
                    state,
                    "settings.printscreen.action.choose_other",
                    "Elegir otro atajo",
                )),
                SettingsAction::UseAlternateCaptureShortcut,
                true,
                Tone::Soft,
            ),
        );
    }

    if unreadable || delivery == PrintScreenDelivery::Timeout {
        rows.push(
            base_row(
                state,
                "printscreen-reintentar",
                "settings.printscreen.action.retry",
                IconRef::Spinner,
                "Reintentar",
            )
            .button(
                Cow::Owned(ui_label(
                    state,
                    "settings.printscreen.action.retry",
                    "Reintentar",
                )),
                SettingsAction::RetryPrintScreen,
                true,
                Tone::Soft,
            ),
        );
    }

    if using_printscreen
        && !registration_failed
        && !blocked
        && delivery == PrintScreenDelivery::Unknown
    {
        rows.push(
            base_row(
                state,
                "printscreen-comprobar",
                "settings.printscreen.action.check",
                IconRef::Check,
                "Comprobar entrega",
            )
            .button(
                Cow::Owned(ui_label(
                    state,
                    "settings.printscreen.action.check",
                    "Comprobar entrega",
                )),
                SettingsAction::CheckPrintScreenDelivery,
                true,
                Tone::Soft,
            ),
        );
    }

    if confirm.is_some() {
        let cancel = button_label(state, "Cancelar", "Cancel");
        rows.push(
            base_row(
                state,
                "printscreen-cancelar",
                "settings.printscreen.action.cancel",
                IconRef::Hide,
                "Cancelar",
            )
            .cancel(
                cancel,
                // Junto a un botón que destruye, salir tiene que verse.
                if confirm == Some(PrintScreenConfirm::Discard) {
                    Tone::Soft
                } else {
                    Tone::Quiet
                },
            ),
        );
    }

    let mut card = card(
        "printscreen",
        state,
        "Impr Pant en Windows",
        "Print Screen in Windows",
        rows,
    );
    card.note = Some(Cow::Owned(ui_label(
        state,
        "settings.printscreen.note",
        "Windows puede pedir cerrar sesión para aplicar el cambio.",
    )));
    card
}

pub(super) fn describe_optional(value: Option<u32>) -> String {
    match value {
        Some(value) => value.to_string(),
        None => "sin definir".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{HotkeyField, Section, SettingsAction};
    use crate::settings_view::test_support::*;
    #[cfg(windows)]
    use crate::{settings::RuntimeStatus, settings_texts::Lang};
    use std::sync::Arc;

    /// Los estados de Impr Pant, ejercitados uno a uno, cubren todas las
    /// acciones nuevas: ninguna opción del contrato se queda sin fila.
    #[cfg(windows)]
    #[test]
    fn printscreen_states_cover_every_action_class() {
        use crate::printscreen::Summary;

        fn covered_with(status: RuntimeStatus, blocked: bool) -> Vec<ActionClass> {
            let mut settings = Settings::default();
            settings.set_status(status);
            settings.set_printscreen_policy_blocked(blocked);
            let model = SettingsView::model(&settings, &SettingsViewState::new(Section::Capturas));
            model.covered_actions()
        }

        let mut covered = Vec::new();
        // Recortes activo sin respaldo: tomar (y comprobar entrega).
        covered.extend(covered_with(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Snipping),
                ..RuntimeStatus::default()
            },
            false,
        ));
        // Respaldo propio: restaurar.
        covered.extend(covered_with(
            RuntimeStatus {
                printscreen_can_revert: true,
                printscreen_previous: Some(1),
                printscreen_was_present: true,
                printscreen_written: Some(0),
                ..RuntimeStatus::default()
            },
            false,
        ));
        // Cambiado por otro: volver a tomar y descartar.
        covered.extend(covered_with(
            RuntimeStatus {
                printscreen_can_revert: true,
                printscreen_mismatch: true,
                ..RuntimeStatus::default()
            },
            false,
        ));
        // Política bloqueante: elegir otro atajo.
        covered.extend(covered_with(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Snipping),
                ..RuntimeStatus::default()
            },
            true,
        ));
        // Entrega agotada: reintentar.
        covered.extend(covered_with(
            RuntimeStatus {
                printscreen_delivery: PrintScreenDelivery::Timeout,
                ..RuntimeStatus::default()
            },
            false,
        ));

        for class in [
            ActionClass::UseCapturadorForPrintScreen,
            ActionClass::RevertPrintScreen,
            ActionClass::UseAlternateCaptureShortcut,
            ActionClass::CheckPrintScreenDelivery,
            ActionClass::RetryPrintScreen,
            ActionClass::RetakePrintScreen,
            ActionClass::DiscardPrintScreenBackup,
        ] {
            assert!(
                covered.contains(&class),
                "ningún estado ofrece {}",
                class.id()
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn printscreen_card_returns_with_its_state_rows_and_not_the_old_ones() {
        for lang in Lang::ALL {
            let model = model_in(Section::Capturas, lang);
            assert!(
                model.cards.iter().any(|card| card.id == "printscreen"),
                "{lang:?}: falta la tarjeta de Impr Pant"
            );
            for id in [
                "printscreen-estado",
                "printscreen-entrega",
                "printscreen-respaldo",
            ] {
                assert!(model.find(id).is_some(), "{lang:?}: falta la fila {id}");
            }
            // Las filas del diálogo antiguo no vuelven: la confirmación es el
            // patrón de dos pulsaciones, no botones Sí/No.
            for id in ["impr-pant", "impr-pant-si", "impr-pant-cancelar"] {
                assert!(model.find(id).is_none(), "{lang:?}: reaparece la fila {id}");
            }
        }
        // El catálogo retirado con la tarjeta vieja tampoco vuelve.
        for key in [
            "settings.captures.printscreen",
            "settings.printscreen.alternate",
            "settings.printscreen.fix",
            "settings.status.printscreen_capturador",
            "settings.status.not_checked",
        ] {
            assert!(
                settings_texts::get(key).is_none(),
                "reaparece la clave {key}"
            );
        }
    }

    #[cfg(windows)]
    fn printscreen_model(status: RuntimeStatus, blocked: bool) -> Model {
        let mut settings = Settings::default();
        settings.set_status(status);
        settings.set_printscreen_policy_blocked(blocked);
        SettingsView::model(&settings, &SettingsViewState::new(Section::Capturas))
    }

    #[test]
    fn capture_and_fallback_are_independent_and_warning_is_platform_specific() {
        let mut settings = Settings::default();
        // Sin carácter AltGr: la prueba no depende del teclado real.
        settings.set_layout_probe(Arc::new(|_| None));
        let model = SettingsView::model(&settings, &SettingsViewState::new(Section::Capturas));
        assert_eq!(model.cards[0].rows.len(), 2);
        assert_eq!(
            model.cards[0].note.is_some(),
            crate::platform::capabilities().printscreen_setup
        );
        assert_eq!(
            find(&model, "capture").action,
            RowAction::BeginHotkey(HotkeyField::Capture)
        );
        assert_eq!(
            find(&model, "capture-fallback-custom").action,
            RowAction::BeginHotkey(HotkeyField::CaptureFallback)
        );
        settings.dispatch(SettingsAction::SetHotkey {
            field: HotkeyField::Capture,
            value: "Ctrl+Alt+F9".into(),
        });
        let model = SettingsView::model(&settings, &SettingsViewState::new(Section::Capturas));
        assert!(matches!(
            &find(&model, "capture").control,
            Control::Hotkey { value, .. } if value == "Ctrl+Alt+F9"
        ));
        assert!(matches!(
            &find(&model, "capture-fallback-custom").control,
            Control::Hotkey { value, .. } if value == "Ctrl+Alt+C"
        ));
    }

    #[cfg(windows)]
    #[test]
    fn printscreen_card_rows_follow_the_state_matrix() {
        use crate::printscreen::Summary;
        use crate::settings::PrintScreenDelivery;

        // Recortes activo sin respaldo → tomar.
        let snipping = printscreen_model(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Snipping),
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(snipping.find("printscreen-tomar").is_some());
        assert_eq!(
            find(&snipping, "printscreen-estado").value.as_deref(),
            Some("Impr Pant abre Recortes")
        );

        // Desactivado ajeno (0 sin respaldo) → ninguna acción de tomar.
        let foreign = printscreen_model(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Capturador),
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(foreign.find("printscreen-tomar").is_none());
        assert!(foreign.find("printscreen-restaurar").is_none());
        assert_eq!(
            find(&foreign, "printscreen-respaldo").value.as_deref(),
            Some("Sin respaldo")
        );

        // Desactivado propio (0 + respaldo) → restaurar.
        let own = printscreen_model(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Capturador),
                printscreen_can_revert: true,
                printscreen_previous: Some(1),
                printscreen_was_present: true,
                printscreen_written: Some(0),
                printscreen_origin: Some(crate::preferences::PrintScreenOrigin::Installer),
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(own.find("printscreen-restaurar").is_some());
        assert!(
            find(&own, "printscreen-respaldo")
                .value
                .as_deref()
                .unwrap_or_default()
                .contains("Valor anterior: 1")
        );

        // Ausente → tomar.
        let missing = printscreen_model(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Undefined),
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(missing.find("printscreen-tomar").is_some());

        // Política bloqueante → aviso y elegir otro, sin tomar.
        let blocked = printscreen_model(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Snipping),
                ..RuntimeStatus::default()
            },
            true,
        );
        assert_eq!(
            find(&blocked, "printscreen-estado").value.as_deref(),
            Some("Bloqueado por política")
        );
        assert!(blocked.find("printscreen-elegir-otro").is_some());
        assert!(blocked.find("printscreen-tomar").is_none());
        assert!(blocked.find("printscreen-comprobar").is_none());

        // Ocupado (registro rechazado) → aviso y elegir otro.
        let occupied = printscreen_model(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Snipping),
                printscreen_registration_failed: true,
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(occupied.find("printscreen-elegir-otro").is_some());
        assert!(occupied.find("printscreen-tomar").is_none());
        assert_eq!(
            find(&occupied, "printscreen-ocupado").value.as_deref(),
            Some("Impr Pant")
        );

        // Cambiado por otro → aviso + volver a tomar o descartar.
        let mismatch = printscreen_model(
            RuntimeStatus {
                printscreen_can_revert: true,
                printscreen_mismatch: true,
                printscreen_previous: Some(1),
                printscreen_was_present: true,
                printscreen_written: Some(0),
                printscreen_current: Some(2),
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(mismatch.find("printscreen-aviso").is_some());
        assert!(mismatch.find("printscreen-volver-tomar").is_some());
        assert!(mismatch.find("printscreen-descartar").is_some());
        assert!(mismatch.find("printscreen-restaurar").is_none());

        // Respaldo incoherente → descartar con aviso.
        let incomplete = printscreen_model(
            RuntimeStatus {
                printscreen_can_revert: true,
                printscreen_backup_incomplete: true,
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(incomplete.find("printscreen-descartar").is_some());

        // Lectura fallida → reintentar.
        let unreadable = printscreen_model(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Unreadable),
                printscreen_status: "No se pudo leer el ajuste de Impr Pant: acceso denegado."
                    .into(),
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(unreadable.find("printscreen-reintentar").is_some());

        // Entrega: esperando, verificada y agotada.
        for (delivery, expected) in [
            (PrintScreenDelivery::Waiting, "Esperando la tecla 15 s"),
            (PrintScreenDelivery::Verified, "Entrega verificada"),
            (PrintScreenDelivery::Timeout, "No verificada en 15 s"),
        ] {
            let model = printscreen_model(
                RuntimeStatus {
                    printscreen_delivery: delivery,
                    ..RuntimeStatus::default()
                },
                false,
            );
            assert_eq!(
                find(&model, "printscreen-entrega").value.as_deref(),
                Some(expected)
            );
        }
        let timeout = printscreen_model(
            RuntimeStatus {
                printscreen_delivery: PrintScreenDelivery::Timeout,
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(timeout.find("printscreen-reintentar").is_some());
    }
}
