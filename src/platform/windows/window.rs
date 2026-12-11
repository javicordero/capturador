//! Ventanas propias: ocultar/mostrar antes de capturar, foco y monitor activo.

use rune::{WindowHandle, raw_window_handle::RawWindowHandle};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::{
        Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute},
        Gdi::{MONITOR_DEFAULTTONULL, MonitorFromWindow},
    },
    System::Threading::GetCurrentProcessId,
    UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, GetCursorPos, GetForegroundWindow, GetWindowRect, IsIconic,
        IsWindowVisible, SW_HIDE, SW_SHOWNA, SetForegroundWindow, ShowWindow,
    },
};

/// Turns the window's DWM fade off (`true`) or restores it (`false`) so the hide lands in a
/// single composed frame, the way Rune does it (see `platform/win32/hide_now.rs` in Rune).
///
/// Best effort: if DWM refuses the attribute the hide still happens, but it may fade over several
/// frames, which `IsWindowVisible` cannot observe. Windows always composes on 10/11, so a refusal
/// means a refused attribute, not a missing compositor.
fn set_transitions_disabled(hwnd: HWND, disabled: bool) {
    let value: i32 = i32::from(disabled);
    // SAFETY: `DWMWA_TRANSITIONS_FORCEDISABLED` reads one BOOL from `value` for a live window.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED as u32,
            std::ptr::from_ref(&value).cast(),
            std::mem::size_of_val(&value) as u32,
        );
    }
}

/// Hides a window at once, so the grab that follows cannot see it whole or half faded.
///
/// `ShowWindow(SW_HIDE)` alone is not enough: DWM fades a captioned window out over several
/// frames, and `IsWindowVisible` reports the hide before DWM has stopped composing it. Turning
/// the window's transitions off first drops it in one frame; the single `DwmFlush` for the whole
/// batch happens afterwards in [`WindowsCaptureHost::sync_compositor`], not here, so hiding N
/// windows costs one composition wait instead of N. This is not an absolute DWM guarantee (see
/// [`set_transitions_disabled`]).
///
/// `Ok(None)` means there was nothing on screen to hide: the window is already hidden, minimized
/// or closed. A closed window is skipped instead of failing the whole capture; a live window that
/// stays visible is an error, because the snapshot would include it.
fn hide(window: &WindowHandle) -> Result<Option<bool>, String> {
    let borrowed = window.with_raw_handle(|raw| {
        let RawWindowHandle::Win32(raw) = raw.as_raw() else {
            return Err("No se pudo identificar la ventana propia".into());
        };
        let hwnd = raw.hwnd.get() as HWND;
        // SAFETY: on the Rune UI thread, borrowing this live HWND for the calls below.
        unsafe {
            if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                return Ok(None);
            }
            let focused = GetForegroundWindow() == hwnd;
            set_transitions_disabled(hwnd, true);
            ShowWindow(hwnd, SW_HIDE);
            set_transitions_disabled(hwnd, false);
            if IsWindowVisible(hwnd) != 0 {
                return Err("No se pudo excluir una ventana propia de la captura".into());
            }
            Ok(Some(focused))
        }
    });
    match borrowed {
        Ok(hidden) => hidden,
        // `with_raw_handle` fails once the native window is gone (or never existed), so there is
        // nothing of it on screen: skip it rather than abort a capture the other windows can
        // still serve.
        Err(_) => Ok(None),
    }
}

/// Gives `hwnd` the foreground when Windows lets this process take it, and reports whether it
/// did. `SetForegroundWindow` is refused (returns 0) while another process owns the foreground
/// and the user's last input went there, so its return is checked instead of assumed; when it is
/// refused, the process is allowed to take the foreground for itself and the call is retried.
fn take_foreground(hwnd: HWND) -> bool {
    // SAFETY: plain calls on this process's id and a window this thread owns.
    unsafe {
        if SetForegroundWindow(hwnd) != 0 {
            return true;
        }
        if AllowSetForegroundWindow(GetCurrentProcessId()) == 0 {
            return false;
        }
        SetForegroundWindow(hwnd) != 0
    }
}

/// Shows a window without activating it, then gives it the foreground when `focus` is set.
/// Returns whether the window was shown and, if `focus` was asked, whether it took the
/// foreground; a window closed in the meantime is not an error.
fn show(window: &WindowHandle, focus: bool) -> bool {
    let shown = window.with_raw_handle(|raw| {
        let RawWindowHandle::Win32(raw) = raw.as_raw() else {
            return false;
        };
        let hwnd = raw.hwnd.get() as HWND;
        // SAFETY: on the owning UI thread with a borrowed handle.
        unsafe {
            ShowWindow(hwnd, SW_SHOWNA);
            !focus || take_foreground(hwnd)
        }
    });
    shown.unwrap_or(false)
}

fn foreground() -> isize {
    // SAFETY: this opaque value is used only for a best-effort comparison, not dereferenced.
    unsafe { GetForegroundWindow() as isize }
}

/// Borrows the top-level `HWND` of any of our windows for the duration of `f`.
///
/// Shared by the Win32 backends that measure or restyle a window (`dpi`, `frame`).
pub(super) fn with_window_hwnd<R>(
    window: &WindowHandle,
    f: impl FnOnce(HWND) -> Result<R, String>,
) -> Result<R, String> {
    window.with_raw_handle(|raw| {
        let RawWindowHandle::Win32(raw) = raw.as_raw() else {
            return Err("No se pudo identificar la ventana".to_string());
        };
        f(raw.hwnd.get() as HWND)
    })?
}

pub fn active_display() -> rune::DisplayTarget {
    // SAFETY: HWND and HMONITOR are queried from Win32 and never dereferenced here.
    let monitor = unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            null_mut()
        } else {
            MonitorFromWindow(window, MONITOR_DEFAULTTONULL)
        }
    };
    if monitor.is_null() {
        rune::DisplayTarget::UnderPointer
    } else {
        rune::DisplayTarget::Native(rune::NativeDisplayId::Windows(monitor as isize))
    }
}

/// Host Win32 del motor portable de visibilidad de captura.
///
/// Aporta las tres operaciones nativas; la máquina de estados (orden,
/// reversión y foco) vive en el motor portable de `platform::api`.
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsCaptureHost;

impl crate::platform::api::CaptureHost for WindowsCaptureHost {
    type Window = WindowHandle;

    fn foreground(&self) -> isize {
        foreground()
    }

    fn hide(&self, window: &WindowHandle) -> Result<Option<bool>, String> {
        hide(window)
    }

    fn show(&self, window: &WindowHandle, focus: bool) -> bool {
        show(window, focus)
    }

    /// Única espera de composición de una captura: una por lote, no por
    /// ventana.
    ///
    /// Emite marcas opt-in (`CAPTURADOR_DIAG=1`) alrededor del `DwmFlush`
    /// para poder separar en ejecución real el coste de ocultar del de
    /// esperar; con la sonda apagada son un test de un flag cacheado.
    fn sync_compositor(&self) -> Result<(), String> {
        crate::platform::capture::diag_mark_external("t_flush_start");
        let result = super::frame::sync_compositor();
        crate::platform::capture::diag_mark_external("t_flush_done");
        result
    }
}

/// Ventanas propias ocultadas antes de una captura (motor portable + host Win32).
pub type CaptureVisibility = crate::platform::api::CaptureVisibility<WindowsCaptureHost>;

/// Posición del cursor en coordenadas de pantalla, si el sistema la da.
pub fn cursor_position() -> Option<(i32, i32)> {
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: reads the system cursor into a local POINT; no window involved.
    if unsafe { GetCursorPos(&mut point) } == 0 {
        None
    } else {
        Some((point.x, point.y))
    }
}

/// `true` si el cursor está sobre el rectángulo de `window`, sin consultar ni
/// cambiar el foco.
pub fn pointer_over_window(window: &WindowHandle) -> bool {
    let Ok(inside) = window.with_raw_handle(|raw| {
        let RawWindowHandle::Win32(win32) = raw.as_raw() else {
            return false;
        };
        let hwnd = win32.hwnd.get() as HWND;
        // SAFETY: consultas de solo lectura sobre una ventana viva de este
        // hilo; `GetCursorPos` lee el cursor del sistema sin pedir foco.
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return false;
            }
            let mut point = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut point) == 0 {
                return false;
            }
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return false;
            }
            point.x >= rect.left
                && point.x < rect.right
                && point.y >= rect.top
                && point.y < rect.bottom
        }
    }) else {
        return false;
    };
    inside
}
