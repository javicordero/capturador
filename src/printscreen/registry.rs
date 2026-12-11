//! Acceso de bajo nivel al registro de Impr Pant (HKCU y política de equipo).
//!
//! Abre, lee, escribe y borra DWORD en `Control Panel\\Keyboard` y en la
//! directiva `MakePrintScreenKeyYieldable`, y traduce los errores nativos a los
//! textos que muestran las capas de arriba. No decide política ni propiedad:
//! solo mueve valores.

use crate::platform::{RegistryError, RegistryHive, RegistryKey};

use super::state::Previous;

pub(super) const KEYBOARD_SUBKEY: &str = "Control Panel\\Keyboard";
pub(super) const VALUE_NAME: &str = "PrintScreenKeyForSnippingEnabled";
const POLICY_SUBKEY: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\Explorer";
const POLICY_NAME: &str = "MakePrintScreenKeyYieldable";

pub(super) fn read_user_value() -> Result<Option<u32>, String> {
    read_dword(RegistryHive::CurrentUser, KEYBOARD_SUBKEY, VALUE_NAME)
}

pub(super) fn read_policy_value() -> Result<Option<u32>, String> {
    read_dword(RegistryHive::LocalMachine, POLICY_SUBKEY, POLICY_NAME)
}

/// Texto del código nativo para los mensajes existentes.
pub(super) fn status_text(error: RegistryError) -> String {
    match error.code() {
        Some(code) => code.to_string(),
        None => format!("{error:?}"),
    }
}

/// Traduce el resultado de leer un DWORD a la semántica de lectura.
///
/// `Ok(None)` solo cuando la clave o el valor no existen realmente: es lo
/// único que se puede afirmar como «sin definir». Cualquier otro fallo
/// (acceso denegado, clave bloqueada, etc.) se devuelve como `Err` para que
/// `classify` lo presente como `Unavailable`. Un valor existente que no es un
/// DWORD válido tampoco es ausencia.
fn read_outcome(value: Result<Option<u32>, RegistryError>) -> Result<Option<u32>, String> {
    match value {
        Ok(value) => Ok(value),
        Err(RegistryError::NotFound | RegistryError::PathNotFound) => Ok(None),
        Err(RegistryError::WrongType) => Err("el valor de Impr Pant no es un DWORD".into()),
        Err(error) => Err(format!(
            "no se pudo leer el ajuste de Impr Pant (código {}): \
             puede ser un problema de acceso o de integridad de la clave",
            status_text(error)
        )),
    }
}

pub(super) fn read_dword(
    hive: RegistryHive,
    subkey: &str,
    name: &str,
) -> Result<Option<u32>, String> {
    let key = match RegistryKey::open_query(hive, subkey) {
        Ok(key) => key,
        // Solo «no existe» se convierte en ausencia; el resto es un fallo real.
        Err(error) => return read_outcome(Err(error)),
    };
    read_dword_value(&key, name)
}

/// Igual que `read_dword` sobre una clave ya abierta.
pub(super) fn read_dword_value(key: &RegistryKey, name: &str) -> Result<Option<u32>, String> {
    read_outcome(key.read_dword(name))
}

/// Captura el valor previo de una ubicación arbitraria, sin escribir.
///
/// La subclave es un parámetro para que las pruebas usen una clave temporal
/// propia en vez del ajuste real del usuario.
#[cfg(all(test, windows))]
pub(super) fn capture_previous_at(
    hive: RegistryHive,
    subkey: &str,
    name: &str,
) -> Result<Previous, String> {
    Ok(match read_dword(hive, subkey, name)? {
        Some(value) => Previous::Value(value),
        None => Previous::Missing,
    })
}

pub(super) fn write_dword(
    hive: RegistryHive,
    subkey: &str,
    name: &str,
    value: u32,
) -> Result<(), String> {
    let key = RegistryKey::open_write(hive, subkey).map_err(|error| {
        format!(
            "no se pudo abrir el registro (código {})",
            status_text(error)
        )
    })?;
    write_dword_value(&key, name, value)
}

/// Igual que `write_dword` sobre una clave ya abierta.
pub(super) fn write_dword_value(key: &RegistryKey, name: &str, value: u32) -> Result<(), String> {
    key.write_dword(name, value).map_err(|error| {
        format!(
            "no se pudo escribir el ajuste (código {})",
            status_text(error)
        )
    })
}

fn delete_dword(hive: RegistryHive, subkey: &str, name: &str) -> Result<(), String> {
    let key = match RegistryKey::open_write(hive, subkey) {
        Ok(key) => key,
        // Sin clave no hay valor que borrar: revertir «no existía» es
        // idempotente.
        Err(RegistryError::NotFound | RegistryError::PathNotFound) => return Ok(()),
        Err(error) => {
            return Err(format!(
                "no se pudo abrir el registro (código {})",
                status_text(error)
            ));
        }
    };
    delete_value(&key, name)
}

/// Borra un valor de una clave abierta; ausente no es error.
pub(super) fn delete_value(key: &RegistryKey, name: &str) -> Result<(), String> {
    key.delete_value(name).map_err(|error| {
        format!(
            "no se pudo borrar el ajuste (código {})",
            status_text(error)
        )
    })
}

pub(super) fn restore_at(
    hive: RegistryHive,
    subkey: &str,
    name: &str,
    previous: Previous,
) -> Result<(), String> {
    match previous {
        Previous::Missing => delete_dword(hive, subkey, name),
        Previous::Value(value) => write_dword(hive, subkey, name, value),
    }
}

#[cfg(all(test, windows))]
pub(super) fn disable_keeping_previous_at(
    hive: RegistryHive,
    subkey: &str,
    name: &str,
) -> Result<Previous, String> {
    let previous = capture_previous_at(hive, subkey, name)?;
    write_dword(hive, subkey, name, 0)?;
    Ok(previous)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::printscreen::state::{SnippingState, classify};
    #[cfg(windows)]
    use crate::printscreen::test_support::*;

    #[test]
    fn read_outcome_only_maps_real_absence_to_none() {
        assert_eq!(read_outcome(Ok(Some(1))), Ok(Some(1)));
        assert_eq!(
            read_outcome(Err(RegistryError::NotFound)),
            Ok(None),
            "clave inexistente = valor sin definir"
        );
        assert_eq!(read_outcome(Err(RegistryError::PathNotFound)), Ok(None));

        let denied = read_outcome(Err(RegistryError::AccessDenied));
        assert!(
            denied.is_err(),
            "acceso denegado no puede presentarse como ausencia"
        );
        assert!(matches!(classify(denied), SnippingState::Unavailable(_)));

        let other = read_outcome(Err(RegistryError::Code(87))); // ERROR_INVALID_PARAMETER
        assert!(other.is_err());
        assert!(matches!(classify(other), SnippingState::Unavailable(_)));

        // Un valor existente que no es un DWORD válido tampoco es ausencia.
        assert!(read_outcome(Err(RegistryError::WrongType)).is_err());
    }

    #[test]
    #[cfg(windows)]
    fn temporary_key_distinguishes_absent_zero_one_and_other_values() {
        let key = TempKey::new();
        let path = key.path();
        assert_eq!(
            read_dword(RegistryHive::CurrentUser, path, VALUE_NAME),
            Ok(None),
            "ausente"
        );
        write_dword(RegistryHive::CurrentUser, path, VALUE_NAME, 1).expect("escribir 1");
        assert_eq!(
            read_dword(RegistryHive::CurrentUser, path, VALUE_NAME),
            Ok(Some(1))
        );
        write_dword(RegistryHive::CurrentUser, path, VALUE_NAME, 0).expect("escribir 0");
        assert_eq!(
            read_dword(RegistryHive::CurrentUser, path, VALUE_NAME),
            Ok(Some(0))
        );
        write_dword(RegistryHive::CurrentUser, path, VALUE_NAME, 7).expect("escribir 7");
        assert_eq!(
            read_dword(RegistryHive::CurrentUser, path, VALUE_NAME),
            Ok(Some(7)),
            "otro valor no se confunde con 1"
        );
        delete_dword(RegistryHive::CurrentUser, path, VALUE_NAME).expect("borrar");
        assert_eq!(
            read_dword(RegistryHive::CurrentUser, path, VALUE_NAME),
            Ok(None)
        );
        delete_dword(RegistryHive::CurrentUser, path, VALUE_NAME)
            .expect("borrar dos veces es idempotente");
    }

    #[test]
    #[cfg(windows)]
    fn reversion_is_exact_when_the_previous_value_was_one() {
        assert_eq!(roundtrip(Some(1)), (Previous::Value(1), Some(0), Some(1)));
    }

    #[test]
    #[cfg(windows)]
    fn reversion_is_exact_when_the_previous_value_was_zero() {
        assert_eq!(roundtrip(Some(0)), (Previous::Value(0), Some(0), Some(0)));
    }

    #[test]
    #[cfg(windows)]
    fn reversion_is_exact_when_the_previous_value_was_absent() {
        assert_eq!(roundtrip(None), (Previous::Missing, Some(0), None));
    }

    #[test]
    #[cfg(windows)]
    fn reversion_keeps_unexpected_values_exactly() {
        assert_eq!(
            roundtrip(Some(0x8000_0001)),
            (Previous::Value(0x8000_0001), Some(0), Some(0x8000_0001))
        );
    }

    #[test]
    #[cfg(windows)]
    fn temporary_key_operations_never_touch_the_real_setting() {
        // Todas las operaciones reciben una ruta temporal bajo TEST_ROOT: el
        // ajuste real de Impr Pant no se consulta ni se escribe en pruebas.
        let key = TempKey::new();
        let path = key.path().to_owned();
        assert!(path.starts_with(TEST_ROOT));
        write_dword(RegistryHive::CurrentUser, &path, VALUE_NAME, 1).expect("escribir 1 temporal");
        let previous = disable_keeping_previous_at(RegistryHive::CurrentUser, &path, VALUE_NAME)
            .expect("capturar y escribir 0 temporal");
        assert_eq!(previous, Previous::Value(1));
        restore_at(RegistryHive::CurrentUser, &path, VALUE_NAME, previous)
            .expect("revertir temporal");
        assert_eq!(
            read_dword(RegistryHive::CurrentUser, &path, VALUE_NAME),
            Ok(Some(1))
        );
        drop(key);
        assert_eq!(
            read_dword(RegistryHive::CurrentUser, &path, VALUE_NAME),
            Ok(None),
            "la clave temporal se limpia al soltarla"
        );
    }
}
