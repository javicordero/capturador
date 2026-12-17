//! A bounded image preview for a Rune always-on-top pin. The source stays on disk.
//!
//! # Contrato de la ventana fijada
//!
//! * La raíz y la imagen son arrastrables con el ratón: actualizan la posición lógica
//!   del overlay (`OverlayPlacement::Rect`) mediante `PinWindow::move_to`, sin depender
//!   del gestor de ventanas. Los botones de la barra conservan su pulsación y no arrastran.
//! * La barra superior reutiliza los iconos, la paleta y los textos de la interfaz de
//!   captura: guardar, copiar, copiar ruta, fijar (activo), abrir, quitar del lote y
//!   «Desfijar». Las acciones del hub se delegan con `OnPinAction`.
//! * Escape y el botón «Desfijar» cierran la ventana (`Tx::close_window` si no hay hub).
//! * Las flechas mueven la posición lógica unos puntos (Shift: paso largo).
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
//!
//! # Previsualizaciones: admisión, presupuesto y generación
//!
//! Todas las ventanas fijadas comparten un presupuesto de RGBA decodificados
//! ([`MAX_DECODED_PREVIEWS`]) y una **admisión acotada** de decodificaciones concurrentes
//! (`MAX_CONCURRENT_DECODES`): las peticiones de más esperan turno en vez de decodificar
//! todas a la vez, así el pico de memoria y de CPU no crece con el número de pins abiertos.
//!
//! Una preview **en uso** por un pin (lease) nunca se desaloja: el presupuesto solo
//! descarta entradas sin uso, de modo que abrir más pins que el tope no provoca
//! re-decodificaciones continuas ni deja la vista atrapada en el placeholder. Al cerrar el
//! último pin que usa una preview, sus píxeles se liberan.
//!
//! La vista no decodifica en el hilo de UI: si la preview no está retenida, pide la
//! re-decodificación a un hilo worker y dibuja un placeholder mientras llega. Cada petición
//! lleva una generación: un resultado viejo (el pin se cerró o la entrada cambió) se
//! descarta al llegar, sin retenerlo, y ni siquiera se decodifica si la petición dejó de ser
//! la vigente mientras esperaba turno. La ventana no se cierra ni pierde foco, controles o
//! identidad; la apertura normal sigue decodificando en un hilo worker.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API de ventanas fijadas ejercitada por las pruebas; el binario usa un subconjunto"
    )
)]
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak},
};

use crate::preferences::Language;
use rune::{
    AppSpec, Color, Cx, Drag, El, Key, KeyEvent, OverlayHandle, OverlayPlacement, Phase, Pixels,
    SurfaceFit, TextStyle, Tx, WindowHandle, col, el, row, text,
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

/// Máximo de previsualizaciones RGBA retenidas **sin uso** entre todas las
/// ventanas fijadas. Cada una está acotada a 1080×1080 (≤ ~4,6 MB). Las
/// previews que un pin abierto está usando no se desalojan: con más pins que
/// este tope el presupuesto se supera a propósito (cada pin vivo retiene la
/// suya, ≤ ~4,6 MB) antes que re-decodificar en bucle.
pub const MAX_DECODED_PREVIEWS: usize = 6;

/// Tope de decodificaciones de preview simultáneas por proceso.
///
/// Acota el pico de memoria y de CPU: cada decodificación materializa el PNG
/// completo antes de reducirlo. Las peticiones de más esperan turno; no se
/// pierde ninguna.
const MAX_CONCURRENT_DECODES: usize = 2;

pub(crate) fn guarded_decode<T>(decode: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(decode))
        .unwrap_or_else(|_| Err("Fallo inesperado al decodificar la imagen.".into()))
}

type DecodeJob = Box<dyn FnOnce() + Send>;

/// Una ruta siempre va a la misma cola: la segunda apertura verá la entrada
/// de la primera. Rune solo ocupa un worker mientras haya trabajo pendiente.
pub(crate) fn enqueue_decode(
    path: &Path,
    job: impl FnOnce() + Send + 'static,
) -> Result<(), &'static str> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    path.hash(&mut hash);
    let index = hash.finish() as usize % MAX_CONCURRENT_DECODES;
    static QUEUES: std::sync::LazyLock<[rune::task::Queue<DecodeJob>; MAX_CONCURRENT_DECODES]> =
        std::sync::LazyLock::new(|| std::array::from_fn(decode_queue));
    QUEUES[index]
        .send(Box::new(job))
        .map_err(|_| "Cola de previsualizaciones no disponible.")
}

fn decode_queue(index: usize) -> rune::task::Queue<DecodeJob> {
    rune::task::queue(format!("capturador-pin-{index}"), |job: DecodeJob| {
        // Un pánico sin capturar desconectaría la cola y descartaría el resto.
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).is_err() {
            eprintln!("pin: fallo inesperado en la cola de previsualizaciones");
        }
        std::ops::ControlFlow::Continue(())
    })
}

/// Presupuesto compartido de previsualizaciones decodificadas, con desalojo
/// LRU de las entradas **sin uso** (la menos reciente primero).
///
/// Las ventanas fijadas no retienen su RGBA directamente: [`PinContent`] lo
/// pide a su [`PreviewSlot`] y este presupuesto decide cuántos hay vivos. Al
/// desalojar, el slot suelta sus píxeles y la próxima vista pide su
/// re-decodificación a un hilo worker. La ventana sigue abierta: no se cierra
/// ningún pin ni cambian sus controles, foco o identidad.
pub struct PreviewCache {
    max: usize,
    entries: HashMap<PathBuf, Arc<PreviewSlot>>,
    /// Orden de uso: el frente es la entrada menos reciente.
    order: VecDeque<PathBuf>,
}

impl PreviewCache {
    /// Presupuesto de `max` entradas (0 = no retiene ninguna).
    pub fn new(max: usize) -> Self {
        Self {
            max,
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    /// Presupuesto compartible entre las ventanas y el `PinHost`.
    pub fn shared(max: usize) -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self::new(max)))
    }

    /// Entradas retenidas ahora mismo.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// `true` si no hay ninguna entrada retenida.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Tope configurado.
    pub fn max(&self) -> usize {
        self.max
    }

    /// `true` si `path` está retenida.
    pub fn contains(&self, path: &Path) -> bool {
        self.entries.contains_key(path)
    }

    /// Entrada de `path`, marcándola como la más reciente.
    pub fn get(&mut self, path: &Path) -> Option<Arc<PreviewSlot>> {
        let slot = self.entries.get(path).cloned()?;
        self.touch(path);
        Some(slot)
    }

    /// Registra `slot` para `path` y desaloja entradas **sin uso** si el
    /// presupuesto se supera (nunca una preview que un pin esté usando).
    /// Devuelve la entrada canónica de `path`.
    pub fn insert(&mut self, path: PathBuf, slot: Arc<PreviewSlot>) -> Arc<PreviewSlot> {
        if let Some(existing) = self.entries.get(&path).cloned() {
            self.touch(&path);
            return existing;
        }
        self.entries.insert(path.clone(), Arc::clone(&slot));
        self.order.push_back(path);
        self.enforce_budget();
        slot
    }

    /// Retira `path` si la entrada es exactamente `slot` (cierre del último
    /// pin que la usaba). No toca otra entrada de la misma ruta.
    fn remove(&mut self, path: &Path, slot: &Arc<PreviewSlot>) {
        let is_entry = self
            .entries
            .get(path)
            .is_some_and(|entry| Arc::ptr_eq(entry, slot));
        if is_entry {
            self.entries.remove(path);
            self.order.retain(|candidate| candidate != path);
        }
    }

    fn touch(&mut self, path: &Path) {
        if let Some(index) = self.order.iter().position(|candidate| candidate == path) {
            if let Some(path) = self.order.remove(index) {
                self.order.push_back(path);
            }
        }
    }

    fn enforce_budget(&mut self) {
        while self.entries.len() > self.max {
            // Nunca se desaloja una preview en uso: con más pins que
            // presupuesto se retiene de más a propósito antes que
            // re-decodificar en bucle. El presupuesto 0 sí es el modo
            // explícito de «no retener nada» (escenas y pruebas).
            let victim = self
                .order
                .iter()
                .find(|path| {
                    self.max == 0
                        || self
                            .entries
                            .get(*path)
                            .is_some_and(|slot| !slot.is_in_use())
                })
                .cloned();
            let Some(path) = victim else {
                break;
            };
            self.order.retain(|candidate| candidate != &path);
            if let Some(slot) = self.entries.remove(&path) {
                // Nada en uso se retiene: el slot suelta su RGBA; un frame que
                // lo esté pintando conserva su propio clon de `Pixels`.
                slot.evict();
            }
        }
    }
}

/// Previsualización decodificada de una captura fijada, compartida entre su
/// ventana y el presupuesto global.
///
/// El RGBA vive en [`PreviewState::rgba`] sólo mientras el presupuesto lo
/// retiene. Tras un desalojo, [`Self::request`] lanza un worker y devuelve
/// `None` (la vista dibuja un placeholder); al terminar, el worker aplica el
/// resultado sólo si sigue siendo la generación vigente y el pin no se cerró.
/// Una respuesta vieja se descarta: el hilo ya lanzado no se puede
/// interrumpir, pero su resultado no se retiene.
pub struct PreviewSlot {
    path: PathBuf,
    original_size: (u32, u32),
    state: Mutex<PreviewState>,
    cache: Weak<Mutex<PreviewCache>>,
}

struct PreviewState {
    /// RGBA retenido por el presupuesto (`None` tras desalojo o cierre).
    rgba: Option<Pixels>,
    /// Generación vigente: sólo el resultado de esta generación se aplica.
    generation: u64,
    /// Generación que un worker está decodificando, si hay.
    in_flight: Option<u64>,
    /// Contenidos que usan este slot; al llegar a 0 se libera.
    leases: usize,
    /// Ventanas que deben repintarse cuando llegue el resultado vigente.
    wakers: Vec<PinWindow>,
}

impl PreviewSlot {
    fn new(
        path: PathBuf,
        original_size: (u32, u32),
        pixels: Pixels,
        cache: Weak<Mutex<PreviewCache>>,
    ) -> Self {
        Self {
            path,
            original_size,
            state: Mutex::new(PreviewState {
                rgba: Some(pixels),
                generation: 0,
                in_flight: None,
                leases: 0,
                wakers: Vec::new(),
            }),
            cache,
        }
    }

    /// Tamaño original del PNG (el de la captura, no el de la previsualización).
    pub fn original_size(&self) -> (u32, u32) {
        self.original_size
    }

    /// `true` si los píxeles siguen retenidos (pruebas y diagnóstico).
    pub fn is_decoded(&self) -> bool {
        lock(&self.state).rgba.is_some()
    }

    /// `true` si hay una petición vigente en vuelo (pruebas y diagnóstico).
    pub fn is_decoding(&self) -> bool {
        lock(&self.state).in_flight.is_some()
    }

    /// Generación vigente de la petición (pruebas y diagnóstico).
    pub fn generation(&self) -> u64 {
        lock(&self.state).generation
    }

    /// Pide la previsualización **sin bloquear**.
    ///
    /// Si el RGBA está retenido lo devuelve. Si fue desalojado lanza (o
    /// reutiliza) un hilo worker que lo re-decodifica y registra el resultado
    /// como `waker` para repintar la ventana al terminar; mientras tanto
    /// devuelve `None` para que la vista dibuje el placeholder.
    pub fn request(self: &Arc<Self>, waker: Option<PinWindow>) -> Option<Pixels> {
        let mut spawn = None;
        {
            let mut state = lock(&self.state);
            if let Some(pixels) = state.rgba.clone() {
                return Some(pixels);
            }
            if state.leases == 0 || self.cache.strong_count() == 0 {
                return None;
            }
            if let Some(waker) = waker
                && !state.wakers.iter().any(|known| known.same(&waker))
            {
                state.wakers.push(waker);
            }
            if state.in_flight != Some(state.generation) {
                state.generation = state.generation.wrapping_add(1);
                state.in_flight = Some(state.generation);
                spawn = Some(state.generation);
            }
        }
        if let Some(generation) = spawn {
            self.spawn(generation);
        }
        None
    }

    /// Decodifica `generation` en un hilo worker (nunca en el de UI), con
    /// admisión acotada y comprobación de vigencia antes de decodificar.
    fn spawn(self: &Arc<Self>, generation: u64) {
        let slot = Arc::clone(self);
        let worker = enqueue_decode(&self.path, move || {
            // Cancelación por generación: mientras esperaba turno el pin
            // pudo cerrarse o la petición ser reemplazada; no decodifiques.
            if slot.cache.strong_count() == 0 || !slot.is_current(generation) {
                slot.abandon(generation);
                return;
            }
            match guarded_decode(|| decode_preview(&slot.path)) {
                Ok((_, pixels)) => {
                    slot.land(generation, pixels);
                }
                Err(error) => {
                    eprintln!("pin: no se pudo redecodificar la vista previa: {error}");
                    slot.abandon(generation);
                }
            }
        });
        if let Err(error) = worker {
            eprintln!("pin: no se pudo iniciar la redecodificación: {error}");
            self.abandon(generation);
        }
    }

    /// Aplica el resultado de `generation` si sigue vigente y hay algún pin
    /// abierto; si no, lo suelta sin retenerlo. Devuelve `true` si lo aplicó.
    fn land(self: &Arc<Self>, generation: u64, pixels: Pixels) -> bool {
        let Some(cache) = self.cache.upgrade() else {
            self.abandon(generation);
            return false;
        };
        let wakers = {
            let mut cache = lock(&cache);
            let mut state = lock(&self.state);
            if state.generation != generation || state.leases == 0 {
                // Respuesta vieja o pin cerrado: se descarta, no se retiene.
                if state.in_flight == Some(generation) {
                    state.in_flight = None;
                }
                return false;
            }
            state.in_flight = None;
            state.rgba = Some(pixels);
            let wakers = std::mem::take(&mut state.wakers);
            drop(state);
            let canonical = cache.insert(self.path.clone(), Arc::clone(self));
            if !Arc::ptr_eq(&canonical, self) {
                // Otra ventana registró la misma ruta mientras decodificábamos:
                // no retengas una segunda copia, manda la canónica.
                self.evict();
            }
            wakers
        };
        for waker in wakers {
            waker.wake();
        }
        true
    }

    /// La decodificación falló o no pudo empezar: retira la petición si sigue
    /// siendo la vigente (sin tocar una más nueva).
    fn abandon(self: &Arc<Self>, generation: u64) {
        let mut state = lock(&self.state);
        if state.in_flight == Some(generation) {
            state.in_flight = None;
            state.wakers.clear();
        }
    }

    /// Suma un uso (otro `PinContent` comparte estos píxeles).
    fn acquire_lease(self: &Arc<Self>) {
        let mut state = lock(&self.state);
        state.leases = state.leases.saturating_add(1);
    }

    /// Suelta un uso; el último libera los píxeles, invalida lo pendiente y
    /// retira la entrada del presupuesto.
    fn release_lease(self: &Arc<Self>) {
        let Some(cache) = self.cache.upgrade() else {
            let mut state = lock(&self.state);
            drop_lease(&mut state);
            return;
        };
        let mut cache = lock(&cache);
        let mut state = lock(&self.state);
        if !drop_lease(&mut state) {
            return;
        }
        drop(state);
        cache.remove(&self.path, self);
    }

    /// Marca esta previsualización como la más reciente del presupuesto.
    fn touch(&self) {
        if let Some(cache) = self.cache.upgrade() {
            let _ = lock(&cache).get(&self.path);
        }
    }

    /// `true` si algún contenido (pin abierto) usa esta preview: el
    /// presupuesto no la desaloja.
    fn is_in_use(&self) -> bool {
        lock(&self.state).leases > 0
    }

    /// `true` si `generation` sigue siendo la petición vigente: el pin no se
    /// cerró, la entrada no se desalojó y no hay ya píxeles retenidos.
    fn is_current(&self, generation: u64) -> bool {
        let state = lock(&self.state);
        state.generation == generation && state.leases > 0 && state.rgba.is_none()
    }

    /// Suelta los píxeles al desalojar e invalida cualquier resultado en
    /// vuelo: al llegar se descartará en vez de reinsertarse.
    fn evict(&self) {
        let mut state = lock(&self.state);
        state.rgba = None;
        state.generation = state.generation.wrapping_add(1);
        state.in_flight = None;
        state.wakers.clear();
    }
}

/// Baja el contador de usos; con el último libera el RGBA y lo pendiente.
/// Devuelve `true` si era el último.
fn drop_lease(state: &mut PreviewState) -> bool {
    state.leases = state.leases.saturating_sub(1);
    if state.leases != 0 {
        return false;
    }
    state.rgba = None;
    state.generation = state.generation.wrapping_add(1);
    state.in_flight = None;
    state.wakers.clear();
    true
}

/// Decodifica `path` a una previsualización RGBA de lado máximo 1080.
///
/// Es la misma lectura acotada que hacía `PinContent`: límites de memoria y
/// dimensiones explícitos, reducción antes de materializar el RGBA final.
fn decode_preview(path: &Path) -> Result<((u32, u32), Pixels), String> {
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
        // La miniatura se materializa con el original vivo, pero la conversión
        // a RGBA ocurre después de soltarlo: así el buffer RGBA de la preview
        // no se suma al pico de la imagen completa.
        let thumbnail = original.thumbnail(1080, 1080);
        drop(original);
        thumbnail.into_rgba8()
    } else {
        original.into_rgba8()
    };
    Ok((
        original_size,
        Pixels::from_rgba(preview.width(), preview.height(), preview.into_raw()),
    ))
}

pub struct PinContent {
    name: String,
    preview: Arc<PreviewSlot>,
}

impl PinContent {
    /// Decodifica el PNG (previsualización ≤1080×1080) y lo registra en
    /// `cache`. Llamar desde un hilo worker, nunca desde la vista.
    pub fn from_png(path: &Path, cache: &Arc<Mutex<PreviewCache>>) -> Result<Self, String> {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if let Some(preview) = lock(cache).get(path) {
            preview.acquire_lease();
            return Ok(Self { name, preview });
        }
        let (original_size, pixels) = decode_preview(path)?;
        let preview = Arc::new(PreviewSlot::new(
            path.to_path_buf(),
            original_size,
            pixels,
            Arc::downgrade(cache),
        ));
        // El pin que la abre la usa desde ya: el presupuesto no desaloja una
        // preview en uso.
        preview.acquire_lease();
        let canonical = {
            let mut cache = lock(cache);
            let canonical = cache.insert(path.to_path_buf(), Arc::clone(&preview));
            if !Arc::ptr_eq(&canonical, &preview) {
                // Otra ventana registró la misma ruta mientras decodificábamos:
                // con el presupuesto bloqueado nadie puede liberar la canónica
                // entre elegirla y quedarnos con un uso.
                canonical.acquire_lease();
            }
            canonical
        };
        if !Arc::ptr_eq(&canonical, &preview) {
            // Suelta la copia no canónica en vez de retener dos RGBA.
            preview.release_lease();
        }
        Ok(Self {
            name,
            preview: canonical,
        })
    }

    /// Contenido ya decodificado, para escenas y pruebas: no participa de
    /// ningún presupuesto compartido.
    pub fn from_pixels(name: impl Into<String>, original_size: (u32, u32), image: Pixels) -> Self {
        let preview = Arc::new(PreviewSlot::new(
            PathBuf::new(),
            original_size,
            image,
            Weak::new(),
        ));
        preview.acquire_lease();
        Self {
            name: name.into(),
            preview,
        }
    }

    /// Nombre del archivo de la captura fijada.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Tamaño original del PNG.
    pub fn original_size(&self) -> (u32, u32) {
        self.preview.original_size()
    }

    /// Píxeles actuales **sin bloquear**: si el presupuesto los desalojó,
    /// lanza (o reutiliza) la re-decodificación en un worker y devuelve
    /// `None` para que la vista dibuje el placeholder.
    pub fn image(&self) -> Option<Pixels> {
        self.preview.request(None)
    }

    /// Como [`Self::image`], pero repinta `window` cuando el worker termina.
    pub fn image_for_window(&self, window: &PinWindow) -> Option<Pixels> {
        self.preview.request(Some(window.clone()))
    }

    /// Marca la previsualización como la más reciente del presupuesto.
    pub fn touch(&self) {
        self.preview.touch();
    }

    /// Entrada compartida (pruebas del presupuesto).
    pub fn preview(&self) -> &Arc<PreviewSlot> {
        &self.preview
    }
}

impl Drop for PinContent {
    fn drop(&mut self) {
        // Cerrar el pin (o reemplazar su contenido) suelta el uso: el último
        // libera el RGBA e invalida cualquier decodificación pendiente.
        self.preview.release_lease();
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

/// Posición y tamaño lógicos de una ventana fijada dentro de su pantalla.
///
/// En Wayland layer-shell las coordenadas de [`OverlayPlacement::Rect`] son
/// puntos lógicos desde la esquina superior izquierda de la salida; en el
/// resto de plataformas Rune hace la conversión a píxeles físicos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PinGeometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl PinGeometry {
    /// Colocación lista para `OverlayHandle::set_placement`.
    pub fn placement(self) -> OverlayPlacement {
        OverlayPlacement::Rect {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
        }
    }
}

/// Hueco compartido con el registro de pins para conservar el `OverlayHandle`
/// sin crear un ciclo de referencias: el estado `Pin` guarda un `Weak` a este
/// `Arc` y el `PinHost` conserva el `Arc` fuerte.
pub(crate) type PinOverlaySlot = Arc<Mutex<Option<OverlayHandle<Pin>>>>;

/// Enlace de ida y vuelta con la ventana nativa de este pin.
///
/// `pin_runtime` rellena el hueco en `on_created`/`attach_overlay` (mismo `Arc`
/// que el estado `Pin`), y la vista y el manejador de teclas lo leen. Es
/// `Clone` y barato: compartir el hueco entre el estado y la factoría no
/// duplica estado ni rompe los IDs/claves de `pin_runtime`.
#[derive(Clone, Default)]
pub struct PinWindow {
    slot: Arc<Mutex<PinWindowSlot>>,
}

#[derive(Default)]
struct PinWindowSlot {
    /// Ventana nativa clásica (compatibilidad y pruebas de `WindowSpec`).
    window: Option<WindowHandle>,
    geometry: Option<PinGeometry>,
    overlay: Option<std::sync::Weak<Mutex<Option<OverlayHandle<Pin>>>>>,
}

impl PinWindow {
    /// La ventana nativa clásica, si Rune ya la creó.
    pub fn handle(&self) -> Option<WindowHandle> {
        lock(&self.slot).window.clone()
    }

    /// Guarda la ventana nativa clásica. Idempotente.
    pub fn attach(&self, handle: WindowHandle) {
        lock(&self.slot).window = Some(handle);
    }

    /// Enlaza el handle de overlay (débil) y la geometría lógica inicial.
    pub(crate) fn attach_overlay(
        &self,
        overlay: std::sync::Weak<Mutex<Option<OverlayHandle<Pin>>>>,
        geometry: PinGeometry,
    ) {
        let mut state = lock(&self.slot);
        state.overlay = Some(overlay);
        state.geometry = Some(geometry);
    }

    /// Estado con geometría lógica conocida y sin handle, útil en pruebas headless.
    pub fn with_geometry(geometry: PinGeometry) -> Self {
        let window = Self::default();
        lock(&window.slot).geometry = Some(geometry);
        window
    }

    /// Geometría lógica actual.
    pub fn geometry(&self) -> Option<PinGeometry> {
        lock(&self.slot).geometry
    }

    /// Posición lógica actual `(x, y)`.
    pub fn position(&self) -> Option<(f32, f32)> {
        lock(&self.slot).geometry.map(|geometry| (geometry.x, geometry.y))
    }

    /// `true` si la factoría ya enlazó la ventana o el overlay.
    pub fn is_attached(&self) -> bool {
        let state = lock(&self.slot);
        state.window.is_some() || state.geometry.is_some()
    }

    /// Mueve la ventana a la posición lógica `(x, y)`.
    ///
    /// En overlay actualiza la geometría y pide `set_placement`; sin handle
    /// (headless o antes de crear la ventana) solo conserva la geometría. Un
    /// valor no finito se rechaza sin tocar nada.
    pub fn move_to(&self, x: f32, y: f32) -> bool {
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        let (geometry, overlay) = {
            let mut state = lock(&self.slot);
            let Some(geometry) = &mut state.geometry else {
                return false;
            };
            geometry.x = x;
            geometry.y = y;
            let geometry = *geometry;
            (geometry, state.overlay.as_ref().and_then(std::sync::Weak::upgrade))
        };
        if let Some(slot) = overlay {
            let handle = lock(&slot).clone();
            if let Some(handle) = handle {
                handle.set_placement(Some(geometry.placement()));
            }
        }
        true
    }

    /// Mueve la ventana `step_points` puntos lógicos en `direction`.
    ///
    /// `false` cuando la ventana aún no tiene geometría (headless antes de
    /// enlazar o `WindowSpec` sin `on_created`): es un no-op seguro.
    pub fn nudge(&self, direction: Nudge, step_points: f32) -> bool {
        let Some(geometry) = self.geometry() else {
            return false;
        };
        // Compatibilidad con la ventana clásica: si solo hay WindowHandle,
        // conserva el movimiento físico que ya existía.
        let has_overlay = lock(&self.slot).overlay.is_some();
        if let Some(handle) = self.handle().filter(|_| !has_overlay) {
            let Some(placement) = handle.placement() else {
                return false;
            };
            let next =
                nudge_position(placement.position, direction, step_points, placement.scale);
            handle.set_position(next);
            return true;
        }
        let step = if step_points.is_finite() && step_points > 0.0 {
            step_points
        } else {
            NUDGE_POINTS
        };
        let (dx, dy) = match direction {
            Nudge::Left => (-step, 0.0),
            Nudge::Right => (step, 0.0),
            Nudge::Up => (0.0, -step),
            Nudge::Down => (0.0, step),
        };
        self.move_to(geometry.x + dx, geometry.y + dy)
    }

    /// `true` si ambos huecos son la misma ventana (mismo `Arc`).
    fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.slot, &other.slot)
    }

    /// Pide un repintado sin cambiar foco, controles ni identidad de ventana.
    pub fn wake(&self) {
        let overlay = lock(&self.slot).overlay.as_ref().and_then(std::sync::Weak::upgrade);
        if let Some(slot) = overlay {
            if let Some(handle) = lock(&slot).clone() {
                handle.update(|_, _| {});
                return;
            }
        }
        let Some(handle) = self.handle() else {
            return;
        };
        let keep_awake = handle.keeps_awake();
        handle.set_keep_awake(!keep_awake);
        handle.set_keep_awake(keep_awake);
    }
}

/// Acción que un botón de la ventana fijada pide al hub.
///
/// El pin no ejecuta por sí mismo el guardado, el portapapeles ni el lote: los
/// reenvía al estado del hub con el mismo flujo que la barra de captura.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinCommand {
    Save,
    Copy,
    CopyPath,
    Open,
    Remove,
    Unpin,
}

/// Callback de acciones del pin. `Send + Sync` porque se guarda en el estado
/// del overlay y se invoca en el hilo de UI.
pub type OnPinAction = Arc<dyn Fn(PinCommand) + Send + Sync + 'static>;

pub struct Pin {
    pub content: Option<PinContent>,
    pub opacity: Opacity,
    pub zoom: Zoom,
    /// Ventana/overlay de este pin; lo rellena `pin_runtime` al crearlo.
    pub window: PinWindow,
    /// Idioma de las etiquetas de la barra.
    pub language: Language,
    /// Acciones del hub; si falta (pruebas o `--snap`) «Desfijar» cierra con `Tx`.
    pub on_action: Option<OnPinAction>,
}

impl Default for Pin {
    fn default() -> Self {
        Self {
            content: None,
            opacity: Opacity::default(),
            zoom: Zoom::default(),
            window: PinWindow::default(),
            language: Language::default(),
            on_action: None,
        }
    }
}

impl Pin {
    /// Estado de un pin con contenido ya decodificado y su hueco de ventana compartido.
    pub fn with_window(content: PinContent, window: PinWindow) -> Self {
        Self {
            content: Some(content),
            window,
            ..Self::default()
        }
    }

    /// Idioma de las etiquetas de la barra.
    pub fn with_language(mut self, language: Language) -> Self {
        self.language = language;
        self
    }

    /// Callback de acciones del hub.
    pub fn with_action(mut self, action: OnPinAction) -> Self {
        self.on_action = Some(action);
        self
    }

    /// Ejecuta una acción de la barra. En producción la atiende el hub; si no
    /// hay callback, «Desfijar» conserva el cierre directo de `WindowSpec`.
    pub fn dispatch(&self, command: PinCommand, tx: &mut Tx) {
        if let Some(action) = &self.on_action {
            action(command);
        } else if command == PinCommand::Unpin {
            tx.close_window();
        }
    }

    /// Mueve la ventana de este pin; ver [`PinWindow::nudge`].
    pub fn nudge(&self, direction: Nudge, step_points: f32) -> bool {
        self.window.nudge(direction, step_points)
    }

    /// Marca la previsualización como usada: el presupuesto LRU desaloja
    /// primero las que llevan más tiempo sin tocarse.
    pub fn touch_content(&self) {
        if let Some(content) = &self.content {
            content.touch();
        }
    }

    fn nudge_once(&self, direction: Nudge, fast: bool) -> bool {
        self.touch_content();
        let step = if fast {
            NUDGE_POINTS_FAST
        } else {
            NUDGE_POINTS
        };
        let _ = self.nudge(direction, step);
        true
    }
}

/// Calcula la posición lógica nueva del pin durante un arrastre.
///
/// En hosts con ventana real que notifican `window_moved` (Windows/X11/macOS),
/// `travel` es el desplazamiento total del puntero en puntos y se suma al
/// origen inicial. En Wayland layer-shell no hay posición global del puntero:
/// el puntero local se mide contra la superficie, así que se aplica su delta
/// local al origen actual.
pub fn drag_position(
    window_backed: bool,
    start: (f32, f32),
    current: (f32, f32),
    start_pointer: (f32, f32),
    current_pointer: (f32, f32),
    travel: (f32, f32),
) -> (f32, f32) {
    if window_backed {
        (start.0 + travel.0, start.1 + travel.1)
    } else {
        (
            current.0 + (current_pointer.0 - start_pointer.0),
            current.1 + (current_pointer.1 - start_pointer.1),
        )
    }
}

/// Arrastre manual de la ventana fijada: mueve la posición lógica desde la
/// barra o desde la imagen sin depender del gestor de ventanas.
fn drag_handler(s: &mut Pin, d: &mut Drag, _: &mut Tx) {
    match d.phase {
        Phase::Down => {
            if let Some((x, y)) = s.window.position() {
                let pointer = d.window_point();
                d.set_data_rect([pointer[0], pointer[1], x, y]);
                d.data = 1.0;
            }
        }
        Phase::Move => {
            if d.data == 0.0 {
                return;
            }
            let data = d.data_rect();
            let start = (data[2], data[3]);
            let current = s.window.position().unwrap_or(start);
            let pointer = d.window_point();
            let next = drag_position(
                d.screen_point().is_some(),
                start,
                current,
                (data[0], data[1]),
                (pointer[0], pointer[1]),
                (d.dx, d.dy),
            );
            s.window.move_to(next.0, next.1);
        }
        Phase::Up => {}
    }
}

fn scene_pinned(pin: &mut Pin) {
    let rgba = crate::screenshots::sample_rgba(640, 400, 3);
    pin.content = Some(PinContent::from_pixels(
        "Captura fijada.png",
        (640, 400),
        Pixels::from_rgba(640, 400, rgba),
    ));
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
pub(crate) fn handle_key(state: &mut Pin, event: &KeyEvent, tx: &mut Tx) -> bool {
    match &event.key {
        Key::Escape => {
            state.dispatch(PinCommand::Unpin, tx);
            true
        }
        Key::Left => state.nudge_once(Nudge::Left, event.mods.shift),
        Key::Right => state.nudge_once(Nudge::Right, event.mods.shift),
        Key::Up => state.nudge_once(Nudge::Up, event.mods.shift),
        Key::Down => state.nudge_once(Nudge::Down, event.mods.shift),
        Key::Text(value) => match value.as_str() {
            "o" | "O" => {
                state.opacity = state.opacity.next();
                state.touch_content();
                true
            }
            "+" | "=" => {
                state.zoom = state.zoom.next();
                state.touch_content();
                true
            }
            "-" => {
                state.zoom = state.zoom.prev();
                state.touch_content();
                true
            }
            "f" | "F" => {
                state.zoom = Zoom::Fit;
                state.touch_content();
                true
            }
            "1" => {
                state.zoom = Zoom::Actual;
                state.touch_content();
                true
            }
            "2" => {
                state.zoom = Zoom::Double;
                state.touch_content();
                true
            }
            _ => false,
        },
        _ => false,
    }
}

fn control(p: &crate::panel_theme::Palette, key: &str, label: &str, selected: bool) -> El {
    let (fill, color) = if selected {
        (p.accent, p.on_accent)
    } else {
        (p.surface, p.text_secondary)
    };
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .cursor(rune::Cursor::Pointer)
        .center()
        .h(22.0)
        .px(8.0)
        .radius(5.0)
        .fill(fill)
        .hover_fill(if selected {
            p.accent_hover
        } else {
            p.surface_hover
        })
        .child(text(label).font(TextStyle::new(11.0, 500.0)).color(color))
}

pub(crate) fn view(s: &Pin, cx: &mut Cx<Pin>) -> El {
    use crate::{capture_toolbar, i18n, icons, panel_theme};
    let palette = panel_theme::palette(cx.system_dark());
    let lang = s.language;
    let title = match &s.content {
        Some(c) => {
            let (width, height) = c.original_size();
            i18n::trf(
                lang,
                "pin.title",
                &[("width", &width.to_string()), ("height", &height.to_string())],
            )
        }
        None => i18n::tr(lang, "pin.empty").to_owned(),
    };

    let toolbar = capture_toolbar::bar("pin-toolbar", &palette)
        .child(capture_toolbar::drag_grip(&palette))
        .child(
            el().key("pin-title")
                .help(i18n::tr(lang, "pin.drag_help"))
                .grow(1.0)
                .px(4.0)
                .child(
                text(title)
                    .font(TextStyle::new(11.5, 550.0))
                    .color(palette.text_secondary),
            ),
        )
        .child(capture_toolbar::action_button(
            &palette,
            "pin-save",
            &icons::SAVE,
            i18n::tr(lang, "action.save"),
            false,
            false,
            true,
            |s: &mut Pin, tx: &mut Tx| s.dispatch(PinCommand::Save, tx),
        ))
        .child(capture_toolbar::action_button(
            &palette,
            "pin-copy",
            &icons::COPY,
            i18n::tr(lang, "toast.copy"),
            false,
            false,
            true,
            |s: &mut Pin, tx: &mut Tx| s.dispatch(PinCommand::Copy, tx),
        ))
        .child(capture_toolbar::action_button(
            &palette,
            "pin-copy-path",
            &icons::FOLDER,
            i18n::tr(lang, "toast.path"),
            false,
            false,
            true,
            |s: &mut Pin, tx: &mut Tx| s.dispatch(PinCommand::CopyPath, tx),
        ))
        .child(capture_toolbar::action_button(
            &palette,
            "pin-pin",
            &icons::PIN,
            i18n::tr(lang, "pin.pinned"),
            true,
            false,
            false,
            |_: &mut Pin, _: &mut Tx| {},
        ))
        .child(capture_toolbar::action_button(
            &palette,
            "pin-open",
            &icons::WINDOW,
            i18n::tr(lang, "toast.open"),
            false,
            false,
            true,
            |s: &mut Pin, tx: &mut Tx| s.dispatch(PinCommand::Open, tx),
        ))
        .child(capture_toolbar::action_button(
            &palette,
            "pin-remove",
            &icons::TRASH,
            i18n::tr(lang, "toast.remove"),
            false,
            true,
            true,
            |s: &mut Pin, tx: &mut Tx| s.dispatch(PinCommand::Remove, tx),
        ))
        .child(el().size(1.0, 16.0).fill(palette.border))
        .child(capture_toolbar::action_button(
            &palette,
            "unpin",
            &icons::CLOSE,
            i18n::tr(lang, "pin.unpin"),
            false,
            false,
            true,
            |s: &mut Pin, tx: &mut Tx| s.dispatch(PinCommand::Unpin, tx),
        ));

    let mut controls = row().w_full().h(22.0).gap(4.0).center();
    controls = controls.child(
        control(
            &palette,
            "pin-opacity",
            &format!("Opacidad {} %", s.opacity.percent()),
            false,
        )
        .label(format!(
            "Opacidad {} %. Pulsa para cambiar entre 100, 75, 50 y 25 por ciento.",
            s.opacity.percent()
        ))
        .on_press_tx(|s: &mut Pin, _: &mut Tx| {
            s.opacity = s.opacity.next();
            s.touch_content();
        }),
    );
    for mode in Zoom::ALL {
        let selected = s.zoom == mode;
        controls = controls.child(
            control(&palette, mode.key(), mode.label(), selected)
                .grow(1.0)
                .on_press_tx(move |s: &mut Pin, _: &mut Tx| {
                    s.zoom = mode;
                    s.touch_content();
                }),
        );
    }

    let mut panel = col()
        .key("pin-root")
        .w_full()
        .h_full()
        .padding(capture_toolbar::CARD_PADDING_PT)
        .gap(3.0)
        .radius(WINDOW_RADIUS)
        // El relleno de la raíz es la única superficie opaca de una ventana
        // translúcida: el clip redondeado deja transparentes las esquinas (el
        // radio solo no basta en todos los caminos de pintado).
        .clip_rounded(WINDOW_RADIUS)
        .fill(capture_toolbar::glass_fill(&palette))
        .gradient(capture_toolbar::glass_sheen(&palette), Color::TRANSPARENT)
        .cursor(rune::Cursor::Grab)
        .layer_opacity(s.opacity.alpha())
        .on_drag(drag_handler)
        .child(toolbar)
        .child(controls);
    if let Some(content) = &s.content {
        let viewport = el()
            .key("pin-viewport")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .radius(capture_toolbar::CAPTURE_CARD_RADIUS_PT)
            .clip_rounded(capture_toolbar::CAPTURE_CARD_RADIUS_PT)
            .clip_soft(0.0)
            .fill(capture_toolbar::glass_fill(&palette))
            .border(0.5, panel_theme::alpha(palette.border, 120));
        // `image_for_window` nunca bloquea: si el presupuesto desalojó la
        // preview, pide la re-decodificación al worker y aquí se dibuja un
        // placeholder hasta que llegue (la ventana se repinta al aterrizar).
        let viewport = if let Some(pixels) = content.image_for_window(&s.window) {
            viewport.child(
                el().key("pin-image")
                    .w_full()
                    .h_full()
                    .pixels_fit(&pixels, SurfaceFit::Fit)
                    .surface_unscaled(s.zoom.unscaled())
                    .scale(s.zoom.scale())
                    .label(content.name().to_owned()),
            )
        } else {
            viewport.child(
                el().key("pin-image-placeholder")
                    .w_full()
                    .h_full()
                    .center()
                    .child(text(i18n::tr(lang, "pin.loading")).color(palette.text)),
            )
        };
        panel = panel.child(viewport);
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
            content: Some(PinContent::from_pixels(
                "Prueba.png",
                (1, 1),
                Pixels::from_rgba(1, 1, vec![8, 0, 0, 255]),
            )),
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
        let cache = PreviewCache::shared(MAX_DECODED_PREVIEWS);
        assert!(PinContent::from_png(Path::new("?:\\no-es-un-archivo.png"), &cache).is_err());
        assert!(cache.lock().unwrap().is_empty());
    }

    // --- Presupuesto de previsualizaciones -------------------------------

    /// PNG de prueba propio (varios tests corren en paralelo y no deben
    /// compartir archivo ni truncarlo a medio escribir).
    fn preview_png(tag: &str) -> PathBuf {
        let directory = std::env::temp_dir()
            .join("opencode")
            .join(format!("pin-previews-{}-{tag}", std::process::id()));
        crate::screenshots::sample_png(&directory, 1).expect("PNG sintético")
    }

    fn lock_cache(cache: &Arc<Mutex<PreviewCache>>) -> std::sync::MutexGuard<'_, PreviewCache> {
        cache.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// Espera una condición que fija un hilo worker, con plazo amplio para no
    /// depender de la velocidad de la máquina.
    fn wait_until(mut condition: impl FnMut() -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !condition() {
            assert!(
                std::time::Instant::now() < deadline,
                "el worker no terminó a tiempo"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Abrir más pins que el presupuesto no desaloja previews en uso: todas
    /// siguen decodificadas (sin re-decode continuo) y al cerrar un pin se
    /// libera la suya.
    #[test]
    fn preview_budget_never_evicts_a_preview_in_use() {
        let cache = PreviewCache::shared(2);
        assert_eq!(lock_cache(&cache).max(), 2);
        let first_path = preview_png("first");
        let second_path = preview_png("second");
        let third_path = preview_png("third");
        let first = PinContent::from_png(&first_path, &cache).expect("PNG válido");
        let second = PinContent::from_png(&second_path, &cache).expect("PNG válido");

        // Usar la primera la vuelve la más reciente.
        first.touch();
        let third = PinContent::from_png(&third_path, &cache).expect("PNG válido");
        assert_eq!(
            lock_cache(&cache).len(),
            3,
            "las tres están en uso: se retienen aunque superen el presupuesto"
        );
        for content in [&first, &second, &third] {
            assert!(
                content.preview().is_decoded(),
                "ninguna preview en uso se suelta"
            );
        }

        drop(second);
        assert_eq!(
            lock_cache(&cache).len(),
            2,
            "al cerrar el pin se libera su entrada"
        );
        assert!(!lock_cache(&cache).contains(&second_path));
        assert!(first.preview().is_decoded());
        assert!(third.preview().is_decoded());

        // El mismo PNG retenido se comparte: no hay dos RGBA para la misma ruta.
        let third_again = PinContent::from_png(&third_path, &cache).expect("PNG válido");
        assert!(Arc::ptr_eq(third.preview(), third_again.preview()));
        assert_eq!(third.original_size(), (640, 400));
    }

    /// El presupuesto sigue desalojando entradas que ningún pin usa, por LRU.
    #[test]
    fn preview_budget_evicts_the_least_recently_used_unused_entry() {
        let cache = PreviewCache::shared(2);
        let paths = [
            PathBuf::from("primera.png"),
            PathBuf::from("segunda.png"),
            PathBuf::from("tercera.png"),
        ];
        let slot = |path: &Path| {
            Arc::new(PreviewSlot::new(
                path.to_path_buf(),
                (1, 1),
                Pixels::from_rgba(1, 1, vec![7, 7, 7, 255]),
                Arc::downgrade(&cache),
            ))
        };
        let first = slot(&paths[0]);
        let second = slot(&paths[1]);
        lock_cache(&cache).insert(paths[0].clone(), Arc::clone(&first));
        lock_cache(&cache).insert(paths[1].clone(), Arc::clone(&second));
        // La primera pasa a ser la más reciente.
        let _ = lock_cache(&cache).get(&paths[0]);
        lock_cache(&cache).insert(paths[2].clone(), slot(&paths[2]));

        assert_eq!(lock_cache(&cache).len(), 2);
        assert!(lock_cache(&cache).contains(&paths[0]));
        assert!(
            !lock_cache(&cache).contains(&paths[1]),
            "se desaloja la menos reciente"
        );
        assert!(first.is_decoded());
        assert!(!second.is_decoded(), "el RGBA desalojado se suelta");
    }

    /// Medir en un proceso nuevo. Retener el bloqueo de publicación permite
    /// observar toda la ráfaga antes de que termine el primer trabajo.
    #[cfg(windows)]
    #[test]
    #[ignore = "sonda aislada de hilos en una ráfaga de previsualizaciones"]
    fn pin_burst_threads() {
        fn threads() -> usize {
            let output = std::process::Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-Command",
                    &format!("(Get-Process -Id {}).Threads.Count", std::process::id()),
                ])
                .output()
                .unwrap();
            assert!(output.status.success());
            String::from_utf8(output.stdout)
                .unwrap()
                .trim()
                .parse()
                .unwrap()
        }
        let cache = PreviewCache::shared(32);
        let dir = std::env::temp_dir()
            .join("opencode")
            .join(format!("pin-burst-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let pins: Vec<_> = (1..=32)
            .map(|id| {
                let path = crate::screenshots::sample_png(&dir, id).unwrap();
                let pin = PinContent::from_png(&path, &cache).unwrap();
                pin.preview().evict();
                pin
            })
            .collect();
        let before = threads();
        let guard = lock_cache(&cache);
        for pin in &pins {
            assert!(pin.image().is_none());
        }
        let during = threads();
        drop(guard);
        wait_until(|| pins.iter().all(|p| p.preview().is_decoded()));
        println!(
            "pin burst: {before} -> {during} threads; {} completed",
            pins.len()
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Una petición asíncrona devuelve el placeholder de inmediato y el
    /// resultado vigente se aplica cuando el worker termina.
    #[test]
    fn async_request_returns_placeholder_and_applies_the_current_result() {
        let cache = PreviewCache::shared(1);
        let path = preview_png("async");
        let content = PinContent::from_png(&path, &cache).expect("PNG válido");
        content.preview().evict();
        assert!(
            !content.preview().is_decoded(),
            "la preview se desalojó a mano"
        );

        // Con el presupuesto bloqueado el aterrizaje del worker no puede
        // ocurrir: si `image` esperara, esta prueba se colgaría.
        let guard = lock_cache(&cache);
        assert!(
            content.image().is_none(),
            "mientras decodifica: placeholder"
        );
        assert!(content.preview().is_decoding(), "hay un worker en vuelo");
        assert!(
            content.image().is_none(),
            "una segunda vista reutiliza el worker, no lo duplica"
        );
        drop(guard);

        wait_until(|| content.preview().is_decoded());
        assert!(content.image().is_some(), "el resultado vigente se aplica");
        assert!(lock_cache(&cache).len() <= 1, "el presupuesto se respeta");
    }

    /// Un resultado de una generación vieja se descarta al llegar y, además,
    /// no cancela la petición más nueva que sigue en vuelo.
    #[test]
    fn stale_result_is_discarded_and_does_not_cancel_the_current_request() {
        let cache = PreviewCache::shared(1);
        let path = preview_png("stale");
        let content = PinContent::from_png(&path, &cache).expect("PNG válido");
        let slot = Arc::clone(content.preview());
        let stale = slot.generation();

        // El pin cambia de contenido/entrada: la generación avanza.
        slot.evict();
        assert!(slot.generation() > stale);

        // Otra petición vigente queda en vuelo (simulada, sin worker).
        {
            let mut state = lock(&slot.state);
            state.in_flight = Some(state.generation);
        }
        let current = slot.generation();

        assert!(
            !slot.is_current(stale),
            "una generación vieja ya no es la vigente"
        );
        assert!(
            slot.is_current(current),
            "la petición nueva sí es la vigente"
        );
        assert!(
            !slot.land(stale, Pixels::from_rgba(1, 1, vec![1, 2, 3, 255])),
            "la respuesta vieja no se aplica"
        );
        let state = lock(&slot.state);
        assert!(state.rgba.is_none(), "la respuesta vieja no se retiene");
        assert_eq!(
            state.in_flight,
            Some(current),
            "descartar una respuesta no cancela la petición vigente"
        );
    }

    /// Cerrar el pin (soltar el último uso) libera el RGBA, retira la entrada
    /// del presupuesto y descarta cualquier resultado pendiente.
    #[test]
    fn closing_the_pin_releases_pixels_and_discards_pending_results() {
        let cache = PreviewCache::shared(2);
        let path = preview_png("close");
        let content = PinContent::from_png(&path, &cache).expect("PNG válido");
        let slot = Arc::clone(content.preview());
        let generation = slot.generation();
        assert!(slot.is_decoded());
        assert!(lock_cache(&cache).contains(&path));

        drop(content);

        assert!(!slot.is_decoded(), "el RGBA se suelta al cerrar el pin");
        assert!(
            lock_cache(&cache).is_empty(),
            "la entrada sale del presupuesto"
        );
        assert!(
            !slot.land(generation, Pixels::from_rgba(1, 1, vec![9, 9, 9, 255])),
            "un resultado pendiente del pin cerrado no se aplica"
        );
        assert!(
            !slot.is_decoded(),
            "un resultado pendiente del pin cerrado no se retiene"
        );
    }

    /// Dos pins con la misma captura comparten RGBA; sólo el cierre del
    /// último lo libera.
    #[test]
    fn shared_preview_is_released_only_by_the_last_pin() {
        let cache = PreviewCache::shared(2);
        let path = preview_png("shared");
        let first = PinContent::from_png(&path, &cache).expect("PNG válido");
        let second = PinContent::from_png(&path, &cache).expect("PNG válido");
        assert!(Arc::ptr_eq(first.preview(), second.preview()));

        drop(first);
        assert!(second.preview().is_decoded(), "el otro pin lo sigue usando");
        assert!(lock_cache(&cache).contains(&path));

        drop(second);
        assert!(!lock_cache(&cache).contains(&path));
        assert!(lock_cache(&cache).is_empty());
    }

    #[test]
    fn same_path_jobs_are_serial_and_survive_a_failed_job() {
        use std::{sync::mpsc, time::Duration};
        let path = Path::new("one.png");
        let (send, receive) = mpsc::channel();
        let (resume, wait) = mpsc::channel();
        enqueue_decode(path, move || {
            wait.recv_timeout(Duration::from_secs(10)).unwrap();
            panic!("simulated decoder failure");
        })
        .unwrap();
        for n in 0..32 {
            let tx = send.clone();
            enqueue_decode(path, move || tx.send(n).unwrap()).unwrap();
        }
        assert!(receive.try_recv().is_err());
        resume.send(()).unwrap();
        for n in 0..32 {
            assert_eq!(receive.recv_timeout(Duration::from_secs(10)).unwrap(), n);
        }
    }

    /// Una petición encolada deja de ser vigente si la entrada se desaloja o el
    /// pin se cierra: el worker no decodifica trabajo inútil.
    #[test]
    fn queued_request_is_no_longer_current_after_eviction_or_close() {
        let cache = PreviewCache::shared(2);
        let path = preview_png("current");
        let content = PinContent::from_png(&path, &cache).expect("PNG válido");
        let slot = Arc::clone(content.preview());
        let generation = slot.generation();

        slot.evict();
        assert!(
            !slot.is_current(generation),
            "una petición desalojada ya no es la vigente"
        );
        drop(content);
        assert!(
            !slot.is_current(slot.generation()),
            "sin usos no hay petición vigente"
        );
    }

    /// Un presupuesto vacío no retiene nada: la petición asíncrona no bloquea y
    /// el worker descarta su resultado al no haber sitio.
    #[test]
    fn zero_budget_releases_everything_but_the_pin_still_draws() {
        let cache = PreviewCache::shared(0);
        let path = preview_png("zero");
        let content = PinContent::from_png(&path, &cache).expect("PNG válido");
        assert!(lock_cache(&cache).is_empty());
        assert!(!content.preview().is_decoded());

        let guard = lock_cache(&cache);
        assert!(
            content.image().is_none(),
            "sin bloquear: no hay nada retenido"
        );
        assert!(content.preview().is_decoding());
        drop(guard);
        wait_until(|| !content.preview().is_decoding());

        assert!(!content.preview().is_decoded(), "con tope 0 no se retiene");
        assert!(lock_cache(&cache).is_empty(), "con tope 0 no se retiene");
    }

    /// Mientras el worker re-decodifica, la vista dibuja el placeholder del
    /// viewport en vez de bloquear el hilo de UI.
    #[test]
    fn view_shows_a_placeholder_while_the_preview_is_redecoded() {
        let cache = PreviewCache::shared(0);
        let path = preview_png("placeholder");
        let content = PinContent::from_png(&path, &cache).expect("PNG válido");
        let pin = Pin {
            content: Some(content),
            ..Pin::default()
        };
        let env = rune::Env {
            system_dark: true,
            scale: 1.0,
        };
        let presentation = spec();
        let mut runtime = rune::Runtime::new(pin, presentation.view, presentation.size, env);
        runtime.frame(0.0);

        assert!(runtime.find("pin-viewport").is_some());
        assert!(runtime.find("pin-image-placeholder").is_some());
        assert!(runtime.find("pin-image").is_none());
    }

    #[test]
    fn view_renders_opacity_and_zoom_controls_in_headless() {
        let pin = Pin {
            content: Some(PinContent::from_pixels(
                "Controles.png",
                (4, 3),
                Pixels::from_rgba(4, 3, vec![16; 4 * 3 * 4]),
            )),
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
        // Sin ventana enlazada el repintado es un no-op seguro (headless).
        window.wake();
        clone.wake();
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

    fn sample_pin(window: PinWindow) -> Pin {
        Pin::with_window(
            PinContent::from_pixels(
                "Captura fijada.png",
                (640, 400),
                Pixels::from_rgba(640, 400, vec![24; 640 * 400 * 4]),
            ),
            window,
        )
    }

    fn pin_window_at(x: f32, y: f32) -> PinWindow {
        PinWindow::with_geometry(PinGeometry {
            x,
            y,
            width: crate::pin_runtime::PIN_SIZE.0,
            height: crate::pin_runtime::PIN_SIZE.1,
        })
    }

    #[test]
    fn pin_toolbar_reuses_capture_actions_and_dispatches_commands() {
        let seen: Arc<Mutex<Vec<PinCommand>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let pin = sample_pin(pin_window_at(100.0, 100.0))
            .with_action(Arc::new(move |command| sink.lock().unwrap().push(command)));
        let presentation = spec();
        let mut runtime = rune::Runtime::new(
            pin,
            presentation.view,
            presentation.size,
            rune::Env::new(true, 1.0),
        );
        runtime.frame(0.0);

        for key in [
            "pin-root",
            "pin-toolbar",
            "pin-save",
            "pin-copy",
            "pin-copy-path",
            "pin-pin",
            "pin-open",
            "pin-remove",
            "unpin",
            "pin-opacity",
            "pin-zoom-fit",
            "pin-zoom-100",
            "pin-zoom-200",
            "pin-viewport",
            "pin-image",
        ] {
            assert!(runtime.find(key).is_some(), "falta el control {key}");
        }

        for key in [
            "pin-save",
            "pin-copy",
            "pin-copy-path",
            "pin-open",
            "pin-remove",
            "unpin",
        ] {
            runtime.click(key);
            runtime.frame(0.0);
        }
        assert_eq!(
            *seen.lock().unwrap(),
            vec![
                PinCommand::Save,
                PinCommand::Copy,
                PinCommand::CopyPath,
                PinCommand::Open,
                PinCommand::Remove,
                PinCommand::Unpin,
            ]
        );
    }

    #[test]
    fn dragging_the_image_or_toolbar_moves_the_pinned_window() {
        let presentation = spec();
        let mut runtime = rune::Runtime::new(
            sample_pin(pin_window_at(100.0, 100.0)),
            presentation.view,
            presentation.size,
            rune::Env::new(true, 1.0),
        );
        runtime.frame(0.0);
        let (image_x, image_y) = runtime.find("pin-image").expect("imagen visible");

        runtime.pointer_move(image_x, image_y);
        runtime.pointer_down(image_x, image_y);
        runtime.frame(0.0);
        runtime.pointer_move(image_x + 40.0, image_y - 25.0);
        runtime.frame(0.0);
        runtime.pointer_up(image_x + 40.0, image_y - 25.0);
        runtime.frame(0.0);
        assert_eq!(
            runtime.state.window.position(),
            Some((140.0, 75.0)),
            "arrastrar la imagen mueve el pin en puntos lógicos"
        );

        let (title_x, title_y) = runtime.find("pin-title").expect("título arrastrable");
        runtime.pointer_move(title_x, title_y);
        runtime.pointer_down(title_x, title_y);
        runtime.frame(0.0);
        runtime.pointer_move(title_x + 20.0, title_y + 10.0);
        runtime.frame(0.0);
        runtime.pointer_up(title_x + 20.0, title_y + 10.0);
        runtime.frame(0.0);
        assert_eq!(
            runtime.state.window.position(),
            Some((160.0, 85.0)),
            "arrastrar desde la barra también mueve el pin"
        );

        let before = runtime.state.window.position();
        let (button_x, button_y) = runtime.find("pin-copy").expect("botón copiar");
        runtime.pointer_move(button_x, button_y);
        runtime.pointer_down(button_x, button_y);
        runtime.frame(0.0);
        runtime.pointer_move(button_x + 30.0, button_y + 20.0);
        runtime.frame(0.0);
        runtime.pointer_up(button_x + 30.0, button_y + 20.0);
        runtime.frame(0.0);
        assert_eq!(
            runtime.state.window.position(),
            before,
            "pulsar un botón de la barra no arrastra la ventana"
        );
    }

    #[test]
    fn drag_position_covers_window_backed_and_wayland_layer_hosts() {
        // Host con ventana real: el viaje total del puntero es independiente
        // del movimiento de la ventana.
        assert_eq!(
            drag_position(
                true,
                (100.0, 100.0),
                (130.0, 110.0),
                (10.0, 10.0),
                (10.0, 10.0),
                (30.0, 10.0),
            ),
            (130.0, 110.0)
        );
        // Wayland layer-shell: el puntero local se mide contra la superficie;
        // tras moverla, el punto local vuelve al de pulsación.
        assert_eq!(
            drag_position(
                false,
                (100.0, 100.0),
                (100.0, 100.0),
                (10.0, 10.0),
                (40.0, 20.0),
                (0.0, 0.0),
            ),
            (130.0, 110.0)
        );
        assert_eq!(
            drag_position(
                false,
                (100.0, 100.0),
                (130.0, 110.0),
                (10.0, 10.0),
                (10.0, 10.0),
                (0.0, 0.0),
            ),
            (130.0, 110.0)
        );
    }

    #[test]
    fn arrow_keys_nudge_logical_geometry_and_reject_invalid_positions() {
        let window = pin_window_at(100.0, 100.0);
        let mut pin = sample_pin(window.clone());
        let mut tx = Tx::default();
        assert_eq!(window.position(), Some((100.0, 100.0)));
        for (key, mods, expected) in [
            (Key::Right, Mods::default(), (108.0, 100.0)),
            (Key::Left, Mods::default(), (100.0, 100.0)),
            (Key::Up, Mods::default(), (100.0, 92.0)),
            (
                Key::Down,
                Mods {
                    shift: true,
                    ..Mods::default()
                },
                (100.0, 124.0),
            ),
        ] {
            assert!(handle_key(&mut pin, &KeyEvent { key, mods }, &mut tx));
            assert_eq!(pin.window.position(), Some(expected));
        }
        assert!(!pin.window.move_to(f32::NAN, 0.0));
        assert_eq!(pin.window.position(), Some((100.0, 124.0)));
    }
}
