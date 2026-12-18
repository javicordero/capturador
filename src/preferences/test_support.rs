//! Utilidades compartidas por las pruebas inline de los submódulos.
//!
//! Directorios temporales bajo el `%TEMP%` de la prueba, escritura/lectura de
//! archivos y documentos corruptos de ejemplo. Solo se compila bajo
//! `#[cfg(test)]`; nunca toca el perfil real del usuario.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crate::platform as platform_paths;
use crate::preferences::json::{Json, JsonObject, obj_get};

// -- utilidades temporales: nunca perfil real; `%TEMP%/opencode`. ---------

static TEMP_SERIAL: AtomicU64 = AtomicU64::new(0);

pub(super) struct TempDir(pub(super) PathBuf);

impl TempDir {
    pub(super) fn new(tag: &str) -> Self {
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

    pub(super) fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) fn write(path: &Path, contents: impl AsRef<[u8]>) {
    fs::write(path, contents).unwrap();
}

/// Retrasa la última modificación para simular un temporal abandonado.
pub(super) fn age_file(path: &Path, age: Duration) {
    let file = fs::OpenOptions::new().write(true).open(path).unwrap();
    let when = SystemTime::now().checked_sub(age).unwrap();
    file.set_modified(when).unwrap();
}

pub(super) fn read_json(path: &Path) -> Json {
    let text = fs::read_to_string(path).unwrap();
    Json::parse(&text).unwrap()
}

pub(super) fn read_object(path: &Path) -> JsonObject {
    match read_json(path) {
        Json::Object(object) => object,
        other => panic!("raíz no objeto: {other:?}"),
    }
}

pub(super) fn obj<'a>(object: &'a JsonObject, key: &str) -> Option<&'a Json> {
    obj_get(object, key)
}

// -- corrupt: nunca se pisa; diagnóstico; recuperación explícita ---------

pub(super) fn corrupt_documents() -> Vec<(&'static str, Vec<u8>)> {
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

pub(super) fn dirs(
    host: platform_paths::HostFlavor,
    vars: &[(&str, &str)],
) -> platform_paths::XdgDirs {
    let vars: std::collections::HashMap<&str, &str> = vars.iter().copied().collect();
    platform_paths::XdgDirs::from_host_lookup(host, |name| {
        vars.get(name).map(std::ffi::OsString::from)
    })
}
