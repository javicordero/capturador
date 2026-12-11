//! Selector de ventana: overlay layered, enumeración y hit-testing.
//!
//! # Window picking
//!
//! * Window mode shows a temporary fullscreen **event-capturing**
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

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "ayudas del picker ejercitadas por las pruebas; el binario usa un subconjunto"
    )
)]

use std::collections::HashMap;
use std::mem::size_of;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC,
    HGDIOBJ, SelectObject,
};
#[cfg(test)]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetCursorPos, GetWindowRect, IsIconic, IsWindow, IsWindowVisible, ULW_ALPHA,
    UPDATELAYEREDWINDOWINFO, UpdateLayeredWindowIndirect,
};

use super::super::check_snapshot_size;
#[cfg(test)]
use super::modes::rect_from_exclusive;
use super::modes::{
    KeyDecision, ScreenRect, key_down_action, os_error, virtual_desktop_rect,
    win_rect_from_exclusive, win_rect_is_non_empty, window_is_own_or_unknown_process,
    window_is_shell_class,
};

// ---------------------------------------------------------------------------
// Window picking: Win32 only; no own overlay / no focus / no global keyboard
// ---------------------------------------------------------------------------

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
pub(crate) fn pick_window() -> Result<Option<HWND>, String> {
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
    check_snapshot_size(desktop.width, desktop.height)?;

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

pub(crate) fn window_screen_rect(hwnd: HWND) -> Result<ScreenRect, String> {
    let rect = window_exclusive_rect(hwnd)?;
    win_rect_from_exclusive(rect, "window rectangle")
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
