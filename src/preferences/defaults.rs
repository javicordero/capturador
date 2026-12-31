//! Valores por defecto y nombres de claves del esquema de preferencias.
//!
//! Reúne las constantes compartidas por el modelo y el documento JSON: los
//! atajos por defecto, las claves conocidas/retiradas (raíz, `hotkeys` y
//! `history_retention`) y la versión del esquema. No contiene lógica.

/// Versión del esquema escrita por este motor.
pub const CURRENT_VERSION: u32 = 1;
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
pub(super) const LEGACY_HOTKEY_SESSION_TOGGLE: &str = "Ctrl+Mayús+Impr Pant";
/// Alternativa si el nuevo defecto de sesión choca con otro atajo al migrar.
pub(super) const FALLBACK_HOTKEY_SESSION_TOGGLE: &str = "Ctrl+Alt+Impr Pant";
/// Segunda alternativa si también choca la primera.
pub(super) const SECOND_FALLBACK_HOTKEY_SESSION_TOGGLE: &str = "Ctrl+Alt+Mayús+Impr Pant";
/// Valor por defecto del atajo global de guardado.
pub const DEFAULT_HOTKEY_SAVE_BATCH: &str = "Ctrl+Mayús+S";
/// Claves de la raíz que el motor reconoce, incluidas las **retiradas**
/// (`start_on_login`, `autosave_template`, `autosave_folder`): se reconocen
/// para no señalarlas como ajenas al recuperar un archivo corrupto y se
/// eliminan al guardar (ver [`RETIRED_ROOT_KEYS`] y `merge_known`).
pub(super) const KNOWN_ROOT_KEYS: [&str; 18] = [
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
    "keep_hdr_original",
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
pub(super) const RETIRED_ROOT_KEYS: [&str; 3] =
    ["start_on_login", "autosave_template", "autosave_folder"];
pub(super) const KNOWN_HOTKEY_KEYS: [&str; 6] = [
    "capture",
    "capture_fallback",
    "capture_append",
    "session_toggle",
    "session_finish",
    "save_batch",
];
/// Claves retiradas dentro de `hotkeys`: se toleran al cargar y se eliminan al
/// guardar (ver la documentación del módulo).
pub(super) const RETIRED_HOTKEY_KEYS: [&str; 1] = ["capture_append"];
pub(super) const KNOWN_RETENTION_KEYS: [&str; 4] =
    ["max_age_days", "max_entries", "max_total_mb", "keep_latest"];
