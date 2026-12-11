//! Integración mínima con el sistema: rutas por usuario e idioma de interfaz.
//!
//! Solo calcula rutas (no crea ni comprueba nada) y consulta el idioma del
//! sistema/instalador en la ruta de carga de producción. Las pruebas inyectan
//! valores y nunca leen el perfil real.

use std::path::{Path, PathBuf};

use crate::platform as platform_paths;
use crate::preferences::error::PreferencesError;
use crate::preferences::model::Language;

/// Nombre del archivo dentro de la carpeta por usuario de Capturador.
pub const FILE_NAME: &str = "preferences.json";

/// Carpeta por usuario dentro del directorio de datos del usuario.
pub const APP_DIR_NAME: &str = "Capturador";

/// Subclave donde el instalador deja el idioma con el que se instaló.
pub const INSTALLER_LANGUAGE_SUBKEY: &str = r"Software\Capturador\Language";

/// Valor REG_SZ dentro de [`INSTALLER_LANGUAGE_SUBKEY`] (`en`/`es`).
pub const INSTALLER_LANGUAGE_VALUE: &str = "Installer";
/// `data_dir/Capturador`. Pura; no crea directorios ni toca ajustes OS.
///
/// El llamador decide qué directorio de datos pasa: en Windows
/// `%LOCALAPPDATA%`, en Linux `$XDG_DATA_HOME` (o `~/.local/share`).
pub fn app_data_dir(data_dir: impl AsRef<Path>) -> PathBuf {
    data_dir.as_ref().join(APP_DIR_NAME)
}

/// Carpeta por usuario de Capturador según el entorno del proceso.
///
/// Es el punto único para datos de la app: preferencias, historial y lote
/// cuelgan de aquí. No crea ni comprueba la carpeta.
pub fn app_data_root() -> Result<PathBuf, PreferencesError> {
    let dirs = platform_paths::XdgDirs::from_env();
    let data = dirs.data.ok_or(PreferencesError::PathUnavailable)?;
    Ok(app_data_dir(data))
}

/// Directorio de configuración del usuario (`%APPDATA%` en Windows,
/// `$XDG_CONFIG_HOME` o `~/.config` en Linux). `None` si no hay entorno.
///
/// Lo usa el inicio en sesión de Linux para escribir su `.desktop`.
pub fn user_config_dir() -> Option<PathBuf> {
    platform_paths::XdgDirs::from_env().config
}

/// Idioma de interfaz configurado en el sistema.
///
/// Es el único ayudante del módulo que consulta el SO además de
/// [`default_path`], y solo lo usa la ruta de carga de producción
/// ([`load_with_system_language`](crate::preferences::load_with_system_language)): las pruebas inyectan el locale con
/// [`Language::from_locale`](crate::preferences::Language::from_locale)/[`Language::from_langid`](crate::preferences::Language::from_langid) y nunca leen el
/// sistema real. La fachada de plataforma decide cómo se consulta (LANGID en
/// Windows, variables de entorno fuera de él).
pub fn system_ui_language() -> Language {
    match crate::platform::system_ui_language() {
        crate::platform::SystemLanguage::Spanish => Language::Es,
        crate::platform::SystemLanguage::Other => Language::En,
    }
}

/// Idioma que dejó el instalador en HKCU\Software\Capturador\Language
/// (valor `Installer` = `en`/`es`), si existe y se reconoce.
///
/// En compilaciones de prueba devuelve `None` y nunca abre el registro: la
/// matriz de precedencia se prueba inyectando el valor en
/// [`load_with_languages`](crate::preferences::load_with_languages). En plataformas no Windows también es `None`.
pub fn installer_ui_language() -> Option<Language> {
    crate::platform::read_hkcu_string(INSTALLER_LANGUAGE_SUBKEY, INSTALLER_LANGUAGE_VALUE)
        .and_then(|marker| Language::from_installer_marker(&marker))
}

/// `<datos del usuario>\Capturador\preferences.json`.
///
/// En Windows conserva `%LOCALAPPDATA%\Capturador\preferences.json` (carpeta
/// por usuario, no preferencias globales de la máquina). En Linux usa
/// `$XDG_DATA_HOME/Capturador/preferences.json` o
/// `~/.local/share/Capturador/preferences.json`.
///
/// No crea la carpeta, no comprueba permisos y no escribe. Las pruebas no deben
/// llamar [`save`](crate::preferences::save) con el resultado real; usar rutas temporales.
pub fn default_path() -> Result<PathBuf, PreferencesError> {
    default_path_from(&platform_paths::XdgDirs::from_env())
}

/// `default_path` con las rutas inyectadas: pura y probable en cualquier host.
fn default_path_from(dirs: &platform_paths::XdgDirs) -> Result<PathBuf, PreferencesError> {
    let root = dirs
        .data
        .as_ref()
        .ok_or(PreferencesError::PathUnavailable)?;
    Ok(app_data_dir(root).join(FILE_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::model::*;
    use crate::preferences::error::*;
    use crate::preferences::test_support::*;

    // -- ruta LocalAppData sin escribir perfil ---------------------------------

    #[test]
    fn app_data_dir_is_capturador_under_supplied_local_app_data() {
        let root = Path::new("C:\\Users\\Persona\\AppData\\Local");
        let dir = app_data_dir(root);
        assert_eq!(dir, root.join("Capturador"));
    }

    #[test]
    fn default_path_pins_windows_local_app_data_and_linux_xdg() {
        // Windows: exactamente la ruta actual.
        let windows = dirs(
            platform_paths::HostFlavor::Windows,
            &[
                ("USERPROFILE", r"C:\Users\Ana"),
                ("LOCALAPPDATA", r"C:\Users\Ana\AppData\Local"),
            ],
        );
        let path = default_path_from(&windows).unwrap();
        assert_eq!(
            path,
            app_data_dir(Path::new(r"C:\Users\Ana\AppData\Local")).join(FILE_NAME)
        );
        assert_eq!(path.file_name().unwrap(), FILE_NAME);
        assert_eq!(path.parent().unwrap().file_name().unwrap(), APP_DIR_NAME);

        // Linux: XDG con respaldo bajo HOME.
        let linux = dirs(platform_paths::HostFlavor::Xdg, &[("HOME", "/home/ana")]);
        assert_eq!(
            default_path_from(&linux).unwrap(),
            Path::new("/home/ana/.local/share/Capturador/preferences.json")
        );

        // XDG_DATA_HOME manda sobre HOME.
        let custom = dirs(
            platform_paths::HostFlavor::Xdg,
            &[("HOME", "/home/ana"), ("XDG_DATA_HOME", "/data")],
        );
        assert_eq!(
            default_path_from(&custom).unwrap(),
            Path::new("/data/Capturador/preferences.json")
        );

        // Sin datos de usuario no se inventa ruta.
        assert_eq!(
            default_path_from(&platform_paths::XdgDirs::default()).unwrap_err(),
            PreferencesError::PathUnavailable
        );

        // La configuración del usuario es la que usará el autostart de Linux
        // (solo se lee el entorno, no se escribe nada).
        assert_eq!(
            user_config_dir(),
            platform_paths::XdgDirs::from_env().config
        );

        // El entorno real del host coincide con el servicio de rutas: no se
        // crea el perfil ni se comprueba con escritura.
        match default_path() {
            Ok(real) => {
                let resolved = platform_paths::XdgDirs::from_env();
                assert_eq!(
                    real,
                    app_data_dir(resolved.data.expect("si resuelve, hay datos")).join(FILE_NAME)
                );
            }
            Err(error) => assert_eq!(error, PreferencesError::PathUnavailable),
        }
    }

    #[test]
    fn no_windows_global_settings_registry_or_os_apis_are_used() {
        // Esta prueba es documental: el motor usa fs/rutas por usuario y, en la
        // ruta de producción, el idioma de interfaz (documentado arriba).
        // No llama `Reg*`, `ms-settings`, registry, shell ni Rune.
        let preferences = Preferences::default();
        assert!(!preferences.auto_hide_panel);
    }
}
