//! Capacidades que el backend Win32 ofrece hoy de verdad.
//!
//! Es la lista que la UI consultará antes de ofrecer una acción; mientras no
//! haya consumidores solo la leen las pruebas.

use crate::platform::PlatformCapabilities;

/// Todas las capacidades del contrato están implementadas en Windows.
#[allow(dead_code)] // La UI la consultará en una fase posterior.
pub fn capabilities() -> PlatformCapabilities {
    PlatformCapabilities {
        capture: true,
        window_capture: true,
        capture_exclusion: true,
        global_pointer: true,
        global_hotkeys: true,
        printscreen_setup: true,
        panel_no_activate: true,
        tray: true,
        dialogs: true,
        login_item: true,
        clipboard: true,
        registry: true,
        system_theme: true,
        sound: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_declares_every_capability_of_the_contract() {
        // Literal completo a propósito: añadir un campo al contrato obliga a
        // decidir aquí si Windows lo soporta.
        assert_eq!(
            capabilities(),
            PlatformCapabilities {
                capture: true,
                window_capture: true,
                capture_exclusion: true,
                global_pointer: true,
                global_hotkeys: true,
                printscreen_setup: true,
                panel_no_activate: true,
                tray: true,
                dialogs: true,
                login_item: true,
                clipboard: true,
                registry: true,
                system_theme: true,
                sound: true,
            }
        );
    }
}
