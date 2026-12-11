//! Tamaño exacto del área de cliente en Linux.
//!
//! Pendiente de compilar en un Linux real.

use rune::WindowHandle;

/// No-op documentado: en X11 y Wayland Rune pide el tamaño de cliente real.
///
/// La corrección de AdjustWindowRectExForDpi es un defecto Win32 (mide un
/// marco teórico con decoración); aquí el tamaño interior que pide Rune ya es
/// el que se obtiene, y el compositor decide el marco exterior. Se conserva la
/// firma para que los llamadores no tengan ramas por plataforma.
pub fn fit_client_size(
    _window: &WindowHandle,
    _width_pt: f32,
    _height_pt: f32,
) -> Result<(), String> {
    Ok(())
}
