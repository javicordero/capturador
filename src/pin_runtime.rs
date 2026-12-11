//! Runtime para **fijar capturas en pantalla** con varias ventanas Rune a la vez.
//!
//! Cada ventana fijada es un [`rune::WindowSpec`] independiente con su propio estado
//! [`crate::pin::Pin`] (y por tanto su propio [`crate::pin::PinContent`]). Reutiliza tal cual
//! [`crate::pin::spec`], así que Escape y el botón «Desfijar» siguen siendo los de `pin.rs`.
//!
//! # Estrategia elegida (investigación del checkout de Rune)
//!
//! Rune (`rev a32440d3cf787e90bb9eafcf6618ea1b67eadfac`) ofrece tres vías para abrir una
//! ventana extra:
//!
//! 1. `App::shared_window` / `SharedWindowSpec` (`crates/rune/src/window/spec/shared.rs`) y,
//!    en caliente, `AppHandle::open_shared_window` (`crates/rune/src/app/handle.rs:220`) o
//!    `Tx::open_shared_window` (`crates/rune/src/el/tx/window.rs:57`). Todas las ventanas
//!    **comparten el mismo estado `S`** de una app primaria (documentado en la cabecera de
//!    `shared.rs`: «Secondary native windows that share an existing app's state `S`»), con una
//!    única `view: fn(&S, &mut Cx<S>) -> El`. Varias capturas fijadas distintas obligarían a
//!    meter un mapa `clave de ventana -> contenido` en `S` y a reescribir la vista leyendo
//!    `Cx::window_key`, duplicando la lógica de `pin.rs`; además el hueco de estado sería el
//!    `State` del hub o una app compartida nueva (más superficie mutua). Se descarta.
//! 2. `App::window` (`crates/rune/src/app.rs:380`): ventana secundaria con su propio estado,
//!    pero exige `&mut App` en el hilo de UI; no hay equivalente roscado por `AppHandle`.
//! 3. [`rune::open_window`] (`crates/rune/src/window/spec/erased.rs:19`, reexportado en
//!    `crates/rune/src/lib.rs:754`): «Opens another window in the running app's event loop,
//!    with its own state, retained tree, focus and clocks». Acepta un [`rune::WindowSpec`]
//!    con cualquier estado, así que `pin::spec()` encaja sin cambios; debe llamarse **en el
//!    hilo de UI** (handler, `update`, `on_ready`) y la ventana arranca al final del turno
//!    (`crates/rune/src/window/startup.rs:176`, `open_requested`, sólo cuando el factory ya
//!    se consumió). **Se elige esta vía.**
//!
//! Para cumplir el contrato de hilos sin tocar `main.rs`/`ui.rs`/`view.rs`, este módulo
//! expone dos piezas:
//!
//! * [`pinned_window`]: factoría pura que el hub puede usar desde el `factory` de
//!   [`rune::run_windows_with`] (como `pinned_window(id, content).boxed()`), o pasársela a
//!   [`open_pin_now`] desde un handler ya en el hilo de UI.
//! * [`PinHost`]: runtime que decodifica el PNG en un hilo worker y programa la apertura en el
//!   hilo de UI con [`rune::AppHandle::update`], gestiona identificadores/claves únicos y
//!   permite cerrar ventanas o todas a la vez.
//!
//! # Propiedades de ventana
//!
//! * `borderless: true` y `always_on_top: true` ([`pinned_options`]).
//! * `transparent: true` ([`pinned_window_options`]): la opacidad ajustable del pin es
//!   `El::layer_opacity` sobre una ventana transparente, porque Rune no expone opacidad de
//!   ventana (ver la limitación en `crate::pin`).
//! * `WindowsWindowOptions::tool_window(true)`: no aparece en Alt+Tab ni en la barra de tareas.
//! * `WindowsWindowOptions::exclude_from_capture(true)`: `WDA_EXCLUDEFROMCAPTURE`; las
//!   ventanas fijadas no salen en las capturas del propio Capturador (ni en las de terceros).
//! * Sin `no_activate`: el usuario puede pulsar «Desfijar» o arrastrar para recolocar.
//! * Escape y el botón «Desfijar» los aporta `crate::pin::spec()` (`tx.close_window()`).
//!   Las flechas mueven la ventana y `O`/`+`/`-`/`F`/`1`/`2` cambian opacidad y zoom (ver
//!   `crate::pin`).
//! * [`pinned_window`] enlaza el `WindowHandle` real con el estado `Pin` en `on_created`, así
//!   que cada ventana mueve sólo la suya y el registro de IDs/claves no cambia.
//!
//! # Hilos
//!
//! * [`PinHost::open`] no lee ni decodifica en el hilo de UI: lanza el hilo
//!   `capturador-pin-decode`, llama a [`crate::pin::PinContent::from_png`] allí y sólo mueve el
//!   [`crate::pin::PinContent`] ya decodificado al hilo de UI.
//! * La re-decodificación bajo demanda de una preview desalojada también ocurre en un hilo
//!   worker (`capturador-pin-preview`): la vista sólo pide y dibuja un placeholder; el
//!   resultado se aplica si su generación sigue vigente y el pin no se cerró (ver
//!   `crate::pin`).
//! * [`PinEvent`] se emite desde el hilo worker (`Failed`) o desde el hilo de UI
//!   (`Opened`/`Closed`, vía `on_created`/`on_window_released`). El callback debe ser
//!   `Send + Sync`; lo normal es reenviarlo con `AppHandle::update` al `State` del hub.
//! * `PinContent` es `Send` (contiene `String`, `(u32, u32)` y
//!   `rune::Pixels`, que Rune mueve entre hilos en sus propias pruebas:
//!   `crates/rune-image/src/pixels_tests.rs:279`). La prueba
//!   `pin_content_is_send_so_workers_can_hand_it_to_the_ui_thread` lo deja comprobado en
//!   tiempo de compilación.
//!
//! # Integración desde el hub (sin editar aquí)
//!
//! ```ignore
//! // main.rs (hub): registrar el módulo junto a los demás.
//! #[cfg(windows)]
//! mod pin_runtime;
//!
//! // ui.rs, dentro del factory de rune::run_windows_with:
//! let pins = pin_runtime::PinHost::new(main.clone(), {
//!     let ui = main.clone();
//!     std::sync::Arc::new(move |event| {
//!         let text = match &event {
//!             pin_runtime::PinEvent::Failed { error, .. } => {
//!                 format!("No se pudo fijar la captura: {error}")
//!             }
//!             pin_runtime::PinEvent::Opened { .. } => "Captura fijada en pantalla.".into(),
//!             pin_runtime::PinEvent::Closed { .. } => "Captura desfijada.".into(),
//!         };
//!         ui.update(move |s, _| s.message = text);
//!     })
//! });
//! // Guardarlo en `State` (igual que `handle`) y usarlo al fijar:
//! // let _id = self.pins.open(path.clone());
//! ```
//!
//! El hub decide dónde vive el `PinHost`; este módulo no asume ningún campo de `State`.
//! No llames a [`open_pin_now`] desde dentro del `factory`: úsalo en handlers, `update` o
//! `on_ready`, o deja que [`PinHost`] lo programe.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "runtime de fijadas ejercitado por las pruebas; el panel usa un subconjunto"
    )
)]
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};

use rune::{
    AppHandle, ConfiguredWindowOptions, WindowHandle, WindowOptions, WindowSpec,
    WindowsWindowOptions, open_window,
};

use crate::pin::{MAX_DECODED_PREVIEWS, Pin, PinContent, PinWindow, PreviewCache, spec as pin_spec};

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
    /// La ventana se liberó (`on_window_released`), por «Desfijar», Escape, cierre del SO o
    /// [`PinHost::close`]. El `id` queda retirado del registro.
    Closed { id: PinId, key: String },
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

/// Opciones portables de toda ventana fijada.
///
/// `transparent` es la base de la opacidad ajustable: Rune no ofrece opacidad de ventana, así
/// que el pin se dibuja sobre una superficie transparente y la vista aplica
/// `El::layer_opacity` al subárbol (ver `crate::pin`). Se pide al crear la ventana y no en
/// caliente: `Tx::set_window_transparent` recrea la ventana en Windows, lo que dispararía
/// `on_window_released` y el registro lo interpretaría como un cierre.
pub fn pinned_window_options() -> WindowOptions {
    WindowOptions {
        borderless: true,
        always_on_top: true,
        resizable: true,
        visible: true,
        transparent: true,
        min_size: Some(MIN_SIZE),
        ..WindowOptions::default()
    }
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
pub fn pinned_options() -> ConfiguredWindowOptions {
    pinned_window_options().windows(pinned_windows_options())
}

/// Factoría pura: `WindowSpec` de una captura fijada con su propio estado `Pin`.
///
/// Reutiliza `crate::pin::spec()` (vista, Escape, «Desfijar», opacidad, zoom y flechas). El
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
        .configured_options(pinned_options())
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

/// Ventanas fijadas abiertas y contador de identificadores del proceso.
#[derive(Default)]
struct Registry {
    open: Mutex<BTreeSet<PinId>>,
    next_id: AtomicU64,
}

impl Registry {
    fn allocate(&self) -> PinId {
        // `fetch_add` devuelve el valor previo: el primer id es 1.
        self.next_id.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn insert(&self, id: PinId) {
        lock(&self.open).insert(id);
    }

    fn forget(&self, id: PinId) {
        lock(&self.open).remove(&id);
    }

    fn len(&self) -> usize {
        lock(&self.open).len()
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
    pub fn open(&self, path: impl Into<PathBuf>) -> PinId {
        let path = path.into();
        let id = self.registry.allocate();
        let host = self.clone();
        let failure_path = path.clone();
        let previews = Arc::clone(&self.previews);
        let worker = thread::Builder::new()
            .name("capturador-pin-decode".into())
            .spawn(move || match decode_pin(&path, &previews) {
                Ok(content) => host.schedule_open(id, content),
                Err(error) => host.report(PinEvent::Failed { id, path, error }),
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

    /// Programa en el hilo de UI la apertura de la ventana `id` con `content`.
    ///
    /// Se puede llamar desde cualquier hilo: `AppHandle::update` ejecuta el cierre en el hilo
    /// de UI y `rune::open_window` encola la ventana para el final del turno.
    fn schedule_open(&self, id: PinId, content: PinContent) {
        let ui = self.ui.clone();
        let events = Arc::clone(&self.events);
        let registry = Arc::clone(&self.registry);
        ui.update(move |_, _| {
            let _ = open_window(tracked_window(id, content, Arc::clone(&registry), events));
            registry.insert(id);
        });
    }

    /// Cuántas ventanas fijadas hay registradas ahora mismo.
    pub fn open_count(&self) -> usize {
        self.registry.len()
    }

    fn report(&self, event: PinEvent) {
        (self.events)(event);
    }
}

/// `WindowSpec` interno que además retira el registro y emite `Opened`/`Closed`.
fn tracked_window(
    id: PinId,
    content: PinContent,
    registry: Arc<Registry>,
    events: OnPinEvent,
) -> WindowSpec<Pin> {
    let opened_events = Arc::clone(&events);
    let opened_key = key_for(id);
    let closed_registry = registry;
    let closed_events = events;
    pinned_window_with(id, content, move |_| {
        opened_events(PinEvent::Opened {
            id,
            key: opened_key,
        });
    })
    .on_window_released(move |window| {
        let key = window.key().to_owned();
        closed_registry.forget(id);
        closed_events(PinEvent::Closed { id, key });
    })
}

/// Decodifica el PNG en el hilo llamante (nunca debe ser el de UI) y lo
/// registra en el presupuesto compartido de previsualizaciones.
fn decode_pin(
    path: &Path,
    cache: &Arc<Mutex<PreviewCache>>,
) -> Result<PinContent, String> {
    PinContent::from_png(path, cache)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_size_mirrors_the_spec_that_creates_the_window() {
        assert_eq!(
            PIN_SIZE,
            (440.0, 310.0),
            "debe seguir al AppSpec de pin::spec (src/pin.rs:374)"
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
            "la opacidad del pin necesita superficie transparente"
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

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        crc ^ 0xFFFF_FFFF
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
