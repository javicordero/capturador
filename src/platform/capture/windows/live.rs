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
//! Se comparan filas del área de cliente con el acumulado. Solo un solape
//! vertical verificado hace crecer la imagen; un repintado aislado no basta.
//!
//! ## Límites documentados
//!
//! - Solo se captura el área de cliente de la ventana raíz bajo el cursor, en
//!   píxeles físicos (PMv2). Ventanas minimizadas, protegidas o con DRM pueden
//!   salir en negro o no actualizarse: `BitBlt` solo ve lo que el compositor
//!   entrega y, si entrega un frame totalmente negro, se reintenta con
//!   `PrintWindow(PW_CLIENTONLY | PW_RENDERFULLCONTENT)`, que sí compone
//!   ventanas aceleradas como Chrome.
//! - En un monitor HDR la ventana se lee en coma flotante (`hdr/window.rs`),
//!   porque ninguna de las dos vías GDI respeta el blanco SDR.
//! - Las bandas fijas se estiman al primer avance. Una animación, carga
//!   diferida o salto sin solape puede impedir que avance el contador.
//!   El HUD indica la altura que realmente se ha podido unir.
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
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, DC_BRUSH, DeleteObject, EndPaint, FillRect, GetMonitorInfoW,
    GetStockObject, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    SelectObject, SetBkMode, SetDCBrushColor, SetTextColor, TRANSPARENT, TextOutW,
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

use super::super::stitching::{Frame, FrameStitcher, PushOutcome};
use super::super::{
    PointI, RectI, Region, check_snapshot_size, ensure_per_monitor_v2, os_error, rgb, wide,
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
            (Phase::Idle | Phase::Active, LiveEvent::Escape) => {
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
    fn cursor(&self) -> Option<PointI> {
        None
    }
}

/// Entrada real: recibe los eventos que el hilo de hooks encola.
struct HookInput {
    events: Receiver<LiveEvent>,
}

impl LiveInput for HookInput {
    fn cursor(&self) -> Option<PointI> {
        let mut p = POINT::default();
        // SAFETY: el punto se escribe durante la llamada y no se conserva.
        (unsafe { GetCursorPos(&mut p) } != 0).then(|| PointI::new(p.x, p.y))
    }

    fn next_event(&mut self) -> Option<LiveEvent> {
        self.events.try_recv().ok()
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
pub(super) struct WindowClass {
    pub(super) name: Vec<u16>,
    pub(super) instance: HINSTANCE,
}

impl WindowClass {
    fn register(prefix: &str, procedure: WNDPROC) -> Result<Self, String> {
        Self::with_background(prefix, procedure, null_mut())
    }

    pub(super) fn with_background(
        prefix: &str,
        procedure: WNDPROC,
        brush: windows_sys::Win32::Graphics::Gdi::HBRUSH,
    ) -> Result<Self, String> {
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
            hbrBackground: brush,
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
            if event == LiveEvent::Escape {
                queue.clear();
            }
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

/// Hilo dedicado al bombeo de los hooks de bajo nivel.
///
/// El callback del hook solo encola; el hilo de la sesión hace la captura, el
/// cosido y el reenvío de la rueda. Si ambos compartieran hilo, una muestra
/// lenta superaría `LowLevelHooksTimeout` y Windows descartaría eventos (la
/// rueda intermedia se perdía y la ventana objetivo no se desplazaba).
struct HookPump {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl HookPump {
    /// Arranca el bombeo y devuelve el extremo receptor de sus eventos.
    fn start() -> Result<(Self, Receiver<LiveEvent>), String> {
        let stop = Arc::new(AtomicBool::new(false));
        let (events_tx, events_rx) = channel();
        let (ready_tx, ready_rx) = channel();
        let thread = std::thread::Builder::new()
            .name("capturador-hook-pump".into())
            .spawn({
                let stop = Arc::clone(&stop);
                move || pump_hooks(&stop, &events_tx, &ready_tx)
            })
            .map_err(|error| format!("No se pudo crear el hilo de hooks: {error}"))?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok((
                Self {
                    stop,
                    thread: Some(thread),
                },
                events_rx,
            )),
            Ok(Err(error)) => {
                let _ = thread.join();
                Err(error)
            }
            Err(_) => Err("El hilo de hooks terminó antes de arrancar.".to_string()),
        }
    }
}

impl Drop for HookPump {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Cuerpo del hilo de hooks: instala, bombea y encamina los eventos.
fn pump_hooks(stop: &AtomicBool, events: &Sender<LiveEvent>, ready: &Sender<Result<(), String>>) {
    let hooks = match LowLevelHooks::install() {
        Ok(hooks) => hooks,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let _ = ready.send(Ok(()));
    let mut message = MSG::default();
    while !stop.load(Ordering::Acquire) {
        // SAFETY: `message` is a valid out-param; this thread owns the hooks and
        // pumps their callbacks here. No window of this thread needs dispatch.
        while unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
            // SAFETY: `message` was filled by `PeekMessageW`.
            unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        drain_hook_events(events);
        std::thread::sleep(Duration::from_millis(1));
    }
    // Últimos callbacks pendientes antes de desinstalar.
    drain_hook_events(events);
    HOOK_MODE.with(|mode| mode.set(HookMode::Disengaged));
    drop(hooks);
}

/// Vacía la cola del hilo de hooks hacia el canal de la sesión.
fn drain_hook_events(events: &Sender<LiveEvent>) {
    HOOK_EVENTS.with(|queue| {
        let mut queue = queue.borrow_mut();
        while let Some(event) = queue.pop_front() {
            if events.send(event).is_err() {
                queue.clear();
                break;
            }
        }
    });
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
                if down {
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

mod motion;
use motion::Motion;
pub(super) mod surface;
use surface::{Surface, client_screen_rect};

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
    fn new(target: HWND) -> Self {
        Self {
            target,
            vertical: 0,
            horizontal: 0,
        }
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

pub(super) fn pump_messages() {
    let mut message = MSG::default();
    // SAFETY: `message` is a valid out-param; this thread owns the HUD window
    // pumped here. The hooks are pumped by their own thread (`HookPump`).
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
    hud: Option<Hud>,
    motion: Motion,
    restore: ScrollRestore,
    width: u32,
    height: u32,
    surface: Surface,
    stitcher: FrameStitcher,
    frames: u32,
}

impl CaptureState {
    fn start(press: PressTarget, cursor: PointI, hud: bool) -> Result<Self, String> {
        let client = client_screen_rect(press.root)?;
        let (width, height) = (client.width_u32(), client.height_u32());
        let mut surface = Surface::new(press.root, width, height)?;
        let mut stitcher = FrameStitcher::live(surface.footer());
        stitcher
            .push(&surface.sample()?)
            .map_err(|error| error.to_string())?;
        let hud = hud.then(|| Hud::create(press.root, client)).transpose()?;
        if let Some(hud) = &hud {
            hud.update(height, 1);
        }
        let now = Instant::now();
        let mut motion = Motion::new(now);
        motion.step(client, Some(cursor), now);
        let restore = ScrollRestore::new(press.wheel);
        Ok(Self {
            target: press.root,
            width,
            height,
            surface,
            stitcher,
            frames: 1,
            hud,
            motion,
            restore,
        })
    }

    fn forward(&mut self, delta: i32, horizontal: bool, now: Instant) -> Result<(), String> {
        post_wheel(self.restore.target, delta, horizontal)?;
        self.restore.record(delta, horizontal);
        self.motion.moved(now);
        Ok(())
    }

    fn sample(&mut self, now: Instant) -> Result<(), String> {
        let frame = self.surface.sample()?;
        let outcome = self
            .stitcher
            .push(&frame)
            .map_err(|error| format!("No se pudo coser el frame: {error}"))?;
        if matches!(outcome, PushOutcome::Appended { .. }) {
            self.motion.moved(now);
            self.frames = self.frames.saturating_add(1);
            if let Some(hud) = &self.hud {
                hud.update(self.stitcher.height(), self.frames);
            }
        }
        Ok(())
    }

    /// Devuelve false si cambia la geometría: solo se entrega lo ya cosido.
    fn tick(&mut self, action: LiveAction, input: &dyn LiveInput) -> Result<bool, String> {
        let client = client_screen_rect(self.target)?;
        if (client.width_u32(), client.height_u32()) != (self.width, self.height) {
            return Ok(false);
        }
        let now = Instant::now();
        if action == LiveAction::Finish || self.motion.sample_due(now) {
            self.sample(now)?;
        }
        match action {
            LiveAction::ForwardWheel { delta, horizontal } => {
                self.motion.manual_wheel();
                self.forward(delta, horizontal, now)?;
            }
            LiveAction::Ignore if self.motion.step(client, input.cursor(), now) => {
                self.forward(-120, false, now)?;
            }
            _ => {}
        }
        Ok(true)
    }
}

/// La cancelación tiene prioridad sobre cualquier lectura de pantalla.
/// La sesión posee superficie, HUD y restauración en todas las salidas.
fn run_session(
    targets: &mut dyn TargetSource,
    input: &mut dyn LiveInput,
    config: SessionConfig,
) -> Result<Option<Region>, String> {
    let mut machine = LiveMachine::new();
    let mut capture: Option<CaptureState> = None;
    loop {
        pump_messages();
        let action = input
            .next_event()
            .map_or(LiveAction::Ignore, |event| machine.on_event(event));
        if action == LiveAction::Cancel {
            return Ok(None);
        }
        if let LiveAction::Start { x, y } = action {
            let cursor = PointI::new(x, y);
            let press = targets.under_cursor(cursor)?;
            capture = Some(CaptureState::start(press, cursor, config.hud)?);
        } else if let Some(state) = &mut capture {
            match state.tick(action, input) {
                Ok(false) => break,
                Err(_) if unsafe { IsWindow(state.target) } == 0 => break,
                Err(error) => return Err(error),
                Ok(true) if action == LiveAction::Finish => break,
                Ok(true) => {}
            }
        }
        if config
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Err(
                "La sesión de captura con scroll superó el tiempo máximo de prueba.".into(),
            );
        }
        std::thread::sleep(config.poll_interval);
    }
    let state = capture.ok_or("La captura con scroll terminó antes de empezar.")?;
    let image = state.stitcher.finish();
    Ok(Some(Region {
        width: image.width,
        height: image.height,
        rgba: image.rgba,
        hdr: None,
    }))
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
    let (pump, events) = HookPump::start()?;
    let mut targets = CursorTargets;
    let mut input = HookInput { events };
    let config = SessionConfig {
        poll_interval: POLL_INTERVAL,
        deadline: None,
        hud: true,
    };
    let result = run_session(&mut targets, &mut input, config);
    // También en los caminos de error: el hook deja de consumir entrada.
    drop(pump);
    result
}
// ---------------------------------------------------------------------------
// Pruebas: máquina de estados, HUD puro e integración con una ventana propia
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests;
