//! Atajos globales: registro, validación, estado y re-registro.
//!
//! La lógica vive aquí desde el refactor de `ui.rs`; F3 añade la alternativa de
//! captura persistida (con `Ctrl+Alt+X` como reserva) y su elección probada.

use super::*;

pub(super) const ACTION_COUNT: usize = 4;

/// Reserva del atajo alternativo de captura: se prueba después de la
/// alternativa persistida (`hotkeys.capture_fallback`) y es la única que
/// existía antes de F3.
pub(super) const RESERVE_CAPTURE: &str = printscreen::ALTERNATE_SHORTCUT;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ShortcutAction {
    Replace,
    Session,
    Finish,
    Save,
}

/// IDs estables para el portal (y KDE): no dependen de la combinación elegida.
pub(super) const PORTAL_ID_CAPTURE: &str = "capture";
pub(super) const PORTAL_ID_SESSION: &str = "session-toggle";
pub(super) const PORTAL_ID_FINISH: &str = "session-finish";
pub(super) const PORTAL_ID_SAVE: &str = "save-batch";
pub(super) const PORTAL_ID_ALTERNATE: &str = "capture-alternate";

impl ShortcutAction {
    pub(super) const ALL: [Self; ACTION_COUNT] =
        [Self::Replace, Self::Session, Self::Finish, Self::Save];

    pub(super) fn portal_id(self) -> &'static str {
        match self {
            Self::Replace => PORTAL_ID_CAPTURE,
            Self::Session => PORTAL_ID_SESSION,
            Self::Finish => PORTAL_ID_FINISH,
            Self::Save => PORTAL_ID_SAVE,
        }
    }

    pub(super) fn portal_description(self) -> &'static str {
        match self {
            Self::Replace => settings::HotkeyField::Capture.label(),
            Self::Session => settings::HotkeyField::SessionToggle.label(),
            Self::Finish => settings::HotkeyField::SessionFinish.label(),
            Self::Save => settings::HotkeyField::SaveBatch.label(),
        }
    }

    fn from_index(index: usize) -> Self {
        Self::ALL[index.min(ACTION_COUNT - 1)]
    }

    fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|action| *action == self)
            .unwrap_or(0)
    }
}

/// Handler registered with Windows for one configurable shortcut.
fn shortcut_handler(
    action: ShortcutAction,
) -> impl Fn(&mut State, &mut Tx) + Send + Sync + 'static {
    move |s, tx| match action {
        ShortcutAction::Replace => {
            s.note_printscreen_delivery();
            s.start_capture(CaptureMode::Region, false)
        }
        ShortcutAction::Session => s.session_shortcut(),
        ShortcutAction::Finish => s.finish(),
        ShortcutAction::Save => s.save(tx),
    }
}

/// Parses a stored shortcut without changing what is persisted.
///
/// Preferences default to the Spanish labels Windows shows ("Impr Pant")
/// while the recorder stores canonical chords ("printscreen"): both must
/// register. The translation table is `hotkeys::translate_chord`, shared with
/// the registration spec so the two paths cannot diverge.
pub(super) fn parse_hotkey(value: &str) -> Result<Shortcut, String> {
    crate::hotkeys::translate_chord(value)
        .parse::<Shortcut>()
        .map_err(|error| format!("«{value}» no es un atajo válido: {error}"))
}

/// Forma de registro que corresponde a un atajo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HotkeyRoute {
    /// Registro normal de Rune sobre la ventana del panel.
    Window,
    /// Hilo propio: Windows acepta la combinación sobre una ventana pero no la
    /// retiene (Impr Pant sin modificadores, RC-02).
    Thread(hotkey_host::Chord),
}

/// Elige la forma de registro de `value`.
///
/// Solo va al hilo el caso que `Chord::needs_thread_hotkey` identifica; todo lo
/// demás conserva el registro por ventana y debe ser un atajo válido de Rune.
/// La decisión no mira ventanas ni visibilidad: es función solo del atajo.
pub(super) fn hotkey_route(value: &str) -> Result<HotkeyRoute, String> {
    if let Ok(chord) = hotkey_host::Chord::parse(value) {
        if chord.needs_thread_hotkey() {
            return Ok(HotkeyRoute::Thread(chord));
        }
        // Fuera de Windows Impr Pant sin modificadores se registra con Rune
        // como atajo de ventana: no hay RegisterHotKey ni host de hilo.
        if chord.is_bare_printscreen() {
            parse_hotkey(value)?;
            return Ok(HotkeyRoute::Window);
        }
    }
    // Ctrl+S belongs to the window (local save): no field may register it
    // globally, or the global registration would consume the key before the
    // local handler sees it (HK-ATOMIC-01).
    crate::hotkeys::validate_global(value).map_err(|error| error.to_string())?;
    parse_hotkey(value)?;
    Ok(HotkeyRoute::Window)
}

/// Whether the fallback capture shortcut should be registered: the capture
/// chord is bare Print Screen and the key is not really available (Windows
/// keeps it, a blocking machine policy, or its own registration failed). Any
/// other capture chord already works, so no extra registration is needed.
///
/// A blocking machine policy (`MakePrintScreenKeyYieldable=0`) keeps the
/// fallback alive even when the user setting already reads 0: the policy, not
/// HKCU, is what retains the key, so dropping the alternate would leave the
/// user without any capture shortcut.
pub(super) fn alternate_capture_wanted(
    needs_fix: bool,
    policy_blocked: bool,
    capture_registered: bool,
    portal_unverified: bool,
    capture: &str,
) -> bool {
    (needs_fix || policy_blocked || !capture_registered || portal_unverified)
        && hotkey_host::Chord::parse(capture).is_ok_and(|chord| chord.is_bare_printscreen())
}

/// En Wayland el portal puede aceptar un ID y dejar la tecla sin activar; el
/// grab X11 nativo, en cambio, devuelve conflicto real. Solo el backend del
/// portal necesita la alternativa aunque Rune haya dicho «aceptado».
fn portal_shortcut_unverified() -> bool {
    #[cfg(target_os = "linux")]
    {
        crate::platform::wayland_session()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Alternativas de captura en orden: la persistida y, después, la reserva.
///
/// Descarta vacías, inválidas, repetidas y la propia combinación de captura
/// (registrarla dos veces fallaría).
pub(super) fn capture_fallback_candidates(preferences: &Preferences, capture: &str) -> Vec<String> {
    let mut seen: Vec<hotkey_host::Chord> = hotkey_host::Chord::parse(capture)
        .ok()
        .into_iter()
        .collect();
    [
        preferences.hotkeys.capture_fallback.clone(),
        RESERVE_CAPTURE.to_string(),
    ]
    .into_iter()
    .filter(|candidate| match hotkey_host::Chord::parse(candidate) {
        Ok(chord) if !seen.contains(&chord) => {
            seen.push(chord);
            true
        }
        _ => false,
    })
    .collect()
}

/// Prueba `candidates` en orden y devuelve la primera que se registra.
///
/// Los fallos se devuelven con su atajo para poder avisar de todos sin
/// prometer ninguno.
pub(super) fn first_registrable(
    candidates: &[String],
    mut try_register: impl FnMut(&str) -> Result<(), String>,
) -> (Option<String>, Vec<(String, String)>) {
    let mut failures = Vec::new();
    for candidate in candidates {
        match try_register(candidate) {
            Ok(()) => return (Some(candidate.clone()), failures),
            Err(error) => failures.push((candidate.clone(), error)),
        }
    }
    (None, failures)
}

/// `true` si dos textos son el mismo atajo ya normalizado.
pub(super) fn same_chord(first: &str, second: &str) -> bool {
    match (
        hotkey_host::Chord::parse(first),
        hotkey_host::Chord::parse(second),
    ) {
        (Ok(first), Ok(second)) => first == second,
        _ => first.eq_ignore_ascii_case(second),
    }
}

/// Validates a shortcut before a global registration, with one exception:
/// bare Print Screen. `hotkeys::parse` requires Ctrl or Alt, but plain Print
/// Screen is the default capture shortcut: on Windows it is retained by
/// `hotkey_host`'s own thread instead of Rune (RC-02) and on Linux Rune
/// registers it like any window shortcut.
pub(super) fn validate_global_hotkey(value: &str) -> Result<(), String> {
    if let Ok(chord) = hotkey_host::Chord::parse(value)
        && chord.is_bare_printscreen()
    {
        return Ok(());
    }
    crate::hotkeys::validate_global(value).map_err(|error| error.to_string())?;
    Ok(())
}

/// Registra un atajo en `live[index]`, soltando antes lo que hubiera vivo.
///
/// Devuelve `Ok(())` solo si el registro es real: el id de ventana quedó
/// guardado o el host de hilo confirmó `RegisterHotKey`. Si falla, la ranura
/// queda vacía y el error dice por qué, para que `Registration` nunca anuncie
/// un atajo que Windows no aceptó.
fn install_hotkey(
    handle: &AppHandle<State>,
    live: &mut LiveHotkeys,
    index: usize,
    value: &str,
) -> Result<(), String> {
    // Validar antes de soltar: un atajo inválido no debe tumbar el registro
    // que ya funcionaba.
    let route = hotkey_route(value)?;
    live.release(Some(handle), index);
    let action = ShortcutAction::from_index(index);
    match route {
        HotkeyRoute::Thread(chord) => {
            let app = handle.clone();
            let host = hotkey_host::ThreadHotkey::spawn(
                chord,
                Box::new(move || {
                    // El hilo del host nunca toca widgets: encola el mismo
                    // handler que corre la UI cuando el registro es de ventana.
                    let handler = shortcut_handler(action);
                    app.update(move |s, tx| handler(s, tx));
                }),
            )?;
            live.thread[index] = Some(host);
            Ok(())
        }
        HotkeyRoute::Window => {
            let shortcut = parse_hotkey(value)?;
            let id = handle
                .register_shortcut_named(
                    shortcut,
                    action.portal_id(),
                    action.portal_description(),
                    shortcut_handler(action),
                )
                .map_err(|error| registration_error(value, error))?;
            live.window[index] = Some(id);
            Ok(())
        }
    }
}

/// Readable form of a stored chord for the panel, without changing what is
/// persisted. Invalid chords are shown exactly as stored.
fn display_hotkey(value: &str) -> String {
    crate::hotkeys::parse(value)
        .map(|parsed| parsed.display())
        .unwrap_or_else(|_| value.to_string())
}

pub(super) fn registration_error(value: &str, error: ShortcutError) -> String {
    match error {
        ShortcutError::Conflict => {
            format!("«{value}» ya está en uso; elige otra combinación.")
        }
        other => format!("«{value}»: {other}"),
    }
}

#[derive(Default)]
pub(super) enum Registration {
    #[default]
    Pending,
    Accepted,
    Refused(String),
}

/// Registros vivos de los cuatro atajos configurables.
///
/// Un atajo está registrado de una sola forma a la vez: en la ventana del panel
/// (`window`, lo normal) o en un hilo propio (`thread`) cuando Windows acepta
/// la combinación sobre una ventana pero no la retiene (Impr Pant sin
/// modificadores, medido en RC-02). Una ranura está viva solo si una de las dos
/// formas existe; nunca se conservan las dos.
pub(super) struct LiveHotkeys {
    window: [Option<ShortcutId>; ACTION_COUNT],
    pub(super) thread: [Option<hotkey_host::ThreadHotkey>; ACTION_COUNT],
    /// Atajo alternativo de captura (la alternativa persistida o su reserva)
    /// mientras Impr Pant no está disponible; no es una ranura configurable y
    /// se suelta al arreglarse. Guarda el chord real para no prometer otro.
    alternate: Option<(ShortcutId, String)>,
}

impl Default for LiveHotkeys {
    fn default() -> Self {
        Self {
            window: std::array::from_fn(|_| None),
            thread: std::array::from_fn(|_| None),
            alternate: None,
        }
    }
}

impl LiveHotkeys {
    /// `true` si la ranura tiene un registro real en Windows.
    pub(super) fn is_registered(&self, index: usize) -> bool {
        self.window[index].is_some() || self.thread[index].is_some()
    }

    /// Suelta las dos formas posibles de una ranura. `handle` hace falta para
    /// desregistrar el atajo de ventana; las pruebas sin ventana pasan `None`.
    /// El host de hilo se para siempre (idempotente) para no dejar hilos
    /// huérfanos.
    pub(super) fn release(&mut self, handle: Option<&AppHandle<State>>, index: usize) {
        if let Some(id) = self.window[index].take()
            && let Some(handle) = handle
        {
            let _ = handle.unregister_shortcut(id);
        }
        if let Some(mut host) = self.thread[index].take() {
            host.stop();
        }
    }

    pub(super) fn release_all(&mut self, handle: Option<&AppHandle<State>>) {
        for index in 0..ACTION_COUNT {
            self.release(handle, index);
        }
        if let Some((id, _)) = self.alternate.take()
            && let Some(handle) = handle
        {
            let _ = handle.unregister_shortcut(id);
        }
    }
}

impl State {
    #[cfg(test)]
    pub fn can_retry_shortcuts(&self) -> bool {
        !self.busy
            && self
                .shortcuts
                .iter()
                .any(|slot| matches!(slot, Registration::Refused(_)))
    }
    pub(super) fn hotkey_specs(&self) -> [(ShortcutAction, String, &'static str); ACTION_COUNT] {
        let hotkeys = &self.preferences.hotkeys;
        [
            (
                ShortcutAction::Replace,
                hotkeys.capture.clone(),
                settings::HotkeyField::Capture.label(),
            ),
            (
                ShortcutAction::Session,
                hotkeys.session_toggle.clone(),
                settings::HotkeyField::SessionToggle.label(),
            ),
            (
                ShortcutAction::Finish,
                hotkeys.session_finish.clone(),
                settings::HotkeyField::SessionFinish.label(),
            ),
            (
                ShortcutAction::Save,
                hotkeys.save_batch.clone(),
                settings::HotkeyField::SaveBatch.label(),
            ),
        ]
    }
    /// Estado real de cada atajo configurable: cuál, combinación, estado y
    /// motivo. Se construye solo con lo que el panel ya sabe (`hotkey_specs`
    /// + `shortcuts`); no consulta Windows ni vuelve a registrar nada.
    pub fn shortcut_health(&self) -> Vec<crate::hotkeys::ShortcutHealth> {
        self.hotkey_specs()
            .into_iter()
            .zip(&self.shortcuts)
            .map(|((_, chord, label), slot)| {
                let (state, reason) = match slot {
                    Registration::Pending => (crate::hotkeys::ShortcutState::Pending, None),
                    Registration::Accepted => (crate::hotkeys::ShortcutState::Accepted, None),
                    Registration::Refused(reason) => {
                        (crate::hotkeys::ShortcutState::Refused, Some(reason.clone()))
                    }
                };
                crate::hotkeys::ShortcutHealth {
                    label,
                    chord: display_hotkey(&chord),
                    state,
                    reason,
                }
            })
            .collect()
    }
    /// Solo los atajos rechazados, en el orden de `hotkey_specs()`.
    #[cfg(test)]
    pub fn shortcut_failures(&self) -> Vec<crate::hotkeys::ShortcutHealth> {
        self.shortcut_health()
            .into_iter()
            .filter(crate::hotkeys::ShortcutHealth::is_failure)
            .collect()
    }
    /// Registration and delivery of each shortcut, as separate things.
    ///
    /// The registration state comes from the live slots. Delivery is only
    /// known to be blocked for Print Screen while Windows routes it to
    /// another app; everything else stays unverified, because an accepted
    /// registration is not proof that the key reaches Capturador
    /// (HK-ATOMIC-01).
    ///
    /// A `Pending` slot was never attempted, so it does not count in the
    /// totals while another slot has been resolved (the index keeps its
    /// place). With every slot pending they are all kept, so the status can
    /// say «sin comprobar» instead of «no hay atajos».
    pub fn shortcut_reports(&self) -> Vec<crate::hotkeys::ShortcutReport> {
        let health = self.shortcut_health();
        let any_resolved = health
            .iter()
            .any(|health| health.state != crate::hotkeys::ShortcutState::Pending);
        health
            .into_iter()
            .enumerate()
            .filter(|(_, health)| {
                !any_resolved || health.state != crate::hotkeys::ShortcutState::Pending
            })
            .map(|(index, health)| {
                let delivery = if index == 0 {
                    crate::hotkeys::printscreen_delivery(self.printscreen_needs_fix())
                } else {
                    crate::hotkeys::DeliveryState::Unverified
                };
                crate::hotkeys::ShortcutReport::new(health, delivery)
            })
            .collect()
    }
    pub fn shortcut_status(&self) -> String {
        let reports = self.shortcut_reports();
        let mut status = crate::hotkeys::registration_headline(&reports);
        let failures = reports
            .iter()
            .filter(|report| report.health.is_failure())
            .map(crate::hotkeys::ShortcutReport::summary)
            .collect::<Vec<_>>();
        if !failures.is_empty() {
            status.push(' ');
            status.push_str(&failures.join(" "));
            status.push_str(
                " Prueba otra combinación en Ajustes → Atajos o cierra la aplicación que use ese atajo.",
            );
        }
        status
    }
    pub(super) fn register_missing(
        &mut self,
        specs: &[(ShortcutAction, String, &'static str)],
        mut register: impl FnMut(ShortcutAction, &str, &mut LiveHotkeys) -> Result<(), String>,
    ) {
        let Ok(mut live) = self.live_hotkeys.lock() else {
            return;
        };
        for (index, (action, chord, _)) in specs.iter().enumerate() {
            if matches!(self.shortcuts[index], Registration::Accepted) {
                continue;
            }
            match register(*action, chord, &mut live) {
                Ok(()) => self.shortcuts[index] = Registration::Accepted,
                Err(error) => self.shortcuts[index] = Registration::Refused(error),
            }
        }
    }
    pub fn retry_shortcuts(&mut self) {
        if self.busy {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let specs = self.hotkey_specs();
        self.register_missing(&specs, |action, chord, live| {
            // Ctrl+S is reserved for the window in every field, not only the
            // save one (HK-ATOMIC-01).
            validate_global_hotkey(chord)?;
            install_hotkey(&handle, live, action.index(), chord)
        });
        self.sync_alternate_capture();
        self.schedule_kde_shortcut_reinforcement();
    }
    /// Registers the fallback capture shortcut while bare Print Screen is not
    /// really available, so the alternative the UI offers is real; releases it
    /// once Print Screen works again. The persisted fallback goes first and
    /// Ctrl+Alt+X is the reserve. A failure is reported, never promised.
    pub(super) fn sync_alternate_capture(&mut self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let wanted = alternate_capture_wanted(
            self.printscreen_needs_fix(),
            self.printscreen_policy_blocked(),
            matches!(self.shortcuts[0], Registration::Accepted),
            portal_shortcut_unverified(),
            &self.preferences.hotkeys.capture,
        );
        let candidates =
            capture_fallback_candidates(&self.preferences, &self.preferences.hotkeys.capture);
        let (chosen, failures) = {
            let Ok(mut live) = self.live_hotkeys.lock() else {
                return;
            };
            if !wanted {
                if let Some((id, _)) = live.alternate.take() {
                    let _ = handle.unregister_shortcut(id);
                }
                return;
            }
            // Si la alternativa viva sigue siendo una candidata, se conserva.
            if let Some((_, held)) = &live.alternate
                && candidates
                    .iter()
                    .any(|candidate| same_chord(candidate, held))
            {
                return;
            }
            if let Some((id, _)) = live.alternate.take() {
                let _ = handle.unregister_shortcut(id);
            }
            let mut registered = None;
            let (first, failed) = first_registrable(&candidates, |candidate| {
                let shortcut = parse_hotkey(candidate)?;
                match handle.register_shortcut_named(
                    shortcut,
                    PORTAL_ID_ALTERNATE,
                    settings::HotkeyField::CaptureFallback.label(),
                    shortcut_handler(ShortcutAction::Replace),
                ) {
                    Ok(id) => {
                        registered = Some((id, candidate.to_string()));
                        Ok(())
                    }
                    Err(error) => Err(registration_error(candidate, error)),
                }
            });
            if let Some((id, chord)) = registered {
                live.alternate = Some((id, chord));
            }
            (first, failed)
        };
        let preferred = &self.preferences.hotkeys.capture_fallback;
        if let Some(chord) = chosen {
            if !same_chord(&chord, preferred) {
                self.printscreen_notice = format!(
                    "La alternativa {preferred} no está disponible; se registró {chord} como reserva."
                );
            }
        } else if !failures.is_empty() {
            let detail = failures
                .iter()
                .map(|(candidate, error)| format!("{candidate}: {error}"))
                .collect::<Vec<_>>()
                .join("; ");
            self.printscreen_notice =
                format!("No se pudo registrar ninguna alternativa de captura ({detail}).");
        }
    }
    /// `true` si el atajo de captura es Impr Pant y su registro fue rechazado
    /// (por ejemplo, ocupado por otra aplicación).
    pub(super) fn capture_registration_failed(&self) -> bool {
        self.preferences.hotkeys.capture_uses_printscreen()
            && matches!(self.shortcuts[0], Registration::Refused(_))
    }
    /// The alternate capture shortcut, only while it is really registered.
    pub fn alternate_capture(&self) -> Option<String> {
        let live = self.live_hotkeys.lock().ok()?;
        live.alternate.as_ref().map(|(_, chord)| chord.clone())
    }
    /// Copia la verdad viva a las ranuras de `Registration`: una ranura
    /// registrada queda `Accepted`; una que ya no lo está deja de fingir éxito
    /// y pasa a `Refused` con el motivo disponible.
    pub(super) fn sync_registrations_from_live(
        &mut self,
        indices: &[usize],
        failure: Option<&str>,
    ) {
        let Ok(live) = self.live_hotkeys.lock() else {
            return;
        };
        for index in indices {
            if live.is_registered(*index) {
                self.shortcuts[*index] = Registration::Accepted;
            } else {
                self.shortcuts[*index] =
                    Registration::Refused(failure.map(str::to_string).unwrap_or_else(|| {
                        "no quedó registrado; reintenta desde Ajustes → Atajos.".into()
                    }));
            }
        }
    }
    /// Re-registers every shortcut with the current preferences (used after a
    /// Print Screen setting change or an alternative shortcut).
    pub(super) fn reregister_all_shortcuts(&mut self) -> Result<(), String> {
        let Some(handle) = self.handle.clone() else {
            return Err("El panel no está inicializado.".into());
        };
        let all = (0..ACTION_COUNT).collect::<Vec<_>>();
        // Suelta la alternativa si dejó de quererse antes de volver a registrar:
        // si el campo pasa a ser Ctrl+Alt+X, su registro ocuparía la combinación.
        self.sync_alternate_capture();
        let result = reregister_hotkeys(
            &handle,
            &self.live_hotkeys,
            &self.preferences,
            &self.preferences,
            &all,
        );
        // El estado publicado sale del registro real, no del deseo: si la
        // reversión tampoco pudo registrar, la fila lo dice.
        self.sync_registrations_from_live(&all, result.as_ref().err().map(String::as_str));
        // Y la registra si ahora hace falta (banda de Impr Pant visible).
        self.sync_alternate_capture();
        self.schedule_kde_shortcut_reinforcement();
        result
    }

    /// Prepara las peticiones para el refuerzo de KDE con los atajos que el
    /// portal ya aceptó (incluido el alternativo si está vivo).
    #[cfg(target_os = "linux")]
    pub(super) fn kde_shortcut_requests(&self) -> Vec<crate::platform::KdeShortcutRequest> {
        let mut requests = Vec::new();
        let specs = self.hotkey_specs();
        for (index, ((action, stored, _), registration)) in
            specs.iter().zip(&self.shortcuts).enumerate()
        {
            if !matches!(registration, Registration::Accepted) {
                continue;
            }
            let Ok(shortcut) = parse_hotkey(stored) else {
                continue;
            };
            requests.push(crate::platform::KdeShortcutRequest {
                slot: index,
                action_id: action.portal_id(),
                description: action.portal_description(),
                chord: shortcut.to_string(),
            });
        }
        if let Ok(live) = self.live_hotkeys.lock()
            && let Some((_, chord)) = &live.alternate
            && let Ok(shortcut) = parse_hotkey(chord)
        {
            requests.push(crate::platform::KdeShortcutRequest {
                slot: usize::MAX,
                action_id: PORTAL_ID_ALTERNATE,
                description: settings::HotkeyField::CaptureFallback.label(),
                chord: shortcut.to_string(),
            });
        }
        requests
    }

    /// Lanza fuera del hilo de UI la comprobación/refuerzo de KDE. En otros
    /// escritorios o en X11 nativo no hace nada.
    pub(super) fn schedule_kde_shortcut_reinforcement(&mut self) {
        #[cfg(target_os = "linux")]
        self.schedule_kde_shortcut_reinforcement_linux();
    }

    #[cfg(target_os = "linux")]
    fn schedule_kde_shortcut_reinforcement_linux(&mut self) {
        if !crate::platform::wayland_session() || !crate::platform::is_kde_session() {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let requests = self.kde_shortcut_requests();
        if requests.is_empty() {
            return;
        }
        self.kde_shortcut_generation = self.kde_shortcut_generation.wrapping_add(1);
        let generation = self.kde_shortcut_generation;
        let worker = thread::Builder::new()
            .name("capturador-kde-shortcuts".into())
            .spawn(move || {
                let outcomes = crate::platform::reinforce_shortcuts(&requests);
                handle.update(move |s, _| {
                    s.finish_kde_shortcut_reinforcement(generation, outcomes);
                });
            });
        if let Err(error) = worker {
            eprintln!("capturador: no se pudo comprobar KGlobalAccel: {error}");
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn finish_kde_shortcut_reinforcement(
        &mut self,
        generation: u64,
        outcomes: Vec<crate::platform::KdeShortcutOutcome>,
    ) {
        if generation != self.kde_shortcut_generation {
            return;
        }
        let mut changed = false;
        for outcome in outcomes {
            if outcome.slot >= ACTION_COUNT {
                continue;
            }
            if let crate::platform::KdeShortcutState::NotActive(reason) = outcome.state
                && matches!(self.shortcuts[outcome.slot], Registration::Accepted)
            {
                self.shortcuts[outcome.slot] = Registration::Refused(reason);
                changed = true;
            }
        }
        if changed {
            self.sync_settings_status();
        }
    }
}

/// Sondea el registro real de `value` con un id temporal y lo suelta.
///
/// Impr Pant sin modificadores va a su hilo propio, así que aquí no se sondea:
/// lo prueba el registro real del host. Para el resto, un `FALSE` de Windows es
/// un fallo y 1409 llega como «ocupado» gracias a `registration_error`.
pub(super) fn probe_hotkey(
    value: &str,
    mut try_register: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    match hotkey_route(value)? {
        HotkeyRoute::Thread(_) => Ok(()),
        HotkeyRoute::Window => try_register(value),
    }
}

/// Ranura global de un campo, o `None` para la alternativa de captura, que no
/// ocupa una ranura fija: se registra aparte solo mientras hace falta.
pub(super) fn hotkey_field_index(field: settings::HotkeyField) -> Option<usize> {
    match field {
        settings::HotkeyField::Capture => Some(0),
        settings::HotkeyField::SessionToggle => Some(1),
        settings::HotkeyField::SessionFinish => Some(2),
        settings::HotkeyField::SaveBatch => Some(3),
        settings::HotkeyField::CaptureFallback => None,
    }
}

pub(super) fn hotkey_values(prefs: &Preferences) -> [String; ACTION_COUNT] {
    [
        prefs.hotkeys.capture.clone(),
        prefs.hotkeys.session_toggle.clone(),
        prefs.hotkeys.session_finish.clone(),
        prefs.hotkeys.save_batch.clone(),
    ]
}

/// Registers `after`'s shortcuts for `indices`, replacing the live ones.
///
/// All targets are parsed before any registration is touched. If one
/// registration is refused (a conflict, an invalid chord…), the new ones are
/// released and `before`'s shortcuts are registered again, so the running app
/// keeps working with the confirmed values.
pub(super) fn reregister_hotkeys(
    handle: &AppHandle<State>,
    live: &Mutex<LiveHotkeys>,
    before: &Preferences,
    after: &Preferences,
    indices: &[usize],
) -> Result<(), String> {
    let new_values = hotkey_values(after);
    let old_values = hotkey_values(before);
    // Validar todo antes de tocar ningún registro vivo. Ctrl+S se reserva en
    // cualquier campo (HK-ATOMIC-01).
    for index in indices {
        let value = &new_values[*index];
        validate_global_hotkey(value)?;
        hotkey_route(value)?;
    }
    // Foto conservadora de lo registrado: los valores confirmados como cota.
    // Soltar una ranura libre es inocuo; soltar de menos se detecta al aplicar
    // el plan y se revierte.
    let current: Vec<Option<String>> = {
        let slots = live
            .lock()
            .map_err(|_| "El registro de atajos está bloqueado.".to_string())?;
        (0..ACTION_COUNT)
            .map(|index| {
                slots
                    .is_registered(index)
                    .then(|| old_values[index].clone())
            })
            .collect()
    };
    let desired = indices
        .iter()
        .map(|index| (*index, new_values[*index].clone()))
        .collect::<Vec<_>>();
    let plan = crate::hotkeys::plan_reregistration(&current, &desired)
        .map_err(|error| error.to_string())?;
    // El plan suelta todo lo que cambia antes de registrar nada, así una
    // permutación (A↔B) no choca consigo misma; si un registro falla se
    // suelta lo nuevo y se restaura lo anterior.
    crate::hotkeys::apply_reregistration(
        &plan,
        |index| {
            if let Ok(mut slots) = live.lock() {
                slots.release(Some(handle), index);
            }
        },
        |index, chord| {
            let mut slots = live
                .lock()
                .map_err(|_| "El registro de atajos está bloqueado.".to_string())?;
            install_hotkey(handle, &mut slots, index, chord)
        },
    )
    .map_err(|failure| failure.to_string())
}

/// Solo pruebas de la vista: siembra los estados de registro sin tocar Windows.
#[cfg(test)]
impl State {}
