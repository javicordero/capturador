//! Ventana propietaria oculta para publicar en el portapapeles.

use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE},
};

pub fn with_clipboard_owner<R>(write: impl FnOnce(HWND) -> Result<R, String>) -> Result<R, String> {
    // SAFETY: use an existing system class without callbacks or pointers; this hidden
    // HWND is exclusively owned by this worker and needed only for eager publication.
    unsafe {
        let owner = CreateWindowExW(
            0,
            windows_sys::w!("STATIC"),
            windows_sys::w!(""),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            std::ptr::null(),
        );
        if owner.is_null() {
            return Err("No se pudo crear el propietario del portapapeles".into());
        }
        let result = write(owner);
        DestroyWindow(owner);
        result
    }
}
