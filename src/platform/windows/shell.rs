//! Apertura de páginas y archivos mediante el shell de Windows.

use std::path::Path;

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

/// Muestra `path` seleccionado en el Explorador de archivos.
pub fn show_in_folder(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;

    let mut params: Vec<u16> = "/select,\"".encode_utf16().collect();
    params.extend(path.as_os_str().encode_wide());
    params.extend("\"".encode_utf16());
    params.push(0);
    // SAFETY: `params` termina en NUL y vive hasta el final de la llamada; el
    // verbo y el ejecutable son estáticos y la ventana propietaria es nula.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            windows_sys::w!("open"),
            windows_sys::w!("explorer.exe"),
            params.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result > 32 {
        Ok(())
    } else {
        Err(format!(
            "Windows no pudo abrir la carpeta de la captura (código {result})"
        ))
    }
}

/// Abre `path` con la aplicación asociada del shell.
pub fn open_in_default_app(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `wide` termina en NUL y vive hasta el final de la llamada; el
    // verbo es estático y la ventana propietaria es nula (sin padre). Solo se
    // pide al shell abrir el archivo con su aplicación asociada: no escribe
    // nada ni toca el registro.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            windows_sys::w!("open"),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result > 32 {
        Ok(())
    } else {
        Err(format!(
            "Windows no pudo abrir el archivo (código {result})"
        ))
    }
}
