//! Extensión automática de la captura de **Región** en Windows.
//!
//! El hilo de entrada mueve el marco y dosifica la rueda sin esperar a GDI.
//! El lector conserva toda la anchura del cliente y recorta al soltar.
mod outline;
use super::live::surface::Surface;
use desktop_region::Crop;
use outline::Outline;
use std::mem::size_of;
use std::sync::{
    atomic::{AtomicI64, Ordering},
    mpsc,
};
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

use super::super::region_scroll::Live;
use super::super::{PointI, RectI, Region, os_error};
use super::modes::{window_is_own_or_unknown_process, window_is_shell_class};

/// Franja del borde (inferior o superior) que activa el desplazamiento.
const EDGE_ZONE: i32 = 24;
/// Una muesca de rueda estándar.
const WHEEL_DELTA: i32 = 120;
const STEP: Duration = Duration::from_millis(40);
const MAX_DURATION: Duration = Duration::from_secs(180);
/// Quién impulsa el desplazamiento tras cerrar el overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScrollDrive {
    /// El puntero en el borde: se inyecta rueda en cada tick.
    Edge,
    /// La rueda del usuario: se repone la primera muesca y se observa.
    Wheel(i32),
}

/// Lo que el overlay entrega para continuar la captura sobre la ventana real.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScrollPlan {
    pub(crate) drive: ScrollDrive,
    /// Esquina inicial del arrastre, en píxeles de pantalla.
    pub(crate) anchor: PointI,
    pub(crate) corner: PointI,
}

/// Sentido del desplazamiento pedido por el gesto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Up,
    Down,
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

struct Input {
    target: HWND,
    anchor: PointI,
}
impl Input {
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
}
pub(crate) fn edge_direction(
    selection: RectI,
    anchor: PointI,
    point: PointI,
    top: i32,
    bottom: i32,
) -> Option<Direction> {
    if selection.is_empty() {
        return None;
    }
    if point.y > anchor.y && point.y >= bottom.saturating_sub(EDGE_ZONE) {
        Some(Direction::Down)
    } else if point.y < anchor.y && point.y <= top.saturating_add(EDGE_ZONE) {
        Some(Direction::Up)
    } else {
        None
    }
}

fn selection(client: RectI, anchor: PointI, point: PointI) -> RectI {
    let span = |a: i32, b: i32, start: i32, end: i32| {
        let lo = a.min(b).clamp(start, end - 1);
        (lo, a.max(b).clamp(lo + 1, end))
    };
    let (left, right) = span(anchor.x, point.x, client.left, client.right);
    let (top, bottom) = span(anchor.y, point.y, client.top, client.bottom);
    RectI::new(left, top, right, bottom)
}

fn crop(client: RectI, r: RectI) -> Crop {
    Crop {
        left: r.left - client.left,
        top: r.top - client.top,
        width: r.width(),
        height: r.height(),
        frame: (client.width(), client.height()),
    }
}

struct Progress {
    height: AtomicI64,
    position: AtomicI64,
}

enum Update {
    Resize(RectI),
    Finish(RectI),
}

/// El DIB contiene BGRX. Comparar en el orden nativo evita convertir
/// toda la ventana en cada muestra. Solo se convierte el recorte final.
fn collect(
    target: usize,
    client: RectI,
    initial: RectI,
    rx: mpsc::Receiver<Update>,
    progress: &Progress,
    ready: mpsc::SyncSender<()>,
) -> Result<Option<Region>, String> {
    let hwnd = target as HWND;
    let mut surface = Surface::new(hwnd, client.width_u32(), client.height_u32())?;
    let footer = (initial.bottom - client.bottom + surface.footer() as i32).max(0) as usize;
    let mut live = Live::new(crop(client, initial), surface.sample_bgra()?)
        .map_err(|e| e.to_string())?
        .with_footer(footer);
    if ready.send(()).is_err() {
        return Ok(None);
    }
    loop {
        let start = Instant::now();
        let finish = loop {
            match rx.try_recv() {
                Ok(Update::Resize(rect)) => live.crop = crop(client, rect),
                Ok(Update::Finish(rect)) => {
                    live.crop = crop(client, rect);
                    break true;
                }
                Err(mpsc::TryRecvError::Disconnected) => return Ok(None),
                Err(mpsc::TryRecvError::Empty) => break false,
            }
        };
        if client_rect(hwnd) != Some(client) {
            return Err("La ventana cambió durante la captura".into());
        }
        live.fold(client.width(), client.height(), surface.sample_bgra()?)
            .map_err(|e| e.to_string())?;
        progress.position.store(live.position(), Ordering::Relaxed);
        progress
            .height
            .store(live.output_height(), Ordering::Relaxed);
        if finish {
            break;
        }
        std::thread::sleep(Duration::from_millis(25).saturating_sub(start.elapsed()));
    }
    let mut region = live.finish();
    for px in region.rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    Ok(Some(region))
}

/// Pausar al perder el solape o llegar al final. Para reanudar basta
/// retirar el puntero o recuperar el movimiento con la rueda manual.
struct Drive {
    zone: Option<Direction>,
    next: Instant,
    last_change: Instant,
    position: i64,
    replay: Option<i32>,
}
impl Drive {
    fn new(start: Instant, drive: ScrollDrive) -> Self {
        Self {
            zone: None,
            next: start,
            last_change: start,
            position: 0,
            replay: match drive {
                ScrollDrive::Wheel(delta) => Some(delta),
                ScrollDrive::Edge => None,
            },
        }
    }
    fn tick(&mut self, now: Instant, zone: Option<Direction>, position: i64) -> Option<i32> {
        if self.zone != zone {
            self.zone = zone;
            self.next = now + Duration::from_millis(200);
            self.last_change = now;
        }
        if self.position != position {
            self.position = position;
            self.last_change = now;
        }
        if let Some(delta) = self.replay.take() {
            return Some(delta);
        }
        if now < self.next || now.duration_since(self.last_change) >= Duration::from_millis(1200) {
            return None;
        }
        let dir = zone?;
        self.next = now + STEP;
        Some(match dir {
            Direction::Up => WHEEL_DELTA / 4,
            Direction::Down => -WHEEL_DELTA / 4,
        })
    }
}

fn track(
    mut input: Input,
    client: RectI,
    plan: ScrollPlan,
    progress: &Progress,
    tx: mpsc::Sender<Update>,
    mut outline: Outline,
    worker: &std::thread::ScopedJoinHandle<'_, Result<Option<Region>, String>>,
) -> Result<(), String> {
    let start = Instant::now();
    let mut drive = Drive::new(start, plan.drive);
    let mut previous = None;
    loop {
        super::live::pump_messages();
        if worker.is_finished() || input.escape() {
            return Ok(());
        }
        let Some(point) = input.pointer() else {
            return Ok(());
        };
        let rect = selection(client, plan.anchor, point);
        let now = Instant::now();
        if !input.button_down() || now.duration_since(start) >= MAX_DURATION {
            let _ = tx.send(Update::Finish(rect));
            return Ok(());
        }
        if previous != Some(rect) {
            if tx.send(Update::Resize(rect)).is_err() {
                return Ok(());
            }
            previous = Some(rect);
        }
        outline.update(rect, progress.height.load(Ordering::Relaxed))?;
        let zone = edge_direction(rect, plan.anchor, point, client.top, client.bottom);
        if let Some(delta) = drive.tick(now, zone, progress.position.load(Ordering::Relaxed)) {
            input.wheel(delta)?;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}

pub(crate) fn scroll_region(plan: ScrollPlan, first: Region) -> Result<Option<Region>, String> {
    let Some(target) = target_under(plan.anchor) else {
        return Ok(Some(first));
    };
    activate(target);
    let Some(client) = client_rect(target) else {
        return Ok(Some(first));
    };
    let initial = selection(client, plan.anchor, plan.corner);
    if !super::super::rect_contains_i64(client, plan.anchor.x.into(), plan.anchor.y.into()) {
        return Ok(Some(first));
    }
    drop(first);
    let mut outline = Outline::new()?;
    outline.update(initial, initial.height() as i64)?;
    super::live::pump_messages();
    let progress = Progress {
        height: AtomicI64::new(initial.height() as i64),
        position: AtomicI64::new(0),
    };
    let (tx, rx) = mpsc::channel();
    let (ready, started) = mpsc::sync_channel(1);
    let id = target as usize;
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| collect(id, client, initial, rx, &progress, ready));
        let status = if started.recv().is_ok() {
            track(
                Input {
                    target,
                    anchor: plan.anchor,
                },
                client,
                plan,
                &progress,
                tx,
                outline,
                &worker,
            )
        } else {
            Ok(())
        };
        let image = worker
            .join()
            .map_err(|_| "Falló la lectura de la ventana")?;
        status?;
        image
    })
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
            edge_direction(selection, anchor, p(150, 490), 0, 500),
            Some(Direction::Down)
        );
        assert_eq!(
            edge_direction(selection, anchor, p(150, 520), 0, 500),
            Some(Direction::Down),
            "más allá del borde también desplaza"
        );
        // Puntero fuera de la zona.
        assert_eq!(edge_direction(selection, anchor, p(150, 400), 0, 500), None);
        // También se puede llegar al borde después de comenzar con la rueda.
        assert_eq!(
            edge_direction(r(100, 100, 300, 300), anchor, p(150, 490), 0, 500),
            Some(Direction::Down)
        );
        // Arrastre hacia arriba: el borde inferior no se activa.
        assert_eq!(
            edge_direction(selection, p(150, 490), p(150, 300), 0, 500),
            None
        );
        // Selección vacía.
        assert_eq!(
            edge_direction(r(0, 0, 0, 0), anchor, p(150, 490), 0, 500),
            None
        );
    }

    #[test]
    fn top_edge_can_begin_a_reverse_drag() {
        let selection = r(100, 100, 300, 500);
        let anchor = p(150, 300);
        let top = p(150, 5);

        assert_eq!(
            edge_direction(selection, anchor, top, 0, 520),
            Some(Direction::Up)
        );
        // Solo por encima del ancla y dentro de la zona superior.
        assert_eq!(edge_direction(selection, anchor, p(150, 40), 0, 520), None);
        assert_eq!(
            edge_direction(selection, p(150, 10), p(150, 40), 0, 520),
            None
        );
    }

    #[test]
    fn resize_across_anchor_and_clamp_to_negative_monitor() {
        let client = r(-800, -50, 0, 600);
        let anchor = p(-400, 200);
        assert_eq!(
            selection(client, anchor, p(-700, 80)),
            r(-700, 80, -400, 200)
        );
        assert_eq!(selection(client, anchor, p(200, 720)), r(-400, 200, 0, 600));
        assert_eq!(selection(client, anchor, anchor), r(-400, 200, -399, 201));
    }
    #[test]
    fn manual_wheel_replays_once_in_either_direction() {
        for d in [-120, 120, -30] {
            let now = Instant::now();
            let mut drive = Drive::new(now, ScrollDrive::Wheel(d));
            assert_eq!(drive.tick(now, None, 0), Some(d));
            assert_eq!(drive.tick(now + STEP, None, 0), None);
        }
    }
    #[test]
    fn edge_pulses_pause_resume_and_reverse() {
        let now = Instant::now();
        let mut drive = Drive::new(now, ScrollDrive::Edge);
        let mut tick = |ms, zone, pos| drive.tick(now + Duration::from_millis(ms), zone, pos);
        let down = Some(Direction::Down);
        let up = Some(Direction::Up);
        assert_eq!(tick(0, down, 0), None);
        assert_eq!(tick(200, down, 0), Some(-30));
        assert_eq!(tick(215, down, 0), None);
        assert_eq!(tick(240, down, 12), Some(-30));
        assert_eq!(tick(1500, down, 12), None);
        assert_eq!(tick(1600, None, 12), None);
        assert_eq!(tick(1700, up, 12), None);
        assert_eq!(tick(1900, up, 12), Some(30));
    }

    /// Ida y vuelta por la ruta de producción, con la selección hasta el borde.
    ///
    /// `cargo test hdr_window -- --ignored --nocapture`
    #[test]
    #[ignore = "necesita un monitor con HDR activo y muestra ventanas"]
    fn hdr_window_region_grows_with_the_colors_on_screen() {
        use crate::platform::capture::windows::hdr::window::tests::HdrPage;
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_MOUSEWHEEL};
        let page = HdrPage::open(true);
        let (id, client) = (page.hwnd, page.client);
        let selection = r(client.left, client.top + 50, client.right, client.bottom);
        let progress = Progress {
            height: AtomicI64::new(0),
            position: AtomicI64::new(0),
        };
        let (tx, rx) = mpsc::channel();
        let (ready, started) = mpsc::sync_channel(1);
        let region = std::thread::scope(|scope| {
            let worker = scope.spawn(|| collect(id, client, selection, rx, &progress, ready));
            started.recv().unwrap();
            for delta in [-120; 12].into_iter().chain([120; 4]) {
                // SAFETY: ventana de prueba viva; solo se copian escalares.
                unsafe {
                    PostMessageW(id as HWND, WM_MOUSEWHEEL, (delta as u16 as usize) << 16, 0)
                };
                std::thread::sleep(Duration::from_millis(100));
            }
            tx.send(Update::Finish(selection)).unwrap();
            worker.join().unwrap()
        })
        .unwrap()
        .unwrap();
        let step = i64::from(HdrPage::STEP);
        assert_eq!(progress.position.load(Ordering::Relaxed), 8 * step);
        assert_eq!(
            region.height as i32,
            selection.height() + 12 * HdrPage::STEP
        );
        HdrPage::assert_rows(&region.rgba, region.width, 50);
    }
}
