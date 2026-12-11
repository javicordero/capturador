//! Virtualización de la rejilla: geometría de la tarjeta y número de columnas.
//!
//! La rejilla solo monta lo visible; estas medidas son la base del cálculo de
//! columnas y del tamaño derivado de la ventana.

use super::view::CARD_PAD;

/// Ancho de celda de la rejilla, en puntos.
pub const CARD_WIDTH: f32 = 168.0;
/// Alto de celda de la rejilla, en puntos.
pub const CARD_HEIGHT: f32 = 164.0;

pub(super) const GRID_GAP: f32 = 12.0;

/// Aire entre la tarjeta completa y el borde visible de la rejilla (anillo de
/// foco y margen de desplazamiento incluidos).
pub(super) const GRID_MARGIN: f32 = 6.0;

/// Ancho reservado para la barra de desplazamiento vertical de la rejilla.
pub(super) const GRID_SCROLLBAR_WIDTH: f32 = 12.0;

pub(super) fn grid_columns(viewport_width: f32) -> usize {
    let available = (viewport_width - 2.0 * CARD_PAD).max(CARD_WIDTH);
    (((available + GRID_GAP) / (CARD_WIDTH + GRID_GAP)).floor() as usize).max(1)
}
