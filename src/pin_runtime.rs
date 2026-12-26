//! Runtime para **fijar capturas en pantalla** con varias ventanas Rune a la vez.
//!
//! Cada captura fijada es un **overlay nativo de Rune** (`AppHandle::overlay`) con
//! su propio estado [`crate::pin::Pin`] y su propio [`crate::pin::PinContent`].
//! Reutiliza [`crate::pin::view`] y [`crate::pin::handle_key`], así que la barra
//! de acciones, el tamaño ceñido a la captura, Escape y las flechas viven en `pin.rs`.
//!
//! # Por qué overlay y no una ventana normal
//!
//! Una `WindowSpec` normal en Wayland es un `xdg_toplevel`: el compositor ignora
//! `always_on_top` y decide la posición, así que la fijada no quedaba siempre
//! encima ni se podía llevar libremente. El overlay de Rune:
//!
//! * En Wayland usa `zwlr_layer_shell_v1` en la capa [`WaylandLayer::Overlay`]
//!   (por encima de ventanas normales e incluso a pantalla completa) y
//!   `ExclusiveZone::Ignore`, con posición lógica en
//!   una superficie fija transparente. Solo la tarjeta recibe clics.
//! * En Windows/X11 usa la ventana topmost de overlay de Rune, también fuera del
//!   orden normal y con exclusión de captura.
//! * Conserva la superficie transparente del overlay y el teclado bajo demanda
//!   (`KeyPolicy::OnDemand`: Escape y flechas tras pulsar, sin robar foco al abrir).
//! * El tamaño inicial del overlay se calcula con `pin::pin_card_layout` a partir
//!   del PNG y de la escala del monitor: la tarjeta nunca baja de
//!   `pin::MIN_CARD_WIDTH_PT` para que la barra quepa en una sola fila; las
//!   capturas estrechas dejan bandas de fondo a los lados de la imagen.
//!
//! La factoría histórica [`pinned_window`] con `WindowSpec` se conserva para
//! pruebas y compatibilidad de API, pero el host abre los pins con overlay.
//!
//! # Hilos
//!
//! * [`PinHost::open_with_language`] no lee ni decodifica en el hilo de UI: encola
//!   la tarea en Rune, llama a [`crate::pin::PinContent::from_png`] allí y sólo
//!   mueve el [`crate::pin::PinContent`] ya decodificado al hilo de UI.
//! * La creación del overlay ocurre en `AppHandle::update`; el `OverlayHandle` se
//!   guarda en el registro (el estado `Pin` conserva sólo un `Weak` para evitar
//!   ciclos) y se enlaza con `PinWindow`, que aplica los movimientos.
//! * La re-decodificación bajo demanda de una preview desalojada también ocurre en
//!   un hilo worker: la vista pide y dibuja un placeholder; el resultado se aplica si
//!   su generación sigue vigente y el pin no se cerró (ver `crate::pin`).
//! * [`PinEvent`] se emite desde el hilo worker (`Failed`) o desde el hilo de UI
//!   (`Opened` en `on_created`, `Action` desde la barra, `Closed` al desfijar o si el
//!   overlay deja de estar disponible). El callback debe ser `Send + Sync`; lo normal
//!   es reenviarlo con `AppHandle::update` al `State` del hub.
//! * `PinContent` es `Send`; la prueba
//!   `pin_content_is_send_so_workers_can_hand_it_to_the_ui_thread` lo comprueba en
//!   tiempo de compilación.
//!
//! # Integración desde el hub
//!
//! `ui/run.rs` crea [`PinHost`] con el `AppHandle` del panel. Las acciones de la barra
//! de la fijada (`Save`, `Copy`, `CopyPath`, `ShowInFolder`, `Open`, `Remove`) se reenvían como
//! [`PinEvent::Action`] y el hub las resuelve con los mismos flujos que la barra de
//! captura (`State::apply_pin_action`). «Desfijar» cierra el overlay y emite `Closed`.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "runtime de fijadas ejercitado por las pruebas; el panel usa un subconjunto"
    )
)]
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use rune::{
    AppHandle, Availability, DisplayTarget, ExclusiveZone, KeyPolicy, OverlayCreated, OverlayInput,
    OverlayOptions, OverlaySpec, Tx, WaylandLayer, WindowHandle, WindowOptions, WindowSpec,
    WindowsWindowOptions,
};

use crate::pin::{
    MAX_DECODED_PREVIEWS, OnPinAction, Pin, PinCommand, PinContent, PinGeometry, PinOverlaySlot,
    PinWindow, PreviewCache, handle_key as pin_handle_key, spec as pin_spec, view as pin_view,
};
use crate::preferences::Language;

/// Prefijo de las claves de ventana fijada (`captura-fijada-<id>`).
///
/// Evita colisión con las claves del hub (`panel`, `session`, `gallery`, …).
pub const KEY_PREFIX: &str = "captura-fijada-";

/// Tamaño mínimo lógico de una ventana fijada; replica `AppSpec::min_size` de `pin.rs`.
pub const MIN_SIZE: (f32, f32) = (250.0, 155.0);

/// Tamaño lógico inicial de una ventana fijada.
///
/// Replica el `AppSpec` de [`crate::pin::spec`] (`src/pin.rs:374`, su dueño es otro módulo),
/// que sigue siendo quien define el tamaño con el que Rune crea la ventana. Vive aquí porque
/// el ajuste exacto del área de cliente se aplica en [`pinned_window`]: Rune crea las ventanas
/// borderless con el marco de un estilo con `WS_CAPTION` (SIZE-01) y el pin salía con
/// +23,8 x +64 px de cliente a 175 %.
pub const PIN_SIZE: (f32, f32) = (440.0, 310.0);

/// Identificador estable de una ventana fijada dentro de este proceso.
///
/// Es monótono y no se reutiliza aunque la ventana se cierre, de modo que una clave
/// `captura-fijada-<id>` nunca choca con una ventana anterior.
pub type PinId = u64;

/// Suceso de ciclo de vida de una ventana fijada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PinEvent {
    /// La ventana nativa ya se creó (`on_created`); `key` es su clave Rune.
    Opened { id: PinId, key: String },
    /// La captura no se pudo decodificar o no se pudo ni abrir el hilo worker.
    ///
    /// `path` es el origen solicitado; no se creó ninguna ventana con ese `id`.
    Failed {
        id: PinId,
        path: PathBuf,
        error: String,
    },
    /// La ventana se liberó (por «Desfijar», Escape, cierre del SO o
    /// [`PinHost::close`]). El `id` queda retirado del registro.
    Closed { id: PinId, key: String },
    /// Un botón de la barra de la ventana fijada pide una acción del hub.
    Action {
        id: PinId,
        path: PathBuf,
        command: PinCommand,
    },
}

impl PinEvent {}

/// Callback de sucesos. Debe ser `Send + Sync`: se invoca desde el hilo worker de
/// decodificación y desde el hilo de UI. No debe bloquear ni reentrar en Rune de forma
/// síncrona; lo habitual es `AppHandle::update`.
pub type OnPinEvent = Arc<dyn Fn(PinEvent) + Send + Sync + 'static>;

/// Clave Rune de la ventana fijada `id`.
pub fn key_for(id: PinId) -> String {
    format!("{KEY_PREFIX}{id}")
}

/// Nombre del overlay Wayland/Windows que hospeda cada captura fijada.
pub const OVERLAY_NAME: &str = "capturador-fijada";

/// Opciones del overlay de una captura fijada.
///
/// La ventana fijada es un overlay nativo de Rune, no una ventana normal:
/// * `WaylandLayer::Overlay` la coloca por encima de todas las aplicaciones
///   (layer-shell) en Wayland; en Windows/X11 el overlay es una ventana topmost
///   de herramienta. Es el equivalente real a un z-index muy alto, fuera del
///   orden normal de ventanas.
/// * `ExclusiveZone::Ignore` permite moverla a cualquier punto de la pantalla,
///   incluida la zona de paneles o la barra de tareas.
/// * En Wayland la tarjeta se mueve dentro de una superficie fija. En los
///   demás hosts el arrastre y las flechas mueven el rectángulo nativo.
/// * `KeyPolicy::OnDemand` permite Escape y flechas tras pulsar, sin robar el
///   foco al abrir.
/// * `exclude_from_capture` evita que la fijada salga en las capturas propias.
pub fn pinned_overlay_options(geometry: PinGeometry, fixed_surface: bool) -> OverlayOptions {
    let (placement, input) = if fixed_surface {
        (rune::OverlayPlacement::FullScreen, OverlayInput::Regions)
    } else {
        (geometry.placement(), OverlayInput::All)
    };
    OverlayOptions {
        placement: Some(placement),
        display: DisplayTarget::Primary,
        exclude_from_capture: true,
        keys: KeyPolicy::OnDemand,
        input,
        ..OverlayOptions::default()
    }
}

/// Geometría inicial centrada en la pantalla primaria, con un pequeño cascada
/// por identificador para que varias fijadas no se tapen exactamente.
///
/// `card_size` es el tamaño lógico calculado por `pin_card_layout`: el ancho
/// es al menos el mínimo de la barra en una fila (`MIN_CARD_WIDTH_PT`) y el
/// alto suma la imagen ajustada y la barra de acciones.
pub fn initial_pin_geometry(
    display_size_pt: (f32, f32),
    card_size: (f32, f32),
    id: PinId,
) -> PinGeometry {
    let width = if card_size.0.is_finite() && card_size.0 > 0.0 {
        card_size.0
    } else {
        PIN_SIZE.0
    };
    let height = if card_size.1.is_finite() && card_size.1 > 0.0 {
        card_size.1
    } else {
        PIN_SIZE.1
    };
    let (display_w, display_h) = if display_size_pt.0.is_finite()
        && display_size_pt.1.is_finite()
        && display_size_pt.0 > 0.0
        && display_size_pt.1 > 0.0
    {
        display_size_pt
    } else {
        (1280.0, 720.0)
    };
    let base_x = ((display_w - width) / 2.0).max(0.0);
    let base_y = ((display_h - height) / 2.0).max(0.0);
    let max_x = (display_w - width).max(0.0);
    let max_y = (display_h - height).max(0.0);
    let step = (id.saturating_sub(1) % 6) as f32 * 24.0;
    PinGeometry {
        x: (base_x + step).min(max_x),
        y: (base_y + step).min(max_y),
        width,
        height,
    }
}

/// Tamaño lógico y escala de la pantalla primaria, consultados en el hilo de UI.
fn primary_display_info() -> Option<((f32, f32), f32)> {
    let displays = rune::displays();
    let display = displays
        .iter()
        .find(|display| display.primary)
        .or_else(|| displays.first())?;
    let scale = if display.scale.is_finite() && display.scale > 0.0 {
        display.scale as f32
    } else {
        1.0
    };
    Some((
        (display.size.0 as f32 / scale, display.size.1 as f32 / scale),
        scale,
    ))
}

/// Opciones portables de toda ventana fijada.
///
/// `transparent` deja ver el escritorio en las esquinas redondeadas y en el hueco de la
/// tarjeta; la transparencia se pide al crear la ventana y no en caliente porque
/// `Tx::set_window_transparent` recrea la ventana en Windows.
pub fn pinned_window_options() -> WindowOptions {
    let mut options = WindowOptions::default();
    options.borderless = true;
    options.always_on_top = true;
    options.resizable = true;
    options.visible = true;
    options.transparent = true;
    options.min_size = Some(MIN_SIZE);
    options
}

/// Opciones Win32 de toda ventana fijada.
///
/// `tool_window(true)`: fuera de Alt+Tab y de la barra de tareas.
/// `exclude_from_capture(true)`: `WDA_EXCLUDEFROMCAPTURE`, fuera de las capturas del propio
/// Capturador y de terceros. La exclusión es best effort del sistema, no una frontera de
/// seguridad.
pub fn pinned_windows_options() -> WindowsWindowOptions {
    WindowsWindowOptions::default()
        .tool_window(true)
        .exclude_from_capture(true)
}

/// Opciones comunes de toda ventana fijada.
///
/// `exclude_from_capture(true)` y `tool_window(true)` viven en
/// [`WindowsWindowOptions`]; el resto son opciones portables.
pub fn pinned_options() -> WindowOptions {
    pinned_window_options().windows(|_| pinned_windows_options())
}

/// Factoría pura: `WindowSpec` de una captura fijada con su propio estado `Pin`.
///
/// Reutiliza `crate::pin::spec()` (vista, Escape, «Desfijar» y flechas). El
/// contenido ya debe venir decodificado: usa [`PinHost::open`] para decodificar en worker.
///
/// El spec enlaza el hueco [`PinWindow`] del estado con el `WindowHandle` real en `on_created`,
/// de modo que la vista puede mover la ventana con las flechas sin variables globales y sin
/// cambiar los IDs/claves.
///
/// El hub puede devolverla desde el `factory` de `rune::run_windows_with` como
/// `pinned_window(id, content).boxed()`, o pasársela a [`open_pin_now`] desde el hilo de UI.
pub fn pinned_window(id: PinId, content: PinContent) -> WindowSpec<Pin> {
    pinned_window_with(id, content, |_| {})
}

/// [`pinned_window`] más un callback `on_created` adicional (lo usa el registro de [`PinHost`]).
fn pinned_window_with(
    id: PinId,
    content: PinContent,
    created: impl FnOnce(WindowHandle) + 'static,
) -> WindowSpec<Pin> {
    let window = PinWindow::default();
    let slot = window.clone();
    WindowSpec::new(key_for(id), pin_spec())
        .state(Pin::with_window(content, window))
        .options(pinned_options())
        .on_created(move |handle| {
            // El cliente exacto de [`PIN_SIZE`], sin el marco teórico que Rune suma a las
            // ventanas borderless (SIZE-01). El tamaño pedido por `pin::spec()` no cambia.
            if let Err(error) = crate::platform::fit_client_size(&handle, PIN_SIZE.0, PIN_SIZE.1) {
                eprintln!("pin: no se pudo ajustar el área de cliente: {error}");
            }
            slot.attach(handle.clone());
            created(handle);
        })
}

/// Entrada viva de una ventana fijada: conserva el handle del overlay.
struct PinEntry {
    key: String,
    overlay: PinOverlaySlot,
}

/// Ventanas fijadas abiertas y contador de identificadores del proceso.
#[derive(Default)]
struct Registry {
    open: Mutex<BTreeMap<PinId, PinEntry>>,
    next_id: AtomicU64,
}

impl Registry {
    fn allocate(&self) -> PinId {
        // `fetch_add` devuelve el valor previo: el primer id es 1.
        self.next_id.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn insert(&self, id: PinId, entry: PinEntry) {
        lock(&self.open).insert(id, entry);
    }

    fn len(&self) -> usize {
        lock(&self.open).len()
    }
}

/// Cierra una ventana fijada y emite `Closed` una sola vez.
fn close_pin(id: PinId, registry: &Registry, events: &OnPinEvent) {
    let entry = lock(&registry.open).remove(&id);
    if let Some(entry) = entry {
        if let Some(handle) = lock(&entry.overlay).take() {
            handle.close();
        }
        events(PinEvent::Closed { id, key: entry.key });
    }
}

/// Si el overlay no se puede mostrar (compositor sin soporte, error de
/// superficie), retira la fijada en vez de dejar un handle huérfano.
fn pin_availability(state: &mut Pin, availability: Availability, tx: &mut Tx) {
    if availability == Availability::Unavailable {
        state.dispatch(PinCommand::Unpin, tx);
    }
}

/// `Mutex::lock` sin propagar el envenenamiento: un pánico en un callback no debe dejar el
/// registro inutilizable.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// Runtime de capturas fijadas para un hub concreto (la `App` que ya corre).
///
/// `H` es el estado de la app del hub. El host sólo lo usa como «hilo de UI»: nunca lee ni
/// escribe `H`. Así no hace falta añadir campos a `State` para el contenido de los pins.
///
/// ```ignore
/// let pins = PinHost::new(main.clone(), on_event);
/// let id = pins.open("C:/capturas/captura-0001.png");
/// // …
/// pins.close(id);
/// ```
pub struct PinHost<H: 'static> {
    ui: AppHandle<H>,
    events: OnPinEvent,
    registry: Arc<Registry>,
    /// Presupuesto global de previsualizaciones RGBA de todas las ventanas
    /// fijadas de este host (LRU). Al desalojar, el pin sigue abierto y su
    /// vista pide la re-decodificación a un hilo worker.
    previews: Arc<Mutex<PreviewCache>>,
}

impl<H: 'static> Clone for PinHost<H> {
    fn clone(&self) -> Self {
        Self {
            ui: self.ui.clone(),
            events: Arc::clone(&self.events),
            registry: Arc::clone(&self.registry),
            previews: Arc::clone(&self.previews),
        }
    }
}

impl<H: 'static> PinHost<H> {
    /// Crea el host. `ui` es cualquier app Rune en ejecución del hub (normalmente la del
    /// panel); `events` recibe el ciclo de vida de cada ventana fijada.
    pub fn new(ui: AppHandle<H>, events: OnPinEvent) -> Self {
        Self {
            ui,
            events,
            registry: Arc::new(Registry::default()),
            previews: PreviewCache::shared(MAX_DECODED_PREVIEWS),
        }
    }

    /// Reserva un identificador y decodifica `path` en un hilo worker.
    ///
    /// Devuelve el `id` de inmediato (la ventana se abre cuando termina la decodificación).
    /// El resultado llega por `events` como [`PinEvent::Opened`] o [`PinEvent::Failed`].
    /// No hacer E/S ni decodificar aquí es deliberado: el hilo de UI queda libre.
    #[allow(dead_code)]
    pub fn open(&self, path: impl Into<PathBuf>) -> PinId {
        self.open_with_language(path, Language::default())
    }

    /// Como [`Self::open`], con el idioma de la interfaz para las etiquetas
    /// accesibles de la barra de acciones.
    pub fn open_with_language(&self, path: impl Into<PathBuf>, language: Language) -> PinId {
        let path = path.into();
        let id = self.registry.allocate();
        let host = self.clone();
        let failure_path = path.clone();
        let previews = Arc::clone(&self.previews);
        let worker = crate::pin::enqueue_decode(&failure_path, move || {
            match crate::pin::guarded_decode(|| decode_pin(&path, &previews)) {
                Ok(content) => host.schedule_open(id, path, content, language),
                Err(error) => host.report(PinEvent::Failed { id, path, error }),
            }
        });
        if let Err(error) = worker {
            self.report(PinEvent::Failed {
                id,
                path: failure_path,
                error: format!("No se pudo iniciar la decodificación: {error}"),
            });
        }
        id
    }

    /// Programa en el hilo de UI la apertura del overlay `id` con `content`.
    ///
    /// Se puede llamar desde cualquier hilo: `AppHandle::update` ejecuta la
    /// creación en el hilo de UI y `AppHandle::overlay` encola el overlay para
    /// el siguiente turno.
    fn schedule_open(&self, id: PinId, path: PathBuf, content: PinContent, language: Language) {
        let ui = self.ui.clone();
        let overlay_ui = self.ui.clone();
        let events = Arc::clone(&self.events);
        let registry = Arc::clone(&self.registry);
        ui.update(move |_, _| {
            let key = key_for(id);
            let (display_size, scale) = primary_display_info().unwrap_or(((1280.0, 720.0), 1.0));
            let card = crate::pin::pin_card_layout(Some(content.original_size()), scale);
            let card_size = (card.width, card.height);
            let geometry = initial_pin_geometry(display_size, card_size, id);
            let overlay_slot: PinOverlaySlot = Arc::new(Mutex::new(None));
            let window = PinWindow::default();
            // Cambiar el tamaño al pulsar dejaría movimientos en tránsito con
            // coordenadas del rectángulo anterior hasta el configure de Wayland.
            let fixed_surface = crate::platform::wayland_session();
            let options = pinned_overlay_options(geometry, fixed_surface);
            let surface_size = if fixed_surface {
                display_size
            } else {
                card_size
            };
            window.attach_overlay(
                Arc::downgrade(&overlay_slot),
                geometry,
                display_size,
                fixed_surface,
            );

            let action_events = Arc::clone(&events);
            let action_registry = Arc::clone(&registry);
            let action_path = path.clone();
            let on_action: OnPinAction = Arc::new(move |command: PinCommand| match command {
                PinCommand::Unpin => close_pin(id, &action_registry, &action_events),
                other => action_events(PinEvent::Action {
                    id,
                    path: action_path.clone(),
                    command: other,
                }),
            });

            let opened_events = Arc::clone(&events);
            let opened_key = key.clone();
            let overlay_window = window.clone();
            let build = move || {
                let state = Pin::with_window(content, overlay_window)
                    .with_language(language)
                    .with_action(on_action);
                let mut announced = false;
                let spec = OverlaySpec::new(OVERLAY_NAME, surface_size, pin_view)
                    .options(options)
                    .wayland_layer(WaylandLayer::Overlay)
                    .exclusive_zone(ExclusiveZone::Ignore)
                    .on_key(pin_handle_key)
                    .on_availability(pin_availability)
                    .on_created(move |_created: OverlayCreated| {
                        if !announced {
                            announced = true;
                            opened_events(PinEvent::Opened {
                                id,
                                key: opened_key.clone(),
                            });
                        }
                    });
                (spec, state)
            };
            let handle = overlay_ui.overlay(build);
            *lock(&overlay_slot) = Some(handle.clone());
            registry.insert(
                id,
                PinEntry {
                    key,
                    overlay: overlay_slot,
                },
            );
            handle.show();
        });
    }

    /// Cierra la ventana fijada `id`, si sigue abierta.
    #[allow(dead_code)]
    pub fn close(&self, id: PinId) {
        close_pin(id, &self.registry, &self.events);
    }

    /// Cuántas ventanas fijadas hay registradas ahora mismo.
    pub fn open_count(&self) -> usize {
        self.registry.len()
    }

    fn report(&self, event: PinEvent) {
        (self.events)(event);
    }
}

/// Decodifica el PNG en el hilo llamante (nunca debe ser el de UI) y lo
/// registra en el presupuesto compartido de previsualizaciones.
fn decode_pin(path: &Path, cache: &Arc<Mutex<PreviewCache>>) -> Result<PinContent, String> {
    PinContent::from_png(path, cache)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::png::crc32;

    #[test]
    fn pin_size_mirrors_the_spec_that_creates_the_window() {
        assert_eq!(
            PIN_SIZE,
            (440.0, 310.0),
            "debe seguir al AppSpec de pin::spec (src/pin.rs:374)"
        );
        assert_eq!(PIN_SIZE, crate::pin::spec().size);
    }

    #[test]
    fn fixed_surface_only_intercepts_the_card() {
        let geometry = initial_pin_geometry((1920.0, 1080.0), PIN_SIZE, 1);
        let options = pinned_overlay_options(geometry, true);
        assert_eq!(options.placement, Some(rune::OverlayPlacement::FullScreen));
        assert_eq!(options.input, OverlayInput::Regions);
        assert_eq!(options.keys, KeyPolicy::OnDemand);
        assert!(options.exclude_from_capture);
    }

    #[test]
    fn pinned_overlay_options_request_real_always_on_top_and_capture_exclusion() {
        let geometry = PinGeometry {
            x: 10.0,
            y: 20.0,
            width: PIN_SIZE.0,
            height: PIN_SIZE.1,
        };
        let options = pinned_overlay_options(geometry, false);
        assert_eq!(
            options.placement,
            Some(rune::OverlayPlacement::Rect {
                x: 10.0,
                y: 20.0,
                width: PIN_SIZE.0,
                height: PIN_SIZE.1,
            }),
            "la posición se controla con OverlayPlacement::Rect para poder arrastrar"
        );
        assert_eq!(options.display, DisplayTarget::Primary);
        assert!(
            options.exclude_from_capture,
            "la fijada no debe salir en las capturas propias"
        );
        assert_eq!(
            options.keys,
            KeyPolicy::OnDemand,
            "Escape y flechas tras pulsar, sin robar el foco al abrir"
        );
        assert_eq!(options.input, OverlayInput::All);
        assert!(!options.follow_pointer);
        assert_eq!(OVERLAY_NAME, "capturador-fijada");
    }

    #[test]
    fn initial_pin_geometry_centers_cascades_and_stays_in_bounds() {
        let first = initial_pin_geometry((1920.0, 1080.0), PIN_SIZE, 1);
        assert_eq!((first.x, first.y), (740.0, 385.0));
        assert_eq!((first.width, first.height), PIN_SIZE);
        let second = initial_pin_geometry((1920.0, 1080.0), PIN_SIZE, 2);
        assert_eq!((second.x, second.y), (764.0, 409.0));
        let tiny = initial_pin_geometry((320.0, 200.0), PIN_SIZE, 1);
        assert_eq!((tiny.x, tiny.y), (0.0, 0.0));
        let fallback = initial_pin_geometry((f32::NAN, 0.0), PIN_SIZE, 1);
        assert!(fallback.x >= 0.0 && fallback.y >= 0.0);
        assert!(fallback.x + fallback.width <= 1280.0);
        assert!(fallback.y + fallback.height <= 720.0);
    }

    #[test]
    fn narrow_capture_geometry_uses_the_toolbar_minimum_width_for_the_overlay() {
        let layout = crate::pin::pin_card_layout(Some((196, 158)), 1.0);
        assert_eq!(layout.width, crate::pin::MIN_CARD_WIDTH_PT);
        assert!(layout.width > layout.image_width);
        let geometry = initial_pin_geometry((1920.0, 1080.0), (layout.width, layout.height), 1);
        assert_eq!(geometry.width, crate::pin::MIN_CARD_WIDTH_PT);
        assert_eq!(geometry.height, layout.height);
        assert!(geometry.x >= 0.0 && geometry.x + geometry.width <= 1920.0);
        assert_eq!(
            geometry.placement(),
            rune::OverlayPlacement::Rect {
                x: geometry.x,
                y: geometry.y,
                width: crate::pin::MIN_CARD_WIDTH_PT,
                height: layout.height,
            }
        );
    }

    #[test]
    fn keys_are_prefixed_and_never_reused() {
        assert_eq!(key_for(1), "captura-fijada-1");
        assert!(key_for(42).starts_with(KEY_PREFIX));
        assert_ne!(key_for(1), key_for(2));
    }

    #[test]
    fn ids_start_at_one_and_grow_monotonically() {
        let registry = Registry::default();
        assert_eq!(registry.allocate(), 1);
        assert_eq!(registry.allocate(), 2);
        assert_eq!(registry.allocate(), 3);
    }

    #[test]
    fn pin_content_is_send_so_workers_can_hand_it_to_the_ui_thread() {
        fn assert_send<T: Send>() {}
        assert_send::<PinContent>();
        assert_send::<Pin>();
    }

    #[test]
    fn pin_window_is_borderless_always_on_top_and_keeps_the_pin_key() {
        let path = write_test_png("pinned-window");
        let content = decode_pin(&path, &PreviewCache::shared(MAX_DECODED_PREVIEWS))
            .expect("PNG de prueba válido");
        let window = pinned_window(7, content);
        let _ = std::fs::remove_file(&path);

        assert_eq!(window.key, key_for(7));
        assert!(window.options.borderless);
        assert!(window.options.always_on_top);
        assert!(window.options.transparent);
        assert_eq!(window.options.min_size, Some(MIN_SIZE));
    }

    #[test]
    fn pinned_window_options_keep_the_minimum_and_are_transparent() {
        let options = pinned_window_options();
        assert!(
            options.transparent,
            "el pin necesita superficie transparente para sus esquinas y su vidrio"
        );
        assert!(options.borderless);
        assert!(options.always_on_top);
        assert!(
            options.resizable,
            "el usuario puede ajustar el tamaño del pin"
        );
        assert!(options.visible);
        assert_eq!(options.min_size, Some(MIN_SIZE));
        assert_eq!(options.position, None, "la posición la decide Rune/el hub");
        assert_eq!(
            options.physical_size, None,
            "el hub aplica el tamaño físico real en on_created"
        );
    }

    #[test]
    fn pinned_windows_options_stay_tool_window_and_capture_excluded() {
        assert_eq!(
            pinned_windows_options(),
            WindowsWindowOptions::default()
                .tool_window(true)
                .exclude_from_capture(true),
            "la ventana fijada sigue fuera de Alt+Tab y de las capturas"
        );
    }

    #[test]
    fn two_pins_get_distinct_keys_and_independent_window_slots() {
        let first = write_test_png("two-pins-first");
        let second = write_test_png("two-pins-second");
        let cache = PreviewCache::shared(MAX_DECODED_PREVIEWS);
        let first_content = decode_pin(&first, &cache).expect("primer PNG");
        let second_content = decode_pin(&second, &cache).expect("segundo PNG");
        let first_window = pinned_window(1, first_content);
        let second_window = pinned_window(2, second_content);
        let _ = std::fs::remove_file(&first);
        let _ = std::fs::remove_file(&second);

        assert_eq!(first_window.key, key_for(1));
        assert_eq!(second_window.key, key_for(2));
        assert_ne!(first_window.key, second_window.key);
        assert!(first_window.key.starts_with(KEY_PREFIX));
        assert!(second_window.key.starts_with(KEY_PREFIX));
    }

    #[test]
    fn refuses_missing_pin_source() {
        assert!(
            decode_pin(
                Path::new("?:\\no-es-un-archivo.png"),
                &PreviewCache::shared(MAX_DECODED_PREVIEWS)
            )
            .is_err()
        );
    }

    #[test]
    fn decodes_a_minimal_rgba_png_on_the_calling_thread() {
        let path = write_test_png("decode");
        let decoded = decode_pin(&path, &PreviewCache::shared(MAX_DECODED_PREVIEWS));
        let _ = std::fs::remove_file(&path);
        assert!(
            decoded.is_ok(),
            "el decodificador debe aceptar un PNG RGBA8"
        );
    }

    /// PNG 4×3 RGBA8 mínimo (sin filtro, deflate «stored»), escrito con `std` para no
    /// depender del codificador de `image`.
    fn write_test_png(tag: &str) -> PathBuf {
        const WIDTH: u32 = 4;
        const HEIGHT: u32 = 3;
        let mut raw = Vec::with_capacity(((WIDTH * 4 + 1) * HEIGHT) as usize);
        for y in 0..HEIGHT {
            raw.push(0);
            for x in 0..WIDTH {
                raw.extend_from_slice(&[x as u8, y as u8, 64, 255]);
            }
        }
        let mut zlib = vec![0x78, 0x01, 0x01];
        let len = raw.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(&raw);
        zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&WIDTH.to_be_bytes());
        ihdr.extend_from_slice(&HEIGHT.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);

        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.extend_from_slice(&chunk(b"IHDR", &ihdr));
        png.extend_from_slice(&chunk(b"IDAT", &zlib));
        png.extend_from_slice(&chunk(b"IEND", &[]));

        let dir = std::env::temp_dir().join("capturador-pin-runtime-tests");
        std::fs::create_dir_all(&dir).expect("directorio temporal de pruebas");
        let path = dir.join(format!("{tag}-{}.png", std::process::id()));
        std::fs::write(&path, png).expect("escribir PNG de prueba");
        path
    }

    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + data.len());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let mut crc_input = Vec::with_capacity(4 + data.len());
        crc_input.extend_from_slice(kind);
        crc_input.extend_from_slice(data);
        out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
        out
    }

    fn adler32(bytes: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for &byte in bytes {
            a = (a + u32::from(byte)) % 65_521;
            b = (b + a) % 65_521;
        }
        (b << 16) | a
    }
}
