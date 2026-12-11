//! Capacidades que el backend Linux ofrece hoy de verdad.
//!
//! Dependen de la sesión detectada en runtime. Es la lista que la UI
//! consultará antes de ofrecer una acción; mientras no haya consumidores solo
//! la leen las pruebas.
//!
//! Pendiente de compilar en un Linux real.

use crate::platform::{
    PlatformCapabilities,
    session::{self, Session},
};

/// Lista completa para una sesión dada.
///
/// X11 es la primera meta: captura, puntero global y hints de panel. Wayland
/// degrada de forma explícita: no hay captura en esta fase (el portal llega
/// en L8), ni puntero global, ni hints de panel; Rune sigue cubriendo ventana,
/// bandeja, diálogos, atajos, tema y portapapeles.
pub(crate) fn capabilities_for(session: Session) -> PlatformCapabilities {
    let x11 = session.is_x11();
    PlatformCapabilities {
        capture: x11,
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
    fn wayland_degrades_capture_pointer_and_panel_honestly() {
        assert_eq!(
            capabilities_for(Session::Wayland),
            PlatformCapabilities {
                capture: false,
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
