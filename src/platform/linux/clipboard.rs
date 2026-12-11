//! Portapapeles del worker en Linux.
//!
//! Stub honesto de L1: la publicación real (arboard en X11, wl-clipboard-rs en
//! Wayland, con un dueño de selección vivo) llega en L2. Hasta entonces cada
//! operación devuelve el error explícito; nunca un éxito fingido.
//!
//! Pendiente de compilar en un Linux real.

use crate::platform::ClipboardFormat;

/// Propietario del portapapeles en Linux.
///
/// Sin ventana oculta: en X11 el dueño de la selección es el proceso (y debe
/// seguir vivo para servirla); en Wayland lo gestiona el compositor. El tipo
/// conserva la superficie del backend Win32 para que el llamador compile igual.
pub struct ClipboardOwner;

/// Bloque de portapapeles en memoria, ya serializado.
pub struct ClipboardBlock(Vec<u8>);

impl ClipboardBlock {
    /// Reserva len bytes y los rellena en sitio, igual que el backend Win32.
    pub fn with_len(
        len: usize,
        fill: impl FnOnce(&mut [u8]) -> Result<(), String>,
    ) -> Result<Self, String> {
        if len == 0 {
            return Err("Bloque de portapapeles vacío".to_string());
        }
        let mut data = vec![0; len];
        fill(&mut data)?;
        Ok(Self(data))
    }

    /// Bytes del bloque, solo para las pruebas de serialización.
    #[cfg(test)]
    pub fn bytes(&self) -> Vec<u8> {
        self.0.clone()
    }
}

impl ClipboardOwner {
    /// L2 implementará la publicación; hoy no hay selección que servir.
    pub fn publish(
        &self,
        _expected_sequence: u32,
        _formats: &mut [(ClipboardFormat, ClipboardBlock)],
    ) -> Result<(), String> {
        Err("el portapapeles de Linux aún no está implementado".to_string())
    }
}

/// Secuencia del portapapeles: X11 no tiene contador y Wayland tampoco lo
/// expone de forma portable. 0 = desconocida; la guarda de carrera es best
/// effort.
pub fn clipboard_sequence() -> u32 {
    0
}

/// Sin portapapeles implementado no se ejecuta la escritura.
pub fn with_clipboard_owner<R>(
    _write: impl FnOnce(&ClipboardOwner) -> Result<R, String>,
) -> Result<R, String> {
    Err("el portapapeles de Linux aún no está implementado".to_string())
}
