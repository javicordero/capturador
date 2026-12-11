//! Espacio de nombres [`SettingsView`]: construcción del modelo,
//! resolución de filas y despacho de acciones.
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use super::*;
use crate::settings::{Section, Settings};
use rune::{El, el, row, tok::motion};
use super::archive::archive_cards;
use super::captures::shortcut_cards;
use super::general::general_cards;
use super::popup::choice_popup;
use super::render::{content, sidebar};
use super::texts::section_key;

// ---------------------------------------------------------------------------
// API pública: modelo, resolución y despacho
// ---------------------------------------------------------------------------

/// Vistas y modelo declarativo de la ventana de Ajustes.
///
/// Es un espacio de nombres: no guarda estado. El estado vive en
/// [`Settings`] (preferencias y avisos) y en [`SettingsViewState`] (apartado,
/// búsqueda y foco).
pub struct SettingsView;

impl SettingsView {
    /// Construye el modelo puro del apartado `state.section`.
    pub fn model(s: &Settings, state: &SettingsViewState) -> Model {
        let section = state.section.canonical();
        let cards = match section {
            Section::General => general_cards(s, state),
            Section::Capturas => shortcut_cards(s, state),
            Section::Archivos => archive_cards(s, state),
            Section::Apariencia | Section::Atajos | Section::Historial | Section::Privacidad => {
                unreachable!()
            }
        };
        let mut model = Model {
            section,
            title: state.text_of(section_key(section), section.title()).label,
            cards,
            footer: Vec::new(),
            notice: s.notice().map(|notice| (notice.kind, notice.text.clone())),
            query: None,
        };
        model.filter(state.query.as_deref());
        model
    }

    /// Fila `index` del modelo visible (tarjetas y pie, en orden de pintado).
    pub fn row_at(model: &Model, index: usize) -> Option<&Row> {
        model.flat().get(index).copied()
    }

    /// Acción concreta que produce activar la fila `index`.
    ///
    /// Abre el desplegable de una elección ([`RowAction::OpenChoice`], nunca
    /// cambia el valor por sí misma), resuelve el sentido del interruptor y el
    /// destino del chevron; no muta nada. `None` si la fila no responde
    /// (informativa, deshabilitada o fuera de rango).
    pub fn activate(model: &Model, index: usize) -> Option<RowAction> {
        let row = Self::row_at(model, index)?;
        if !row.enabled {
            return None;
        }
        match &row.control {
            Control::Toggle(on) => match &row.action {
                RowAction::Toggle {
                    on_action,
                    off_action,
                    ..
                } => Some(RowAction::Dispatch(if *on {
                    off_action.clone()
                } else {
                    on_action.clone()
                })),
                RowAction::Dispatch(action) => Some(RowAction::Dispatch(action.clone())),
                _ => None,
            },
            Control::Choice(items, selected) if !items.is_empty() => {
                // Una elección nunca cambia el valor por sí misma: abre el
                // desplegable con la opción actual resaltada.
                Some(RowAction::OpenChoice {
                    section: model.section,
                    row: row.id,
                    selected: (*selected).min(items.len() - 1),
                })
            }
            Control::Button { .. } => match &row.action {
                RowAction::Dispatch(action) => Some(RowAction::Dispatch(action.clone())),
                RowAction::CancelPrintScreen => Some(RowAction::CancelPrintScreen),
                _ => None,
            },
            Control::Hotkey { .. } => match &row.action {
                RowAction::BeginHotkey(field) => Some(RowAction::BeginHotkey(*field)),
                _ => None,
            },
            Control::Choice(_, _) | Control::Static => None,
        }
    }

    /// Acción de un paso de teclado (`←` = -1, `→` = +1) sobre la fila `index`.
    ///
    /// Solo las elecciones y los interruptores tienen pasos. `None` si el paso
    /// no cambia nada (mismo estado).
    pub fn step(model: &Model, index: usize, delta: isize) -> Option<RowAction> {
        let row = Self::row_at(model, index)?;
        if !row.enabled || delta == 0 {
            return None;
        }
        match &row.control {
            // Una elección no cambia de valor con ←/→: el popup mueve el
            // resaltado y solo Enter o un clic confirman.
            Control::Choice(..) => None,
            Control::Toggle(on) => match &row.action {
                RowAction::Toggle {
                    on_action,
                    off_action,
                    ..
                } => {
                    // ← apaga y → enciende; el paso redundante no emite nada.
                    let target = if delta > 0 { on_action } else { off_action };
                    let same = if *on {
                        target == on_action
                    } else {
                        target == off_action
                    };
                    (!same).then(|| RowAction::Dispatch(target.clone()))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Función pura: modelo + píxeles. No necesita `Cx` ni escritorio.
    pub fn render(s: &Settings, state: &SettingsViewState, look: &Look) -> El {
        let model = Self::model(s, state);
        Self::render_model(&model, state, look)
    }

    /// Pinta un modelo ya construido (útil para capturas y pruebas).
    ///
    /// El panel y el popup de elección cuelgan de la misma raíz: el popup se
    /// monta ahí para no quedar recortado por el scroll ni por el borde de la
    /// tarjeta (ver [`choice_popup`]).
    pub fn render_model(model: &Model, state: &SettingsViewState, look: &Look) -> El {
        let palette = look.palette;
        let mut root = el()
            .w_full()
            .h_full()
            .fill(palette.surface)
            .motion(motion::SNAP)
            .child(
                row()
                    .w_full()
                    .h_full()
                    .child(sidebar(model, state, look))
                    .child(el().w(look.hairline).h_full().fill(palette.border))
                    .child(content(model, state, look)),
            );
        if let Some((scrim, popup)) = choice_popup(model, state, look) {
            root = root.child(scrim).child(popup);
        }
        root
    }
}

pub fn apply(s: &mut Settings, action: &RowAction) {
    match action {
        RowAction::Dispatch(action) => s.dispatch(action.clone()),
        RowAction::Toggle {
            on,
            on_action,
            off_action,
        } => s.dispatch(if *on {
            off_action.clone()
        } else {
            on_action.clone()
        }),
        RowAction::CancelPrintScreen => s.cancel_printscreen_confirm(),
        RowAction::OpenChoice {
            section,
            row,
            selected,
        } => s.toggle_choice(*section, row, *selected),
        RowAction::BeginHotkey(field) => {
            if s.capturing() == Some(*field) {
                s.cancel_capture();
            } else {
                s.begin_capture(*field);
            }
        }
        RowAction::None => {}
    }
}

/// Scrim y superficie del selector de carpeta propio, si está abierto.
///
/// Se monta sobre la vista completa (hermano del contenido), con la superficie
/// centrada y `modal_tx`: atrapa el foco, Esc cancela y un clic fuera cierra
/// sin cambiar el destino. Todo el estado sale de [`FolderPicker`]; la vista no
/// guarda rutas ni inventa destinos.

#[cfg(test)]
mod tests {
    use crate::settings_view::test_support::*;
    use super::*;
    use crate::settings_texts;
    use crate::preferences::Theme;
    use crate::settings::{HotkeyField, OpenChoice, Section, SettingsAction};
    use crate::settings_texts::Lang;

    #[test]
    fn cancel_printscreen_row_action_still_disarms_the_host_dialog() {
        let mut settings = Settings::default();
        settings.dispatch(SettingsAction::UseCapturadorForPrintScreen);
        assert!(settings.printscreen_confirm().is_some());
        apply(&mut settings, &RowAction::CancelPrintScreen);
        assert_eq!(settings.printscreen_confirm(), None);
    }

    #[test]
    fn auto_hide_panel_still_dispatches_one_action_and_reverts_on_reject() {
        let mut settings = Settings::default();
        let model = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let index = index_of(&model, "auto-ocultar");
        let action = match SettingsView::activate(&model, index) {
            Some(RowAction::Dispatch(action)) => action,
            other => panic!("auto-ocultar no despacha una acción: {other:?}"),
        };
        assert_eq!(action, SettingsAction::SetAutoHidePanel(true));
        assert_eq!(
            SettingsView::step(&model, index, 1),
            Some(RowAction::Dispatch(action.clone())),
            "on es una sola acción"
        );
        assert_eq!(SettingsView::step(&model, index, -1), None);

        settings.dispatch(action);
        assert!(settings.preferences().auto_hide_panel);
        settings.reject("No se pudo aplicar");
        assert!(
            !settings.preferences().auto_hide_panel,
            "rechazar revierte el único cambio"
        );
    }

    #[test]
    fn capture_sound_toggle_is_on_by_default_and_dispatches_both_ways() {
        let mut settings = Settings::default();
        assert!(settings.preferences().capture_sound);
        let model = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let index = index_of(&model, "sonido");
        assert!(matches!(
            &find(&model, "sonido").control,
            Control::Toggle(true)
        ));
        assert_eq!(
            SettingsView::activate(&model, index),
            Some(RowAction::Dispatch(SettingsAction::SetCaptureSound(false)))
        );
        assert_eq!(
            SettingsView::step(&model, index, -1),
            Some(RowAction::Dispatch(SettingsAction::SetCaptureSound(false))),
            "← apaga el sonido activo"
        );

        let action = SettingsView::activate(&model, index).expect("sonido");
        apply(&mut settings, &action);
        assert!(!settings.preferences().capture_sound);
        let model = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let index = index_of(&model, "sonido");
        assert!(matches!(
            &find(&model, "sonido").control,
            Control::Toggle(false)
        ));
        assert_eq!(
            SettingsView::activate(&model, index),
            Some(RowAction::Dispatch(SettingsAction::SetCaptureSound(true)))
        );

        // Paridad ES/EN del catálogo.
        let es = model_in(Section::General, Lang::Es);
        let en = model_in(Section::General, Lang::En);
        assert_eq!(find(&es, "sonido").label.as_ref(), "Sonido al capturar");
        assert_eq!(find(&en, "sonido").label.as_ref(), "Sound on capture");
        assert_eq!(
            settings_texts::hint("settings.general.capture_sound", Lang::Es).is_some(),
            settings_texts::hint("settings.general.capture_sound", Lang::En).is_some()
        );
    }

    #[test]
    fn activate_opens_the_choice_instead_of_cycling_and_keeps_every_other_control() {
        // Nada de ciclado: activar una elección abre el desplegable con la
        // opción actual resaltada, sin cambiar el valor.
        let mut settings = Settings::default();
        let general = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let index = index_of(&general, "tema");
        let action = SettingsView::activate(&general, index);
        assert_eq!(
            action,
            Some(RowAction::OpenChoice {
                section: Section::General,
                row: "tema",
                selected: 2,
            })
        );
        apply(&mut settings, action.as_ref().expect("tema abre"));
        assert_eq!(
            settings.preferences().theme,
            Theme::System,
            "activar una elección no cambia el valor"
        );
        assert_eq!(
            settings.open_choice(),
            Some(OpenChoice {
                section: Section::General,
                row: "tema",
                highlight: 2,
            })
        );
        // Volver a activar la misma fila cierra (toggle, sin emitir nada).
        apply(&mut settings, action.as_ref().expect("tema abre"));
        assert_eq!(settings.open_choice(), None);

        // El resto de controles resuelven como antes.
        let general = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let index = index_of(&general, "auto-ocultar");
        assert_eq!(
            SettingsView::activate(&general, index),
            Some(RowAction::Dispatch(SettingsAction::SetAutoHidePanel(true)))
        );
        let index = index_of(&general, "restablecer");
        assert_eq!(
            SettingsView::activate(&general, index),
            Some(RowAction::Dispatch(SettingsAction::ResetDefaults))
        );
        let atajos = SettingsView::model(&settings, &SettingsViewState::new(Section::Atajos));
        let index = index_of(&atajos, "capture");
        assert_eq!(
            SettingsView::activate(&atajos, index),
            Some(RowAction::BeginHotkey(HotkeyField::Capture))
        );

        // Ninguna elección emite una acción al activarse.
        for section in Section::ALL {
            let model = model_of(section);
            for row in model.rows() {
                if !matches!(row.control, Control::Choice(..)) {
                    continue;
                }
                let index = index_of(&model, row.id);
                assert!(
                    matches!(
                        SettingsView::activate(&model, index),
                        Some(RowAction::OpenChoice { .. })
                    ),
                    "{} de {section:?} no abre el desplegable",
                    row.id
                );
            }
        }
    }

    #[test]
    fn step_never_changes_a_choice_value() {
        let settings = Settings::default();
        let general_with_theme =
            SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let index = index_of(&general_with_theme, "tema");
        for delta in [-1, 0, 1] {
            assert_eq!(
                SettingsView::step(&general_with_theme, index, delta),
                None,
                "←/→ no cambian una elección (delta {delta})"
            );
        }

        // El interruptor sigue teniendo paso: es el único control con uno.
        let general = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let index = index_of(&general, "auto-ocultar");
        assert_eq!(
            SettingsView::step(&general, index, 1),
            Some(RowAction::Dispatch(SettingsAction::SetAutoHidePanel(true)))
        );
        assert_eq!(
            SettingsView::step(&general, index, -1),
            None,
            "apagar algo ya apagado no emite nada"
        );

        for section in Section::ALL {
            let model = model_of(section);
            for row in model.rows() {
                if matches!(row.control, Control::Choice(..)) {
                    let index = index_of(&model, row.id);
                    assert_eq!(SettingsView::step(&model, index, 1), None, "{}", row.id);
                    assert_eq!(SettingsView::step(&model, index, -1), None, "{}", row.id);
                }
            }
        }
    }

    #[test]
    fn the_focused_row_is_the_one_that_activates() {
        let settings = Settings::default();
        let model = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let target = index_of(&model, "inicio-sesion");
        let mut state = SettingsViewState::new(Section::General);
        state.focused_row = Some(target);
        let action = SettingsView::activate(&model, state.focused_row.unwrap());
        assert_eq!(
            action,
            Some(RowAction::Dispatch(SettingsAction::SetStartup(true)))
        );
    }
}
