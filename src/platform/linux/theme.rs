//! Tema del sistema en Linux.
//!
//! Rune ya lee el tema del escritorio (GSettings o portal) y expone
//! ColorScheme: no se duplica aquí. Stub honesto de L1; L3 lo conecta si hace
//! falta.
//!
//! Pendiente de compilar en un Linux real.

/// Devuelve el valor que Rune ya resolvió como fallback.
///
/// Un no-op honesto: no se inventa una preferencia oscura propia.
pub fn system_theme_dark(fallback: bool) -> bool {
    fallback
}
