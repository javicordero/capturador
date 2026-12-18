//! Extensión automática de la captura de **Región** en Windows.
//!
//! El overlay de región detecta el gesto (rueda hacia abajo o puntero en el
//! borde inferior) y se cierra entregando el rectángulo seleccionado. Este
//! módulo toma el relevo sobre la ventana real: la activa, inyecta rueda con
//! `SendInput` mientras el botón izquierdo siga pulsado y cose cada fotograma
//! nuevo en la imagen. Soltar termina; `Esc` cancela. Sin gesto, el overlay
//! devuelve el recorte fijo de siempre.

use std::mem::size_of;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
    VK_ESCAPE, VK_LBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, GetClientRect, GetCursorPos, GetForegroundWindow,
    GetWindowThreadProcessId, IsWindow, SetForegroundWindow, WindowFromPoint,
};

use super::super::stitching::{Frame, FrameStitcher, PushOutcome};
use super::super::{PointI, RectI, Region, os_error};
use super::modes::{
    ScreenRect, capture_screen_rect, window_is_own_or_unknown_process, window_is_shell_class,
};

/// Franja del borde (inferior o superior) que activa el desplazamiento.
const EDGE_ZONE: i32 = 24;
/// Una muesca de rueda estándar.
const WHEEL_DELTA: i32 = 120;
/// Pausa tras cada muesca antes de muestrear (deja asentar la animación).
const SETTLE: Duration = Duration::from_millis(180);
/// Espera extra antes de reintentar una muestra sin solape (animación lenta).
const RETRY: Duration = Duration::from_millis(90);
/// Cadencia por tick del modo borde.
const STEP: Duration = Duration::from_millis(320);
/// Cadencia de muestreo del modo rueda.
const WHEEL_POLL: Duration = Duration::from_millis(32);
/// Ticks sin filas nuevas antes de dar por agotado el modo borde.
const EDGE_MAX_STALL_TICKS: u32 = 12;
/// Tope absoluto de una sesión de desplazamiento.
const MAX_DURATION: Duration = Duration::from_secs(180);

/// Quién impulsa el desplazamiento tras cerrar el overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScrollDrive {
    /// El puntero en el borde: se inyecta rueda en cada tick.
    Edge,
    /// La rueda del usuario: se repone la primera muesca y se observa.
    Wheel,
}

/// Lo que el overlay entrega para continuar la captura sobre la ventana real.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScrollPlan {
    pub(crate) drive: ScrollDrive,
    /// Esquina inicial del arrastre, en píxeles de pantalla.
    pub(crate) anchor: PointI,
    /// Rectángulo seleccionado, en píxeles de pantalla.
    pub(crate) selection: RectI,
    /// Borde superior del destino (pantalla).
    pub(crate) edge_top: i32,
    /// Borde inferior del destino (pantalla).
    pub(crate) edge_bottom: i32,
}

/// Sentido del desplazamiento pedido por el gesto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Up,
    Down,
}

/// Decide si el puntero pide desplazar y en qué sentido.
///
/// - Abajo: solo si el arrastre va hacia abajo, el puntero alcanza la
///   zona inferior del destino (misma regla que Linux).
/// - Arriba: solo cuando la imagen ya creció (`extended`) y el puntero subió
///   por encima del ancla hasta la zona superior. Antes de crecer no se activa,
///   para no convertir un arrastre hacia arriba en un desplazamiento inverso.
pub(crate) fn edge_direction(
    selection: RectI,
    anchor: PointI,
    point: PointI,
    edge_top: i32,
    edge_bottom: i32,
    extended: bool,
) -> Option<Direction> {
    if selection.is_empty() {
        return None;
    }
    let bottom_zone = edge_bottom.saturating_sub(EDGE_ZONE);
    if point.y >= anchor.y && point.y >= bottom_zone {
        return Some(Direction::Down);
    }
    let top_zone = edge_top.saturating_add(EDGE_ZONE);
    if extended && point.y <= anchor.y && point.y <= top_zone {
        return Some(Direction::Up);
    }
    None
}

/// Entrada/salida mínima del bucle: Win32 en producción, guion en pruebas.
trait ScrollIo {
    fn now(&self) -> Instant;
    fn sleep(&mut self, duration: Duration);
    fn pointer(&mut self) -> Option<PointI>;
    fn button_down(&self) -> bool;
    fn escape(&self) -> bool;
    fn wheel(&mut self, delta: i32) -> Result<(), String>;
    fn capture(&mut self) -> Result<Region, String>;
}

/// Ritmo y topes del bucle; las pruebas los acortan.
#[derive(Clone, Copy, Debug)]
struct ScrollConfig {
    settle: Duration,
    retry: Duration,
    step: Duration,
    wheel_poll: Duration,
    max_stall_edge: u32,
    max_duration: Duration,
}

impl Default for ScrollConfig {
    fn default() -> Self {
        Self {
            settle: SETTLE,
            retry: RETRY,
            step: STEP,
            wheel_poll: WHEEL_POLL,
            max_stall_edge: EDGE_MAX_STALL_TICKS,
            max_duration: MAX_DURATION,
        }
    }
}

/// Cose un fotograma nuevo; `true` solo si añadió filas.
fn sample(io: &mut dyn ScrollIo, stitcher: &mut FrameStitcher) -> Result<bool, String> {
    let region = io.capture()?;
    let frame =
        Frame::new(region.width, region.height, &region.rgba).map_err(|error| error.to_string())?;
    match stitcher.push(&frame) {
        Ok(PushOutcome::Appended { .. }) => Ok(true),
        Ok(_) => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}

/// Bucle de desplazamiento y costura. Devuelve `None` solo si `Esc` cancela.
fn run_scroll(
    io: &mut dyn ScrollIo,
    plan: ScrollPlan,
    first: Region,
    config: ScrollConfig,
) -> Result<Option<Region>, String> {
    let mut stitcher = FrameStitcher::live();
    let frame =
        Frame::new(first.width, first.height, &first.rgba).map_err(|error| error.to_string())?;
    stitcher.push(&frame).map_err(|error| error.to_string())?;
    let initial_height = stitcher.height();
    let start = io.now();
    let mut stalled = 0_u32;
    let mut extended = false;

    let mut paused = false;
    let mut replay = plan.drive == ScrollDrive::Wheel;
    loop {
        if io.escape() {
            return Ok(None);
        }
        if !io.button_down() || io.now().duration_since(start) >= config.max_duration {
            break;
        }
        let Some(point) = io.pointer() else { break };
        let direction = edge_direction(
            plan.selection,
            plan.anchor,
            point,
            plan.edge_top,
            plan.edge_bottom,
            extended,
        );
        // Salir del borde pausa el avance sin cerrar el marco ni perder la rueda.
        if direction.is_none() {
            paused = false;
            stalled = 0;
        }
        let step = if replay {
            replay = false;
            Some(Direction::Down)
        } else {
            direction.filter(|_| !paused)
        };
        if let Some(dir) = step {
            io.wheel(if dir == Direction::Up {
                WHEEL_DELTA
            } else {
                -WHEEL_DELTA
            })?;
            io.sleep(config.settle);
            if io.escape() {
                return Ok(None);
            }
            if dir == Direction::Up {
                // El acumulador solo añade filas hacia abajo.
                io.sleep(config.step.saturating_sub(config.settle));
                continue;
            }
        } else {
            io.sleep(config.wheel_poll);
        }
        let mut appended = sample(io, &mut stitcher)?;
        if !appended && step.is_some() && io.button_down() {
            io.sleep(config.retry);
            appended = sample(io, &mut stitcher)?;
        }
        if appended {
            extended = stitcher.height() > initial_height;
            stalled = 0;
        } else if step.is_some() {
            stalled += 1;
            paused = stalled >= config.max_stall_edge;
        }
        if step.is_some() {
            io.sleep(config.step.saturating_sub(config.settle));
        }
    }

    let image = stitcher.finish();
    Ok(Some(Region {
        width: image.width,
        height: image.height,
        rgba: image.rgba,
    }))
}

/// Ventana de nivel superior bajo `point`, sin contar el overlay.
fn target_under(point: PointI) -> Option<HWND> {
    let p = POINT {
        x: point.x,
        y: point.y,
    };
    // SAFETY: any screen coordinate is accepted; no reference is retained.
    let hwnd = unsafe { WindowFromPoint(p) };
    if hwnd.is_null() {
        return None;
    }
    // SAFETY: `hwnd` comes from Win32; `GA_ROOT` returns the top-level ancestor.
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    let root = if root.is_null() { hwnd } else { root };
    if unsafe { IsWindow(root) } == 0
        || window_is_shell_class(root)
        || window_is_own_or_unknown_process(root)
    {
        return None;
    }
    Some(root)
}

/// Área de cliente del destino en coordenadas de pantalla.
fn client_rect(hwnd: HWND) -> Option<RectI> {
    let mut client = RECT::default();
    // SAFETY: `hwnd` is alive; `client` is a valid out-param.
    if unsafe { GetClientRect(hwnd, &mut client) } == 0 {
        return None;
    }
    let mut origin = POINT { x: 0, y: 0 };
    // SAFETY: (0,0) is a valid client-space in/out point.
    if unsafe { ClientToScreen(hwnd, &mut origin) } == 0 {
        return None;
    }
    let rect = RectI::new(
        origin.x,
        origin.y,
        origin.x.saturating_add(client.right - client.left),
        origin.y.saturating_add(client.bottom - client.top),
    );
    (!rect.is_empty()).then_some(rect)
}

/// Trae `target` al primer plano. Si `SetForegroundWindow` lo rechaza, se
/// adjunta a la cola de entrada del hilo en primer plano y reintenta una vez.
fn activate(target: HWND) {
    // SAFETY: reads of Win32 state; `target` was validated by `target_under`.
    if unsafe { GetForegroundWindow() } == target {
        return;
    }
    let _ = unsafe { SetForegroundWindow(target) };
    if unsafe { GetForegroundWindow() } == target {
        return;
    }
    let foreground = unsafe { GetForegroundWindow() };
    let current = unsafe { GetCurrentThreadId() };
    // SAFETY: null out-param is allowed; returns 0 for an invalid window.
    let attached_to = unsafe { GetWindowThreadProcessId(foreground, std::ptr::null_mut()) };
    if attached_to == 0 || attached_to == current {
        return;
    }
    // SAFETY: attaching our thread to the foreground thread's input queue is
    // the documented way to satisfy the foreground lock; detached right after.
    let attached = unsafe { AttachThreadInput(current, attached_to, 1) };
    let _ = unsafe { SetForegroundWindow(target) };
    if attached != 0 {
        // SAFETY: balances the attach above.
        let _ = unsafe { AttachThreadInput(current, attached_to, 0) };
    }
}

/// Franjas exteriores al recorte, transparentes al ratón incluso en el borde.
struct Outline(Vec<HWND>);
impl Outline {
    fn show(rect: RectI) -> Result<Self, String> {
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, LWA_ALPHA, SW_SHOWNOACTIVATE, SetLayeredWindowAttributes, ShowWindow,
            WS_BORDER, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
            WS_EX_TRANSPARENT, WS_POPUP,
        };
        let mut outline = Self(Vec::with_capacity(4));
        let (x, y) = (rect.left, rect.top);
        let (w, h) = (rect.right - x, rect.bottom - y);
        let b = 4;
        for (left, top, width, height) in [
            (x - b, y - b, w + 2 * b, b),
            (x - b, rect.bottom, w + 2 * b, b),
            (x - b, y, b, h),
            (rect.right, y, b, h),
        ] {
            // SAFETY: STATIC es una clase del sistema, sin datos de usuario.
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_LAYERED
                        | WS_EX_TRANSPARENT
                        | WS_EX_NOACTIVATE
                        | WS_EX_TOOLWINDOW
                        | WS_EX_TOPMOST,
                    windows_sys::w!("STATIC"),
                    null(),
                    WS_POPUP | WS_BORDER,
                    left,
                    top,
                    width,
                    height,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null(),
                )
            };
            if hwnd.is_null() {
                return Err(os_error("CreateWindowExW (marco)"));
            }
            outline.0.push(hwnd);
            // SAFETY: ventana propia viva hasta soltar el marco.
            unsafe {
                if SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA) == 0 {
                    return Err(os_error("SetLayeredWindowAttributes (marco)"));
                }
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
        }
        Ok(outline)
    }
}
impl Drop for Outline {
    fn drop(&mut self) {
        for &hwnd in &self.0 {
            // SAFETY: ventanas creadas en este mismo hilo.
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd) };
        }
    }
}

/// Implementación real: captura de pantalla del rectángulo y rueda sintética.
struct Win32ScrollIo {
    target: HWND,
    anchor: PointI,
    selection: ScreenRect,
}

impl ScrollIo for Win32ScrollIo {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&mut self, duration: Duration) {
        let end = Instant::now() + duration;
        while self.button_down() && !self.escape() && Instant::now() < end {
            super::live::pump_messages();
            std::thread::sleep(
                end.saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(12)),
            );
        }
    }

    fn pointer(&mut self) -> Option<PointI> {
        let mut point = POINT::default();
        // SAFETY: `point` is a valid out-param.
        (unsafe { GetCursorPos(&mut point) } != 0).then(|| PointI::new(point.x, point.y))
    }

    fn button_down(&self) -> bool {
        // SAFETY: `GetAsyncKeyState` only reads global key state.
        (unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) } as u16 & 0x8000) != 0
    }

    fn escape(&self) -> bool {
        // SAFETY: `GetAsyncKeyState` only reads global key state.
        (unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE)) } as u16 & 0x8000) != 0
    }

    fn wheel(&mut self, delta: i32) -> Result<(), String> {
        // Al llegar al extremo del monitor el puntero puede estar en la
        // barra de tareas o en otra ventana. No inyectar rueda global allí.
        let point = self.pointer().ok_or("No se pudo localizar el puntero")?;
        if target_under(point) != Some(self.target) || delta > 0 {
            use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_MOUSEWHEEL};
            if target_under(self.anchor) != Some(self.target) {
                return Err("La ventana de captura dejó de estar visible".into());
            }
            let p = POINT {
                x: self.anchor.x,
                y: self.anchor.y,
            };
            // SAFETY: el punto se acaba de validar dentro del destino.
            let child = unsafe { WindowFromPoint(p) };
            let coords = ((p.y as u16 as u32) << 16) | p.x as u16 as u32;
            if child.is_null()
                || unsafe { GetAncestor(child, GA_ROOT) } != self.target
                || unsafe {
                    PostMessageW(
                        child,
                        WM_MOUSEWHEEL,
                        (delta as u16 as usize) << 16,
                        coords as isize,
                    )
                } == 0
            {
                return Err(os_error("WM_MOUSEWHEEL"));
            }
            return Ok(());
        }
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: delta as u32,
                    dwFlags: MOUSEEVENTF_WHEEL,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        // SAFETY: `input` is a fully initialized INPUT for one mouse event.
        let sent = unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
        if sent != 1 {
            return Err(os_error("SendInput(wheel) failed"));
        }
        Ok(())
    }

    fn capture(&mut self) -> Result<Region, String> {
        capture_screen_rect(self.selection)
    }
}

/// Punto de entrada desde el overlay: activa el destino y cose su desplazamiento.
pub(crate) fn scroll_region(plan: ScrollPlan, first: Region) -> Result<Option<Region>, String> {
    let Some(target) = target_under(plan.anchor) else {
        return Ok(Some(first));
    };
    activate(target);
    let mut plan = plan;
    if let Some(rect) = client_rect(target) {
        plan.edge_top = rect.top;
        plan.edge_bottom = rect.bottom;
    }
    let selection = ScreenRect {
        left: plan.selection.left,
        top: plan.selection.top,
        width: plan.selection.width_u32(),
        height: plan.selection.height_u32(),
    };
    if selection.width == 0 || selection.height == 0 {
        return Ok(Some(first));
    }
    let _outline = Outline::show(plan.selection)?;
    let mut io = Win32ScrollIo {
        selection,
        target,
        anchor: plan.anchor,
    };
    run_scroll(&mut io, plan, first, ScrollConfig::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i32, y: i32) -> PointI {
        PointI::new(x, y)
    }

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RectI {
        RectI::new(left, top, right, bottom)
    }

    #[test]
    fn bottom_edge_needs_downward_drag_and_pointer_in_zone() {
        let selection = r(100, 100, 300, 500);
        let anchor = p(150, 120);
        assert_eq!(
            edge_direction(selection, anchor, p(150, 490), 0, 500, false),
            Some(Direction::Down)
        );
        assert_eq!(
            edge_direction(selection, anchor, p(150, 520), 0, 500, false),
            Some(Direction::Down),
            "más allá del borde también desplaza"
        );
        // Puntero fuera de la zona.
        assert_eq!(
            edge_direction(selection, anchor, p(150, 400), 0, 500, false),
            None
        );
        // También se puede llegar al borde después de comenzar con la rueda.
        assert_eq!(
            edge_direction(r(100, 100, 300, 300), anchor, p(150, 490), 0, 500, false),
            Some(Direction::Down)
        );
        // Arrastre hacia arriba: el borde inferior no se activa.
        assert_eq!(
            edge_direction(selection, p(150, 490), p(150, 300), 0, 500, false),
            None
        );
        // Selección vacía.
        assert_eq!(
            edge_direction(r(0, 0, 0, 0), anchor, p(150, 490), 0, 500, false),
            None
        );
    }

    #[test]
    fn top_edge_only_activates_after_the_capture_grew() {
        let selection = r(100, 100, 300, 500);
        let anchor = p(150, 300);
        let top = p(150, 5);
        assert_eq!(edge_direction(selection, anchor, top, 0, 520, false), None);
        assert_eq!(
            edge_direction(selection, anchor, top, 0, 520, true),
            Some(Direction::Up)
        );
        // Solo por encima del ancla y dentro de la zona superior.
        assert_eq!(
            edge_direction(selection, anchor, p(150, 40), 0, 520, true),
            None
        );
        assert_eq!(
            edge_direction(selection, p(150, 10), p(150, 40), 0, 520, true),
            None
        );
    }

    /// Fuente sintética: filas únicas y desplazamiento entero de 10 px por muesca.
    struct FakeIo {
        clock: Instant,
        elapsed: Duration,
        pointer: PointI,
        /// Posiciones que se consumen una por iteración; luego vale `pointer`.
        pointers: std::collections::VecDeque<PointI>,
        button: bool,
        escape: bool,
        wheels: Vec<i32>,
        offset: i32,
        max_offset: i32,
        window: i32,
        release_after: Option<u32>,
        release_after_wheels: Option<u32>,
    }

    const FAKE_WIDTH: u32 = 40;
    const FAKE_WINDOW: i32 = 100;

    impl FakeIo {
        fn new(pointer: PointI) -> Self {
            Self {
                clock: Instant::now(),
                elapsed: Duration::ZERO,
                pointer,
                pointers: std::collections::VecDeque::new(),
                button: true,
                escape: false,
                wheels: Vec::new(),
                offset: 0,
                max_offset: 200,
                window: FAKE_WINDOW,
                release_after: None,
                release_after_wheels: None,
            }
        }

        fn source_row(y: i32) -> [u8; 4] {
            [y as u8, (y >> 8) as u8, 7, 255]
        }

        fn frame(&self) -> Region {
            let mut rgba = Vec::with_capacity((FAKE_WIDTH as usize) * (self.window as usize) * 4);
            for y in 0..self.window {
                let row = Self::source_row(self.offset + y);
                for _ in 0..FAKE_WIDTH {
                    rgba.extend_from_slice(&row);
                }
            }
            Region {
                width: FAKE_WIDTH,
                height: self.window as u32,
                rgba,
            }
        }
    }

    impl ScrollIo for FakeIo {
        fn now(&self) -> Instant {
            self.clock + self.elapsed
        }

        fn sleep(&mut self, duration: Duration) {
            self.elapsed += duration;
        }

        fn pointer(&mut self) -> Option<PointI> {
            self.pointers.pop_front().or(Some(self.pointer))
        }

        fn button_down(&self) -> bool {
            self.button
        }

        fn escape(&self) -> bool {
            self.escape
        }

        fn wheel(&mut self, delta: i32) -> Result<(), String> {
            self.wheels.push(delta);
            self.offset = (self.offset - delta / WHEEL_DELTA * 10).clamp(0, self.max_offset);
            if let Some(left) = &mut self.release_after_wheels {
                *left = left.saturating_sub(1);
                if *left == 0 {
                    self.button = false;
                }
            }
            Ok(())
        }

        fn capture(&mut self) -> Result<Region, String> {
            if let Some(left) = &mut self.release_after {
                *left = left.saturating_sub(1);
                if *left == 0 {
                    self.button = false;
                }
            }
            Ok(self.frame())
        }
    }

    fn first_frame(io: &FakeIo) -> Region {
        io.frame()
    }

    fn plan(drive: ScrollDrive) -> ScrollPlan {
        ScrollPlan {
            drive,
            anchor: p(10, 10),
            selection: r(0, 0, FAKE_WIDTH as i32, FAKE_WINDOW),
            edge_top: 0,
            edge_bottom: FAKE_WINDOW,
        }
    }

    fn short_config() -> ScrollConfig {
        ScrollConfig {
            settle: Duration::from_millis(10),
            retry: Duration::from_millis(5),
            step: Duration::from_millis(20),
            wheel_poll: Duration::from_millis(1),
            max_stall_edge: 3,
            max_duration: Duration::from_secs(10),
        }
    }

    #[test]
    fn edge_drive_extends_the_image_while_the_button_is_held() {
        let mut io = FakeIo::new(p(10, 95));
        io.release_after = Some(6);
        let first = first_frame(&io);
        let result = run_scroll(&mut io, plan(ScrollDrive::Edge), first, short_config())
            .unwrap()
            .unwrap();
        assert!(io.wheels.len() >= 3, "{:?}", io.wheels);
        assert!(io.wheels.iter().all(|delta| *delta == -WHEEL_DELTA));
        assert!(result.height > FAKE_WINDOW as u32, "{}", result.height);
        // Filas continuas desde el origen: ni huecos ni duplicados.
        for (i, row) in result.rgba.chunks(FAKE_WIDTH as usize * 4).enumerate() {
            let expected = FakeIo::source_row(i as i32);
            assert_eq!(row[..4], expected, "fila {i}");
        }
    }

    #[test]
    fn top_edge_scrolls_up_only_after_rows_were_appended() {
        let mut io = FakeIo::new(p(10, 95));
        io.pointers = [p(10, 95), p(10, 95), p(10, 95), p(10, 5), p(10, 5)]
            .into_iter()
            .collect();
        io.release_after_wheels = Some(5);
        let first = first_frame(&io);
        let result = run_scroll(&mut io, plan(ScrollDrive::Edge), first, short_config())
            .unwrap()
            .unwrap();
        assert_eq!(
            io.wheels,
            vec![
                -WHEEL_DELTA,
                -WHEEL_DELTA,
                -WHEEL_DELTA,
                WHEEL_DELTA,
                WHEEL_DELTA
            ]
        );
        assert!(result.height > FAKE_WINDOW as u32);
    }

    #[test]
    fn top_edge_does_nothing_before_the_image_grows() {
        let mut io = FakeIo::new(p(10, 5));
        io.release_after = Some(2);
        let first = first_frame(&io);
        let result = run_scroll(&mut io, plan(ScrollDrive::Edge), first, short_config())
            .unwrap()
            .unwrap();
        assert!(io.wheels.is_empty());
        assert_eq!(result.height, FAKE_WINDOW as u32);
    }

    #[test]
    fn stalled_edge_pauses_injection_until_release() {
        let mut io = FakeIo::new(p(10, 95));
        io.release_after = Some(10);
        io.max_offset = 0; // La rueda no mueve nada: no hay filas nuevas.
        let first = first_frame(&io);
        let result = run_scroll(&mut io, plan(ScrollDrive::Edge), first, short_config())
            .unwrap()
            .unwrap();
        assert!(!io.button);
        assert_eq!(io.wheels.len(), 3, "tope de ticks sin avance");
        assert_eq!(result.height, FAKE_WINDOW as u32);
    }

    #[test]
    fn leaving_the_edge_pauses_until_reentry_or_release() {
        let mut io = FakeIo::new(p(10, 50));
        io.pointers = [p(10, 95), p(10, 50), p(10, 95)].into_iter().collect();
        io.release_after = Some(5);
        let first = first_frame(&io);
        let result = run_scroll(&mut io, plan(ScrollDrive::Edge), first, short_config())
            .unwrap()
            .unwrap();
        assert_eq!(io.wheels, vec![-120, -120]);
        assert_eq!(result.height, FAKE_WINDOW as u32 + 20);
    }

    #[test]
    fn wheel_drive_repumps_once_and_observes_until_release() {
        let mut io = FakeIo::new(p(10, 50));
        io.release_after = Some(4);
        let first = first_frame(&io);
        let result = run_scroll(&mut io, plan(ScrollDrive::Wheel), first, short_config())
            .unwrap()
            .unwrap();
        assert_eq!(
            io.wheels,
            vec![-WHEEL_DELTA],
            "solo repone la primera muesca"
        );
        assert!(result.height > FAKE_WINDOW as u32, "{}", result.height);
    }

    #[test]
    fn wheel_then_edge_keeps_the_same_capture() {
        let mut io = FakeIo::new(p(10, 95));
        io.pointers.push_back(p(10, 50));
        io.release_after = Some(3);
        let first = first_frame(&io);
        let result = run_scroll(&mut io, plan(ScrollDrive::Wheel), first, short_config())
            .unwrap()
            .unwrap();
        assert_eq!(io.wheels, vec![-120; 3]);
        assert_eq!(result.height, FAKE_WINDOW as u32 + 30);
    }

    #[test]
    fn escape_cancels_without_an_image() {
        let mut io = FakeIo::new(p(10, 95));
        io.escape = true;
        let first = first_frame(&io);
        let result = run_scroll(&mut io, plan(ScrollDrive::Edge), first, short_config()).unwrap();
        assert_eq!(result, None);
        assert!(io.wheels.is_empty());
    }
}
