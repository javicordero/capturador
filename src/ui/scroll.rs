//! Selector y captura continua con el portal de escritorio.
//! El desplazamiento automático solo se habilita con un monitor y teclado autorizados.
use super::State;
use crate::platform::capture::{
    Region,
    stitching::{Frame, FrameStitcher, PushOutcome},
};
use crate::preferences::{self, Language};
use anyhow::{Context, Result, bail, ensure};
use desktop_capture::{Frames, Source, with_sources};
use desktop_region::Crop;
use rune::{
    App, AppHandle, AppSpec, Availability, Cx, DisplayTarget, El, KeyPolicy, OverlayHandle,
    OverlayInput, OverlayOptions, OverlayPlacement, OverlaySpec, Pixels, SharedWindowSpec, Tx, col,
    el, row, text,
};
use std::{
    sync::mpsc::{self, Sender, TryRecvError},
    time::{Duration, Instant},
};

mod kwin;
mod live;
use live::Live;

enum Command {
    Arm(Option<Instant>),
    Resize(Crop),
    Start(Crop),
    Live(Crop),
    Advance,
    Edge(bool),
    Unavailable,
    Finish,
    Cancel,
}

#[derive(Debug)]
struct OverlayUnavailable;
impl std::fmt::Display for OverlayUnavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("El overlay a pantalla completa no está disponible en este compositor")
    }
}
impl std::error::Error for OverlayUnavailable {}

const GAP: f32 = 4.;
const HOLD: Duration = Duration::from_millis(320);
const STEP: Duration = Duration::from_millis(160);

#[derive(Default)]
struct Extension {
    live: bool,
    edge: Option<Instant>,
    repeating: bool,
    wheel: f32,
    anchor_y: Option<i32>,
    bottom_margin: i32,
}

impl Extension {
    fn drag(&mut self, crop: Crop, at_edge: bool, send: &Sender<Command>) {
        let active = at_edge && crop.width > 0 && crop.height > 0;
        if self.live {
            if self.repeating != active {
                self.repeating = active;
                let _ = send.send(Command::Edge(active));
            }
        } else if active != self.edge.is_some() {
            self.edge = active.then(|| Instant::now() + HOLD);
            let _ = send.send(Command::Arm(self.edge));
        }
    }

    fn fire(&mut self, deadline: Instant, crop: Crop, send: &Sender<Command>) {
        if self.edge == Some(deadline) && !self.live {
            self.begin(crop, send);
            self.drag(crop, true, send);
        }
    }

    // Si el puntero toca el final del monitor, reservar espacio para
    // las dos líneas. La captura fija conserva la selección exacta.
    fn viewport(&self, mut crop: Crop) -> Crop {
        if self.live {
            crop.height = crop
                .height
                .min((crop.frame.1 - self.bottom_margin - crop.top).max(1));
        }
        crop
    }

    fn begin(&mut self, crop: Crop, send: &Sender<Command>) {
        if !self.live {
            self.live = true;
            self.edge = None;
            let _ = send.send(Command::Live(self.viewport(crop)));
        }
    }

    fn turn(&mut self, e: rune::WheelEvent, crop: Crop, send: &Sender<Command>) {
        // Un giro físico tras otra secuencia puede llegar marcado como inercia.
        if e.dy >= 0.
            || (e.momentum && e.ticks.is_none())
            || e.mods.ctrl
            || e.mods.shift
            || e.mods.alt
            || e.mods.logo
        {
            return;
        }
        self.wheel += e
            .ticks
            .map(f32::abs)
            .unwrap_or_else(|| if e.precise { -e.dy / 40. } else { 1. });
        if self.wheel >= 1. {
            let edge = self.edge.is_some();
            self.begin(crop, send);
            if edge {
                self.drag(crop, true, send);
            }
            for _ in 0..(self.wheel as u8).min(4) {
                let _ = send.send(Command::Advance);
            }
        }
        self.wheel = self.wheel.fract();
    }
}

struct OverlayState {
    windows: Vec<kwin::Window>,
    preview: Option<Pixels>,
    crop: Crop,
    extension: Extension,
    send: Sender<Command>,
}

fn overlay_unavailable(s: &mut OverlayState, availability: Availability, _: &mut Tx) {
    if availability == Availability::Unavailable {
        let _ = s.send.send(Command::Unavailable);
    }
}

fn overlay_display(monitor: Option<(i32, i32, i32, i32)>) -> DisplayTarget {
    if let Some((x, y, w, h)) = monitor {
        for display in rune::displays() {
            let b = display.native_bounds();
            if b[0].round() as i32 == x
                && b[1].round() as i32 == y
                && b[2].round() as i32 == w
                && b[3].round() as i32 == h
                && let Some(id) = display.id.clone()
            {
                return DisplayTarget::Id(id);
            }
        }
    }
    DisplayTarget::UnderPointer
}

// El monitor compartido incluye el panel de Plasma bajo la ventana maximizada.
fn edge_zone(height: f32) -> f32 {
    (height * 0.1).clamp(24., 72.)
}

fn overlay_view(s: &OverlayState, cx: &mut Cx<OverlayState>) -> El {
    let Some(pixels) = &s.preview else {
        return col().w_full().h_full();
    };
    let (w, h) = cx.window_size();
    let theme = crate::panel_theme::palette(cx.system_dark());
    let accent = theme.accent;
    let crop = s.extension.viewport(s.crop);
    if s.extension.live {
        let (fw, fh) = (crop.frame.0 as f32, crop.frame.1 as f32);
        let scale = (w / fw).min(h / fh).max(0.);
        // El borde queda fuera del recorte: sigue visible en pantalla y no
        // contamina los píxeles del PNG que se está cosiendo.
        let outline = el()
            .key("live-outline")
            .absolute(
                crop.left as f32 * scale - GAP,
                crop.top as f32 * scale - GAP,
            )
            .size(
                crop.width as f32 * scale + GAP * 2.,
                crop.height as f32 * scale + GAP * 2.,
            )
            .border(2., accent)
            .child(
                el().key("live-inner")
                    .absolute(2., 2.)
                    .size(
                        crop.width as f32 * scale + 2. * (GAP - 2.),
                        crop.height as f32 * scale + 2. * (GAP - 2.),
                    )
                    .border(
                        1.,
                        if accent.luminance() > 0.179 {
                            rune::Color::BLACK
                        } else {
                            rune::Color::WHITE
                        },
                    ),
            );
        let selector = el()
            .key("preview")
            .size(fw * scale, fh * scale)
            .cursor(rune::Cursor::Crosshair)
            .on_drag(|s: &mut OverlayState, d, _| {
                if d.cancelled() || d.w <= 0. || d.h <= 0. {
                    let _ = s.send.send(Command::Cancel);
                    return;
                }
                let coord =
                    |x: f32| ((x / d.w).clamp(0., 1.) * s.crop.frame.0 as f32).round() as i32;
                let (a, b) = (coord(d.start_x), coord(d.x));
                if a != b && (s.crop.left, s.crop.width) != (a.min(b), (a - b).abs()) {
                    s.crop.left = a.min(b);
                    s.crop.width = (a - b).abs();
                    let _ = s.send.send(Command::Resize(s.crop));
                }
                if d.phase == rune::Phase::Up {
                    let _ = s.send.send(Command::Finish);
                    return;
                }
                let y = (d.y / d.h * s.crop.frame.1 as f32).round() as i32;
                let edge = d.h - d.y <= edge_zone(d.h)
                    || s.windows.iter().any(|win| win.at_bottom(s.crop, y));
                s.extension.drag(s.crop, edge, &s.send);
            })
            .on_wheel(|s: &mut OverlayState, e, _| {
                if s.crop.width > 0 && s.crop.height > 0 {
                    s.extension.turn(e, s.crop, &s.send);
                }
                true
            })
            .on_secondary_press(|s: &mut OverlayState, _, _| {
                let _ = s.send.send(Command::Cancel);
            })
            .child(outline);
        return row().w_full().h_full().center().child(selector);
    }
    let selector = desktop_region::select_pixels(
        pixels,
        crop,
        (w, h),
        accent,
        move |s: &mut OverlayState, next, released, _| {
            let valid = next.width > 0 && next.height > 0;
            let live = s.extension.live;
            if released && (valid || live) {
                s.preview = None;
                let _ = s.send.send(if live {
                    Command::Finish
                } else {
                    Command::Start(next)
                });
                return;
            }
            if live && !valid {
                let _ = s.send.send(Command::Cancel);
                return;
            }
            if !live {
                let anchor = *s.extension.anchor_y.get_or_insert(next.top);
                s.crop = next;
                let scale = (w / next.frame.0 as f32).min(h / next.frame.1 as f32);
                s.extension.bottom_margin = (GAP / scale).ceil() as i32;
                let at_edge = (next.frame.1 - next.top - next.height) as f32 * scale
                    <= edge_zone(next.frame.1 as f32 * scale)
                    || s.windows
                        .iter()
                        .any(|win| win.at_bottom(next, next.top + next.height));
                s.extension
                    .drag(next, at_edge && next.top >= anchor, &s.send);
            }
        },
    )
    .cursor(rune::Cursor::Crosshair)
    .on_wheel(|s: &mut OverlayState, e, _| {
        if s.crop.width > 0 && s.crop.height > 0 && s.preview.is_some() {
            s.extension.turn(e, s.crop, &s.send);
        }
        true
    })
    .on_secondary_press(|s: &mut OverlayState, _, _| {
        let _ = s.send.send(Command::Cancel);
    });
    row().w_full().h_full().center().child(selector)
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
                    let valid = next.width > 0 && next.height > 0;
                    if released && valid && c.preview.take().is_some() {
                        let _ = c.send.send(Command::Start(next));
                        tx.resize_window((540., 166.));
                    }
                }
            },
        );
        let help = tr(
            "Arrastra para recortar. Al soltar puedes bajar en la ventana original.",
            "Drag to crop. After releasing, you can scroll in the original window.",
        );
        root = root
            .child(label(help))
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

// La rueda solicita un impulso. El borde mantiene el ritmo en el trabajador
// aunque Rune no reciba más eventos mientras el ratón está quieto.
#[derive(Default)]
struct Motion {
    wheel: u8,
    edge: bool,
}
fn extend(
    frames: &mut Frames,
    stitch: &mut Live,
    rx: &mpsc::Receiver<Command>,
    mut scroll: impl FnMut() -> Result<()>,
) -> Result<bool> {
    const STALL_STEPS: u32 = 8;
    let started = Instant::now();
    let mut next = started;
    let mut pending = Motion::default();
    frames.poll_for(Duration::ZERO, |_, _, _| Ok(()))?;
    let mut sent = false;
    let mut height = stitch.height();
    let mut stalled = 0;
    loop {
        if let Some(finish) = live_commands(rx, &mut pending, &mut stitch.crop) {
            if finish {
                // Recoger el último repintado sin generar más entradas.
                let end = Instant::now() + Duration::from_millis(250);
                while Instant::now() < end {
                    frames.poll_for(Duration::from_millis(16), |w, h, b| stitch.fold(w, h, b))?;
                }
            }
            return Ok(finish);
        }
        ensure!(
            started.elapsed() < Duration::from_secs(180),
            "Scroll: timeout"
        );
        if (pending.edge || pending.wheel > 0) && Instant::now() >= next {
            // Un repintado intermedio de Chrome puede perder el solape.
            // Seguir leyendo hasta recuperar contenido antes de avanzar.
            if stitch.unmatched && next.elapsed() < Duration::from_millis(450) {
                frames.poll_for(Duration::from_millis(16), |w, h, b| stitch.fold(w, h, b))?;
                continue;
            }
            if sent {
                if stitch.height() == height {
                    stalled += 1;
                } else {
                    stalled = 0;
                }
            }
            if stalled >= STALL_STEPS || stitch.unmatched {
                #[cfg(debug_assertions)]
                eprintln!(
                    "scroll: detenido; sin avance={stalled}, sin solape={}, altura={}",
                    stitch.unmatched,
                    stitch.height()
                );
                pending.edge = false;
                pending.wheel = 0;
                stalled = 0;
                sent = false;
                continue;
            }
            height = stitch.height();
            scroll()?;
            #[cfg(debug_assertions)]
            if !sent {
                eprintln!("scroll: inicio; borde={}", pending.edge);
            }
            sent = true;
            pending.wheel = pending.wheel.saturating_sub(1);
            next = Instant::now() + STEP;
        }
        frames.poll_for(Duration::from_millis(16), |w, h, b| stitch.fold(w, h, b))?;
    }
}

fn live_commands(
    rx: &mpsc::Receiver<Command>,
    pending: &mut Motion,
    crop: &mut Crop,
) -> Option<bool> {
    loop {
        match rx.try_recv() {
            Ok(Command::Advance) => pending.wheel = (pending.wheel + 1).min(4),
            Ok(Command::Resize(next)) => {
                crop.left = next.left;
                crop.width = next.width;
            }
            Ok(Command::Edge(active)) => pending.edge = active,
            Ok(Command::Finish) => return Some(true),
            Err(TryRecvError::Empty) => return None,
            _ => return Some(false),
        }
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
            Ok(Command::Unavailable) => return Err(OverlayUnavailable.into()),
            Err(mpsc::RecvTimeoutError::Timeout) => bail!("Selection timeout"),
            _ => return Ok(None),
        };
        let mut stitch = ScrollCapture::new(crop);
        first
            .with_rgba(|_, _, bytes| stitch.fold(w, h, bytes))
            .context("Missing preview")??;
        drop(first);
        {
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

fn overlay_session(
    handle: &AppHandle<State>,
    frames: &mut Frames,
    remote: &crate::platform::ScrollInjector,
) -> Result<Option<Region>> {
    let Some((w, h, mut data)) = frames.first(|| false)? else {
        return Ok(None);
    };
    for px in data.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    let (send, rx) = mpsc::channel();
    let monitor = remote.monitor_bounds();
    let windows = kwin::windows(monitor, (w, h), &data);
    let first = Pixels::from_rgba(w as u32, h as u32, data);
    let preview = first.clone();
    let overlay: OverlayHandle<OverlayState> = handle.overlay(move || {
        let state = OverlayState {
            windows,
            preview: Some(preview),
            crop: Crop {
                frame: (w, h),
                ..Default::default()
            },
            extension: Extension::default(),
            send,
        };
        let spec = OverlaySpec {
            interactive: true,
            ..OverlaySpec::new("capturador-scroll", (1., 1.), overlay_view)
        }
        .options(OverlayOptions {
            placement: Some(OverlayPlacement::FullScreen),
            display: overlay_display(monitor),
            keys: KeyPolicy::None,
            input: OverlayInput::All,
            ..OverlayOptions::default()
        })
        .on_availability(overlay_unavailable);
        (spec, state)
    });
    overlay.show();
    let run = || -> Result<Option<Region>> {
        let end = Instant::now() + Duration::from_secs(180);
        let mut armed = None;
        let (crop, live) = loop {
            let until = armed.unwrap_or(end).min(end);
            match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Command::Arm(next)) => armed = next,
                Ok(Command::Start(c)) => break (c, false),
                Ok(Command::Live(c)) => break (c, true),
                Ok(Command::Unavailable) => return Err(OverlayUnavailable.into()),
                Err(mpsc::RecvTimeoutError::Timeout) if until < end => {
                    armed = None;
                    overlay.update(move |s, _| {
                        if s.preview.is_some() {
                            s.extension.fire(until, s.crop, &s.send);
                        }
                    });
                }
                Err(mpsc::RecvTimeoutError::Timeout) => bail!("Selection timeout"),
                _ => return Ok(None),
            }
        };
        if !live {
            let mut still = ScrollCapture::new(crop);
            first
                .with_rgba(|_, _, bytes| still.fold(w, h, bytes))
                .context("Missing preview")??;
            return Ok(Some(Region {
                width: crop.width as u32,
                height: crop.height as u32,
                rgba: still.rgba,
            }));
        }
        let mut stitch = first
            .with_rgba(|_, _, bytes| Live::new(crop, bytes))
            .context("Missing preview")??;
        drop(first);
        // PipeWire puede conservar la selección teñida hasta que el
        // compositor presente el nuevo marco. No coser esa imagen.
        let (done, ready) = mpsc::channel();
        overlay.after_presented(move |_, outcome, _| {
            let _ = done.send(outcome.is_presented());
        });
        ensure!(
            matches!(ready.recv_timeout(Duration::from_secs(2)), Ok(true)),
            "No se pudo mostrar el recuadro / Could not present outline"
        );
        if !extend(frames, &mut stitch, &rx, || remote.scroll_down())? {
            return Ok(None);
        }
        Ok(Some(stitch.finish()))
    };
    let result = run();
    overlay.close();
    result
}

pub(crate) fn region(handle: &AppHandle<State>) -> Result<Option<Region>, String> {
    // X11 nativo: overlay real con auto-scroll por el borde inferior (sin portal).
    // En Wayland se negocia una sesión conjunta de pantalla y teclado.
    #[cfg(target_os = "linux")]
    if let Some(result) = crate::platform::capture::try_x11_scroll() {
        return result;
    }
    match capture(handle) {
        Err(err) if err.is::<desktop_capture::Unavailable>() || err.is::<OverlayUnavailable>() => {
            crate::platform::capture::select_region()
        }
        result => result.map_err(|e| format!("{e:#}")),
    }
}

fn capture(handle: &AppHandle<State>) -> Result<Option<Region>> {
    if crate::platform::session::current().is_wayland()
        && desktop_capture::require_plugins(&["pipewiresrc", "videoconvert"]).is_ok()
    {
        match crate::platform::ScrollInjector::open() {
            Ok(Some(rd)) if rd.can_scroll() => {
                return overlay_session(handle, &mut Frames::start(&rd.pipeline())?, &rd);
            }
            Ok(Some(rd)) => return session(handle, &mut Frames::start(&rd.pipeline())?),
            Ok(None) => {}
            Err(e) if crate::platform::ScrollInjector::cancelled(&e) => return Ok(None),
            Err(e) => return Err(e),
        }
    }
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
    if let Some(result) = crate::platform::capture::try_x11_scroll() {
        return result;
    }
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
    fn overlay_scrolls_before_release_and_stops_on_up() {
        let (send, rx) = mpsc::channel();
        let pixels = Pixels::new();
        pixels.set(320, 200, vec![255; 320 * 200 * 4]);
        let s = OverlayState {
            windows: Vec::new(),
            preview: Some(pixels),
            crop: Crop {
                frame: (320, 200),
                ..Default::default()
            },
            extension: Extension::default(),
            send,
        };
        let mut rt = rune::Runtime::new(s, overlay_view, (320., 200.), rune::Env::new(false, 1.25));
        rt.frame(0.);
        let (x, y) = rt.find("preview").unwrap();
        let wheel = |dy: f32| {
            rune::WheelEvent::new(0., dy)
                .at(x, y)
                .ticks(Some(dy.signum()))
                .phase(rune::GesturePhase::Began)
        };
        rt.wheel_event(wheel(-40.));
        rt.pointer_down(x - 80., y - 60.);
        rt.pointer_move(x + 80., y + 60.);
        rt.frame(0.02);
        rt.wheel_event(wheel(-40.));
        rt.frame(0.02);
        assert!(rt.find("live-outline").is_some());
        assert!(rt.find("live-inner").is_some());
        rt.wheel_event(wheel(-40.));
        rt.frame(0.02);
        assert!(matches!(rx.try_recv(), Ok(Command::Live(c)) if c.width>0 && c.height>0));
        assert!(matches!(rx.try_recv(), Ok(Command::Advance)));
        assert!(matches!(rx.try_recv(), Ok(Command::Advance)));
        let original = rt.state.crop;
        rt.pointer_move(x - 70., y - 50.);
        rt.frame(0.02);
        assert_eq!(rt.state.crop.top, original.top);
        assert_eq!(rt.state.crop.left, original.left);
        assert_eq!(rt.state.crop.height, original.height);
        assert_eq!(rt.state.crop.width, 10);
        assert!(rt.find("live-inner").is_some());
        rt.pointer_move(x + 105., y + 60.);
        rt.frame(0.02);
        assert_eq!(rt.state.crop.width, 185);
        rt.pointer_up(x + 105., y + 60.);
        rt.frame(0.02);
        let mut pending = Motion::default();
        assert_eq!(
            live_commands(&rx, &mut pending, &mut rt.state.crop),
            Some(true)
        );
    }

    #[test]
    fn bottom_edge_starts_once_and_stops_when_pointer_leaves_zone() {
        let (send, rx) = mpsc::channel();
        let s = OverlayState {
            windows: Vec::new(),
            preview: Some(Pixels::from_rgba(320, 200, vec![255; 320 * 200 * 4])),
            crop: Crop {
                frame: (320, 200),
                ..Default::default()
            },
            extension: Extension::default(),
            send,
        };
        let mut rt = rune::Runtime::new(s, overlay_view, (320., 200.), rune::Env::new(false, 1.));
        rt.frame(0.);
        rt.pointer_down(20., 30.);
        rt.pointer_move(260., 199.);
        rt.frame(0.01);
        let Command::Arm(Some(deadline)) = rx.try_recv().unwrap() else {
            panic!()
        };
        rt.update(move |s, _| s.extension.fire(deadline, s.crop, &s.send));
        rt.frame(0.01);
        assert!(matches!(rx.try_recv(), Ok(Command::Live(c)) if c.top+c.height==196));
        assert!(matches!(rx.try_recv(), Ok(Command::Edge(true))));
        assert!(rt.find("live-inner").is_some());
        rt.pointer_move(260., 120.);
        rt.frame(0.01);
        assert!(matches!(rx.try_recv(), Ok(Command::Edge(false))));
        assert!(rx.try_recv().is_err());
        rt.pointer_up(260., 120.);
        rt.frame(0.01);
        assert!(matches!(rx.try_recv(), Ok(Command::Finish)));
        for _ in 0..40 {
            rt.frame(0.01);
        }
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn edge_needs_a_hold_and_stops_outside_or_on_cancel() {
        let mut ext = Extension::default();
        let bottom = Crop {
            frame: (320, 200),
            left: 0,
            top: 50,
            width: 120,
            height: 150,
        };
        let (send, rx) = mpsc::channel();
        ext.drag(bottom, true, &send);
        let Command::Arm(Some(deadline)) = rx.try_recv().unwrap() else {
            panic!()
        };
        ext.drag(bottom, false, &send);
        assert!(matches!(rx.try_recv(), Ok(Command::Arm(None))));
        ext.fire(deadline, bottom, &send);
        assert!(rx.try_recv().is_err());
    }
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
    #[ignore = "requiere GStreamer con fdsrc y rawvideoparse"]
    fn portal_stream_discards_preview_and_pending_scroll_on_release() {
        use std::{
            io::Write,
            os::{fd::AsRawFd, unix::net::UnixStream},
        };
        let (reader, mut writer) = UnixStream::pair().unwrap();
        let mut frames = Frames::start(&format!(
            "fdsrc fd={} ! rawvideoparse format=rgba width=64 height=96",
            reader.as_raw_fd()
        ))
        .unwrap();
        let crop = Crop {
            frame: (64, 96),
            left: 8,
            top: 8,
            width: 48,
            height: 80,
        };
        let frame = |start: u8| {
            (0..96)
                .flat_map(|y| (0..64).flat_map(move |x| [start + y, x, 22, 255]))
                .collect::<Vec<_>>()
        };
        let mut stitch = Live::new(crop, &frame(0)).unwrap();
        writer.write_all(&frame(0)).unwrap();
        frames.first(|| false).unwrap().unwrap();
        let (send, rx) = mpsc::channel();
        // Un solo evento del borde; el ratón permanece inmóvil.
        send.send(Command::Edge(true)).unwrap();
        let guard = send.clone();
        let (stop, timeout) = mpsc::channel::<()>();
        let watchdog = std::thread::spawn(move || {
            if timeout.recv_timeout(Duration::from_secs(5)).is_err() {
                let _ = guard.send(Command::Cancel);
            }
        });
        let mut ticks = 0;
        let mut delayed = None;
        let start = Instant::now();
        assert!(
            extend(&mut frames, &mut stitch, &rx, || {
                ticks += 1;
                if ticks == 1 {
                    // Repintado ajeno al contenido al vencer el primer intervalo.
                    writer.write_all(&frame(120))?;
                    let mut paint = writer.try_clone()?;
                    delayed = Some(std::thread::spawn(move || {
                        std::thread::sleep(STEP + Duration::from_millis(75));
                        paint.write_all(&frame(20)).unwrap();
                    }));
                } else {
                    assert!(start.elapsed() >= STEP);
                    writer.write_all(&frame(20 * ticks))?;
                }
                if ticks == 4 {
                    send.send(Command::Advance).unwrap();
                    send.send(Command::Finish).unwrap();
                }
                Ok(())
            })
            .unwrap()
        );
        stop.send(()).unwrap();
        watchdog.join().unwrap();
        delayed.unwrap().join().unwrap();
        assert_eq!(ticks, 4);
        let result = stitch.finish();
        assert_eq!((result.width, result.height), (48, 160));
        for (i, p) in result.rgba.as_chunks::<4>().0.iter().enumerate() {
            assert_eq!(*p, [8 + (i / 48) as u8, 8 + (i % 48) as u8, 22, 255]);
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
