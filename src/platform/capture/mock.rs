//! Backend mínimo de captura para pruebas y hosts no Windows.
//!
//! No captura nada: devuelve un `Err` explícito (nunca `Ok(None)`, que
//! significa cancelación del usuario) y el diagnóstico es un no-op.

use super::{CaptureMode, Region};

/// Backend sin captura real: `Err` explícito, nunca cancelación.
pub fn capture(_mode: CaptureMode) -> Result<Option<Region>, String> {
    Err("La captura de pantalla todavía no está disponible en esta plataforma.".into())
}

/// Backend sin selector real: `Err` explícito, nunca cancelación.
pub fn select_region() -> Result<Option<Region>, String> {
    Err("La captura de pantalla todavía no está disponible en esta plataforma.".into())
}

/// Backend sin captura con scroll: `Err` explícito, nunca `Ok(None)`.
///
/// `Ok(None)` significa que el usuario canceló con `Esc`; en un host sin
/// backend no se finge una cancelación, se dice que no está disponible.
pub fn live_capture() -> Result<Option<Region>, String> {
    Err("La captura con scroll en vivo no está disponible en esta plataforma.".into())
}

/// Sin reloj ni sonda que alimentar fuera de Windows.
pub fn diag_mark_external(_name: &'static str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_capture_is_an_explicit_error_not_cancellation() {
        for mode in [
            CaptureMode::Region,
            CaptureMode::Window,
            CaptureMode::Monitor,
            CaptureMode::Primary,
            CaptureMode::Desktop,
        ] {
            assert!(capture(mode).is_err());
        }
    }

    #[test]
    fn mock_region_selection_is_an_explicit_error() {
        assert!(select_region().is_err());
    }

    #[test]
    fn mock_live_capture_is_an_explicit_error_not_cancellation() {
        match live_capture() {
            Ok(value) => panic!("el mock no debe devolver {value:?}"),
            Err(message) => assert!(message.contains("scroll")),
        }
    }

    #[test]
    fn mock_diag_mark_is_a_noop() {
        diag_mark_external("t_entry");
    }
}
