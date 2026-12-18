//! Ajuste de Impr Pant: reconciliar al arrancar, usar Capturador, revertir,
//! verificar y entregar.
//!
//! La lógica vive aquí desde el refactor de `ui.rs`; F3 la conecta al registro
//! canónico de `printscreen.rs` (tomar/liberar solo con propiedad comprobada).

use super::*;
use std::cell::RefCell;

/// Intervalo máximo entre lecturas reales del registro para la instantánea
/// diferida. Espeja el de la caché de sondeo de `printscreen.rs` (5 s) sin
/// depender de sus tipos, reservados a pruebas.
const SNAPSHOT_INTERVAL: Duration = Duration::from_secs(5);

/// Instantánea coherente de todo lo que la UI muestra de Impr Pant: valor
/// crudo, estado clasificado, política de equipo y registro canónico.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PrintScreenSnapshot {
    raw: Result<Option<u32>, String>,
    state: printscreen::SnippingState,
    policy: printscreen::Policy,
    record: Result<Option<printscreen::Record>, String>,
}

/// Lectura diferida del registro con memoria y generación.
///
/// - `last`/`last_at`: última instantánea real; se reutiliza durante
///   [`SNAPSHOT_INTERVAL`] para que mostrar el panel o abrir Ajustes no vuelva
///   a leer el registro.
/// - `generation`: última petición emitida. Una respuesta de worker con otra
///   generación es vieja y se descarta: nunca pisa un valor más nuevo.
/// - `in_flight`: evita lanzar dos lecturas para la misma generación.
///
/// Vive en el hilo de UI (todos los llamadores corren ahí: `on_created`,
/// mostrar panel, abrir Ajustes y el aterrizaje de los workers vía
/// `AppHandle::update`). Cada prueba corre en su propio hilo, así que no hay
/// estado compartido entre ellas.
#[derive(Default)]
struct DeferredPrintScreen {
    last_at: Option<Instant>,
    last: Option<PrintScreenSnapshot>,
    generation: u64,
    in_flight: Option<u64>,
}

impl DeferredPrintScreen {
    /// Instantánea reutilizable sin tocar el registro, si aún no caducó.
    fn fresh(&self, now: Instant) -> Option<PrintScreenSnapshot> {
        let last_at = self.last_at?;
        if now.saturating_duration_since(last_at) >= SNAPSHOT_INTERVAL {
            return None;
        }
        self.last.clone()
    }

    /// Reserva la generación de una lectura nueva; `None` si la última ya
    /// está en vuelo (no se duplican lecturas).
    fn begin(&mut self) -> Option<u64> {
        if self.in_flight == Some(self.generation) {
            return None;
        }
        self.generation = self.generation.wrapping_add(1);
        self.in_flight = Some(self.generation);
        Some(self.generation)
    }

    fn store(&mut self, now: Instant, snapshot: PrintScreenSnapshot) {
        self.last = Some(snapshot);
        self.last_at = Some(now);
        self.in_flight = None;
    }

    /// Tras escribir el registro o hacer una lectura síncrona: la próxima
    /// lectura vuelve a ser real y cualquier worker anterior deja de contar.
    fn invalidate(&mut self) {
        self.last_at = None;
        self.generation = self.generation.wrapping_add(1);
        self.in_flight = None;
    }

    /// Acepta la respuesta de un worker solo si sigue siendo la última pedida.
    fn land(&mut self, generation: u64, now: Instant, snapshot: PrintScreenSnapshot) -> bool {
        if generation != self.generation {
            return false;
        }
        self.store(now, snapshot);
        true
    }
}

std::thread_local! {
    static DEFERRED: RefCell<DeferredPrintScreen> = RefCell::new(DeferredPrintScreen::default());
}

/// Lee el registro una sola vez por instantánea (tres consultas: valor de
/// usuario, política de equipo y registro canónico).
fn read_printscreen_snapshot() -> PrintScreenSnapshot {
    let raw = printscreen::read_user_raw();
    let state = printscreen::classify(raw.clone());
    let policy = printscreen::policy();
    let record = printscreen::read_record();
    PrintScreenSnapshot {
        raw,
        state,
        policy,
        record,
    }
}

impl State {
    /// Refresca Impr Pant sin bloquear el hilo de UI.
    ///
    /// Reutiliza la última instantánea mientras no caduque; si caducó, lanza
    /// un worker con generación y aplica la respuesta solo si sigue siendo la
    /// actual. Sin ventana (estados headless y pruebas) lee en el acto.
    pub fn refresh_printscreen(&mut self) {
        // Solo Windows tiene el ajuste de registro que entrega Impr Pant a
        // Recortes; en otros hosts no se consulta ni se pinta la banda.
        if !crate::platform::capabilities().printscreen_setup {
            return;
        }
        let Some(panel) = self.handle.clone() else {
            // Sin ventana (estados headless y pruebas) no hay worker donde
            // aterrizar: lectura síncrona, como siempre.
            self.refresh_printscreen_now();
            return;
        };
        let now = Instant::now();
        if let Some(snapshot) = DEFERRED.with(|deferred| deferred.borrow().fresh(now)) {
            self.apply_printscreen_snapshot(snapshot);
            return;
        }
        let Some(generation) = DEFERRED.with(|deferred| deferred.borrow_mut().begin()) else {
            return;
        };
        let worker = thread::Builder::new()
            .name("capturador-printscreen-read".into())
            .spawn(move || {
                let snapshot = read_printscreen_snapshot();
                panel.update(move |s, tx| {
                    // Corrección tardía del arranque: el alto del panel cambia
                    // sin animar, para que la banda de Impr Pant no se deslice.
                    tx.instant();
                    s.land_printscreen_read(generation, snapshot);
                });
            });
        if let Err(error) = worker {
            eprintln!("No se pudo leer Impr Pant en segundo plano: {error}");
            DEFERRED.with(|deferred| deferred.borrow_mut().invalidate());
            self.refresh_printscreen_now();
        }
    }

    /// Lectura síncrona: solo para después de escribir el registro, para
    /// acciones que necesitan el valor actual ya, o cuando no hay ventana.
    fn refresh_printscreen_now(&mut self) {
        if !crate::platform::capabilities().printscreen_setup {
            return;
        }
        DEFERRED.with(|deferred| deferred.borrow_mut().invalidate());
        let snapshot = read_printscreen_snapshot();
        DEFERRED.with(|deferred| {
            deferred
                .borrow_mut()
                .store(Instant::now(), snapshot.clone())
        });
        self.apply_printscreen_snapshot(snapshot);
    }

    /// Aterriza una lectura de worker; una respuesta vieja se descarta entera.
    fn land_printscreen_read(&mut self, generation: u64, snapshot: PrintScreenSnapshot) {
        let accepted = DEFERRED.with(|deferred| {
            deferred
                .borrow_mut()
                .land(generation, Instant::now(), snapshot.clone())
        });
        if !accepted {
            return;
        }
        self.apply_printscreen_snapshot(snapshot);
        self.sync_settings_status();
    }

    /// Publica una instantánea en el estado visible y reajusta lo que dependa
    /// de ella (alto del panel, ancla y atajo alternativo).
    fn apply_printscreen_snapshot(&mut self, snapshot: PrintScreenSnapshot) {
        let previous = self.printscreen_needs_fix();
        let previous_blocked = self.printscreen_policy_blocked();
        self.printscreen_current = snapshot.raw.as_ref().ok().copied().flatten();
        self.printscreen = Some(snapshot.state);
        self.printscreen_policy = Some(snapshot.policy);
        self.printscreen_record = snapshot.record.ok().flatten();
        // Desajuste = el valor actual no es ni el que escribió Capturador ni el
        // previo guardado. Se calcula aquí para no depender de la API pura
        // `ownership` (reservada a su contrato de pruebas hasta que la vista la
        // consuma directamente).
        self.printscreen_mismatch = self
            .printscreen_record
            .as_ref()
            .filter(|record| record.active)
            .is_some_and(|record| {
                self.printscreen_current != Some(record.written)
                    && !previous_matches(record.previous, self.printscreen_current)
            });
        let changed = previous != self.printscreen_needs_fix();
        if changed {
            self.sync_panel_height();
            self.anchor_panel();
        }
        if changed || previous_blocked != self.printscreen_policy_blocked() {
            self.sync_alternate_capture();
        }
    }
    pub fn printscreen_needs_fix(&self) -> bool {
        self.printscreen
            .as_ref()
            .is_some_and(printscreen::SnippingState::needs_fix)
    }
    /// `true` si hay un cambio de Impr Pant pendiente de restaurar. El registro
    /// canónico manda; el espejo se conserva para estados headless y pruebas.
    pub fn printscreen_can_revert(&self) -> bool {
        self.preferences.printscreen_backup_active
            || self
                .printscreen_record
                .as_ref()
                .is_some_and(|record| record.active)
    }
    /// `true` si el espejo dice que había un valor previo que no se guardó.
    pub fn printscreen_backup_incomplete(&self) -> bool {
        self.preferences.printscreen_backup_active
            && self.preferences.printscreen_was_present
            && self.preferences.printscreen_previous.is_none()
    }
    pub fn printscreen_policy_blocked(&self) -> bool {
        matches!(self.printscreen_policy, Some(printscreen::Policy::Blocked))
    }
    pub fn printscreen_status_label(&self) -> String {
        match &self.printscreen {
            Some(state) => state.label(),
            None => {
                crate::i18n::tr(self.preferences.language, "message.printscreen_unknown").into()
            }
        }
    }
    pub fn printscreen_notice(&self) -> &str {
        &self.printscreen_notice
    }
    /// Arms the non-blocking delivery check after changing Print Screen.
    ///
    /// Registration success is not delivery (PS-LIVE-01): the notice asks the
    /// user to press the key and a timeout reports it as NOT verified instead
    /// of claiming success. The next capture fired from the shortcut marks it
    /// verified ([Self::note_printscreen_delivery]).
    pub(super) fn await_printscreen_delivery(&mut self) {
        const WAIT: std::time::Duration = std::time::Duration::from_secs(15);
        let Some(panel) = self.handle.clone() else {
            return;
        };
        self.printscreen_delivery_generation = self.printscreen_delivery_generation.wrapping_add(1);
        let generation = self.printscreen_delivery_generation;
        self.printscreen_delivery_deadline = Some(std::time::Instant::now() + WAIT);
        self.printscreen_delivery = settings::PrintScreenDelivery::Waiting;
        self.printscreen_notice
            .push_str(" Pulsa Impr Pant ahora para comprobar la entrega (15 s)…");
        let worker = thread::Builder::new()
            .name("capturador-delivery-check".into())
            .spawn(move || {
                thread::sleep(WAIT);
                panel.update(move |s, _| {
                    if s.printscreen_delivery_generation == generation
                        && s.printscreen_delivery_deadline.take().is_some()
                    {
                        s.printscreen_delivery = settings::PrintScreenDelivery::Timeout;
                        s.printscreen_notice = "Impr Pant no llegó en 15 s: entrega NO verificada (el registro no basta). Si la tecla sigue abriendo Recortes, revierte el ajuste o elige otro atajo en Ajustes → Atajos.".into();
                        s.message = s.printscreen_notice.clone();
                        s.sync_settings_status();
                    }
                });
            });
        if let Err(error) = worker {
            eprintln!("no se pudo comprobar la entrega de Impr Pant: {error}");
        }
    }
    /// The shortcut actually fired: delivery is confirmed for the armed check.
    pub(super) fn note_printscreen_delivery(&mut self) {
        if self.printscreen_delivery_deadline.take().is_some() {
            self.printscreen_delivery = settings::PrintScreenDelivery::Verified;
            self.printscreen_notice =
                "Entrega de Impr Pant verificada: la tecla llegó a Capturador.".into();
            self.message = self.printscreen_notice.clone();
            self.sync_settings_status();
        }
    }
    /// Re-arms the 15 s delivery check for the current Print Screen shortcut.
    ///
    /// Only offered when the shortcut is Print Screen and its registration was
    /// not refused: an unregistered shortcut cannot deliver anything.
    pub fn check_printscreen_delivery(&mut self) {
        if !self.preferences.hotkeys.capture_uses_printscreen() {
            self.printscreen_notice =
                "El atajo de captura no es Impr Pant; no hay entrega que comprobar.".into();
            self.message = self.printscreen_notice.clone();
            self.sync_settings_status();
            return;
        }
        if self.capture_registration_failed() {
            self.printscreen_notice =
                "No se puede comprobar la entrega: el atajo de Impr Pant no quedó registrado. \
                 Elige otro atajo."
                    .into();
            self.message = self.printscreen_notice.clone();
            self.sync_settings_status();
            return;
        }
        self.printscreen_notice.clear();
        self.await_printscreen_delivery();
        self.message = self.printscreen_notice.clone();
        self.sync_settings_status();
    }

    /// Retries a failed read or a timed-out delivery check. Never writes the
    /// Windows setting by itself.
    pub fn retry_printscreen(&mut self) {
        let retry_delivery = self.printscreen_delivery == settings::PrintScreenDelivery::Timeout;
        self.refresh_printscreen_now();
        if let Some(printscreen::SnippingState::Unavailable(error)) = &self.printscreen {
            self.printscreen_notice = format!(
                "No se pudo leer el ajuste de Impr Pant: {error}. No se escribió nada; \
                 comprueba el acceso y vuelve a intentarlo."
            );
            self.message = self.printscreen_notice.clone();
            self.sync_settings_status();
            return;
        }
        if retry_delivery
            && self.preferences.hotkeys.capture_uses_printscreen()
            && !self.capture_registration_failed()
        {
            self.printscreen_notice.clear();
            self.await_printscreen_delivery();
        } else {
            self.printscreen_notice = "Estado de Impr Pant actualizado.".into();
        }
        self.message = self.printscreen_notice.clone();
        self.sync_settings_status();
    }

    /// Takes Print Screen again, updating the saved previous value to the
    /// current one. Used after a mismatch: the user changed it in Windows and
    /// wants Capturador to manage it again. The old backup is discarded first,
    /// without restoring anything.
    pub fn retake_printscreen(&mut self) {
        self.printscreen_delivery = settings::PrintScreenDelivery::Unknown;
        self.printscreen_delivery_deadline = None;
        let mut backend = printscreen::WindowsBackend;
        if let Err(error) =
            <printscreen::WindowsBackend as printscreen::Backend>::clear_record(&mut backend)
        {
            self.printscreen_notice = format!(
                "No se pudo descartar el respaldo anterior: {error}. No se tomó Impr Pant."
            );
            self.message = self.printscreen_notice.clone();
            self.sync_settings_status();
            return;
        }
        let fallback = self.preferences.hotkeys.capture_fallback.clone();
        let outcome = printscreen::take(&mut backend, printscreen::Origin::AppSettings);
        let mirror_changed = mirror_take(&mut self.preferences, &outcome);
        let mut notice = take_notice(&outcome, &fallback);
        if mirror_changed && let Err(error) = self.save_preferences() {
            notice.push_str(&format!(
                " No se pudo guardar el respaldo en preferencias: {error}."
            ));
        }
        self.refresh_printscreen_now();
        let re_register = self.reregister_all_shortcuts();
        let re_register_ok = re_register.is_ok();
        if let Err(error) = re_register {
            notice.push_str(&format!(" No se pudo re-registrar el atajo: {error}."));
        }
        self.printscreen_notice = notice;
        if outcome.available() && re_register_ok {
            self.await_printscreen_delivery();
        }
        self.message = self.printscreen_notice.clone();
        self.sync_settings_status();
    }

    /// Discards the backup without restoring anything (incomplete backup or a
    /// value changed by someone else). Destructive: the view confirms first.
    pub fn discard_printscreen_backup(&mut self) {
        self.printscreen_delivery = settings::PrintScreenDelivery::Unknown;
        self.printscreen_delivery_deadline = None;
        let mut backend = printscreen::WindowsBackend;
        let cleared =
            <printscreen::WindowsBackend as printscreen::Backend>::clear_record(&mut backend);
        let cleared_ok = cleared.is_ok();
        let mut notice = match cleared {
            Ok(()) => "Respaldo de Impr Pant descartado; no se restauró ningún valor.".to_string(),
            Err(error) => format!("No se pudo descartar el respaldo de Impr Pant: {error}."),
        };
        let mirror_changed = mirror_record(&mut self.preferences, None);
        if mirror_changed && let Err(error) = self.save_preferences() {
            notice.push_str(&format!(" No se pudo guardar el espejo: {error}."));
        }
        if cleared_ok && self.printscreen_current == Some(0) {
            notice.push_str(
                " Impr Pant sigue disponible para Capturador, pero el valor original ya no \
                 se puede recuperar desde aquí.",
            );
        }
        self.refresh_printscreen_now();
        self.printscreen_notice = notice;
        self.message = self.printscreen_notice.clone();
        self.sync_settings_status();
    }

    /// Reconciles Print Screen ownership at startup (§4.6): it keeps or
    /// releases what Capturador already owns and NEVER takes the key on its
    /// own. The explicit approval is the installer task or the Settings
    /// action, not the startup.
    ///
    /// Only the real panel calls this (from `on_created`): it needs the app
    /// handle, so headless states never touch the registry. The registry work
    /// runs in a worker and the report lands back through `panel.update`.
    pub(super) fn reconcile_printscreen_startup(&mut self) {
        if self.printscreen_reconciled {
            return;
        }
        // Screenshot/demo runs are synthetic states: they must not change the
        // user's real Windows settings.
        if std::env::var_os("CAPTURADOR_DEMO").is_some() {
            return;
        }
        // Headless states have no window: nothing is decided nor written, so
        // the flag stays false (the test asserts exactly that).
        let Some(panel) = self.handle.clone() else {
            return;
        };
        // Hosts without the Win32 Print Screen service (Linux) have nothing to
        // reconcile; with a real window this is settled for good.
        if !crate::platform::capabilities().printscreen_setup {
            self.printscreen_reconciled = true;
            return;
        }
        self.printscreen_reconciled = true;
        let capture_uses_printscreen = self.preferences.hotkeys.capture_uses_printscreen();
        let mirror = mirror_for_migration(&self.preferences);
        let worker = thread::Builder::new()
            .name("capturador-printscreen-reconcile".into())
            .spawn(move || {
                let report = printscreen::reconcile(
                    &mut printscreen::WindowsBackend,
                    capture_uses_printscreen,
                    mirror,
                );
                panel.update(move |s, _| s.finish_printscreen_reconcile(report));
            });
        if let Err(error) = worker {
            self.printscreen_notice =
                format!("No se pudo comprobar Impr Pant al arrancar: {error}");
            self.sync_settings_status();
        }
    }
    /// Lands the startup reconciliation on the UI thread.
    ///
    /// The canonical record wins over the `preferences.json` mirror, which is
    /// rehydrated here. Delivery is never assumed: the startup never takes, so
    /// it never arms the 15 s check; only an explicit take does.
    pub(super) fn finish_printscreen_reconcile(&mut self, report: printscreen::ReconcileReport) {
        let fallback = self.preferences.hotkeys.capture_fallback.clone();
        let mut notice = reconcile_notice(&report, &fallback);
        let mirror_changed = match &report.action {
            printscreen::ReconcileAction::Unreadable(_) => false,
            _ => mirror_record(&mut self.preferences, report.record.as_ref()),
        };
        self.refresh_printscreen_now();
        match &report.action {
            printscreen::ReconcileAction::Released(_) => {
                if let Err(error) = self.reregister_all_shortcuts() {
                    notice.push_str(&format!(" No se pudo re-registrar el atajo: {error}."));
                }
            }
            printscreen::ReconcileAction::Blocked => self.sync_alternate_capture(),
            _ => {}
        }
        if mirror_changed {
            if notice.is_empty() {
                notice.push_str("Se corrigió el espejo de Impr Pant desde el registro canónico.");
            }
            if let Err(error) = self.save_preferences() {
                notice.push_str(&format!(
                    " No se pudo guardar el espejo de Impr Pant: {error}."
                ));
            }
        }
        if !notice.trim().is_empty() {
            self.printscreen_notice = notice;
            self.message = self.printscreen_notice.clone();
        }
        self.sync_settings_status();
    }
    /// Confirms and takes Print Screen explicitly (§4.2): the record is saved
    /// before writing 0, the re-read is verified and the exact previous value
    /// stays restorable. HKCU only; no administrator.
    pub fn use_capturador_for_printscreen(&mut self) {
        self.printscreen_delivery_deadline = None;
        self.printscreen_delivery = settings::PrintScreenDelivery::Unknown;
        self.refresh_printscreen_now();
        // Un fallo de lectura no es «valor sin definir» (PS-05): sin saber qué
        // hay escrito no se escribe nada, aunque el botón llegue habilitado.
        if let Some(printscreen::SnippingState::Unavailable(error)) = self.printscreen.clone() {
            self.printscreen_notice = format!(
                "No se pudo leer el ajuste de Impr Pant ({error}); no se escribió nada. \
                 Comprueba el acceso a HKCU\\Control Panel\\Keyboard y vuelve a intentarlo."
            );
            self.sync_settings_status();
            return;
        }
        let fallback = self.preferences.hotkeys.capture_fallback.clone();
        if self.printscreen_policy_blocked() {
            self.printscreen_notice = blocked_notice(&fallback);
            self.sync_settings_status();
            return;
        }
        if self.printscreen == Some(printscreen::SnippingState::Disabled) {
            self.printscreen_notice = "Impr Pant ya está disponible para Capturador.".into();
            self.sync_settings_status();
            return;
        }
        let answer = MessageDialog::warning("¿Usar Capturador para Impr Pant?")
            .title("Impr Pant")
            .detail(
                "Se escribirá el ajuste de usuario HKCU\\Control Panel\\Keyboard\\PrintScreenKeyForSnippingEnabled = 0. Se guardará el valor anterior para poder revertirlo desde Ajustes. Recortes seguirá disponible con Win+Mayús+S. Windows puede pedir cerrar sesión y volver a entrar para aplicar el cambio.",
            )
            .button(MessageButton::default_action("Usar Capturador"))
            .button(MessageButton::cancel("Cancelar"))
            .show();
        if !printscreen_write_confirmed(answer) {
            self.printscreen_notice = "No se cambió el ajuste de Impr Pant.".into();
            self.sync_settings_status();
            return;
        }
        let outcome = printscreen::take(
            &mut printscreen::WindowsBackend,
            printscreen::Origin::AppSettings,
        );
        let mirror_changed = mirror_take(&mut self.preferences, &outcome);
        let mut notice = take_notice(&outcome, &fallback);
        if mirror_changed && let Err(error) = self.save_preferences() {
            notice.push_str(&format!(
                " No se pudo guardar el respaldo en preferencias: {error}."
            ));
        }
        self.refresh_printscreen_now();
        let re_register = self.reregister_all_shortcuts();
        let re_register_ok = re_register.is_ok();
        if let Err(error) = re_register {
            notice.push_str(&format!(" No se pudo re-registrar el atajo: {error}."));
        }
        self.printscreen_notice = notice;
        if outcome.available() && re_register_ok {
            self.await_printscreen_delivery();
        }
        self.message = self.printscreen_notice.clone();
        self.sync_settings_status();
    }
    /// Completes a capture-shortcut change made from Settings (§4.7).
    ///
    /// The shortcut was already re-registered atomically. If the new one is
    /// Print Screen, the setting is taken with a record; a failed take reverts
    /// the shortcut. If it is not, Capturador's own record is released: a
    /// release failure never reverts the shortcut, it only warns and keeps the
    /// record for a later retry.
    pub(super) fn finish_capture_hotkey_change(&mut self, previous_capture: String) {
        self.printscreen_delivery = settings::PrintScreenDelivery::Unknown;
        self.printscreen_delivery_deadline = None;
        let fallback = self.preferences.hotkeys.capture_fallback.clone();
        let capture_uses_printscreen = self.preferences.hotkeys.capture_uses_printscreen();
        let mut backend = printscreen::WindowsBackend;
        let mut notice;
        let mut took = false;
        if capture_uses_printscreen {
            let outcome = printscreen::take(&mut backend, printscreen::Origin::AppSettings);
            mirror_take(&mut self.preferences, &outcome);
            notice = take_notice(&outcome, &fallback);
            if outcome.failed() {
                self.preferences.hotkeys.capture = previous_capture;
                if let Err(error) = self.save_preferences() {
                    notice.push_str(&format!(
                        " No se pudo guardar la reversión del atajo: {error}."
                    ));
                }
                if let Err(error) = self.reregister_all_shortcuts() {
                    notice.push_str(&format!(
                        " No se pudo volver a registrar el atajo anterior: {error}."
                    ));
                }
                self.printscreen_notice = notice;
                self.message = self.printscreen_notice.clone();
                self.sync_settings_status();
                return;
            }
            took = outcome.available();
            if let Err(error) = self.save_preferences() {
                notice.push_str(&format!(
                    " No se pudo guardar el espejo de Impr Pant: {error}."
                ));
            }
        } else {
            let mirror = mirror_for_migration(&self.preferences);
            let outcome = printscreen::release(&mut backend, mirror);
            mirror_release(&mut self.preferences, &outcome);
            notice = release_notice(&outcome);
            if let Err(error) = self.save_preferences() {
                notice.push_str(&format!(
                    " No se pudo guardar el espejo de Impr Pant: {error}."
                ));
            }
        }
        self.refresh_printscreen_now();
        self.sync_alternate_capture();
        self.printscreen_notice = notice;
        if took {
            self.await_printscreen_delivery();
        }
        self.message = self.printscreen_notice.clone();
        self.sync_settings_status();
    }
    /// Releases Capturador's own Print Screen change (§4.3).
    ///
    /// It compares first: it restores only when the current value is still the
    /// one Capturador wrote, cleans without writing when it is already the
    /// previous value, and never touches a foreign or unreadable value.
    pub fn revert_printscreen_setting(&mut self) {
        self.printscreen_delivery_deadline = None;
        self.printscreen_delivery = settings::PrintScreenDelivery::Unknown;
        let mirror = mirror_for_migration(&self.preferences);
        let outcome = printscreen::release(&mut printscreen::WindowsBackend, mirror);
        let mirror_changed = mirror_release(&mut self.preferences, &outcome);
        let save = if mirror_changed {
            self.save_preferences()
        } else {
            Ok(())
        };
        self.refresh_printscreen_now();
        let re_register = self.reregister_all_shortcuts();
        let mut notice = match &outcome {
            printscreen::ReleaseOutcome::NoRecord => {
                "No hay un cambio de Impr Pant que revertir.".to_string()
            }
            other => release_notice(other),
        };
        if let Err(error) = re_register {
            notice.push_str(&format!(" No se pudo re-registrar el atajo: {error}."));
        }
        if let Err(error) = save {
            notice.push_str(&format!(
                " No se pudo guardar el estado en preferencias: {error}"
            ));
        }
        self.printscreen_notice = notice;
        self.message = self.printscreen_notice.clone();
        self.sync_settings_status();
    }
    /// Uses the persisted fallback as the capture shortcut when Print Screen
    /// cannot be used, re-registering it and reverting on conflict.
    ///
    /// The preferred chord is `hotkeys.capture_fallback` (default
    /// `Ctrl+Alt+C`); `Ctrl+Alt+X` remains the reserve if the preferred one is
    /// invalid or conflicts. Changing away from Print Screen also releases
    /// Capturador's own setting; a release failure only warns.
    pub fn use_alternate_capture_shortcut(&mut self) {
        self.printscreen_delivery = settings::PrintScreenDelivery::Unknown;
        self.printscreen_delivery_deadline = None;
        let candidates =
            capture_fallback_candidates(&self.preferences, &self.preferences.hotkeys.capture);
        if candidates.is_empty() {
            self.printscreen_notice = "No hay una alternativa de captura utilizable.".into();
            self.sync_settings_status();
            return;
        }
        if candidates
            .iter()
            .any(|candidate| same_chord(&self.preferences.hotkeys.capture, candidate))
        {
            self.printscreen_notice = format!(
                "El atajo de captura ya es {}.",
                self.preferences.hotkeys.capture
            );
            self.sync_settings_status();
            return;
        }
        let previous = self.preferences.hotkeys.capture.clone();
        // Primera candidata sin conflicto interno: la preferida o su reserva.
        let mut chosen = None;
        for candidate in candidates {
            self.preferences.hotkeys.capture = candidate.clone();
            if preferences::find_conflicts(&self.preferences.hotkeys).is_empty() {
                chosen = Some(candidate);
                break;
            }
        }
        let Some(candidate) = chosen else {
            self.preferences.hotkeys.capture = previous;
            self.printscreen_notice =
                "Ninguna alternativa de captura está libre de conflictos.".into();
            self.sync_settings_status();
            return;
        };
        match self.reregister_all_shortcuts() {
            Ok(()) => {
                let mut notice = format!("Atajo de captura cambiado a {candidate}.");
                let mirror = mirror_for_migration(&self.preferences);
                let outcome = printscreen::release(&mut printscreen::WindowsBackend, mirror);
                mirror_release(&mut self.preferences, &outcome);
                let released = release_notice(&outcome);
                if !released.is_empty() {
                    notice.push(' ');
                    notice.push_str(&released);
                }
                if let Err(error) = self.save_preferences() {
                    notice.push_str(&format!(" No se guardó el cambio: {error}"));
                }
                self.printscreen_notice = notice;
            }
            Err(error) => {
                self.preferences.hotkeys.capture = previous;
                let _ = self.reregister_all_shortcuts();
                self.printscreen_notice = format!("No se pudo registrar {candidate}: {error}");
            }
        }
        self.message = self.printscreen_notice.clone();
        self.sync_settings_status();
    }
}

/// Qué cambio de Impr Pant se acaba de intentar, para redactar el aviso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PrintScreenChange {
    /// Se escribió 0: Impr Pant queda para Capturador.
    UseCapturador,
    /// Se restauró el valor previo (o se borró si no existía).
    Revert,
}

/// Texto del aviso tras escribir 0 o revertir, decidido solo por la relectura
/// y por el resultado de re-registrar el atajo. Nunca anuncia éxito si la
/// relectura no confirmó `Applied`; en `NotApplied`/`Unreadable` dice qué se
/// encontró, qué puede hacer el usuario y que el respaldo sigue disponible.
pub(super) fn printscreen_change_notice(
    change: PrintScreenChange,
    verification: &printscreen::Verification,
    re_register: &Result<(), String>,
) -> String {
    use printscreen::Verification;
    let mut notice = match (change, verification) {
        (PrintScreenChange::UseCapturador, Verification::Applied) => printscreen::applied_notice(),
        (PrintScreenChange::UseCapturador, Verification::NotApplied(_)) => format!(
            "No se aplicó: {} El respaldo del valor anterior se conserva, así que puedes reintentar o revertirlo desde Ajustes.",
            verification.message()
        ),
        (PrintScreenChange::UseCapturador, Verification::Unreadable(_)) => format!(
            "El ajuste se escribió, pero la comprobación falló: {} El respaldo del valor anterior se conserva, así que puedes reintentar o revertirlo desde Ajustes. {}",
            verification.message(),
            printscreen::restart_note()
        ),
        (PrintScreenChange::Revert, Verification::Applied) => {
            "Ajuste de Impr Pant revertido: la relectura confirma que el valor quedó como estaba antes del cambio. Windows puede necesitar cerrar sesión y volver a entrar para que la tecla vuelva a su dueño anterior."
                .to_string()
        }
        (PrintScreenChange::Revert, Verification::NotApplied(state)) => format!(
            "No se aplicó la reversión: la relectura encontró {}. El respaldo del valor anterior se conserva, así que puedes reintentar la reversión desde Ajustes.",
            state.label()
        ),
        (PrintScreenChange::Revert, Verification::Unreadable(_)) => format!(
            "Se intentó revertir, pero la comprobación falló: {} El respaldo del valor anterior se conserva, así que puedes reintentar la reversión desde Ajustes.",
            verification.message()
        ),
    };
    if let Err(error) = re_register {
        notice.push_str(&format!(
            " No se pudo re-registrar el atajo: {error}. Reintenta desde Ajustes."
        ));
    }
    notice
}

/// Comprueba, con la relectura inyectada, que `restore` dejó el valor previo.
///
/// La reversión no es «escribir 0»: si el valor original no existía, lo
/// correcto es que siga ausente (`Missing`), no `Disabled`. Por eso no sirve
/// `verify_disabled`; se compara el valor leído con el esperado y se reutiliza
/// `Verification` para ramificar el aviso.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "contrato del anfitrión: Ajustes (F4) decide cuándo usarlo"
    )
)]
pub(super) fn verify_restore(
    previous: printscreen::Previous,
    read_back: Result<Option<u32>, String>,
) -> printscreen::Verification {
    let expected = match previous {
        printscreen::Previous::Value(value) => Some(value),
        printscreen::Previous::Missing => None,
    };
    match read_back {
        Err(error) => printscreen::Verification::Unreadable(error),
        Ok(value) if value == expected => printscreen::Verification::Applied,
        Ok(value) => printscreen::Verification::NotApplied(printscreen::classify(Ok(value))),
    }
}

/// Only the dialog's default action ("Usar Capturador", index 0) allows the
/// registry write: a dismissed dialog or Cancel never does.
pub(super) fn printscreen_write_confirmed(answer: Option<usize>) -> bool {
    answer == Some(0)
}

/// Instantánea de los campos del espejo, para saber si algo cambió.
type MirrorSnapshot = (
    bool,
    bool,
    Option<u32>,
    Option<u32>,
    Option<preferences::PrintScreenOrigin>,
    Option<u64>,
    Option<preferences::PrintScreenChange>,
);

fn mirror_snapshot(preferences: &Preferences) -> MirrorSnapshot {
    (
        preferences.printscreen_backup_active,
        preferences.printscreen_was_present,
        preferences.printscreen_previous,
        preferences.printscreen_written_value,
        preferences.printscreen_origin,
        preferences.printscreen_changed_at,
        preferences.printscreen_last_change,
    )
}

/// Copia el registro canónico al espejo de `preferences.json`.
///
/// El registro manda: uno activo rehidrata todos los campos; uno inactivo (o
/// ausente) deja el espejo inactivo sin conservar restos. Devuelve si cambió.
pub(super) fn mirror_record(
    preferences: &mut Preferences,
    record: Option<&printscreen::Record>,
) -> bool {
    let before = mirror_snapshot(preferences);
    match record.filter(|record| record.active) {
        Some(record) => {
            preferences.printscreen_backup_active = true;
            preferences.printscreen_previous = match record.previous {
                printscreen::Previous::Value(value) => Some(value),
                printscreen::Previous::Missing => None,
            };
            preferences.printscreen_was_present =
                matches!(record.previous, printscreen::Previous::Value(_));
            preferences.printscreen_written_value = Some(record.written);
            preferences.printscreen_origin = record.origin.map(origin_to_preferences);
            preferences.printscreen_changed_at = record.changed_at;
            preferences.printscreen_last_change = record.last_change;
        }
        None => {
            preferences.printscreen_backup_active = false;
            preferences.printscreen_was_present = false;
            preferences.printscreen_previous = None;
            preferences.printscreen_written_value = None;
            preferences.printscreen_origin = None;
            preferences.printscreen_changed_at = None;
            preferences.printscreen_last_change = None;
        }
    }
    before != mirror_snapshot(preferences)
}

/// Espejo legacy tal como lo entiende la migración de `printscreen.rs`.
pub(super) fn mirror_for_migration(
    preferences: &Preferences,
) -> Option<printscreen::LegacyPreferencesMirror> {
    printscreen::LegacyPreferencesMirror::from_fields(
        preferences.printscreen_backup_active,
        preferences.printscreen_was_present,
        preferences.printscreen_previous,
        preferences.printscreen_written_value,
        preferences.printscreen_origin.map(origin_from_preferences),
    )
}

fn origin_to_preferences(origin: printscreen::Origin) -> preferences::PrintScreenOrigin {
    match origin {
        printscreen::Origin::Installer => preferences::PrintScreenOrigin::Installer,
        printscreen::Origin::AppStartup => preferences::PrintScreenOrigin::AppStartup,
        printscreen::Origin::AppSettings => preferences::PrintScreenOrigin::AppSettings,
        printscreen::Origin::LegacyInstaller => preferences::PrintScreenOrigin::LegacyInstaller,
        printscreen::Origin::LegacyPreferences => preferences::PrintScreenOrigin::LegacyPreferences,
    }
}

fn origin_from_preferences(origin: preferences::PrintScreenOrigin) -> printscreen::Origin {
    match origin {
        preferences::PrintScreenOrigin::Installer => printscreen::Origin::Installer,
        preferences::PrintScreenOrigin::AppStartup => printscreen::Origin::AppStartup,
        preferences::PrintScreenOrigin::AppSettings => printscreen::Origin::AppSettings,
        preferences::PrintScreenOrigin::LegacyInstaller => printscreen::Origin::LegacyInstaller,
        preferences::PrintScreenOrigin::LegacyPreferences => printscreen::Origin::LegacyPreferences,
    }
}

/// Traslada el resultado de una toma al espejo; devuelve si cambió.
pub(super) fn mirror_take(
    preferences: &mut Preferences,
    outcome: &printscreen::TakeOutcome,
) -> bool {
    match outcome {
        printscreen::TakeOutcome::AlreadyOwned(record)
        | printscreen::TakeOutcome::Unverified { record, .. }
        | printscreen::TakeOutcome::Taken { record } => mirror_record(preferences, Some(record)),
        // Si no se pudo desactivar, el registro sigue activo: conservar el espejo.
        printscreen::TakeOutcome::NotOwned {
            record,
            deactivated,
            ..
        } => deactivated.is_ok() && mirror_record(preferences, Some(record)),
        printscreen::TakeOutcome::WriteFailed {
            record_cleared,
            record,
            ..
        } => {
            if record_cleared.is_ok() {
                mirror_record(preferences, None)
            } else {
                mirror_record(preferences, Some(record))
            }
        }
        _ => false,
    }
}

/// Traslada el resultado de una liberación al espejo; devuelve si cambió.
pub(super) fn mirror_release(
    preferences: &mut Preferences,
    outcome: &printscreen::ReleaseOutcome,
) -> bool {
    match outcome {
        printscreen::ReleaseOutcome::Restored(_)
        | printscreen::ReleaseOutcome::AlreadyRestored(_) => mirror_record(preferences, None),
        _ => false,
    }
}

/// Aviso de una toma explícita, redactado solo con lo que el resultado sabe.
pub(super) fn take_notice(outcome: &printscreen::TakeOutcome, fallback: &str) -> String {
    use printscreen::TakeOutcome as Outcome;
    match outcome {
        Outcome::Blocked => blocked_notice(fallback),
        Outcome::Unreadable(error) => format!(
            "No se pudo leer el ajuste de Impr Pant: {error}. No se escribió nada."
        ),
        Outcome::AlreadyOwned(_) => {
            "Impr Pant ya está disponible para Capturador y el respaldo lo confirma.".into()
        }
        Outcome::NothingToClaim => {
            "Impr Pant ya está disponible para Capturador; no se creó un respaldo porque Capturador no lo cambió.".into()
        }
        Outcome::RecordFailed(error) => format!(
            "No se pudo guardar el respaldo de Impr Pant: {error}. No se escribió el ajuste."
        ),
        Outcome::WriteFailed {
            error,
            record_cleared,
            ..
        } => {
            let mut notice = format!("No se pudo escribir el ajuste de Impr Pant: {error}.");
            match record_cleared {
                Ok(()) => notice.push_str(
                    " No se cambió el ajuste y se descartó el respaldo recién creado.",
                ),
                Err(clear) => notice.push_str(&format!(
                    " Además no se pudo descartar el respaldo: {clear}. Revísalo en Ajustes."
                )),
            }
            notice
        }
        Outcome::Unverified { error, .. } => printscreen_change_notice(
            PrintScreenChange::UseCapturador,
            &printscreen::Verification::Unreadable(error.clone()),
            &Ok(()),
        ),
        Outcome::NotOwned {
            current,
            deactivated,
            ..
        } => {
            let mut notice = printscreen_change_notice(
                PrintScreenChange::UseCapturador,
                &printscreen::Verification::NotApplied(printscreen::classify(Ok(*current))),
                &Ok(()),
            );
            if let Err(error) = deactivated {
                notice.push_str(&format!(
                    " Además no se pudo marcar el respaldo como inactivo: {error}."
                ));
            }
            notice
        }
        Outcome::Taken { .. } => printscreen_change_notice(
            PrintScreenChange::UseCapturador,
            &printscreen::Verification::Applied,
            &Ok(()),
        ),
    }
}

/// Aviso de una liberación; vacío cuando no había nada que hacer.
pub(super) fn release_notice(outcome: &printscreen::ReleaseOutcome) -> String {
    use printscreen::ReleaseOutcome as Outcome;
    match outcome {
        Outcome::NoRecord => String::new(),
        Outcome::Restored(previous) => format!(
            "{} Valor restaurado: {}.",
            printscreen_change_notice(
                PrintScreenChange::Revert,
                &printscreen::Verification::Applied,
                &Ok(())
            ),
            describe_previous(*previous)
        ),
        Outcome::AlreadyRestored(previous) => format!(
            "El ajuste de Impr Pant ya estaba en el valor anterior ({}); solo se limpió el respaldo.",
            describe_previous(*previous)
        ),
        Outcome::Mismatch {
            current, written, ..
        } => mismatch_notice(*current, *written),
        Outcome::Unreadable(error) => format!(
            "No se pudo leer el ajuste de Impr Pant: {error}. No se tocó nada y el respaldo se conserva."
        ),
        Outcome::RestoreFailed(error) => format!(
            "No se pudo restaurar el ajuste de Impr Pant: {error}. El respaldo se conserva para reintentar."
        ),
        Outcome::Unverified { error, .. } => printscreen_change_notice(
            PrintScreenChange::Revert,
            &printscreen::Verification::Unreadable(error.clone()),
            &Ok(()),
        ),
        Outcome::ClearFailed { error, .. } => format!(
            "Se restauró el valor de Impr Pant, pero no se pudo limpiar el respaldo: {error}. Se reintentará al volver a deshacer."
        ),
    }
}

/// Aviso de la reconciliación del arranque (nunca toma Impr Pant).
pub(super) fn reconcile_notice(report: &printscreen::ReconcileReport, fallback: &str) -> String {
    use printscreen::ReconcileAction as Action;
    let mut notice = match &report.action {
        Action::Nothing | Action::Kept => String::new(),
        Action::Released(outcome) => release_notice(outcome),
        Action::Mismatch { current, written } => mismatch_notice(*current, *written),
        Action::Blocked => blocked_notice(fallback),
        Action::Unreadable(error) => {
            format!("No se pudo comprobar Impr Pant al arrancar: {error}. No se escribió nada.")
        }
    };
    if report.migrated {
        notice.push_str(" Se migró el respaldo de Impr Pant al registro nuevo.");
    }
    if report.conflict {
        notice.push_str(
            " El instalador y las preferencias guardaban valores distintos: se conservó el del instalador.",
        );
    }
    notice.trim().to_string()
}

/// Texto cuando la política de equipo retiene Impr Pant: no se toma; se
/// ofrece la alternativa persistida y su reserva.
pub(super) fn blocked_notice(fallback: &str) -> String {
    format!(
        "La política de este equipo impide que otras aplicaciones usen Impr Pant. Se usará la alternativa {fallback} (o {RESERVE_CAPTURE} si está ocupada)."
    )
}

/// Texto cuando el valor actual no es el escrito por Capturador: no se pisa.
pub(super) fn mismatch_notice(current: Option<u32>, written: u32) -> String {
    format!(
        "El ajuste actual de Impr Pant ({}) no es el que escribió Capturador ({written}). No se restaura para no pisar un cambio tuyo: cámbialo en Configuración de Windows o vuelve a tomar el atajo.",
        describe_value(current)
    )
}

fn describe_value(value: Option<u32>) -> String {
    match value {
        Some(value) => value.to_string(),
        None => "sin definir".into(),
    }
}

fn describe_previous(previous: printscreen::Previous) -> String {
    match previous {
        printscreen::Previous::Value(value) => format!("valor anterior {value}"),
        printscreen::Previous::Missing => "no existía antes".into(),
    }
}

/// `true` si el valor actual coincide con el previo guardado
/// (`Missing` equivale a que el valor no exista).
fn previous_matches(previous: printscreen::Previous, current: Option<u32>) -> bool {
    match (previous, current) {
        (printscreen::Previous::Missing, None) => true,
        (printscreen::Previous::Value(expected), Some(value)) => expected == value,
        _ => false,
    }
}

/// Exact previous value rebuilt from the persisted backup fields, or `None`
/// when there is nothing to revert (or the backup is inconsistent).
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "contrato del anfitrión: Ajustes (F4) decide cuándo usarlo"
    )
)]
pub(super) fn previous_from_backup(
    active: bool,
    was_present: bool,
    value: Option<u32>,
) -> Option<printscreen::Previous> {
    if !active {
        return None;
    }
    match (was_present, value) {
        (true, Some(value)) => Some(printscreen::Previous::Value(value)),
        (false, _) => Some(printscreen::Previous::Missing),
        // Present but without its value: better refuse than restore a guess.
        (true, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(
        raw: Result<Option<u32>, String>,
        policy: printscreen::Policy,
        record: Result<Option<printscreen::Record>, String>,
    ) -> PrintScreenSnapshot {
        PrintScreenSnapshot {
            state: printscreen::classify(raw.clone()),
            raw,
            policy,
            record,
        }
    }

    fn simple(raw: Result<Option<u32>, String>) -> PrintScreenSnapshot {
        snapshot(raw, printscreen::Policy::Yieldable, Ok(None))
    }

    fn record() -> printscreen::Record {
        printscreen::Record {
            active: true,
            previous: printscreen::Previous::Value(1),
            written: 0,
            origin: None,
            changed_at: None,
            last_change: None,
        }
    }

    /// La instantánea se reutiliza mientras no caduca: mostrar el panel o
    /// abrir Ajustes no repite las tres consultas al registro.
    #[test]
    fn a_fresh_snapshot_is_reused_until_it_expires() {
        let mut deferred = DeferredPrintScreen::default();
        let t0 = Instant::now();
        assert_eq!(deferred.fresh(t0), None, "sin lectura previa no hay nada");

        let stored = simple(Ok(Some(0)));
        deferred.store(t0, stored.clone());
        assert_eq!(deferred.fresh(t0 + Duration::from_secs(1)), Some(stored));
        assert_eq!(
            deferred.fresh(t0 + SNAPSHOT_INTERVAL),
            None,
            "pasado el intervalo toca releer"
        );
    }

    /// Escribir el registro o leer en síncrono invalida: el siguiente refresco
    /// vuelve a leer de verdad y no reutiliza el valor anterior.
    #[test]
    fn invalidation_forces_the_next_read() {
        let mut deferred = DeferredPrintScreen::default();
        let t0 = Instant::now();
        deferred.store(t0, simple(Ok(Some(1))));
        assert!(deferred.fresh(t0).is_some());

        deferred.invalidate();
        assert_eq!(deferred.fresh(t0), None);
        assert!(
            deferred.begin().is_some(),
            "la lectura invalidada se relanza"
        );
    }

    /// Una respuesta de worker vieja no pisa el valor actual: la generación
    /// manda aunque el worker termine después.
    #[test]
    fn a_stale_worker_response_never_overwrites_the_current_value() {
        let mut deferred = DeferredPrintScreen::default();
        let t0 = Instant::now();
        let stale_generation = deferred.begin().expect("primera lectura");

        // Mientras el worker lee, una escritura invalida y pide otra lectura.
        deferred.invalidate();
        let current_generation = deferred.begin().expect("segunda lectura");
        assert_ne!(stale_generation, current_generation);

        let old = simple(Ok(Some(1)));
        let new = simple(Ok(Some(0)));
        assert!(
            !deferred.land(stale_generation, t0, old),
            "la respuesta vieja se descarta"
        );
        assert_eq!(deferred.fresh(t0), None, "la vieja no quedó guardada");

        assert!(deferred.land(current_generation, t0, new.clone()));
        assert_eq!(deferred.fresh(t0), Some(new), "la actual sí se publica");
    }

    #[test]
    fn one_in_flight_read_per_generation() {
        let mut deferred = DeferredPrintScreen::default();
        let generation = deferred.begin().expect("primera");
        assert_eq!(deferred.begin(), None, "no se duplica la lectura en vuelo");
        let t0 = Instant::now();
        assert!(deferred.land(generation, t0, simple(Ok(Some(0)))));
        assert!(
            deferred.begin().is_some(),
            "al aterrizar se puede pedir otra"
        );
    }

    /// Un fallo de lectura se muestra como Unavailable, nunca como el valor
    /// anterior: la UI no afirma un estado que no midió.
    #[test]
    fn a_registry_read_error_is_unavailable_not_the_old_value() {
        let mut state = State::default();
        state.apply_printscreen_snapshot(snapshot(
            Ok(Some(0)),
            printscreen::Policy::Yieldable,
            Ok(Some(record())),
        ));
        assert_eq!(
            state.printscreen,
            Some(printscreen::SnippingState::Disabled)
        );
        assert_eq!(state.printscreen_current, Some(0));
        assert_eq!(state.printscreen_record, Some(record()));

        state.apply_printscreen_snapshot(snapshot(
            Err("acceso denegado".into()),
            printscreen::Policy::Unavailable("sin acceso".into()),
            Err("sin acceso al registro".into()),
        ));
        assert!(matches!(
            state.printscreen,
            Some(printscreen::SnippingState::Unavailable(_))
        ));
        assert_ne!(
            state.printscreen,
            Some(printscreen::SnippingState::Disabled),
            "no se conserva el valor viejo como actual"
        );
        assert_eq!(state.printscreen_current, None);
        assert_eq!(state.printscreen_record, None);
        assert!(matches!(
            state.printscreen_policy,
            Some(printscreen::Policy::Unavailable(_))
        ));
    }
}
