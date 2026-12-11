//! Activación por teclado del panel `WS_EX_NOACTIVATE`.

use rune::{WindowHandle, raw_window_handle::RawWindowHandle};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{GetLastError, HWND, SetLastError},
    System::Threading::GetCurrentProcessId,
    UI::{
        Input::KeyboardAndMouse::{GetFocus, SetFocus},
        WindowsAndMessaging::{
            AllowSetForegroundWindow, GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW,
            IsIconic, IsWindow, IsWindowVisible, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, WS_EX_NOACTIVATE,
        },
    },
};

// ---------------------------------------------------------------------------
// Panel keyboard activation (policy in `crate::panel_activation`)
//
// The panel is `WS_EX_NOACTIVATE`: it never takes focus by appearing, and therefore never sees
// keys. After a deliberate click the policy arms it, and these functions clear the style, take
// the foreground and set the keyboard focus. Everything here is best effort and panic-free: a
// closed window, a hidden window or a refused activation comes back as `Err`, never a panic.
// Must run on Rune's UI thread (the native window's own thread).
// ---------------------------------------------------------------------------

/// Borrows the panel's top-level `HWND` for the duration of `f`.
///
/// `with_raw_handle` fails once the native window is closed, which is the "nothing to do" case
/// for every caller here.
fn with_panel_hwnd<R>(
    window: &WindowHandle,
    f: impl FnOnce(HWND) -> Result<R, String>,
) -> Result<R, String> {
    window.with_raw_handle(|raw| {
        let RawWindowHandle::Win32(raw) = raw.as_raw() else {
            return Err("No se pudo identificar la ventana del panel".to_string());
        };
        f(raw.hwnd.get() as HWND)
    })?
}

/// Writes `next` over the window's extended style and flushes it, without recalculating the
/// frame.
///
/// `SWP_FRAMECHANGED` is deliberately omitted: `WS_EX_NOACTIVATE` does not change the non-client
/// frame, and forcing `WM_NCCALCSIZE` would repaint the panel on every click. `SetWindowPos`
/// still flushes the cached style and never moves, resizes, reorders or activates the window.
fn apply_panel_ex_style(hwnd: HWND, next: u32) -> Result<(), String> {
    // SAFETY: `hwnd` is a live top-level window borrowed on its own thread; `next` is a mask
    // derived from its current extended style. `SetLastError(0)` makes the "previous value was
    // 0" ambiguity of `SetWindowLongPtrW` detectable.
    unsafe {
        SetLastError(0);
        let previous = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next as isize);
        if previous == 0 {
            let code = GetLastError();
            if code != 0 {
                return Err(format!(
                    "Windows no pudo cambiar el estilo del panel (error {code})"
                ));
            }
        }
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    Ok(())
}

/// Turns `WS_EX_NOACTIVATE` on (`true`, the panel's default: appearing never takes focus) or off
/// (`false`, after the user clicked inside it) on the panel's top-level window.
///
/// Every other extended style bit is preserved (`WS_EX_TOOLWINDOW`, `WS_EX_TOPMOST`; capture
/// exclusion is a separate `SetWindowDisplayAffinity`). The change survives `hide()` and
/// `open()` on the same native window, because winit never rewrites `GWL_EXSTYLE` for a
/// visibility-only change (`WindowFlags::apply_diff` returns once only `VISIBLE` differs). Rune
/// does re-apply the configured bits after style-changing operations (maximize, always-on-top,
/// fullscreen, native recreation), which is why the policy re-issues the arm on every click and
/// the restore on every show.
pub fn set_panel_no_activate(window: &WindowHandle, no_activate: bool) -> Result<(), String> {
    with_panel_hwnd(window, |hwnd| {
        // SAFETY: plain state queries and a `GWL_EXSTYLE` read on a live window owned by this
        // thread.
        let current = unsafe {
            if IsWindow(hwnd) == 0 {
                return Err("La ventana del panel ya no existe.".to_string());
            }
            GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32
        };
        let next = if no_activate {
            current | WS_EX_NOACTIVATE
        } else {
            current & !WS_EX_NOACTIVATE
        };
        if next == current {
            return Ok(());
        }
        apply_panel_ex_style(hwnd, next)
    })
}

/// Arms the panel for the keyboard after a deliberate click: clears `WS_EX_NOACTIVATE`, takes
/// the foreground and sets the keyboard focus, so the panel's local shortcuts (`Ctrl+S`,
/// Escape) reach `AppSpec::on_key`.
///
/// Windows requirements, checked before calling anything:
///
/// * The window must be **visible** and not minimized: Windows does not activate a hidden
///   window, and `SetFocus` on one would not route keys. See
///   `panel_activation::windows_can_focus`.
/// * It does **not** need to already be the foreground window: `SetForegroundWindow` succeeds
///   when the calling process received the last input event, which a click inside the panel
///   guarantees. If Windows still refuses it, the same `AllowSetForegroundWindow` probe Rune
///   uses before its own activation tells the caller why.
/// * `SetFocus` requires the window to belong to the calling thread, so this must run on Rune's
///   UI thread, never from a worker or a timer.
///
/// The activation is immediate and synchronous, inside the click's input turn. Errors leave the
/// panel visible and otherwise untouched; the next click retries.
pub fn activate_for_keyboard(window: &WindowHandle) -> Result<(), String> {
    with_panel_hwnd(window, |hwnd| {
        // SAFETY: state queries and activation calls on a live top-level window owned by this
        // thread, borrowed only for this call.
        unsafe {
            if IsWindow(hwnd) == 0 {
                return Err("La ventana del panel ya no existe.".to_string());
            }
            let visible = IsWindowVisible(hwnd) != 0;
            let minimized = IsIconic(hwnd) != 0;
            // Same predicate as `panel_activation::windows_can_focus`, kept local so this module
            // compiles whether or not the hub has registered the policy module yet.
            if !(visible && !minimized) {
                return Err(if visible {
                    "El panel está minimizado; Windows no puede darle el teclado.".to_string()
                } else {
                    "El panel está oculto; Windows no puede darle el teclado.".to_string()
                });
            }

            // Clearing the bit is what lets the window be activated as a normal window from now
            // on; set it before asking Windows to activate, never after.
            let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            if current & WS_EX_NOACTIVATE != 0 {
                apply_panel_ex_style(hwnd, current & !WS_EX_NOACTIVATE)?;
            }

            if SetForegroundWindow(hwnd) == 0 {
                // `AllowSetForegroundWindow` for this process fails exactly when this process
                // may not take the foreground (see Rune's `platform/win32/cloak.rs`).
                if AllowSetForegroundWindow(GetCurrentProcessId()) == 0 {
                    return Err(
                        "Windows no permitió al panel tomar el primer plano: el gesto debe ser del usuario."
                            .to_string(),
                    );
                }
                if SetForegroundWindow(hwnd) == 0 {
                    return Err("Windows no permitió al panel tomar el primer plano.".to_string());
                }
            }
            if GetForegroundWindow() != hwnd {
                // Another window kept it; do not claim the keyboard is armed.
                return Err("El panel no quedó en primer plano; el teclado no se armó.".to_string());
            }

            SetFocus(hwnd);
            if GetFocus() != hwnd {
                return Err("Windows no dio el foco del teclado al panel.".to_string());
            }
            Ok(())
        }
    })
}
