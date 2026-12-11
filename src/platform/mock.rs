//! Backend mínimo para pruebas y hosts no Windows.
//!
//! Implementa lo que la fachada ya tiene abstraído, con la alternativa
//! portable más pequeña y honesta: no-op cuando no hay servicio equivalente o
//! una lectura del entorno documentada. El resto de servicios sigue siendo
//! Win32 y llegará aquí a medida que se migren (ver
//! `docs/swarm/reports/XPLAT-00-inventory.md`).

#![allow(dead_code)] // En Windows solo se compila para pruebas y no se reexporta.

pub use super::HotkeyError;
use super::{
    CivilTime, ClipboardFormat, PlatformCapabilities, RegistryError, RegistryHive, SystemLanguage,
};

/// Instancia única del proceso fuera de Windows.
///
/// El mock no abre mutex ni handle: existe para que el arranque compile con la
/// misma forma que en Windows y se descarta sin efecto.
#[derive(Debug)]
pub struct Instance;

/// Arranque del proceso fuera de Windows.
///
/// Todavía no hay instancia única nativa en el mock: siempre se obtiene una
/// instancia no-op válida. El bloqueo real llegará con el backend Linux/macOS.
pub fn initialize() -> Result<Instance, String> {
    Ok(Instance)
}

/// Reporte de error fuera de Windows: se escribe en stderr, sin abrir diálogo.
pub fn report(message: &str) {
    eprintln!("{message}");
}

/// Propietario del portapapeles fuera de Windows.
///
/// No hay ventana oculta que crear: el tipo solo mantiene la misma superficie
/// que el backend Win32 para que el llamador compile igual.
pub struct ClipboardOwner;

/// Bloque de portapapeles en memoria, sin `HGLOBAL` fuera de Windows.
///
/// Guarda los bytes ya serializados para que las pruebas de serialización
/// puedan leerlos; no se entrega a ningún sistema.
pub struct ClipboardBlock(Vec<u8>);

impl ClipboardBlock {
    /// Reserva `len` bytes y los rellena en sitio, igual que el backend Win32.
    pub fn with_len(
        len: usize,
        fill: impl FnOnce(&mut [u8]) -> Result<(), String>,
    ) -> Result<Self, String> {
        if len == 0 {
            return Err("Bloque de portapapeles vacío".into());
        }
        let mut data = vec![0; len];
        fill(&mut data)?;
        Ok(Self(data))
    }

    /// Bytes del bloque, solo para las pruebas de serialización.
    #[cfg(test)]
    pub fn bytes(&self) -> Vec<u8> {
        self.0.clone()
    }
}

impl ClipboardOwner {
    /// Fuera de Windows no hay portapapeles que publicar: mismo error
    /// explícito siempre, sin simular éxito.
    pub fn publish(
        &self,
        _expected_sequence: u32,
        _formats: &mut [(ClipboardFormat, ClipboardBlock)],
    ) -> Result<(), String> {
        Err("el portapapeles solo está soportado en Windows".into())
    }
}

/// Secuencia de portapapeles fuera de Windows: no hay contador que leer.
pub fn clipboard_sequence() -> u32 {
    0
}

/// Fuera de Windows no hay ventana propietaria ni portapapeles: se devuelve el
/// mismo error explícito sin ejecutar la escritura.
pub fn with_clipboard_owner<R>(
    _write: impl FnOnce(&ClipboardOwner) -> Result<R, String>,
) -> Result<R, String> {
    Err("el portapapeles solo está soportado en Windows".into())
}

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

/// Fuera de Windows no hay una página única de ajustes de teclado: se
/// devuelve el error explícito en vez de abrir otra cosa.
pub fn open_keyboard_settings_without_window() -> Result<(), String> {
    Err("los ajustes de teclado no tienen una página única fuera de Windows".into())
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

/// Capacidades del backend no Windows: el mock no implementa ningún servicio
/// nativo del contrato; lo que sí ofrece (idioma por entorno, unidades POSIX,
/// hora UTC) es una lectura degradada, no una capacidad declarada.
pub fn capabilities() -> PlatformCapabilities {
    PlatformCapabilities::default()
}

/// Monitor activo fuera de Windows: no se duplica el mapeo de displays; Rune
/// resuelve el puntero donde corresponda.
pub fn active_display() -> rune::DisplayTarget {
    rune::DisplayTarget::UnderPointer
}

/// Ventanas propias ocultadas antes de una captura.
///
/// En el mock no hay ventanas nativas ni compositor: se registra lo que el
/// llamador habría ocultado y se descarta, sin tocar ninguna ventana real.
#[derive(Clone, Default)]
pub struct CaptureVisibility {
    hidden: Vec<rune::WindowHandle>,
}

impl CaptureVisibility {
    /// Registra las ventanas que se habrían ocultado antes de capturar.
    pub fn hide_windows<'a>(
        windows: impl IntoIterator<Item = &'a rune::WindowHandle>,
    ) -> Result<Self, String> {
        Ok(Self {
            hidden: windows.into_iter().cloned().collect(),
        })
    }

    /// No hay foco nativo que devolver: `true` como en Windows cuando ninguna
    /// ventana ocultada tenía el primer plano.
    pub fn restore(self) -> bool {
        self.restore_if(|_| true)
    }

    /// Consulta el permiso para cada ventana como el backend real, pero no
    /// muestra nada: no hay ventana nativa ni foco que recuperar.
    pub fn restore_if(self, permitted: impl Fn(&rune::WindowHandle) -> bool) -> bool {
        for window in self.hidden {
            let _ = permitted(&window);
        }
        true
    }
}

/// No-op documentado: fuera de Windows el tamaño interior que pide Rune ya es
/// el real; la corrección de `AdjustWindowRectExForDpi` es un defecto Win32.
pub fn fit_client_size(
    _window: &rune::WindowHandle,
    _width_pt: f32,
    _height_pt: f32,
) -> Result<(), String> {
    Ok(())
}

/// No-op documentado: el mock no tiene superficie nativa que recortar.
pub fn round_window(_window: &rune::WindowHandle, _radius_pt: f32) -> Result<(), String> {
    Ok(())
}

/// No-op documentado: solo DWM redondea el marco nativo.
pub fn request_rounded_corners(_window: &rune::WindowHandle) -> Result<(), String> {
    Ok(())
}

/// No-op documentado: no hay compositor que sincronizar en el mock.
pub fn sync_compositor() -> Result<(), String> {
    Ok(())
}

/// El mock no tiene panel nativo: no hay estilo que cambiar.
pub fn set_panel_no_activate(
    _window: &rune::WindowHandle,
    _no_activate: bool,
) -> Result<(), String> {
    Err("la activación del panel no está disponible en esta plataforma".into())
}

/// El mock no tiene panel nativo al que dar el teclado.
pub fn activate_for_keyboard(_window: &rune::WindowHandle) -> Result<(), String> {
    Err("la activación del panel no está disponible en esta plataforma".into())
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
    /// [`HotkeyError::Unsupported`], el mismo motivo explícito que el host
    /// portable traduce a su mensaje de usuario.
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
    fn mock_declares_no_native_capability() {
        // Literal completo a propósito: un campo nuevo del contrato obliga a
        // decidir aquí si el mock lo soporta.
        assert_eq!(
            capabilities(),
            PlatformCapabilities {
                capture: false,
                window_capture: false,
                capture_exclusion: false,
                global_pointer: false,
                global_hotkeys: false,
                printscreen_setup: false,
                panel_no_activate: false,
                tray: false,
                dialogs: false,
                login_item: false,
                clipboard: false,
                registry: false,
                system_theme: false,
                sound: false,
            }
        );
    }
}
