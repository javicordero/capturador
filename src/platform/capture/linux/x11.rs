//! Backend X11 real de la captura: snapshot del root, RandR, EWMH y overlay.
//!
//! Este archivo solo se compila en Linux. Toda la lógica pura (geometría de
//! monitores, EWMH, conversión de imagen, etiqueta, contorno) vive en
//! [`super`] y se prueba en cualquier host; aquí quedan las llamadas al
//! servidor X11 y el bucle de entrada del overlay.
//!
//! # Decisiones
//!
//! * **Overlay propio con `x11rb`, no `OverlaySpec` de Rune.** El contrato de
//!   la fachada es `select_region()` sin `AppHandle`; el overlay corre en el
//!   worker de captura y necesita el snapshot congelado, la conexión y el
//!   bucle de entrada en el mismo hilo. Crear el overlay con Rune obligaría a
//!   cambiar la firma de la fachada o a compartir un `AppHandle` global, y
//!   ataría la captura a detalles de UI no documentados en este repo. La
//!   ventana X11 propia es *override-redirect*, cubre el root entero y no
//!   depende del gestor de ventanas.
//! * **Una conexión por captura.** El worker de captura es un hilo distinto
//!   del de la UI: se abre una conexión propia (no la compartida de
//!   `platform::linux::x11`) y se cierra al terminar.
//! * **Snapshot del root.** `GetImage` del root da el escritorio compuesto tal
//!   cual; los modos recortan ese mismo espacio de coordenadas del root.
//! * **DPI/escala:** el root está en píxeles físicos y no se aplica ninguna
//!   escala. `Xft.dpi`/la escala de Rune solo afectan a la UI; un escalado
//!   fraccional del compositor ya llega compuesto a `GetImage`.
//! * **Sin sprite de cursor:** igual que el `BitBlt` de Windows, la imagen no
//!   incluye el cursor.
//!
//! # Modos
//!
//! * `Region`: overlay interactivo sobre el snapshot; arrastrar selecciona,
//!   Escape cancela, un clic sin arrastre cancela y Enter confirma.
//! * `Window`: ventana bajo el cursor según `_NET_CLIENT_LIST(_STACKING)`;
//!   se excluyen las propias (por `_NET_WM_PID`), las ocultas y las superficies
//!   de shell; el rectángulo es el marco (`_NET_FRAME_EXTENTS`). Fallback:
//!   `_NET_ACTIVE_WINDOW` y, por último, el hijo del root bajo el puntero.
//! * `Monitor`: monitor RandR bajo el puntero o el más cercano.
//! * `Primary`: monitor marcado como primario.
//! * `Desktop`: caja envolvente de los monitores (unión con huecos); si RandR
//!   no da nada, el root completo.
//!
//! RandR se consulta con `GetMonitors` (1.5) y se degrada a
//! `GetScreenResourcesCurrent` + `GetCrtcInfo` (1.2) y, por último, al root.
//! Cualquier rectángulo se recorta al root antes de `GetImage`.
//!
//! Las sondas de scroll se ejecutan en un servidor X aislado.

use std::time::{Duration, Instant};

use x11rb::connection::Connection as _;
use x11rb::connection::RequestConnection as _;
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ChangeGCAux, ConnectionExt as _,
    CreateGCAux, CreateWindowAux, EventMask, Font, Gcontext, GetImageReply, GrabMode, ImageFormat,
    ImageOrder, InputFocus, KeyButMask, MapState, Rectangle, Window, WindowClass,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::{COPY_DEPTH_FROM_PARENT, CURRENT_TIME, NONE};

use crate::platform::capture::{
    CaptureMode, PointI, RectI, Region, normalize_rect,
    stitching::{Frame, FrameStitcher, PushOutcome},
    union_rects,
};

use super::{
    FrameExtents, MonitorGeometry, ScrollDrive, WindowFlags, bottom_edge_active, clamp_to_root,
    client_stacking, expand_rect, expand_to_frame, frame_extents, keep_edge_scrolling,
    keep_wheel_scrolling, label_rect, monitor_at_or_nearest, outline_rects, parse_cardinal32,
    primary_monitor, window_is_pickable, window_under_pointer, x11_image_to_rgba, x11_sub_image,
};

/// Tope de espera del overlay: sin él, un grab fallido dejaría la pantalla
/// cubierta sin forma de salir. Coincide con el timeout que documenta el plan
/// para el overlay de Rune.
const OVERLAY_TIMEOUT: Duration = Duration::from_secs(120);

/// Grosor del borde de la selección, en píxeles.
const BORDER: i32 = 2;

/// Avance de la fuente core `fixed` (6 px) y alto de la etiqueta con relleno.
const LABEL_ADVANCE: u32 = 6;
const LABEL_HEIGHT: u32 = 17;
const LABEL_PAD: i32 = 4;

const KEYSYM_ESCAPE: u32 = 0xff1b;
const KEYSYM_RETURN: u32 = 0xff0d;

/// Conexión X11 propia del worker de captura y datos de la pantalla.
struct X11 {
    conn: RustConnection,
    root: Window,
    root_width: u16,
    root_height: u16,
    depth: u8,
    bits_per_pixel: u8,
    scanline_pad: u8,
    lsb_first: bool,
    big_endian: bool,
    black: u32,
    white: u32,
}

impl X11 {
    fn open() -> Result<Self, String> {
        let (conn, screen) = x11rb::connect(None)
            .map_err(|error| format!("No se pudo conectar con el servidor X11: {error}"))?;
        #[allow(clippy::type_complexity)]
        let (
            root,
            root_width,
            root_height,
            depth,
            bits_per_pixel,
            scanline_pad,
            lsb_first,
            big_endian,
            black,
            white,
        ) = {
            let setup = conn.setup();
            let screen = setup
                .roots
                .get(screen)
                .ok_or_else(|| format!("El servidor X11 no tiene la pantalla {screen}"))?;
            let depth = screen.root_depth;
            let format = setup
                .pixmap_formats
                .iter()
                .find(|format| format.depth == depth)
                .ok_or_else(|| {
                    format!("El servidor X11 no describe el formato de profundidad {depth}")
                })?;
            (
                screen.root,
                screen.width_in_pixels,
                screen.height_in_pixels,
                depth,
                format.bits_per_pixel,
                format.scanline_pad,
                setup.image_byte_order == ImageOrder::LSB_FIRST,
                setup.image_byte_order == ImageOrder::MSB_FIRST,
                screen.black_pixel,
                screen.white_pixel,
            )
        };
        Ok(Self {
            conn,
            root,
            root_width,
            root_height,
            depth,
            bits_per_pixel,
            scanline_pad,
            lsb_first,
            big_endian,
            black,
            white,
        })
    }

    fn root_rect(&self) -> RectI {
        RectI::new(
            0,
            0,
            i32::from(self.root_width),
            i32::from(self.root_height),
        )
    }

    fn get_image(&self, rect: RectI) -> Result<GetImageReply, String> {
        if rect.is_empty() {
            return Err("El área a capturar está vacía".to_string());
        }
        let x = i16::try_from(rect.left)
            .map_err(|_| "La coordenada X no cabe en el protocolo X11".to_string())?;
        let y = i16::try_from(rect.top)
            .map_err(|_| "La coordenada Y no cabe en el protocolo X11".to_string())?;
        let width = u16::try_from(rect.width_u32())
            .map_err(|_| "El ancho no cabe en el protocolo X11".to_string())?;
        let height = u16::try_from(rect.height_u32())
            .map_err(|_| "El alto no cabe en el protocolo X11".to_string())?;
        self.conn
            .get_image(ImageFormat::Z_PIXMAP, self.root, x, y, width, height, !0)
            .map_err(|error| format!("X11 rechazó GetImage: {error}"))?
            .reply()
            .map_err(|error| format!("GetImage falló: {error}"))
    }

    /// Captura `rect` del root como RGBA opaco (top-down).
    fn snapshot_rgba(&self, rect: RectI) -> Result<Region, String> {
        let rect = clamp_to_root(rect, self.root_width, self.root_height);
        if rect.is_empty() {
            return Err("El área seleccionada no tiene píxeles visibles".to_string());
        }
        crate::platform::capture::check_snapshot_size(rect.width_u32(), rect.height_u32())?;
        let reply = self.get_image(rect)?;
        let local = RectI::new(0, 0, rect.width(), rect.height());
        let rgba = x11_image_to_rgba(
            &reply.data,
            rect.width_u32(),
            rect.height_u32(),
            self.bits_per_pixel,
            self.lsb_first,
            self.scanline_pad,
            local,
        )?;
        Ok(Region {
            width: rect.width_u32(),
            height: rect.height_u32(),
            rgba,
            hdr: None,
        })
    }

    /// Posición del puntero y si el botón primario sigue pulsado (QueryPointer).
    fn pointer_state(&self) -> Result<(PointI, bool), String> {
        let reply = self
            .conn
            .query_pointer(self.root)
            .map_err(|error| format!("X11 rechazó QueryPointer: {error}"))?
            .reply()
            .map_err(|error| format!("QueryPointer falló: {error}"))?;
        if !reply.same_screen {
            return Err("El puntero no está en esta pantalla X11".to_string());
        }
        Ok((
            PointI::new(i32::from(reply.root_x), i32::from(reply.root_y)),
            reply.mask.contains(KeyButMask::BUTTON1),
        ))
    }

    fn pointer(&self) -> Result<PointI, String> {
        Ok(self.pointer_state()?.0)
    }

    /// Rueda hacia abajo sintética (botón 5) en la posición del puntero.
    /// XTEST no tiene parámetro de ventana: el evento cae en la ventana bajo
    /// el puntero, por eso el overlay debe estar desmapeado al llamarlo.
    fn fake_wheel_down(&self, point: PointI) -> Result<(), String> {
        const WHEEL_DOWN: u8 = 5;
        let x = i16::try_from(point.x)
            .map_err(|_| "La coordenada X no cabe en el protocolo X11".to_string())?;
        let y = i16::try_from(point.y)
            .map_err(|_| "La coordenada Y no cabe en el protocolo X11".to_string())?;
        for type_ in [BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT] {
            self.conn
                .xtest_fake_input(type_, WHEEL_DOWN, 0, self.root, x, y, 0)
                .map_err(|error| format!("X11 rechazó XTestFakeInput: {error}"))?
                .check()
                .map_err(|error| format!("XTestFakeInput falló: {error}"))?;
        }
        self.conn
            .flush()
            .map_err(|error| format!("X11 no pudo enviar XTestFakeInput: {error}"))
    }

    /// Monitores RandR (1.5 y fallback 1.2); vacío si la extensión no responde.
    fn randr_monitors(&self) -> Vec<MonitorGeometry> {
        let monitors = self
            .conn
            .randr_get_monitors(self.root, true)
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        if let Some(reply) = monitors {
            let list: Vec<MonitorGeometry> = reply
                .monitors
                .iter()
                .map(|monitor| {
                    MonitorGeometry::new(
                        monitor.x,
                        monitor.y,
                        monitor.width,
                        monitor.height,
                        monitor.primary,
                    )
                })
                .collect();
            if !list.is_empty() {
                return list;
            }
        }

        let resources = self
            .conn
            .randr_get_screen_resources_current(self.root)
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        let Some(resources) = resources else {
            return Vec::new();
        };
        let mut list = Vec::new();
        for crtc in resources.crtcs {
            let info = self
                .conn
                .randr_get_crtc_info(crtc, resources.config_timestamp)
                .ok()
                .and_then(|cookie| cookie.reply().ok());
            if let Some(info) = info
                && info.mode != 0
                && info.width > 0
                && info.height > 0
            {
                list.push(MonitorGeometry::new(
                    info.x,
                    info.y,
                    info.width,
                    info.height,
                    false,
                ));
            }
        }
        list
    }

    fn monitor_rects(&self) -> Vec<RectI> {
        super::monitor_rects(&self.randr_monitors())
    }

    fn keycodes(&self, keysyms: &[u32]) -> Vec<u8> {
        let setup = self.conn.setup();
        let first = setup.min_keycode;
        let count = setup.max_keycode.saturating_sub(first).saturating_add(1);
        let Some(reply) = self
            .conn
            .get_keyboard_mapping(first, count)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
        else {
            return Vec::new();
        };
        let per_keycode = usize::from(reply.keysyms_per_keycode.max(1));
        let mut codes = Vec::new();
        for (index, chunk) in reply.keysyms.chunks(per_keycode).enumerate() {
            if chunk.iter().any(|symbol| keysyms.contains(symbol))
                && let Ok(index) = u8::try_from(index)
                && let Some(code) = first.checked_add(index)
            {
                codes.push(code);
            }
        }
        codes
    }

    /// Espera un evento hasta `deadline`; `None` si expira.
    fn poll_event(&self, deadline: Instant) -> Result<Option<Event>, String> {
        loop {
            self.conn
                .flush()
                .map_err(|error| format!("X11 no pudo enviar la petición: {error}"))?;
            match self.conn.poll_for_event() {
                Ok(Some(event)) => return Ok(Some(event)),
                Ok(None) => {
                    if Instant::now() >= deadline {
                        return Ok(None);
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => {
                    return Err(format!("La conexión con el servidor X11 falló: {error}"));
                }
            }
        }
    }
}

/// Átomos EWMH que usan el picker de ventana y la lectura de marcos.
struct Atoms {
    client_list: Atom,
    client_list_stacking: Atom,
    active_window: Atom,
    frame_extents: Atom,
    window_type: Atom,
    window_state: Atom,
    pid: Atom,
    type_desktop: Atom,
    type_dock: Atom,
    type_toolbar: Atom,
    type_menu: Atom,
    type_splash: Atom,
    state_hidden: Atom,
}

impl Atoms {
    fn intern(conn: &RustConnection) -> Result<Self, String> {
        let atom = |name: &[u8]| -> Result<Atom, String> {
            conn.intern_atom(false, name)
                .map_err(|error| format!("X11 rechazó InternAtom: {error}"))?
                .reply()
                .map_err(|error| format!("InternAtom falló: {error}"))
                .map(|reply| reply.atom)
        };
        Ok(Self {
            client_list: atom(b"_NET_CLIENT_LIST")?,
            client_list_stacking: atom(b"_NET_CLIENT_LIST_STACKING")?,
            active_window: atom(b"_NET_ACTIVE_WINDOW")?,
            frame_extents: atom(b"_NET_FRAME_EXTENTS")?,
            window_type: atom(b"_NET_WM_WINDOW_TYPE")?,
            window_state: atom(b"_NET_WM_STATE")?,
            pid: atom(b"_NET_WM_PID")?,
            type_desktop: atom(b"_NET_WM_WINDOW_TYPE_DESKTOP")?,
            type_dock: atom(b"_NET_WM_WINDOW_TYPE_DOCK")?,
            type_toolbar: atom(b"_NET_WM_WINDOW_TYPE_TOOLBAR")?,
            type_menu: atom(b"_NET_WM_WINDOW_TYPE_MENU")?,
            type_splash: atom(b"_NET_WM_WINDOW_TYPE_SPLASH")?,
            state_hidden: atom(b"_NET_WM_STATE_HIDDEN")?,
        })
    }
}

impl X11 {
    /// Propiedad de 32 bits como lista de enteros, respetando el orden de bytes.
    fn property_u32(&self, window: Window, property: Atom, type_: AtomEnum) -> Vec<u32> {
        let reply = self
            .conn
            .get_property(false, window, property, type_, 0, u32::MAX)
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        let Some(reply) = reply else {
            return Vec::new();
        };
        if reply.format != 32 || reply.type_ != u32::from(type_) {
            return Vec::new();
        }
        parse_cardinal32(&reply.value, self.big_endian)
    }

    fn frame_extents_of(&self, window: Window, atoms: &Atoms) -> FrameExtents {
        frame_extents(&self.property_u32(window, atoms.frame_extents, AtomEnum::CARDINAL))
    }

    fn window_flags(&self, window: Window, atoms: &Atoms) -> WindowFlags {
        let types = self.property_u32(window, atoms.window_type, AtomEnum::ATOM);
        let states = self.property_u32(window, atoms.window_state, AtomEnum::ATOM);
        WindowFlags {
            desktop: types.contains(&atoms.type_desktop),
            dock: types.contains(&atoms.type_dock),
            toolbar: types.contains(&atoms.type_toolbar),
            menu: types.contains(&atoms.type_menu),
            splash: types.contains(&atoms.type_splash),
            hidden: states.contains(&atoms.state_hidden),
        }
    }

    fn window_pid(&self, window: Window, atoms: &Atoms) -> Option<u32> {
        self.property_u32(window, atoms.pid, AtomEnum::CARDINAL)
            .first()
            .copied()
    }

    /// Rectángulo visible (marco incluido) de una ventana en coordenadas del root.
    fn window_rect(&self, window: Window, atoms: &Atoms) -> Result<RectI, String> {
        let geometry = self
            .conn
            .get_geometry(window)
            .map_err(|error| format!("X11 rechazó GetGeometry: {error}"))?
            .reply()
            .map_err(|error| format!("GetGeometry falló: {error}"))?;
        let translated = self
            .conn
            .translate_coordinates(window, self.root, 0, 0)
            .map_err(|error| format!("X11 rechazó TranslateCoordinates: {error}"))?
            .reply()
            .map_err(|error| format!("TranslateCoordinates falló: {error}"))?;
        if !translated.same_screen {
            return Err("La ventana no está en esta pantalla X11".to_string());
        }
        let left = i32::from(translated.dst_x);
        let top = i32::from(translated.dst_y);
        let client = RectI::new(
            left,
            top,
            left + i32::from(geometry.width),
            top + i32::from(geometry.height),
        );
        Ok(expand_to_frame(
            client,
            self.frame_extents_of(window, atoms),
        ))
    }

    /// Ventana bajo el cursor; `None` solo si no hay ninguna candidata.
    fn pick_window(&self) -> Result<Option<Window>, String> {
        let atoms = Atoms::intern(&self.conn)?;
        let pointer = self.pointer()?;
        let clients = self.property_u32(self.root, atoms.client_list, AtomEnum::WINDOW);
        let stacking = self.property_u32(self.root, atoms.client_list_stacking, AtomEnum::WINDOW);
        let order = client_stacking(&clients, &stacking);

        let own_pid = std::process::id();
        let mut candidates: Vec<(Window, RectI)> = Vec::new();
        for window in order {
            if self.window_pid(window, &atoms) == Some(own_pid) {
                continue;
            }
            let Some(attributes) = self
                .conn
                .get_window_attributes(window)
                .ok()
                .and_then(|cookie| cookie.reply().ok())
            else {
                continue;
            };
            if attributes.map_state != MapState::VIEWABLE {
                continue;
            }
            if !window_is_pickable(self.window_flags(window, &atoms)) {
                continue;
            }
            let Ok(rect) = self.window_rect(window, &atoms) else {
                continue;
            };
            let rect = clamp_to_root(rect, self.root_width, self.root_height);
            if !rect.is_empty() {
                candidates.push((window, rect));
            }
        }
        if let Some(window) = window_under_pointer(&candidates, pointer) {
            return Ok(Some(window));
        }

        // Fallback 1: la ventana activa que publica el gestor.
        let active = self
            .property_u32(self.root, atoms.active_window, AtomEnum::WINDOW)
            .first()
            .copied()
            .unwrap_or(0);
        if active != 0 {
            return Ok(Some(active));
        }
        // Fallback 2: el hijo del root bajo el puntero (normalmente el marco).
        let child = self
            .conn
            .query_pointer(self.root)
            .map_err(|error| format!("X11 rechazó QueryPointer: {error}"))?
            .reply()
            .map_err(|error| format!("QueryPointer falló: {error}"))?
            .child;
        Ok((child != 0).then_some(child))
    }
}

/// Modos que no son `Region`: un rectángulo y un snapshot.
pub fn capture(mode: CaptureMode) -> Result<Option<Region>, String> {
    if mode == CaptureMode::Region {
        return select_region();
    }
    let x = X11::open()?;
    let root = x.root_rect();
    let rect = match mode {
        CaptureMode::Window => {
            let Some(window) = x.pick_window()? else {
                return Err("No hay ninguna ventana bajo el cursor".to_string());
            };
            let atoms = Atoms::intern(&x.conn)?;
            x.window_rect(window, &atoms)?
        }
        CaptureMode::Monitor => {
            let monitors = x.monitor_rects();
            let pointer = x.pointer()?;
            monitor_at_or_nearest(&monitors, pointer).unwrap_or(root)
        }
        CaptureMode::Primary => primary_monitor(&x.randr_monitors()).unwrap_or(root),
        CaptureMode::Desktop => super::desktop_bounds(&x.monitor_rects()).unwrap_or(root),
        CaptureMode::Region => unreachable!("Region se atiende arriba"),
    };
    x.snapshot_rgba(rect).map(Some)
}

/// Selección interactiva de región sobre el snapshot congelado del root.
pub fn select_region() -> Result<Option<Region>, String> {
    let x = X11::open()?;
    let root = x.root_rect();
    crate::platform::capture::check_snapshot_size(root.width_u32(), root.height_u32())?;
    let original = x.get_image(root)?.data;
    let mut dimmed = original.clone();
    super::dim_x11_image(&mut dimmed, x.bits_per_pixel, x.lsb_first)?;

    let Some(selected) = run_overlay(&x, &original, &dimmed)? else {
        return Ok(None);
    };
    let rgba = x11_image_to_rgba(
        &original,
        root.width_u32(),
        root.height_u32(),
        x.bits_per_pixel,
        x.lsb_first,
        x.scanline_pad,
        selected,
    )?;
    Ok(Some(Region {
        width: selected.width_u32(),
        height: selected.height_u32(),
        rgba,
        hdr: None,
    }))
}

/// Pausa tras cada tick de rueda antes de capturar el rect (settle de la app).
const SCROLL_SETTLE: Duration = Duration::from_millis(180);
/// Cadencia total entre ticks de rueda sintéticos.
const SCROLL_STEP: Duration = Duration::from_millis(320);
/// Tope absoluto del auto-scroll por borde.
const SCROLL_MAX_DURATION: Duration = Duration::from_secs(180);

/// Bajo el overlay, en la posición del evento (el puntero ya puede haberse
/// movido). QueryTree incluye los marcos del gestor y funciona sin EWMH.
fn edge_bottom_for(x: &X11, overlay: Window, anchor: PointI) -> i32 {
    let bottom = i32::from(x.root_height);
    let Some(tree) = x.conn.query_tree(x.root).ok().and_then(|c| c.reply().ok()) else {
        return bottom;
    };
    for win in tree.children.into_iter().rev().filter(|w| *w != overlay) {
        let Some(g) = x.conn.get_geometry(win).ok().and_then(|c| c.reply().ok()) else {
            continue;
        };
        let (left, top) = (i32::from(g.x), i32::from(g.y));
        let end = top + i32::from(g.height);
        if (left..left + i32::from(g.width)).contains(&anchor.x)
            && (top..end).contains(&anchor.y)
            && x.conn
                .get_window_attributes(win)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some_and(|a| {
                    a.map_state == MapState::VIEWABLE && a.class == WindowClass::INPUT_OUTPUT
                })
        {
            return end.min(bottom);
        }
    }
    bottom
}

pub(crate) fn scroll_supported() -> bool {
    let Ok(x) = X11::open() else {
        return false;
    };
    matches!(x.conn.extension_information("XTEST"), Ok(Some(_)))
}

/// Selección en X11 nativo con auto-scroll por el borde inferior: arrastrar
/// hacia abajo y mantener el puntero en la zona del borde (o más allá)
/// hace scroll automático de la ventana bajo el puntero y cose el contenido;
/// soltar el botón termina y entrega lo cosido. Soltar antes de tocar el
/// borde devuelve la imagen fija, como select_region.
pub fn scroll_capture() -> Result<Option<Region>, String> {
    let x = X11::open()?;
    let root = x.root_rect();
    crate::platform::capture::check_snapshot_size(root.width_u32(), root.height_u32())?;
    let original = x.get_image(root)?.data;
    let mut dimmed = original.clone();
    super::dim_x11_image(&mut dimmed, x.bits_per_pixel, x.lsb_first)?;
    let outcome = run_overlay_loop(&x, &original, &dimmed, true)?;
    let rect = match outcome {
        OverlayOutcome::Cancel => return Ok(None),
        OverlayOutcome::Still(r) | OverlayOutcome::Scroll(r, ..) => r,
    };
    // El servidor puede tardar en repintar la ventana al quitar el overlay.
    let first = Region {
        width: rect.width_u32(),
        height: rect.height_u32(),
        hdr: None,
        rgba: x11_image_to_rgba(
            &original,
            root.width_u32(),
            root.height_u32(),
            x.bits_per_pixel,
            x.lsb_first,
            x.scanline_pad,
            rect,
        )?,
    };
    drop(dimmed);
    drop(original);
    if let OverlayOutcome::Scroll(_, anchor, edge_bottom, drive) = outcome {
        auto_scroll_edge(&x, rect, anchor, edge_bottom, drive, first)
    } else {
        Ok(Some(first))
    }
}

/// Bucle de auto-scroll: el overlay ya se destruyó al salir del bucle modal,
/// así que la rueda sintética cae en la ventana real bajo el puntero y
/// GetImage del rect no ve el overlay. En modo Edge sigue mientras el botón
/// primario permanezca pulsado con el puntero en la zona inferior e inyecta
/// cada tick; en modo Wheel repone el primer giro y luego observa (la rueda física del usuario ya
/// llega a la ventana) mientras el botón siga pulsado. Para al soltar, al
/// salir de la zona (Edge), al agotar ticks sin avance o por el tope temporal,
/// y siempre entrega el parcial cosido.
fn auto_scroll_edge(
    x: &X11,
    rect: RectI,
    anchor: PointI,
    edge_bottom: i32,
    drive: ScrollDrive,
    first: Region,
) -> Result<Option<Region>, String> {
    let mut stitch = FrameStitcher::live(0);

    stitch
        .push(&Frame::new(first.width, first.height, first.rgba).map_err(|e| e.to_string())?)
        .map_err(|error| error.to_string())?;
    let deadline = Instant::now() + SCROLL_MAX_DURATION;
    // El overlay consumió el primer giro; reponerlo una sola vez.
    if drive == ScrollDrive::Wheel {
        x.fake_wheel_down(x.pointer()?)?;
    }
    let mut stalled = 0u32;
    while Instant::now() < deadline {
        let (point, button_down) = x.pointer_state()?;
        let keep = match drive {
            ScrollDrive::Edge => {
                keep_edge_scrolling(rect, anchor, point, button_down, stalled, edge_bottom)
            }
            ScrollDrive::Wheel => keep_wheel_scrolling(button_down, stalled),
        };
        if keep && drive == ScrollDrive::Edge {
            x.fake_wheel_down(point)?;
        }
        // Última muestra tras soltar: incluye el último giro y la animación.
        std::thread::sleep(if !keep || drive == ScrollDrive::Edge {
            SCROLL_SETTLE
        } else {
            Duration::from_millis(32)
        });
        let Ok(frame) = x.snapshot_rgba(rect) else {
            break;
        };
        let Ok(frame) = Frame::new(frame.width, frame.height, frame.rgba) else {
            break;
        };
        match stitch.push(&frame) {
            Ok(PushOutcome::Appended { .. }) => stalled = 0,
            Ok(_) => stalled += 1,
            Err(_) => break,
        }
        if !keep {
            break;
        }
        if drive == ScrollDrive::Edge {
            std::thread::sleep(SCROLL_STEP.saturating_sub(SCROLL_SETTLE));
        }
    }
    let image = stitch.finish();
    Ok(Some(Region {
        width: image.width,
        height: image.height,
        rgba: image.rgba,
        hdr: None,
    }))
}
/// Marca de diagnóstico: no-op en X11 (la sonda QPC es de Windows).
pub fn diag_mark_external(_name: &'static str) {}

/// Libera ventana, GC, fuente y grabs pase lo que pase (también en `Err`).
struct OverlayResources<'a> {
    x: &'a X11,
    window: Window,
    gc: Gcontext,
    font: Option<Font>,
}

impl Drop for OverlayResources<'_> {
    fn drop(&mut self) {
        let conn = &self.x.conn;
        let _ = conn.ungrab_pointer(CURRENT_TIME);
        let _ = conn.ungrab_keyboard(CURRENT_TIME);
        if let Some(font) = self.font {
            let _ = conn.close_font(font);
        }
        let _ = conn.free_gc(self.gc);
        let _ = conn.destroy_window(self.window);
        let _ = conn.flush();
    }
}

/// Estado del overlay de selección: ventana, buffers nativos y selección actual.
struct Overlay<'a> {
    x: &'a X11,
    window: Window,
    gc: Gcontext,
    /// Snapshot original del root en formato nativo ZPixmap.
    original: &'a [u8],
    /// Mismo snapshot atenuado (brillo al 45 %).
    dimmed: &'a [u8],
    selection: RectI,
    anchor: Option<PointI>,
    edge_bottom: i32,
    escape: Vec<u8>,
    confirm: Vec<u8>,
}

impl Overlay<'_> {
    fn label_rect_for(&self, selection: RectI) -> RectI {
        if selection.is_empty() {
            return RectI::new(0, 0, 0, 0);
        }
        let text = format!("{}x{} px", selection.width(), selection.height());
        let width = (text.len() as u32)
            .saturating_mul(LABEL_ADVANCE)
            .saturating_add(LABEL_PAD as u32 * 2);
        label_rect(
            selection,
            u32::from(self.x.root_width),
            u32::from(self.x.root_height),
            width,
            LABEL_HEIGHT,
        )
    }

    fn dirty_rect(&self, selection: RectI) -> RectI {
        if selection.is_empty() {
            return RectI::new(0, 0, 0, 0);
        }
        union_rects(
            expand_rect(selection, BORDER),
            self.label_rect_for(selection),
        )
    }

    /// Reenvía una parte del buffer nativo a la ventana con `PutImage`.
    fn put(&self, data: &[u8], rect: RectI) -> Result<(), String> {
        if rect.is_empty() {
            return Ok(());
        }
        let sub = x11_sub_image(
            data,
            u32::from(self.x.root_width),
            u32::from(self.x.root_height),
            self.x.bits_per_pixel,
            self.x.scanline_pad,
            rect,
        )?;
        self.put_raw(&sub, rect)
    }

    fn put_raw(&self, data: &[u8], rect: RectI) -> Result<(), String> {
        let x = i16::try_from(rect.left)
            .map_err(|_| "La coordenada X no cabe en el protocolo X11".to_string())?;
        let y = i16::try_from(rect.top)
            .map_err(|_| "La coordenada Y no cabe en el protocolo X11".to_string())?;
        let width = u16::try_from(rect.width_u32())
            .map_err(|_| "El ancho no cabe en el protocolo X11".to_string())?;
        let height = u16::try_from(rect.height_u32())
            .map_err(|_| "El alto no cabe en el protocolo X11".to_string())?;
        self.x
            .conn
            .put_image(
                ImageFormat::Z_PIXMAP,
                self.window,
                self.gc,
                width,
                height,
                x,
                y,
                0,
                self.x.depth,
                data,
            )
            .map(|_| ())
            .map_err(|error| format!("X11 rechazó PutImage: {error}"))
    }

    fn fill(&self, rect: RectI, color: u32) -> Result<(), String> {
        if rect.is_empty() {
            return Ok(());
        }
        self.x
            .conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(color))
            .map_err(|error| format!("X11 rechazó ChangeGC: {error}"))?;
        let rectangle = Rectangle {
            x: i16::try_from(rect.left)
                .map_err(|_| "La coordenada X no cabe en el protocolo X11".to_string())?,
            y: i16::try_from(rect.top)
                .map_err(|_| "La coordenada Y no cabe en el protocolo X11".to_string())?,
            width: u16::try_from(rect.width_u32())
                .map_err(|_| "El ancho no cabe en el protocolo X11".to_string())?,
            height: u16::try_from(rect.height_u32())
                .map_err(|_| "El alto no cabe en el protocolo X11".to_string())?,
        };
        self.x
            .conn
            .poly_fill_rectangle(self.window, self.gc, &[rectangle])
            .map(|_| ())
            .map_err(|error| format!("X11 rechazó PolyFillRectangle: {error}"))
    }

    fn paint_selection(&self, selection: RectI) -> Result<(), String> {
        self.put(self.original, selection)?;
        for rect in outline_rects(selection, BORDER) {
            let rect = clamp_to_root(rect, self.x.root_width, self.x.root_height);
            self.fill(rect, self.x.white)?;
        }
        let label = self.label_rect_for(selection);
        if !label.is_empty() {
            self.fill(label, self.x.black)?;
            let text = format!("{}x{} px", selection.width(), selection.height());
            let text_x = i16::try_from(label.left.saturating_add(LABEL_PAD))
                .map_err(|_| "La etiqueta no cabe en el protocolo X11".to_string())?;
            let text_y = i16::try_from(label.top.saturating_add(12))
                .map_err(|_| "La etiqueta no cabe en el protocolo X11".to_string())?;
            self.x
                .conn
                .image_text8(self.window, self.gc, text_x, text_y, text.as_bytes())
                .map_err(|error| format!("X11 rechazó ImageText8: {error}"))?;
        }
        Ok(())
    }

    fn restore(&self, selection: RectI) -> Result<(), String> {
        self.put(self.dimmed, self.dirty_rect(selection))
    }

    fn replace_selection(&mut self, selection: RectI) -> Result<(), String> {
        if selection == self.selection {
            return Ok(());
        }
        let old = self.selection;
        self.selection = selection;
        if !old.is_empty() {
            self.restore(old)?;
        }
        if !self.selection.is_empty() {
            self.paint_selection(self.selection)?;
        }
        Ok(())
    }

    /// Repinta el frame completo (primer paint y `Expose`).
    fn paint_full(&self) -> Result<(), String> {
        self.put_raw(
            self.dimmed,
            RectI::new(
                0,
                0,
                i32::from(self.x.root_width),
                i32::from(self.x.root_height),
            ),
        )?;
        if !self.selection.is_empty() {
            self.paint_selection(self.selection)?;
        }
        Ok(())
    }
}

/// Sesión de overlay creada (ventana, GC, grabs): al dropearse libera todo.
struct OverlaySession<'a> {
    overlay: Overlay<'a>,
    _resources: OverlayResources<'a>,
}

/// Resultado del bucle modal del overlay.
enum OverlayOutcome {
    Cancel,
    Still(RectI),
    Scroll(RectI, PointI, i32, ScrollDrive),
}

/// Crea el overlay, lo pinta, lo mapea y toma los grabs (setup común).
fn open_overlay<'a>(
    x: &'a X11,
    original: &'a [u8],
    dimmed: &'a [u8],
) -> Result<OverlaySession<'a>, String> {
    let conn = &x.conn;
    let window: Window = conn
        .generate_id()
        .map_err(|error| format!("X11 no asignó id de ventana: {error}"))?;
    conn.create_window(
        COPY_DEPTH_FROM_PARENT,
        window,
        x.root,
        0,
        0,
        x.root_width,
        x.root_height,
        0,
        WindowClass::INPUT_OUTPUT,
        x11rb::COPY_FROM_PARENT,
        &CreateWindowAux::new()
            .background_pixel(x.black)
            .override_redirect(1u32)
            .event_mask(
                EventMask::EXPOSURE
                    | EventMask::KEY_PRESS
                    | EventMask::BUTTON_PRESS
                    | EventMask::BUTTON_RELEASE
                    | EventMask::POINTER_MOTION
                    | EventMask::BUTTON1_MOTION,
            ),
    )
    .map_err(|error| format!("X11 rechazó CreateWindow: {error}"))?
    .check()
    .map_err(|error| format!("CreateWindow falló: {error}"))?;

    let gc: Gcontext = conn
        .generate_id()
        .map_err(|error| format!("X11 no asignó id de GC: {error}"))?;
    conn.create_gc(
        gc,
        window,
        &CreateGCAux::new().foreground(x.white).background(x.black),
    )
    .map_err(|error| format!("X11 rechazó CreateGC: {error}"))?
    .check()
    .map_err(|error| format!("CreateGC falló: {error}"))?;

    let font: Option<Font> = conn.generate_id().ok().and_then(|font| {
        conn.open_font(font, b"fixed").ok()?.check().ok()?;
        Some(font)
    });
    if let Some(font) = font {
        let _ = conn.change_gc(gc, &ChangeGCAux::new().font(font));
    }

    let resources = OverlayResources {
        x,
        window,
        gc,
        font,
    };

    let overlay = Overlay {
        x,
        window,
        gc,
        original,
        dimmed,
        selection: RectI::new(0, 0, 0, 0),
        anchor: None,
        edge_bottom: i32::from(x.root_height),
        escape: x.keycodes(&[KEYSYM_ESCAPE]),
        confirm: x.keycodes(&[KEYSYM_RETURN]),
    };
    // Pintar antes de mapear: el primer frame ya es el escritorio atenuado.
    overlay.paint_full()?;
    conn.map_window(window)
        .map_err(|error| format!("X11 rechazó MapWindow: {error}"))?
        .check()
        .map_err(|error| format!("MapWindow falló: {error}"))?;
    let _ = conn.set_input_focus(InputFocus::POINTER_ROOT, window, CURRENT_TIME);
    // Grabs best effort: la ventana cubre el root y tiene el foco de entrada,
    // así que los eventos llegan aunque el grab falle. El timeout es la red.
    let _ = conn.grab_keyboard(true, window, CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC);
    let _ = conn.grab_pointer(
        true,
        window,
        EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION,
        GrabMode::ASYNC,
        GrabMode::ASYNC,
        NONE,
        NONE,
        CURRENT_TIME,
    );
    Ok(OverlaySession {
        overlay,
        _resources: resources,
    })
}

/// Bucle modal de selección para capturas fijas: soltar confirma, Escape cancela.
fn run_overlay(x: &X11, original: &[u8], dimmed: &[u8]) -> Result<Option<RectI>, String> {
    match run_overlay_loop(x, original, dimmed, false)? {
        OverlayOutcome::Cancel => Ok(None),
        OverlayOutcome::Still(rect) | OverlayOutcome::Scroll(rect, _, _, _) => Ok(Some(rect)),
    }
}

/// Bucle modal del overlay. Con edge_scroll, mantener el arrastre hacia
/// abajo en la zona inferior devuelve Scroll sin esperar a soltar.
fn run_overlay_loop(
    x: &X11,
    original: &[u8],
    dimmed: &[u8],
    edge_scroll: bool,
) -> Result<OverlayOutcome, String> {
    let mut session = open_overlay(x, original, dimmed)?;
    let window = session.overlay.window;
    let deadline = Instant::now() + OVERLAY_TIMEOUT;
    loop {
        let Some(event) = x.poll_event(deadline)? else {
            return Err("La selección de región expiró sin respuesta del usuario".to_string());
        };
        match event {
            Event::Expose(event) if event.window == window && event.count == 0 => {
                session.overlay.paint_full()?;
            }
            Event::ButtonPress(event) if event.detail == 1 => {
                let point = PointI::new(i32::from(event.root_x), i32::from(event.root_y));
                session.overlay.anchor = Some(point);
                if edge_scroll {
                    session.overlay.edge_bottom = edge_bottom_for(x, window, point);
                }
                session.overlay.replace_selection(RectI::new(0, 0, 0, 0))?;
            }
            Event::ButtonPress(event)
                if edge_scroll
                    && event.detail == 5
                    && session.overlay.anchor.is_some()
                    && !session.overlay.selection.is_empty() =>
            {
                if let Some(anchor) = session.overlay.anchor {
                    return Ok(OverlayOutcome::Scroll(
                        session.overlay.selection,
                        anchor,
                        session.overlay.edge_bottom,
                        ScrollDrive::Wheel,
                    ));
                }
            }
            Event::MotionNotify(event) => {
                if let Some(anchor) = session.overlay.anchor {
                    let point = PointI::new(i32::from(event.root_x), i32::from(event.root_y));
                    let selection =
                        clamp_to_root(normalize_rect(anchor, point), x.root_width, x.root_height);
                    session.overlay.replace_selection(selection)?;
                    if edge_scroll
                        && bottom_edge_active(selection, anchor, point, session.overlay.edge_bottom)
                    {
                        return Ok(OverlayOutcome::Scroll(
                            selection,
                            anchor,
                            session.overlay.edge_bottom,
                            ScrollDrive::Edge,
                        ));
                    }
                }
            }
            Event::ButtonRelease(event)
                if event.detail == 1 && session.overlay.anchor.is_some() =>
            {
                session.overlay.anchor = None;
                return Ok(if session.overlay.selection.is_empty() {
                    OverlayOutcome::Cancel
                } else {
                    OverlayOutcome::Still(session.overlay.selection)
                });
            }
            Event::KeyPress(event) => {
                if session.overlay.escape.contains(&event.detail) {
                    return Ok(OverlayOutcome::Cancel);
                }
                if session.overlay.confirm.contains(&event.detail)
                    && !session.overlay.selection.is_empty()
                {
                    return Ok(OverlayOutcome::Still(session.overlay.selection));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod scroll_edge_tests {
    use super::*;
    use x11rb::protocol::xproto::{
        ChangeGCAux, ConnectionExt as _, CreateGCAux, CreateWindowAux, EventMask, Gcontext,
        Rectangle, Window, WindowClass,
    };
    use x11rb::protocol::xtest::ConnectionExt as _;
    use x11rb::rust_connection::RustConnection;
    use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};

    fn paint(conn: &RustConnection, gc: Gcontext, win: Window, offset: i32) {
        let rect = |x: i32, y: i32, w: i32, h: i32| Rectangle {
            x: x as i16,
            y: y as i16,
            width: w as u16,
            height: h as u16,
        };
        // Filas únicas: una textura periódica no permite inferir el avance.
        for y in 0..300 {
            let value = ((offset + y) as u32).wrapping_mul(0x9e3779) & 0xffffff;
            conn.change_gc(gc, &ChangeGCAux::new().foreground(value))
                .unwrap();
            conn.poly_fill_rectangle(win, gc, &[rect(0, y, 400, 1)])
                .unwrap();
        }
        conn.flush().unwrap();
    }

    fn fake(conn: &RustConnection, root: Window, type_: u8, detail: u8, x: i16, y: i16) {
        conn.xtest_fake_input(type_, detail, 0, root, x, y, 0)
            .unwrap()
            .check()
            .unwrap();
        conn.flush().unwrap();
    }

    #[test]
    #[ignore = "sonda con servidor X real: ejecutar bajo Xvfb (ver docs/scroll-manual.md)"]
    fn edge_drag_auto_scrolls_and_stitches() {
        let (conn, screen_no) = x11rb::connect(None).expect("sin servidor X11");
        let setup = conn.setup();
        let (root, root_w, root_h, black, white) = {
            let screen = &setup.roots[screen_no];
            (
                screen.root,
                screen.width_in_pixels,
                screen.height_in_pixels,
                screen.black_pixel,
                screen.white_pixel,
            )
        };
        assert!(
            root_w >= 700 && root_h >= 500,
            "root demasiado pequeño: {root_w}x{root_h}"
        );
        // Ventana-app de prueba: filas únicas; cada tick de rueda
        // (botón 5) desplaza el contenido 40 px, como una app real.
        let win: Window = conn.generate_id().expect("id de ventana");
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            win,
            root,
            100,
            50,
            400,
            300,
            0,
            WindowClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new()
                .background_pixel(white)
                .event_mask(EventMask::BUTTON_PRESS),
        )
        .expect("CreateWindow")
        .check()
        .expect("CreateWindow");
        let gc: Gcontext = conn.generate_id().expect("id de gc");
        conn.create_gc(
            gc,
            win,
            &CreateGCAux::new().foreground(black).background(white),
        )
        .expect("CreateGC")
        .check()
        .expect("CreateGC");
        conn.map_window(win)
            .expect("MapWindow")
            .check()
            .expect("MapWindow");
        let mut offset = 0;
        paint(&conn, gc, win, offset);
        let handle = std::thread::spawn(scroll_capture);
        std::thread::sleep(Duration::from_millis(600));
        // Arrastre del usuario: ancla (200,120) y barrido hasta el borde
        // inferior (400,330); la selección resultante mide 200x210.
        conn.warp_pointer(root, root, 0, 0, 0, 0, 200, 120)
            .unwrap()
            .check()
            .unwrap();
        fake(&conn, root, BUTTON_PRESS_EVENT, 1, 200, 120);
        conn.warp_pointer(root, root, 0, 0, 0, 0, 400, 330)
            .unwrap()
            .check()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut released = false;
        while Instant::now() < deadline {
            if !released && offset >= 160 {
                fake(&conn, root, BUTTON_RELEASE_EVENT, 1, 400, 330);
                released = true;
            }
            match conn.poll_for_event() {
                Ok(Some(Event::ButtonPress(event))) if event.event == win && event.detail == 5 => {
                    offset += 40;
                    paint(&conn, gc, win, offset);
                }
                Ok(Some(_)) => {}
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(error) => panic!("poll_for_event: {error}"),
            }
            if released && handle.is_finished() {
                break;
            }
        }
        assert!(
            handle.is_finished(),
            "la captura no terminó (avance: {offset})"
        );
        let result = handle
            .join()
            .expect("hilo de captura")
            .expect("scroll_capture falló");
        let region = result.expect("sin región");
        assert_eq!(region.width, 200);
        assert_eq!(region.height, 210 + offset as u32);
        println!(
            "edge_drag: 200x{} (offset simulado {offset})",
            region.height
        );
    }

    #[test]
    #[ignore = "sonda con servidor X real: ejecutar bajo Xvfb (ver docs/scroll-manual.md)"]
    fn wheel_during_drag_scrolls_and_stitches() {
        let (conn, screen_no) = x11rb::connect(None).expect("sin servidor X11");
        let setup = conn.setup();
        let (root, root_w, root_h, black, white) = {
            let screen = &setup.roots[screen_no];
            (
                screen.root,
                screen.width_in_pixels,
                screen.height_in_pixels,
                screen.black_pixel,
                screen.white_pixel,
            )
        };
        assert!(
            root_w >= 700 && root_h >= 500,
            "root demasiado pequeño: {root_w}x{root_h}"
        );
        let win: Window = conn.generate_id().expect("id de ventana");
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            win,
            root,
            100,
            50,
            400,
            300,
            0,
            WindowClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new()
                .background_pixel(white)
                .event_mask(EventMask::BUTTON_PRESS),
        )
        .expect("CreateWindow")
        .check()
        .expect("CreateWindow");
        let gc: Gcontext = conn.generate_id().expect("id de gc");
        conn.create_gc(
            gc,
            win,
            &CreateGCAux::new().foreground(black).background(white),
        )
        .expect("CreateGC")
        .check()
        .expect("CreateGC");
        conn.map_window(win)
            .expect("MapWindow")
            .check()
            .expect("MapWindow");
        let mut offset = 0;
        paint(&conn, gc, win, offset);
        let handle = std::thread::spawn(scroll_capture);
        std::thread::sleep(Duration::from_millis(600));
        // Arrastre sin llegar al fondo de la ventana (350): ancla (200,120)
        // a (350,250), selección de 150x130. Ahí la rueda (botón 5) debe
        // entrar en modo Wheel sin trigger por borde.
        conn.warp_pointer(root, root, 0, 0, 0, 0, 200, 120)
            .unwrap()
            .check()
            .unwrap();
        fake(&conn, root, BUTTON_PRESS_EVENT, 1, 200, 120);
        conn.warp_pointer(root, root, 0, 0, 0, 0, 350, 250)
            .unwrap()
            .check()
            .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut last_tick = Instant::now() - Duration::from_secs(1);
        let mut released = false;
        while Instant::now() < deadline {
            if !released && offset >= 160 {
                fake(&conn, root, BUTTON_RELEASE_EVENT, 1, 350, 250);
                released = true;
            } else if !released && last_tick.elapsed() >= Duration::from_millis(300) {
                fake(&conn, root, BUTTON_PRESS_EVENT, 5, 350, 250);
                fake(&conn, root, BUTTON_RELEASE_EVENT, 5, 350, 250);
                last_tick = Instant::now();
            }
            match conn.poll_for_event() {
                Ok(Some(Event::ButtonPress(event))) if event.event == win && event.detail == 5 => {
                    offset += 40;
                    paint(&conn, gc, win, offset);
                }
                Ok(Some(_)) => {}
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(error) => panic!("poll_for_event: {error}"),
            }
            if released && handle.is_finished() {
                break;
            }
        }
        assert!(
            handle.is_finished(),
            "la captura no terminó (avance: {offset})"
        );
        let result = handle
            .join()
            .expect("hilo de captura")
            .expect("scroll_capture falló");
        let region = result.expect("sin región");
        assert_eq!(region.width, 150);
        assert_eq!(region.height, 130 + offset as u32);
        println!(
            "wheel_drag: 150x{} (offset simulado {offset})",
            region.height
        );
    }
}
