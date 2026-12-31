//! Esquema del documento: fusión y extracción de los campos conocidos.
//!
//! `merge_known` escribe el modelo sobre el JSON conservando claves ajenas y
//! eliminando las retiradas; `extract_known_with_defaults` valida `version`,
//! tipos y valores y devuelve el modelo. También detecta claves desconocidas
//! para la recuperación explícita de archivos corruptos.

use crate::preferences::defaults::{
    CURRENT_VERSION, DEFAULT_HOTKEY_CAPTURE, DEFAULT_HOTKEY_CAPTURE_FALLBACK,
    DEFAULT_HOTKEY_SAVE_BATCH, DEFAULT_HOTKEY_SESSION_FINISH, DEFAULT_HOTKEY_SESSION_TOGGLE,
    KNOWN_HOTKEY_KEYS, KNOWN_RETENTION_KEYS, KNOWN_ROOT_KEYS, RETIRED_HOTKEY_KEYS,
    RETIRED_ROOT_KEYS,
};
use crate::preferences::json::{Json, JsonObject, Problem, obj_get, obj_set};
use crate::preferences::model::{
    HistoryRetention, Hotkeys, Language, Preferences, PrintScreenChange, PrintScreenOrigin, Theme,
};
use crate::preferences::normalize::migrate_session_toggle;

pub(super) fn merge_known(root: &mut JsonObject, preferences: &Preferences) {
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
        "keep_hdr_original",
        Json::Bool(preferences.keep_hdr_original),
    );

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

/// Como `extract_known_with_defaults`, con valores de partida inyectables: un campo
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
    let keep_hdr_original = read_bool(root, "keep_hdr_original", false, "keep_hdr_original")?;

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
        keep_hdr_original,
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

pub(super) fn read_valid_root(text: &str) -> Result<(JsonObject, Preferences), Problem> {
    read_valid_root_with_defaults(text, &Preferences::default())
}

pub(super) fn read_valid_root_with_defaults(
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

pub(super) fn salvage_object(text: &str) -> Option<JsonObject> {
    match Json::parse(text).ok()? {
        Json::Object(root) => Some(root),
        _ => None,
    }
}

pub(super) fn has_unknown_fields(root: &JsonObject) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::error::*;
    use crate::preferences::json::*;
    use crate::preferences::model::*;
    use crate::preferences::store::*;
    use crate::preferences::system::*;
    use crate::preferences::test_support::*;
    use std::fs;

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
    fn hdr_original_defaults_off_for_old_files_and_roundtrips() {
        let old = deserialize(r#"{"version":1,"language":"en"}"#).unwrap();
        assert!(!old.keep_hdr_original);
        let preferences = Preferences {
            keep_hdr_original: true,
            ..Preferences::default()
        };
        assert_eq!(deserialize(&serialize(&preferences)).unwrap(), preferences);
        assert!(
            !preferences
                .reset_user_defaults_preserving_printscreen()
                .keep_hdr_original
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
            keep_hdr_original: true,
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
}
