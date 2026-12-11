//! Backend mínimo para pruebas y hosts no Windows.
//!
//! Implementa lo que la fachada ya tiene abstraído, con la alternativa
//! portable más pequeña y honesta: no-op cuando no hay servicio equivalente o
//! una lectura del entorno documentada. El resto de servicios sigue siendo
//! Win32 y llegará aquí a medida que se migren (ver
//! `docs/swarm/reports/XPLAT-00-inventory.md`).

#![allow(dead_code)] // En Windows solo se compila para pruebas y no se reexporta.

use super::{CivilTime, RegistryError, RegistryHive, SystemLanguage};

/// Real OS dark preference for `Theme::System`.
///
/// En un host no Windows todavía no hay preferencia que leer: se devuelve el
/// valor de Rune que el llamador pasa como `fallback`.
pub fn system_theme_dark(fallback: bool) -> bool {
    fallback
}

/// En un host sin audio Win32 no se reproduce nada: el sonido solo confirma una
/// captura ya completada y nunca cambia su resultado.
pub fn play_sound(_wav: &'static [u8]) {}

/// Raíces del sistema fuera de Windows: la raíz de la jerarquía, que es la
/// única unidad lógica que existe en POSIX (el código del llamador ya la usaba).
pub fn logical_drives() -> Vec<std::path::PathBuf> {
    vec![std::path::PathBuf::from("/")]
}

/// Idioma de interfaz fuera de Windows.
///
/// No hay LANGID que consultar: se mira `LC_ALL` y luego `LANG` (por ejemplo
/// `es_ES.UTF-8`) y se usa el idioma primario. Sin variable se asume inglés,
/// el respaldo que ya tenía la rama no Windows.
pub fn system_ui_language() -> SystemLanguage {
    let locale = std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LANG"))
        .unwrap_or_default();
    let primary = locale.split(['_', '-', '.']).next().unwrap_or_default();
    if primary.eq_ignore_ascii_case("es") {
        SystemLanguage::Spanish
    } else {
        SystemLanguage::Other
    }
}

/// Fuera de Windows no hay registro que leer.
pub fn read_hkcu_string(_subkey: &str, _value: &str) -> Option<String> {
    None
}

/// Clave de registro del backend no Windows.
///
/// No hay nada que abrir: constructores y operaciones devuelven siempre
/// [`RegistryError::Unsupported`], nunca un éxito fingido. El tipo existe solo
/// para que los llamadores compilen con la misma forma que en Windows.
#[derive(Debug)]
pub struct RegistryKey;

fn unsupported() -> RegistryError {
    RegistryError::Unsupported
}

impl RegistryKey {
    /// Fuera de Windows no hay claves que abrir.
    pub fn open_query(_hive: RegistryHive, _subkey: &str) -> Result<Self, RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay claves que abrir.
    pub fn open_write(_hive: RegistryHive, _subkey: &str) -> Result<Self, RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay claves que abrir.
    pub fn open_read_write(_hive: RegistryHive, _subkey: &str) -> Result<Self, RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay claves que crear.
    pub fn create(_hive: RegistryHive, _subkey: &str) -> Result<Self, RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay valores que leer.
    pub fn read_dword(&self, _name: &str) -> Result<Option<u32>, RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay valores que escribir.
    pub fn write_dword(&self, _name: &str, _value: u32) -> Result<(), RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay valores que leer.
    pub fn read_string(&self, _name: &str) -> Result<Option<String>, RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay valores que leer.
    pub fn read_text(&self, _name: &str) -> Result<Option<String>, RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay valores que escribir.
    pub fn write_string(&self, _name: &str, _value: &str) -> Result<(), RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay valores que borrar.
    pub fn delete_value(&self, _name: &str) -> Result<(), RegistryError> {
        Err(unsupported())
    }
}

/// Fuera de Windows no hay claves que borrar.
pub fn delete_key(_hive: RegistryHive, _subkey: &str) -> Result<(), RegistryError> {
    Err(unsupported())
}

/// Fuera de Windows no hay claves que borrar.
pub fn delete_tree(_hive: RegistryHive, _subkey: &str) -> Result<(), RegistryError> {
    Err(unsupported())
}

/// Fuera de Windows no hay distribución Win32 que consultar: ninguna tecla
/// produce un carácter AltGr que deba avisarse.
pub fn active_layout_char(_vk: u16) -> Option<char> {
    None
}

/// Abrir archivos fuera de Windows no tiene implementación todavía: se
/// devuelve el mismo error explícito de antes en vez de fingir éxito.
pub fn open_in_default_app(_path: &std::path::Path) -> Result<(), String> {
    Err("abrir archivos solo está soportado en Windows".into())
}

/// Fuera de Windows no hay cursor de sistema que consultar.
pub fn cursor_position() -> Option<(i32, i32)> {
    None
}

/// Fuera de Windows no hay HWND que comparar con el cursor.
pub fn pointer_over_window(_window: &rune::WindowHandle) -> bool {
    false
}

/// Hora local fuera de Windows: `std` no trae una base de zonas horarias, así
/// que se devuelve la hora UTC tal cual (el mismo respaldo que tenía la rama
/// no Windows). No inventa un desplazamiento.
pub fn local_time(utc: CivilTime) -> Result<CivilTime, String> {
    Ok(utc)
}

/// Host de atajos globales fuera de Windows.
///
/// No hay cola de mensajes Win32 ni `RegisterHotKey`: registrar devuelve el
/// error explícito en vez de fingir éxito. Se conserva el nombre y la forma del
/// backend real (`spawn`/`stop`) para que la fachada exporte la misma
/// superficie cuando el host de atajos sea portable.
#[derive(Debug)]
pub struct ThreadHotkey;

impl ThreadHotkey {
    /// En este host no existe registro de atajos globales: siempre falla con
    /// un motivo explícito.
    pub fn spawn(
        _modifiers: u32,
        _vk: u16,
        _on_trigger: Box<dyn Fn() + Send + 'static>,
    ) -> Result<Self, String> {
        Err("los atajos globales solo están soportados en Windows".to_string())
    }

    /// Sin hilo no hay nada que parar; idempotente como el host real.
    pub fn stop(&mut self) {}
}
