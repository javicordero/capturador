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
use std::mem::size_of;

use super::windows::{pick_window, window_screen_rect};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
#[cfg(test)]
use windows_sys::Win32::Graphics::Gdi::BI_RGB;
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO,
    MonitorFromPoint,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetCursorPos, GetSystemMetrics, GetWindowThreadProcessId, MONITORINFOF_PRIMARY,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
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
pub(crate) struct ScreenRect {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

pub(crate) fn rect_from_exclusive(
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

pub(crate) fn win_rect_from_exclusive(rect: RECT, context: &str) -> Result<ScreenRect, String> {
    rect_from_exclusive(rect.left, rect.top, rect.right, rect.bottom, context)
}

pub(crate) fn win_rect_is_non_empty(rect: RECT) -> bool {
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
pub(crate) fn window_is_own_or_unknown_process(hwnd: HWND) -> bool {
    let mut process_id = 0_u32;
    // SAFETY: `hwnd` comes from Win32; `process_id` is a valid out-pointer;
    // no pointee reference crosses a reentrant call. Invalid HWND returns 0.
    let thread_id = unsafe { GetWindowThreadProcessId(hwnd, &mut process_id) };
    let process_id = (thread_id != 0).then_some(process_id);
    process_is_own_or_unknown(process_id, std::process::id())
}

pub(crate) fn process_is_own_or_unknown(process_id: Option<u32>, current_process_id: u32) -> bool {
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
pub(crate) fn class_name_is_shell_excluded(name: &str) -> bool {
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
pub(crate) fn window_class_name(hwnd: HWND) -> Option<String> {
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

pub(crate) fn window_is_shell_class(hwnd: HWND) -> bool {
    window_class_name(hwnd).is_some_and(|name| class_name_is_shell_excluded(&name))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyDecision {
    Wait,
    Confirm,
    Cancel,
}

pub(crate) fn key_down_action(virtual_key: u32) -> KeyDecision {
    if virtual_key == u32::from(VK_ESCAPE) {
        KeyDecision::Cancel
    } else if virtual_key == u32::from(VK_RETURN) {
        KeyDecision::Confirm
    } else {
        KeyDecision::Wait
    }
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

pub(crate) fn os_error(context: &str) -> String {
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

pub(crate) fn virtual_desktop_rect() -> Result<ScreenRect, String> {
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
            production_source(include_str!("windows/picker.rs")),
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
