//! Acceso al registro de Windows.
//!
//! Los llamadores usan [`RegistryKey`] y [`RegistryHive`]: `HKEY` no cruza la
//! fachada. El handle es opaco (su campo es privado) y se cierra en `Drop`; las
//! operaciones conservan la semántica que tenían `startup` y `printscreen`
//! cuando hablaban Win32 directamente.

use crate::platform::{RegistryError, RegistryHive};

use std::ptr;

use windows_sys::Win32::{
    Foundation::{
        ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_PATH_NOT_FOUND,
        ERROR_SUCCESS, WIN32_ERROR,
    },
    System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD,
        REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteKeyW,
        RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    },
};

/// Reintentos al leer texto si el valor crece entre la consulta y la lectura.
const READ_ATTEMPTS: usize = 3;

fn root(hive: RegistryHive) -> HKEY {
    match hive {
        RegistryHive::CurrentUser => HKEY_CURRENT_USER,
        RegistryHive::LocalMachine => HKEY_LOCAL_MACHINE,
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn map_status(status: WIN32_ERROR) -> RegistryError {
    match status {
        ERROR_FILE_NOT_FOUND => RegistryError::NotFound,
        ERROR_PATH_NOT_FOUND => RegistryError::PathNotFound,
        ERROR_ACCESS_DENIED => RegistryError::AccessDenied,
        other => RegistryError::Code(other),
    }
}

/// Clave abierta del registro.
///
/// El `HKEY` queda privado: el llamador solo puede leer, escribir o borrar
/// valores a través de los métodos. Así un handle de Win32 no cruza la
/// fachada y el backend no Windows puede devolver siempre
/// [`RegistryError::Unsupported`].
pub struct RegistryKey(HKEY);

impl Drop for RegistryKey {
    fn drop(&mut self) {
        // SAFETY: `self.0` salió de una apertura/creación con éxito y no se ha
        // cerrado antes; cerrar una clave abierta es siempre válido.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

impl RegistryKey {
    fn open(hive: RegistryHive, subkey: &str, access: u32) -> Result<Self, RegistryError> {
        let subkey = wide(subkey);
        let mut key: HKEY = ptr::null_mut();
        // SAFETY: `subkey` es UTF-16 terminado en NUL y vive durante la
        // llamada; `key` es un puntero de salida propio inicializado a nulo.
        let status = unsafe { RegOpenKeyExW(root(hive), subkey.as_ptr(), 0, access, &mut key) };
        if status != ERROR_SUCCESS || key.is_null() {
            return Err(map_status(status));
        }
        Ok(Self(key))
    }

    /// Abre una clave para leer valores.
    pub fn open_query(hive: RegistryHive, subkey: &str) -> Result<Self, RegistryError> {
        Self::open(hive, subkey, KEY_QUERY_VALUE)
    }

    /// Abre una clave para escribir o borrar valores.
    pub fn open_write(hive: RegistryHive, subkey: &str) -> Result<Self, RegistryError> {
        Self::open(hive, subkey, KEY_SET_VALUE)
    }

    /// Abre una clave con lectura y escritura.
    ///
    /// Es el permiso que pedía `startup` para su única clave `Run`; se
    /// conserva tal cual para no cambiar qué acceso concede Windows.
    pub fn open_read_write(hive: RegistryHive, subkey: &str) -> Result<Self, RegistryError> {
        Self::open(hive, subkey, KEY_QUERY_VALUE | KEY_SET_VALUE)
    }

    /// Crea la clave si no existe y la abre para escribir valores.
    pub fn create(hive: RegistryHive, subkey: &str) -> Result<Self, RegistryError> {
        let subkey = wide(subkey);
        let mut key: HKEY = ptr::null_mut();
        let mut disposition = 0_u32;
        // SAFETY: `subkey` es UTF-16 terminado en NUL y vive durante la
        // llamada; `key` y `disposition` son punteros de salida propios.
        let status = unsafe {
            RegCreateKeyExW(
                root(hive),
                subkey.as_ptr(),
                0,
                ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                ptr::null(),
                &mut key,
                &mut disposition,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(map_status(status));
        }
        Ok(Self(key))
    }

    /// Lee un `REG_DWORD`.
    ///
    /// `Ok(None)` si el valor no existe y [`RegistryError::WrongType`] si
    /// existe pero no es un DWORD de al menos 4 bytes.
    pub fn read_dword(&self, name: &str) -> Result<Option<u32>, RegistryError> {
        let name = wide(name);
        let mut data = 0_u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        let mut kind = 0_u32;
        // SAFETY: data/size/kind son búferes de salida válidos para un DWORD y
        // `name` es UTF-16 terminado en NUL.
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                name.as_ptr(),
                ptr::null(),
                &mut kind,
                (&mut data as *mut u32).cast(),
                &mut size,
            )
        };
        if status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND {
            return Ok(None);
        }
        if status != ERROR_SUCCESS {
            return Err(map_status(status));
        }
        if kind != REG_DWORD || size < 4 {
            return Err(RegistryError::WrongType);
        }
        Ok(Some(data))
    }

    /// Escribe un `REG_DWORD`.
    pub fn write_dword(&self, name: &str, value: u32) -> Result<(), RegistryError> {
        let name = wide(name);
        let data = value.to_le_bytes();
        // SAFETY: `name` es UTF-16 terminado en NUL y el búfer de 4 bytes vive
        // durante la llamada.
        let status = unsafe {
            RegSetValueExW(
                self.0,
                name.as_ptr(),
                0,
                REG_DWORD,
                data.as_ptr(),
                data.len() as u32,
            )
        };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(map_status(status))
        }
    }

    /// Lee un valor de texto `REG_SZ`.
    ///
    /// `Ok(None)` si el valor falta o no es `REG_SZ` (los campos de texto del
    /// registro son informativos); un fallo real de lectura se propaga.
    pub fn read_string(&self, name: &str) -> Result<Option<String>, RegistryError> {
        let name = wide(name);
        let mut kind = 0_u32;
        let mut size = 0_u32;
        // SAFETY: kind/size son punteros de salida válidos; el puntero nulo de
        // datos pide solo el tamaño.
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                name.as_ptr(),
                ptr::null(),
                &mut kind,
                ptr::null_mut(),
                &mut size,
            )
        };
        if status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND {
            return Ok(None);
        }
        if status != ERROR_SUCCESS {
            return Err(map_status(status));
        }
        if kind != REG_SZ {
            return Ok(None);
        }
        let mut data = vec![0_u16; (size as usize / 2) + 1];
        let mut read = size;
        // SAFETY: data tiene capacidad para `read` bytes más el u16 extra.
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                name.as_ptr(),
                ptr::null(),
                &mut kind,
                data.as_mut_ptr().cast(),
                &mut read,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(map_status(status));
        }
        let len = (read as usize / 2).min(data.len());
        let text = String::from_utf16_lossy(&data[..len]);
        Ok(Some(text.trim_end_matches('\0').to_string()))
    }

    /// Lee un valor como texto, sea cual sea su tipo declarado.
    ///
    /// Es la semántica histórica de la entrada `Run`: consulta el tamaño,
    /// reintenta si el valor crece, decodifica los bytes como UTF-16 y corta en
    /// el primer NUL. Un valor presente sin datos se devuelve como cadena vacía
    /// para que el llamador lo clasifique, no como ausente.
    pub fn read_text(&self, name: &str) -> Result<Option<String>, RegistryError> {
        let name = wide(name);
        let mut kind: u32 = REG_SZ;
        let mut needed: u32 = 0;

        for attempt in 0..READ_ATTEMPTS {
            // SAFETY: la clave está abierta; `name` es UTF-16 terminado en NUL;
            // el puntero nulo de datos es válido para consultar el tamaño y el
            // resto apunta a variables propias.
            let status = unsafe {
                RegQueryValueExW(
                    self.0,
                    name.as_ptr(),
                    ptr::null(),
                    &mut kind,
                    ptr::null_mut(),
                    &mut needed,
                )
            };
            if status == ERROR_FILE_NOT_FOUND {
                return Ok(None);
            }
            if status != ERROR_SUCCESS {
                return Err(map_status(status));
            }
            if needed == 0 {
                return Ok(Some(String::new()));
            }

            // Un byte extra: cubre un terminador NUL implícito y decodifica
            // sin leer fuera de `size`.
            let mut buffer = vec![0u8; needed as usize + 2];
            let mut size = needed;
            // SAFETY: `buffer` tiene capacidad para `size` bytes; `size` se
            // actualiza con lo escrito y no excede la capacidad del vector.
            let status = unsafe {
                RegQueryValueExW(
                    self.0,
                    name.as_ptr(),
                    ptr::null(),
                    &mut kind,
                    buffer.as_mut_ptr(),
                    &mut size,
                )
            };
            if status == ERROR_MORE_DATA && attempt + 1 < READ_ATTEMPTS {
                continue; // el valor creció: se vuelve a consultar el tamaño
            }
            if status != ERROR_SUCCESS {
                return Err(map_status(status));
            }

            let size = (size as usize).min(buffer.len());
            // Solo se decodifica como texto: nunca se reescribe el tipo.
            let units: Vec<u16> = buffer[..size]
                .chunks_exact(2)
                .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
                .collect();
            let text = String::from_utf16_lossy(&units);
            let text = text.split('\0').next().unwrap_or_default();
            return Ok(Some(text.to_owned()));
        }

        Err(RegistryError::Changed)
    }

    /// Escribe un valor `REG_SZ` (la longitud incluye el terminador NUL).
    pub fn write_string(&self, name: &str, value: &str) -> Result<(), RegistryError> {
        let name = wide(name);
        let value = wide(value);
        let length = u32::try_from(value.len() * 2).map_err(|_| RegistryError::TooLong)?;
        // SAFETY: nombre y valor son UTF-16 terminados en NUL y viven durante
        // la llamada; `length` es exactamente su tamaño en bytes.
        let status = unsafe {
            RegSetValueExW(
                self.0,
                name.as_ptr(),
                0,
                REG_SZ,
                value.as_ptr().cast(),
                length,
            )
        };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(map_status(status))
        }
    }

    /// Borra un valor; que no exista no es error.
    pub fn delete_value(&self, name: &str) -> Result<(), RegistryError> {
        let name = wide(name);
        // SAFETY: `name` es UTF-16 terminado en NUL y vive durante la llamada.
        let status = unsafe { RegDeleteValueW(self.0, name.as_ptr()) };
        match status {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            other => Err(map_status(other)),
        }
    }
}

/// Borra una clave vacía; que no exista no es error.
pub fn delete_key(hive: RegistryHive, subkey: &str) -> Result<(), RegistryError> {
    let subkey = wide(subkey);
    // SAFETY: `subkey` es UTF-16 terminado en NUL y vive durante la llamada.
    let status = unsafe { RegDeleteKeyW(root(hive), subkey.as_ptr()) };
    match status {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(()),
        other => Err(map_status(other)),
    }
}

/// Borra una clave y todo su subárbol; que no exista no es error.
pub fn delete_tree(hive: RegistryHive, subkey: &str) -> Result<(), RegistryError> {
    let subkey = wide(subkey);
    // SAFETY: `subkey` es UTF-16 terminado en NUL y vive durante la llamada.
    let status = unsafe { RegDeleteTreeW(root(hive), subkey.as_ptr()) };
    match status {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(()),
        other => Err(map_status(other)),
    }
}

/// Lee un valor REG_SZ de `HKEY_CURRENT_USER\subkey\value`.
///
/// `None` si la clave o el valor faltan, no son texto o no se pueden leer: el
/// llamador decide el respaldo. Nunca escribe.
#[cfg(not(test))]
pub fn read_hkcu_string(subkey: &str, value: &str) -> Option<String> {
    use windows_sys::Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW},
    };

    let subkey: Vec<u16> = subkey.encode_utf16().chain([0]).collect();
    let name: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let mut buffer = [0_u16; 64];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    // SAFETY: both strings are live NUL-terminated UTF-16; buffer is a live
    // array of 64 u16 and size says exactly how many bytes it holds.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let len = (size as usize / 2).min(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..len]);
    Some(text.trim_end_matches('\0').to_string())
}

/// En pruebas nunca se toca el registro real.
#[cfg(test)]
pub fn read_hkcu_string(_subkey: &str, _value: &str) -> Option<String> {
    None
}
