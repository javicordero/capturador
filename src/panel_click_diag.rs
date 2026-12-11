//! Diagnóstico instrumentado del clic en la X del panel flotante (worker X-01).
//!
//! Este módulo no arregla la visibilidad del panel: mide. Responde, con evidencia, a las
//! preguntas que tres informes dejaron abiertas:
//!
//! 1. ¿Llega el clic a la ventana? (`WM_LBUTTONDOWN`/`WM_LBUTTONUP` y, si no llegan, el
//!    `WM_NCLBUTTONDOWN` que delata que Windows convirtió el clic en un arrastre de ventana).
//! 2. ¿Se lo come la zona de arrastre (`window_drag()` en la cabecera)? Se registran la
//!    respuesta de `WM_NCHITTEST`, el rectángulo previsto de la X y el de la zona de arrastre.
//! 3. ¿Hay desajuste lógico/físico por DPI? Cada punto se anota en píxeles físicos, con el
//!    DPI de la ventana y su equivalente en puntos, más `WM_DPICHANGED`.
//! 4. ¿`WS_EX_NOACTIVATE`/`WS_EX_TRANSPARENT` impiden recibir el clic? Se anota el `exstyle`
//!    al arrancar y en cada cambio de visibilidad, y la respuesta de `WM_MOUSEACTIVATE`.
//! 5. ¿Algo vuelve a mostrar la ventana tras ocultarla? Se anotan `WM_SHOWWINDOW` y
//!    `WM_WINDOWPOSCHANGED` (con `SWP_SHOWWINDOW`/`SWP_HIDEWINDOW`), que Windows envía a
//!    quien la muestra u oculta, junto a las marcas que el hub escribe con [`log_visibility`].
//!
//! # Activación (opt-in, coste cero si no se activa)
//!
//! Nada se instala ni se escribe salvo que exista la variable de entorno:
//!
//! - `CAPTURADOR_CLICK_DIAG=1` (o `compact`): modo compacto. Anota cada clic, cada transición
//!   de región del puntero (X / arrastre / cliente), la visibilidad y los cambios de foco.
//! - `CAPTURADOR_CLICK_DIAG=2` (o `all`): además, **todos** los `WM_NCHITTEST`, sin deduplicar.
//! - `CAPTURADOR_CLICK_DIAG_FILE=<ruta>`: fichero de salida. Por defecto
//!   `%TEMP%\capturador-click-diag-<pid>.log`. Se abre en modo *append*.
//!
//! Con la variable ausente o `0`/`off`/`false`, [`start`] sale sin tocar nada y el resto de
//! funciones comprueban un `AtomicBool` antes de hacer cualquier trabajo (una carga atómica).
//! No se crean hilos ni temporizadores: la subclase de ventana corre en el hilo de UI que ya
//! posee el `HWND`, y cada línea se escribe y se descarga al momento para que el log sobreviva
//! a un cierre por bandeja.
//!
//! # Cableado que debe hacer el hub (no lo hace este módulo)
//!
//! ```ignore
//! // main.rs, entre panel_frame y panel_theme
//! #[cfg(windows)]
//! mod panel_click_diag;
//!
//! // ui.rs, en WindowSpec::from_app("panel", ...).on_created(...)
//! crate::panel_click_diag::start(&window);
//!
//! // ui.rs, State::hide_panel()
//! crate::panel_click_diag::log_visibility(false, "hide_panel");
//! if let Some(handle) = &self.handle { handle.hide(); }
//! crate::panel_click_diag::log_visibility(false, "hide_panel requested");
//!
//! // ui.rs, State::show_panel()
//! self.place_panel();
//! crate::panel_click_diag::log_visibility(true, "show_panel");
//! if let Some(handle) = &self.handle { handle.open(); }
//! ```
//!
//! Opcional, para registrar el instante en que la X ejecuta su acción (prueba de que el clic
//! llegó a la lógica y no solo a la ventana): [`note`] llamada desde `hide_panel`.
//!
//! # Límite conocido de la cadena de subclases
//!
//! Rune instala su propia subclase `WM_NCHITTEST` (`DragRegions`) de forma perezosa en el
//! primer frame con regiones `.window_drag()`, es decir, **después** de `on_created`. Las
//! subclases encadenadas se llaman de la última instalada a la primera, así que si la nuestra
//! se instala antes, solo ve la respuesta de winit (`HTCLIENT`) y no la final de Rune
//! (`HTCAPTION`). Para ver la respuesta final, el hub puede llamar a [`refresh`] una vez tras
//! el primer frame (por ejemplo en el primer `hide_panel`/`show_panel`, o desde un `poll`).
//! Esto no afecta a la evidencia decisiva: si la zona de arrastre se comiera el clic, Windows
//! enviaría `WM_NCLBUTTONDOWN` y `WM_ENTERSIZEMOVE`, y **no** `WM_LBUTTONDOWN`; las tres cosas
//! se anotan siempre.
//!
//! El módulo escribe solo en su propio fichero: no toca el registro, ni preferencias, ni
//! entrada del usuario.

#![allow(unsafe_code)]
#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "diagnóstico opcional: API completa para el registro; el binario usa una parte"
    )
)]
use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};

/// Variable que activa el diagnóstico (`1`/`compact` o `2`/`all`).
pub const FLAG_ENV: &str = "CAPTURADOR_CLICK_DIAG";
/// Variable con la ruta del fichero de salida (opcional).
pub const FILE_ENV: &str = "CAPTURADOR_CLICK_DIAG_FILE";

/// Identificador de la subclase; arbitrario y estable ("CAPX").
#[cfg(windows)]
const SUBCLASS_ID: usize = 0x4341_5058;

// Geometría de la tarjeta de `panel_view.rs` (escala 1.0 = puntos lógicos). Se repite aquí
// solo para *predecir* los rectángulos; el hub puede sustituirlos con `set_targets` si mide.
// Desde WIN-01 la raíz `panel-root` es opaca y ocupa todo el cliente: el contenido empieza en
// el origen (0, 0) de la ventana, sin margen exterior ni `OUTER_PAD`. Estas constantes son
// privadas en `panel_view.rs`, por eso no se pueden importar; si allí cambian, hay que
// ajustarlas aquí (las pruebas de layout de este módulo lo detectan).
const CARD_PAD: f32 = 12.0; // relleno de la tarjeta
const ICON_BUTTON: f32 = 26.0; // tamaño de un `icon_button`
const HEADER_H: f32 = 26.0; // alto de la fila de cabecera
const MARK: f32 = 16.0; // pastilla de marca antes del título
const TITLE_GAP: f32 = 7.0; // hueco de la fila entre marca y título
const TITLE_WIDTH: f32 = 68.7; // anchura medida del texto "Capturador" a 12,5 pt/650
const TITLE_HEIGHT: f32 = 15.625; // alto de línea (12,5 pt x 1,25) del título

static ACTIVE: AtomicBool = AtomicBool::new(false);
static SLOT: OnceLock<Mutex<Option<Diag>>> = OnceLock::new();

fn slot() -> &'static Mutex<Option<Diag>> {
    SLOT.get_or_init(|| Mutex::new(None))
}

/// `true` si [`start`] abrió el fichero y el diagnóstico está registrando.
#[inline]
pub fn is_active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// Valor de `CAPTURADOR_CLICK_DIAG`: `None` desactivado, `Some(false)` compacto,
/// `Some(true)` verboso.
fn verbosity() -> Option<bool> {
    let value = std::env::var(FLAG_ENV).ok()?;
    verbosity_of(&value)
}

fn verbosity_of(value: &str) -> Option<bool> {
    let value = value.trim();
    if value.is_empty()
        || value == "0"
        || value.eq_ignore_ascii_case("off")
        || value.eq_ignore_ascii_case("false")
        || value.eq_ignore_ascii_case("no")
    {
        return None;
    }
    Some(!matches!(
        value.to_ascii_lowercase().as_str(),
        "1" | "compact" | "basic"
    ))
}

fn log_path() -> PathBuf {
    match std::env::var(FILE_ENV) {
        Ok(path) if !path.trim().is_empty() => PathBuf::from(path),
        _ => std::env::temp_dir().join(format!("capturador-click-diag-{}.log", std::process::id())),
    }
}

fn wall_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis())
}

struct Diag {
    file: File,
    start: Instant,
    wall_start_ms: u128,
    verbose: bool,
    hwnd: isize,
    /// DPI al arrancar, para detectar cambios.
    dpi_start: u32,
    /// Tamaño de cliente en puntos lógicos al arrancar.
    size_pt: (f32, f32),
    /// Rectángulos en puntos lógicos de ventana `[x0, y0, x1, y1]`.
    x_rect: [f32; 4],
    drag_rect: [f32; 4],
    /// `true` si vienen de la predicción de layout y no de `set_targets`.
    /// Última región anotada, para no repetir transiciones.
    last_region: Option<&'static str>,
    /// Última visibilidad anotada, para marcar transiciones.
    last_visible: Option<bool>,
}

impl Diag {
    fn line(&mut self, body: &str) {
        let elapsed = self.start.elapsed().as_secs_f64() * 1000.0;
        let _ = writeln!(self.file, "[{elapsed:>10.3} ms] {body}");
        // Descarga inmediata: el panel puede ocultarse y el proceso cerrarse sin más aviso.
        let _ = self.file.flush();
    }

    fn dpi(&self) -> u32 {
        #[cfg(windows)]
        {
            let hwnd = self.hwnd as windows_sys::Win32::Foundation::HWND;
            if self.hwnd != 0
                && unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd) } != 0
            {
                let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd) };
                if dpi != 0 {
                    return dpi;
                }
            }
        }
        self.dpi_start.max(96)
    }

    fn scale(&self) -> f32 {
        self.dpi() as f32 / 96.0
    }

    /// Punto físico de cliente → texto `phys/dpi/scale/pt` y región.
    fn point(&self, physical: (i32, i32)) -> String {
        let scale = self.scale();
        let (lx, ly) = (physical.0 as f32 / scale, physical.1 as f32 / scale);
        format!(
            "phys=({},{}) dpi={} scale={scale:.3} pt=({lx:.2},{ly:.2}) region={}",
            physical.0,
            physical.1,
            self.dpi(),
            self.region(lx, ly)
        )
    }

    fn region(&self, x: f32, y: f32) -> &'static str {
        if inside(self.x_rect, x, y) {
            "X"
        } else if inside(self.drag_rect, x, y) {
            "drag"
        } else if x >= 0.0 && y >= 0.0 && x < self.size_pt.0 && y < self.size_pt.1 {
            "client"
        } else {
            "outside"
        }
    }

    /// Estado nativo de la ventana, para marcar transiciones de visibilidad.
    fn state_fields(&self) -> String {
        #[cfg(windows)]
        {
            use windows_sys::Win32::{
                Foundation::{HWND, RECT},
                UI::WindowsAndMessaging::{
                    GWL_EXSTYLE, GetClientRect, GetForegroundWindow, GetWindowLongPtrW,
                    GetWindowRect, IsIconic, IsWindow, IsWindowVisible,
                },
            };
            let hwnd: HWND = self.hwnd as HWND;
            if self.hwnd != 0 && unsafe { IsWindow(hwnd) } != 0 {
                let visible = unsafe { IsWindowVisible(hwnd) } != 0;
                let iconic = unsafe { IsIconic(hwnd) } != 0;
                let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
                let focused = unsafe { GetForegroundWindow() } == hwnd;
                let mut client = RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                let _ = unsafe { GetClientRect(hwnd, &mut client) };
                let mut outer = client;
                let _ = unsafe { GetWindowRect(hwnd, &mut outer) };
                return format!(
                    "visible={} iconic={} fg_self={} dpi={} client={}x{} outer=({},{} {}x{}) exstyle=0x{:08X} [{}]",
                    u8::from(visible),
                    u8::from(iconic),
                    u8::from(focused),
                    self.dpi(),
                    client.right - client.left,
                    client.bottom - client.top,
                    outer.left,
                    outer.top,
                    outer.right - outer.left,
                    outer.bottom - outer.top,
                    ex,
                    decode_exstyle(ex)
                );
            }
            "window=gone".to_string()
        }
        #[cfg(not(windows))]
        {
            "window=unsupported".to_string()
        }
    }
}

fn inside(rect: [f32; 4], x: f32, y: f32) -> bool {
    x >= rect[0] && y >= rect[1] && x < rect[2] && y < rect[3]
}

/// Rectángulo previsto de la X (último `icon_button` de la cabecera), en puntos lógicos
/// `[x0, y0, x1, y1]` para una ventana de `width_pt` puntos. La raíz ocupa el cliente entero,
/// así que el contenido arranca en (0, 0): solo cuenta el relleno de la tarjeta, no un inset
/// fijo de ventana.
pub fn predicted_x_rect(width_pt: f32) -> [f32; 4] {
    let right = width_pt - CARD_PAD;
    let top = header_start_y() + (HEADER_H - ICON_BUTTON) * 0.5;
    [right - ICON_BUTTON, top, right, top + ICON_BUTTON]
}

/// Origen vertical del contenido de la tarjeta respecto al cliente: la raíz no tiene padding
/// exterior, así que la cabecera arranca en `CARD_PAD` (origen 0 + relleno). Debe coincidir
/// con el `header_bottom = CARD_PAD + HEADER_HEIGHT` que usa `panel_view.rs`.
const fn header_start_y() -> f32 {
    CARD_PAD
}

/// Rectángulo previsto de la zona de arrastre (`window_drag()` sobre el título), en puntos
/// lógicos `[x0, y0, x1, y1]`. La anchura del texto depende de la fuente: es una estimación
/// que la prueba de layout de este módulo corrige al registrarlo.
pub fn predicted_drag_rect(width_pt: f32) -> [f32; 4] {
    let left = header_start_y() + MARK + TITLE_GAP;
    let top = header_start_y() + (HEADER_H - TITLE_HEIGHT) * 0.5;
    [
        left,
        top,
        (left + TITLE_WIDTH).min(width_pt),
        top + TITLE_HEIGHT,
    ]
}

/// Predicción de los rectángulos para una ventana de `width_pt` puntos.
pub fn predicted_targets(width_pt: f32) -> ([f32; 4], [f32; 4]) {
    (predicted_x_rect(width_pt), predicted_drag_rect(width_pt))
}

fn with_diag<R>(f: impl FnOnce(&mut Diag) -> R) -> Option<R> {
    if !ACTIVE.load(Ordering::Relaxed) {
        return None;
    }
    let mut guard = slot().lock().ok()?;
    let diag = guard.as_mut()?;
    Some(f(diag))
}

fn emit(body: impl FnOnce(&mut Diag) -> String) {
    let _ = with_diag(|diag| {
        let line = body(&mut *diag);
        diag.line(&line);
    });
}

/// Activa el diagnóstico sobre la ventana del panel. Sin `CAPTURADOR_CLICK_DIAG`, no hace nada:
/// ni consulta el `HWND`, ni abre fichero, ni instala subclase.
///
/// Llamarlo una vez desde `WindowSpec::on_created` del panel. Llamadas posteriores no hacen nada.
pub fn start(window: &rune::WindowHandle) {
    if is_active() {
        return;
    }
    let Some(verbose) = verbosity() else { return };
    let Some(hwnd) = raw_hwnd(window) else {
        eprintln!("panel_click_diag: la ventana no expone HWND de Win32; no se activa");
        return;
    };
    let path = log_path();
    let file = match OpenOptions::new().create(true).append(true).open(&path) {
        Ok(file) => file,
        Err(error) => {
            eprintln!(
                "panel_click_diag: no se pudo abrir {}: {error}",
                path.display()
            );
            return;
        }
    };
    let (size_pt, dpi_start) = client_size_pt(hwnd);
    let mut diag = Diag {
        file,
        start: Instant::now(),
        wall_start_ms: wall_ms(),
        verbose,
        hwnd,
        dpi_start,
        size_pt,
        x_rect: predicted_x_rect(size_pt.0),
        drag_rect: predicted_drag_rect(size_pt.0),
        last_region: None,
        last_visible: None,
    };
    diag.line(&format!(
        "=== Capturador clic del panel: diagnóstico X-01 (pid {}) ===",
        std::process::id()
    ));
    diag.line(&format!(
        "file={} verbose={} t0_wall_ms={}",
        path.display(),
        u8::from(verbose),
        diag.wall_start_ms
    ));
    diag.line(&format!(
        "modo={}",
        if verbose {
            "verboso: todos los WM_NCHITTEST"
        } else {
            "compacto: clics, transiciones de región y visibilidad"
        }
    ));
    let state = diag.state_fields();
    diag.line(&format!(
        "window=0x{:X} {} client_pt={:.1}x{:.1}",
        hwnd, state, size_pt.0, size_pt.1
    ));
    diag.line(&format!(
        "targets(predichos, puntos de ventana) X={:?} drag={:?}",
        diag.x_rect, diag.drag_rect
    ));
    diag.line(
        "nota: 'targets' son la predicción del layout de panel_view.rs; el hub puede llamar \
         set_targets con rectángulos medidos",
    );
    diag.line(
        "nota: si la subclase se instaló antes que la de Rune (DragRegions), 'chain' es la \
         respuesta de winit; 'predicted' es la que debería dar Rune. refresh(window) tras el \
         primer frame pone la subclase al frente",
    );
    diag.line("---");

    let mut guard = match slot().lock() {
        Ok(guard) => guard,
        Err(_) => return,
    };
    *guard = Some(diag);
    drop(guard);
    ACTIVE.store(true, Ordering::Release);
    #[cfg(windows)]
    install(hwnd);
}

/// Anota una petición o un resultado de visibilidad con su motivo, más el estado nativo real.
/// Llamar antes y después de `handle.hide()`/`handle.open()` distingue "se pidió" de "ocurrió".
pub fn log_visibility(visible: bool, reason: &str) {
    emit(|diag| {
        let transition = match diag.last_visible {
            None => "first",
            Some(previous) if previous == visible => "same",
            Some(_) => "CHANGED",
        };
        diag.last_visible = Some(visible);
        format!(
            "VIS want={} reason={reason:?} transition={transition} want_at_ms={} {}",
            if visible { "show" } else { "hide" },
            wall_ms(),
            diag.state_fields()
        )
    });
}

/// Marca libre para delimitar acciones en el log (p. ej. "X handler reached").
pub fn note(reason: &str) {
    emit(|diag| format!("NOTE {reason:?} {}", diag.state_fields()));
}

fn client_size_pt(hwnd: isize) -> ((f32, f32), u32) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{
            Foundation::{HWND, RECT},
            UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::GetClientRect},
        };
        let raw: HWND = hwnd as HWND;
        let dpi = unsafe { GetDpiForWindow(raw) };
        let dpi = if dpi == 0 { 96 } else { dpi };
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let ok = unsafe { GetClientRect(raw, &mut rect) };
        if ok == 0 {
            // Sin rectángulo real, la geometría que usa la ventana del panel.
            return (crate::ui::PANEL_SIZE, dpi);
        }
        let scale = dpi as f32 / 96.0;
        (
            (
                (rect.right - rect.left) as f32 / scale,
                (rect.bottom - rect.top) as f32 / scale,
            ),
            dpi,
        )
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        (crate::ui::PANEL_SIZE, 96)
    }
}

#[cfg(windows)]
fn decode_exstyle(ex: isize) -> &'static str {
    let ex = ex as u32;
    let noactivate = ex & 0x0800_0000 != 0; // WS_EX_NOACTIVATE
    let toolwindow = ex & 0x0000_0080 != 0; // WS_EX_TOOLWINDOW
    let transparent = ex & 0x0000_0020 != 0; // WS_EX_TRANSPARENT
    let layered = ex & 0x0008_0000 != 0; // WS_EX_LAYERED
    let topmost = ex & 0x0000_0008 != 0; // WS_EX_TOPMOST
    let appwindow = ex & 0x0004_0000 != 0; // WS_EX_APPWINDOW
    match (
        noactivate,
        toolwindow,
        transparent,
        layered,
        topmost,
        appwindow,
    ) {
        (true, true, false, false, true, false) => "NOACTIVATE,TOOLWINDOW,TOPMOST",
        (false, false, false, false, true, false) => "TOPMOST",
        (true, true, false, false, true, true) => "NOACTIVATE,TOOLWINDOW,TOPMOST,APPWINDOW",
        _ => {
            if transparent {
                "TRANSPARENT(ver exstyle)"
            } else if noactivate {
                "NOACTIVATE(ver exstyle)"
            } else if layered {
                "LAYERED(ver exstyle)"
            } else {
                "ver exstyle"
            }
        }
    }
}

#[cfg(not(windows))]
fn decode_exstyle(_ex: isize) -> &'static str {
    "unsupported"
}

fn ht_name(code: i32) -> &'static str {
    match code {
        0 => "HTNOWHERE",
        1 => "HTCLIENT",
        2 => "HTCAPTION",
        -1 => "HTTRANSPARENT",
        10 => "HTLEFT",
        11 => "HTRIGHT",
        12 => "HTTOP",
        13 => "HTTOPLEFT",
        14 => "HTTOPRIGHT",
        15 => "HTBOTTOM",
        16 => "HTBOTTOMLEFT",
        17 => "HTBOTTOMRIGHT",
        20 => "HTCLOSE",
        _ => "HT?",
    }
}

fn raw_hwnd(window: &rune::WindowHandle) -> Option<isize> {
    window
        .with_raw_handle(|raw| match raw.as_raw() {
            rune::raw_window_handle::RawWindowHandle::Win32(win32) => {
                Some(win32.hwnd.get() as isize)
            }
            _ => None,
        })
        .ok()
        .flatten()
}

#[cfg(windows)]
fn install(hwnd: isize) {
    use windows_sys::Win32::{Foundation::HWND, UI::Shell::SetWindowSubclass};
    let raw: HWND = hwnd as HWND;
    // SAFETY: HWND vivo prestado por `start` en el hilo de UI; la subclase se retira en
    // WM_NCDESTROY y no guarda datos de referencia.
    let installed = unsafe { SetWindowSubclass(raw, Some(subclass), SUBCLASS_ID, 0) };
    emit(|_| format!("subclass installed={installed} id=0x{SUBCLASS_ID:X}"));
}

#[cfg(windows)]
unsafe extern "system" fn subclass(
    hwnd: windows_sys::Win32::Foundation::HWND,
    message: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
    _id: usize,
    _data: usize,
) -> windows_sys::Win32::Foundation::LRESULT {
    // SAFETY: se reenvía el mensaje tal cual a la cadena; nunca se altera la respuesta.
    let result =
        unsafe { windows_sys::Win32::UI::Shell::DefSubclassProc(hwnd, message, wparam, lparam) };
    if is_active() {
        observe(hwnd, message, wparam, lparam, result);
    }
    if message == windows_sys::Win32::UI::WindowsAndMessaging::WM_NCDESTROY {
        // SAFETY: la ventana muere; se retira esta subclase.
        unsafe {
            windows_sys::Win32::UI::Shell::RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID)
        };
        emit(|_| "WINDOW destroyed (WM_NCDESTROY)".to_string());
    }
    result
}

#[cfg(windows)]
fn observe(
    hwnd: windows_sys::Win32::Foundation::HWND,
    message: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
    result: windows_sys::Win32::Foundation::LRESULT,
) {
    use windows_sys::Win32::{
        Foundation::POINT, Graphics::Gdi::ScreenToClient, UI::WindowsAndMessaging as wam,
    };

    let signed_pair = |value: isize| {
        let x = i32::from(value as u16 as i16);
        let y = i32::from((value >> 16) as u16 as i16);
        (x, y)
    };

    match message {
        wam::WM_NCHITTEST => {
            let (sx, sy) = signed_pair(lparam);
            let mut point = POINT { x: sx, y: sy };
            // SAFETY: `hwnd` es la ventana viva que recibe el mensaje.
            let ok = unsafe { ScreenToClient(hwnd, &mut point) };
            let client = if ok == 0 {
                (sx, sy)
            } else {
                (point.x, point.y)
            };
            let code = result as i32;
            let answer = if code == wam::HTCLIENT as i32 {
                "HTCLIENT"
            } else if code == wam::HTCAPTION as i32 {
                "HTCAPTION"
            } else {
                ht_name(code)
            };
            let _ = with_diag(|diag| {
                let scale = diag.scale();
                let (lx, ly) = (client.0 as f32 / scale, client.1 as f32 / scale);
                let region = diag.region(lx, ly);
                let changed = diag.last_region != Some(region);
                diag.last_region = Some(region);
                // Compacto: solo la entrada a una región nueva (X, arrastre, cliente, fuera).
                // Verboso: cada WM_NCHITTEST, sin deduplicar.
                if !diag.verbose && !changed {
                    return;
                }
                let line = format!(
                    "HIT screen=({sx},{sy}) client_phys=({},{}) dpi={} scale={scale:.3} pt=({lx:.2},{ly:.2}) region={region} chain={answer} predicted={}",
                    client.0,
                    client.1,
                    diag.dpi(),
                    if inside(diag.drag_rect, lx, ly) {
                        "HTCAPTION"
                    } else {
                        "HTCLIENT"
                    }
                );
                diag.line(&line);
            });
        }
        wam::WM_LBUTTONDOWN | wam::WM_LBUTTONUP | wam::WM_LBUTTONDBLCLK => {
            let physical = signed_pair(lparam);
            emit(|diag| {
                let kind = match message {
                    wam::WM_LBUTTONDOWN => "down",
                    wam::WM_LBUTTONUP => "up",
                    _ => "dblclk",
                };
                format!("CLICK(subclass) kind={kind} {}", diag.point(physical))
            });
        }
        wam::WM_NCLBUTTONDOWN | wam::WM_NCLBUTTONUP => {
            let code = wparam as i32;
            let physical = screen_to_client_opt(hwnd, signed_pair(lparam));
            emit(|diag| {
                let kind = if message == wam::WM_NCLBUTTONDOWN {
                    "down"
                } else {
                    "up"
                };
                format!(
                    "NCCLICK kind={kind} hit={} ({}) {}",
                    code,
                    ht_name(code),
                    physical
                        .map(|point| diag.point(point))
                        .unwrap_or_else(|| "client=?".to_string())
                )
            });
        }
        wam::WM_MOUSEACTIVATE => {
            let code = result as i32;
            let name = match code {
                1 => "MA_ACTIVATE",
                2 => "MA_ACTIVATEANDEAT",
                3 => "MA_NOACTIVATE",
                4 => "MA_NOACTIVATEANDEAT",
                _ => "MA?",
            };
            let hit = (lparam as usize & 0xFFFF) as u32;
            let trigger = ((lparam as usize >> 16) & 0xFFFF) as u32;
            emit(|diag| {
                format!(
                    "ACTIVATE result={code} ({name}) hit={hit} trigger=0x{trigger:04X} {}",
                    diag.state_fields()
                )
            });
        }
        wam::WM_SHOWWINDOW => {
            let shown = wparam != 0;
            let status = lparam;
            emit(|diag| {
                format!(
                    "SHOWWINDOW shown={} status={status} {}",
                    u8::from(shown),
                    diag.state_fields()
                )
            });
        }
        wam::WM_WINDOWPOSCHANGED => {
            // SAFETY: el mensaje entrega un `WINDOWPOS` válido en lparam.
            let pos = unsafe {
                &*(lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::WINDOWPOS)
            };
            let flags = pos.flags;
            if flags & (wam::SWP_SHOWWINDOW | wam::SWP_HIDEWINDOW) != 0 {
                emit(|diag| {
                    format!(
                        "WINDOWPOS show_flag={} hide_flag={} flags=0x{flags:08X} pos=({},{} {}x{}) {}",
                        u8::from(flags & wam::SWP_SHOWWINDOW != 0),
                        u8::from(flags & wam::SWP_HIDEWINDOW != 0),
                        pos.x,
                        pos.y,
                        pos.cx,
                        pos.cy,
                        diag.state_fields()
                    )
                });
            }
        }
        wam::WM_ENTERSIZEMOVE | wam::WM_EXITSIZEMOVE => {
            emit(|_| {
                format!(
                    "MOVELOOP {}",
                    if message == wam::WM_ENTERSIZEMOVE {
                        "enter (arrastre de ventana iniciado)"
                    } else {
                        "exit"
                    }
                )
            });
        }
        wam::WM_ACTIVATE => {
            let state = wparam as u32 & 0xFFFF;
            emit(|_| {
                format!(
                    "FOCUS activate={}",
                    match state {
                        0 => "WA_INACTIVE",
                        1 => "WA_ACTIVE",
                        2 => "WA_CLICKACTIVE",
                        _ => "WA?",
                    }
                )
            });
        }
        wam::WM_SETFOCUS | wam::WM_KILLFOCUS => {
            emit(|_| {
                format!(
                    "FOCUS {}",
                    if message == wam::WM_SETFOCUS {
                        "set"
                    } else {
                        "kill"
                    }
                )
            });
        }
        wam::WM_DPICHANGED => {
            let dpi = wparam as u32 & 0xFFFF;
            emit(|diag| format!("DPI changed={dpi} {}", diag.state_fields()));
        }
        _ => {}
    }
}

#[cfg(windows)]
fn screen_to_client_opt(
    hwnd: windows_sys::Win32::Foundation::HWND,
    (x, y): (i32, i32),
) -> Option<(i32, i32)> {
    use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::ScreenToClient};
    let mut point = POINT { x, y };
    // SAFETY: `hwnd` es la ventana viva que recibe el mensaje.
    let ok = unsafe { ScreenToClient(hwnd, &mut point) };
    (ok != 0).then_some((point.x, point.y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn panel_runtime() -> Runtime<crate::ui::State> {
        let mut runtime = Runtime::new(
            crate::ui::State::default(),
            crate::panel_view::view,
            crate::ui::PANEL_SIZE,
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        runtime.frame(0.0);
        runtime
    }

    /// Anchura del cliente del panel: la misma que usa `ui.rs`, para que la predicción no se
    /// desfase si cambia `PANEL_SIZE`.
    fn width_pt() -> f32 {
        crate::ui::PANEL_SIZE.0
    }

    /// `ElementInfo::rect` es `[x, y, w, h]`; este módulo usa `[x0, y0, x1, y1]`.
    fn corners([x, y, w, h]: [f32; 4]) -> [f32; 4] {
        [x, y, x + w, y + h]
    }

    fn element(runtime: &Runtime<crate::ui::State>, key: &str) -> [f32; 4] {
        let info = runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("no se encontró el elemento {key}"));
        info.rect
    }

    #[test]
    fn predicted_x_rect_matches_the_rendered_panel() {
        let runtime = panel_runtime();
        let rendered = corners(element(&runtime, "panel-cap-close"));
        let predicted = predicted_x_rect(width_pt());
        for (index, (got, want)) in rendered.iter().zip(predicted.iter()).enumerate() {
            assert!(
                (got - want).abs() <= 0.75,
                "coordenada {index}: render {rendered:?} vs predicción {predicted:?}"
            );
        }
    }

    #[test]
    fn predicted_drag_rect_matches_the_rendered_title() {
        let runtime = panel_runtime();
        let title = runtime
            .elements()
            .into_iter()
            .find(|element| element.text.as_deref() == Some("Capturador"))
            .expect("el título del panel no se encontró");
        let rendered = corners(title.rect);
        let predicted = predicted_drag_rect(width_pt());
        // x0, y0 e y1 no dependen de la fuente; la anchura sí, así que solo se acota.
        for index in [0usize, 1, 3] {
            assert!(
                (rendered[index] - predicted[index]).abs() <= 0.75,
                "coordenada {index}: render {rendered:?} vs predicción {predicted:?}"
            );
        }
        assert!(
            rendered[2] > rendered[0] + 40.0 && rendered[2] < rendered[0] + 120.0,
            "anchura inesperada del título: {rendered:?}"
        );
        assert!(
            rendered[2] <= predicted_x_rect(width_pt())[0],
            "la zona de arrastre ({rendered:?}) no debe tocar la X ({:?})",
            predicted_x_rect(width_pt())
        );
    }

    #[test]
    fn the_x_and_the_drag_region_are_disjoint_and_inside_the_window() {
        let (x, drag) = predicted_targets(width_pt());
        assert!(x[2] > x[0] && x[3] > x[1]);
        assert!(drag[2] > drag[0] && drag[3] > drag[1]);
        assert!(drag[2] < x[0], "drag={drag:?} X={x:?}");
        assert!(x[2] <= width_pt() && drag[0] >= 0.0);
        let center = ((x[0] + x[2]) * 0.5, (x[1] + x[3]) * 0.5);
        assert!(inside(x, center.0, center.1));
        assert!(!inside(drag, center.0, center.1));
    }

    /// La raíz ocupa todo el cliente desde (0, 0): la predicción no puede llevar un inset fijo
    /// (el viejo `OUTER_PAD = 16`). El borde derecho de la X y el izquierdo del título se
    /// desplazan exactamente con la anchura, y el alto arranca en `CARD_PAD`.
    #[test]
    fn the_prediction_uses_the_client_origin_without_inset() {
        let w = width_pt();
        let (x, drag) = predicted_targets(w);
        // Contenido en el origen: el título empieza tras marca+hueco, sin margen de ventana.
        assert_eq!(drag[0], CARD_PAD + MARK + TITLE_GAP);
        assert_eq!(x[2], w - CARD_PAD);
        // El borde superior es solo el relleno de la tarjeta, no un inset exterior.
        assert_eq!(x[1], CARD_PAD + (HEADER_H - ICON_BUTTON) * 0.5);
        assert_eq!(drag[1], CARD_PAD + (HEADER_H - TITLE_HEIGHT) * 0.5);
        // Un cambio de anchura mueve ambos rectángulos 1:1: no hay offset escondido.
        let (x_wider, drag_wider) = predicted_targets(w + 32.0);
        assert!((x_wider[2] - x[2] - 32.0).abs() < f32::EPSILON);
        assert!((x_wider[0] - x[0] - 32.0).abs() < f32::EPSILON);
        assert!((drag_wider[0] - drag[0]).abs() < f32::EPSILON);
    }

    #[test]
    fn the_flag_parsing_is_off_by_default_and_has_two_levels() {
        assert_eq!(verbosity_of(""), None);
        assert_eq!(verbosity_of("0"), None);
        assert_eq!(verbosity_of("off"), None);
        assert_eq!(verbosity_of("false"), None);
        assert_eq!(verbosity_of("1"), Some(false));
        assert_eq!(verbosity_of("compact"), Some(false));
        assert_eq!(verbosity_of("2"), Some(true));
        assert_eq!(verbosity_of("all"), Some(true));
    }
}
