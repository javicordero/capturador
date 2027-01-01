//! Bandeja del sistema del Capturador sobre [`rune::Tray`]: un icono con menú
//! inequívoco, tooltip/estado coherente, el PNG oficial embebido y el re-registro que Rune
//! ya hace cuando Explorer se reinicia (`TaskbarCreated`).
//!
//! El módulo expone un dueño único ([`TrayHost`]) y dos contratos de eventos:
//!
//! - [`TrayCommand`] con [`TrayHost::start`]: el contrato mínimo que usa hoy `ui.rs`
//!   («Abrir panel» y «Salir»). Se mantiene **sin cambios** para que su `match` siga compilando;
//!   añadir variantes rompería el `match` exhaustivo de `ui.rs`, que es propiedad del hub.
//! - [`TrayRequest`] con [`TrayHost::start_full`]: el contrato completo del menú
//!   (`OpenPanel`, `ToggleSession`, `CaptureRegion`, `OpenSettings`, `OpenHistory`,
//!   `Quit`). `ui.rs` debe migrar a `start_full` cuando integre este módulo;
//!   hasta entonces la bandeja muestra el menú mínimo y ninguna acción queda muda.
//!
//! El hilo de la bandeja no construye ventanas ni toca Rune/estado de la UI: solo envía
//! [`TrayRequest`] (o [`TrayCommand`]) por el callback. Todo lo que necesite la UI se encola con
//! `AppHandle::update`.
//!
//! # Relación con el ciclo de vida de Rune
//!
//! - **Cerrar la ventana = ocultar a la bandeja.** Basta `App::keep_running()`: al cerrar, la
//!   ventana se oculta (corre su `App::on_close`) y el bucle de eventos sigue vivo; `Tray`
//!   vive en su propio hilo, así que el icono sigue respondiendo sin ventana. **No hace falta
//!   `App::on_close_request`** para cerrar a la bandeja: `on_close_request` solo sirve para
//!   interceptar el cierre *antes* de ocultar (por ejemplo, confirmar cambios sin guardar), y
//!   además se omite en cierres programáticos y durante la salida. Lo que sí hay que quitar es
//!   cualquier `on_close` que llame a `Tx::quit()`: con `keep_running` eso convertiría «cerrar»
//!   en «salir».
//! - **«Salir» del menú = salida real.** `Quit` se entrega al anfitrión para que llame a
//!   `AppHandle::quit()`, que ejecuta `App::on_quit` en cada ventana, cierra sin `App::on_close`
//!   y termina `run`.
//! - **El icono desaparece al salir.** En una salida normal Rune ejecuta `crate::quit::end_fast`,
//!   que llama a `tray::remove_all()` antes de terminar el proceso, así que no queda un icono
//!   fantasma aunque `TrayHost` no llegue a soltarse. En una salida ordenada (`orderly_exit`) el
//!   `Drop` de [`TrayHost`] cierra su ventana oculta y espera a su hilo; suéltalo fuera del hilo
//!   de la bandeja (que es donde corre el callback). El `Drop` de este módulo además marca el
//!   icono como retirado e ignora eventos tardíos.
//! - **`TaskbarCreated` y re-registro.** El backend Win32 de Rune crea una ventana oculta
//!   `WS_POPUP` con `WS_EX_TOOLWINDOW` (no `HWND_MESSAGE`) para recibir el `HWND_BROADCAST` de
//!   Explorer tras un reinicio o un cambio de DPI primario: borra y vuelve a añadir el icono con
//!   `NIM_ADD`, y si el registro inicial falló porque Explorer aún no estaba listo, la ventana
//!   sigue viva y se registra en cuanto llega el mensaje. Este módulo no duplica esa lógica:
//!   observa [`TrayHost::host_shown`] y cuenta las re-registraciones en
//!   [`TrayHost::re_registrations`], y ofrece [`TrayHost::refresh`] como reintento idempotente
//!   (un `set_tooltip` provoca `NIM_MODIFY`, o `NIM_ADD` si el icono sigue pendiente).
//! - **Nunca dos iconos.** [`TrayHost`] es dueño exclusivo de su `Tray` (no es `Clone` ni
//!   `Copy`) y un segundo host simultáneo se rechaza con error (guarda de proceso), en lugar de
//!   registrar otro icono. No hay más llamadas a `Shell_NotifyIcon` en este crate: todo pasa por
//!   Rune.
//!
//! # Integración (la hace el hub, sin editar `main.rs`/`ui.rs`/`view.rs` desde este módulo)
//!
//! ```text
//! // El panel se construye con `.keep_running()` y SIN `on_close(|_, tx| tx.quit())`.
//! let panel = main.clone();
//! let tray = TrayHost::start_full(move |request| match request {
//!     TrayRequest::OpenPanel => panel.open(),
//!     TrayRequest::ToggleSession => panel.update(|s, _| s.toggle_session()),
//!     TrayRequest::CaptureRegion => panel.update(|s, _| {
//!         s.capture_mode(crate::platform::capture::CaptureMode::Region)
//!     }),
//!     TrayRequest::OpenSettings => panel.update(|s, _| s.open_settings()),
//!     TrayRequest::OpenHistory => panel.update(|s, _| s.open_history()),
//!     TrayRequest::Quit => panel.quit(),
//! })?;
//! // El hub empuja el estado real para que etiqueta/tooltip/menú no mientan:
//! tray.set_status(TrayStatus { session_active, captures });
//! ```
//!
//! Mientras `ui.rs` use `TrayHost::start`, el menú es el mínimo de siempre y no hace falta
//! cambiar nada; ver el informe `docs/swarm/reports/W2-startup-tray.md` para el mapeo exacto.
//!
//! Windows es la única plataforma de la Fase 1: `Tray::new` lanza su propio hilo y no necesita
//! el bucle de eventos de la app.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API de bandeja ejercitada por las pruebas; la app usa start_full"
    )
)]
use rune::{Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

/// Identificador estable de la bandeja (nombre de la ventana oculta, `Id` en Linux).
pub const TRAY_ID: &str = "es.capturador.bandeja";

/// Tooltip por defecto; también se usa como etiqueta de accesibilidad (lectores de pantalla).
pub const TOOLTIP: &str = "Capturador — capturas de pantalla";

/// Etiqueta del elemento de menú que abre el panel.
pub const LABEL_OPEN_PANEL: &str = "Abrir panel";

/// Etiqueta del elemento de menú que inicia una sesión de capturas.
pub const LABEL_SESSION_START: &str = "Iniciar sesión";

/// Etiqueta del elemento de menú que finaliza la sesión en curso.
pub const LABEL_SESSION_STOP: &str = "Finalizar sesión";

/// Etiqueta del elemento de menú que captura una región del escritorio.
pub const LABEL_CAPTURE_REGION: &str = "Capturar región";

/// Etiqueta del elemento de menú que abre el panel de ajustes.
pub const LABEL_OPEN_SETTINGS: &str = "Abrir ajustes";

/// Etiqueta del elemento de menú que abre el historial (vive en Ajustes).
pub const LABEL_OPEN_HISTORY: &str = "Abrir historial";

/// Etiqueta del elemento de menú que sale de la aplicación de verdad.
pub const LABEL_QUIT: &str = "Salir";

/// Id interno del menú para «Abrir panel» (vuelve en [`rune::TrayEvent::Menu`]).
pub const ID_OPEN_PANEL: &str = "abrir-panel";

/// Id interno del menú para «Iniciar/Finalizar sesión».
pub const ID_SESSION_TOGGLE: &str = "sesion";

/// Id interno del menú para «Capturar región».
pub const ID_CAPTURE_REGION: &str = "capturar-region";

/// Id interno del menú para «Abrir ajustes».
pub const ID_OPEN_SETTINGS: &str = "ajustes";

/// Id interno del menú para «Abrir historial».
pub const ID_OPEN_HISTORY: &str = "historial";

/// Id interno del menú para «Salir» (vuelve en [`rune::TrayEvent::Menu`]).
pub const ID_QUIT: &str = "salir";

/// Tamaño (px) del icono principal y de sus variantes. Windows elige la representación que
/// mejor encaja con `SM_CXSMICON × SM_CYSMICON` para el DPI actual.
const ICON_SIZES: [u32; 3] = [32, 24, 16];

/// Lo que el menú y el clic primario piden a la aplicación. Cada variante es una intención
/// distinta y conocida: no hay comandos ambiguos ni cadenas sueltas fuera de este módulo.
///
/// Contrato **mínimo heredado** (el que consume hoy `ui.rs`). La bandeja completa usa
/// [`TrayRequest`] con [`TrayHost::start_full`]. No se añaden variantes aquí a propósito: el
/// `match` de `ui.rs` es exhaustivo y `ui.rs` es del hub; la bandeja completa no puede depender
/// de que se edite ese archivo en el mismo cambio.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrayCommand {
    /// Mostrar el panel principal con foco (equivale a `AppHandle::open`).
    OpenPanel,
    /// Salir de la aplicación de verdad (equivale a `AppHandle::quit`).
    Quit,
}

/// Intención completa de la bandeja para el menú definitivo.
///
/// Cada variante tiene una única traducción razonable en `ui.rs` (ver el informe
/// `W2-startup-tray.md`):
///
/// - [`TrayRequest::OpenPanel`] → `AppHandle::open()`.
/// - [`TrayRequest::ToggleSession`] → iniciar/finalizar sesión (`State::toggle_session`).
/// - [`TrayRequest::CaptureRegion`] → `State::capture_mode(CaptureMode::Region)` **encolado**
///   con `AppHandle::update`; es viable porque la intención viaja como mensaje y la captura
///   ocurre en el hilo de la UI, nunca en el de la bandeja.
/// - [`TrayRequest::OpenSettings`] → abrir la ventana de Ajustes.
/// - [`TrayRequest::OpenHistory`] → abrir Ajustes en la sección Historial y refrescar la lista.
/// - [`TrayRequest::Quit`] → `AppHandle::quit()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrayRequest {
    /// Mostrar el panel principal con foco.
    OpenPanel,
    /// Iniciar una sesión si no hay ninguna; finalizarla y conservar el lote si la hay.
    ToggleSession,
    /// Capturar una región del escritorio (selección libre de recuadro).
    CaptureRegion,
    /// Abrir el panel de ajustes.
    OpenSettings,
    /// Abrir el historial local (que se muestra en Ajustes).
    OpenHistory,
    /// Salir de la aplicación de verdad.
    Quit,
}

/// Estado que la UI empuja a la bandeja para que etiquetas y tooltip no mientan.
///
/// Es una copia de solo lectura: la bandeja no consulta el lote ni la sesión por su cuenta.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrayStatus {
    /// Hay una sesión de capturas en curso.
    pub session_active: bool,
    /// Capturas en el lote actual (0 si no hay lote).
    pub captures: usize,
}

impl TrayStatus {
    /// Estado inicial: sin sesión y sin capturas.
    pub fn new() -> Self {
        Self::default()
    }

    /// Copia con el estado de sesión indicado.
    pub fn with_session(mut self, session_active: bool) -> Self {
        self.session_active = session_active;
        self
    }

    /// Copia con el número de capturas indicado.
    pub fn with_captures(mut self, captures: usize) -> Self {
        self.captures = captures;
        self
    }
}

/// Etiqueta del elemento de sesión según el estado.
pub fn session_label(session_active: bool) -> &'static str {
    if session_active {
        LABEL_SESSION_STOP
    } else {
        LABEL_SESSION_START
    }
}

/// Texto del tooltip (y etiqueta de accesibilidad) para `status`.
///
/// - Sin sesión y sin capturas: el texto por defecto (breve y estable).
/// - Con capturas o sesión: añade el estado, para que el icono no parezca «muerto» o
///   «capturando» cuando no lo está. Windows trunca el tooltip a 128 unidades UTF-16; este
///   formato se mantiene corto incluso con lotes grandes.
pub fn tooltip_for(status: &TrayStatus) -> String {
    match (status.session_active, status.captures) {
        (false, 0) => TOOLTIP.to_owned(),
        (true, captures) => format!("Capturador — sesión activa · {}", captures_label(captures)),
        (false, captures) => format!("Capturador — {}", captures_label(captures)),
    }
}

/// «sin capturas» / «1 captura» / «N capturas».
fn captures_label(captures: usize) -> String {
    match captures {
        0 => "sin capturas".to_owned(),
        1 => "1 captura".to_owned(),
        other => format!("{other} capturas"),
    }
}

/// Menú mínimo heredado (el de [`TrayHost::start`]): abrir panel, separador, salir.
pub fn menu() -> Vec<TrayItem> {
    vec![
        TrayItem::action(ID_OPEN_PANEL, LABEL_OPEN_PANEL),
        TrayItem::Separator,
        TrayItem::action(ID_QUIT, LABEL_QUIT),
    ]
}

/// Menú completo, en orden, para el estado indicado.
///
/// Orden: Abrir panel · sesión (etiqueta dinámica) · Capturar región · Ajustes · Historial ·
/// Salir, con separadores que agrupan «trabajo» y «salir».
pub fn menu_for(status: &TrayStatus) -> Vec<TrayItem> {
    vec![
        TrayItem::action(ID_OPEN_PANEL, LABEL_OPEN_PANEL),
        TrayItem::action(ID_SESSION_TOGGLE, session_label(status.session_active)),
        TrayItem::action(ID_CAPTURE_REGION, LABEL_CAPTURE_REGION),
        TrayItem::Separator,
        TrayItem::action(ID_OPEN_SETTINGS, LABEL_OPEN_SETTINGS),
        TrayItem::action(ID_OPEN_HISTORY, LABEL_OPEN_HISTORY),
        TrayItem::Separator,
        TrayItem::action(ID_QUIT, LABEL_QUIT),
    ]
}

/// Traduce un evento de Rune al comando mínimo, o `None` si no pide nada.
///
/// Se conserva para [`TrayHost::start`]; el menú completo usa [`request_for_event`].
pub fn command_for_event(event: &TrayEvent) -> Option<TrayCommand> {
    match event {
        TrayEvent::Menu(id) => match id.as_str() {
            ID_OPEN_PANEL => Some(TrayCommand::OpenPanel),
            ID_QUIT => Some(TrayCommand::Quit),
            _ => None,
        },
        TrayEvent::Activate { .. } => Some(TrayCommand::OpenPanel),
        TrayEvent::MenuOpened | TrayEvent::HostChanged(_) => None,
        _ => None,
    }
}

/// Traduce un evento de Rune a una intención completa, o `None` si no pide nada.
///
/// - `Menu(id)` con un id conocido → su intención; ids desconocidos se ignoran (el menú puede
///   crecer sin romper consumidores).
/// - `Activate` (clic primario o `NIN_KEYSELECT`) → [`TrayRequest::OpenPanel`]; con
///   `menu_on_primary_click(false)` el clic primario no abre el menú, así que «un clic = panel»
///   es inequívoco y el menú queda en el clic secundario o el menú de teclado.
/// - `MenuOpened` (aviso antes de pintar el menú) y `HostChanged` (estado del icono) no son
///   comandos.
pub fn request_for_event(event: &TrayEvent) -> Option<TrayRequest> {
    match event {
        TrayEvent::Menu(id) => match id.as_str() {
            ID_OPEN_PANEL => Some(TrayRequest::OpenPanel),
            ID_SESSION_TOGGLE => Some(TrayRequest::ToggleSession),
            ID_CAPTURE_REGION => Some(TrayRequest::CaptureRegion),
            ID_OPEN_SETTINGS => Some(TrayRequest::OpenSettings),
            ID_OPEN_HISTORY => Some(TrayRequest::OpenHistory),
            ID_QUIT => Some(TrayRequest::Quit),
            _ => None,
        },
        TrayEvent::Activate { .. } => Some(TrayRequest::OpenPanel),
        TrayEvent::MenuOpened | TrayEvent::HostChanged(_) => None,
        _ => None,
    }
}

/// Proyección de una intención completa al contrato mínimo heredado.
///
/// Solo `OpenPanel` y `Quit` tienen equivalente; el resto devuelve `None` y el adaptador de
/// [`TrayHost::start`] los descarta (el menú mínimo tampoco puede generarlos).
fn legacy_command(request: TrayRequest) -> Option<TrayCommand> {
    match request {
        TrayRequest::OpenPanel => Some(TrayCommand::OpenPanel),
        TrayRequest::Quit => Some(TrayCommand::Quit),
        _ => None,
    }
}

/// Estado observable del icono en la bandeja, sin depender de Explorer.
///
/// Modela el ciclo de vida que Rune ya implementa (`NIM_ADD` aceptado, Explorer reiniciado,
/// retirada por salida) para poder probarlo sin escritorio real.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconState {
    /// Aún no confirmado por el shell (Explorer arrancando) o pendiente tras un reinicio de
    /// Explorer.
    #[default]
    Pending,
    /// El shell aceptó el icono (`Shell_NotifyIconW` con `NIM_ADD`/`NIM_MODIFY`).
    Registered,
    /// El host se retiró (salida o `Drop`); los eventos posteriores no se entregan.
    Removed,
}

/// Contador y estado del icono, alimentado por los eventos de Rune.
///
/// Es una máquina de estados pura: no llama a Win32 ni a Rune y por eso se puede probar sin
/// Explorer. `TrayHost` la usa para [`TrayHost::icon_state`] y
/// [`TrayHost::re_registrations`].
#[derive(Clone, Debug, Default)]
pub struct IconLifecycle {
    state: IconState,
    registrations: usize,
}

impl IconLifecycle {
    /// Ciclo recién creado: `Pending` y cero re-registros.
    pub fn new() -> Self {
        Self::default()
    }

    /// Estado actual del icono.
    pub fn state(&self) -> IconState {
        self.state
    }

    /// Cuántas veces se confirmó el registro después de la creación.
    pub fn registrations(&self) -> usize {
        self.registrations
    }

    /// Aplica un evento de Rune. Tras [`IconLifecycle::remove`] ignora todo.
    pub fn observe(&mut self, event: &TrayEvent) {
        if self.state == IconState::Removed {
            return;
        }
        if let TrayEvent::HostChanged(shown) = event {
            if *shown {
                self.state = IconState::Registered;
                self.registrations += 1;
            } else {
                self.state = IconState::Pending;
            }
        }
    }

    /// Marca el icono como retirado; los eventos posteriores se ignoran.
    pub fn remove(&mut self) {
        self.state = IconState::Removed;
    }
}

/// Icono por defecto: el oficial de Capturador embebido (32, 24 y 16 px) para que Windows no
/// tenga que reescalar en el DPI habitual.
pub fn default_icon() -> TrayIcon {
    let mut sizes = ICON_SIZES.into_iter();
    let primary = sizes.next().unwrap_or(32);
    let mut icon = TrayIcon::rgba(primary, primary, icon_rgba(primary));
    for size in sizes {
        icon = icon.with_rgba(size, size, icon_rgba(size));
    }
    icon
}

/// Garantiza un único `TrayHost` por proceso: dos `Tray::new` simultáneos producirían dos
/// iconos en la bandeja. Se libera al soltar el host (y también si la creación falla).
static ACTIVE_TRAY: AtomicBool = AtomicBool::new(false);

struct SingleTray(());

impl SingleTray {
    fn acquire() -> Result<Self, String> {
        if ACTIVE_TRAY.swap(true, Ordering::SeqCst) {
            return Err(
                "Ya hay una bandeja activa en este proceso; suelta su TrayHost antes de crear otra"
                    .into(),
            );
        }
        Ok(Self(()))
    }
}

impl Drop for SingleTray {
    fn drop(&mut self) {
        ACTIVE_TRAY.store(false, Ordering::SeqCst);
    }
}

/// Dueño del icono de bandeja. Debe haber uno solo por proceso; al soltarlo se quita el icono
/// (en la salida normal Rune ya lo quita antes de terminar el proceso). Un segundo
/// [`TrayHost`] simultáneo se rechaza con un error en lugar de crear un icono duplicado.
pub struct TrayHost {
    tray: Tray,
    tooltip: Mutex<String>,
    status: Mutex<TrayStatus>,
    quit_requested: Arc<AtomicBool>,
    lifecycle: Arc<Mutex<IconLifecycle>>,
    /// `true` si el menú instalado es [`menu_for`]; `false` para el menú mínimo heredado.
    full_menu: bool,
    /// Se libera al soltar el host; mantiene la exclusividad del icono.
    _single: SingleTray,
}

impl TrayHost {
    /// Crea la bandeja con el icono generado y el **menú completo** ([`menu_for`]). El callback
    /// recibe [`TrayRequest`]; debe encolar cualquier trabajo de UI (nunca capturar ni abrir
    /// ventanas desde el hilo de la bandeja).
    pub fn start_full(
        on_request: impl Fn(TrayRequest) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        Self::start_full_with_icon(default_icon(), on_request)
    }

    /// Como [`TrayHost::start_full`], con un [`TrayIcon`] ya construido.
    pub fn start_full_with_icon(
        icon: TrayIcon,
        on_request: impl Fn(TrayRequest) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        Self::start_core(icon, true, on_request)
    }

    /// Construye el icono, el despacho y el estado común a ambos contratos.
    fn start_core(
        icon: TrayIcon,
        full_menu: bool,
        on_request: impl Fn(TrayRequest) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        // Antes de crear nada: si ya hay una bandeja, no se registra un segundo icono.
        let single = SingleTray::acquire()?;
        let quit_requested = Arc::new(AtomicBool::new(false));
        let lifecycle = Arc::new(Mutex::new(IconLifecycle::new()));
        let status = TrayStatus::default();
        let items = if full_menu { menu_for(&status) } else { menu() };

        let dispatch = {
            let quit_requested = Arc::clone(&quit_requested);
            let lifecycle = Arc::clone(&lifecycle);
            move |event: TrayEvent| {
                let removed = {
                    let mut state = lifecycle.lock().unwrap_or_else(|error| error.into_inner());
                    state.observe(&event);
                    state.state() == IconState::Removed
                };
                if removed || quit_requested.load(Ordering::SeqCst) {
                    return;
                }
                let Some(request) = request_for_event(&event) else {
                    return;
                };
                if request == TrayRequest::Quit {
                    quit_requested.store(true, Ordering::SeqCst);
                    lifecycle
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .remove();
                }
                on_request(request);
            }
        };

        let spec = TraySpec::new(TRAY_ID, "Capturador", icon)
            .tooltip(TOOLTIP)
            .menu(items)
            .menu_on_primary_click(false);
        let tray = Tray::new(spec, dispatch)
            .map_err(|error| format!("bandeja del sistema no disponible: {error}"))?;
        tray.set_accessibility_label(TOOLTIP);
        Ok(Self {
            tray,
            tooltip: Mutex::new(TOOLTIP.to_owned()),
            status: Mutex::new(status),
            quit_requested,
            lifecycle,
            full_menu,
            _single: single,
        })
    }

    /// Actualiza tooltip, etiqueta de accesibilidad y (en el menú completo) etiqueta de sesión.
    /// Idempotente: repetir el mismo estado no provoca ni un `NIM_MODIFY`.
    ///
    /// Es la fuente de verdad del tooltip: una llamada a [`TrayHost::set_tooltip`] se revierte en
    /// la siguiente llamada a `set_status`. El hub debe llamarlo al iniciar/finalizar sesión y
    /// al cambiar el número de capturas.
    pub fn set_status(&self, status: TrayStatus) {
        let status_changed = {
            let mut current = self
                .status
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let changed = *current != status;
            *current = status;
            changed
        };

        let tooltip = tooltip_for(&status);
        let tooltip_changed = {
            let mut current = self
                .tooltip
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let changed = *current != tooltip;
            if changed {
                *current = tooltip.clone();
            }
            changed
        };
        if tooltip_changed {
            self.tray.set_tooltip(tooltip.clone());
            self.tray.set_accessibility_label(tooltip);
        }
        if status_changed && self.full_menu {
            self.tray.set_menu(menu_for(&status));
        }
    }

    /// Si el escritorio muestra el icono: `None` mientras se desconoce. GNOME sin extensión
    /// StatusNotifier no tiene host y el icono no se ve.
    pub fn host_shown(&self) -> Option<bool> {
        self.tray.host_shown()
    }
}

impl Drop for TrayHost {
    /// Retira el host de forma lógica antes de que Rune suelte el icono: marca «salido» para
    /// que ningún evento tardío del hilo de la bandeja llegue al anfitrión. Suelta `TrayHost`
    /// fuera del hilo de la bandeja.
    fn drop(&mut self) {
        self.quit_requested.store(true, Ordering::SeqCst);
        self.lifecycle
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove();
    }
}

/// RGBA recto (`size × size × 4`) del icono oficial embebido para la bandeja.
///
/// Los PNG de `src/assets/tray-*.png` los genera `packaging/icons/build-icons.py`
/// desde el PNG oficial publicado: lienzo cuadrado transparente, proporción
/// intacta y vecino más próximo. Aquí solo se decodifican; no se redibuja ni se
/// suaviza nada.
fn icon_rgba(size: u32) -> Vec<u8> {
    let bytes: &[u8] = match size {
        32 => include_bytes!("assets/tray-32.png"),
        24 => include_bytes!("assets/tray-24.png"),
        16 => include_bytes!("assets/tray-16.png"),
        other => panic!("no hay icono de bandeja embebido para {other}px"),
    };
    image::load_from_memory(bytes)
        .expect("los PNG de bandeja embebidos son válidos")
        .to_rgba8()
        .into_raw()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(rgba: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let index = ((y * size + x) * 4) as usize;
        [
            rgba[index],
            rgba[index + 1],
            rgba[index + 2],
            rgba[index + 3],
        ]
    }

    fn action<'a>(item: &'a TrayItem) -> Option<(&'a str, &'a str, bool)> {
        match item {
            TrayItem::Action { id, label, enabled } => Some((id, label, *enabled)),
            _ => None,
        }
    }

    fn action_ids(items: &[TrayItem]) -> Vec<&str> {
        items
            .iter()
            .filter_map(|item| action(item).map(|(id, _, _)| id))
            .collect()
    }

    /// Los ocho colores exactos del PNG oficial publicado; el vecino más
    /// próximo nunca inventa tonos intermedios.
    const OFFICIAL_PALETTE: [[u8; 3]; 8] = [
        [31, 36, 48],
        [17, 19, 26],
        [115, 53, 59],
        [236, 238, 244],
        [255, 104, 104],
        [190, 32, 53],
        [245, 247, 250],
        [255, 132, 128],
    ];

    #[test]
    fn embedded_icon_has_the_requested_size_and_binary_alpha() {
        for size in ICON_SIZES {
            let rgba = icon_rgba(size);
            assert_eq!(rgba.len(), (size * size * 4) as usize);
            assert!(rgba.chunks_exact(4).any(|pixel| pixel[3] > 0));
            assert!(rgba.chunks_exact(4).any(|pixel| pixel[3] == 0));
            assert!(
                rgba.chunks_exact(4)
                    .all(|pixel| pixel[3] == 0 || pixel[3] == 255),
                "alfa binario en {size}px"
            );
        }
    }

    #[test]
    fn embedded_icon_is_deterministic() {
        assert_eq!(icon_rgba(32), icon_rgba(32));
        assert_eq!(icon_rgba(16), icon_rgba(16));
    }

    #[test]
    fn embedded_icon_keeps_the_official_palette_without_smoothing() {
        for size in ICON_SIZES {
            let rgba = icon_rgba(size);
            for pixel in rgba.chunks_exact(4).filter(|pixel| pixel[3] > 0) {
                let rgb = [pixel[0], pixel[1], pixel[2]];
                assert!(
                    OFFICIAL_PALETTE.contains(&rgb),
                    "color ajeno a la paleta oficial en {size}px: {rgb:?}"
                );
            }
        }
    }

    #[test]
    fn embedded_icon_corners_are_transparent_and_the_lens_is_red() {
        for size in ICON_SIZES {
            let rgba = icon_rgba(size);
            assert_eq!(pixel(&rgba, size, 0, 0)[3], 0, "esquina en {size}px");
            let center = pixel(&rgba, size, size / 2, size / 2);
            assert_eq!(center, [255, 104, 104, 255], "lente en {size}px");
        }
    }

    #[test]
    fn legacy_menu_has_two_unambiguous_actions_and_a_separator() {
        let menu = menu();
        assert_eq!(menu.len(), 3);
        assert!(matches!(
            &menu[0],
            TrayItem::Action { id, label, enabled: true } if id == ID_OPEN_PANEL && label == LABEL_OPEN_PANEL
        ));
        assert!(matches!(&menu[1], TrayItem::Separator));
        assert!(matches!(
            &menu[2],
            TrayItem::Action { id, label, enabled: true } if id == ID_QUIT && label == LABEL_QUIT
        ));
    }

    #[test]
    fn full_menu_orders_actions_and_separators() {
        let items = menu_for(&TrayStatus::new());
        assert_eq!(items.len(), 8);
        assert_eq!(
            action_ids(&items),
            vec![
                ID_OPEN_PANEL,
                ID_SESSION_TOGGLE,
                ID_CAPTURE_REGION,
                ID_OPEN_SETTINGS,
                ID_OPEN_HISTORY,
                ID_QUIT,
            ]
        );
        assert!(matches!(&items[3], TrayItem::Separator));
        assert!(matches!(&items[6], TrayItem::Separator));
        assert_eq!(
            action(&items[1]).map(|(_, label, _)| label),
            Some(LABEL_SESSION_START)
        );
        assert_eq!(
            action(&items[7]).map(|(_, label, _)| label),
            Some(LABEL_QUIT)
        );
    }

    #[test]
    fn full_menu_reflects_session_state() {
        let idle = menu_for(&TrayStatus::new());
        let active = menu_for(&TrayStatus::new().with_session(true));

        assert_eq!(
            action(&idle[1]).map(|(_, label, _)| label),
            Some(LABEL_SESSION_START)
        );
        assert_eq!(
            action(&active[1]).map(|(_, label, _)| label),
            Some(LABEL_SESSION_STOP)
        );
    }

    #[test]
    fn full_menu_labels_and_ids_are_distinct_and_win32_safe() {
        for status in [
            TrayStatus::new(),
            TrayStatus::new().with_session(true).with_captures(3),
        ] {
            let items = menu_for(&status);
            let mut ids: Vec<&str> = action_ids(&items);
            let labels: Vec<&str> = items
                .iter()
                .filter_map(|item| action(item).map(|(_, label, _)| label))
                .collect();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), 6, "ids únicos");
            for label in labels {
                assert!(!label.trim().is_empty());
                // Win32 usa `&` como mnemónico y `\t` como columna de atajo.
                assert!(
                    !label.contains('&') && !label.contains('\t') && !label.contains('\0'),
                    "etiqueta no segura para Win32: {label:?}"
                );
            }
        }
    }

    #[test]
    fn session_labels_are_distinct_and_meaningful() {
        assert_eq!(session_label(false), LABEL_SESSION_START);
        assert_eq!(session_label(true), LABEL_SESSION_STOP);
        assert_ne!(LABEL_SESSION_START, LABEL_SESSION_STOP);
        assert_ne!(session_label(false), LABEL_QUIT);
        assert_ne!(session_label(true), LABEL_QUIT);
    }

    #[test]
    fn tooltip_tracks_session_and_capture_count() {
        assert_eq!(tooltip_for(&TrayStatus::new()), TOOLTIP);
        assert_eq!(
            tooltip_for(&TrayStatus::new().with_captures(1)),
            "Capturador — 1 captura"
        );
        assert_eq!(
            tooltip_for(&TrayStatus::new().with_captures(4)),
            "Capturador — 4 capturas"
        );
        assert_eq!(
            tooltip_for(&TrayStatus::new().with_session(true)),
            "Capturador — sesión activa · sin capturas"
        );
        assert_eq!(
            tooltip_for(&TrayStatus::new().with_session(true).with_captures(2)),
            "Capturador — sesión activa · 2 capturas"
        );
        // El tooltip no debe mentir ni repetir «sesión» cuando no la hay.
        assert!(!tooltip_for(&TrayStatus::new().with_captures(2)).contains("sesión"));
    }

    #[test]
    fn picks_map_to_requests() {
        for (id, request) in [
            (ID_OPEN_PANEL, TrayRequest::OpenPanel),
            (ID_SESSION_TOGGLE, TrayRequest::ToggleSession),
            (ID_CAPTURE_REGION, TrayRequest::CaptureRegion),
            (ID_OPEN_SETTINGS, TrayRequest::OpenSettings),
            (ID_OPEN_HISTORY, TrayRequest::OpenHistory),
            (ID_QUIT, TrayRequest::Quit),
        ] {
            assert_eq!(
                request_for_event(&TrayEvent::Menu(id.to_owned())),
                Some(request),
                "id {id}"
            );
        }
        assert_eq!(
            request_for_event(&TrayEvent::Menu("desconocido".to_owned())),
            None
        );
    }

    #[test]
    fn picks_map_to_legacy_commands() {
        assert_eq!(
            command_for_event(&TrayEvent::Menu(ID_OPEN_PANEL.to_owned())),
            Some(TrayCommand::OpenPanel)
        );
        assert_eq!(
            command_for_event(&TrayEvent::Menu(ID_QUIT.to_owned())),
            Some(TrayCommand::Quit)
        );
        assert_eq!(
            command_for_event(&TrayEvent::Menu(ID_SESSION_TOGGLE.to_owned())),
            None,
            "el menú mínimo no produce comandos nuevos"
        );
        assert_eq!(
            legacy_command(TrayRequest::OpenPanel),
            Some(TrayCommand::OpenPanel)
        );
        assert_eq!(legacy_command(TrayRequest::Quit), Some(TrayCommand::Quit));
        for request in [
            TrayRequest::ToggleSession,
            TrayRequest::CaptureRegion,
            TrayRequest::OpenSettings,
            TrayRequest::OpenHistory,
        ] {
            assert_eq!(legacy_command(request), None, "{request:?}");
        }
    }

    #[test]
    fn activate_opens_the_panel_and_other_events_are_not_commands() {
        assert_eq!(
            request_for_event(&TrayEvent::Activate { token: None }),
            Some(TrayRequest::OpenPanel)
        );
        assert_eq!(
            request_for_event(&TrayEvent::Activate {
                token: Some("token".to_owned())
            }),
            Some(TrayRequest::OpenPanel)
        );
        assert_eq!(
            command_for_event(&TrayEvent::Activate { token: None }),
            Some(TrayCommand::OpenPanel)
        );
        assert_eq!(request_for_event(&TrayEvent::MenuOpened), None);
        assert_eq!(request_for_event(&TrayEvent::HostChanged(true)), None);
        assert_eq!(request_for_event(&TrayEvent::HostChanged(false)), None);
        assert_eq!(command_for_event(&TrayEvent::MenuOpened), None);
        assert_eq!(command_for_event(&TrayEvent::HostChanged(true)), None);
    }

    #[test]
    fn icon_lifecycle_tracks_registration_and_removal() {
        let mut lifecycle = IconLifecycle::new();
        assert_eq!(lifecycle.state(), IconState::Pending);
        assert_eq!(lifecycle.registrations(), 0);

        lifecycle.observe(&TrayEvent::HostChanged(true));
        assert_eq!(lifecycle.state(), IconState::Registered);
        assert_eq!(lifecycle.registrations(), 1);

        // Reinicio de Explorer: el icono desaparece y Rune vuelve a registrarlo.
        lifecycle.observe(&TrayEvent::HostChanged(false));
        assert_eq!(lifecycle.state(), IconState::Pending);
        lifecycle.observe(&TrayEvent::HostChanged(true));
        assert_eq!(lifecycle.state(), IconState::Registered);
        assert_eq!(lifecycle.registrations(), 2);

        // Otros eventos no alteran el ciclo.
        lifecycle.observe(&TrayEvent::MenuOpened);
        lifecycle.observe(&TrayEvent::Menu(ID_OPEN_PANEL.to_owned()));
        assert_eq!(lifecycle.registrations(), 2);

        lifecycle.remove();
        assert_eq!(lifecycle.state(), IconState::Removed);
        lifecycle.observe(&TrayEvent::HostChanged(true));
        lifecycle.observe(&TrayEvent::HostChanged(false));
        assert_eq!(
            lifecycle.state(),
            IconState::Removed,
            "un icono retirado no vuelve a registrarse"
        );
        assert_eq!(lifecycle.registrations(), 2);
    }

    #[test]
    fn only_one_tray_host_can_be_acquired_at_a_time() {
        // Sin Explorer real: solo la exclusividad del registro lógico de iconos.
        let first = SingleTray::acquire().expect("primera adquisición");
        assert!(
            SingleTray::acquire().is_err(),
            "un segundo host debe rechazarse en lugar de duplicar el icono"
        );
        drop(first);
        let third = SingleTray::acquire().expect("tras liberar el dueño anterior");
        drop(third);
    }

    #[test]
    fn tray_status_builders_are_simple_copies() {
        let status = TrayStatus::new().with_session(true).with_captures(5);
        assert!(status.session_active);
        assert_eq!(status.captures, 5);
        assert_eq!(TrayStatus::default(), TrayStatus::new());
        assert!(!TrayStatus::new().session_active);
    }
}
