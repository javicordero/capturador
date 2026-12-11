//! Frozen virtual-desktop rectangle selection for Windows; PMv2 physical pixels.
//! One original + one dimmed GDI BGRX DIB; borderless topmost; original inside,
//! dimmed outside; border + `WxH px`; crop + convert selected pixels only to
//! opaque top-down RGBA. No scaling. Negative, reverse + cross-monitor; clamp.
//! Known monitor holes opaque black. Call after caller hides panel + indicator.
//!
//! ## Contract + cancellation
//!
//! `pub fn select_region() -> Result<Option<Region>, String>`.
//! `Ok(Some(Region { width, height, rgba }))`: `u32`; `rgba` top-down opaque
//! `len == width*height*4`. `Ok(None)`: cancelled. `Err`: setup, snapshot,
//! message-loop, window, GDI or crop hard failure. `Ok(None)` on `Escape`
//! with focus, empty drag, `WM_CLOSE`, `WM_DISPLAYCHANGE`, `WM_DPICHANGED`,
//! `WM_CAPTURECHANGED`, `WM_CANCELMODE`, `WM_ACTIVATE(WA_INACTIVE)`, `WM_QUIT`,
//! BitBlt failure. Display/DPI/capture invalidation cancels, not `Err`.
//! Cancellation is idempotent: `WM_DISPLAYCHANGE`, `WM_DPICHANGED`, `WM_CLOSE`
//! and `WM_ACTIVATE(WA_INACTIVE)` only cancel while `done == false`, so they
//! never overwrite a selection already completed by `WM_LBUTTONUP`
//! (`cancel()` returns early once `done` is set).
//! `WM_DISPLAYCHANGE`/`WM_DPICHANGED` stale geometry; hotplug/DPI cancel.
//! Failed activation at open returns `Err`, not an unkillable overlay. Failed
//! monitor enumeration only means holes unknown. Failed snapshot/setup = `Err`.
//! `WM_SETTINGCHANGE`, `WM_SYSCOLORCHANGE`, wallpaper/theme, focus-loss-alone
//! don't cancel; frozen content stays. Other keys/buttons don't confirm/cancel.
//!
//! Nested `WM_HOTKEY`: discarded + counted; not dispatched/reposted/cancelled.
//! `WM_QUIT`: cancelled + re-posted (`PostQuitMessage`, original `wParam`);
//! never permanently consumed. Nested-modal `WM_HOTKEY`/`WM_QUIT`, otherwise
//! delivered on this thread, are observed only while this loop runs.
//! Caller, not this module, re-shows hidden UI + restores panels; restores
//! previous foreground only if overlay was foreground; focus/cursor best effort;
//! never override newer user focus; `WA_INACTIVE` doesn't reactivate.
//! Dedicated Win32 service thread; modal loop; no workers/nested `select_region`.
//! No clipboard, accounts, cursor move, screen/system changes, persistence,
//! logs, instruction-following from pixels. No extra restoration.
//!
//! ## Incremental painting
//!
//! `WM_PAINT` blits only `ps.rcPaint` of the dimmed frame (plus the selection
//! inside it); still `SRCCOPY`, no scaling. A drag repaints only the union of
//! the previous and new selection rectangles plus one full-width band per
//! selection top: the `WxH px` label is clamped horizontally, so its band spans
//! the client width. No `InvalidateRect(NULL)` per mouse move and no
//! whole-frame copy per move.
//!
//! Each paint is composed off-screen in a reusable back buffer (a DIB section
//! that grows to the largest dirty region, never shrinks) and copied to the
//! window with a single `BitBlt`, so DWM never composes an intermediate GDI step
//! (dimmed frame without selection, border without label). The very first frame
//! is painted the same way through `GetDC(hwnd)` **before** `ShowWindow`, so the
//! first composed frame is already the dimmed desktop instead of an empty or
//! undefined surface (F1-01 hypothesis H1). If the buffer cannot be created the
//! paint falls back to drawing directly (still correct, just without the
//! flicker guarantee).
//!
//! ## Limitations
//!
//! Windows only; virtual bounds `SM_*VIRTUALSCREEN`; no size = `Err`.
//! Black = known uncovered holes or BitBlt black, not reconstruction. Protected
//! / secure / DRM / fullscreen-exclusive / accelerated / occluded pixels may
//! be unavailable; already-composited DWM screen content is all BitBlt provides.
//! No monitor list -> holes can't be identified. Holes are selectable black.
//! Snapshot once; no live update. Pixel-exact `BI_RGB` SDR; no antialias,
//! colour management, HDR, scaling; X forced opaque on output; no cursor sprite.
//! Output has no source-position metadata; original snapshot pixels returned.
//! `i32::MAX` GDI; checked `usize` + `u32`; `Err`, not truncation; huge screens
//! can fail allocation. No `i16`, `GET_X/LPARAM`; `GetCursorPos` `i32`.
//! Clamped virtual rect; no wrapping negatives; any monitors; reverse normalize.
//! 1×1 minimum; click-no-drag cancels. Half-open `[x0,x1)×[y0,y1)` after min/max;
//! `width=|x1-x0|`, `height=|y1-y0|`. Border + dimension display-only.
//!
//! ## Win32 reentrancy + teardown
//!
//! No pointee refs across synchronous `SetCapture`, `ReleaseCapture`,
//! `DefWindowProcW`, `BeginPaint`, `EndPaint`, `SetFocus`, `SetForegroundWindow`,
//! `SetWindowPos`, `ShowWindow`; copy scalars; re-read afterwards. Specifically
//! `WM_LBUTTONUP`, `WM_CREATE`, `WM_PAINT`, `WM_CAPTURECHANGED`. `WM_LBUTTONUP`
//! sets owned `done/outcome`; releases last; no `invalidate`. Failed activation
//! tears down. `catch_unwind`; panic fallback cancels + releases. `Drop` + order:
//! `ScreenDC`, `Dib`, `GdiObject`, class; `ReleaseCapture`, `DestroyWindow`,
//! `GWLP_USERDATA`, class `UnregisterClassW`, `Box`, GDI + context. Best effort
//! teardown failure doesn't invalidate already-cropped output; no `mem::zeroed`;
//! POD `Default`. Only atomic class-name counter process-global.
//!
//! ## Diagnostic instrumentation (opt-in, off by default)
//!
//! `CAPTURADOR_DIAG=1` enables a timing/lifecycle probe for the region
//! selector. The variable is read once per process (cached in a `OnceLock`);
//! anything else (unset, empty, `0`, `true`) leaves it off, and the only cost
//! then is one cached `bool` test per capture. With
//! `CAPTURADOR_DIAG_FILE=<path>` the report is appended to that file; without
//! it the report goes to stderr. Every line starts with `[diag]`.
//!
//! Recorded with `QueryPerformanceCounter` (resolved at runtime with
//! `GetProcAddress`, so no extra `windows-sys` feature is needed): `t_entry`
//! (first point reachable here; the caller hides the panel and calls
//! `DwmFlush` before this, so `t_entry` is the end of `t_flush` plus thread
//! spawn), `t_monitors`, `t_metrics`, `t_snapshot`, `t_dim`, `t_resources`,
//! `t_create`, `t_first_paint` (pre-`ShowWindow` frame), `t_show`,
//! `t_activate`, `t_update`, `t_loop`, the first `WM_PAINT`, `t_teardown`,
//! `t_destroy`, `t_crop` and the total duration; lifecycle message counts
//! (total, before `ShowWindow`, and the first 500 ms after it, per class);
//! the teardown/cancel reason; and how many `WM_MOUSEMOVE`s actually
//! repainted the selection. `t_hide` and `t_flush` happen in `ui.rs` /
//! `platform.rs` before this module runs: the hub can now emit them with
//! [`diag_mark_external`] / [`diag_mark_external_at`] (see below) instead of
//! duplicating the probe. The probe never logs screen pixels, window titles or
//! user paths, and it does not add `Sleep`/`DwmFlush`/extra paints or change
//! teardown order. Disable it by unsetting `CAPTURADOR_DIAG`.
//!
//! ### Caller-side marks (before the probe exists)
//!
//! [`diag_timestamp`] returns a QPC timestamp in microseconds (same epoch for
//! the whole process; only differences matter) or `None` when the probe is
//! off. [`diag_mark_external`] records `name` with the current timestamp, and
//! [`diag_mark_external_at`] records an explicit `us` value (e.g. captured
//! before a slow call). They can be called from the UI thread or the worker
//! **before** `select_region` starts: marks are buffered in a bounded static
//! (`EXTERNAL_LIMIT`), only while the probe is enabled and without allocating
//! when it is off, and the next probe report prints them as
//! `[diag] external <name> us=<n>` with `n` relative to that report's
//! `t_entry` (pre-probe marks are negative). If no probe report ever runs
//! (e.g. another capture mode, the app is busy, or the selector is never
//! reached) the marks produce **no output**; they remain buffered and the next
//! report drains them, so nothing is invented. Buffering assumes one region
//! capture at a time, which the application already serializes.
//!
//! ## Required `windows-sys = "0.61.2"`
//!
//! ```toml
//! features = [
//!   "Win32_Foundation", "Win32_Graphics_Gdi", "Win32_System_LibraryLoader",
//!   "Win32_UI_HiDpi", "Win32_UI_Input_KeyboardAndMouse",
//!   "Win32_UI_WindowsAndMessaging",
//! ]
//! ```
//!
//! ## DPI + memory
//!
//! Caller activates `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` at process
//! start before windows. We verify PMv2 with `GetThreadDpiAwarenessContext` +
//! `AreDpiAwarenessContextsEqual`, attempt `SetProcessDpiAwarenessContext` once
//! (best effort; only succeeds before windows exist) and return `Err` when the
//! process is DPI-aware in any other mode: continuing would read logical
//! coordinates where physical pixels are required. Can't retrofit DPI mode.
//! Physical px; no DIPs. No i16. Caller restores. `origin + rect`. Caller
//! recovery / focus; `SetForegroundWindow` may be denied; no tricks.
//! Exactly two full-frame BGRX DIBs (`original` + `dimmed`), each `w*h*4`;
//! dim and holes are in place; the only other buffers we own are the reusable
//! paint back buffer (at most one full frame, see “Incremental painting”) and
//! the cropped RGBA output (at most `w*h*4`, selection only). `MAX_SNAPSHOT_BYTES`
//! (128 MiB) caps *each* snapshot / DIB, **not** the aggregate. Real aggregate
//! peak, worst case (full-screen selection with both DIBs at the cap):
//! original DIB <=128 MiB + dimmed DIB <=128 MiB + paint buffer <=128 MiB +
//! output RGBA <=128 MiB + the DWM redirection surface the compositor keeps for
//! this topmost popup (~`w*h*4`, <=128 MiB, outside our accounting) =
//! ~640 MiB = ~`5*w*h*4`, not the `2*w*h*4` the two DIBs alone suggest. No
//! full-frame RGBA/BGRA `Vec`.
//! `GDI`, `BitBlt`, `i32::MAX`, `usize`, `u32`, memory checked; output `u32`.

use std::ffi::c_void;
use std::fs::File;
use std::io::Write;
use std::iter::once;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

#[path = "capture_modes.rs"]
pub mod capture_modes;

use windows_sys::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CreateCompatibleDC, CreateDCW,
    CreateDIBSection, CreateFontW, CreateSolidBrush, DIB_RGB_COLORS, DT_LEFT, DT_SINGLELINE,
    DT_TOP, DeleteDC, DeleteObject, DrawTextW, EndPaint, EnumDisplayMonitors, FW_NORMAL, FillRect,
    FrameRect, GdiFlush, GetDC, GetTextExtentPoint32W, HBITMAP, HDC, HGDIOBJ, HMONITOR,
    InvalidateRect, PAINTSTRUCT, RGBQUAD, ReleaseDC, SRCCOPY, SelectObject, SetBkMode,
    SetTextColor, SetWindowOrgEx, TRANSPARENT, UpdateWindow,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::UI::HiDpi::{
    AreDpiAwarenessContextsEqual, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    GetThreadDpiAwarenessContext, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetFocus, ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_DBLCLKS, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GWLP_USERDATA, GetCursor, GetCursorPos, GetForegroundWindow, GetMessageW, GetSystemMetrics,
    GetWindowLongPtrW, HWND_TOPMOST, IDC_CROSS, LoadCursorW, MSG, PostQuitMessage,
    RegisterClassExW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SW_SHOW, SWP_NOMOVE, SWP_NOSIZE, SetCursor, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, TranslateMessage, UnregisterClassW, WA_INACTIVE, WM_ACTIVATE,
    WM_CANCELMODE, WM_CAPTURECHANGED, WM_CLOSE, WM_CREATE, WM_DESTROY, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_ERASEBKGND, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

/// Selected / output rectangle in physical pixels.
///
/// `rgba` is top-down, opaque (alpha = 255) RGBA, `rgba.len() == width * height * 4`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Freeze the virtual desktop and let the user drag a region.
///
/// See module docs for contract, DPI, features, cancellation and teardown.
pub fn select_region() -> Result<Option<Region>, String> {
    select_region_impl()
}

// ---------------------------------------------------------------------------
// Pure geometry (unit tested; no Win32)
// ---------------------------------------------------------------------------

/// Integer point in physical pixels (signed; monitors may be negative).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PointI {
    x: i32,
    y: i32,
}

impl PointI {
    pub(crate) fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// Half-open rectangle `[left, right) × [top, bottom)`, `left <= right`, `top <= bottom`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RectI {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl RectI {
    pub(crate) fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub(crate) fn width(self) -> i32 {
        (i64::from(self.right) - i64::from(self.left)).clamp(0, i32::MAX as i64) as i32
    }

    pub(crate) fn height(self) -> i32 {
        (i64::from(self.bottom) - i64::from(self.top)).clamp(0, i32::MAX as i64) as i32
    }

    pub(crate) fn is_empty(self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    pub(crate) fn width_u32(self) -> u32 {
        u32::try_from(self.width()).unwrap_or(0)
    }

    pub(crate) fn height_u32(self) -> u32 {
        u32::try_from(self.height()).unwrap_or(0)
    }
}

/// Normalize two drag corners into a half-open rectangle. No clamping.
pub(crate) fn normalize_rect(a: PointI, b: PointI) -> RectI {
    let left = a.x.min(b.x);
    let right = a.x.max(b.x);
    let top = a.y.min(b.y);
    let bottom = a.y.max(b.y);
    RectI::new(left, top, right, bottom)
}

/// Clamp a half-open rectangle into `[0, max_w] × [0, max_h]`. Normalizes first.
pub(crate) fn clamp_rect(r: RectI, max_w: i32, max_h: i32) -> RectI {
    let max_w = max_w.max(0);
    let max_h = max_h.max(0);
    let n = normalize_rect(PointI::new(r.left, r.top), PointI::new(r.right, r.bottom));
    let left = n.left.clamp(0, max_w);
    let top = n.top.clamp(0, max_h);
    let right = n.right.clamp(left, max_w);
    let bottom = n.bottom.clamp(top, max_h);
    RectI::new(left, top, right, bottom)
}

/// Smallest rectangle containing both; an empty operand is ignored.
pub(crate) fn union_rects(a: RectI, b: RectI) -> RectI {
    if a.is_empty() {
        return b;
    }
    if b.is_empty() {
        return a;
    }
    RectI::new(
        a.left.min(b.left),
        a.top.min(b.top),
        a.right.max(b.right),
        a.bottom.max(b.bottom),
    )
}

/// Rows above a selection top that the `WxH px` label can occupy.
///
/// The label font is a fixed `-16` physical-px `Segoe UI` (DPI-independent in
/// PMv2; it is not DPI-scaled), so `label_h_total = max(label_h + 2*4, 18)` is
/// ~18–32 px; `48` covers the 2-px gap plus the box with margin.
const LABEL_BAND_ABOVE: i32 = 48;

/// Rows below a selection top that the label can occupy: when there is no room
/// above, the label is drawn inside at `top + 4`, plus its own height.
const LABEL_BAND_BELOW: i32 = 48;

/// Rectangle band that may hold the dimension label for a selection.
fn label_band(selection: RectI, max_w: i32) -> RectI {
    RectI::new(
        0,
        sub_sat(selection.top, LABEL_BAND_ABOVE),
        max_w.max(0),
        selection.top.saturating_add(LABEL_BAND_BELOW),
    )
}

/// Rectangles to repaint when the drag selection changes from `old` to `new`.
///
/// The union of both selection rectangles (inside copy + border) plus the
/// full-width label band of each non-empty selection, clipped to
/// `[0, max_w] × [0, max_h]`. Never the whole client. Up to three rectangles;
/// `InvalidateRect` unions them into the window's update region, so pending
/// paints of intermediate frames stay covered.
///
/// Both inputs are clamped before use, and an **empty result means nothing on
/// screen changes**: if the clamped rectangles are equal (e.g. the pointer
/// moved further beyond the desktop edge while the clamped selection stayed
/// put) there is nothing to repaint. Re-blitting the same band on every such
/// move was pure redundancy; the earlier invalidation already covers it.
fn move_invalidation_rects(old: RectI, new: RectI, max_w: i32, max_h: i32) -> Vec<RectI> {
    let max_w = max_w.max(0);
    let max_h = max_h.max(0);
    let old = clamp_rect(old, max_w, max_h);
    let new = clamp_rect(new, max_w, max_h);
    let mut out: Vec<RectI> = Vec::with_capacity(3);
    if old == new {
        return out;
    }

    let union = union_rects(old, new);
    if !union.is_empty() {
        out.push(union);
    }
    for selection in [old, new] {
        if selection.is_empty() || max_w == 0 || max_h == 0 {
            continue;
        }
        let band = clamp_rect(label_band(selection, max_w), max_w, max_h);
        if !band.is_empty() {
            out.push(band);
        }
    }
    out
}

/// Invalidation produced by one `WM_MOUSEMOVE` while dragging.
///
/// Pure extraction of the window procedure's decision, so the "repaint only
/// what changed" hypothesis is testable without a window: no drag in progress
/// or no pointer movement invalidates nothing, and a real movement invalidates
/// only [`move_invalidation_rects`] (previous ∪ new selection + label bands),
/// never the whole surface.
fn mousemove_invalidation(
    selecting: bool,
    anchor: PointI,
    previous: PointI,
    current: PointI,
    origin: PointI,
    width: u32,
    height: u32,
) -> Vec<RectI> {
    if !selecting || current == previous {
        return Vec::new();
    }
    let old = selection_rect_client(anchor, previous, origin, width, height);
    let new = selection_rect_client(anchor, current, origin, width, height);
    let max_w = i32::try_from(width).unwrap_or(i32::MAX);
    let max_h = i32::try_from(height).unwrap_or(i32::MAX);
    move_invalidation_rects(old, new, max_w, max_h)
}

/// Saturating `a - b`, never wrapping; `i32` in / `i32` out (no `i16` truncation).
fn sub_sat(a: i32, b: i32) -> i32 {
    (i64::from(a) - i64::from(b)).clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

/// Selection rectangle in *client* (overlay-relative) physical pixels, clamped
/// to `[0, max_w] × [0, max_h]`. `anchor_screen` / `current_screen` are physical
/// screen coordinates (may be negative; multi-monitor; reverse drags); `origin`
/// is the virtual-screen origin. Never reads `i16`.
pub(crate) fn selection_rect_client(
    anchor_screen: PointI,
    current_screen: PointI,
    origin: PointI,
    max_w: u32,
    max_h: u32,
) -> RectI {
    let a = PointI::new(
        sub_sat(anchor_screen.x, origin.x),
        sub_sat(anchor_screen.y, origin.y),
    );
    let b = PointI::new(
        sub_sat(current_screen.x, origin.x),
        sub_sat(current_screen.y, origin.y),
    );
    let max_w_i32 = i32::try_from(max_w).unwrap_or(i32::MAX);
    let max_h_i32 = i32::try_from(max_h).unwrap_or(i32::MAX);
    clamp_rect(normalize_rect(a, b), max_w_i32, max_h_i32)
}

/// Pixel coverage test used for monitor-hole blacking, in `i64` screen space.
fn rect_contains_i64(r: RectI, x: i64, y: i64) -> bool {
    x >= i64::from(r.left)
        && x < i64::from(r.right)
        && y >= i64::from(r.top)
        && y < i64::from(r.bottom)
}

/// Whether `[origin, origin+size)` contains any pixels not covered by `monitors`.
///
/// Scans monitor spans per row, not per pixel per monitor. Conservative `false`
/// when no monitor rectangles are available (holes unknown); caller then leaves
/// BitBlt output untouched. Screen coords; monitor `right`/`bottom` exclusive.
pub(crate) fn virtual_screen_has_holes(
    origin: PointI,
    width: u32,
    height: u32,
    monitors: &[RectI],
) -> bool {
    if monitors.is_empty() || width == 0 || height == 0 {
        return false;
    }

    let x0 = i64::from(origin.x);
    let y0 = i64::from(origin.y);
    let x1 = x0 + i64::from(width);
    let y1 = y0 + i64::from(height);
    let mut spans: Vec<(i64, i64)> = Vec::with_capacity(monitors.len());

    for sy in y0..y1 {
        spans.clear();
        for m in monitors {
            let mt = i64::from(m.top);
            let mb = i64::from(m.bottom);
            if mt > sy || mb <= sy {
                continue;
            }
            let a = i64::from(m.left).max(x0);
            let b = i64::from(m.right).min(x1);
            if a < b {
                spans.push((a, b));
            }
        }
        if spans.is_empty() {
            return true;
        }
        spans.sort_unstable();

        let mut covered = x0;
        for &(a, b) in &spans {
            if a > covered {
                return true;
            }
            if b > covered {
                covered = b;
            }
            if covered >= x1 {
                break;
            }
        }
        if covered < x1 {
            return true;
        }
    }
    false
}

/// Set pixels not covered by any monitor rect (screen coords) to opaque black.
///
/// `pixels` is a GDI BGRX/BGRA or RGBA buffer (black + opaque output is byte
/// order independent); `width × height`; client `(0,0)` maps to `origin`.
/// No-op when `monitors` is empty (holes unknown). Production calls this on
/// in-place DIB bits; nothing is copied.
pub(crate) fn mask_monitor_holes(
    pixels: &mut [u8],
    width: u32,
    height: u32,
    origin: PointI,
    monitors: &[RectI],
) {
    if monitors.is_empty() || width == 0 || height == 0 {
        return;
    }
    let w = width as usize;
    let h = height as usize;
    let Some(needed_len) = w.checked_mul(h).and_then(|n| n.checked_mul(4)) else {
        return;
    };
    if pixels.len() < needed_len {
        return;
    }
    let width_i64 = i64::from(width);
    let _ = width_i64;
    for y in 0..height as i64 {
        let sy = i64::from(origin.y) + y;
        for x in 0..width as i64 {
            let sx = i64::from(origin.x) + x;
            if monitors.iter().any(|m| rect_contains_i64(*m, sx, sy)) {
                continue;
            }
            let i = ((y as usize) * w + (x as usize)) * 4;
            pixels[i] = 0;
            pixels[i + 1] = 0;
            pixels[i + 2] = 0;
            pixels[i + 3] = 255;
        }
    }
}

/// Crop a `rect` (client coords, half-open, clamped, non-empty) out of an
/// opaque top-down RGBA buffer. `rect` must lie inside `src_width × src_height`.
///
/// Test helper that **delegates to the production crop** ([`crop_bgra_to_rgba`])
/// instead of duplicating the stride/row logic: RGBA→BGRX, real crop, BGRX→RGBA.
/// Its output is therefore opaque (alpha forced to 255), exactly like the
/// shipped path; a channel-order or alpha regression cannot hide behind a
/// second implementation.
#[cfg(test)]
pub(crate) fn crop_rgba(
    src: &[u8],
    src_width: u32,
    src_height: u32,
    rect: RectI,
) -> Result<Vec<u8>, String> {
    // RGBA→BGRX (the DIB memory order), then the real crop+conversion, whose
    // output is already opaque RGBA.
    let bgra = rgba_to_bgra(src)?;
    crop_bgra_to_rgba(&bgra, src_width, src_height, rect)
}

/// Crop + convert only `rect` from an in-place top-down BGRX/BGRA `Dib` to
/// opaque top-down RGBA. No full-frame RGBA/BGRA copy; output has just `w×h×4`.
fn crop_dib_bgra_to_rgba(dib: &Dib, rect: RectI) -> Result<Vec<u8>, String> {
    if dib.bits.is_null() {
        return Err("crop: DIB bits null".to_string());
    }
    let len = (dib.width as usize)
        .checked_mul(dib.height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "crop: DIB size overflows usize".to_string())?;
    // SAFETY: `Dib::new_blank` owns a live `width*height*4` DIB section for
    // `&dib`'s whole lifetime; the slice borrows exactly those bytes for this
    // call only and is not retained. No aliasing with the output `Vec`.
    let source = unsafe { std::slice::from_raw_parts(dib.bits.cast::<u8>(), len) };
    crop_bgra_to_rgba(source, dib.width, dib.height, rect)
}

/// Pure crop + BGRX→opaque-RGBA conversion of a top-down 32-bpp buffer.
///
/// `src` is `src_width * src_height * 4` bytes of B,G,R,X pixels, row-major and
/// top-down (GDI `BI_RGB` memory order). `rect` is the half-open client-space
/// selection and must lie inside the source. This is the single
/// implementation of the production conversion: `crop_dib_bgra_to_rgba` only
/// turns the DIB bits into a slice, so the tests exercise the real path
/// (including negative virtual origins and reversed drags) byte by byte.
fn crop_bgra_to_rgba(
    src: &[u8],
    src_width: u32,
    src_height: u32,
    rect: RectI,
) -> Result<Vec<u8>, String> {
    let src_w = src_width as usize;
    let src_h = src_height as usize;
    let expected_len = src_w
        .checked_mul(src_h)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "crop: source size overflows usize".to_string())?;
    if src.len() != expected_len {
        return Err(format!(
            "crop: source buffer len {} != width*height*4 = {}",
            src.len(),
            expected_len
        ));
    }
    if rect.is_empty() {
        return Err("crop: empty rectangle".to_string());
    }
    if rect.left < 0
        || rect.top < 0
        || rect.left > rect.right
        || rect.top > rect.bottom
        || rect.right > i32::try_from(src_width).unwrap_or(i32::MAX)
        || rect.bottom > i32::try_from(src_height).unwrap_or(i32::MAX)
    {
        return Err(format!(
            "crop: rect {rect:?} outside source {src_width}x{src_height}"
        ));
    }

    let out_w = rect.width() as usize;
    let out_h = rect.height() as usize;
    let src_stride = src_w * 4;
    let dst_stride = out_w * 4;
    let out_len = out_w
        .checked_mul(out_h)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "crop: output size overflows usize".to_string())?;
    let mut out = vec![0u8; out_len];

    for row in 0..out_h {
        let src_start = (rect.top as usize + row) * src_stride + rect.left as usize * 4;
        let dst_start = row * dst_stride;
        for col in 0..out_w {
            let s = src_start + col * 4;
            let d = dst_start + col * 4;
            out[d] = src[s + 2]; // R (BGRX byte 2)
            out[d + 1] = src[s + 1]; // G
            out[d + 2] = src[s]; // B (BGRX byte 0)
            out[d + 3] = 255; // opaque
        }
    }
    Ok(out)
}

/// Dimmed (darkened) copy multiplier, in percent. `45%` brightness = 55% darkening.
const DIM_PERCENT: u32 = 45;

pub(crate) fn dim_channel(v: u8) -> u8 {
    ((u32::from(v) * DIM_PERCENT) / 100) as u8
}

/// Darken B,G,R in an existing top-down BGRX DIB; force X/alpha opaque.
/// In place; no full-frame allocation. `width*height*4` is computed with
/// checked `usize` arithmetic; `Err` (rather than an undimmed frame) on
/// overflow, null bits or zero extent.
unsafe fn darken_dib_bits(bits: *mut c_void, width: u32, height: u32) -> Result<(), String> {
    if bits.is_null() {
        return Err("dim: DIB bits null".to_string());
    }
    if width == 0 || height == 0 {
        return Err("dim: zero extent".to_string());
    }
    let byte_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "dim: size overflows usize".to_string())?;
    let base = bits.cast::<u8>();
    // SAFETY: caller guarantees `byte_len` valid readable+writable bytes;
    // `off + 3 < byte_len` because `byte_len` is a multiple of 4; no aliasing;
    // no callbacks.
    unsafe {
        let mut off = 0usize;
        while off < byte_len {
            let p = base.add(off);
            *p = dim_channel(*p); // B
            *p.add(1) = dim_channel(*p.add(1)); // G
            *p.add(2) = dim_channel(*p.add(2)); // R
            *p.add(3) = 255; // X / opaque
            off += 4;
        }
    }
    Ok(())
}

/// Convert opaque top-down RGBA → opaque BGRX (GDI 32-bpp `BI_RGB` byte order).
#[cfg(test)]
pub(crate) fn rgba_to_bgra(src: &[u8]) -> Result<Vec<u8>, String> {
    if !src.len().is_multiple_of(4) {
        return Err(format!("rgba_to_bgra: len {} not multiple of 4", src.len()));
    }
    let mut out = vec![0u8; src.len()];
    for (i, px) in src.as_chunks::<4>().0.iter().enumerate() {
        let o = i * 4;
        out[o] = px[2]; // B
        out[o + 1] = px[1]; // G
        out[o + 2] = px[0]; // R
        out[o + 3] = 255; // X
    }
    Ok(out)
}

/// Convert a GDI BGRX/BGRA byte slice (top-down, 32-bpp) → opaque top-down RGBA.
#[cfg(test)]
pub(crate) fn bgra_to_rgba(src: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; src.len()];
    for (i, px) in src.as_chunks::<4>().0.iter().enumerate() {
        let o = i * 4;
        out[o] = px[2]; // R from BGRX[2]
        out[o + 1] = px[1]; // G
        out[o + 2] = px[0]; // B from BGRX[0]
        out[o + 3] = 255; // A opaque
    }
    out
}

/// Whether a top-down RGBA buffer is fully opaque (every alpha byte is 255).
///
/// The capture path always produces opaque RGBA (`crop_bgra_to_rgba` forces
/// alpha 255), so this is normally `true`. Empty buffers and lengths that are
/// not a whole number of pixels are not considered opaque.
fn rgba_is_opaque(rgba: &[u8]) -> bool {
    !rgba.is_empty()
        && rgba.len().is_multiple_of(4)
        && rgba.as_chunks::<4>().0.iter().all(|px| px[3] == 255)
}

/// Encode captured pixels as PNG with the capture policy: `Level(3)`
/// compression with adaptive filters, **RGB8 when the image is fully opaque**
/// and RGBA8 only when real transparency exists (some pixel with alpha < 255).
///
/// `rgba` is top-down RGBA (`width * height * 4` bytes), exactly what
/// [`Region`] carries. The decoded PNG is pixel-identical to the input: RGB8
/// drops only the alpha channel, which is 255 in every pixel by definition, so
/// decoding back to RGBA restores the same bytes. The alpha plane is a quarter
/// of the raw bytes and hurts compression, so opaque images (all real captures)
/// are encoded without it.
///
/// This is the encoder the capture store must use: `batch.rs`'s
/// `Store::record` still calls `PngEncoder::new` (Fast + Adaptive + RGBA8)
/// and should delegate here instead (contract documented in the CAP-PNG-01
/// report; batch.rs is owned by another worker).
pub(crate) fn encode_capture_png<W: Write>(
    writer: W,
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<(), String> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    use image::{ExtendedColorType, ImageEncoder};

    if width == 0 || height == 0 {
        return Err(format!("PNG: dimensiones inválidas {width}x{height}"));
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4));
    if expected != Some(rgba.len()) {
        return Err(format!(
            "PNG: {} bytes no coinciden con {width}x{height} RGBA",
            rgba.len()
        ));
    }

    let encoder =
        PngEncoder::new_with_quality(writer, CompressionType::Level(3), FilterType::Adaptive);
    if rgba_is_opaque(rgba) {
        let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
        for px in rgba.chunks_exact(4) {
            rgb.extend_from_slice(&px[..3]);
        }
        encoder
            .write_image(&rgb, width, height, ExtendedColorType::Rgb8)
            .map_err(|e| format!("PNG RGB8: {e}"))
    } else {
        encoder
            .write_image(rgba, width, height, ExtendedColorType::Rgba8)
            .map_err(|e| format!("PNG RGBA8: {e}"))
    }
}

/// Human-readable dimension label, e.g. `"1920x1080 px"`. Pure.
pub(crate) fn dimension_label(rect: RectI) -> String {
    format!("{}x{} px", rect.width(), rect.height())
}

// ---------------------------------------------------------------------------
// Optional diagnostic instrumentation (opt-in; see module docs)
// ---------------------------------------------------------------------------

/// Diagnostic switch: strictly the literal `1` enables the probe.
///
/// Anything else (unset, empty, `0`, `true`) keeps it off, so a stray
/// environment variable can never enable timing or logging in normal use.
fn diag_enabled_value(value: Option<&str>) -> bool {
    matches!(value, Some("1"))
}

/// Record a caller-side diagnostic mark (e.g. `t_hide_done`) at "now".
///
/// May be called from any thread **before** the region probe exists; the mark is
/// buffered (bounded, only while `CAPTURADOR_DIAG` is enabled) and the next
/// probe report prints it as `[diag] external <name> us=<n>`, relative to that
/// capture's `t_entry`. With the probe off this is a cached flag check and an
/// immediate return: no clock read, no lock, no allocation, no output. If no
/// probe report ever runs, the mark produces no output (see module docs).
pub fn diag_mark_external(name: &'static str) {
    if !diag::enabled() {
        return;
    }
    let Some(clock) = diag::clock() else {
        return;
    };
    let us = diag::external_now_us(clock);
    diag::push_external(us, name);
}

mod diag {
    use super::*;
    use std::sync::Mutex;

    /// `BOOL QueryPerformanceCounter(LARGE_INTEGER *)`, resolved at runtime so
    /// this module needs no extra `windows-sys` feature.
    type QpcFn = unsafe extern "system" fn(*mut i64) -> i32;

    /// Resolved `QueryPerformanceCounter` + frequency (ticks per second).
    #[derive(Clone, Copy)]
    pub(super) struct Clock {
        pub(super) counter: QpcFn,
        pub(super) freq: i64,
    }

    impl Clock {
        pub(super) fn now(self) -> i64 {
            let mut ticks: i64 = 0;
            // SAFETY: `counter` is kernel32!QueryPerformanceCounter resolved in
            // `resolve_clock`; `ticks` is a valid writable LARGE_INTEGER. The
            // call cannot reenter this thread's window procedure.
            unsafe { (self.counter)(&mut ticks) };
            ticks
        }

        /// Microseconds from `t0` to `t`, integer math (no float, no panic).
        pub(super) fn micros_since(self, t0: i64, t: i64) -> u64 {
            let delta = i128::from(t) - i128::from(t0);
            let micros = (delta.max(0) * 1_000_000) / i128::from(self.freq.max(1));
            u64::try_from(micros).unwrap_or(u64::MAX)
        }
    }

    /// `GetProcAddress` the two QPC symbols from this process's kernel32.
    ///
    /// kernel32 is always loaded; `GetModuleHandleW(NULL)` never loads a DLL.
    /// `None` (probe disabled) if a symbol is missing or the frequency is
    /// invalid, rather than fabricating timestamps.
    pub(super) fn resolve_clock() -> Option<Clock> {
        // SAFETY: documented kernel32 queries. The proc-name literals are
        // NUL-terminated; the returned addresses are only called with the
        // documented `BOOL (LARGE_INTEGER *)` signature.
        unsafe {
            let module = GetModuleHandleW(null());
            if module.is_null() {
                return None;
            }
            let counter = GetProcAddress(module, b"QueryPerformanceCounter\0".as_ptr())?;
            let frequency = GetProcAddress(module, b"QueryPerformanceFrequency\0".as_ptr())?;
            let counter: QpcFn = std::mem::transmute(counter);
            let frequency: QpcFn = std::mem::transmute(frequency);
            let mut freq: i64 = 0;
            if frequency(&mut freq) == 0 || freq <= 0 {
                return None;
            }
            Some(Clock { counter, freq })
        }
    }

    /// Where the report goes: stderr unless `CAPTURADOR_DIAG_FILE` opens.
    pub(super) enum Sink {
        File(File),
        Stderr,
        /// Tests: keep `Drop` silent (no output, no file).
        #[cfg(test)]
        Discard,
    }

    static ENABLED: OnceLock<bool> = OnceLock::new();

    /// Cached `CAPTURADOR_DIAG` read (once per process, before the first use).
    pub(super) fn enabled() -> bool {
        *ENABLED
            .get_or_init(|| diag_enabled_value(std::env::var("CAPTURADOR_DIAG").ok().as_deref()))
    }

    static CLOCK: OnceLock<Option<Clock>> = OnceLock::new();

    /// Cached clock resolution: one `GetProcAddress` per process.
    ///
    /// The warning is printed once, only when the probe is enabled.
    pub(super) fn clock() -> Option<Clock> {
        *CLOCK.get_or_init(|| {
            let resolved = resolve_clock();
            if resolved.is_none() {
                eprintln!("[diag] QueryPerformanceCounter unavailable; probe disabled");
            }
            resolved
        })
    }

    /// Caller-emitted marks, in the process-wide diagnostic epoch (µs).
    ///
    /// Only touched when the probe is enabled; `Vec::new()` is const, so the
    /// static itself allocates nothing until a mark is actually pushed.
    static EXTERNAL: Mutex<Vec<(i64, &'static str)>> = Mutex::new(Vec::new());

    /// Hard cap so a process whose probe never runs cannot grow the buffer
    /// without bound. Overflow is silently dropped (diagnostic only).
    pub(super) const EXTERNAL_LIMIT: usize = 128;

    static EXT_EPOCH: OnceLock<i64> = OnceLock::new();

    /// Microseconds since the first diagnostic use in this process.
    ///
    /// Uses `QueryPerformanceCounter`; the epoch is process-wide so marks from
    /// the UI thread and the capture worker are comparable.
    pub(super) fn external_now_us(clock: Clock) -> i64 {
        let now = clock.now();
        let epoch = *EXT_EPOCH.get_or_init(|| now);
        let micros = clock.micros_since(epoch, now);
        i64::try_from(micros).unwrap_or(i64::MAX)
    }

    /// Buffer one caller-side mark (bounded, no panic on a poisoned mutex).
    pub(super) fn push_external(us: i64, name: &'static str) {
        if let Ok(mut marks) = EXTERNAL.lock() {
            if marks.len() < EXTERNAL_LIMIT {
                marks.push((us, name));
            }
        }
    }

    /// Take every buffered caller-side mark, leaving an empty buffer.
    pub(super) fn drain_external() -> Vec<(i64, &'static str)> {
        match EXTERNAL.lock() {
            Ok(mut marks) => std::mem::take(&mut *marks),
            Err(_) => Vec::new(),
        }
    }

    /// `Diag` with a fixed fake clock and a discarding sink.
    #[cfg(test)]
    pub(super) fn test_diag() -> Diag {
        unsafe extern "system" fn fake_counter(out: *mut i64) -> i32 {
            if !out.is_null() {
                // SAFETY: the caller passes a live `i64` out-parameter.
                unsafe { *out = 42 };
            }
            1
        }
        Diag {
            clock: Clock {
                counter: fake_counter,
                freq: 1_000_000,
            },
            t0: 0,
            marks: Vec::new(),
            sink: Sink::Discard,
            emitted: false,
            geometry: None,
            reason: "pending",
            show_at: None,
            first_paint_at: None,
            first_paint_rc: None,
            counters: MsgCounters::default(),
            external: Vec::new(),
            ext_offset_us: 0,
        }
    }
}

/// Message/repaint counters; allocated only when the probe is enabled.
#[derive(Default)]
struct MsgCounters {
    msg_total: u32,
    msg_before_show: u32,
    msg_first_500ms: u32,
    paint: u32,
    erase: u32,
    mousemove: u32,
    setcursor: u32,
    activate_inactive: u32,
    capturechanged: u32,
    cancelmode: u32,
    close: u32,
    displaychange: u32,
    dpichanged: u32,
    keydown: u32,
    lbutton_down: u32,
    lbutton_up: u32,
    other: u32,
    moves_seen: u32,
    move_repaints: u32,
}

/// Opt-in capture timeline. `None` (the default) means no timestamps, no
/// counters, no formatting and no I/O; the window procedure only tests a null
/// pointer per message.
struct Diag {
    clock: diag::Clock,
    t0: i64,
    marks: Vec<(i64, &'static str)>,
    sink: diag::Sink,
    emitted: bool,
    geometry: Option<(usize, PointI, u32, u32)>,
    reason: &'static str,
    show_at: Option<i64>,
    first_paint_at: Option<i64>,
    first_paint_rc: Option<RectI>,
    counters: MsgCounters,
    /// Caller-side marks in the process-wide diagnostic epoch (µs).
    external: Vec<(i64, &'static str)>,
    /// `external_now_us` value at `t_entry`, so external marks print relative
    /// to this capture (pre-probe marks are negative).
    ext_offset_us: i64,
}

impl Diag {
    /// `None` unless `CAPTURADOR_DIAG=1`; reads the environment once.
    fn start() -> Option<Self> {
        if !diag::enabled() {
            return None;
        }
        let clock = diag::clock()?;
        let sink = match std::env::var_os("CAPTURADOR_DIAG_FILE") {
            Some(path) if !path.is_empty() => {
                match std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&path)
                {
                    Ok(file) => diag::Sink::File(file),
                    Err(error) => {
                        // The path itself is never printed (no user paths).
                        eprintln!(
                            "[diag] cannot open CAPTURADOR_DIAG_FILE ({error}); using stderr"
                        );
                        diag::Sink::Stderr
                    }
                }
            }
            _ => diag::Sink::Stderr,
        };
        let t0 = clock.now();
        // Marks the caller emitted before this probe exists (e.g. `t_hide_*`,
        // `t_flush_done`) belong to this report. `ext_offset_us` is this
        // capture's `t_entry` in the external epoch, so they print relative to
        // it (negative when they happened earlier).
        let ext_offset_us = diag::external_now_us(clock);
        let external = diag::drain_external();
        Some(Self {
            clock,
            t0,
            marks: Vec::with_capacity(24),
            sink,
            emitted: false,
            geometry: None,
            reason: "pending",
            show_at: None,
            first_paint_at: None,
            first_paint_rc: None,
            counters: MsgCounters::default(),
            external,
            ext_offset_us,
        })
    }

    fn mark(&mut self, name: &'static str) {
        let t = self.clock.now();
        if name == "t_show" {
            self.show_at = Some(t);
        }
        self.marks.push((t, name));
    }

    fn set_geometry(&mut self, monitors: usize, origin: PointI, width: u32, height: u32) {
        self.geometry = Some((monitors, origin, width, height));
    }

    /// First reason wins: a cancel path never overwrites a completed selection.
    fn set_reason(&mut self, reason: &'static str) {
        if self.reason == "pending" {
            self.reason = reason;
        }
    }

    fn note_message(&mut self, msg: u32, wparam: WPARAM) {
        let now = self.clock.now();
        self.counters.msg_total = self.counters.msg_total.saturating_add(1);
        match self.show_at {
            Some(show) if now.saturating_sub(show) <= self.clock.freq / 2 => {
                self.counters.msg_first_500ms = self.counters.msg_first_500ms.saturating_add(1);
            }
            Some(_) => {}
            None => {
                self.counters.msg_before_show = self.counters.msg_before_show.saturating_add(1);
            }
        }
        let c = &mut self.counters;
        match msg {
            WM_PAINT => c.paint = c.paint.saturating_add(1),
            WM_ERASEBKGND => c.erase = c.erase.saturating_add(1),
            WM_MOUSEMOVE => c.mousemove = c.mousemove.saturating_add(1),
            WM_SETCURSOR => c.setcursor = c.setcursor.saturating_add(1),
            WM_ACTIVATE => {
                if u32::try_from(wparam & 0xFFFF).unwrap_or(u32::MAX) == WA_INACTIVE {
                    c.activate_inactive = c.activate_inactive.saturating_add(1);
                }
            }
            WM_CAPTURECHANGED => c.capturechanged = c.capturechanged.saturating_add(1),
            WM_CANCELMODE => c.cancelmode = c.cancelmode.saturating_add(1),
            WM_CLOSE => c.close = c.close.saturating_add(1),
            WM_DISPLAYCHANGE => c.displaychange = c.displaychange.saturating_add(1),
            WM_DPICHANGED => c.dpichanged = c.dpichanged.saturating_add(1),
            WM_KEYDOWN => c.keydown = c.keydown.saturating_add(1),
            WM_LBUTTONDOWN => c.lbutton_down = c.lbutton_down.saturating_add(1),
            WM_LBUTTONUP => c.lbutton_up = c.lbutton_up.saturating_add(1),
            _ => c.other = c.other.saturating_add(1),
        }
    }

    fn note_first_paint(&mut self, rc: RECT) {
        if self.first_paint_at.is_some() {
            return;
        }
        let now = self.clock.now();
        self.first_paint_at = Some(now);
        self.first_paint_rc = Some(RectI::new(rc.left, rc.top, rc.right, rc.bottom));
        self.marks.push((now, "t_first_wm_paint"));
    }

    /// One `WM_MOUSEMOVE` handled while selecting; `repainted` is whether it
    /// invalidated anything (see [`mousemove_invalidation`]).
    fn note_move(&mut self, repainted: bool) {
        self.counters.moves_seen = self.counters.moves_seen.saturating_add(1);
        if repainted {
            self.counters.move_repaints = self.counters.move_repaints.saturating_add(1);
        }
    }

    /// One `[diag]`-prefixed report. No screen pixels, titles or user paths.
    fn render(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::with_capacity(1024);
        let profile = if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        };
        let (monitors, origin, vw, vh) = self.geometry.unwrap_or((0, PointI::new(0, 0), 0, 0));
        let _ = writeln!(
            out,
            "[diag] start profile={profile} pid={} monitors={monitors} virtual=({},{},{}x{})",
            std::process::id(),
            origin.x,
            origin.y,
            vw,
            vh
        );
        for &(t, name) in &self.marks {
            let _ = writeln!(
                out,
                "[diag] mark {name} us={}",
                self.clock.micros_since(self.t0, t)
            );
        }
        for &(us, name) in &self.external {
            let _ = writeln!(
                out,
                "[diag] external {name} us={}",
                us.saturating_sub(self.ext_offset_us)
            );
        }
        if let (Some(show), Some(paint)) = (self.show_at, self.first_paint_at) {
            let rc = self
                .first_paint_rc
                .map(|r| (r.left, r.top, r.right, r.bottom));
            let _ = writeln!(
                out,
                "[diag] first_wm_paint after_show_us={} rc={rc:?}",
                self.clock.micros_since(show, paint)
            );
        }
        let c = &self.counters;
        let total = self.clock.micros_since(self.t0, self.clock.now());
        let _ = writeln!(
            out,
            "[diag] summary reason={} total_us={total} msg_total={} msg_before_show={} \
             msg_first_500ms={} wm_paint={} wm_erase={} wm_mousemove={} moves_selecting={} \
             move_repaints={} wm_setcursor={} activate_inactive={} capturechanged={} \
             cancelmode={} close={} displaychange={} dpichanged={} keydown={} lbutton_down={} \
             lbutton_up={} other={}",
            self.reason,
            c.msg_total,
            c.msg_before_show,
            c.msg_first_500ms,
            c.paint,
            c.erase,
            c.mousemove,
            c.moves_seen,
            c.move_repaints,
            c.setcursor,
            c.activate_inactive,
            c.capturechanged,
            c.cancelmode,
            c.close,
            c.displaychange,
            c.dpichanged,
            c.keydown,
            c.lbutton_down,
            c.lbutton_up,
            c.other
        );
        out.push_str(
            "[diag] caller_marks t_hide=unavailable t_flush=unavailable \
             note=caller-side-not-instrumented\n",
        );
        out.push_str("[diag] end\n");
        out
    }

    fn flush(&mut self) {
        if self.emitted {
            return;
        }
        self.emitted = true;
        // Marks emitted after the probe was created (e.g. caller-side shutdown
        // marks) belong to this capture as well.
        self.external.extend(diag::drain_external());
        let text = self.render();
        match &mut self.sink {
            diag::Sink::File(file) => {
                let _ = file.write_all(text.as_bytes());
                let _ = file.flush();
            }
            diag::Sink::Stderr => {
                let _ = std::io::stderr().write_all(text.as_bytes());
            }
            #[cfg(test)]
            diag::Sink::Discard => {}
        }
    }
}

impl Drop for Diag {
    fn drop(&mut self) {
        // Also covers `?`/early-return paths: one report per capture.
        self.flush();
    }
}

// ---------------------------------------------------------------------------
// Win32 plumbing
// ---------------------------------------------------------------------------

fn os_error(context: &str) -> String {
    format!("{context}: {}", std::io::Error::last_os_error())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(once(0)).collect()
}

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)
}

fn point_win_to_i(p: POINT) -> PointI {
    PointI::new(p.x, p.y)
}

fn cursor_pos(fallback: PointI) -> PointI {
    let mut p = POINT::default();
    // SAFETY: `p` is a valid out-param; `GetCursorPos` needs no other invariants.
    let ok = unsafe { GetCursorPos(&mut p) };
    if ok == 0 {
        // Failure leaves `p` unspecified; keep last known physical `i32`
        // position. No `i16`; no fabricated coordinate; callers clamp anyway.
        fallback
    } else {
        point_win_to_i(p)
    }
}

/// Verify the process is per-monitor DPI aware v2 (physical pixels).
///
/// Attempts `SetProcessDpiAwarenessContext` only when not already v2. Returns
/// `Err` when the process is aware in any other mode: the overlay and all
/// coordinates here assume physical pixels, so continuing would silently mix
/// logical and physical units on scaled monitors.
fn ensure_per_monitor_v2() -> Result<(), String> {
    // SAFETY: documented DPI-context queries with no preconditions; the thread
    // context is what this thread's windows/messages use. Context handles are
    // opaque: they must be compared with `AreDpiAwarenessContextsEqual`, never
    // with `==` (documented pitfall).
    let current = unsafe { GetThreadDpiAwarenessContext() };
    if current.is_null() {
        return Err(os_error("GetThreadDpiAwarenessContext failed"));
    }
    if unsafe { AreDpiAwarenessContextsEqual(current, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }
        != 0
    {
        return Ok(());
    }

    // Best effort: only succeeds if the process has not fixed its awareness
    // yet (no windows created). Ignored result; verified below.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

    let after = unsafe { GetThreadDpiAwarenessContext() };
    if !after.is_null()
        && unsafe {
            AreDpiAwarenessContextsEqual(after, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        } != 0
    {
        return Ok(());
    }
    Err(
        "el proceso no es DPI-aware por monitor (v2); las coordenadas físicas no serían fiables"
            .to_string(),
    )
}

fn bitmap_info(width: i32, height_signed: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: height_signed, // negative = top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [RGBQUAD {
            rgbBlue: 0,
            rgbGreen: 0,
            rgbRed: 0,
            rgbReserved: 0,
        }; 1],
    }
}

const GDI_ERROR_SENTINEL: isize = -1;

fn gdi_obj_ok(o: HGDIOBJ) -> bool {
    !o.is_null() && o as isize != GDI_ERROR_SENTINEL
}

// ---------------------------------------------------------------------------
// RAII GDI guards
// ---------------------------------------------------------------------------

/// Screen DC created with `CreateDCW("DISPLAY", ...)`; `DeleteDC` on drop.
struct ScreenDC {
    dc: HDC,
}

impl ScreenDC {
    fn new() -> Result<Self, String> {
        let driver = wide("DISPLAY");
        // SAFETY: `driver` is a NUL-terminated UTF-16 string alive for the call;
        // device/port/pdm are NULL per docs for the whole-display DC.
        let dc = unsafe { CreateDCW(driver.as_ptr(), null(), null(), null()) };
        if dc.is_null() {
            return Err(os_error("CreateDCW(DISPLAY) failed"));
        }
        Ok(Self { dc })
    }
}

impl Drop for ScreenDC {
    fn drop(&mut self) {
        if !self.dc.is_null() {
            // SAFETY: `dc` came from `CreateDCW`, not shared; `DeleteDC` is safe.
            unsafe { DeleteDC(self.dc) };
        }
    }
}

/// 32-bpp top-down DIB section + memory DC, original object restored on drop.
struct Dib {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut c_void,
    width: u32,
    height: u32,
}

impl Dib {
    /// Blank `width × height` top-down BGRX DIB section + compatible DC.
    fn new_blank(ref_dc: HDC, width: u32, height: u32) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err("DIB: zero extent".to_string());
        }
        let width_i32 = i32::try_from(width).map_err(|_| "DIB: width > i32::MAX".to_string())?;
        let height_i32 = i32::try_from(height).map_err(|_| "DIB: height > i32::MAX".to_string())?;
        let needed = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| "DIB: size overflows usize".to_string())?;

        // SAFETY: `CreateCompatibleDC(NULL)`/`(ref_dc)` yields a memory DC; we
        // check for NULL. `CreateDIBSection` receives a valid BITMAPINFO, a
        // valid `*mut *mut c_void`, NULL section handle, offset 0; on success
        // `bits` points to `needed` writable bytes owned by the DIB.
        unsafe {
            let dc = CreateCompatibleDC(ref_dc);
            if dc.is_null() {
                return Err(os_error("CreateCompatibleDC failed"));
            }
            let mut result = Self {
                dc,
                bmp: null_mut(),
                old: null_mut(),
                bits: null_mut(),
                width,
                height,
            };
            let _ = needed;

            let bmi = bitmap_info(width_i32, -height_i32);
            let mut bits: *mut c_void = null_mut();
            let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() {
                return Err(os_error("CreateDIBSection failed (no bitmap)"));
            } // `result` Drop will DeleteDC.
            result.bmp = bmp; // `result` Drop will DeleteObject on error.
            if bits.is_null() {
                return Err(os_error("CreateDIBSection failed (no bits)"));
            }
            result.bits = bits;

            let old = SelectObject(dc, bmp);
            if !gdi_obj_ok(old) {
                // `result` Drop will restore nothing; delete bmp; DeleteDC.
                return Err(os_error("SelectObject(DIB) failed"));
            }
            result.old = old;
            Ok(result)
        }
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: all handles originated from successful GDI creation in
        // `new_blank`; restoring `old`, deleting `bmp`, deleting `dc`; order
        // matters. Failed partial construction leaves nulls; every call skipped.
        unsafe {
            if !self.dc.is_null() {
                if !self.old.is_null() {
                    SelectObject(self.dc, self.old);
                }
                if !self.bmp.is_null() {
                    DeleteObject(self.bmp);
                }
                DeleteDC(self.dc);
            } else if !self.bmp.is_null() {
                DeleteObject(self.bmp);
            }
        }
    }
}

/// Offscreen paint target reused across `WM_PAINT`s.
///
/// A paint composes the whole dirty region here and blits it to the window in
/// one operation. Painting straight to the window DC lets DWM compose
/// intermediate GDI steps (dimmed frame without the selection, border without
/// the label), which is the flicker seen while the mouse moves. The buffer only
/// ever grows to the largest dirty region, not necessarily the full desktop.
struct PaintBuffer {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    width: i32,
    height: i32,
}

impl PaintBuffer {
    fn empty() -> Self {
        Self {
            dc: null_mut(),
            bitmap: null_mut(),
            previous: null_mut(),
            width: 0,
            height: 0,
        }
    }

    /// Returns a DC with a bitmap of at least `width × height`, growing (never
    /// shrinking) the buffer. `None` means "fall back to direct painting".
    unsafe fn ensure(&mut self, width: i32, height: i32) -> Option<HDC> {
        if width <= 0 || height <= 0 {
            return None;
        }
        // SAFETY: `dc` is either null or our own memory DC; no aliasing.
        unsafe {
            if self.dc.is_null() {
                let dc = CreateCompatibleDC(null_mut());
                if dc.is_null() {
                    return None;
                }
                self.dc = dc;
            }
            if !self.bitmap.is_null() && self.width >= width && self.height >= height {
                return Some(self.dc);
            }

            let info = bitmap_info(width, -height); // negative = top-down
            let mut bits: *mut c_void = null_mut();
            let bitmap = CreateDIBSection(self.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                return None;
            }
            if !self.previous.is_null() {
                SelectObject(self.dc, self.previous);
                self.previous = null_mut();
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            self.bitmap = bitmap;
            self.width = width;
            self.height = height;
            let previous = SelectObject(self.dc, bitmap);
            if !gdi_obj_ok(previous) {
                DeleteObject(bitmap);
                self.bitmap = null_mut();
                self.width = 0;
                self.height = 0;
                return None;
            }
            self.previous = previous;
            Some(self.dc)
        }
    }
}

impl Drop for PaintBuffer {
    fn drop(&mut self) {
        // SAFETY: handles came from successful creation in `ensure`; restore the
        // original bitmap before deleting ours, then the DC. Nulls are skipped.
        unsafe {
            if !self.dc.is_null() {
                if !self.previous.is_null() {
                    SelectObject(self.dc, self.previous);
                }
                if !self.bitmap.is_null() {
                    DeleteObject(self.bitmap);
                }
                DeleteDC(self.dc);
            } else if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
    }
}

/// Owned GDI object (brush / font / pen); `DeleteObject` on drop.
struct GdiObject(HGDIOBJ);

impl GdiObject {
    fn raw(&self) -> HGDIOBJ {
        self.0
    }
}

impl Drop for GdiObject {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` came from `CreateSolidBrush` / `CreateFontW`;
            // nothing else owns it; `DeleteObject` on a valid object.
            unsafe { DeleteObject(self.0) };
        }
    }
}

// ---------------------------------------------------------------------------
// Monitors
// ---------------------------------------------------------------------------

unsafe extern "system" fn collect_monitor(
    _hmonitor: HMONITOR,
    _hdc: HDC,
    rect: *mut RECT,
    data: LPARAM,
) -> i32 {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if rect.is_null() || data == 0 {
            return;
        }
        // SAFETY: `data` is a `*mut Vec<RectI>` we passed; `rect` is a valid
        // out-pointer supplied by `EnumDisplayMonitors`. We copy it out.
        let out = unsafe { &mut *(data as *mut Vec<RectI>) };
        let r = unsafe { &*rect };
        let ri = RectI::new(r.left, r.top, r.right, r.bottom);
        if !ri.is_empty() {
            out.push(ri);
        }
    }));
    1 // TRUE: keep enumerating; no panic crosses FFI
}

/// Physical monitor rectangles in screen coords (virtual desktop). Empty on failure.
fn monitor_rects() -> Vec<RectI> {
    let mut out: Vec<RectI> = Vec::new();
    let data = (&mut out) as *mut Vec<RectI>;
    // SAFETY: `data` points to a live `Vec`; `EnumDisplayMonitors` calls our
    // `extern "system"` callback synchronously; NULL hdc / NULL clip rect per
    // docs enumerate all monitors. We keep `out` alive until return.
    let ok =
        unsafe { EnumDisplayMonitors(null_mut(), null(), Some(collect_monitor), data as LPARAM) };
    if ok == 0 {
        // Requirement: holes black *if possible*; enumeration failure just
        // leaves `out` (possibly partial); we return what we got.
    }
    out
}

// ---------------------------------------------------------------------------
// Capture
// ---------------------------------------------------------------------------

/// Capture the frozen virtual desktop `origin + (w,h)` into opaque top-down RGBA.
///
/// `origin` is the virtual-screen origin (may be negative). `monitors` are
/// physical screen rects; pixels inside the virtual rect covered by no monitor
/// are forced opaque black. Returns `Err` on any hard capture failure.
fn capture_virtual_desktop(
    origin: PointI,
    width: u32,
    height: u32,
    monitors: &[RectI],
) -> Result<Dib, String> {
    let width_i32 = i32::try_from(width).map_err(|_| "capture: width > i32::MAX".to_string())?;
    let height_i32 = i32::try_from(height).map_err(|_| "capture: height > i32::MAX".to_string())?;
    let needed = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "capture: size overflows usize".to_string())?;

    let screen = ScreenDC::new()?;
    let original = Dib::new_blank(screen.dc, width, height)?;

    // SAFETY: `original.dc` has a `width×height` BGRX DIB; `screen.dc` is a
    // display DC; source coordinates may be negative; `BitBlt` return checked;
    // `GdiFlush`; no other thread shares this DC.
    let ok = unsafe {
        BitBlt(
            original.dc,
            0,
            0,
            width_i32,
            height_i32,
            screen.dc,
            origin.x,
            origin.y,
            SRCCOPY,
        )
    };
    unsafe { GdiFlush() };
    if ok == 0 {
        return Err(os_error("BitBlt snapshot failed"));
    }
    if original.bits.is_null() {
        return Err("capture: DIB bits null".to_string());
    }

    // Black only real monitor holes, in place. If coverage proves complete we
    // skip the per-pixel scan; if monitors are unknown we leave BitBlt output.
    if virtual_screen_has_holes(origin, width, height, monitors) {
        // `needed` is the already-checked `w*h*4` for this DIB.
        // SAFETY: `original` exclusively owns `width*height*4` readable +
        // writable bytes; `GdiFlush` called; no full-frame copy is made. The
        // snapshot is not selected into any other DC; GDI does not retain it.
        let pixels = unsafe { std::slice::from_raw_parts_mut(original.bits.cast::<u8>(), needed) };
        mask_monitor_holes(pixels, width, height, origin, monitors);
    }

    Ok(original)
}

// ---------------------------------------------------------------------------
// Overlay
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Pending,
    Selected(RectI),
    Cancelled,
}

impl Outcome {
    fn cancel(&mut self) {
        *self = Outcome::Cancelled;
    }
}

/// Turn the overlay outcome into the public result.
///
/// The single production path from a completed drag to `Region`: only the
/// selected rectangle is cropped from the *original* (undimmed, unscaled,
/// frozen) DIB through [`crop_dib_bgra_to_rgba`]. `Cancelled`/`Pending` never
/// read pixels and never produce a partial image.
fn region_from_outcome(outcome: Outcome, dib: &Dib) -> Result<Option<Region>, String> {
    match outcome {
        Outcome::Selected(rect) => {
            let rgba = crop_dib_bgra_to_rgba(dib, rect)?;
            Ok(Some(Region {
                width: rect.width_u32(),
                height: rect.height_u32(),
                rgba,
            }))
        }
        Outcome::Cancelled | Outcome::Pending => Ok(None),
    }
}

struct OverlayState {
    origin: PointI,
    width: u32,
    height: u32,
    original_dc: HDC,
    dimmed_dc: HDC,
    border_brush: HGDIOBJ,
    label_bg_brush: HGDIOBJ,
    font: HGDIOBJ,
    selecting: bool,
    anchor: PointI,  // screen coords
    current: PointI, // screen coords
    done: bool,
    outcome: Outcome,
    nested_hotkeys_discarded: u32,
    /// Double-buffered paint target (see [`PaintBuffer`]).
    buffer: PaintBuffer,
    /// Opt-in diagnostic timeline owned by `run_overlay`; null when disabled.
    /// Never dereferenced after `DestroyWindow`.
    diag: *mut Diag,
}

impl OverlayState {
    fn client_selection(&self) -> Option<RectI> {
        if !self.selecting {
            return None;
        }
        let r = selection_rect_client(
            self.anchor,
            self.current,
            self.origin,
            self.width,
            self.height,
        );
        if r.is_empty() { None } else { Some(r) }
    }
}

/// Decision of `WM_LBUTTONUP`, as a pure value.
///
/// `None` means the release must be ignored (no drag in progress, or the
/// selection was already completed). Otherwise the final outcome is the
/// normalized, clamped client rectangle between the press anchor and the
/// release position: an empty rectangle (a click without drag) cancels, and a
/// non-empty one is the region that will be cropped from the frozen snapshot.
/// Extracted from the window procedure so the release path is unit tested
/// without creating a window or touching the screen.
fn drag_outcome(
    selecting: bool,
    already_done: bool,
    anchor: PointI,
    release: PointI,
    origin: PointI,
    width: u32,
    height: u32,
) -> Option<Outcome> {
    if !selecting || already_done {
        return None;
    }
    let rect = selection_rect_client(anchor, release, origin, width, height);
    Some(if rect.is_empty() {
        Outcome::Cancelled
    } else {
        Outcome::Selected(rect)
    })
}

static CLASS_COUNTER: AtomicU32 = AtomicU32::new(0);

/// Registered window class; `UnregisterClassW` on drop.
struct ClassRegistration {
    name: Vec<u16>,
    instance: HINSTANCE,
}

impl ClassRegistration {
    fn new() -> Result<Self, String> {
        // SAFETY: NULL module name returns this process's HMODULE; no invariants.
        let instance: HINSTANCE = unsafe { GetModuleHandleW(null()) };
        if instance.is_null() {
            return Err(os_error("GetModuleHandleW(NULL) failed"));
        }

        let id = CLASS_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let class_name_str = format!("CapturadorSelectRegion_{pid}_{id}");
        let name = wide(&class_name_str);

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(overlay_wndproc),
            hInstance: instance,
            // SAFETY: `IDC_CROSS` is a shared system cursor, never destroyed here.
            hCursor: unsafe { LoadCursorW(null_mut(), IDC_CROSS) },
            lpszClassName: name.as_ptr(),
            ..WNDCLASSEXW::default()
        };

        // SAFETY: `wc` fully initialized; `name` NUL-terminated UTF-16 alive
        // for the call; `RegisterClassExW` copies the string.
        let atom = unsafe { RegisterClassExW(&wc) };
        if atom == 0 {
            return Err(os_error("RegisterClassExW failed"));
        }
        Ok(Self { name, instance })
    }
}

impl Drop for ClassRegistration {
    fn drop(&mut self) {
        // SAFETY: `name` still owns NUL-terminated UTF-16; `instance` from
        // `GetModuleHandleW`. Unregister only succeeds once no windows of this
        // class remain; result ignored (best effort teardown).
        unsafe { UnregisterClassW(self.name.as_ptr(), self.instance) };
    }
}

fn release_capture_if_ours(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    // SAFETY: `GetCapture` returns current capture window or NULL; `ReleaseCapture`
    // releases only this thread's capture; safe to call. We release only if
    // capture is currently held by `hwnd`.
    unsafe {
        if GetCapture() == hwnd {
            ReleaseCapture();
        }
    }
}

/// Idempotent cancel without a diagnostic reason; test convenience only.
///
/// Production paths call [`cancel_with_reason`] so the probe can report *why*
/// the overlay closed.
#[cfg(test)]
fn cancel(ctx: &mut OverlayState) {
    cancel_with_reason(ctx, "cancel");
}

/// Cancel + record the first reason for the diagnostic report.
///
/// The reason is only stored in the probe when one exists, and only when this
/// call actually cancels (a completed selection keeps its `Selected` outcome
/// and the first reason).
fn cancel_with_reason(ctx: &mut OverlayState, reason: &'static str) {
    if ctx.done {
        return;
    }
    ctx.selecting = false;
    ctx.outcome.cancel();
    ctx.done = true;
    if !ctx.diag.is_null() {
        // SAFETY: `diag` points to the `Diag` owned by `run_overlay` for the
        // whole modal lifetime; `set_reason` makes no Win32 calls.
        unsafe { (*ctx.diag).set_reason(reason) };
    }
}

unsafe fn cancel_ctx_with(ctx_ptr: *mut OverlayState, reason: &'static str) {
    if !ctx_ptr.is_null() {
        // SAFETY: caller ensures `ctx_ptr` valid + no live pointee references;
        // `cancel_with_reason` itself performs no reentrant calls; ref ends at
        // return.
        let ctx = unsafe { &mut *ctx_ptr };
        cancel_with_reason(ctx, reason);
    }
}

/// Record a teardown reason that is not a cancel (activation or paint setup
/// failure) without touching the outcome.
unsafe fn diag_note_reason(ctx_ptr: *mut OverlayState, reason: &'static str) {
    if ctx_ptr.is_null() {
        return;
    }
    // SAFETY: `ctx_ptr` is the live overlay context; copying the probe pointer
    // and setting a `&'static str` make no Win32 calls.
    let diag_ptr = unsafe { (*ctx_ptr).diag };
    if !diag_ptr.is_null() {
        unsafe { (*diag_ptr).set_reason(reason) };
    }
}

fn invalidate(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    // SAFETY: `hwnd` valid; no context reference held; NULL rect; no erase.
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

/// Invalidate exactly the rectangles a drag actually changed (see
/// [`mousemove_invalidation`]): the previous ∪ new selection and the label band
/// of each. `InvalidateRect` unions into the update region, so coalesced moves
/// stay correct even when a paint is deferred. Never the whole client.
fn invalidate_rects(hwnd: HWND, rects: &[RectI]) {
    if hwnd.is_null() {
        return;
    }
    for r in rects {
        let rc = RECT {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        };
        // SAFETY: `hwnd` valid; `rc` is a live local; erase disabled (the
        // frozen frame repaints the area); no context reference is held.
        unsafe { InvalidateRect(hwnd, &rc, 0) };
    }
}

// ---- painting --------------------------------------------------------------

/// Paints `dirty` into the window DC without ever exposing a half-composed
/// frame: the region is composed in the reusable back buffer and copied with a
/// single `BitBlt`. Falls back to direct painting only if the buffer cannot be
/// created (still correct, just without the flicker guarantee).
unsafe fn paint(hdc: HDC, ctx_ptr: *mut OverlayState, dirty: RectI) -> bool {
    if dirty.is_empty() {
        return true; // nothing invalidated; `BeginPaint` had an empty region
    }
    let width = dirty.width();
    let height = dirty.height();
    // SAFETY: `ctx_ptr` valid for the whole paint; `ensure` only touches our
    // own GDI handles and holds no borrow across a callback.
    let back_dc = unsafe { (*ctx_ptr).buffer.ensure(width, height) };
    let Some(back_dc) = back_dc else {
        return unsafe { paint_dirty(hdc, ctx_ptr, dirty) };
    };
    // Map client coordinates into the buffer: logical (dirty.left, dirty.top)
    // becomes device (0, 0), so the existing painting code is unchanged.
    // SAFETY: `back_dc` is our memory DC; origin is restored before returning.
    let previous_origin = unsafe {
        let mut previous = POINT::default();
        SetWindowOrgEx(back_dc, dirty.left, dirty.top, &mut previous);
        previous
    };
    let composed = unsafe { paint_dirty(back_dc, ctx_ptr, dirty) };
    unsafe { SetWindowOrgEx(back_dc, previous_origin.x, previous_origin.y, null_mut()) };
    if !composed {
        return false;
    }
    // One atomic copy to the window: DWM never sees the intermediate steps.
    // SAFETY: both DCs valid; source buffer holds at least the dirty region.
    unsafe {
        BitBlt(
            hdc, dirty.left, dirty.top, width, height, back_dc, 0, 0, SRCCOPY,
        ) != 0
    }
}

unsafe fn paint_dirty(hdc: HDC, ctx_ptr: *mut OverlayState, dirty: RectI) -> bool {
    // Raw context pointer + copied scalars only. No Rust reference into
    // `OverlayState` survives any GDI call, which may reenter our wndproc.
    if dirty.is_empty() {
        return true; // nothing invalidated; `BeginPaint` had an empty region
    }
    let w = i32::try_from(unsafe { (*ctx_ptr).width }).unwrap_or(i32::MAX);
    let h = i32::try_from(unsafe { (*ctx_ptr).height }).unwrap_or(i32::MAX);
    let dimmed_dc = unsafe { (*ctx_ptr).dimmed_dc };

    // Only `ps.rcPaint` of the frozen dimmed frame is blitted: a drag marks the
    // previous ∪ new selection plus the label band, so no whole-frame copy per
    // mouse move. Source coords equal dest coords (same size as client).
    // SAFETY: `hdc` valid paint DC clipped to `dirty`; source DC holds `w×h`
    // (dirty is inside); return checked; `SRCCOPY`; no persistent aliases;
    // reentrancy cannot invalidate copies.
    let base_ok = unsafe {
        BitBlt(
            hdc,
            dirty.left,
            dirty.top,
            dirty.width(),
            dirty.height(),
            dimmed_dc,
            dirty.left,
            dirty.top,
            SRCCOPY,
        )
    } != 0;
    if !base_ok {
        return false;
    }

    // Re-read selection only after `BitBlt`; it may have reentered + changed.
    let Some(r) = (unsafe { &*ctx_ptr }).client_selection() else {
        return true;
    };
    // NOTE: shared ref above is not held across any call; it has already
    // produced an owned `RectI`. End its lifetime before GDI calls.

    let rw = r.width();
    let rh = r.height();
    if rw <= 0 || rh <= 0 {
        return true;
    }
    let original_dc = unsafe { (*ctx_ptr).original_dc };

    let inside_ok = unsafe {
        BitBlt(
            hdc,
            r.left,
            r.top,
            rw,
            rh,
            original_dc,
            r.left,
            r.top,
            SRCCOPY,
        )
    } != 0;
    if !inside_ok {
        return false;
    }

    let resources = DrawResources {
        max_w: w,
        max_h: h,
        border_brush: unsafe { (*ctx_ptr).border_brush },
        label_bg_brush: unsafe { (*ctx_ptr).label_bg_brush },
        font: unsafe { (*ctx_ptr).font },
    };
    // SAFETY: `hdc`, rect + resources valid snapshots; helper holds no context
    // ref across synchronous GDI; DC restored. Output unaffected.
    unsafe { draw_border_and_dimensions(hdc, r, resources) };
    true
}

#[derive(Clone, Copy)]
struct DrawResources {
    max_w: i32,
    max_h: i32,
    border_brush: HGDIOBJ,
    label_bg_brush: HGDIOBJ,
    font: HGDIOBJ,
}

unsafe fn draw_border_and_dimensions(hdc: HDC, r: RectI, resources: DrawResources) {
    // Border (drawn inside; feedback only, never alters returned pixels).
    let frame = RECT {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    };
    // SAFETY: `frame` valid inside; `resources.border_brush` valid; hdc valid.
    unsafe { FrameRect(hdc, &frame, resources.border_brush) };

    // Dimension label.
    let text = dimension_label(r);
    let text_w = wide(&text); // NUL-terminated; we pass explicit len
    let len_i32 = i32::try_from(text.len()).unwrap_or(i32::MAX);
    let mut size = SIZE::default();
    let mut label_w = 0;
    let mut label_h = 0;

    // SAFETY: `text_w` NUL-terminated UTF-16 (we pass len without NUL);
    // `size` valid out; `resources.font` valid HFONT; `SelectObject`; restore.
    let prev_font = unsafe { SelectObject(hdc, resources.font) };
    if !text.is_empty() {
        let got = unsafe { GetTextExtentPoint32W(hdc, text_w.as_ptr(), len_i32, &mut size) };
        if got != 0 {
            label_w = size.cx;
            label_h = size.cy;
        }
    }
    let pad = 4;
    let label_w_total = (label_w + pad * 2).max(32);
    let label_h_total = (label_h + pad * 2).max(18);

    let max_w = resources.max_w.max(1);
    let max_h = resources.max_h.max(1);
    let label_w_total = label_w_total.min(max_w.max(1));
    let label_h_total = label_h_total.min(max_h.max(1));

    // Prefer above selection; else inside top-left; clamp to client.
    let mut lx = r.left;
    let mut ly = if r.top - label_h_total - 2 >= 0 {
        r.top - label_h_total - 2
    } else {
        r.top + 4
    };
    let lx_max = (max_w - label_w_total).max(0);
    let ly_max = (max_h - label_h_total).max(0);
    lx = lx.clamp(0, lx_max);
    ly = ly.clamp(0, ly_max);

    let bg = RECT {
        left: lx,
        top: ly,
        right: lx + label_w_total,
        bottom: ly + label_h_total,
    };
    // SAFETY: `bg` inside clamped client; `resources.label_bg_brush` valid.
    unsafe { FillRect(hdc, &bg, resources.label_bg_brush) };

    let mut text_rc = RECT {
        left: lx + pad,
        top: ly + pad,
        right: bg.right - pad,
        bottom: bg.bottom - pad,
    };
    // SAFETY: `text_rc` within `bg`; `text_w` NUL-terminated (we pass len
    // excluding NUL); `DT_*` flags valid; hdc valid. We restore bkmode /
    // text color to previous values afterwards (cheap hygiene).
    let prev_bkmode = unsafe { SetBkMode(hdc, TRANSPARENT as i32) };
    let prev_color = unsafe { SetTextColor(hdc, rgb(255, 255, 255)) };
    unsafe {
        DrawTextW(
            hdc,
            text_w.as_ptr(),
            len_i32,
            &mut text_rc,
            DT_LEFT | DT_TOP | DT_SINGLELINE,
        );
    }
    unsafe { SetTextColor(hdc, prev_color) };
    unsafe { SetBkMode(hdc, prev_bkmode) };
    if !prev_font.is_null() && prev_font as isize != GDI_ERROR_SENTINEL {
        unsafe { SelectObject(hdc, prev_font) };
    }
}

// ---- window procedure ------------------------------------------------------

unsafe extern "system" fn overlay_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Never let a Rust panic unwind across `extern "system"` (that aborts);
    // convert to cancellation so `run_overlay` teardown still runs.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: called by Windows on this thread; forwarded args unchanged.
        unsafe { overlay_wndproc_inner(hwnd, msg, wparam, lparam) }
    }));
    match result {
        Ok(lresult) => lresult,
        Err(_panic) => {
            // Best effort cancel; `run_overlay` reclaims + tears down.
            let ctx_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut OverlayState;
            if !ctx_ptr.is_null() {
                // SAFETY: `ctx_ptr` valid as in inner; owning thread; no ref
                // from `inner` survives panic unwinding. `cancel_ctx_with` uses
                // a short-lived reference, then returns before reentrant calls.
                unsafe { cancel_ctx_with(ctx_ptr, "panic") };
                release_capture_if_ours(hwnd);
            }
            0
        }
    }
}

unsafe fn overlay_wndproc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Retrieve context; forward until WM_CREATE has stored it.
    // SAFETY: `GWLP_USERDATA` holds either 0 or a `*mut OverlayState` we set
    // in WM_CREATE; `hwnd` valid. No other thread touches this window.
    let ctx_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut OverlayState;

    match msg {
        WM_CREATE => {
            // SAFETY: `lparam` is `*const CREATESTRUCTW`; `lpCreateParams` is
            // the `*mut OverlayState` passed to `CreateWindowExW`. We store it.
            let create = lparam as *const CREATESTRUCTW;
            if !create.is_null() {
                let params = unsafe { (*create).lpCreateParams } as *mut OverlayState;
                // No pointee refs survive this potentially reentrant call.
                unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, params as isize) };
            }
            return 0;
        }
        WM_DESTROY => {
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
            return 0;
        }
        _ => {}
    }

    if ctx_ptr.is_null() {
        // SAFETY: `DefWindowProcW` handles any message for an uninitialized
        // window; `hwnd`,`msg`,`wparam`,`lparam` passed through.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    // `ctx_ptr` remains valid; owned by `run_overlay`. We copy values before
    // every synchronous call and reacquire nothing until reentrancy can finish.
    // No `&mut OverlayState` / `&OverlayState` reference is ever live across
    // `SetCapture`, `ReleaseCapture`, `DefWindowProcW`, `BeginPaint`, `EndPaint`,
    // `SetFocus`, `SetForegroundWindow`, `SetWindowPos`, `ShowWindow`, or other
    // Win32 calls. No reference is used after a callback. `ctx_ptr` itself
    // (unlike pointee references) remains valid for the whole modal lifetime.

    // Diagnostic: count lifecycle messages (allocation-free; only when the
    // probe exists). `WM_CREATE`/`WM_DESTROY` return above, before the context
    // exists/after it is cleared; creation is timestamped by the `t_create`
    // mark instead. No Win32 calls happen inside `note_message`.
    let diag_ptr = unsafe { (*ctx_ptr).diag };
    if !diag_ptr.is_null() {
        // SAFETY: `diag_ptr` points to the `Diag` owned by `run_overlay` for
        // the whole modal lifetime (the window is destroyed before it).
        unsafe { (*diag_ptr).note_message(msg, wparam) };
    }

    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) }; // no ctx ref held
            if !diag_ptr.is_null() {
                // First `WM_PAINT` after `ShowWindow`/`UpdateWindow`; stores
                // the timestamp and its `rcPaint`. No Win32 calls inside.
                // SAFETY: same live `Diag` as above.
                unsafe { (*diag_ptr).note_first_paint(ps.rcPaint) };
            }
            // `rcPaint` is the (already intersected) update region, exclusive
            // right/bottom; only that area is repainted.
            let dirty = RectI::new(
                ps.rcPaint.left,
                ps.rcPaint.top,
                ps.rcPaint.right,
                ps.rcPaint.bottom,
            );
            let paint_ok = if hdc.is_null() {
                true
            } else {
                unsafe { paint(hdc, ctx_ptr, dirty) }
            };
            // `EndPaint` itself may reenter; `paint_ok` is an owned result,
            // re-read `done` only after it returns. No pointee ref is live.
            unsafe { EndPaint(hwnd, &ps) };
            if !paint_ok && !unsafe { (*ctx_ptr).done } {
                unsafe { cancel_ctx_with(ctx_ptr, "paint-failed") };
                release_capture_if_ours(hwnd); // reentrant; no refs held
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_SETCURSOR => {
            let cross = unsafe { LoadCursorW(null_mut(), IDC_CROSS) };
            if !cross.is_null() {
                unsafe { SetCursor(cross) }; // no ctx refs
            }
            1
        }
        WM_LBUTTONDOWN => {
            let fallback = unsafe { (*ctx_ptr).current };
            let p = cursor_pos(fallback); // copy in; no refs
            unsafe {
                (*ctx_ptr).selecting = true;
                (*ctx_ptr).anchor = p;
                (*ctx_ptr).current = p;
            }
            // Synchronous `WM_CAPTURECHANGED` may reenter; don't rely on any
            // pre-capture `OverlayState` snapshot afterwards.
            unsafe { SetCapture(hwnd) };
            invalidate(hwnd); // no ctx refs; re-reads nothing
            0
        }
        WM_MOUSEMOVE => {
            let selecting = unsafe { (*ctx_ptr).selecting };
            if selecting {
                let fallback = unsafe { (*ctx_ptr).current };
                let p = cursor_pos(fallback);
                let selecting_now = unsafe { (*ctx_ptr).selecting };
                let previous = unsafe { (*ctx_ptr).current };
                if selecting_now && p != previous {
                    // Copy the scalars needed for both rectangles BEFORE the
                    // potentially reentrant `InvalidateRect`; no ctx ref.
                    let (anchor, origin, width, height) = unsafe {
                        (
                            (*ctx_ptr).anchor,
                            (*ctx_ptr).origin,
                            (*ctx_ptr).width,
                            (*ctx_ptr).height,
                        )
                    };
                    // Pure decision (see `mousemove_invalidation`): only the
                    // previous ∪ new selection and its label bands, and an
                    // empty list when the clamped selection did not change.
                    let rects =
                        mousemove_invalidation(true, anchor, previous, p, origin, width, height);
                    unsafe { (*ctx_ptr).current = p };
                    if !diag_ptr.is_null() {
                        // Counts every handled move and how many repainted.
                        // SAFETY: same live `Diag`; no Win32 calls inside.
                        unsafe { (*diag_ptr).note_move(!rects.is_empty()) };
                    }
                    // No `InvalidateRect(NULL)` per mouse move.
                    invalidate_rects(hwnd, &rects);
                }
            }
            0
        }
        WM_LBUTTONUP => {
            let selecting = unsafe { (*ctx_ptr).selecting };
            if selecting {
                let fallback = unsafe { (*ctx_ptr).current };
                let p = cursor_pos(fallback); // may reenter; hold no refs
                let still_selecting = unsafe { (*ctx_ptr).selecting };
                let already_done = unsafe { (*ctx_ptr).done };
                let (anchor, origin, width, height) = unsafe {
                    (
                        (*ctx_ptr).anchor,
                        (*ctx_ptr).origin,
                        (*ctx_ptr).width,
                        (*ctx_ptr).height,
                    )
                };
                // Pure decision (see `drag_outcome`): the release position, not
                // the last painted move, is the final rectangle.
                if let Some(outcome) = drag_outcome(
                    still_selecting,
                    already_done,
                    anchor,
                    p,
                    origin,
                    width,
                    height,
                ) {
                    unsafe {
                        (*ctx_ptr).current = p;
                        (*ctx_ptr).selecting = false;
                        (*ctx_ptr).outcome = outcome;
                        (*ctx_ptr).done = true;
                    }
                    // Reason only for the diagnostic report; a non-empty
                    // selection is a completion, an empty drag is a cancel.
                    unsafe {
                        diag_note_reason(
                            ctx_ptr,
                            match outcome {
                                Outcome::Selected(_) => "selected",
                                _ => "empty-drag",
                            },
                        )
                    };
                    // CRITICAL reentrancy case: `ReleaseCapture` synchronously
                    // sends `WM_CAPTURECHANGED`. No `&mut` (or `&`) into
                    // `ctx` exists here; nested handler sees `done == true`.
                    // Do not `invalidate`/read/write `ctx` after this callback
                    // (including the original `ctx.invalidate` pattern).
                    release_capture_if_ours(hwnd);
                }
            }
            0
        }
        WM_CAPTURECHANGED => {
            let done = unsafe { (*ctx_ptr).done };
            if !done {
                // reentrant-safe; short borrow inside
                unsafe { cancel_ctx_with(ctx_ptr, "capture-changed") };
            }
            unsafe { (*ctx_ptr).selecting = false };
            0
        }
        WM_CANCELMODE => {
            let done = unsafe { (*ctx_ptr).done };
            if !done {
                unsafe { cancel_ctx_with(ctx_ptr, "cancel-mode") };
            }
            release_capture_if_ours(hwnd); // synchronous `WM_CAPTURECHANGED`
            0
        }
        WM_ACTIVATE => {
            let wa = u32::try_from(wparam & 0xFFFF).unwrap_or(u32::MAX);
            if wa == WA_INACTIVE {
                // Alt+Tab / activation loss cancels an in-progress drag, but
                // NEVER `SetForegroundWindow` or `SetFocus` back to us.
                // `cancel` is idempotent: a selection already completed by
                // `WM_LBUTTONUP` (`done == true`) is left intact.
                unsafe { cancel_ctx_with(ctx_ptr, "activate-inactive") };
                release_capture_if_ours(hwnd); // doesn't restore focus
            }
            0
        }
        WM_KEYDOWN => {
            let key = u32::try_from(wparam).unwrap_or(u32::MAX);
            if key == u32::from(VK_ESCAPE) {
                let focused =
                    unsafe { GetFocus() } == hwnd || unsafe { GetForegroundWindow() } == hwnd;
                if focused {
                    unsafe { cancel_ctx_with(ctx_ptr, "escape") };
                    release_capture_if_ours(hwnd);
                    return 0; // consume Escape only when focus checks passed
                }
            }
            // `DefWindowProcW` may reenter; no context reference is held.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_DISPLAYCHANGE => {
            // Stale geometry: cancel. Idempotent, so a completed selection is
            // never discarded by a hotplug/resolution change after the fact.
            unsafe { cancel_ctx_with(ctx_ptr, "display-change") };
            release_capture_if_ours(hwnd);
            0
        }
        WM_DPICHANGED => {
            // Frozen bitmap + physical px are both stale: cancel (idempotent).
            unsafe { cancel_ctx_with(ctx_ptr, "dpi-changed") };
            release_capture_if_ours(hwnd);
            0
        }
        WM_CLOSE => {
            // Alt+F4 / system close: cancel (idempotent).
            unsafe { cancel_ctx_with(ctx_ptr, "close") };
            release_capture_if_ours(hwnd);
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }, // no refs held
    }
}

// ---- modal run -------------------------------------------------------------

// Four 4K monitors arranged without large holes fit. The limit covers the *bounding*
// desktop, so very sparse arrangements fail closed instead of exhausting system memory.
// It caps *one* snapshot/DIB: `original`, `dimmed`, the RGBA output and the DWM
// redirection surface coexist, so the real aggregate peak is ~4× this (module docs).
const MAX_SNAPSHOT_BYTES: usize = 128 * 1024 * 1024;

fn check_snapshot_size(width: u32, height: u32) -> Result<(), String> {
    let bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or("Las dimensiones del escritorio exceden el límite de memoria")?;
    if bytes > MAX_SNAPSHOT_BYTES {
        return Err(format!(
            "Escritorio virtual demasiado grande para capturarlo ({width} × {height} px)"
        ));
    }
    Ok(())
}

fn select_region_impl() -> Result<Option<Region>, String> {
    // Opt-in probe; `None` (default) adds only a cached `bool` check.
    let mut diag = Diag::start();
    if let Some(d) = diag.as_mut() {
        d.mark("t_entry");
    }

    // Hard requirement: physical-pixel (PMv2) coordinates. `Err`, not a
    // capture with logical units mixed in.
    if let Err(error) = ensure_per_monitor_v2() {
        if let Some(d) = diag.as_mut() {
            d.set_reason("dpi-not-pmv2");
        }
        return Err(error);
    }

    let monitors = monitor_rects();
    if let Some(d) = diag.as_mut() {
        d.mark("t_monitors");
    }

    // Virtual-screen bounds in physical pixels; may have negative origin;
    // `vw`/`vh` are full bounding rect incl. monitor holes; monitors outside
    // are clipped by Windows. No `i16`.
    // SAFETY: `GetSystemMetrics` has no preconditions; values are `i32`.
    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };

    if vw <= 0 || vh <= 0 {
        if let Some(d) = diag.as_mut() {
            d.set_reason("virtual-bounds");
        }
        return Err(format!(
            "virtual screen size unavailable (SM_CXVIRTUALSCREEN={vw}, SM_CYVIRTUALSCREEN={vh})"
        ));
    }
    let width = u32::try_from(vw).map_err(|_| format!("virtual width {vw} invalid"))?;
    let height = u32::try_from(vh).map_err(|_| format!("virtual height {vh} invalid"))?;
    if let Err(error) = check_snapshot_size(width, height) {
        if let Some(d) = diag.as_mut() {
            d.set_reason("snapshot-too-big");
        }
        return Err(error);
    }

    let origin = PointI::new(vx, vy);
    if let Some(d) = diag.as_mut() {
        d.set_geometry(monitors.len(), origin, width, height);
        d.mark("t_metrics");
    }
    let original_dib = match capture_virtual_desktop(origin, width, height, &monitors) {
        Ok(dib) => dib,
        Err(error) => {
            if let Some(d) = diag.as_mut() {
                d.set_reason("snapshot-error");
            }
            return Err(error);
        }
    };
    if let Some(d) = diag.as_mut() {
        d.mark("t_snapshot");
    }

    run_overlay(origin, width, height, original_dib, diag)
}

/// Tears down an overlay that never reached the modal loop.
///
/// Releases capture if still ours, samples foreground/focus ownership
/// immediately before `DestroyWindow` (never pulling focus back from a newer
/// user choice), destroys the window, restores foreground/focus only when the
/// overlay still owned them, restores the cursor shape best effort and reclaims
/// the boxed context. Used for a failed activation and for a failed first
/// paint, which are both hard `Err`s rather than silent cancellations.
unsafe fn abort_overlay(
    hwnd: HWND,
    ctx_ptr: *mut OverlayState,
    prev_foreground: HWND,
    prev_focus: HWND,
    prev_cursor: *mut c_void,
) {
    release_capture_if_ours(hwnd); // reentrant; no refs held
    let overlay_is_foreground = unsafe { GetForegroundWindow() } == hwnd;
    let overlay_has_focus = unsafe { GetFocus() } == hwnd;
    // SAFETY: `hwnd` is the live overlay on this thread; `ctx_ptr` remains owned
    // by the caller and receives the synchronous `WM_DESTROY`; the window is
    // destroyed exactly once before the box is reclaimed.
    unsafe { DestroyWindow(hwnd) };
    if overlay_is_foreground {
        if !prev_foreground.is_null() && prev_foreground != hwnd {
            unsafe { SetForegroundWindow(prev_foreground) };
        }
        if overlay_has_focus && !prev_focus.is_null() {
            unsafe { SetFocus(prev_focus) };
        }
    }
    if !prev_cursor.is_null() {
        unsafe { SetCursor(prev_cursor) };
    }
    // SAFETY: `ctx_ptr` came from `Box::into_raw`, is not aliased and the
    // destroyed window can no longer dispatch to it. Reclaimed exactly once.
    unsafe { drop(Box::from_raw(ctx_ptr)) };
}

fn run_overlay(
    origin: PointI,
    width: u32,
    height: u32,
    original_dib: Dib,
    mut diag: Option<Diag>,
) -> Result<Option<Region>, String> {
    let width_i32 = i32::try_from(width).map_err(|_| "overlay: width > i32::MAX".to_string())?;
    let height_i32 = i32::try_from(height).map_err(|_| "overlay: height > i32::MAX".to_string())?;

    // Exactly two full-frame GDI BGRX DIBs: original + dimmed. No full-frame
    // RGBA/BGRA `Vec`; `dimmed` is produced in place from a GDI `BitBlt`.
    let dimmed_dib = Dib::new_blank(original_dib.dc, width, height)?;
    let width_i32_checked = width_i32;
    let height_i32_checked = height_i32;
    let copy_ok = unsafe {
        BitBlt(
            dimmed_dib.dc,
            0,
            0,
            width_i32_checked,
            height_i32_checked,
            original_dib.dc,
            0,
            0,
            SRCCOPY,
        )
    };
    unsafe { GdiFlush() };
    if copy_ok == 0 {
        return Err(os_error("BitBlt dimmed copy failed"));
    }
    if dimmed_dib.bits.is_null() {
        return Err("dimmed: DIB bits null".to_string());
    }
    // SAFETY: `dimmed` exclusively owns `w*h*4`; no other thread / GDI op
    // accesses it; we darken B,G,R in place; X/alpha byte set opaque for GDI.
    // `?`: checked size; an undimmed overlay would be wrong, so fail instead.
    unsafe { darken_dib_bits(dimmed_dib.bits, width, height)? };
    if let Some(d) = diag.as_mut() {
        d.mark("t_dim");
    }

    let border_brush = GdiObject(unsafe { CreateSolidBrush(rgb(255, 255, 255)) });
    if border_brush.raw().is_null() {
        return Err(os_error("CreateSolidBrush(border) failed"));
    }
    let label_bg_brush = GdiObject(unsafe { CreateSolidBrush(rgb(0, 0, 0)) });
    if label_bg_brush.raw().is_null() {
        return Err(os_error("CreateSolidBrush(label bg) failed"));
    }

    let face = wide("Segoe UI");
    // SAFETY: `face` NUL-terminated; `CreateFontW` documented; size in physical
    // px (negative height = character height); NULL on failure checked.
    let font_raw = unsafe {
        CreateFontW(
            -16, // cHeight
            0,   // cWidth
            0,   // escapement
            0,   // orientation
            FW_NORMAL as i32,
            0, // italic
            0, // underline
            0, // strikeout
            1, // DEFAULT_CHARSET
            0, // OUT_DEFAULT_PRECIS
            0, // CLIP_DEFAULT_PRECIS
            0, // DEFAULT_QUALITY
            0, // FF_DONTCARE
            face.as_ptr(),
        )
    };
    if font_raw.is_null() {
        return Err(os_error("CreateFontW failed"));
    }
    let font = GdiObject(font_raw);
    if let Some(d) = diag.as_mut() {
        d.mark("t_resources");
    }

    // Record previous foreground / focus for best-effort restore.
    let (prev_foreground, prev_focus, prev_cursor) =
        unsafe { (GetForegroundWindow(), GetFocus(), GetCursor()) };

    let class = ClassRegistration::new()?;
    let empty = wide("");

    let diag_ptr: *mut Diag = diag.as_mut().map_or(null_mut(), |d| d as *mut Diag);

    let ctx_box = Box::new(OverlayState {
        origin,
        width,
        height,
        original_dc: original_dib.dc,
        dimmed_dc: dimmed_dib.dc,
        border_brush: border_brush.raw(),
        label_bg_brush: label_bg_brush.raw(),
        font: font.raw(),
        selecting: false,
        anchor: PointI::new(origin.x, origin.y),
        current: PointI::new(origin.x, origin.y),
        done: false,
        outcome: Outcome::Pending,
        nested_hotkeys_discarded: 0,
        buffer: PaintBuffer::empty(),
        diag: diag_ptr,
    });
    let ctx_ptr: *mut OverlayState = Box::into_raw(ctx_box);

    let hwnd: HWND = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class.name.as_ptr(),
            empty.as_ptr(),
            WS_POPUP,
            origin.x,
            origin.y,
            width_i32,
            height_i32,
            null_mut(), // parent
            null_mut(), // menu
            class.instance,
            ctx_ptr.cast::<c_void>(),
        )
    };

    if hwnd.is_null() {
        if let Some(d) = diag.as_mut() {
            d.set_reason("create-failed");
        }
        // Reclaim context; GDI + class teardown run on `Drop`; nothing else.
        // SAFETY: `ctx_ptr` from `Box::into_raw`, not aliased; not shared.
        unsafe { drop(Box::from_raw(ctx_ptr)) };
        return Err(os_error("CreateWindowExW failed"));
    }
    if let Some(d) = diag.as_mut() {
        d.mark("t_create");
    }
    // `ctx_ptr` valid; `WM_CREATE` stored it. `hwnd` passed per-message.

    // Paint the complete client surface *before* the window is ever shown.
    // The window is created hidden, the class has no background brush and
    // `WM_ERASEBKGND` returns 1 without erasing, so showing first would let DWM
    // compose at least one empty/undefined frame before the first `WM_PAINT`
    // (F1-01 hypothesis H1). Composing the whole client in the back buffer and
    // blitting it once means the first composed frame already is the dimmed
    // desktop. A failure here is a hard `Err`, never a silent cancellation.
    let first_frame_painted = unsafe {
        let hdc = GetDC(hwnd);
        if hdc.is_null() {
            false
        } else {
            let full_client = RectI::new(0, 0, width_i32, height_i32);
            let painted = paint(hdc, ctx_ptr, full_client);
            ReleaseDC(hwnd, hdc);
            painted
        }
    };
    if !first_frame_painted {
        unsafe { diag_note_reason(ctx_ptr, "first-paint-failed") };
        unsafe { abort_overlay(hwnd, ctx_ptr, prev_foreground, prev_focus, prev_cursor) };
        return Err("overlay: failed to paint the first frame".to_string());
    }
    if let Some(d) = diag.as_mut() {
        d.mark("t_first_paint");
    }

    // Fully topmost + shown + focused. Split synchronous calls; hold no context
    // reference. We must not leave an invisible-to-keyboard overlay if Windows
    // denied activation, because Escape would otherwise be unavailable.
    unsafe { ShowWindow(hwnd, SW_SHOW) };
    if let Some(d) = diag.as_mut() {
        d.mark("t_show");
    }
    unsafe { SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE) };
    let _ = unsafe { SetForegroundWindow(hwnd) }; // verify actual state below
    let _ = unsafe { SetFocus(hwnd) }; // returns previous focus, not success
    let activated = unsafe { GetForegroundWindow() } == hwnd || unsafe { GetFocus() } == hwnd;
    if let Some(d) = diag.as_mut() {
        d.mark("t_activate");
    }
    if !activated {
        // Failed activation: safe teardown, return error. Do not steal focus
        // back / `SetForegroundWindow` retry loops; Windows policy wins.
        unsafe { diag_note_reason(ctx_ptr, "activation-failed") };
        unsafe { abort_overlay(hwnd, ctx_ptr, prev_foreground, prev_focus, prev_cursor) };
        return Err("could not activate region overlay; Escape would be unavailable".to_string());
    }

    unsafe { InvalidateRect(hwnd, null(), 0) };
    unsafe { UpdateWindow(hwnd) }; // may reenter; no ctx refs held
    if let Some(d) = diag.as_mut() {
        d.mark("t_update");
        d.mark("t_loop");
    }

    // ---------------- modal message loop ----------------
    let mut received_quit = false;
    let mut received_quit_code: i32 = 0;
    let mut hard_error: Option<String> = None;

    let mut msg = MSG::default();
    let msg_ptr = &mut msg as *mut MSG;

    while !unsafe { (*ctx_ptr).done } {
        // `GetMessageW` returns -1 error, 0 WM_QUIT, >0 message.
        let ret = unsafe { GetMessageW(msg_ptr, null_mut(), 0, 0) };
        if ret == -1 {
            hard_error = Some(os_error("GetMessageW failed"));
            // Cancel selection; teardown still runs.
            unsafe { cancel_ctx_with(ctx_ptr, "getmessage-error") };
            break;
        }
        if ret == 0 {
            // WM_QUIT: NEVER consume permanently. Re-post with original
            // wParam exit code; cancel selection. Caller's message loop sees it.
            received_quit = true;
            // `PostQuitMessage(int)` stores the `int` in `WPARAM`; cast back
            // restores the original exit code (including negative values)
            // rather than failing `u32`→`i32` conversion. Re-post; don't eat.
            received_quit_code = msg.wParam as i32;
            unsafe { PostQuitMessage(received_quit_code) };
            unsafe { cancel_ctx_with(ctx_ptr, "quit") };
            break;
        }

        if msg.message == WM_HOTKEY {
            // Nested hotkey: discard (count); don't dispatch; don't re-post;
            // can't cancel/nest. (We cannot run a second `select_region`.)
            unsafe { (*ctx_ptr).nested_hotkeys_discarded += 1 };
            continue;
        }

        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let _ = received_quit;
    let _ = received_quit_code;

    // ---------------- safe teardown ----------------
    if let Some(d) = diag.as_mut() {
        d.mark("t_teardown");
    }
    let hwnd_teardown = hwnd;

    // Release drag capture if still held. (May reenter; no refs are held.)
    release_capture_if_ours(hwnd_teardown);

    // Sample ownership immediately BEFORE `DestroyWindow`. Never pull focus
    // back if the user (Alt+Tab) or another app owns it. Check again after
    // reentrant `ReleaseCapture`, not a snapshot saved earlier.
    let overlay_is_foreground = unsafe { GetForegroundWindow() } == hwnd_teardown;
    let overlay_has_focus = unsafe { GetFocus() } == hwnd_teardown;

    // Destroy overlay; `WM_DESTROY` clears context pointer. We still own
    // `ctx_ptr`; it remains valid while `DestroyWindow` sends synchronous
    // messages; we reclaim afterwards.
    // SAFETY: `hwnd_teardown` valid; `DestroyWindow` called once on the window's
    // owning thread; context outlives synchronous message dispatch.
    unsafe { DestroyWindow(hwnd_teardown) };
    if let Some(d) = diag.as_mut() {
        d.mark("t_destroy");
    }
    // focus best effort, and never override a user's newer Alt+Tab / app.
    // Restore previous foreground ONLY if our overlay still owns it. Restore
    if overlay_is_foreground {
        if !prev_foreground.is_null() && prev_foreground != hwnd_teardown {
            unsafe { SetForegroundWindow(prev_foreground) };
        }
        if overlay_has_focus && !prev_focus.is_null() {
            unsafe { SetFocus(prev_focus) };
        }
    }
    if !prev_cursor.is_null() {
        unsafe { SetCursor(prev_cursor) }; // shape only; never move/take focus
    }

    // Reclaim context (drops nothing GDI; painting DIBs/brushes/font are
    // locals dropped at fn end, after window destruction). We read outcome.
    // SAFETY: `ctx_ptr` from `Box::into_raw`, not aliased; window destroyed;
    // no dispatch will touch it. We are the only owner.
    let ctx_final: Box<OverlayState> = unsafe { Box::from_raw(ctx_ptr) };
    let outcome = ctx_final.outcome;
    drop(ctx_final);

    if let Some(e) = hard_error {
        return Err(e);
    }

    let result = region_from_outcome(outcome, &original_dib);
    if let Some(d) = diag.as_mut() {
        d.mark("t_crop");
    }
    result
}

// ---------------------------------------------------------------------------
// Unit tests: pure geometry + crop (+ channel conversion, dim, holes)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_budget_caps_extreme_virtual_bounds() {
        assert!(check_snapshot_size(7680, 4320).is_ok());
        assert!(check_snapshot_size(30_000, 30_000).is_err());
        assert!(check_snapshot_size(u32::MAX, u32::MAX).is_err());
    }

    fn p(x: i32, y: i32) -> PointI {
        PointI::new(x, y)
    }

    fn r(l: i32, t: i32, r_: i32, b: i32) -> RectI {
        RectI::new(l, t, r_, b)
    }

    // --- normalize ---------------------------------------------------------

    #[test]
    fn normalize_forward_drag() {
        assert_eq!(normalize_rect(p(10, 20), p(30, 50)), r(10, 20, 30, 50));
    }

    #[test]
    fn normalize_reverse_drag_all_directions() {
        assert_eq!(normalize_rect(p(30, 50), p(10, 20)), r(10, 20, 30, 50));
        assert_eq!(normalize_rect(p(30, 20), p(10, 50)), r(10, 20, 30, 50));
        assert_eq!(normalize_rect(p(10, 50), p(30, 20)), r(10, 20, 30, 50));
    }

    #[test]
    fn normalize_negative_coordinates() {
        assert_eq!(
            normalize_rect(p(-50, -30), p(-10, -80)),
            r(-50, -80, -10, -30)
        );
    }

    #[test]
    fn normalize_empty_drag_is_empty() {
        let rect = normalize_rect(p(5, 5), p(5, 5));
        assert!(rect.is_empty());
        assert_eq!(rect.width(), 0);
        assert_eq!(rect.height(), 0);
    }

    // --- clamp -------------------------------------------------------------

    #[test]
    fn clamp_rect_inside_unchanged() {
        assert_eq!(clamp_rect(r(1, 1, 5, 5), 10, 10), r(1, 1, 5, 5));
    }

    #[test]
    fn clamp_rect_negative_origin_screen_localized() {
        // Screen pixels were already translated to client; clamp to [0,w],[0,h].
        assert_eq!(clamp_rect(r(-50, -50, 5, 5), 100, 100), r(0, 0, 5, 5));
    }

    #[test]
    fn clamp_rect_beyond_far_edge() {
        assert_eq!(clamp_rect(r(5, 5, 500, 500), 100, 200), r(5, 5, 100, 200));
    }

    #[test]
    fn clamp_rect_fully_outside_left_top_becomes_empty_at_edge() {
        assert_eq!(clamp_rect(r(-500, -500, -1, -1), 100, 100), r(0, 0, 0, 0));
    }

    #[test]
    fn clamp_rect_fully_outside_right_bottom_becomes_empty_at_edge() {
        assert_eq!(
            clamp_rect(r(500, 500, 600, 600), 100, 100),
            r(100, 100, 100, 100)
        );
    }

    #[test]
    fn clamp_rect_reverse_then_clamp() {
        assert_eq!(clamp_rect(r(50, 50, -50, -50), 100, 100), r(0, 0, 50, 50));
    }

    #[test]
    fn clamp_rect_zero_max() {
        assert_eq!(clamp_rect(r(-5, -5, 5, 5), 0, 0), r(0, 0, 0, 0));
    }

    // --- selection_rect_client --------------------------------------------

    #[test]
    fn selection_with_negative_virtual_origin() {
        // Two 1920x1080 monitors; left monitor at -1920. Overlay origin -1920.
        let origin = p(-1920, 0);
        let rect = selection_rect_client(p(-1900, 100), p(-1000, 500), origin, 3840, 1080);
        assert_eq!(rect, r(20, 100, 920, 500)); // 900x400 inside left monitor
    }

    #[test]
    fn selection_drag_across_monitor_boundary_negative_to_positive() {
        // Origin -1920; drag from left monitor into right monitor across x=0.
        let origin = p(-1920, 0);
        let rect = selection_rect_client(p(-100, 50), p(200, 300), origin, 3840, 1080);
        assert_eq!(rect, r(1820, 50, 2120, 300)); // spans both; 300x250
    }

    #[test]
    fn selection_drag_across_vertical_monitors() {
        let origin = p(0, -1080); // monitor above primary
        let rect = selection_rect_client(p(100, -500), p(300, 500), origin, 1920, 2160);
        assert_eq!(rect, r(100, 580, 300, 1580)); // 200x1000 across y=0
    }

    #[test]
    fn selection_reverse_drag_across_monitors_normalized() {
        let origin = p(-1920, 0);
        let rect = selection_rect_client(p(200, 300), p(-100, 50), origin, 3840, 1080);
        assert_eq!(rect, r(1820, 50, 2120, 300));
    }

    #[test]
    fn selection_clamps_outside_virtual_screen_on_all_sides() {
        let origin = p(-1920, 0);
        let rect = selection_rect_client(p(-5000, -5000), p(5000, 5000), origin, 3840, 1080);
        assert_eq!(rect, r(0, 0, 3840, 1080));
    }

    #[test]
    fn selection_drag_starting_outside_clamps_anchor() {
        let origin = p(0, 0);
        let rect = selection_rect_client(p(-50, -50), p(10, 10), origin, 100, 100);
        assert_eq!(rect, r(0, 0, 10, 10));
    }

    #[test]
    fn selection_accounts_for_positive_origin() {
        let origin = p(1920, 0);
        let rect = selection_rect_client(p(1930, 10), p(2000, 100), origin, 1920, 1080);
        assert_eq!(rect, r(10, 10, 80, 100));
    }

    #[test]
    fn selection_i32_extremes_do_not_overflow() {
        let origin = p(0, 0);
        let rect = selection_rect_client(
            p(i32::MIN, i32::MIN),
            p(i32::MAX, i32::MAX),
            origin,
            100,
            100,
        );
        assert_eq!(rect, r(0, 0, 100, 100));
        let rect = selection_rect_client(
            p(i32::MAX, i32::MAX),
            p(i32::MIN, i32::MIN),
            origin,
            100,
            100,
        );
        assert_eq!(rect, r(0, 0, 100, 100));
    }

    #[test]
    fn selection_monitor_holes_are_geometrically_selectable_area() {
        // Holes are black in the snapshot; geometry doesn't know monitors.
        let origin = p(0, 0);
        let rect = selection_rect_client(p(1920, 0), p(2880, 1080), origin, 3840, 1080);
        assert_eq!(rect, r(1920, 0, 2880, 1080));
    }

    #[test]
    fn no_i16_truncation_for_large_physical_coordinates() {
        // Coordinates far beyond i16 range (±32767) must work.
        let origin = p(-40000, -30000);
        let rect =
            selection_rect_client(p(-39900, -29900), p(-39000, -29000), origin, 50000, 40000);
        assert_eq!(rect, r(100, 100, 1000, 1000));
    }

    // --- crop ---------------------------------------------------------------

    fn make_rgba(width: u32, height: u32) -> Vec<u8> {
        // Unique opaque pixel per coordinate: r=x%256, g=y%256, b=(x+y)%256.
        let mut v = vec![0u8; width as usize * height as usize * 4];
        for y in 0..height {
            for x in 0..width {
                let i = ((y as usize * width as usize) + x as usize) * 4;
                v[i] = (x % 256) as u8;
                v[i + 1] = (y % 256) as u8;
                v[i + 2] = ((x + y) % 256) as u8;
                v[i + 3] = 255;
            }
        }
        v
    }

    fn pixel(v: &[u8], stride_px: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * stride_px + x) * 4) as usize;
        [v[i], v[i + 1], v[i + 2], v[i + 3]]
    }

    #[test]
    fn crop_bgra_to_rgba_crops_and_converts_only_selection() {
        let w = 4u32;
        let h = 4u32;
        let mut src = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                src[i] = x as u8; // B
                src[i + 1] = y as u8; // G
                src[i + 2] = (x + y) as u8; // R
                src[i + 3] = 0; // X; output forces opaque
            }
        }

        let rect = r(1, 1, 3, 3); // 2x2 from source (1,1)-(2,2)
        let out = crop_bgra_to_rgba(&src, w, h, rect).unwrap();
        assert_eq!(out.len(), 2 * 2 * 4);
        assert_eq!(&out[0..4], &[2, 1, 1, 255]); // source(1,1): R=2,G=1,B=1
        assert_eq!(&out[4..8], &[3, 1, 2, 255]); // source(2,1): R=3,G=1,B=2
        assert_eq!(&out[8..12], &[3, 2, 1, 255]); // source(1,2): R=3,G=2,B=1
        let last = out.len() - 4;
        assert_eq!(&out[last..], &[4, 2, 2, 255]); // source(2,2)
        assert!(out.as_chunks::<4>().0.iter().all(|px| px[3] == 255));
    }

    #[test]
    fn crop_bgra_to_rgba_rejects_bad_buffers_and_rectangles() {
        let w = 4u32;
        let h = 3u32;
        let src = vec![0u8; (w * h * 4) as usize];
        // Source length must match exactly (top-down, 4 bytes per pixel).
        assert!(crop_bgra_to_rgba(&src[..src.len() - 1], w, h, r(0, 0, 1, 1)).is_err());
        let mut long = src.clone();
        long.push(0);
        assert!(crop_bgra_to_rgba(&long, w, h, r(0, 0, 1, 1)).is_err());
        // Empty / reversed / negative / outside rectangles are errors, never
        // truncated or shifted output.
        for bad in [
            r(1, 1, 1, 2),
            r(1, 1, 2, 1),
            r(2, 1, 1, 2),
            r(-1, 0, 1, 1),
            r(0, -1, 1, 1),
            r(0, 0, 5, 1),
            r(0, 0, 1, 4),
        ] {
            assert!(
                crop_bgra_to_rgba(&src, w, h, bad).is_err(),
                "{bad:?} debe rechazarse"
            );
        }
        // Exact far edge is valid.
        assert!(crop_bgra_to_rgba(&src, w, h, r(3, 2, 4, 3)).is_ok());
    }

    /// Top-down BGRX buffer whose bytes encode the client coordinate of each
    /// pixel: B = x, G = y, R = x ^ y, X = 0.
    fn make_bgrx(width: u32, height: u32) -> Vec<u8> {
        let mut v = vec![0u8; width as usize * height as usize * 4];
        for y in 0..height {
            for x in 0..width {
                let i = ((y as usize * width as usize) + x as usize) * 4;
                v[i] = x as u8;
                v[i + 1] = y as u8;
                v[i + 2] = (x as u8) ^ (y as u8);
                v[i + 3] = 0;
            }
        }
        v
    }

    /// Expected RGBA of one BGRX pixel written by [`make_bgrx`].
    fn expected_rgba(x: u32, y: u32) -> [u8; 4] {
        [((x as u8) ^ (y as u8)), y as u8, x as u8, 255]
    }

    #[test]
    fn crop_pipeline_negative_virtual_origin_reverse_drag_maps_bytes_exactly() {
        // Virtual desktop 8x6 with its origin in negative screen space. The
        // snapshot is positioned at `origin`, so client (0,0) is screen
        // (-5,-3): the same offset math the overlay and the crop use.
        let origin = p(-5, -3);
        let (w, h) = (8u32, 6u32);
        let src = make_bgrx(w, h);

        // Press at screen (1,2) -> client (6,5); release at screen (-4,-2) ->
        // client (1,1). Reversed drag (left/up) must normalize to 5x4.
        let rect = selection_rect_client(p(1, 2), p(-4, -2), origin, w, h);
        assert_eq!(rect, r(1, 1, 6, 5));
        let out = crop_bgra_to_rgba(&src, w, h, rect).unwrap();
        assert_eq!(out.len(), 5 * 4 * 4);

        let out_w = rect.width() as u32;
        let out_h = rect.height() as u32;
        for oy in 0..out_h {
            for ox in 0..out_w {
                let expected = expected_rgba(1 + ox, 1 + oy);
                let at = ((oy * out_w + ox) * 4) as usize;
                assert_eq!(
                    [out[at], out[at + 1], out[at + 2], out[at + 3]],
                    expected,
                    "píxel ({ox},{oy}) no corresponde a cliente ({},{})",
                    1 + ox,
                    1 + oy
                );
            }
        }
        // Every output pixel is opaque, no source X byte leaks through.
        assert!(out.as_chunks::<4>().0.iter().all(|px| px[3] == 255));
    }

    #[test]
    fn crop_pipeline_clamps_drag_leaving_the_virtual_desktop() {
        let origin = p(-5, -3);
        let (w, h) = (8u32, 6u32);
        let src = make_bgrx(w, h);
        // Press inside at screen (-3,-1) -> client (2,2); release far beyond
        // the bottom-right corner. The rectangle is clamped to the snapshot.
        let rect = selection_rect_client(p(-3, -1), p(9_000, 9_000), origin, w, h);
        assert_eq!(rect, r(2, 2, 8, 6));
        let out = crop_bgra_to_rgba(&src, w, h, rect).unwrap();
        let last = out.len() - 4;
        let expected = expected_rgba(7, 5);
        assert_eq!(
            [out[last], out[last + 1], out[last + 2], out[last + 3]],
            expected
        );
        // First output pixel is the press-adjacent client (2,2), not a shifted one.
        assert_eq!(&out[0..4], &expected_rgba(2, 2));
    }

    #[test]
    fn crop_pipeline_masks_monitor_holes_before_cropping_with_negative_origin() {
        // Same negative-origin desktop, but only the left half is covered by a
        // monitor: the right half is a hole and must be opaque black in the
        // snapshot *before* the selection is cropped out of it.
        let origin = p(-5, -3);
        let (w, h) = (8u32, 6u32);
        let mut src = make_bgrx(w, h);
        let monitors = [r(-5, -3, 0, 3)]; // client x 0..5, all rows
        mask_monitor_holes(&mut src, w, h, origin, &monitors);

        // Select client (1,1)-(6,5): the last column (client x=5) is a hole.
        let rect = r(1, 1, 6, 5);
        let out = crop_bgra_to_rgba(&src, w, h, rect).unwrap();
        let out_w = rect.width() as u32;
        let at = |x: u32, y: u32| {
            let i = ((y * out_w + x) * 4) as usize;
            [out[i], out[i + 1], out[i + 2], out[i + 3]]
        };
        // Covered pixel keeps the synthetic BGRX content (converted to RGBA).
        assert_eq!(at(0, 0), expected_rgba(1, 1));
        assert_eq!(at(3, 3), expected_rgba(4, 4));
        // Hole pixel (client x=5) is opaque black, not stale BitBlt content.
        assert_eq!(at(4, 0), [0, 0, 0, 255]);
        assert_eq!(at(4, 3), [0, 0, 0, 255]);
    }

    #[test]
    fn drag_outcome_ignores_stale_releases_and_normalizes_real_drags() {
        let origin = p(-5, -3);
        // No drag in progress, or a selection already completed: ignore.
        assert_eq!(
            drag_outcome(false, false, p(0, 0), p(1, 1), origin, 8, 6),
            None
        );
        assert_eq!(
            drag_outcome(true, true, p(0, 0), p(1, 1), origin, 8, 6),
            None
        );
        // Click without drag: empty rectangle cancels.
        assert_eq!(
            drag_outcome(true, false, p(0, 0), p(0, 0), origin, 8, 6),
            Some(Outcome::Cancelled)
        );
        // Reverse drag across the negative origin is normalized and clamped.
        assert_eq!(
            drag_outcome(true, false, p(1, 2), p(-4, -2), origin, 8, 6),
            Some(Outcome::Selected(r(1, 1, 6, 5)))
        );
        assert_eq!(
            drag_outcome(true, false, p(-3, -1), p(9_000, 9_000), origin, 8, 6),
            Some(Outcome::Selected(r(2, 2, 8, 6)))
        );
    }

    /// Overlay context with no Win32 resources (null GDI handles), like the
    /// real one before creation; used by the pure state tests.
    fn test_overlay_state() -> OverlayState {
        OverlayState {
            origin: p(0, 0),
            width: 10,
            height: 10,
            original_dc: null_mut(),
            dimmed_dc: null_mut(),
            border_brush: null_mut(),
            label_bg_brush: null_mut(),
            font: null_mut(),
            selecting: false,
            anchor: p(0, 0),
            current: p(0, 0),
            done: false,
            outcome: Outcome::Pending,
            nested_hotkeys_discarded: 0,
            buffer: PaintBuffer::empty(),
            diag: null_mut(),
        }
    }

    #[test]
    fn drawn_selection_matches_the_rectangle_captured_on_release() {
        // While dragging, the painted frame comes from (anchor, current); on
        // release the captured rect comes from (anchor, release). They are the
        // same rectangle only when the release position is the last move --
        // the state the window procedure maintains on a normal drag.
        let mut ctx = test_overlay_state();
        ctx.origin = p(-5, -3);
        ctx.width = 8;
        ctx.height = 6;
        ctx.selecting = true;
        ctx.anchor = p(1, 2);
        ctx.current = p(-4, -2);
        let drawn = ctx.client_selection();
        let captured = match drag_outcome(
            true,
            false,
            ctx.anchor,
            ctx.current,
            ctx.origin,
            ctx.width,
            ctx.height,
        ) {
            Some(Outcome::Selected(rect)) => Some(rect),
            _ => None,
        };
        assert_eq!(drawn, captured);
        assert_eq!(drawn, Some(r(1, 1, 6, 5)));

        // A release away from the last painted move yields a different (but
        // still valid) rectangle: the residual lag documented in the report.
        let released_elsewhere = match drag_outcome(
            true,
            false,
            ctx.anchor,
            p(0, 0),
            ctx.origin,
            ctx.width,
            ctx.height,
        ) {
            Some(Outcome::Selected(rect)) => Some(rect),
            _ => None,
        };
        assert_ne!(drawn, released_elsewhere);
        assert_eq!(released_elsewhere, Some(r(5, 3, 6, 5)));
    }

    #[test]
    fn darken_dib_bits_darkens_color_in_place_and_sets_x() {
        let dib = Dib::new_blank(null_mut(), 1, 1).unwrap();
        unsafe {
            let p = dib.bits.cast::<u8>();
            *p = 100;
            *p.add(1) = 100;
            *p.add(2) = 100;
            *p.add(3) = 0;
        }
        unsafe { darken_dib_bits(dib.bits, 1, 1) }.unwrap();
        let read = unsafe { std::slice::from_raw_parts(dib.bits.cast::<u8>(), 4) };
        assert_eq!(read, &[45, 45, 45, 255]);
    }

    #[test]
    fn darken_dib_bits_rejects_null_bits_zero_extent_and_overflow() {
        assert!(unsafe { darken_dib_bits(null_mut(), 1, 1) }.is_err());
        // A dangling non-null pointer is never dereferenced: the size check
        // fails first (`u32::MAX²` fits `usize`, `×4` does not).
        assert!(unsafe { darken_dib_bits(1 as *mut c_void, 0, 1) }.is_err());
        assert!(unsafe { darken_dib_bits(1 as *mut c_void, u32::MAX, u32::MAX) }.is_err());
    }

    #[test]
    fn crop_full_frame_returns_identical_pixels() {
        let src = make_rgba(8, 4);
        let out = crop_rgba(&src, 8, 4, r(0, 0, 8, 4)).unwrap();
        assert_eq!(out, src);
    }

    #[test]
    fn crop_interior_rect_preserves_rows_and_alpha() {
        let src = make_rgba(16, 16);
        let out = crop_rgba(&src, 16, 16, r(3, 5, 11, 9)).unwrap(); // 8x4
        assert_eq!(out.len(), 8 * 4 * 4);
        for oy in 0..4u32 {
            for ox in 0..8u32 {
                assert_eq!(
                    pixel(&out, 8, ox, oy),
                    pixel(&src, 16, 3 + ox, 5 + oy),
                    "mismatch at {ox},{oy}"
                );
            }
        }
        for a in out.as_chunks::<4>().0.iter().map(|p| p[3]) {
            assert_eq!(a, 255);
        }
    }

    #[test]
    fn crop_single_pixel() {
        let src = make_rgba(4, 4);
        let out = crop_rgba(&src, 4, 4, r(2, 3, 3, 4)).unwrap();
        assert_eq!(out.len(), 4);
        assert_eq!(out, pixel(&src, 4, 2, 3));
    }

    #[test]
    fn crop_last_row_and_column() {
        let src = make_rgba(4, 4);
        let out = crop_rgba(&src, 4, 4, r(3, 3, 4, 4)).unwrap();
        assert_eq!(out, pixel(&src, 4, 3, 3));
    }

    #[test]
    fn crop_rejects_empty_rect() {
        let src = make_rgba(4, 4);
        assert!(crop_rgba(&src, 4, 4, r(1, 1, 1, 1)).is_err());
        assert!(crop_rgba(&src, 4, 4, r(2, 2, 1, 1)).is_err());
        assert!(crop_rgba(&src, 4, 4, r(1, 1, 2, 1)).is_err());
        assert!(crop_rgba(&src, 4, 4, r(1, 1, 1, 2)).is_err());
    }

    #[test]
    fn crop_rejects_out_of_bounds() {
        let src = make_rgba(4, 4);
        assert!(crop_rgba(&src, 4, 4, r(0, 0, 5, 4)).is_err());
        assert!(crop_rgba(&src, 4, 4, r(0, 0, 4, 5)).is_err());
        assert!(crop_rgba(&src, 4, 4, r(-1, 0, 4, 4)).is_err());
        assert!(crop_rgba(&src, 4, 4, r(0, -1, 4, 4)).is_err());
        assert!(crop_rgba(&src, 4, 4, r(1, 1, 3, 3)).is_ok());
    }

    #[test]
    fn crop_rejects_wrong_source_len() {
        let src = vec![0u8; 4 * 4 * 4 - 1];
        assert!(crop_rgba(&src, 4, 4, r(0, 0, 4, 4)).is_err());
        let src = vec![0u8; 4 * 4 * 4 + 1];
        assert!(crop_rgba(&src, 4, 4, r(0, 0, 4, 4)).is_err());
        assert!(crop_rgba(&[], 0, 0, r(0, 0, 1, 1)).is_err());
    }

    #[test]
    fn crop_simulated_multi_monitor_virtual_desktop_with_negative_origin() {
        // Virtual 3840x1080 over two monitors; snapshot localized to origin
        // -1920. Select a rect spanning the boundary; crop from *virtual*
        // snapshot; verify pixels come from correct source offsets.
        let width = 3840u32;
        let height = 1080u32;
        let src = make_rgba(width, height);
        // Screen rect from -100,50 to 200,300 at origin -1920,0 ==
        // client rect 1820,50 - 2120,300 == 300x250.
        let rect = selection_rect_client(p(-100, 50), p(200, 300), p(-1920, 0), width, height);
        assert_eq!(rect, r(1820, 50, 2120, 300));
        let out = crop_rgba(&src, width, height, rect).unwrap();
        let out_w = rect.width() as u32;
        let out_h = rect.height() as u32;
        assert_eq!(out_w, 300);
        assert_eq!(out_h, 250);
        assert_eq!(out.len(), (out_w * out_h * 4) as usize);
        // Check a pixel at output (150,125): source (1820+150,50+125)=(1970,175).
        assert_eq!(pixel(&out, out_w, 150, 125), pixel(&src, width, 1970, 175));
        // Pixel at boundary between monitors: output x=1920-1820=100 maps to
        // source x=1920 which is the first pixel of the right monitor.
        assert_eq!(pixel(&out, out_w, 100, 125), pixel(&src, width, 1920, 175));
    }

    #[test]
    fn crop_region_output_len_matches_contract() {
        let src = make_rgba(100, 50);
        let rect = clamp_rect(normalize_rect(p(10, 10), p(60, 30)), 100, 50);
        let out = crop_rgba(&src, 100, 50, rect).unwrap();
        let w = rect.width_u32();
        let h = rect.height_u32();
        assert_eq!(out.len(), (w * h * 4) as usize);
        assert!(out.as_chunks::<4>().0.iter().all(|px| px[3] == 255));
    }

    // --- mask_monitor_holes --------------------------------------------------

    #[test]
    fn virtual_screen_has_holes_false_when_monitors_cover_bounding_rect() {
        let two = [r(0, 0, 4, 4), r(4, 0, 8, 4)];
        assert!(!virtual_screen_has_holes(p(0, 0), 8, 4, &two));
        let quadrants = [r(0, 0, 4, 4), r(4, 0, 8, 4), r(0, 4, 4, 8), r(4, 4, 8, 8)];
        assert!(!virtual_screen_has_holes(p(0, 0), 8, 8, &quadrants));
        let overlap = [r(0, 0, 5, 4), r(4, 0, 8, 4)];
        assert!(!virtual_screen_has_holes(p(0, 0), 8, 4, &overlap));
    }

    #[test]
    fn virtual_screen_has_holes_false_when_no_monitor_rects() {
        assert!(!virtual_screen_has_holes(p(0, 0), 8, 8, &[]));
    }

    #[test]
    fn virtual_screen_has_holes_detects_vertical_and_horizontal_gaps() {
        let horizontal_gap = [r(0, 0, 4, 4), r(8, 0, 12, 4)];
        assert!(virtual_screen_has_holes(p(0, 0), 12, 4, &horizontal_gap));
        let shorter_right = [r(0, 0, 4, 4), r(4, 0, 8, 3)];
        assert!(virtual_screen_has_holes(p(0, 0), 8, 4, &shorter_right));
        let shorter_bottom = [r(0, 0, 4, 4), r(0, 4, 4, 8), r(4, 0, 8, 4), r(4, 4, 8, 8)];
        // Right-bottom hole at screen (4,4)-(8,8)? Actually right monitors
        // cover it; this checks construction sanity for complete coverage.
        assert!(!virtual_screen_has_holes(p(0, 0), 8, 8, &shorter_bottom));
    }

    #[test]
    fn virtual_screen_has_holes_detects_one_row_gap_only() {
        // Real mixed-height layout: right monitor shorter; bottom-right hole.
        let monitors = [r(0, 0, 4, 4), r(4, 0, 8, 3)];
        assert!(virtual_screen_has_holes(p(0, 0), 8, 4, &monitors));
    }

    #[test]
    fn virtual_screen_has_holes_negative_origin_and_irrelevant_outside_rects() {
        let monitors = [r(-4, 0, 0, 4), r(0, 0, 4, 4), r(100, 100, 200, 200)];
        assert!(!virtual_screen_has_holes(p(-4, 0), 8, 4, &monitors));
        assert!(virtual_screen_has_holes(p(-4, 0), 8, 4, &monitors[..1]));
    }

    #[test]
    fn mask_monitor_holes_blacks_uncovered_pixels_only() {
        // Two monitors 0..4 and 8..12; hole 4..8 in middle; virtual w=12.
        let w = 12u32;
        let h = 1u32;
        let mut px = vec![200u8; (w * h * 4) as usize];
        for p in px.as_chunks_mut::<4>().0.iter_mut() {
            p[3] = 255;
        }
        let monitors = [r(0, 0, 4, 1), r(8, 0, 12, 1)];
        mask_monitor_holes(&mut px, w, h, p(0, 0), &monitors);
        let at = |x: u32| pixel(&px, w, x, 0);
        assert_eq!(at(0), [200, 200, 200, 255]);
        assert_eq!(at(3), [200, 200, 200, 255]);
        assert_eq!(at(4), [0, 0, 0, 255]);
        assert_eq!(at(7), [0, 0, 0, 255]);
        assert_eq!(at(8), [200, 200, 200, 255]);
        assert_eq!(at(11), [200, 200, 200, 255]);
    }

    #[test]
    fn mask_monitor_holes_uses_screen_space_with_negative_origin() {
        // One monitor at screen -4..0; virtual origin -4; hole 0..4 localized.
        let w = 8u32;
        let h = 1u32;
        let mut px = vec![255u8; (w * h * 4) as usize];
        let monitors = [r(-4, 0, 0, 1)]; // screen rect left monitor only
        mask_monitor_holes(&mut px, w, h, p(-4, 0), &monitors);
        let at = |x: u32| pixel(&px, w, x, 0);
        assert_eq!(at(0), [255, 255, 255, 255]); // screen -4 covered
        assert_eq!(at(3), [255, 255, 255, 255]); // screen -1 covered
        assert_eq!(at(4), [0, 0, 0, 255]); // screen 0 hole
        assert_eq!(at(7), [0, 0, 0, 255]); // screen 3 hole
    }

    #[test]
    fn mask_monitor_holes_noop_without_monitors() {
        let mut px = vec![7u8; 16];
        let copy = px.clone();
        mask_monitor_holes(&mut px, 2, 2, p(0, 0), &[]);
        assert_eq!(px, copy);
    }

    #[test]
    fn mask_monitor_holes_vertical_hole_pixels() {
        let w = 1u32;
        let h = 3u32;
        let mut px = vec![123u8; (w * h * 4) as usize];
        let monitors = [r(0, 0, 1, 1), r(0, 2, 1, 3)];
        mask_monitor_holes(&mut px, w, h, p(0, 0), &monitors);
        assert_eq!(&px[0..4], &[123, 123, 123, 123]); // y=0 covered
        assert_eq!(&px[4..8], &[0, 0, 0, 255]); // y=1 hole
        assert_eq!(&px[8..12], &[123, 123, 123, 123]); // y=2 covered
    }

    // --- incremental invalidation + idempotent cancel ------------------------

    fn covers(rects: &[RectI], x: i32, y: i32) -> bool {
        rects
            .iter()
            .any(|rc| rect_contains_i64(*rc, i64::from(x), i64::from(y)))
    }

    #[test]
    fn move_invalidation_covers_old_new_frames_and_label_bands() {
        let old = r(10, 100, 50, 150);
        let new = r(10, 100, 300, 400);
        let rects = move_invalidation_rects(old, new, 1920, 1080);
        assert!(rects.len() <= 3, "at most union + 2 bands: {rects:?}");
        for (x, y) in [
            (old.left, old.top),
            (old.right - 1, old.bottom - 1),
            (old.left, (old.top + old.bottom) / 2),
            (new.left, new.top),
            (new.right - 1, new.bottom - 1),
            (new.left, 250),
        ] {
            assert!(covers(&rects, x, y), "({x},{y}) not invalidated");
        }
        // Label sits 2 px above the top: old label must be erased, new painted.
        assert!(covers(&rects, old.left, old.top - 3));
        assert!(covers(&rects, old.left, old.top - 20));
        assert!(covers(&rects, new.right - 1, new.top - 20));
        // Nothing far from either frame is repainted (no whole-client invalidate).
        assert!(!covers(&rects, 1000, 800));

        // Narrow selection at the right edge: the label is clamped leftwards,
        // so its band spans the client width.
        let right_edge = r(1900, 600, 1910, 700);
        let rects = move_invalidation_rects(r(0, 0, 0, 0), right_edge, 1920, 1080);
        assert!(covers(&rects, 1919 - 60, right_edge.top - 20));
        assert!(covers(&rects, 0, right_edge.top - 20));
        assert!(!covers(&rects, 100, 900));
    }

    #[test]
    fn move_invalidation_rects_clip_to_client_and_skip_empty() {
        assert!(move_invalidation_rects(r(0, 0, 0, 0), r(0, 0, 0, 0), 1920, 1080).is_empty());

        let rects = move_invalidation_rects(r(0, 0, 0, 0), r(5, 0, 25, 30), 100, 40);
        assert!(!rects.is_empty());
        for rc in &rects {
            assert!(rc.left >= 0 && rc.top >= 0 && rc.right <= 100 && rc.bottom <= 40);
        }
        assert!(covers(&rects, 5, 0));

        let rects = move_invalidation_rects(r(0, 0, 0, 0), r(5, 30, 25, 40), 100, 40);
        for rc in &rects {
            assert!(rc.bottom <= 40 && rc.right <= 100);
        }
        assert!(covers(&rects, 5, 39));
    }

    #[test]
    fn cancel_is_idempotent_and_keeps_a_completed_selection() {
        let mut ctx = test_overlay_state();
        ctx.done = true;
        ctx.outcome = Outcome::Selected(r(1, 2, 3, 4));

        // `WM_DISPLAYCHANGE` / `WM_DPICHANGED` / `WM_CLOSE` / `WA_INACTIVE`
        // arriving after `WM_LBUTTONUP` must not discard the selection.
        cancel(&mut ctx);
        assert_eq!(ctx.outcome, Outcome::Selected(r(1, 2, 3, 4)));
        assert!(ctx.done);

        // A pending drag is cancelled once, and a second cancel is a no-op.
        ctx.done = false;
        ctx.outcome = Outcome::Pending;
        ctx.selecting = true;
        cancel(&mut ctx);
        assert_eq!(ctx.outcome, Outcome::Cancelled);
        assert!(ctx.done);
        assert!(!ctx.selecting);
        cancel(&mut ctx);
        assert_eq!(ctx.outcome, Outcome::Cancelled);
    }

    // --- WM_MOUSEMOVE repaint hypothesis (pure) ------------------------------

    #[test]
    fn mousemove_inside_selection_invalidates_only_the_union_not_the_surface() {
        // 4K-class surface; drag from (1000,500) to (1400,900), then grow it
        // to (1600,900) -- a move "inside"/over the dragged area.
        let (w, h) = (3840u32, 2160u32);
        let origin = p(0, 0);
        let anchor = p(1000, 500);
        let previous = p(1400, 900);
        let current = p(1600, 900);

        let rects = mousemove_invalidation(true, anchor, previous, current, origin, w, h);
        assert!(!rects.is_empty(), "a real drag change must repaint");

        let old = selection_rect_client(anchor, previous, origin, w, h);
        let new = selection_rect_client(anchor, current, origin, w, h);
        let union = union_rects(old, new);
        for (x, y) in [
            (old.left, old.top),
            (old.right - 1, old.bottom - 1),
            (new.right - 1, new.bottom - 1),
            (new.left, new.bottom - 1),
        ] {
            assert!(covers(&rects, x, y), "({x},{y}) debe repintarse");
        }
        // The label lives above the selection top; both bands are covered.
        assert!(covers(&rects, old.left, old.top - 20));
        assert!(covers(&rects, new.right - 1, new.top - 20));

        // Far from the selection nothing is invalidated: never the whole
        // surface (this is the hypothesis under measurement).
        for (x, y) in [(10, 10), (w as i32 - 1, h as i32 - 1), (3000, 1800)] {
            assert!(!covers(&rects, x, y), "({x},{y}) no debe invalidarse");
        }

        // Upper bound of the dirty area: union + two full-width label bands,
        // well under a quarter of the surface.
        let dirty = i64::from(union.width()) * i64::from(union.height())
            + 2 * i64::from(w) * i64::from(LABEL_BAND_ABOVE + LABEL_BAND_BELOW);
        let total = i64::from(w) * i64::from(h);
        assert!(
            dirty * 4 < total,
            "la región sucia ({dirty} px) debería ser mucho menor que {total}"
        );
    }

    #[test]
    fn mousemove_with_unchanged_clamped_selection_does_not_repaint() {
        let (w, h) = (100u32, 100u32);
        let anchor = p(90, 90);
        // Both release points are beyond the far edge: the clamped selection
        // is identical, so the old code re-blitted the same band per move for
        // nothing. Nothing on screen changes => no invalidation.
        assert!(
            mousemove_invalidation(true, anchor, p(500, 500), p(600, 600), p(0, 0), w, h)
                .is_empty()
        );
        assert!(
            move_invalidation_rects(r(90, 90, 100, 100), r(90, 90, 100, 100), 100, 100).is_empty()
        );
        // Two different out-of-bounds rectangles that clamp to the same rect.
        assert!(
            move_invalidation_rects(r(150, 0, 300, 50), r(200, 0, 400, 80), 100, 100).is_empty()
        );

        // A real change still repaints.
        assert!(
            !mousemove_invalidation(true, anchor, p(500, 500), p(40, 40), p(0, 0), w, h).is_empty()
        );
        // Hover with no drag in progress: nothing is invalidated.
        assert!(
            mousemove_invalidation(false, anchor, p(10, 10), p(20, 20), p(0, 0), w, h).is_empty()
        );
        // No pointer movement: nothing.
        assert!(
            mousemove_invalidation(true, anchor, p(10, 10), p(10, 10), p(0, 0), w, h).is_empty()
        );
    }

    // --- diagnostic probe (pure) --------------------------------------------

    #[test]
    fn diag_switch_is_strictly_opt_in() {
        assert!(!diag_enabled_value(None));
        assert!(!diag_enabled_value(Some("")));
        assert!(!diag_enabled_value(Some("0")));
        assert!(!diag_enabled_value(Some("true")));
        assert!(!diag_enabled_value(Some("1 ")));
        assert!(diag_enabled_value(Some("1")));
    }

    #[test]
    fn diag_report_has_the_documented_shape_and_no_paths() {
        let mut diag = diag::test_diag();
        diag.set_geometry(2, p(-1920, 0), 3840, 1080);
        diag.mark("t_snapshot");
        diag.mark("t_show");
        diag.note_message(WM_MOUSEMOVE, 0);
        diag.note_message(WM_PAINT, 0);
        diag.note_move(true);
        diag.note_move(false);
        diag.note_first_paint(RECT {
            left: 0,
            top: 0,
            right: 3840,
            bottom: 1080,
        });
        diag.set_reason("selected");
        // A later reason must not overwrite the first one.
        diag.set_reason("activate-inactive");

        let text = diag.render();
        for line in text.lines() {
            assert!(line.starts_with("[diag] "), "línea sin prefijo: {line}");
        }
        assert!(text.contains("reason=selected"));
        assert!(!text.contains("activate-inactive"));
        assert!(text.contains("t_snapshot"));
        assert!(text.contains("t_show"));
        assert!(text.contains("first_wm_paint"));
        assert!(text.contains("move_repaints=1"));
        assert!(text.contains("moves_selecting=2"));
        assert!(text.contains("msg_total=2"));
        assert!(text.contains("t_hide=unavailable"));
        // No user paths (or Windows separators in general) in the report.
        assert!(!text.contains(":\\"), "sin rutas de usuario: {text}");
        assert!(!text.contains("\\\\"), "sin rutas de usuario: {text}");
        // Dropping the test probe must not print (sink = Discard).
        drop(diag);
    }

    #[test]
    fn external_marks_are_bounded_buffered_and_rendered_relative_to_entry() {
        // Pure API of the probe: no environment change, no real clock, no
        // stderr (the test probe discards its report).
        diag::push_external(1_500, "t_hide_start");
        diag::push_external(1_800, "t_hide_done");
        assert_eq!(
            diag::drain_external(),
            vec![(1_500, "t_hide_start"), (1_800, "t_hide_done")]
        );
        assert!(diag::drain_external().is_empty(), "drain vacía el buffer");

        // Bounded buffer: overflow is dropped instead of growing forever when
        // no probe report ever drains it.
        for i in 0..diag::EXTERNAL_LIMIT + 5 {
            diag::push_external(i as i64, "bounded");
        }
        assert_eq!(diag::drain_external().len(), diag::EXTERNAL_LIMIT);

        // Report: external lines are relative to `t_entry`, so marks emitted
        // before the probe are negative; the rest of the format is unchanged.
        let mut probe = diag::test_diag();
        probe.set_geometry(1, p(0, 0), 100, 100);
        probe.mark("t_entry");
        probe.external = vec![(1_500, "t_hide_start"), (1_800, "t_hide_done")];
        probe.ext_offset_us = 2_000; // this capture's t_entry in that epoch
        let text = probe.render();
        assert!(
            text.contains("[diag] external t_hide_start us=-500"),
            "{text}"
        );
        assert!(
            text.contains("[diag] external t_hide_done us=-200"),
            "{text}"
        );
        for line in text.lines() {
            assert!(line.starts_with("[diag] "), "línea sin prefijo: {line}");
        }
        assert!(text.contains("[diag] mark t_entry"));
        assert!(text.contains("[diag] summary reason=pending"));
        assert!(!text.contains(":\\"), "sin rutas de usuario: {text}");

        // Marks emitted after the probe exists are drained by `flush` and
        // appended to this same report.
        diag::push_external(2_400, "t_flush_done");
        probe.flush();
        assert!(
            probe
                .external
                .iter()
                .any(|&(us, name)| us == 2_400 && name == "t_flush_done")
        );
        // `Discard` sink: `flush`/`Drop` never write during the test suite.
        drop(probe);
    }

    // --- production crop path: synthetic DIB -> RGBA -> PNG ------------------

    /// Deterministic BGRX pattern: B/G/R differ so a channel swap is visible,
    /// and the X byte alternates 0 / 0xA5 to prove it is never used as alpha.
    fn test_pattern_bgrx(x: u32, y: u32) -> [u8; 4] {
        [
            x.wrapping_mul(17).wrapping_add(y.wrapping_mul(5)) as u8, // B
            x.wrapping_mul(7).wrapping_add(y.wrapping_mul(11)) as u8, // G
            x.wrapping_mul(29)
                .wrapping_add(y.wrapping_mul(3))
                .wrapping_add(1) as u8, // R
            if (x + y) % 2 == 0 { 0 } else { 0xA5 },                  // X / never alpha
        ]
    }

    fn expected_rgba_from_pattern(x: u32, y: u32) -> [u8; 4] {
        let [b, g, r, _] = test_pattern_bgrx(x, y);
        [r, g, b, 255]
    }

    fn fill_dib_pattern(dib: &Dib, width: u32, height: u32) {
        let len = (width as usize) * (height as usize) * 4;
        // SAFETY: `dib` owns exactly `width*height*4` writable bytes (created
        // by `Dib::new_blank`); the slice borrow ends before any GDI call.
        let pixels = unsafe { std::slice::from_raw_parts_mut(dib.bits.cast::<u8>(), len) };
        for y in 0..height {
            for x in 0..width {
                let i = ((y as usize * width as usize) + x as usize) * 4;
                pixels[i..i + 4].copy_from_slice(&test_pattern_bgrx(x, y));
            }
        }
    }

    /// PNG through the real capture encoder, so every roundtrip test below
    /// exercises the shipped policy (Level(3) + Adaptive, RGB8 when opaque)
    /// instead of a second, divergent encoder.
    fn encode_rgba_png(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        encode_capture_png(&mut out, rgba, width, height).expect("PNG encode");
        out
    }

    fn decode_rgba_png(png: &[u8]) -> ((u32, u32), Vec<u8>) {
        let decoded =
            image::load_from_memory_with_format(png, image::ImageFormat::Png).expect("PNG decode");
        let rgba = decoded.to_rgba8();
        (rgba.dimensions(), rgba.into_raw())
    }

    #[test]
    fn crop_pipeline_synthetic_dib_negative_origin_reverse_drag_holes_and_png_roundtrip() {
        // 10x8 virtual surface whose origin is negative in screen space.
        let (w, h) = (10u32, 8u32);
        let origin = p(-7, -4);
        let dib = Dib::new_blank(null_mut(), w, h).expect("DIB sintética");
        fill_dib_pattern(&dib, w, h);

        // Monitors (screen space): left covers client x 0..7, y 0..6; right
        // covers client x 7..10, y 0..8. Client x 0..7, y 6..8 is a real hole
        // and must be opaque black *before* cropping (production order).
        let monitors = [r(-7, -4, 0, 2), r(0, -4, 3, 4)];
        {
            let len = (w as usize) * (h as usize) * 4;
            // SAFETY: same owned `w*h*4` DIB bytes as above; in-place mask.
            let pixels = unsafe { std::slice::from_raw_parts_mut(dib.bits.cast::<u8>(), len) };
            mask_monitor_holes(pixels, w, h, origin, &monitors);
        }
        let covered = |cx: i32, cy: i32| {
            monitors
                .iter()
                .any(|m| rect_contains_i64(*m, i64::from(origin.x + cx), i64::from(origin.y + cy)))
        };

        // Press at screen (2,3) -> client (9,7); release at (-6,-2) -> client
        // (1,2): reversed drag, clamped inside, 8x5.
        let outcome =
            drag_outcome(true, false, p(2, 3), p(-6, -2), origin, w, h).expect("arrastre real");
        assert_eq!(outcome, Outcome::Selected(r(1, 2, 9, 7)));
        let region = region_from_outcome(outcome, &dib)
            .expect("recorte de producción")
            .expect("selección no vacía");
        assert_eq!((region.width, region.height), (8, 5));
        assert_eq!(region.rgba.len(), 8 * 5 * 4);

        for oy in 0..5u32 {
            for ox in 0..8u32 {
                let cx = 1 + ox as i32;
                let cy = 2 + oy as i32;
                let at = ((oy * 8 + ox) * 4) as usize;
                let got = [
                    region.rgba[at],
                    region.rgba[at + 1],
                    region.rgba[at + 2],
                    region.rgba[at + 3],
                ];
                let expected = if covered(cx, cy) {
                    expected_rgba_from_pattern(cx as u32, cy as u32)
                } else {
                    [0, 0, 0, 255] // monitor hole: opaque black
                };
                assert_eq!(got, expected, "píxel ({ox},{oy}) == cliente ({cx},{cy})");
                assert_eq!(got[3], 255, "alfa opaco en ({ox},{oy})");
            }
        }
        // The hole is really inside the selection (non-vacuous check).
        assert!(!covered(1, 6));
        assert!(!covered(6, 6));
        // First pixel is the covered client (1,2) with its exact RGBA (a
        // channel inversion would give [B,G,R,255] instead).
        assert_eq!(&region.rgba[0..4], &expected_rgba_from_pattern(1, 2));
        assert_ne!(
            expected_rgba_from_pattern(1, 2)[0],
            expected_rgba_from_pattern(1, 2)[2]
        );

        // PNG with the same `image` path production uses; decode and compare
        // every byte.
        let png = encode_rgba_png(&region.rgba, region.width, region.height);
        let (dims, raw) = decode_rgba_png(&png);
        assert_eq!(dims, (region.width, region.height));
        assert_eq!(raw, region.rgba);

        // A redaction (opaque black fill) applied to the output must survive
        // PNG exactly, stay opaque, and not bleed into neighbours.
        let mut redacted = region.rgba.clone();
        let (rx, ry, rw, rh) = (2usize, 1usize, 2usize, 2usize);
        for y in ry..ry + rh {
            for x in rx..rx + rw {
                let i = (y * 8 + x) * 4;
                redacted[i..i + 4].copy_from_slice(&[0, 0, 0, 255]);
            }
        }
        let png = encode_rgba_png(&redacted, region.width, region.height);
        let (dims, raw) = decode_rgba_png(&png);
        assert_eq!(dims, (region.width, region.height));
        assert_eq!(raw, redacted);
        let at = ((ry * 8 + rx) * 4) as usize;
        assert_eq!(&raw[at..at + 4], &[0, 0, 0, 255], "redacción opaca");
        let untouched = 0usize; // output (0,0), outside the redaction
        assert_eq!(
            &raw[untouched..untouched + 4],
            &region.rgba[untouched..untouched + 4]
        );
        // Only the copy was redacted; the captured region is unchanged.
        assert_ne!(
            &redacted[at..at + 4],
            &region.rgba[at..at + 4],
            "la redacción debe cambiar la copia"
        );
    }

    #[test]
    fn crop_pipeline_clamped_release_and_cancel_through_the_production_path() {
        let (w, h) = (6u32, 4u32);
        let origin = p(-2, -1);
        let dib = Dib::new_blank(null_mut(), w, h).expect("DIB sintética");
        fill_dib_pattern(&dib, w, h);

        // Press at client (3,1) and release far beyond the bottom-right: the
        // selection is clamped to the snapshot, never shifted or wrapped.
        let outcome =
            drag_outcome(true, false, p(1, 0), p(500, 500), origin, w, h).expect("arrastre real");
        assert_eq!(outcome, Outcome::Selected(r(3, 1, 6, 4)));
        let region = region_from_outcome(outcome, &dib)
            .expect("recorte")
            .expect("selección");
        assert_eq!((region.width, region.height), (3, 3));
        assert_eq!(&region.rgba[0..4], &expected_rgba_from_pattern(3, 1));
        let last = region.rgba.len() - 4;
        assert_eq!(&region.rgba[last..], &expected_rgba_from_pattern(5, 3));

        // Cancelled / pending outcomes never read pixels and never produce a
        // partial image.
        assert_eq!(region_from_outcome(Outcome::Cancelled, &dib), Ok(None));
        assert_eq!(region_from_outcome(Outcome::Pending, &dib), Ok(None));
        // A click without drag is a cancellation, not a 0x0 image.
        assert_eq!(
            drag_outcome(true, false, p(1, 0), p(1, 0), origin, w, h),
            Some(Outcome::Cancelled)
        );
    }

    // --- channel conversion --------------------------------------------------

    #[test]
    fn rgba_bgra_roundtrip_opaque() {
        let rgba = vec![
            1, 2, 3, 255, 10, 20, 30, 255, 255, 0, 127, 255, 9, 9, 9, 255,
        ];
        let bgra = rgba_to_bgra(&rgba).unwrap();
        assert_eq!(
            bgra,
            vec![
                3, 2, 1, 255, 30, 20, 10, 255, 127, 0, 255, 255, 9, 9, 9, 255
            ]
        );
        let back = bgra_to_rgba(&bgra);
        assert_eq!(back, rgba);
    }

    #[test]
    fn bgra_to_rgba_forces_alpha_and_orders_channels() {
        let bgra = vec![10, 20, 30, 0, 1, 2, 3, 99];
        let rgba = bgra_to_rgba(&bgra);
        assert_eq!(rgba, vec![30, 20, 10, 255, 3, 2, 1, 255]);
    }

    #[test]
    fn rgba_to_bgra_rejects_non_multiple_of_4() {
        assert!(rgba_to_bgra(&[1, 2, 3]).is_err());
    }

    #[test]
    fn dim_channel_darkens_but_stays_opaque() {
        assert_eq!(dim_channel(0), 0);
        assert_eq!(dim_channel(255), (255 * DIM_PERCENT / 100) as u8);
        assert_eq!(dim_channel(100), 45);
        assert!(dim_channel(255) < 255);
    }

    #[test]
    fn dimension_label_format() {
        assert_eq!(dimension_label(r(10, 10, 110, 60)), "100x50 px");
        assert_eq!(dimension_label(r(0, 0, 1, 1)), "1x1 px");
    }

    // --- capture PNG policy (Level(3) + RGB8 when fully opaque) --------------

    /// IHDR of a PNG: (bit depth, color type). Color type 2 is RGB (no alpha
    /// channel at all); 6 is RGBA.
    fn png_ihdr(png: &[u8]) -> (u8, u8) {
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "firma PNG");
        assert_eq!(&png[12..16], b"IHDR", "el primer chunk debe ser IHDR");
        (png[24], png[25])
    }

    /// Deterministic opaque-or-transparent RGBA: channels vary per pixel so a
    /// channel swap or a lost alpha cannot hide; `alpha` sets the alpha byte.
    fn rgba_with_alpha(width: u32, height: u32, alpha: impl Fn(usize) -> u8) -> Vec<u8> {
        let mut v = vec![0u8; (width as usize) * (height as usize) * 4];
        for (i, px) in v.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            px[0] = (i % 251) as u8;
            px[1] = ((i * 7) % 253) as u8;
            px[2] = ((i * 13) % 255) as u8;
            px[3] = alpha(i);
        }
        v
    }

    #[test]
    fn opaque_capture_png_is_rgb8_and_decodes_pixel_identical() {
        let (w, h) = (37u32, 23u32);
        let rgba = rgba_with_alpha(w, h, |_| 255);
        assert!(rgba_is_opaque(&rgba));
        let png = encode_rgba_png(&rgba, w, h);
        // Color type 2 + depth 8: no alpha plane is written. If someone goes
        // back to Rgba8 for opaque captures this assertion fails.
        assert_eq!(
            png_ihdr(&png),
            (8, 2),
            "una captura opaca debe codificarse RGB8 (color type 2), sin canal alfa"
        );
        let (dims, raw) = decode_rgba_png(&png);
        assert_eq!(dims, (w, h));
        assert_eq!(
            raw, rgba,
            "RGB8 decodificado debe restaurar alfa 255 exacto"
        );
    }

    #[test]
    fn capture_png_keeps_rgba8_when_any_pixel_has_real_transparency() {
        let (w, h) = (17u32, 9u32);
        let cases = [
            // A single pixel at 254 is already real transparency.
            rgba_with_alpha(w, h, |i| if i == 7 { 254 } else { 255 }),
            rgba_with_alpha(w, h, |i| if i % 5 == 0 { 0 } else { 255 }),
            rgba_with_alpha(w, h, |i| (i % 256) as u8),
            rgba_with_alpha(w, h, |_| 0),
        ];
        for (i, rgba) in cases.iter().enumerate() {
            assert!(!rgba_is_opaque(rgba), "caso {i} no es opaco");
            let png = encode_rgba_png(rgba, w, h);
            assert_eq!(
                png_ihdr(&png),
                (8, 6),
                "caso {i}: transparencia real exige RGBA8 (color type 6)"
            );
            let (dims, raw) = decode_rgba_png(&png);
            assert_eq!(dims, (w, h));
            assert_eq!(&raw, rgba, "caso {i}: RGBA8 conserva el alfa exacto");
        }
    }

    #[test]
    fn capture_png_rejects_mismatched_dimensions_and_partial_pixels() {
        let rgba = vec![9u8; 3 * 2 * 4]; // 3x2 RGBA válido
        let mut out = Vec::new();
        assert!(encode_capture_png(&mut out, &rgba, 3, 3).is_err());
        assert!(encode_capture_png(&mut out, &rgba[..rgba.len() - 1], 3, 2).is_err());
        assert!(encode_capture_png(&mut out, &[], 0, 0).is_err());
        assert!(encode_capture_png(&mut out, &[], 0, 5).is_err());
        // A partial pixel is never treated as opaque (nor encoded as RGB).
        assert!(!rgba_is_opaque(&[255, 255, 255]));
        assert!(!rgba_is_opaque(&[]));
        assert!(encode_capture_png(&mut out, &rgba, 3, 2).is_ok());
    }
}
