//! Flujo de captura: worker, liveness, arranque y mensajes.
//!
//! Movido desde `ui.rs` sin cambios de lógica.

use super::*;

/// Why a capture cannot start right now, in the order `start_capture` checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CaptureRefusal {
    /// Another operation (capture, save, clipboard, history…) holds `busy`.
    Busy,
    /// The panel handle or its native window does not exist yet.
    NoRuntime,
}

/// Pure form of the guards at the top of `start_capture`.
pub(super) fn capture_refusal(
    busy: bool,
    has_handle: bool,
    has_panel: bool,
) -> Option<CaptureRefusal> {
    if busy {
        Some(CaptureRefusal::Busy)
    } else if !has_handle || !has_panel {
        Some(CaptureRefusal::NoRuntime)
    } else {
        None
    }
}

/// Si una captura puede dejar el panel oculto al terminar: solo cuando el
/// icono de bandeja se ve y permite volver a abrirlo.
pub(super) fn hides_panel_for_capture(tray_host_shown: Option<bool>) -> bool {
    tray_host_shown == Some(true)
}

/// Qué ventanas ocultas por la captura pueden mostrarse de nuevo al terminar.
///
/// Es la única política de restauración para éxito, error, cancelación y
/// pánico: el panel solo vuelve si su intención sigue siendo visible (nunca
/// tras el cierre del usuario); el HUD de sesión solo con sesión activa; el
/// resto (galería, HUD, pines) siempre. El foco no lo decide esto:
/// `restore_if` solo reactiva una ventana si el usuario no cambió de
/// aplicación durante la selección.
pub(super) fn restore_permitted(
    key: &str,
    panel: &crate::panel_state::PanelState,
    in_session: bool,
) -> bool {
    match key {
        "panel" => panel.is_visible() && !panel.was_hidden_by_user(),
        "session" => in_session,
        _ => true,
    }
}

/// Restaura las ventanas ocultas por una captura y decide si su
/// actualización tardía todavía puede tocar el estado.
///
/// `restore` se ejecuta siempre, también cuando la generación ya cambió por
/// una recuperación de captura colgada: dejar ventanas ocultas es peor que
/// descartar la actualización. Se llama una sola vez por captura y
/// `restore_if` conserva el foco del usuario si cambió de aplicación.
pub(super) fn restore_then_update(generation_matches: bool, restore: impl FnOnce()) -> bool {
    restore();
    generation_matches
}

/// Gracia entre el fin del worker de captura y la recuperación de su ranura.
///
/// Cubre la carrera normal: el worker termina, su actualización de fin ya está
/// encolada y se drena en el mismo turno. Solo se recupera si pasó más que esto
/// sin que llegara, señal de que la actualización se perdió (medido en una
/// instancia viva: panel atascado en «Capturando.» con el hilo muerto).
pub(super) const CAPTURE_STALE_GRACE: Duration = Duration::from_millis(750);

/// Señal de vida del worker de una captura.
#[derive(Debug)]
pub(super) struct CaptureLiveness {
    pub(super) running: AtomicBool,
    pub(super) ended_at: Mutex<Option<Instant>>,
}

impl CaptureLiveness {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            running: AtomicBool::new(true),
            ended_at: Mutex::new(None),
        })
    }

    pub(super) fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    /// Tiempo desde que el worker terminó; `now` se inyecta para probarlo.
    pub(super) fn ended_ago(&self, now: Instant) -> Option<Duration> {
        let ended = self.ended_at.lock().ok()?;
        ended.map(|at| now.saturating_duration_since(at))
    }

    /// Marca el fin una sola vez; lo llama el guard del worker.
    pub(super) fn mark_ended(&self) {
        if let Ok(mut ended) = self.ended_at.lock()
            && ended.is_none()
        {
            *ended = Some(Instant::now());
        }
        self.running.store(false, Ordering::Release);
    }
}

/// Guard del worker: marca el fin al soltarse, también si el hilo se desenrolla.
struct CaptureWorker(Arc<CaptureLiveness>);

impl Drop for CaptureWorker {
    fn drop(&mut self) {
        self.0.mark_ended();
    }
}

/// Una captura en vuelo y la generación que la identifica.
pub(super) struct CaptureRun {
    pub(super) generation: u64,
    pub(super) liveness: Arc<CaptureLiveness>,
}

impl State {
    pub fn capture_mode(&mut self, mode: CaptureMode) {
        self.start_capture(mode, false);
    }
    /// Ends a capture that never reached its worker thread: `capturing` must
    /// not stay set, or the panel ignores toggles/tray clicks and disables
    /// auto-hide until another capture is attempted (REV-01).
    pub(super) fn end_capture_without_worker(&mut self, message: Option<String>) {
        self.resume_toast_after_capture();
        self.busy = false;
        self.retry_pending_history_refresh();
        if let Some(message) = message {
            self.message = message;
        }
        self.apply_panel(crate::panel_state::Event::CaptureFinished);
        self.sync_hud_visibility();
    }
    /// `true` si `busy` lo puso una captura cuyo worker ya terminó y su
    /// actualización de fin no llegó en `CAPTURE_STALE_GRACE`.
    ///
    /// Medido en una instancia viva: panel atascado en «Capturando.» con el
    /// hilo `hotkey-host` vivo y ningún `capturador-capture`. Sin esta
    /// comprobación, esa pérdida deja el atajo ignorado hasta reiniciar.
    pub(super) fn stale_capture(&self, now: Instant) -> bool {
        let Some(run) = &self.capture_run else {
            return false;
        };
        !run.liveness.is_running()
            && run
                .liveness
                .ended_ago(now)
                .is_some_and(|ago| ago >= CAPTURE_STALE_GRACE)
    }
    /// Libera una captura colgada y desautoriza sus actualizaciones tardías.
    fn recover_stale_capture(&mut self) {
        self.resume_toast_after_capture();
        let ended = self.capture_run.take();
        self.capture_generation = self.capture_generation.wrapping_add(1);
        self.busy = false;
        if self.panel_visibility.is_capturing() {
            self.apply_panel(crate::panel_state::Event::CaptureFinished);
        }
        let generation = ended.map_or(0, |run| run.generation);
        self.message = format!("Se liberó la captura {generation} que no terminó; reintentando.");
        eprintln!("capturador: captura {generation} colgada liberada al pulsar de nuevo");
    }
    /// Pide el sonido de obturador solo cuando la captura terminó con imagen
    /// nueva: `Ok(None)` es cancelación y `Err` un fallo. La recuperación de
    /// un pánico ni siquiera llega a este helper (otra rama de `catch_unwind`).
    ///
    /// `play` es la costura inyectable de las pruebas; el camino real pasa
    /// `crate::sound::play_capture`, que no bloquea.
    pub(super) fn request_capture_sound<T, E>(
        outcome: &Result<Option<T>, E>,
        enabled: bool,
        play: &mut dyn FnMut(),
    ) -> bool {
        matches!(outcome, Ok(Some(_))) && crate::sound::request_capture(enabled, play)
    }
    pub(super) fn confirm_session_start(
        &mut self,
        start_session: bool,
        result: &Result<Option<batch::Capture>, String>,
    ) {
        if start_session && matches!(result, Ok(Some(_))) && !self.batch.in_session() {
            self.begin_session();
        }
    }

    pub(super) fn start_capture(&mut self, mode: CaptureMode, start_session: bool) {
        if let Some(CaptureRefusal::Busy) =
            capture_refusal(self.busy, self.handle.is_some(), self.panel.is_some())
        {
            if self.stale_capture(Instant::now()) {
                // El worker anterior terminó y su actualización de fin no llegó:
                // sin esto, cada pulsación posterior se ignoraría para siempre.
                self.recover_stale_capture();
            } else {
                self.message =
                    crate::i18n::tr(self.preferences.language, "message.capture_in_progress")
                        .into();
                return;
            }
        }
        // Una captura deja solo el aviso: si el panel estaba abierto se oculta
        // ahora y no se restaura al terminar. AutoHide es la única razón que no
        // es del usuario y que el estado acepta para ocultarlo; no marca la
        // ocultación como intención del usuario. Sin icono de bandeja visible
        // (GNOME sin extensión) el panel vuelve al terminar: si no, la app
        // quedaría sin ninguna ventana a la que volver.
        if let Some(tray) = &self.tray {
            self.tray_host_shown = tray.host_shown();
        }
        if self.panel_visibility.is_visible() && hides_panel_for_capture(self.tray_host_shown) {
            self.apply_panel(crate::panel_state::Event::HideRequested(
                crate::panel_state::Reason::AutoHide,
            ));
        }
        self.apply_panel(crate::panel_state::Event::CaptureStarted);
        // La tarjeta de sesión se oculta en cuanto empieza la captura para no
        // tapar la selección; vuelve al terminar si la sesión sigue activa.
        self.sync_hud_visibility();
        let (Some(handle), Some(panel)) = (self.handle.clone(), self.panel.as_ref()) else {
            self.end_capture_without_worker(None);
            return;
        };
        let append = self.batch.in_session();
        let expected_sequence = crate::clipboard::sequence();
        let hud = self.hud_native.as_ref().filter(|_| self.batch.in_session());
        let gallery = self.gallery_native.as_ref();
        let toast = self.toast_native.as_ref();
        // El aviso de capturas también desaparece durante la captura y su
        // reloj se congela hasta que termine o se cancele.
        self.pause_toast_for_capture();
        crate::platform::capture::diag_mark_external("t_hide_start");
        let visibility = match platform::CaptureVisibility::hide_windows(
            std::iter::once(panel)
                .chain(hud)
                .chain(gallery)
                .chain(toast),
        ) {
            Ok(visibility) => visibility,
            Err(e) => {
                self.end_capture_without_worker(Some(e));
                return;
            }
        };
        crate::platform::capture::diag_mark_external("t_hide_done");
        self.capture_generation = self.capture_generation.wrapping_add(1);
        let generation = self.capture_generation;
        let liveness = CaptureLiveness::new();
        self.capture_run = Some(CaptureRun {
            generation,
            liveness: liveness.clone(),
        });
        self.busy = true;
        self.message = match mode {
            CaptureMode::Region => {
                crate::i18n::tr(self.preferences.language, "message.capture_region")
            }
            CaptureMode::Window => {
                crate::i18n::tr(self.preferences.language, "message.capture_window")
            }
            CaptureMode::Monitor => {
                crate::i18n::tr(self.preferences.language, "message.capture_monitor")
            }
            CaptureMode::Primary => {
                crate::i18n::tr(self.preferences.language, "message.capture_primary")
            }
            CaptureMode::Desktop => {
                crate::i18n::tr(self.preferences.language, "message.capture_desktop")
            }
        }
        .into();
        crate::platform::capture::keep_hdr_original(self.preferences.keep_hdr_original);
        let store = self.store.clone();
        let restore_after_capture = visibility.clone();
        let restore_on_panic = visibility.clone();
        let worker = thread::Builder::new()
            .name("capturador-capture".into())
            .spawn(move || {
                let _worker = CaptureWorker(liveness);
                let mut hdr_original = None;
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    // `hide_windows` ya ocultó todas las ventanas propias y
                    // confirmó una sola composición antes de llegar aquí: la
                    // captura no puede verlas y no hace falta otra espera.
                    #[cfg(target_os = "linux")]
                    let result = if mode == CaptureMode::Region {
                        super::scroll::region(&handle)
                    } else {
                        capture(mode)
                    };
                    #[cfg(not(target_os = "linux"))]
                    let result = capture(mode);
                    // Restore surfaces before PNG/clipboard work; the snapshot no longer needs them hidden.
                    handle.update(move |s, _| {
                        // La restauración no depende de la generación: una
                        // recuperación de captura colgada la cambia y no puede
                        // dejar las ventanas ocultas.
                        restore_after_capture.restore_if(|window| {
                            restore_permitted(
                                window.key(),
                                &s.panel_visibility,
                                s.batch.in_session(),
                            )
                        });
                        s.resume_toast_after_capture();
                    });
                    result.and_then(|selected| {
                        selected
                            .map(|mut region| {
                                let hdr = region.hdr.take();
                                let mut store = store.lock().map_err(|e| e.to_string())?;
                                if store.is_none() {
                                    *store = Some(Store::new()?);
                                }
                                let item = store.as_mut().unwrap().record(
                                    region.width,
                                    region.height,
                                    region.rgba,
                                )?;
                                hdr_original = hdr.map(|image| (image, item.path.clone()));
                                Ok(item)
                            })
                            .transpose()
                    })
                }));
                match outcome {
                    Ok(result) => handle.update(move |s, _| {
                        if s.capture_generation != generation {
                            return;
                        }
                        s.capture_run = None;
                        s.busy = false;
                        s.apply_panel(crate::panel_state::Event::CaptureFinished);
                        // Confirmación discreta: solo el éxito con imagen nueva
                        // suena; cancelar, fallar y un pánico se quedan mudos.
                        let mut play = crate::sound::play_capture;
                        Self::request_capture_sound(
                            &result,
                            s.preferences.capture_sound,
                            &mut play,
                        );
                        s.confirm_session_start(start_session, &result);
                        match result {
                            Ok(Some(item)) => {
                                // A capture outside a session replaces the
                                // batch (and a new session empties it), so the
                                // AVI-01: the floating toast replaces the
                                // automatic gallery. Copy the metadata before
                                // `complete` consumes the capture.
                                let session = s.batch.in_session();
                                let (id, path, created, dimensions) =
                                    (item.id, item.path.clone(), item.created, item.dimensions);
                                s.batch.complete(item, append);
                                s.sync_hud();
                                s.sync_gallery();
                                s.show_toast(id, path, created, dimensions, session);
                                s.publish(expected_sequence);
                            }
                            Ok(None) => {
                                s.message =
                                    "Captura cancelada. Lote y portapapeles intactos.".into()
                            }
                            Err(e) => {
                                s.message = crate::i18n::trf(
                                    s.preferences.language,
                                    "message.capture_failed",
                                    &[("error", &e.to_string())],
                                )
                            }
                        }
                        s.sync_hud_visibility();
                        s.retry_pending_history_refresh();
                    }),
                    Err(_) => handle.update(move |s, _| {
                        let current =
                            restore_then_update(s.capture_generation == generation, || {
                                restore_on_panic.restore_if(|window| {
                                    restore_permitted(
                                        window.key(),
                                        &s.panel_visibility,
                                        s.batch.in_session(),
                                    )
                                });
                                s.resume_toast_after_capture();
                            });
                        if !current {
                            return;
                        }
                        s.capture_run = None;
                        s.busy = false;
                        s.retry_pending_history_refresh();
                        s.apply_panel(crate::panel_state::Event::CaptureFinished);
                        s.message =
                            crate::i18n::tr(s.preferences.language, "message.selector_failed")
                                .into();
                        s.sync_hud_visibility();
                    }),
                }
                // El aviso y el portapapeles no esperan al original HDR: el PNG
                // ya está completo y el `.jxr` aparece al terminar.
                if let Some((image, png)) = hdr_original
                    && let Err(error) = crate::platform::capture::write_hdr_original(&image, &png)
                {
                    handle.update(move |s, _| {
                        s.message = crate::i18n::trf(
                            s.preferences.language,
                            "message.hdr_original_failed",
                            &[("error", &error)],
                        );
                    });
                }
            });
        if let Err(e) = worker {
            self.capture_run = None;
            visibility.restore();
            self.end_capture_without_worker(Some(crate::i18n::trf(
                self.preferences.language,
                "message.selector_start_failed",
                &[("error", &e.to_string())],
            )));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel_state::{Event, PanelState, Reason};

    #[test]
    fn only_a_visible_tray_icon_lets_a_capture_hide_the_panel() {
        assert!(hides_panel_for_capture(Some(true)));
        assert!(!hides_panel_for_capture(Some(false)));
        assert!(!hides_panel_for_capture(None));
    }

    #[test]
    fn a_visible_panel_is_restored_even_outside_a_session() {
        assert!(restore_permitted("panel", &PanelState::new(true), false));
    }

    #[test]
    fn a_panel_closed_by_the_user_is_never_restored() {
        let mut panel = PanelState::new(true);
        panel.apply(Event::HideRequested(Reason::CloseButton));
        assert!(!restore_permitted("panel", &panel, true));
    }

    #[test]
    fn a_panel_hidden_by_auto_hide_stays_hidden() {
        let mut panel = PanelState::new(true);
        panel.set_auto_hide(true);
        panel.apply(Event::FocusLost);
        assert!(!restore_permitted("panel", &panel, true));
    }

    #[test]
    fn the_session_hud_returns_only_with_an_active_session() {
        let panel = PanelState::new(true);
        assert!(restore_permitted("session", &panel, true));
        assert!(!restore_permitted("session", &panel, false));
    }

    #[test]
    fn gallery_hud_pins_and_toast_always_return() {
        let panel = PanelState::new(false);
        for key in ["gallery", "hud", "pin", "toast"] {
            assert!(restore_permitted(key, &panel, false), "{key}");
        }
    }

    /// Doble de las ventanas ocultas: cuenta cuántas veces se restauran.
    #[derive(Default)]
    struct MockWindows {
        restored: std::cell::Cell<usize>,
    }

    impl MockWindows {
        fn restore_if(&self, _permitted: impl Fn(&rune::WindowHandle) -> bool) {
            self.restored.set(self.restored.get() + 1);
        }
    }

    /// La recuperación de una captura colgada cambia la generación; la
    /// actualización tardía ya no puede tocar el estado, pero sí debe
    /// devolver las ventanas ocultas.
    #[test]
    fn a_recovered_capture_still_restores_its_windows_exactly_once() {
        let windows = MockWindows::default();
        let current = restore_then_update(false, || windows.restore_if(|_| true));
        assert!(!current, "una generación vieja no aplica la actualización");
        assert_eq!(
            windows.restored.get(),
            1,
            "las ventanas ocultas vuelven aunque la generación ya no sea la vigente"
        );
    }

    /// Con la generación vigente la restauración también ocurre una sola vez
    /// y la actualización se aplica.
    #[test]
    fn a_current_capture_restores_its_windows_once_and_applies() {
        let windows = MockWindows::default();
        let current = restore_then_update(true, || windows.restore_if(|_| true));
        assert!(current);
        assert_eq!(windows.restored.get(), 1);
    }
}
