//! Overlay de selección de región: ventana, pintado incremental, WndProc y
//! bucle modal.
//!
//! Es la mitad Windows del antiguo `capture.rs`: todo lo que toca `HWND`,
//! `HDC` o el bucle de mensajes vive aquí. La sonda de diagnóstico forma parte
//! del overlay y se mueve con él.

use std::ffi::c_void;
use std::fs::File;
use std::io::Write;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, ClientToScreen, CreateFontW, CreateSolidBrush, DT_LEFT, DT_SINGLELINE,
    DT_TOP, DrawTextW, EndPaint, FW_NORMAL, FillRect, FrameRect, GdiFlush, GetDC,
    GetTextExtentPoint32W, HDC, HGDIOBJ, InvalidateRect, PAINTSTRUCT, ReleaseDC, SRCCOPY,
    SelectObject, SetBkMode, SetTextColor, SetWindowOrgEx, TRANSPARENT, UpdateWindow,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetFocus, ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE, VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_DBLCLKS, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GW_HWNDNEXT, GWLP_USERDATA, GetClientRect, GetCursor, GetForegroundWindow, GetMessageW,
    GetSystemMetrics, GetTopWindow, GetWindow, GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST,
    IDC_CROSS, IsIconic, IsWindowVisible, LoadCursorW, MSG, PostQuitMessage, RegisterClassExW,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOW,
    SWP_NOMOVE, SWP_NOSIZE, SetCursor, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, TranslateMessage, UnregisterClassW, WA_INACTIVE, WM_ACTIVATE, WM_CANCELMODE,
    WM_CAPTURECHANGED, WM_CLOSE, WM_CREATE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_ERASEBKGND, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_PAINT, WM_SETCURSOR, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::super::{
    Outcome, PointI, RectI, Region, capture_virtual_desktop, check_snapshot_size, cursor_pos,
    darken_dib_bits, dimension_label, drag_outcome, ensure_per_monitor_v2, monitor_rects,
    mousemove_invalidation, os_error, overlay_paint_budget, region_from_outcome, rgb,
    selection_rect_client, wide,
};
use super::auto_scroll::{Direction, ScrollDrive, ScrollPlan, edge_direction};
use super::gdi::{BorrowedGdiObj, BorrowedHdc, Dib, GDI_ERROR_SENTINEL, GdiObject, PaintBuffer};
use super::modes::{window_is_own_or_unknown_process, window_is_shell_class};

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

/// Freeze the virtual desktop and let the user drag a region.
///
/// See module docs for contract, DPI, features, cancellation and teardown.
pub fn select_region() -> Result<Option<Region>, String> {
    select_region_impl()
}

struct OverlayState {
    origin: PointI,
    width: u32,
    height: u32,
    original_dc: BorrowedHdc,
    dimmed_dc: BorrowedHdc,
    border_brush: BorrowedGdiObj,
    label_bg_brush: BorrowedGdiObj,
    font: BorrowedGdiObj,
    selecting: bool,
    anchor: PointI,  // screen coords
    current: PointI, // screen coords
    done: bool,
    outcome: Outcome,
    /// Bounds of the top-level window under the press point (screen coords).
    target: Option<RectI>,
    /// Scroll handoff requested by the gesture; read after the modal loop.
    scroll: Option<ScrollPlan>,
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

/// Rectángulo del overlay (coordenadas de cliente) llevado a pantalla.
fn screen_rect(rect: RectI, origin: PointI) -> RectI {
    RectI::new(
        rect.left.saturating_add(origin.x),
        rect.top.saturating_add(origin.y),
        rect.right.saturating_add(origin.x),
        rect.bottom.saturating_add(origin.y),
    )
}

/// Ventana de nivel superior bajo `point` en orden Z, saltando `exclude`
/// (el overlay), nuestro propio proceso y las ventanas del shell. Devuelve su
/// área de cliente en pantalla: el borde que activa el desplazamiento es el
/// del contenido, no el marco (una ventana maximizada lo extiende fuera del
/// monitor).
fn top_level_window_at(point: PointI, exclude: HWND) -> Option<RectI> {
    let mut candidate = unsafe { GetTopWindow(null_mut()) };
    while !candidate.is_null() {
        if candidate != exclude
            && unsafe { IsWindowVisible(candidate) } != 0
            && unsafe { IsIconic(candidate) } == 0
            && !window_is_own_or_unknown_process(candidate)
            && !window_is_shell_class(candidate)
        {
            let mut frame = RECT::default();
            let mut client = RECT::default();
            let mut origin = POINT { x: 0, y: 0 };
            if unsafe { GetWindowRect(candidate, &mut frame) } != 0
                && point.x >= frame.left
                && point.x < frame.right
                && point.y >= frame.top
                && point.y < frame.bottom
                && unsafe { GetClientRect(candidate, &mut client) } != 0
                && unsafe { ClientToScreen(candidate, &mut origin) } != 0
            {
                let rect = RectI::new(
                    origin.x,
                    origin.y,
                    origin.x.saturating_add(client.right - client.left),
                    origin.y.saturating_add(client.bottom - client.top),
                );
                if !rect.is_empty() {
                    return Some(rect);
                }
            }
        }
        candidate = unsafe { GetWindow(candidate, GW_HWNDNEXT) };
    }
    None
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
    // Aggregate budget: the two full-frame DIBs are already alive, so the back
    // buffer only gets what is left (never more than one frame).
    // SAFETY: `ctx_ptr` valid for the whole paint; reading the frame size is a
    // plain read and `ensure` only touches our own GDI handles, holding no
    // borrow across a callback.
    let budget = unsafe { overlay_paint_budget((*ctx_ptr).width, (*ctx_ptr).height) };
    let back_dc = unsafe { (*ctx_ptr).buffer.ensure(width, height, budget) };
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
    let dimmed_dc = unsafe { (*ctx_ptr).dimmed_dc.raw() };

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
    let original_dc = unsafe { (*ctx_ptr).original_dc.raw() };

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
        border_brush: unsafe { (*ctx_ptr).border_brush.raw() },
        label_bg_brush: unsafe { (*ctx_ptr).label_bg_brush.raw() },
        font: unsafe { (*ctx_ptr).font.raw() },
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
                (*ctx_ptr).target = top_level_window_at(p, hwnd);
                (*ctx_ptr).scroll = None;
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
                    // Borde inferior del destino: mismo gesto que Linux
                    // (arrastre hacia abajo que alcanza la franja inferior).
                    if let Some(target) = unsafe { (*ctx_ptr).target } {
                        let selection = selection_rect_client(anchor, p, origin, width, height);
                        let screen = screen_rect(selection, origin);
                        if !selection.is_empty()
                            && edge_direction(screen, anchor, p, target.top, target.bottom, false)
                                == Some(Direction::Down)
                        {
                            unsafe {
                                (*ctx_ptr).scroll = Some(ScrollPlan {
                                    drive: ScrollDrive::Edge,
                                    anchor,
                                    selection: screen,
                                    edge_top: target.top,
                                    edge_bottom: target.bottom,
                                });
                                (*ctx_ptr).selecting = false;
                                (*ctx_ptr).outcome = Outcome::Selected(selection);
                                (*ctx_ptr).done = true;
                            }
                            unsafe { diag_note_reason(ctx_ptr, "scroll-edge") };
                            release_capture_if_ours(hwnd);
                            return 0;
                        }
                    }
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) as u16 as i16) as i32;
            let selecting = unsafe { (*ctx_ptr).selecting };
            // La rueda hacia abajo inicia la extensión; hacia arriba solo
            // tiene sentido cuando ya se extendió y eso lo decide el bucle.
            if selecting && delta < 0 {
                let fallback = unsafe { (*ctx_ptr).current };
                let p = cursor_pos(fallback);
                let (anchor, origin, width, height, target) = unsafe {
                    (
                        (*ctx_ptr).anchor,
                        (*ctx_ptr).origin,
                        (*ctx_ptr).width,
                        (*ctx_ptr).height,
                        (*ctx_ptr).target,
                    )
                };
                let selection = selection_rect_client(anchor, p, origin, width, height);
                if !selection.is_empty() {
                    let screen = screen_rect(selection, origin);
                    let (edge_top, edge_bottom) =
                        target.map(|rect| (rect.top, rect.bottom)).unwrap_or((
                            origin.y,
                            origin
                                .y
                                .saturating_add(i32::try_from(height).unwrap_or(i32::MAX)),
                        ));
                    unsafe {
                        (*ctx_ptr).scroll = Some(ScrollPlan {
                            drive: ScrollDrive::Wheel,
                            anchor,
                            selection: screen,
                            edge_top,
                            edge_bottom,
                        });
                        (*ctx_ptr).current = p;
                        (*ctx_ptr).selecting = false;
                        (*ctx_ptr).outcome = Outcome::Selected(selection);
                        (*ctx_ptr).done = true;
                    }
                    unsafe { diag_note_reason(ctx_ptr, "scroll-wheel") };
                    release_capture_if_ours(hwnd);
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
            if key == u32::from(VK_RETURN) {
                // Confirmar sin soltar: misma salida que el up sobre una
                // selección no vacía (Linux también acepta Return).
                let selecting = unsafe { (*ctx_ptr).selecting };
                if selecting {
                    let fallback = unsafe { (*ctx_ptr).current };
                    let p = cursor_pos(fallback);
                    let (anchor, origin, width, height) = unsafe {
                        (
                            (*ctx_ptr).anchor,
                            (*ctx_ptr).origin,
                            (*ctx_ptr).width,
                            (*ctx_ptr).height,
                        )
                    };
                    let rect = selection_rect_client(anchor, p, origin, width, height);
                    if !rect.is_empty() {
                        unsafe {
                            (*ctx_ptr).current = p;
                            (*ctx_ptr).selecting = false;
                            (*ctx_ptr).outcome = Outcome::Selected(rect);
                            (*ctx_ptr).done = true;
                        }
                        unsafe { diag_note_reason(ctx_ptr, "enter") };
                        release_capture_if_ours(hwnd);
                        return 0;
                    }
                }
            }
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
    let dimmed_dib = Dib::new_blank(original_dib.dc(), width, height)?;
    let width_i32_checked = width_i32;
    let height_i32_checked = height_i32;
    let copy_ok = unsafe {
        BitBlt(
            dimmed_dib.dc(),
            0,
            0,
            width_i32_checked,
            height_i32_checked,
            original_dib.dc(),
            0,
            0,
            SRCCOPY,
        )
    };
    unsafe { GdiFlush() };
    if copy_ok == 0 {
        return Err(os_error("BitBlt dimmed copy failed"));
    }
    if dimmed_dib.bits().is_null() {
        return Err("dimmed: DIB bits null".to_string());
    }
    // SAFETY: `dimmed` exclusively owns `w*h*4`; no other thread / GDI op
    // accesses it; we darken B,G,R in place; X/alpha byte set opaque for GDI.
    // `?`: checked size; an undimmed overlay would be wrong, so fail instead.
    unsafe { darken_dib_bits(dimmed_dib.bits(), width, height)? };
    if let Some(d) = diag.as_mut() {
        d.mark("t_dim");
    }

    let border_brush = GdiObject::new(unsafe { CreateSolidBrush(rgb(255, 255, 255)) });
    if border_brush.raw().is_null() {
        return Err(os_error("CreateSolidBrush(border) failed"));
    }
    let label_bg_brush = GdiObject::new(unsafe { CreateSolidBrush(rgb(0, 0, 0)) });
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
    let font = GdiObject::new(font_raw);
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
        original_dc: BorrowedHdc::new(original_dib.dc()),
        dimmed_dc: BorrowedHdc::new(dimmed_dib.dc()),
        border_brush: BorrowedGdiObj::new(border_brush.raw()),
        label_bg_brush: BorrowedGdiObj::new(label_bg_brush.raw()),
        font: BorrowedGdiObj::new(font.raw()),
        selecting: false,
        anchor: PointI::new(origin.x, origin.y),
        current: PointI::new(origin.x, origin.y),
        done: false,
        outcome: Outcome::Pending,
        target: None,
        scroll: None,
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
    // The first full-frame paints are done. The modal loop only repaints the
    // small dirty regions of the selection, so keeping a full-frame back buffer
    // for the whole selection would be pure retention: free it now and let
    // `ensure` recreate a small one (with slack) on the next paint.
    // SAFETY: `ctx_ptr` is valid, no paint is in progress after the
    // synchronous `UpdateWindow` returned, and `release` only touches our own
    // GDI handles.
    unsafe { (*ctx_ptr).buffer.release() };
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
    let scroll = ctx_final.scroll;
    drop(ctx_final);

    if let Some(e) = hard_error {
        return Err(e);
    }

    // Painting is over: free the frozen dimmed frame before cropping so the
    // output RGBA does not coexist with it (peak at crop drops from 3 to 2
    // frames). `region_from_outcome` only reads the original DIB.
    drop(dimmed_dib);

    let result = region_from_outcome(outcome, &original_dib);
    if let Some(d) = diag.as_mut() {
        d.mark("t_crop");
    }
    // El gesto de desplazamiento continúa sobre la ventana real ya sin
    // overlay: se cose el contenido nuevo sobre el primer recorte.
    match (scroll, result) {
        (Some(plan), Ok(Some(first))) => super::auto_scroll::scroll_region(plan, first),
        (_, result) => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i32, y: i32) -> PointI {
        PointI::new(x, y)
    }

    fn r(l: i32, t: i32, r_: i32, b: i32) -> RectI {
        RectI::new(l, t, r_, b)
    }

    /// Overlay context with no Win32 resources (null GDI handles), like the
    /// real one before creation; used by the pure state tests.
    fn test_overlay_state() -> OverlayState {
        OverlayState {
            origin: p(0, 0),
            width: 10,
            height: 10,
            original_dc: BorrowedHdc::new(null_mut()),
            dimmed_dc: BorrowedHdc::new(null_mut()),
            border_brush: BorrowedGdiObj::new(null_mut()),
            label_bg_brush: BorrowedGdiObj::new(null_mut()),
            font: BorrowedGdiObj::new(null_mut()),
            selecting: false,
            anchor: p(0, 0),
            current: p(0, 0),
            done: false,
            outcome: Outcome::Pending,
            target: None,
            scroll: None,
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
    fn screen_rect_maps_the_selection_from_a_negative_virtual_origin() {
        assert_eq!(
            screen_rect(r(10, 20, 110, 220), p(-1920, -100)),
            r(-1910, -80, -1810, 120)
        );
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

    /// Paints into a memory DC with real DIBs: the dimmed frame outside, the
    /// original inside the selection, the border and the label band. No window.
    #[test]
    fn paint_composes_selection_and_label_into_a_memory_dc() {
        check_memory_paint(120, 80);
    }

    #[test]
    #[ignore = "sonda GDI 4K en proceso aislado, sin capturar el escritorio"]
    fn overlay_paint_peak_4k() {
        let before = crate::perf_bench::peak_working_set();
        check_memory_paint(3840, 2160);
        println!(
            "[memory] overlay before={before} peak={}",
            crate::perf_bench::peak_working_set()
        );
    }

    fn check_memory_paint(w: u32, h: u32) {
        let original = Dib::new_blank(null_mut(), w, h).expect("original");
        let dimmed = Dib::new_blank(null_mut(), w, h).expect("dimmed");
        let target = Dib::new_blank(null_mut(), w, h).expect("target");
        let fill = |dib: &Dib, px: [u8; 4]| {
            let len = (w as usize) * (h as usize) * 4;
            // SAFETY: each DIB owns exactly `w*h*4` writable bytes.
            let bytes = unsafe { std::slice::from_raw_parts_mut(dib.bits().cast::<u8>(), len) };
            for p in bytes.as_chunks_mut::<4>().0 {
                *p = px;
            }
        };
        fill(&original, [30, 20, 10, 0]);
        fill(&dimmed, [7, 6, 5, 0]);

        let border = GdiObject::new(unsafe { CreateSolidBrush(rgb(255, 255, 255)) });
        let label_bg = GdiObject::new(unsafe { CreateSolidBrush(rgb(0, 0, 0)) });
        let face = wide("Segoe UI");
        // SAFETY: `face` NUL-terminated; arguments match the production font.
        let font = GdiObject::new(unsafe {
            CreateFontW(
                -16,
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                1,
                0,
                0,
                0,
                0,
                face.as_ptr(),
            )
        });

        let mut ctx = OverlayState {
            origin: p(0, 0),
            width: w,
            height: h,
            original_dc: BorrowedHdc::new(original.dc()),
            dimmed_dc: BorrowedHdc::new(dimmed.dc()),
            border_brush: BorrowedGdiObj::new(border.raw()),
            label_bg_brush: BorrowedGdiObj::new(label_bg.raw()),
            font: BorrowedGdiObj::new(font.raw()),
            selecting: true,
            anchor: p(10, 40),
            current: p(30, 50),
            done: false,
            outcome: Outcome::Pending,
            target: None,
            scroll: None,
            nested_hotkeys_discarded: 0,
            buffer: PaintBuffer::empty(),
            diag: null_mut(),
        };
        // SAFETY: the target DC is a live `w×h` DIB; the context holds real GDI
        // objects for the call; `dirty` covers the whole client.
        assert!(unsafe { paint(target.dc(), &mut ctx, r(0, 0, w as i32, h as i32)) });

        unsafe { GdiFlush() };
        let at = |x: u32, y: u32| -> [u8; 4] {
            // SAFETY: `target` owns `w*h*4` readable bytes for its lifetime.
            let bytes = unsafe {
                std::slice::from_raw_parts(
                    target.bits().cast::<u8>(),
                    (w as usize) * (h as usize) * 4,
                )
            };
            let i = ((y as usize * w as usize) + x as usize) * 4;
            [bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]
        };
        // Outside the selection the frozen dimmed frame is copied verbatim.
        assert_eq!(at(0, 0), [7, 6, 5, 0]);
        // Inside it, the untouched original replaces the dimmed pixels.
        assert_eq!(at(20, 45), [30, 20, 10, 0]);
        // Border drawn with the white brush on the selection edge.
        assert_eq!(at(10, 40)[..3], [255, 255, 255]);
        // Label band above the top: black background, not the dimmed frame.
        assert_eq!(at(11, 20)[..3], [0, 0, 0]);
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
}
