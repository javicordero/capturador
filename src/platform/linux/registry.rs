//! Registro del backend Linux.
//!
//! XDG no es un registro: no hay claves equivalentes. Los ajustes de la app
//! viven en `preferences.json` y el arranque al inicio en XDG autostart (Rune),
//! no aquí. Todas las operaciones responden `Unsupported`, nunca un éxito
//! fingido; `read_hkcu_string` devuelve None para que el llamador use su
//! valor por defecto.
//!
//! Este módulo solo se compila en Linux (y sus tests solo corren allí).

use crate::platform::{RegistryError, RegistryHive};

/// Clave de registro inexistente en Linux.
#[derive(Debug)]
pub struct RegistryKey;

fn unsupported() -> RegistryError {
    RegistryError::Unsupported
}

impl RegistryKey {
    /// No hay claves que abrir.
    pub fn open_query(_hive: RegistryHive, _subkey: &str) -> Result<Self, RegistryError> {
        Err(unsupported())
    }

    /// No hay claves que abrir.
    pub fn open_write(_hive: RegistryHive, _subkey: &str) -> Result<Self, RegistryError> {
        Err(unsupported())
    }

    /// No hay claves que abrir.
    pub fn open_read_write(_hive: RegistryHive, _subkey: &str) -> Result<Self, RegistryError> {
        Err(unsupported())
    }

    /// No hay claves que crear.
    pub fn create(_hive: RegistryHive, _subkey: &str) -> Result<Self, RegistryError> {
        Err(unsupported())
    }

    /// No hay valores que leer.
    pub fn read_dword(&self, _name: &str) -> Result<Option<u32>, RegistryError> {
        Err(unsupported())
    }

    /// No hay valores que escribir.
    pub fn write_dword(&self, _name: &str, _value: u32) -> Result<(), RegistryError> {
        Err(unsupported())
    }

    /// No hay valores que leer.
    pub fn read_string(&self, _name: &str) -> Result<Option<String>, RegistryError> {
        Err(unsupported())
    }

    /// No hay valores que leer.
    pub fn read_text(&self, _name: &str) -> Result<Option<String>, RegistryError> {
        Err(unsupported())
    }

    /// No hay valores que escribir.
    pub fn write_string(&self, _name: &str, _value: &str) -> Result<(), RegistryError> {
        Err(unsupported())
    }

    /// No hay valores que borrar.
    pub fn delete_value(&self, _name: &str) -> Result<(), RegistryError> {
        Err(unsupported())
    }
}

/// No hay claves que borrar.
pub fn delete_key(_hive: RegistryHive, _subkey: &str) -> Result<(), RegistryError> {
    Err(unsupported())
}

/// No hay claves que borrar.
pub fn delete_tree(_hive: RegistryHive, _subkey: &str) -> Result<(), RegistryError> {
    Err(unsupported())
}

/// No hay registro que consultar: el llamador usa su valor por defecto.
pub fn read_hkcu_string(_subkey: &str, _value: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_registry_operation_is_unsupported() {
        for hive in [RegistryHive::CurrentUser, RegistryHive::LocalMachine] {
            assert_eq!(
                RegistryKey::open_query(hive, "Software\\Capturador").unwrap_err(),
                RegistryError::Unsupported
            );
            assert_eq!(
                RegistryKey::open_write(hive, "Software\\Capturador").unwrap_err(),
                RegistryError::Unsupported
            );
            assert_eq!(
                RegistryKey::open_read_write(hive, "Software\\Capturador").unwrap_err(),
                RegistryError::Unsupported
            );
            assert_eq!(
                RegistryKey::create(hive, "Software\\Capturador").unwrap_err(),
                RegistryError::Unsupported
            );
            assert_eq!(
                delete_key(hive, "Software\\Capturador"),
                Err(RegistryError::Unsupported)
            );
            assert_eq!(
                delete_tree(hive, "Software\\Capturador"),
                Err(RegistryError::Unsupported)
            );
        }
        assert_eq!(read_hkcu_string("Software\\Capturador", "Language"), None);
    }
}
