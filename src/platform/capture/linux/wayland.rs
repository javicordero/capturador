//! Wayland: detección de sesión y límites honestos.
//!
//! Wayland no permite leer la pantalla desde un cliente normal: la única vía
//! sancionada es el portal `org.freedesktop.portal.Screenshot` (fase posterior).
//! Mientras no exista, cada entrada devuelve un `Err` con el motivo. Nunca
//! `Ok(None)`: eso significa que el usuario canceló, no que la plataforma no
//! pueda capturar.

use crate::platform::capture::{CaptureMode, Region};
use crate::platform::session::Session;

/// Mensaje único de límites: nombra la capacidad que falta, no una captura falsa.
pub(crate) const LIMITS: &str = "La captura de pantalla en Wayland necesita el portal org.freedesktop.portal.Screenshot, que todavía no está implementado; no se simula la captura.";

/// ¿La sesión es Wayland? Función pura sobre [`Session`], probada en todo host.
pub(crate) fn is_wayland(session: Session) -> bool {
    session.is_wayland()
}

/// Sesión actual del proceso.
pub(crate) fn is_active() -> bool {
    is_wayland(crate::platform::session::current())
}

/// Sin captura en Wayland: `Err` explícito, nunca cancelación.
pub fn capture(_mode: CaptureMode) -> Result<Option<Region>, String> {
    Err(LIMITS.to_string())
}

/// Sin selector interactivo en Wayland: `Err` explícito.
pub fn select_region() -> Result<Option<Region>, String> {
    Err(LIMITS.to_string())
}

/// Sin sonda de diagnóstico que alimentar: no-op.
pub fn diag_mark_external(_name: &'static str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_wayland_session_is_claimed_as_wayland() {
        assert!(is_wayland(Session::Wayland));
        assert!(!is_wayland(Session::X11));
        assert!(!is_wayland(Session::Unknown));
    }

    #[test]
    fn wayland_capture_is_an_explicit_error_naming_the_portal() {
        for mode in [
            CaptureMode::Region,
            CaptureMode::Window,
            CaptureMode::Monitor,
            CaptureMode::Primary,
            CaptureMode::Desktop,
        ] {
            let error = capture(mode).expect_err("Wayland no simula captura");
            assert!(error.contains("Screenshot"), "{error}");
            assert!(error.contains("portal"), "{error}");
        }
        let error = select_region().expect_err("Wayland no simula selector");
        assert_eq!(error, LIMITS);
    }

    #[test]
    fn wayland_diag_mark_is_a_noop() {
        diag_mark_external("t_entry");
    }
}
