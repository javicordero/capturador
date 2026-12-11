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

/// Reduce un locale POSIX (LC_ALL, LANG o LC_MESSAGES) al idioma que la app
/// distingue.
///
/// Solo cuenta la lengua primaria (lo anterior al primer guion bajo, guion o
/// punto), sin distinguir mayúsculas: "es", "es_ES.UTF-8" y "ES-419" son
/// español; "C", "POSIX", una cadena vacía o un locale desconocido caen en
/// SystemLanguage::Other (la app usa inglés).
pub(crate) fn language_from_locale(locale: &str) -> SystemLanguage {
    let primary = locale.split(['_', '-', '.']).next().unwrap_or_default();
    if primary.eq_ignore_ascii_case("es") {
        SystemLanguage::Spanish
    } else {
        SystemLanguage::Other
    }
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

/// Host nativo que oculta y vuelve a mostrar ventanas para una captura.
///
/// El motor [`CaptureVisibility`] es portable; cada backend aporta las
/// operaciones nativas sobre su propio tipo de ventana. `Window` nunca cruza
/// la fachada: es el `HWND` envuelto de Windows, un XID o un `NSWindow`.
pub trait CaptureHost {
    /// Ventana del backend.
    type Window: Clone;

    /// Identificador opaco del primer plano actual.
    ///
    /// Solo se compara con otro valor del mismo host; no se interpreta ni se
    /// desreferencia.
    fn foreground(&self) -> isize;

    /// Oculta `window` de inmediato.
    ///
    /// - `Ok(Some(focused))`: se ocultó; `focused` dice si tenía el primer
    ///   plano antes.
    /// - `Ok(None)`: no había nada que ocultar (ventana cerrada, minimizada o
    ///   ya oculta); se salta sin abortar la captura.
    /// - `Err`: la ventana sigue viva y visible; la instantánea la incluiría.
    fn hide(&self, window: &Self::Window) -> Result<Option<bool>, String>;

    /// Muestra `window` y, si `focus`, intenta devolverle el primer plano.
    ///
    /// Devuelve si se mostró y, cuando se pidió foco, si lo consiguió.
    fn show(&self, window: &Self::Window, focus: bool) -> bool;

    /// Espera una sola vez a que el compositor confirme lo ocultado.
    ///
    /// El motor la llama exactamente una vez después de la última ocultación
    /// con éxito, nunca por ventana: ocultar N ventanas cuesta una espera, no
    /// N. Debe ejecutarse en el hilo de UI, como [`Self::hide`].
    ///
    /// Por defecto delega en el `sync_compositor` de la plataforma (no-op en
    /// el mock, round-trip X11 en Linux), para que ningún backend pierda la
    /// garantía que ya tenía antes de capturar.
    fn sync_compositor(&self) -> Result<(), String> {
        crate::platform::sync_compositor()
    }
}

/// Ventanas propias ocultas durante una captura, con su estado de foco.
///
/// Conserva la semántica que tenía el backend Win32 y la hace probable en
/// cualquier host con un [`CaptureHost`] de prueba:
///
/// - Se muestrea el primer plano **antes** de ocultar: ocultar nuestras
///   ventanas cambia el foco, así que muestrear después mediría nuestra
///   ocultación y no la elección del usuario.
/// - Las ventanas se ocultan en orden; si una falla, se revierte lo ya
///   ocultado (en orden inverso) y se propaga el error.
/// - Tras la última ocultación se espera **una sola** confirmación del
///   compositor ([`CaptureHost::sync_compositor`]), no una por ventana. Si la
///   espera falla, también se revierte: sin fotograma confirmado la
///   instantánea podría incluir una ventana propia a medio ocultar.
/// - Al restaurar se vuelve a muestrear el foco: solo se devuelve el primer
///   plano si sigue siendo el de antes de ocultar (o el que quedó al
///   ocultarlas). Si el usuario cambió de aplicación durante la selección,
///   las ventanas se muestran sin activarse.
/// - Las ventanas cerradas se saltan tanto al ocultar como al restaurar.
#[derive(Clone)]
pub struct CaptureVisibility<H: CaptureHost> {
    host: H,
    hidden: Vec<(H::Window, bool)>,
    /// Primer plano antes de ocultar: donde trabajaba el usuario.
    fallback_focus: isize,
    /// Primer plano con nuestras ventanas ya ocultas. Reconoce el caso en que
    /// nuestro panel era el primer plano ocultado; un valor distinto de ambos
    /// significa que el usuario cambió de aplicación durante la selección.
    settled_foreground: isize,
}

impl<H: CaptureHost + Default> CaptureVisibility<H> {
    /// Oculta `windows` con el host por defecto del backend.
    ///
    /// Debe ejecutarse en el hilo de UI del host, antes de ocultar la primera
    /// ventana: el primer plano del usuario se muestrea primero.
    pub fn hide_windows<'a>(
        windows: impl IntoIterator<Item = &'a H::Window>,
    ) -> Result<Self, String>
    where
        H::Window: 'a,
    {
        Self::hide_windows_with(H::default(), windows)
    }
}

impl<H: CaptureHost> CaptureVisibility<H> {
    /// Oculta `windows` con un host explícito (los backends pasan el suyo y
    /// las pruebas uno falso que registra las llamadas).
    pub fn hide_windows_with<'a>(
        host: H,
        windows: impl IntoIterator<Item = &'a H::Window>,
    ) -> Result<Self, String>
    where
        H::Window: 'a,
    {
        let mut visibility = Self {
            fallback_focus: host.foreground(),
            settled_foreground: 0,
            hidden: Vec::new(),
            host,
        };
        for window in windows {
            match visibility.host.hide(window) {
                Ok(Some(focused)) => visibility.hidden.push((window.clone(), focused)),
                Ok(None) => {}
                Err(error) => {
                    visibility.roll_back();
                    return Err(error);
                }
            }
        }
        // Una sola espera para todo el lote: todas las ventanas ya están
        // ocultas y el compositor confirma un único fotograma sin ellas.
        if !visibility.hidden.is_empty()
            && let Err(error) = visibility.host.sync_compositor()
        {
            visibility.roll_back();
            return Err(error);
        }
        visibility.settled_foreground = visibility.host.foreground();
        Ok(visibility)
    }

    /// Revierte tras una ocultación fallida: no habrá instantánea, así que las
    /// ventanas vuelven a su sitio, con la que tenía foco activada otra vez.
    fn roll_back(self) {
        let Self { host, hidden, .. } = self;
        for (window, focused) in hidden.into_iter().rev() {
            host.show(&window, focused);
        }
    }

    /// Restaura todas las ventanas ocultas. Debe ejecutarse en el hilo de UI.
    ///
    /// Devuelve si una ventana que tenía el primer plano lo recuperó.
    pub fn restore(self) -> bool {
        self.restore_if(|_| true)
    }

    /// Restaura solo las ventanas que `permitted` acepte.
    ///
    /// Devuelve si una ventana que tenía el primer plano lo recuperó. Un
    /// `false` también cubre un `SetForegroundWindow` rechazado (el host
    /// conserva el primer plano en la aplicación que el usuario acaba de usar):
    /// las ventanas se muestran igual, solo que sin activarse.
    pub fn restore_if(self, permitted: impl Fn(&H::Window) -> bool) -> bool {
        let Self {
            host,
            hidden,
            fallback_focus,
            settled_foreground,
        } = self;
        let now = host.foreground();
        let restore_focus = now == fallback_focus || now == settled_foreground;
        let mut focus_restored = true;
        for (window, focused) in hidden.into_iter().rev() {
            if !permitted(&window) {
                continue;
            }
            let wanted = restore_focus && focused;
            let focused_now = host.show(&window, wanted);
            if wanted {
                focus_restored &= focused_now;
            }
        }
        focus_restored
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanish_locales_are_recognized_by_their_primary_language() {
        for locale in ["es", "es_ES.UTF-8", "es-419", "ES"] {
            assert_eq!(
                language_from_locale(locale),
                SystemLanguage::Spanish,
                "{locale}"
            );
        }
    }

    #[test]
    fn other_and_malformed_locales_fall_back_to_other() {
        for locale in [
            "",
            "C",
            "POSIX",
            "en_US.UTF-8",
            "e",
            "espanol",
            ".UTF-8",
            "_-",
        ] {
            assert_eq!(
                language_from_locale(locale),
                SystemLanguage::Other,
                "{locale}"
            );
        }
    }
}
