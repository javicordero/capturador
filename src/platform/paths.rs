//! Resolución pura de las rutas base del usuario: XDG en Unix y carpetas del
//! perfil en Windows.
//!
//! No toca el sistema de archivos ni el entorno global: recibe el buscador de
//! variables y devuelve las rutas que asigna cada plataforma. Quien las use
//! comprueba existencia y permisos (XDG_RUNTIME_DIR, por ejemplo, debe ser del
//! usuario y modo 0700).
//!
//! En Windows se conservan exactamente las rutas que ya usaba la app:
//! `%LOCALAPPDATA%` para datos, `%APPDATA%` para configuración y
//! `%USERPROFILE%` para el hogar. En Linux se aplica la especificación XDG
//! Base Directory con sus respaldos bajo `$HOME`.
//!
//! La fachada `platform/mod.rs` todavía no reexporta este módulo (la posee otro
//! worker), así que `preferences` y `batch` comparten esta misma fuente con
//! `#[path]` para no duplicar la política de rutas. Cuando la fachada lo
//! reexporte, esos `#[path]` se sustituyen por `crate::platform::...` sin
//! cambiar la lógica.

#![allow(dead_code)]

use std::ffi::OsString;
use std::path::PathBuf;

/// Familia de rutas que se resuelve.
///
/// Se elige por host en producción, pero las pruebas pueden forzar cualquiera
/// de las dos en cualquier sistema operativo para fijar los valores de ambos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HostFlavor {
    /// Carpetas del perfil de Windows (`LOCALAPPDATA`, `APPDATA`, `USERPROFILE`).
    Windows,
    /// Especificación XDG Base Directory (Linux y demás Unix).
    Xdg,
}

impl HostFlavor {
    /// Familia del host donde se compiló el crate.
    pub(crate) fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Xdg
        }
    }
}

/// Rutas base del usuario según la familia del host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct XdgDirs {
    /// Hogar del usuario (`HOME` o `USERPROFILE`).
    pub(crate) home: Option<PathBuf>,
    /// Datos persistentes: `XDG_DATA_HOME`, `~/.local/share` o `LOCALAPPDATA`.
    pub(crate) data: Option<PathBuf>,
    /// Configuración: `XDG_CONFIG_HOME`, `~/.config` o `APPDATA`.
    pub(crate) config: Option<PathBuf>,
    /// Ficheros de runtime (sockets, locks): `XDG_RUNTIME_DIR`, sin respaldo.
    /// Windows no tiene equivalente XDG y no se inventa uno.
    pub(crate) runtime: Option<PathBuf>,
    /// Caché: `XDG_CACHE_HOME`, `~/.cache` o `LOCALAPPDATA`.
    pub(crate) cache: Option<PathBuf>,
}

impl XdgDirs {
    /// Resuelve la familia XDG con un buscador de variables inyectado
    /// (std::env::var_os en producción, un mapa en las pruebas).
    pub(crate) fn from_lookup(lookup: impl Fn(&str) -> Option<OsString>) -> Self {
        Self::from_host_lookup(HostFlavor::Xdg, lookup)
    }

    /// Resuelve la familia indicada con un buscador inyectado.
    ///
    /// Es la entrada que usan las pruebas para fijar en cualquier host los
    /// valores que produciría cada sistema operativo.
    pub(crate) fn from_host_lookup(
        host: HostFlavor,
        lookup: impl Fn(&str) -> Option<OsString>,
    ) -> Self {
        match host {
            HostFlavor::Windows => {
                let home = usable_windows(lookup("USERPROFILE"));
                let data = usable_windows(lookup("LOCALAPPDATA"));
                let config = usable_windows(lookup("APPDATA"));
                // `%LOCALAPPDATA%` es también la caché por usuario de Windows.
                let cache = data.clone();
                Self {
                    home,
                    data,
                    config,
                    runtime: None,
                    cache,
                }
            }
            HostFlavor::Xdg => {
                let home = usable(lookup("HOME"));
                let data = usable(lookup("XDG_DATA_HOME"))
                    .or_else(|| home.as_ref().map(|home| home.join(".local/share")));
                let config = usable(lookup("XDG_CONFIG_HOME"))
                    .or_else(|| home.as_ref().map(|home| home.join(".config")));
                let runtime = usable(lookup("XDG_RUNTIME_DIR"));
                let cache = usable(lookup("XDG_CACHE_HOME"))
                    .or_else(|| home.as_ref().map(|home| home.join(".cache")));
                Self {
                    home,
                    data,
                    config,
                    runtime,
                    cache,
                }
            }
        }
    }

    /// Rutas del entorno real del proceso.
    pub(crate) fn from_env() -> Self {
        Self::from_host_lookup(HostFlavor::current(), |name| std::env::var_os(name))
    }

    /// Carpeta de autostart de la sesión (`<config>/autostart`), donde Linux
    /// espera los `.desktop` de inicio. En Windows el inicio usa el registro,
    /// así que esta ruta no se consume.
    pub(crate) fn autostart(&self) -> Option<PathBuf> {
        self.config.as_ref().map(|config| config.join("autostart"))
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

/// Como [`usable`], pero reconoce también las rutas absolutas de Windows
/// (`C:\...`, `C:/...` y UNC `\\\\servidor\\...`) cuando la prueba corre en
/// otro host. En Windows las acepta `is_absolute` de todos modos; la regla
/// extra solo hace que los valores fijados en pruebas no dependan del host.
fn usable_windows(value: Option<OsString>) -> Option<PathBuf> {
    let path = PathBuf::from(value?);
    if path.as_os_str().is_empty() {
        return None;
    }
    let text = path.to_string_lossy();
    let bytes = text.as_bytes();
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    let unc = text.starts_with("\\\\");
    (path.is_absolute() || path.has_root() || drive || unc).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::path::Path;

    fn dirs(vars: &[(&str, &str)]) -> XdgDirs {
        let vars: HashMap<&str, &str> = vars.iter().copied().collect();
        XdgDirs::from_lookup(|name| vars.get(name).map(OsString::from))
    }

    fn windows_dirs(vars: &[(&str, &str)]) -> XdgDirs {
        let vars: HashMap<&str, &str> = vars.iter().copied().collect();
        XdgDirs::from_host_lookup(HostFlavor::Windows, |name| {
            vars.get(name).map(OsString::from)
        })
    }

    #[test]
    fn xdg_variables_take_precedence_over_home_defaults() {
        assert_eq!(
            dirs(&[
                ("HOME", "/home/ana"),
                ("XDG_DATA_HOME", "/data"),
                ("XDG_CONFIG_HOME", "/conf"),
                ("XDG_RUNTIME_DIR", "/run/user/1000"),
                ("XDG_CACHE_HOME", "/cache"),
            ]),
            XdgDirs {
                home: Some("/home/ana".into()),
                data: Some("/data".into()),
                config: Some("/conf".into()),
                runtime: Some("/run/user/1000".into()),
                cache: Some("/cache".into()),
            }
        );
    }

    #[test]
    fn missing_xdg_variables_fall_back_under_home() {
        let resolved = dirs(&[("HOME", "/home/ana")]);
        assert_eq!(resolved.data, Some("/home/ana/.local/share".into()));
        assert_eq!(resolved.config, Some("/home/ana/.config".into()));
        assert_eq!(resolved.cache, Some("/home/ana/.cache".into()));
        assert_eq!(resolved.runtime, None, "runtime no tiene respaldo");
    }

    #[test]
    fn empty_or_relative_values_are_ignored() {
        let resolved = dirs(&[
            ("HOME", "/home/ana"),
            ("XDG_DATA_HOME", ""),
            ("XDG_CONFIG_HOME", "relative"),
            ("XDG_RUNTIME_DIR", "  "),
            ("XDG_CACHE_HOME", "relative"),
        ]);
        assert_eq!(resolved.data, Some("/home/ana/.local/share".into()));
        assert_eq!(resolved.config, Some("/home/ana/.config".into()));
        assert_eq!(resolved.cache, Some("/home/ana/.cache".into()));
        assert_eq!(resolved.runtime, None);
    }

    #[test]
    fn without_home_or_xdg_every_path_is_absent() {
        assert_eq!(dirs(&[]), XdgDirs::default());
    }

    #[test]
    fn windows_profile_variables_are_pinned() {
        let resolved = windows_dirs(&[
            ("USERPROFILE", r"C:\Users\Ana"),
            ("LOCALAPPDATA", r"C:\Users\Ana\AppData\Local"),
            ("APPDATA", r"C:\Users\Ana\AppData\Roaming"),
        ]);
        // Valores exactos que usa hoy la app en Windows.
        assert_eq!(resolved.home, Some(PathBuf::from(r"C:\Users\Ana")));
        assert_eq!(
            resolved.data,
            Some(PathBuf::from(r"C:\Users\Ana\AppData\Local"))
        );
        assert_eq!(
            resolved.config,
            Some(PathBuf::from(r"C:\Users\Ana\AppData\Roaming"))
        );
        assert_eq!(resolved.cache, resolved.data);
        assert_eq!(resolved.runtime, None, "Windows no tiene XDG_RUNTIME_DIR");
        assert_eq!(
            resolved.autostart(),
            Some(PathBuf::from(r"C:\Users\Ana\AppData\Roaming").join("autostart"))
        );
    }

    #[test]
    fn windows_without_local_app_data_has_no_data_dir() {
        let resolved = windows_dirs(&[("USERPROFILE", r"C:\Users\Ana")]);
        assert_eq!(resolved.home, Some(PathBuf::from(r"C:\Users\Ana")));
        assert_eq!(resolved.data, None);
        assert_eq!(resolved.cache, None);
        assert_eq!(resolved.config, None);

        let empty = windows_dirs(&[("LOCALAPPDATA", ""), ("USERPROFILE", "relative")]);
        assert_eq!(empty, XdgDirs::default());
    }

    #[test]
    fn windows_values_with_forward_slashes_and_unc_are_accepted() {
        let resolved = windows_dirs(&[("LOCALAPPDATA", "C:/Users/Ana/AppData/Local")]);
        assert_eq!(
            resolved.data,
            Some(PathBuf::from("C:/Users/Ana/AppData/Local"))
        );
        let unc = windows_dirs(&[("USERPROFILE", r"\\server\share\Ana")]);
        assert!(unc.home.is_some());
    }

    #[test]
    fn autostart_lives_under_config() {
        let resolved = dirs(&[("HOME", "/home/ana")]);
        assert_eq!(
            resolved.autostart(),
            Some(Path::new("/home/ana/.config/autostart").to_path_buf())
        );
        assert_eq!(XdgDirs::default().autostart(), None);
    }
}
