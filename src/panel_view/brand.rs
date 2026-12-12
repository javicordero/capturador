//! Marca de la cabecera del panel.
//!
//! El icono oficial del proyecto, **sin placa**, tal como se sirve en la
//! cabecera pública y en la bandeja. El PNG se embebe desde
//! `src/assets/tray-32.png` (derivado de
//! `packaging/icons/capturador-36x32.png` con
//! `packaging/icons/build-icons.py`) y se decodifica **una sola vez por hilo
//! de UI**; después solo se clona el handle barato de [`Pixels`].
//!
//! La decisión «sin placa» está documentada en `docs/assets/README.md`. Aquí
//! no se recolorea ni se redibuja el glifo: se pinta con
//! [`El::pixels_fit`] y [`SurfaceFit::Fit`] en un cuadrado de 16×16 pt.

use std::cell::RefCell;

use rune::{El, Pixels, SurfaceFit, el};

use crate::panel_theme::Metrics;

/// PNG oficial de 32×32 embebido en el binario (bandeja y cabecera).
const BRAND_PNG: &[u8] = include_bytes!("../assets/tray-32.png");

thread_local! {
    /// Un `Pixels` por hilo de UI: el PNG se decodifica la primera vez y se
    /// reutiliza en cada reconstrucción de la vista.
    static BRAND_PIXELS: RefCell<Option<Pixels>> = const { RefCell::new(None) };
}

/// Devuelve el handle compartido del icono, decodificando el PNG solo la
/// primera vez en este hilo.
fn brand_pixels() -> Pixels {
    BRAND_PIXELS.with(|slot| {
        let mut slot = slot.borrow_mut();
        slot.get_or_insert_with(|| {
            let image = image::load_from_memory(BRAND_PNG)
                .expect("el PNG de marca embebido es válido")
                .to_rgba8();
            let (width, height) = image.dimensions();
            Pixels::from_rgba(width, height, image.into_raw())
        })
        .clone()
    })
}

/// Marca de la cabecera: el glifo oficial a 16×16, sin fondo ni placa.
pub(super) fn brand_mark(metrics: &Metrics) -> El {
    el().key("panel-brand")
        .size(metrics.px(16.0), metrics.px(16.0))
        .pixels_fit(&brand_pixels(), SurfaceFit::Fit)
}
