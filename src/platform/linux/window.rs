//! Ventanas propias en Linux: primer plano, visibilidad y puntero.
//!
//! El motor de visibilidad es el portable de platform::api; este módulo solo
//! aporta las operaciones X11/Wayland sobre WindowHandle.
//!
//! Pendiente de compilar en un Linux real.

use rune::WindowHandle;

use super::x11;
use crate::platform::{geometry::point_in_rect, session};

/// Monitor bajo el puntero: Rune resuelve el mapeo de displays en X11 y
/// Wayland, así que no se duplica aquí.
pub fn active_display() -> rune::DisplayTarget {
    rune::DisplayTarget::UnderPointer
}

/// Host Linux del motor portable de visibilidad de captura.
#[derive(Clone, Copy, Debug, Default)]
pub struct LinuxCaptureHost;

impl crate::platform::api::CaptureHost for LinuxCaptureHost {
    type Window = WindowHandle;

    fn foreground(&self) -> isize {
        if !session::current().is_x11() {
            // Sin observación global en Wayland: no se finge un primer plano.
            return 0;
        }
        x11::pointer::active_window()
            .map(|id| id as isize)
            .unwrap_or(0)
    }

    fn hide(&self, window: &WindowHandle) -> Result<Option<bool>, String> {
        // Best effort: en Linux Rune no garantiza que la ventana desaparezca
        // antes de volver (hide_now es hide); el llamador hace un round-trip
        // con sync_compositor antes de capturar.
        // Una ventana ya cerrada no está en pantalla: se salta, como en Windows.
        if window.with_raw_handle(|_| ()).is_err() {
            return Ok(None);
        }
        let focused = if !session::current().is_x11() {
            false
        } else {
            x11::window_id(window)
                .map(|xid| x11::pointer::active_window().unwrap_or(0) == xid)
                .unwrap_or(false)
        };
        window.hide_now();
        Ok(Some(focused))
    }

    fn show(&self, window: &WindowHandle, focus: bool) -> bool {
        window.show();
        if focus {
            window.focus();
            // Rune procesa la petición de foco en el bucle de UI: no se puede
            // confirmar de forma síncrona, así que no se finge que se obtuvo.
            return false;
        }
        true
    }
}

/// Ventanas propias ocultadas antes de una captura (motor portable + host X11).
pub type CaptureVisibility = crate::platform::api::CaptureVisibility<LinuxCaptureHost>;

/// Posición del cursor en píxeles físicos, si el sistema la da.
pub fn cursor_position() -> Option<(i32, i32)> {
    if !session::current().is_x11() {
        // Wayland no permite observar el puntero global.
        return None;
    }
    x11::pointer::position().ok().flatten()
}

/// true si el cursor está sobre el rectángulo de window, sin tocar el foco.
pub fn pointer_over_window(window: &WindowHandle) -> bool {
    if !session::current().is_x11() {
        // placement() no da posición en Wayland.
        return false;
    }
    let Some(cursor) = cursor_position() else {
        return false;
    };
    let Some(placement) = window.placement() else {
        return false;
    };
    point_in_rect(cursor, placement.content_position, placement.content_size)
}
