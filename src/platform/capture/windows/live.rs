//! Captura con scroll en vivo sobre una ventana de Windows.
//!
//! ## Contrato
//!
//! [`live_capture`] es el backend Windows del contrato portable
//! `capture::live_capture`:
//!
//! - `Ok(Some(Region))`: el usuario soltó el botón izquierdo; la imagen es el
//!   resultado cosido.
//! - `Ok(None)`: el usuario canceló con `Esc`; no se entrega imagen.
//! - `Err(String)`: no hay una ventana objetivo válida, falló GDI o la entrada,
//!   o se superó el tope de memoria del stitcher.
//!
//! ## Interacción
//!
//! Mantener pulsado el botón izquierdo inicia la captura y soltarlo la termina.
//! La ventana objetivo se resuelve **al pulsar** (con el punto de pantalla que
//! trae el evento), no al lanzar el proceso: la misma ventana se usa para la
//! captura, para reenviar la rueda y para restaurar su delta inverso, de modo
//! que mover el ratón no cambia de receptor a mitad de sesión. La rueda se
//! reenvía con `WM_MOUSEWHEEL` / `WM_MOUSEHWHEEL` (coordenadas de pantalla) al
//! hijo bajo el cursor dentro del objetivo, o al objetivo si no hay hijo;
//! `Esc` cancela. Los hooks de bajo nivel (`WH_MOUSE_LL` / `WH_KEYBOARD_LL`)
//! ven los eventos sin depender del foco y se desinstalan por RAII en todos los
//! caminos; el clic inicial y la rueda se consumen para que la ventana objetivo
//! no reciba doble desplazamiento ni un clic fantasma. El hook queda activo en
//! el mismo evento de bajada, así un clic muy rápido no pierde su `up`.
//!
//! ## Detección del desplazamiento
//!
//! No se usan eventos para decidir qué se cosió: cada ~16 ms se captura el área
//! de cliente con `BitBlt` y se compara un hash del contenido con el frame
//! anterior. Un cambio de contenido alimenta el
//! [`FrameStitcher`](super::super::stitching::FrameStitcher) puro, que detecta el
//! solape por filas. Así también se cubren el autoscroll, el teclado o una
//! animación, no solo la rueda.
//!
//! ## Límites documentados
//!
//! - Solo se captura el área de cliente de la ventana raíz bajo el cursor, en
//!   píxeles físicos (PMv2). Ventanas minimizadas, protegidas, con DRM o
//!   contenido acelerado pueden salir en negro o no actualizarse: `BitBlt` solo
//!   ve lo que el compositor entrega.
//! - Cabeceras y pies fijos (toolbar, barra de estado) no se detectan: se cosen
//!   como contenido y pueden duplicarse. `StitchConfig` admite bandas sticky,
//!   pero el MVP no adivina sus alturas.
//! - El desplazamiento con lazy-load o animación suave puede romper el solape y
//!   producir un hueco (`Gap`); nunca se trunca en silencio.
//! - La restauración del scroll es best effort: se reenvía el delta inverso
//!   total, pero la app puede haber llegado a un extremo, animar el
//!   desplazamiento o ignorar mensajes sintéticos. No se garantiza volver a la
//!   posición exacta.
//! - El tope del stitcher (`DEFAULT_MAX_STITCH_BYTES`, 256 MiB) y el de un
//!   snapshot (128 MiB) se respetan con errores tipados, nunca con panics.
//! - Si la ventana se cierra o cambia de tamaño, la sesión termina de forma
//!   controlada y entrega lo cosido hasta ese momento (si hay algo).
//!
//! ## HUD
//!
//! Ventana propia topmost, `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` (y
//! `WS_EX_TRANSPARENT` para no interceptar el ratón). Muestra la altura cosida,
//! el número de tramos y las pistas. Nunca se activa ni aparece en la captura,
//! porque la captura es del DC de la ventana objetivo. Los textos van en
//! español: esta ruta de CLI no monta la infraestructura ES/EN de la UI.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, ClientToScreen, CreateFontW, DC_BRUSH, DeleteObject, EndPaint, FillRect,
    GdiFlush, GetDC, GetMonitorInfoW, GetStockObject, InvalidateRect, MONITOR_DEFAULTTONEAREST,
    MONITORINFO, MonitorFromWindow, ReleaseDC, SRCCOPY, SelectObject, SetBkMode, SetDCBrushColor,
    SetTextColor, TRANSPARENT, TextOutW,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GA_ROOT,
    GetAncestor, GetClientRect, GetCursorPos, HHOOK, HTTRANSPARENT, IsWindow, KBDLLHOOKSTRUCT, MSG,
    MSLLHOOKSTRUCT, PM_REMOVE, PeekMessageW, PostMessageW, RegisterClassExW, SW_SHOWNOACTIVATE,
    SetWindowsHookExW, ShowWindow, TranslateMessage, UnhookWindowsHookEx, UnregisterClassW,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_NCHITTEST, WM_PAINT, WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSEXW,
    WNDPROC, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    WindowFromPoint,
};

use super::super::stitching::{
    DEFAULT_MAX_STITCH_BYTES, Frame, FrameStitcher, PushOutcome, StitchConfig,
};
use super::super::{
    PointI, RectI, Region, check_snapshot_size, crop_dib_bgra_to_rgba, ensure_per_monitor_v2,
    os_error, rgb, wide,
};
use super::gdi::Dib;
use super::modes::{virtual_desktop_rect, window_is_own_or_unknown_process, window_is_shell_class};

/// Periodo de sondeo del contenido de la ventana objetivo.
const POLL_INTERVAL: Duration = Duration::from_millis(16);

// ---------------------------------------------------------------------------
// Máquina de estados pura
// ---------------------------------------------------------------------------

/// Evento de entrada que consume la sesión.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LiveEvent {
    /// Botón izquierdo pulsado, con el punto de pantalla del evento.
    ButtonDown { x: i32, y: i32 },
    /// Botón izquierdo soltado.
    ButtonUp,
    /// Rueda (vertical u horizontal) con su delta nativo.
    Wheel { delta: i32, horizontal: bool },
    /// `Esc` pulsado.
    Escape,
}

/// Acción que la sesión ejecuta para un evento.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LiveAction {
    /// Inicia la captura: resuelve el objetivo en el punto del evento, fija la
    /// geometría y toma el primer frame.
    Start { x: i32, y: i32 },
    /// Reenvía la rueda a la ventana objetivo.
    ForwardWheel { delta: i32, horizontal: bool },
    /// Termina y entrega la imagen.
    Finish,
    /// Cancela sin entregar imagen.
    Cancel,
    /// Nada que hacer.
    Ignore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    Active,
    Done,
}

/// Máquina de estados del gesto acordado: down inicia, wheel reenvía, `Esc`
/// cancela y up termina. Un segundo down no reinicia; lo que llega tras el
/// final se ignora.
#[derive(Clone, Copy, Debug)]
struct LiveMachine {
    phase: Phase,
}

impl LiveMachine {
    fn new() -> Self {
        Self { phase: Phase::Idle }
    }

    fn on_event(&mut self, event: LiveEvent) -> LiveAction {
        match (self.phase, event) {
            (Phase::Idle, LiveEvent::ButtonDown { x, y }) => {
                self.phase = Phase::Active;
                LiveAction::Start { x, y }
            }
            (Phase::Active, LiveEvent::ButtonDown { .. }) => LiveAction::Ignore,
            (Phase::Active, LiveEvent::Wheel { delta, horizontal }) => {
                LiveAction::ForwardWheel { delta, horizontal }
            }
            (Phase::Active, LiveEvent::Escape) => {
                self.phase = Phase::Done;
                LiveAction::Cancel
            }
            (Phase::Active, LiveEvent::ButtonUp) => {
                self.phase = Phase::Done;
                LiveAction::Finish
            }
            _ => LiveAction::Ignore,
        }
    }
}

// ---------------------------------------------------------------------------
// Entrada inyectable
// ---------------------------------------------------------------------------

/// Fuente de eventos de entrada: hooks reales en producción, guion en pruebas.
trait LiveInput {
    /// Siguiente evento disponible, o `None` si no hay ninguno ahora.
    fn next_event(&mut self) -> Option<LiveEvent>;
}

/// Entrada real: drena lo que los hooks de bajo nivel encolaron en este hilo.
struct HookInput;

impl LiveInput for HookInput {
    fn next_event(&mut self) -> Option<LiveEvent> {
        HOOK_EVENTS.with(|events| events.borrow_mut().pop_front())
    }
}

// ---------------------------------------------------------------------------
// HUD
// ---------------------------------------------------------------------------

/// Altura y tramos que muestra el HUD. No hay porcentaje: el alto final de una
/// página con scroll no se conoce hasta llegar al final.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HudModel {
    pub height: u32,
    pub frames: u32,
}

/// Textos del HUD (español; la ruta de CLI no monta la i18n de la UI).
pub(crate) fn hud_lines(model: HudModel) -> [String; 3] {
    [
        "Captura con scroll".to_string(),
        format!(
            "Alto cosido: {} px · {} tramo{}",
            model.height,
            model.frames,
            if model.frames == 1 { "" } else { "s" }
        ),
        "Rueda: desplazar · Esc: cancelar".to_string(),
    ]
}

thread_local! {
    static HUD_MODEL: RefCell<HudModel> = const { RefCell::new(HudModel { height: 0, frames: 0 }) };
}

const HUD_WIDTH: i32 = 320;
const HUD_HEIGHT: i32 = 86;
const HUD_MARGIN: i32 = 8;

/// Coloca el HUD fuera del objetivo si hay sitio (arriba, abajo, derecha,
/// izquierda) y, si no, dentro arriba a la derecha. Siempre queda dentro del
/// área de trabajo del monitor. Puro: lo prueba la suite sin crear ventanas.
pub(crate) fn hud_rect(client: RectI, work: RectI, width: i32, height: i32) -> RectI {
    let width = width.min(work.width()).max(1);
    let height = height.min(work.height()).max(1);
    let margin = i64::from(HUD_MARGIN);
    let (w, h) = (i64::from(width), i64::from(height));
    let candidates = [
        // Encima del objetivo.
        (i64::from(client.left), i64::from(client.top) - margin - h),
        // Debajo.
        (i64::from(client.left), i64::from(client.bottom) + margin),
        // A la derecha.
        (i64::from(client.right) + margin, i64::from(client.top)),
        // A la izquierda.
        (i64::from(client.left) - margin - w, i64::from(client.top)),
    ];
    for (x, y) in candidates {
        if x >= i64::from(work.left)
            && y >= i64::from(work.top)
            && x + w <= i64::from(work.right)
            && y + h <= i64::from(work.bottom)
        {
            return RectI::new(x as i32, y as i32, (x + w) as i32, (y + h) as i32);
        }
    }
    // Sin sitio fuera: dentro del objetivo, arriba a la derecha, sin salir del área de trabajo.
    let max_x = i64::from(work.right) - w;
    let max_y = i64::from(work.bottom) - h;
    let x = (i64::from(client.right) - w - margin).clamp(i64::from(work.left), max_x);
    let y = (i64::from(client.top) + margin).clamp(i64::from(work.top), max_y);
    RectI::new(x as i32, y as i32, (x + w) as i32, (y + h) as i32)
}

/// Registro de clase de ventana con `UnregisterClassW` en `Drop`.
struct WindowClass {
    name: Vec<u16>,
    instance: HINSTANCE,
}

impl WindowClass {
    fn register(prefix: &str, procedure: WNDPROC) -> Result<Self, String> {
        static CLASS_COUNTER: AtomicU32 = AtomicU32::new(0);
        // SAFETY: NULL module name returns this process's HMODULE; no invariants.
        let instance = unsafe { GetModuleHandleW(null()) };
        if instance.is_null() {
            return Err(os_error("GetModuleHandleW(NULL) failed"));
        }
        let id = CLASS_COUNTER.fetch_add(1, Ordering::Relaxed);
        let name = wide(&format!("{prefix}_{}_{}", std::process::id(), id));
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: procedure,
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            ..WNDCLASSEXW::default()
        };
        // SAFETY: `class` is fully initialized, `name` is NUL-terminated UTF-16
        // and alive for the call; `RegisterClassExW` copies the string.
        let atom = unsafe { RegisterClassExW(&class) };
        if atom == 0 {
            return Err(os_error("RegisterClassExW failed"));
        }
        Ok(Self { name, instance })
    }
}

impl Drop for WindowClass {
    fn drop(&mut self) {
        // SAFETY: `name` still owns NUL-terminated UTF-16; `instance` comes from
        // `GetModuleHandleW`. Best effort: only unregisters once its windows are gone.
        unsafe { UnregisterClassW(self.name.as_ptr(), self.instance) };
    }
}

fn monitor_work_area(hwnd: HWND) -> RectI {
    // SAFETY: `hwnd` is a live window; `MONITOR_DEFAULTTONEAREST` never returns NULL.
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    if !monitor.is_null() {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..MONITORINFO::default()
        };
        // SAFETY: `monitor` is a Win32 monitor handle; `cbSize` is correct; no
        // references cross the synchronous call.
        if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
            return RectI::new(
                info.rcWork.left,
                info.rcWork.top,
                info.rcWork.right,
                info.rcWork.bottom,
            );
        }
    }
    match virtual_desktop_rect() {
        Ok(rect) => RectI::new(
            rect.left,
            rect.top,
            rect.left.saturating_add(rect.width as i32),
            rect.top.saturating_add(rect.height as i32),
        ),
        // Último recurso: el propio objetivo (el HUD cae dentro de él).
        Err(_) => RectI::new(0, 0, HUD_WIDTH, HUD_HEIGHT),
    }
}

fn paint_hud(hwnd: HWND) {
    let mut paint = windows_sys::Win32::Graphics::Gdi::PAINTSTRUCT::default();
    // SAFETY: `BeginPaint` only on `WM_PAINT` for our own window; valid out-param.
    let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
    if hdc.is_null() {
        return;
    }
    let mut client = RECT::default();
    // SAFETY: `hwnd` is alive during `WM_PAINT`; `client` is a valid out-param.
    unsafe { GetClientRect(hwnd, &mut client) };
    // SAFETY: stock `DC_BRUSH` is shared and never deleted; `hdc` is our paint DC.
    let brush = unsafe { GetStockObject(DC_BRUSH) };
    // Fondo y barra de acento.
    unsafe {
        SetDCBrushColor(hdc, rgb(24, 24, 30));
        FillRect(
            hdc,
            &client,
            brush as windows_sys::Win32::Graphics::Gdi::HBRUSH,
        );
        let accent = RECT {
            left: 0,
            top: 0,
            right: client.right,
            bottom: 3,
        };
        SetDCBrushColor(hdc, rgb(59, 130, 246));
        FillRect(
            hdc,
            &accent,
            brush as windows_sys::Win32::Graphics::Gdi::HBRUSH,
        );
    }

    let model = HUD_MODEL.with(|model| *model.borrow());
    let lines = hud_lines(model);
    let face = wide("Segoe UI");
    // SAFETY: `face` is NUL-terminated UTF-16 alive for the call; a NULL font is checked.
    let font = unsafe { CreateFontW(-15, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, face.as_ptr()) };
    let old = if font.is_null() {
        null_mut()
    } else {
        // SAFETY: `hdc` is our paint DC and `font` a live GDI object.
        unsafe { SelectObject(hdc, font as windows_sys::Win32::Graphics::Gdi::HGDIOBJ) }
    };
    // SAFETY: drawing into our own paint DC with a valid font/color.
    unsafe {
        SetBkMode(hdc, TRANSPARENT as i32);
        for (index, line) in lines.iter().enumerate() {
            let text = wide(line);
            SetTextColor(
                hdc,
                if index == 0 {
                    rgb(236, 238, 245)
                } else {
                    rgb(180, 184, 196)
                },
            );
            TextOutW(
                hdc,
                14,
                12 + index as i32 * 22,
                text.as_ptr(),
                (text.len() - 1) as i32,
            );
        }
    }
    if !font.is_null() {
        // SAFETY: restore the original object before deleting ours.
        unsafe {
            SelectObject(hdc, old);
            DeleteObject(font as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
        }
    }
    // SAFETY: balanced with `BeginPaint`.
    unsafe { EndPaint(hwnd, &paint) };
}

unsafe extern "system" fn hud_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            paint_hud(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        // Deja pasar el ratón a la ventana de debajo.
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        // SAFETY: default handling for messages we do not own.
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

/// HUD de progreso: ventana topmost que nunca se activa.
struct Hud {
    hwnd: HWND,
    _class: WindowClass,
}

impl Hud {
    fn create(target: HWND, client: RectI) -> Result<Self, String> {
        let class = WindowClass::register("CapturadorScrollHud", Some(hud_wndproc))?;
        let rect = hud_rect(client, monitor_work_area(target), HUD_WIDTH, HUD_HEIGHT);
        let title = wide("Captura con scroll");
        // SAFETY: class is registered, strings are NUL-terminated and alive for
        // the call, no parent/menu, and the window is never activated.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                class.name.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                rect.left,
                rect.top,
                rect.width(),
                rect.height(),
                null_mut(),
                null_mut(),
                class.instance,
                null(),
            )
        };
        if hwnd.is_null() {
            return Err(os_error("CreateWindowExW(HUD) failed"));
        }
        // SAFETY: our window; `SW_SHOWNOACTIVATE` shows it without stealing focus
        // and no `SetForegroundWindow`/`SetFocus` is ever called.
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        Ok(Self {
            hwnd,
            _class: class,
        })
    }

    fn update(&self, height: u32, frames: u32) {
        HUD_MODEL.with(|model| *model.borrow_mut() = HudModel { height, frames });
        // SAFETY: our HUD window; erase = false because WM_PAINT repaints the full client.
        unsafe { InvalidateRect(self.hwnd, null(), 0) };
    }
}

impl Drop for Hud {
    fn drop(&mut self) {
        // SAFETY: our own window; the class is unregistered by the field drop after this.
        unsafe { DestroyWindow(self.hwnd) };
    }
}

// ---------------------------------------------------------------------------
// Hooks de bajo nivel
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HookMode {
    Disengaged,
    Engaged,
}

thread_local! {
    /// `Engaged` mientras la sesión está activa: el hook consume rueda, botón y `Esc`.
    static HOOK_MODE: Cell<HookMode> = const { Cell::new(HookMode::Disengaged) };
    /// Eventos encolados por los hooks para el bucle de sesión del mismo hilo.
    static HOOK_EVENTS: RefCell<VecDeque<LiveEvent>> = const { RefCell::new(VecDeque::new()) };
    /// `Esc` consumido: su key-up también se consume aunque la sesión ya terminara.
    static ESCAPE_CONSUMED: Cell<bool> = const { Cell::new(false) };
}

fn push_hook_event(event: LiveEvent) {
    HOOK_EVENTS.with(|events| {
        if let Ok(mut queue) = events.try_borrow_mut() {
            queue.push_back(event);
        }
    });
}

/// Hooks `WH_MOUSE_LL` + `WH_KEYBOARD_LL`; se desinstalan en `Drop`.
struct LowLevelHooks {
    mouse: HHOOK,
    keyboard: HHOOK,
}

impl LowLevelHooks {
    fn install() -> Result<Self, String> {
        // SAFETY: NULL module name returns this process's HMODULE; no invariants.
        let module = unsafe { GetModuleHandleW(null()) };
        if module.is_null() {
            return Err(os_error("GetModuleHandleW(NULL) failed"));
        }
        // SAFETY: both callbacks are our extern "system" functions, the module is
        // this process and dwThreadId = 0 installs a global low-level hook; the
        // returned handle is checked and later removed exactly once.
        let mouse = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), module, 0) };
        if mouse.is_null() {
            return Err(os_error("SetWindowsHookExW(WH_MOUSE_LL) failed"));
        }
        let keyboard =
            unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), module, 0) };
        if keyboard.is_null() {
            // SAFETY: the mouse hook was installed by us and is not shared.
            unsafe { UnhookWindowsHookEx(mouse) };
            return Err(os_error("SetWindowsHookExW(WH_KEYBOARD_LL) failed"));
        }
        Ok(Self { mouse, keyboard })
    }
}

impl Drop for LowLevelHooks {
    fn drop(&mut self) {
        // SAFETY: both hooks were installed by this thread and are removed once.
        unsafe {
            UnhookWindowsHookEx(self.mouse);
            UnhookWindowsHookEx(self.keyboard);
        }
    }
}

/// Acción del hook de ratón para un mensaje.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MouseHookAction {
    /// Deja pasar el evento a la ventana.
    Pass,
    /// Consume el evento y lo encola para la sesión.
    Consume(LiveEvent),
}

/// Modo del hook tras ver `message`.
///
/// El botón izquierdo abajo activa la sesión **en el acto**, sin esperar a que
/// el bucle procese el `down`: así un clic muy rápido no pierde su `up` (que ya
/// se consume y encola en vez de llegar a la ventana).
fn hook_mode_after(message: u32, mode: HookMode) -> HookMode {
    if message == WM_LBUTTONDOWN {
        HookMode::Engaged
    } else {
        mode
    }
}

/// Decide qué hacer con un mensaje del hook de ratón.
fn mouse_hook_action(
    message: u32,
    engaged: bool,
    point: (i32, i32),
    wheel_delta: i32,
) -> MouseHookAction {
    match message {
        // El clic que inicia (o un segundo clic) nunca llega a la app objetivo.
        WM_LBUTTONDOWN => MouseHookAction::Consume(LiveEvent::ButtonDown {
            x: point.0,
            y: point.1,
        }),
        WM_LBUTTONUP if engaged => MouseHookAction::Consume(LiveEvent::ButtonUp),
        WM_MOUSEWHEEL if engaged => MouseHookAction::Consume(LiveEvent::Wheel {
            delta: wheel_delta,
            horizontal: false,
        }),
        WM_MOUSEHWHEEL if engaged => MouseHookAction::Consume(LiveEvent::Wheel {
            delta: wheel_delta,
            horizontal: true,
        }),
        _ => MouseHookAction::Pass,
    }
}

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let message = wparam as u32;
        let mode = hook_mode_after(message, HOOK_MODE.with(Cell::get));
        HOOK_MODE.with(|current| current.set(mode));
        // SAFETY: for a low-level mouse hook Windows passes a valid MSLLHOOKSTRUCT.
        let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        let wheel_delta = ((info.mouseData >> 16) as u16 as i16) as i32;
        if let MouseHookAction::Consume(event) = mouse_hook_action(
            message,
            mode == HookMode::Engaged,
            (info.pt.x, info.pt.y),
            wheel_delta,
        ) {
            push_hook_event(event);
            return 1;
        }
    }
    // SAFETY: forwards the untouched event to the next hook in the chain.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn keyboard_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let message = wparam as u32;
        let is_key = matches!(message, WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP);
        if is_key {
            // SAFETY: for a low-level keyboard hook Windows passes a valid KBDLLHOOKSTRUCT.
            let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
            if info.vkCode == u32::from(VK_ESCAPE) {
                let down = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
                if down && HOOK_MODE.with(Cell::get) == HookMode::Engaged {
                    push_hook_event(LiveEvent::Escape);
                    ESCAPE_CONSUMED.with(|consumed| consumed.set(true));
                    return 1;
                }
                // El key-up del Esc ya consumido tampoco llega a la app, aunque
                // la sesión haya terminado entre medias.
                if !down && ESCAPE_CONSUMED.with(|consumed| consumed.replace(false)) {
                    return 1;
                }
            }
        }
    }
    // SAFETY: forwards the untouched event to the next hook in the chain.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

// ---------------------------------------------------------------------------
// Captura del área de cliente
// ---------------------------------------------------------------------------

/// `HDC` de cliente prestado; `ReleaseDC` en `Drop`.
struct ClientDc {
    hwnd: HWND,
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
}

impl Drop for ClientDc {
    fn drop(&mut self) {
        // SAFETY: `dc` came from `GetDC(self.hwnd)` on this thread and is released once.
        unsafe { ReleaseDC(self.hwnd, self.dc) };
    }
}

/// Rectángulo del área de cliente en coordenadas de pantalla (píxeles físicos).
fn client_screen_rect(hwnd: HWND) -> Result<RectI, String> {
    let mut client = RECT::default();
    // SAFETY: `hwnd` is a live window; `client` is a valid out-param.
    if unsafe { GetClientRect(hwnd, &mut client) } == 0 {
        return Err(os_error("GetClientRect de la ventana objetivo falló"));
    }
    let mut origin = POINT { x: 0, y: 0 };
    // SAFETY: `hwnd` is live; `origin` is a valid in/out point (0,0) in client space.
    if unsafe { ClientToScreen(hwnd, &mut origin) } == 0 {
        return Err(os_error("ClientToScreen de la ventana objetivo falló"));
    }
    let right = i64::from(origin.x) + i64::from(client.right - client.left);
    let bottom = i64::from(origin.y) + i64::from(client.bottom - client.top);
    let right = i32::try_from(right)
        .map_err(|_| "El área de cliente de la ventana objetivo desborda i32".to_string())?;
    let bottom = i32::try_from(bottom)
        .map_err(|_| "El área de cliente de la ventana objetivo desborda i32".to_string())?;
    let rect = RectI::new(origin.x, origin.y, right, bottom);
    if rect.is_empty() {
        return Err("La ventana objetivo no tiene área de cliente visible.".to_string());
    }
    Ok(rect)
}

/// Copia el área de cliente con `BitBlt` y la convierte a RGBA opaco top-down.
fn capture_client_rgba(hwnd: HWND, width: u32, height: u32) -> Result<Vec<u8>, String> {
    let width_i32 = i32::try_from(width).map_err(|_| "ancho de ventana > i32::MAX")?;
    let height_i32 = i32::try_from(height).map_err(|_| "alto de ventana > i32::MAX")?;
    check_snapshot_size(width, height)?;
    // SAFETY: `hwnd` is live; `GetDC` returns the client DC or NULL (checked) and
    // is released by `source`'s Drop. No reference outlives the call.
    let raw = unsafe { GetDC(hwnd) };
    if raw.is_null() {
        return Err(os_error("GetDC de la ventana objetivo falló"));
    }
    let source = ClientDc { hwnd, dc: raw };
    let dib = Dib::new_blank(source.dc, width, height)?;
    // SAFETY: `dib` owns a width×height top-down DIB; `source.dc` is the window
    // client DC; no scaling; the return value is checked and `GdiFlush` runs
    // before the bits are read.
    let ok = unsafe {
        BitBlt(
            dib.dc(),
            0,
            0,
            width_i32,
            height_i32,
            source.dc,
            0,
            0,
            SRCCOPY,
        )
    };
    unsafe { GdiFlush() };
    if ok == 0 {
        return Err(os_error("BitBlt de la ventana objetivo falló"));
    }
    crop_dib_bgra_to_rgba(&dib, RectI::new(0, 0, width_i32, height_i32))
}

/// FNV-1a de 64 bits: detecta cambios de contenido sin retener el frame anterior.
fn frame_hash(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

// ---------------------------------------------------------------------------
// Reenvío de la rueda y restauración
// ---------------------------------------------------------------------------

// La rueda y su restauración se envían siempre a la misma ventana, fijada al
// pulsar: el hijo bajo el cursor dentro del objetivo (o el objetivo si no hay
// hijo). Mover el ratón durante la sesión no cambia el receptor, así el delta
// acumulado y su inverso se aplican a una sola ventana.

/// Reenvía un giro de rueda a `target` con coordenadas de pantalla.
fn post_wheel(target: HWND, delta: i32, horizontal: bool) -> Result<(), String> {
    if target.is_null() || unsafe { IsWindow(target) } == 0 {
        return Err("La ventana objetivo ya no existe; no se pudo reenviar la rueda.".to_string());
    }
    let mut point = POINT::default();
    // SAFETY: `point` is a valid out-param.
    if unsafe { GetCursorPos(&mut point) } == 0 {
        return Err(os_error("GetCursorPos falló al reenviar la rueda"));
    }
    let lparam: LPARAM = (((u32::from(point.y as u16)) << 16) | u32::from(point.x as u16)) as isize;
    let wparam: WPARAM = ((delta as u32 & 0xFFFF) << 16) as usize;
    let message = if horizontal {
        WM_MOUSEHWHEEL
    } else {
        WM_MOUSEWHEEL
    };
    // SAFETY: `target` was checked alive; `PostMessageW` copies scalars only and
    // does not block on the target's message loop.
    if unsafe { PostMessageW(target, message, wparam, lparam) } == 0 {
        return Err(os_error("PostMessageW de la rueda falló"));
    }
    Ok(())
}

/// Restaura el scroll reenviando el delta inverso al soltar o cancelar.
///
/// Best effort: la app puede haber llegado a un extremo (el clamp pierde
/// delta), animar el desplazamiento o ignorar mensajes sintéticos.
struct ScrollRestore {
    target: HWND,
    vertical: i32,
    horizontal: i32,
}

impl ScrollRestore {
    fn new() -> Self {
        Self {
            target: null_mut(),
            vertical: 0,
            horizontal: 0,
        }
    }

    /// Fija la única ventana que recibe la rueda y su restauración.
    fn begin(&mut self, target: HWND) {
        self.target = target;
    }

    fn record(&mut self, delta: i32, horizontal: bool) {
        if horizontal {
            self.horizontal = self.horizontal.saturating_add(delta);
        } else {
            self.vertical = self.vertical.saturating_add(delta);
        }
    }
}

impl Drop for ScrollRestore {
    fn drop(&mut self) {
        if self.target.is_null() {
            return;
        }
        if self.vertical != 0 {
            let _ = post_wheel(self.target, self.vertical.saturating_neg(), false);
        }
        if self.horizontal != 0 {
            let _ = post_wheel(self.target, self.horizontal.saturating_neg(), true);
        }
    }
}

// ---------------------------------------------------------------------------
// Sesión
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct SessionConfig {
    poll_interval: Duration,
    /// Tope de tiempo: lo fija la prueba; producción no lo tiene.
    deadline: Option<Instant>,
    /// Crea el HUD real; las pruebas puras lo desactivan.
    hud: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StopReason {
    Released,
    Cancelled,
    WindowClosed,
    WindowResized,
}

fn pump_messages() {
    let mut message = MSG::default();
    // SAFETY: `message` is a valid out-param; this thread owns the hooks and
    // windows pumped here. `PeekMessageW` also dispatches pending low-level hook
    // callbacks, which only enqueue events.
    while unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
        // SAFETY: `message` was filled by `PeekMessageW`.
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// Estado de una sesión ya iniciada.
struct CaptureState {
    /// Ventana raíz cuya área de cliente se captura (fijada al pulsar).
    target: HWND,
    /// Ventana que recibe la rueda y su restauración (fijada al pulsar).
    wheel_target: HWND,
    width: u32,
    height: u32,
    stitcher: FrameStitcher,
    previous_hash: u64,
    frames: u32,
}

/// Bucle de la sesión: bombea mensajes, sondea el contenido y consume eventos.
///
/// La ventana objetivo no se conoce hasta el `down`: se resuelve con
/// [`TargetSource`] en el punto de pantalla de ese evento y se conserva para
/// toda la sesión (captura, rueda y restauración).
fn run_session(
    targets: &mut dyn TargetSource,
    input: &mut dyn LiveInput,
    config: SessionConfig,
) -> Result<Option<Region>, String> {
    let mut machine = LiveMachine::new();
    let mut capture: Option<CaptureState> = None;
    let mut hud: Option<Hud> = None;
    let mut restore = ScrollRestore::new();
    let mut stop: Option<StopReason> = None;

    while stop.is_none() {
        pump_messages();

        if let Some(state) = capture.as_mut() {
            if unsafe { IsWindow(state.target) } == 0 {
                stop = Some(StopReason::WindowClosed);
            } else {
                match client_screen_rect(state.target) {
                    Ok(client)
                        if (client.width_u32(), client.height_u32())
                            != (state.width, state.height) =>
                    {
                        stop = Some(StopReason::WindowResized);
                    }
                    Ok(_) => match capture_client_rgba(state.target, state.width, state.height) {
                        Ok(rgba) => {
                            let hash = frame_hash(&rgba);
                            if state.previous_hash != hash {
                                let frame = Frame::new(state.width, state.height, rgba)
                                    .map_err(|error| format!("Frame inválido: {error}"))?;
                                match state.stitcher.push(&frame) {
                                    Ok(PushOutcome::Appended { .. }) => {
                                        state.frames = state.frames.saturating_add(1);
                                        if let Some(hud) = hud.as_ref() {
                                            hud.update(state.stitcher.height(), state.frames);
                                        }
                                    }
                                    Ok(PushOutcome::Duplicate) => {}
                                    Err(error) => {
                                        return Err(format!("No se pudo coser el frame: {error}"));
                                    }
                                }
                                state.previous_hash = hash;
                            }
                        }
                        Err(error) => {
                            if unsafe { IsWindow(state.target) } == 0 {
                                stop = Some(StopReason::WindowClosed);
                            } else {
                                return Err(error);
                            }
                        }
                    },
                    Err(error) => {
                        if unsafe { IsWindow(state.target) } == 0 {
                            stop = Some(StopReason::WindowClosed);
                        } else {
                            return Err(error);
                        }
                    }
                }
            }
        }

        if stop.is_none() {
            // Un evento por iteración: entre dos eventos se bombean mensajes y se
            // sondea el contenido, así el reenvío de la rueda se cose antes del
            // siguiente evento (también con entrada inyectada en pruebas).
            if let Some(event) = input.next_event() {
                match machine.on_event(event) {
                    LiveAction::Start { x, y } => {
                        // El objetivo se elige aquí, en el down, no al lanzar.
                        let press = targets.under_cursor(PointI::new(x, y))?;
                        let client = client_screen_rect(press.root)?;
                        let (width, height) = (client.width_u32(), client.height_u32());
                        let rgba = capture_client_rgba(press.root, width, height)?;
                        let mut stitcher = FrameStitcher::new(StitchConfig {
                            max_bytes: DEFAULT_MAX_STITCH_BYTES,
                            ..StitchConfig::default()
                        });
                        let first = Frame::new(width, height, rgba.clone())
                            .map_err(|error| format!("Frame inválido: {error}"))?;
                        stitcher
                            .push(&first)
                            .map_err(|error| format!("No se pudo coser el frame: {error}"))?;
                        restore.begin(press.wheel);
                        capture = Some(CaptureState {
                            target: press.root,
                            wheel_target: press.wheel,
                            width,
                            height,
                            stitcher,
                            previous_hash: frame_hash(&rgba),
                            frames: 1,
                        });
                        if config.hud {
                            hud = Some(Hud::create(press.root, client)?);
                        }
                        if let Some(hud) = hud.as_ref() {
                            hud.update(height, 1);
                        }
                    }
                    LiveAction::ForwardWheel { delta, horizontal } => {
                        if let Some(state) = capture.as_ref() {
                            post_wheel(state.wheel_target, delta, horizontal)?;
                            restore.record(delta, horizontal);
                        }
                    }
                    LiveAction::Finish => {
                        stop = Some(StopReason::Released);
                        break;
                    }
                    LiveAction::Cancel => {
                        stop = Some(StopReason::Cancelled);
                        break;
                    }
                    LiveAction::Ignore => {}
                }
            }
        }

        if let Some(deadline) = config.deadline
            && Instant::now() >= deadline
        {
            return Err(
                "La sesión de captura con scroll superó el tiempo máximo de prueba.".into(),
            );
        }
        std::thread::sleep(config.poll_interval);
    }

    HOOK_MODE.with(|mode| mode.set(HookMode::Disengaged));

    match stop {
        Some(StopReason::Cancelled) => Ok(None),
        Some(StopReason::Released | StopReason::WindowClosed | StopReason::WindowResized) => {
            match capture {
                Some(state) => {
                    let image = state.stitcher.finish();
                    if image.height == 0 {
                        Err("La captura con scroll terminó sin contenido.".to_string())
                    } else {
                        Ok(Some(Region {
                            width: image.width,
                            height: image.height,
                            rgba: image.rgba,
                        }))
                    }
                }
                None => Err("La captura con scroll terminó antes de empezar.".to_string()),
            }
        }
        None => Err("La captura con scroll terminó de forma inesperada.".to_string()),
    }
}
/// Ventana objetivo fijada al pulsar el botón izquierdo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PressTarget {
    /// Ventana raíz capturada (su área de cliente).
    root: HWND,
    /// Ventana que recibe la rueda: el hijo bajo el cursor dentro de `root`,
    /// o `root` si no hay hijo.
    wheel: HWND,
}

/// Fuente de la ventana bajo el cursor: Win32 en producción, inyectable en pruebas.
trait TargetSource {
    /// Resuelve el objetivo en el punto de pantalla del evento de bajada.
    fn under_cursor(&mut self, point: PointI) -> Result<PressTarget, String>;
}

/// Producción: `WindowFromPoint` en el punto exacto del evento de bajada.
struct CursorTargets;

impl TargetSource for CursorTargets {
    fn under_cursor(&mut self, point: PointI) -> Result<PressTarget, String> {
        let point = POINT {
            x: point.x,
            y: point.y,
        };
        // SAFETY: any screen coordinate is accepted.
        let hwnd = unsafe { WindowFromPoint(point) };
        if hwnd.is_null() {
            return Err("No hay ninguna ventana bajo el cursor.".to_string());
        }
        // SAFETY: `hwnd` comes from Win32; `GA_ROOT` returns the top-level ancestor.
        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        let root = if root.is_null() { hwnd } else { root };
        if unsafe { IsWindow(root) } == 0 {
            return Err("La ventana bajo el cursor ya no existe.".to_string());
        }
        if window_is_shell_class(root) {
            return Err(
                "La ventana bajo el cursor es el escritorio o la barra de tareas; usa el modo Escritorio."
                    .to_string(),
            );
        }
        if window_is_own_or_unknown_process(root) {
            return Err(
                "La ventana bajo el cursor pertenece a Capturador; elige otra aplicación."
                    .to_string(),
            );
        }
        Ok(PressTarget { root, wheel: hwnd })
    }
}

/// Captura con scroll en vivo de la ventana bajo el cursor.
///
/// Mantén pulsado el botón izquierdo, desplaza con la rueda y suelta para
/// terminar; `Esc` cancela. Devuelve `Ok(None)` solo al cancelar.
pub fn live_capture() -> Result<Option<Region>, String> {
    ensure_per_monitor_v2()?;
    let _hooks = LowLevelHooks::install()?;
    let mut targets = CursorTargets;
    let mut input = HookInput;
    let config = SessionConfig {
        poll_interval: POLL_INTERVAL,
        deadline: None,
        hud: true,
    };
    let result = run_session(&mut targets, &mut input, config);
    // También en los caminos de error: el hook deja de consumir entrada.
    HOOK_MODE.with(|mode| mode.set(HookMode::Disengaged));
    result
}
// ---------------------------------------------------------------------------
// Pruebas: máquina de estados, HUD puro e integración con una ventana propia
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::rc::Rc;
    use windows_sys::Win32::Graphics::Gdi::UpdateWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWLP_USERDATA, GetWindowLongPtrW, SetWindowLongPtrW,
    };

    fn down() -> LiveEvent {
        LiveEvent::ButtonDown { x: 0, y: 0 }
    }

    fn wheel(delta: i32) -> LiveEvent {
        LiveEvent::Wheel {
            delta,
            horizontal: false,
        }
    }

    // --- máquina de estados -------------------------------------------------

    #[test]
    fn machine_maps_down_wheel_escape_and_up() {
        let mut machine = LiveMachine::new();
        // Sin sesión activa, todo salvo el botón izquierdo se ignora.
        assert_eq!(machine.on_event(wheel(120)), LiveAction::Ignore);
        assert_eq!(machine.on_event(LiveEvent::Escape), LiveAction::Ignore);
        assert_eq!(machine.on_event(LiveEvent::ButtonUp), LiveAction::Ignore);
        // Down inicia en su punto; la rueda se reenvía con su delta y eje.
        assert_eq!(
            machine.on_event(LiveEvent::ButtonDown { x: 10, y: 20 }),
            LiveAction::Start { x: 10, y: 20 }
        );
        assert_eq!(
            machine.on_event(wheel(-120)),
            LiveAction::ForwardWheel {
                delta: -120,
                horizontal: false
            }
        );
        assert_eq!(
            machine.on_event(LiveEvent::Wheel {
                delta: 60,
                horizontal: true
            }),
            LiveAction::ForwardWheel {
                delta: 60,
                horizontal: true
            }
        );
        // Up termina y lo posterior se ignora.
        assert_eq!(machine.on_event(LiveEvent::ButtonUp), LiveAction::Finish);
        assert_eq!(machine.on_event(wheel(120)), LiveAction::Ignore);
    }

    #[test]
    fn machine_escape_cancels_only_while_active_and_a_second_down_does_not_restart() {
        let mut machine = LiveMachine::new();
        assert_eq!(machine.on_event(down()), LiveAction::Start { x: 0, y: 0 });
        assert_eq!(machine.on_event(down()), LiveAction::Ignore);
        assert_eq!(machine.on_event(LiveEvent::Escape), LiveAction::Cancel);
        assert_eq!(machine.on_event(LiveEvent::ButtonUp), LiveAction::Ignore);
        assert_eq!(machine.on_event(down()), LiveAction::Ignore);
    }

    // --- hook de ratón: carrera del clic rápido ------------------------------

    #[test]
    fn a_quick_up_is_consumed_even_before_the_session_processes_the_down() {
        // El down activa el hook en el acto, no cuando el bucle lo procese...
        let mode = hook_mode_after(WM_LBUTTONDOWN, HookMode::Disengaged);
        assert_eq!(mode, HookMode::Engaged);
        // ...por eso el up inmediato se consume y encola en vez de perderse.
        assert_eq!(
            mouse_hook_action(WM_LBUTTONUP, mode == HookMode::Engaged, (0, 0), 0),
            MouseHookAction::Consume(LiveEvent::ButtonUp)
        );
        // Un up suelto, sin down previo, no se toca.
        assert_eq!(
            mouse_hook_action(WM_LBUTTONUP, false, (0, 0), 0),
            MouseHookAction::Pass
        );
        // La rueda tampoco se consume antes de que exista una sesión.
        assert_eq!(
            mouse_hook_action(WM_MOUSEWHEEL, false, (0, 0), 120),
            MouseHookAction::Pass
        );
    }

    // --- HUD puro -----------------------------------------------------------

    #[test]
    fn hud_lines_report_height_frames_and_the_gesture_hints() {
        let lines = hud_lines(HudModel {
            height: 640,
            frames: 3,
        });
        assert_eq!(lines[0], "Captura con scroll");
        assert!(lines[1].contains("640 px"), "{}", lines[1]);
        assert!(lines[1].contains("3 tramos"), "{}", lines[1]);
        assert!(lines[2].contains("Rueda: desplazar"), "{}", lines[2]);
        assert!(lines[2].contains("Esc: cancelar"), "{}", lines[2]);
        // Singular explícito para el primer tramo.
        assert!(
            hud_lines(HudModel {
                height: 1,
                frames: 1
            })[1]
                .contains("1 tramo")
        );
    }

    #[test]
    fn hud_rect_prefers_outside_the_target_and_clamps_to_the_work_area() {
        let work = RectI::new(0, 0, 1920, 1080);
        let client = RectI::new(400, 300, 1200, 900);
        // Encima del objetivo.
        assert_eq!(
            hud_rect(client, work, HUD_WIDTH, HUD_HEIGHT),
            RectI::new(400, 300 - 8 - HUD_HEIGHT, 400 + HUD_WIDTH, 300 - 8)
        );
        // Sin sitio fuera (objetivo maximizado): dentro, arriba a la derecha.
        let full = RectI::new(0, 0, 1920, 1080);
        assert_eq!(
            hud_rect(full, work, HUD_WIDTH, HUD_HEIGHT),
            RectI::new(1920 - HUD_WIDTH - 8, 8, 1920 - 8, 8 + HUD_HEIGHT)
        );
        // Un monitor más pequeño que el HUD no genera un rectángulo inválido.
        let tiny = RectI::new(0, 0, 100, 50);
        let rect = hud_rect(tiny, tiny, HUD_WIDTH, HUD_HEIGHT);
        assert!(rect.width() >= 1 && rect.height() >= 1);
        assert!(rect.left >= 0 && rect.top >= 0);
    }

    // --- ventana de prueba con contenido desplazable determinista -------------

    const TEST_WIDTH: i32 = 120;
    const TEST_HEIGHT: i32 = 96;
    const ROW_HEIGHT: i32 = 8;
    const CONTENT_ROWS: u32 = 40;
    /// Filas visibles en la ventana de prueba.
    const VISIBLE_ROWS: u32 = TEST_HEIGHT as u32 / ROW_HEIGHT as u32;
    /// Filas que avanza cada muesca de rueda (120) en la ventana de prueba.
    const WHEEL_ROWS: i32 = 4;
    const MAX_SCROLL: i32 = (CONTENT_ROWS as i32 - VISIBLE_ROWS as i32) * ROW_HEIGHT;

    /// Color por fila de contenido y etiqueta de ventana: la fila es única dentro
    /// de una ventana y la etiqueta distingue una ventana de otra.
    fn row_color(tag: u8, row: u32) -> (u8, u8, u8) {
        let row = row as u8;
        (
            row,
            row.wrapping_mul(7).wrapping_add(tag),
            row.wrapping_mul(13).wrapping_add(tag.wrapping_mul(3)),
        )
    }

    /// Filas `first_row..first_row + rows` en RGBA opaco, a lo ancho de la ventana.
    fn expected_content(tag: u8, first_row: u32, rows: u32) -> Vec<u8> {
        let mut rgba =
            Vec::with_capacity(TEST_WIDTH as usize * rows as usize * ROW_HEIGHT as usize * 4);
        for row in first_row..first_row + rows {
            let (r, g, b) = row_color(tag, row);
            for _ in 0..(TEST_WIDTH * ROW_HEIGHT) {
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        rgba
    }

    #[derive(Debug)]
    struct TestWindowState {
        scroll: i32,
        tag: u8,
    }

    unsafe extern "system" fn test_wndproc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_MOUSEWHEEL => {
                // SAFETY: GWLP_USERDATA points to the Box owned by TestWindow for
                // the whole window lifetime; checked before dereferencing.
                let state =
                    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut TestWindowState;
                if !state.is_null() {
                    // SAFETY: non-null and alive as explained above.
                    let state = unsafe { &mut *state };
                    let delta = ((wparam >> 16) as u16 as i16) as i32;
                    state.scroll =
                        (state.scroll - delta / 120 * WHEEL_ROWS * ROW_HEIGHT).clamp(0, MAX_SCROLL);
                    // Repinta ya: la captura siguiente debe ver el contenido nuevo.
                    unsafe {
                        InvalidateRect(hwnd, null(), 0);
                        UpdateWindow(hwnd);
                    }
                }
                0
            }
            WM_PAINT => {
                paint_test_content(hwnd);
                0
            }
            WM_ERASEBKGND => 1,
            // SAFETY: default handling for the rest.
            _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        }
    }

    fn paint_test_content(hwnd: HWND) {
        let mut paint = windows_sys::Win32::Graphics::Gdi::PAINTSTRUCT::default();
        // SAFETY: WM_PAINT for our own window; valid out-param.
        let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
        if hdc.is_null() {
            return;
        }
        // SAFETY: same userdata invariant as the wheel handler.
        let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const TestWindowState;
        let (scroll, tag) = if state.is_null() {
            (0, 0)
        } else {
            // SAFETY: non-null and alive.
            unsafe { ((*state).scroll, (*state).tag) }
        };
        let first_row = (scroll / ROW_HEIGHT) as u32;
        // SAFETY: stock DC_BRUSH is shared and never deleted; hdc is our paint DC.
        let brush = unsafe { GetStockObject(DC_BRUSH) };
        for index in 0..VISIBLE_ROWS {
            let (r, g, b) = row_color(tag, first_row + index);
            let rect = RECT {
                left: 0,
                top: index as i32 * ROW_HEIGHT,
                right: TEST_WIDTH,
                bottom: (index as i32 + 1) * ROW_HEIGHT,
            };
            // SAFETY: drawing into our paint DC with a stock brush.
            unsafe {
                SetDCBrushColor(hdc, rgb(r, g, b));
                FillRect(
                    hdc,
                    &rect,
                    brush as windows_sys::Win32::Graphics::Gdi::HBRUSH,
                );
            }
        }
        // SAFETY: balanced with BeginPaint.
        unsafe { EndPaint(hwnd, &paint) };
    }

    /// Ventana real propia con contenido desplazable determinista.
    struct TestWindow {
        hwnd: HWND,
        state: Box<TestWindowState>,
        _class: WindowClass,
    }

    impl TestWindow {
        fn create(tag: u8, x: i32) -> Result<Self, String> {
            let class = WindowClass::register("CapturadorScrollTest", Some(test_wndproc))?;
            let mut state = Box::new(TestWindowState { scroll: 0, tag });
            let title = wide("Captura con scroll - ventana de prueba");
            // SAFETY: class registered; strings alive for the call; no parent/menu.
            // Without WS_VISIBLE so no WM_PAINT runs before the state pointer is set.
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    class.name.as_ptr(),
                    title.as_ptr(),
                    WS_POPUP,
                    x,
                    120,
                    TEST_WIDTH,
                    TEST_HEIGHT,
                    null_mut(),
                    null_mut(),
                    class.instance,
                    null(),
                )
            };
            if hwnd.is_null() {
                return Err(os_error("CreateWindowExW(ventana de prueba) failed"));
            }
            // SAFETY: hwnd is alive; the Box outlives it (destroyed in Drop first).
            unsafe {
                SetWindowLongPtrW(
                    hwnd,
                    GWLP_USERDATA,
                    (&mut *state) as *mut TestWindowState as isize,
                )
            };
            // SAFETY: our window; show without activating and paint the first frame.
            unsafe {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                UpdateWindow(hwnd);
            }
            Ok(Self {
                hwnd,
                state,
                _class: class,
            })
        }

        fn tag(&self) -> u8 {
            self.state.tag
        }

        fn scroll(&self) -> i32 {
            self.state.scroll
        }
    }

    impl Drop for TestWindow {
        fn drop(&mut self) {
            // SAFETY: our window; the state Box stays alive until after this Drop.
            unsafe { DestroyWindow(self.hwnd) };
        }
    }

    // --- entrada y objetivo inyectables --------------------------------------

    struct ScriptStep {
        before: Option<Box<dyn FnOnce()>>,
        event: LiveEvent,
    }

    /// Entrada enlatada; cada paso puede ejecutar una acción antes del evento
    /// (p. ej. mover el cursor simulado justo antes del down).
    struct ScriptedInput {
        steps: VecDeque<ScriptStep>,
    }

    impl ScriptedInput {
        fn new(events: impl IntoIterator<Item = LiveEvent>) -> Self {
            Self::with_steps(events.into_iter().map(|event| (None, event)))
        }

        fn with_steps(
            steps: impl IntoIterator<Item = (Option<Box<dyn FnOnce()>>, LiveEvent)>,
        ) -> Self {
            Self {
                steps: steps
                    .into_iter()
                    .map(|(before, event)| ScriptStep { before, event })
                    .collect(),
            }
        }
    }

    impl LiveInput for ScriptedInput {
        fn next_event(&mut self) -> Option<LiveEvent> {
            let step = self.steps.pop_front()?;
            if let Some(before) = step.before {
                before();
            }
            Some(step.event)
        }
    }

    /// Objetivo inyectado: la ventana «bajo el cursor» es mutable desde la prueba.
    struct TestTargets {
        cursor: Rc<Cell<HWND>>,
    }

    impl TestTargets {
        fn new(cursor: Rc<Cell<HWND>>) -> Self {
            Self { cursor }
        }
    }

    impl TargetSource for TestTargets {
        fn under_cursor(&mut self, _point: PointI) -> Result<PressTarget, String> {
            let hwnd = self.cursor.get();
            if hwnd.is_null() {
                return Err("sin ventana inyectada".to_string());
            }
            Ok(PressTarget {
                root: hwnd,
                wheel: hwnd,
            })
        }
    }

    fn test_config() -> SessionConfig {
        SessionConfig {
            poll_interval: Duration::from_millis(2),
            deadline: Some(Instant::now() + Duration::from_secs(10)),
            hud: false,
        }
    }

    fn unique_directory(prefix: &str) -> PathBuf {
        static SERIAL: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!(
            "{prefix}-{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ))
    }

    // --- integración -------------------------------------------------------

    #[test]
    fn live_session_stitches_scrolled_frames_into_the_full_content() {
        let window = TestWindow::create(3, 120).expect("ventana de prueba");
        let mut targets = TestTargets::new(Rc::new(Cell::new(window.hwnd)));
        let mut events = vec![down()];
        for _ in 0..9 {
            events.push(wheel(-120));
        }
        events.push(LiveEvent::ButtonUp);
        let mut input = ScriptedInput::new(events);
        let result =
            run_session(&mut targets, &mut input, test_config()).expect("sesión sin error");
        let region = result.expect("soltar entrega imagen, no cancelación");

        assert_eq!(region.width, TEST_WIDTH as u32);
        // La imagen completa (40 filas) demuestra que no faltan ni sobran filas:
        // una fila duplicada daría 41+ y una perdida 39-.
        assert_eq!(region.height, CONTENT_ROWS * ROW_HEIGHT as u32);
        assert!(region.height > TEST_HEIGHT as u32, "hubo al menos 2 frames");
        assert_eq!(region.rgba, expected_content(window.tag(), 0, CONTENT_ROWS));

        // La entrega real escribe un PNG que decodifica a la misma imagen.
        let directory = unique_directory("capturador-scroll-png");
        let saved = super::super::super::save_scroll_result_to(Some(region.clone()), &directory)
            .expect("guardar PNG")
            .expect("hay imagen");
        assert!(saved.starts_with(&directory));
        let decoded = image::open(&saved).expect("decodificar PNG").to_rgba8();
        assert_eq!(decoded.dimensions(), (region.width, region.height));
        assert_eq!(decoded.into_raw(), region.rgba);
        std::fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn target_is_resolved_when_the_button_goes_down_not_at_launch() {
        let window_a = TestWindow::create(7, 120).expect("ventana A");
        let window_b = TestWindow::create(23, 600).expect("ventana B");
        let cursor = Rc::new(Cell::new(window_a.hwnd));
        // Al «lanzar» la sesión el cursor está en A; antes del down se mueve a B.
        let cursor_at_press = Rc::clone(&cursor);
        let b = window_b.hwnd;
        let mut input = ScriptedInput::with_steps([
            (
                Some(Box::new(move || cursor_at_press.set(b)) as Box<dyn FnOnce()>),
                down(),
            ),
            (None, wheel(-120)),
            (None, LiveEvent::ButtonUp),
        ]);
        let mut targets = TestTargets::new(cursor);
        let region = run_session(&mut targets, &mut input, test_config())
            .expect("sesión")
            .expect("imagen");

        // Se capturó B (su etiqueta y su scroll), no A.
        assert_eq!(region.width, TEST_WIDTH as u32);
        assert_eq!(
            region.rgba,
            expected_content(window_b.tag(), 0, VISIBLE_ROWS + WHEEL_ROWS as u32)
        );
        // El delta inverso se reenvía a B al terminar; se procesa aquí.
        pump_messages();
        assert_eq!(window_b.scroll(), 0, "la rueda y su restauración van a B");
        assert_eq!(window_a.scroll(), 0, "A nunca recibe nada");
    }

    #[test]
    fn finishing_restores_the_forwarded_scroll_delta() {
        let window = TestWindow::create(1, 120).expect("ventana de prueba");
        let mut targets = TestTargets::new(Rc::new(Cell::new(window.hwnd)));
        let mut input = ScriptedInput::new([down(), wheel(-120), wheel(-120), LiveEvent::ButtonUp]);
        let result = run_session(&mut targets, &mut input, test_config()).expect("sesión");
        assert!(result.is_some());
        // El delta inverso se reenvía al terminar; la ventana de prueba lo aplica.
        pump_messages();
        assert_eq!(
            window.scroll(),
            0,
            "la restauración best effort devuelve el scroll"
        );
    }

    #[test]
    fn escape_cancels_without_clipboard_or_file_output() {
        // Aislamiento en un proceso hijo: otros tests pueden tocar el portapapeles.
        if std::env::var_os("CAPTURADOR_SCROLL_CANCEL_CHILD").is_some() {
            measure_escape_cancel();
            return;
        }
        let exe = std::env::current_exe().expect("test executable");
        let output = std::process::Command::new(exe)
            .args([
                "--exact",
                "platform::capture::windows::live::tests::escape_cancels_without_clipboard_or_file_output",
                "--test-threads=1",
            ])
            .env("CAPTURADOR_SCROLL_CANCEL_CHILD", "1")
            .output()
            .expect("spawn isolated cancel probe");
        assert!(
            output.status.success(),
            "isolated cancel probe failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn measure_escape_cancel() {
        let window = TestWindow::create(5, 120).expect("ventana de prueba");
        let mut targets = TestTargets::new(Rc::new(Cell::new(window.hwnd)));
        let before = crate::platform::clipboard_sequence();
        let directory = unique_directory("capturador-scroll-cancel");
        let mut input = ScriptedInput::new([down(), wheel(-120), LiveEvent::Escape]);
        let result =
            run_session(&mut targets, &mut input, test_config()).expect("cancelar no es un error");
        assert_eq!(result, None, "Esc devuelve Ok(None)");
        // La misma entrega que usa el CLI: cancelación = ni directorio ni PNG.
        let saved =
            super::super::super::save_scroll_result_to(result, &directory).expect("entrega");
        assert_eq!(saved, None);
        assert!(
            !directory.exists(),
            "la cancelación no debe crear el directorio ni el PNG"
        );
        assert_eq!(
            crate::platform::clipboard_sequence(),
            before,
            "la cancelación no toca el portapapeles"
        );
    }
}
