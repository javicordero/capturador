use crate::{
    batch::{self, Batch, Store},
    capture::capture_modes::{CaptureMode, capture},
    gallery::{self, Gallery},
    history::{ConfirmExplicitDeletion, HistoryEntry},
    history_runtime::{CleanupPreview, HistoryFilter, HistoryService},
    hotkey_host, pin_runtime, platform,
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
mod session;
mod settings_bridge;
mod shortcuts;
mod window;

pub use demo::{hud_spec, spec};
pub use run::run;
pub use session::{Hud, hud};
pub use window::{PANEL_SIZE, PANEL_SIZE_EXPANDED};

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
    hud_windows_options, panel_window_options, panel_windows_options, settings_windows_options,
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
    pub batch: Batch,
    pub busy: bool,
    pub message: String,
    pub preferences: Preferences,
    shortcuts: [Registration; ACTION_COUNT],
    /// Worker de captura que posee `busy` ahora mismo; `None` cuando `busy` es
    /// de otra operación (guardado, portapapeles, historial…). Sirve para no
    /// confundir una captura viva con una que murió sin avisar.
    capture_run: Option<CaptureRun>,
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
    hud: Option<AppHandle<Hud>>,
    gallery: Option<AppHandle<Gallery>>,
    /// Floating toast stack (AVI-01). `None` in headless/unit states.
    toast: Option<AppHandle<toast::ToastStack>>,
    settings: Option<AppHandle<settings::Settings>>,
    pins: Option<pin_runtime::PinHost<Self>>,
    tray: Option<tray_runtime::TrayHost>,
    history: Arc<Mutex<Option<HistoryService>>>,
    store: Arc<Mutex<Option<Store>>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PanelSecondary {
    Modes,
    Combine,
}
