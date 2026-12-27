//! A bounded image preview for a Rune always-on-top pin. The source stays on disk.
//!
//! # Contrato de la ventana fijada
//!
//! * La raíz y la imagen son arrastrables con el ratón: actualizan la posición lógica
//!   de la tarjeta mediante `PinWindow::move_to`, sin depender
//!   del gestor de ventanas. Los botones de la barra conservan su pulsación y no arrastran.
//! * La barra superior reutiliza los iconos, la paleta y los textos de la interfaz de
//!   captura: guardar, copiar, copiar ruta, fijar (activo), mostrar en carpeta, abrir,
//!   quitar del lote y «Desfijar». Las acciones del hub se delegan con `OnPinAction`.
//! * La barra de acciones queda siempre en una sola fila con las 8 acciones y su aspecto
//!   normal de tarjeta de captura. La tarjeta mantiene un ancho mínimo (`MIN_CARD_WIDTH_PT`)
//!   suficiente para esa barra: si la captura es más estrecha, el fondo de la tarjeta se ve
//!   como bandas laterales alrededor de la imagen. No hay fila de opacidad/zoom.
//! * Escape y el botón «Desfijar» cierran la ventana (`Tx::close_window` si no hay hub).
//! * Las flechas mueven la posición lógica unos puntos (Shift: paso largo).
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
        let (applied, wakers) = {
            let mut cache = lock(&cache);
            let mut state = lock(&self.state);
            if state.generation != generation || state.leases == 0 {
                // Respuesta vieja o pin cerrado: se descarta, no se retiene.
                if state.in_flight == Some(generation) {
                    state.in_flight = None;
                }
                return false;
            }
            let wakers = std::mem::take(&mut state.wakers);
            let replaced = cache
                .entries
                .get(&self.path)
                .is_some_and(|existing| !Arc::ptr_eq(existing, self));
            if cache.max == 0 || replaced {
                // Presupuesto 0 o ruta ya ocupada por otra entrada canónica:
                // descarta sin publicar píxeles ni dejar una ventana observable
                // entre `in_flight = None` y el desalojo.
                state.in_flight = None;
                state.rgba = None;
                if replaced {
                    cache.touch(&self.path);
                }
                (false, wakers)
            } else {
                state.in_flight = None;
                state.rgba = Some(pixels);
                drop(state);
                cache.insert(self.path.clone(), Arc::clone(self));
                (true, wakers)
            }
        };
        for waker in wakers {
            waker.wake();
        }
        applied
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

/// Ancho lógico máximo de una captura fijada; las capturas más anchas se
/// reducen proporcionalmente para no cubrir la pantalla.
pub const MAX_CARD_WIDTH_PT: f32 = 440.0;

/// Ancho mínimo de la tarjeta para que la barra de acciones quepa en una sola
/// fila con asa, título, las 8 acciones y el separador. Una captura más
/// estrecha ocupa el centro y deja bandas de fondo a los lados.
pub const MIN_CARD_WIDTH_PT: f32 = 360.0;

/// Alto lógico máximo de la imagen fijada (la barra de acciones se suma).
pub const MAX_IMAGE_HEIGHT_PT: f32 = 280.0;

/// Número de botones de la barra de acciones de la ventana fijada:
/// guardar, copiar, copiar ruta, fijar, mostrar en carpeta, abrir, quitar del
/// lote y desfijar.
pub const PIN_TOOLBAR_ACTIONS: usize = 8;

/// Distribución de la barra de acciones: siempre una sola fila con el aspecto
/// normal de la tarjeta de captura. El ancho mínimo de la tarjeta garantiza
/// que los botones no se envuelvan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PinToolbarLayout {
    pub button_size: f32,
    pub icon_size: f32,
    pub columns: usize,
    pub rows: usize,
    pub row_height: f32,
    pub show_title: bool,
    pub show_separator: bool,
}

impl PinToolbarLayout {
    /// Alto total de la barra en puntos.
    pub fn height(self) -> f32 {
        self.row_height * self.rows as f32
    }
}

/// Geometría lógica de la tarjeta fijada: imagen ajustada y barra encima.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PinCardLayout {
    pub width: f32,
    pub height: f32,
    pub image_width: f32,
    pub image_height: f32,
    pub toolbar: PinToolbarLayout,
}

/// Barra de acciones fija en una fila, igual para cualquier ancho de tarjeta.
pub fn pin_toolbar_layout(_width_pt: f32) -> PinToolbarLayout {
    PinToolbarLayout {
        button_size: crate::capture_toolbar::BUTTON_SIZE,
        icon_size: 16.0,
        columns: PIN_TOOLBAR_ACTIONS,
        rows: 1,
        row_height: crate::capture_toolbar::BAR_HEIGHT,
        show_title: true,
        show_separator: true,
    }
}

/// Calcula la tarjeta fijada: la imagen se ajusta dentro de los máximos y la
/// tarjeta nunca queda más estrecha que [`MIN_CARD_WIDTH_PT`], para que la
/// barra de acciones quepa en una sola fila. En capturas estrechas el fondo de
/// la tarjeta queda visible como bandas laterales alrededor de la imagen.
///
/// `scale` es el factor de DPI del monitor: los píxeles del PNG se convierten a
/// puntos lógicos para conservar su tamaño real. Nunca se amplía una captura
/// pequeña; las mayores se reducen para caber en `MAX_CARD_WIDTH_PT` ×
/// `MAX_IMAGE_HEIGHT_PT` conservando la proporción.
pub fn pin_card_layout(original_size: Option<(u32, u32)>, scale: f32) -> PinCardLayout {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let (natural_w, natural_h) = match original_size {
        Some((width, height)) => (
            (width.max(1) as f32) / scale,
            (height.max(1) as f32) / scale,
        ),
        None => (MAX_CARD_WIDTH_PT, MAX_IMAGE_HEIGHT_PT),
    };
    let fit = (MAX_CARD_WIDTH_PT / natural_w)
        .min(MAX_IMAGE_HEIGHT_PT / natural_h)
        .min(1.0);
    let image_width = (natural_w * fit).max(1.0);
    let image_height = (natural_h * fit).max(1.0);
    let width = image_width.max(MIN_CARD_WIDTH_PT);
    let toolbar = pin_toolbar_layout(width);
    PinCardLayout {
        width,
        height: image_height + toolbar.height(),
        image_width,
        image_height,
        toolbar,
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
/// En Wayland las coordenadas de la tarjeta dentro de la superficie son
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
    fixed_surface: bool,
    /// Tamaño lógico de la salida para acotar `(x, y)` dentro del monitor.
    display_size: Option<(f32, f32)>,
    overlay: Option<std::sync::Weak<Mutex<Option<OverlayHandle<Pin>>>>>,
}

fn clamp_origin(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    display_size: Option<(f32, f32)>,
) -> (f32, f32) {
    let Some((display_w, display_h)) = display_size else {
        return (x, y);
    };
    if !display_w.is_finite() || !display_h.is_finite() || display_w <= 0.0 || display_h <= 0.0 {
        return (x, y);
    }
    let width = if width.is_finite() && width > 0.0 {
        width
    } else {
        0.0
    };
    let height = if height.is_finite() && height > 0.0 {
        height
    } else {
        0.0
    };
    let max_x = (display_w - width).max(0.0);
    let max_y = (display_h - height).max(0.0);
    (x.clamp(0.0, max_x), y.clamp(0.0, max_y))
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

    /// Enlaza el handle de overlay (débil), la geometría lógica inicial y el
    /// tamaño lógico de la salida para acotar los arrastres.
    pub(crate) fn attach_overlay(
        &self,
        overlay: std::sync::Weak<Mutex<Option<OverlayHandle<Pin>>>>,
        geometry: PinGeometry,
        display_size: (f32, f32),
        fixed_surface: bool,
    ) {
        let mut state = lock(&self.slot);
        let origin = clamp_origin(
            geometry.x,
            geometry.y,
            geometry.width,
            geometry.height,
            Some(display_size),
        );
        let geometry = PinGeometry {
            x: origin.0,
            y: origin.1,
            ..geometry
        };
        state.fixed_surface = fixed_surface;
        state.overlay = Some(overlay);
        state.geometry = Some(geometry);
        state.display_size = Some(display_size);
    }

    /// Estado con geometría lógica conocida y sin handle, útil en pruebas headless.
    pub fn with_geometry(geometry: PinGeometry) -> Self {
        let window = Self::default();
        let mut state = lock(&window.slot);
        state.geometry = Some(geometry);
        drop(state);
        window
    }

    /// Geometría lógica actual.
    pub fn geometry(&self) -> Option<PinGeometry> {
        lock(&self.slot).geometry
    }

    /// Posición lógica actual `(x, y)`.
    pub fn position(&self) -> Option<(f32, f32)> {
        lock(&self.slot)
            .geometry
            .map(|geometry| (geometry.x, geometry.y))
    }

    /// `true` si la factoría ya enlazó la ventana o el overlay.
    pub fn is_attached(&self) -> bool {
        let state = lock(&self.slot);
        state.window.is_some() || state.geometry.is_some()
    }

    /// Mueve la ventana a la posición lógica `(x, y)` redondeada y acotada a la
    /// pantalla. Un valor no finito o una ventana sin geometría se rechazan sin
    /// tocar nada.
    pub fn move_to(&self, x: f32, y: f32) -> bool {
        self.move_to_applied(x, y).is_some()
    }

    /// Igual que [`Self::move_to`], pero devuelve el desplazamiento real
    /// `(dx, dy)` aplicado tras redondear al entero lógico más cercano y acotar
    /// a `display_size`. Solo invoca `set_placement` si el origen cambió.
    fn move_to_applied(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let (applied, dispatch) = {
            let mut state = lock(&self.slot);
            let current_geometry = state.geometry?;
            let prev = (current_geometry.x, current_geometry.y);
            let (x, y) = clamp_origin(
                x.round(),
                y.round(),
                current_geometry.width,
                current_geometry.height,
                state.display_size,
            );
            let next_geometry = PinGeometry {
                x,
                y,
                ..current_geometry
            };
            state.geometry = Some(next_geometry);
            let applied = (x - prev.0, y - prev.1);
            let dispatch = if !state.fixed_surface && (x, y) != prev {
                state
                    .overlay
                    .as_ref()
                    .and_then(std::sync::Weak::upgrade)
                    .map(|slot| (slot, next_geometry))
            } else {
                None
            };
            (applied, dispatch)
        };
        if let Some((slot, geometry)) = dispatch
            && let Some(handle) = lock(&slot).clone()
        {
            handle.set_placement(Some(geometry.placement()));
        }
        Some(applied)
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
            let next = nudge_position(placement.position, direction, step_points, placement.scale);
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
        let overlay = lock(&self.slot)
            .overlay
            .as_ref()
            .and_then(std::sync::Weak::upgrade);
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
    ShowInFolder,
    Open,
    Remove,
    Unpin,
}

/// Callback de acciones del pin. `Send + Sync` porque se guarda en el estado
/// del overlay y se invoca en el hilo de UI.
pub type OnPinAction = Arc<dyn Fn(PinCommand) + Send + Sync + 'static>;

pub struct Pin {
    pub content: Option<PinContent>,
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

/// Tanto el origen como el puntero inicial quedan congelados al pulsar.
/// En una superficie fija, window_point permanece en el mismo sistema de coordenadas.
pub fn drag_position(
    window_backed: bool,
    start: (f32, f32),
    start_pointer: (f32, f32),
    current_pointer: (f32, f32),
    travel: (f32, f32),
) -> (f32, f32) {
    if window_backed {
        (start.0 + travel.0, start.1 + travel.1)
    } else {
        (
            start.0 + (current_pointer.0 - start_pointer.0),
            start.1 + (current_pointer.1 - start_pointer.1),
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
            let pointer = d.window_point();
            let next = drag_position(
                d.screen_point().is_some(),
                start,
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
        _ => false,
    }
}

fn toolbar_action(
    palette: &crate::panel_theme::Palette,
    key: &str,
    glyph: &'static rune::Icon,
    label: &str,
    active: bool,
    danger: bool,
    enabled: bool,
    command: PinCommand,
) -> El {
    crate::capture_toolbar::action_button(
        palette,
        key,
        glyph,
        label,
        active,
        danger,
        enabled,
        move |s: &mut Pin, tx: &mut Tx| s.dispatch(command, tx),
    )
}

pub(crate) fn view(s: &Pin, cx: &mut Cx<Pin>) -> El {
    use crate::{capture_toolbar, i18n, icons, panel_theme};
    let palette = panel_theme::palette(cx.system_dark());
    let lang = s.language;
    let original_size = s.content.as_ref().map(PinContent::original_size);
    let layout = pin_card_layout(original_size, cx.env().scale);
    let toolbar_layout = layout.toolbar;
    let title = match &s.content {
        Some(c) => {
            let (width, height) = c.original_size();
            i18n::trf(
                lang,
                "pin.title",
                &[
                    ("width", &width.to_string()),
                    ("height", &height.to_string()),
                ],
            )
        }
        None => i18n::tr(lang, "pin.empty").to_owned(),
    };

    let main_buttons = vec![
        toolbar_action(
            &palette,
            "pin-save",
            &icons::SAVE,
            i18n::tr(lang, "action.save"),
            false,
            false,
            true,
            PinCommand::Save,
        ),
        toolbar_action(
            &palette,
            "pin-copy",
            &icons::COPY,
            i18n::tr(lang, "toast.copy"),
            false,
            false,
            true,
            PinCommand::Copy,
        ),
        toolbar_action(
            &palette,
            "pin-copy-path",
            &icons::COPY_PATH,
            i18n::tr(lang, "toast.path"),
            false,
            false,
            true,
            PinCommand::CopyPath,
        ),
        toolbar_action(
            &palette,
            "pin-pin",
            &icons::PIN,
            i18n::tr(lang, "pin.pinned"),
            true,
            false,
            false,
            PinCommand::Unpin,
        ),
        toolbar_action(
            &palette,
            "pin-show-in-folder",
            &icons::WINDOW,
            i18n::tr(lang, "toast.show_in_folder"),
            false,
            false,
            true,
            PinCommand::ShowInFolder,
        ),
        toolbar_action(
            &palette,
            "pin-open",
            &icons::OPEN,
            i18n::tr(lang, "toast.open"),
            false,
            false,
            true,
            PinCommand::Open,
        ),
        toolbar_action(
            &palette,
            "pin-remove",
            &icons::TRASH,
            i18n::tr(lang, "toast.remove"),
            false,
            true,
            true,
            PinCommand::Remove,
        ),
    ];
    let unpin = toolbar_action(
        &palette,
        "unpin",
        &icons::CLOSE,
        i18n::tr(lang, "pin.unpin"),
        false,
        false,
        true,
        PinCommand::Unpin,
    );

    let mut toolbar_row = row()
        .key("pin-toolbar")
        .w_full()
        .h(toolbar_layout.height())
        .center()
        .radius(6.0)
        .fill(capture_toolbar::toolbar_fill(&palette))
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
        );
    for button in main_buttons {
        toolbar_row = toolbar_row.child(button);
    }
    if toolbar_layout.show_separator {
        toolbar_row = toolbar_row.child(el().size(1.0, 16.0).fill(palette.border));
    }
    let toolbar = toolbar_row.child(unpin);

    let mut panel = col()
        .key("pin-root")
        .size(layout.width, layout.height)
        .radius(WINDOW_RADIUS)
        .clip_rounded(WINDOW_RADIUS)
        .fill(capture_toolbar::glass_fill(&palette))
        .gradient(capture_toolbar::glass_sheen(&palette), Color::TRANSPARENT)
        .cursor(rune::Cursor::Grab)
        .on_drag(drag_handler)
        .child(toolbar);
    if let Some(content) = &s.content {
        let viewport = el()
            .key("pin-viewport")
            .w_full()
            .h(layout.image_height)
            .fill(capture_toolbar::glass_fill(&palette));
        // `image_for_window` nunca bloquea: si el presupuesto desalojó la
        // preview, pide la re-decodificación al worker y aquí se dibuja un
        // placeholder hasta que llegue (la ventana se repinta al aterrizar).
        let viewport = if let Some(pixels) = content.image_for_window(&s.window) {
            viewport.child(
                el().key("pin-image")
                    .w_full()
                    .h_full()
                    .pixels_fit(&pixels, SurfaceFit::Fit)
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
    let state = lock(&s.window.slot);
    if state.fixed_surface
        && let Some(card) = state.geometry
    {
        return el()
            .w_full()
            .h_full()
            .child(panel.absolute(card.x, card.y).hit());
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
    fn pin_view_has_no_opacity_or_zoom_row() {
        let pin = sample_pin(pin_window_at(100.0, 100.0));
        let presentation = spec();
        let mut runtime = rune::Runtime::new(
            pin,
            presentation.view,
            presentation.size,
            rune::Env::new(true, 1.0),
        );
        runtime.frame(0.0);

        for removed in [
            "pin-opacity",
            "pin-zoom-fit",
            "pin-zoom-100",
            "pin-zoom-200",
        ] {
            assert!(
                runtime.find(removed).is_none(),
                "la fila retirada no puede volver: {removed}"
            );
        }
        assert!(runtime.find("pin-root").is_some());
        assert!(runtime.find("pin-toolbar").is_some());
        assert!(runtime.find("unpin").is_some());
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
    fn keyboard_shortcuts_keep_arrows_and_escape_after_zoom_row_removal() {
        let mut pin = Pin::default();

        let press = |pin: &mut Pin, key: Key, mods: Mods| {
            let mut tx = Tx::default();
            handle_key(pin, &KeyEvent { key, mods }, &mut tx)
        };

        // Las teclas de opacidad/zoom ya no forman parte del pin.
        for removed in ["o", "O", "+", "-", "f", "1", "2"] {
            assert!(
                !press(&mut pin, Key::Text(removed.into()), Mods::default()),
                "la tecla retirada {removed} no debe consumirse"
            );
        }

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
    fn pins_keep_independent_state_without_zoom_or_opacity_fields() {
        let first = Pin::default();
        let second = Pin::default();
        assert!(!first.window.is_attached() && !second.window.is_attached());
        assert!(first.on_action.is_none() && second.on_action.is_none());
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
            "pin-show-in-folder",
            "pin-open",
            "pin-remove",
            "unpin",
            "pin-viewport",
            "pin-image",
        ] {
            assert!(runtime.find(key).is_some(), "falta el control {key}");
        }
        for removed in [
            "pin-opacity",
            "pin-zoom-fit",
            "pin-zoom-100",
            "pin-zoom-200",
        ] {
            assert!(
                runtime.find(removed).is_none(),
                "la fila retirada no debe existir: {removed}"
            );
        }

        for key in [
            "pin-save",
            "pin-copy",
            "pin-copy-path",
            "pin-open",
            "pin-remove",
            "unpin",
            "pin-show-in-folder",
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
                PinCommand::ShowInFolder,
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
        let start = (100.0, 100.0);
        let down = (10.0, 10.0);
        assert_eq!(
            drag_position(true, start, down, down, (30.0, 10.0)),
            (130.0, 110.0)
        );
        assert_eq!(
            drag_position(false, start, down, (40.0, 20.0), (0.0, 0.0)),
            (130.0, 110.0)
        );
        assert_eq!(drag_position(false, start, down, down, (0.0, 0.0)), start);
    }

    #[test]
    fn wayland_drag_tracks_the_grab_point_across_frames_reversals_and_edges() {
        let display = (1280.0, 900.0);
        let layout = pin_card_layout(Some((640, 400)), 1.0);
        let geometry = PinGeometry {
            x: 100.0,
            y: 100.0,
            width: layout.width,
            height: layout.height,
        };
        let window = PinWindow::default();
        window.attach_overlay(std::sync::Weak::new(), geometry, display, true);
        let mut runtime = rune::Runtime::new(
            sample_pin(window.clone()),
            spec().view,
            display,
            rune::Env::new(true, 1.0),
        );
        runtime.frame(0.0);
        let (x, y) = runtime.find("pin-image").unwrap();
        runtime.pointer_move(x, y);
        runtime.pointer_down(x, y);
        let max = (display.0 - layout.width, display.1 - layout.height);
        for (dx, dy, expected) in [
            (10.0, 5.0, (110.0, 105.0)),
            (20.0, 10.0, (120.0, 110.0)),
            (-10.0, -5.0, (90.0, 95.0)),
            (2000.0, 2000.0, max),
            (1900.0, 1900.0, max),
            (-2000.0, -2000.0, (0.0, 0.0)),
            (0.0, 0.0, (100.0, 100.0)),
        ] {
            runtime.pointer_move(x + dx, y + dy);
            runtime.frame(0.0);
            assert_eq!(window.position(), Some(expected));
            assert_eq!(
                runtime.hit_regions(),
                &[[
                    expected.0,
                    expected.1,
                    expected.0 + layout.width,
                    expected.1 + layout.height
                ]]
            );
        }
        runtime.pointer_up(x, y);
        runtime.pointer_move(x + 50.0, y);
        runtime.frame(0.0);
        assert_eq!(window.position(), Some((100.0, 100.0)));
        assert!(window.move_to(-5000.0, -5000.0));
        assert_eq!(window.move_to_applied(-20.0, -10.0), Some((0.0, 0.0)));
        assert_eq!(window.position(), Some((0.0, 0.0)));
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

    fn pin_with_size(width: u32, height: u32, scale: f32) -> (Pin, PinCardLayout) {
        let layout = pin_card_layout(Some((width, height)), scale);
        let window = PinWindow::with_geometry(PinGeometry {
            x: 50.0,
            y: 50.0,
            width: layout.width,
            height: layout.height,
        });
        let pin = Pin::with_window(
            PinContent::from_pixels(
                "Estrecha.png",
                (width, height),
                Pixels::from_rgba(width, height, vec![32; (width * height * 4) as usize]),
            ),
            window,
        );
        (pin, layout)
    }

    fn rect_of(runtime: &rune::Runtime<Pin>, key: &str) -> [f32; 4] {
        runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("falta el elemento {key}"))
            .rect
    }

    #[test]
    fn narrow_capture_card_keeps_single_row_toolbar_and_side_bands() {
        for scale in [1.0_f32, 1.25, 2.0] {
            let (pin, layout) = pin_with_size(196, 158, scale);
            assert_eq!(
                layout.width, MIN_CARD_WIDTH_PT,
                "la tarjeta crece hasta el ancho mínimo de la barra"
            );
            assert!(
                layout.width > layout.image_width + 0.01,
                "una captura estrecha deja bandas laterales visibles"
            );
            assert!(
                layout.width >= PIN_TOOLBAR_ACTIONS as f32 * crate::capture_toolbar::BUTTON_SIZE,
                "los 8 botones caben en una fila"
            );
            assert_eq!(layout.toolbar.rows, 1);
            assert_eq!(layout.toolbar.columns, PIN_TOOLBAR_ACTIONS);
            assert_eq!(
                layout.toolbar.button_size,
                crate::capture_toolbar::BUTTON_SIZE
            );
            assert!(layout.toolbar.show_title);
            assert!(layout.toolbar.show_separator);
            assert_eq!(
                layout.height,
                layout.image_height + crate::capture_toolbar::BAR_HEIGHT
            );

            let presentation = spec();
            let mut runtime = rune::Runtime::new(
                pin,
                presentation.view,
                (layout.width, layout.height),
                rune::Env::new(true, scale),
            );
            runtime.frame(0.0);

            let root = rect_of(&runtime, "pin-root");
            let viewport = rect_of(&runtime, "pin-viewport");
            let image = rect_of(&runtime, "pin-image");
            assert!(
                (root[2] - layout.width).abs() < 0.5 && (root[3] - layout.height).abs() < 0.5,
                "la tarjeta mide lo calculado: {root:?}"
            );
            assert!(
                (viewport[0] - root[0]).abs() < 0.5
                    && (viewport[2] - root[2]).abs() < 0.5
                    && (image[0] - root[0]).abs() < 0.5
                    && (image[2] - root[2]).abs() < 0.5,
                "el área de imagen ocupa el ancho de la tarjeta y deja bandas dentro: {viewport:?} {image:?}"
            );
            assert!(
                (viewport[3] - layout.image_height).abs() < 0.5
                    && (image[3] - layout.image_height).abs() < 0.5,
                "la imagen no deja banda inferior: {viewport:?} {image:?}"
            );
            assert!(
                (viewport[1] - (root[1] + crate::capture_toolbar::BAR_HEIGHT)).abs() < 0.5,
                "la imagen empieza justo bajo la barra"
            );

            let keys = [
                "pin-save",
                "pin-copy",
                "pin-copy-path",
                "pin-pin",
                "pin-show-in-folder",
                "pin-open",
                "pin-remove",
                "unpin",
            ];
            let row_y = rect_of(&runtime, keys[0])[1];
            for key in keys {
                let button = rect_of(&runtime, key);
                assert!(
                    (button[1] - row_y).abs() < 0.5,
                    "{key} debe estar en la misma fila de la barra: {button:?} vs {row_y}"
                );
                assert!(
                    button[0] >= root[0] - 0.5 && button[0] + button[2] <= root[0] + root[2] + 0.5,
                    "{key} se sale del ancho de la tarjeta: {button:?} vs {root:?}"
                );
            }
            assert!(
                runtime.find("pin-title").is_some(),
                "la barra normal conserva asa y título"
            );
        }
    }

    #[test]
    fn toolbar_never_wraps_even_for_very_narrow_or_wide_captures() {
        for (width, height) in [(60, 40), (196, 158), (1920, 1080)] {
            let layout = pin_card_layout(Some((width, height)), 1.0);
            assert!(layout.width >= MIN_CARD_WIDTH_PT);
            assert!(layout.width >= layout.image_width);
            let bar = pin_toolbar_layout(layout.width);
            assert_eq!(bar.rows, 1);
            assert_eq!(bar.columns, PIN_TOOLBAR_ACTIONS);
            assert_eq!(bar.button_size, 28.0);
            assert_eq!(bar.icon_size, 16.0);
            assert!(bar.show_title);
            assert!(bar.show_separator);
            assert_eq!(bar.height(), 30.0);

            let (pin, layout) = pin_with_size(width, height, 1.0);
            let presentation = spec();
            let mut runtime = rune::Runtime::new(
                pin,
                presentation.view,
                (layout.width, layout.height),
                rune::Env::new(true, 1.0),
            );
            runtime.frame(0.0);
            let root = rect_of(&runtime, "pin-root");
            let row_y = rect_of(&runtime, "pin-save")[1];
            for key in [
                "pin-copy",
                "pin-copy-path",
                "pin-pin",
                "pin-show-in-folder",
                "pin-open",
                "pin-remove",
                "unpin",
            ] {
                let button = rect_of(&runtime, key);
                assert!(
                    (button[1] - row_y).abs() < 0.5,
                    "{key} no debe envolverse a otra fila para {width}x{height}"
                );
                assert!(
                    button[0] >= root[0] - 0.5 && button[0] + button[2] <= root[0] + root[2] + 0.5,
                    "{key} queda dentro de la tarjeta: {button:?} vs {root:?}"
                );
            }
            assert!(runtime.find("pin-title").is_some());
        }
    }

    #[test]
    fn large_and_wide_captures_fit_within_maximum_keeping_aspect() {
        let layout = pin_card_layout(Some((1920, 1080)), 1.0);
        assert!(layout.width <= MAX_CARD_WIDTH_PT + 0.01);
        assert!(layout.image_height <= MAX_IMAGE_HEIGHT_PT + 0.01);
        assert!((layout.image_width / layout.image_height - 1920.0 / 1080.0).abs() < 0.01);
        assert!(layout.toolbar.show_title);
        assert_eq!(layout.toolbar.columns, PIN_TOOLBAR_ACTIONS);
        assert_eq!(layout.toolbar.rows, 1);
        assert_eq!(layout.toolbar.button_size, 28.0);
        assert_eq!(layout.height, layout.image_height + layout.toolbar.height());
    }
}
