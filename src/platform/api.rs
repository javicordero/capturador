//! Contrato compartido de la fachada [`crate::platform`].
//!
//! La mayoría de los servicios del sistema operativo se exponen como funciones
//! libres y comparten el tipo de error [`String`] con un mensaje ya redactado
//! para el usuario. El registro usa además [`RegistryError`], un enum de
//! resultados portable que conserva el código nativo cuando hace falta
//! distinguir «no existe» de un fallo real. Todavía no hay un trait de
//! capacidades: lo habrá cuando se migre cada servicio (ventana, panel, tema,
//! sonido, portapapeles…) y tenga sentido que un mismo llamador elija backend.
//! Mientras solo haya un backend real por host, un trait con dos
//! implementaciones que nunca se eligen juntas añadiría ruido sin beneficio.
//!
//! La geometría pura se reexporta aquí porque forma parte del contrato común a
//! todos los backends: no depende de Win32 ni de Rune.

pub(crate) use super::geometry::*;

/// Idioma de interfaz que anuncia el sistema, reducido a lo que la app
/// distingue hoy.
///
/// `preferences::Language` (el tipo con el código en disco) no se importa aquí:
/// la fachada solo describe lo que ofrece el SO y el llamador decide cómo
/// representarlo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemLanguage {
    /// Español en cualquier región.
    Spanish,
    /// Cualquier otro idioma; la app usa inglés.
    Other,
}

/// Formato de portapapeles que la app puede publicar.
///
/// Es el contrato portable entre `clipboard` y el backend: cada variante se
/// traduce al identificador nativo (constante `CF_*` o formato registrado) y
/// el orden de la lista que recibe el backend es el orden de publicación.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardFormat {
    /// Lista de archivos (`CF_HDROP`).
    FileList,
    /// Imagen PNG (formato registrado `PNG`).
    Png,
    /// Imagen `CF_DIBV5`.
    DibV5,
    /// Imagen `CF_DIB`.
    Dib,
    /// Texto Unicode (`CF_UNICODETEXT`).
    UnicodeText,
    /// Efecto preferido al arrastrar (`Preferred DropEffect`).
    PreferredDropEffect,
    /// Marca de subida a la nube del portapapeles.
    CanUploadToCloudClipboard,
    /// Marca de inclusión en el historial del portapapeles.
    CanIncludeInClipboardHistory,
}

/// Fecha y hora civil descompuesta en campos ya separados.
///
/// La produce el reloj del llamador y la consume el backend del SO para
/// convertir UTC a hora local; también vuelve del backend ya convertida.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CivilTime {
    /// Año civil.
    pub year: i64,
    /// Mes 1–12.
    pub month: u32,
    /// Día 1–31.
    pub day: u32,
    /// Hora 0–23.
    pub hour: u32,
    /// Minuto 0–59.
    pub minute: u32,
    /// Segundo 0–59.
    pub second: u32,
}

/// Resultado de un servicio de plataforma.
///
/// El backend devuelve el mensaje ya redactado para el usuario, de modo que el
/// llamador solo tenga que mostrarlo.
#[allow(dead_code)] // Todavía no hay servicios migrados que lo usen; evita inventar uno.
pub type PlatformResult<T> = Result<T, String>;

/// Por qué no arrancó el host de atajos globales.
///
/// Lo comparten el backend Win32 (que sí registra `RegisterHotKey`) y el
/// backend no Windows (que siempre responde [`Unsupported`](Self::Unsupported)).
/// El llamador portable traduce cada variante a su mensaje de usuario; el
/// backend no redacta texto que dependa de tipos ajenos a la fachada.
#[derive(Debug)]
pub enum HotkeyError {
    /// No se pudo crear el hilo del host.
    ThreadSpawn(std::io::Error),
    /// `RegisterHotKey` rechazó el atajo con este `GetLastError`.
    Register(u32),
    /// El hilo terminó antes de confirmar el registro (el canal se cerró).
    EndedEarly,
    /// La plataforma no tiene registro de atajos globales.
    #[allow(dead_code)] // Solo lo construye el backend no Windows.
    Unsupported,
}

/// Raíz del registro que un servicio puede abrir.
///
/// El tipo es portable porque no contiene un `HKEY`: el backend de Windows lo
/// traduce a `HKEY_CURRENT_USER`/`HKEY_LOCAL_MACHINE` y el backend no Windows
/// rechaza toda operación con [`RegistryError::Unsupported`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistryHive {
    /// `HKEY_CURRENT_USER`: ajustes del usuario actual, sin elevación.
    CurrentUser,
    /// `HKEY_LOCAL_MACHINE`: ajustes del equipo, habitualmente solo lectura.
    LocalMachine,
}

/// Fallo de una operación de registro.
///
/// Es el contrato mínimo que necesitan los llamadores para decidir sin ver
/// códigos ni handles: ausencia real, permiso, tipo inesperado u otro código
/// nativo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistryError {
    /// La clave o el valor no existen.
    NotFound,
    /// Falta un tramo intermedio de la ruta de la clave.
    PathNotFound,
    /// El usuario actual no tiene acceso.
    AccessDenied,
    /// El valor existe pero no es del tipo esperado.
    WrongType,
    /// El valor cambió entre la consulta de tamaño y la lectura.
    Changed,
    /// El dato no cabe en la longitud que admite el registro.
    TooLong,
    /// Otro fallo del sistema, con su código nativo.
    Code(u32),
    /// La plataforma no tiene registro (backend no Windows).
    #[allow(dead_code)] // Solo la construye el backend no Windows.
    Unsupported,
}

/// Capacidades reales que ofrece un backend de la fachada.
///
/// La UI debe consultarlas antes de ofrecer una acción: una capacidad en
/// `false` se oculta o deshabilita con un texto breve, nunca se deja un botón
/// que falle al pulsarlo. El backend Windows las declara todas; el mock (host
/// no soportado) no declara ninguna.
///
/// Todavía no hay consumidores en la UI: se añaden en una fase posterior.
#[allow(dead_code)] // La UI las consultará más adelante; hoy solo las prueba la suite.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlatformCapabilities {
    /// Captura de pantalla en alguno de sus modos.
    pub capture: bool,
    /// Captura de una ventana concreta (necesita listar ventanas).
    pub window_capture: bool,
    /// Excluir las ventanas propias de la captura.
    pub capture_exclusion: bool,
    /// Leer la posición global del cursor.
    pub global_pointer: bool,
    /// Registrar atajos globales.
    pub global_hotkeys: bool,
    /// Gestionar Impr Pant y abrir su página de ajustes.
    pub printscreen_setup: bool,
    /// Panel que no toma foco al aparecer y se arma tras un clic.
    pub panel_no_activate: bool,
    /// Icono de bandeja.
    pub tray: bool,
    /// Diálogos nativos de mensaje y de fichero.
    pub dialogs: bool,
    /// Arranque al iniciar sesión.
    pub login_item: bool,
    /// Publicar en el portapapeles del sistema.
    pub clipboard: bool,
    /// Leer y escribir ajustes en el registro del sistema.
    pub registry: bool,
    /// Leer el tema claro/oscuro que anuncia el sistema.
    pub system_theme: bool,
    /// Reproducir sonido.
    pub sound: bool,
}

impl RegistryError {
    /// Código nativo subyacente, si existe.
    ///
    /// En Windows [`NotFound`](Self::NotFound),
    /// [`PathNotFound`](Self::PathNotFound) y
    /// [`AccessDenied`](Self::AccessDenied) corresponden a
    /// `ERROR_FILE_NOT_FOUND` (2), `ERROR_PATH_NOT_FOUND` (3) y
    /// `ERROR_ACCESS_DENIED` (5); se conservan para que los mensajes
    /// existentes no pierdan el número.
    pub fn code(self) -> Option<u32> {
        match self {
            Self::NotFound => Some(2),
            Self::PathNotFound => Some(3),
            Self::AccessDenied => Some(5),
            Self::Code(code) => Some(code),
            Self::WrongType | Self::Changed | Self::TooLong | Self::Unsupported => None,
        }
    }
}
