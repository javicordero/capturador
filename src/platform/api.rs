//! Contrato compartido de la fachada [`crate::platform`].
//!
//! Hoy los servicios del sistema operativo se exponen como funciones libres y
//! todos comparten el mismo tipo de error: [`String`] con un mensaje ya
//! redactado para el usuario. Todavía no hay un trait de capacidades: lo habrá
//! cuando se migre cada servicio (ventana, panel, tema, sonido, portapapeles…)
//! y tenga sentido que un mismo llamador elija backend. Mientras solo haya un
//! backend real por host, un trait con dos implementaciones que nunca se eligen
//! juntas añadiría ruido sin beneficio.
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
