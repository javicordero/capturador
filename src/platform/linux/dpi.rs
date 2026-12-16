//! Tamaño del área de cliente en Linux.

use rune::WindowHandle;

/// Rune recibe puntos lógicos y convierte a la escala de la ventana.
/// La petición es asíncrona: sin animación, para que el tamaño y el anclaje
/// de la pila correspondan al mismo estado.
pub fn fit_client_size(window: &WindowHandle, width_pt: f32, height_pt: f32) -> Result<(), String> {
    window.resize_instant((width_pt, height_pt));
    Ok(())
}
