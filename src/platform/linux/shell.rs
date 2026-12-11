//! Servicios de shell del sistema en Linux.
//!
//! Stub honesto de L1; L3 implementa xdg-open y decide el resto.
//!
//! Pendiente de compilar en un Linux real.

use std::path::Path;

/// No hay una página única de ajustes de teclado en Linux.
///
/// Cada escritorio la esconde en su propio panel; se devuelve un error
/// explícito en vez de abrir otra cosa.
pub fn open_keyboard_settings_without_window() -> Result<(), String> {
    Err("Los ajustes de teclado no tienen una página única en Linux".to_string())
}

/// L3 implementará xdg-open; hoy no se finge que el archivo se abrió.
pub fn open_in_default_app(_path: &Path) -> Result<(), String> {
    Err("abrir archivos con la app predeterminada aún no está implementado en Linux".to_string())
}
