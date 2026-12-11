//! Persistencia: carga, guardado atómico y recuperación de archivos.
//!
//! `save` funde sobre el documento existente, escribe un temporal con
//! `create_new` + `flush` + `sync_all` y renombra; un fallo deja el original
//! intacto. `load` nunca repara ni escribe el archivo de preferencias (solo
//! barre temporales huérfanos del propio motor). La recuperación de corruptos
//! es explícita mediante `save_recovering_corrupt`.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crate::preferences::error::{
    LoadReport, LoadStatus, PreferencesError, RecoveredCorrupt, SaveRecovery, problem_to_error,
};
use crate::preferences::json::{Json, Problem, render_json};
use crate::preferences::model::{Language, Preferences};
use crate::preferences::schema::{
    has_unknown_fields, merge_known, read_valid_root, read_valid_root_with_defaults, salvage_object,
};
use crate::preferences::system::{FILE_NAME, installer_ui_language, system_ui_language};

/// Prefijo de los temporales de [`save`] dentro del directorio del destino.
const TEMPORARY_PREFIX: &str = ".capturador-preferences-";
/// Sufijo de los temporales de [`save`].
const TEMPORARY_SUFFIX: &str = ".tmp";
/// Grupos numéricos (`pid`, `nanos`, `serial`) que separa `-` en el nombre.
const TEMPORARY_FIELDS: usize = 3;
/// Edad mínima para que un temporal se considere huérfano en la limpieza.
const ORPHAN_TEMP_MIN_AGE: Duration = Duration::from_secs(60 * 60);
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
fn utf8(bytes: Vec<u8>) -> Result<String, Problem> {
    String::from_utf8(bytes).map_err(|_| Problem::Corrupt("UTF-8 no válido".into()))
}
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::defaults::*;
    use crate::preferences::model::*;
    use crate::preferences::error::*;
    use crate::preferences::json::*;
    use crate::preferences::system::*;
    use crate::preferences::test_support::*;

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
}
