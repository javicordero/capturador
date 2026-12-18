//! Selector y captura continua con el portal de escritorio.
//! El desplazamiento automático solo se habilita con un monitor y puntero autorizados.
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

mod focus;
mod kwin;
use crate::platform::capture::region_scroll::Live;

enum Command {
    Arm(Option<Instant>),
    Resize(Crop),
    Start(Crop),
    Live(Crop),
    Released,
    Advance(Direction),
    Edge(Option<Direction>),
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Direction {
    Up,
    Down,
}

#[derive(Default)]
struct Extension {
    live: bool,
    fixed: bool,
    edge: Option<Instant>,
    zone: Option<Direction>,
    wheel: f32,
    anchor_y: Option<i32>,
    bottom_margin: i32,
}

impl Extension {
    fn drag(&mut self, crop: Crop, zone: Option<Direction>, send: &Sender<Command>) {
        let zone = zone.filter(|_| crop.width > 0 && crop.height > 0);
        if zone == self.zone {
            return;
        }
        self.zone = zone;
        if self.live {
            let _ = send.send(Command::Edge(zone));
        } else {
            self.edge = zone.map(|_| Instant::now() + HOLD);
            let _ = send.send(Command::Arm(self.edge));
        }
    }

    fn fire(&mut self, deadline: Instant, crop: Crop, send: &Sender<Command>) {
        if self.edge == Some(deadline) && !self.live {
            self.begin(crop, send);
            let _ = send.send(Command::Edge(self.zone));
        }
    }

    // Reservar sitio para ambas líneas al tocar los límites del monitor.
    fn viewport(&self, mut crop: Crop) -> Crop {
        if self.live {
            let bottom = (crop.top + crop.height)
                .min(crop.frame.1 - self.bottom_margin)
                .max(crop.top + 1);
            crop.top = crop.top.max(self.bottom_margin).min(bottom - 1);
            crop.height = bottom - crop.top;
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
        if e.dy == 0.
            || (e.momentum && e.ticks.is_none())
            || e.mods.ctrl
            || e.mods.shift
            || e.mods.alt
            || e.mods.logo
        {
            return;
        }
        let amount = e
            .ticks
            .map(f32::abs)
            .unwrap_or_else(|| if e.precise { e.dy.abs() / 40. } else { 1. });
        if self.wheel.signum() != e.dy.signum() {
            self.wheel = 0.;
        }
        self.wheel += amount.copysign(e.dy);
        if self.wheel.abs() >= 1. {
            let dir = if e.dy > 0. {
                Direction::Up
            } else {
                Direction::Down
            };
            let starting = !self.live;
            self.begin(crop, send);
            // La rueda en sentido contrario tiene prioridad hasta salir del borde.
            if let Some(zone) = self.zone {
                if zone != dir {
                    let _ = send.send(Command::Edge(None));
                } else if starting {
                    let _ = send.send(Command::Edge(Some(zone)));
                }
            }
            for _ in 0..(self.wheel.abs() as u8).min(4) {
                let _ = send.send(Command::Advance(dir));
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

fn close_overlay<T: 'static>(overlay: &OverlayHandle<T>) {
    overlay.hide();
    // Esperar la confirmación de Wayland antes de restaurar las ventanas.
    // Si termina el bucle de eventos, no bloquear al trabajador indefinidamente.
    let (tx, rx) = mpsc::channel();
    overlay.after_hidden(move |_, _| {
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(Duration::from_secs(1));
    overlay.close();
}

fn cancel_overlay(s: &mut OverlayState, tx: &mut Tx) {
    if s.preview.take().is_some() {
        s.extension = Extension::default();
        tx.close_window();
        let _ = s.send.send(Command::Cancel);
    }
}

fn overlay_key(keys: &mut Keys, e: &rune::KeyEvent, tx: &mut Tx) -> bool {
    let command = match e.key {
        rune::Key::Escape => {
            tx.close_window();
            Command::Cancel
        }
        rune::Key::Enter if keys.fixed => Command::Finish,
        rune::Key::Text(ref t) if keys.fixed && t == " " => Command::Edge(None),
        _ => return false,
    };
    let _ = keys.send.send(command);
    true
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

// Rune consume Esc durante un arrastre y lo entrega como Drag::escaped().
// select_pixels conserva el dibujo compartido, pero su callback convierte
// ese gesto en un recorte vacío indistinguible de un clic en (0, 0).
fn selection<S: 'static>(
    pixels: &Pixels,
    crop: Crop,
    bounds: (f32, f32),
    accent: rune::Color,
    cancel: fn(&mut S, &mut Tx),
    update: impl Fn(&mut S, Crop, bool, &mut Tx) + 'static,
) -> El {
    desktop_region::select_pixels(pixels, crop, bounds, accent, |_: &mut S, _, _, _| {}).on_drag(
        move |s: &mut S, d, tx| {
            if d.escaped() {
                cancel(s, tx);
                return;
            }
            let mut next = Crop {
                frame: crop.frame,
                ..Default::default()
            };
            if !d.cancelled() && d.w > 0. && d.h > 0. {
                let span = |a: f32, b: f32, size: f32, pixels: i32| {
                    let coord = |v: f32| ((v / size).clamp(0., 1.) * pixels as f32).round() as i32;
                    (coord(a.min(b)), (coord(a) - coord(b)).abs())
                };
                (next.left, next.width) = span(d.start_x, d.x, d.w, crop.frame.0);
                (next.top, next.height) = span(d.start_y, d.y, d.h, crop.frame.1);
            }
            update(s, next, d.phase == rune::Phase::Up && !d.cancelled(), tx);
        },
    )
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
        if s.extension.fixed {
            // Fuera del marco interceptar el puntero sin reenviar la rueda.
            let x = crop.left as f32 * scale;
            let y = crop.top as f32 * scale;
            let right = x + crop.width as f32 * scale;
            let bottom = y + crop.height as f32 * scale;
            let mut layer = el().size(fw * scale, fh * scale).child(outline);
            for (left, top, width, height) in [
                (0., 0., fw * scale, y),
                (0., bottom, fw * scale, fh * scale - bottom),
                (0., y, x, bottom - y),
                (right, y, fw * scale - right, bottom - y),
            ] {
                if width > 0. && height > 0. {
                    layer = layer.child(el().absolute(left, top).size(width, height).hit());
                }
            }
            return row().w_full().h_full().center().child(layer);
        }
        let selector = el()
            .key("preview")
            .size(fw * scale, fh * scale)
            .cursor(rune::Cursor::Crosshair)
            .on_drag(|s: &mut OverlayState, d, tx| {
                if d.cancelled() || d.w <= 0. || d.h <= 0. {
                    cancel_overlay(s, tx);
                    return;
                }
                let coord = |v: f32, size: f32, pixels: i32| {
                    ((v / size).clamp(0., 1.) * pixels as f32).round() as i32
                };
                let (w, h) = s.crop.frame;
                let (a, b) = (coord(d.start_x, d.w, w), coord(d.x, d.w, w));
                let (anchor, y) = (coord(d.start_y, d.h, h), coord(d.y, d.h, h));
                let before = s.extension.viewport(s.crop);
                if a != b {
                    s.crop.left = a.min(b);
                    s.crop.width = (a - b).abs();
                }
                s.crop.top = anchor.min(y).min(h - 1);
                s.crop.height = (anchor - y).abs().max(1);
                let next = s.extension.viewport(s.crop);
                if (before.left, before.width, before.top, before.height)
                    != (next.left, next.width, next.top, next.height)
                {
                    let _ = s.send.send(Command::Resize(next));
                }
                if d.phase == rune::Phase::Up {
                    let _ = s.send.send(Command::Released);
                    return;
                }
                let edge = d.h - d.y <= edge_zone(d.h)
                    || s.windows.iter().any(|win| win.at_bottom(s.crop, y));
                let zone = if d.y <= edge_zone(d.h) {
                    Some(Direction::Up)
                } else if edge {
                    Some(Direction::Down)
                } else {
                    None
                };
                s.extension.drag(s.crop, zone, &s.send);
            })
            .on_wheel(|s: &mut OverlayState, e, _| {
                if s.crop.width > 0 && s.crop.height > 0 {
                    s.extension.turn(e, s.crop, &s.send);
                }
                true
            })
            .on_secondary_press(|s: &mut OverlayState, _, tx| cancel_overlay(s, tx))
            .child(outline);
        return row().w_full().h_full().center().child(selector);
    }
    let selector = selection(
        pixels,
        crop,
        (w, h),
        accent,
        cancel_overlay,
        move |s: &mut OverlayState, next, released, _| {
            if s.preview.is_none() {
                return;
            }
            let valid = next.width > 0 && next.height > 0;
            let live = s.extension.live;
            if released && (valid || live) {
                if !live {
                    s.preview = None;
                }
                let _ = s.send.send(if live {
                    Command::Released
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
                let zone = if next.top < anchor
                    && next.top as f32 * scale <= edge_zone(next.frame.1 as f32 * scale)
                {
                    Some(Direction::Up)
                } else if at_edge && next.top >= anchor {
                    Some(Direction::Down)
                } else {
                    None
                };
                s.extension.drag(next, zone, &s.send);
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
    .on_secondary_press(|s: &mut OverlayState, _, tx| cancel_overlay(s, tx));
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
        let selector = selection(
            pixels,
            crop,
            (w - 40., h - 130.),
            accent,
            |s, _| command(s, Command::Cancel),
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
    wheel: Option<(Direction, u8)>,
    edge: Option<Direction>,
    resume_before: Option<Instant>,
}

impl Motion {
    fn next(&self) -> Option<Direction> {
        self.wheel.map(|(dir, _)| dir).or(self.edge)
    }
    fn advance(&mut self, dir: Direction) {
        self.resume_before = None;
        let count = match self.wheel {
            Some((old, n)) if old == dir => (n + 1).min(4),
            _ => 1,
        };
        self.wheel = Some((dir, count));
    }
    fn sent(&mut self) {
        self.wheel = self
            .wheel
            .and_then(|(dir, n)| (n > 1).then_some((dir, n - 1)));
    }
}

fn extend(
    frames: &mut Frames,
    stitch: &mut Live,
    rx: &mpsc::Receiver<Command>,
    mut pending: Motion,
    mut scroll: impl FnMut(Direction) -> Result<()>,
) -> Result<bool> {
    let started = Instant::now();
    let mut next = started;
    // En KWin la confirmación de presentación de Rune puede quedar pendiente
    // incluso con el marco ya visible en PipeWire. Drenar la transición sin
    // enviar impulsos antes de aplicar la región de entrada.
    for _ in 0..4 {
        frames.poll_for(Duration::from_millis(16), |_, _, _| Ok(()))?;
    }
    let mut sent = None;
    let mut position = stitch.position();
    let mut stalled = 0;
    loop {
        if let Some(finish) = live_commands(rx, &mut pending, &mut stitch.crop) {
            if finish {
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
        // Si un repintado largo ocultó las filas comunes, conservar el
        // gesto sin enviar giros hasta verificar que llegó el avance.
        if let Some(deadline) = pending.resume_before {
            if Instant::now() >= deadline {
                pending = Motion::default();
            } else if position != stitch.position() {
                pending.resume_before = None;
            } else {
                frames.poll_for(Duration::from_millis(16), |w, h, b| stitch.fold(w, h, b))?;
                continue;
            }
        }
        if let Some(dir) = pending.next()
            && Instant::now() >= next
        {
            let progressing = position != stitch.position();
            let same = sent == Some(dir);
            // Si ya avanzó, un repintado local posterior no frena el gesto.
            // Para una muestra sin correspondencia esperar y reintentar con
            // límite: nunca dar por buenas filas que no se han reconocido.
            if same
                && !progressing
                && stitch.unmatched
                && next.elapsed() < Duration::from_millis(300)
            {
                frames.poll_for(Duration::from_millis(16), |w, h, b| stitch.fold(w, h, b))?;
                continue;
            }
            if !same || progressing {
                stalled = 0;
            } else {
                stalled += 1;
            }
            let limit = if stitch.unmatched {
                (stitch.strip_height() / 100).clamp(1, 3)
            } else {
                8
            };
            if stalled >= limit {
                #[cfg(debug_assertions)]
                eprintln!(
                    "scroll: pausa; dirección={dir:?}, sin avance={stalled}, sin solape={}, altura={}",
                    stitch.unmatched,
                    stitch.height()
                );
                if stitch.unmatched && pending.edge.is_some() {
                    pending.wheel = None;
                    pending.resume_before = Some(Instant::now() + Duration::from_secs(2));
                } else {
                    pending = Motion::default();
                }
                sent = None;
                continue;
            }
            position = stitch.position();
            scroll(dir)?;
            #[cfg(debug_assertions)]
            if !same {
                eprintln!("scroll: inicio {dir:?}; borde={:?}", pending.edge);
            }
            sent = Some(dir);
            pending.sent();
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
            Ok(Command::Advance(dir)) => pending.advance(dir),
            Ok(Command::Resize(next)) => {
                *crop = next;
            }
            Ok(Command::Edge(active)) => {
                pending.edge = active;
                pending.resume_before = None;
            }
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

// Rune cancela el arrastre al perder el foco de teclado. Solo esta capa
// transparente toma las teclas; el selector conserva el ratón al volver a Chrome.
struct Keys {
    send: Sender<Command>,
    fixed: bool,
}

fn keyboard_view(_: &Keys, _: &mut Cx<Keys>) -> El {
    el()
}

fn keyboard_spec(display: DisplayTarget) -> rune::ConfiguredOverlay<Keys> {
    OverlaySpec::new("capturador-escape", (1., 1.), keyboard_view)
        .options(OverlayOptions {
            display,
            keys: KeyPolicy::Exclusive,
            input: OverlayInput::None,
            ..OverlayOptions::default()
        })
        .keyboard_dispatch(rune::KeyboardDispatch::Immediate)
        .on_key(overlay_key)
}

fn selector_spec(display: DisplayTarget) -> rune::ConfiguredOverlay<OverlayState> {
    OverlaySpec {
        interactive: true,
        ..OverlaySpec::new("capturador-scroll", (1., 1.), overlay_view)
    }
    .options(OverlayOptions {
        placement: Some(OverlayPlacement::FullScreen),
        display,
        keys: KeyPolicy::None,
        input: OverlayInput::All,
        ..OverlayOptions::default()
    })
    .on_availability(overlay_unavailable)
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
    // Rune solo enumera las pantallas en el hilo de interfaz.
    let (outputs, output_rx) = mpsc::sync_channel(1);
    handle.update(move |_, _| {
        let _ = outputs.send((overlay_display(monitor), rune::displays().len() == 1));
    });
    let (display, single_output) = output_rx
        .recv_timeout(Duration::from_secs(2))
        .unwrap_or((DisplayTarget::UnderPointer, false));
    let keyboard_display = display.clone();
    let keyboard_send = send.clone();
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
        (selector_spec(display), state)
    });
    let keyboard = handle.overlay(move || {
        (
            keyboard_spec(keyboard_display),
            Keys {
                send: keyboard_send,
                fixed: false,
            },
        )
    });
    overlay.show();
    keyboard.show();
    keyboard.request_keys();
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
                Ok(Command::Cancel) => return Ok(None),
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
        // El grab implícito de Wayland devuelve incluso la rueda del portal
        // al selector. Fijar primero el recorte y abrir un hueco al soltar.
        let mut crop = crop;
        let mut pending = Motion::default();
        loop {
            match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(Command::Resize(next)) => crop = next,
                Ok(Command::Advance(dir)) => pending.advance(dir),
                Ok(Command::Edge(dir)) => pending.edge = dir,
                Ok(Command::Released) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => bail!("Selection timeout"),
                _ => return Ok(None),
            }
        }
        let mut stitch = first
            .with_rgba(|_, _, bytes| Live::new(crop, bytes))
            .context("Missing preview")??;
        drop(first);
        let _excluded = focus::activate(crop, monitor)?;
        // Las zonas de entrada solo cubren el monitor del selector.
        // Con varias salidas dejar que el usuario gire la rueda directamente.
        if monitor.is_none() || !single_output {
            pending = Motion::default();
        }
        overlay.update(|s, _| s.extension.fixed = true);
        overlay.set_input(OverlayInput::Regions);
        keyboard.update(|keys, _| keys.fixed = true);
        #[cfg(debug_assertions)]
        eprintln!("scroll: marco fijo, rueda directa; selector excluido={_excluded}");
        if !extend(frames, &mut stitch, &rx, pending, |dir| {
            remote.scroll(dir == Direction::Up)
        })? {
            return Ok(None);
        }
        Ok(Some(stitch.finish()))
    };
    let result = run();
    #[cfg(debug_assertions)]
    if let Err(e) = &result {
        eprintln!("scroll: {e:#}");
    }
    keyboard.close();
    close_overlay(&overlay);
    result
}

pub(crate) fn region(handle: &AppHandle<State>) -> Result<Option<Region>, String> {
    // X11 nativo: overlay real con auto-scroll por el borde inferior (sin portal).
    // En Wayland se negocia una sesión conjunta de pantalla y puntero.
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
    fn overlay_queues_wheel_then_passes_input_inside_fixed_crop() {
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
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Advance(Direction::Down))
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Advance(Direction::Down))
        ));
        let original = rt.state.crop;
        rt.pointer_move(x - 70., y - 50.);
        rt.frame(0.02);
        assert_eq!(rt.state.crop.top, original.top);
        assert_eq!(rt.state.crop.left, original.left);
        assert_eq!(rt.state.crop.height, 10);
        assert_eq!(rt.state.crop.width, 10);
        assert!(rt.find("live-inner").is_some());
        rt.pointer_move(x + 105., y + 60.);
        rt.frame(0.02);
        assert_eq!(rt.state.crop.width, 185);
        rt.pointer_up(x + 105., y + 60.);
        rt.frame(0.02);
        let mut released = false;
        while let Ok(cmd) = rx.try_recv() {
            assert!(!released);
            released = matches!(cmd, Command::Released);
        }
        assert!(released);
        rt.update(|s, _| s.extension.fixed = true);
        rt.frame(0.02);
        let covered = |x, y| {
            rt.hit_regions()
                .iter()
                .any(|&[a, b, w, h]| x >= a && x < a + w && y >= b && y < b + h)
        };
        assert!(!covered(x, y));
        for (a, b) in [(1., y), (319., y), (x, 1.), (x, 199.)] {
            assert!(covered(a, b), "{:?}", rt.hit_regions());
        }
        rt.wheel_event(wheel(-40.));
        assert!(rx.try_recv().is_err());
        let mut keys = keyboard_runtime(rt.state.send.clone());
        keys.update(|k, _| k.fixed = true);
        keys.key(rune::Key::Enter.into());
        keys.frame(0.);
        assert!(matches!(rx.try_recv(), Ok(Command::Finish)));
    }

    #[test]
    fn top_edge_outline_and_wheel_reversal() {
        let (send, rx) = mpsc::channel();
        let state = OverlayState {
            windows: Vec::new(),
            preview: Some(Pixels::from_rgba(320, 200, vec![255; 320 * 200 * 4])),
            crop: Crop {
                frame: (320, 200),
                ..Default::default()
            },
            extension: Extension::default(),
            send,
        };
        let mut rt =
            rune::Runtime::new(state, overlay_view, (320., 200.), rune::Env::new(false, 1.));
        rt.frame(0.);
        rt.pointer_down(30., 170.);
        rt.pointer_move(250., 1.);
        rt.frame(0.01);
        let Command::Arm(Some(deadline)) = rx.try_recv().unwrap() else {
            panic!()
        };
        rt.update(move |s, _| s.extension.fire(deadline, s.crop, &s.send));
        rt.frame(0.01);
        assert!(matches!(rx.try_recv(),Ok(Command::Live(c)) if c.top==4));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Edge(Some(Direction::Up)))
        ));
        for key in ["live-outline", "live-inner"] {
            assert!(rt.find(key).is_some());
        }
        assert!(rt.find("live-tint").is_none());
        let mut wheel = |dy: f32| {
            rt.wheel_event(
                rune::WheelEvent::new(0., dy)
                    .at(160., 100.)
                    .ticks(Some(dy.signum()))
                    .phase(rune::GesturePhase::Began),
            );
            rt.frame(0.02);
        };
        wheel(40.);
        wheel(-40.);
        assert!(matches!(rx.try_recv(), Ok(Command::Advance(Direction::Up))));
        assert!(matches!(rx.try_recv(), Ok(Command::Edge(None))));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Advance(Direction::Down))
        ));
        rt.pointer_move(250., 65.);
        rt.frame(0.01);
        assert!(matches!(rx.try_recv(),Ok(Command::Resize(c)) if c.top==65 && c.height==105));
        assert_eq!(
            rt.presented("live-outline").unwrap().0,
            [26., 61., 228., 113.]
        );
        assert!(rt.find("live-tint").is_none());
        assert!(matches!(rx.try_recv(), Ok(Command::Edge(None))));
        rt.pointer_up(250., 65.);
        rt.frame(0.01);
        assert!(matches!(rx.try_recv(), Ok(Command::Released)));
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
        let selector = selector_spec(DisplayTarget::UnderPointer);
        assert_eq!(selector.options.keys, KeyPolicy::None);
        let mut keys = keyboard_runtime(rt.state.send.clone());
        keys.window_focus(true);
        rt.pointer_down(20., 30.);
        rt.pointer_move(260., 199.);
        rt.frame(0.01);
        let Command::Arm(Some(deadline)) = rx.try_recv().unwrap() else {
            panic!()
        };
        rt.update(move |s, _| s.extension.fire(deadline, s.crop, &s.send));
        rt.frame(0.01);
        assert!(matches!(rx.try_recv(), Ok(Command::Live(c)) if c.top+c.height==196));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Edge(Some(Direction::Down)))
        ));
        assert!(rt.find("live-inner").is_some());
        keys.window_focus(false);
        keys.frame(0.01);
        rt.frame(0.01);
        assert!(
            rx.try_recv().is_err(),
            "ceder el teclado no debe cancelar el arrastre"
        );
        rt.pointer_move(260., 120.);
        rt.frame(0.01);
        assert!(matches!(rx.try_recv(), Ok(Command::Resize(c)) if c.top==30 && c.height==90));
        assert!(matches!(rx.try_recv(), Ok(Command::Edge(None))));
        assert!(rt.find("live-tint").is_none());
        for (key, inset) in [("live-outline", GAP), ("live-inner", GAP - 2.)] {
            assert_eq!(
                rt.presented(key).unwrap().0,
                [
                    20. - inset,
                    30. - inset,
                    240. + 2. * inset,
                    90. + 2. * inset
                ]
            );
        }
        rt.pointer_up(260., 110.);
        rt.frame(0.01);
        assert!(matches!(rx.try_recv(), Ok(Command::Resize(c)) if c.height==80));
        assert!(matches!(rx.try_recv(), Ok(Command::Released)));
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
        ext.drag(bottom, Some(Direction::Down), &send);
        let Command::Arm(Some(deadline)) = rx.try_recv().unwrap() else {
            panic!()
        };
        ext.drag(bottom, None, &send);
        assert!(matches!(rx.try_recv(), Ok(Command::Arm(None))));
        ext.fire(deadline, bottom, &send);
        assert!(rx.try_recv().is_err());
    }
    fn keyboard_runtime(send: Sender<Command>) -> rune::Runtime<Keys> {
        let spec = keyboard_spec(DisplayTarget::UnderPointer);
        assert_eq!(spec.options.keys, KeyPolicy::Exclusive);
        assert_eq!(spec.options.input, OverlayInput::None);
        let mut rt = rune::Runtime::new(
            Keys { send, fixed: false },
            keyboard_view,
            (1., 1.),
            rune::Env::new(false, 1.),
        );
        rt.on_key = Some(overlay_key);
        rt.frame(0.);
        rt
    }

    #[test]
    fn escape_requests_cancellation_before_release_even_during_a_drag() {
        for phase in 0..=2 {
            let (send, rx) = mpsc::channel();
            let state = OverlayState {
                windows: vec![],
                preview: Some(Pixels::from_rgba(320, 200, vec![255; 320 * 200 * 4])),
                crop: Crop {
                    frame: (320, 200),
                    ..Default::default()
                },
                extension: Extension::default(),
                send,
            };
            let mut rt =
                rune::Runtime::new(state, overlay_view, (320., 200.), rune::Env::new(false, 1.));
            let mut keys = keyboard_runtime(rt.state.send.clone());
            rt.frame(0.);
            rt.pointer_move(40., 50.);
            keys.key(rune::Key::Enter.into());
            keys.frame(0.);
            rt.frame(0.);
            assert_eq!(rt.cursor(), rune::Cursor::Crosshair);
            assert!(rx.try_recv().is_err());
            if phase >= 1 {
                rt.pointer_down(40., 50.);
            }
            if phase == 2 {
                rt.pointer_move(171., 101.);
            }
            rt.frame(0.);
            keys.key(rune::Key::Escape.into());
            keys.frame(0.);
            assert!(
                matches!(rx.try_recv(), Ok(Command::Cancel)),
                "phase {phase}"
            );
            // Cancel debe llegar antes de soltar el botón; el trabajador
            // sale del bucle de selección en cuanto lo recibe.
            assert!(rx.try_recv().is_err());
        }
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
    #[ignore = "sonda de unión y PNG de scroll Linux sin portal"]
    fn linux_scroll_png_probe() {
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
        for _ in 0..6 {
            let mut stitch = ScrollCapture::new(crop);
            stitch.fold(1920, 1080, &frames[0]).unwrap();
            let start = Instant::now();
            for i in 1..5 {
                stitch
                    .fold(1920, 1080, std::hint::black_box(&frames[i]))
                    .unwrap();
            }
            let fold = start.elapsed();
            let image = stitch.image.finish();
            assert_eq!((image.width, image.height), (1800, 1480));
            let start = Instant::now();
            let mut png = Vec::new();
            crate::platform::capture::encode_capture_png(
                &mut png,
                &image.rgba,
                image.width,
                image.height,
            )
            .unwrap();
            let encode = start.elapsed();
            println!(
                "scroll/png moving 1800x1480: fold={fold:?} encode={encode:?} bytes={}",
                png.len()
            );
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
        send.send(Command::Edge(Some(Direction::Down))).unwrap();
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
            extend(&mut frames, &mut stitch, &rx, Motion::default(), |dir| {
                assert_eq!(dir, Direction::Down);
                ticks += 1;
                if ticks == 1 {
                    // Repintado ajeno al contenido al vencer el primer intervalo.
                    writer.write_all(&frame(120))?;
                    let mut paint = writer.try_clone()?;
                    delayed = Some(std::thread::spawn(move || {
                        std::thread::sleep(STEP + Duration::from_millis(500));
                        paint.write_all(&frame(20)).unwrap();
                    }));
                } else {
                    assert!(start.elapsed() >= STEP);
                    writer.write_all(&frame(20 * ticks))?;
                }
                if ticks == 4 {
                    send.send(Command::Advance(Direction::Down)).unwrap();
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
