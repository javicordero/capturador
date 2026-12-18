//! Control del extremo derecho de una fila (valor, elección, botón,
//! interruptor y atajo) y presupuesto de ancho.
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use super::look::{
    CONTENT_PADDING, CONTROL_WIDTH, ROW_GAP, ROW_ICON, ROW_PADDING_X, SIDEBAR_WIDTH,
    STATIC_VALUE_WIDTH, TYPE_DESC, TYPE_VALUE, focus_tint,
};
use super::*;
use crate::panel_theme;
use crate::settings::NoticeKind;
use crate::settings_texts::{self, Lang};
use rune::{
    el, icon, row, spacer, text,
    tok::{motion, type_},
};

// ---------------------------------------------------------------------------
// Presupuesto de ancho del extremo de la fila
// ---------------------------------------------------------------------------

/// Ancho máximo (sin escalar) del extremo derecho de una fila según su control.
///
/// Los controles interactivos (chip, botón, interruptor, atajo) miden lo que
/// miden; los valores estáticos son texto libre y necesitan más sitio para no
/// cortar estados como «Registro aceptado por Windows: 3/3 atajos.».
pub(super) fn right_budget_points(control: &Control) -> f32 {
    match control {
        Control::Static => STATIC_VALUE_WIDTH,
        Control::Choice(..)
        | Control::Button { .. }
        | Control::Toggle(_)
        | Control::Hotkey { .. } => CONTROL_WIDTH,
    }
}

/// `right_budget_points` ya escalado para el fotograma.
pub(super) fn right_budget(control: &Control, look: &Look) -> f32 {
    look.metrics.px(right_budget_points(control))
}

/// Ancho útil (en puntos) para etiqueta + extremo dentro de una tarjeta, a la
/// anchura de ventana dada. Suma los mismos tokens que usa el pintado; no
/// rasteriza nada y sirve para comprobar que el presupuesto cabe.
pub fn row_inner_width(window_width: f32, look: &Look) -> f32 {
    let metrics = look.metrics;
    window_width
        - metrics.px(SIDEBAR_WIDTH)
        - look.hairline
        - metrics.px(2.0 * CONTENT_PADDING)
        - metrics.px(2.0 * ROW_PADDING_X)
        - metrics.px(ROW_ICON)
        - metrics.px(2.0 * ROW_GAP)
}

/// Ancho estimado de un valor de una línea con la tipografía de valor, sin
/// rasterizar: un avance medio de 0,55 em por carácter (cifra conservadora de
/// las cajas de sistema). Solo dimensiona presupuestos en las pruebas.
pub fn value_text_width(text: &str) -> f32 {
    text.chars().count() as f32 * TYPE_VALUE.size * 0.55
}

/// Orden de los hijos del track del interruptor: el knob va al final (a la
/// derecha) solo cuando el interruptor está activo. El track es un `row()`
/// con un relleno flexible, así que la posición sale del layout y no de un
/// desplazamiento fijo en píxeles (funciona a cualquier escala/DPI).
pub(super) fn knob_is_last(on: bool) -> bool {
    on
}

pub(super) fn control_element(
    spec: &Row,
    look: &Look,
    choice_open: bool,
    state: &SettingsViewState,
    key: &str,
) -> El {
    let palette = look.palette;
    let metrics = look.metrics;
    let lang = state.lang;

    match &spec.control {
        Control::Static => {
            // El estado puede seguir siendo largo para su presupuesto: el
            // tooltip lleva siempre el texto íntegro, sin diálogos ni estado.
            let value = spec.value.clone().unwrap_or_default();
            focus_tint(
                text(value.clone()).font(TYPE_VALUE).color(if spec.enabled {
                    palette.text_secondary
                } else {
                    palette.text_tertiary
                }),
                key,
                palette,
            )
            .max_lines(1)
            .truncate()
            .help(value)
        }
        Control::Choice(_, _) => row()
            .gap(metrics.px(6.0))
            .center_y()
            .child(
                chip(
                    focus_tint(
                        text(spec.value.clone().unwrap_or_default())
                            .font(TYPE_VALUE)
                            .color(if choice_open {
                                palette.accent
                            } else {
                                palette.text
                            }),
                        key,
                        palette,
                    )
                    .max_lines(1)
                    .truncate(),
                    look,
                )
                .border(
                    look.hairline,
                    if choice_open {
                        palette.accent.alpha(0.55)
                    } else {
                        palette.border
                    },
                )
                .fill(if choice_open {
                    palette.accent.alpha(0.12)
                } else {
                    palette.text.alpha(0.06)
                }),
            )
            .child(focus_tint(
                icon(IconRef::ChevronDown.svg(), metrics.px(12.0)).color(if choice_open {
                    palette.accent
                } else {
                    palette.text_tertiary
                }),
                key,
                palette,
            )),
        Control::Button {
            label,
            enabled,
            danger,
        } => {
            let accent = if *danger {
                palette.danger
            } else {
                palette.accent
            };
            let (text_color, fill, border) = if *enabled {
                // El tinte conserva la identidad del acento, pero la tinta es
                // el texto de la paleta: acento sobre su propio tinte no llega
                // a 4,5:1 en oscuro (contrato de THEME-CONTRAST-01).
                (palette.text, accent.alpha(0.14), accent.alpha(0.45))
            } else {
                (
                    palette.text_tertiary,
                    palette.text.alpha(0.03),
                    palette.border,
                )
            };
            row()
                .center_y()
                .px(metrics.px(8.0))
                .py(metrics.px(3.0))
                .radius(metrics.radius_sm())
                .fill(fill)
                .border(look.hairline, border)
                .motion(motion::SNAP)
                .child(
                    focus_tint(
                        text(label.clone()).font(TYPE_VALUE).color(text_color),
                        key,
                        palette,
                    )
                    .max_lines(1)
                    .truncate(),
                )
        }
        Control::Toggle(on) => {
            let knob = el()
                .size(metrics.px(14.0), metrics.px(14.0))
                .radius(metrics.px(7.0))
                .fill(if *on {
                    palette.on_accent
                } else {
                    palette.text_secondary
                })
                .motion(motion::SNAP);
            let track = row()
                .size(metrics.px(30.0), metrics.px(18.0))
                .radius(metrics.px(9.0))
                .padding(metrics.px(2.0))
                .fill(if *on {
                    palette.accent
                } else {
                    panel_theme::mix(palette.surface, palette.text_tertiary, 0.35)
                })
                .motion(motion::SNAP);
            // El knob se pinta después del relleno (a la derecha) solo cuando el
            // interruptor está activo; el layout decide la posición, no un px fijo.
            let (first, last) = if knob_is_last(*on) {
                (spacer(), knob)
            } else {
                (knob, spacer())
            };
            track.child(first).child(last)
        }
        Control::Hotkey { value, capturing } => {
            if *capturing {
                let label = settings_texts::label("settings.hotkeys.capturing", lang);
                let hint = settings_texts::hint("settings.hotkeys.capturing", lang).unwrap_or("");
                focus_tint(
                    text(format!("{label}. {hint}"))
                        .font(TYPE_VALUE)
                        .color(palette.accent),
                    key,
                    palette,
                )
            } else {
                let mut caps = row().gap(metrics.px(4.0)).center_y();
                for cap in keycaps(value, lang) {
                    caps = caps.child(chip(
                        focus_tint(
                            text(cap).font(type_::MONO_CAPTION).color(palette.text),
                            key,
                            palette,
                        ),
                        look,
                    ));
                }
                caps
            }
        }
    }
}

pub(super) fn chip(content: El, look: &Look) -> El {
    let palette = look.palette;
    let metrics = look.metrics;
    row()
        .center_y()
        .px(metrics.px(7.0))
        .py(metrics.px(2.0))
        .radius(metrics.radius_sm())
        // Opaco (el mismo tono que el tinte al 6 % sobre la tarjeta): sobre la
        // píldora de foco el fondo del chip no cambia y el texto de foco se
        // mide contra un color conocido.
        .fill(panel_theme::mix(palette.card_fill, palette.text, 0.06))
        .border(look.hairline, palette.border)
        .motion(motion::SNAP)
        .child(content)
}

pub(super) fn notice_bar(kind: NoticeKind, notice: &str, look: &Look) -> El {
    let palette = look.palette;
    let metrics = look.metrics;
    let color = match kind {
        NoticeKind::Info => palette.accent,
        NoticeKind::Warning => panel_theme::mix(palette.accent, palette.danger, 0.45),
        NoticeKind::Error => palette.danger,
    };

    row()
        .w_full()
        .gap(metrics.px(8.0))
        .px(metrics.px(12.0))
        .py(metrics.px(8.0))
        .radius(metrics.radius_md())
        .fill(color.alpha(0.12))
        .border(look.hairline, color.alpha(0.4))
        .motion(motion::SNAP)
        .child(
            el().size(metrics.px(6.0), metrics.px(6.0))
                .radius(metrics.px(3.0))
                .fill(color),
        )
        .child(
            text(notice.to_owned())
                .font(TYPE_DESC)
                .color(palette.text)
                .w_full()
                .max_lines(2)
                .truncate(),
        )
}

/// Partes de un atajo para dibujarlas como teclas.
pub(super) fn keycaps(value: &str, lang: Lang) -> Vec<String> {
    let value = value.trim();
    if value.is_empty() {
        return vec![settings_texts::label("settings.status.hotkey_unassigned", lang).to_string()];
    }
    value
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel_theme::Palette;
    use crate::preferences::Theme;
    use crate::settings::Section;
    use crate::settings_view::test_support::*;
    use rune::Color;
    use rune::{ElementInfo, Env, Runtime};
    use std::borrow::Cow;

    #[test]
    fn static_values_get_a_wider_budget_than_interactive_controls() {
        let look = Look::for_theme(true, 1.0);
        let button = Control::Button {
            label: Cow::Borrowed("Aplicar"),
            enabled: true,
            danger: false,
        };
        let value_width = right_budget(&Control::Static, &look);
        let control_width = right_budget(&button, &look);

        assert_eq!(value_width, STATIC_VALUE_WIDTH);
        assert_eq!(control_width, CONTROL_WIDTH);
        assert!(
            value_width > control_width,
            "el valor estático necesita más sitio que un control interactivo"
        );

        // El presupuesto cabe en una tarjeta a la ventana por defecto (800×640)
        // sin comerse la etiqueta: la etiqueta trunca con su tooltip si aprieta.
        let inner = row_inner_width(WINDOW_SIZE.0, &look);
        assert!(
            inner > value_width,
            "sin presupuesto: {inner} <= {value_width}"
        );
        assert!(
            inner - value_width >= MIN_LABEL_WIDTH,
            "la etiqueta se queda sin sitio: {inner} - {value_width}"
        );

        // Y cubre el estado largo que se truncaba con el presupuesto anterior.
        let needed = value_text_width(LONG_HOTKEY_STATUS);
        assert!(
            needed > control_width,
            "el caso reportado debería haberse truncado antes: {needed}"
        );
        assert!(
            needed <= value_width,
            "el estado sigue sin caber: {needed} > {value_width}"
        );

        // El escalado del fotograma se aplica al presupuesto, no al revés.
        let scaled = Look::for_theme(true, 1.5);
        assert_eq!(
            right_budget(&Control::Static, &scaled),
            STATIC_VALUE_WIDTH * 1.5
        );
    }

    /// Track del interruptor de la fila `key` y sus hijos directos, en orden
    /// de árbol (el orden de `Runtime::elements` es el de recorrido).
    fn toggle_of(elements: &[ElementInfo], key: &str) -> (ElementInfo, Vec<ElementInfo>) {
        let row = elements
            .iter()
            .find(|element| element.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("falta la fila {key}"));
        let below = |path: &str, element: &ElementInfo| {
            element.path.len() > path.len()
                && element.path.starts_with(path)
                && element.path.as_bytes()[path.len()] == b'/'
        };
        let track = elements
            .iter()
            .find(|element| {
                below(&row.path, element)
                    && (element.rect[2] - 30.0).abs() < 0.5
                    && (element.rect[3] - 18.0).abs() < 0.5
                    && (element.radius - 9.0).abs() < 0.5
            })
            .unwrap_or_else(|| panic!("falta el track de {key}"));
        let children = elements
            .iter()
            .filter(|element| {
                below(&track.path, element)
                    && element.path[track.path.len() + 1..].find('/').is_none()
            })
            .cloned()
            .collect();
        (track.clone(), children)
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.5
    }

    fn same_color(a: Color, b: Color) -> bool {
        [a.r, a.g, a.b, a.a]
            .iter()
            .zip([b.r, b.g, b.b, b.a].iter())
            .all(|(x, y)| (x - y).abs() < 1e-4)
    }

    /// Comprueba en el árbol pintado que el knob es el último hijo (y queda a
    /// la derecha) cuando el interruptor está activo, y el primero (izquierda)
    /// cuando no; que no se recorta y que el track lleva el color de su estado.
    fn assert_toggle(elements: &[ElementInfo], key: &str, on: bool, palette: &Palette) {
        let (track, children) = toggle_of(elements, key);
        assert_eq!(
            children.len(),
            2,
            "{key}: el track debería tener knob y relleno, y tiene {} hijos",
            children.len()
        );
        let is_knob =
            |element: &ElementInfo| near(element.rect[2], 14.0) && near(element.rect[3], 14.0);
        assert_eq!(
            children.iter().filter(|element| is_knob(element)).count(),
            1,
            "{key}: no hay un único knob de 14×14"
        );
        let knob = children
            .iter()
            .find(|element| is_knob(element))
            .expect("knob");
        let knob_goes_last = is_knob(children.last().expect("último hijo"));
        assert_eq!(
            knob_goes_last,
            on,
            "{key}: con on={on} el knob {} el último hijo",
            if knob_goes_last { "es" } else { "no es" }
        );
        assert_eq!(knob_goes_last, knob_is_last(on), "helper y árbol discrepan");

        // Sin recorte y siempre dentro del track, sea cual sea el estado.
        assert!(
            knob.rect[0] >= track.rect[0] - 0.5
                && knob.rect[0] + knob.rect[2] <= track.rect[0] + track.rect[2] + 0.5
                && knob.rect[1] >= track.rect[1] - 0.5
                && knob.rect[1] + knob.rect[3] <= track.rect[1] + track.rect[3] + 0.5,
            "{key}: el knob se sale del track: {:?} fuera de {:?}",
            knob.rect,
            track.rect
        );
        assert!(
            near(knob.visible[2], knob.rect[2]) && near(knob.visible[3], knob.rect[3]),
            "{key}: el knob se recorta: visible {:?} de {:?}",
            knob.visible,
            knob.rect
        );

        // La posición sale del layout: derecha si está activo, izquierda si no.
        let middle = track.rect[0] + track.rect[2] / 2.0;
        let knob_middle = knob.rect[0] + knob.rect[2] / 2.0;
        if on {
            assert!(
                knob_middle > middle,
                "{key}: activo y el knob no está a la derecha ({:?} en {:?})",
                knob.rect,
                track.rect
            );
        } else {
            assert!(
                knob_middle < middle,
                "{key}: inactivo y el knob no está a la izquierda ({:?} en {:?})",
                knob.rect,
                track.rect
            );
        }

        let expected = if on {
            palette.accent
        } else {
            panel_theme::mix(palette.surface, palette.text_tertiary, 0.35)
        };
        assert!(
            same_color(track.fill, expected),
            "{key}: con on={on} el track es {:?} y debería ser {:?}",
            track.fill,
            expected
        );
    }

    #[test]
    fn toggle_knob_is_last_when_on_and_first_when_off_in_both_themes() {
        for dark in [true, false] {
            let theme = if dark { Theme::Dark } else { Theme::Light };
            let palette = Look::for_theme(dark, 1.0).palette;
            for on in [true, false] {
                let settings = settings_with(on, theme);
                let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(dark, 1.0));
                runtime.frame(0.0);
                let elements = runtime.elements();
                assert_toggle(
                    &elements,
                    &row_key(Section::General, "auto-ocultar"),
                    on,
                    &palette,
                );
            }
        }
    }

    #[test]
    fn toggle_knob_stays_inside_the_track_at_higher_scales() {
        for scale in [1.25, 1.5, 2.0] {
            for on in [true, false] {
                let settings = settings_with(on, Theme::Dark);
                let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, scale));
                runtime.frame(0.0);
                let elements = runtime.elements();
                assert_toggle(
                    &elements,
                    &row_key(Section::General, "auto-ocultar"),
                    on,
                    &Look::for_theme(true, scale).palette,
                );
            }
        }
    }

    #[test]
    fn toggle_shows_the_persisted_state_of_each_row() {
        for on in [false, true] {
            let settings = settings_with(on, Theme::Dark);
            let model = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
            match &find(&model, "auto-ocultar").control {
                Control::Toggle(shows) => assert_eq!(
                    *shows, on,
                    "auto-ocultar muestra {shows} y las preferencias guardan {on}"
                ),
                other => panic!("auto-ocultar no es un interruptor: {other:?}"),
            }

            // Y lo pintado coincide con el modelo: knob a la derecha solo si on.
            let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
            runtime.frame(0.0);
            let elements = runtime.elements();
            let palette = Look::for_theme(true, 1.0).palette;
            assert_toggle(
                &elements,
                &row_key(Section::General, "auto-ocultar"),
                on,
                &palette,
            );
        }
    }
}
