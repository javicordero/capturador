//! Tarjetas del apartado General: aplicación, idioma, tema, inicio,
//! auto-ocultar, sonido y restablecimiento.
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use super::texts::{base_row, button_label, card, catalog_row, language_choice, theme_choice};
use super::*;
use crate::settings::{Settings, SettingsAction};
use rune_settings::Tone;

pub(super) fn general_cards(s: &Settings, state: &SettingsViewState) -> Vec<Card> {
    let prefs = s.preferences();
    let status = s.status();

    let (language_items, language_current) = language_choice(prefs.language);
    let (theme_items, theme_current) = theme_choice(prefs.theme, state.lang);
    let mut app = vec![
        base_row(
            state,
            "idioma",
            "settings.general.language",
            IconRef::Globe,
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
        catalog_row(
            state,
            "inicio-sesion",
            "settings.general.startup",
            IconRef::Session,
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
            IconRef::Sound,
            "Sonido al capturar",
        )
        .toggle(
            prefs.capture_sound,
            SettingsAction::SetCaptureSound(true),
            SettingsAction::SetCaptureSound(false),
        ),
    ];
    let reset = base_row(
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
        // La primera pulsación solo pregunta; la segunda es la que restablece.
        if s.reset_armed() {
            Tone::Destroy
        } else {
            Tone::Soft
        },
    );
    let mut defaults = card(
        "defaults",
        state,
        "Restablecer ajustes",
        "Reset settings",
        vec![reset],
    );
    defaults.note = Some(button_label(
        state,
        "Se conservan las capturas y el historial.",
        "Your captures and history are kept.",
    ));
    // Solo el backend de Windows lee monitores HDR.
    if cfg!(windows) {
        app.push(
            catalog_row(
                state,
                "original-hdr",
                "settings.general.keep_hdr_original",
                IconRef::Camera,
            )
            .toggle(
                prefs.keep_hdr_original,
                SettingsAction::SetKeepHdrOriginal(true),
                SettingsAction::SetKeepHdrOriginal(false),
            ),
        );
    }
    vec![
        card("app", state, "Aplicación", "Application", app),
        defaults,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Section;

    fn reset_tone(settings: &Settings) -> Tone {
        let state = SettingsViewState::new(Section::General);
        general_cards(settings, &state)
            .iter()
            .flat_map(|card| &card.rows)
            .find(|row| row.id == "restablecer")
            .map(|row| match &row.control {
                Control::Button { tone, .. } => *tone,
                other => panic!("restablecer no es un botón: {other:?}"),
            })
            .expect("falta la fila de restablecer")
    }

    /// El tono de peligro responde a una pregunta, nunca la abre.
    #[test]
    fn reset_only_looks_destructive_once_it_asks_to_confirm() {
        let mut settings = Settings::default();
        assert_eq!(reset_tone(&settings), Tone::Soft);
        settings.dispatch(SettingsAction::ResetDefaults);
        assert_eq!(reset_tone(&settings), Tone::Destroy);
        settings.dispatch(SettingsAction::ResetDefaults);
        assert_eq!(reset_tone(&settings), Tone::Soft);
    }
}
