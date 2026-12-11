//! Tarjetas del apartado General: aplicación, idioma, tema, inicio,
//! auto-ocultar, sonido y restablecimiento.
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use super::*;
use crate::settings::{Settings, SettingsAction};
use super::texts::{base_row, button_label, card, catalog_row, language_choice, theme_choice};

pub(super) fn general_cards(s: &Settings, state: &SettingsViewState) -> Vec<Card> {
    let prefs = s.preferences();
    let status = s.status();

    let (language_items, language_current) = language_choice(prefs.language);
    let (theme_items, theme_current) = theme_choice(prefs.theme, state.lang);
    let app = vec![
        base_row(
            state,
            "idioma",
            "settings.general.language",
            IconRef::Info,
            "Idioma",
        )
        .choice(language_items, language_current),
        base_row(
            state,
            "tema",
            "settings.appearance.theme",
            IconRef::Monitor,
            "Tema",
        )
        .choice(theme_items, theme_current),
        base_row(
            state,
            "inicio-sesion",
            "settings.general.startup",
            IconRef::Session,
            "Iniciar con Windows",
        )
        .toggle(
            status.startup_enabled,
            SettingsAction::SetStartup(true),
            SettingsAction::SetStartup(false),
        ),
        catalog_row(
            state,
            "auto-ocultar",
            "settings.general.autohide",
            IconRef::Hide,
        )
        .toggle(
            prefs.auto_hide_panel,
            SettingsAction::SetAutoHidePanel(true),
            SettingsAction::SetAutoHidePanel(false),
        ),
        base_row(
            state,
            "sonido",
            "settings.general.capture_sound",
            IconRef::Camera,
            "Sonido al capturar",
        )
        .toggle(
            prefs.capture_sound,
            SettingsAction::SetCaptureSound(true),
            SettingsAction::SetCaptureSound(false),
        ),
        base_row(
            state,
            "restablecer",
            "settings.general.reset",
            IconRef::Spinner,
            "Restablecer valores",
        )
        .button(
            button_label(state, "Restablecer", "Reset"),
            SettingsAction::ResetDefaults,
            true,
            true,
        ),
    ];

    vec![card("app", state, "Aplicación", "Application", app)]
}