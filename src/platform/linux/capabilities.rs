//! Capacidades que el backend Linux ofrece hoy de verdad.
//!
//! Dependen de la sesión detectada en runtime. Es la lista que la UI
//! consultará antes de ofrecer una acción; mientras no haya consumidores solo
//! la leen las pruebas.

use crate::platform::{
    PlatformCapabilities,
    session::{self, Session},
};

/// Lista completa para una sesión dada.
///
/// Wayland ofrece captura vía portal; el permiso se comprueba al capturar.
pub(crate) fn capabilities_for(session: Session) -> PlatformCapabilities {
    let x11 = session.is_x11();
    PlatformCapabilities {
        capture: x11 || session.is_wayland(),
        window_capture: x11,
        // Linux no tiene exclusión de captura: se ocultan las ventanas propias.
        capture_exclusion: false,
        global_pointer: x11,
        global_hotkeys: true,
        printscreen_setup: false,
        panel_no_activate: x11,
        tray: true,
        dialogs: true,
        login_item: true,
        clipboard: true,
        registry: false,
        system_theme: true,
        // Best effort: silencio si no hay reproductor de audio.
        sound: true,
    }
}

/// Capacidades de la sesión actual.
pub fn capabilities() -> PlatformCapabilities {
    capabilities_for(session::current())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x11_declares_capture_pointer_and_panel() {
        // Literal completo a propósito: un campo nuevo del contrato obliga a
        // decidir aquí si Linux lo soporta.
        assert_eq!(
            capabilities_for(Session::X11),
            PlatformCapabilities {
                capture: true,
                window_capture: true,
                capture_exclusion: false,
                global_pointer: true,
                global_hotkeys: true,
                printscreen_setup: false,
                panel_no_activate: true,
                tray: true,
                dialogs: true,
                login_item: true,
                clipboard: true,
                registry: false,
                system_theme: true,
                sound: true,
            }
        );
    }

    #[test]
    fn wayland_offers_portal_capture_without_window_picker() {
        assert_eq!(
            capabilities_for(Session::Wayland),
            PlatformCapabilities {
                capture: true,
                window_capture: false,
                capture_exclusion: false,
                global_pointer: false,
                global_hotkeys: true,
                printscreen_setup: false,
                panel_no_activate: false,
                tray: true,
                dialogs: true,
                login_item: true,
                clipboard: true,
                registry: false,
                system_theme: true,
                sound: true,
            }
        );
    }

    #[test]
    fn an_unknown_session_never_promises_x11_features() {
        let unknown = capabilities_for(Session::Unknown);
        assert!(!unknown.capture);
        assert!(!unknown.global_pointer);
        assert!(!unknown.panel_no_activate);
    }
}
