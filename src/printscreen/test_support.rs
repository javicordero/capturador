//! Ayudantes compartidos por las pruebas de los submódulos de Impr Pant.
//!
//! `test_record` construye registros canónicos sin tocar el registro y, en
//! Windows, las utilidades de clave temporal concentran el acceso real de las
//! pruebas: siempre bajo `HKCU\\Software\\Capturador-Test`, nunca la clave de
//! Impr Pant del usuario.

use super::record::{Origin, Record};
use super::state::Previous;

#[cfg(windows)]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(windows)]
use std::sync::{Mutex, MutexGuard};
#[cfg(windows)]
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use crate::platform::{RegistryError, RegistryHive, RegistryKey};

#[cfg(windows)]
use super::registry::{
    VALUE_NAME, disable_keeping_previous_at, read_dword, restore_at, write_dword,
};

pub(super) fn test_record(active: bool, previous: Previous, written: u32) -> Record {
    Record {
        active,
        previous,
        written,
        origin: Some(Origin::AppSettings),
        changed_at: None,
        last_change: None,
    }
}

#[cfg(windows)]
pub(super) const TEST_ROOT: &str = "Software\\Capturador-Test";
#[cfg(windows)]
static TEST_KEY_LOCK: Mutex<()> = Mutex::new(());

/// Clave de registro temporal y única por prueba.
///
/// Se crea al construirla y se borra al soltarla, también si la prueba
/// falla. El candado serializa su uso para poder retirar la clave padre
/// sin carreras. Nunca apunta al ajuste real de Impr Pant.
#[cfg(windows)]
pub(super) struct TempKey {
    path: String,
    _guard: MutexGuard<'static, ()>,
}

#[cfg(windows)]
impl TempKey {
    pub(super) fn new() -> Self {
        let guard = TEST_KEY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("reloj del sistema")
            .as_nanos();
        let path = format!("{TEST_ROOT}\\{}-{nanos:x}-{unique:x}", std::process::id());
        create_key(RegistryHive::CurrentUser, TEST_ROOT).expect("clave padre temporal");
        create_key(RegistryHive::CurrentUser, &path).expect("clave temporal");
        Self {
            path,
            _guard: guard,
        }
    }

    pub(super) fn path(&self) -> &str {
        &self.path
    }
}

#[cfg(windows)]
impl Drop for TempKey {
    fn drop(&mut self) {
        // Solo el subárbol único de esta prueba y, si quedó vacía, la
        // clave padre. La clave real de Impr Pant no se toca nunca.
        let _ = delete_tree(RegistryHive::CurrentUser, &self.path);
        let _ = delete_key(RegistryHive::CurrentUser, &self.path);
        let _ = delete_key(RegistryHive::CurrentUser, TEST_ROOT);
    }
}

#[cfg(windows)]
fn create_key(hive: RegistryHive, subkey: &str) -> Result<(), RegistryError> {
    RegistryKey::create(hive, subkey).map(|_| ())
}

#[cfg(windows)]
fn delete_key(hive: RegistryHive, subkey: &str) -> Result<(), RegistryError> {
    crate::platform::delete_key(hive, subkey)
}

#[cfg(windows)]
fn delete_tree(hive: RegistryHive, subkey: &str) -> Result<(), RegistryError> {
    crate::platform::delete_tree(hive, subkey)
}

/// Escribe un valor REG_SZ en la clave temporal (solo pruebas).
#[cfg(windows)]
pub(super) fn write_string(hive: RegistryHive, subkey: &str, name: &str, value: &str) {
    let key = RegistryKey::open_write(hive, subkey).expect("abrir clave temporal");
    key.write_string(name, value)
        .expect("escribir valor de prueba REG_SZ");
}

/// Ciclo completo en una clave temporal: fija el valor inicial (si lo
/// hay), captura y escribe 0, comprueba el 0 intermedio y revierte.
/// Devuelve (previo capturado, valor durante, valor final).
#[cfg(windows)]
pub(super) fn roundtrip(initial: Option<u32>) -> (Previous, Option<u32>, Option<u32>) {
    let key = TempKey::new();
    let path = key.path();
    if let Some(value) = initial {
        write_dword(RegistryHive::CurrentUser, path, VALUE_NAME, value).expect("valor inicial");
    }
    let previous = disable_keeping_previous_at(RegistryHive::CurrentUser, path, VALUE_NAME)
        .expect("capturar y escribir 0");
    let during =
        read_dword(RegistryHive::CurrentUser, path, VALUE_NAME).expect("lectura intermedia");
    restore_at(RegistryHive::CurrentUser, path, VALUE_NAME, previous).expect("revertir");
    let after = read_dword(RegistryHive::CurrentUser, path, VALUE_NAME).expect("lectura final");
    (previous, during, after)
}
