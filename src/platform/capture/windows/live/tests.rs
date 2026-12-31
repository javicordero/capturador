use super::surface::Reader;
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
    // Esperando el clic se ignoran rueda y botón arriba.
    assert_eq!(machine.on_event(wheel(120)), LiveAction::Ignore);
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
fn escape_before_press_cancels_without_choosing_a_window() {
    let mut machine = LiveMachine::new();
    assert_eq!(machine.on_event(LiveEvent::Escape), LiveAction::Cancel);
    assert_eq!(machine.on_event(down()), LiveAction::Ignore);
}

#[test]
fn machine_escape_cancels_and_a_second_down_does_not_restart() {
    let mut machine = LiveMachine::new();
    assert_eq!(machine.on_event(down()), LiveAction::Start { x: 0, y: 0 });
    assert_eq!(machine.on_event(down()), LiveAction::Ignore);
    assert_eq!(machine.on_event(LiveEvent::Escape), LiveAction::Cancel);
    assert_eq!(machine.on_event(LiveEvent::ButtonUp), LiveAction::Ignore);
    assert_eq!(machine.on_event(down()), LiveAction::Ignore);
}

// --- hilo de hooks: la cola llega a la sesión en orden --------------------

#[test]
fn the_pump_drains_queued_hook_events_in_order() {
    HOOK_EVENTS.with(|queue| queue.borrow_mut().clear());
    push_hook_event(LiveEvent::ButtonDown { x: 1, y: 2 });
    push_hook_event(LiveEvent::Wheel {
        delta: -120,
        horizontal: false,
    });
    let (tx, rx) = channel();
    drain_hook_events(&tx);
    assert_eq!(rx.try_recv(), Ok(LiveEvent::ButtonDown { x: 1, y: 2 }));
    assert_eq!(
        rx.try_recv(),
        Ok(LiveEvent::Wheel {
            delta: -120,
            horizontal: false
        })
    );
    assert!(rx.try_recv().is_err());
    assert!(HOOK_EVENTS.with(|queue| queue.borrow().is_empty()));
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
            let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut TestWindowState;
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

    fn with_steps(steps: impl IntoIterator<Item = (Option<Box<dyn FnOnce()>>, LiveEvent)>) -> Self {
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
fn a_gdi_window_is_read_with_bitblt_and_keeps_the_fast_reader() {
    let window = TestWindow::create(9, 120).expect("ventana de prueba");
    let mut surface =
        Surface::new(window.hwnd, TEST_WIDTH as u32, TEST_HEIGHT as u32).expect("superficie");
    let frame = surface.sample().expect("muestra");
    assert_eq!(frame.rgba, expected_content(window.tag(), 0, VISIBLE_ROWS));
    // Con contenido por BitBlt no se gasta PrintWindow.
    assert_eq!(surface.reader(), Reader::BitBlt);
}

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
    let result = run_session(&mut targets, &mut input, test_config()).expect("sesión sin error");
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
    let saved = super::super::super::save_scroll_result_to(result, &directory).expect("entrega");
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

/// Rueda dosificada: da tiempo a que la página dibuje cada avance.
struct PacedInput {
    start: Instant,
    events: VecDeque<(u64, LiveEvent)>,
}

impl LiveInput for PacedInput {
    fn next_event(&mut self) -> Option<LiveEvent> {
        let &(at, event) = self.events.front()?;
        if self.start.elapsed() < Duration::from_millis(at) {
            return None;
        }
        self.events.pop_front();
        Some(event)
    }
}

/// `cargo test hdr_window -- --ignored --nocapture`
#[test]
#[ignore = "necesita un monitor con HDR activo y muestra ventanas"]
fn hdr_window_is_stitched_with_the_colors_on_screen() {
    use crate::platform::capture::windows::hdr::window::tests::HdrPage;
    for rounded in [true, false] {
        let page = HdrPage::open(rounded);
        let hwnd = page.hwnd as HWND;
        let client = page.client;
        assert!(
            Surface::new(hwnd, client.width_u32(), client.height_u32())
                .unwrap()
                .reads_hdr()
        );
        let steps = 14;
        let mut events = VecDeque::from([(0, down())]);
        events.extend((0..steps).map(|step| (400 + step * 80, wheel(-120))));
        events.push_back((400 + steps * 80 + 200, LiveEvent::ButtonUp));
        let mut input = PacedInput {
            start: Instant::now(),
            events,
        };
        let mut targets = TestTargets::new(Rc::new(Cell::new(hwnd)));
        let region = run_session(&mut targets, &mut input, test_config())
            .expect("sesión sin error")
            .expect("imagen");
        assert_eq!(
            region.height as i32,
            client.height() + steps as i32 * HdrPage::STEP
        );
        HdrPage::assert_rows(&region.rgba, region.width, 0);
    }
}
