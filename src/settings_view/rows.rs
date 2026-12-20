//! Pintado de una fila y su teclado: foco, control del extremo derecho y
//! navegación entre filas interactivas.
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use super::api::apply;
use super::control::{control_element, right_budget};
use super::keys::row_key;
use super::look::{
    ROW_GAP, ROW_HEIGHT, ROW_HEIGHT_DESC, ROW_ICON, ROW_PADDING_X, TYPE_DESC, TYPE_ROW, TYPE_VALUE,
    focus_icon_tint, focus_tint, focused_fill,
};
use super::state::lang_from;
use super::*;
use crate::settings::{self, NoticeKind, Settings, SettingsAction};
use crate::settings_texts::{self, Lang};
use rune::{Key, KeyEvent, Tx, col, icon, text, tok::motion};

pub(super) fn nearest_interactive_row(rows: &[&Row], from: usize, delta: isize) -> Option<usize> {
    let mut index = from as isize + delta;
    while (0..rows.len() as isize).contains(&index) {
        let candidate = rows[index as usize];
        if row_is_interactive(candidate) {
            return Some(index as usize);
        }
        index += delta;
    }
    None
}

/// Si la fila entera recibe foco. Un campo de texto enfoca su input, no la fila,
/// así que la navegación ↑/↓ lo salta (Tab sí llega a él).
pub(super) fn row_is_interactive(row: &Row) -> bool {
    row.enabled && !matches!(row.control, Control::Static)
}

pub(super) fn row_element(
    model: &Model,
    flat: &[&Row],
    index: usize,
    spec: &Row,
    state: &SettingsViewState,
    look: &Look,
) -> El {
    let palette = look.palette;
    let metrics = look.metrics;
    let key = row_key(model.section, spec.id);
    let has_description = spec.description.is_some();
    let interactive = row_is_interactive(spec);

    let activation = SettingsView::activate(model, index);
    let left = SettingsView::step(model, index, -1);
    let right = SettingsView::step(model, index, 1);
    let prev = nearest_interactive_row(flat, index, -1)
        .map(|previous| row_key(model.section, flat[previous].id));
    let next = nearest_interactive_row(flat, index, 1)
        .map(|following| row_key(model.section, flat[following].id));

    let focused = state.focused_row == Some(index);
    let choice_open = state
        .open_choice
        .is_some_and(|open| open.section == model.section && open.row == spec.id);
    let mut line = rune_settings::field()
        .w_full()
        .min_h(metrics.px(if has_description {
            ROW_HEIGHT_DESC
        } else {
            ROW_HEIGHT
        }))
        .gap(metrics.px(ROW_GAP))
        .px(metrics.px(ROW_PADDING_X))
        .py(metrics.px(5.0))
        .center_y()
        .radius(metrics.px(7.0))
        .key(key.clone())
        .motion(motion::SNAP);

    if focused {
        line = line.fill(focused_fill(palette));
    }
    // El tooltip se ancla a la etiqueta, no a la fila entera: si colgara de la
    // fila, al pasar por el control aparecería encima del valor vecino.
    let row_tooltip = spec.tooltip.clone();

    let switch = matches!(spec.control, Control::Toggle(_));
    let button = matches!(spec.control, Control::Button { .. });
    // Un botón deshabilitado conserva rol y etiqueta («no disponible») para que
    // el lector lo anuncie; solo deja de ser enfocable. Un interruptor
    // deshabilitado hace lo mismo y conserva su estado.
    if interactive || (!spec.enabled && (switch || button)) {
        line = line
            .role(if switch { "switch" } else { "button" })
            .label(spec.a11y_label(state.lang))
            .description_static(match state.lang {
                Lang::Es => "Fila de Ajustes",
                Lang::En => "Settings row",
            });
        if let Control::Toggle(on) = &spec.control {
            line = line.checked(*on);
        }
        if spec.enabled {
            let press = activation.clone();
            let keyed = activation.clone();
            line = line
                .focusable(true)
                // Igual que en la barra lateral: píldora de relleno, sin anillo.
                .focus_fill(palette.focus_fill)
                .no_focus_ring()
                .on_press_tx(move |s: &mut Settings, _tx: &mut Tx| {
                    if let Some(action) = &press {
                        apply(s, action);
                    }
                })
                .on_key(move |s: &mut Settings, event: &KeyEvent, tx: &mut Tx| {
                    row_key_event(s, event, tx, &keyed, &left, &right, &prev, &next)
                });
        } else {
            // Rol conservado, pero sin foco ni acción: un control apagado no
            // responde y no entra en el orden de tabulación.
            line = line.aria_disabled(true).focusable(false);
        }
    }

    let mut column = col().grow(1.0).min_w(0.0).gap(metrics.px(1.0));
    if let Some(tooltip) = row_tooltip {
        column = column.help(tooltip);
    }
    column = column.child(
        focus_tint(
            text(spec.label.clone())
                .font(TYPE_ROW)
                .color(if spec.enabled {
                    palette.text
                } else {
                    palette.text_tertiary
                }),
            &key,
            palette,
        )
        .max_lines(1)
        .truncate()
        .w_full(),
    );
    if let Some(description) = &spec.description {
        column = column.child(
            focus_tint(
                text(description.clone())
                    .font(TYPE_DESC)
                    .color(palette.text_secondary),
                &key,
                palette,
            )
            .max_lines(1)
            .truncate()
            .w_full(),
        );
    }

    let mut line = line
        .child(focus_icon_tint(
            icon(spec.icon.svg(), metrics.px(ROW_ICON)).color(if spec.enabled {
                palette.text_secondary
            } else {
                palette.text_tertiary
            }),
            &key,
            palette,
        ))
        .child(column);
    // Un botón puede llevar delante su estado corto:
    // texto real de una línea, con el íntegro en el tooltip. Los demás botones
    // no tienen valor y no pintan nada.
    if let (Control::Button { .. }, Some(status)) = (&spec.control, &spec.value) {
        line = line.child(
            focus_tint(
                text(status.clone())
                    .font(TYPE_VALUE)
                    .color(if spec.enabled {
                        palette.text_secondary
                    } else {
                        palette.text_tertiary
                    }),
                &key,
                palette,
            )
            .max_lines(1)
            .truncate()
            .help(status.clone()),
        );
    }
    line.child(
        control_element(spec, look, choice_open, state, &key)
            .max_w(right_budget(&spec.control, look))
            .min_w(0.0),
    )
}

pub(super) fn row_key_event(
    s: &mut Settings,
    event: &KeyEvent,
    tx: &mut Tx,
    activation: &Option<RowAction>,
    left: &Option<RowAction>,
    right: &Option<RowAction>,
    prev: &Option<String>,
    next: &Option<String>,
) -> bool {
    // Captura de atajo en curso: la fila enfocada se lleva la pulsación.
    if let Some(field) = s.capturing() {
        return match &event.key {
            Key::Escape => {
                s.cancel_capture();
                true
            }
            Key::Modifier { .. } => false,
            _ => match settings::chord_spec_from_event(event) {
                Some(spec) => {
                    s.dispatch(SettingsAction::SetHotkey { field, value: spec });
                    true
                }
                None => {
                    let lang = lang_from(s.preferences().language);
                    let label = settings_texts::label("settings.notice.key_unusable", lang);
                    let hint =
                        settings_texts::hint("settings.notice.key_unusable", lang).unwrap_or("");
                    s.set_notice(NoticeKind::Warning, format!("{label}. {hint}"));
                    true
                }
            },
        };
    }

    match &event.key {
        Key::Up => match prev {
            Some(key) => {
                tx.focus(key.clone(), true);
                true
            }
            None => false,
        },
        Key::Down => match next {
            Some(key) => {
                tx.focus(key.clone(), true);
                true
            }
            None => false,
        },
        Key::Enter => {
            if let Some(action) = activation {
                apply(s, action);
            }
            true
        }
        Key::Text(content) if content.as_str() == " " => {
            if let Some(action) = activation {
                apply(s, action);
            }
            true
        }
        Key::Left => match left {
            Some(action) => {
                apply(s, action);
                true
            }
            None => false,
        },
        Key::Right => match right {
            Some(action) => {
                apply(s, action);
                true
            }
            None => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Section;
    use crate::settings_view::test_support::*;

    #[test]
    fn arrow_navigation_walks_interactive_rows() {
        let model = model_of(Section::General);
        let rows = model.flat();
        let language = index_of(&model, "idioma");
        let theme = index_of(&model, "tema");
        let startup = index_of(&model, "inicio-sesion");

        assert_eq!(
            nearest_interactive_row(&rows, language, 1),
            Some(theme),
            "↓ pasa a la siguiente fila"
        );
        assert_eq!(
            nearest_interactive_row(&rows, startup, -1),
            Some(theme),
            "↑ vuelve a la anterior"
        );
        assert_eq!(
            nearest_interactive_row(&rows, rows.len() - 1, 1),
            None,
            "el final no inventa destino"
        );
    }
}
