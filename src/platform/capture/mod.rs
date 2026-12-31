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
//! colour management, scaling; X forced opaque on output; no cursor sprite.
//! Output is always SDR: HDR monitors are read in floating point and mapped to
//! sRGB at their SDR white level (`windows/hdr.rs`), others stay `BitBlt`.
//! Scrolling captures read an HDR window through Graphics.Capture instead, with
//! one fixed curve so consecutive samples still match (`windows/hdr/window.rs`).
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
//! dim and holes are in place. `MAX_SNAPSHOT_BYTES` (128 MiB) caps *each*
//! snapshot / DIB and `MAX_OVERLAY_BYTES` (384 MiB) caps the aggregate of what
//! we own at once: the two DIBs plus either the paint back buffer or the
//! cropped RGBA output (at most `w*h*4`, selection only). The back buffer only
//! gets the remaining budget, is capped to one frame, grows/shrinks with the
//! dirty region and is freed after the first full-frame paints; over budget
//! the overlay paints directly (same pixels, no double buffer). The DWM
//! redirection surface the compositor keeps for this topmost popup (~`w*h*4`,
//! outside our accounting) is the only piece not capped: worst case
//! `MAX_OVERLAY_BYTES` + ~128 MiB at 8K, not the unbounded `5*w*h*4` the
//! buffers alone suggest. No full-frame RGBA/BGRA `Vec`.
//! `GDI`, `BitBlt`, `i32::MAX`, `usize`, `u32`, memory checked; output `u32`.
//!
//! ## Estructura del subsistema
//!
//! ```text
//! platform/capture/
//! ├── mod.rs             contrato portable (Region, CaptureMode) + dispatch cfg
//! ├── geometry.rs        geometría pura: selección, huecos e invalidación
//! ├── pixels.rs          recorte, canales, oscurecido y PNG
//! ├── limits.rs          presupuesto de memoria del snapshot
//! ├── mock.rs            backend sin captura: Err explícito, diagnóstico no-op
//! ├── linux/
//! │   ├── mod.rs         helpers puros X11 (RandR, EWMH, imagen) + dispatch
//! │   ├── x11.rs         backend X11: snapshot del root, modos y overlay
//! │   └── wayland.rs     portal Screenshot por D-Bus
//! └── windows/
//!     ├── mod.rs         reexport interno del backend Win32
//!     ├── auto_scroll.rs extensión de Región: desplaza y cose la ventana real
//!     ├── gdi.rs         propietarios RAII (ScreenDC, Dib, PaintBuffer, GdiObject)
//!     ├── hdr.rs         monitores HDR: lectura en coma flotante y paso a SDR
//!     │   └── window.rs  lectura continua de una ventana para el scroll
//!     ├── jxr.rs         original HDR en JPEG XR mediante WIC
//!     ├── live.rs        captura con scroll en vivo (hooks, HUD, stitching)
//!     ├── overlay.rs     overlay de región, pintado, WndProc y bucle modal
//!     ├── picker.rs      selector de ventana
//!     └── modes.rs       modos de captura y snapshot de pantalla
//! ```

#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::iter::once;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

mod geometry;
mod limits;
mod pixels;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) mod region_scroll;
pub(crate) mod stitching;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::gdi::{Dib, ScreenDC};
#[cfg(windows)]
pub use windows::{capture, diag_mark_external, live_capture, select_region};

// Backend Linux: X11 real y Wayland por portal. En pruebas se
// compila también en Windows para correr la lógica pura X11.
#[cfg(any(test, target_os = "linux"))]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{capture, diag_mark_external, live_capture, select_region, try_x11_scroll};

// Doble de pruebas y backend de los hosts sin backend propio.
#[cfg(any(test, all(not(windows), not(target_os = "linux"))))]
mod mock;
#[cfg(all(not(windows), not(target_os = "linux")))]
pub use mock::{capture, diag_mark_external, live_capture, select_region};

pub(crate) use geometry::*;
pub(crate) use limits::{check_snapshot_size, overlay_paint_budget};
pub(crate) use pixels::*;

// La parte Win32 que aún vive en esta fachada se compila solo en Windows; en
// otros hosts quedan el contrato portable y el backend `mock`.
#[cfg(windows)]
use windows_sys::Win32::Foundation::{COLORREF, LPARAM, POINT, RECT};
#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, EnumDisplayMonitors, GdiFlush, HDC, HMONITOR, SRCCOPY,
};
#[cfg(windows)]
use windows_sys::Win32::UI::HiDpi::{
    AreDpiAwarenessContextsEqual, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    GetThreadDpiAwarenessContext, SetProcessDpiAwarenessContext,
};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// Selected / output rectangle in physical pixels.
///
/// `rgba` is top-down, opaque (alpha = 255) RGBA, `rgba.len() == width * height * 4`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// HDR original of the same pixels. Only on Windows, when
    /// [`keep_hdr_original`] is on and something does not fit in SDR.
    pub hdr: Option<HdrImage>,
}

/// Top-down linear scRGB pixels as half floats, `1.0` = 80 nits, opaque.
///
/// `pixels.len() == width * height` of the [`Region`] that owns it.
#[derive(Clone, PartialEq, Eq)]
pub struct HdrImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[u16; 4]>,
}

impl std::fmt::Debug for HdrImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HdrImage({}x{})", self.width, self.height)
    }
}

/// Whether captures keep their HDR original. It costs 8 bytes per pixel of the
/// HDR monitors while the capture lasts, so it is off unless the user asks.
static KEEP_HDR_ORIGINAL: AtomicBool = AtomicBool::new(false);

/// Applies the user's setting to the next captures.
pub fn keep_hdr_original(keep: bool) {
    KEEP_HDR_ORIGINAL.store(keep, Ordering::Relaxed);
}

/// Path of the HDR original that goes with a capture's PNG.
pub fn hdr_original_path(png: &Path) -> PathBuf {
    png.with_extension("jxr")
}

/// Writes the HDR original next to `png` as lossless JPEG XR.
///
/// The final name only appears once the file is complete, so a save that runs
/// meanwhile never copies half an image.
pub fn write_hdr_original(image: &HdrImage, png: &Path) -> Result<PathBuf, String> {
    let path = hdr_original_path(png);
    let partial = png.with_extension("jxr.part");
    #[cfg(windows)]
    let encoded = windows::jxr::encode(image, &partial);
    #[cfg(not(windows))]
    let encoded: Result<(), String> = Err(format!("{image:?}: JPEG XR solo existe en Windows"));
    encoded
        .and_then(|()| std::fs::rename(&partial, &path).map_err(|error| error.to_string()))
        .map_err(|error| {
            let _ = std::fs::remove_file(&partial);
            format!("{}: {error}", path.display())
        })?;
    Ok(path)
}

/// Capture source. No existing contracts or variants are changed by this file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CaptureMode {
    /// User-dragged region, extended on verified downward motion when available.
    Region,
    /// User-picked visible window; `Escape` cancels.
    Window,
    /// Full active monitor containing the pointer (nearest if in a hole).
    Monitor,
    /// Full primary monitor.
    Primary,
    /// Full virtual desktop, including negative origins and monitor holes.
    Desktop,
}

/// Crop + convert only `rect` from an in-place top-down BGRX/BGRA `Dib` to
/// opaque top-down RGBA. No full-frame RGBA/BGRA copy; output has just `w×h×4`.
#[cfg(windows)]
fn crop_dib_bgra_to_rgba(dib: &Dib, rect: RectI) -> Result<Vec<u8>, String> {
    if dib.bits().is_null() {
        return Err("crop: DIB bits null".to_string());
    }
    let len = (dib.width() as usize)
        .checked_mul(dib.height() as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "crop: DIB size overflows usize".to_string())?;
    // SAFETY: `Dib::new_blank` owns a live `width*height*4` DIB section for
    // `&dib`'s whole lifetime; the slice borrows exactly those bytes for this
    // call only and is not retained. No aliasing with the output `Vec`.
    let source = unsafe { std::slice::from_raw_parts(dib.bits().cast::<u8>(), len) };
    crop_bgra_to_rgba(source, dib.width(), dib.height(), rect)
}

/// Darken B,G,R in an existing top-down BGRX DIB; force X/alpha opaque.
/// In place; no full-frame allocation. `width*height*4` is computed with
/// checked `usize` arithmetic; `Err` (rather than an undimmed frame) on
/// overflow, null bits or zero extent.
#[cfg(windows)]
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
    // SAFETY: caller guarantees `byte_len` valid readable+writable bytes; the
    // slice borrows exactly those bytes for this call only; no aliasing; no
    // callbacks.
    let pixels = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), byte_len) };
    darken_pixels(pixels);
    Ok(())
}

/// Human-readable dimension label, e.g. `"1920x1080 px"`. Pure.
pub(crate) fn dimension_label(rect: RectI) -> String {
    format!("{}x{} px", rect.width(), rect.height())
}

/// Guarda una captura con scroll como PNG y devuelve su ruta.
///
/// `result` es el contrato de `live_capture`: `None` significa que el usuario
/// canceló con `Esc` y **no se escribe nada**. Con imagen se escribe un PNG
/// único bajo `directory` (en producción, el directorio temporal) usando el
/// mismo codificador de captura que el resto de la app.
pub(crate) fn save_scroll_result_to(
    result: Option<Region>,
    directory: &Path,
) -> Result<Option<PathBuf>, String> {
    let Some(region) = result else {
        return Ok(None);
    };
    use std::io::{BufWriter, Write};
    std::fs::create_dir_all(directory)
        .map_err(|error| format!("No se pudo crear {}: {error}", directory.display()))?;
    let path = unique_scroll_png_path(directory);
    let file = std::fs::File::create_new(&path)
        .map_err(|error| format!("No se pudo crear {}: {error}", path.display()))?;
    let mut writer = BufWriter::new(file);
    let result = encode_pixels(&mut writer, region.rgba.into(), region.width, region.height)
        .and_then(|()| writer.flush().map_err(|error| error.to_string()));
    if let Err(error) = result {
        drop(writer);
        let _ = std::fs::remove_file(&path);
        return Err(format!("No se pudo escribir {}: {error}", path.display()));
    }
    Ok(Some(path))
}

/// Nombre único de la captura con scroll dentro de `directory`.
fn unique_scroll_png_path(directory: &Path) -> PathBuf {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    directory.join(format!(
        "capturador-scroll-{}-{nanos}-{serial}.png",
        std::process::id()
    ))
}

// ---------------------------------------------------------------------------
// Optional diagnostic instrumentation (opt-in; see module docs)
// ---------------------------------------------------------------------------

fn os_error(context: &str) -> String {
    format!("{context}: {}", std::io::Error::last_os_error())
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(once(0)).collect()
}

#[cfg(windows)]
fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)
}

#[cfg(windows)]
fn point_win_to_i(p: POINT) -> PointI {
    PointI::new(p.x, p.y)
}

#[cfg(windows)]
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
#[cfg(windows)]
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

// ---------------------------------------------------------------------------
// Monitors
// ---------------------------------------------------------------------------

#[cfg(windows)]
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
#[cfg(windows)]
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
/// are forced opaque black. Returns `Err` on any hard capture failure. The HDR
/// frames come back empty unless the user keeps HDR originals.
#[cfg(windows)]
fn capture_virtual_desktop(
    origin: PointI,
    width: u32,
    height: u32,
    monitors: &[RectI],
) -> Result<(Dib, windows::hdr::HdrFrames), String> {
    let width_i32 = i32::try_from(width).map_err(|_| "capture: width > i32::MAX".to_string())?;
    let height_i32 = i32::try_from(height).map_err(|_| "capture: height > i32::MAX".to_string())?;
    let needed = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "capture: size overflows usize".to_string())?;

    let screen = ScreenDC::new()?;
    let original = Dib::new_blank(screen.dc(), width, height)?;
    let area = RectI::new(
        origin.x,
        origin.y,
        origin.x.saturating_add(width_i32),
        origin.y.saturating_add(height_i32),
    );
    // Empty without HDR monitors. Read first: when they cover the whole area
    // the GDI copy below would be overwritten, so it is skipped.
    let mut hdr = windows::hdr::HdrFrames::acquire(area);

    if !hdr.cover(area) {
        // SAFETY: `original.dc` has a `width×height` BGRX DIB; `screen.dc` is a
        // display DC; source coordinates may be negative; `BitBlt` return
        // checked; `GdiFlush`; no other thread shares this DC.
        let ok = unsafe {
            BitBlt(
                original.dc(),
                0,
                0,
                width_i32,
                height_i32,
                screen.dc(),
                origin.x,
                origin.y,
                SRCCOPY,
            )
        };
        unsafe { GdiFlush() };
        if ok == 0 {
            return Err(os_error("BitBlt snapshot failed"));
        }
    }
    if original.bits().is_null() {
        return Err("capture: DIB bits null".to_string());
    }

    // SAFETY: `original` exclusively owns `width*height*4` readable + writable
    // bytes (`needed`, already checked); `GdiFlush` called or GDI never drew;
    // the DIB is not selected into any other DC and GDI does not retain it.
    let pixels = unsafe { std::slice::from_raw_parts_mut(original.bits().cast::<u8>(), needed) };
    hdr.write(pixels, area);
    // Black only real monitor holes, in place. If coverage proves complete we
    // skip the per-pixel scan; if monitors are unknown we leave BitBlt output.
    if virtual_screen_has_holes(origin, width, height, monitors) {
        mask_monitor_holes(pixels, width, height, origin, monitors);
    }

    if !KEEP_HDR_ORIGINAL.load(Ordering::Relaxed) {
        hdr = windows::hdr::HdrFrames::default();
    }
    Ok((original, hdr))
}

// ---------------------------------------------------------------------------
// Overlay
// ---------------------------------------------------------------------------

/// Turn the overlay outcome into the public result.
///
/// The single production path from a completed drag to `Region`: only the
/// selected rectangle is cropped from the *original* (undimmed, unscaled,
/// frozen) DIB through [`crop_dib_bgra_to_rgba`]. `Cancelled`/`Pending` never
/// read pixels and never produce a partial image.
#[cfg(windows)]
fn region_from_outcome(outcome: Outcome, dib: &Dib) -> Result<Option<Region>, String> {
    match outcome {
        Outcome::Selected(rect) => {
            let rgba = crop_dib_bgra_to_rgba(dib, rect)?;
            Ok(Some(Region {
                width: rect.width_u32(),
                height: rect.height_u32(),
                rgba,
                hdr: None,
            }))
        }
        Outcome::Cancelled | Outcome::Pending => Ok(None),
    }
}

// ---------------------------------------------------------------------------
// Unit tests: crop, channels, dim, DIB pipeline
// ---------------------------------------------------------------------------

// Estas pruebas ejercitan el backend Win32 y sus DIB; las puras que ya no
// dependen de Win32 viven en `geometry`, `pixels` y `limits`.
#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn portable_signatures_do_not_mention_win32_types() {
        let _: fn(CaptureMode) -> Result<Option<Region>, String> = capture;
        let _: fn() -> Result<Option<Region>, String> = select_region;
        let _: fn(&'static str) = diag_mark_external;
    }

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

    // --- crop ---------------------------------------------------------------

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
    fn darken_dib_bits_darkens_color_in_place_and_sets_x() {
        let dib = Dib::new_blank(null_mut(), 1, 1).unwrap();
        unsafe {
            let p = dib.bits().cast::<u8>();
            *p = 100;
            *p.add(1) = 100;
            *p.add(2) = 100;
            *p.add(3) = 0;
        }
        unsafe { darken_dib_bits(dib.bits(), 1, 1) }.unwrap();
        let read = unsafe { std::slice::from_raw_parts(dib.bits().cast::<u8>(), 4) };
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

    // --- incremental invalidation + idempotent cancel ------------------------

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
        let pixels = unsafe { std::slice::from_raw_parts_mut(dib.bits().cast::<u8>(), len) };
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
            let pixels = unsafe { std::slice::from_raw_parts_mut(dib.bits().cast::<u8>(), len) };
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

    #[test]
    fn dimension_label_format() {
        assert_eq!(dimension_label(r(10, 10, 110, 60)), "100x50 px");
        assert_eq!(dimension_label(r(0, 0, 1, 1)), "1x1 px");
    }
}
