//! Ventanas propias: ocultar/mostrar antes de capturar, foco y monitor activo.

use rune::{WindowHandle, raw_window_handle::RawWindowHandle};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::{
        Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmFlush, DwmSetWindowAttribute},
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
/// the window's transitions off first, then waiting for a composed frame with `DwmFlush`, keeps
/// the old frame off the screen. This is not an absolute DWM guarantee (see
/// [`set_transitions_disabled`]); `sync_compositor` before the grab adds another composed frame.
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
            // Returns once DWM has composed a frame without this window: it blocks for up to one
            // refresh, and only while a window is actually being hidden.
            DwmFlush();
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

#[derive(Clone, Default)]
pub struct CaptureVisibility {
    hidden: Vec<(WindowHandle, bool)>,
    /// Foreground before the first hide: the window the user was working in, sampled while our
    /// surfaces are still on screen. Hiding our own window hands the foreground to whatever
    /// Windows picks, so sampling afterwards measures our hide, not the user's choice.
    fallback_focus: isize,
    /// Foreground once our windows are hidden, i.e. where the desktop settles by itself. Used only
    /// to recognise the unchanged case in which our own window was the foreground we hid; a
    /// foreground that matches neither value means the user switched apps during the selection.
    settled_foreground: isize,
}

impl CaptureVisibility {
    /// Hide only windows owned and named by the app, before the grab, each one at once (see the
    /// `hide` helper, which turns DWM's fade off rather than trusting `IsWindowVisible` alone). A
    /// live window that cannot be hidden rolls back the windows already hidden, rather than taking
    /// a possibly contaminated snapshot; a window that is already closed is skipped, so a panel
    /// closed mid-selection does not abort the capture.
    ///
    /// Must run on Rune's UI thread, before the first window is hidden: the user's foreground is
    /// sampled first.
    pub fn hide_windows<'a>(
        windows: impl IntoIterator<Item = &'a WindowHandle>,
    ) -> Result<Self, String> {
        let mut visibility = Self {
            fallback_focus: foreground(),
            ..Self::default()
        };
        for window in windows {
            match hide(window) {
                Ok(Some(focused)) => visibility.hidden.push((window.clone(), focused)),
                Ok(None) => {}
                Err(error) => {
                    visibility.roll_back();
                    return Err(error);
                }
            }
        }
        visibility.settled_foreground = foreground();
        Ok(visibility)
    }

    /// Rollback after a failed hide: no snapshot will be taken, so the windows come back as they
    /// were, with the focused one taking the foreground again.
    fn roll_back(self) {
        for (window, focused) in self.hidden.into_iter().rev() {
            show(&window, focused);
        }
    }

    /// Must run on Rune's UI thread. If the user switched apps during the selection, don't
    /// restore focus to one of ours when making it visible again.
    ///
    /// Returns whether a window that had the foreground got it back.
    pub fn restore(self) -> bool {
        self.restore_if(|_| true)
    }

    /// Returns whether a window that had the foreground got it back. False also covers a refused
    /// `SetForegroundWindow` (Windows keeps the foreground with the app the user just used), in
    /// which case the windows are still shown, just not activated.
    pub fn restore_if(self, permitted: impl Fn(&WindowHandle) -> bool) -> bool {
        let now = foreground();
        let restore_focus = now == self.fallback_focus || now == self.settled_foreground;
        let mut focus_restored = true;
        for (window, focused) in self.hidden.into_iter().rev() {
            if !permitted(&window) {
                continue;
            }
            let wanted = restore_focus && focused;
            let focused_now = show(&window, wanted);
            if wanted {
                focus_restored &= focused_now;
            }
        }
        focus_restored
    }
}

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
