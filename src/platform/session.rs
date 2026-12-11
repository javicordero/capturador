//! Detección pura de la sesión gráfica (X11 o Wayland).
//!
//! El backend Linux elige su camino en tiempo de ejecución, no con una
//! feature de Cargo. Esta función no toca el entorno global: recibe el
//! buscador de variables y se prueba en cualquier host.

// La fachada aún no consume estas piezas fuera del backend Linux y sus
// pruebas: en Windows de producción el módulo no tiene llamadores.
#![allow(dead_code)]

/// Tipo de sesión gráfica que atiende el backend.
///
/// Unknown también cubre una sesión sin servidor gráfico (terminal, SSH): no
/// se asume X11, y cada operación devuelve su valor degradado o su error
/// explícito.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Session {
    /// Servidor X11 (o XWayland con sesión declarada X11).
    X11,
    /// Sesión Wayland, con o sin XWayland.
    Wayland,
    /// Sin pistas reconocibles.
    Unknown,
}

impl Session {
    /// true solo para una sesión X11 confirmada.
    pub(crate) fn is_x11(self) -> bool {
        matches!(self, Self::X11)
    }

    /// true solo para una sesión Wayland confirmada.
    pub(crate) fn is_wayland(self) -> bool {
        matches!(self, Self::Wayland)
    }
}

/// Decide la sesión a partir de un buscador de variables.
///
/// Prioridad, de más a menos específica:
/// 1. CAPTURADOR_TEST_SESSION (x11 o wayland): solo para pruebas.
/// 2. XDG_SESSION_TYPE, la declaración de la sesión.
/// 3. WAYLAND_DISPLAY: hay servidor Wayland.
/// 4. DISPLAY: hay servidor X11 (o XWayland sin sesión Wayland).
///
/// Los valores vacíos se tratan como ausentes y los desconocidos se ignoran
/// (se sigue con la siguiente pista).
pub(crate) fn detect(lookup: impl Fn(&str) -> Option<String>) -> Session {
    let value = |name: &str| lookup(name).filter(|value| !value.trim().is_empty());
    if let Some(forced) = value("CAPTURADOR_TEST_SESSION") {
        match forced.trim().to_ascii_lowercase().as_str() {
            "x11" => return Session::X11,
            "wayland" => return Session::Wayland,
            _ => {}
        }
    }
    if let Some(kind) = value("XDG_SESSION_TYPE") {
        match kind.trim().to_ascii_lowercase().as_str() {
            "x11" => return Session::X11,
            "wayland" => return Session::Wayland,
            _ => {}
        }
    }
    if value("WAYLAND_DISPLAY").is_some() {
        return Session::Wayland;
    }
    if value("DISPLAY").is_some() {
        return Session::X11;
    }
    Session::Unknown
}

/// Sesión del proceso actual.
pub(crate) fn current() -> Session {
    detect(|name| std::env::var(name).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn detect_in(vars: &[(&str, &str)]) -> Session {
        let vars: HashMap<&str, &str> = vars.iter().copied().collect();
        detect(|name| vars.get(name).map(|value| (*value).to_string()))
    }

    #[test]
    fn an_empty_environment_has_no_session() {
        assert_eq!(detect_in(&[]), Session::Unknown);
    }

    #[test]
    fn xdg_session_type_decides() {
        assert_eq!(detect_in(&[("XDG_SESSION_TYPE", "x11")]), Session::X11);
        assert_eq!(
            detect_in(&[("XDG_SESSION_TYPE", "wayland")]),
            Session::Wayland
        );
        assert_eq!(
            detect_in(&[("XDG_SESSION_TYPE", "Wayland")]),
            Session::Wayland
        );
    }

    #[test]
    fn displays_decide_when_the_session_is_not_declared() {
        assert_eq!(
            detect_in(&[("WAYLAND_DISPLAY", "wayland-0")]),
            Session::Wayland
        );
        assert_eq!(detect_in(&[("DISPLAY", ":0")]), Session::X11);
        // Una sesión Wayland suele tener XWayland: WAYLAND_DISPLAY gana.
        assert_eq!(
            detect_in(&[("DISPLAY", ":0"), ("WAYLAND_DISPLAY", "wayland-0")]),
            Session::Wayland
        );
    }

    #[test]
    fn a_declared_x11_session_wins_over_a_leftover_wayland_display() {
        assert_eq!(
            detect_in(&[
                ("XDG_SESSION_TYPE", "x11"),
                ("WAYLAND_DISPLAY", "wayland-0")
            ]),
            Session::X11
        );
    }

    #[test]
    fn empty_and_unknown_values_are_ignored() {
        assert_eq!(
            detect_in(&[
                ("XDG_SESSION_TYPE", ""),
                ("WAYLAND_DISPLAY", "  "),
                ("DISPLAY", ":1")
            ]),
            Session::X11
        );
        assert_eq!(
            detect_in(&[("XDG_SESSION_TYPE", "tty"), ("DISPLAY", ":1")]),
            Session::X11
        );
        assert_eq!(detect_in(&[("XDG_SESSION_TYPE", "tty")]), Session::Unknown);
    }

    #[test]
    fn the_test_override_wins_over_everything() {
        assert_eq!(
            detect_in(&[
                ("CAPTURADOR_TEST_SESSION", "wayland"),
                ("XDG_SESSION_TYPE", "x11"),
                ("DISPLAY", ":0")
            ]),
            Session::Wayland
        );
        assert_eq!(
            detect_in(&[
                ("CAPTURADOR_TEST_SESSION", "x11"),
                ("XDG_SESSION_TYPE", "wayland")
            ]),
            Session::X11
        );
        assert_eq!(
            detect_in(&[("CAPTURADOR_TEST_SESSION", "nonsense"), ("DISPLAY", ":0")]),
            Session::X11
        );
    }
}
