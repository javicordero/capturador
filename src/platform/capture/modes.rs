//! Additional capture modes for the existing physical-pixel Windows pipeline.
//!
//! This module is intended to be registered as a child of `capture` (for
//! example, `#[path = "capture_modes.rs"] pub mod capture_modes;` inside
//! `src/capture.rs`) so it can reuse the parent's GDI engine. It does not
//! contain a second screen-capture or color-conversion implementation.
//!
//! # Modes
//!
//! * [`CaptureMode::Region`] delegates to [`super::select_region`], retaining
//!   its frozen virtual-desktop overlay, cancellation, and teardown contract.
//! * [`CaptureMode::Window`] shows a temporary fullscreen **event-capturing**
//!   picking overlay; it does not take a screenshot/frozen background or create
//!   an opaque cover. Visible, restored top-level windows are enumerated in
//!   z-order, excluding this process and the shell's desktop/taskbar windows
//!   (`Progman`, `WorkerW`, `Shell_TrayWnd`, `Shell_SecondaryTrayWnd`), so
//!   clicking bare desktop or the taskbar counts as empty space instead of
//!   silently capturing the whole virtual desktop. The first matching window
//!   under the pointer receives a cyan hover frame. A left **click**, or
//!   **Enter** while hovering, selects; clicks/releases are consumed and are
//!   **not** delivered to the target application. Empty-space clicks/Enter keep
//!   picking; own-process, invisible, minimized, cloaked, and shell windows are
//!   skipped. **Escape**, close, `WM_CANCELMODE`, display/DPI
//!   change, focus loss, or app `WM_QUIT` cancels; cancellation returns
//!   `Ok(None)`. The overlay and all capture state are removed; mouse capture
//!   and keyboard/foreground focus are released/restored conditionally without
//!   overriding newer user focus; cursor shape is restored. No cursor position,
//!   click, key, window affinity/exclusion, capture preference, app setting, or
//!   other system preference is changed. Caller hiding of own surfaces remains
//!   separate; own windows cannot be picked.
//!
//!   The overlay is a `WS_EX_LAYERED` window whose content is presented with
//!   `UpdateLayeredWindow` as a top-down 32-bpp premultiplied-alpha surface: the
//!   whole client is a veil at alpha 1 (0.4 %, visually imperceptible) and the
//!   hover frame is drawn at full alpha. It deliberately uses **no colour key**:
//!   Windows hit-tests layered windows per pixel, and colour-keyed **and**
//!   alpha-0 pixels *let mouse messages through*. A magenta colour key therefore
//!   made the whole overlay click-through — `WM_MOUSEMOVE`/`WM_LBUTTONDOWN`
//!   never arrived, no hover frame could be shown, and the click activated and
//!   pressed controls in the window underneath. `LWA_ALPHA` is not used either,
//!   because it applies one alpha to the entire window: a veil faint enough to
//!   be imperceptible would make the hover frame invisible. Both properties
//!   (mouse capture on every pixel and a visible frame) need per-pixel alpha.
//!
//!   Per-window eligibility (`IsWindowVisible`, shell class, DWM cloaking,
//!   own-process ownership) is cached per `HWND` for one pick session and reused
//!   for up to 250 ms, so a mouse-move storm does not repeat DWM round-trips for
//!   every top-level window; `IsIconic` and the window rectangle are still read
//!   live so minimize/restore and moving windows stay correct. Hover feedback
//!   repaints only the 1 px frame ring that changed (the old one erased, the new
//!   one drawn) instead of the whole virtual desktop, and a mouse move that keeps
//!   the same target paints nothing. `UpdateLayeredWindow` uploads the surface,
//!   so its size is checked against the parent snapshot budget before the
//!   overlay is created. This caching changes no window, setting, or persisted
//!   state and is not observable outside the picker session.
//!   The rectangle is read with `GetWindowRect`, preferring DWM
//!   `DWMWA_EXTENDED_FRAME_BOUNDS` when available, in signed physical pixels;
//!   no clamping/rescaling. The result contains currently visible screen
//!   pixels inside those bounds after removing the picker. Pixels that are
//!   occluded, off-screen, protected/DRM, accelerated/fullscreen exclusive,
//!   or otherwise unavailable to BitBlt cannot be recovered; `PrintWindow` is
//!   deliberately not used. A selected window that closes or cannot be read
//!   returns `Err`, not silent cancellation. An overlay paint failure, including
//!   the very first paint when the picker opens, also returns `Err`; only
//!   `Escape`, close, `WM_CANCELMODE`, display/DPI change, focus loss, or app
//!   `WM_QUIT` produce the `Ok(None)` cancellation documented below. The
//!   picker's initial click cannot leak to another app. Callers must hide own
//!   windows if their pixels would otherwise appear in the later screen
//!   snapshot.
//! * [`CaptureMode::Monitor`] captures `rcMonitor` (the whole monitor, not just
//!   the work area) for the active monitor containing the pointer. Windows'
//!   `MONITOR_DEFAULTTONEAREST` selects the nearest monitor if the pointer is
//!   in a hole or off-screen. "Selected monitor" is not a separate implicit
//!   choice: this contract has no monitor argument, so pointer-under monitor is
//!   the deterministic choice. Pointer `GetCursorPos` failure is an error.
//! * [`CaptureMode::Primary`] captures all of the primary monitor. Windows
//!   marks it with `MONITORINFOF_PRIMARY`; its origin is `(0, 0)`, but no
//!   coordinates are clamped to zero. `rcWork` is not used.
//! * [`CaptureMode::Desktop`] captures the complete virtual desktop rectangle:
//!   `SM_XVIRTUALSCREEN`, `SM_YVIRTUALSCREEN`, `SM_CXVIRTUALSCREEN`, and
//!   `SM_CYVIRTUALSCREEN`. The origin may be negative, coordinates are not
//!   truncated, inactive/off-screen areas are not invented, and pixels not
//!   covered by any active monitor are black when monitor enumeration is
//!   available. Monitor holes and bounding-box space remain in the image.
//!
//! # Geometry, DPI, resolution, output, and limits
//!
//! Every rectangle is in physical pixels. The process must already use
//! per-monitor DPI awareness v2 (or better): [`capture`] requests it, exactly as
//! region capture does, and returns `Err` in **every** mode when the calling
//! thread ends up in any other awareness, instead of silently capturing
//! DPI-virtualised (smaller/blurrier) geometry; the request cannot retrofit an
//! already-DPI-aware process, so that case fails closed. No logical-DIP or
//! percentage scaling, resampling, HDR conversion, colour-management, cursor
//! sprite, or resolution reduction is performed. `i32` signed source origins
//! (including negative monitor coordinates) and positive `u32` output extents
//! are preserved. Window/monitor sizes are not inferred from DPI; they come
//! from Win32 physical-pixel rectangles.
//!
//! Successful output is an opaque top-down RGBA [`super::Region`]:
//! `width` and `height` are unscaled pixels and
//! `rgba.len() == width * height * 4`. Source-position metadata is not part of
//! `Region`. Screen rectangles are snapshotted once; no stability is promised
//! if a window, monitor, display, or other window changes during selection or
//! immediately before capture. The parent snapshot limit (currently 128 MiB
//! per DIB) is checked for the selected output rectangle; huge dimensions fail
//! closed rather than truncate. Actual BitBlt/DWM availability, allocation,
//! driver, secure-desktop, and hardware limits still apply. SDR screen content
//! already composed by DWM is what BitBlt can read. Output processing is not
//! HDR-preserving. Cancellation creates no partial output. Errors are returned
//! as `Err(String)`, not converted to cancellation.
//!
//! `Ok(None)` means user cancellation (`Escape`, or region-selection
//! cancellation inherited from [`super::select_region`]). No screen pixels are
//! read for a cancelled `Window` selection. Batch/clipboard/preferences and
//! other caller state are untouched by this module. Caller visibility/focus
//! restoration and hiding own surfaces remain the caller's responsibility.
//! This module makes no phase-1 flicker change.
//!
//! No real windows are created by tests in this module and no test captures the
//! screen, synthesizes input, or presses keys.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "geometría y ayudas de captura ejercitadas por las pruebas; el binario usa un subconjunto"
    )
)]
use std::collections::HashMap;
use std::mem::size_of;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetMonitorInfoW,
    HBITMAP, HDC, HGDIOBJ, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO,
    MonitorFromPoint, SelectObject,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetCursorPos, GetSystemMetrics, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, MONITORINFOF_PRIMARY,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, ULW_ALPHA,
    UPDATELAYEREDWINDOWINFO, UpdateLayeredWindowIndirect,
};

pub use super::CaptureMode;

/// Capture one `mode`, returning `Ok(None)` only for user cancellation.
///
/// On success, `Region.width` / `Region.height` are unscaled physical pixels,
/// `Region.rgba` is opaque top-down RGBA with `width * height * 4` bytes, and
/// no source origin is added. `Region` does not contain PNG-encoded data.
pub fn capture(mode: CaptureMode) -> Result<Option<super::Region>, String> {
    match mode {
        CaptureMode::Region => super::select_region(),
        CaptureMode::Window => {
            // Hard requirement, exactly as region capture: physical-pixel
            // geometry. `Err` (fail closed) instead of a DPI-virtualised
            // capture; the request cannot retrofit an aware process (D-01).
            super::ensure_per_monitor_v2()?;
            let Some(hwnd) = pick_window()? else {
                return Ok(None);
            };
            let rect = window_screen_rect(hwnd)?;
            capture_screen_rect(rect).map(Some)
        }
        CaptureMode::Monitor => {
            // Hard requirement, exactly as region capture: physical-pixel
            // geometry. `Err` (fail closed) instead of a DPI-virtualised
            // capture; the request cannot retrofit an aware process (D-01).
            super::ensure_per_monitor_v2()?;
            capture_screen_rect(monitor_rect_under_pointer()?).map(Some)
        }
        CaptureMode::Primary => {
            // Hard requirement, exactly as region capture: physical-pixel
            // geometry. `Err` (fail closed) instead of a DPI-virtualised
            // capture; the request cannot retrofit an aware process (D-01).
            super::ensure_per_monitor_v2()?;
            capture_screen_rect(primary_monitor_rect()?).map(Some)
        }
        CaptureMode::Desktop => {
            // Hard requirement, exactly as region capture: physical-pixel
            // geometry. `Err` (fail closed) instead of a DPI-virtualised
            // capture; the request cannot retrofit an aware process (D-01).
            super::ensure_per_monitor_v2()?;
            capture_screen_rect(virtual_desktop_rect()?).map(Some)
        }
    }
}

// ---------------------------------------------------------------------------
// Pure checked geometry (unit tested; no Win32)
// ---------------------------------------------------------------------------

/// Half-open exclusive-coordinate source rectangle converted to origin + size.
///
/// `left` / `top` are signed physical pixels and may be negative. `width` and
/// `height` are positive physical-pixel extents. Right/bottom inputs are
/// exclusive, matching Win32 `RECT`, `MONITORINFO.rcMonitor`, and `GetWindowRect`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ScreenRect {
    left: i32,
    top: i32,
    width: u32,
    height: u32,
}

fn rect_from_exclusive(
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    context: &str,
) -> Result<ScreenRect, String> {
    let width_i64 = i64::from(right) - i64::from(left);
    let height_i64 = i64::from(bottom) - i64::from(top);
    if width_i64 <= 0 || height_i64 <= 0 {
        return Err(format!(
            "{context}: empty or reversed rectangle ({left},{top})-({right},{bottom})"
        ));
    }
    if width_i64 > i64::from(i32::MAX) || height_i64 > i64::from(i32::MAX) {
        return Err(format!(
            "{context}: dimensions exceed i32::MAX ({width_i64}x{height_i64})"
        ));
    }

    let width = u32::try_from(width_i64)
        .map_err(|_| format!("{context}: width {width_i64} cannot be represented"))?;
    let height = u32::try_from(height_i64)
        .map_err(|_| format!("{context}: height {height_i64} cannot be represented"))?;
    Ok(ScreenRect {
        left,
        top,
        width,
        height,
    })
}

fn win_rect_from_exclusive(rect: RECT, context: &str) -> Result<ScreenRect, String> {
    rect_from_exclusive(rect.left, rect.top, rect.right, rect.bottom, context)
}

fn win_rect_is_non_empty(rect: RECT) -> bool {
    rect.left < rect.right && rect.top < rect.bottom
}

fn checked_output_dimensions(rect: ScreenRect) -> Result<(i32, i32), String> {
    if rect.width == 0 || rect.height == 0 {
        return Err("capture rectangle has zero extent".to_string());
    }
    let width_i32 = i32::try_from(rect.width)
        .map_err(|_| format!("capture width {} exceeds i32::MAX", rect.width))?;
    let height_i32 = i32::try_from(rect.height)
        .map_err(|_| format!("capture height {} exceeds i32::MAX", rect.height))?;
    super::check_snapshot_size(rect.width, rect.height)?;
    Ok((width_i32, height_i32))
}

fn desktop_rect_from_metrics(
    origin_x: i32,
    origin_y: i32,
    width: i32,
    height: i32,
) -> Result<ScreenRect, String> {
    if width <= 0 || height <= 0 {
        return Err(format!(
            "virtual screen size unavailable (SM_CXVIRTUALSCREEN={width}, SM_CYVIRTUALSCREEN={height})"
        ));
    }
    let width_u32 = u32::try_from(width).map_err(|_| format!("virtual width {width} invalid"))?;
    let height_u32 =
        u32::try_from(height).map_err(|_| format!("virtual height {height} invalid"))?;
    Ok(ScreenRect {
        left: origin_x,
        top: origin_y,
        width: width_u32,
        height: height_u32,
    })
}

/// `true` only when Win32 proves that `hwnd` belongs to this process.
///
/// Unknown/invalid ownership fails closed for the window-picking exclusion.
fn window_is_own_or_unknown_process(hwnd: HWND) -> bool {
    let mut process_id = 0_u32;
    // SAFETY: `hwnd` comes from Win32; `process_id` is a valid out-pointer;
    // no pointee reference crosses a reentrant call. Invalid HWND returns 0.
    let thread_id = unsafe { GetWindowThreadProcessId(hwnd, &mut process_id) };
    let process_id = (thread_id != 0).then_some(process_id);
    process_is_own_or_unknown(process_id, std::process::id())
}

fn process_is_own_or_unknown(process_id: Option<u32>, current_process_id: u32) -> bool {
    match process_id {
        Some(process_id) => process_id == 0 || process_id == current_process_id,
        None => true,
    }
}

/// Top-level shell classes that must never become the pick target.
///
/// `Progman` owns the desktop, `WorkerW` hosts wallpaper/shell views, and the
/// taskbar is `Shell_TrayWnd` (per-monitor bars use `Shell_SecondaryTrayWnd`).
/// All of them are visible, uncloaked and cover desktop space, so without this
/// filter *every* click on bare desktop or on the taskbar selected "the whole
/// virtual desktop" instead of being treated as empty space (W-03). Excluding
/// them is the explicit decision: the picker selects *windows*, and the full
/// desktop already has its own [`CaptureMode::Desktop`].
fn class_name_is_shell_excluded(name: &str) -> bool {
    [
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
    ]
    .iter()
    .any(|excluded| name.eq_ignore_ascii_case(excluded))
}

/// Window class name, or `None` when Win32 cannot report it (invalid `HWND`).
fn window_class_name(hwnd: HWND) -> Option<String> {
    // Class names are limited to 256 characters; 64 UTF-16 units cover every
    // name compared above, and a truncated name simply never matches.
    let mut buffer = [0_u16; 64];
    // SAFETY: `hwnd` comes from `EnumWindows`; `buffer` is a valid writable
    // array of `buffer.len()` UTF-16 units; the window is inspected read-only
    // and no reference is produced across the call.
    let len = unsafe { GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    let len = usize::try_from(len).ok()?;
    if len == 0 {
        return None;
    }
    let len = len.min(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..len]))
}

fn window_is_shell_class(hwnd: HWND) -> bool {
    window_class_name(hwnd).is_some_and(|name| class_name_is_shell_excluded(&name))
}

// ---------------------------------------------------------------------------
// Screen rectangles: reuse parent GDI snapshot + conversion
// ---------------------------------------------------------------------------

fn capture_screen_rect(rect: ScreenRect) -> Result<super::Region, String> {
    let (width_i32, height_i32) = checked_output_dimensions(rect)?;

    let origin = super::PointI::new(rect.left, rect.top);
    let monitors = super::monitor_rects();
    let dib = super::capture_virtual_desktop(origin, rect.width, rect.height, &monitors)?;

    // `capture_virtual_desktop` returns exactly `rect.width × rect.height`;
    // crop the full frame through the parent's tested BGRX→opaque-RGBA path.
    let output_rect = super::RectI::new(0, 0, width_i32, height_i32);
    let rgba = super::crop_dib_bgra_to_rgba(&dib, output_rect)?;
    Ok(super::Region {
        width: rect.width,
        height: rect.height,
        rgba,
    })
}

fn os_error(context: &str) -> String {
    format!("{context}: {}", std::io::Error::last_os_error())
}

fn monitor_info(hmonitor: HMONITOR, context: &str) -> Result<MONITORINFO, String> {
    if hmonitor.is_null() {
        return Err(format!("{context}: no monitor returned"));
    }
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: `hmonitor` is a Win32 monitor handle; `info.cbSize` is correct;
    // `info` remains valid for the synchronous call; no references are held
    // across any callback.
    let ok = unsafe { GetMonitorInfoW(hmonitor, &mut info) };
    if ok == 0 {
        return Err(os_error(&format!("{context}: GetMonitorInfoW failed")));
    }
    Ok(info)
}

fn monitor_rect_under_pointer() -> Result<ScreenRect, String> {
    let mut point = POINT::default();
    // SAFETY: `point` is a valid out-pointer; no other invariants are required.
    let ok = unsafe { GetCursorPos(&mut point) };
    if ok == 0 {
        return Err(os_error("monitor under pointer: GetCursorPos failed"));
    }

    // `point` may contain negative coordinates. No i16 truncation or clamping.
    // SAFETY: `MonitorFromPoint` accepts any i32 point; flags are documented;
    // returned HMONITOR is only inspected, never destroyed.
    let hmonitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
    let info = monitor_info(hmonitor, "monitor under pointer")?;
    win_rect_from_exclusive(info.rcMonitor, "monitor under pointer")
}

fn primary_monitor_rect() -> Result<ScreenRect, String> {
    // Primary monitor always includes virtual-screen origin `(0,0)`. Request no
    // fallback first; `MONITORINFOF_PRIMARY`, not pointer location, proves it.
    // SAFETY: point `(0,0)`, documented `MONITOR_DEFAULTTONULL`; HMONITOR not
    // destroyed; no other invariants.
    let hmonitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTONULL) };
    let info = monitor_info(hmonitor, "primary monitor")?;
    if info.dwFlags & MONITORINFOF_PRIMARY == 0 {
        return Err("primary monitor: Windows did not return MONITORINFOF_PRIMARY".to_string());
    }
    win_rect_from_exclusive(info.rcMonitor, "primary monitor")
}

fn virtual_desktop_rect() -> Result<ScreenRect, String> {
    // SAFETY: `GetSystemMetrics` has no preconditions; returned values are i32
    // physical pixels when per-monitor DPI awareness is active. No truncation.
    let (origin_x, origin_y, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    desktop_rect_from_metrics(origin_x, origin_y, width, height)
}

// ---------------------------------------------------------------------------
// Window picking: Win32 only; no own overlay / no focus / no global keyboard
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyDecision {
    Wait,
    Confirm,
    Cancel,
}

fn key_down_action(virtual_key: u32) -> KeyDecision {
    if virtual_key == u32::from(VK_ESCAPE) {
        KeyDecision::Cancel
    } else if virtual_key == u32::from(VK_RETURN) {
        KeyDecision::Confirm
    } else {
        KeyDecision::Wait
    }
}

fn rect_contains_point(rect: RECT, point: POINT) -> bool {
    rect.left < rect.right
        && rect.top < rect.bottom
        && point.x >= rect.left
        && point.x < rect.right
        && point.y >= rect.top
        && point.y < rect.bottom
}

fn screen_rect_to_client(rect: RECT, origin_x: i32, origin_y: i32) -> RECT {
    // Window rectangles and virtual-screen origin are both i32 physical pixels;
    // no i16 truncation. Saturate only drawing offsets if a malformed rect would
    // otherwise overflow; Win32 valid rectangles cannot need that fallback.
    RECT {
        left: rect.left.saturating_sub(origin_x),
        top: rect.top.saturating_sub(origin_y),
        right: rect.right.saturating_sub(origin_x),
        bottom: rect.bottom.saturating_sub(origin_y),
    }
}

/// Win32 `EnumWindowsProc` control flow, as a pure value so the return mapping
/// is unit testable without creating a window or touching the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EnumScan {
    /// Window inspected and skipped: keep enumerating the z-order.
    Continue,
    /// Match stored in the scan: stop enumerating.
    Stop,
}

/// Maps [`EnumScan`] to the `EnumWindowsProc` `BOOL` contract.
///
/// `EnumWindows` continues while the callback returns **non-zero** and stops on
/// **zero**. The previous code returned the opposite for `Continue` and `Stop`,
/// so enumeration aborted at the first skipped window and the picker only ever
/// saw the topmost one.
fn enum_proc_result(scan: EnumScan) -> i32 {
    match scan {
        EnumScan::Continue => 1,
        EnumScan::Stop => 0,
    }
}

/// One `EnumWindows` pass: the pointer under test plus the z-order-first match.
///
/// `facts` is the session classification cache and may be null (no caching).
/// It is a raw pointer, not a reference, because no Rust reference may be live
/// across the Win32 calls made from the callback.
struct WindowScan {
    point: POINT,
    facts: *mut WindowFactsCache,
    found: HWND,
    rect: RECT,
}

unsafe extern "system" fn enum_window_find(hwnd: HWND, data: LPARAM) -> i32 {
    // No panic may cross Win32 FFI. A failed inspection skips only that window
    // and keeps enumerating instead of aborting the rest of the z-order.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scan_window(hwnd, data)));
    enum_proc_result(result.unwrap_or(EnumScan::Continue))
}

fn scan_window(hwnd: HWND, data: LPARAM) -> EnumScan {
    if hwnd.is_null() || data == 0 {
        return EnumScan::Continue;
    }
    // SAFETY: `data` is the live `WindowScan` passed to `EnumWindows`, which
    // invokes this callback synchronously. Copy `point` and the cache pointer;
    // hold no reference across DWM/Win32 calls.
    let scan_ptr = data as *mut WindowScan;
    let point = unsafe { (*scan_ptr).point };
    let facts_ptr = unsafe { (*scan_ptr).facts };

    if !window_is_eligible(facts_ptr, hwnd) {
        return EnumScan::Continue;
    }

    // Cheap USER32 bounds before the DWM frame: `GetWindowRect` is a local call,
    // `DWMWA_EXTENDED_FRAME_BOUNDS` is a DWM round-trip. The cheap rectangle is
    // the same size or larger (it includes the invisible resize border), so no
    // window is missed; the exact DWM frame still decides the hit, and a point
    // inside only the invisible border simply falls through to the window below.
    let Some(cheap_rect) = window_cheap_rect(hwnd) else {
        return EnumScan::Continue;
    };
    if !rect_contains_point(cheap_rect, point) {
        return EnumScan::Continue;
    }
    let Ok(rect) = window_exclusive_rect(hwnd) else {
        return EnumScan::Continue;
    };
    if !rect_contains_point(rect, point) {
        return EnumScan::Continue;
    }

    // SAFETY: `scan_ptr` still valid; no references are live; write only
    // result scalars + RECT. Reacquire immediately for each write block.
    unsafe {
        (*scan_ptr).found = hwnd;
        (*scan_ptr).rect = rect;
    }
    EnumScan::Stop
}

/// Cached, per-`HWND` eligibility facts for one pick session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WindowFacts {
    visible: bool,
    cloaked: bool,
    own_process: bool,
    /// Desktop/taskbar shell window (class-name based, see
    /// [`class_name_is_shell_excluded`]).
    shell: bool,
    checked_at: Instant,
}

/// How long a cached classification is reused before it is re-queried.
///
/// This keeps DWM/Win32 queries off the `WM_MOUSEMOVE` path while still noticing
/// a window that is shown, hidden, or cloaked during a long pick session.
const WINDOW_FACTS_TTL: Duration = Duration::from_millis(250);

/// Hard cap so `HWND` churn during a session cannot grow the map without bound.
const WINDOW_FACTS_CACHE_LIMIT: usize = 4096;

impl WindowFacts {
    fn is_stale(self, now: Instant) -> bool {
        match now.checked_duration_since(self.checked_at) {
            Some(age) => age >= WINDOW_FACTS_TTL,
            // Timestamp in the future means the clock misbehaved: re-query.
            None => true,
        }
    }

    /// Windows that must never be picked. Minimize state is deliberately not
    /// cached (see [`window_is_eligible`]) because it changes interactively.
    fn is_skippable(self) -> bool {
        !self.visible || self.cloaked || self.own_process || self.shell
    }
}

#[derive(Default)]
struct WindowFactsCache {
    entries: HashMap<HWND, WindowFacts>,
}

impl WindowFactsCache {
    fn facts_for(&mut self, hwnd: HWND, now: Instant) -> WindowFacts {
        self.facts_for_with(hwnd, now, query_window_facts)
    }

    /// Cache-aware lookup; `query` is injectable so the hit/expiry policy is
    /// unit tested without calling Win32.
    fn facts_for_with(
        &mut self,
        hwnd: HWND,
        now: Instant,
        query: impl FnOnce(HWND, Instant) -> WindowFacts,
    ) -> WindowFacts {
        if let Some(facts) = self.entries.get(&hwnd) {
            if !facts.is_stale(now) {
                return *facts;
            }
        }
        let facts = query(hwnd, now);
        if self.entries.len() >= WINDOW_FACTS_CACHE_LIMIT {
            self.entries.clear();
        }
        self.entries.insert(hwnd, facts);
        facts
    }
}

fn query_window_facts(hwnd: HWND, now: Instant) -> WindowFacts {
    // SAFETY: read-only inspection of a top-level HWND supplied by
    // `EnumWindows`; `hwnd` is not retained; invalidation returns false/0.
    let visible = unsafe { IsWindowVisible(hwnd) } != 0;
    let own_process = window_is_own_or_unknown_process(hwnd);
    // Both the class read and the cloaking round-trip are pointless once the
    // cheap checks already rule the window out.
    let interactive = visible && !own_process;
    let shell = interactive && window_is_shell_class(hwnd);
    // Cloaking is a DWM round-trip: ask only when the cheap checks cannot
    // already skip the window.
    let cloaked = interactive && !shell && window_is_cloaked(hwnd);
    WindowFacts {
        visible,
        cloaked,
        own_process,
        shell,
        checked_at: now,
    }
}

/// `false` when `hwnd` can never be the pick target right now.
fn window_is_eligible(facts_ptr: *mut WindowFactsCache, hwnd: HWND) -> bool {
    let now = Instant::now();
    let facts = if facts_ptr.is_null() {
        query_window_facts(hwnd, now)
    } else {
        // SAFETY: the picker owns the cache for the whole session; the pointer
        // is only dereferenced for this call and no reference is retained
        // across the Win32 calls it makes.
        unsafe { (*facts_ptr).facts_for(hwnd, now) }
    };
    if facts.is_skippable() {
        return false;
    }
    // Minimize/restore happens interactively; do not serve it from the cache.
    // SAFETY: read-only on a live HWND; no reference is produced.
    let iconic = unsafe { IsIconic(hwnd) } != 0;
    !iconic
}

fn window_is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0_u32;
    // SAFETY: `DWMWA_CLOAKED` expects a `u32`; `cloaked` is a valid out-buffer
    // for this synchronous call; `hwnd` is inspected read-only.
    let ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            windows_sys::Win32::Graphics::Dwm::DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        )
    };
    ok >= 0 && cloaked != 0
}

/// First non-own, visible, restored window in enumeration z-order containing
/// `point`, using the same DWM/`GetWindowRect` bounds used for capture.
///
/// `facts_ptr` is the pick session's classification cache, or null.
fn window_at(facts_ptr: *mut WindowFactsCache, point: POINT) -> Option<(HWND, RECT)> {
    let mut scan = WindowScan {
        point,
        facts: facts_ptr,
        found: std::ptr::null_mut(),
        rect: RECT::default(),
    };
    let data = (&mut scan as *mut WindowScan) as LPARAM;
    // SAFETY: `EnumWindows` invokes `enum_window_find` synchronously. `scan`
    // remains live, initialized, uniquely accessed through `data`, and no
    // reference to it or to the cache is held across the call. The callback now
    // follows the Win32 BOOL contract (non-zero = continue), so the first
    // matching window in z-order ends the enumeration.
    unsafe { EnumWindows(Some(enum_window_find), data) };
    if scan.found.is_null() {
        None
    } else {
        Some((scan.found, scan.rect))
    }
}

// -------------------- event-capturing layered picker -----------------------

static WINDOW_PICK_CLASS_COUNTER: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Alpha of the near-invisible veil painted over the desktop.
///
/// The picker must **capture** mouse input so the selection click never reaches
/// the window underneath (W-01). Windows hit-tests a layered window per pixel
/// and lets mouse messages through colour-keyed pixels and pixels whose alpha is
/// zero, so the previous magenta colour key made the whole overlay
/// click-through: no `WM_MOUSEMOVE`/`WM_LBUTTONDOWN`, no hover frame, and the
/// click activated the application below. Any non-zero alpha keeps the pixel on
/// our side of the hit test; `1` is the smallest, i.e. the least visible (0.4 %
/// black, imperceptible) value that does so.
const PICKER_VEIL_ALPHA: u8 = 1;

/// Premultiplied 32-bpp pixel for a `WS_EX_LAYERED` surface.
///
/// `UpdateLayeredWindow` with `AC_SRC_ALPHA` requires premultiplied BGRA; a
/// non-premultiplied colour would render too bright. Memory order is B, G, R, A,
/// so the machine value is `B | G << 8 | R << 16 | A << 24` (little-endian).
fn premultiplied_pixel(red: u8, green: u8, blue: u8, alpha: u8) -> u32 {
    let scale = |channel: u8| -> u32 {
        // Round to nearest; exact for 0 and 255 and never above `alpha`.
        (u32::from(channel) * u32::from(alpha) + 127) / 255
    };
    scale(blue) | (scale(green) << 8) | (scale(red) << 16) | (u32::from(alpha) << 24)
}

/// `true` when Windows will deliver mouse messages for this pixel.
///
/// Only alpha 0 (and colour-keyed pixels, which are not used) is click-through.
fn pixel_receives_mouse_events(pixel: u32) -> bool {
    (pixel >> 24) as u8 != 0
}

fn picker_veil_pixel() -> u32 {
    premultiplied_pixel(0, 0, 0, PICKER_VEIL_ALPHA)
}

fn picker_frame_pixel() -> u32 {
    premultiplied_pixel(0, 255, 255, 255) // opaque cyan, B = G = 255, R = 0
}

fn picker_bitmap_info(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // negative = top-down rows
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..BITMAPINFOHEADER::default()
        },
        ..BITMAPINFO::default()
    }
}

/// Clips a client-space rectangle to a `width`×`height` surface.
///
/// Returns `None` when nothing of the rectangle is inside, so callers never
/// compute an empty or reversed loop range. `i64` keeps `i32` edges (which the
/// saturating conversions may push to the extremes) overflow-free.
fn clip_client_rect(rect: RECT, width: i32, height: i32) -> Option<RECT> {
    if width <= 0 || height <= 0 {
        return None;
    }
    let left = i64::from(rect.left).max(0);
    let top = i64::from(rect.top).max(0);
    let right = i64::from(rect.right).min(i64::from(width));
    let bottom = i64::from(rect.bottom).min(i64::from(height));
    if left >= right || top >= bottom {
        return None;
    }
    Some(RECT {
        left: left as i32,
        top: top as i32,
        right: right as i32,
        bottom: bottom as i32,
    })
}

/// Field-by-field `RECT` equality (the FFI type has no usable derive contract).
fn rect_eq(a: RECT, b: RECT) -> bool {
    a.left == b.left && a.top == b.top && a.right == b.right && a.bottom == b.bottom
}

/// Dirty region for a hover-frame change, in client (source) coordinates.
///
/// Returns `None` when the frame did not change (nothing must be uploaded) and
/// otherwise the union of the previous and next frames, clipped to the surface.
/// Only that union is re-uploaded to DWM instead of the whole virtual desktop.
fn frame_change_dirty(
    previous: Option<RECT>,
    next: Option<RECT>,
    width: i32,
    height: i32,
) -> Option<RECT> {
    match (previous, next) {
        (None, None) => None,
        (Some(old), Some(new)) if rect_eq(old, new) => None,
        (old, new) => {
            let union = match (old, new) {
                (Some(a), Some(b)) => RECT {
                    left: a.left.min(b.left),
                    top: a.top.min(b.top),
                    right: a.right.max(b.right),
                    bottom: a.bottom.max(b.bottom),
                },
                (Some(a), None) | (None, Some(a)) => a,
                (None, None) => return None,
            };
            clip_client_rect(union, width, height)
        }
    }
}

/// The four 1 px edges of `rect` (exclusive coordinates, top/bottom/left/right).
///
/// A ring instead of a filled rectangle keeps the whole repaint (and any later
/// clear of the old frame) proportional to the frame's perimeter.
fn frame_edge_rects(rect: RECT) -> [RECT; 4] {
    [
        // Top and bottom rows span the full width.
        RECT {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.top.saturating_add(1),
        },
        RECT {
            left: rect.left,
            top: rect.bottom.saturating_sub(1),
            right: rect.right,
            bottom: rect.bottom,
        },
        RECT {
            left: rect.left,
            top: rect.top,
            right: rect.left.saturating_add(1),
            bottom: rect.bottom,
        },
        RECT {
            left: rect.right.saturating_sub(1),
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        },
    ]
}

/// Layered picker surface: one top-down 32-bpp premultiplied BGRA DIB section,
/// presented to DWM with `UpdateLayeredWindow`.
///
/// Per-pixel alpha is the only way to get both properties the picker needs at
/// once: a veil so faint it is imperceptible *yet* hit-testable (`alpha != 0`),
/// and a fully opaque hover frame. `LWA_COLORKEY` cannot express that (keyed
/// pixels are click-through) and `LWA_ALPHA` applies a single alpha to the whole
/// window, so a faint veil would also make the frame invisible.
struct PickerSurface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    /// `width * height` premultiplied BGRA pixels, owned by `bitmap`.
    pixels: *mut u32,
    width: i32,
    height: i32,
    /// Frame ring currently drawn in `pixels` (client space, unclipped).
    drawn_frame: Option<RECT>,
}

impl PickerSurface {
    /// Veiled `width × height` surface: every pixel already hit-testable.
    fn new(width: i32, height: i32) -> Result<Self, String> {
        if width <= 0 || height <= 0 {
            return Err("window picker: empty overlay surface".to_string());
        }
        let info = picker_bitmap_info(width, height);
        // SAFETY: `CreateCompatibleDC(NULL)` yields a memory DC (checked for
        // NULL); `CreateDIBSection` receives a valid `BITMAPINFO`, a writable
        // out-pointer, a NULL section handle and offset 0. On success `bits`
        // points to `width * height * 4` bytes owned by the bitmap.
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return Err(os_error("CreateCompatibleDC(window picker) failed"));
            }
            let mut surface = Self {
                dc,
                bitmap: std::ptr::null_mut(),
                previous: std::ptr::null_mut(),
                pixels: std::ptr::null_mut(),
                width,
                height,
                drawn_frame: None,
            };

            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            if bitmap.is_null() {
                return Err(os_error("CreateDIBSection(window picker) failed"));
            }
            surface.bitmap = bitmap; // `surface` Drop deletes it on the error paths below.
            if bits.is_null() {
                return Err(os_error("CreateDIBSection(window picker): no bits"));
            }
            surface.pixels = bits.cast::<u32>();
            let previous = SelectObject(dc, bitmap);
            if !super::gdi_obj_ok(previous) {
                return Err(os_error("SelectObject(window picker DIB) failed"));
            }
            surface.previous = previous;

            let client = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            };
            surface.fill_rect(client, picker_veil_pixel());
            Ok(surface)
        }
    }

    /// Fills `rect` (client space) with `pixel`, clipped to the surface.
    fn fill_rect(&mut self, rect: RECT, pixel: u32) {
        if self.pixels.is_null() {
            return;
        }
        let Some(clip) = clip_client_rect(rect, self.width, self.height) else {
            return;
        };
        let width = self.width as usize;
        for y in clip.top..clip.bottom {
            let row = y as usize * width;
            for x in clip.left..clip.right {
                // SAFETY: the clip guarantees `row + x < width * height`; the
                // buffer is owned by `bitmap`, live for `&mut self`.
                unsafe { *self.pixels.add(row + x as usize) = pixel };
            }
        }
    }

    fn fill_ring(&mut self, rect: RECT, pixel: u32) {
        for edge in frame_edge_rects(rect) {
            self.fill_rect(edge, pixel);
        }
    }

    /// Replaces the drawn hover frame: erases the previous ring, draws the new one.
    ///
    /// Returns the client-space rectangle that actually changed (the union of
    /// both padded rings, clipped), or `None` when the frame is unchanged, so
    /// callers can re-present only those pixels.
    fn set_frame(&mut self, next: Option<RECT>) -> Option<RECT> {
        let previous = self.drawn_frame;
        let dirty = frame_change_dirty(previous, next, self.width, self.height);
        if dirty.is_none() {
            return None;
        }
        if let Some(previous) = previous {
            self.fill_ring(previous, picker_veil_pixel());
        }
        match next {
            Some(rect) => {
                self.fill_ring(rect, picker_frame_pixel());
                self.drawn_frame = Some(rect);
            }
            None => self.drawn_frame = None,
        }
        dirty
    }

    /// Uploads the surface to DWM. No window message is dispatched by this call.
    ///
    /// `dirty` limits the transferred source region with
    /// `UpdateLayeredWindowIndirect` so a hover change does not re-upload the
    /// whole virtual desktop; `None` uploads everything (first presentation).
    fn present(&self, hwnd: HWND, dirty: Option<RECT>) -> bool {
        if hwnd.is_null() || self.dc.is_null() {
            return false;
        }
        let size = SIZE {
            cx: self.width,
            cy: self.height,
        };
        let source = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let dirty_ptr = dirty
            .as_ref()
            .map_or(std::ptr::null(), |rect| rect as *const RECT);
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            hdcDst: std::ptr::null_mut(),
            pptDst: std::ptr::null(),
            psize: &size,
            hdcSrc: self.dc,
            pptSrc: &source,
            crKey: 0,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: dirty_ptr,
        };
        // SAFETY: `hwnd` is the live layered picker; `dc` holds the DIB;
        // `info` points at live locals for the synchronous call; `pptDst` is
        // NULL so the window keeps the position/size given to
        // `CreateWindowExW`, and `prcDirty` (when set) is inside the surface.
        let ok = unsafe { UpdateLayeredWindowIndirect(hwnd, &info) };
        ok != 0
    }
}

impl Drop for PickerSurface {
    fn drop(&mut self) {
        // SAFETY: every handle came from a successful creation in `new`;
        // restoring the previous bitmap before deleting ours keeps the DC
        // consistent, and `Drop` runs once per surface. Nulls are skipped.
        unsafe {
            if !self.dc.is_null() {
                if super::gdi_obj_ok(self.previous) {
                    SelectObject(self.dc, self.previous);
                }
                if !self.bitmap.is_null() {
                    DeleteObject(self.bitmap);
                }
                DeleteDC(self.dc);
            }
        }
    }
}

struct WindowPickClass {
    name: Vec<u16>,
    instance: windows_sys::Win32::Foundation::HINSTANCE,
}

impl WindowPickClass {
    fn new() -> Result<Self, String> {
        // SAFETY: NULL module name returns this process's HMODULE; no invariants.
        let instance = unsafe {
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null())
        };
        if instance.is_null() {
            return Err(os_error("GetModuleHandleW(NULL) failed"));
        }

        let id = WINDOW_PICK_CLASS_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name = wide(&format!("CapturadorPickWindow_{}_{id}", std::process::id()));
        let wc = windows_sys::Win32::UI::WindowsAndMessaging::WNDCLASSEXW {
            cbSize: size_of::<windows_sys::Win32::UI::WindowsAndMessaging::WNDCLASSEXW>() as u32,
            style: windows_sys::Win32::UI::WindowsAndMessaging::CS_DBLCLKS,
            lpfnWndProc: Some(window_pick_wndproc),
            hInstance: instance,
            // SAFETY: `IDC_CROSS` names a shared system cursor; never destroyed.
            hCursor: unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::LoadCursorW(
                    std::ptr::null_mut(),
                    windows_sys::Win32::UI::WindowsAndMessaging::IDC_CROSS,
                )
            },
            lpszClassName: name.as_ptr(),
            ..windows_sys::Win32::UI::WindowsAndMessaging::WNDCLASSEXW::default()
        };

        // SAFETY: `wc` is initialized; `name` is NUL-terminated UTF-16 alive
        // for the call; `RegisterClassExW` copies the class name.
        let atom = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::RegisterClassExW(&wc) };
        if atom == 0 {
            return Err(os_error("RegisterClassExW(window picker) failed"));
        }
        Ok(Self { name, instance })
    }
}

impl Drop for WindowPickClass {
    fn drop(&mut self) {
        // SAFETY: `name` owns NUL-terminated UTF-16; instance came from
        // `GetModuleHandleW`. All windows of this class have been destroyed.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::UnregisterClassW(
                self.name.as_ptr(),
                self.instance,
            )
        };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WindowPickOutcome {
    Pending,
    Selected(HWND),
    Cancelled,
    Failed,
}

impl WindowPickOutcome {
    fn cancel(&mut self) {
        *self = Self::Cancelled;
    }
}

struct WindowPickState {
    origin_x: i32,
    origin_y: i32,
    width: i32,
    height: i32,
    hovered: Option<(HWND, RECT)>,
    left_button_down: bool,
    done: bool,
    outcome: WindowPickOutcome,
    /// Per-`HWND` eligibility cache for this pick session only.
    facts: WindowFactsCache,
    /// Layered premultiplied-alpha surface presented with `UpdateLayeredWindow`.
    /// `None` only in pure unit tests, which never create GDI objects.
    surface: Option<PickerSurface>,
}

/// Idempotent, like region capture's `cancel`: a hard paint failure never
/// overwrites a selection that was already confirmed (`done`).
fn fail_pick(ctx: &mut WindowPickState) {
    if ctx.done {
        return;
    }
    ctx.hovered = None;
    ctx.left_button_down = false;
    ctx.outcome = WindowPickOutcome::Failed;
    ctx.done = true;
}

unsafe fn fail_ctx(ctx_ptr: *mut WindowPickState) {
    if !ctx_ptr.is_null() {
        // SAFETY: caller ensures validity and no live pointee references;
        // `fail_pick` makes no reentrant calls.
        let ctx = unsafe { &mut *ctx_ptr };
        fail_pick(ctx);
    }
}

/// Idempotent, like region capture's `cancel`: once `done` is set (a selection
/// was confirmed, or an earlier cancel/failure happened) a later
/// activate/close/display/capture-change message must not turn `Selected` into
/// `Cancelled` (R4-03/FG-08).
fn cancel_pick(ctx: &mut WindowPickState) {
    if ctx.done {
        return;
    }
    ctx.hovered = None;
    ctx.left_button_down = false;
    ctx.outcome.cancel();
    ctx.done = true;
}

unsafe fn cancel_ctx(ctx_ptr: *mut WindowPickState) {
    if !ctx_ptr.is_null() {
        // SAFETY: caller ensures pointer validity and no live pointee refs;
        // `cancel_pick` itself makes no reentrant calls.
        let ctx = unsafe { &mut *ctx_ptr };
        cancel_pick(ctx);
    }
}

fn release_capture_if_ours(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    // SAFETY: `GetCapture` returns current capture or NULL. Release only if
    // currently held by `hwnd`, which belongs to this thread.
    unsafe {
        if windows_sys::Win32::UI::Input::KeyboardAndMouse::GetCapture() == hwnd {
            windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
        }
    }
}

fn cursor_pos() -> Option<POINT> {
    let mut point = POINT::default();
    // SAFETY: `point` is valid; no other invariants. Failure means no hover
    // update/click target, never a fabricated coordinate.
    let ok = unsafe { GetCursorPos(&mut point) };
    (ok != 0).then_some(point)
}

/// Padding around a hover frame so its 1 px border is fully invalidated even
/// when the frame lands exactly on a pixel boundary.
const HOVER_FRAME_PAD: i32 = 2;

fn inflate_rect(rect: RECT, pad: i32) -> RECT {
    RECT {
        left: rect.left.saturating_sub(pad),
        top: rect.top.saturating_sub(pad),
        right: rect.right.saturating_add(pad),
        bottom: rect.bottom.saturating_add(pad),
    }
}

/// Client-space (overlay) rectangle occupied by a hover frame, padded so the
/// border is not left behind by a partial repaint.
fn hover_client_rect(rect: RECT, origin_x: i32, origin_y: i32) -> RECT {
    inflate_rect(
        screen_rect_to_client(rect, origin_x, origin_y),
        HOVER_FRAME_PAD,
    )
}

/// Compares hover targets field by field; `RECT`/`HWND` equality is spelled out
/// so the comparison is explicit (and unit testable) rather than relying on FFI
/// type derives.
fn hover_target_eq(left: Option<(HWND, RECT)>, right: Option<(HWND, RECT)>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some((left_hwnd, left_rect)), Some((right_hwnd, right_rect))) => {
            left_hwnd == right_hwnd
                && left_rect.left == right_rect.left
                && left_rect.top == right_rect.top
                && left_rect.right == right_rect.right
                && left_rect.bottom == right_rect.bottom
        }
        _ => false,
    }
}

/// Repaints the layered surface: erases the previous frame ring, draws the
/// current one, and presents the result.
///
/// Returns `false` when there is no surface (pure unit tests) or when
/// `UpdateLayeredWindow` failed; callers turn that into a hard error, never into
/// a silent cancellation.
unsafe fn repaint_picker(hwnd: HWND, ctx_ptr: *mut WindowPickState) -> bool {
    if hwnd.is_null() || ctx_ptr.is_null() {
        return false;
    }
    // SAFETY: `ctx_ptr` is valid. The surface pointer is taken for this call
    // only and `UpdateLayeredWindow` dispatches no window messages, so no
    // reference into `WindowPickState` survives a reentrant callback.
    let surface_ptr = unsafe {
        (*ctx_ptr)
            .surface
            .as_mut()
            .map_or(std::ptr::null_mut(), |surface| {
                surface as *mut PickerSurface
            })
    };
    if surface_ptr.is_null() {
        return false;
    }
    let (origin_x, origin_y, hovered) =
        unsafe { ((*ctx_ptr).origin_x, (*ctx_ptr).origin_y, (*ctx_ptr).hovered) };
    let frame = hovered.map(|(_, rect)| screen_rect_to_client(rect, origin_x, origin_y));
    // SAFETY: `surface_ptr` came from the live `Option` and the borrows above
    // have ended; no references are held across the two calls.
    let dirty = unsafe { (*surface_ptr).set_frame(frame) };
    if dirty.is_none() {
        return true; // unchanged frame: no upload at all
    }
    unsafe { (*surface_ptr).present(hwnd, dirty) }
}

unsafe fn update_hover(hwnd: HWND, ctx_ptr: *mut WindowPickState) {
    if ctx_ptr.is_null() {
        return;
    }
    // SAFETY: caller ensures `ctx_ptr` valid. Only a raw pointer is handed to
    // `window_at`, and no reference into `WindowPickState` is held across the
    // Win32/DWM calls it makes.
    let facts_ptr = unsafe { &mut (*ctx_ptr).facts as *mut WindowFactsCache };
    let picked = match cursor_pos() {
        Some(point) => window_at(facts_ptr, point),
        // No coordinate: never invent one, and never keep a stale target.
        None => None,
    };
    let previous = unsafe { (*ctx_ptr).hovered };
    if hover_target_eq(previous, picked) {
        return; // same target: nothing to repaint
    }
    // SAFETY: pointer still valid; scalar write, no references retained.
    unsafe { (*ctx_ptr).hovered = picked };
    // Only the two frame rings change: the old one is erased and the new one
    // drawn inside the surface, then one presentation. No full-desktop fill.
    if !unsafe { repaint_picker(hwnd, ctx_ptr) } {
        // A surface that cannot be presented is a hard error, never a silent
        // cancellation (`done` already true is left untouched by `fail_pick`).
        unsafe { fail_ctx(ctx_ptr) };
    }
}

unsafe fn confirm_hovered(ctx_ptr: *mut WindowPickState) {
    if ctx_ptr.is_null() {
        return;
    }
    // SAFETY: caller ensures `ctx_ptr` valid; copy `Option` (pointer + RECT)
    // before returning; no pointee reference is held across return/reentrancy.
    let selected = unsafe { (*ctx_ptr).hovered.map(|(hwnd, _)| hwnd) };
    if let Some(selected) = selected {
        // `window_at` already checked; `window_screen_rect` rechecks current
        // validity/rectangle after picking. A vanished window returns Err,
        // not silent cancellation or a return to picking.
        unsafe {
            (*ctx_ptr).done = true;
            (*ctx_ptr).outcome = WindowPickOutcome::Selected(selected);
        }
    }
}

unsafe extern "system" fn window_pick_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        window_pick_wndproc_inner(hwnd, msg, wparam, lparam)
    }));
    match result {
        Ok(value) => value,
        Err(_) => {
            // Never unwind across FFI. Best-effort cancel; `pick_window`
            // teardown remains responsible for hooks/capture/box reclamation.
            let ctx_ptr = unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
                    hwnd,
                    windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                )
            } as *mut WindowPickState;
            unsafe { fail_ctx(ctx_ptr) };
            release_capture_if_ours(hwnd);
            0
        }
    }
}

unsafe fn window_pick_wndproc_inner(
    hwnd: HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    if msg == WM_CREATE {
        let create = lparam as *const CREATESTRUCTW;
        if !create.is_null() {
            // SAFETY: WM_CREATE `lparam` points to CREATESTRUCTW; `lpCreateParams`
            // is the Box pointer passed to CreateWindowExW. Scalar copied out.
            let params = unsafe { (*create).lpCreateParams } as *mut WindowPickState;
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, params as isize) };
        }
        return 0;
    }
    if msg == WM_DESTROY {
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
        return 0;
    }

    let ctx_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowPickState;
    if ctx_ptr.is_null() {
        // SAFETY: forwarded unchanged to Windows; no pointee references.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    match msg {
        WM_PAINT => {
            let mut ps = windows_sys::Win32::Graphics::Gdi::PAINTSTRUCT::default();
            // SAFETY: `ps` valid; `hwnd` valid; no ctx ref held. EndPaint runs
            // only after BeginPaint success and after `repaint_picker` returned.
            let hdc = unsafe { windows_sys::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps) };
            if hdc.is_null() {
                unsafe { fail_ctx(ctx_ptr) };
            } else {
                // Content lives in the per-pixel-alpha DIB uploaded by
                // `UpdateLayeredWindow`; WM_PAINT only re-presents it.
                let painted = unsafe { repaint_picker(hwnd, ctx_ptr) };
                unsafe { windows_sys::Win32::Graphics::Gdi::EndPaint(hwnd, &ps) };
                if !painted && !unsafe { (*ctx_ptr).done } {
                    unsafe { fail_ctx(ctx_ptr) };
                }
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_SETCURSOR => {
            // SAFETY: shared system cursor; no owned cursor; no references.
            let cross = unsafe { LoadCursorW(std::ptr::null_mut(), IDC_CROSS) };
            if !cross.is_null() {
                unsafe { SetCursor(cross) };
            }
            1
        }
        WM_MOUSEMOVE => {
            unsafe { update_hover(hwnd, ctx_ptr) };
            0
        }
        WM_LBUTTONDOWN => {
            unsafe { update_hover(hwnd, ctx_ptr) };
            unsafe { (*ctx_ptr).left_button_down = true };
            // SAFETY: `hwnd` owning thread; `SetCapture` may reenter. No ctx
            // references held; no pointee read/write after this call.
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::SetCapture(hwnd) };
            0 // swallow: never forward this click to the target app
        }
        WM_LBUTTONUP => {
            // SAFETY: read scalar; no references across reentrant calls.
            let left_button_down = unsafe { (*ctx_ptr).left_button_down };
            unsafe { (*ctx_ptr).left_button_down = false };
            if left_button_down {
                unsafe { update_hover(hwnd, ctx_ptr) };
                release_capture_if_ours(hwnd); // reentrant; no references held
                // Re-read `done`; release may reenter and cancel.
                if !unsafe { (*ctx_ptr).done } {
                    unsafe { confirm_hovered(ctx_ptr) };
                }
            }
            0 // swallow matching release as well
        }
        WM_RBUTTONDOWN | WM_RBUTTONUP => 0, // consumed; right-click is not cancellation
        WM_KEYDOWN => {
            let key = u32::try_from(wparam).unwrap_or(u32::MAX);
            match key_down_action(key) {
                KeyDecision::Cancel => {
                    unsafe { cancel_ctx(ctx_ptr) };
                    release_capture_if_ours(hwnd);
                }
                KeyDecision::Confirm => {
                    unsafe { update_hover(hwnd, ctx_ptr) };
                    if !unsafe { (*ctx_ptr).done } {
                        unsafe { confirm_hovered(ctx_ptr) };
                    }
                }
                KeyDecision::Wait => {}
            }
            0
        }
        WM_CANCELMODE => {
            unsafe { cancel_ctx(ctx_ptr) };
            release_capture_if_ours(hwnd);
            0
        }
        WM_CLOSE => {
            unsafe { cancel_ctx(ctx_ptr) };
            release_capture_if_ours(hwnd);
            0
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            unsafe { cancel_ctx(ctx_ptr) };
            release_capture_if_ours(hwnd);
            0
        }
        WM_ACTIVATE => {
            let active = u32::try_from(wparam & 0xFFFF).unwrap_or(u32::MAX);
            if active == WA_INACTIVE {
                unsafe { cancel_ctx(ctx_ptr) };
                release_capture_if_ours(hwnd);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe fn shutdown_window_pick(
    hwnd: HWND,
    ctx_ptr: *mut WindowPickState,
    prev_foreground: HWND,
    prev_focus: HWND,
    prev_cursor: *mut std::ffi::c_void,
) -> Result<WindowPickOutcome, String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    release_capture_if_ours(hwnd);

    // Sample ownership immediately BEFORE `DestroyWindow`. Never override a
    // newer user focus change. No pointee references are held across calls.
    let overlay_is_foreground = unsafe { GetForegroundWindow() } == hwnd;
    let overlay_has_focus =
        unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() } == hwnd;

    // SAFETY: `hwnd` valid; `DestroyWindow` called once on owning thread;
    // `ctx_ptr` remains owned by caller and receives synchronous WM_DESTROY.
    unsafe { DestroyWindow(hwnd) };

    if overlay_is_foreground {
        if !prev_foreground.is_null() && prev_foreground != hwnd {
            unsafe { SetForegroundWindow(prev_foreground) };
        }
        if overlay_has_focus && !prev_focus.is_null() {
            // SAFETY: best-effort restoration matching Windows policy; only
            // called when our overlay owned focus immediately before teardown.
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(prev_focus) };
        }
    }
    if !prev_cursor.is_null() {
        unsafe { SetCursor(prev_cursor) }; // shape only; cursor never moved
    }

    // SAFETY: `ctx_ptr` from Box::into_raw; window destroyed; no dispatch will
    // touch it; caller no longer aliases it. Reclaim exactly once.
    let ctx_final = unsafe { Box::from_raw(ctx_ptr) };
    let outcome = ctx_final.outcome;
    let was_cancelled = !matches!(outcome, WindowPickOutcome::Selected(_));
    drop(ctx_final);

    // Remove hover/border + restore compositing before any screen snapshot.
    // SAFETY: no parameters; no window or screen data read by this call.
    let flushed = unsafe { windows_sys::Win32::Graphics::Dwm::DwmFlush() };
    if flushed < 0 && !was_cancelled {
        return Err(format!("window picker: DwmFlush failed ({flushed:#x})"));
    }
    Ok(outcome)
}

/// Fullscreen transparent, event-capturing picker. No click is forwarded.
///
/// Feedback is a cyan hover frame around the rectangle that will be captured.
/// **Click** a visible window, or hover it and press **Enter**, to select;
/// **Escape**, close, cancellation, display/DPI change, or focus
/// loss cancels. Enter/click on empty space keeps picking. Own-process windows
/// (including this overlay) and invisible/minimized/cloaked windows are skipped.
/// The overlay itself obscures no screen pixels (near-invisible per-pixel
/// alpha veil); it is removed before capture. No screenshot/frozen snapshot, preference, capture
/// exclusion, window affinity, or persistent focus change is involved.
///
/// Cancellation is the only source of `Ok(None)`; an overlay that cannot be
/// painted (including its first paint while opening) returns `Err`.
fn pick_window() -> Result<Option<HWND>, String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    let desktop = virtual_desktop_rect()?;
    let width = i32::try_from(desktop.width)
        .map_err(|_| "window picker: virtual width exceeds i32::MAX".to_string())?;
    let height = i32::try_from(desktop.height)
        .map_err(|_| "window picker: virtual height exceeds i32::MAX".to_string())?;
    if width <= 0 || height <= 0 {
        return Err("window picker: empty virtual desktop".to_string());
    }

    // Save but do not alter external/application preferences. Conditional
    // restoration mirrors region capture and never overrides newer user focus.
    let (prev_foreground, prev_focus, prev_cursor) = unsafe {
        (
            GetForegroundWindow(),
            windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus(),
            GetCursor(),
        )
    };

    let class = WindowPickClass::new()?;
    // The per-pixel-alpha surface is uploaded whole via UpdateLayeredWindow, so
    // cap it to the same snapshot budget before creating the overlay.
    super::check_snapshot_size(desktop.width, desktop.height)?;

    let empty = wide("");
    let surface = PickerSurface::new(width, height)?;
    let ctx_ptr = Box::into_raw(Box::new(WindowPickState {
        origin_x: desktop.left,
        origin_y: desktop.top,
        width,
        height,
        hovered: None,
        left_button_down: false,
        done: false,
        outcome: WindowPickOutcome::Pending,
        facts: WindowFactsCache::default(),
        surface: Some(surface),
    }));

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            class.name.as_ptr(),
            empty.as_ptr(),
            WS_POPUP,
            desktop.left,
            desktop.top,
            width,
            height,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            class.instance,
            ctx_ptr.cast::<std::ffi::c_void>(),
        )
    };
    if hwnd.is_null() {
        // SAFETY: Box::into_raw owned `ctx_ptr`; window creation failed, no
        // window received WM_CREATE; reclaim once. `class` unregisters on drop.
        unsafe { drop(Box::from_raw(ctx_ptr)) };
        return Err(os_error("CreateWindowExW(window picker) failed"));
    }

    // Present the near-invisible veil before showing the window. This uses
    // per-pixel alpha (not a color key): every pixel keeps alpha != 0 so the
    // overlay receives mouse messages and the selection click never reaches the
    // window underneath. A present failure is a hard error, never cancellation.
    let presented = unsafe {
        (*ctx_ptr)
            .surface
            .as_ref()
            .is_some_and(|surface| surface.present(hwnd, None))
    };
    if !presented {
        let _ = unsafe {
            shutdown_window_pick(hwnd, ctx_ptr, prev_foreground, prev_focus, prev_cursor)
        };
        return Err("window picker: failed to present picking overlay".to_string());
    }

    unsafe { ShowWindow(hwnd, SW_SHOW) };
    let _ = unsafe { SetForegroundWindow(hwnd) }; // best effort; verify below
    let _ = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(hwnd) };
    let activated = unsafe { GetForegroundWindow() } == hwnd
        || unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() } == hwnd;
    if !activated {
        let _ = unsafe {
            shutdown_window_pick(hwnd, ctx_ptr, prev_foreground, prev_focus, prev_cursor)
        };
        return Err("could not activate window picker; Escape would be unavailable".to_string());
    }

    // Initial hover: without it the first frame only appears after the first
    // mouse move (W-09). Pointer position is read, never moved.
    if !unsafe { (*ctx_ptr).done } {
        unsafe { update_hover(hwnd, ctx_ptr) };
    }

    let mut received_quit = false;
    let mut received_quit_code = 0_i32;
    let mut hard_error: Option<String> = None;
    let mut msg = MSG::default();
    let msg_ptr = &mut msg as *mut MSG;

    loop {
        if unsafe { (*ctx_ptr).done } {
            break;
        }
        let ret = unsafe { GetMessageW(msg_ptr, std::ptr::null_mut(), 0, 0) };
        if ret == -1 {
            hard_error = Some(os_error("GetMessageW(window picker) failed"));
            unsafe { cancel_ctx(ctx_ptr) };
            break;
        }
        if ret == 0 {
            // WM_QUIT: cancel, but never permanently consume app shutdown.
            received_quit = true;
            received_quit_code = msg.wParam as i32;
            unsafe { PostQuitMessage(received_quit_code) };
            unsafe { cancel_ctx(ctx_ptr) };
            break;
        }
        if msg.message == WM_HOTKEY {
            continue; // no nested capture; don't dispatch/repost hotkeys
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let _ = received_quit;
    let _ = received_quit_code;

    let outcome =
        unsafe { shutdown_window_pick(hwnd, ctx_ptr, prev_foreground, prev_focus, prev_cursor) };
    if let Some(error) = hard_error {
        return Err(error);
    }
    outcome.and_then(pick_outcome_to_result)
}

/// Single place that turns a picker outcome into the caller contract:
/// success, user cancellation (`Ok(None)`), or a hard `Err`.
///
/// A failed overlay paint (including the first paint) is an error; it is not a
/// user decision and must never be reported as `Ok(None)`.
fn pick_outcome_to_result(outcome: WindowPickOutcome) -> Result<Option<HWND>, String> {
    match outcome {
        WindowPickOutcome::Selected(selected) => Ok(Some(selected)),
        WindowPickOutcome::Pending | WindowPickOutcome::Cancelled => Ok(None),
        WindowPickOutcome::Failed => {
            Err("window picker: failed to paint picking overlay".to_string())
        }
    }
}

/// `GetWindowRect` only: the cheap containment pre-filter used before the DWM
/// extended frame. Includes the invisible resize border, so it is the same size
/// or larger than the rectangle used for capture.
fn window_cheap_rect(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    // SAFETY: `hwnd` comes from Win32 enumeration; `rect` is a valid out-pointer
    // for this synchronous call; the window is inspected read-only.
    let ok = unsafe { GetWindowRect(hwnd, &mut rect) };
    (ok != 0 && win_rect_is_non_empty(rect)).then_some(rect)
}

fn window_exclusive_rect(hwnd: HWND) -> Result<RECT, String> {
    if hwnd.is_null() {
        return Err("window capture: null HWND".to_string());
    }
    // SAFETY: `hwnd` comes from Win32 enumeration/picking; `IsWindow` only
    // checks validity. Race with window destruction is handled by rectangle errors.
    if unsafe { IsWindow(hwnd) } == 0 {
        return Err("window capture: window no longer exists".to_string());
    }

    // Prefer DWM's visible extended frame (excludes invisible resize borders)
    // but fall back to `GetWindowRect`. No scaling or monitor clamping.
    let mut extended_frame = RECT::default();
    // SAFETY: `hwnd` is checked; `DWMWA_EXTENDED_FRAME_BOUNDS` expects a RECT
    // out-buffer of exactly `size_of::<RECT>()`; pointer remains valid for this
    // synchronous call; no references cross callbacks. HRESULT < 0 = failure.
    let extended_ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&mut extended_frame as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
    } >= 0;
    if extended_ok && win_rect_is_non_empty(extended_frame) {
        return Ok(extended_frame);
    }

    let mut rect = RECT::default();
    // SAFETY: `hwnd` checked; `rect` valid out-pointer; no other invariants.
    let ok = unsafe { GetWindowRect(hwnd, &mut rect) };
    if ok == 0 {
        return Err(os_error("window capture: GetWindowRect failed"));
    }
    Ok(rect)
}

fn window_screen_rect(hwnd: HWND) -> Result<ScreenRect, String> {
    let rect = window_exclusive_rect(hwnd)?;
    win_rect_from_exclusive(rect, "window rectangle")
}

// ---------------------------------------------------------------------------
// Unit tests: pure contract + geometry only. No Win32, screen, keys, windows.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // REG-01 / RG-02 vectors: these tests reuse the parent `capture` module's
    // single production implementation (geometry, release decision, crop and
    // monitor-hole masking) instead of re-implementing any of it here.
    use super::super::{
        Dib, Outcome, PointI, RectI, bgra_to_rgba, bitmap_info, crop_bgra_to_rgba,
        crop_dib_bgra_to_rgba, crop_rgba, drag_outcome, mask_monitor_holes, monitor_rects,
        region_from_outcome, selection_rect_client, virtual_screen_has_holes,
    };

    /// Picker state with no Win32 resources; used by the pure state tests.
    fn test_state() -> WindowPickState {
        WindowPickState {
            origin_x: 0,
            origin_y: 0,
            width: 100,
            height: 100,
            hovered: None,
            left_button_down: false,
            done: false,
            outcome: WindowPickOutcome::Pending,
            facts: WindowFactsCache::default(),
            surface: None,
        }
    }

    fn test_rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn contract_variants_are_exactly_the_five_requested_modes() {
        let modes = [
            CaptureMode::Region,
            CaptureMode::Window,
            CaptureMode::Monitor,
            CaptureMode::Primary,
            CaptureMode::Desktop,
        ];
        assert_eq!(modes.len(), 5);
        assert!(modes.contains(&CaptureMode::Region));
        assert!(modes.contains(&CaptureMode::Window));
        assert!(modes.contains(&CaptureMode::Monitor));
        assert!(modes.contains(&CaptureMode::Primary));
        assert!(modes.contains(&CaptureMode::Desktop));
    }

    #[test]
    fn exclusive_rect_preserves_negative_origin_and_physical_resolution() {
        // A 4K monitor left of and above primary at 150% DPI remains 3840x2160
        // physical pixels; logical 2560x1440 must not replace it.
        let r = rect_from_exclusive(-3840, -240, 0, 1920, "test").unwrap();
        assert_eq!(
            r,
            ScreenRect {
                left: -3840,
                top: -240,
                width: 3840,
                height: 2160,
                // 2160 = bottom 1920 - top -240; physical px, no DPI scaling.
            }
        );
    }

    #[test]
    fn exclusive_rect_preserves_large_i32_coordinates_without_truncation() {
        let left = i32::MIN + 100;
        let top = i32::MIN + 200;
        // Keep extents small while retaining extreme negative source origin.
        let r = rect_from_exclusive(left, top, left + 1920, top + 1080, "test").unwrap();
        assert_eq!(r.left, left);
        assert_eq!(r.top, top);
        assert_eq!((r.width, r.height), (1920, 1080));
    }

    #[test]
    fn exclusive_rect_rejects_empty_reverse_and_overflow_without_wrapping() {
        assert!(rect_from_exclusive(1, 1, 1, 2, "test").is_err());
        assert!(rect_from_exclusive(1, 1, 2, 1, "test").is_err());
        assert!(rect_from_exclusive(2, 1, 1, 2, "test").is_err());
        assert!(rect_from_exclusive(1, 1, 0, 2, "test").is_err());
        assert!(rect_from_exclusive(1, 1, 2, 0, "test").is_err());
        assert!(rect_from_exclusive(i32::MIN, 1, i32::MAX, 2, "test").is_err());
        assert!(rect_from_exclusive(1, i32::MIN, 2, i32::MAX, "test").is_err());
    }

    #[test]
    fn output_validation_keeps_negative_origin_but_checks_positive_extent_and_budget() {
        let ok = ScreenRect {
            left: -1920,
            top: -1080,
            width: 1920,
            height: 1080,
        };
        assert_eq!(checked_output_dimensions(ok).unwrap(), (1920, 1080));

        let huge = ScreenRect {
            width: 30_000,
            height: 30_000,
            ..ok
        };
        assert!(checked_output_dimensions(huge).is_err());
        let impossible = ScreenRect {
            width: u32::MAX,
            height: 1,
            ..ok
        };
        assert!(checked_output_dimensions(impossible).is_err());
    }

    #[test]
    fn output_validation_rejects_zero_extent() {
        let mut rect = ScreenRect {
            left: 0,
            top: 0,
            width: 1,
            height: 1,
        };
        rect.width = 0;
        assert!(checked_output_dimensions(rect).is_err());
        rect.width = 1;
        rect.height = 0;
        assert!(checked_output_dimensions(rect).is_err());
    }

    #[test]
    fn virtual_desktop_metrics_preserve_negative_virtual_origin_and_full_extent() {
        let r = desktop_rect_from_metrics(-1920, -1080, 4480, 3240).unwrap();
        assert_eq!(
            r,
            ScreenRect {
                left: -1920,
                top: -1080,
                width: 4480,
                height: 3240,
            }
        );
    }

    #[test]
    fn virtual_desktop_metrics_reject_unavailable_or_non_positive_sizes() {
        assert!(desktop_rect_from_metrics(0, 0, 0, 1080).is_err());
        assert!(desktop_rect_from_metrics(0, 0, 1920, 0).is_err());
        assert!(desktop_rect_from_metrics(0, 0, -1920, 1080).is_err());
        assert!(desktop_rect_from_metrics(0, 0, 1920, -1080).is_err());
    }

    #[test]
    fn win32_exclusive_rect_conversion_does_not_assume_zero_origin() {
        let raw = RECT {
            left: -2560,
            top: -720,
            right: 1280,
            bottom: 1440,
        };
        let r = win_rect_from_exclusive(raw, "test").unwrap();
        assert_eq!(r.left, -2560);
        assert_eq!(r.top, -720);
        assert_eq!(r.width, 3840);
        assert_eq!(r.height, 2160);
    }

    #[test]
    fn process_exclusion_requires_same_nonzero_pid_but_fails_closed_in_win32_wrapper() {
        assert!(process_is_own_or_unknown(Some(42), 42));
        assert!(process_is_own_or_unknown(Some(0), 0));
        assert!(process_is_own_or_unknown(Some(0), 42));
        assert!(process_is_own_or_unknown(None, 42));
        assert!(!process_is_own_or_unknown(Some(42), 43));
        assert!(!process_is_own_or_unknown(Some(43), 42));
    }

    #[test]
    fn hard_painting_failure_is_not_user_cancellation_without_win32() {
        let mut ctx = test_state();
        ctx.left_button_down = true;
        fail_pick(&mut ctx);
        assert!(ctx.done);
        assert_eq!(ctx.outcome, WindowPickOutcome::Failed);
        assert!(!ctx.left_button_down);
    }

    #[test]
    fn failed_overlay_paint_surfaces_as_error_while_only_cancel_returns_none() {
        // A12: a hard paint failure (including the first paint) is never a
        // user cancellation; `Ok(None)` is reserved for real cancel paths.
        let failed = pick_outcome_to_result(WindowPickOutcome::Failed);
        assert!(failed.is_err(), "paint failure must be Err, not Ok(None)");
        assert!(failed.unwrap_err().contains("paint"));

        assert_eq!(
            pick_outcome_to_result(WindowPickOutcome::Cancelled),
            Ok(None)
        );
        assert_eq!(pick_outcome_to_result(WindowPickOutcome::Pending), Ok(None));

        let selected = 0x1234_usize as HWND;
        assert_eq!(
            pick_outcome_to_result(WindowPickOutcome::Selected(selected)),
            Ok(Some(selected))
        );
    }

    #[test]
    fn enum_callback_maps_skip_to_continue_and_match_to_stop() {
        // A1: `EnumWindowsProc` continues on non-zero and stops on zero. The
        // previous mapping was inverted, which aborted the enumeration at the
        // first skipped window and made Window mode unable to find any window.
        assert_ne!(enum_proc_result(EnumScan::Continue), 0);
        assert_eq!(enum_proc_result(EnumScan::Stop), 0);
        assert_eq!(enum_proc_result(EnumScan::Continue), 1);
    }

    #[test]
    fn enum_callback_with_null_input_keeps_enumerating() {
        // Guard path of the real callback: no window is skipped-and-stopped.
        // `data == 0` and a null HWND return before any Win32 call is made.
        let null: HWND = std::ptr::null_mut();
        let result = unsafe { enum_window_find(null, 0) };
        assert_ne!(result, 0, "null/invalid input must continue enumeration");
    }

    #[test]
    fn hover_target_equality_compares_hwnd_and_every_rectangle_edge() {
        let hwnd = 0x1234_usize as HWND;
        let other = 0x5678_usize as HWND;
        assert!(hover_target_eq(None, None));
        assert!(!hover_target_eq(None, Some((hwnd, test_rect(0, 0, 1, 1)))));
        assert!(!hover_target_eq(Some((hwnd, test_rect(0, 0, 1, 1))), None));
        assert!(hover_target_eq(
            Some((hwnd, test_rect(0, 0, 10, 10))),
            Some((hwnd, test_rect(0, 0, 10, 10)))
        ));
        assert!(!hover_target_eq(
            Some((hwnd, test_rect(0, 0, 10, 10))),
            Some((other, test_rect(0, 0, 10, 10)))
        ));
        assert!(!hover_target_eq(
            Some((hwnd, test_rect(0, 0, 10, 10))),
            Some((hwnd, test_rect(0, 0, 10, 11)))
        ));
        assert!(!hover_target_eq(
            Some((hwnd, test_rect(0, 0, 10, 10))),
            Some((hwnd, test_rect(1, 0, 10, 10)))
        ));
    }

    #[test]
    fn frame_change_dirty_is_only_the_changed_union_and_none_when_unchanged() {
        let t = |rect: Option<RECT>| rect.map(|r| (r.left, r.top, r.right, r.bottom));
        // Same frame: no upload at all (this is what removes the per-move
        // full-surface re-presentation).
        assert_eq!(
            t(frame_change_dirty(
                Some(test_rect(10, 10, 20, 20)),
                Some(test_rect(10, 10, 20, 20)),
                100,
                100
            )),
            None
        );
        assert_eq!(t(frame_change_dirty(None, None, 100, 100)), None);
        // Crossing windows: the union of both rings is dirty, not the client.
        assert_eq!(
            t(frame_change_dirty(
                Some(test_rect(10, 10, 20, 20)),
                Some(test_rect(50, 60, 90, 80)),
                100,
                100
            )),
            Some((10, 10, 90, 80))
        );
        // Erasing the last frame dirties only that frame.
        assert_eq!(
            t(frame_change_dirty(
                Some(test_rect(10, 10, 20, 20)),
                None,
                100,
                100
            )),
            Some((10, 10, 20, 20))
        );
        assert_eq!(
            t(frame_change_dirty(
                None,
                Some(test_rect(10, 10, 20, 20)),
                100,
                100
            )),
            Some((10, 10, 20, 20))
        );
        // Clipped to the surface, including frames partly off-screen.
        assert_eq!(
            t(frame_change_dirty(
                Some(test_rect(-50, -50, 5, 5)),
                Some(test_rect(90, 90, 150, 150)),
                100,
                100
            )),
            Some((0, 0, 100, 100))
        );
        // A frame entirely outside the surface has no uploadable pixels.
        assert_eq!(
            t(frame_change_dirty(
                Some(test_rect(-50, -50, -10, -10)),
                None,
                100,
                100
            )),
            None
        );
    }

    #[test]
    fn hover_invalidation_region_is_the_padded_frame_in_client_space() {
        // Only the changed frame is invalidated (A11): the region is the frame
        // in client coordinates plus a small pad so the 1 px border is erased.
        let frame = test_rect(-1920, -1080, 0, 0);
        let region = hover_client_rect(frame, -1920, -1080);
        assert_eq!(
            (region.left, region.top, region.right, region.bottom),
            (
                -HOVER_FRAME_PAD,
                -HOVER_FRAME_PAD,
                1920 + HOVER_FRAME_PAD,
                1080 + HOVER_FRAME_PAD
            )
        );
        // Padded inflation saturates instead of wrapping at i32 bounds.
        let extreme = inflate_rect(test_rect(i32::MIN, i32::MIN, i32::MAX, i32::MAX), 2);
        assert_eq!(extreme.left, i32::MIN);
        assert_eq!(extreme.right, i32::MAX);
    }

    #[test]
    fn window_facts_cache_reuses_fresh_entries_and_requeries_after_ttl() {
        use std::cell::Cell;

        // No Win32: the query is injected, so no real HWND is inspected.
        let fake: HWND = 0x1234_usize as HWND;
        let calls = Cell::new(0_u32);
        let query = |_hwnd: HWND, now: Instant| {
            calls.set(calls.get() + 1);
            WindowFacts {
                visible: true,
                cloaked: false,
                own_process: false,
                shell: false,
                checked_at: now,
            }
        };

        let mut cache = WindowFactsCache::default();
        let start = Instant::now();
        let first = cache.facts_for_with(fake, start, query);
        assert_eq!(calls.get(), 1);
        let second = cache.facts_for_with(fake, start, query);
        assert_eq!(calls.get(), 1, "fresh entry must be reused");
        assert_eq!(first, second);

        let expired = start + WINDOW_FACTS_TTL;
        let third = cache.facts_for_with(fake, expired, query);
        assert_eq!(
            calls.get(),
            2,
            "entry older than the TTL must be re-queried"
        );
        assert_eq!(third.checked_at, expired);
    }

    #[test]
    fn window_facts_classification_skips_hidden_cloaked_and_own_windows() {
        let now = Instant::now();
        let eligible = WindowFacts {
            visible: true,
            cloaked: false,
            own_process: false,
            shell: false,
            checked_at: now,
        };
        assert!(!eligible.is_skippable());
        assert!(!eligible.is_stale(now));
        assert!(eligible.is_stale(now + WINDOW_FACTS_TTL));
        assert!(
            WindowFacts {
                visible: false,
                ..eligible
            }
            .is_skippable()
        );
        assert!(
            WindowFacts {
                cloaked: true,
                ..eligible
            }
            .is_skippable()
        );
        assert!(
            WindowFacts {
                own_process: true,
                ..eligible
            }
            .is_skippable()
        );
        assert!(
            WindowFacts {
                shell: true,
                ..eligible
            }
            .is_skippable()
        );
        // A backwards clock must not serve a stale entry as fresh.
        assert!(eligible.is_stale(now - WINDOW_FACTS_TTL));
    }

    #[test]
    fn keyboard_cancel_confirm_and_wait_are_distinguished_without_sending_keys() {
        assert_eq!(key_down_action(u32::from(VK_ESCAPE)), KeyDecision::Cancel);
        assert_eq!(key_down_action(u32::from(VK_RETURN)), KeyDecision::Confirm);
        assert_eq!(key_down_action(u32::from(VK_RETURN) + 1), KeyDecision::Wait);
    }

    #[test]
    fn cancellation_clears_pending_selection_and_marks_done_without_win32() {
        let mut ctx = test_state();
        ctx.origin_x = -1920;
        ctx.origin_y = -1080;
        ctx.width = 1920;
        ctx.height = 1080;
        ctx.hovered = Some((std::ptr::null_mut(), test_rect(-10, -10, 10, 10)));
        ctx.left_button_down = true;
        ctx.outcome = WindowPickOutcome::Selected(std::ptr::null_mut());
        cancel_pick(&mut ctx);
        assert!(ctx.done);
        assert_eq!(ctx.outcome, WindowPickOutcome::Cancelled);
        assert!(ctx.hovered.is_none());
        assert!(!ctx.left_button_down);
    }

    #[test]
    fn hit_testing_is_half_open_signed_and_rejects_empty_rectangles() {
        let rect = RECT {
            left: -1920,
            top: -1080,
            right: -1,
            bottom: -1,
        };
        assert!(rect_contains_point(rect, POINT { x: -1920, y: -1080 }));
        assert!(rect_contains_point(rect, POINT { x: -2, y: -2 }));
        assert!(!rect_contains_point(rect, POINT { x: -1, y: -2 }));
        assert!(!rect_contains_point(rect, POINT { x: -2, y: -1 }));
        assert!(!rect_contains_point(rect, POINT { x: -1921, y: -1080 }));
        assert!(!rect_contains_point(rect, POINT { x: -1920, y: -1081 }));
        let empty = RECT {
            left: 4,
            top: 4,
            right: 4,
            bottom: 9,
        };
        assert!(!rect_contains_point(empty, POINT { x: 4, y: 4 }));
    }

    #[test]
    fn hover_frame_maps_signed_screen_rect_to_virtual_overlay_without_scaling() {
        let rect = RECT {
            left: -1920,
            top: -1080,
            right: 0,
            bottom: 0,
        };
        let client = screen_rect_to_client(rect, -1920, -1080);
        assert_eq!(
            (client.left, client.top, client.right, client.bottom),
            (0, 0, 1920, 1080)
        );
        let shifted = screen_rect_to_client(rect, -1000, -500);
        assert_eq!(shifted.left, -920);
        assert_eq!(shifted.top, -580);
        assert_eq!(shifted.right, 1000);
        assert_eq!(shifted.bottom, 500);
    }

    #[test]
    fn premultiplied_pixels_keep_every_picker_pixel_hit_testable() {
        // W-01: only alpha 0 is click-through; the veil must keep alpha != 0 on
        // every pixel while the hover frame stays fully opaque.
        let veil = picker_veil_pixel();
        assert!(pixel_receives_mouse_events(veil));
        assert_eq!(veil >> 24, u32::from(PICKER_VEIL_ALPHA));
        let frame = picker_frame_pixel();
        assert!(pixel_receives_mouse_events(frame));
        assert_eq!(frame >> 24, 255);
        assert_ne!(veil, frame);
        // Premultiplication: channels never exceed alpha.
        assert_eq!(premultiplied_pixel(255, 255, 255, 0), 0);
        assert_eq!(premultiplied_pixel(255, 255, 255, 255), 0xFFFF_FFFF);
        let half = premultiplied_pixel(255, 0, 0, 128);
        assert_eq!(half >> 24, 128);
        assert_eq!((half >> 16) & 0xFF, 128);
        assert_eq!(half & 0xFF, 0);
        assert!(!pixel_receives_mouse_events(0));
    }

    #[test]
    fn geometry_never_rescales_for_dpi_and_output_len_matches_rgba_contract() {
        // At any DPI, Win32 physical-pixel dimensions flow through unchanged.
        let physical = rect_from_exclusive(-1080, -1920, 1080, 0, "test").unwrap();
        assert_eq!((physical.width, physical.height), (2160, 1920));
        let required_len = physical.width as usize * physical.height as usize * 4;
        assert_eq!(required_len, 2160 * 1920 * 4);
    }

    // ------------------------------------------------------------------
    // REG-01 / RG-02 vectors: selection -> clamp -> crop -> RGBA -> PNG.
    // Fully synthetic and deterministic: BGRX buffers plus one memory DIB
    // section. No window is created, no screen pixel is read, no input is
    // synthesized, and the clipboard/registry are never touched.
    // ------------------------------------------------------------------

    fn pt(x: i32, y: i32) -> PointI {
        PointI::new(x, y)
    }

    fn rr(left: i32, top: i32, right: i32, bottom: i32) -> RectI {
        RectI::new(left, top, right, bottom)
    }

    /// Deterministic top-down BGRX grid: `B = x`, `G = y`, `R = x ^ y`, and an
    /// `X` byte that alternates `0xA5`/`0` (it must never become alpha).
    fn bgrx_grid(width: u32, height: u32) -> Vec<u8> {
        let mut v = vec![0u8; width as usize * height as usize * 4];
        for y in 0..height {
            for x in 0..width {
                let i = ((y as usize * width as usize) + x as usize) * 4;
                v[i] = x as u8;
                v[i + 1] = y as u8;
                v[i + 2] = (x as u8) ^ (y as u8);
                v[i + 3] = if (x + y) % 2 == 0 { 0 } else { 0xA5 };
            }
        }
        v
    }

    /// Expected opaque RGBA of [`bgrx_grid`] at client `(x, y)`.
    fn rgba_of(x: u32, y: u32) -> [u8; 4] {
        [(x as u8) ^ (y as u8), y as u8, x as u8, 255]
    }

    fn fill_dib_grid(dib: &Dib, width: u32, height: u32) {
        let len = width as usize * height as usize * 4;
        // SAFETY: `dib` owns exactly `width * height * 4` writable bytes and is
        // not selected into another DC; the slice borrow ends with this block.
        let pixels = unsafe { std::slice::from_raw_parts_mut(dib.bits().cast::<u8>(), len) };
        pixels.copy_from_slice(&bgrx_grid(width, height));
    }

    fn encode_png(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
        use image::codecs::png::PngEncoder;
        use image::{ExtendedColorType, ImageEncoder};
        let mut out = Vec::new();
        PngEncoder::new(&mut out)
            .write_image(rgba, width, height, ExtendedColorType::Rgba8)
            .expect("PNG encode");
        out
    }

    fn decode_png(png: &[u8]) -> ((u32, u32), Vec<u8>) {
        let decoded =
            image::load_from_memory_with_format(png, image::ImageFormat::Png).expect("PNG decode");
        let rgba = decoded.to_rgba8();
        (rgba.dimensions(), rgba.into_raw())
    }

    /// Source text before the test module, so a structural scan cannot match
    /// this test's own string literals.
    fn production_source(source: &'static str) -> &'static str {
        source.split("mod tests {").next().unwrap_or(source)
    }

    // T-1 (REG-01): a one-pixel drag must arrive at the production crop as 1x1.
    #[test]
    fn t1_single_pixel_drag_is_cropped_to_exactly_one_pixel() {
        let origin = pt(-2, -1);
        let (w, h) = (4u32, 3u32);
        let src = bgrx_grid(w, h);

        // Press at screen (-1, 0) -> client (1, 1); release at (0, 1) -> (2, 2).
        let forward = drag_outcome(true, false, pt(-1, 0), pt(0, 1), origin, w, h);
        assert_eq!(forward, Some(Outcome::Selected(rr(1, 1, 2, 2))));
        // Reversed anchor/release: the same single pixel, no shift.
        assert_eq!(
            drag_outcome(true, false, pt(0, 1), pt(-1, 0), origin, w, h),
            forward
        );
        let rgba = crop_bgra_to_rgba(&src, w, h, rr(1, 1, 2, 2)).expect("recorte 1x1");
        assert_eq!(rgba.len(), 4);
        assert_eq!(rgba, rgba_of(1, 1).to_vec());

        // Last pixel of the snapshot, same 1x1 contract.
        let corner = drag_outcome(true, false, pt(1, 1), pt(2, 2), origin, w, h);
        assert_eq!(corner, Some(Outcome::Selected(rr(3, 2, 4, 3))));
        assert_eq!(
            crop_bgra_to_rgba(&src, w, h, rr(3, 2, 4, 3)).expect("recorte 1x1"),
            rgba_of(3, 2).to_vec()
        );

        // The shipped path (`region_from_outcome`) also produces a 1x1 Region.
        let dib = Dib::new_blank(std::ptr::null_mut(), w, h).expect("DIB sintética");
        fill_dib_grid(&dib, w, h);
        let region = region_from_outcome(forward.expect("arrastre"), &dib)
            .expect("recorte")
            .expect("selección no vacía");
        assert_eq!((region.width, region.height), (1, 1));
        assert_eq!(region.rgba, rgba_of(1, 1).to_vec());
    }

    // T-2 (REG-01): 1x1 at the virtual-desktop edges and across the seam.
    #[test]
    fn t2_one_pixel_selection_at_virtual_edges_and_seam() {
        let origin = pt(-1920, 0);
        let (w, h) = (3840u32, 1080u32);
        let at = |a: (i32, i32), b: (i32, i32)| {
            selection_rect_client(pt(a.0, a.1), pt(b.0, b.1), origin, w, h)
        };

        // First pixel of the virtual desktop (top-left, negative screen origin).
        assert_eq!(at((-1920, 0), (-1919, 1)), rr(0, 0, 1, 1));
        // Last pixel (bottom-right, exclusive bounds).
        assert_eq!(at((-1, 1079), (0, 1080)), rr(1919, 1079, 1920, 1080));
        // 2x1 straddling the seam between the two monitors at screen x = 0.
        assert_eq!(at((-1, 500), (1, 501)), rr(1919, 500, 1921, 501));
        // An anchor outside the desktop clamps without moving the survivor.
        assert_eq!(at((-1925, -5), (-1919, 1)), rr(0, 0, 1, 1));
        // A drag leaving the desktop still yields the same last pixel (screen
        // 1919 -> client 3839, not the screen coordinate), never a shift.
        assert_eq!(at((1919, 1079), (5000, 5000)), rr(3839, 1079, 3840, 1080));

        // Every produced rectangle is a valid crop input for that snapshot.
        for rect in [
            rr(0, 0, 1, 1),
            rr(1919, 1079, 1920, 1080),
            rr(1919, 500, 1921, 501),
            rr(3839, 1079, 3840, 1080),
        ] {
            assert!(!rect.is_empty());
            assert!(rect.left >= 0 && rect.top >= 0);
            assert!(rect.right <= w as i32 && rect.bottom <= h as i32);
            assert!(rect.width() >= 1 && rect.height() >= 1);
        }
    }

    // T-3 (REG-01): a mixed-DPI layout keeps physical bounds and dimensions.
    #[test]
    fn t3_mixed_dpi_layout_keeps_physical_bounds() {
        // 4K at 150 % left of/above a 1920x1080 at 100 %: 5760x2160 physical.
        let desktop = desktop_rect_from_metrics(-3840, -240, 5760, 2160).expect("métricas");
        assert_eq!(
            desktop,
            ScreenRect {
                left: -3840,
                top: -240,
                width: 5760,
                height: 2160,
            }
        );
        let union = rect_from_exclusive(-3840, -240, 1920, 1920, "test").expect("unión");
        assert_eq!(union, desktop);
        // The validated output size is the physical one for every scale factor.
        for scale in [1.0_f32, 1.5, 2.0] {
            assert_eq!(
                checked_output_dimensions(union).expect("dimensiones"),
                (5760, 2160)
            );
            let logical_width = (5760.0_f32 / scale).round() as u32;
            if scale != 1.0 {
                assert_ne!(
                    logical_width, 5760,
                    "escale {scale}: el tamaño lógico cambia"
                );
            }
        }
    }

    // T-4 (REG-01, partial): the PMv2 check is fail-closed and every mode
    // propagates its `Err`. The pure-decision refactor REG-01 proposed lives in
    // `capture.rs` (not this worker's file), so this pins the structure and the
    // D-01 regression instead of executing Win32 awareness.
    #[test]
    fn t4_dpi_awareness_check_is_fail_closed_in_all_five_modes() {
        let capture_src = production_source(include_str!("mod.rs"));
        let overlay_src = production_source(include_str!("windows/overlay.rs"));
        let modes_src = production_source(include_str!("modes.rs"));

        assert_eq!(capture_src.matches("fn ensure_per_monitor_v2(").count(), 1);
        // Both the current context and the context after the best-effort
        // request are compared against PMv2; anything else returns `Err`.
        assert_eq!(
            capture_src
                .matches("AreDpiAwarenessContextsEqual(current")
                .count(),
            1
        );
        assert_eq!(
            capture_src
                .matches("AreDpiAwarenessContextsEqual(after")
                .count(),
            1
        );
        assert_eq!(capture_src.matches("DPI-aware por monitor").count(), 1);
        // Region propagates the error from `select_region_impl` too.
        assert_eq!(
            overlay_src
                .matches("if let Err(error) = ensure_per_monitor_v2()")
                .count(),
            1
        );

        // D-01: the four explicit modes must not ignore the `Err`.
        assert_eq!(
            modes_src.matches("ensure_per_monitor_v2()?").count(),
            4,
            "Window/Monitor/Primary/Desktop deben propagar el Err de DPI"
        );
        assert_eq!(
            modes_src
                .matches("CaptureMode::Region => super::select_region(),")
                .count(),
            1,
            "Region debe seguir delegando en select_region (sin segunda ruta)"
        );
    }

    // T-5 (REG-01, PNG half): the PNG of a real crop decodes to the same pixels.
    // The DIB half needs `clipboard::dib`, which lives in another worker's file.
    #[test]
    fn t5_png_of_the_production_crop_decodes_to_identical_pixels() {
        let origin = pt(-3, -2);
        let (w, h) = (7u32, 5u32);
        let src = bgrx_grid(w, h);
        // Press at screen (2, 2) -> client (5, 4); release at (-2, -1) -> (1, 1).
        let outcome =
            drag_outcome(true, false, pt(2, 2), pt(-2, -1), origin, w, h).expect("arrastre real");
        assert_eq!(outcome, Outcome::Selected(rr(1, 1, 5, 4)));
        let rgba = crop_bgra_to_rgba(&src, w, h, rr(1, 1, 5, 4)).expect("recorte");
        assert_eq!(rgba.len(), 4 * 3 * 4);

        let png = encode_png(&rgba, 4, 3);
        let (dims, raw) = decode_png(&png);
        assert_eq!(dims, (4, 3));
        assert_eq!(raw, rgba);
        // Anti-tautology: decoded pixels carry the SOURCE grid coordinates, not
        // output-local ones.
        assert_eq!(&raw[0..4], &rgba_of(1, 1));
        let last = (2 * 4 + 3) * 4;
        assert_eq!(&raw[last..last + 4], &rgba_of(4, 3));
        assert!(raw.chunks_exact(4).all(|px| px[3] == 255));
    }

    // Registered vector: reverse drag whose release lands outside the snapshot.
    #[test]
    fn t6_reverse_drag_with_release_outside_is_clamped_not_shifted() {
        let origin = pt(-4, -3);
        let (w, h) = (9u32, 7u32);
        let src = bgrx_grid(w, h);

        // Press inside at screen (2, 2) -> client (6, 5); release far outside
        // the snapshot (top-left). Clamped, never translated.
        let outcome =
            drag_outcome(true, false, pt(2, 2), pt(-50, -50), origin, w, h).expect("arrastre");
        assert_eq!(outcome, Outcome::Selected(rr(0, 0, 6, 5)));
        let rgba = crop_bgra_to_rgba(&src, w, h, rr(0, 0, 6, 5)).expect("recorte");
        assert_eq!(&rgba[0..4], &rgba_of(0, 0));
        let last = rgba.len() - 4;
        assert_eq!(&rgba[last..], &rgba_of(5, 4));

        // Reverse drag to the far bottom-right: still keyed off the release and
        // clamped to the last pixel, without a one-pixel shift.
        let outcome =
            drag_outcome(true, false, pt(-2, -2), pt(9999, 9999), origin, w, h).expect("arrastre");
        assert_eq!(outcome, Outcome::Selected(rr(2, 1, 9, 7)));
        let rgba = crop_bgra_to_rgba(&src, w, h, rr(2, 1, 9, 7)).expect("recorte");
        assert_eq!((rgba.len() / 4) as i32, 7 * 6);
        assert_eq!(&rgba[0..4], &rgba_of(2, 1));
        let last = rgba.len() - 4;
        assert_eq!(&rgba[last..], &rgba_of(8, 6));
    }

    // Registered vector: a monitor gap between two frames is opaque black and
    // still geometrically selectable.
    #[test]
    fn t7_monitor_hole_between_frames_is_opaque_black_and_selectable() {
        let origin = pt(-12, -3);
        let (w, h) = (12u32, 6u32);
        let dib = Dib::new_blank(std::ptr::null_mut(), w, h).expect("DIB sintética");
        fill_dib_grid(&dib, w, h);
        // Left monitor covers client x 0..10; client x 10..12 falls in the gap
        // between both monitors, so no monitor owns those pixels.
        let monitors = [rr(-12, -3, -2, 3), rr(0, -3, 3, 3)];
        assert!(virtual_screen_has_holes(origin, w, h, &monitors));
        {
            let len = w as usize * h as usize * 4;
            // SAFETY: the DIB owns exactly `w * h * 4` bytes; production order
            // is mask the snapshot in place, then crop.
            let pixels = unsafe { std::slice::from_raw_parts_mut(dib.bits().cast::<u8>(), len) };
            mask_monitor_holes(pixels, w, h, origin, &monitors);
        }

        // Selection spanning the gap: client (8,1)..(12,4).
        let outcome =
            drag_outcome(true, false, pt(-4, -2), pt(0, 1), origin, w, h).expect("arrastre");
        assert_eq!(outcome, Outcome::Selected(rr(8, 1, 12, 4)));
        let region = region_from_outcome(outcome, &dib)
            .expect("recorte")
            .expect("selección no vacía");
        assert_eq!((region.width, region.height), (4, 3));
        let px = |x: u32, y: u32| {
            let at = ((y * 4 + x) * 4) as usize;
            [
                region.rgba[at],
                region.rgba[at + 1],
                region.rgba[at + 2],
                region.rgba[at + 3],
            ]
        };
        // Output x 0,1 == client 8,9 (covered): untouched grid pattern.
        assert_eq!(px(0, 0), rgba_of(8, 1));
        assert_eq!(px(1, 2), rgba_of(9, 3));
        // Output x 2,3 == client 10,11 (hole): opaque black, not stale pixels.
        assert_eq!(px(2, 0), [0, 0, 0, 255]);
        assert_eq!(px(3, 2), [0, 0, 0, 255]);
        assert_ne!(px(2, 0), rgba_of(10, 1));
        // Complete coverage means no hole at all.
        assert!(!virtual_screen_has_holes(
            origin,
            w,
            h,
            &[rr(-12, -3, 3, 3)]
        ));
    }

    // Registered vector: the release, not the last painted move, decides what
    // gets cropped (the divergence REG-01 documented as `drawn_selection_...`).
    #[test]
    fn t8_release_not_last_move_is_the_rectangle_that_gets_cropped() {
        let origin = pt(-2, -1);
        let (w, h) = (6u32, 4u32);
        let src = bgrx_grid(w, h);
        let anchor = pt(-1, 0); // client (1, 1)
        let last_move = pt(0, 1); // client (2, 2)
        let release = pt(3, 2); // client (5, 3)

        let drawn_frame = selection_rect_client(anchor, last_move, origin, w, h);
        let captured =
            drag_outcome(true, false, anchor, release, origin, w, h).expect("arrastre real");
        assert_eq!(captured, Outcome::Selected(rr(1, 1, 5, 3)));
        assert_ne!(Outcome::Selected(drawn_frame), captured);

        let rgba = crop_bgra_to_rgba(&src, w, h, rr(1, 1, 5, 3)).expect("recorte");
        assert_eq!((rgba.len() / 4) as i32, 4 * 2);
        let last = rgba.len() - 4;
        assert_eq!(&rgba[last..], &rgba_of(4, 2));
    }

    // Registered vector: degenerate selections never produce an image.
    #[test]
    fn t9_degenerate_zero_width_or_height_selection_yields_no_image() {
        let origin = pt(0, 0);
        let (w, h) = (8u32, 6u32);
        let src = bgrx_grid(w, h);

        // Horizontal-only drag: 5 x 0.
        assert_eq!(
            drag_outcome(true, false, pt(2, 3), pt(7, 3), origin, w, h),
            Some(Outcome::Cancelled)
        );
        // Vertical-only drag: 0 x 3.
        assert_eq!(
            drag_outcome(true, false, pt(2, 3), pt(2, 6), origin, w, h),
            Some(Outcome::Cancelled)
        );
        // Fully outside on the top-left / bottom-right: clamped to zero extent.
        assert_eq!(
            drag_outcome(true, false, pt(-5, -5), pt(-1, -1), origin, w, h),
            Some(Outcome::Cancelled)
        );
        assert_eq!(
            drag_outcome(true, false, pt(9, 9), pt(12, 12), origin, w, h),
            Some(Outcome::Cancelled)
        );

        // The crop itself rejects both degenerate forms instead of emitting 0 px.
        assert!(crop_bgra_to_rgba(&src, w, h, rr(2, 3, 2, 6)).is_err());
        assert!(crop_bgra_to_rgba(&src, w, h, rr(2, 3, 7, 3)).is_err());
        assert!(crop_bgra_to_rgba(&src, w, h, rr(3, 3, 3, 4)).is_err());

        let dib = Dib::new_blank(std::ptr::null_mut(), w, h).expect("DIB sintética");
        fill_dib_grid(&dib, w, h);
        assert_eq!(region_from_outcome(Outcome::Cancelled, &dib), Ok(None));
        assert_eq!(region_from_outcome(Outcome::Pending, &dib), Ok(None));
        // A `Selected` empty rectangle is a hard error, never a 0x0 Region.
        assert!(region_from_outcome(Outcome::Selected(rr(2, 3, 2, 6)), &dib).is_err());
    }

    // Registered vector: 100/150/200 % on the same synthetic DIB changes nothing.
    #[test]
    fn t10_dpi_scale_factors_never_rescale_the_same_synthetic_dib() {
        let (w, h) = (9u32, 5u32);
        let src = bgrx_grid(w, h);
        let rect = rr(1, 1, 9, 5);
        let reference = crop_bgra_to_rgba(&src, w, h, rect).expect("recorte");
        for scale in [1.0_f32, 1.5, 2.0] {
            let logical_width = ((w as f32) / scale).round() as u32;
            let out = crop_bgra_to_rgba(&src, w, h, rect).expect("recorte");
            assert_eq!(
                out, reference,
                "escale {scale}: los píxeles no deben cambiar"
            );
            assert_eq!((rect.width_u32(), rect.height_u32()), (8, 4));
            if scale != 1.0 {
                assert_ne!(
                    logical_width, w,
                    "escale {scale}: el tamaño lógico sí cambia"
                );
            }
        }
        // No source on this path performs DIP<->px conversion at all, so there is
        // nothing that could apply a scale factor to a captured pixel.
        let needles = [
            concat!("scale", "_factor"),
            concat!("GetDpiFor", "Monitor"),
            concat!("GetSystemMetrics", "ForDpi"),
            concat!("as ", "f32"),
            concat!("as ", "f64"),
        ];
        for source in [
            production_source(include_str!("mod.rs")),
            production_source(include_str!("geometry.rs")),
            production_source(include_str!("pixels.rs")),
            production_source(include_str!("modes.rs")),
            production_source(include_str!("windows/gdi.rs")),
            production_source(include_str!("windows/overlay.rs")),
        ] {
            for needle in needles {
                assert!(
                    !source.contains(needle),
                    "conversión DPI inesperada: {needle}"
                );
            }
        }
    }

    // Registered vector: a snapshot whose stride is not `width * 4`.
    //
    // The shipped snapshot is a 32-bpp top-down DIB section, whose stride is
    // exactly `width * 4` (no row padding). This test pins that invariant and
    // proves the crop rejects a padded buffer instead of silently misreading
    // rows; row padding only exists in the clipboard's 24-bpp CF_DIB, which is
    // serialized in `clipboard.rs`.
    #[test]
    fn t11_padded_stride_snapshot_is_rejected_not_misread() {
        let bmi = bitmap_info(5, -3);
        assert_eq!(bmi.bmiHeader.biBitCount, 32);
        assert_eq!(bmi.bmiHeader.biHeight, -3, "top-down");
        assert_eq!(bmi.bmiHeader.biCompression, BI_RGB);
        assert_eq!(
            bmi.bmiHeader.biWidth as usize * 4,
            20,
            "stride == width * 4"
        );

        // Extra padding bytes (as a 24-bpp DIB would have) are refused.
        let padded = vec![0u8; 5 * 3 * 4 + 3 * 8];
        let err = crop_bgra_to_rgba(&padded, 5, 3, rr(0, 0, 5, 3)).expect_err("rechazar padding");
        assert!(err.contains("width*height*4"), "{err}");
        // A truncated buffer is refused too.
        assert!(crop_bgra_to_rgba(&padded[..5 * 3 * 4 - 4], 5, 3, rr(0, 0, 5, 3)).is_err());

        // Row `y` starts exactly at `y * width * 4`: a one-row crop at y = 1
        // returns row 1 of the grid, not a shifted row.
        let src = bgrx_grid(5, 3);
        let row = crop_bgra_to_rgba(&src, 5, 3, rr(0, 1, 5, 2)).expect("fila 1");
        assert_eq!(row.len(), 5 * 4);
        for x in 0..5u32 {
            let at = (x * 4) as usize;
            assert_eq!(&row[at..at + 4], &rgba_of(x, 1));
        }
    }

    // Production-route uniqueness (task item 2): the selection crop is the one
    // `crop_bgra_to_rgba`, and the resulting PNG decodes to the same pixels.
    #[test]
    fn t12_single_production_crop_route_and_png_file_roundtrip() {
        let capture_src = production_source(include_str!("mod.rs"));
        let pixels_src = production_source(include_str!("pixels.rs"));
        let modes_src = production_source(include_str!("modes.rs"));
        let overlay_src = production_source(include_str!("windows/overlay.rs"));
        let geometry_src = production_source(include_str!("geometry.rs"));
        assert_eq!(overlay_src.matches("fn crop_bgra_to_rgba(").count(), 0);
        assert_eq!(geometry_src.matches("fn crop_bgra_to_rgba(").count(), 0);
        assert_eq!(overlay_src.matches("fn crop_rgba(").count(), 0);
        assert_eq!(geometry_src.matches("fn crop_rgba(").count(), 0);
        // Exactly one crop+conversion implementation in the capture code; this
        // module defines none and calls the parent's for its five modes. The
        // implementation lives in `pixels.rs`, so scan both production files.
        assert_eq!(
            capture_src.matches("fn crop_bgra_to_rgba(").count()
                + pixels_src.matches("fn crop_bgra_to_rgba(").count(),
            1
        );
        assert_eq!(
            capture_src.matches("fn crop_rgba(").count()
                + pixels_src.matches("fn crop_rgba(").count(),
            1
        );
        assert_eq!(modes_src.matches("fn crop_bgra_to_rgba(").count(), 0);
        assert_eq!(modes_src.matches("fn crop_dib_bgra_to_rgba(").count(), 0);
        assert_eq!(
            modes_src.matches("super::crop_dib_bgra_to_rgba(").count(),
            1
        );

        let origin = pt(-5, -3);
        let (w, h) = (9u32, 5u32);
        let src = bgrx_grid(w, h);
        let dib = Dib::new_blank(std::ptr::null_mut(), w, h).expect("DIB sintética");
        fill_dib_grid(&dib, w, h);

        // Shipped path: press at client (2,1), release at client (8,4).
        let outcome =
            drag_outcome(true, false, pt(-3, -2), pt(3, 1), origin, w, h).expect("arrastre real");
        assert_eq!(outcome, Outcome::Selected(rr(2, 1, 8, 4)));
        let region = region_from_outcome(outcome, &dib)
            .expect("recorte de producción")
            .expect("selección no vacía");
        assert_eq!((region.width, region.height), (6, 3));
        assert_eq!(region.rgba.len(), 6 * 3 * 4);

        // The same rectangle through every entry point resolves to one
        // implementation and one byte sequence.
        let via_dib = crop_dib_bgra_to_rgba(&dib, rr(2, 1, 8, 4)).expect("DIB");
        let via_slice = crop_bgra_to_rgba(&src, w, h, rr(2, 1, 8, 4)).expect("slice");
        let via_rgba = crop_rgba(&bgra_to_rgba(&src), w, h, rr(2, 1, 8, 4)).expect("rgba");
        // Sensitivity: a one-pixel shift of that rectangle is detectably
        // different, so these byte comparisons really pin the crop origin.
        let shifted = crop_bgra_to_rgba(&src, w, h, rr(3, 1, 9, 4)).expect("desplazado");
        assert_ne!(region.rgba, shifted);
        assert_eq!(region.rgba, via_dib);
        assert_eq!(region.rgba, via_slice);
        assert_eq!(region.rgba, via_rgba);
        assert_eq!(&region.rgba[0..4], &rgba_of(2, 1));

        // PNG roundtrip in memory (the encoder `batch::Store::record` uses)...
        let png = encode_png(&region.rgba, region.width, region.height);
        let (dims, raw) = decode_png(&png);
        assert_eq!(dims, (region.width, region.height));
        assert_eq!(raw, region.rgba);

        // ...and through a real file, decoded with `image::open` like the app.
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "capturador-rg02-{}-{unique}.png",
            std::process::id()
        ));
        std::fs::write(&path, &png).expect("PNG temporal");
        let from_disk = image::open(&path).expect("decodificar PNG").to_rgba8();
        let _ = std::fs::remove_file(&path);
        assert_eq!(from_disk.dimensions(), (region.width, region.height));
        assert_eq!(from_disk.into_raw(), region.rgba);
    }

    // T-7 (REG-01): opt-in probe of the REAL display layout; ignored by
    // default (`cargo test --locked reg01_t7_real_virtual_rect -- --ignored`). It
    // reads metrics and monitor rectangles: no pixels, windows, input or
    // settings are touched.
    #[test]
    #[ignore = "sonda opt-in: depende del hardware; ejecutar con --ignored"]
    fn reg01_t7_real_virtual_rect_matches_monitor_union_probe() {
        use windows_sys::Win32::UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
        };

        // SAFETY: `GetSystemMetrics` has no preconditions.
        fn metrics() -> (i32, i32, i32, i32) {
            unsafe {
                (
                    GetSystemMetrics(SM_XVIRTUALSCREEN),
                    GetSystemMetrics(SM_YVIRTUALSCREEN),
                    GetSystemMetrics(SM_CXVIRTUALSCREEN),
                    GetSystemMetrics(SM_CYVIRTUALSCREEN),
                )
            }
        }
        fn union(monitors: &[RectI]) -> (i32, i32, i32, i32) {
            let left = monitors.iter().map(|m| m.left).min().unwrap_or(0);
            let top = monitors.iter().map(|m| m.top).min().unwrap_or(0);
            let right = monitors.iter().map(|m| m.right).max().unwrap_or(0);
            let bottom = monitors.iter().map(|m| m.bottom).max().unwrap_or(0);
            (left, top, right - left, bottom - top)
        }
        fn report(label: &str, metrics: (i32, i32, i32, i32), monitors: &[RectI]) {
            let (x, y, w, h) = metrics;
            println!("{label}: SM_*VIRTUALSCREEN = ({x},{y}) {w}x{h}");
            for m in monitors {
                println!(
                    "{label}: monitor = ({},{}) {}x{}",
                    m.left,
                    m.top,
                    m.right - m.left,
                    m.bottom - m.top
                );
            }
        }

        // Current awareness first: on scaled displays this is the virtualised
        // (logical) view the app must never capture.
        let current = metrics();
        let current_monitors = monitor_rects();

        // Switch only this (opt-in, single) test thread to PMv2 so the metrics
        // are physical pixels, exactly as the capture thread requires; the
        // previous context is restored immediately after reading, before any
        // assertion can panic. No other thread or process is affected.
        // SAFETY: documented thread-scoped call; the returned previous context
        // is restored below when the call succeeded.
        let previous =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let physical = metrics();
        let physical_monitors = monitor_rects();
        // SAFETY: restores the awareness this thread had before the probe.
        if !previous.is_null() {
            unsafe { SetThreadDpiAwarenessContext(previous) };
        }

        report("antes", current, &current_monitors);
        report("PMv2", physical, &physical_monitors);

        assert!(
            !physical_monitors.is_empty(),
            "EnumDisplayMonitors no devolvió monitores"
        );
        assert_eq!(
            physical,
            union(&physical_monitors),
            "SM_*VIRTUALSCREEN (PMv2) no coincide con la unión de EnumDisplayMonitors"
        );
        if !current_monitors.is_empty() {
            assert_eq!(
                current,
                union(&current_monitors),
                "SM_*VIRTUALSCREEN no coincide con la unión en el contexto previo"
            );
        }
    }
}
