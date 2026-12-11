//! Host de atajos globales en Linux.
//!
//! Rune cubre el atajo de ventana en el hilo de UI (X11 grabs o portal
//! GlobalShortcuts) y `hotkey_host::Chord::needs_thread_hotkey()` ya devuelve
//! false fuera de Windows. El host de hilo solo existe para la tecla desnuda
//! de Impr Pant en Win32: fuera de Windows no hay `RegisterHotKey` y `spawn`
//! devuelve `Unsupported`.
//!
//! Mapeo de teclas: `modifiers` y `vk` son los códigos virtuales de Windows
//! que usa `hotkeys::Chord`; no se traducen a keysyms X11 aquí. Rune recibe el
//! atajo ya portable (`rune::Shortcut::parse`) y resuelve el grab X11 o el
//! portal Wayland.
//!
//! Este módulo solo se compila en Linux (y sus tests solo corren allí).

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawning_a_thread_hotkey_is_unsupported_on_linux() {
        // Rune registra el atajo en el hilo de UI; no hay hilo propio que crear.
        let result = ThreadHotkey::spawn(0, 0, Box::new(|| {}));
        assert!(matches!(result, Err(HotkeyError::Unsupported)));
    }

    #[test]
    fn stopping_an_absent_host_is_idempotent() {
        let mut host = ThreadHotkey;
        host.stop();
        host.stop();
    }
}
