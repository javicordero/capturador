//! Lectura de valores del registro de Windows.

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
