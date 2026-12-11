//! Host de atajos globales en Linux.
//!
//! Rune cubre el atajo de ventana (X11 grabs o portal GlobalShortcuts). El
//! host de hilo solo existe para la tecla desnuda de Impr Pant en Win32:
//! fuera de Windows no hay registro y spawn devuelve Unsupported.
//!
//! Pendiente de compilar en un Linux real.

pub use crate::platform::HotkeyError;

/// Host de atajos de hilo: no existe en Linux.
#[derive(Debug)]
pub struct ThreadHotkey;

impl ThreadHotkey {
    /// Sin RegisterHotKey no hay host: el mismo error explícito que el mock.
    pub fn spawn(
        _modifiers: u32,
        _vk: u16,
        _on_trigger: Box<dyn Fn() + Send + 'static>,
    ) -> Result<Self, HotkeyError> {
        Err(HotkeyError::Unsupported)
    }

    /// Sin hilo no hay nada que parar; idempotente como el host real.
    pub fn stop(&mut self) {}
}
