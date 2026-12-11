//! Puente entre el panel y la ventana de Ajustes, y guardado de preferencias.
//!
//! La lógica vive aquí desde el refactor de `ui.rs`; F3 añade la transacción de
//! Impr Pant cuando Ajustes cambia el atajo de captura.

use super::*;
use std::sync::{Condvar, OnceLock};

impl State {
    pub fn is_dark(&self, system_dark: bool) -> bool {
        settings::resolve_theme_for(self.preferences.theme, system_dark).dark()
    }
    pub fn open_settings(&mut self) {
        self.refresh_printscreen();
        self.sync_settings_status();
        self.apply_panel(crate::panel_state::Event::SettingsOpened);
        if let Some(settings) = &self.settings {
            settings.open();
        }
    }
    /// Snapshot of what the settings window may show or disable. It is a
    /// best-effort copy: every action is re-validated here on the panel.
    pub(super) fn runtime_status(&self) -> settings::RuntimeStatus {
        let startup = crate::startup::status();
        let startup_enabled = startup.is_enabled();
        settings::RuntimeStatus {
            history_entries: self.history_entries.len(),
            history_selected_ids: self.history_selected.iter().copied().collect(),
            history_notice: self.history_notice.clone(),
            history_has_preview: self.history_preview.is_some(),
            hotkey_status: self.shortcut_status(),
            busy: self.busy,
            startup_enabled,
            printscreen_status: self.printscreen_status_label(),
            printscreen_summary: self
                .printscreen
                .as_ref()
                .map(printscreen::SnippingState::summary),
            printscreen_needs_fix: self.printscreen_needs_fix(),
            printscreen_can_revert: self.printscreen_can_revert(),
            printscreen_notice: self.printscreen_notice.clone(),
            // Solo se publica la alternativa si su registro real existe.
            alternate_capture: self.alternate_capture().is_some(),
            printscreen_previous: self.preferences.printscreen_previous,
            printscreen_was_present: self.preferences.printscreen_was_present,
            printscreen_written: self.preferences.printscreen_written_value,
            printscreen_current: self.printscreen_current,
            printscreen_origin: self.preferences.printscreen_origin,
            printscreen_mismatch: self.printscreen_mismatch,
            printscreen_backup_incomplete: self.printscreen_backup_incomplete(),
            printscreen_delivery: self.printscreen_delivery,
            printscreen_registration_failed: self.capture_registration_failed(),
            ..settings::RuntimeStatus::default()
        }
    }
    /// Pushes the current history state to the settings window, if it
    /// exists. Nested `AppHandle::update` calls are queued, not blocking.
    pub(super) fn sync_settings_status(&self) {
        let Some(settings) = &self.settings else {
            return;
        };
        let status = self.runtime_status();
        let policy_blocked = self.printscreen_policy_blocked();
        settings.update(move |s, _| {
            s.set_status(status);
            s.set_printscreen_policy_blocked(policy_blocked);
        });
    }
    pub(super) fn save_preferences(&mut self) -> Result<(), String> {
        let Some(path) = self.prefs_path.clone() else {
            return Err("No se pudo determinar la ruta de preferencias.".into());
        };
        let Some(handle) = self.handle.clone() else {
            // Sin bucle de eventos (pruebas/headless) no hay a quién avisar
            // después: se escribe en el acto.
            return self.save_preferences_now(&path);
        };
        let Some(writer) = preferences_writer() else {
            return self.save_preferences_now(&path);
        };
        // El panel y Ajustes comparten documento: publicar antes de encolar
        // evita que un guardado posterior de Ajustes, hecho sobre su copia
        // vieja, borre cambios del panel (p. ej. el respaldo de Impr Pant).
        self.publish_shared_preferences();
        self.sync_settings_preferences();
        let language = self.preferences.language;
        writer.submit(
            path,
            self.preferences.clone(),
            Some(Box::new(move |outcome| {
                if let Err(error) = outcome {
                    // Un fallo de escritura no puede quedar oculto: el panel
                    // muestra el mismo aviso que daba el guardado síncrono.
                    handle.update(move |s, _| {
                        s.message =
                            crate::i18n::trf(language, "message.save_failed", &[("error", &error)]);
                    });
                }
            })),
        );
        Ok(())
    }
    /// Guardado síncrono de respaldo: solo cuando no hay hilo de UI o no se
    /// pudo arrancar el escritor en segundo plano.
    fn save_preferences_now(&mut self, path: &std::path::Path) -> Result<(), String> {
        preferences::save(path, &self.preferences).map_err(|error| error.to_string())?;
        self.publish_shared_preferences();
        self.sync_settings_preferences();
        Ok(())
    }
    fn sync_settings_preferences(&self) {
        if let Some(settings) = &self.settings {
            let prefs = self.preferences.clone();
            settings.update(move |s, _| s.sync(prefs));
        }
    }
    /// Copies the panel's preferences into the document shared with Settings.
    pub(super) fn publish_shared_preferences(&self) {
        if let Some(shared) = &self.shared_preferences
            && let Ok(mut guard) = shared.lock()
        {
            *guard = self.preferences.clone();
        }
    }
}

// ---------------------------------------------------------------------------
// Guardado de preferencias en segundo plano
// ---------------------------------------------------------------------------

type SaveOutcome = Result<(), String>;
type SaveCompletion = Box<dyn FnOnce(SaveOutcome) + Send>;
type SaveIo = Arc<dyn Fn(&std::path::Path, &Preferences) -> SaveOutcome + Send + Sync>;

struct SaveJob {
    preferences: Preferences,
    completions: Vec<SaveCompletion>,
}

#[derive(Default)]
struct SaveQueue {
    pending: std::collections::BTreeMap<PathBuf, SaveJob>,
    stopping: bool,
}

/// Escritor de preferencias con coalescencia por ruta.
///
/// Un solo hilo escribe. Mientras tanto, el estado pendiente de cada ruta se
/// reemplaza por el más reciente (último estado gana), de modo que varias
/// escrituras rápidas se funden en una final sin perderla. La escritura sigue
/// siendo la de [`preferences::save`]: temporal + rename, así que un fallo
/// nunca borra el archivo válido anterior.
struct PreferencesWriter {
    shared: Arc<(Mutex<SaveQueue>, Condvar)>,
    worker: Option<thread::JoinHandle<()>>,
}

impl PreferencesWriter {
    fn start() -> std::io::Result<Self> {
        Self::start_with(Arc::new(|path, preferences| {
            preferences::save(path, preferences).map_err(|error| error.to_string())
        }))
    }

    fn start_with(io: SaveIo) -> std::io::Result<Self> {
        let shared = Arc::new((Mutex::new(SaveQueue::default()), Condvar::new()));
        let worker_shared = shared.clone();
        let worker = thread::Builder::new()
            .name("capturador-preferences".into())
            .spawn(move || preferences_worker(worker_shared, io))?;
        Ok(Self {
            shared,
            worker: Some(worker),
        })
    }

    /// Encola el estado más reciente de `path`. Si ya había uno pendiente, se
    /// sustituye y sus avisos se encadenan a esta escritura.
    fn submit(&self, path: PathBuf, preferences: Preferences, completion: Option<SaveCompletion>) {
        let (lock, wake) = &*self.shared;
        let mut queue = lock.lock().unwrap_or_else(|error| error.into_inner());
        let mut completions = queue
            .pending
            .remove(&path)
            .map(|job| job.completions)
            .unwrap_or_default();
        if let Some(completion) = completion {
            completions.push(completion);
        }
        queue.pending.insert(
            path,
            SaveJob {
                preferences,
                completions,
            },
        );
        wake.notify_one();
    }
}

impl Drop for PreferencesWriter {
    fn drop(&mut self) {
        let (lock, wake) = &*self.shared;
        if let Ok(mut queue) = lock.lock() {
            queue.stopping = true;
            wake.notify_all();
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn preferences_worker(shared: Arc<(Mutex<SaveQueue>, Condvar)>, io: SaveIo) {
    loop {
        let (path, job) = {
            let (lock, wake) = &*shared;
            let mut queue = lock.lock().unwrap_or_else(|error| error.into_inner());
            while queue.pending.is_empty() && !queue.stopping {
                queue = wake.wait(queue).unwrap_or_else(|error| error.into_inner());
            }
            if queue.pending.is_empty() {
                return;
            }
            let path = queue
                .pending
                .keys()
                .next()
                .cloned()
                .expect("hay un pendiente");
            let job = queue.pending.remove(&path).expect("existe");
            (path, job)
        };
        // Un fallo inesperado del propio escritor no puede matar al hilo ni
        // dejar sin aviso a quien esperaba la escritura.
        let outcome =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| io(&path, &job.preferences)))
                .unwrap_or_else(|_| {
                    Err("El guardado de preferencias falló inesperadamente.".into())
                });
        for completion in job.completions {
            let outcome = outcome.clone();
            // Un aviso que entre en pánico no puede tumbar al escritor y dejar
            // sin guardar los cambios siguientes.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| completion(outcome)));
        }
    }
}

/// Escritor compartido por panel y Ajustes: una sola ruta real, un solo hilo.
fn preferences_writer() -> Option<&'static PreferencesWriter> {
    static WRITER: OnceLock<Option<PreferencesWriter>> = OnceLock::new();
    WRITER
        .get_or_init(|| match PreferencesWriter::start() {
            Ok(writer) => Some(writer),
            Err(error) => {
                eprintln!("capturador: no se pudo iniciar el guardado de preferencias: {error}");
                None
            }
        })
        .as_ref()
}

pub(super) fn apply_settings_action(prefs: &mut Preferences, action: &settings::SettingsAction) {
    use settings::SettingsAction as Action;
    match action {
        Action::SetTheme(theme) => prefs.theme = *theme,
        Action::SetLanguage(language) => prefs.language = *language,
        Action::SetAutoHidePanel(on) => prefs.auto_hide_panel = *on,
        Action::SetCaptureSound(on) => prefs.capture_sound = *on,
        Action::SetHistoryRetention(retention) => prefs.history_retention = *retention,
        Action::SetHotkey { field, value } => match field {
            settings::HotkeyField::Capture => prefs.hotkeys.capture = value.clone(),
            settings::HotkeyField::SessionToggle => prefs.hotkeys.session_toggle = value.clone(),
            settings::HotkeyField::SessionFinish => prefs.hotkeys.session_finish = value.clone(),
            settings::HotkeyField::SaveBatch => prefs.hotkeys.save_batch = value.clone(),
            settings::HotkeyField::CaptureFallback => {
                prefs.hotkeys.capture_fallback = value.clone()
            }
        },
        Action::ResetDefaults => {
            *prefs = prefs.reset_user_defaults_preserving_printscreen();
        }
        Action::SetStartup(_)
        | Action::RefreshHistory
        | Action::PreviewHistoryDelete(_)
        | Action::ConfirmHistoryCleanup
        | Action::UseCapturadorForPrintScreen
        | Action::RevertPrintScreen
        | Action::UseAlternateCaptureShortcut => {}
        Action::Close => {}
        #[allow(unreachable_patterns)]
        _ => {}
    }
}

fn handle_runtime_settings_action(
    action: &settings::SettingsAction,
    panel_handle: &AppHandle<State>,
) -> bool {
    match action {
        settings::SettingsAction::RefreshHistory => {
            panel_handle.update(|s, _| s.refresh_history());
            true
        }
        settings::SettingsAction::PreviewHistoryDelete(ids) => {
            let ids = ids.clone();
            panel_handle.update(move |s, _| {
                if !ids.is_empty() {
                    s.history_selected = ids.iter().copied().collect();
                }
                s.preview_history_delete();
            });
            true
        }
        settings::SettingsAction::ConfirmHistoryCleanup => {
            panel_handle.update(|s, _| s.confirm_history_cleanup());
            true
        }
        settings::SettingsAction::SetStartup(enabled) => {
            let enabled = *enabled;
            panel_handle.update(move |s, _| {
                s.message = match crate::startup::set_enabled(enabled) {
                    Ok(true) => {
                        "Inicio con Windows activado para este usuario (HKCU\\...\\Run).".into()
                    }
                    Ok(false) => "Inicio con Windows desactivado para este usuario.".into(),
                    Err(error) => format!("No se pudo cambiar el inicio con Windows: {error}"),
                };
                s.sync_settings_status();
            });
            true
        }
        settings::SettingsAction::UseCapturadorForPrintScreen => {
            panel_handle.update(|s, _| s.use_capturador_for_printscreen());
            true
        }
        settings::SettingsAction::RevertPrintScreen => {
            panel_handle.update(|s, _| s.revert_printscreen_setting());
            true
        }
        settings::SettingsAction::UseAlternateCaptureShortcut => {
            panel_handle.update(|s, _| s.use_alternate_capture_shortcut());
            true
        }
        settings::SettingsAction::CheckPrintScreenDelivery => {
            panel_handle.update(|s, _| s.check_printscreen_delivery());
            true
        }
        settings::SettingsAction::RetryPrintScreen => {
            panel_handle.update(|s, _| s.retry_printscreen());
            true
        }
        settings::SettingsAction::RetakePrintScreen => {
            panel_handle.update(|s, _| s.retake_printscreen());
            true
        }
        settings::SettingsAction::DiscardPrintScreenBackup => {
            panel_handle.update(|s, _| s.discard_printscreen_backup());
            true
        }
        _ => false,
    }
}

/// Sondea `value` registrando y soltando un id temporal en el panel.
///
/// Es la comprobación de §3.7: un `FALSE` de Windows es fallo y 1409 se
/// informa como ocupado antes de aceptar el atajo. No se usa para Impr Pant sin
/// modificadores (va a su hilo) ni para combinaciones ya vivas (una permutación
/// la decide el plan atómico).
fn probe_hotkey_in_panel(handle: &AppHandle<State>, value: &str) -> Result<(), String> {
    probe_hotkey(value, |candidate| {
        let shortcut = parse_hotkey(candidate)?;
        let id = handle
            .register_shortcut(shortcut, |_: &mut State, _: &mut Tx| {})
            .map_err(|error| registration_error(candidate, error))?;
        let _ = handle.unregister_shortcut(id);
        Ok(())
    })
}

pub(super) fn settings_callback(
    settings_handle: AppHandle<settings::Settings>,
    panel_handle: AppHandle<State>,
    shared: Arc<Mutex<Preferences>>,
    path: Option<PathBuf>,
    live_hotkeys: Arc<Mutex<LiveHotkeys>>,
) -> settings::OnAction {
    Arc::new(move |action| {
        if matches!(&action, settings::SettingsAction::Close) {
            settings_handle.hide();
            return;
        }
        // Sonda antes de aceptar un atajo nuevo: id temporal, sin dejar nada
        // registrado. Las combinaciones ya vivas se saltan porque una
        // permutación la resuelve el plan atómico.
        if let settings::SettingsAction::SetHotkey { field, value } = &action {
            let (already_live, matters_now) = match shared.lock() {
                Ok(guard) => (
                    hotkey_values(&guard)
                        .iter()
                        .any(|current| same_chord(current, value))
                        || same_chord(&guard.hotkeys.capture_fallback, value),
                    // La alternativa solo se registra mientras la captura es
                    // Impr Pant: fuera de ese caso no hace falta que esté libre.
                    *field != settings::HotkeyField::CaptureFallback
                        || guard.hotkeys.capture_uses_printscreen(),
                ),
                Err(_) => return,
            };
            if matters_now
                && !already_live
                && let Err(error) = probe_hotkey_in_panel(&panel_handle, value)
            {
                let message = format!("No se pudo usar «{value}»: {error}");
                let settings = settings_handle.clone();
                // Nunca `update` dentro del callback (reentrada): se avisa
                // desde un hilo, igual que el resto del puente.
                let _ = thread::Builder::new()
                    .name("capturador-hotkey-probe".into())
                    .spawn(move || settings.update(move |s, _| s.reject(message)));
                return;
            }
        }
        if handle_runtime_settings_action(&action, &panel_handle) {
            return;
        }
        let (before, updated) = {
            let Ok(mut guard) = shared.lock() else {
                return;
            };
            let before = guard.clone();
            apply_settings_action(&mut guard, &action);
            (before, guard.clone())
        };
        let indices = match &action {
            settings::SettingsAction::SetHotkey { field, .. } => {
                hotkey_field_index(*field).into_iter().collect()
            }
            settings::SettingsAction::ResetDefaults => (0..ACTION_COUNT).collect(),
            _ => Vec::new(),
        };
        // La alternativa de captura no ocupa ranura fija: si cambia, se
        // re-sincroniza su registro vivo tras aplicar las preferencias.
        let fallback_change = matches!(
            &action,
            settings::SettingsAction::SetHotkey {
                field: settings::HotkeyField::CaptureFallback,
                ..
            }
        );
        let registration = if indices.is_empty() {
            Ok(())
        } else {
            reregister_hotkeys(&panel_handle, &live_hotkeys, &before, &updated, &indices)
        };
        // Cambiar el atajo de captura arrastra el ajuste de Impr Pant (§4.7):
        // se resuelve en el panel, que tiene el registro vivo y los avisos.
        let capture_before = before.hotkeys.capture.clone();
        let was_capture_change = matches!(
            &action,
            settings::SettingsAction::SetHotkey {
                field: settings::HotkeyField::Capture,
                ..
            }
        );
        if let Err(error) = registration {
            if let Ok(mut guard) = shared.lock() {
                *guard = before.clone();
            }
            let worker_settings = settings_handle.clone();
            let panel = panel_handle.clone();
            let revert = before;
            let worker = thread::Builder::new()
                .name("capturador-preferences".into())
                .spawn(move || {
                    let for_settings = error.clone();
                    let for_panel = error;
                    worker_settings.update(move |s, _| {
                        s.reject(format!("No se pudo aplicar: {for_settings}"))
                    });
                    panel.update(move |s, _| {
                        s.preferences = revert;
                        // La reversión puede fallar: la fila del atajo no debe
                        // seguir diciendo «aceptado» si ya no está registrado.
                        s.sync_registrations_from_live(&indices, Some(&for_panel));
                        s.message = format!("No se pudo aplicar: {for_panel}");
                        s.sync_hud();
                    });
                });
            if let Err(error) = worker {
                eprintln!("No se pudo actualizar el panel de ajustes: {error}");
            }
            return;
        }
        let completion = settings_save_completion(
            settings_handle.clone(),
            panel_handle.clone(),
            shared.clone(),
            live_hotkeys.clone(),
            action.clone(),
            updated.clone(),
            before,
            indices,
            capture_before,
            was_capture_change,
            fallback_change,
        );
        let Some(save_path) = path.clone() else {
            // Mismo desenlace visible que un fallo de guardado.
            let worker = thread::Builder::new()
                .name("capturador-preferences".into())
                .spawn(move || {
                    completion(Err("No se pudo determinar la ruta de preferencias.".into()))
                });
            if let Err(error) = worker {
                eprintln!("No se pudo actualizar el panel de ajustes: {error}");
            }
            return;
        };
        match preferences_writer() {
            Some(writer) => writer.submit(save_path, updated, Some(completion)),
            None => {
                let worker = thread::Builder::new()
                    .name("capturador-preferences".into())
                    .spawn(move || {
                        let outcome = preferences::save(&save_path, &updated)
                            .map_err(|error| format!("No se pudo guardar: {error}"));
                        completion(outcome);
                    });
                if let Err(error) = worker {
                    eprintln!("No se pudo actualizar el panel de ajustes: {error}");
                }
            }
        }
    })
}

/// Aplica en la UI el desenlace de un guardado iniciado desde Ajustes.
///
/// Éxito: confirma los atajos ya registrados y vuelve a aplicar la acción
/// sobre el estado actual del panel, sin pisar cambios concurrentes. Error:
/// revierte atajos y preferencias solo si nadie las cambió después, y avisa
/// tanto en Ajustes como en el panel.
#[allow(clippy::too_many_arguments)]
fn settings_save_completion(
    settings_handle: AppHandle<settings::Settings>,
    panel_handle: AppHandle<State>,
    shared: Arc<Mutex<Preferences>>,
    live_hotkeys: Arc<Mutex<LiveHotkeys>>,
    action: settings::SettingsAction,
    updated: Preferences,
    revert: Preferences,
    indices: Vec<usize>,
    capture_before: String,
    was_capture_change: bool,
    fallback_change: bool,
) -> SaveCompletion {
    Box::new(move |outcome| match outcome {
        Ok(()) => {
            let for_settings = shared
                .lock()
                .map(|guard| guard.clone())
                .unwrap_or_else(|_| updated.clone());
            settings_handle.update(move |s, _| s.sync(for_settings));
            panel_handle.update(move |s, _| {
                // Se aplica la acción sobre el estado actual del panel en vez
                // de pisarlo con una foto: un cambio concurrente (p. ej. el
                // espejo de Impr Pant) sobrevive al guardado de Ajustes.
                apply_settings_action(&mut s.preferences, &action);
                s.publish_shared_preferences();
                for index in indices {
                    s.shortcuts[index] = Registration::Accepted;
                }
                s.sync_hud();
                if was_capture_change {
                    s.finish_capture_hotkey_change(capture_before);
                } else if fallback_change {
                    s.sync_alternate_capture();
                }
            });
        }
        Err(error) => {
            // Si una acción posterior ya cambió la copia compartida, la
            // reversión la hará esa acción: deshacer aquí resucitaría un
            // estado que ya no es el vigente.
            let superseded = shared
                .lock()
                .map(|guard| *guard != updated)
                .unwrap_or(false);
            if !superseded {
                if !indices.is_empty() {
                    let _ = reregister_hotkeys(
                        &panel_handle,
                        &live_hotkeys,
                        &updated,
                        &revert,
                        &indices,
                    );
                }
                if let Ok(mut guard) = shared.lock() {
                    *guard = revert.clone();
                }
            }
            let for_settings = error.clone();
            let for_panel = error;
            settings_handle
                .update(move |s, _| s.reject(format!("No se pudo aplicar: {for_settings}")));
            panel_handle.update(move |s, _| {
                if !superseded {
                    s.preferences = revert;
                    // La reversión puede fallar: la fila del atajo no debe
                    // seguir diciendo «aceptado» si ya no está registrado.
                    s.sync_registrations_from_live(&indices, Some(&for_panel));
                }
                s.message = format!("No se pudo aplicar: {for_panel}");
                s.sync_hud();
            });
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    fn scratch(tag: &str) -> PathBuf {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "capturador-prefs-writer-{}-{unique}-{tag}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    /// Varias escrituras rápidas mientras la primera está en curso se funden
    /// en una sola final: gana el último estado, sin perderlo.
    #[test]
    fn preferences_writer_coalesces_quick_writes_into_the_last_one() {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let writes = Arc::new(Mutex::new(Vec::<Preferences>::new()));
        let io: SaveIo = {
            let writes = writes.clone();
            let started = Mutex::new(started_tx);
            let release = Mutex::new(release_rx);
            Arc::new(move |_path, preferences| {
                let first = {
                    let mut writes = writes.lock().unwrap();
                    let first = writes.is_empty();
                    writes.push(preferences.clone());
                    first
                };
                if first {
                    started.lock().unwrap().send(()).unwrap();
                    release.lock().unwrap().recv().unwrap();
                }
                Ok(())
            })
        };
        let writer = PreferencesWriter::start_with(io).unwrap();
        let path = scratch("coalesce").join("preferences.json");

        let mut preferences = Preferences::default();
        preferences.capture_sound = true;
        writer.submit(path.clone(), preferences.clone(), None);
        started_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("la primera escritura arranca");

        for on in [false, true, false, true] {
            preferences.capture_sound = on;
            writer.submit(path.clone(), preferences.clone(), None);
        }
        preferences.capture_sound = false;
        let (done_tx, done_rx) = mpsc::channel();
        writer.submit(
            path,
            preferences.clone(),
            Some(Box::new(move |outcome| {
                done_tx.send(outcome).unwrap();
            })),
        );
        release_tx.send(()).unwrap();

        done_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("la escritura final termina")
            .expect("sin error");
        let writes = writes.lock().unwrap();
        assert_eq!(writes.len(), 2, "una en curso y una final coalescida");
        assert_eq!(writes.last(), Some(&preferences), "gana el último estado");
    }

    #[test]
    fn preferences_writer_persists_the_last_state_with_the_real_io() {
        let dir = scratch("last");
        let path = dir.join("preferences.json");
        let writer = PreferencesWriter::start().unwrap();
        let mut preferences = Preferences::default();
        preferences.capture_sound = true;
        writer.submit(path.clone(), preferences.clone(), None);
        preferences.capture_sound = false;
        writer.submit(path.clone(), preferences.clone(), None);
        let (done_tx, done_rx) = mpsc::channel();
        writer.submit(
            path.clone(),
            preferences,
            Some(Box::new(move |outcome| {
                done_tx.send(outcome).unwrap();
            })),
        );
        done_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("termina")
            .expect("sin error");
        assert!(!preferences::load(&path).preferences.capture_sound);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Un fallo de escritura conserva intacto el archivo anterior y se avisa
    /// por la finalización, en vez de perderse.
    #[test]
    fn preferences_writer_failure_keeps_the_previous_file_and_reports() {
        let dir = scratch("failure");
        let path = dir.join("preferences.json");
        let original = b"{ esto no es JSON valido".to_vec();
        std::fs::write(&path, &original).unwrap();
        let writer = PreferencesWriter::start().unwrap();
        let (done_tx, done_rx) = mpsc::channel();
        writer.submit(
            path.clone(),
            Preferences::default(),
            Some(Box::new(move |outcome| {
                done_tx.send(outcome).unwrap();
            })),
        );
        let outcome = done_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("termina");
        assert!(outcome.is_err(), "el fallo se reporta: {outcome:?}");
        assert_eq!(
            std::fs::read(&path).unwrap(),
            original,
            "el archivo anterior no se toca"
        );
        let leftovers: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            !leftovers.iter().any(|name| name.ends_with(".tmp")),
            "no quedan temporales: {leftovers:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
