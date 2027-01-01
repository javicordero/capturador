use crate::{
    batch::{self, Batch, Store},
    gallery::{self, Gallery},
    history::{ConfirmExplicitDeletion, HistoryEntry},
    history_runtime::{CleanupPreview, HistoryFilter, HistoryService},
    hotkey_host, pin_runtime, platform,
    platform::capture::{CaptureMode, capture},
    preferences::{self, Preferences, Theme},
    printscreen, settings, toast, tray_runtime,
};
use rune::{
    Align, App, AppHandle, AppSpec, Chord, FileDialogOptions, MessageButton, MessageDialog,
    OverlayPlacement, RunOptions, ScreenEdge, Shortcut, ShortcutError, ShortcutId, TextEdit, Tx,
    WindowGeometry, WindowHandle, WindowOptions, WindowSpec, WindowsWindowOptions,
};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
mod batch_actions;
mod capture_flow;
mod clipboard_output;
mod demo;
mod gallery_actions;
mod history_panel;
mod hotkey_diag;
mod notices;
mod panel;
mod printscreen_setting;
mod run;
mod save;
#[cfg(target_os = "linux")]
pub(crate) mod scroll;
mod session;
mod settings_bridge;
mod shortcuts;
mod window;

pub use demo::{hud_spec, spec};
pub use run::run;
pub use session::{Hud, hud};
pub use window::{PANEL_SIZE, PANEL_SIZE_EXPANDED, panel_window_options};

use capture_flow::CaptureRun;
#[cfg(test)]
use demo::{DemoChoice, DemoHook, demo_hook};
use demo::{apply_demo, demo_hook_with_env, demo_preferences, demo_toast_count};
use hotkey_diag::run_hotkey_diagnostic;
#[cfg(test)]
use hotkey_diag::{describe_shortcut_action, shortcut_action_for};
use panel::{auto_hide_on_blur, panel_geometry, panel_visibility};
use settings_bridge::settings_callback;
use shortcuts::*;
use window::{
    GALLERY_WINDOW_RADIUS, HUD_SIZE, HUD_WINDOW_RADIUS, PANEL_EDGE_INSET, PANEL_EDGE_MARGIN,
    PANEL_MIN_SIZE, PANEL_THUMB_CACHE_LIMIT, PANEL_WINDOW_RADIUS, hud_window_options,
    hud_windows_options, panel_windows_options, settings_windows_options,
};

#[cfg(test)]
mod tests;
use capture_flow::capture_refusal;
#[cfg(test)]
use capture_flow::{CAPTURE_STALE_GRACE, CaptureLiveness, CaptureRefusal};
#[cfg(test)]
use history_panel::{cleanup_guard, preview_history};
#[cfg(test)]
use notices::{session_notice_key, session_notice_text, toast_capture, toast_session_notice};
#[cfg(test)]
use panel::{apply_panel_scale, bottom_right_position, should_auto_hide};
#[cfg(test)]
use printscreen_setting::{
    PrintScreenChange, mirror_record, previous_from_backup, printscreen_change_notice,
    printscreen_write_confirmed, reconcile_notice, verify_restore,
};
#[cfg(test)]
use settings_bridge::apply_settings_action;

#[derive(Default)]
pub struct State {
    #[cfg(target_os = "linux")]
    scroll: Option<scroll::Controls>,
    pub batch: Batch,
    pub busy: bool,
    /// La exclusión admite un único propietario. Un token tardío no puede
    /// liberar una operación que ya lo sustituyó.
    busy_op: Option<u64>,
    history_refresh_pending: bool,
    next_busy_op: u64,
    pub message: String,
    pub preferences: Preferences,
    shortcuts: [Registration; ACTION_COUNT],
    /// Worker de captura que posee `busy` ahora mismo; `None` cuando `busy` es
    /// de otra operación (guardado, portapapeles, historial…). Sirve para no
    /// confundir una captura viva con una que murió sin avisar.
    capture_run: Option<CaptureRun>,
    /// Generación del refuerzo de atajos en KDE: un resultado tarde no puede
    /// pisar un re-registro posterior.
    #[cfg(target_os = "linux")]
    kde_shortcut_generation: u64,
    /// Generación de la captura vigente: una actualización tardía de un worker
    /// anterior no puede limpiar el `busy` de una captura nueva.
    capture_generation: u64,
    /// Registro vivo de cada atajo (ventana de Rune o hilo propio). Se comparte
    /// con el callback de Ajustes, que re-registra desde otro hilo.
    live_hotkeys: Arc<Mutex<LiveHotkeys>>,
    history_entries: Vec<HistoryEntry>,
    history_selected: BTreeSet<u64>,
    history_notice: String,
    history_preview: Option<CleanupPreview>,
    pub history_edit: TextEdit,
    history_filter: HistoryFilter,
    printscreen: Option<printscreen::SnippingState>,
    printscreen_policy: Option<printscreen::Policy>,
    printscreen_notice: String,
    /// Deadline of the non-blocking delivery check after changing Print
    /// Screen; `None` when not waiting (PS-LIVE-01: registro no es entrega).
    printscreen_delivery_deadline: Option<std::time::Instant>,
    /// Generación de la comprobación de entrega: un trabajador viejo no puede
    /// caducar una comprobación nueva.
    printscreen_delivery_generation: u64,
    /// Resultado visible de la comprobación de entrega.
    printscreen_delivery: settings::PrintScreenDelivery,
    /// Último registro canónico leído, para estado, respaldo y desajuste.
    printscreen_record: Option<printscreen::Record>,
    /// El valor actual no es ni el escrito por Capturador ni el previo.
    printscreen_mismatch: bool,
    /// Valor actual en crudo, para explicar el desajuste.
    printscreen_current: Option<u32>,

    /// Reconciliación de Impr Pant al arrancar: una sola vez por ejecución.
    /// Nunca toma la tecla; solo mantiene o libera lo que ya es de Capturador.
    printscreen_reconciled: bool,
    /// Arranque de bandeja, atajos y estado ya ejecutado (una sola vez por
    /// proceso, tanto desde `on_ready` como desde el arranque en segundo plano).
    startup_done: bool,
    prefs_path: Option<PathBuf>,
    /// Copia compartida con el callback de Ajustes. El panel la actualiza al
    /// cambiar el destino para que un guardado posterior no lo borre.
    shared_preferences: Option<Arc<Mutex<Preferences>>>,
    pub panel_selected: BTreeSet<u64>,
    panel_secondary: Option<PanelSecondary>,
    /// Single source of truth for panel visibility (X must stay hidden).
    panel_visibility: crate::panel_state::PanelState,
    /// Keyboard activation policy: NoActivate until the user clicks.
    panel_activation: crate::panel_activation::PanelActivationPolicy,
    thumbs: std::cell::RefCell<crate::panel_thumbs::Thumbs>,
    thumb_scale: f32,
    panel: Option<WindowHandle>,
    hud_native: Option<WindowHandle>,
    gallery_native: Option<WindowHandle>,
    /// Native window of the floating toast (AVI-01); `None` until `on_created`.
    toast_native: Option<WindowHandle>,
    /// Native window of Ajustes; `None` until its (hidden) window is created.
    settings_native: Option<WindowHandle>,
    handle: Option<AppHandle<Self>>,
    hud: Option<session::HudHost>,
    gallery: Option<AppHandle<Gallery>>,
    gallery_open: bool,
    /// Floating toast stack (AVI-01). `None` in headless/unit states.
    toast: Option<notices::ToastHost>,
    settings: Option<AppHandle<settings::Settings>>,
    pins: Option<pin_runtime::PinHost<Self>>,
    tray: Option<tray_runtime::TrayHost>,
    /// Último estado conocido del host de bandeja; `None` sin bandeja o mientras se desconoce.
    /// Sin un icono visible el panel es la única vía de vuelta y no se oculta al capturar.
    tray_host_shown: Option<bool>,
    history: Arc<Mutex<Option<HistoryService>>>,
    store: Arc<Mutex<Option<Store>>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PanelSecondary {
    Modes,
    Combine,
}

/// Token RAII de una operación que ocupa `busy`.
///
/// Al soltarse (fin normal, error o pánico) libera su operación. En el hilo de
/// UI se puede cerrar antes con [`State::finish_op`] para no reencolar nada.
pub struct BusyOp {
    id: u64,
    release: Option<Box<dyn FnOnce() + Send>>,
}

impl BusyOp {
    fn new(id: u64, release: impl FnOnce() + Send + 'static) -> Self {
        Self {
            id,
            release: Some(Box::new(release)),
        }
    }
    pub fn id(&self) -> u64 {
        self.id
    }
    fn disarm(&mut self) {
        self.release = None;
    }
}

impl Drop for BusyOp {
    fn drop(&mut self) {
        if let Some(release) = self.release.take() {
            release();
        }
    }
}

impl State {
    /// Marca una operación nueva si `busy` está libre. Devuelve el guard que
    /// la libera al soltarse, también durante el desenrollado de un pánico.
    pub fn begin_op(&mut self) -> Option<BusyOp> {
        if self.busy {
            return None;
        }
        let id = self.next_busy_op;
        self.next_busy_op = self.next_busy_op.wrapping_add(1);
        self.busy_op = Some(id);
        self.busy = true;
        let handle = self.handle.clone();
        Some(BusyOp::new(id, move || {
            if let Some(handle) = handle {
                handle.update(move |s, _| s.end_op(id));
            }
        }))
    }
    fn end_op(&mut self, id: u64) {
        if self.busy_op == Some(id) {
            self.busy_op = None;
            self.busy = false;
            self.retry_pending_history_refresh();
        }
    }

    /// Al encadenar operaciones, la continuación tiene prioridad sobre
    /// cualquier lectura de historial pendiente (p. ej. publicar un lote).
    fn finish_then(&mut self, mut op: BusyOp, next: impl FnOnce(&mut Self)) {
        op.disarm();
        if self.busy_op != Some(op.id()) {
            return;
        }
        self.busy_op = None;
        self.busy = false;
        next(self);
        self.retry_pending_history_refresh();
    }

    pub fn finish_op(&mut self, op: BusyOp) {
        self.finish_then(op, |_| {});
    }
}

#[cfg(test)]
mod busy_guard_tests {
    use super::*;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::atomic::AtomicBool;

    #[test]
    fn busy_op_releases_on_panic() {
        let released = Arc::new(AtomicBool::new(false));
        let flag = released.clone();
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            let _op = BusyOp::new(7, move || flag.store(true, Ordering::SeqCst));
            panic!("fallo simulado");
        }));
        assert!(outcome.is_err(), "el pánico se propaga");
        assert!(
            released.load(Ordering::SeqCst),
            "el guard libera al desenrollarse"
        );
    }

    #[test]
    fn busy_op_releases_on_error() {
        let released = Arc::new(AtomicBool::new(false));
        let flag = released.clone();
        let outcome = (|| -> Result<(), &'static str> {
            let _op = BusyOp::new(8, move || flag.store(true, Ordering::SeqCst));
            Err("fallo simulado")
        })();
        assert_eq!(outcome, Err("fallo simulado"));
        assert!(
            released.load(Ordering::SeqCst),
            "el guard libera al salir por error"
        );
    }

    #[test]
    fn begin_op_derives_busy_and_is_exclusive() {
        let mut state = State::default();
        assert!(!state.busy);
        let op = state.begin_op().expect("libre");
        assert!(state.busy);
        assert!(state.begin_op().is_none(), "busy es una sola operación");
        state.finish_op(op);
        assert!(!state.busy, "sin operaciones vivas busy se apaga");
    }

    #[test]
    fn a_stale_token_cannot_release_a_later_operation() {
        let mut state = State::default();
        let first = state.begin_op().expect("libre");
        let first_id = first.id();
        state.finish_op(first);
        assert!(!state.busy);

        let second = state.begin_op().expect("libre otra vez");
        state.end_op(first_id);
        assert!(state.busy, "el token viejo no libera la operación nueva");
        state.finish_op(second);
        assert!(!state.busy);
    }
}
