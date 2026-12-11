//! Tamaño exacto del área de cliente para ventanas sin marco (SIZE-01).

use rune::WindowHandle;
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::RECT,
    UI::{
        HiDpi::GetDpiForWindow,
        WindowsAndMessaging::{
            GetClientRect, GetWindowRect, IsIconic, IsZoomed, SWP_NOACTIVATE, SWP_NOMOVE,
            SWP_NOOWNERZORDER, SWP_NOZORDER, SetWindowPos,
        },
    },
};

use super::window::with_window_hwnd;
use crate::platform::geometry::plan_client_fit;

// ---------------------------------------------------------------------------
// Exact client size for borderless windows (SIZE-01)
//
// Rune sizes a window with `AdjustWindowRectExForDpi` of a *theoretical* captioned style
// (`platform/win32/placement.rs:104` -> `frame::restored_borders`, `frame.rs:731`), even when
// the window is borderless and its real non-client area is zero. At 175 % that inflates the
// client by 24 x 64 px: at the time PNL-05 measured it the panel asked 660 x 273 pt and got
// 673.7 x 309.7 pt; since WIN-01 the panel asks 572 x 213 pt (176 + 37) and the inflation is the
// same 24 x 64 px, so the helpers stay necessary. These
// helpers measure the *actual* non-client delta of the window in question and resize so the
// client is exactly the requested size, which is idempotent and becomes a no-op once Rune is
// fixed.
// ---------------------------------------------------------------------------

/// Sizes `window` so its **client area** measures exactly `width_pt x height_pt` at the
/// window's current DPI.
///
/// Measures the window's real non-client delta with `GetWindowRect`/`GetClientRect` instead of
/// trusting a theoretical frame (see the section comment above), so it corrects Rune's
/// inflation for borderless windows without touching framed ones, and turns into a no-op once
/// the client is already exact, including after Rune itself is fixed. It never moves the
/// window, never reorders it and never activates it, so the caller keeps the position it
/// placed.
///
/// No-op for a minimized or maximized window: the OS owns that size. Best effort and
/// panic-free: a closed window, a refused measurement or a refused `SetWindowPos` come back as
/// `Err`. Must run on Rune's UI thread, the thread that owns the native window.
pub fn fit_client_size(window: &WindowHandle, width_pt: f32, height_pt: f32) -> Result<(), String> {
    with_window_hwnd(window, |hwnd| {
        // SAFETY: read-only queries and one `SetWindowPos` on a live top-level window borrowed
        // for this call, on the thread that owns it.
        unsafe {
            if IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 {
                return Ok(());
            }
            let mut client = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetClientRect(hwnd, &mut client) == 0 {
                return Err("Windows no pudo medir el área de cliente.".to_string());
            }
            let mut outer = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &mut outer) == 0 {
                return Err("Windows no pudo medir el tamaño de la ventana.".to_string());
            }
            let size = |r: RECT| (r.right - r.left, r.bottom - r.top);
            let Some(target) = plan_client_fit(
                width_pt,
                height_pt,
                GetDpiForWindow(hwnd),
                size(outer),
                size(client),
            ) else {
                return Ok(());
            };
            let applied = SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                target.0,
                target.1,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
            if applied == 0 {
                return Err("Windows no pudo ajustar el tamaño de la ventana.".to_string());
            }
            Ok(())
        }
    })
}
