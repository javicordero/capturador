//! Apertura de páginas del sistema mediante el shell de Windows.

use windows_sys::Win32::{
    Foundation::HWND,
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

/// Opens the documented Windows Settings page without needing a Rune window.
///
/// Used by `--setup-printscreen`, which runs before any window exists. It only
/// opens the page; it never reads or writes the preference.
pub fn open_keyboard_settings_without_window() -> Result<(), String> {
    // SAFETY: no window handle is borrowed (`HWND` 0 is documented as "no owner"),
    // the verb and URI are static, and the call only opens the Settings page.
    open_ease_of_access_keyboard(std::ptr::null_mut())
}

fn open_ease_of_access_keyboard(owner: HWND) -> Result<(), String> {
    // SAFETY: the owner handle, when non-null, is a live HWND supplied by the
    // caller; the verb and URI are static. The OS preference is never written.
    let result = unsafe {
        ShellExecuteW(
            owner,
            windows_sys::w!("open"),
            windows_sys::w!("ms-settings:easeofaccess-keyboard"),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result > 32 {
        Ok(())
    } else {
        Err(format!(
            "Windows no pudo abrir Configuración (código {result})"
        ))
    }
}
