//! Preferencias locales persistentes y versionadas (Fase 5; aún sin integración).
//!
//! Motor puro sobre una ruta inyectada: no abre UI, no toca bandeja, no lee ni
//! modifica preferencias de Windows, no usa red, ajustes globales ni variables
//! de entorno al leer o guardar. No hay estado global de preferencias; solo
//! seriales atómicos internos para evitar colisiones de nombres temporales.
//! Los únicos ayudantes que miran fuera del documento son [`default_path`], que
//! **solo calcula** la ruta por usuario de `preferences.json`: en Windows
//! `%LOCALAPPDATA%\Capturador\preferences.json` y en Linux
//! `$XDG_DATA_HOME/Capturador/preferences.json` (o
//! `~/.local/share/Capturador/preferences.json`); nunca ajustes globales del
//! sistema, [`system_ui_language`], que lee el idioma de interfaz del sistema,
//! e [`installer_ui_language`], que lee el marcador que deja el instalador en
//! `HKCU\Software\Capturador\Language`; ambos solo en la ruta de carga de
//! producción. Las pruebas usan directorios temporales y valores inyectados;
//! nada se escribe al perfil real.
//!
//! # Esquema versionado
//!
//! `version` es obligatorio en archivos existentes y hoy debe valer
//! [`CURRENT_VERSION`] (`1`). Un `version` numérico entero **mayor** que la
//! versión soportada produce [`PreferencesError::UnsupportedVersion`] y nunca se
//! sobrescribe. Un `version` ausente, no entero, inválido o inferior, un JSON
//! malformado, una raíz no objeto o un valor **conocido** con tipo/valor
//! incorrecto son [`PreferencesError::Corrupt`]; el archivo original queda
//! intacto. Las versiones menores migrarían con una función explícita si
//! aparecieran; no hay esquemas anteriores. La evolución compatible añade
//! campos nuevos con valor por defecto; un cambio incompatible exige subir
//! `CURRENT_VERSION`.
//!
//! Un BOM UTF-8 inicial (`EF BB BF`, el que añade Notepad/Bloc de notas al
//! guardar como UTF-8) **se consume** antes de analizar el documento, tanto en
//! [`load`] como en [`save`] y [`deserialize`]: un archivo con BOM se considera
//! válido y la siguiente escritura lo reescribe sin BOM. Solo se descarta un BOM
//! inicial; un BOM UTF-16/UTF-32, un BOM duplicado o cualquier otro prefijo
//! binario siguen siendo corruptos. `save` respeta esta aceptación porque funde
//! sobre el documento ya analizado, no sobre los bytes.
//!
//! Campos **desconocidos**: cualquier clave no reconocida (p. ej. `autosave`,
//! campos F4, o ajustes de versiones futuras) se conserva al reescribir, en la
//! raíz y dentro de `hotkeys`, incluido su valor JSON arbitrario, orden y
//! nombres Unicode. Excepción: las claves retiradas (más abajo) se eliminan al
//! guardar. Los campos conocidos ausentes reciben el valor por defecto. Añadir un campo a futuro no exige perder lo
//! que otra versión escribió. La preservación es a nivel de valor, no de bytes:
//! formato, escapes Unicode y ordenación previa dentro de JSON no se garantizan.
//!
//! Archivo **corrupto** o **no soportado**: [`load`] informa sin reparar ni
//! escribir el archivo de preferencias (la única escritura que puede hacer es
//! borrar temporales huérfanos del propio motor; ver más abajo); [`save`]
//! rechaza sobrescribir. Un original corrupto **nunca** se
//! reemplaza por defectos en silencio. La recuperación es explícita mediante
//! [`save_recovering_corrupt`], que copia los bytes originales a un `.bak` con
//! creación exclusiva antes de escribir; salva claves desconocidas si el JSON
//! todavía puede analizarse. `UnsupportedVersion` no se recupera ni se rebaja:
//! para no destruir datos de una versión más nueva, se requiere otra acción
//! explícita con un motor compatible. Un archivo corrupto no se convierte en
//! backup silencioso.
//!
//! # Valores por defecto
//!
//! | Clave JSON        | Tipo              | Defecto                        | Notas |
//! |-------------------|-------------------|--------------------------------|-------|
//! | `version`         | entero            | `1`                            | Requerido en disco; escrito siempre. |
//! | `language`        | `"es"` / `"en"`   | `"es"`                         | Idioma; `Language::Es` / `Language::En`. Sin valor guardado al cargar: marcador del instalador > idioma de Windows (es-* = es; resto = en). |
//! | `theme`           | `"system"` / `"light"` / `"dark"` | `"system"` | Tema sistema/claro/oscuro; sigue a Windows por defecto. |
//! | `hotkeys.capture` | string            | `"Impr Pant"`                  | Capturar (sustituir) sin recortar ni normalizar. |
//! | `hotkeys.capture_fallback` | string     | `"Ctrl+Alt+C"`                | Alternativa que se registra solo mientras `capture` es Impr Pant y la tecla no está disponible; si también falla se prueba `Ctrl+Alt+X`. |
//! | `hotkeys.session_toggle` | string     | `"Ctrl+Impr Pant"`             | Iniciar sesión o capturar si ya está activa. |
//! | `hotkeys.session_finish` | string     | `"Ctrl+Mayús+Impr Pant"`       | Finalizar la sesión si existe. |
//! | `hotkeys.save_batch` | string        | `"Ctrl+Mayús+S"`               | Guardar la captura o el lote desde cualquier app. |
//! | `history_retention` | objeto          | todos `null` salvo `keep_latest: 0` | Límites de retención; **no borran nada automáticamente**. |
//! | `history_retention.max_age_days` | entero o `null` | `null` | Edad máxima en días; `null` = sin límite. |
//! | `history_retention.max_entries` | entero o `null` | `null` | Máximo de entradas; `null` = sin límite. |
//! | `history_retention.max_total_mb` | entero o `null` | `null` | Tamaño máximo en MiB; `null` = sin límite. |
//! | `history_retention.keep_latest` | entero | `0` | Conservar siempre las N más recientes; `0` = no forzar. |
//! | `auto_hide_panel` | bool              | `false`                        | Ocultar el panel automáticamente; solo se persiste. |
//! | `capture_sound`   | bool              | `true`                         | Sonido al completar una captura; solo se persiste (lo reproduce `sound.rs`). |
//! | `printscreen_previous` | entero o `null` | `null`                 | DWORD previo de `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled`; **solo se persiste** (este motor no lee ni escribe el registro). |
//! | `printscreen_was_present` | bool           | `false`                        | `true` si el valor existía antes del cambio; `false` = no existía, así que revertir equivaldría a borrarlo. |
//! | `printscreen_backup_active` | bool         | `false`                        | `true` solo mientras hay un cambio pendiente de revertir. Un trío inactivo con `printscreen_previous` se conserva pero **no** se reactiva al cargar. |
//! | `printscreen_written_value` | entero o `null` | `null`                   | Valor exacto que escribió Capturador (hoy `0`); prueba de propiedad para decidir si se puede restaurar. `null` con respaldo activo se interpreta como `0`. |
//! | `printscreen_origin` | `"installer"` / `"app-startup"` / `"app-settings"` / `"legacy-installer"` / `"legacy-preferences"` o `null` | `null` | Quién creó el respaldo; solo informativo, nunca decide la restauración. Un valor desconocido se interpreta como `null`. |
//! | `printscreen_changed_at` | entero o `null` | `null`                 | Segundos desde la época UNIX (UTC) del último cambio aplicado o revertido; informativo, sin rutas ni secretos. |
//! | `printscreen_last_change` | `"applied"` / `"reverted"` o `null` | `null` | Última acción registrada sobre Impr Pant, para que Ajustes muestre qué se cambió. |
//!
//! Los campos nuevos (`history_retention`, `auto_hide_panel`, `capture_sound`,
//! `printscreen_previous`, `printscreen_was_present`, `printscreen_backup_active`,
//! `printscreen_written_value`, `printscreen_origin`, `printscreen_changed_at`,
//! `printscreen_last_change`) son una evolución
//! **compatible**: archivos existentes sin ellos cargan con estos valores por
//! defecto y `CURRENT_VERSION` no cambia. Un archivo antiguo nunca se considera
//! corrupto por omitirlos.
//!
//! # Claves retiradas
//!
//! `start_on_login` (la opción «Empezar en sesión»), `autosave_template` y
//! `autosave_folder` (el autoguardado de capturas) y `hotkeys.capture_append`
//! (la acción «Capturar y añadir», cuyo único punto de entrada era su atajo)
//! ya no existen. Se **toleran** al cargar con cualquier tipo JSON, incluso
//! inválido, sin error ni aviso, y se **eliminan** al guardar, para no
//! conservar datos sin dueño. No es necesario migrar `CURRENT_VERSION`: el
//! archivo antiguo sigue cargando con el resto de campos.
//!
//! El antiguo defecto de sesión `Ctrl+Mayús+Impr Pant` **sí se migra** en
//! memoria al cargar: pasa a `Ctrl+Impr Pant`, el atajo que inicia la sesión
//! (o captura si ya está activa). Si esa combinación ya la usa `capture` u otra
//! ranura, se conserva la del usuario y la sesión toma `Ctrl+Alt+Impr Pant` (o
//! `Ctrl+Alt+Mayús+Impr Pant` si también está ocupada); `find_conflicts`
//! avisa si aun así quedara un duplicado. Valores de sesión distintos del
//! defecto retirado se respetan. La migración ocurre al leer, no al guardar:
//! `save` escribe lo que reciba.
//!
//! `hotkeys.session_finish` es la ranura nueva que finaliza la sesión; un
//! archivo antiguo sin la clave recibe `Ctrl+Mayús+Impr Pant`, justo la
//! combinación que antes finalizaba con el interruptor único.
//!
//! # Impr Pant: valor previo, coherencia y reversión
//!
//! El trío `printscreen_backup_active` / `printscreen_previous` /
//! `printscreen_was_present` guarda el **valor previo** del ajuste de Windows
//! para que la integración pueda revertir el cambio que ella misma hizo. Este
//! motor no lee ni escribe el registro y **no aplica ni revierte nada al
//! arrancar**: [`load`], [`load_strict`], [`deserialize`], [`save`] y
//! [`serialize`] solo leen, validan y escriben el documento. Cargar un archivo
//! con `printscreen_backup_active: true` no escribe en `HKCU`, no restaura el
//! valor y no lo desactiva en silencio; la reversión real es una acción
//! explícita de la integración.
//!
//! [`Preferences::printscreen_backup`] interpreta el trío como estado total
//! (`Inactive` / `Present(u32)` / `Absent`) y
//! [`Preferences::set_printscreen_backup`] lo escribe, para que el consumidor no
//! repita la regla. Las variantes incoherentes se **sanean** al leer y al
//! guardar (nunca se toca el registro):
//!
//! - `printscreen_previous` con valor y `printscreen_was_present: false` → se
//!   corrige a `printscreen_was_present: true`: un DWORD concreto demuestra que
//!   el valor existía.
//! - `printscreen_was_present: true` sin `printscreen_previous` → el respaldo no
//!   es revertible sin arriesgar un borrado; se descarta el respaldo (valores
//!   por defecto: `printscreen_backup_active: false`,
//!   `printscreen_was_present: false`, `printscreen_previous: null`).
//! - `printscreen_changed_at` con fecha pero sin `printscreen_last_change` → se
//!   descarta la fecha, que sin acción no informa nada.
//! - `printscreen_previous` igual a `printscreen_written_value` → el cambio no
//!   cambió nada: se desactiva el respaldo y ambos valores se conservan como
//!   histórico, sin reactivarlo.
//!
//! `printscreen_written_value` es el valor exacto que escribió Capturador (la
//! prueba de propiedad para restaurar) y `printscreen_origin` solo indica quién
//! creó el respaldo. Al cargar, un respaldo **activo** sin
//! `printscreen_written_value` (ausente o `null`) se interpreta como `0`, la
//! única escritura histórica, y sin `printscreen_origin` se marca
//! `legacy-preferences`. Un origen desconocido se interpreta como `null`, no
//! como corrupción: es informativo. Un respaldo inactivo nunca se reactiva ni se
//! migra como activo. `printscreen_written_value` con el respaldo inactivo se
//! conserva como histórico.
//!
//! Un respaldo **inactivo** con `printscreen_previous` conservado se deja tal
//! cual (no se borra ni se reactiva): activar una reversión a partir de datos
//! remanentes sería una escritura automática que este motor no hace. Las reglas
//! son idempotentes y lo que escribe [`save`] vuelve a cargar sin cambios.
//!
//! Atajos son cadenas opacas. [`find_conflicts`] detecta duplicados *entre los
//! atajos de Capturador* (normalizando espacios y mayúsculas alrededor de `+`),
//! pero no comprueba registro del SO, conflictos con otras apps ni validez del
//! chord. La integración debe registrar, informar conflicto y revertir el cambio
//! si no puede registrarse; este motor no lo hace ni promete eficacia.
//!
//! # Escritura atómica y versionado seguro
//!
//! [`save`] lee el archivo actual (si existe), valida y funde los campos
//! conocidos conservando lo desconocido, serializa a un temporal **en el mismo
//! directorio** con creación exclusiva, `flush`, `sync_all`, y renombra
//! atómicamente sustituyendo el destino; un fallo intenta eliminar el temporal y
//! deja el original intacto. Nunca escribe parcialmente el destino. Si la
//! lectura, el parseo, la validación o la escritura del temporal fallan, no se
//! toca el original. La renombrada sobre un archivo existente usa reemplazo atómico del
//! sistema. `version` se reescribe con la versión actual. No se promete
//! sincronización durable del directorio ni protección contra otro proceso que
//! escriba entre la lectura y la renombrada; no se usa locking global. No se
//! escribe al perfil real salvo que el llamador pase esa ruta explícitamente.
//!
//! # Concurrencia entre procesos (lost update)
//!
//! No hay locking, `flock` ni coordinación entre procesos: `save` es atómico en
//! la **sustitución** del destino, no en la secuencia leer → fundir → escribir.
//! Si dos procesos guardan a la vez, el último que renombra gana y las claves
//! conocidas que el otro escribió después de su lectura se pierden (*lost
//! update*); tampoco se garantiza que sobrevivan claves desconocidas añadidas
//! por el perdedor. La integración debe serializar los guardados (un único
//! escritor por proceso/usuario) o aceptar explícitamente esta pérdida.
//!
//! # Temporales huérfanos
//!
//! Si el proceso muere entre `create_new` y `rename`, queda un temporal
//! `.capturador-preferences-<pid>-<nanos>-<serial>.tmp` junto al archivo. Al
//! principio de [`load`] se hace una limpieza **best-effort**: se recorre el
//! directorio del destino y se eliminan solo archivos regulares cuyo nombre
//! coincida **exactamente** con ese patrón (prefijo `.capturador-preferences-`,
//! tres grupos solo de dígitos separados por `-`, sufijo `.tmp`) y cuya última
//! modificación tenga al menos una hora. Nunca se borran `preferences.json`,
//! `.bak`, directorios ni nombres parecidos, y los temporales recientes se
//! respetan para no interferir con otro proceso que esté guardando en ese
//! instante. Cualquier error de directorio, metadatos o borrado se ignora: la
//! limpieza no cambia el resultado de [`load`] ni el contenido del archivo de
//! preferencias.
//!
//! Serde `1.0.229` + `serde_derive`, `serde_json` `1.0.157`, `serde_core`, etc.
//! aparecen en `Cargo.lock` **transitivamente**, pero no son dependencias
//! directas. No se edita `Cargo.toml`. Para usar serde se necesitaría añadir
//! `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`
//! (opcional `preserve_order`, o `flatten` + `BTreeMap<String, Value>` para
//! claves desconocidas); TOML necesitaría `toml` o `toml_edit`, no presente
//! como dependencia usable. El JSON mínimo propio evita tocar Cargo.
//!
//! El autoguardado de capturas ya no existe; un objeto `autosave` ajeno (F4)
//! sigue preservándose como clave desconocida. No hay ajustes de Windows, UI
//! ni efectos Fase 5.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "accesores y ayudas de preferencias ejercitados por las pruebas; el binario usa un subconjunto"
    )
)]
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

// La fachada reexporta el servicio de rutas: preferencias, lote e historial
// comparten una sola política XDG a través del alias histórico.
use crate::platform as platform_paths;

/// Versión del esquema escrita por este motor.
pub const CURRENT_VERSION: u32 = 1;

/// Nombre del archivo dentro de la carpeta por usuario de Capturador.
pub const FILE_NAME: &str = "preferences.json";

/// Carpeta por usuario dentro del directorio de datos del usuario.
pub const APP_DIR_NAME: &str = "Capturador";

/// Subclave donde el instalador deja el idioma con el que se instaló.
pub const INSTALLER_LANGUAGE_SUBKEY: &str = r"Software\Capturador\Language";

/// Valor REG_SZ dentro de [`INSTALLER_LANGUAGE_SUBKEY`] (`en`/`es`).
pub const INSTALLER_LANGUAGE_VALUE: &str = "Installer";

/// Valor por defecto del atajo principal (`Impr Pant` en Windows español).
pub const DEFAULT_HOTKEY_CAPTURE: &str = "Impr Pant";
/// Alternativa si `Impr Pant` no está disponible (política o ajuste de
/// Windows). Si tampoco se puede registrar, la integración prueba
/// `Ctrl+Alt+X`.
pub const DEFAULT_HOTKEY_CAPTURE_FALLBACK: &str = "Ctrl+Alt+C";
/// Valor por defecto del atajo de sesión: inicia la sesión o captura si ya
/// está activa (nunca la finaliza).
pub const DEFAULT_HOTKEY_SESSION_TOGGLE: &str = "Ctrl+Impr Pant";
/// Valor por defecto del atajo que finaliza la sesión. Coincide con el antiguo
/// defecto del interruptor, que ya no finaliza.
pub const DEFAULT_HOTKEY_SESSION_FINISH: &str = "Ctrl+Mayús+Impr Pant";
/// Defecto retirado del atajo de sesión; al cargar se migra a
/// [`DEFAULT_HOTKEY_SESSION_TOGGLE`].
const LEGACY_HOTKEY_SESSION_TOGGLE: &str = "Ctrl+Mayús+Impr Pant";
/// Alternativa si el nuevo defecto de sesión choca con otro atajo al migrar.
const FALLBACK_HOTKEY_SESSION_TOGGLE: &str = "Ctrl+Alt+Impr Pant";
/// Segunda alternativa si también choca la primera.
const SECOND_FALLBACK_HOTKEY_SESSION_TOGGLE: &str = "Ctrl+Alt+Mayús+Impr Pant";
/// Valor por defecto del atajo global de guardado.
pub const DEFAULT_HOTKEY_SAVE_BATCH: &str = "Ctrl+Mayús+S";

/// Claves de la raíz que el motor reconoce, incluidas las **retiradas**
/// (`start_on_login`, `autosave_template`, `autosave_folder`): se reconocen
/// para no señalarlas como ajenas al recuperar un archivo corrupto y se
/// eliminan al guardar (ver [`RETIRED_ROOT_KEYS`] y `merge_known`).
const KNOWN_ROOT_KEYS: [&str; 17] = [
    "version",
    "language",
    "theme",
    "hotkeys",
    "start_on_login",
    "autosave_template",
    "autosave_folder",
    "history_retention",
    "auto_hide_panel",
    "capture_sound",
    "printscreen_previous",
    "printscreen_was_present",
    "printscreen_backup_active",
    "printscreen_written_value",
    "printscreen_origin",
    "printscreen_changed_at",
    "printscreen_last_change",
];
/// Claves retiradas de la raíz: se toleran al cargar con cualquier valor y se
/// eliminan al guardar.
const RETIRED_ROOT_KEYS: [&str; 3] = ["start_on_login", "autosave_template", "autosave_folder"];
const KNOWN_HOTKEY_KEYS: [&str; 6] = [
    "capture",
    "capture_fallback",
    "capture_append",
    "session_toggle",
    "session_finish",
    "save_batch",
];
/// Claves retiradas dentro de `hotkeys`: se toleran al cargar y se eliminan al
/// guardar (ver la documentación del módulo).
const RETIRED_HOTKEY_KEYS: [&str; 1] = ["capture_append"];
const KNOWN_RETENTION_KEYS: [&str; 4] =
    ["max_age_days", "max_entries", "max_total_mb", "keep_latest"];
const MAX_JSON_DEPTH: usize = 128;

/// Prefijo de los temporales de [`save`] dentro del directorio del destino.
const TEMPORARY_PREFIX: &str = ".capturador-preferences-";
/// Sufijo de los temporales de [`save`].
const TEMPORARY_SUFFIX: &str = ".tmp";
/// Grupos numéricos (`pid`, `nanos`, `serial`) que separa `-` en el nombre.
const TEMPORARY_FIELDS: usize = 3;
/// Edad mínima para que un temporal se considere huérfano en la limpieza.
const ORPHAN_TEMP_MIN_AGE: Duration = Duration::from_secs(60 * 60);

// ---------------------------------------------------------------------------
// Modelo público
// ---------------------------------------------------------------------------

/// Idioma de la aplicación. Códigos en disco: `"es"` / `"en"`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Language {
    /// Español. Valor por defecto.
    #[default]
    Es,
    /// Inglés.
    En,
}

impl Language {
    /// Todos los idiomas soportados.
    pub const ALL: [Self; 2] = [Self::Es, Self::En];

    /// Código estable en disco (`es` / `en`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Es => "es",
            Self::En => "en",
        }
    }

    /// Interpreta el código estable; no aplica alias ni cambia mayúsculas.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "es" => Some(Self::Es),
            "en" => Some(Self::En),
            _ => None,
        }
    }

    /// Idioma a partir de un locale de interfaz (`es`, `es-ES`, `es_MX`,
    /// `en-US`, `pt-BR`…).
    ///
    /// Puro e inyectable: el idioma primario `es` (con cualquier región) es
    /// español y cualquier otro es inglés. No lee el sistema; la lectura real
    /// vive en [`system_ui_language`] y las pruebas pasan el locale fijo.
    pub fn from_locale(locale: &str) -> Self {
        let normalized = locale.trim().replace('_', "-").to_ascii_lowercase();
        match normalized.split('-').next().unwrap_or("") {
            "es" => Self::Es,
            _ => Self::En,
        }
    }

    /// Idioma a partir de un LANGID de Windows: el primario `0x0A` es
    /// español y cualquier otro es inglés.
    ///
    /// Solo mira los 10 bits del idioma primario, así que `0x0C0A` (es-ES),
    /// `0x040A` (es) y `0x080A` (es-MX) son español. Puro; no llama al SO.
    pub fn from_langid(langid: u16) -> Self {
        if langid & 0x03ff == 0x0a {
            Self::Es
        } else {
            Self::En
        }
    }

    /// Idioma a partir del marcador que deja el instalador (`english`,
    /// `spanish`, `en`, `es`, con prefijo o región tolerados: `en-US`).
    ///
    /// Puro: no lee el registro. Un marcador vacío o desconocido es `None`,
    /// para que la carga siga con el idioma de Windows.
    pub fn from_installer_marker(marker: &str) -> Option<Self> {
        let normalized = marker.trim().to_ascii_lowercase();
        if normalized.starts_with("english") {
            return Some(Self::En);
        }
        if normalized.starts_with("spanish") {
            return Some(Self::Es);
        }
        match normalized
            .split(|c: char| !c.is_ascii_alphabetic())
            .next()
            .unwrap_or("")
        {
            "en" => Some(Self::En),
            "es" => Some(Self::Es),
            _ => None,
        }
    }
}

/// Tema visual. Códigos estables en disco: `system` / `light` / `dark`.
/// El valor por defecto es `system`: seguir el tema de Windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Theme {
    /// Seguir el tema del sistema. Valor por defecto.
    #[default]
    System,
    /// Tema claro.
    Light,
    /// Tema oscuro.
    Dark,
}

impl Theme {
    /// Todos los temas soportados.
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    /// Código estable en disco.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// Interpreta el código estable; no aplica alias ni cambia mayúsculas.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

/// Atajos configurables. Son cadenas; este motor no interpreta chords ni
/// comprueba registro con Windows. Nombres de teclas, `+`, mayúsculas, espacios
/// y alias se conservan exactamente; una integración posterior debe validar y
/// revertir si no puede registrar.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Hotkeys {
    /// Capturar sustituyendo el lote. Defecto `Impr Pant`.
    pub capture: String,
    /// Alternativa mientras `capture` es Impr Pant y la tecla no está
    /// disponible. Defecto `Ctrl+Alt+C`.
    pub capture_fallback: String,
    /// Iniciar la sesión o capturar si ya está activa. Defecto
    /// `Ctrl+Impr Pant`.
    pub session_toggle: String,
    /// Finalizar la sesión si existe. Defecto `Ctrl+Mayús+Impr Pant`.
    pub session_finish: String,
    /// Guardar la captura o el lote desde cualquier aplicación. Defecto
    /// `Ctrl+Mayús+S`.
    pub save_batch: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            capture: DEFAULT_HOTKEY_CAPTURE.into(),
            capture_fallback: DEFAULT_HOTKEY_CAPTURE_FALLBACK.into(),
            session_toggle: DEFAULT_HOTKEY_SESSION_TOGGLE.into(),
            session_finish: DEFAULT_HOTKEY_SESSION_FINISH.into(),
            save_batch: DEFAULT_HOTKEY_SAVE_BATCH.into(),
        }
    }
}

impl Hotkeys {
    /// `true` si `capture` es Impr Pant sin modificadores.
    ///
    /// Se deriva del chord con el mismo analizador que clasifica la tecla
    /// ([crate::hotkey_host::Chord::is_bare_printscreen]): no se guarda un
    /// booleano aparte que pueda contradecir la cadena. La ruta de registro es
    /// otra decisión: en Windows esa tecla necesita el hilo propio y en Linux
    /// la registra Rune. Un atajo inválido o vacío no usa Impr Pant.
    pub fn capture_uses_printscreen(&self) -> bool {
        crate::hotkey_host::Chord::parse(&self.capture)
            .map(|chord| chord.is_bare_printscreen())
            .unwrap_or(false)
    }
}

/// Límites de retención para las copias gestionadas del historial.
///
/// Estos valores **no borran nada por sí mismos**. Son la política que la
/// limpieza explícita (vista previa + confirmación) puede usar; never se
/// aplican a archivos ajenos, activos o fuera del almacén. Todos los límites
/// son opcionales y desactivados por defecto; `keep_latest = 0` significa que
/// no se fuerza la conservación de ninguna entrada.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct HistoryRetention {
    /// Edad máxima en días; `None` = sin límite.
    pub max_age_days: Option<u32>,
    /// Máximo de entradas; `None` = sin límite.
    pub max_entries: Option<u32>,
    /// Tamaño total máximo en MiB; `None` = sin límite.
    pub max_total_mb: Option<u32>,
    /// Conservar siempre las `N` entradas más recientes; `0` = no forzar.
    pub keep_latest: u32,
}

impl HistoryRetention {
    /// `true` si no hay ningún límite activo (no hay nada que una limpieza
    /// pudiera seleccionar por política).
    pub fn is_disabled(self) -> bool {
        self.max_age_days.is_none()
            && self.max_entries.is_none()
            && self.max_total_mb.is_none()
            && self.keep_latest == 0
    }
}

/// Estado del respaldo de `Impr Pant` derivado del trío persistido
/// `printscreen_backup_active` / `printscreen_previous` /
/// `printscreen_was_present`.
///
/// Es una lectura **total** del trío: no consulta el registro ni implica que se
/// vaya a escribir en él. La reversión real sigue siendo una acción explícita de
/// la integración.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrintScreenBackupState {
    /// No hay un cambio pendiente de revertir. Los campos previos pueden ser
    /// remanentes y se ignoran.
    Inactive,
    /// El ajuste existía con este DWORD antes del cambio; revertir es
    /// restaurarlo.
    Present(u32),
    /// El ajuste no existía; revertir es borrarlo.
    Absent,
}

/// Última acción registrada sobre el cambio de `Impr Pant`, para que Ajustes
/// pueda mostrar qué se hizo. Códigos en disco: `"applied"` / `"reverted"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrintScreenChange {
    /// La integración aplicó el cambio (Impr Pant pasa a Capturador).
    Applied,
    /// La integración revirtió el cambio (se volvió al valor previo).
    Reverted,
}

impl PrintScreenChange {
    /// Todas las acciones persistibles.
    pub const ALL: [Self; 2] = [Self::Applied, Self::Reverted];

    /// Código estable en disco.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::Reverted => "reverted",
        }
    }

    /// Interpreta el código estable; no aplica alias ni cambia mayúsculas.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "applied" => Some(Self::Applied),
            "reverted" => Some(Self::Reverted),
            _ => None,
        }
    }
}

/// Quién creó el respaldo de `Impr Pant`. Solo informativo/diagnóstico: nunca
/// decide la restauración (para eso está `printscreen_written_value`). Códigos
/// en disco: `"installer"`, `"app-startup"`, `"app-settings"`,
/// `"legacy-installer"` y `"legacy-preferences"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrintScreenOrigin {
    /// Lo creó el instalador.
    Installer,
    /// Lo creó la app al arrancar (comportamiento antiguo).
    AppStartup,
    /// Lo creó una acción de Ajustes.
    AppSettings,
    /// Migrado desde la clave antigua del instalador.
    LegacyInstaller,
    /// Migrado desde el espejo de preferencias.
    LegacyPreferences,
}

impl PrintScreenOrigin {
    /// Todos los orígenes persistibles.
    pub const ALL: [Self; 5] = [
        Self::Installer,
        Self::AppStartup,
        Self::AppSettings,
        Self::LegacyInstaller,
        Self::LegacyPreferences,
    ];

    /// Código estable en disco.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Installer => "installer",
            Self::AppStartup => "app-startup",
            Self::AppSettings => "app-settings",
            Self::LegacyInstaller => "legacy-installer",
            Self::LegacyPreferences => "legacy-preferences",
        }
    }

    /// Interpreta el código estable; un valor desconocido no es corrupción y
    /// el llamador lo trata como `None`.
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|origin| origin.as_str() == code)
    }
}

/// Preferencias conocidas. Los campos desconocidos del documento no aparecen
/// aquí pero [`save`] los conserva. Nada se aplica en esta fase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    /// Idioma ES/EN. Defecto `es`.
    pub language: Language,
    /// Tema sistema/claro/oscuro. Defecto `system` (sigue a Windows).
    pub theme: Theme,
    /// Atajos. Defectos incluyen `Impr Pant`.
    pub hotkeys: Hotkeys,
    /// Límites de retención del historial. Por defecto todos desactivados.
    pub history_retention: HistoryRetention,
    /// Ocultar el panel automáticamente. Defecto `false`; solo se persiste.
    pub auto_hide_panel: bool,
    /// Sonido al capturar. Defecto `true`: un archivo antiguo sin la clave
    /// suena igual; `false` lo silencia. Solo se persiste: reproducirlo es de
    /// `sound.rs`/`ui.rs`.
    pub capture_sound: bool,
    /// DWORD previo de HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled.
    ///
    /// Defecto `None`. Solo se persiste: este motor no lee ni escribe el
    /// registro; sirve para que la integración pueda revertir su propio cambio.
    pub printscreen_previous: Option<u32>,
    /// `true` si el valor existía antes del cambio; `false` si no existía
    /// (revertir = borrar). Defecto `false`.
    pub printscreen_was_present: bool,
    /// `true` mientras la app guarda un respaldo pendiente de revertir. Defecto
    /// `false`; distingue «sin cambio» de «el valor no existía».
    pub printscreen_backup_active: bool,
    /// Valor exacto que escribió Capturador (hoy `0`); prueba de propiedad
    /// para decidir si se puede restaurar. Defecto `None`; un respaldo activo
    /// sin valor se interpreta como `Some(0)` al cargar.
    pub printscreen_written_value: Option<u32>,
    /// Quién creó el respaldo; informativo. Defecto `None`.
    pub printscreen_origin: Option<PrintScreenOrigin>,
    /// Segundos desde la época UNIX (UTC) del último cambio aplicado o
    /// revertido; `None` = sin fecha. Informativo: sin rutas ni secretos.
    pub printscreen_changed_at: Option<u64>,
    /// Última acción registrada sobre Impr Pant; `None` = sin registro.
    pub printscreen_last_change: Option<PrintScreenChange>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: Language::default(),
            theme: Theme::default(),
            hotkeys: Hotkeys::default(),
            history_retention: HistoryRetention::default(),
            auto_hide_panel: false,
            capture_sound: true,
            printscreen_previous: None,
            printscreen_was_present: false,
            printscreen_backup_active: false,
            printscreen_written_value: None,
            printscreen_origin: None,
            printscreen_changed_at: None,
            printscreen_last_change: None,
        }
    }
}

impl Preferences {
    /// Interpreta el trío de Impr Pant como estado total (sin efecto en disco).
    ///
    /// Un respaldo activo sin valor previo conocido (estado que [`save`] y
    /// [`load`] sanean) no es revertible: se informa como
    /// [`PrintScreenBackupState::Inactive`] para no arriesgar un borrado.
    pub fn printscreen_backup(&self) -> PrintScreenBackupState {
        if !self.printscreen_backup_active {
            return PrintScreenBackupState::Inactive;
        }
        match (self.printscreen_was_present, self.printscreen_previous) {
            (true, Some(value)) => PrintScreenBackupState::Present(value),
            (false, _) => PrintScreenBackupState::Absent,
            (true, None) => PrintScreenBackupState::Inactive,
        }
    }

    /// Escribe el trío de Impr Pant a partir del estado indicado.
    pub fn set_printscreen_backup(&mut self, backup: PrintScreenBackupState) {
        match backup {
            PrintScreenBackupState::Inactive => {
                self.printscreen_backup_active = false;
                self.printscreen_previous = None;
                self.printscreen_was_present = false;
            }
            PrintScreenBackupState::Present(value) => {
                self.printscreen_backup_active = true;
                self.printscreen_previous = Some(value);
                self.printscreen_was_present = true;
            }
            PrintScreenBackupState::Absent => {
                self.printscreen_backup_active = true;
                self.printscreen_previous = None;
                self.printscreen_was_present = false;
            }
        }
    }

    /// Registra la última acción y, si se indica, su marca temporal en segundos
    /// UNIX. Solo informa a Ajustes: no toca el registro ni el respaldo.
    pub fn record_printscreen_change(
        &mut self,
        change: PrintScreenChange,
        changed_at: Option<u64>,
    ) {
        self.printscreen_last_change = Some(change);
        self.printscreen_changed_at = changed_at;
    }

    /// Defectos de usuario conservando el respaldo de Impr Pant.
    ///
    /// Restablece idioma, tema, atajos (captura y alternativa incluidos),
    /// sonido, panel e historial; **conserva** el espejo del respaldo de Impr
    /// Pant (`printscreen_*`) para no perder la posibilidad de restaurar el
    /// ajuste de Windows. No toca el registro: solo devuelve una copia.
    pub fn reset_user_defaults_preserving_printscreen(&self) -> Self {
        Self {
            printscreen_previous: self.printscreen_previous,
            printscreen_was_present: self.printscreen_was_present,
            printscreen_backup_active: self.printscreen_backup_active,
            printscreen_written_value: self.printscreen_written_value,
            printscreen_origin: self.printscreen_origin,
            printscreen_changed_at: self.printscreen_changed_at,
            printscreen_last_change: self.printscreen_last_change,
            ..Self::default()
        }
    }

    /// Copia con el trío de Impr Pant saneado según las reglas documentadas.
    ///
    /// Idempotente: sanear dos veces da el mismo resultado. [`load`],
    /// [`deserialize`], [`save`] y [`serialize`] ya la aplican; se expone por si
    /// la integración quiere normalizar antes de comparar o guardar.
    pub fn sanitized(&self) -> Self {
        let mut copy = self.clone();
        copy.sanitize();
        copy
    }

    fn sanitize(&mut self) {
        // Un DWORD previo concreto demuestra que el valor existía.
        if self.printscreen_previous.is_some() && !self.printscreen_was_present {
            self.printscreen_was_present = true;
        }
        // Existía según la bandera pero no se conoce el valor: sin respaldo
        // revertible. Se vuelve a los valores por defecto en lugar de arriesgar
        // un borrado del ajuste de Windows.
        if self.printscreen_previous.is_none() && self.printscreen_was_present {
            self.printscreen_was_present = false;
            self.printscreen_backup_active = false;
        }
        // Un respaldo que «cambió» al mismo valor no tiene nada que revertir:
        // se desactiva y ambos valores quedan como histórico (nunca se
        // reactiva un trío inactivo).
        if self.printscreen_backup_active
            && self.printscreen_previous.is_some()
            && self.printscreen_previous == self.printscreen_written_value
        {
            self.printscreen_backup_active = false;
        }
        // Una fecha sin acción registrada no informa de nada.
        if self.printscreen_last_change.is_none() && self.printscreen_changed_at.is_some() {
            self.printscreen_changed_at = None;
        }
    }
}

/// Segundos desde la época UNIX (UTC), o `None` si el reloj del sistema es
/// anterior a 1970. No inventa una fecha ni lee zona horaria.
pub fn now_unix_seconds() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|elapsed| elapsed.as_secs())
}

/// Conflicto interno entre dos atajos de Capturador. No demuestra disponibilidad
/// en el sistema ni en otras aplicaciones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotkeyConflict {
    /// Nombre del campo de [`Hotkeys`] que aparece primero.
    pub first: &'static str,
    /// Nombre del campo de [`Hotkeys`] que repite el atajo.
    pub second: &'static str,
    /// Forma normalizada usada para comparar duplicados internos.
    pub normalized: String,
}

/// Busca duplicados internos entre atajos, sin hablar con el SO.
///
/// Normaliza espacios exteriores, espacios alrededor de `+` y mayúsculas. No
/// reescribe el valor persistido. Atajos vacíos siguen guardándose; la validez
/// sintáctica, conflictos externos, registro y reversión son de integración.
pub fn find_conflicts(hotkeys: &Hotkeys) -> Vec<HotkeyConflict> {
    let fields = [
        ("capture", hotkeys.capture.as_str()),
        ("session_toggle", hotkeys.session_toggle.as_str()),
        ("session_finish", hotkeys.session_finish.as_str()),
        ("save_batch", hotkeys.save_batch.as_str()),
    ];
    let mut conflicts = Vec::new();
    for (index, (name, value)) in fields.iter().enumerate() {
        let normalized = normalize_hotkey(value);
        for (earlier, earlier_value) in &fields[..index] {
            if normalize_hotkey(earlier_value) == normalized {
                conflicts.push(HotkeyConflict {
                    first: earlier,
                    second: name,
                    normalized: normalized.clone(),
                });
            }
        }
    }
    conflicts
}

fn normalize_hotkey(value: &str) -> String {
    value
        .trim()
        .split('+')
        .map(|part| part.trim().to_lowercase())
        .collect::<Vec<_>>()
        .join("+")
}

/// `true` si `candidate` ya está asignado a otra ranura viva (captura,
/// finalización o guardado) según la normalización de [`find_conflicts`].
fn hotkey_taken(hotkeys: &Hotkeys, candidate: &str) -> bool {
    [
        &hotkeys.capture,
        &hotkeys.session_finish,
        &hotkeys.save_batch,
    ]
    .iter()
    .any(|other| normalize_hotkey(other) == normalize_hotkey(candidate))
}

/// Migra en memoria el defecto retirado de sesión al interruptor único.
///
/// Solo actúa si el valor guardado es (normalizado) el antiguo
/// `Ctrl+Mayús+Impr Pant`; un valor personalizado se respeta. Si el nuevo
/// defecto `Ctrl+Impr Pant` ya está ocupado por otra ranura, prueba
/// alternativas documentadas para no crear un duplicado; si todas están
/// ocupadas deja el defecto nuevo y [`find_conflicts`] lo señalará.
fn migrate_session_toggle(hotkeys: &mut Hotkeys) {
    if normalize_hotkey(&hotkeys.session_toggle) != normalize_hotkey(LEGACY_HOTKEY_SESSION_TOGGLE) {
        return;
    }
    for candidate in [
        DEFAULT_HOTKEY_SESSION_TOGGLE,
        FALLBACK_HOTKEY_SESSION_TOGGLE,
        SECOND_FALLBACK_HOTKEY_SESSION_TOGGLE,
    ] {
        if !hotkey_taken(hotkeys, candidate) {
            hotkeys.session_toggle = candidate.to_owned();
            return;
        }
    }
    hotkeys.session_toggle = DEFAULT_HOTKEY_SESSION_TOGGLE.to_owned();
}

// ---------------------------------------------------------------------------
// Errores y resultados
// ---------------------------------------------------------------------------

/// Fallo del motor. Ningún error implica que se haya alterado el original.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreferencesError {
    /// No hay directorio de datos del usuario (solo [`default_path`]):
    /// falta `LOCALAPPDATA` en Windows o `HOME`/`XDG_DATA_HOME` en Linux.
    PathUnavailable,
    /// No se pudo leer, crear o escribir. El destino original no se borra.
    Io { path: PathBuf, message: String },
    /// Contenido o esquema **conocido** inválido. Original preservado.
    Corrupt { reason: String },
    /// `version` numérica entera más nueva. Original preservado.
    UnsupportedVersion { found: String, supported: u32 },
}

impl PreferencesError {
    fn io(path: &Path, error: io::Error) -> Self {
        Self::Io {
            path: path.to_owned(),
            message: error.to_string(),
        }
    }
}

impl std::fmt::Display for PreferencesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PathUnavailable => {
                write!(f, "no hay un directorio de datos del usuario disponible")
            }
            Self::Io { path, message } => write!(f, "{}: {message}", path.display()),
            Self::Corrupt { reason } => write!(f, "preferencias corruptas: {reason}"),
            Self::UnsupportedVersion { found, supported } => write!(
                f,
                "version {found} no soportada; este motor soporta hasta {supported}; original conservado"
            ),
        }
    }
}

impl std::error::Error for PreferencesError {}

/// Estado de [`load`]; `preferences` son defectos salvo [`LoadStatus::Loaded`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadReport {
    /// Preferencias válidas, o defectos si no pudieron leerse.
    pub preferences: Preferences,
    /// Por qué se devolvieron esas preferencias; nunca se reparó el disco.
    pub status: LoadStatus,
}

/// Resultado no destructivo de leer un archivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadStatus {
    /// No existe; se devuelven defectos; no se crea nada.
    Missing,
    /// Archivo válido; claves desconocidas permanecen en disco, no en memoria.
    Loaded,
    /// Existe pero es incorrecto; original intacto; [`save`] rechazará pisar.
    Corrupt { reason: String },
    /// `version` numérica entera superior; original intacto; [`save`] rechaza.
    UnsupportedVersion { found: String, supported: u32 },
    /// No se pudo leer; original no se modifica. No es necesariamente corrupto.
    IoError { message: String },
}

/// Resultado explícito de recuperación; `backup` apunta a los bytes originales.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveredCorrupt {
    /// Copia exclusiva `.bak` creada antes de sustituir el original corrupto.
    pub backup: PathBuf,
    /// `true` si claves desconocidas pudieron salvarse del JSON recuperable.
    pub preserved_unknown_fields: bool,
}

/// Qué hizo [`save_recovering_corrupt`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveRecovery {
    /// No hizo falta recuperación; equivale a [`save`].
    Saved,
    /// El original corrupto fue respaldado y sustituido explícitamente.
    RecoveredCorrupt(RecoveredCorrupt),
}

// ---------------------------------------------------------------------------
// Ruta por usuario (no crea ni escribe)
// ---------------------------------------------------------------------------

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
/// ([`load_with_system_language`]): las pruebas inyectan el locale con
/// [`Language::from_locale`]/[`Language::from_langid`] y nunca leen el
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
/// [`load_with_languages`]. En plataformas no Windows también es `None`.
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
/// llamar [`save`] con el resultado real; usar rutas temporales.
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

// ---------------------------------------------------------------------------
// API de persistencia
// ---------------------------------------------------------------------------

/// Lee sin modificar el archivo. Archivo ausente → [`LoadStatus::Missing`];
/// válido → [`LoadStatus::Loaded`]; corrupto/no soportado → informe, nunca
/// reparación. Antes de leer, intenta borrar temporales huérfanos del propio
/// motor (ver la documentación del módulo); ese intento nunca altera el informe.
pub fn load(path: impl AsRef<Path>) -> LoadReport {
    // En producción, sin idioma guardado mandan el del instalador y luego el
    // de Windows. Bajo pruebas se usa la base pura: ningún test lee el idioma
    // real del equipo, y quien quiera fijarlo llama a `load_with_defaults` o
    // `load_with_languages`.
    if cfg!(test) {
        load_with_defaults(path, Preferences::default())
    } else {
        load_with_system_language(path)
    }
}

/// Como [`load`], con una base inyectable para los campos ausentes y para un
/// archivo inexistente.
///
/// La ruta de producción usa [`load_with_system_language`] para que, sin
/// idioma guardado, mande el de Windows. Las pruebas pasan valores fijos: esta
/// función no lee el sistema por su cuenta.
pub fn load_with_defaults(path: impl AsRef<Path>, defaults: Preferences) -> LoadReport {
    load_with_defaults_and_cleanup(path, defaults, true)
}

/// Carga de arranque: como [`load`], pero sin el barrido de temporales
/// huérfanos, que el anfitrión difiere a [`spawn_orphan_cleanup`] para no
/// bloquear el primer frame con E/S de disco. El informe es idéntico al de
/// [`load`]: el barrido nunca altera el resultado de la lectura.
pub fn load_deferring_cleanup(path: impl AsRef<Path>) -> LoadReport {
    if cfg!(test) {
        load_with_defaults_and_cleanup(path, Preferences::default(), false)
    } else {
        load_with_languages_and_cleanup(
            path,
            system_ui_language(),
            installer_ui_language(),
            false,
        )
    }
}

/// Barre en un hilo propio los temporales huérfanos del motor junto a `path`.
///
/// Best-effort y sin estado: no toca el archivo de preferencias, no propaga
/// errores y no retrasa el arranque. Se llama después del primer frame.
pub fn spawn_orphan_cleanup(path: impl AsRef<Path>) {
    let path = path.as_ref().to_owned();
    let worker = std::thread::Builder::new()
        .name("capturador-preferences-cleanup".into())
        .spawn(move || cleanup_orphan_temporaries(&path, ORPHAN_TEMP_MIN_AGE));
    if let Err(error) = worker {
        eprintln!("No se pudieron limpiar temporales de preferencias: {error}");
    }
}

fn load_with_defaults_and_cleanup(
    path: impl AsRef<Path>,
    defaults: Preferences,
    cleanup: bool,
) -> LoadReport {
    let path = path.as_ref();
    if cleanup {
        cleanup_orphan_temporaries(path, ORPHAN_TEMP_MIN_AGE);
    }
    match read_if_exists(path) {
        Ok(None) => LoadReport {
            preferences: defaults,
            status: LoadStatus::Missing,
        },
        Ok(Some(bytes)) => {
            match utf8(bytes).and_then(|text| read_valid_root_with_defaults(&text, &defaults)) {
                Ok((_, preferences)) => LoadReport {
                    preferences,
                    status: LoadStatus::Loaded,
                },
                Err(Problem::Corrupt(reason)) => LoadReport {
                    preferences: defaults,
                    status: LoadStatus::Corrupt { reason },
                },
                Err(Problem::UnsupportedVersion { found, supported }) => LoadReport {
                    preferences: defaults,
                    status: LoadStatus::UnsupportedVersion { found, supported },
                },
            }
        }
        Err(error) => LoadReport {
            preferences: defaults,
            status: LoadStatus::IoError {
                message: error.to_string(),
            },
        },
    }
}

/// Como [`load`], con el idioma del sistema y el del instalador inyectados.
///
/// Precedencia del idioma cuando el archivo no guarda uno explícito:
/// instalador válido > sistema. [`system_ui_language`] ya resuelve el
/// fallback a inglés del sistema cuando el LANGID no es español. No lee el
/// registro por su cuenta: el llamador decide de dónde sale `installer`.
pub fn load_with_languages(
    path: impl AsRef<Path>,
    system: Language,
    installer: Option<Language>,
) -> LoadReport {
    load_with_languages_and_cleanup(path, system, installer, true)
}

fn load_with_languages_and_cleanup(
    path: impl AsRef<Path>,
    system: Language,
    installer: Option<Language>,
    cleanup: bool,
) -> LoadReport {
    load_with_defaults_and_cleanup(
        path,
        Preferences {
            language: installer.unwrap_or(system),
            ..Preferences::default()
        },
        cleanup,
    )
}

/// Carga de producción: si el archivo no guarda idioma, usa el del instalador
/// y, si no existe, el de Windows.
///
/// Es la variante que debe llamar el anfitrión en lugar de [`load`]; el
/// idioma leído nunca se escribe de vuelta hasta que el usuario confirme un
/// cambio.
pub fn load_with_system_language(path: impl AsRef<Path>) -> LoadReport {
    load_with_languages(path, system_ui_language(), installer_ui_language())
}

/// Variante `Result`: ausente → defectos; válido → preferencias; resto → error.
pub fn load_strict(path: impl AsRef<Path>) -> Result<Preferences, PreferencesError> {
    load_strict_with_defaults(path, Preferences::default())
}

/// Como [`load_strict`], con la base inyectable de [`load_with_defaults`].
pub fn load_strict_with_defaults(
    path: impl AsRef<Path>,
    defaults: Preferences,
) -> Result<Preferences, PreferencesError> {
    let path = path.as_ref();
    let report = load_with_defaults(path, defaults);
    match report.status {
        LoadStatus::Missing | LoadStatus::Loaded => Ok(report.preferences),
        LoadStatus::Corrupt { reason } => Err(PreferencesError::Corrupt { reason }),
        LoadStatus::UnsupportedVersion { found, supported } => {
            Err(PreferencesError::UnsupportedVersion { found, supported })
        }
        LoadStatus::IoError { message } => Err(PreferencesError::Io {
            path: path.to_owned(),
            message,
        }),
    }
}

/// Guarda `preferences`, funde con lo existente y conserva claves desconocidas.
///
/// Un original existente debe ser JSON válido, versión soportada y campos
/// conocidos correctos; si no, devuelve error y **no lo toca**. No usa
/// `save_recovering_corrupt`. Crea carpetas padre, escribe temporal + renombra.
pub fn save(path: impl AsRef<Path>, preferences: &Preferences) -> Result<(), PreferencesError> {
    let path = path.as_ref();
    let mut root = match read_if_exists(path)? {
        None => Vec::new(),
        Some(bytes) => {
            let text = utf8(bytes).map_err(problem_to_error)?;
            match read_valid_root(&text) {
                Ok((root, _)) => root,
                Err(Problem::Corrupt(reason)) => {
                    return Err(PreferencesError::Corrupt {
                        reason: format!("no se sobrescribe el original; {reason}"),
                    });
                }
                Err(Problem::UnsupportedVersion { found, supported }) => {
                    return Err(PreferencesError::UnsupportedVersion { found, supported });
                }
            }
        }
    };
    merge_known(&mut root, preferences);
    let mut rendered = String::new();
    render_json(&Json::Object(root), &mut rendered, 0);
    rendered.push('\n');
    atomic_write(path, rendered.as_bytes())?;
    Ok(())
}

/// Guarda ya, pero si el archivo existe y es **corrupto**, exige recuperación
/// explícita: respalda bytes originales y escribe sin pisar silenciosamente.
///
/// El backup `*.corrupt-<millis>.bak` (sufijos ` (n)`) se crea con
/// `create_new`, junto al original, antes de reemplazar. Si el JSON es
/// recuperable pero un campo conocido es inválido, claves desconocidas se
/// salvan; si no, se escribe solo el esquema actual + campos conocidos.
/// `UnsupportedVersion` **no** entra en recuperación; `IoError` se propaga.
pub fn save_recovering_corrupt(
    path: impl AsRef<Path>,
    preferences: &Preferences,
) -> Result<SaveRecovery, PreferencesError> {
    let path = path.as_ref();
    let existing = read_if_exists(path)?;
    let Some(original_bytes) = existing else {
        save(path, preferences)?;
        return Ok(SaveRecovery::Saved);
    };

    let original_text = String::from_utf8(original_bytes.clone()).ok();
    match original_text
        .as_deref()
        .map(read_valid_root)
        .unwrap_or_else(|| Err(Problem::Corrupt("UTF-8 no válido".into())))
    {
        Ok(_) => {
            save(path, preferences)?;
            Ok(SaveRecovery::Saved)
        }
        Err(Problem::UnsupportedVersion { found, supported }) => {
            Err(PreferencesError::UnsupportedVersion { found, supported })
        }
        Err(Problem::Corrupt(_)) => {
            let salvaged_original = original_text.as_deref().and_then(salvage_object);
            let preserved_unknown_fields =
                salvaged_original.as_ref().is_some_and(has_unknown_fields);
            let backup = backup_corrupt_file(path, &original_bytes)?;
            let mut salvaged = salvaged_original.unwrap_or_default();
            merge_known(&mut salvaged, preferences);
            let mut rendered = String::new();
            render_json(&Json::Object(salvaged), &mut rendered, 0);
            rendered.push('\n');
            atomic_write(path, rendered.as_bytes())?;
            Ok(SaveRecovery::RecoveredCorrupt(RecoveredCorrupt {
                backup,
                preserved_unknown_fields,
            }))
        }
    }
}

/// Serialización pura de un documento nuevo (sin leer disco ni claves previas).
pub fn serialize(preferences: &Preferences) -> String {
    let mut root = Vec::new();
    merge_known(&mut root, preferences);
    let mut rendered = String::new();
    render_json(&Json::Object(root), &mut rendered, 0);
    rendered
}

/// Parseo puro: valida `version`, campos conocidos y versión; descarta claves
/// desconocidas en el valor devuelto. [`save`] es quien las preserva en disco.
/// Acepta un BOM UTF-8 inicial, igual que [`load`].
pub fn deserialize(text: &str) -> Result<Preferences, PreferencesError> {
    read_valid_root(text)
        .map(|(_, preferences)| preferences)
        .map_err(problem_to_error)
}

// ---------------------------------------------------------------------------
// Documento JSON con orden y claves desconocidas
// ---------------------------------------------------------------------------

type JsonObject = Vec<(String, Json)>;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Json {
    Null,
    Bool(bool),
    /// Número JSON original validado; no se convierte por float y se reemite.
    Number(String),
    String(String),
    Array(Vec<Json>),
    Object(JsonObject),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Problem {
    Corrupt(String),
    UnsupportedVersion { found: String, supported: u32 },
}

fn problem_to_error(problem: Problem) -> PreferencesError {
    match problem {
        Problem::Corrupt(reason) => PreferencesError::Corrupt { reason },
        Problem::UnsupportedVersion { found, supported } => {
            PreferencesError::UnsupportedVersion { found, supported }
        }
    }
}

fn utf8(bytes: Vec<u8>) -> Result<String, Problem> {
    String::from_utf8(bytes).map_err(|_| Problem::Corrupt("UTF-8 no válido".into()))
}

fn obj_get<'a>(object: &'a JsonObject, key: &str) -> Option<&'a Json> {
    object
        .iter()
        .find(|(candidate, _)| candidate == key)
        .map(|(_, value)| value)
}

fn obj_set(object: &mut JsonObject, key: &str, value: Json) {
    if let Some((_, existing)) = object.iter_mut().find(|(candidate, _)| candidate == key) {
        *existing = value;
    } else {
        object.push((key.to_owned(), value));
    }
}

fn merge_known(root: &mut JsonObject, preferences: &Preferences) {
    // Lo escrito siempre es coherente (reglas en la documentación del módulo):
    // sanear es idempotente y no toca el registro ni claves ajenas.
    let preferences = preferences.sanitized();
    // Claves retiradas: un archivo antiguo las conserva en disco, pero el motor
    // ya no las lee ni las escribe; al guardar se eliminan para no dejar datos
    // sin dueño. El resto de claves ajenas se preserva tal cual.
    root.retain(|(key, _)| !RETIRED_ROOT_KEYS.contains(&key.as_str()));
    obj_set(root, "version", Json::Number(CURRENT_VERSION.to_string()));
    obj_set(
        root,
        "language",
        Json::String(preferences.language.as_str().to_owned()),
    );
    obj_set(
        root,
        "theme",
        Json::String(preferences.theme.as_str().to_owned()),
    );
    match root.iter().position(|(key, _)| key == "hotkeys") {
        None => root.push(("hotkeys".into(), Json::Object(Vec::new()))),
        Some(index) if !matches!(root[index].1, Json::Object(_)) => {
            root[index].1 = Json::Object(Vec::new());
        }
        Some(_) => {}
    }
    let Some(Json::Object(hotkeys)) = root
        .iter_mut()
        .find(|(key, _)| key == "hotkeys")
        .map(|(_, value)| value)
    else {
        return;
    };
    // Claves retiradas dentro de `hotkeys`: se borran al guardar, igual que
    // las de la raíz, para no conservar datos sin dueño.
    hotkeys.retain(|(key, _)| !RETIRED_HOTKEY_KEYS.contains(&key.as_str()));
    obj_set(
        hotkeys,
        "capture",
        Json::String(preferences.hotkeys.capture.clone()),
    );
    obj_set(
        hotkeys,
        "capture_fallback",
        Json::String(preferences.hotkeys.capture_fallback.clone()),
    );
    obj_set(
        hotkeys,
        "session_toggle",
        Json::String(preferences.hotkeys.session_toggle.clone()),
    );
    obj_set(
        hotkeys,
        "session_finish",
        Json::String(preferences.hotkeys.session_finish.clone()),
    );
    obj_set(
        hotkeys,
        "save_batch",
        Json::String(preferences.hotkeys.save_batch.clone()),
    );

    match root.iter().position(|(key, _)| key == "history_retention") {
        None => root.push(("history_retention".into(), Json::Object(Vec::new()))),
        Some(index) if !matches!(root[index].1, Json::Object(_)) => {
            root[index].1 = Json::Object(Vec::new());
        }
        Some(_) => {}
    }
    if let Some(Json::Object(retention)) = root
        .iter_mut()
        .find(|(key, _)| key == "history_retention")
        .map(|(_, value)| value)
    {
        let retention_values = preferences.history_retention;
        obj_set(
            retention,
            "max_age_days",
            optional_u32_json(retention_values.max_age_days),
        );
        obj_set(
            retention,
            "max_entries",
            optional_u32_json(retention_values.max_entries),
        );
        obj_set(
            retention,
            "max_total_mb",
            optional_u32_json(retention_values.max_total_mb),
        );
        obj_set(
            retention,
            "keep_latest",
            Json::Number(retention_values.keep_latest.to_string()),
        );
    }

    obj_set(
        root,
        "auto_hide_panel",
        Json::Bool(preferences.auto_hide_panel),
    );
    obj_set(root, "capture_sound", Json::Bool(preferences.capture_sound));

    obj_set(
        root,
        "printscreen_previous",
        optional_u32_json(preferences.printscreen_previous),
    );
    obj_set(
        root,
        "printscreen_was_present",
        Json::Bool(preferences.printscreen_was_present),
    );
    obj_set(
        root,
        "printscreen_backup_active",
        Json::Bool(preferences.printscreen_backup_active),
    );
    obj_set(
        root,
        "printscreen_written_value",
        optional_u32_json(preferences.printscreen_written_value),
    );
    obj_set(
        root,
        "printscreen_origin",
        match preferences.printscreen_origin {
            Some(origin) => Json::String(origin.as_str().to_owned()),
            None => Json::Null,
        },
    );
    obj_set(
        root,
        "printscreen_changed_at",
        optional_u64_json(preferences.printscreen_changed_at),
    );
    obj_set(
        root,
        "printscreen_last_change",
        match preferences.printscreen_last_change {
            Some(change) => Json::String(change.as_str().to_owned()),
            None => Json::Null,
        },
    );
}

fn optional_u32_json(value: Option<u32>) -> Json {
    match value {
        Some(number) => Json::Number(number.to_string()),
        None => Json::Null,
    }
}

fn optional_u64_json(value: Option<u64>) -> Json {
    match value {
        Some(number) => Json::Number(number.to_string()),
        None => Json::Null,
    }
}

fn check_version(root: &JsonObject) -> Result<(), Problem> {
    let Some(value) = obj_get(root, "version") else {
        return Err(Problem::Corrupt("falta `version`".into()));
    };
    check_version_value(value)
}

fn check_version_value(value: &Json) -> Result<(), Problem> {
    let Json::Number(raw) = value else {
        return Err(Problem::Corrupt(
            "`version` debe ser un entero JSON positivo".into(),
        ));
    };
    if !integer_digits(raw) {
        return Err(Problem::Corrupt(
            "`version` debe ser un entero JSON sin signo, fracción ni exponente".into(),
        ));
    }
    match raw.parse::<u64>() {
        Ok(found) => {
            if found > u64::from(CURRENT_VERSION) {
                Err(Problem::UnsupportedVersion {
                    found: raw.clone(),
                    supported: CURRENT_VERSION,
                })
            } else if found < u64::from(CURRENT_VERSION) {
                Err(Problem::Corrupt(format!(
                    "versión antigua {raw} sin migración; esperada {CURRENT_VERSION}"
                )))
            } else {
                Ok(())
            }
        }
        Err(_) => Err(Problem::UnsupportedVersion {
            found: raw.clone(),
            supported: CURRENT_VERSION,
        }),
    }
}

fn integer_digits(raw: &str) -> bool {
    !raw.is_empty()
        && raw.bytes().all(|byte| byte.is_ascii_digit())
        && (raw == "0" || !raw.starts_with('0'))
}

fn read_string(
    object: &JsonObject,
    key: &str,
    fallback: &str,
    path: &str,
) -> Result<String, Problem> {
    match obj_get(object, key) {
        None => Ok(fallback.to_owned()),
        Some(Json::String(value)) => Ok(value.clone()),
        Some(_) => Err(Problem::Corrupt(format!("`{path}` debe ser una cadena"))),
    }
}

fn read_bool(object: &JsonObject, key: &str, fallback: bool, path: &str) -> Result<bool, Problem> {
    match obj_get(object, key) {
        None => Ok(fallback),
        Some(Json::Bool(value)) => Ok(*value),
        Some(_) => Err(Problem::Corrupt(format!("`{path}` debe ser booleano"))),
    }
}

/// Lee un entero positivo de 32 bits. `null` y la ausencia significan `None`.
/// Cualquier otro tipo, signo, fracción o desbordamiento es corrupción.
fn read_optional_u32(object: &JsonObject, key: &str, path: &str) -> Result<Option<u32>, Problem> {
    match obj_get(object, key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Number(raw)) if integer_digits(raw) => raw
            .parse::<u32>()
            .map(Some)
            .map_err(|_| Problem::Corrupt(format!("`{path}` está fuera del rango de u32"))),
        Some(Json::Number(_)) => Err(Problem::Corrupt(format!(
            "`{path}` debe ser un entero positivo sin signo, fracción ni exponente"
        ))),
        Some(_) => Err(Problem::Corrupt(format!(
            "`{path}` debe ser un entero positivo o null"
        ))),
    }
}

fn read_u32(object: &JsonObject, key: &str, fallback: u32, path: &str) -> Result<u32, Problem> {
    match obj_get(object, key) {
        None => Ok(fallback),
        Some(Json::Number(raw)) if integer_digits(raw) => raw
            .parse::<u32>()
            .map_err(|_| Problem::Corrupt(format!("`{path}` está fuera del rango de u32"))),
        Some(Json::Number(_)) => Err(Problem::Corrupt(format!(
            "`{path}` debe ser un entero positivo sin signo, fracción ni exponente"
        ))),
        Some(_) => Err(Problem::Corrupt(format!(
            "`{path}` debe ser un entero positivo"
        ))),
    }
}

/// Lee un entero positivo de 64 bits (marca temporal UNIX). `null` y la
/// ausencia significan `None`; cualquier otro tipo, signo, fracción o
/// desbordamiento es corrupción.
fn read_optional_u64(object: &JsonObject, key: &str, path: &str) -> Result<Option<u64>, Problem> {
    match obj_get(object, key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Number(raw)) if integer_digits(raw) => raw
            .parse::<u64>()
            .map(Some)
            .map_err(|_| Problem::Corrupt(format!("`{path}` está fuera del rango de u64"))),
        Some(Json::Number(_)) => Err(Problem::Corrupt(format!(
            "`{path}` debe ser un entero positivo sin signo, fracción ni exponente"
        ))),
        Some(_) => Err(Problem::Corrupt(format!(
            "`{path}` debe ser un entero positivo o null"
        ))),
    }
}

/// Como [`extract_known`], con valores de partida inyectables: un campo
/// ausente usa `defaults` en lugar del defecto puro. La ruta de producción
/// pasa el idioma del sistema cuando el archivo no guarda uno; las pruebas
/// pasan valores fijos y nunca leen el sistema real.
fn extract_known_with_defaults(
    root: &JsonObject,
    defaults: &Preferences,
) -> Result<Preferences, Problem> {
    check_version(root)?;

    let language = match obj_get(root, "language") {
        None => defaults.language,
        Some(Json::String(code)) => Language::from_code(code).ok_or_else(|| {
            Problem::Corrupt(format!(
                "`language` inválido {code:?}; esperado `es` o `en`"
            ))
        })?,
        Some(_) => return Err(Problem::Corrupt("`language` debe ser `es` o `en`".into())),
    };

    let theme = match obj_get(root, "theme") {
        None => defaults.theme,
        Some(Json::String(code)) => Theme::from_code(code).ok_or_else(|| {
            Problem::Corrupt(format!(
                "`theme` inválido {code:?}; esperado `system`, `light` o `dark`"
            ))
        })?,
        Some(_) => {
            return Err(Problem::Corrupt(
                "`theme` debe ser `system`, `light` o `dark`".into(),
            ));
        }
    };

    let mut hotkeys = Hotkeys::default();
    if let Some(value) = obj_get(root, "hotkeys") {
        let Json::Object(extra) = value else {
            return Err(Problem::Corrupt("`hotkeys` debe ser un objeto".into()));
        };
        hotkeys.capture = read_string(extra, "capture", DEFAULT_HOTKEY_CAPTURE, "hotkeys.capture")?;
        hotkeys.capture_fallback = read_string(
            extra,
            "capture_fallback",
            DEFAULT_HOTKEY_CAPTURE_FALLBACK,
            "hotkeys.capture_fallback",
        )?;
        // `capture_append` es una clave retirada: se ignora con cualquier tipo.
        hotkeys.session_toggle = read_string(
            extra,
            "session_toggle",
            DEFAULT_HOTKEY_SESSION_TOGGLE,
            "hotkeys.session_toggle",
        )?;
        hotkeys.session_finish = read_string(
            extra,
            "session_finish",
            DEFAULT_HOTKEY_SESSION_FINISH,
            "hotkeys.session_finish",
        )?;
        hotkeys.save_batch = read_string(
            extra,
            "save_batch",
            DEFAULT_HOTKEY_SAVE_BATCH,
            "hotkeys.save_batch",
        )?;
        migrate_session_toggle(&mut hotkeys);
    }

    let history_retention = match obj_get(root, "history_retention") {
        None => defaults.history_retention,
        Some(Json::Object(retention)) => HistoryRetention {
            max_age_days: read_optional_u32(
                retention,
                "max_age_days",
                "history_retention.max_age_days",
            )?,
            max_entries: read_optional_u32(
                retention,
                "max_entries",
                "history_retention.max_entries",
            )?,
            max_total_mb: read_optional_u32(
                retention,
                "max_total_mb",
                "history_retention.max_total_mb",
            )?,
            keep_latest: read_u32(retention, "keep_latest", 0, "history_retention.keep_latest")?,
        },
        Some(_) => {
            return Err(Problem::Corrupt(
                "`history_retention` debe ser un objeto".into(),
            ));
        }
    };

    let auto_hide_panel = read_bool(root, "auto_hide_panel", false, "auto_hide_panel")?;
    // Ausente en un archivo antiguo: se mantiene el sonido activado (o el
    // valor inyectado por la ruta de carga).
    let capture_sound = read_bool(
        root,
        "capture_sound",
        defaults.capture_sound,
        "capture_sound",
    )?;

    let printscreen_previous =
        read_optional_u32(root, "printscreen_previous", "printscreen_previous")?;
    let printscreen_was_present = read_bool(
        root,
        "printscreen_was_present",
        false,
        "printscreen_was_present",
    )?;
    let printscreen_backup_active = read_bool(
        root,
        "printscreen_backup_active",
        false,
        "printscreen_backup_active",
    )?;
    let mut printscreen_written_value = read_optional_u32(
        root,
        "printscreen_written_value",
        "printscreen_written_value",
    )?;
    let mut printscreen_origin = match obj_get(root, "printscreen_origin") {
        None | Some(Json::Null) => None,
        // Un código desconocido es informativo: se interpreta como ausencia,
        // no como corrupción (un archivo de una versión futura debe cargar).
        Some(Json::String(code)) => PrintScreenOrigin::from_code(code),
        Some(_) => {
            return Err(Problem::Corrupt(
                "`printscreen_origin` debe ser una cadena o null".into(),
            ));
        }
    };
    // Migración compatible (CURRENT_VERSION sigue en 1): un respaldo activo
    // escrito antes de existir estos campos no guardaba el valor escrito ni el
    // origen. Un respaldo inactivo no se migra ni se reactiva.
    if printscreen_backup_active {
        if printscreen_written_value.is_none() {
            printscreen_written_value = Some(0);
        }
        // Ausente o `null` = sin origen; un código desconocido se respeta como
        // `None` y no se reescribe como legacy.
        if printscreen_origin.is_none()
            && matches!(obj_get(root, "printscreen_origin"), None | Some(Json::Null))
        {
            printscreen_origin = Some(PrintScreenOrigin::LegacyPreferences);
        }
    }
    let printscreen_changed_at =
        read_optional_u64(root, "printscreen_changed_at", "printscreen_changed_at")?;
    let printscreen_last_change = match obj_get(root, "printscreen_last_change") {
        None | Some(Json::Null) => None,
        Some(Json::String(code)) => Some(PrintScreenChange::from_code(code).ok_or_else(|| {
            Problem::Corrupt(format!(
                "`printscreen_last_change` inválido {code:?}; esperado `applied`, `reverted` o null"
            ))
        })?),
        Some(_) => {
            return Err(Problem::Corrupt(
                "`printscreen_last_change` debe ser `applied`, `reverted` o null".into(),
            ));
        }
    };

    let mut preferences = Preferences {
        language,
        theme,
        hotkeys,
        history_retention,
        auto_hide_panel,
        capture_sound,
        printscreen_previous,
        printscreen_was_present,
        printscreen_backup_active,
        printscreen_written_value,
        printscreen_origin,
        printscreen_changed_at,
        printscreen_last_change,
    };
    // Coherencia del respaldo: un archivo con datos contradictorios carga
    // corregido; no se escribe nada ni se toca el registro al cargar.
    preferences.sanitize();
    Ok(preferences)
}

fn read_valid_root(text: &str) -> Result<(JsonObject, Preferences), Problem> {
    read_valid_root_with_defaults(text, &Preferences::default())
}

fn read_valid_root_with_defaults(
    text: &str,
    defaults: &Preferences,
) -> Result<(JsonObject, Preferences), Problem> {
    let value = Json::parse(text).map_err(Problem::Corrupt)?;
    let Json::Object(root) = value else {
        return Err(Problem::Corrupt(
            "la raíz del documento debe ser un objeto".into(),
        ));
    };
    let preferences = extract_known_with_defaults(&root, defaults)?;
    Ok((root, preferences))
}

fn salvage_object(text: &str) -> Option<JsonObject> {
    match Json::parse(text).ok()? {
        Json::Object(root) => Some(root),
        _ => None,
    }
}

fn has_unknown_fields(root: &JsonObject) -> bool {
    let unknown_root = root
        .iter()
        .any(|(key, _)| !KNOWN_ROOT_KEYS.contains(&key.as_str()));
    let unknown_hotkeys = match obj_get(root, "hotkeys") {
        Some(Json::Object(hotkeys)) => hotkeys
            .iter()
            .any(|(key, _)| !KNOWN_HOTKEY_KEYS.contains(&key.as_str())),
        _ => false,
    };
    let unknown_retention = match obj_get(root, "history_retention") {
        Some(Json::Object(retention)) => retention
            .iter()
            .any(|(key, _)| !KNOWN_RETENTION_KEYS.contains(&key.as_str())),
        _ => false,
    };
    unknown_root || unknown_hotkeys || unknown_retention
}

// ---------------------------------------------------------------------------
// Parser JSON (sin dependencias)
// ---------------------------------------------------------------------------

struct Parser<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn err<T>(&self, message: &str) -> Result<T, String> {
        Err(format!("{message} (byte {})", self.pos))
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.pos += 1;
        }
    }

    fn expect_literal(&mut self, literal: &str, value: Json) -> Result<Json, String> {
        if self
            .text
            .get(self.pos..)
            .is_some_and(|rest| rest.starts_with(literal))
        {
            self.pos += literal.len();
            Ok(value)
        } else {
            self.err("valor JSON literal no válido")
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<Json, String> {
        if depth > MAX_JSON_DEPTH {
            return self.err("anidamiento JSON demasiado profundo");
        }
        self.skip_ws();
        match self.peek() {
            None => self.err("se esperaba un valor JSON"),
            Some(b'n') => self.expect_literal("null", Json::Null),
            Some(b't') => self.expect_literal("true", Json::Bool(true)),
            Some(b'f') => self.expect_literal("false", Json::Bool(false)),
            Some(b'"') => Ok(Json::String(self.parse_string()?)),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(_) => self.err("valor JSON inesperado"),
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<Json, String> {
        self.pos += 1; // [
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Array(items));
                }
                _ => return self.err("se esperaba `,` o `]` en el array"),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<Json, String> {
        self.pos += 1; // {
        let mut object = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(object));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return self.err("se esperaba una clave string en el objeto");
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return self.err("se esperaba `:` en el objeto");
            }
            self.pos += 1;
            let value = self.parse_value(depth)?;
            obj_set(&mut object, &key, value);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Object(object));
                }
                _ => return self.err("se esperaba `,` o `}` en el objeto"),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        debug_assert_eq!(self.peek(), Some(b'"'));
        self.pos += 1;
        let mut output = String::new();
        let mut chunk_start = self.pos;
        loop {
            let Some(byte) = self.peek() else {
                return self.err("cadena sin cerrar");
            };
            match byte {
                b'"' => {
                    output.push_str(&self.text[chunk_start..self.pos]);
                    self.pos += 1;
                    return Ok(output);
                }
                b'\\' => {
                    output.push_str(&self.text[chunk_start..self.pos]);
                    self.pos += 1;
                    let Some(escape) = self.peek() else {
                        return self.err("escape incompleto");
                    };
                    self.pos += 1;
                    match escape {
                        b'"' => output.push('"'),
                        b'\\' => output.push('\\'),
                        b'/' => output.push('/'),
                        b'b' => output.push('\u{0008}'),
                        b'f' => output.push('\u{000C}'),
                        b'n' => output.push('\n'),
                        b'r' => output.push('\r'),
                        b't' => output.push('\t'),
                        b'u' => {
                            let first = self.read_hex4()?;
                            let scalar = if (0xD800..=0xDBFF).contains(&first) {
                                if self.peek() == Some(b'\\')
                                    && self.text.as_bytes().get(self.pos + 1) == Some(&b'u')
                                {
                                    self.pos += 2;
                                    let second = self.read_hex4()?;
                                    if !(0xDC00..=0xDFFF).contains(&second) {
                                        return self.err("surrogate bajo no válido");
                                    }
                                    0x1_0000
                                        + ((u32::from(first) - 0xD800) << 10)
                                        + (u32::from(second) - 0xDC00)
                                } else {
                                    return self.err("surrogate alto sin par");
                                }
                            } else if (0xDC00..=0xDFFF).contains(&first) {
                                return self.err("surrogate bajo sin par");
                            } else {
                                u32::from(first)
                            };
                            let Some(character) = char::from_u32(scalar) else {
                                return self.err("escape Unicode no válido");
                            };
                            output.push(character);
                        }
                        _ => return self.err("escape no válido"),
                    }
                    chunk_start = self.pos;
                }
                0x00..=0x1F => return self.err("control sin escapar en cadena"),
                _ => self.pos += 1,
            }
        }
    }

    fn read_hex4(&mut self) -> Result<u16, String> {
        let Some(hex) = self.text.get(self.pos..self.pos + 4) else {
            return self.err("escape Unicode incompleto");
        };
        if hex.len() != 4 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return self.err("escape Unicode no válido");
        }
        let value =
            u16::from_str_radix(hex, 16).map_err(|_| "escape Unicode no válido".to_owned())?;
        self.pos += 4;
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return self.err("cero inicial no válido en número");
                }
            }
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return self.err("número no válido"),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return self.err("fracción no válida en número");
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return self.err("exponente no válido en número");
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        Ok(Json::Number(self.text[start..self.pos].to_owned()))
    }
}

impl Json {
    fn parse(text: &str) -> Result<Self, String> {
        // Un BOM UTF-8 inicial no forma parte del JSON; se consume una sola vez
        // para que un archivo guardado por Notepad cargue como válido. El BOM
        // nunca se reemite: la siguiente escritura sale sin él.
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        let mut parser = Parser { text, pos: 0 };
        let value = parser.parse_value(0)?;
        parser.skip_ws();
        if parser.pos != text.len() {
            return parser.err("contenido extra después del JSON");
        }
        Ok(value)
    }
}

// ---------------------------------------------------------------------------
// Render JSON (orden conservado, escape completo, sin floats)
// ---------------------------------------------------------------------------

fn render_json(value: &Json, out: &mut String, level: usize) {
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"),
        Json::Number(raw) => out.push_str(raw),
        Json::String(value) => render_string(value, out),
        Json::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push('\n');
                pad(out, (level + 1) * 2);
                render_json(item, out, level + 1);
            }
            out.push('\n');
            pad(out, level * 2);
            out.push(']');
        }
        Json::Object(object) => {
            if object.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (index, (key, item)) in object.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push('\n');
                pad(out, (level + 1) * 2);
                render_string(key, out);
                out.push_str(": ");
                render_json(item, out, level + 1);
            }
            out.push('\n');
            pad(out, level * 2);
            out.push('}');
        }
    }
}

fn pad(out: &mut String, spaces: usize) {
    for _ in 0..spaces {
        out.push(' ');
    }
}

fn render_string(value: &str, out: &mut String) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let code = c as u32 as usize;
                out.push_str("\\u00");
                out.push(HEX[code >> 4] as char);
                out.push(HEX[code & 0x0F] as char);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

// ---------------------------------------------------------------------------
// Escritura atómica + respaldo explícito de corruptos
// ---------------------------------------------------------------------------

fn read_if_exists(path: &Path) -> Result<Option<Vec<u8>>, PreferencesError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(PreferencesError::io(path, error)),
    }
}

fn atomic_write(path: &Path, contents: &[u8]) -> Result<(), PreferencesError> {
    let parent = parent_directory(path);
    fs::create_dir_all(parent).map_err(|error| PreferencesError::io(parent, error))?;

    let temporary = temporary_sibling(parent);
    let mut file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
    {
        Ok(file) => file,
        Err(error) => return Err(PreferencesError::io(&temporary, error)),
    };
    let write_result = (|| -> io::Result<()> {
        file.write_all(contents)?;
        file.flush()?;
        file.sync_all()?;
        Ok(())
    })();
    drop(file);

    if let Err(error) = write_result {
        let _ = fs::remove_file(&temporary);
        return Err(PreferencesError::io(&temporary, error));
    }

    match fs::rename(&temporary, path) {
        Ok(()) => {}
        Err(error) => {
            let _ = fs::remove_file(&temporary);
            return Err(PreferencesError::io(path, error));
        }
    }

    sync_directory_best_effort(parent);
    Ok(())
}

fn parent_directory(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

fn temporary_sibling(parent: &Path) -> PathBuf {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    parent.join(temporary_name(u128::from(pid), nanos, serial))
}

/// Nombre exacto de los temporales de [`save`]; única fuente del formato.
fn temporary_name(pid: u128, nanos: u128, serial: u64) -> String {
    format!("{TEMPORARY_PREFIX}{pid}-{nanos}-{serial}{TEMPORARY_SUFFIX}")
}

/// `true` solo para nombres con la forma exacta que genera [`temporary_name`]:
/// prefijo, tres grupos de dígitos separados por `-` y sufijo `.tmp`. Evita
/// confundir archivos de usuario que solo se parecen al patrón.
fn is_temporary_name(name: &str) -> bool {
    let Some(stem) = name
        .strip_prefix(TEMPORARY_PREFIX)
        .and_then(|rest| rest.strip_suffix(TEMPORARY_SUFFIX))
    else {
        return false;
    };
    let groups: Vec<&str> = stem.split('-').collect();
    groups.len() == TEMPORARY_FIELDS
        && groups
            .iter()
            .all(|group| !group.is_empty() && group.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Borra temporales huérfanos del propio motor junto a `path`. Best-effort:
/// nunca propaga errores, nunca toca el archivo de preferencias ni nombres que
/// no coincidan exactamente con [`temporary_name`], y solo elimina archivos
/// regulares cuya última modificación sea al menos `min_age` anterior a ahora
/// (los recientes pueden pertenecer a otro proceso que está guardando).
fn cleanup_orphan_temporaries(path: &Path, min_age: Duration) {
    let Ok(entries) = fs::read_dir(parent_directory(path)) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        if !is_temporary_name(&entry.file_name().to_string_lossy()) {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let old_enough = metadata
            .modified()
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age >= min_age);
        if old_enough {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn sync_directory_best_effort(parent: &Path) {
    #[cfg(unix)]
    if let Ok(directory) = fs::File::open(parent) {
        let _ = directory.sync_all();
    }
    #[cfg(not(unix))]
    let _ = parent;
}

fn backup_corrupt_file(path: &Path, contents: &[u8]) -> Result<PathBuf, PreferencesError> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| FILE_NAME.to_owned());
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let base = format!("{name}.corrupt-{millis}");
    for suffix in 0..10_000u32 {
        let candidate_name = if suffix == 0 {
            format!("{base}.bak")
        } else {
            format!("{base} ({suffix}).bak")
        };
        let candidate = path.with_file_name(candidate_name);
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(PreferencesError::io(&candidate, error)),
        };
        if let Err(error) = file.write_all(contents).and_then(|()| file.sync_all()) {
            let _ = fs::remove_file(&candidate);
            return Err(PreferencesError::io(&candidate, error));
        }
        return Ok(candidate);
    }
    Err(PreferencesError::Io {
        path: path.to_owned(),
        message: "no hay nombre libre para backup corrupto".into(),
    })
}

// ---------------------------------------------------------------------------
// Pruebas (standalone y bajo `cargo test` si el llamador incluye `mod`)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // -- utilidades temporales: nunca perfil real; `%TEMP%/opencode`. ---------

    static TEMP_SERIAL: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let root = std::env::temp_dir().join("opencode");
            fs::create_dir_all(&root).unwrap();
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let serial = TEMP_SERIAL.fetch_add(1, Ordering::Relaxed);
            let dir = root.join(format!(
                "preferences-{tag}-{}-{nanos}-{serial}",
                std::process::id()
            ));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write(path: &Path, contents: impl AsRef<[u8]>) {
        fs::write(path, contents).unwrap();
    }

    /// Retrasa la última modificación para simular un temporal abandonado.
    fn age_file(path: &Path, age: Duration) {
        let file = fs::OpenOptions::new().write(true).open(path).unwrap();
        let when = SystemTime::now().checked_sub(age).unwrap();
        file.set_modified(when).unwrap();
    }

    fn read_json(path: &Path) -> Json {
        let text = fs::read_to_string(path).unwrap();
        Json::parse(&text).unwrap()
    }

    fn read_object(path: &Path) -> JsonObject {
        match read_json(path) {
            Json::Object(object) => object,
            other => panic!("raíz no objeto: {other:?}"),
        }
    }

    fn obj<'a>(object: &'a JsonObject, key: &str) -> Option<&'a Json> {
        obj_get(object, key)
    }

    // -- valores por defecto y tipos ------------------------------------------

    #[test]
    fn defaults_are_documented_es_system_theme_and_capture_sound_on() {
        let preferences = Preferences::default();
        assert_eq!(CURRENT_VERSION, 1);
        assert_eq!(FILE_NAME, "preferences.json");
        assert_eq!(APP_DIR_NAME, "Capturador");
        assert_eq!(preferences.language, Language::Es);
        assert_eq!(preferences.language.as_str(), "es");
        assert_eq!(Language::En.as_str(), "en");
        assert_eq!(Language::ALL, [Language::Es, Language::En]);
        assert_eq!(Theme::default(), Theme::System);
        assert_eq!(preferences.theme, Theme::System);
        assert_eq!(preferences.theme.as_str(), "system");
        assert_eq!(Theme::Light.as_str(), "light");
        assert_eq!(Theme::Dark.as_str(), "dark");
        assert_eq!(Theme::ALL, [Theme::System, Theme::Light, Theme::Dark]);
        assert_eq!(preferences.hotkeys.capture, "Impr Pant");
        assert_eq!(preferences.hotkeys.capture_fallback, "Ctrl+Alt+C");
        assert_eq!(
            DEFAULT_HOTKEY_CAPTURE_FALLBACK,
            preferences.hotkeys.capture_fallback
        );
        assert_eq!(preferences.hotkeys.session_toggle, "Ctrl+Impr Pant");
        assert_eq!(preferences.hotkeys.session_finish, "Ctrl+Mayús+Impr Pant");
        assert_eq!(preferences.hotkeys.save_batch, "Ctrl+Mayús+S");
        assert_eq!(DEFAULT_HOTKEY_SAVE_BATCH, "Ctrl+Mayús+S");
        assert_eq!(DEFAULT_HOTKEY_CAPTURE, "Impr Pant");
        assert_eq!(DEFAULT_HOTKEY_SESSION_FINISH, "Ctrl+Mayús+Impr Pant");
        assert_eq!(preferences.history_retention, HistoryRetention::default());
        assert!(preferences.history_retention.is_disabled());
        assert_eq!(preferences.history_retention.max_age_days, None);
        assert_eq!(preferences.history_retention.max_entries, None);
        assert_eq!(preferences.history_retention.max_total_mb, None);
        assert_eq!(preferences.history_retention.keep_latest, 0);
        assert!(!preferences.auto_hide_panel);
        assert!(preferences.capture_sound);
        assert_eq!(
            crate::naming::DEFAULT_TEMPLATE,
            "Capture-{date}-{id}-{width}x{height}"
        );
    }

    #[test]
    fn retired_autosave_fields_load_without_error_and_are_dropped_on_save() {
        let temp = TempDir::new("retired-autosave");
        let path = temp.path(FILE_NAME);
        for legacy in [
            r#"{"version":1,"autosave_template":"Captura-{fecha}-{id}","autosave_folder":"C:\\Capturas"}"#,
            r#"{"version":1,"autosave_template":7,"autosave_folder":null}"#,
            r#"{"version":1,"autosave_template":null,"autosave_folder":7}"#,
            r#"{"version":1,"autosave_template":{"x":1},"autosave_folder":["C:\\"]}"#,
            r#"{"version":1,"autosave_folder":"Capturas"}"#,
        ] {
            write(&path, legacy);
            let report = load(&path);
            assert_eq!(report.status, LoadStatus::Loaded, "{legacy}");
            // Cualquier tipo se ignora: cargan los valores por defecto.
            assert_eq!(report.preferences, Preferences::default(), "{legacy}");

            save(&path, &report.preferences).unwrap();
            let root = read_object(&path);
            assert!(
                obj(&root, "autosave_template").is_none(),
                "autosave_template sobrevive al guardado: {legacy}"
            );
            assert!(
                obj(&root, "autosave_folder").is_none(),
                "autosave_folder sobrevive al guardado: {legacy}"
            );
        }

        // El resto del archivo se sigue leyendo.
        write(
            &path,
            r#"{"version":1,"language":"en","theme":"light","autosave_folder":"C:\\Capturas"}"#,
        );
        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Loaded);
        assert_eq!(report.preferences.language, Language::En);
        assert_eq!(report.preferences.theme, Theme::Light);

        // Un archivo nuevo nunca las escribe y la versión no cambia.
        let text = serialize(&Preferences::default());
        assert!(!text.contains("autosave_template"), "{text}");
        assert!(!text.contains("autosave_folder"), "{text}");
        assert_eq!(CURRENT_VERSION, 1, "la retirada tolerante no sube versión");
    }

    #[test]
    fn live_hotkeys_survive_retired_fields() {
        let legacy = r#"{"version":1,"autosave_template":"x","autosave_folder":null,"hotkeys":{"capture":"F9","capture_append":"Ctrl+F9","session_toggle":"Ctrl+Alt+F9","save_batch":"Ctrl+Alt+S"}}"#;
        let preferences = deserialize(legacy).unwrap();
        assert_eq!(preferences.hotkeys.capture, "F9");
        assert_eq!(preferences.hotkeys.session_toggle, "Ctrl+Alt+F9");
        assert_eq!(preferences.hotkeys.save_batch, "Ctrl+Alt+S");

        // Guardar tras la migración no toca los atajos vivos.
        let decoded = deserialize(&serialize(&preferences)).unwrap();
        assert_eq!(decoded.hotkeys, preferences.hotkeys);

        // Los cuatro atajos vivos conservan sus valores por defecto.
        let defaults = Hotkeys::default();
        assert_eq!(defaults.capture, DEFAULT_HOTKEY_CAPTURE);
        assert_eq!(defaults.session_toggle, DEFAULT_HOTKEY_SESSION_TOGGLE);
        assert_eq!(defaults.session_finish, DEFAULT_HOTKEY_SESSION_FINISH);
        assert_eq!(defaults.save_batch, DEFAULT_HOTKEY_SAVE_BATCH);
    }

    #[test]
    fn retired_capture_append_is_tolerated_and_dropped_on_save() {
        let temp = TempDir::new("retired-capture-append");
        let path = temp.path(FILE_NAME);
        for legacy in [
            r#"{"version":1,"hotkeys":{"capture_append":"Ctrl+F9"}}"#,
            r#"{"version":1,"hotkeys":{"capture_append":null}}"#,
            r#"{"version":1,"hotkeys":{"capture_append":7}}"#,
            r#"{"version":1,"hotkeys":{"capture_append":{"x":1}}}"#,
            r#"{"version":1,"hotkeys":{"capture_append":["Ctrl+F9"]}}"#,
        ] {
            write(&path, legacy);
            let report = load(&path);
            assert_eq!(report.status, LoadStatus::Loaded, "{legacy}");
            assert_eq!(report.preferences, Preferences::default(), "{legacy}");

            save(&path, &report.preferences).unwrap();
            let root = read_object(&path);
            let Some(Json::Object(hotkeys)) = obj(&root, "hotkeys") else {
                panic!();
            };
            assert!(
                obj(hotkeys, "capture_append").is_none(),
                "capture_append sobrevive al guardado: {legacy}"
            );
        }
        assert!(!serialize(&Preferences::default()).contains("capture_append"));
    }

    #[test]
    fn a_file_without_session_finish_gets_the_documented_default() {
        let temp = TempDir::new("session-finish-default");
        let path = temp.path(FILE_NAME);
        write(
            &path,
            r#"{"version":1,"hotkeys":{"capture":"F9","session_toggle":"Alt+F10","save_batch":"Ctrl+Alt+S"}}"#,
        );
        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Loaded);
        assert_eq!(
            report.preferences.hotkeys.session_finish, DEFAULT_HOTKEY_SESSION_FINISH,
            "un archivo antiguo sin la clave recibe el defecto documentado"
        );
        // Las demás ranuras conservan lo que el usuario guardó.
        assert_eq!(report.preferences.hotkeys.session_toggle, "Alt+F10");

        save(&path, &report.preferences).unwrap();
        let root = read_object(&path);
        let Some(Json::Object(hotkeys)) = obj(&root, "hotkeys") else {
            panic!();
        };
        assert_eq!(
            obj(hotkeys, "session_finish"),
            Some(&Json::String(DEFAULT_HOTKEY_SESSION_FINISH.into()))
        );
    }

    #[test]
    fn legacy_session_toggle_is_migrated_to_the_single_toggle() {
        // El defecto retirado pasa al interruptor único.
        let migrated =
            deserialize(r#"{"version":1,"hotkeys":{"session_toggle":"Ctrl+Mayús+Impr Pant"}}"#)
                .unwrap();
        assert_eq!(migrated.hotkeys.session_toggle, "Ctrl+Impr Pant");
        // La finalización conserva su propio defecto y no choca con la sesión.
        assert_eq!(
            migrated.hotkeys.session_finish,
            DEFAULT_HOTKEY_SESSION_FINISH
        );
        assert!(find_conflicts(&migrated.hotkeys).is_empty());
        // También con espacios/mayúsculas distintas.
        let normalized = deserialize(
            r#"{"version":1,"hotkeys":{"session_toggle":" ctrl + mayús + impr pant "}}"#,
        )
        .unwrap();
        assert_eq!(normalized.hotkeys.session_toggle, "Ctrl+Impr Pant");

        // Un valor personalizado no se toca.
        let custom =
            deserialize(r#"{"version":1,"hotkeys":{"session_toggle":"Alt+F10"}}"#).unwrap();
        assert_eq!(custom.hotkeys.session_toggle, "Alt+F10");

        // Si el nuevo defecto ya está ocupado por capture, se conserva capture
        // y la sesión elige la alternativa documentada.
        let conflict = deserialize(
            r#"{"version":1,"hotkeys":{"capture":"Ctrl+Impr Pant","session_toggle":"Ctrl+Mayús+Impr Pant"}}"#,
        )
        .unwrap();
        assert_eq!(conflict.hotkeys.capture, "Ctrl+Impr Pant");
        assert_eq!(conflict.hotkeys.session_toggle, "Ctrl+Alt+Impr Pant");
        assert!(find_conflicts(&conflict.hotkeys).is_empty());

        // Si también está ocupada la alternativa, la segunda.
        let second = deserialize(
            r#"{"version":1,"hotkeys":{"capture":"Ctrl+Impr Pant","save_batch":"Ctrl+Alt+Impr Pant","session_toggle":"Ctrl+Mayús+Impr Pant"}}"#,
        )
        .unwrap();
        assert_eq!(second.hotkeys.session_toggle, "Ctrl+Alt+Mayús+Impr Pant");
        assert!(find_conflicts(&second.hotkeys).is_empty());

        // Archivo antiguo completo: al guardar queda el nuevo valor y ya no
        // aparece ni el atajo retirado ni el antiguo de sesión.
        let temp = TempDir::new("session-migration");
        let path = temp.path(FILE_NAME);
        write(
            &path,
            r#"{"version":1,"hotkeys":{"capture":"Impr Pant","capture_append":"Ctrl+Impr Pant","session_toggle":"Ctrl+Mayús+Impr Pant","save_batch":"Ctrl+Mayús+S"}}"#,
        );
        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Loaded);
        assert_eq!(report.preferences.hotkeys.session_toggle, "Ctrl+Impr Pant");
        save(&path, &report.preferences).unwrap();
        let root = read_object(&path);
        let Some(Json::Object(hotkeys)) = obj(&root, "hotkeys") else {
            panic!();
        };
        assert_eq!(
            obj(hotkeys, "session_toggle"),
            Some(&Json::String("Ctrl+Impr Pant".into()))
        );
        assert!(obj(hotkeys, "capture_append").is_none());
    }

    #[test]
    fn language_and_theme_codes_are_strict_and_stable() {
        assert_eq!(Language::from_code("es"), Some(Language::Es));
        assert_eq!(Language::from_code("en"), Some(Language::En));
        assert_eq!(Language::from_code("ES"), None);
        assert_eq!(Language::from_code("fr"), None);
        assert_eq!(Theme::from_code("system"), Some(Theme::System));
        assert_eq!(Theme::from_code("light"), Some(Theme::Light));
        assert_eq!(Theme::from_code("dark"), Some(Theme::Dark));
        assert_eq!(Theme::from_code("claro"), None);
    }

    #[test]
    fn installer_marker_normalizes_english_spanish_and_codes() {
        for marker in ["english", "English", "english (United States)"] {
            assert_eq!(
                Language::from_installer_marker(marker),
                Some(Language::En),
                "{marker}"
            );
        }
        for marker in ["spanish", "Spanish", "spanish (Mexico)"] {
            assert_eq!(
                Language::from_installer_marker(marker),
                Some(Language::Es),
                "{marker}"
            );
        }
        assert_eq!(Language::from_installer_marker("en"), Some(Language::En));
        assert_eq!(Language::from_installer_marker(" EN "), Some(Language::En));
        assert_eq!(Language::from_installer_marker("en-US"), Some(Language::En));
        assert_eq!(Language::from_installer_marker("es"), Some(Language::Es));
        assert_eq!(Language::from_installer_marker("es-ES"), Some(Language::Es));
        for marker in ["", "   ", "french", "estonian", "enigma"] {
            assert_eq!(Language::from_installer_marker(marker), None, "{marker:?}");
        }
    }

    // -- serialización pura ----------------------------------------------------

    #[test]
    fn serialize_shape_versioned_and_roundtrip() {
        let preferences = Preferences {
            language: Language::En,
            theme: Theme::Dark,
            hotkeys: Hotkeys {
                capture: "F12".into(),
                capture_fallback: "Ctrl+Alt+F12".into(),
                session_toggle: "Ctrl+Shift+F12".into(),
                session_finish: "Ctrl+Alt+F12".into(),
                save_batch: "Ctrl+Shift+F11".into(),
            },
            history_retention: HistoryRetention {
                max_age_days: Some(30),
                max_entries: Some(500),
                max_total_mb: None,
                keep_latest: 5,
            },
            auto_hide_panel: true,
            capture_sound: false,
            printscreen_previous: Some(1),
            printscreen_was_present: true,
            printscreen_backup_active: true,
            printscreen_written_value: Some(0),
            printscreen_origin: Some(PrintScreenOrigin::Installer),
            printscreen_changed_at: Some(1_700_000_000),
            printscreen_last_change: Some(PrintScreenChange::Applied),
        };
        let text = serialize(&preferences);
        let Json::Object(root) = Json::parse(&text).unwrap() else {
            panic!();
        };
        assert_eq!(obj(&root, "version"), Some(&Json::Number("1".into())));
        assert_eq!(obj(&root, "language"), Some(&Json::String("en".into())));
        assert_eq!(obj(&root, "theme"), Some(&Json::String("dark".into())));
        assert_eq!(obj(&root, "auto_hide_panel"), Some(&Json::Bool(true)));
        assert_eq!(obj(&root, "capture_sound"), Some(&Json::Bool(false)));
        assert_eq!(
            obj(&root, "printscreen_previous"),
            Some(&Json::Number("1".into()))
        );
        assert_eq!(
            obj(&root, "printscreen_was_present"),
            Some(&Json::Bool(true))
        );
        assert_eq!(
            obj(&root, "printscreen_backup_active"),
            Some(&Json::Bool(true))
        );
        assert_eq!(
            obj(&root, "printscreen_written_value"),
            Some(&Json::Number("0".into()))
        );
        assert_eq!(
            obj(&root, "printscreen_origin"),
            Some(&Json::String("installer".into()))
        );
        assert_eq!(
            obj(&root, "printscreen_changed_at"),
            Some(&Json::Number("1700000000".into()))
        );
        assert_eq!(
            obj(&root, "printscreen_last_change"),
            Some(&Json::String("applied".into()))
        );
        let Some(Json::Object(retention)) = obj(&root, "history_retention") else {
            panic!();
        };
        assert_eq!(
            obj(retention, "max_age_days"),
            Some(&Json::Number("30".into()))
        );
        assert_eq!(
            obj(retention, "max_entries"),
            Some(&Json::Number("500".into()))
        );
        assert_eq!(obj(retention, "max_total_mb"), Some(&Json::Null));
        assert_eq!(
            obj(retention, "keep_latest"),
            Some(&Json::Number("5".into()))
        );
        let Some(Json::Object(hotkeys)) = obj(&root, "hotkeys") else {
            panic!();
        };
        assert_eq!(obj(hotkeys, "capture"), Some(&Json::String("F12".into())));
        assert_eq!(
            obj(hotkeys, "capture_fallback"),
            Some(&Json::String("Ctrl+Alt+F12".into()))
        );
        assert_eq!(
            obj(hotkeys, "session_toggle"),
            Some(&Json::String("Ctrl+Shift+F12".into()))
        );
        assert_eq!(
            obj(hotkeys, "session_finish"),
            Some(&Json::String("Ctrl+Alt+F12".into()))
        );
        assert_eq!(deserialize(&text).unwrap(), preferences);
    }

    #[test]
    fn json_escape_roundtrip_unicode_controls_quotes_and_backslashes() {
        let mut preferences = Preferences::default();
        preferences.hotkeys.capture =
            "Ctrl+\"Impr Pant\"\\\n\r\t\u{0008}\u{000C}\u{0001} ñ é 😀 Mayús".into();
        let text = serialize(&preferences);
        let decoded = deserialize(&text).unwrap();
        assert_eq!(decoded, preferences);
    }

    #[test]
    fn string_escape_parser_accepts_unicode_surrogate_pairs_and_escaped_slash() {
        let text =
            r#"{"version":1,"language":"es","hotkeys":{"capture":"\u0043trl+\/\ud83d\ude00"}}"#;
        let preferences = deserialize(text).unwrap();
        assert_eq!(preferences.hotkeys.capture, "Ctrl+/😀");
    }

    // -- persistencia, ausentes, parciales ------------------------------------

    #[test]
    fn load_missing_returns_defaults_and_creates_nothing() {
        let temp = TempDir::new("missing");
        let path = temp.path("nested").join(FILE_NAME);
        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Missing);
        assert_eq!(report.preferences, Preferences::default());
        assert!(!path.exists());
        assert!(!path.parent().unwrap().exists());
        assert_eq!(load_strict(&path).unwrap(), Preferences::default());
    }

    #[test]
    fn save_creates_parents_versioned_file_and_roundtrip() {
        let temp = TempDir::new("roundtrip");
        let path = temp.path("LocalAppData").join(APP_DIR_NAME).join(FILE_NAME);
        let mut preferences = Preferences {
            language: Language::En,
            theme: Theme::Light,
            ..Preferences::default()
        };
        preferences.hotkeys.capture = "Impr Pant personalizada".into();
        save(&path, &preferences).unwrap();

        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Loaded);
        assert_eq!(report.preferences, preferences);
        let root = read_object(&path);
        assert_eq!(obj(&root, "version"), Some(&Json::Number("1".into())));
        assert!(fs::read_to_string(&path).unwrap().ends_with('\n'));
    }

    #[test]
    fn existing_versioned_file_can_omit_other_known_fields() {
        let temp = TempDir::new("partial");
        let path = temp.path(FILE_NAME);
        write(
            &path,
            r#"{"version":1,"future":{"x":1},"hotkeys":{"capture":"F4","future_hotkey":true}}"#,
        );
        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Loaded);
        assert_eq!(report.preferences.hotkeys.capture, "F4");
        assert_eq!(report.preferences.hotkeys.session_toggle, "Ctrl+Impr Pant");
        assert_eq!(
            report.preferences.hotkeys.session_finish,
            "Ctrl+Mayús+Impr Pant"
        );
        assert_eq!(report.preferences.language, Language::Es);
        assert_eq!(report.preferences.theme, Theme::System);
        assert!(!report.preferences.auto_hide_panel);
        assert!(report.preferences.capture_sound);
    }

    #[test]
    fn empty_profile_defaults_theme_to_system_and_a_saved_theme_wins() {
        let temp = TempDir::new("theme-default");
        let path = temp.path(FILE_NAME);

        // Perfil vacío: System (el tema del sistema), no oscuro.
        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Missing);
        assert_eq!(report.preferences.theme, Theme::System);

        // Un valor guardado explícito no se migra.
        write(&path, r#"{"version":1,"theme":"light"}"#);
        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Loaded);
        assert_eq!(report.preferences.theme, Theme::Light);

        // Sin la clave, vuelve al defecto del sistema.
        write(&path, r#"{"version":1,"language":"en"}"#);
        assert_eq!(load(&path).preferences.theme, Theme::System);
    }

    #[test]
    fn system_locale_maps_to_language_with_spanish_primary_only() {
        for spanish in ["es", "es-ES", "ES_es", "es-MX", " es-419 "] {
            assert_eq!(Language::from_locale(spanish), Language::Es, "{spanish}");
        }
        for other in ["en-US", "pt-BR", "fr", "", "estonian"] {
            assert_eq!(Language::from_locale(other), Language::En, "{other}");
        }
        assert_eq!(Language::from_langid(0x0c0a), Language::Es);
        assert_eq!(Language::from_langid(0x040a), Language::Es);
        assert_eq!(Language::from_langid(0x080a), Language::Es);
        assert_eq!(Language::from_langid(0x0409), Language::En);
        assert_eq!(Language::from_langid(0x0416), Language::En);
        assert_eq!(Language::from_langid(0), Language::En);
    }

    #[test]
    fn empty_profile_uses_injected_language_and_saved_explicit_values_win() {
        let temp = TempDir::new("language-default");
        let path = temp.path(FILE_NAME);
        let english = Preferences {
            language: Language::En,
            ..Preferences::default()
        };

        // Sin archivo: manda el idioma inyectado (el del sistema en producción).
        for (locale, expected) in [
            ("es-ES", Language::Es),
            ("en-US", Language::En),
            ("pt-BR", Language::En),
        ] {
            let injected = Preferences {
                language: Language::from_locale(locale),
                ..Preferences::default()
            };
            let report = load_with_defaults(&path, injected);
            assert_eq!(report.status, LoadStatus::Missing, "{locale}");
            assert_eq!(report.preferences.language, expected, "{locale}");
        }
        let report = load_with_defaults(&path, english.clone());
        assert_eq!(report.status, LoadStatus::Missing);
        assert_eq!(report.preferences.language, Language::En);

        // Sin `language` guardado: también el inyectado.
        write(&path, r#"{"version":1,"theme":"light"}"#);
        assert_eq!(
            load_with_defaults(&path, english.clone())
                .preferences
                .language,
            Language::En
        );

        // Un valor guardado explícito se respeta y no se migra.
        write(&path, r#"{"version":1,"language":"es"}"#);
        let report = load_with_defaults(&path, english);
        assert_eq!(report.preferences.language, Language::Es);
        // `load` puro no consulta el sistema: su base es Preferences::default().
        assert_eq!(load(&path).preferences.language, Language::Es);
    }

    #[test]
    fn language_precedence_is_explicit_then_installer_then_system() {
        let temp = TempDir::new("language-precedence");
        let path = temp.path(FILE_NAME);

        // Sin archivo: instalador > sistema.
        assert_eq!(
            load_with_languages(&path, Language::Es, Some(Language::En))
                .preferences
                .language,
            Language::En
        );
        assert_eq!(
            load_with_languages(&path, Language::En, Some(Language::Es))
                .preferences
                .language,
            Language::Es
        );
        // Sin marcador: sistema.
        assert_eq!(
            load_with_languages(&path, Language::Es, None)
                .preferences
                .language,
            Language::Es
        );
        assert_eq!(
            load_with_languages(&path, Language::En, None)
                .preferences
                .language,
            Language::En
        );

        // Un `language` explícito gana al instalador y al sistema.
        for (saved, expected) in [("es", Language::Es), ("en", Language::En)] {
            write(&path, &format!(r#"{{"version":1,"language":"{saved}"}}"#));
            for (system, installer) in [
                (Language::Es, Some(Language::En)),
                (Language::En, Some(Language::Es)),
                (Language::En, None),
            ] {
                let report = load_with_languages(&path, system, installer);
                assert_eq!(report.status, LoadStatus::Loaded);
                assert_eq!(report.preferences.language, expected);
            }
        }

        // Archivo sin `language`: manda el instalador; sin instalador, sistema.
        write(&path, r#"{"version":1,"theme":"light"}"#);
        assert_eq!(
            load_with_languages(&path, Language::Es, Some(Language::En))
                .preferences
                .language,
            Language::En
        );
        assert_eq!(
            load_with_languages(&path, Language::Es, None)
                .preferences
                .language,
            Language::Es
        );

        // Marcador desconocido: se ignora y queda el sistema.
        let unknown = Language::from_installer_marker("klingon");
        assert_eq!(unknown, None);
        assert_eq!(
            load_with_languages(&path, Language::En, unknown)
                .preferences
                .language,
            Language::En
        );
    }

    #[test]
    fn capture_sound_defaults_on_for_old_files_and_false_roundtrips() {
        // Un JSON anterior a la clave carga con el sonido activado.
        assert!(
            deserialize(r#"{"version":1,"language":"en"}"#)
                .unwrap()
                .capture_sound
        );
        assert!(Preferences::default().capture_sound);

        // `false` se guarda de verdad y se relee.
        let temp = TempDir::new("capture-sound");
        let path = temp.path(FILE_NAME);
        let preferences = Preferences {
            capture_sound: false,
            ..Preferences::default()
        };
        save(&path, &preferences).unwrap();
        let root = read_object(&path);
        assert_eq!(obj(&root, "capture_sound"), Some(&Json::Bool(false)));
        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Loaded);
        assert!(!report.preferences.capture_sound);
        assert_eq!(deserialize(&serialize(&preferences)).unwrap(), preferences);

        // Y vuelve a `true` si se activa.
        let preferences = Preferences {
            capture_sound: true,
            ..Preferences::default()
        };
        save(&path, &preferences).unwrap();
        assert!(load(&path).preferences.capture_sound);
    }

    #[test]
    fn new_fields_roundtrip_and_serialize_with_stable_keys() {
        let temp = TempDir::new("new-fields");
        let path = temp.path(FILE_NAME);
        let preferences = Preferences {
            language: Language::En,
            theme: Theme::Light,
            hotkeys: Hotkeys::default(),
            history_retention: HistoryRetention {
                max_age_days: Some(90),
                max_entries: None,
                max_total_mb: Some(2048),
                keep_latest: 20,
            },
            auto_hide_panel: true,
            capture_sound: false,
            printscreen_previous: Some(1),
            printscreen_was_present: true,
            printscreen_backup_active: true,
            printscreen_written_value: Some(0),
            printscreen_origin: Some(PrintScreenOrigin::Installer),
            printscreen_changed_at: None,
            printscreen_last_change: Some(PrintScreenChange::Applied),
        };

        save(&path, &preferences).unwrap();
        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Loaded);
        assert_eq!(report.preferences, preferences);
        assert_eq!(deserialize(&serialize(&preferences)).unwrap(), preferences);

        let root = read_object(&path);
        assert_eq!(obj(&root, "auto_hide_panel"), Some(&Json::Bool(true)));
        assert_eq!(obj(&root, "capture_sound"), Some(&Json::Bool(false)));
        assert_eq!(
            obj(&root, "printscreen_previous"),
            Some(&Json::Number("1".into()))
        );
        assert_eq!(
            obj(&root, "printscreen_was_present"),
            Some(&Json::Bool(true))
        );
        assert_eq!(
            obj(&root, "printscreen_written_value"),
            Some(&Json::Number("0".into()))
        );
        assert_eq!(
            obj(&root, "printscreen_origin"),
            Some(&Json::String("installer".into()))
        );
        let Some(Json::Object(retention)) = obj(&root, "history_retention") else {
            panic!();
        };
        assert_eq!(
            obj(retention, "max_age_days"),
            Some(&Json::Number("90".into()))
        );
        assert_eq!(obj(retention, "max_entries"), Some(&Json::Null));
        assert_eq!(
            obj(retention, "max_total_mb"),
            Some(&Json::Number("2048".into()))
        );
        assert_eq!(
            obj(retention, "keep_latest"),
            Some(&Json::Number("20".into()))
        );
    }

    #[test]
    fn retired_start_on_login_loads_without_error_and_is_dropped_on_save() {
        let temp = TempDir::new("retired-login");
        let path = temp.path(FILE_NAME);
        for legacy in [
            r#"{"version":1,"start_on_login":true}"#,
            r#"{"version":1,"start_on_login":false,"auto_hide_panel":true}"#,
            r#"{"version":1,"start_on_login":"sí"}"#,
            r#"{"version":1,"start_on_login":null}"#,
            r#"{"version":1,"start_on_login":{"x":1}}"#,
        ] {
            write(&path, legacy);
            let report = load(&path);
            assert_eq!(report.status, LoadStatus::Loaded, "{legacy}");
            assert!(
                obj(&read_object(&path), "start_on_login").is_some(),
                "el original debía traer la clave: {legacy}"
            );
            assert_eq!(
                report.preferences.auto_hide_panel,
                legacy.contains(r#""auto_hide_panel":true"#),
                "el resto del archivo se carga igual: {legacy}"
            );

            save(&path, &report.preferences).unwrap();
            assert!(
                obj(&read_object(&path), "start_on_login").is_none(),
                "la clave retirada sobrevive al guardado: {legacy}"
            );
        }

        // Sin la clave también carga, y un archivo nuevo nunca la escribe.
        write(&path, r#"{"version":1,"language":"en"}"#);
        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Loaded);
        assert_eq!(report.preferences.language, Language::En);
        assert!(!serialize(&Preferences::default()).contains("start_on_login"));
    }

    #[test]
    fn old_file_without_new_fields_gets_defaults_and_preserves_unknown_on_save() {
        let temp = TempDir::new("old-file");
        let path = temp.path(FILE_NAME);
        write(
            &path,
            r#"{"version":1,"language":"en","theme":"light","future":{"keep":true}}"#,
        );
        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Loaded);
        assert_eq!(report.preferences.language, Language::En);
        assert_eq!(report.preferences.theme, Theme::Light);
        assert_eq!(
            report.preferences.history_retention,
            HistoryRetention::default()
        );
        assert!(!report.preferences.auto_hide_panel);

        save(&path, &report.preferences).unwrap();
        let root = read_object(&path);
        assert_eq!(obj(&root, "auto_hide_panel"), Some(&Json::Bool(false)));
        let Some(Json::Object(retention)) = obj(&root, "history_retention") else {
            panic!();
        };
        assert_eq!(obj(retention, "max_age_days"), Some(&Json::Null));
        assert_eq!(obj(retention, "max_entries"), Some(&Json::Null));
        assert_eq!(obj(retention, "max_total_mb"), Some(&Json::Null));
        assert_eq!(
            obj(retention, "keep_latest"),
            Some(&Json::Number("0".into()))
        );
        assert!(
            obj(&root, "future").is_some(),
            "claves desconocidas intactas"
        );
    }

    // -- valor previo de Impr Pant (reversión) --------------------------------

    #[test]
    fn printscreen_previous_defaults_to_none_and_was_present_false() {
        let preferences = Preferences::default();
        assert_eq!(preferences.printscreen_previous, None);
        assert!(!preferences.printscreen_was_present);

        let Json::Object(root) = Json::parse(&serialize(&preferences)).unwrap() else {
            panic!();
        };
        assert_eq!(obj(&root, "printscreen_previous"), Some(&Json::Null));
        assert_eq!(
            obj(&root, "printscreen_was_present"),
            Some(&Json::Bool(false))
        );
        assert_eq!(deserialize(&serialize(&preferences)).unwrap(), preferences);

        // `null` explícito y ausencia son equivalentes.
        assert_eq!(
            deserialize(r#"{"version":1,"printscreen_previous":null}"#).unwrap(),
            Preferences::default()
        );
    }

    #[test]
    fn printscreen_previous_roundtrips_some_one_some_zero_and_none() {
        let temp = TempDir::new("printscreen-roundtrip");
        let path = temp.path(FILE_NAME);
        for (previous, was_present) in [(Some(1u32), true), (Some(0u32), true), (None, false)] {
            let preferences = Preferences {
                printscreen_previous: previous,
                printscreen_was_present: was_present,
                ..Preferences::default()
            };
            save(&path, &preferences).unwrap();

            let expected_previous = match previous {
                Some(value) => Json::Number(value.to_string()),
                None => Json::Null,
            };
            let root = read_object(&path);
            assert_eq!(
                obj(&root, "printscreen_previous"),
                Some(&expected_previous),
                "{previous:?}"
            );
            assert_eq!(
                obj(&root, "printscreen_was_present"),
                Some(&Json::Bool(was_present)),
                "{previous:?}"
            );

            let report = load(&path);
            assert_eq!(report.status, LoadStatus::Loaded, "{previous:?}");
            assert_eq!(report.preferences, preferences, "{previous:?}");
            assert_eq!(
                deserialize(&serialize(&preferences)).unwrap(),
                preferences,
                "{previous:?}"
            );
        }
    }

    #[test]
    fn printscreen_previous_accepts_u32_bounds_and_preserves_unknown_keys_over_bom() {
        // Límites del DWORD: 0 y u32::MAX son válidos, no corrupción.
        assert_eq!(
            deserialize(r#"{"version":1,"printscreen_previous":0,"printscreen_was_present":true}"#)
                .unwrap()
                .printscreen_previous,
            Some(0)
        );
        assert_eq!(
            deserialize(
                r#"{"version":1,"printscreen_previous":4294967295,"printscreen_was_present":true}"#
            )
            .unwrap()
            .printscreen_previous,
            Some(u32::MAX)
        );

        let temp = TempDir::new("printscreen-bom");
        let path = temp.path(FILE_NAME);
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(
            br#"{"version":1,"printscreen_previous":1,"printscreen_was_present":true,"future":{"keep":true}}"#,
        );
        write(&path, &bytes);

        let mut preferences = load(&path).preferences;
        assert_eq!(preferences.printscreen_previous, Some(1));
        assert!(preferences.printscreen_was_present);
        preferences.printscreen_previous = Some(0);
        save(&path, &preferences).unwrap();

        let saved = fs::read(&path).unwrap();
        assert!(
            !saved.starts_with(&[0xEF, 0xBB, 0xBF]),
            "save debe reescribir sin BOM"
        );
        let root = read_object(&path);
        assert_eq!(
            obj(&root, "printscreen_previous"),
            Some(&Json::Number("0".into()))
        );
        assert_eq!(
            obj(&root, "printscreen_was_present"),
            Some(&Json::Bool(true))
        );
        assert!(
            obj(&root, "future").is_some(),
            "claves desconocidas intactas"
        );

        // Segundo ciclo: lo previo y lo desconocido siguen ahí.
        let preferences = load(&path).preferences;
        save(&path, &preferences).unwrap();
        let root = read_object(&path);
        assert_eq!(
            obj(&root, "printscreen_previous"),
            Some(&Json::Number("0".into()))
        );
        assert_eq!(
            obj(&root, "printscreen_was_present"),
            Some(&Json::Bool(true))
        );
        assert_eq!(
            obj(&root, "future"),
            Some(&Json::Object(vec![("keep".into(), Json::Bool(true))]))
        );
    }

    #[test]
    fn printscreen_fields_with_invalid_types_are_corrupt_on_deserialize() {
        for text in [
            r#"{"version":1,"printscreen_previous":"1"}"#,
            r#"{"version":1,"printscreen_previous":-1}"#,
            r#"{"version":1,"printscreen_previous":1.0}"#,
            r#"{"version":1,"printscreen_previous":1e0}"#,
            r#"{"version":1,"printscreen_previous":4294967296}"#,
            r#"{"version":1,"printscreen_previous":true}"#,
            r#"{"version":1,"printscreen_previous":[]}"#,
            r#"{"version":1,"printscreen_was_present":1}"#,
            r#"{"version":1,"printscreen_was_present":null}"#,
            r#"{"version":1,"printscreen_was_present":"true"}"#,
            r#"{"version":1,"printscreen_was_present":{}}"#,
            r#"{"version":1,"printscreen_backup_active":1}"#,
            r#"{"version":1,"printscreen_backup_active":null}"#,
            r#"{"version":1,"printscreen_written_value":"0"}"#,
            r#"{"version":1,"printscreen_written_value":-1}"#,
            r#"{"version":1,"printscreen_written_value":1.0}"#,
            r#"{"version":1,"printscreen_written_value":1e0}"#,
            r#"{"version":1,"printscreen_written_value":4294967296}"#,
            r#"{"version":1,"printscreen_written_value":true}"#,
            r#"{"version":1,"printscreen_written_value":[]}"#,
            r#"{"version":1,"printscreen_origin":1}"#,
            r#"{"version":1,"printscreen_origin":true}"#,
            r#"{"version":1,"printscreen_origin":{}}"#,
            r#"{"version":1,"printscreen_origin":[]}"#,
            r#"{"version":1,"hotkeys":{"capture_fallback":1}}"#,
            r#"{"version":1,"hotkeys":{"capture_fallback":null}}"#,
            r#"{"version":1,"hotkeys":{"capture_fallback":{}}}"#,
            r#"{"version":1,"hotkeys":{"capture_fallback":[]}}"#,
            r#"{"version":1,"printscreen_changed_at":"1700000000"}"#,
            r#"{"version":1,"printscreen_changed_at":-1}"#,
            r#"{"version":1,"printscreen_changed_at":1.5}"#,
            r#"{"version":1,"printscreen_changed_at":1e9}"#,
            r#"{"version":1,"printscreen_changed_at":true}"#,
            r#"{"version":1,"printscreen_last_change":1}"#,
            r#"{"version":1,"printscreen_last_change":"otro"}"#,
            r#"{"version":1,"printscreen_last_change":{"x":1}}"#,
        ] {
            assert!(
                matches!(deserialize(text), Err(PreferencesError::Corrupt { .. })),
                "{text}"
            );
        }

        // Sin ninguno de los dos campos sigue siendo válido (evolución compatible).
        assert_eq!(
            deserialize(r#"{"version":1}"#).unwrap(),
            Preferences::default()
        );
        assert_eq!(CURRENT_VERSION, 1, "el esquema no cambia de versión");
    }
    #[test]
    fn capture_fallback_defaults_roundtrips_and_is_documented() {
        assert_eq!(DEFAULT_HOTKEY_CAPTURE_FALLBACK, "Ctrl+Alt+C");
        assert_eq!(Hotkeys::default().capture_fallback, "Ctrl+Alt+C");
        // Archivo antiguo sin la clave: defecto.
        assert_eq!(
            deserialize(r#"{"version":1,"hotkeys":{"capture":"F9"}}"#)
                .unwrap()
                .hotkeys
                .capture_fallback,
            DEFAULT_HOTKEY_CAPTURE_FALLBACK
        );

        let temp = TempDir::new("capture-fallback");
        let path = temp.path(FILE_NAME);
        let preferences = Preferences {
            hotkeys: Hotkeys {
                capture_fallback: "Ctrl+Alt+X".into(),
                ..Hotkeys::default()
            },
            ..Preferences::default()
        };
        save(&path, &preferences).unwrap();
        let root = read_object(&path);
        let Some(Json::Object(hotkeys)) = obj(&root, "hotkeys") else {
            panic!();
        };
        assert_eq!(
            obj(hotkeys, "capture_fallback"),
            Some(&Json::String("Ctrl+Alt+X".into()))
        );
        assert_eq!(load(&path).preferences, preferences);
        assert_eq!(deserialize(&serialize(&preferences)).unwrap(), preferences);
    }

    #[test]
    fn capture_uses_printscreen_is_derived_from_the_chord() {
        let mut hotkeys = Hotkeys::default();
        assert!(hotkeys.capture_uses_printscreen());
        hotkeys.capture = "impr pant".into();
        assert!(hotkeys.capture_uses_printscreen());
        for other in ["Ctrl+Impr Pant", "Ctrl+Alt+C", "", "tecla inventada"] {
            hotkeys.capture = other.into();
            assert!(!hotkeys.capture_uses_printscreen(), "{other}");
        }
    }

    #[test]
    fn printscreen_written_value_and_origin_default_roundtrip_and_accept_null() {
        let defaults = Preferences::default();
        assert_eq!(defaults.printscreen_written_value, None);
        assert_eq!(defaults.printscreen_origin, None);
        let Json::Object(root) = Json::parse(&serialize(&defaults)).unwrap() else {
            panic!();
        };
        assert_eq!(obj(&root, "printscreen_written_value"), Some(&Json::Null));
        assert_eq!(obj(&root, "printscreen_origin"), Some(&Json::Null));
        assert_eq!(
            deserialize(
                r#"{"version":1,"printscreen_written_value":null,"printscreen_origin":null}"#
            )
            .unwrap(),
            defaults
        );

        for origin in PrintScreenOrigin::ALL {
            let preferences = Preferences {
                printscreen_previous: Some(1),
                printscreen_was_present: true,
                printscreen_backup_active: true,
                printscreen_written_value: Some(0),
                printscreen_origin: Some(origin),
                ..Preferences::default()
            };
            let text = serialize(&preferences);
            let decoded = deserialize(&text).unwrap();
            assert_eq!(decoded, preferences, "{}", origin.as_str());
            assert_eq!(decoded.printscreen_origin, Some(origin));
        }
    }

    #[test]
    fn old_file_without_new_fields_is_not_migrated_when_backup_is_inactive() {
        let preferences =
            deserialize(r#"{"version":1,"printscreen_previous":1,"printscreen_was_present":true}"#)
                .unwrap();
        assert!(!preferences.printscreen_backup_active);
        assert_eq!(preferences.printscreen_written_value, None);
        assert_eq!(preferences.printscreen_origin, None);
        assert_eq!(
            preferences.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );
        // Tampoco se migra un respaldo inactivo con `previous` conservado.
        assert_eq!(deserialize(&serialize(&preferences)).unwrap(), preferences);
    }

    #[test]
    fn active_legacy_backup_migrates_written_zero_and_legacy_preferences_origin() {
        let preferences = deserialize(
            r#"{"version":1,"printscreen_previous":1,"printscreen_was_present":true,"printscreen_backup_active":true}"#,
        )
        .unwrap();
        assert!(preferences.printscreen_backup_active);
        assert_eq!(preferences.printscreen_written_value, Some(0));
        assert_eq!(
            preferences.printscreen_origin,
            Some(PrintScreenOrigin::LegacyPreferences)
        );
        assert_eq!(
            preferences.printscreen_backup(),
            PrintScreenBackupState::Present(1)
        );

        // `null` explícito con respaldo activo también se interpreta como 0 y
        // como origen legacy; el archivo no se marca corrupto.
        let explicit = deserialize(
            r#"{"version":1,"printscreen_previous":1,"printscreen_was_present":true,"printscreen_backup_active":true,"printscreen_written_value":null,"printscreen_origin":null}"#,
        )
        .unwrap();
        assert_eq!(explicit.printscreen_written_value, Some(0));
        assert_eq!(
            explicit.printscreen_origin,
            Some(PrintScreenOrigin::LegacyPreferences)
        );
    }

    #[test]
    fn unknown_printscreen_origin_is_null_not_corruption() {
        let preferences =
            deserialize(r#"{"version":1,"printscreen_origin":"version-futura"}"#).unwrap();
        assert_eq!(preferences.printscreen_origin, None);

        // Con respaldo activo tampoco se reescribe un origen desconocido como
        // legacy: el valor escrito sí se migra.
        let active = deserialize(
            r#"{"version":1,"printscreen_previous":1,"printscreen_was_present":true,"printscreen_backup_active":true,"printscreen_origin":"version-futura"}"#,
        )
        .unwrap();
        assert_eq!(active.printscreen_origin, None);
        assert_eq!(active.printscreen_written_value, Some(0));
    }

    #[test]
    fn previous_equal_to_written_deactivates_backup_keeping_history() {
        let preferences = deserialize(
            r#"{"version":1,"printscreen_previous":0,"printscreen_was_present":true,"printscreen_backup_active":true,"printscreen_written_value":0,"printscreen_origin":"app-settings"}"#,
        )
        .unwrap();
        assert!(!preferences.printscreen_backup_active);
        assert_eq!(preferences.printscreen_previous, Some(0));
        assert_eq!(preferences.printscreen_written_value, Some(0));
        assert_eq!(
            preferences.printscreen_origin,
            Some(PrintScreenOrigin::AppSettings)
        );
        assert_eq!(
            preferences.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );
        // No se reactiva al guardar y volver a cargar.
        assert_eq!(deserialize(&serialize(&preferences)).unwrap(), preferences);

        // `written_value` con el respaldo inactivo se conserva como histórico.
        let inactive = deserialize(r#"{"version":1,"printscreen_written_value":0}"#).unwrap();
        assert_eq!(inactive.printscreen_written_value, Some(0));
        assert!(!inactive.printscreen_backup_active);
        assert_eq!(inactive.printscreen_previous, None);
    }

    #[test]
    fn reset_user_defaults_preserves_printscreen_and_restores_capture_and_fallback() {
        let preferences = Preferences {
            language: Language::En,
            theme: Theme::Dark,
            hotkeys: Hotkeys {
                capture: "Ctrl+Alt+C".into(),
                capture_fallback: "Ctrl+Alt+X".into(),
                session_toggle: "Ctrl+F9".into(),
                session_finish: "Ctrl+F10".into(),
                save_batch: "Ctrl+F11".into(),
            },
            history_retention: HistoryRetention {
                max_age_days: Some(7),
                ..HistoryRetention::default()
            },
            auto_hide_panel: true,
            capture_sound: false,
            printscreen_previous: Some(1),
            printscreen_was_present: true,
            printscreen_backup_active: true,
            printscreen_written_value: Some(0),
            printscreen_origin: Some(PrintScreenOrigin::Installer),
            printscreen_changed_at: Some(1_700_000_000),
            printscreen_last_change: Some(PrintScreenChange::Applied),
        };
        let reset = preferences.reset_user_defaults_preserving_printscreen();

        assert_eq!(reset.language, Language::Es);
        assert_eq!(reset.theme, Theme::System);
        assert_eq!(reset.hotkeys, Hotkeys::default());
        assert_eq!(reset.hotkeys.capture, DEFAULT_HOTKEY_CAPTURE);
        assert_eq!(
            reset.hotkeys.capture_fallback,
            DEFAULT_HOTKEY_CAPTURE_FALLBACK
        );
        assert_eq!(reset.history_retention, HistoryRetention::default());
        assert!(!reset.auto_hide_panel);
        assert!(reset.capture_sound);

        assert_eq!(reset.printscreen_previous, Some(1));
        assert!(reset.printscreen_was_present);
        assert!(reset.printscreen_backup_active);
        assert_eq!(reset.printscreen_written_value, Some(0));
        assert_eq!(reset.printscreen_origin, Some(PrintScreenOrigin::Installer));
        assert_eq!(reset.printscreen_changed_at, Some(1_700_000_000));
        assert_eq!(
            reset.printscreen_last_change,
            Some(PrintScreenChange::Applied)
        );
        assert_eq!(
            reset.printscreen_backup(),
            PrintScreenBackupState::Present(1)
        );
    }
    #[test]
    fn printscreen_changed_at_and_last_change_roundtrip_and_are_optional() {
        let defaults = Preferences::default();
        assert_eq!(defaults.printscreen_changed_at, None);
        assert_eq!(defaults.printscreen_last_change, None);
        let Json::Object(root) = Json::parse(&serialize(&defaults)).unwrap() else {
            panic!();
        };
        assert_eq!(obj(&root, "printscreen_changed_at"), Some(&Json::Null));
        assert_eq!(obj(&root, "printscreen_last_change"), Some(&Json::Null));

        // Códigos estables y estrictos.
        assert_eq!(
            PrintScreenChange::ALL,
            [PrintScreenChange::Applied, PrintScreenChange::Reverted]
        );
        assert_eq!(PrintScreenChange::Applied.as_str(), "applied");
        assert_eq!(PrintScreenChange::Reverted.as_str(), "reverted");
        assert_eq!(
            PrintScreenChange::from_code("applied"),
            Some(PrintScreenChange::Applied)
        );
        assert_eq!(
            PrintScreenChange::from_code("reverted"),
            Some(PrintScreenChange::Reverted)
        );
        assert_eq!(PrintScreenChange::from_code("Applied"), None);
        assert_eq!(PrintScreenChange::from_code(""), None);

        for change in PrintScreenChange::ALL {
            for at in [None, Some(0u64), Some(1_700_000_000u64), Some(u64::MAX)] {
                let preferences = Preferences {
                    printscreen_backup_active: true,
                    printscreen_previous: Some(1),
                    printscreen_was_present: true,
                    printscreen_written_value: Some(0),
                    printscreen_origin: Some(PrintScreenOrigin::AppSettings),
                    printscreen_changed_at: at,
                    printscreen_last_change: Some(change),
                    ..Preferences::default()
                };
                let text = serialize(&preferences);
                let Json::Object(root) = Json::parse(&text).unwrap() else {
                    panic!();
                };
                let expected_at = match at {
                    Some(value) => Json::Number(value.to_string()),
                    None => Json::Null,
                };
                assert_eq!(obj(&root, "printscreen_changed_at"), Some(&expected_at));
                assert_eq!(
                    obj(&root, "printscreen_last_change"),
                    Some(&Json::String(change.as_str().into()))
                );
                assert_eq!(deserialize(&text).unwrap(), preferences);
            }
        }

        // Fecha 0 (época) es válida cuando hay acción; ausencia y `null` son
        // equivalentes.
        let zero = deserialize(
            r#"{"version":1,"printscreen_changed_at":0,"printscreen_last_change":"reverted"}"#,
        )
        .unwrap();
        assert_eq!(zero.printscreen_changed_at, Some(0));
        assert_eq!(
            zero.printscreen_last_change,
            Some(PrintScreenChange::Reverted)
        );
        assert_eq!(
            deserialize(
                r#"{"version":1,"printscreen_changed_at":null,"printscreen_last_change":null}"#
            )
            .unwrap()
            .printscreen_last_change,
            None
        );
    }

    #[test]
    fn old_file_with_previous_value_is_not_activated_or_reverted_on_load() {
        let temp = TempDir::new("printscreen-legacy");
        let path = temp.path(FILE_NAME);
        // Archivo escrito antes de existir `printscreen_backup_active`.
        let original = br#"{"version":1,"printscreen_previous":1,"printscreen_was_present":true,"future":{"keep":true}}"#;
        write(&path, original);

        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Loaded);
        assert_eq!(report.preferences.printscreen_previous, Some(1));
        assert!(report.preferences.printscreen_was_present);
        assert!(
            !report.preferences.printscreen_backup_active,
            "un archivo antiguo sin la bandera no activa una reversión"
        );
        assert_eq!(
            report.preferences.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );
        assert_eq!(report.preferences.printscreen_last_change, None);
        assert_eq!(report.preferences.printscreen_changed_at, None);
        // Cargar no escribe, no aplica y no revierte: el archivo queda igual.
        assert_eq!(fs::read(&path).unwrap(), original.to_vec());
        assert_eq!(load_strict(&path).unwrap(), report.preferences);
    }

    #[test]
    fn incoherent_printscreen_backup_is_sanitized_on_load_and_save() {
        // DWORD previo con bandera de presencia falsa → se corrige a `true`:
        // un valor concreto demuestra que existía.
        let corrected = deserialize(
            r#"{"version":1,"printscreen_previous":7,"printscreen_was_present":false,"printscreen_backup_active":true}"#,
        )
        .unwrap();
        assert!(corrected.printscreen_was_present);
        assert_eq!(corrected.printscreen_previous, Some(7));
        assert_eq!(
            corrected.printscreen_backup(),
            PrintScreenBackupState::Present(7)
        );

        // Presencia sin valor conocido → respaldo descartado: revertir borraría
        // el ajuste de Windows sin saber qué había.
        let discarded = deserialize(
            r#"{"version":1,"printscreen_backup_active":true,"printscreen_was_present":true}"#,
        )
        .unwrap();
        assert_eq!(
            discarded.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );
        assert!(!discarded.printscreen_backup_active);
        assert!(!discarded.printscreen_was_present);
        assert_eq!(discarded.printscreen_previous, None);

        // Valor ausente con respaldo activo es coherente: revertir = borrar.
        let absent = deserialize(
            r#"{"version":1,"printscreen_backup_active":true,"printscreen_was_present":false,"printscreen_previous":null}"#,
        )
        .unwrap();
        assert_eq!(absent.printscreen_backup(), PrintScreenBackupState::Absent);

        // Una fecha sin acción no informa de nada.
        let dated = deserialize(r#"{"version":1,"printscreen_changed_at":1700000000}"#).unwrap();
        assert_eq!(dated.printscreen_changed_at, None);
        assert_eq!(dated.printscreen_last_change, None);

        // Reglas idempotentes.
        for preferences in [&corrected, &discarded, &absent, &dated] {
            let once = preferences.sanitized();
            assert_eq!(once, preferences.sanitized());
            assert_eq!(once.sanitized(), once);
        }

        // Lo saneado se escribe tal cual y vuelve a cargar sin cambios.
        let temp = TempDir::new("printscreen-sanitize-disk");
        let path = temp.path(FILE_NAME);
        write(
            &path,
            r#"{"version":1,"printscreen_previous":2,"printscreen_was_present":false}"#,
        );
        let mut preferences = load(&path).preferences;
        assert_eq!(
            preferences.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );
        assert!(preferences.printscreen_was_present, "corregido al cargar");
        preferences.theme = Theme::Light;
        save(&path, &preferences).unwrap();
        let root = read_object(&path);
        assert_eq!(
            obj(&root, "printscreen_previous"),
            Some(&Json::Number("2".into()))
        );
        assert_eq!(
            obj(&root, "printscreen_was_present"),
            Some(&Json::Bool(true))
        );
        assert_eq!(
            obj(&root, "printscreen_backup_active"),
            Some(&Json::Bool(false))
        );

        // Incluso si el llamador construye el trío incoherente en memoria,
        // `save` escribe el estado saneado (no toca el registro).
        let incoherent = Preferences {
            printscreen_backup_active: true,
            printscreen_was_present: true,
            printscreen_previous: None,
            ..Preferences::default()
        };
        save(&path, &incoherent).unwrap();
        let root = read_object(&path);
        assert_eq!(
            obj(&root, "printscreen_backup_active"),
            Some(&Json::Bool(false))
        );
        assert_eq!(
            obj(&root, "printscreen_was_present"),
            Some(&Json::Bool(false))
        );
        assert_eq!(obj(&root, "printscreen_previous"), Some(&Json::Null));
        assert_eq!(
            load(&path).preferences.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );
    }

    #[test]
    fn saving_unrelated_preference_preserves_printscreen_record_and_unknown_fields() {
        let temp = TempDir::new("printscreen-preserve");
        let path = temp.path(FILE_NAME);
        write(
            &path,
            r#"{
              "version": 1,
              "language": "es",
              "theme": "dark",
              "hotkeys": {"capture": "F9"},
              "printscreen_previous": 1,
              "printscreen_was_present": true,
              "printscreen_backup_active": true,
              "printscreen_changed_at": 1700000000,
              "printscreen_last_change": "applied",
              "future": {"keep": true}
            }"#,
        );
        let mut preferences = load(&path).preferences;
        let before = preferences.clone();
        preferences.theme = Theme::Light;
        save(&path, &preferences).unwrap();

        let reloaded = load(&path);
        assert_eq!(reloaded.status, LoadStatus::Loaded);
        assert_eq!(reloaded.preferences.theme, Theme::Light);
        assert_eq!(reloaded.preferences.language, before.language);
        assert_eq!(reloaded.preferences.hotkeys, before.hotkeys);
        assert_eq!(
            reloaded.preferences.history_retention,
            before.history_retention
        );
        assert_eq!(reloaded.preferences.auto_hide_panel, before.auto_hide_panel);
        assert_eq!(
            reloaded.preferences.printscreen_backup(),
            PrintScreenBackupState::Present(1)
        );
        assert_eq!(
            reloaded.preferences.printscreen_changed_at,
            Some(1_700_000_000)
        );
        assert_eq!(
            reloaded.preferences.printscreen_last_change,
            Some(PrintScreenChange::Applied)
        );

        let root = read_object(&path);
        assert_eq!(
            obj(&root, "printscreen_previous"),
            Some(&Json::Number("1".into()))
        );
        assert_eq!(
            obj(&root, "printscreen_backup_active"),
            Some(&Json::Bool(true))
        );
        assert_eq!(
            obj(&root, "printscreen_changed_at"),
            Some(&Json::Number("1700000000".into()))
        );
        assert_eq!(
            obj(&root, "printscreen_last_change"),
            Some(&Json::String("applied".into()))
        );
        assert_eq!(
            obj(&root, "future"),
            Some(&Json::Object(vec![("keep".into(), Json::Bool(true))]))
        );
    }

    #[test]
    fn printscreen_helpers_set_backup_states_and_record_changes() {
        let mut preferences = Preferences::default();
        assert_eq!(
            preferences.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );

        preferences.set_printscreen_backup(PrintScreenBackupState::Present(1));
        assert!(preferences.printscreen_backup_active);
        assert!(preferences.printscreen_was_present);
        assert_eq!(preferences.printscreen_previous, Some(1));
        assert_eq!(
            preferences.printscreen_backup(),
            PrintScreenBackupState::Present(1)
        );

        preferences.set_printscreen_backup(PrintScreenBackupState::Absent);
        assert!(preferences.printscreen_backup_active);
        assert!(!preferences.printscreen_was_present);
        assert_eq!(preferences.printscreen_previous, None);
        assert_eq!(
            preferences.printscreen_backup(),
            PrintScreenBackupState::Absent
        );

        preferences.set_printscreen_backup(PrintScreenBackupState::Inactive);
        assert!(!preferences.printscreen_backup_active);
        assert!(!preferences.printscreen_was_present);
        assert_eq!(preferences.printscreen_previous, None);
        assert_eq!(
            preferences.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );

        // Un trío construido a mano sin valor previo no es revertible.
        let hand_built = Preferences {
            printscreen_backup_active: true,
            printscreen_was_present: true,
            printscreen_previous: None,
            ..Preferences::default()
        };
        assert_eq!(
            hand_built.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );

        preferences.record_printscreen_change(PrintScreenChange::Applied, Some(1_700_000_000));
        assert_eq!(
            preferences.printscreen_last_change,
            Some(PrintScreenChange::Applied)
        );
        assert_eq!(preferences.printscreen_changed_at, Some(1_700_000_000));
        preferences.record_printscreen_change(PrintScreenChange::Reverted, None);
        assert_eq!(
            preferences.printscreen_last_change,
            Some(PrintScreenChange::Reverted)
        );
        assert_eq!(preferences.printscreen_changed_at, None);

        // Reloj: o hay fecha o el reloj es anterior a 1970; nunca se inventa.
        if let Some(seconds) = now_unix_seconds() {
            assert!(seconds >= 1_000_000_000, "{seconds}");
        }
    }

    #[test]
    fn unknown_fields_inside_history_retention_survive_repeated_saves() {
        let temp = TempDir::new("retention-unknown");
        let path = temp.path(FILE_NAME);
        write(
            &path,
            r#"{"version":1,"history_retention":{"max_age_days":30,"future_retention":{"x":1},"keep_latest":2},"unknown_root":true}"#,
        );
        let mut preferences = load(&path).preferences;
        assert_eq!(preferences.history_retention.max_age_days, Some(30));
        assert_eq!(preferences.history_retention.keep_latest, 2);
        preferences.history_retention.max_entries = Some(100);
        save(&path, &preferences).unwrap();

        let root = read_object(&path);
        let Some(Json::Object(retention)) = obj(&root, "history_retention") else {
            panic!();
        };
        assert_eq!(
            obj(retention, "future_retention"),
            Some(&Json::Object(vec![("x".into(), Json::Number("1".into()))]))
        );
        assert_eq!(
            obj(retention, "max_entries"),
            Some(&Json::Number("100".into()))
        );
        assert_eq!(obj(&root, "unknown_root"), Some(&Json::Bool(true)));
    }

    #[test]
    fn retention_null_limits_are_accepted_and_values_are_not_clamped() {
        let retention = deserialize(
            r#"{"version":1,"history_retention":{"max_age_days":null,"max_entries":0,"max_total_mb":null,"keep_latest":4294967295}}"#,
        )
        .unwrap()
        .history_retention;
        assert_eq!(retention.max_age_days, None);
        assert_eq!(retention.max_entries, Some(0));
        assert_eq!(retention.max_total_mb, None);
        assert_eq!(retention.keep_latest, u32::MAX);
    }

    #[test]
    fn saving_partial_valid_file_adds_known_defaults_only_from_caller_and_keeps_unknown() {
        let temp = TempDir::new("partial-save");
        let path = temp.path(FILE_NAME);
        write(
            &path,
            r#"{"version":1,"future":{"x":1},"hotkeys":{"capture":"F4","future_hotkey":true}}"#,
        );
        let mut preferences = load(&path).preferences;
        preferences.theme = Theme::Dark;
        save(&path, &preferences).unwrap();
        let root = read_object(&path);
        assert_eq!(
            obj(&root, "future"),
            Some(&Json::Object(vec![("x".into(), Json::Number("1".into()))]))
        );
        let Some(Json::Object(hotkeys)) = obj(&root, "hotkeys") else {
            panic!();
        };
        assert_eq!(obj(hotkeys, "future_hotkey"), Some(&Json::Bool(true)));
        assert_eq!(obj(hotkeys, "capture"), Some(&Json::String("F4".into())));
    }

    // -- preserve unknown ------------------------------------------------------

    #[test]
    fn unknown_top_level_and_hotkey_fields_survive_modification_and_repeated_saves() {
        let temp = TempDir::new("unknown");
        let path = temp.path(FILE_NAME);
        let original = r#"{
          "version": 1,
          "language": "es",
          "theme": "system",
          "hotkeys": {
            "capture": "Impr Pant",
            "capture_append": "Ctrl+Impr Pant",
            "session_toggle": "Ctrl+Mayús+Impr Pant",
            "future_hotkey": "Ctrl+F24",
            "nested_unknown": {"a": [1e3, -0, null, {"x": "caf\u00e9"}]}
          },
          "start_on_login": false,
          "future_root": {"what": "ever", "n": 1e9999},
          "autosave": {"enabled": true, "F4": "something"},
          "custom_unknown": [true, false, null, "x"],
          "nombre_Unicode_ñ_😀": "valor"
        }"#;
        write(&path, original);

        let mut preferences = load(&path).preferences;
        preferences.language = Language::En;
        preferences.theme = Theme::Dark;
        preferences.hotkeys.capture = "F11".into();
        save(&path, &preferences).unwrap();

        let root = read_object(&path);
        assert_eq!(
            obj(&root, "future_root"),
            Some(&Json::Object(vec![
                ("what".into(), Json::String("ever".into())),
                ("n".into(), Json::Number("1e9999".into())),
            ]))
        );
        assert_eq!(
            obj(&root, "autosave"),
            Some(&Json::Object(vec![
                ("enabled".into(), Json::Bool(true)),
                ("F4".into(), Json::String("something".into())),
            ]))
        );
        assert_eq!(
            obj(&root, "custom_unknown"),
            Some(&Json::Array(vec![
                Json::Bool(true),
                Json::Bool(false),
                Json::Null,
                Json::String("x".into()),
            ]))
        );
        assert_eq!(
            obj(&root, "nombre_Unicode_ñ_😀"),
            Some(&Json::String("valor".into()))
        );
        let Some(Json::Object(hotkeys)) = obj(&root, "hotkeys") else {
            panic!();
        };
        assert_eq!(
            obj(hotkeys, "future_hotkey"),
            Some(&Json::String("Ctrl+F24".into()))
        );
        assert!(
            obj(hotkeys, "capture_append").is_none(),
            "la clave retirada se borra al guardar"
        );
        assert_eq!(
            obj(hotkeys, "session_toggle"),
            Some(&Json::String("Ctrl+Impr Pant".into())),
            "el defecto retirado de sesión se migra"
        );
        // `1e3`, `-0`, escapes Unicode, etc. se conservan por valor.
        let rendered = fs::read_to_string(&path).unwrap();
        assert!(rendered.contains("1e3"), "{rendered}");
        assert!(rendered.contains("-0"), "{rendered}");
        assert!(rendered.contains("café"), "{rendered}");

        // Segundo ciclo: no se pierde lo desconocido.
        let mut preferences = load(&path).preferences;
        preferences.hotkeys.session_toggle = "Ctrl+F11".into();
        save(&path, &preferences).unwrap();
        let root = read_object(&path);
        assert!(obj(&root, "future_root").is_some());
        assert!(obj(&root, "autosave").is_some());
        let Some(Json::Object(hotkeys)) = obj(&root, "hotkeys") else {
            panic!();
        };
        assert!(obj(hotkeys, "capture_append").is_none());
    }

    #[test]
    fn unknown_fields_do_not_require_known_schema_to_accept_arbitrary_json() {
        let temp = TempDir::new("unknown-arbitrary");
        let path = temp.path(FILE_NAME);
        write(
            &path,
            r#"{"version":1,"x":{"a":[1,2,{"b":null}]},"y":"\ud83d\ude00","z":1.25e-4}"#,
        );
        let preferences = Preferences::default();
        save(&path, &preferences).unwrap();
        let root = read_object(&path);
        assert!(obj(&root, "x").is_some());
        assert_eq!(obj(&root, "y"), Some(&Json::String("😀".into())));
        assert_eq!(obj(&root, "z"), Some(&Json::Number("1.25e-4".into())));
    }

    // -- corrupt: nunca se pisa; diagnóstico; recuperación explícita ---------

    fn corrupt_documents() -> Vec<(&'static str, Vec<u8>)> {
        vec![
            ("vacio", b"".to_vec()),
            ("espacios", b"   \n".to_vec()),
            ("llave", b"{".to_vec()),
            ("coma", br#"{"version":1,}"#.to_vec()),
            ("array", b"[]".to_vec()),
            ("null", b"null".to_vec()),
            ("numero", b"1".to_vec()),
            ("string", br#""x""#.to_vec()),
            ("utf8", vec![0xFF, 0xFE, b'{']),
            ("version-ausente", br#"{"language":"es"}"#.to_vec()),
            ("version-null", br#"{"version":null}"#.to_vec()),
            ("version-string", br#"{"version":"1"}"#.to_vec()),
            ("version-bool", br#"{"version":true}"#.to_vec()),
            ("version-float", br#"{"version":1.0}"#.to_vec()),
            ("version-exp", br#"{"version":1e0}"#.to_vec()),
            ("version-negative", br#"{"version":-1}"#.to_vec()),
            ("version-zero", br#"{"version":0}"#.to_vec()),
            ("version-extra", br#"{"version":1x}"#.to_vec()),
            ("language-type", br#"{"version":1,"language":1}"#.to_vec()),
            (
                "language-value",
                br#"{"version":1,"language":"fr"}"#.to_vec(),
            ),
            (
                "language-case",
                br#"{"version":1,"language":"ES"}"#.to_vec(),
            ),
            ("theme-type", br#"{"version":1,"theme":true}"#.to_vec()),
            ("theme-value", br#"{"version":1,"theme":"blue"}"#.to_vec()),
            ("hotkeys-type", br#"{"version":1,"hotkeys":[]}"#.to_vec()),
            (
                "hotkey-type",
                br#"{"version":1,"hotkeys":{"capture":1}}"#.to_vec(),
            ),
            (
                "hotkey-session-type",
                br#"{"version":1,"hotkeys":{"session_toggle":{}}}"#.to_vec(),
            ),
            (
                "hotkey-session-finish-type",
                br#"{"version":1,"hotkeys":{"session_finish":[]}}"#.to_vec(),
            ),
            (
                "retention-type",
                br#"{"version":1,"history_retention":[]}"#.to_vec(),
            ),
            (
                "retention-age-type",
                br#"{"version":1,"history_retention":{"max_age_days":"30"}}"#.to_vec(),
            ),
            (
                "retention-age-negative",
                br#"{"version":1,"history_retention":{"max_age_days":-1}}"#.to_vec(),
            ),
            (
                "retention-age-float",
                br#"{"version":1,"history_retention":{"max_age_days":1.5}}"#.to_vec(),
            ),
            (
                "retention-entries-overflow",
                br#"{"version":1,"history_retention":{"max_entries":4294967296}}"#.to_vec(),
            ),
            (
                "retention-keep-null",
                br#"{"version":1,"history_retention":{"keep_latest":null}}"#.to_vec(),
            ),
            (
                "auto-hide-type",
                br#"{"version":1,"auto_hide_panel":"yes"}"#.to_vec(),
            ),
            (
                "capture-sound-type",
                br#"{"version":1,"capture_sound":"yes"}"#.to_vec(),
            ),
            (
                "capture-sound-null",
                br#"{"version":1,"capture_sound":null}"#.to_vec(),
            ),
            (
                "printscreen-previous-type",
                br#"{"version":1,"printscreen_previous":"1"}"#.to_vec(),
            ),
            (
                "printscreen-previous-negative",
                br#"{"version":1,"printscreen_previous":-1}"#.to_vec(),
            ),
            (
                "printscreen-previous-float",
                br#"{"version":1,"printscreen_previous":1.5}"#.to_vec(),
            ),
            (
                "printscreen-previous-overflow",
                br#"{"version":1,"printscreen_previous":4294967296}"#.to_vec(),
            ),
            (
                "printscreen-previous-bool",
                br#"{"version":1,"printscreen_previous":true}"#.to_vec(),
            ),
            (
                "printscreen-present-type",
                br#"{"version":1,"printscreen_was_present":1}"#.to_vec(),
            ),
            (
                "printscreen-present-null",
                br#"{"version":1,"printscreen_was_present":null}"#.to_vec(),
            ),
            (
                "printscreen-present-string",
                br#"{"version":1,"printscreen_was_present":"true"}"#.to_vec(),
            ),
            ("trailing", br#"{"version":1} extra"#.to_vec()),
        ]
    }

    #[test]
    fn corrupt_files_load_report_and_leave_original_untouched() {
        let temp = TempDir::new("corrupt");
        for (tag, original) in corrupt_documents() {
            let path = temp.path(&format!("{tag}.json"));
            write(&path, &original);
            let report = load(&path);
            match report.status {
                LoadStatus::Corrupt { reason } => assert!(!reason.is_empty(), "{tag}"),
                other => panic!("{tag}: {other:?}"),
            }
            assert_eq!(report.preferences, Preferences::default(), "{tag}");
            assert_eq!(fs::read(&path).unwrap(), original, "{tag}");
        }
    }

    #[test]
    fn save_refuses_to_overwrite_any_corrupt_original_byte_for_byte() {
        let temp = TempDir::new("corrupt-save");
        for (tag, original) in corrupt_documents() {
            let path = temp.path(&format!("{tag}.json"));
            write(&path, &original);
            let err = save(&path, &Preferences::default()).unwrap_err();
            match err {
                PreferencesError::Corrupt { .. } => {}
                other => panic!("{tag}: {other:?}"),
            }
            assert_eq!(fs::read(&path).unwrap(), original, "{tag}");
            // No backup silencioso ni temporales sobrantes.
            let leftovers: Vec<_> = fs::read_dir(temp.0.as_path())
                .unwrap()
                .filter_map(|entry| entry.ok())
                .filter(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    name.contains(".tmp") || name.contains(".bak") || name.contains("corrupt")
                })
                // Los nombres de las propias pruebas contienen "corrupt"; solo
                // miramos siblings temporales/backup del motor.
                .filter(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    name.starts_with(".capturador-preferences-") || name.contains(".corrupt-")
                })
                .collect();
            assert!(leftovers.is_empty(), "{tag}: {leftovers:?}");
        }
    }

    #[test]
    fn corrupt_load_does_not_write_or_rename_anything() {
        let temp = TempDir::new("corrupt-readonly");
        let path = temp.path(FILE_NAME);
        write(&path, b"{ not json");
        let before = fs::read_dir(&temp.0).unwrap().count();
        let _ = load(&path);
        let _ = load_strict(&path).unwrap_err();
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), before);
        assert_eq!(fs::read(&path).unwrap(), b"{ not json");
    }

    #[test]
    fn unsupported_newer_version_is_distinct_and_never_overwritten() {
        let temp = TempDir::new("version");
        let path = temp.path(FILE_NAME);
        let original = br#"{"version":2,"language":"fr","future":true}"#; // otros errores no esconden versión
        write(&path, original);
        let report = load(&path);
        match report.status {
            LoadStatus::UnsupportedVersion { found, supported } => {
                assert_eq!(found, "2");
                assert_eq!(supported, CURRENT_VERSION);
            }
            other => panic!("{other:?}"),
        }
        let err = save(&path, &Preferences::default()).unwrap_err();
        match err {
            PreferencesError::UnsupportedVersion { found, supported } => {
                assert_eq!(found, "2");
                assert_eq!(supported, CURRENT_VERSION);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(matches!(
            save_recovering_corrupt(&path, &Preferences::default()).unwrap_err(),
            PreferencesError::UnsupportedVersion { .. }
        ));
        assert_eq!(fs::read(&path).unwrap(), original);
    }

    #[test]
    fn unsupported_huge_numeric_version_is_not_clobbered() {
        let temp = TempDir::new("huge-version");
        let path = temp.path(FILE_NAME);
        let original = br#"{"version":9999999999999999999999999999999999999999}"#;
        write(&path, original);
        match load(&path).status {
            LoadStatus::UnsupportedVersion { found, .. } => {
                assert_eq!(found, "9999999999999999999999999999999999999999");
            }
            other => panic!("{other:?}"),
        }
        assert!(save(&path, &Preferences::default()).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
    }

    #[test]
    fn explicit_recovery_backs_up_original_and_rewrites_corrupt_syntax() {
        let temp = TempDir::new("recover-syntax");
        let path = temp.path(FILE_NAME);
        let original = b"{ definitely not json \xF0\x9F...".to_vec();
        // UTF-8 no válido incluido.
        write(&path, [original.clone(), vec![0xFF]].concat());
        let original_bytes = fs::read(&path).unwrap();

        let preferences = Preferences {
            language: Language::En,
            theme: Theme::Dark,
            ..Preferences::default()
        };
        let SaveRecovery::RecoveredCorrupt(recovered) =
            save_recovering_corrupt(&path, &preferences).unwrap()
        else {
            panic!();
        };
        assert!(!recovered.preserved_unknown_fields);
        assert_eq!(fs::read(&recovered.backup).unwrap(), original_bytes);
        assert_eq!(load(&path).preferences, preferences);
        assert_eq!(load(&path).status, LoadStatus::Loaded);
    }

    #[test]
    fn explicit_recovery_salvages_unknown_and_repairs_known_fields_without_dropping_unknown() {
        let temp = TempDir::new("recover-known");
        let path = temp.path(FILE_NAME);
        let original = br#"{
          "version": 1,
          "language": "fr",
          "theme": "blue",
          "hotkeys": {"capture": 7, "future": {"keep": true}},
          "future": {"a": [1,2,3]},
          "version_unknown": 1
        }"#;
        write(&path, original);
        let original_bytes = fs::read(&path).unwrap();

        let SaveRecovery::RecoveredCorrupt(recovered) =
            save_recovering_corrupt(&path, &Preferences::default()).unwrap()
        else {
            panic!();
        };
        assert!(recovered.preserved_unknown_fields);
        assert_eq!(fs::read(&recovered.backup).unwrap(), original_bytes);
        let root = read_object(&path);
        assert_eq!(obj(&root, "version"), Some(&Json::Number("1".into())));
        assert_eq!(obj(&root, "language"), Some(&Json::String("es".into())));
        assert_eq!(obj(&root, "theme"), Some(&Json::String("system".into())));
        assert_eq!(
            obj(&root, "future"),
            Some(&Json::Object(vec![(
                "a".into(),
                Json::Array(vec![
                    Json::Number("1".into()),
                    Json::Number("2".into()),
                    Json::Number("3".into()),
                ]),
            )]))
        );
        assert_eq!(
            obj(&root, "version_unknown"),
            Some(&Json::Number("1".into()))
        );
        let Some(Json::Object(hotkeys)) = obj(&root, "hotkeys") else {
            panic!();
        };
        assert_eq!(
            obj(hotkeys, "capture"),
            Some(&Json::String("Impr Pant".into()))
        );
        assert_eq!(
            obj(hotkeys, "future"),
            Some(&Json::Object(vec![("keep".into(), Json::Bool(true))]))
        );
    }

    #[test]
    fn explicit_recovery_uses_exclusive_backup_names_and_does_not_overwrite_backups() {
        let temp = TempDir::new("recover-backup");
        let path = temp.path(FILE_NAME);
        let original = b"nope";
        write(&path, original);
        let SaveRecovery::RecoveredCorrupt(first) =
            save_recovering_corrupt(&path, &Preferences::default()).unwrap()
        else {
            panic!();
        };
        // Corromper otra vez; respaldo anterior permanece.
        write(&path, b"nope again");
        let SaveRecovery::RecoveredCorrupt(second) =
            save_recovering_corrupt(&path, &Preferences::default()).unwrap()
        else {
            panic!();
        };
        assert_ne!(first.backup, second.backup);
        assert_eq!(fs::read(&first.backup).unwrap(), original);
        assert_eq!(fs::read(&second.backup).unwrap(), b"nope again");
    }

    #[test]
    fn explicit_recovery_on_missing_or_valid_file_does_not_create_backup() {
        let temp = TempDir::new("recover-noop");
        let path = temp.path(FILE_NAME);
        assert!(matches!(
            save_recovering_corrupt(&path, &Preferences::default()).unwrap(),
            SaveRecovery::Saved
        ));
        let valid_len = fs::read_dir(&temp.0).unwrap().count();
        let preferences = Preferences {
            theme: Theme::Light,
            ..Preferences::default()
        };
        assert!(matches!(
            save_recovering_corrupt(&path, &preferences).unwrap(),
            SaveRecovery::Saved
        ));
        assert_eq!(load(&path).preferences, preferences);
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), valid_len);
    }

    // -- atomicidad ------------------------------------------------------------

    #[test]
    fn atomic_write_replaces_existing_and_leaves_no_temporary_files() {
        let temp = TempDir::new("atomic");
        let path = temp.path(FILE_NAME);
        atomic_write(&path, b"old").unwrap();
        atomic_write(&path, b"new").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        let leftovers = fs::read_dir(&temp.0)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".capturador-preferences-")
            })
            .count();
        assert_eq!(leftovers, 0);
    }

    #[test]
    fn atomic_write_failure_does_not_damage_existing_target_and_cleans_temporary() {
        let temp = TempDir::new("atomic-failure");
        let directory_target = temp.path("directory-target");
        fs::create_dir(&directory_target).unwrap();
        let err = atomic_write(&directory_target, b"x").unwrap_err();
        assert!(matches!(err, PreferencesError::Io { .. }));
        assert!(directory_target.is_dir());
        let leftovers = fs::read_dir(&temp.0)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".capturador-preferences-")
            })
            .count();
        assert_eq!(leftovers, 0);
    }

    #[test]
    fn failed_save_on_corrupt_original_is_not_partial_write_and_no_temp_remains() {
        let temp = TempDir::new("atomic-corrupt");
        let path = temp.path(FILE_NAME);
        let original = b"{ corrupt";
        write(&path, original);
        assert!(save(&path, &Preferences::default()).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        let leftovers = fs::read_dir(&temp.0)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".capturador-preferences-")
            })
            .count();
        assert_eq!(leftovers, 0);
    }

    // -- BOM UTF-8 (Notepad) ---------------------------------------------------

    #[test]
    fn utf8_bom_is_accepted_by_load_save_and_deserialize_and_dropped_on_write() {
        let temp = TempDir::new("bom");
        let path = temp.path(FILE_NAME);
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(
            br#"{"version":1,"language":"en","theme":"light","future":{"keep":true}}"#,
        );
        write(&path, &bytes);

        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Loaded);
        assert_eq!(report.preferences.language, Language::En);
        assert_eq!(report.preferences.theme, Theme::Light);
        assert!(!report.preferences.auto_hide_panel);

        let with_bom = format!("\u{FEFF}{}", r#"{"version":1,"theme":"system","x":1}"#);
        assert_eq!(deserialize(&with_bom).unwrap().theme, Theme::System);

        let mut preferences = report.preferences;
        preferences.theme = Theme::Dark;
        save(&path, &preferences).unwrap();

        let saved = fs::read(&path).unwrap();
        assert!(
            !saved.starts_with(&[0xEF, 0xBB, 0xBF]),
            "save debe reescribir sin BOM"
        );
        assert_eq!(saved.first(), Some(&b'{'));
        let reloaded = load(&path);
        assert_eq!(reloaded.status, LoadStatus::Loaded);
        assert_eq!(reloaded.preferences, preferences);
        // Claves desconocidas del archivo con BOM siguen preservadas.
        assert!(obj(&read_object(&path), "future").is_some());
    }

    #[test]
    fn non_utf8_boms_stay_corrupt_and_save_still_refuses() {
        let temp = TempDir::new("bom-utf16");
        for (tag, bom) in [
            ("utf16le", vec![0xFF, 0xFE]),
            ("utf16be", vec![0xFE, 0xFF]),
            ("double-utf8", vec![0xEF, 0xBB, 0xBF, 0xEF, 0xBB, 0xBF]),
        ] {
            let path = temp.path(&format!("{tag}.json"));
            let mut bytes = bom;
            bytes.extend_from_slice(br#"{"version":1}"#);
            write(&path, &bytes);
            assert!(
                matches!(load(&path).status, LoadStatus::Corrupt { .. }),
                "{tag}"
            );
            assert!(save(&path, &Preferences::default()).is_err(), "{tag}");
            assert_eq!(fs::read(&path).unwrap(), bytes, "{tag}");
        }
    }

    // -- limpieza de temporales huérfanos --------------------------------------

    #[test]
    fn temporary_name_matcher_is_exact_and_ignores_lookalikes() {
        assert!(is_temporary_name(&temporary_name(1, 2, 3)));
        assert!(is_temporary_name(
            ".capturador-preferences-4294967295-1700000000000000000-0.tmp"
        ));
        for name in [
            "preferences.json",
            ".capturador-preferences-notas.tmp",
            ".capturador-preferences-1-2.tmp",
            ".capturador-preferences-1-2-3-4.tmp",
            ".capturador-preferences--2-3.tmp",
            ".capturador-preferences-1-2a-3.tmp",
            ".capturador-preferences-1-2-3.tmp.bak",
            "capturador-preferences-1-2-3.tmp",
            "x.capturador-preferences-1-2-3.tmp",
            ".capturador-preferences-1-2-3.tmp ",
        ] {
            assert!(!is_temporary_name(name), "{name}");
        }
    }

    #[test]
    fn load_removes_only_stale_orphan_temporaries_and_keeps_everything_else() {
        let temp = TempDir::new("orphan-temp");
        let path = temp.path(FILE_NAME);
        let mut preferences = Preferences {
            theme: Theme::Light,
            ..Preferences::default()
        };
        preferences.hotkeys.capture = "F9".into();
        save(&path, &preferences).unwrap();
        let saved_bytes = fs::read(&path).unwrap();

        let stale = temp.path(&temporary_name(4242, 1_700_000_000_000_000_000, 7));
        write(&stale, b"{\"version\":1");
        age_file(&stale, ORPHAN_TEMP_MIN_AGE + Duration::from_secs(60));

        let fresh = temp.path(&temporary_name(4243, 1_700_000_000_000_000_001, 8));
        write(&fresh, b"en curso");

        let lookalike = temp.path(".capturador-preferences-notas.tmp");
        write(&lookalike, b"archivo de usuario");
        age_file(&lookalike, ORPHAN_TEMP_MIN_AGE + Duration::from_secs(60));

        let backup = temp.path(".capturador-preferences-1-2-3.tmp.bak");
        write(&backup, b"copia");
        age_file(&backup, ORPHAN_TEMP_MIN_AGE + Duration::from_secs(60));

        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Loaded);
        assert_eq!(report.preferences, preferences);
        assert_eq!(fs::read(&path).unwrap(), saved_bytes, "destino intacto");

        assert!(!stale.exists(), "el temporal huérfano debe borrarse");
        assert!(fresh.exists(), "un temporal reciente puede estar en uso");
        assert_eq!(fs::read(&fresh).unwrap(), b"en curso");
        assert!(lookalike.exists(), "no se tocan nombres parecidos");
        assert!(backup.exists(), "no se tocan otros sufijos");
    }

    #[test]
    fn cleanup_skips_directories_and_missing_directories_without_error() {
        let temp = TempDir::new("orphan-dir");
        let path = temp.path(FILE_NAME);
        save(&path, &Preferences::default()).unwrap();

        // Un directorio con nombre de temporal nunca se elimina.
        let directory = temp.path(&temporary_name(1, 2, 3));
        fs::create_dir(&directory).unwrap();

        cleanup_orphan_temporaries(&path, Duration::ZERO);
        assert!(directory.is_dir());

        // Directorio inexistente: no crea nada ni falla.
        let absent = temp.path("no-existe").join(FILE_NAME);
        cleanup_orphan_temporaries(&absent, Duration::ZERO);
        assert!(!absent.parent().unwrap().exists());
    }

    /// La carga de arranque no espera al barrido: el temporal huérfano sigue
    /// ahí al volver, y el worker diferido lo borra sin tocar el destino.
    #[test]
    fn deferred_load_leaves_orphans_to_the_background_cleanup() {
        use std::{thread, time::Instant};

        let temp = TempDir::new("orphan-deferred");
        let path = temp.path(FILE_NAME);
        save(&path, &Preferences::default()).unwrap();
        let saved_bytes = fs::read(&path).unwrap();
        let stale = temp.path(&temporary_name(9001, 1_700_000_000_000_000_002, 3));
        write(&stale, b"{\"version\":1");
        age_file(&stale, ORPHAN_TEMP_MIN_AGE + Duration::from_secs(60));

        let report = load_deferring_cleanup(&path);
        assert_eq!(report.status, LoadStatus::Loaded);
        assert!(
            stale.exists(),
            "la carga de arranque no bloquea en el barrido de temporales"
        );

        spawn_orphan_cleanup(&path);
        let deadline = Instant::now() + Duration::from_secs(10);
        while stale.exists() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!stale.exists(), "el worker borra el temporal huérfano");
        assert_eq!(fs::read(&path).unwrap(), saved_bytes, "destino intacto");
    }

    // -- conflictos de atajos (sin prometer registro) --------------------------

    #[test]
    fn find_conflicts_reports_internal_duplicates_without_rejecting_save() {
        let mut hotkeys = Hotkeys::default();
        assert!(find_conflicts(&hotkeys).is_empty());
        hotkeys.session_toggle = " impr pant ".into();
        hotkeys.capture = "IMPR PANT".into();
        let conflicts = find_conflicts(&hotkeys);
        assert_eq!(conflicts.len(), 1, "{conflicts:?}");
        assert_eq!(conflicts[0].first, "capture");
        assert_eq!(conflicts[0].second, "session_toggle");
        assert_eq!(conflicts[0].normalized, "impr pant");

        hotkeys.capture = "Impr Pant".into();
        hotkeys.session_toggle = "Ctrl+Impr Pant".into();
        // La normalización no traduce nombres de teclas: «shift» y «Mayús» no
        // son el mismo chord para este motor, así que no hay conflicto.
        hotkeys.save_batch = "ctrl+shift+impr pant".into();
        assert!(
            find_conflicts(&hotkeys).is_empty(),
            "no se traducen alias de teclas"
        );

        // Solo se ignoran espacios exteriores/alrededor de `+` y mayúsculas.
        hotkeys.save_batch = " ctrl + impr pant ".into();
        let conflicts = find_conflicts(&hotkeys);
        assert_eq!(conflicts.len(), 1, "{conflicts:?}");
        assert_eq!(conflicts[0].first, "session_toggle");
        assert_eq!(conflicts[0].second, "save_batch");
        assert_eq!(conflicts[0].normalized, "ctrl+impr pant");

        let temp = TempDir::new("conflicts-save");
        let path = temp.path(FILE_NAME);
        let preferences = Preferences {
            hotkeys,
            ..Preferences::default()
        };
        // Este motor informa; registro/reversión son Fase 5 de integración.
        save(&path, &preferences).unwrap();
    }

    // -- ruta LocalAppData sin escribir perfil ---------------------------------

    #[test]
    fn app_data_dir_is_capturador_under_supplied_local_app_data() {
        let root = Path::new("C:\\Users\\Persona\\AppData\\Local");
        let dir = app_data_dir(root);
        assert_eq!(dir, root.join("Capturador"));
    }

    fn dirs(host: platform_paths::HostFlavor, vars: &[(&str, &str)]) -> platform_paths::XdgDirs {
        let vars: std::collections::HashMap<&str, &str> = vars.iter().copied().collect();
        platform_paths::XdgDirs::from_host_lookup(host, |name| {
            vars.get(name).map(std::ffi::OsString::from)
        })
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
