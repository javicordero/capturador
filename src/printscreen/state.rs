//! Estado observable de Impr Pant, política, detección y caché.
//!
//! Agrupa lo que la UI consulta sin escribir: [`SnippingState`], [`Summary`],
//! [`Policy`], [`Detection`], [`Cache`] y la verificación de la relectura
//! ([`Verification`]). El acceso al registro vive en [`super::registry`] y los
//! textos de aviso en [`super::messages`].

use std::time::{Duration, Instant};

use crate::platform::RegistryHive;

use super::messages::{applied_notice, fallback_advice};
use super::registry::{
    KEYBOARD_SUBKEY, VALUE_NAME, read_policy_value, read_user_value, restore_at,
};

/// Intervalo por defecto entre lecturas reales del registro en [`Cache`].
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "intervalo de la caché de sondeo de Impr Pant: solo lo usan las pruebas"
    )
)]
pub const CACHE_INTERVAL: Duration = Duration::from_secs(5);

/// Estado observable del ajuste de usuario.
///
/// Cada variante afirma solo lo que se midió: el valor leído en HKCU. No
/// describe el comportamiento efectivo de la tecla (eso depende además de la
/// directiva de equipo y de quién registre el atajo):
///
/// - [`Disabled`](Self::Disabled): se leyó 0. Es el único caso en que se puede
///   afirmar que el ajuste de usuario no entrega Impr Pant a Recortes.
/// - [`Enabled`](Self::Enabled): se leyó un valor distinto de 0 (1 u otro).
///   El ajuste de usuario sí entrega la tecla.
/// - [`Missing`](Self::Missing): se comprobó que el valor no existe
///   (`ERROR_FILE_NOT_FOUND`/`ERROR_PATH_NOT_FOUND`). No se midió ninguna
///   asignación: solo se sabe que Windows aplicará su valor por defecto, que
///   en Windows 11 abre Recortes. Fijarlo en 0 es una recomendación, no la
///   corrección de un valor medido.
/// - [`Unavailable`](Self::Unavailable): la consulta falló (acceso denegado,
///   clave bloqueada, tipo inesperado…). No se puede afirmar nada sobre el
///   valor; el mensaje explica el fallo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SnippingState {
    /// Valor 0 medido: Impr Pant queda para las aplicaciones.
    Disabled,
    /// Valor distinto de 0 medido: Impr Pant abre Recortes.
    Enabled,
    /// El valor no existe: solo se sabe que regirá el valor por defecto.
    Missing,
    /// No se pudo consultar; el texto describe el fallo.
    Unavailable(String),
}

impl SnippingState {
    /// `true` si conviene avisar y ofrecer el cambio.
    ///
    /// Incluye `Missing`, donde no hay valor medido: el aviso se apoya en el
    /// valor por defecto de Windows 11 (Recortes), no en una asignación leída.
    pub fn needs_fix(&self) -> bool {
        matches!(self, Self::Enabled | Self::Missing)
    }

    /// Texto breve para el panel/Ajustes.
    pub fn label(&self) -> String {
        match self {
            Self::Disabled => "Impr Pant está disponible para Capturador.".into(),
            Self::Enabled => "Impr Pant está asignado a Recortes.".into(),
            Self::Missing => {
                "El ajuste de Impr Pant no está definido en Windows: se usará su valor por \
                 defecto (Recortes). Puedes fijarlo explícitamente en 0 para dejarlo \
                 disponible para Capturador."
                    .into()
            }
            Self::Unavailable(error) => format!("No se pudo leer el ajuste de Impr Pant: {error}"),
        }
    }
}

/// Resumen mínimo del ajuste para Ajustes: un discriminador explícito, sin
/// depender del texto largo de [`SnippingState::label`].
///
/// La vista elige el texto corto y el botón a partir de esta variante; el texto
/// largo del anfitrión queda para el panel y los avisos. No se infiere nada del
/// texto: son cuatro casos cerrados y medidos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Summary {
    /// Se leyó un valor distinto de 0 (1 u otro): Windows entrega Impr Pant a
    /// Recortes.
    Snipping,
    /// Se leyó 0: Capturador puede interceptar la tecla.
    Capturador,
    /// Se comprobó que el valor no existe; rige el valor por defecto de Windows.
    Undefined,
    /// La consulta falló; no se puede afirmar nada del valor.
    Unreadable,
}

impl SnippingState {
    /// Discriminador de las cuatro variantes para la vista de Ajustes.
    pub fn summary(&self) -> Summary {
        match self {
            Self::Disabled => Summary::Capturador,
            Self::Enabled => Summary::Snipping,
            Self::Missing => Summary::Undefined,
            Self::Unavailable(_) => Summary::Unreadable,
        }
    }
}

/// Valor previo para poder revertir.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Previous {
    /// El valor no existía; revertir consiste en borrarlo.
    Missing,
    /// Existía con este DWORD.
    Value(u32),
}

/// Política de equipo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Policy {
    /// Apps pueden interceptar (ausente o 1).
    Yieldable,
    /// Windows retiene Impr Pant; ninguna app puede interceptarla.
    Blocked,
    /// No se pudo consultar.
    Unavailable(String),
}

/// Clasifica el valor leído de HKCU (sin tocar el registro).
pub fn classify(value: Result<Option<u32>, String>) -> SnippingState {
    match value {
        Ok(Some(0)) => SnippingState::Disabled,
        Ok(Some(1)) => SnippingState::Enabled,
        Ok(Some(_)) => SnippingState::Enabled, // cualquier valor distinto de 0 activa
        Ok(None) => SnippingState::Missing,
        Err(error) => SnippingState::Unavailable(error),
    }
}

/// Clasifica la política de equipo.
pub fn classify_policy(value: Result<Option<u32>, String>) -> Policy {
    match value {
        Ok(Some(0)) => Policy::Blocked,
        Ok(Some(_)) | Ok(None) => Policy::Yieldable,
        Err(error) => Policy::Unavailable(error),
    }
}

/// Lee el ajuste actual de usuario.
pub fn state() -> SnippingState {
    classify(read_user_value())
}

/// Lee la política de equipo.
pub fn policy() -> Policy {
    classify_policy(read_policy_value())
}

/// Restaura el valor previo **exacto**: si no existía, borra el valor; si
/// existía, reescribe su mismo DWORD (nunca inventa un 1 ni un 0).
pub fn restore(previous: Previous) -> Result<(), String> {
    restore_at(
        RegistryHive::CurrentUser,
        KEYBOARD_SUBKEY,
        VALUE_NAME,
        previous,
    )
}

/// Instantánea coherente del ajuste de usuario y de la directiva de equipo.
///
/// La construye `detect()`; el hub puede guardarla en lugar de dos valores
/// separados. Construirla no lee el registro.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "instantánea de detección de Impr Pant ejercitada solo por pruebas"
    )
)]
pub struct Detection {
    /// Ajuste de usuario (HKCU\Control Panel\Keyboard).
    pub state: SnippingState,
    /// Directiva de equipo (MakePrintScreenKeyYieldable).
    pub policy: Policy,
    /// `true` si conviene ofrecer el cambio de usuario.
    pub needs_fix: bool,
    /// `true` si la directiva impide interceptar la tecla.
    pub blocked: bool,
}

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "derivaciones de la detección de Impr Pant ejercitadas solo por pruebas"
    )
)]
impl Detection {
    /// Deriva los avisos del par (ajuste, directiva).
    pub fn new(state: SnippingState, policy: Policy) -> Self {
        let needs_fix = state.needs_fix();
        let blocked = matches!(policy, Policy::Blocked);
        Self {
            state,
            policy,
            needs_fix,
            blocked,
        }
    }

    /// `true` solo si escribir 0 tendría efecto: hace falta el cambio y la
    /// directiva no bloquea la tecla.
    pub fn actionable(&self) -> bool {
        self.needs_fix && !self.blocked
    }

    /// Texto de salida si la directiva bloquea Impr Pant.
    pub fn fallback(&self) -> Option<&'static str> {
        self.blocked.then(fallback_advice)
    }

    /// Texto breve para el panel o Ajustes: el bloqueo manda sobre el detalle
    /// del valor de usuario, salvo que la lectura haya fallado.
    pub fn label(&self) -> String {
        if self.blocked && !matches!(self.state, SnippingState::Unavailable(_)) {
            "La directiva de equipo bloquea Impr Pant: no es interceptable.".into()
        } else {
            self.state.label()
        }
    }
}

/// `true` si toca leer: no hay lectura previa o pasó el intervalo.
///
/// `now` se inyecta para probar la caché sin relojes reales; un reloj que
/// retrocede no fuerza lectura (satura en cero).
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "caducidad de la caché de Impr Pant ejercitada solo por pruebas"
    )
)]
pub fn should_read(last_at: Option<Instant>, now: Instant, interval: Duration) -> bool {
    match last_at {
        None => true,
        Some(at) => now.saturating_duration_since(at) >= interval,
    }
}

/// Sondeo en caliente con memoria: como máximo una lectura real cada
/// `interval`, o antes si el hub llama a `invalidate()`.
///
/// No crea hilo ni temporizador: el hub lo llama desde el hilo de UI y solo
/// hay dos consultas al registro cuando la instantánea caduca. `poll_with` y
/// `refresh_with` permiten inyectar la lectura y el reloj en pruebas.
#[derive(Debug)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "caché de sondeo de Impr Pant ejercitada solo por pruebas"
    )
)]
pub struct Cache {
    interval: Duration,
    last_at: Option<Instant>,
    last: Option<Detection>,
}

impl Default for Cache {
    fn default() -> Self {
        Self::new(CACHE_INTERVAL)
    }
}

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "operaciones de la caché de Impr Pant ejercitadas solo por pruebas"
    )
)]
impl Cache {
    /// Caché con el intervalo indicado (`Duration::ZERO` lee siempre).
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            last_at: None,
            last: None,
        }
    }

    pub fn interval(&self) -> Duration {
        self.interval
    }

    /// Última detección conocida, aunque haya caducado.
    pub fn cached(&self) -> Option<&Detection> {
        self.last.as_ref()
    }

    /// Tiempo desde la última lectura real, si la hubo.
    pub fn age(&self, now: Instant) -> Option<Duration> {
        self.last_at.map(|at| now.saturating_duration_since(at))
    }

    /// `true` si el próximo `poll` leería el registro.
    pub fn is_stale(&self, now: Instant) -> bool {
        should_read(self.last_at, now, self.interval)
    }

    /// Igual que `poll` con reloj y lectura inyectados.
    pub fn poll_with<F>(&mut self, now: Instant, read: F) -> &Detection
    where
        F: FnOnce() -> Detection,
    {
        if should_read(self.last_at, now, self.interval) {
            self.last = Some(read());
            self.last_at = Some(now);
        }
        self.last.as_ref().expect("poll_with deja una detección")
    }

    /// Igual que `refresh` con reloj y lectura inyectados.
    pub fn refresh_with<F>(&mut self, now: Instant, read: F) -> &Detection
    where
        F: FnOnce() -> Detection,
    {
        self.last = Some(read());
        self.last_at = Some(now);
        self.last.as_ref().expect("refresh_with deja una detección")
    }

    /// Marca la instantánea como caducada sin perder el último valor.
    /// Se llama tras `disable()` o `restore()` para que el próximo `poll`
    /// relea sin esperar al intervalo.
    pub fn invalidate(&mut self) {
        self.last_at = None;
    }
}

/// Resultado de releer el ajuste después de escribir 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verification {
    /// La relectura devolvió 0: el ajuste está aplicado.
    Applied,
    /// La relectura devolvió otro estado.
    NotApplied(SnippingState),
    /// No se pudo releer.
    Unreadable(String),
}

impl Verification {
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "verificación de Impr Pant usada por pruebas; Ajustes (F4) decide si la muestra"
        )
    )]
    pub fn is_applied(&self) -> bool {
        matches!(self, Self::Applied)
    }

    /// Texto para el aviso de Ajustes; incluye el requisito de reinicio.
    pub fn message(&self) -> String {
        match self {
            Self::Applied => applied_notice(),
            Self::NotApplied(state) => format!(
                "Se releyó el ajuste de Impr Pant y no quedó en 0: {}. Comprueba también la directiva de equipo y, si persiste, cierra sesión y vuelve a entrar.",
                state.label()
            ),
            Self::Unreadable(error) => format!("No se pudo releer el ajuste de Impr Pant: {error}"),
        }
    }
}

/// Lectura cruda del valor de usuario, para `verify_disabled` y diagnóstico.
/// Solo lee; no modifica nada.
pub fn read_user_raw() -> Result<Option<u32>, String> {
    read_user_value()
}

/// Comprueba, con la relectura inyectada, que escribir 0 dejó Disabled.
///
/// El hub llama con `verify_disabled(read_user_raw())` tras `disable()`;
/// las pruebas pasan valores sin tocar el registro.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "verificación de Impr Pant usada por pruebas; Ajustes (F4) decide si la muestra"
    )
)]
pub fn verify_disabled(read_back: Result<Option<u32>, String>) -> Verification {
    verify_state(&classify(read_back))
}

/// Igual que `verify_disabled` partiendo de un estado ya clasificado.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "verificación de Impr Pant usada por pruebas; Ajustes (F4) decide si la muestra"
    )
)]
pub fn verify_state(state: &SnippingState) -> Verification {
    match state {
        SnippingState::Disabled => Verification::Applied,
        SnippingState::Unavailable(error) => Verification::Unreadable(error.clone()),
        other => Verification::NotApplied(other.clone()),
    }
}

impl Previous {
    /// `true` si `current` es exactamente este valor previo
    /// (`Missing` equivale a que el valor no exista).
    pub(super) fn matches(self, current: Option<u32>) -> bool {
        match (self, current) {
            (Self::Missing, None) => true,
            (Self::Value(expected), Some(value)) => expected == value,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_and_one_need_the_fix_zero_does_not() {
        assert!(classify(Ok(None)).needs_fix());
        assert!(classify(Ok(Some(1))).needs_fix());
        assert!(classify(Ok(Some(7))).needs_fix());
        assert!(!classify(Ok(Some(0))).needs_fix());
        assert!(classify(Err("boom".into())).label().contains("boom"));
    }

    #[test]
    fn policy_zero_blocks_and_absent_or_one_yields() {
        assert_eq!(classify_policy(Ok(Some(0))), Policy::Blocked);
        assert_eq!(classify_policy(Ok(None)), Policy::Yieldable);
        assert_eq!(classify_policy(Ok(Some(1))), Policy::Yieldable);
        assert!(matches!(
            classify_policy(Err("x".into())),
            Policy::Unavailable(_)
        ));
    }

    #[test]
    fn previous_roundtrips_without_registry() {
        assert_eq!(Previous::Missing, Previous::Missing);
        assert_eq!(Previous::Value(1), Previous::Value(1));
        assert_ne!(Previous::Value(0), Previous::Missing);
    }

    #[test]
    fn detection_derives_actionable_and_blocked_without_io() {
        let enabled = Detection::new(SnippingState::Enabled, Policy::Yieldable);
        assert!(enabled.needs_fix);
        assert!(!enabled.blocked);
        assert!(enabled.actionable());
        assert_eq!(enabled.fallback(), None);
        assert_eq!(enabled.label(), SnippingState::Enabled.label());

        let blocked = Detection::new(SnippingState::Enabled, Policy::Blocked);
        assert!(blocked.needs_fix);
        assert!(blocked.blocked);
        assert!(
            !blocked.actionable(),
            "escribir HKCU no ayuda con la directiva en 0"
        );
        assert_eq!(blocked.fallback(), Some(fallback_advice()));
        assert!(blocked.label().contains("no es interceptable"));

        let fixed_but_blocked = Detection::new(SnippingState::Disabled, Policy::Blocked);
        assert!(!fixed_but_blocked.needs_fix);
        assert!(fixed_but_blocked.blocked);
        assert!(!fixed_but_blocked.actionable());
    }

    #[test]
    fn detection_keeps_read_errors_visible_when_the_policy_blocks() {
        let detection = Detection::new(
            SnippingState::Unavailable("registro".into()),
            Policy::Blocked,
        );
        assert!(detection.label().contains("registro"));
        assert!(detection.blocked);
        assert_eq!(detection.fallback(), Some(fallback_advice()));
    }

    #[test]
    fn unknown_policy_does_not_block_the_offer() {
        let detection = Detection::new(SnippingState::Missing, Policy::Unavailable("x".into()));
        assert!(detection.actionable());
        assert_eq!(detection.fallback(), None);
        assert!(!detection.blocked);
    }

    #[test]
    fn should_read_only_after_the_interval() {
        let start = Instant::now();
        let interval = Duration::from_secs(5);
        assert!(should_read(None, start, interval));
        assert!(!should_read(
            Some(start),
            start + Duration::from_secs(4),
            interval
        ));
        assert!(should_read(Some(start), start + interval, interval));
        assert!(should_read(Some(start), start, Duration::ZERO));
        // Un reloj que retrocede no fuerza lectura.
        assert!(!should_read(
            Some(start + Duration::from_secs(2)),
            start,
            interval
        ));
    }

    #[test]
    fn cache_reads_once_per_interval_and_tracks_its_age() {
        let start = Instant::now();
        let reads = std::cell::Cell::new(0_u32);
        let read = || {
            reads.set(reads.get() + 1);
            Detection::new(SnippingState::Missing, Policy::Yieldable)
        };
        let mut cache = Cache::new(Duration::from_secs(5));
        assert_eq!(cache.interval(), Duration::from_secs(5));
        assert!(cache.cached().is_none());
        assert_eq!(cache.age(start), None);
        assert!(cache.is_stale(start));

        cache.poll_with(start, read);
        cache.poll_with(start + Duration::from_secs(4), read);
        assert_eq!(reads.get(), 1, "dentro del intervalo no se lee");
        assert_eq!(
            cache.age(start + Duration::from_secs(4)),
            Some(Duration::from_secs(4))
        );
        assert!(!cache.is_stale(start + Duration::from_secs(4)));

        let later = cache.poll_with(start + Duration::from_secs(5), read);
        assert_eq!(later.state, SnippingState::Missing);
        assert_eq!(reads.get(), 2, "al cumplirse el intervalo se relee");
        assert_eq!(
            cache.age(start + Duration::from_secs(5)),
            Some(Duration::ZERO)
        );
    }

    #[test]
    fn invalidate_and_refresh_force_a_fresh_read() {
        let start = Instant::now();
        let reads = std::cell::Cell::new(0_u32);
        let read = || {
            reads.set(reads.get() + 1);
            Detection::new(SnippingState::Enabled, Policy::Yieldable)
        };
        let mut cache = Cache::default();
        assert_eq!(cache.interval(), CACHE_INTERVAL);

        cache.poll_with(start, read);
        assert_eq!(reads.get(), 1);

        cache.invalidate();
        assert!(cache.is_stale(start + Duration::from_secs(1)));
        assert_eq!(
            cache.cached().map(|d| d.state.clone()),
            Some(SnippingState::Enabled),
            "invalidate conserva el último valor"
        );
        cache.poll_with(start + Duration::from_secs(1), read);
        assert_eq!(reads.get(), 2, "invalidate adelanta la relectura");

        cache.refresh_with(start + Duration::from_secs(1), read);
        assert_eq!(reads.get(), 3, "refresh lee aunque no haya caducado");
    }

    #[test]
    fn zero_read_back_confirms_the_write_and_anything_else_does_not() {
        assert_eq!(verify_disabled(Ok(Some(0))), Verification::Applied);
        assert!(verify_disabled(Ok(Some(0))).is_applied());
        assert_eq!(
            verify_disabled(Ok(Some(1))),
            Verification::NotApplied(SnippingState::Enabled)
        );
        assert_eq!(
            verify_disabled(Ok(None)),
            Verification::NotApplied(SnippingState::Missing)
        );
        assert_eq!(
            verify_disabled(Ok(Some(9))),
            Verification::NotApplied(SnippingState::Enabled)
        );
        let unreadable = verify_disabled(Err("sin acceso".into()));
        assert_eq!(unreadable, Verification::Unreadable("sin acceso".into()));
        assert!(unreadable.message().contains("sin acceso"));
    }

    #[test]
    fn verification_accepts_only_a_disabled_state() {
        for state in [SnippingState::Enabled, SnippingState::Missing] {
            assert!(state.needs_fix());
            assert!(!verify_state(&state).is_applied());
        }
        assert!(!SnippingState::Disabled.needs_fix());
        assert!(verify_state(&SnippingState::Disabled).is_applied());
    }

    #[test]
    fn verification_messages_state_the_outcome_and_the_restart() {
        let applied = verify_state(&SnippingState::Disabled);
        assert!(applied.is_applied());
        assert!(applied.message().contains("Se escribió 0"));
        assert!(applied.message().contains("cerrar sesión"));

        let pending = verify_state(&SnippingState::Enabled);
        assert!(!pending.is_applied());
        assert!(pending.message().contains("no quedó en 0"));
        assert!(pending.message().contains("Recortes"));
    }

    #[test]
    fn classify_names_every_measured_value_and_keeps_read_errors_apart() {
        assert_eq!(classify(Ok(Some(0))), SnippingState::Disabled);
        assert_eq!(classify(Ok(Some(1))), SnippingState::Enabled);
        assert_eq!(
            classify(Ok(Some(7))),
            SnippingState::Enabled,
            "cualquier valor distinto de 0 activa"
        );
        assert_eq!(classify(Ok(None)), SnippingState::Missing);
        let denied = classify(Err("acceso denegado".into()));
        assert_eq!(
            denied,
            SnippingState::Unavailable("acceso denegado".into()),
            "un error de lectura no es «valor sin definir»"
        );
        assert!(!matches!(denied, SnippingState::Missing));
        assert!(!denied.needs_fix(), "con un error no se ofrece el arreglo");
    }

    #[test]
    fn missing_label_says_undefined_and_does_not_claim_a_measured_assignment() {
        let label = SnippingState::Missing.label();
        assert!(
            label.contains("no está definido"),
            "debe decir que el ajuste no está definido: {label}"
        );
        assert!(
            label.contains("valor por defecto"),
            "debe atribuir Recortes al valor por defecto de Windows: {label}"
        );
        assert!(
            !label.contains("asignado"),
            "no debe afirmar una asignación medida: {label}"
        );
        assert!(
            label.contains('0'),
            "debe seguir ofreciendo fijarlo en 0: {label}"
        );
        assert_ne!(
            label,
            SnippingState::Enabled.label(),
            "Missing y Enabled no pueden sonar igual"
        );
    }
}
