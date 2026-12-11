//! Ciclo de vida del proceso: instancia única, DPI inicial y reporte de errores.

use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
    System::Threading::CreateMutexW,
    UI::{
        HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
        WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MessageBoxW},
    },
};

pub struct Instance(HANDLE);
impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: this is our owned mutex handle, kept open until exit.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

pub fn initialize() -> Result<Instance, String> {
    // SAFETY: only called at startup, before any UI is created. Winit also requests PMv2.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mutex = CreateMutexW(
            std::ptr::null(),
            0,
            windows_sys::w!("Local\\Capturador.Phase1.9d018c"),
        );
        let status = GetLastError();
        if mutex.is_null() {
            return Err(std::io::Error::from_raw_os_error(status as i32).to_string());
        }
        let instance = Instance(mutex);
        if status == ERROR_ALREADY_EXISTS {
            return Err("Capturador ya está abierto.".into());
        }
        Ok(instance)
    }
}

pub fn report(message: &str) {
    let wide: Vec<u16> = message.encode_utf16().chain([0]).collect();
    // SAFETY: strings are live and NUL terminated.
    unsafe {
        MessageBoxW(
            null_mut(),
            wide.as_ptr(),
            windows_sys::w!("Capturador"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}
