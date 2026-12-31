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
//! | `keep_hdr_original` | bool            | `false`                        | Guardar junto al PNG el original HDR (`.jxr`); solo Windows. |
//! | `printscreen_previous` | entero o `null` | `null`                 | DWORD previo de `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled`; **solo se persiste** (este motor no lee ni escribe el registro). |
//! | `printscreen_was_present` | bool           | `false`                        | `true` si el valor existía antes del cambio; `false` = no existía, así que revertir equivaldría a borrarlo. |
//! | `printscreen_backup_active` | bool         | `false`                        | `true` solo mientras hay un cambio pendiente de revertir. Un trío inactivo con `printscreen_previous` se conserva pero **no** se reactiva al cargar. |
//! | `printscreen_written_value` | entero o `null` | `null`                   | Valor exacto que escribió Capturador (hoy `0`); prueba de propiedad para decidir si se puede restaurar. `null` con respaldo activo se interpreta como `0`. |
//! | `printscreen_origin` | `"installer"` / `"app-startup"` / `"app-settings"` / `"legacy-installer"` / `"legacy-preferences"` o `null` | `null` | Quién creó el respaldo; solo informativo, nunca decide la restauración. Un valor desconocido se interpreta como `null`. |
//! | `printscreen_changed_at` | entero o `null` | `null`                 | Segundos desde la época UNIX (UTC) del último cambio aplicado o revertido; informativo, sin rutas ni secretos. |
//! | `printscreen_last_change` | `"applied"` / `"reverted"` o `null` | `null` | Última acción registrada sobre Impr Pant, para que Ajustes muestre qué se cambió. |
//!
//! Los campos nuevos (`history_retention`, `auto_hide_panel`, `capture_sound`,
//! `keep_hdr_original`,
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
//!
//! # Estructura del módulo
//!
//! Esta fachada reexporta la API pública y divide la implementación por
//! responsabilidad en `src/preferences/`:
//!
//! - `defaults`: constantes y valores por defecto, claves conocidas/retiradas.
//! - `model`: tipos del modelo (`Preferences`, `Language`, `Theme`...).
//! - `normalize`: normalización de atajos, conflictos y saneado de Impr Pant.
//! - `error`: errores e informes de carga/guardado/recuperación.
//! - `json`: documento JSON propio (parser y renderizador).
//! - `schema`: fusión/extracción entre el documento y el modelo.
//! - `store`: carga, guardado atómico, temporales y recuperación.
//! - `system`: rutas por usuario e idioma del sistema/instalador.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "accesores y ayudas de preferencias ejercitados por las pruebas; el binario usa un subconjunto"
    )
)]

mod defaults;
mod error;
mod json;
mod model;
mod normalize;
mod schema;
mod store;
mod system;

#[cfg(test)]
mod test_support;

#[allow(unused_imports)]
pub use defaults::{
    CURRENT_VERSION, DEFAULT_HOTKEY_CAPTURE, DEFAULT_HOTKEY_CAPTURE_FALLBACK,
    DEFAULT_HOTKEY_SAVE_BATCH, DEFAULT_HOTKEY_SESSION_FINISH, DEFAULT_HOTKEY_SESSION_TOGGLE,
};
#[allow(unused_imports)]
pub use error::{LoadReport, LoadStatus, PreferencesError, RecoveredCorrupt, SaveRecovery};
#[allow(unused_imports)]
pub use model::{
    HistoryRetention, Hotkeys, Language, Preferences, PrintScreenBackupState, PrintScreenChange,
    PrintScreenOrigin, Theme, now_unix_seconds,
};
#[allow(unused_imports)]
pub use normalize::{HotkeyConflict, find_conflicts};
#[allow(unused_imports)]
pub use store::{
    deserialize, load, load_deferring_cleanup, load_strict, load_strict_with_defaults,
    load_with_defaults, load_with_languages, load_with_system_language, save,
    save_recovering_corrupt, serialize, spawn_orphan_cleanup,
};
#[allow(unused_imports)]
pub use system::{
    APP_DIR_NAME, FILE_NAME, INSTALLER_LANGUAGE_SUBKEY, INSTALLER_LANGUAGE_VALUE, app_data_dir,
    app_data_root, default_path, installer_ui_language, system_ui_language, user_config_dir,
};
