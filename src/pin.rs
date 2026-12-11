//! A bounded image preview for a Rune always-on-top pin. The source stays on disk.
//!
//! # Contrato de la ventana fijada
//!
//! * Escape y el botón «Desfijar» cierran la ventana (`Tx::close_window`).
//! * Las flechas mueven la ventana del pin unos puntos lógicos (Shift: paso largo). El paso
//!   físico lo decide el *scale* del monitor (`WindowHandle::placement().scale`), porque
//!   `WindowHandle::set_position` trabaja en píxeles físicos del escritorio.
//! * `O` cicla la opacidad (100 → 75 → 50 → 25 %), `+`/`-` ciclan el zoom y `F`, `1`, `2`
//!   seleccionan Ajustar / 100 % / 200 %.
//! * El zoom conserva la proporción: Ajustar usa `SurfaceFit::Fit`, y 100 %/200 % dibujan la
//!   imagen sin escalar (`El::surface_unscaled`) con un `El::scale` uniforme encima. Nunca se
//!   usa `SurfaceFit::Fill`, que recortaría y deformaría la lectura.
//!
//! # Opacidad: limitación real de Rune (rev `a32440d`)
//!
//! Rune **no** expone opacidad de ventana: `WindowHandle` no tiene `set_opacity` y `Tx` sólo
//! ofrece `set_window_transparent` (crea/recrea la superficie nativa) y
//! `set_window_backdrop`. Por eso la opacidad se implementa como **ventana transparente +
//! opacidad de capa del subárbol Rune** (`El::layer_opacity`), que es lo que Rune sí permite.
//! La transparencia se pide al crear la ventana (`WindowOptions::transparent`), no en caliente:
//! recrear la ventana en Windows dispararía `on_window_released` y el registro de pins lo
//! interpretaría como un cierre.
//!
//! Consecuencia honesta: si el backend/GPU no compone una superficie transparente (por ejemplo
//! un swap chain HWND opaco), el fondo no deja ver el escritorio y el 50 %/25 % sólo atenúa el
//! contenido sobre el fondo opaco de la ventana. Ver `docs/swarm/reports/W2-pin.md`.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API de ventanas fijadas ejercitada por las pruebas; el binario usa un subconjunto"
    )
)]
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use rune::{
    AppSpec, Cx, El, Key, KeyEvent, Pixels, SurfaceFit, Tx, WindowHandle, col, el, row, text, tok,
};

/// Paso lógico (en puntos) de una pulsación de flecha.
pub const NUDGE_POINTS: f32 = 8.0;

/// Paso lógico de una flecha con Shift.
pub const NUDGE_POINTS_FAST: f32 = 32.0;

/// Radio lógico de la silueta de la ventana fijada, en puntos.
///
/// La ventana del pin es translúcida y la raíz `pin-root` es la única
/// superficie opaca: al dibujarla con este radio, las esquinas quedan
/// transparentes y no hay cuadrado exterior bajo los controles redondeados.
/// Es mayor que el radio 5 de los controles para que la curva sea la de la
/// ventana, no la de un botón.
pub const WINDOW_RADIUS: f32 = 12.0;

pub struct PinContent {
    name: String,
    original_size: (u32, u32),
    image: Pixels,
}

impl PinContent {
    /// Do not decode on Rune's UI thread or inside a view.
    pub fn from_png(path: &Path) -> Result<Self, String> {
        let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
        let mut reader =
            image::ImageReader::with_format(std::io::BufReader::new(file), image::ImageFormat::Png);
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(256 * 1024 * 1024);
        limits.max_image_width = Some(32768);
        limits.max_image_height = Some(32768);
        reader.limits(limits);
        let original = reader.decode().map_err(|error| error.to_string())?;
        let original_size = (original.width(), original.height());
        let preview = if original_size.0 > 1080 || original_size.1 > 1080 {
            original.thumbnail(1080, 1080).into_rgba8()
        } else {
            original.into_rgba8()
        };
        Ok(Self {
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            original_size,
            image: Pixels::from_rgba(preview.width(), preview.height(), preview.into_raw()),
        })
    }
}

/// Opacidad del pin, restringida a los pasos 100/75/50/25 %.
///
/// Se guarda como porcentaje entero para que el estado sea `Copy`, comparable y fácil de
/// probar; `alpha()` es el valor que consume el render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opacity {
    percent: u8,
}

impl Default for Opacity {
    fn default() -> Self {
        Self::FULL
    }
}

impl Opacity {
    /// Pasos disponibles, de más a menos opaco.
    pub const STEPS: [u8; 4] = [100, 75, 50, 25];

    pub const FULL: Self = Self { percent: 100 };
    pub const P75: Self = Self { percent: 75 };
    pub const P50: Self = Self { percent: 50 };
    pub const P25: Self = Self { percent: 25 };

    /// Porcentaje actual (siempre uno de [`Self::STEPS`]).
    pub const fn percent(self) -> u8 {
        self.percent
    }

    /// Alfa lineal `0.0..=1.0` para `El::layer_opacity`.
    pub fn alpha(self) -> f32 {
        f32::from(self.percent) / 100.0
    }

    /// Ajusta `percent` al rango 25..=100 y lo lleva al paso más cercano.
    pub fn from_percent(percent: u8) -> Self {
        let clamped = percent.clamp(Self::STEPS[3], Self::STEPS[0]);
        let mut best = Self::STEPS[0];
        let mut best_distance = u8::MAX;
        for step in Self::STEPS {
            let distance = step.abs_diff(clamped);
            if distance < best_distance {
                best = step;
                best_distance = distance;
            }
        }
        Self { percent: best }
    }

    /// Siguiente paso menos opaco; vuelve a 100 % desde 25 %.
    pub fn next(self) -> Self {
        let index = Self::STEPS
            .iter()
            .position(|step| *step == self.percent)
            .unwrap_or(0);
        Self {
            percent: Self::STEPS[(index + 1) % Self::STEPS.len()],
        }
    }

    /// Paso anterior más opaco; vuelve a 25 % desde 100 %.
    pub fn prev(self) -> Self {
        let index = Self::STEPS
            .iter()
            .position(|step| *step == self.percent)
            .unwrap_or(0);
        Self {
            percent: Self::STEPS[(index + Self::STEPS.len() - 1) % Self::STEPS.len()],
        }
    }

    /// Texto compacto para el botón («75 %»).
    pub fn label(self) -> String {
        format!("{} %", self.percent)
    }
}

/// Modo de zoom del pin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Zoom {
    /// Imagen completa dentro de la ventana (`SurfaceFit::Fit`), con bandas si sobra espacio.
    #[default]
    Fit,
    /// Un texel de la imagen por píxel físico de pantalla (tamaño real, sin reescalar).
    Actual,
    /// Dos píxeles físicos por texel: `Actual` con `El::scale(2.0)` uniforme.
    Double,
}

impl Zoom {
    /// Todos los modos, en el orden de los controles.
    pub const ALL: [Self; 3] = [Self::Fit, Self::Actual, Self::Double];

    /// Etiqueta corta del botón.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Fit => "Ajustar",
            Self::Actual => "100 %",
            Self::Double => "200 %",
        }
    }

    /// Clave Rune del botón (única dentro de la ventana del pin).
    pub const fn key(self) -> &'static str {
        match self {
            Self::Fit => "pin-zoom-fit",
            Self::Actual => "pin-zoom-100",
            Self::Double => "pin-zoom-200",
        }
    }

    /// Factor de escala uniforme aplicado al elemento imagen.
    pub const fn scale(self) -> f32 {
        match self {
            Self::Fit | Self::Actual => 1.0,
            Self::Double => 2.0,
        }
    }

    /// Si la imagen se dibuja con `El::surface_unscaled` (texel por píxel físico).
    pub const fn unscaled(self) -> bool {
        match self {
            Self::Fit => false,
            Self::Actual | Self::Double => true,
        }
    }

    /// Siguiente modo; vuelve a `Fit` desde `Double`.
    pub fn next(self) -> Self {
        match self {
            Self::Fit => Self::Actual,
            Self::Actual => Self::Double,
            Self::Double => Self::Fit,
        }
    }

    /// Modo anterior; vuelve a `Double` desde `Fit`.
    pub fn prev(self) -> Self {
        match self {
            Self::Fit => Self::Double,
            Self::Actual => Self::Fit,
            Self::Double => Self::Actual,
        }
    }
}

/// Dirección de una pulsación de flecha sobre la ventana fijada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nudge {
    Left,
    Right,
    Up,
    Down,
}

/// Desplazamiento en **píxeles físicos** de `step_points` puntos lógicos a `scale`.
///
/// `WindowHandle::set_position` y `WindowPlacement::position` usan píxeles físicos del
/// escritorio; `WindowPlacement::scale` es «píxeles físicos por punto». El resultado nunca es
/// cero (una flecha siempre mueve al menos un píxel) y `scale` inválido se trata como 1.0.
pub fn nudge_physical_delta(direction: Nudge, step_points: f32, scale: f64) -> (i32, i32) {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let step_points = if step_points.is_finite() && step_points > 0.0 {
        step_points
    } else {
        NUDGE_POINTS
    };
    let px = (f64::from(step_points) * scale).round().max(1.0) as i32;
    match direction {
        Nudge::Left => (-px, 0),
        Nudge::Right => (px, 0),
        Nudge::Up => (0, -px),
        Nudge::Down => (0, px),
    }
}

/// Nueva posición física de la ventana tras una pulsación de flecha.
pub fn nudge_position(
    from: (i32, i32),
    direction: Nudge,
    step_points: f32,
    scale: f64,
) -> (i32, i32) {
    let (dx, dy) = nudge_physical_delta(direction, step_points, scale);
    (from.0.saturating_add(dx), from.1.saturating_add(dy))
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// Enlace de ida y vuelta con la ventana nativa de este pin.
///
/// `pin_runtime` rellena el hueco en `on_created` (mismo `Arc` que el estado `Pin`), y la vista
/// y el manejador de teclas lo leen. Es `Clone` y barato: compartir el hueco entre el estado y
/// la factoría de ventanas no duplica estado ni rompe los IDs/claves de `pin_runtime`.
#[derive(Clone, Default)]
pub struct PinWindow {
    slot: Arc<Mutex<Option<WindowHandle>>>,
}

impl PinWindow {
    /// La ventana nativa, si Rune ya la creó.
    pub fn handle(&self) -> Option<WindowHandle> {
        lock(&self.slot).clone()
    }

    /// Guarda la ventana nativa. Idempotente; una segunda llamada reemplaza el handle.
    pub fn attach(&self, handle: WindowHandle) {
        *lock(&self.slot) = Some(handle);
    }

    /// `true` si la factoría ya enlazó la ventana.
    pub fn is_attached(&self) -> bool {
        lock(&self.slot).is_some()
    }

    /// Mueve la ventana `step_points` puntos lógicos en `direction`.
    ///
    /// Lee la posición física actual con `WindowHandle::placement` (hilo de UI) y escribe la
    /// nueva con `WindowHandle::set_position`. Devuelve `false` cuando la ventana aún no existe
    /// o no está colocada (headless, Wayland sin posición): el movimiento es un no-op seguro.
    pub fn nudge(&self, direction: Nudge, step_points: f32) -> bool {
        let Some(handle) = self.handle() else {
            return false;
        };
        let Some(placement) = handle.placement() else {
            return false;
        };
        let next = nudge_position(placement.position, direction, step_points, placement.scale);
        handle.set_position(next);
        true
    }
}

#[derive(Default)]
pub struct Pin {
    pub content: Option<PinContent>,
    pub opacity: Opacity,
    pub zoom: Zoom,
    /// Ventana nativa de este pin; la rellena `pin_runtime::pinned_window` en `on_created`.
    pub window: PinWindow,
}

impl Pin {
    /// Estado de un pin con contenido ya decodificado y su hueco de ventana compartido.
    pub fn with_window(content: PinContent, window: PinWindow) -> Self {
        Self {
            content: Some(content),
            opacity: Opacity::default(),
            zoom: Zoom::default(),
            window,
        }
    }

    /// Mueve la ventana de este pin; ver [`PinWindow::nudge`].
    pub fn nudge(&self, direction: Nudge, step_points: f32) -> bool {
        self.window.nudge(direction, step_points)
    }

    fn nudge_once(&self, direction: Nudge, fast: bool) -> bool {
        let step = if fast {
            NUDGE_POINTS_FAST
        } else {
            NUDGE_POINTS
        };
        let _ = self.nudge(direction, step);
        true
    }
}

fn scene_pinned(pin: &mut Pin) {
    let rgba = crate::screenshots::sample_rgba(640, 400, 3);
    pin.content = Some(PinContent {
        name: "Captura fijada.png".into(),
        original_size: (640, 400),
        image: Pixels::from_rgba(640, 400, rgba),
    });
}

pub fn spec() -> AppSpec<Pin> {
    AppSpec {
        min_size: Some((250.0, 155.0)),
        scenes: &[("fijada", scene_pinned)],
        on_key: Some(handle_key),
        ..AppSpec::new("Captura fijada", (440.0, 310.0), Pin::default, view)
    }
}

/// Manejador de teclas del pin. `true` consume la tecla.
///
/// Las flechas se consumen siempre en esta ventana: el pin no tiene foco navegable que mover y
/// reposeer la ventana es la acción esperada. Escape se conserva tal cual.
fn handle_key(state: &mut Pin, event: &KeyEvent, tx: &mut Tx) -> bool {
    match &event.key {
        Key::Escape => {
            tx.close_window();
            true
        }
        Key::Left => state.nudge_once(Nudge::Left, event.mods.shift),
        Key::Right => state.nudge_once(Nudge::Right, event.mods.shift),
        Key::Up => state.nudge_once(Nudge::Up, event.mods.shift),
        Key::Down => state.nudge_once(Nudge::Down, event.mods.shift),
        Key::Text(value) => match value.as_str() {
            "o" | "O" => {
                state.opacity = state.opacity.next();
                true
            }
            "+" | "=" => {
                state.zoom = state.zoom.next();
                true
            }
            "-" => {
                state.zoom = state.zoom.prev();
                true
            }
            "f" | "F" => {
                state.zoom = Zoom::Fit;
                true
            }
            "1" => {
                state.zoom = Zoom::Actual;
                true
            }
            "2" => {
                state.zoom = Zoom::Double;
                true
            }
            _ => false,
        },
        _ => false,
    }
}

fn control(theme: &tok::Theme, key: &str, label: &str, selected: bool) -> El {
    let (fill, color) = if selected {
        (theme.text, theme.bg)
    } else {
        (theme.control_off, theme.text)
    };
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .center()
        .padding(5.0)
        .radius(5.0)
        .fill(fill)
        .child(text(label).color(color))
}

fn view(s: &Pin, cx: &mut Cx<Pin>) -> El {
    let theme = tok::theme(cx.system_dark());
    let title = match &s.content {
        Some(c) => format!("Fijada · {} × {}", c.original_size.0, c.original_size.1),
        None => "Captura fijada".into(),
    };
    let bar = row()
        .w_full()
        .gap(8.0)
        .center()
        .child(
            el().grow(1.0)
                .window_drag()
                .padding(4.0)
                .child(text(title).color(theme.text)),
        )
        .child(
            el().key("pin-opacity")
                .role("button")
                .label(format!(
                    "Opacidad {} %. Pulsa para cambiar entre 100, 75, 50 y 25 por ciento.",
                    s.opacity.percent()
                ))
                .focusable(true)
                .center()
                .padding(6.0)
                .radius(5.0)
                .fill(theme.control_off)
                .on_press_tx(|s: &mut Pin, _: &mut Tx| s.opacity = s.opacity.next())
                .child(text(s.opacity.label()).color(theme.text)),
        )
        .child(
            el().key("unpin")
                .role("button")
                .label("Desfijar")
                .focusable(true)
                .padding(6.0)
                .radius(5.0)
                .fill(theme.control_off)
                .on_press_tx(|_: &mut Pin, tx: &mut Tx| tx.close_window())
                .child(text("Desfijar").color(theme.text)),
        );

    let mut zoom = row().w_full().gap(6.0).center();
    for mode in Zoom::ALL {
        let selected = s.zoom == mode;
        let mut button = control(&theme, mode.key(), mode.label(), selected).grow(1.0);
        button = button.on_press_tx(move |s: &mut Pin, _: &mut Tx| s.zoom = mode);
        zoom = zoom.child(button);
    }

    let mut panel = col()
        .key("pin-root")
        .w_full()
        .h_full()
        .padding(9.0)
        .gap(6.0)
        .radius(WINDOW_RADIUS)
        // El relleno de la raíz es la única superficie opaca de una ventana
        // translúcida: el clip redondeado deja transparentes las esquinas (el
        // radio solo no basta en todos los caminos de pintado).
        .clip_rounded(WINDOW_RADIUS)
        .fill(theme.bg)
        .layer_opacity(s.opacity.alpha())
        .child(bar)
        .child(zoom);
    if let Some(content) = &s.content {
        let image = el()
            .key("pin-image")
            .w_full()
            .h_full()
            .pixels_fit(&content.image, SurfaceFit::Fit)
            .surface_unscaled(s.zoom.unscaled())
            .scale(s.zoom.scale())
            .label(content.name.clone())
            .window_drag();
        panel = panel.child(
            el().key("pin-viewport")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .clip_soft(0.0)
                .child(image),
        );
    }
    panel
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    #[test]
    fn synthetic_pin_has_accessible_close_control() {
        let pin = Pin {
            content: Some(PinContent {
                name: "Prueba.png".into(),
                original_size: (1, 1),
                image: Pixels::from_rgba(1, 1, vec![8, 0, 0, 255]),
            }),
            ..Pin::default()
        };
        let env = rune::Env {
            system_dark: true,
            scale: 1.5,
        };
        let presentation = spec();
        let mut runtime = rune::Runtime::new(pin, presentation.view, presentation.size, env);
        runtime.frame(0.0);
        assert!(runtime.find("unpin").is_some());
    }

    #[test]
    fn refuses_missing_pin_source_without_starting_a_window() {
        assert!(PinContent::from_png(Path::new("?:\\no-es-un-archivo.png")).is_err());
    }

    #[test]
    fn view_renders_opacity_and_zoom_controls_in_headless() {
        let pin = Pin {
            content: Some(PinContent {
                name: "Controles.png".into(),
                original_size: (4, 3),
                image: Pixels::from_rgba(4, 3, vec![16; 4 * 3 * 4]),
            }),
            ..Pin::default()
        };
        let env = rune::Env {
            system_dark: true,
            scale: 1.0,
        };
        let presentation = spec();
        let mut runtime = rune::Runtime::new(pin, presentation.view, presentation.size, env);
        runtime.frame(0.0);

        for key in [
            "pin-root",
            "pin-opacity",
            "unpin",
            "pin-zoom-fit",
            "pin-zoom-100",
            "pin-zoom-200",
            "pin-viewport",
            "pin-image",
        ] {
            assert!(runtime.find(key).is_some(), "falta el control {key}");
        }
    }

    #[test]
    fn opacity_is_applied_to_the_root_layer() {
        let pin = Pin {
            opacity: Opacity::P50,
            ..Pin::default()
        };
        let env = rune::Env {
            system_dark: true,
            scale: 1.0,
        };
        let presentation = spec();
        let mut runtime = rune::Runtime::new(pin, presentation.view, presentation.size, env);
        runtime.frame(0.0);

        let root = runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("pin-root"))
            .expect("el panel raíz existe");
        assert!(
            (root.layer_opacity - 0.5).abs() < 1e-3,
            "opacidad de capa aplicada: {}",
            root.layer_opacity
        );
    }
    /// FRAME-ROUND-01: la ventana del pin es translúcida y la raíz es la única
    /// superficie opaca; con radio, las esquinas quedan transparentes en vez
    /// de un cuadrado opaco bajo los controles redondeados.
    #[test]
    fn pin_root_is_rounded_so_the_window_has_no_square_corners() {
        let pin = Pin::default();
        let env = rune::Env {
            system_dark: true,
            scale: 1.0,
        };
        let presentation = spec();
        let mut runtime = rune::Runtime::new(pin, presentation.view, presentation.size, env);
        runtime.frame(0.0);

        let root = runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("pin-root"))
            .expect("el panel raíz existe");
        assert!(
            (root.radius - WINDOW_RADIUS).abs() < 1e-4,
            "la raíz del pin debe dibujarse con el radio de la ventana: {}",
            root.radius
        );
        assert!(
            root.radius > 5.0,
            "el radio de la ventana debe superar el de los controles (5): {}",
            root.radius
        );
    }

    #[test]
    fn opacity_clamps_and_snaps_to_steps() {
        assert_eq!(Opacity::from_percent(0), Opacity::P25);
        assert_eq!(Opacity::from_percent(255), Opacity::FULL);
        assert_eq!(Opacity::from_percent(100), Opacity::FULL);
        assert_eq!(Opacity::from_percent(74), Opacity::P75);
        assert_eq!(Opacity::from_percent(60), Opacity::P50);
        assert_eq!(Opacity::from_percent(37), Opacity::P25);
        for percent in 0..=255u8 {
            let snapped = Opacity::from_percent(percent);
            assert!(
                Opacity::STEPS.contains(&snapped.percent()),
                "{percent} no se llevó a un paso válido"
            );
        }
    }

    #[test]
    fn opacity_cycles_through_all_steps_and_wraps() {
        let mut opacity = Opacity::FULL;
        let mut seen = Vec::new();
        for _ in 0..Opacity::STEPS.len() {
            seen.push(opacity.percent());
            opacity = opacity.next();
        }
        assert_eq!(seen, vec![100, 75, 50, 25]);
        assert_eq!(opacity, Opacity::FULL, "next() vuelve a 100 %");

        assert_eq!(Opacity::FULL.prev(), Opacity::P25);
        assert_eq!(Opacity::P25.prev(), Opacity::P50);
        for step in Opacity::STEPS {
            let opacity = Opacity::from_percent(step);
            assert_eq!(opacity.prev().next(), opacity);
            assert_eq!(opacity.next().prev(), opacity);
        }
    }

    #[test]
    fn opacity_alpha_matches_percent() {
        assert!((Opacity::FULL.alpha() - 1.0).abs() < 1e-6);
        assert!((Opacity::P75.alpha() - 0.75).abs() < 1e-6);
        assert!((Opacity::P50.alpha() - 0.5).abs() < 1e-6);
        assert!((Opacity::P25.alpha() - 0.25).abs() < 1e-6);
        assert_eq!(Opacity::P75.label(), "75 %");
    }

    #[test]
    fn zoom_cycles_and_never_uses_a_distorting_fit() {
        let mut zoom = Zoom::Fit;
        let mut seen = Vec::new();
        for _ in 0..Zoom::ALL.len() {
            seen.push(zoom);
            zoom = zoom.next();
        }
        assert_eq!(seen, vec![Zoom::Fit, Zoom::Actual, Zoom::Double]);
        assert_eq!(zoom, Zoom::Fit, "next() vuelve a Fit");

        assert_eq!(Zoom::Fit.prev(), Zoom::Double);
        assert_eq!(Zoom::Double.prev(), Zoom::Actual);
        assert_eq!(Zoom::Actual.prev(), Zoom::Fit);
        for mode in Zoom::ALL {
            assert_eq!(mode.next().prev(), mode);
            // El zoom nunca deforma: o encaja con Fit o usa escala uniforme sin recorte.
            assert!(
                !mode.unscaled() || mode.scale() >= 1.0,
                "{mode:?} debe escalar de forma uniforme"
            );
        }
        assert_eq!(
            Zoom::ALL.map(|mode| mode.scale()),
            [1.0, 1.0, 2.0],
            "Fit y 100 % no escalan el elemento; 200 % duplica"
        );
        assert_eq!(
            Zoom::ALL.map(|mode| mode.unscaled()),
            [false, true, true],
            "sólo Ajustar deja que Fit dimensione la imagen"
        );
        assert_eq!(
            Zoom::ALL.map(|mode| mode.label()),
            ["Ajustar", "100 %", "200 %"]
        );
        assert_eq!(
            Zoom::ALL.map(|mode| mode.key()),
            ["pin-zoom-fit", "pin-zoom-100", "pin-zoom-200"]
        );
        assert_ne!(Zoom::Fit.key(), Zoom::Actual.key());
        assert_ne!(Zoom::Actual.key(), Zoom::Double.key());
    }

    #[test]
    fn nudge_moves_in_whole_physical_pixels() {
        assert_eq!(nudge_physical_delta(Nudge::Left, 8.0, 1.0), (-8, 0));
        assert_eq!(nudge_physical_delta(Nudge::Right, 8.0, 1.0), (8, 0));
        assert_eq!(nudge_physical_delta(Nudge::Up, 8.0, 1.0), (0, -8));
        assert_eq!(nudge_physical_delta(Nudge::Down, 8.0, 1.0), (0, 8));

        // Paso lógico -> físico según el scale del monitor.
        assert_eq!(nudge_physical_delta(Nudge::Right, 8.0, 1.5), (12, 0));
        assert_eq!(nudge_physical_delta(Nudge::Right, 8.0, 2.0), (16, 0));
        assert_eq!(
            nudge_physical_delta(Nudge::Down, NUDGE_POINTS_FAST, 1.25),
            (0, 40)
        );

        // Nunca cero y scale inválido vale 1.0.
        assert_eq!(
            nudge_physical_delta(Nudge::Left, 0.0, 1.0),
            (-NUDGE_POINTS as i32, 0)
        );
        assert_eq!(nudge_physical_delta(Nudge::Left, 8.0, 0.0), (-8, 0));
        assert_eq!(nudge_physical_delta(Nudge::Left, 8.0, f64::NAN), (-8, 0));
        assert_eq!(nudge_physical_delta(Nudge::Left, -4.0, 1.0), (-8, 0));
    }

    #[test]
    fn nudge_positions_are_coherent_and_saturating() {
        let start = (100, 200);
        assert_eq!(nudge_position(start, Nudge::Right, 8.0, 1.0), (108, 200));
        assert_eq!(nudge_position(start, Nudge::Left, 8.0, 1.0), (92, 200));
        assert_eq!(nudge_position(start, Nudge::Up, 8.0, 2.0), (100, 184));
        assert_eq!(nudge_position(start, Nudge::Down, 8.0, 1.5), (100, 212));
        // Negativo es válido (monitores a la izquierda/arriba del principal).
        assert_eq!(
            nudge_position((-10, -20), Nudge::Left, 8.0, 1.0),
            (-18, -20)
        );
        // Sin overflow en los extremos.
        assert_eq!(
            nudge_position((i32::MAX, i32::MIN), Nudge::Right, 8.0, 2.0),
            (i32::MAX, i32::MIN)
        );
        assert_eq!(
            nudge_position((i32::MAX, i32::MIN), Nudge::Down, 8.0, 2.0),
            (i32::MAX, i32::MIN + 16)
        );
        assert_eq!(
            nudge_position((i32::MAX, i32::MIN), Nudge::Up, 8.0, 2.0),
            (i32::MAX, i32::MIN)
        );
    }

    #[test]
    fn keyboard_shortcuts_update_state_without_a_desktop() {
        let mut pin = Pin::default();

        let press = |pin: &mut Pin, key: Key, mods: Mods| {
            let mut tx = Tx::default();
            handle_key(pin, &KeyEvent { key, mods }, &mut tx)
        };

        assert!(press(&mut pin, Key::Text("o".into()), Mods::default()));
        assert_eq!(pin.opacity, Opacity::P75);
        assert!(press(&mut pin, Key::Text("O".into()), Mods::default()));
        assert_eq!(pin.opacity, Opacity::P50);

        assert!(press(&mut pin, Key::Text("2".into()), Mods::default()));
        assert_eq!(pin.zoom, Zoom::Double);
        assert!(press(&mut pin, Key::Text("-".into()), Mods::default()));
        assert_eq!(pin.zoom, Zoom::Actual);
        assert!(press(&mut pin, Key::Text("+".into()), Mods::default()));
        assert_eq!(pin.zoom, Zoom::Double);
        assert!(press(&mut pin, Key::Text("1".into()), Mods::default()));
        assert_eq!(pin.zoom, Zoom::Actual);
        assert!(press(&mut pin, Key::Text("f".into()), Mods::default()));
        assert_eq!(pin.zoom, Zoom::Fit);

        // Flechas: se consumen y no rompen sin ventana enlazada.
        assert!(press(&mut pin, Key::Left, Mods::default()));
        assert!(press(
            &mut pin,
            Key::Down,
            Mods {
                shift: true,
                ..Mods::default()
            }
        ));
        assert_eq!(pin.zoom, Zoom::Fit, "las flechas no tocan el zoom");

        assert!(press(&mut pin, Key::Escape, Mods::default()));
        assert!(!press(&mut pin, Key::Text("z".into()), Mods::default()));
    }

    #[test]
    fn pin_window_slots_start_empty_and_are_shared_on_clone() {
        let window = PinWindow::default();
        assert!(window.handle().is_none());
        assert!(!window.is_attached());
        let clone = window.clone();
        assert!(
            clone.handle().is_none(),
            "el hueco compartido empieza vacío"
        );
        assert!(!window.nudge(Nudge::Left, NUDGE_POINTS));
    }

    #[test]
    fn pins_keep_independent_view_state() {
        let first = Pin::default();
        let second = Pin::default();
        assert_eq!(first.opacity, second.opacity);
        let mut first = first;
        first.opacity = Opacity::P25;
        first.zoom = Zoom::Double;
        assert_eq!(second.opacity, Opacity::FULL);
        assert_eq!(second.zoom, Zoom::Fit);
        assert!(!first.window.is_attached() && !second.window.is_attached());
    }
}
