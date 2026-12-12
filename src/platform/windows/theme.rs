//! Preferencia de tema del sistema operativo.

// ---------------------------------------------------------------------------
// Tema del SO
// ---------------------------------------------------------------------------

/// Windows' `AppsUseLightTheme` value: `0` means apps use the dark theme and
/// any other value means light. Pure, so tests inject the value instead of
/// reading the real registry.
pub fn apps_use_light_theme_is_dark(value: u32) -> bool {
    value == 0
}

/// Real OS dark preference for `Theme::System`.
///
/// Reads `HKCU\Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize`,
/// the same value Windows Settings writes. `fallback` is Rune's
/// `Cx::system_dark()`, used when the registry cannot be read and in tests:
/// the suite never touches the user's real registry.
pub fn system_theme_dark(fallback: bool) -> bool {
    #[cfg(test)]
    if let Some(value) = crate::platform::forced_system_theme_dark() {
        return value;
    }
    #[cfg(not(test))]
    if let Some(value) = read_apps_use_light_theme() {
        return apps_use_light_theme_is_dark(value);
    }
    fallback
}

/// Reads `AppsUseLightTheme` from HKCU. `None` if the key/value is missing or
/// unreadable; the caller falls back to Rune's value.
#[cfg(not(test))]
fn read_apps_use_light_theme() -> Option<u32> {
    use windows_sys::Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
    };

    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"
        .encode_utf16()
        .chain([0])
        .collect();
    let name: Vec<u16> = "AppsUseLightTheme".encode_utf16().chain([0]).collect();
    let mut value: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: both strings are live NUL-terminated UTF-16; `value` is a live
    // u32 and `size` says it holds exactly 4 bytes, matching RRF_RT_REG_DWORD.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            std::ptr::from_mut(&mut value).cast(),
            &mut size,
        )
    };
    (status == ERROR_SUCCESS && size == std::mem::size_of::<u32>() as u32).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_use_light_theme_classifies_zero_as_dark() {
        assert!(apps_use_light_theme_is_dark(0), "0 = tema oscuro de apps");
        assert!(!apps_use_light_theme_is_dark(1), "1 = tema claro de apps");
        assert!(
            !apps_use_light_theme_is_dark(7),
            "cualquier valor distinto de 0 es claro, como en Windows"
        );
    }

    /// En pruebas nunca se lee el registro real: la función devuelve el valor
    /// de Rune que se le pasa.
    #[test]
    fn system_theme_dark_uses_the_injected_fallback_in_tests() {
        assert!(system_theme_dark(true));
        assert!(!system_theme_dark(false));
    }
}
