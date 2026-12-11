use rune::{WindowHandle, raw_window_handle::RawWindowHandle};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, RECT, SetLastError,
    },
    Graphics::{
        Dwm::{
            DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_TRANSITIONS_FORCEDISABLED,
            DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmFlush, DwmSetWindowAttribute,
        },
        Gdi::{
            CreateRoundRectRgn, DeleteObject, MONITOR_DEFAULTTONULL, MonitorFromWindow,
            SetWindowRgn,
        },
    },
    System::Threading::{CreateMutexW, GetCurrentProcessId},
    UI::{
        HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
            SetProcessDpiAwarenessContext,
        },
        Input::KeyboardAndMouse::{GetFocus, SetFocus},
        Shell::ShellExecuteW,
        WindowsAndMessaging::*,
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

/// Physical pixels per logical point for `dpi`. 0 (a window that cannot be queried) falls back
/// to 96 dpi, the same floor Rune's placement uses.
pub(crate) fn dpi_scale(dpi: u32) -> f64 {
    f64::from(if dpi == 0 { 96 } else { dpi }) / 96.0
}

/// Physical pixels of a client size in points at `dpi`, rounded the way Rune rounds
/// (`outer_size_for_content`) and never zero: Windows refuses a zero-sized window.
pub(crate) fn client_pixels(width_pt: f32, height_pt: f32, dpi: u32) -> (i32, i32) {
    let scale = dpi_scale(dpi);
    (
        (f64::from(width_pt.max(0.0)) * scale).round().max(1.0) as i32,
        (f64::from(height_pt.max(0.0)) * scale).round().max(1.0) as i32,
    )
}

/// What this window's own frame adds around its client area (`outer - client`), measured
/// instead of assumed: 0 for a borderless window, 24 x 64 px at 175 % for a captioned one.
/// Clamped at zero so an odd measurement never makes the fit shrink the client.
pub(crate) fn non_client_size(outer: (i32, i32), client: (i32, i32)) -> (i32, i32) {
    ((outer.0 - client.0).max(0), (outer.1 - client.1).max(0))
}

/// Outer size to ask Windows for so the client measures exactly `width_pt x height_pt` at
/// `dpi` with this window's frame, or `None` when it already does: the idempotent case, which
/// is also the one a framed window (Ajustes) and a fixed Rune take.
pub(crate) fn plan_client_fit(
    width_pt: f32,
    height_pt: f32,
    dpi: u32,
    outer: (i32, i32),
    client: (i32, i32),
) -> Option<(i32, i32)> {
    let frame = non_client_size(outer, client);
    let wanted = client_pixels(width_pt, height_pt, dpi);
    let target = (wanted.0 + frame.0, wanted.1 + frame.1);
    (target != outer).then_some(target)
}

/// Borrows the top-level `HWND` of any of our windows for the duration of `f`.
fn with_window_hwnd<R>(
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

// ---------------------------------------------------------------------------
// Rounded window silhouette (FRAME-ROUND-01)
//
// Cada vista pinta una tarjeta redondeada encima de una raíz que llena todo el
// cliente. En una ventana opaca y sin marco eso deja un cuadrado exterior
// visible bajo el redondeo interior. DWM redondea las ventanas
// WS_POPUP + WS_EX_TOOLWINDOW en Windows 11 (`DWMWA_WINDOW_CORNER_PREFERENCE`):
// probado en Windows 11 26H2 a 175 %, el primer píxel de fondo aparece en la
// diagonal a 6 px, o sea un radio de ~20 px frente a los 21 px (12 pt) de la
// tarjeta. Pero ese radio es una preferencia del sistema que no se puede
// consultar ni fijar: a otra escala o versión la diferencia entre las dos
// curvas dejaría una banda visible, y Windows 10 no redondea en absoluto. La
// alternativa fiable en todas las versiones y para ventanas tool es una región
// de ventana con el radio exacto de la tarjeta.
// ---------------------------------------------------------------------------

/// Radio físico, en píxeles, de la región redondeada: `radius_pt` escalado por
/// el DPI de la ventana, redondeado y nunca menor que 1 (radio 0 sería un
/// rectángulo).
pub(crate) fn region_radius_px(radius_pt: f32, dpi: u32) -> i32 {
    let radius = if radius_pt.is_finite() {
        radius_pt.max(0.0)
    } else {
        0.0
    };
    (f64::from(radius) * dpi_scale(dpi)).round().max(1.0) as i32
}

/// Geometría `(ancho, alto, diámetro)` de la región para una ventana de
/// `size` px con radio `radius_px`.
///
/// `CreateRoundRectRgn` trata el rectángulo como semiabierto (x2/y2 exclusivos),
/// de ahí el +1 de la documentación de Win32; el diámetro es el doble del radio.
pub(crate) fn round_region(size: (i32, i32), radius_px: i32) -> (i32, i32, i32) {
    let radius = radius_px.max(1);
    (
        size.0.max(1) + 1,
        size.1.max(1) + 1,
        radius.saturating_mul(2),
    )
}

/// Recorta la silueta nativa de `window` a un rectángulo redondeado de
/// `radius_pt` con `SetWindowRgn`, para que el relleno cuadrado de la raíz no
/// asome bajo la tarjeta redondeada.
///
/// Es idempotente y se puede reaplicar tras cada cambio de tamaño o de DPI: la
/// región va en píxeles físicos y Windows no la escala con la ventana. Debe
/// correr en el hilo de UI de Rune, el dueño de la ventana; una ventana cerrada
/// o una región rechazada devuelven `Err` sin pánico.
///
/// No se usa en ventanas con marco nativo (Ajustes): ahí DWM ya redondea el
/// marco con [`request_rounded_corners`] y una región recortaría la barra de
/// título.
pub fn round_window(window: &WindowHandle, radius_pt: f32) -> Result<(), String> {
    with_window_hwnd(window, |hwnd| {
        // SAFETY: read-only queries, one GDI region creation and one SetWindowRgn on a live
        // top-level window borrowed for this call, on the thread that owns it. On success the
        // system owns the region; only the failure path deletes it.
        unsafe {
            if IsWindow(hwnd) == 0 {
                return Err("La ventana ya no existe.".to_string());
            }
            let mut outer = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &mut outer) == 0 {
                return Err("Windows no pudo medir la ventana.".to_string());
            }
            let size = (outer.right - outer.left, outer.bottom - outer.top);
            let radius = region_radius_px(radius_pt, GetDpiForWindow(hwnd));
            let (width, height, diameter) = round_region(size, radius);
            let region = CreateRoundRectRgn(0, 0, width, height, diameter, diameter);
            if region.is_null() {
                return Err("Windows no pudo crear la región redondeada.".to_string());
            }
            if SetWindowRgn(hwnd, region, 1) == 0 {
                DeleteObject(region);
                return Err("Windows no pudo aplicar la región redondeada.".to_string());
            }
            // El borde nativo de 1 px (claro en tema claro incluso sobre una
            // tarjeta oscura) sería el único borde exterior que queda: se pide a
            // DWM que no lo pinte. En Windows 10 el atributo no existe y el
            // error se ignora: la región ya recorta la silueta.
            let none: u32 = DWMWA_COLOR_NONE;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR as u32,
                std::ptr::from_ref(&none).cast(),
                std::mem::size_of_val(&none) as u32,
            );
            Ok(())
        }
    })
}

/// Pide a DWM esquinas redondeadas para una ventana que conserva su marco
/// nativo (Ajustes).
///
/// Las ventanas sin marco usan [`round_window`]: DWM las redondea con un radio
/// del sistema que no se puede fijar ni consultar, así que no garantiza la
/// curva de la tarjeta. En Windows 10 el atributo no existe y DWM devuelve
/// error; el marco se queda cuadrado.
pub fn request_rounded_corners(window: &WindowHandle) -> Result<(), String> {
    with_window_hwnd(window, |hwnd| {
        let preference: i32 = DWMWCP_ROUND;
        // SAFETY: `preference` is a live i32 and the attribute expects exactly its size;
        // `hwnd` is a live top-level window borrowed on its own thread.
        let status = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                std::ptr::from_ref(&preference).cast(),
                std::mem::size_of_val(&preference) as u32,
            )
        };
        if status < 0 {
            Err(format!("DWM no redondeó la ventana ({status:#x})"))
        } else {
            Ok(())
        }
    })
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

pub fn sync_compositor() -> Result<(), String> {
    // SAFETY: no parameters; used on the background thread after hiding our surface.
    let status = unsafe { DwmFlush() };
    if status < 0 {
        Err(format!(
            "No se pudo sincronizar el escritorio ({status:#x})"
        ))
    } else {
        Ok(())
    }
}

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
/// Reads `HKCU\Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\\AppsUseLightTheme`,
/// the same value Windows Settings writes. `fallback` is Rune's
/// `Cx::system_dark()`, used when the registry cannot be read and in tests:
/// the suite never touches the user's real registry.
pub fn system_theme_dark(fallback: bool) -> bool {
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
    use crate::ui::{PANEL_SIZE, PANEL_SIZE_EXPANDED};

    /// 175 %, the scale the panel was measured at (PNL-05).
    const DPI_175: u32 = 168;
    /// 150 %, the intermediate scale Windows offers on the same displays.
    const DPI_150: u32 = 144;

    /// Client height of each panel variant with the notice band, derived from the constants
    /// it is built from so these tests cannot drift again when `PANEL_SIZE` moves.
    fn banded_panel_heights() -> (f32, f32) {
        (
            crate::panel_view::panel_height(PANEL_SIZE.1, true),
            crate::panel_view::panel_height(PANEL_SIZE_EXPANDED.1, true),
        )
    }

    #[test]
    fn points_become_physical_pixels_at_the_window_dpi() {
        assert_eq!(dpi_scale(0), 1.0, "un dpi ilegible cae a 96");
        assert_eq!(dpi_scale(96), 1.0);
        assert_eq!(dpi_scale(DPI_175), 1.75);
        assert_eq!(client_pixels(PANEL_SIZE.0, PANEL_SIZE.1, 96), (572, 176));
        assert_eq!(
            client_pixels(PANEL_SIZE.0, PANEL_SIZE.1, DPI_175),
            (1001, 308),
            "176 pt a 175 % son 308 px exactos"
        );
        assert_eq!(client_pixels(0.0, 0.0, 96), (1, 1), "Windows no admite 0");
    }

    #[test]
    fn the_notice_band_is_37_pt_tall_for_both_panels_at_175_percent() {
        let (band, expanded) = banded_panel_heights();
        assert_eq!(band, 213.0, "WIN-01 fija 176 + 37 con banda");
        assert_eq!(expanded, 245.0, "WIN-01 fija 208 + 37 con banda");
        // 213 * 1,75 = 372,75 -> 373; 245 * 1,75 = 428,75 -> 429.
        assert_eq!(client_pixels(PANEL_SIZE.0, band, DPI_175), (1001, 373));
        assert_eq!(
            client_pixels(PANEL_SIZE_EXPANDED.0, expanded, DPI_175),
            (1001, 429)
        );
    }

    #[test]
    fn panel_and_expanded_client_at_150_percent_come_from_client_pixels() {
        // 572 -> 858; 176 -> 264; 213 -> 319,5 -> 320; 208 -> 312; 245 -> 367,5 -> 368.
        let (band, expanded) = banded_panel_heights();
        assert_eq!(
            client_pixels(PANEL_SIZE.0, PANEL_SIZE.1, DPI_150),
            (858, 264)
        );
        assert_eq!(client_pixels(PANEL_SIZE.0, band, DPI_150), (858, 320));
        assert_eq!(
            client_pixels(PANEL_SIZE_EXPANDED.0, PANEL_SIZE_EXPANDED.1, DPI_150),
            (858, 312)
        );
        assert_eq!(
            client_pixels(PANEL_SIZE_EXPANDED.0, expanded, DPI_150),
            (858, 368)
        );
    }

    #[test]
    fn borderless_window_removes_the_frame_rune_added() {
        // Medida real de PNL-05: rect == cliente a 168 dpi; el panel nuevo pide 572 x 213 pt.
        let band = banded_panel_heights().0;
        let outer = (1179, 542);
        let client = (1179, 542);
        assert_eq!(
            non_client_size(outer, client),
            (0, 0),
            "borderless: no-cliente real 0"
        );
        assert_eq!(
            plan_client_fit(PANEL_SIZE.0, band, DPI_175, outer, client),
            Some((1001, 373)),
            "el cliente pedido, sin los 24 x 64 px del marco teórico"
        );
    }

    #[test]
    fn an_exact_client_is_a_no_op() {
        let band = banded_panel_heights().0;
        let outer = (1001, 373);
        let client = (1001, 373);
        assert_eq!(
            plan_client_fit(PANEL_SIZE.0, band, DPI_175, outer, client),
            None,
            "idempotente: aplicar el ajuste dos veces no cambia nada"
        );
        assert_eq!(
            plan_client_fit(
                PANEL_SIZE.0,
                PANEL_SIZE.1,
                DPI_175,
                (1001, 308),
                (1001, 308)
            ),
            None
        );
    }

    #[test]
    fn a_framed_window_keeps_its_own_borders_and_is_left_alone() {
        // 24 x 64 px es el marco medido con `AdjustWindowRectExForDpi` a 168 dpi: con él, un
        // cliente de 800 x 640 pt ya es el correcto y el ajuste no toca la ventana.
        let outer = (1424, 1184);
        let client = (1400, 1120);
        assert_eq!(non_client_size(outer, client), (24, 64));
        assert_eq!(plan_client_fit(800.0, 640.0, DPI_175, outer, client), None);
    }

    #[test]
    fn negative_measurements_never_shrink_the_client() {
        assert_eq!(non_client_size((100, 100), (120, 130)), (0, 0));
        assert_eq!(
            plan_client_fit(
                PANEL_SIZE_EXPANDED.0,
                PANEL_SIZE_EXPANDED.1,
                96,
                (0, 0),
                (0, 0)
            ),
            Some((572, 208)),
            "sin medida todavía: se pide el tamaño exacto"
        );
    }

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
    #[test]
    fn rounded_region_radius_scales_with_the_window_dpi() {
        assert_eq!(region_radius_px(12.0, 96), 12);
        assert_eq!(
            region_radius_px(12.0, DPI_175),
            21,
            "12 pt a 175 % son 21 px"
        );
        assert_eq!(
            region_radius_px(14.0, DPI_175),
            25,
            "14 * 1,75 = 24,5 -> 25"
        );
        assert_eq!(region_radius_px(0.0, 96), 1, "radio 0 sería un rectángulo");
        assert_eq!(
            region_radius_px(f32::NAN, 96),
            1,
            "un radio ilegible no entra en pánico"
        );
        assert_eq!(region_radius_px(-5.0, 96), 1);
    }

    #[test]
    fn rounded_region_covers_the_whole_window_half_open() {
        // 572 x 176 pt a 175 % con radio 21 px: rectángulo semiabierto +1 y diámetro 42.
        assert_eq!(round_region((1001, 308), 21), (1002, 309, 42));
        assert_eq!(round_region((0, 0), 0), (2, 2, 2), "nunca una región vacía");
        assert_eq!(
            round_region((10, 10), i32::MAX),
            (11, 11, i32::MAX),
            "el diámetro satura en vez de desbordar"
        );
    }
}
