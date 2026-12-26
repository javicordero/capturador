//! Widgets y estilos compartidos de la vista del panel.
//!
//! Constructores de controles pequeños (botón de icono, botón primario,
//! chips) y helpers de tipografía/claves. Todos son
//! `pub(super)`: solo los usa el resto de `panel_view`.

use crate::{
    panel_theme::{Metrics, Palette},
    ui::State,
};
use rune::{El, Icon, TextStyle, el, icon, text};

pub(super) fn label(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

pub(super) fn icon_button(
    (palette, metrics): (&Palette, &Metrics),
    caption: &str,
    active: bool,
    glyph: &'static Icon,
    tooltip: &str,
    enabled: bool,
    action: impl Fn(&mut State, &mut rune::Tx) + 'static,
) -> El {
    let mut button = rune::row()
        .key(format!("panel-{}", glyph.name))
        .role("button")
        .label(tooltip)
        .help(tooltip)
        .h(metrics.px(26.0))
        .px(metrics.px(if caption.is_empty() { 6.0 } else { 8.0 }))
        .gap(metrics.px(5.0))
        .center()
        .radius(metrics.radius_sm())
        .fill(if active {
            palette.surface_active
        } else if caption.is_empty() {
            palette.window_opaque
        } else {
            palette.surface
        })
        .disabled(!enabled)
        .focusable(enabled);
    if enabled {
        button = button
            .hover_fill(palette.surface_hover)
            .on_press(move |s: &mut State, tx: &mut rune::Tx| action(s, tx));
    }
    let ink = if !enabled {
        palette.text_tertiary
    } else if active {
        palette.accent
    } else {
        palette.text_secondary
    };
    button = button.child(icon(glyph, metrics.px(15.0)).color(ink));
    if !caption.is_empty() {
        button = button.child(text(caption).font(label(11.5, 550.0)).color(
            if enabled && !active {
                palette.text
            } else {
                ink
            },
        ));
    }
    button
}

pub(super) fn primary_button(
    palette: &Palette,
    metrics: &Metrics,
    glyph: &'static Icon,
    label_text: &str,
    enabled: bool,
    action: impl Fn(&mut State, &mut rune::Tx) + 'static,
) -> El {
    let mut button = el()
        .key("panel-capture")
        .role("button")
        .label(label_text)
        .h(metrics.px(30.0))
        .px(metrics.px(11.0))
        .center_y()
        .gap(metrics.px(6.0))
        .radius(metrics.radius_md())
        .fill(if enabled {
            palette.accent
        } else {
            palette.surface
        })
        .hover_fill(if enabled {
            palette.accent_hover
        } else {
            palette.surface
        })
        .disabled(!enabled)
        .focusable(enabled);
    if enabled {
        button = button.on_press(move |s: &mut State, tx: &mut rune::Tx| action(s, tx));
    }
    button
        .child(icon(glyph, metrics.px(15.0)).color(if enabled {
            palette.on_accent
        } else {
            palette.text_tertiary
        }))
        .child(text(label_text).font(label(12.0, 600.0)).color(if enabled {
            palette.on_accent
        } else {
            palette.text_tertiary
        }))
}

pub(super) fn chip(
    palette: &Palette,
    metrics: &Metrics,
    glyph: &'static Icon,
    label_text: &str,
    tooltip: &str,
    active: bool,
    action: impl Fn(&mut State, &mut rune::Tx) + 'static,
) -> El {
    el().grow(1.0)
        .center()
        .key(format!("panel-chip-{}", chip_slug(label_text)))
        .role("button")
        // El texto visible es corto; la etiqueta accesible y el tooltip llevan
        // la explicación completa (no solo el hover).
        .label(tooltip)
        .help(tooltip)
        .h(metrics.px(26.0))
        .px(metrics.px(8.0))
        .center_y()
        .gap(metrics.px(5.0))
        .radius(metrics.radius_sm())
        .fill(if active {
            palette.surface_active
        } else {
            palette.surface
        })
        .hover_fill(palette.surface_hover)
        .focusable(true)
        .on_press(move |s: &mut State, tx: &mut rune::Tx| action(s, tx))
        .child(icon(glyph, metrics.px(13.0)).color(if active {
            palette.accent
        } else {
            palette.text_secondary
        }))
        .child(text(label_text).font(label(11.0, 500.0)).color(if active {
            palette.text
        } else {
            palette.text_secondary
        }))
}

pub(super) fn chip_slug(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}
