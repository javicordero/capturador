//! Ventana flotante de la galería: tamaño derivado del contenido y opciones
//! portables y de Win32.

use rune::{WindowOptions, WindowsWindowOptions};

use super::{
    view::{CARD_PAD, HEADER_HEIGHT, SECTION_GAP, TOOLBAR_HEIGHT},
    virtualization::{CARD_HEIGHT, CARD_WIDTH, GRID_GAP, GRID_MARGIN, GRID_SCROLLBAR_WIDTH},
};

/// Tamaño inicial de la ventana flotante, en puntos (WIN-01: cliente exacto).
///
/// Se deriva del contenido real, no se elige a ojo (REV-05): el ancho suma el
/// padding exterior, las tarjetas de la fila con sus huecos y la barra de
/// desplazamiento; el alto suma padding, cabecera, toolbar, sus huecos, la
/// tarjeta completa y el margen de la rejilla. A 610×230 el cuerpo visible
/// medía 134 pt frente a los 164 de la tarjeta, y el pie (metadatos y
/// drag-out) quedaba recortado.
pub const WINDOW_SIZE: (f32, f32) = (
    CARD_PAD * 2.0
        + CARD_WIDTH * WINDOW_COLUMNS as f32
        + GRID_GAP * (WINDOW_COLUMNS as f32 - 1.0)
        + GRID_SCROLLBAR_WIDTH,
    CARD_PAD * 2.0 + HEADER_HEIGHT + TOOLBAR_HEIGHT + SECTION_GAP * 2.0 + CARD_HEIGHT + GRID_MARGIN,
);
/// Tamaño mínimo de la ventana flotante, en puntos. La ventana no es
/// redimensionable, así que el mínimo es el tamaño derivado: cualquier medida
/// menor volvería a recortar la tarjeta.
pub const WINDOW_MIN_SIZE: (f32, f32) = WINDOW_SIZE;

/// Columnas de tarjeta que muestra el tamaño inicial; el ancho se deriva de ellas.
const WINDOW_COLUMNS: usize = 3;

/// Opciones portables de la ventana de la galería (WIN-01): opaca, sin marco,
/// siempre encima y oculta al nacer. `ui.rs` la crea con estas opciones, fija
/// el cliente exacto a [`WINDOW_SIZE`] y recorta su silueta a la curva de la
/// tarjeta (`platform::round_window`).
pub fn window_options() -> WindowOptions {
    let mut options = WindowOptions::default();
    options.borderless = true;
    options.transparent = false;
    options.always_on_top = true;
    options.resizable = false;
    options.visible = false;
    options.min_size = Some(WINDOW_MIN_SIZE);
    options
}

/// Opciones Win32: ventana de herramienta fuera de la barra de tareas y de
/// Alt+Tab, sin activación al pulsar, excluida de las capturas y **sin sombra
/// nativa** (`undecorated_shadow` se deja en su valor por defecto).
pub fn windows_options() -> WindowsWindowOptions {
    WindowsWindowOptions::default()
        .tool_window(true)
        .skip_taskbar(true)
        .no_activate(true)
        .exclude_from_capture(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    use rune::{Env, Runtime};

    use crate::gallery::{
        Gallery, Item,
        view::{CARD_PAD, HEADER_HEIGHT, SECTION_GAP, TOOLBAR_HEIGHT, drag_key, item_key, view},
        virtualization::{CARD_HEIGHT, GRID_MARGIN, grid_columns},
    };

    /// REV-05: el tamaño de la ventana sale del contenido, y a 100/150/175 %
    /// la tarjeta completa (miniatura, nombre, metadatos y drag-out) cabe en el
    /// cuerpo visible de la rejilla sin recortes.
    #[test]
    fn derived_window_fits_a_full_card_with_metadata_and_drag_at_every_scale() {
        let body_height =
            WINDOW_SIZE.1 - 2.0 * CARD_PAD - 2.0 * SECTION_GAP - HEADER_HEIGHT - TOOLBAR_HEIGHT;
        assert!(
            body_height >= CARD_HEIGHT + GRID_MARGIN,
            "el alto derivado deja {body_height} pt de cuerpo para una tarjeta de {CARD_HEIGHT}: se recortaría el pie"
        );
        assert_eq!(
            grid_columns(WINDOW_SIZE.0),
            WINDOW_COLUMNS,
            "el ancho derivado debe mostrar las columnas previstas"
        );

        for scale in [1.0_f32, 1.5, 1.75] {
            let mut gallery = Gallery::with_items(
                |_, _| {},
                (1..=3)
                    .map(|id| {
                        Item::with_metadata(
                            id,
                            format!("Captura-{id}.png"),
                            SystemTime::now() - Duration::from_secs(2 * 86_400),
                            (1920, 1080),
                        )
                    })
                    .collect(),
            );
            gallery.sync_thumbnails(1.0);
            let mut runtime = Runtime::new(
                gallery,
                view,
                WINDOW_SIZE,
                Env {
                    system_dark: true,
                    scale,
                },
            );
            runtime.frame(0.0);
            let elements = runtime.elements();
            let find = |key: &str| {
                elements
                    .iter()
                    .find(|element| element.key.as_deref() == Some(key))
                    .unwrap_or_else(|| panic!("falta {key} (scale={scale})"))
            };

            let header = find("gallery-header").rect;
            let toolbar = find("gallery-toolbar").rect;
            let scroll = find("gallery-scroll").rect;
            assert!(
                header[1] + header[3] <= toolbar[1] + 0.5,
                "cabecera y toolbar se solapan (scale={scale})"
            );
            assert!(
                toolbar[1] + toolbar[3] <= scroll[1] + 0.5,
                "la toolbar invade el cuerpo (scale={scale})"
            );
            let last_toolbar = find("gallery-toolbar-close").rect;
            assert!(
                last_toolbar[0] + last_toolbar[2] <= WINDOW_SIZE.0 - CARD_PAD + 0.5,
                "la toolbar no cabe en el ancho derivado (scale={scale})"
            );

            let card = find(&item_key(1));
            let drag = find(&drag_key(1));
            let meta = elements
                .iter()
                .find(|element| {
                    element
                        .text
                        .as_deref()
                        .is_some_and(|text| text.contains("hace"))
                        && element.rect[1] >= card.rect[1]
                        && element.rect[1] < card.rect[1] + card.rect[3]
                })
                .unwrap_or_else(|| panic!("falta el pie con fecha y dimensiones (scale={scale})"));

            // La tarjeta entera cabe en el cuerpo visible, no solo en su rect teórico.
            assert!(
                card.rect[1] >= scroll[1] - 0.5,
                "la tarjeta empieza fuera del cuerpo: {:?} vs {:?} (scale={scale})",
                card.rect,
                scroll
            );
            assert!(
                card.rect[1] + card.rect[3] <= scroll[1] + scroll[3] + 0.5,
                "la tarjeta termina fuera del cuerpo: {:?} vs {:?} (scale={scale})",
                card.rect,
                scroll
            );
            for (name, element) in [("tarjeta", card), ("drag-out", drag), ("metadatos", meta)] {
                assert!(
                    (element.visible[3] - element.rect[3]).abs() < 0.5,
                    "{name} recortado: visible {:?} de {:?} (scale={scale})",
                    element.visible,
                    element.rect
                );
            }
            assert!(
                !meta.text_cut,
                "el pie con fecha y dimensiones se trunca: {:?} {:?} en {:?} (scale={scale})",
                meta.text, meta.text_size, meta.rect
            );
            assert!(
                drag.rect[1] + drag.rect[3] <= card.rect[1] + card.rect[3] + 0.5,
                "el drag-out sale de la tarjeta (scale={scale})"
            );
            assert!(
                meta.rect[1] + meta.rect[3] <= card.rect[1] + card.rect[3] + 0.5,
                "los metadatos salen de la tarjeta (scale={scale})"
            );
        }
    }
}
