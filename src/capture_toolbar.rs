//! Piezas visuales compartidas de la captura: el vidrio de la tarjeta y su
//! barra superior de acciones.
//!
//! La ventana fijada reutiliza los mismos iconos, la misma paleta y los mismos
//! textos que la interfaz de captura (el aviso de tarjeta), en lugar de
//! inventar su propio estilo. Este módulo no abre ventanas ni toca disco.

use crate::{
    icons,
    panel_theme::{Palette, alpha, mix},
};
use rune::{Color, Cursor, El, Icon, Tx, el, icon, row};

/// Alto de la barra de acciones, en puntos.
pub const BAR_HEIGHT: f32 = 30.0;

/// Lado de cada botón de icono de la barra, en puntos.
pub const BUTTON_SIZE: f32 = 28.0;

/// Radio de las esquinas de la tarjeta de captura, en puntos.
pub const CAPTURE_CARD_RADIUS_PT: f32 = 8.0;

/// Aire interior de la tarjeta alrededor de la captura, en puntos.
pub const CARD_PADDING_PT: f32 = 3.0;

/// Relleno de vidrio de una tarjeta de captura: translúcido y claro. En oscuro
/// es un humo claro sobre el escritorio; en claro, un blanco cálido.
pub fn glass_fill(p: &Palette) -> Color {
    if p.dark {
        alpha(mix(p.surface, p.text, 0.16), 100)
    } else {
        alpha(mix(p.surface, p.text, 0.05), 120)
    }
}

/// Relleno de la barra de acciones: el vidrio del tema con más cuerpo para
/// que los iconos se lean sobre cualquier escritorio.
pub fn toolbar_fill(p: &Palette) -> Color {
    alpha(p.window_opaque, if p.dark { 225 } else { 232 })
}

/// Brillo superior del vidrio, en degradado hasta transparente.
pub fn glass_sheen(p: &Palette) -> Color {
    alpha(Color::WHITE, if p.dark { 26 } else { 60 })
}

/// Barra superior de acciones: fila de la misma altura y radio que la barra
/// de la interfaz de captura.
pub fn bar(key: impl Into<String>, p: &Palette) -> El {
    row()
        .key(key)
        .w_full()
        .h(BAR_HEIGHT)
        .center()
        .radius(6.0)
        .fill(toolbar_fill(p))
}

/// Botón de icono de la barra de captura.
///
/// `active` resalta el estado seleccionado (por ejemplo el pin cuando ya está
/// fijado); `danger` pinta la papelera con el color de peligro; `enabled`
/// permite mostrarlo deshabilitado sin perder el estilo.
pub fn action_button<S: 'static>(
    p: &Palette,
    key: impl Into<String>,
    glyph: &'static Icon,
    label: &str,
    active: bool,
    danger: bool,
    enabled: bool,
    on_press: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    let mut button = el()
        .key(key)
        .role("button")
        .label(label)
        .help(label)
        .focusable(enabled)
        .size(BUTTON_SIZE, BUTTON_SIZE)
        .radius(5.0)
        .center()
        .disabled(!enabled);
    if active {
        button = button.fill(p.surface_active);
    }
    if enabled {
        button = button
            .cursor(Cursor::Pointer)
            .hover_fill(p.surface_hover)
            .on_press_tx(move |s: &mut S, tx: &mut Tx| on_press(s, tx));
    }
    let ink = if active {
        p.accent
    } else if danger {
        p.danger
    } else if enabled {
        p.text
    } else {
        p.text_tertiary
    };
    button.child(icon(glyph, 16.0).color(ink))
}

/// Icono de arrastre de la barra (mismo catálogo que el panel).
pub fn drag_grip(p: &Palette) -> El {
    icon(&icons::DRAG, 14.0).color(p.text_secondary)
}
