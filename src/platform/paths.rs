//! Resolución pura de las rutas base XDG del usuario.
//!
//! No toca el sistema de archivos ni el entorno global: recibe el buscador de
//! variables y devuelve las rutas que asigna la especificación XDG. Quien las
//! use comprueba existencia y permisos (XDG_RUNTIME_DIR, por ejemplo, debe ser
//! del usuario y modo 0700).
//!
//! La fachada todavía no las consume: se conectan a preferencias, lote e
//! historial en la pista L4.

#![allow(dead_code)]

use std::ffi::OsString;
use std::path::PathBuf;

/// Rutas base del usuario según la especificación XDG Base Directory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct XdgDirs {
    /// HOME del usuario.
    pub(crate) home: Option<PathBuf>,
    /// Datos persistentes: XDG_DATA_HOME o ~/.local/share.
    pub(crate) data: Option<PathBuf>,
    /// Configuración: XDG_CONFIG_HOME o ~/.config.
    pub(crate) config: Option<PathBuf>,
    /// Ficheros de runtime (sockets, locks): XDG_RUNTIME_DIR, sin respaldo.
    pub(crate) runtime: Option<PathBuf>,
}

impl XdgDirs {
    /// Resuelve las rutas con un buscador de variables inyectado
    /// (std::env::var_os en producción, un mapa en las pruebas).
    pub(crate) fn from_lookup(lookup: impl Fn(&str) -> Option<OsString>) -> Self {
        let home = usable(lookup("HOME"));
        let data = usable(lookup("XDG_DATA_HOME"))
            .or_else(|| home.as_ref().map(|home| home.join(".local/share")));
        let config = usable(lookup("XDG_CONFIG_HOME"))
            .or_else(|| home.as_ref().map(|home| home.join(".config")));
        let runtime = usable(lookup("XDG_RUNTIME_DIR"));
        Self {
            home,
            data,
            config,
            runtime,
        }
    }

    /// Rutas del entorno real del proceso.
    pub(crate) fn from_env() -> Self {
        Self::from_lookup(|name| std::env::var_os(name))
    }
}

/// Una variable XDG vale si no está vacía y es absoluta.
///
/// La especificación XDG es POSIX; se acepta cualquier ruta con raíz para que
/// el resultado no dependa del host donde se pruebe (en Windows una ruta
/// POSIX no es is_absolute, pero sí tiene raíz).
fn usable(value: Option<OsString>) -> Option<PathBuf> {
    let path = PathBuf::from(value?);
    if path.as_os_str().is_empty() {
        return None;
    }
    (path.is_absolute() || path.has_root()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn dirs(vars: &[(&str, &str)]) -> XdgDirs {
        let vars: HashMap<&str, &str> = vars.iter().copied().collect();
        XdgDirs::from_lookup(|name| vars.get(name).map(OsString::from))
    }

    #[test]
    fn xdg_variables_take_precedence_over_home_defaults() {
        assert_eq!(
            dirs(&[
                ("HOME", "/home/ana"),
                ("XDG_DATA_HOME", "/data"),
                ("XDG_CONFIG_HOME", "/conf"),
                ("XDG_RUNTIME_DIR", "/run/user/1000"),
            ]),
            XdgDirs {
                home: Some("/home/ana".into()),
                data: Some("/data".into()),
                config: Some("/conf".into()),
                runtime: Some("/run/user/1000".into()),
            }
        );
    }

    #[test]
    fn missing_xdg_variables_fall_back_under_home() {
        let resolved = dirs(&[("HOME", "/home/ana")]);
        assert_eq!(resolved.data, Some("/home/ana/.local/share".into()));
        assert_eq!(resolved.config, Some("/home/ana/.config".into()));
        assert_eq!(resolved.runtime, None, "runtime no tiene respaldo");
    }

    #[test]
    fn empty_or_relative_values_are_ignored() {
        let resolved = dirs(&[
            ("HOME", "/home/ana"),
            ("XDG_DATA_HOME", ""),
            ("XDG_CONFIG_HOME", "relative"),
            ("XDG_RUNTIME_DIR", "  "),
        ]);
        assert_eq!(resolved.data, Some("/home/ana/.local/share".into()));
        assert_eq!(resolved.config, Some("/home/ana/.config".into()));
        assert_eq!(resolved.runtime, None);
    }

    #[test]
    fn without_home_or_xdg_every_path_is_absent() {
        assert_eq!(dirs(&[]), XdgDirs::default());
    }
}
