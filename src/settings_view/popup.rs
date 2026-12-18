//! Desplegable de elección: geometría, claves, scrim y navegación por
//! teclado.
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use super::keys::row_key;
use super::look::{CONTROL_WIDTH, TYPE_VALUE};
use super::*;
use crate::settings::{Settings, SettingsAction};
use rune::{Align, Color, Key, KeyEvent, Side, Tx, col, el, icon, row, text, tok::motion};

/// Decides whether an item that measures `height` opens above its anchor.
///
/// Same rule as Rune's `anchored_fit`: below if it fits, otherwise above if it
/// fits, otherwise the side with more room (a tie stays below). Kept pure so
/// the criterion can be tested without a layout.
pub fn popup_opens_above(space_above: f32, space_below: f32, height: f32) -> bool {
    if height.is_finite() && height <= space_below {
        return false;
    }
    if height.is_finite() && height <= space_above {
        return true;
    }
    space_above > space_below
}

/// Clave de una opción del popup de la fila `anchor`.
pub fn choice_item_key(anchor: &str, index: usize) -> String {
    format!("{anchor}-opcion-{index}")
}

/// Clave de la marca (confirmación) de la opción actual.
pub fn choice_check_key(anchor: &str) -> String {
    format!("{anchor}-marca")
}

/// Scrim de cierre y superficie del popup de la elección abierta, si la hay.
///
/// Devuelve `None` si no hay popup, si pertenece a otro apartado o si la fila
/// ya no existe en el modelo (por ejemplo, tras filtrar). El scrim y la
/// superficie se montan como hermanos en la raíz: el primero cierra al pulsar
/// fuera sin emitir acción, el segundo se ancla a la fila y se acota a la
/// ventana.
pub(super) fn choice_popup(
    model: &Model,
    state: &SettingsViewState,
    look: &Look,
) -> Option<(El, El)> {
    let palette = look.palette;
    let metrics = look.metrics;

    let open = state.open_choice?;
    if open.section != model.section {
        return None;
    }
    let spec = model.find(open.row)?;
    let Control::Choice(items, selected) = &spec.control else {
        return None;
    };
    if items.is_empty() || !spec.enabled {
        return None;
    }
    let anchor = row_key(model.section, spec.id);
    let highlight = open.highlight.min(items.len() - 1);

    let scrim = el()
        .key(format!("{anchor}-scrim"))
        .role("none")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .anchored_backdrop(anchor.clone())
        .on_press_tx(|s: &mut Settings, _tx: &mut Tx| s.close_choice());

    let mut list = col().w_full().gap(metrics.px(1.0));
    for (index, item) in items.iter().enumerate() {
        let chosen = index == *selected;
        let is_highlight = index == highlight;
        let action = item.action.clone();
        let mut line = row()
            .key(choice_item_key(&anchor, index))
            .w_full()
            .gap(metrics.px(8.0))
            .center_y()
            .px(metrics.px(8.0))
            .py(metrics.px(5.0))
            .radius(metrics.radius_sm())
            .role("option")
            .label(item.label.clone())
            .checked(chosen)
            .fill(if is_highlight {
                palette.accent.alpha(0.16)
            } else {
                Color::TRANSPARENT
            })
            .motion(motion::SNAP)
            .on_press_tx(move |s: &mut Settings, _tx: &mut Tx| {
                s.close_choice();
                s.dispatch(action.clone());
            })
            .child(
                text(item.label.clone())
                    .font(TYPE_VALUE)
                    .color(if chosen { palette.accent } else { palette.text })
                    .max_lines(1)
                    .truncate()
                    .grow(1.0),
            );
        if chosen {
            line = line.child(
                icon(IconRef::Check.svg(), metrics.px(12.0))
                    .key(choice_check_key(&anchor))
                    .color(palette.accent),
            );
        }
        list = list.child(line);
    }

    let actions: Vec<SettingsAction> = items.iter().map(|item| item.action.clone()).collect();
    let len = actions.len();
    let surface = col()
        .key(format!("{anchor}-popup"))
        .role("listbox")
        .label(spec.label.to_string())
        .padding(metrics.px(4.0))
        .min_w(metrics.px(150.0))
        .max_w(metrics.px(CONTROL_WIDTH))
        .radius(metrics.radius_md())
        .fill(palette.surface)
        .border(look.hairline, palette.border_strong)
        .shadow(metrics.px(6.0), metrics.px(18.0), palette.shadow)
        .motion(motion::SNAP)
        .anchored_fit(anchor, Side::Bottom, Align::End, metrics.px(4.0))
        .on_escape(|s: &mut Settings, _tx: &mut Tx| s.close_choice())
        .key_layer(move |s: &mut Settings, event: &KeyEvent, _tx: &mut Tx| {
            match &event.key {
                Key::Down => {
                    s.move_choice(1, len);
                    true
                }
                Key::Up => {
                    s.move_choice(-1, len);
                    true
                }
                Key::Enter => {
                    if let Some(open) = s.open_choice()
                        && let Some(action) = actions.get(open.highlight)
                    {
                        let action = action.clone();
                        s.close_choice();
                        s.dispatch(action);
                    }
                    true
                }
                Key::Escape => {
                    s.close_choice();
                    true
                }
                // Tab (y Shift+Tab) cierra la elección y sigue tabulando: el
                // popup no puede quedar abierto sobre otra fila enfocada
                // mientras Enter sigue actuando sobre él (FULL-21 H1).
                Key::Tab => {
                    s.close_choice();
                    false
                }
                // ←/→ no cambian el valor en silencio.
                _ => false,
            }
        })
        .child(list);

    Some((scrim, surface))
}

/// Ejecuta un [`RowAction`] sobre [`Settings`], por el mismo camino que la vista.
///
/// Es el único punto de despacho: no persiste nada, solo llama a
/// `Settings::dispatch`, `Settings::select`, `Settings::begin_capture` o
/// `Settings::cancel_capture`.

#[cfg(test)]
mod tests {
    use super::super::texts::{language_choice, theme_choice};
    use super::*;
    use crate::preferences::{Language, Preferences, Theme};
    use crate::settings::{OpenChoice, Section, SettingsAction};
    use crate::settings_texts::Lang;
    use crate::settings_view::test_support::*;
    use rune::{Env, Mods, Runtime};
    use std::sync::Arc;

    #[test]
    fn open_choice_lists_exactly_the_options_of_the_control() {
        // El modelo abierto lleva los ítems del control, sin recortes.
        for (section, row, expected) in [
            (
                Section::General,
                "tema",
                theme_choice(Theme::System, Lang::Es).0,
            ),
            (Section::General, "idioma", language_choice(Language::Es).0),
        ] {
            let settings = Settings::default();
            let model = SettingsView::model(&settings, &SettingsViewState::new(section));
            match &find(&model, row).control {
                Control::Choice(items, _) => assert_eq!(items, &expected),
                other => panic!("{row} no es una elección: {other:?}"),
            }

            let mut settings = Settings::default();
            settings.select(section);
            settings.open_choice_at(section, row, 0);
            let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
            // El overlay anclado necesita medir su fila: se monta en el segundo.
            runtime.frame(0.0);
            runtime.frame(0.0);
            let elements = runtime.elements();
            let anchor = row_key(section, row);
            for (index, item) in expected.iter().enumerate() {
                let element = element(&elements, &choice_item_key(&anchor, index));
                assert_eq!(element.role, "option");
                assert_eq!(
                    element.label.as_deref(),
                    Some(item.label.as_str()),
                    "{row}: la opción {index} no coincide"
                );
            }
            let absent = choice_item_key(&anchor, expected.len());
            assert!(
                !elements
                    .iter()
                    .any(|element| element.key.as_deref() == Some(absent.as_str())),
                "{row}: el popup lista una opción de más"
            );
        }

        // Idioma: las dos opciones, en español y en inglés.
        let en = theme_choice(Theme::System, Lang::En).0;
        assert_eq!(
            en.iter()
                .map(|item| item.label.as_str())
                .collect::<Vec<_>>(),
            vec!["Dark", "Light", "System"]
        );
    }

    #[test]
    fn the_open_choice_marks_the_persisted_value() {
        for (theme, index) in [(Theme::Dark, 0usize), (Theme::Light, 1), (Theme::System, 2)] {
            let prefs = Preferences {
                theme,
                ..Preferences::default()
            };
            let mut settings =
                Settings::with_preferences(prefs.clone(), Arc::new(|_: SettingsAction| {}));
            let model =
                SettingsView::model(&settings, &SettingsViewState::new(Section::Apariencia));
            match &find(&model, "tema").control {
                Control::Choice(items, selected) => {
                    assert_eq!(*selected, index, "el índice no es el valor persistido");
                    assert_eq!(items, &theme_choice(theme, Lang::Es).0);
                }
                other => panic!("tema no es una elección: {other:?}"),
            }

            settings.select(Section::Apariencia);
            settings.open_choice_at(Section::Apariencia, "tema", index);
            let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
            runtime.frame(0.0);
            runtime.frame(0.0);
            let elements = runtime.elements();
            let anchor = row_key(Section::Apariencia, "tema");
            let check_key = choice_check_key(&anchor);
            let marks: Vec<_> = elements
                .iter()
                .filter(|element| element.key.as_deref() == Some(check_key.as_str()))
                .collect();
            assert_eq!(marks.len(), 1, "solo la opción actual lleva marca");
            let chosen = element(&elements, &choice_item_key(&anchor, index)).rect;
            let mark = marks[0].rect;
            assert!(
                mark[1] >= chosen[1] - 0.5 && mark[1] + mark[3] <= chosen[1] + chosen[3] + 0.5,
                "la marca no está en la opción {index}: {mark:?} fuera de {chosen:?}"
            );
            // Y la opción actual va en color de acento (el check no tiene fill
            // propio: se pinta con trazo, así que se comprueba el texto).
            let chosen_row = element(&elements, &choice_item_key(&anchor, index));
            let label = elements
                .iter()
                .find(|element| {
                    element.path.starts_with(&chosen_row.path)
                        && element.text.as_deref() == chosen_row.label.as_deref()
                })
                .unwrap_or_else(|| panic!("sin texto en la opción {index}"));
            let other = (index + 1) % 3;
            let other_row = element(&elements, &choice_item_key(&anchor, other));
            let other_label = elements
                .iter()
                .find(|element| {
                    element.path.starts_with(&other_row.path)
                        && element.text.as_deref() == other_row.label.as_deref()
                })
                .unwrap_or_else(|| panic!("sin texto en la opción {other}"));
            assert!(label.text_color.is_some(), "la opción actual va sin color");
            assert_ne!(
                label.text_color, other_label.text_color,
                "la opción actual no se distingue por color de las demás"
            );
        }

        // Idioma: la marca cae en «Español» o «English» según lo guardado.
        for (language, index) in [(Language::Es, 0usize), (Language::En, 1)] {
            let prefs = Preferences {
                language,
                ..Preferences::default()
            };
            let settings = Settings::with_preferences(prefs, Arc::new(|_: SettingsAction| {}));
            let model = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
            match &find(&model, "idioma").control {
                Control::Choice(items, selected) => {
                    assert_eq!(*selected, index);
                    assert_eq!(items, &language_choice(language).0);
                }
                other => panic!("idioma no es una elección: {other:?}"),
            }
        }
    }

    #[test]
    fn choosing_with_the_mouse_emits_the_same_action_and_closes() {
        let (settings, log) = recording(Preferences::default(), Section::Apariencia);
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.state.open_choice_at(Section::Apariencia, "tema", 0);
        runtime.frame(0.0);

        let key = choice_item_key(&row_key(Section::Apariencia, "tema"), 1);
        runtime.click(&key);

        assert_eq!(runtime.state.preferences().theme, Theme::Light);
        assert_eq!(runtime.state.open_choice(), None, "elegir cierra el popup");
        assert_eq!(
            emitted(&log),
            vec![SettingsAction::SetTheme(Theme::Light)],
            "una sola acción, la misma que el control"
        );

        // Clic en la fila abierta: el scrim cierra (toggle) sin emitir nada.
        let anchor = row_key(Section::Apariencia, "tema");
        runtime.state.open_choice_at(Section::Apariencia, "tema", 1);
        runtime.frame(0.0);
        runtime.click(&anchor);
        assert_eq!(
            runtime.state.open_choice(),
            None,
            "clic en la fila abierta cierra"
        );

        // Cerrado, un clic en la fila lo abre con la opción persistida.
        runtime.frame(0.0);
        runtime.click(&anchor);
        assert_eq!(
            runtime.state.open_choice(),
            Some(OpenChoice {
                section: Section::General,
                row: "tema",
                highlight: 1,
            }),
            "clic en la fila cerrada abre con la opción actual"
        );

        // Y otro clic lo vuelve a cerrar.
        runtime.frame(0.0);
        runtime.click(&anchor);
        assert_eq!(runtime.state.open_choice(), None);
        assert_eq!(
            emitted(&log),
            vec![SettingsAction::SetTheme(Theme::Light)],
            "abrir y cerrar no emite acciones"
        );
    }

    #[test]
    fn keyboard_moves_the_highlight_with_wrap_and_confirms() {
        let (settings, log) = recording(Preferences::default(), Section::Apariencia);
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.state.open_choice_at(Section::Apariencia, "tema", 0);
        runtime.frame(0.0);
        assert_eq!(
            runtime.state.open_choice().map(|open| open.highlight),
            Some(0)
        );

        for (key, expected) in [
            (Key::Down, 1usize),
            (Key::Down, 2),
            (Key::Down, 0),
            (Key::Up, 2),
        ] {
            runtime.key(KeyEvent {
                key: key.clone(),
                mods: Mods::default(),
            });
            runtime.frame(0.0);
            assert_eq!(
                runtime.state.open_choice().map(|open| open.highlight),
                Some(expected),
                "el resaltado no se movió con {key:?}"
            );
        }

        // ←/→ no cambian el valor en silencio ni mueven el resaltado.
        for key in [Key::Left, Key::Right] {
            runtime.key(KeyEvent {
                key,
                mods: Mods::default(),
            });
            runtime.frame(0.0);
            assert_eq!(
                runtime.state.open_choice().map(|open| open.highlight),
                Some(2)
            );
        }
        assert_eq!(runtime.state.preferences().theme, Theme::System);
        assert!(emitted(&log).is_empty(), "navegar no emite nada");

        // Enter confirma la opción resaltada y cierra.
        runtime.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        runtime.frame(0.0);
        assert_eq!(runtime.state.preferences().theme, Theme::System);
        assert_eq!(runtime.state.open_choice(), None);
        assert_eq!(emitted(&log), vec![SettingsAction::SetTheme(Theme::System)]);
    }

    #[test]
    fn escape_closes_the_popup_without_changing_or_emitting() {
        let (settings, log) = recording(Preferences::default(), Section::Apariencia);
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.state.open_choice_at(Section::Apariencia, "tema", 2);
        runtime.frame(0.0);
        let before = runtime.state.preferences().clone();

        runtime.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        runtime.frame(0.0);

        assert_eq!(
            runtime.state.preferences(),
            &before,
            "Escape no cambia nada"
        );
        assert_eq!(runtime.state.open_choice(), None, "Escape cierra el popup");
        assert!(emitted(&log).is_empty(), "Escape no emite ninguna acción");
    }

    /// Tab y Shift+Tab cierran la elección y siguen tabulando; Enter después
    /// ya no puede confirmar una opción que el usuario no ve (FULL-21 H1).
    #[test]
    fn tab_closes_the_choice_and_enter_no_longer_confirms_a_hidden_option() {
        let prefs = Preferences {
            theme: Theme::Light,
            ..Preferences::default()
        };
        let (settings, log) = recording(prefs, Section::Apariencia);
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.frame(0.0);
        let anchor = row_key(Section::Apariencia, "tema");

        for (mods, label) in [
            (Mods::default(), "Tab"),
            (
                Mods {
                    shift: true,
                    ..Mods::default()
                },
                "Shift+Tab",
            ),
        ] {
            runtime.update(|s, _| s.select(Section::Apariencia));
            runtime.frame(0.0);
            let target = anchor.clone();
            runtime.update(move |_, tx| tx.focus(target, true));
            runtime.frame(0.0);
            runtime.update(|s, _| s.open_choice_at(Section::Apariencia, "tema", 2));
            runtime.frame(0.0);
            assert_eq!(
                runtime.state.open_choice().map(|open| open.highlight),
                Some(2),
                "{label}: el popup no estaba abierto en «Sistema»"
            );

            let emitted_before = emitted(&log).len();
            runtime.key(KeyEvent {
                key: Key::Tab,
                mods,
            });
            runtime.frame(0.0);

            assert_eq!(
                runtime.state.open_choice(),
                None,
                "{label} no cierra la elección"
            );
            assert!(
                runtime.find(&format!("{anchor}-popup")).is_none(),
                "{label}: el popup sigue montado"
            );
            assert_eq!(
                emitted(&log).len(),
                emitted_before,
                "{label} no elige nada: {:?}",
                emitted(&log)
            );
            let elements = runtime.elements();
            let focused = elements
                .iter()
                .find(|element| element.focused)
                .and_then(|element| element.key.clone());
            assert!(focused.is_some(), "{label} no movió el foco");
            assert_ne!(
                focused.as_deref(),
                Some(anchor.as_str()),
                "{label}: el foco se quedó en la fila del popup"
            );

            // Enter actúa sobre la fila nueva, no sobre la opción «Sistema».
            runtime.key(KeyEvent {
                key: Key::Enter,
                mods: Mods::default(),
            });
            runtime.frame(0.0);
            assert_eq!(
                runtime.state.preferences().theme,
                Theme::Light,
                "{label}: Enter confirmó la opción oculta"
            );
        }
    }

    #[test]
    fn clicking_outside_closes_without_emitting() {
        let (settings, log) = recording(Preferences::default(), Section::Apariencia);
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.state.open_choice_at(Section::Apariencia, "tema", 1);
        runtime.frame(0.0);

        // Un control del panel, fuera del popup: el scrim se lleva la pulsación.
        runtime.click(&nav_key(Section::General));

        assert_eq!(runtime.state.open_choice(), None, "clic fuera cierra");
        assert_eq!(runtime.state.preferences().theme, Theme::System);
        assert!(emitted(&log).is_empty(), "cerrar no emite ninguna acción");
    }

    #[test]
    fn popup_opens_above_only_when_there_is_no_room_below() {
        assert!(
            !popup_opens_above(300.0, 300.0, 120.0),
            "cabe abajo: se abre abajo"
        );
        assert!(
            popup_opens_above(300.0, 60.0, 120.0),
            "no cabe abajo y sí arriba: se abre arriba"
        );
        assert!(
            popup_opens_above(200.0, 40.0, 500.0),
            "no cabe en ningún lado: el lado con más sitio"
        );
        assert!(
            !popup_opens_above(40.0, 200.0, 500.0),
            "no cabe en ningún lado: abajo hay más sitio"
        );
        assert!(!popup_opens_above(300.0, 300.0, 300.0), "justo cabe abajo");
    }

    #[test]
    fn popup_renders_without_clipping_in_both_themes_and_scales() {
        for dark in [true, false] {
            for scale in [1.25, 1.5, 2.0] {
                for (section, row) in [(Section::General, "idioma"), (Section::General, "tema")] {
                    let mut settings = Settings::default();
                    settings.select(section);
                    settings.open_choice_at(section, row, 0);
                    let mut runtime =
                        Runtime::new(settings, view, WINDOW_SIZE, Env::new(dark, scale));
                    runtime.frame(0.0);
                    runtime.frame(0.0);
                    let elements = runtime.elements();
                    let anchor = row_key(section, row);
                    let popup_key = format!("{anchor}-popup");
                    let popup = element(&elements, &popup_key).rect;
                    assert!(
                        popup[2] > 0.0 && popup[3] > 0.0,
                        "{row} ({dark}, x{scale}): popup sin tamaño {popup:?}"
                    );
                    assert!(
                        popup[0] >= -0.5
                            && popup[1] >= -0.5
                            && popup[0] + popup[2] <= WINDOW_SIZE.0 + 0.5
                            && popup[1] + popup[3] <= WINDOW_SIZE.1 + 0.5,
                        "{row} ({dark}, x{scale}): el popup se sale de la ventana {popup:?}"
                    );
                    let row_rect = element(&elements, &anchor).rect;
                    if row == "idioma" {
                        assert!(
                            popup[1] >= row_rect[1] + row_rect[3] - 0.5,
                            "idioma ({dark}, x{scale}): con sitio abajo, el popup no se abre debajo"
                        );
                    }
                    for index in 0..open_items(section, row) {
                        let item = element(&elements, &choice_item_key(&anchor, index));
                        assert!(
                            item.visible[2] >= item.rect[2] - 0.5
                                && item.visible[3] >= item.rect[3] - 0.5,
                            "{row} ({dark}, x{scale}): la opción {index} se recorta {:?} de {:?}",
                            item.visible,
                            item.rect
                        );
                    }
                }
            }
        }
    }
}
