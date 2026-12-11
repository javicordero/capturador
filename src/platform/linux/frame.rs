//! Silueta redondeada y sincronización con el compositor en Linux.
//!
//! En X11 el recorte se aplica con la extensión Shape sobre el XID de la
//! ventana; en Wayland no hay recorte del lado del servidor y la tarjeta
//! transparente ya dibuja el redondeo.
//!
//! Pendiente de compilar en un Linux real: se escribió contra las firmas de
//! x11rb 0.13.2.

use rune::WindowHandle;
use x11rb::protocol::{
    shape::{ConnectionExt as _, SK, SO},
    xproto::{ClipOrdering, ConnectionExt as _, Rectangle},
};

use super::x11;
use crate::platform::{
    geometry::{dpi_from_scale, region_radius_px, rounded_rect_rows},
    session,
};

/// Recorta la silueta nativa de window a un rectángulo redondeado de
/// radius_pt con la extensión Shape.
///
/// Debe correr en el hilo de UI de Rune (el dueño de la ventana). Una ventana
/// cerrada, un servidor sin Shape o una petición rechazada devuelven Err.
pub fn round_window(window: &WindowHandle, radius_pt: f32) -> Result<(), String> {
    if !session::current().is_x11() {
        // Wayland no tiene recorte de servidor: el contenido transparente ya
        // dibuja el redondeo y no hay XID que recortar. Sin sesión X11
        // confirmada tampoco se abre una conexión a ciegas.
        return Ok(());
    }
    let xid = x11::window_id(window)?;
    let dpi = window
        .placement()
        .map(|placement| dpi_from_scale(placement.scale))
        .unwrap_or(96);
    let radius = region_radius_px(radius_pt, dpi);
    x11::connection::with_connection(|conn| {
        let geometry = conn.connection.get_geometry(xid)?.reply()?;
        let rectangles: Vec<Rectangle> = rounded_rect_rows(
            (u32::from(geometry.width), u32::from(geometry.height)),
            radius.max(0) as u32,
        )
        .into_iter()
        .map(|(x, y, width, height)| Rectangle {
            x,
            y,
            width,
            height,
        })
        .collect();
        if rectangles.is_empty() {
            return Ok(());
        }
        conn.connection
            .shape_rectangles(
                SO::SET,
                SK::BOUNDING,
                ClipOrdering::UNSORTED,
                xid,
                0,
                0,
                &rectangles,
            )?
            .check()?;
        Ok(())
    })
}

/// No-op documentado: solo DWM redondea el marco nativo de una ventana.
pub fn request_rounded_corners(_window: &WindowHandle) -> Result<(), String> {
    Ok(())
}

/// Confirma que el servidor X11 procesó lo enviado antes de capturar.
///
/// En Wayland es un no-op documentado: el compositor confirma con el commit y
/// la frame callback de Rune. Es best effort y nunca bloquea más de un
/// round-trip.
pub fn sync_compositor() -> Result<(), String> {
    if !session::current().is_x11() {
        return Ok(());
    }
    x11::connection::sync()
}
