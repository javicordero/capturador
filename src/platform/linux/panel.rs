//! Activación del panel en Linux.
//!
//! X11 no tiene WS_EX_NOACTIVATE: el equivalente es WM_HINTS.input = false
//! (el gestor de ventanas no le da el foco) más _NET_WM_STATE_SKIP_TASKBAR y
//! _NET_WM_STATE_ABOVE. Tras un clic deliberado se revierte el hint y se pide
//! la activación EWMH y el foco de entrada.
//!
//! Pendiente de compilar en un Linux real.

use rune::WindowHandle;

use super::x11;
use crate::platform::session;

/// Marca el panel como no-activable (true, al aparecer) o lo arma para el
/// teclado (false, tras un clic).
///
/// En Wayland es un no-op documentado: el compositor decide si la superficie
/// toma foco y no hay hint equivalente. La política de la app (armar tras el
/// clic) sigue siendo válida.
pub fn set_panel_no_activate(window: &WindowHandle, no_activate: bool) -> Result<(), String> {
    if !session::current().is_x11() {
        return Ok(());
    }
    let xid = x11::window_id(window)?;
    x11::wm::set_no_activate(xid, no_activate)
}

/// Da el teclado al panel tras un clic: input=true, _NET_ACTIVE_WINDOW y foco.
///
/// En X11 el gestor de ventanas puede ignorar la petición (se devuelve el
/// error del servidor o del round-trip). En Wayland se pide el foco a Rune y
/// se acepta que el compositor pueda no concederlo: best effort documentado.
pub fn activate_for_keyboard(window: &WindowHandle) -> Result<(), String> {
    if !session::current().is_x11() {
        window.focus();
        return Ok(());
    }
    let xid = x11::window_id(window)?;
    x11::wm::activate(xid)
}
