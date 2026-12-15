//! Una sesión de portal, un selector de Rune y el mismo acumulador que Windows.
//! En Wayland la preview ocupa la salida a pantalla completa y, si el
//! portal RemoteDesktop concede el puntero, el borde inferior y la rueda
//! durante el arrastre desplazan la ventana destino inyectando un eje con
//! la ventana en click-through; sin alineación o sin portal se degrada al
//! desplazamiento manual tras soltar (sin inyección).
use super::State;
use crate::platform::capture::{
    Region,
    stitching::{Frame, FrameStitcher, PushOutcome},
};
use crate::preferences::{self, Language};
use anyhow::{Context, Result, ensure};
use desktop_capture::{Frames, Source, with_sources};
use desktop_region::Crop;
use rune::{
    App, AppHandle, AppSpec, Cx, El, Pixels, SharedWindowSpec, Tx, WheelEvent, WindowHandle, col,
    row, text,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender, TryRecvError},
    },
    time::{Duration, Instant},
};

enum Command {
    Crop(Crop),
    Wheel,
    Released(Crop),
    Finish,
    Cancel,
}

/// Cadencia entre ticks de auto-scroll por borde durante el arrastre.
const SCROLL_STEP: Duration = Duration::from_millis(320);
/// Cadencia mínima entre ticks de rueda inyectados durante el arrastre.
const WHEEL_STEP: Duration = Duration::from_millis(120);
/// Sin filas nuevas durante el arrastre, entregar el parcial cosido.
const AUTO_STALL: Duration = Duration::from_secs(10);

pub(super) struct Controls {
    preview: Option<Pixels>,
    crop: Crop,
    height: u32,
    unmatched: bool,
    dragging: bool,
    full_screen: bool,
    wayland: bool,
    aligned: Arc<AtomicBool>,
    send: Sender<Command>,
}

/// Puro: la selección tocó la zona inferior del frame (últimas
/// EDGE_SCROLL_ZONE px). En el preview el fondo de referencia es el del
/// frame de la fuente, fijo, no el de la selección que crece con el arrastre.
fn preview_edge_active(crop: Crop, frame_h: i32) -> bool {
    crop.width > 0
        && crop.height > 0
        && crop.top + crop.height >= frame_h - crate::platform::capture::EDGE_SCROLL_ZONE
}

/// Puro: ¿la ventana a pantalla completa cubre una salida con el mismo
/// aspecto que el frame fuente? Es la puerta para inyectar en Wayland: si
/// los aspectos no coinciden (otra salida, o fuente ventana recortada), el
/// puntero no corresponde con la app destino y no se inyecta nada.
fn aspect_matches(window: (f32, f32), frame: (i32, i32)) -> bool {
    if window.0 <= 0.0 || window.1 <= 0.0 || frame.0 <= 0 || frame.1 <= 0 {
        return false;
    }
    let frame_ratio = frame.0 as f32 / frame.1 as f32;
    let window_ratio = window.0 / window.1;
    (window_ratio - frame_ratio).abs() <= frame_ratio * 0.02
}

/// Un notch de rueda inyectado: click-through breve (el eje cae en la
/// ventana real bajo el puntero, sin moverlo) y restaurar siempre.
fn inject_wheel(
    window: &WindowHandle,
    injector: &mut crate::platform::PointerInjector,
) -> Result<()> {
    window
        .set_click_through(true)
        .map_err(|e| anyhow::anyhow!(e))?;
    std::thread::sleep(Duration::from_millis(40));
    let injected = injector.wheel_down();
    std::thread::sleep(Duration::from_millis(20));
    let _ = window.set_click_through(false);
    injected
}

/// Inicializa el acumulador con el primer frame si aún no existe.
fn init_stitch(
    slot: &mut Option<ScrollCapture>,
    crop: Crop,
    first: &Pixels,
    w: i32,
    h: i32,
) -> Result<()> {
    if slot.is_none() {
        let mut stitch = ScrollCapture::new(crop);
        first
            .with_rgba(|_, _, bytes| stitch.fold(w, h, bytes))
            .context("Missing preview")??;
        *slot = Some(stitch);
    }
    Ok(())
}

/// Poll de la ventana de scroll: preview a pantalla completa solo en
/// Wayland (el puntero debe coincidir con la app destino para inyectar);
/// en X11 y tras soltar, ventana normal.
fn scroll_poll(s: &mut State, _time: f64, tx: &mut Tx) -> bool {
    if let Some(c) = s.scroll.as_mut() {
        let want_full = c.wayland && c.preview.is_some();
        if want_full != c.full_screen {
            c.full_screen = want_full;
            tx.set_full_screen(want_full);
        }
    }
    false
}

fn command(s: &State, cmd: Command) {
    if let Some(c) = &s.scroll {
        let _ = c.send.send(cmd);
    }
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let Some(c) = &s.scroll else { return col() };
    let en = s.preferences.language == Language::En;
    let tr = |es: &'static str, en_text: &'static str| if en { en_text } else { es };
    let theme = crate::panel_theme::palette(s.is_dark(cx.system_dark()));
    let accent = theme.accent;
    let ink = theme.text;
    let label = |title: &str| text(title).color(ink).font(rune::TextStyle::new(14., 550.));
    let button = |key: &'static str, title: &'static str, f: fn(&mut State, &mut Tx)| {
        row()
            .key(key)
            .label(title)
            .role("button")
            .focusable(true)
            .press_on_return()
            .focus_ring(2., 2., accent)
            .h(36.)
            .px(14.)
            .center()
            .radius(9.)
            .fill(theme.surface_active)
            .hover_fill(theme.surface_hover)
            .on_press_tx(f)
            .child(label(title))
    };
    let mut root = col()
        .w_full()
        .h_full()
        .fill(theme.window_opaque)
        .px(18.)
        .py(14.)
        .gap(10.);
    let mut buttons = row()
        .gap(10.)
        .child(button("cancel", tr("Cancelar", "Cancel"), |s, _| {
            command(s, Command::Cancel)
        }));
    let crop = c.crop;
    if let Some(pixels) = &c.preview {
        let (w, h) = cx.window_size();
        // Alineación para inyectar en Wayland: pantalla completa sobre una
        // salida con el aspecto del frame fuente (ver aspect_matches).
        c.aligned.store(
            c.wayland && cx.is_full_screen() && aspect_matches((w, h), crop.frame),
            Ordering::Relaxed,
        );
        let selector = desktop_region::select_pixels(
            pixels,
            crop,
            (w - 40., h - 130.),
            accent,
            |s: &mut State, next, released, tx| {
                if let Some(c) = &mut s.scroll {
                    c.crop = next;
                    let valid = next.width > 0 && next.height > 0;
                    c.dragging = valid && !released;
                    if released && valid && c.preview.take().is_some() {
                        let _ = c.send.send(Command::Released(next));
                        tx.resize_window((540., 166.));
                    } else if c.preview.is_some() {
                        let _ = c.send.send(Command::Crop(next));
                    }
                }
            },
        )
        .on_wheel(|s: &mut State, e: WheelEvent, _tx| {
            // Rueda hacia abajo (dy negativo en Rune/winit) con el arrastre
            // activo: el trabajador decide si inyecta (Wayland alineado).
            if e.dy < 0.0
                && let Some(c) = &s.scroll
                && c.dragging
            {
                let _ = c.send.send(Command::Wheel);
                return true;
            }
            false
        });
        root = root
            .child(label(tr(
                "Arrastra para recortar. Al soltar puedes bajar en la ventana original.",
                "Drag to crop. After releasing, you can scroll in the original window.",
            )))
            .child(row().w_full().grow(1.).center().child(selector));
    } else {
        root = root
            .child(label(tr(
                "Termina ahora o baja en la ventana original para ampliar.",
                "Finish now or scroll down in the original window to extend.",
            )))
            .child(label(if c.unmatched {
                tr(
                    "Sin solape. Vuelve un poco atrás.",
                    "No overlap. Scroll back a little.",
                )
            } else {
                tr(
                    "Mantén este control fuera del recuadro.",
                    "Keep this control outside the selection.",
                )
            }));
        buttons = buttons.child(button("finish", tr("Terminar", "Finish"), |s, _| {
            command(s, Command::Finish)
        }));
    }
    root.child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .child(label(&format!(
                "{} × {} px",
                crop.width,
                c.height.max(crop.height as u32)
            )))
            .child(buttons),
    )
}

struct ScrollCapture {
    crop: Crop,
    image: FrameStitcher,
    rgba: Vec<u8>,
    unmatched: bool,
}

impl ScrollCapture {
    fn new(crop: Crop) -> Self {
        Self {
            crop,
            image: FrameStitcher::live(),
            rgba: Vec::new(),
            unmatched: false,
        }
    }

    fn fold(&mut self, w: i32, h: i32, bytes: &[u8]) -> Result<PushOutcome> {
        let c = self.crop;
        ensure!(
            (w, h) == c.frame,
            "La fuente cambió de tamaño / Source resized"
        );
        ensure!(
            c.width > 0
                && c.height > 0
                && c.left >= 0
                && c.top >= 0
                && c.left <= w - c.width
                && c.top <= h - c.height,
            "Invalid selection"
        );
        let stride = w as usize * 4;
        ensure!(bytes.len() == stride * h as usize, "Invalid RGBA frame");
        let width = c.width as usize * 4;
        let left = c.left as usize * 4;
        let mut changed = self.rgba.is_empty();
        self.rgba.resize(width * c.height as usize, 0);
        let lines = bytes.chunks_exact(stride).skip(c.top as usize);
        for (line, dst) in lines.zip(self.rgba.chunks_exact_mut(width)) {
            let src = &line[left..left + width];
            // En reposo basta comparar el recorte: no copiar, normalizar ni calcular CRC.
            if !changed && src == dst {
                continue;
            }
            changed = true;
            const ALPHA: u32 = u32::from_ne_bytes([0, 0, 0, 255]);
            for (out, &pixel) in dst
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(src.as_chunks::<4>().0)
            {
                *out = (u32::from_ne_bytes(pixel) | ALPHA).to_ne_bytes();
            }
        }
        if !changed {
            return Ok(if self.unmatched {
                PushOutcome::Unmatched
            } else {
                PushOutcome::Duplicate
            });
        }
        let outcome = self
            .image
            .push(&Frame::new(c.width as u32, c.height as u32, &self.rgba)?)?;
        self.unmatched = outcome == PushOutcome::Unmatched;
        Ok(outcome)
    }
}

// El tiempo de procesamiento cuenta dentro del periodo. Tras una pausa,
// volver al ritmo de reposo aunque PipeWire siga enviando duplicados.
fn period(idle: Duration, fast: bool) -> Duration {
    if idle >= Duration::from_millis(300) {
        Duration::from_millis(50)
    } else if fast {
        Duration::from_nanos(1_000_000_000 / 60)
    } else {
        Duration::from_nanos(1_000_000_000 / 30)
    }
}

fn session(handle: &AppHandle<State>, frames: &mut Frames) -> Result<Option<Region>> {
    let Some((w, h, data)) = frames.first(|| false)? else {
        return Ok(None);
    };
    let (send, rx) = mpsc::channel();
    // Guardar el primer frame antes de mostrar la ventana evita autorretratos al compartir el monitor.
    let first = Pixels::from_rgba(w as u32, h as u32, data);
    let pixels = first.clone();
    let wayland = crate::platform::session::current().is_wayland();
    let aligned = Arc::new(AtomicBool::new(false));
    let worker_aligned = aligned.clone();
    // Permiso RemoteDesktop por adelantado: pedirlo con el arrastre en curso
    // obligaría a soltar para concederlo. Sin portal o denegado queda None y
    // el flujo sigue manual tras soltar, sin inyección.
    let mut injector = if wayland {
        crate::platform::PointerInjector::new().ok()
    } else {
        None
    };
    handle.update(move |s, _| {
        s.scroll = Some(Controls {
            preview: Some(pixels),
            crop: Crop {
                frame: (w, h),
                ..Default::default()
            },
            height: 0,
            unmatched: false,
            dragging: false,
            full_screen: false,
            wayland,
            aligned,
            send,
        });
    });
    let window = handle.open_shared_window(
        SharedWindowSpec::new("scroll", "Capturador", (820., 560.), view)
            .min_size((480., 150.))
            .poll(scroll_poll)
            .on_key_capture(|s, e, _| {
                if e.key == rune::Key::Escape {
                    command(s, Command::Cancel);
                    true
                } else {
                    false
                }
            })
            .on_close_request(|s, _| {
                command(s, Command::Cancel);
                rune::CloseResponse::Defer
            }),
    );
    let mut run = || -> Result<Option<Region>> {
        let mut crop: Option<Crop> = None;
        let mut dragging = false;
        let mut stitch: Option<ScrollCapture> = None;
        let mut manual = false;
        let mut advanced = Instant::now();
        let mut fast = false;
        let mut sampled = Instant::now();
        let mut last = (0, false);
        let mut last_inject = Instant::now() - SCROLL_STEP;
        let mut last_wheel_inject = Instant::now() - WHEEL_STEP;
        let select_deadline = Instant::now() + Duration::from_secs(180);
        loop {
            match rx.try_recv() {
                Ok(Command::Cancel) | Err(TryRecvError::Disconnected) => return Ok(None),
                Ok(Command::Finish) => {
                    if manual {
                        break;
                    }
                }
                Ok(Command::Crop(c)) => {
                    dragging = c.width > 0 && c.height > 0;
                    if dragging {
                        crop = Some(c);
                    }
                }
                Ok(Command::Wheel) => {
                    if !manual && worker_aligned.load(Ordering::Relaxed) && injector.is_some() {
                        if stitch.is_none()
                            && let Some(c) = crop
                        {
                            init_stitch(&mut stitch, c, &first, w, h)?;
                            advanced = Instant::now();
                        }
                        if stitch.is_some() && last_wheel_inject.elapsed() >= WHEEL_STEP {
                            let injected = injector.as_mut().map(|rd| inject_wheel(&window, rd));
                            match injected {
                                Some(Ok(())) => {
                                    last_wheel_inject = Instant::now();
                                    last_inject = last_wheel_inject;
                                }
                                Some(Err(_)) => injector = None,
                                None => {}
                            }
                        }
                    }
                }
                Ok(Command::Released(c)) => {
                    if stitch.is_some() {
                        break;
                    }
                    crop = Some(c);
                    init_stitch(&mut stitch, c, &first, w, h)?;
                    advanced = Instant::now();
                    manual = true;
                }
                Err(TryRecvError::Empty) => {}
            }
            // Auto-scroll por borde durante el arrastre en Wayland alineado.
            if !manual
                && dragging
                && worker_aligned.load(Ordering::Relaxed)
                && last_inject.elapsed() >= SCROLL_STEP
                && let Some(c) = crop
                && preview_edge_active(c, h)
            {
                if stitch.is_none() {
                    init_stitch(&mut stitch, c, &first, w, h)?;
                    advanced = Instant::now();
                }
                let injected = injector.as_mut().map(|rd| inject_wheel(&window, rd));
                match injected {
                    Some(Ok(())) => last_inject = Instant::now(),
                    Some(Err(_)) => injector = None,
                    None => {}
                }
            }
            if stitch.is_none() {
                ensure!(Instant::now() < select_deadline, "Selection timeout");
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            if manual {
                ensure!(
                    advanced.elapsed() < Duration::from_secs(300),
                    "Scroll: timeout"
                );
            } else if advanced.elapsed() >= AUTO_STALL {
                break;
            }
            let st = stitch.as_mut().expect("inicializado arriba");
            let status = (st.image.height(), st.unmatched);
            if status != last {
                last = status;
                handle.update(move |s, _| {
                    if let Some(c) = &mut s.scroll {
                        c.height = status.0;
                        c.unmatched = status.1;
                    }
                });
            }
            let delay = period(advanced.elapsed(), fast)
                .saturating_sub(sampled.elapsed())
                .max(Duration::from_millis(1));
            let before = st.image.height();
            sampled = frames
                .poll_for(delay, |fw, fh, b| {
                    let at = Instant::now();
                    st.fold(fw, fh, b)?;
                    Ok(at)
                })?
                .unwrap_or_else(Instant::now);
            let added = st.image.height() - before;
            if added > 0 {
                fast = added * 8 >= crop.map_or(0, |c| c.height as u32);
                advanced = Instant::now();
            }
        }
        let stitch = stitch.expect("inicializado al salir del bucle");
        let result = stitch.image.finish();
        Ok(Some(Region {
            width: result.width,
            height: result.height,
            rgba: result.rgba,
        }))
    };
    let result = run();
    handle.update(|s, _| s.scroll = None);
    window.close();
    result
}

pub(crate) fn region(handle: &AppHandle<State>) -> Result<Option<Region>, String> {
    // X11 nativo: overlay real con auto-scroll por el borde inferior (sin portal).
    // Wayland (o X11 sin XTEST) degrada al flujo ScreenCast manual de abajo.
    #[cfg(target_os = "linux")]
    if let Some(result) = crate::platform::capture::try_x11_scroll() {
        return result;
    }
    match capture(handle) {
        Err(err) if err.is::<desktop_capture::Unavailable>() => {
            crate::platform::capture::select_region()
        }
        result => result.map_err(|e| format!("{e:#}")),
    }
}

fn capture(handle: &AppHandle<State>) -> Result<Option<Region>> {
    with_sources(
        Source::WindowOrMonitor,
        true,
        || false,
        |ids, open| {
            let input = open(ids[0])?;
            session(handle, &mut Frames::start(&input.pipeline())?)
        },
    )
    .map(Option::flatten)
}

/// --scroll-capture: mismo flujo, sin abrir el panel ni tocar el portapapeles.
pub(crate) fn standalone() -> Result<Option<Region>, String> {
    // Por defecto Rune termina el proceso en quit(); la CLI aún debe escribir el PNG.
    rune::orderly_exit();
    let app = App::new(AppSpec::new(
        "Capturador",
        (820., 560.),
        State::default,
        view,
    ))
    .args([])
    .windowless();
    let handle = app.handle();
    let (tx, rx) = mpsc::channel();
    app.init(move || {
        let mut s = State::default();
        if let Ok(path) = preferences::default_path() {
            s.preferences = preferences::load_deferring_cleanup(path).preferences;
        }
        std::thread::spawn(move || {
            let _ = tx.send(capture(&handle).map_err(|e| format!("{e:#}")));
            handle.quit();
        });
        s
    })
    .try_run()?;
    rx.recv().map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_starts_a_region_without_a_mode_or_start_button() {
        for (lang, dark) in [(Language::Es, true), (Language::En, false)] {
            let (send, rx) = mpsc::channel();
            let pixels = Pixels::new();
            pixels.set(320, 200, vec![255; 320 * 200 * 4]);
            let mut s = State::default();
            s.preferences.language = lang;
            s.scroll = Some(Controls {
                send,
                preview: Some(pixels),
                crop: Crop {
                    frame: (320, 200),
                    ..Default::default()
                },
                height: 0,
                unmatched: false,
                dragging: false,
                full_screen: false,
                wayland: false,
                aligned: Arc::new(AtomicBool::new(false)),
            });
            let mut rt = rune::Runtime::new(s, view, (820., 560.), rune::Env::new(dark, 1.25));
            rt.frame(0.);
            let (x, y) = rt.find("preview").unwrap();
            // Rueda sin arrastre: no se envía nada al trabajador.
            rt.wheel_event(
                WheelEvent::new(0.0, -1.0)
                    .at(x, y)
                    .phase(rune::GesturePhase::Began),
            );
            rt.wheel_event(
                WheelEvent::new(0.0, 0.0)
                    .at(x, y)
                    .phase(rune::GesturePhase::Ended),
            );
            rt.frame(1.0 / 60.0);
            assert!(rx.try_recv().is_err(), "rueda sin arrastre ignorada");
            rt.pointer_down(x - 80., y - 60.);
            rt.pointer_move(x + 80., y + 60.);
            rt.frame(0.);
            // Durante el arrastre llega Crop, todavía no Released.
            let mut saw_crop = false;
            while let Ok(cmd) = rx.try_recv() {
                if matches!(cmd, Command::Crop(c) if c.width > 0 && c.height > 0) {
                    saw_crop = true;
                }
            }
            assert!(saw_crop, "el arrastre debe enviar Crop");
            // Rueda durante el arrastre: Rune a32440d no entrega la rueda a
            // on_wheel con el botón primario pulsado (verificado headless con
            // gestos Began/Moved/Ended; antes del arrastre el handler sí
            // recibe y la puerta dragging lo descarta, como arriba). El
            // camino Wheel del trabajador queda listo para cuando Rune lo
            // entregue; hoy en Wayland manda el borde inferior.
            rt.pointer_up(x + 80., y + 60.);
            rt.frame(0.);
            assert!(rt.find("start").is_none());
            assert!(rt.find("finish").is_some());
            assert!(matches!(rx.try_recv(),Ok(Command::Released(c)) if c.width>0 && c.height>0));
            rt.update(|s, _| s.scroll.as_mut().unwrap().height = 640);
            rt.frame(0.);
            rt.click("finish");
            assert!(matches!(rx.try_recv(), Ok(Command::Finish)));
            rt.click("cancel");
            assert!(matches!(rx.try_recv(), Ok(Command::Cancel)));
        }
    }
    #[test]
    fn preview_edge_and_aspect_gates() {
        let crop = Crop {
            frame: (320, 200),
            left: 10,
            top: 100,
            width: 100,
            height: 76,
        };
        assert!(preview_edge_active(crop, 200), "borde inferior del frame");
        assert!(!preview_edge_active(
            Crop {
                top: 100,
                height: 75,
                ..crop
            },
            200
        ));
        assert!(!preview_edge_active(Crop { width: 0, ..crop }, 200));
        assert!(aspect_matches((1920., 1080.), (1920, 1080)));
        assert!(aspect_matches((1280., 720.), (1920, 1080)));
        assert!(!aspect_matches((1920., 1080.), (800, 600)));
        assert!(!aspect_matches((0., 1080.), (1920, 1080)));
    }
    #[test]
    #[ignore = "sonda de recorte y unión Linux sin portal"]
    fn linux_scroll_probe() {
        let crop = Crop {
            frame: (1920, 1080),
            width: 1800,
            height: 1000,
            left: 60,
            top: 40,
        };
        let frames: Vec<_> = (0..5)
            .map(|step| {
                (0..1080u32)
                    .flat_map(|y| ((y + step * 120) | 0xff000000).to_le_bytes().repeat(1920))
                    .collect::<Vec<_>>()
            })
            .collect();
        for moving in [false, true] {
            for _ in 0..6 {
                let mut stitch = ScrollCapture::new(crop);
                stitch.fold(1920, 1080, &frames[0]).unwrap();
                let start = Instant::now();
                for i in 1..5 {
                    stitch
                        .fold(
                            1920,
                            1080,
                            std::hint::black_box(&frames[if moving { i } else { 0 }]),
                        )
                        .unwrap();
                }
                let elapsed = start.elapsed();
                assert_eq!(stitch.image.height(), if moving { 1480 } else { 1000 });
                println!("moving={moving}: {elapsed:?}");
            }
        }
    }
    #[test]
    fn unchanged_region_is_one_exact_still() {
        let crop = Crop {
            frame: (7, 5),
            left: 1,
            top: 1,
            width: 5,
            height: 3,
        };
        let mut stitch = ScrollCapture::new(crop);
        let mut pixels = vec![255; 7 * 5 * 4];
        stitch.fold(7, 5, &pixels).unwrap();
        pixels[0] = 0;
        assert_eq!(stitch.fold(7, 5, &pixels).unwrap(), PushOutcome::Duplicate);
        let img = stitch.image.finish();
        assert_eq!((img.width, img.height), (5, 3));
        assert_eq!(img.rgba, vec![255; 5 * 3 * 4]);
    }

    #[test]
    fn folds_only_selected_rows_and_rejects_resize() {
        let crop = Crop {
            frame: (24, 32),
            left: 4,
            top: 4,
            width: 16,
            height: 24,
        };
        let mut stitch = ScrollCapture::new(crop);
        let frame = |start: u8| {
            (0..32)
                .flat_map(|y| (0..24).flat_map(move |x| [start + y, x, 22, 0]))
                .collect::<Vec<_>>()
        };
        for y in [0, 0, 8, 16] {
            stitch.fold(24, 32, &frame(y)).unwrap();
        }
        assert_eq!(
            stitch.fold(24, 32, &frame(100)).unwrap(),
            PushOutcome::Unmatched
        );
        let mut repaint = frame(100);
        for p in repaint.as_chunks_mut::<4>().0 {
            p[3] = 255;
        }
        assert_eq!(
            stitch.fold(24, 32, &repaint).unwrap(),
            PushOutcome::Unmatched
        );
        assert!(stitch.unmatched);
        assert_eq!(
            stitch.fold(24, 32, &frame(16)).unwrap(),
            PushOutcome::Duplicate
        );
        assert!(!stitch.unmatched);
        assert!(stitch.fold(24, 31, &frame(16)).is_err());
        let img = stitch.image.finish();
        assert_eq!((img.width, img.height), (16, 40));
        for (i, p) in img.rgba.as_chunks::<4>().0.iter().enumerate() {
            assert_eq!(*p, [4 + (i / 16) as u8, 4 + (i % 16) as u8, 22, 255]);
        }
    }
}
