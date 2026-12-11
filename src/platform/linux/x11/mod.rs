//! Helpers X11 del backend Linux.
//!
//! La conexión se abre de forma perezosa y cada operación devuelve un error
//! con mensaje de usuario; ningún módulo de este árbol abre X11 a ciegas.
//!
//! Pendiente de compilar en un Linux real.

pub(crate) mod connection;
pub(crate) mod pointer;
pub(crate) mod wm;

use rune::{WindowHandle, raw_window_handle::RawWindowHandle};

/// Identificador X11 (XID) de una ventana propia.
///
/// Acepta las dos variantes que winit devuelve en X11 (Xlib o Xcb); cualquier
/// otra (Wayland) es un error explícito.
pub(crate) fn window_id(window: &WindowHandle) -> Result<u32, String> {
    window.with_raw_handle(|raw| match raw.as_raw() {
        RawWindowHandle::Xlib(handle) => Ok(handle.window as u32),
        RawWindowHandle::Xcb(handle) => Ok(handle.window.get()),
        _ => Err("No se pudo identificar la ventana X11.".to_string()),
    })?
}
