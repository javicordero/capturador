//! Una sesión de portal, un selector de Rune y el mismo acumulador que Windows.
//! El compositor solo comparte píxeles. Nunca se intercepta ni inyecta la rueda.
use super::State;
use crate::platform::capture::{
    Region,
    stitching::{Frame, FrameStitcher, PushOutcome},
};
use crate::preferences::{self, Language};
use anyhow::{Context, Result, bail, ensure};
use desktop_capture::{Frames, Source, with_sources};
use desktop_region::Crop;
use rune::{App, AppHandle, AppSpec, Cx, El, Pixels, SharedWindowSpec, Tx, col, row, text};
use std::{
    sync::mpsc::{self, Sender, TryRecvError},
    time::{Duration, Instant},
};

enum Command {
    Start(Crop),
    Finish,
    Cancel,
}

pub(super) struct Controls {
    preview: Option<Pixels>,
    crop: Crop,
    height: u32,
    unmatched: bool,
    send: Sender<Command>,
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
        let selector = desktop_region::select_pixels(
            pixels,
            crop,
            (w - 40., h - 130.),
            accent,
            |s: &mut State, next, released, tx| {
                if let Some(c) = &mut s.scroll {
                    c.crop = next;
                    if released && next.width > 0 && next.height > 0 && c.preview.take().is_some() {
                        let _ = c.send.send(Command::Start(next));
                        tx.resize_window((540., 166.));
                    }
                }
            },
        );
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
    handle.update(move |s, _| {
        s.scroll = Some(Controls {
            preview: Some(pixels),
            crop: Crop {
                frame: (w, h),
                ..Default::default()
            },
            height: 0,
            unmatched: false,
            send,
        });
    });
    let window = handle.open_shared_window(
        SharedWindowSpec::new("scroll", "Capturador", (820., 560.), view)
            .min_size((480., 150.))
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
    let run = || -> Result<Option<Region>> {
        let crop = match rx.recv_timeout(Duration::from_secs(180)) {
            Ok(Command::Start(c)) => c,
            Err(mpsc::RecvTimeoutError::Timeout) => bail!("Selection timeout"),
            _ => return Ok(None),
        };
        let mut stitch = ScrollCapture::new(crop);
        first
            .with_rgba(|_, _, bytes| stitch.fold(w, h, bytes))
            .context("Missing preview")??;
        drop(first);
        let mut last = (0, false);
        let mut advanced = Instant::now();
        let mut fast = false;
        let mut sampled = Instant::now();
        loop {
            match rx.try_recv() {
                Ok(Command::Finish) => break,
                Ok(Command::Cancel) | Err(TryRecvError::Disconnected) => return Ok(None),
                _ => {}
            }
            ensure!(
                advanced.elapsed() < Duration::from_secs(300),
                "Scroll: timeout"
            );
            let status = (stitch.image.height(), stitch.unmatched);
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
            let before = stitch.image.height();
            sampled = frames
                .poll_for(delay, |fw, fh, b| {
                    let at = Instant::now();
                    stitch.fold(fw, fh, b)?;
                    Ok(at)
                })?
                .unwrap_or_else(Instant::now);
            let added = stitch.image.height() - before;
            if added > 0 {
                fast = added * 8 >= crop.height as u32;
                advanced = Instant::now();
            }
        }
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
            });
            let mut rt = rune::Runtime::new(s, view, (820., 560.), rune::Env::new(dark, 1.25));
            rt.frame(0.);
            let (x, y) = rt.find("preview").unwrap();
            rt.pointer_down(x - 80., y - 60.);
            rt.pointer_move(x + 80., y + 60.);
            assert!(rx.try_recv().is_err());
            rt.pointer_up(x + 80., y + 60.);
            rt.frame(0.);
            assert!(rt.find("start").is_none());
            assert!(rt.find("finish").is_some());
            assert!(matches!(rx.try_recv(),Ok(Command::Start(c)) if c.width>0 && c.height>0));
            rt.update(|s, _| s.scroll.as_mut().unwrap().height = 640);
            rt.frame(0.);
            rt.click("finish");
            assert!(matches!(rx.try_recv(), Ok(Command::Finish)));
            rt.click("cancel");
            assert!(matches!(rx.try_recv(), Ok(Command::Cancel)));
        }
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
