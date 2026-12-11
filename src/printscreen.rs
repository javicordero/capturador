//! Estado de Impr Pant y ajuste reversible por usuario.
//!
//! Windows 11 entrega Impr Pant a Recortes cuando
//! `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled` es 1 o no
//! existe (valor efectivo por defecto). `RegisterHotKey(VK_SNAPSHOT)` puede
//! devolver éxito y aun así la tecla no llegar: el ajuste de usuario la
//! intercepta antes. La política de equipo `MakePrintScreenKeyYieldable`
//! (HKLM, Explorer) decide si las apps pueden interceptarla; con 0 Windows la
//! retiene y no hay forma de usarla.
//!
//! Este módulo lee/escribe el ajuste de usuario solo cuando el usuario lo pide
//! explícitamente (Ajustes o la tarea del instalador). El arranque de la app
//! solo reconcilia lo que ya posee: nunca toma Impr Pant por su cuenta. La
//! directiva de equipo nunca se escribe. No requiere administrador para HKCU.
//! Las pruebas no tocan el ajuste real: las de escritura usan claves temporales
//! propias o un backend de prueba en memoria.
//!
//! `detect()` y `Cache` dan una instantánea barata para el hilo de UI (como
//! máximo una lectura real cada `CACHE_INTERVAL`, sin hilo ni temporizador
//! propio). `fallback_advice()` describe la salida cuando la directiva de
//! equipo bloquea la tecla, `verify_disabled()` comprueba la relectura tras
//! escribir 0 y `RESTART_NOTE` recuerda el requisito de sesión nueva.
//!
//! # Registro canónico de propiedad (F2)
//!
//! El respaldo duradero vive en `HKCU\Software\Capturador\PrintScreen`
//! ([`RECORD_SUBKEY`]); `preferences.json` solo guarda un espejo para la UI y
//! la migración. La regla de propiedad es única: **solo se restaura si el
//! valor actual sigue siendo exactamente el que escribió Capturador**
//! (`WrittenValue`); si no coincide, o no se puede leer, no se toca y se
//! avisa. [`plan`] decide sin tocar el registro y
//! [`read_record`]/[`write_record`]/[`clear_record`] son la vía de
//! lectura/escritura. [`migrate_record`] decide la migración desde
//! `HKCU\Software\Capturador\Installer` ([`LEGACY_INSTALLER_SUBKEY`]) y desde
//! el espejo de preferencias sin depender de `preferences.rs` ni del
//! instalador. El registro es canónico aunque el espejo falte o discrepe.

use std::time::{Duration, Instant};

use crate::preferences::PrintScreenChange;

use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD,
        REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteKeyW,
        RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    },
};

const KEYBOARD_SUBKEY: &str = "Control Panel\\Keyboard";
const VALUE_NAME: &str = "PrintScreenKeyForSnippingEnabled";
const POLICY_SUBKEY: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\Explorer";
const POLICY_NAME: &str = "MakePrintScreenKeyYieldable";

/// Atajo alternativo que Ajustes ya ofrece cuando Impr Pant no se puede
/// interceptar (probado libre en el equipo de referencia).
pub const ALTERNATE_SHORTCUT: &str = "Ctrl+Alt+X";

/// Intervalo por defecto entre lecturas reales del registro en [`Cache`].
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "intervalo de la caché de sondeo de Impr Pant: solo lo usan las pruebas"
    )
)]
pub const CACHE_INTERVAL: Duration = Duration::from_secs(5);

/// Requisito de reinicio que debe acompañar al cambio: Windows puede exigir
/// una sesión nueva y la instancia nueva también registra la tecla al abrir.
pub const RESTART_NOTE: &str = "Windows puede pedir cerrar sesión y volver a entrar (o reiniciar) para aplicar el cambio; además, Capturador solo registra Impr Pant al abrir su ventana, así que reinícialo después.";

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
    restore_at(HKEY_CURRENT_USER, KEYBOARD_SUBKEY, VALUE_NAME, previous)
}

/// Texto de salida cuando la directiva de equipo retiene Impr Pant.
///
/// No promete que el atajo alternativo funcione: indica el atajo por defecto
/// (Ctrl+Alt+C), la reserva (Ctrl+Alt+X) y sus límites.
pub fn fallback_advice() -> &'static str {
    concat!(
        "La directiva de equipo MakePrintScreenKeyYieldable=0 hace que Windows retenga ",
        "Impr Pant: ninguna aplicación puede interceptarla, así que Capturador no ",
        "puede usarla. Como alternativa, el atajo de captura es Ctrl+Alt+C por ",
        "defecto (Ajustes → Atajos); si C está ocupado, se prueba Ctrl+Alt+X; no hay ",
        "garantía de que funcione: puede seguir sin funcionar si otra aplicación lo ",
        "tiene registrado o si la directiva del equipo restringe también esa ",
        "combinación.",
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

/// Texto de éxito tras escribir 0 y confirmar la relectura, con el
/// requisito de reinicio incluido.
pub fn applied_notice() -> String {
    format!(
        "Se escribió 0 y la relectura lo confirma: Impr Pant queda para Capturador. {RESTART_NOTE}"
    )
}

/// Requisito de reinicio para mostrar junto al cambio.
pub fn restart_note() -> &'static str {
    RESTART_NOTE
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

fn read_user_value() -> Result<Option<u32>, String> {
    read_dword(HKEY_CURRENT_USER, KEYBOARD_SUBKEY, VALUE_NAME)
}

fn read_policy_value() -> Result<Option<u32>, String> {
    read_dword(HKEY_LOCAL_MACHINE, POLICY_SUBKEY, POLICY_NAME)
}

/// Abre una clave y devuelve el código Win32 del fallo, sin interpretarlo.
fn open_key_checked(root: HKEY, subkey: &str, access: u32) -> Result<Key, u32> {
    let wide = wide(subkey);
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: the subkey is NUL terminated and lives through the call; key is
    // a valid out pointer.
    let status = unsafe { RegOpenKeyExW(root, wide.as_ptr(), 0, access, &mut key) };
    if status == ERROR_SUCCESS {
        Ok(Key(key))
    } else {
        Err(status)
    }
}

fn open_key(root: HKEY, subkey: &str, access: u32) -> Result<Key, String> {
    open_key_checked(root, subkey, access)
        .map_err(|status| format!("no se pudo abrir el registro (código {status})"))
}

/// Traduce el par (código Win32, valor leído) a la semántica de lectura.
///
/// `Ok(None)` solo cuando la clave o el valor no existen realmente
/// (`ERROR_FILE_NOT_FOUND`/`ERROR_PATH_NOT_FOUND`): es lo único que se puede
/// afirmar como «sin definir». Cualquier otro código (`ERROR_ACCESS_DENIED`,
/// clave bloqueada, etc.) es un fallo de lectura y se devuelve como `Err`
/// para que `classify` lo presente como `Unavailable`. Un `ERROR_SUCCESS`
/// con `None` significa que el valor existe pero no es un DWORD válido.
fn read_outcome(status: u32, value: Option<u32>) -> Result<Option<u32>, String> {
    match status {
        ERROR_SUCCESS => match value {
            Some(value) => Ok(Some(value)),
            None => Err("el valor de Impr Pant no es un DWORD".into()),
        },
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
        status => Err(format!(
            "no se pudo leer el ajuste de Impr Pant (código {status}): \
             puede ser un problema de acceso o de integridad de la clave"
        )),
    }
}

fn read_dword(root: HKEY, subkey: &str, name: &str) -> Result<Option<u32>, String> {
    let key = match open_key_checked(root, subkey, KEY_QUERY_VALUE) {
        Ok(key) => key,
        // Solo «no existe» se convierte en ausencia; el resto es un fallo real.
        Err(status) => return read_outcome(status, None),
    };
    read_dword_value(key.0, name)
}

/// Igual que `read_dword` sobre una clave ya abierta.
fn read_dword_value(key: HKEY, name: &str) -> Result<Option<u32>, String> {
    let wide = wide(name);
    let mut data = 0_u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let mut kind = 0_u32;
    // SAFETY: data/size/kind are valid out buffers for a DWORD and the name is
    // NUL terminated.
    let status = unsafe {
        RegQueryValueExW(
            key,
            wide.as_ptr(),
            std::ptr::null(),
            &mut kind,
            (&mut data as *mut u32).cast(),
            &mut size,
        )
    };
    let value = (status == ERROR_SUCCESS && kind == REG_DWORD && size >= 4).then_some(data);
    read_outcome(status, value)
}

/// Captura el valor previo de una ubicación arbitraria, sin escribir.
///
/// La subclave es un parámetro para que las pruebas usen una clave temporal
/// propia en vez del ajuste real del usuario.
#[cfg(test)]
fn capture_previous_at(root: HKEY, subkey: &str, name: &str) -> Result<Previous, String> {
    Ok(match read_dword(root, subkey, name)? {
        Some(value) => Previous::Value(value),
        None => Previous::Missing,
    })
}

fn write_dword(root: HKEY, subkey: &str, name: &str, value: u32) -> Result<(), String> {
    let key = open_key(root, subkey, KEY_SET_VALUE)?;
    write_dword_value(key.0, name, value)
}

/// Igual que `write_dword` sobre una clave ya abierta.
fn write_dword_value(key: HKEY, name: &str, value: u32) -> Result<(), String> {
    let wide = wide(name);
    let data = value.to_le_bytes();
    // SAFETY: the name and 4-byte buffer are valid for the call.
    let status = unsafe {
        RegSetValueExW(
            key,
            wide.as_ptr(),
            0,
            REG_DWORD,
            data.as_ptr(),
            data.len() as u32,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("no se pudo escribir el ajuste (código {status})"))
    }
}

fn delete_dword(root: HKEY, subkey: &str, name: &str) -> Result<(), String> {
    let key = match open_key_checked(root, subkey, KEY_SET_VALUE) {
        Ok(key) => key,
        // Sin clave no hay valor que borrar: revertir «no existía» es
        // idempotente.
        Err(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) => return Ok(()),
        Err(status) => return Err(format!("no se pudo abrir el registro (código {status})")),
    };
    delete_value(key.0, name)
}

/// Borra un valor de una clave abierta; ausente no es error.
fn delete_value(key: HKEY, name: &str) -> Result<(), String> {
    let wide = wide(name);
    // SAFETY: the NUL-terminated name is valid for the call.
    let status = unsafe { RegDeleteValueW(key, wide.as_ptr()) };
    // ERROR_FILE_NOT_FOUND: el valor ya no existe, mismo resultado.
    if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(format!("no se pudo borrar el ajuste (código {status})"))
    }
}

fn restore_at(root: HKEY, subkey: &str, name: &str, previous: Previous) -> Result<(), String> {
    match previous {
        Previous::Missing => delete_dword(root, subkey, name),
        Previous::Value(value) => write_dword(root, subkey, name, value),
    }
}

#[cfg(test)]
fn disable_keeping_previous_at(root: HKEY, subkey: &str, name: &str) -> Result<Previous, String> {
    let previous = capture_previous_at(root, subkey, name)?;
    write_dword(root, subkey, name, 0)?;
    Ok(previous)
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: key was opened by open_key and is closed once.
        unsafe {
            RegCloseKey(self.0);
        }
    }
}

// ---------------------------------------------------------------------------
// Registro canónico de propiedad de Impr Pant (F2)
// ---------------------------------------------------------------------------

/// Clave canónica del registro de propiedad de Impr Pant en HKCU.
pub const RECORD_SUBKEY: &str = "Software\\Capturador\\PrintScreen";

/// Clave antigua que usaba el instalador; solo se lee para migrar.
pub const LEGACY_INSTALLER_SUBKEY: &str = "Software\\Capturador\\Installer";

/// Esquema del registro que entiende este módulo.
const RECORD_SCHEMA: u32 = 1;

/// Quién creó el respaldo. Solo informativo/diagnóstico: nunca decide la
/// restauración (para eso está [`Record::written`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Origin {
    /// Lo creó el instalador.
    Installer,
    /// Lo creó la app al arrancar (comportamiento antiguo).
    AppStartup,
    /// Lo creó una acción de Ajustes.
    AppSettings,
    /// Migrado desde la clave antigua del instalador.
    LegacyInstaller,
    /// Migrado desde el espejo de `preferences.json`.
    LegacyPreferences,
}

impl Origin {
    /// Todos los orígenes persistibles.
    pub const ALL: [Self; 5] = [
        Self::Installer,
        Self::AppStartup,
        Self::AppSettings,
        Self::LegacyInstaller,
        Self::LegacyPreferences,
    ];

    /// Código estable en el registro (`Origin` es REG_SZ).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Installer => "installer",
            Self::AppStartup => "app-startup",
            Self::AppSettings => "app-settings",
            Self::LegacyInstaller => "legacy-installer",
            Self::LegacyPreferences => "legacy-preferences",
        }
    }

    /// Interpreta el código estable; un valor desconocido no rompe el
    /// registro y el llamador lo trata como `None`.
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|origin| origin.as_str() == code)
    }
}

/// Registro canónico de propiedad del cambio de Impr Pant.
///
/// Es la fuente de verdad para restaurar: el espejo de `preferences.json` solo
/// sirve a la UI y a la migración. `written` es la prueba de propiedad; el
/// resto es contexto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// `true` mientras Capturador posea un cambio pendiente de restaurar.
    pub active: bool,
    /// Valor anterior exacto (o ausencia) que hay que devolver al restaurar.
    pub previous: Previous,
    /// Valor exacto que escribió Capturador; prueba de propiedad.
    pub written: u32,
    /// Quién creó el respaldo; solo informativo. Un código desconocido se
    /// conserva como `None` (no rompe la lectura).
    pub origin: Option<Origin>,
    /// Segundos UNIX del último cambio, si se conocen.
    pub changed_at: Option<u64>,
    /// Última acción registrada, si se conoce.
    pub last_change: Option<PrintScreenChange>,
}

/// Relación entre el valor actual y el registro canónico.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "registro canónico de Impr Pant: la API la conectará F3"
    )
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ownership {
    /// No hay registro activo.
    None,
    /// El valor actual es exactamente el escrito por Capturador.
    Owned(Record),
    /// Hay registro activo pero el valor actual es otro: no se restaura.
    Mismatch {
        record: Record,
        current: Option<u32>,
    },
    /// No se pudo leer el valor actual.
    Unreadable(String),
}

/// Clasifica la relación actual (sin escribir nada).
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "registro canónico de Impr Pant: la API la conectará F3"
    )
)]
pub fn ownership(current: Result<Option<u32>, String>, record: Option<&Record>) -> Ownership {
    let current = match current {
        Ok(current) => current,
        Err(error) => return Ownership::Unreadable(error),
    };
    match record.filter(|record| record.active) {
        None => Ownership::None,
        Some(record) if current == Some(record.written) => Ownership::Owned(record.clone()),
        Some(record) => Ownership::Mismatch {
            record: record.clone(),
            current,
        },
    }
}

/// Decisión pura de [`plan`].
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "registro canónico de Impr Pant: la API la conectará F3"
    )
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reconcile {
    /// Nada que hacer.
    Nothing,
    /// El valor ya es el escrito y el registro activo lo confirma.
    AlreadyOwned,
    /// Crear registro y escribir 0 (toma explícita).
    Take { previous: Previous },
    /// Restaurar el previo y limpiar el registro.
    Release { previous: Previous },
    /// El valor ya está restaurado: solo limpiar el registro.
    ClearRecord,
    /// No pisar: el valor actual no es el escrito.
    WarnMismatch { current: Option<u32>, written: u32 },
    /// La política de equipo impide tomar Impr Pant.
    Blocked,
    /// No se pudo leer el valor actual: no se escribe.
    Unreadable(String),
}

/// Lee el registro canónico. `Ok(None)` = no hay registro.
pub fn read_record() -> Result<Option<Record>, String> {
    read_record_at(HKEY_CURRENT_USER, RECORD_SUBKEY)
}

/// Escribe (crea o reemplaza) el registro canónico completo.
pub fn write_record(record: &Record) -> Result<(), String> {
    write_record_at(HKEY_CURRENT_USER, RECORD_SUBKEY, record)
}

/// Borra el registro canónico; que no exista no es error.
pub fn clear_record() -> Result<(), String> {
    clear_record_at(HKEY_CURRENT_USER, RECORD_SUBKEY)
}

impl Previous {
    /// `true` si `current` es exactamente este valor previo
    /// (`Missing` equivale a que el valor no exista).
    fn matches(self, current: Option<u32>) -> bool {
        match (self, current) {
            (Self::Missing, None) => true,
            (Self::Value(expected), Some(value)) => expected == value,
            _ => false,
        }
    }
}

/// Decide qué hacer con Impr Pant sin tocar el registro.
///
/// Cubre la matriz del diseño (§2.6):
///
/// - Error de lectura → [`Reconcile::Unreadable`]; no se escribe nada.
/// - Registro activo y atajo aún en Impr Pant:
///   - `actual == written` → [`Reconcile::AlreadyOwned`] (también con la
///     política bloqueante: no hay nada que tomar);
///   - política bloqueante → [`Reconcile::Blocked`];
///   - cualquier otro valor → [`Reconcile::WarnMismatch`] (no se pisa).
/// - Registro activo y otro atajo:
///   - `actual == previous` → [`Reconcile::ClearRecord`] (ya restaurado);
///   - `actual == written` → [`Reconcile::Release`];
///   - otro → [`Reconcile::WarnMismatch`].
/// - Sin registro activo y atajo Impr Pant:
///   - valor 0 → [`Reconcile::Nothing`] (no se reclama lo que no cambiamos);
///   - política bloqueante → [`Reconcile::Blocked`];
///   - `allow_take` → [`Reconcile::Take`];
///   - si no → [`Reconcile::Nothing`] (el arranque no toma por su cuenta).
/// - Sin registro activo y otro atajo → [`Reconcile::Nothing`].
///
/// Un registro inactivo no participa: es histórico. `Policy::Unavailable`
/// no bloquea (no se puede afirmar el bloqueo); el llamador avisa.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "registro canónico de Impr Pant: la API la conectará F3"
    )
)]
pub fn plan(
    capture_uses_printscreen: bool,
    policy: &Policy,
    current: Result<Option<u32>, String>,
    record: Option<&Record>,
    allow_take: bool,
) -> Reconcile {
    let current = match current {
        Ok(current) => current,
        Err(error) => return Reconcile::Unreadable(error),
    };
    let blocked = matches!(policy, Policy::Blocked);
    let record = record.filter(|record| record.active);

    if let Some(record) = record {
        if capture_uses_printscreen {
            if current == Some(record.written) {
                return Reconcile::AlreadyOwned;
            }
            return if blocked {
                Reconcile::Blocked
            } else {
                Reconcile::WarnMismatch {
                    current,
                    written: record.written,
                }
            };
        }
        if record.previous.matches(current) {
            return Reconcile::ClearRecord;
        }
        if current == Some(record.written) {
            return Reconcile::Release {
                previous: record.previous,
            };
        }
        return Reconcile::WarnMismatch {
            current,
            written: record.written,
        };
    }

    if !capture_uses_printscreen {
        return Reconcile::Nothing;
    }
    match current {
        Some(0) => Reconcile::Nothing,
        _ if blocked => Reconcile::Blocked,
        _ if allow_take => Reconcile::Take {
            previous: match current {
                Some(value) => Previous::Value(value),
                None => Previous::Missing,
            },
        },
        _ => Reconcile::Nothing,
    }
}

/// Respaldo antiguo del instalador (`HKCU\Software\Capturador\Installer`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegacyInstallerBackup {
    /// `WasPresent`: el valor existía antes del cambio.
    pub was_present: bool,
    /// `PreviousValue`; solo tiene sentido si `was_present`.
    pub previous: Option<u32>,
}

impl LegacyInstallerBackup {
    /// Normaliza los dos valores del instalador antiguo. `was_present`
    /// ausente significa que no hay respaldo; `WasPresent=1` sin
    /// `PreviousValue` es incoherente y se rechaza (no se adivina).
    pub fn from_values(
        was_present: Option<u32>,
        previous: Option<u32>,
    ) -> Result<Option<Self>, String> {
        match was_present {
            None => Ok(None),
            Some(0) => Ok(Some(Self {
                was_present: false,
                previous: None,
            })),
            Some(_) => match previous {
                Some(previous) => Ok(Some(Self {
                    was_present: true,
                    previous: Some(previous),
                })),
                None => Err(
                    "el respaldo del instalador dice WasPresent=1 pero no tiene PreviousValue"
                        .into(),
                ),
            },
        }
    }
}

/// Espejo del respaldo en `preferences.json` (solo migración).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegacyPreferencesMirror {
    /// `printscreen_backup_active`.
    pub active: bool,
    /// `printscreen_was_present`.
    pub was_present: bool,
    /// `printscreen_previous`; `None` = no existía.
    pub previous: Option<u32>,
}

impl LegacyPreferencesMirror {
    /// Normaliza el espejo de F1. `written` y `origin` se aceptan por
    /// compatibilidad pero no deciden: el registro migrado siempre queda
    /// `written=0` y `origin=legacy-preferences`. Un espejo inactivo o
    /// incoherente (`was_present` sin previo) se descarta.
    pub fn from_fields(
        active: bool,
        was_present: bool,
        previous: Option<u32>,
        written: Option<u32>,
        origin: Option<Origin>,
    ) -> Option<Self> {
        let _ = (written, origin);
        if !active || (was_present && previous.is_none()) {
            return None;
        }
        Some(Self {
            active,
            was_present,
            previous,
        })
    }
}

/// Resultado de la migración desde los almacenes antiguos.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Migration {
    /// Registro que debe escribirse; `None` = no hay nada que migrar.
    pub record: Option<Record>,
    /// `true` si el instalador y el espejo estaban activos con previos
    /// distintos: se conserva el del instalador (el más antiguo).
    pub conflict: bool,
}

/// Decide el registro migrado desde los respaldos antiguos (§5.6).
///
/// Si ya hay un registro (aunque esté inactivo) no se migra nada: el registro
/// es canónico. Si solo hay una fuente, se usa con su origen legacy. Si están
/// las dos activas, gana el instalador (fue el primero); si los previos
/// difieren se marca [`Migration::conflict`]. El registro migrado siempre
/// queda activo, `written=0` (la única escritura histórica) y sin fecha ni
/// última acción (se desconocen).
pub fn migrate_record(
    existing: Option<&Record>,
    installer: Option<LegacyInstallerBackup>,
    mirror: Option<LegacyPreferencesMirror>,
) -> Migration {
    if existing.is_some() {
        return Migration::default();
    }
    let installer = installer.map(|backup| Record {
        active: true,
        previous: if backup.was_present {
            backup.previous.map_or(Previous::Missing, Previous::Value)
        } else {
            Previous::Missing
        },
        written: 0,
        origin: Some(Origin::LegacyInstaller),
        changed_at: None,
        last_change: None,
    });
    let mirror = mirror.filter(|mirror| mirror.active).map(|mirror| Record {
        active: true,
        previous: if mirror.was_present {
            mirror.previous.map_or(Previous::Missing, Previous::Value)
        } else {
            Previous::Missing
        },
        written: 0,
        origin: Some(Origin::LegacyPreferences),
        changed_at: None,
        last_change: None,
    });
    match (installer, mirror) {
        (Some(installer), Some(mirror)) => Migration {
            conflict: installer.previous != mirror.previous,
            record: Some(installer),
        },
        (Some(installer), None) => Migration {
            record: Some(installer),
            conflict: false,
        },
        (None, Some(mirror)) => Migration {
            record: Some(mirror),
            conflict: false,
        },
        (None, None) => Migration::default(),
    }
}

// ---------------------------------------------------------------------------
// Integración tomar / liberar / reconciliar (F3)
// ---------------------------------------------------------------------------

/// Efectos de Impr Pant que necesita la integración, inyectables.
///
/// Producción usa [`WindowsBackend`] (HKCU del usuario actual); las pruebas
/// usan un doble en memoria y nunca tocan el ajuste real.
pub trait Backend {
    /// Política de equipo (solo lectura; nunca se escribe).
    fn policy(&self) -> Policy;
    /// Valor actual del ajuste de usuario.
    fn current(&self) -> Result<Option<u32>, String>;
    /// Registro canónico completo (activo o histórico).
    fn read_record(&self) -> Result<Option<Record>, String>;
    /// Escribe el registro canónico completo.
    fn write_record(&mut self, record: &Record) -> Result<(), String>;
    /// Borra el registro canónico.
    fn clear_record(&mut self) -> Result<(), String>;
    /// Escribe el ajuste de usuario.
    fn write_current(&mut self, value: u32) -> Result<(), String>;
    /// Restaura el valor previo exacto (escribe el DWORD o borra el valor).
    fn restore_current(&mut self, previous: Previous) -> Result<(), String>;
    /// Respaldo antiguo del instalador, si existe.
    fn read_legacy_installer(&self) -> Result<Option<LegacyInstallerBackup>, String>;
    /// Borra la clave antigua del instalador después de migrarla.
    fn clear_legacy_installer(&mut self) -> Result<(), String>;
    /// Segundos UNIX para `ChangedAt`; `None` si el reloj no los da.
    fn now(&self) -> Option<u64> {
        crate::preferences::now_unix_seconds()
    }
}

/// Backend real: el HKCU del usuario actual. No requiere administrador.
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsBackend;

impl Backend for WindowsBackend {
    fn policy(&self) -> Policy {
        policy()
    }
    fn current(&self) -> Result<Option<u32>, String> {
        read_user_value()
    }
    fn read_record(&self) -> Result<Option<Record>, String> {
        read_record()
    }
    fn write_record(&mut self, record: &Record) -> Result<(), String> {
        write_record(record)
    }
    fn clear_record(&mut self) -> Result<(), String> {
        clear_record()
    }
    fn write_current(&mut self, value: u32) -> Result<(), String> {
        write_dword(HKEY_CURRENT_USER, KEYBOARD_SUBKEY, VALUE_NAME, value)
    }
    fn restore_current(&mut self, previous: Previous) -> Result<(), String> {
        restore(previous)
    }
    fn read_legacy_installer(&self) -> Result<Option<LegacyInstallerBackup>, String> {
        read_legacy_installer_at(HKEY_CURRENT_USER, LEGACY_INSTALLER_SUBKEY)
    }
    fn clear_legacy_installer(&mut self) -> Result<(), String> {
        clear_record_at(HKEY_CURRENT_USER, LEGACY_INSTALLER_SUBKEY)
    }
}

/// Resultado de una toma explícita de Impr Pant (§4.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TakeOutcome {
    /// La política de equipo bloquea Impr Pant: no se escribió nada.
    Blocked,
    /// No se pudo leer el ajuste o el registro: no se escribió nada.
    Unreadable(String),
    /// El valor ya es 0 y el registro activo lo confirma.
    AlreadyOwned(Record),
    /// El valor ya es 0 y no hay registro propio: no se reclama.
    NothingToClaim,
    /// No se pudo guardar el registro: no se escribió el ajuste.
    RecordFailed(String),
    /// Se guardó el registro pero falló la escritura de 0; se intentó limpiar.
    WriteFailed {
        error: String,
        record_cleared: Result<(), String>,
        /// Registro recién creado; si no se pudo limpiar, sigue activo.
        record: Record,
    },
    /// Se escribió 0 pero no se pudo releer: el registro se conserva.
    Unverified { record: Record, error: String },
    /// La relectura devolvió otro valor: el registro quedó inactivo.
    NotOwned {
        record: Record,
        current: Option<u32>,
        deactivated: Result<(), String>,
    },
    /// Se escribió 0 y la relectura lo confirma.
    Taken { record: Record },
}

impl TakeOutcome {
    /// `true` si la toma falló y el atajo nuevo debe revertirse.
    pub fn failed(&self) -> bool {
        matches!(
            self,
            Self::Blocked | Self::Unreadable(_) | Self::RecordFailed(_) | Self::WriteFailed { .. }
        )
    }

    /// `true` si el ajuste quedó (o ya estaba) disponible para Capturador.
    pub fn available(&self) -> bool {
        matches!(
            self,
            Self::Taken { .. } | Self::AlreadyOwned(_) | Self::NothingToClaim
        )
    }
}

/// Resultado de una liberación de Impr Pant (§4.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReleaseOutcome {
    /// No hay registro activo.
    NoRecord,
    /// No se pudo leer el registro o el valor: no se tocó nada.
    Unreadable(String),
    /// El valor actual no es el escrito ni el previo: no se tocó.
    Mismatch {
        current: Option<u32>,
        written: u32,
        previous: Previous,
    },
    /// Falló la escritura del previo: el registro se conserva.
    RestoreFailed(String),
    /// Se escribió el previo pero la relectura no lo confirma: se conserva.
    Unverified { previous: Previous, error: String },
    /// Se restauró el valor y se limpió el registro.
    Restored(Previous),
    /// El valor ya era el previo: se limpió sin escribir.
    AlreadyRestored(Previous),
    /// Se restauró el valor pero no se pudo limpiar el registro.
    ClearFailed { previous: Previous, error: String },
}

/// Acción decidida por la reconciliación del arranque (§4.6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReconcileAction {
    /// Nada que hacer: no se tomó Impr Pant.
    Nothing,
    /// El registro propio sigue vigente y el atajo sigue siendo Impr Pant.
    Kept,
    /// Se liberó porque el atajo ya no es Impr Pant.
    Released(ReleaseOutcome),
    /// El valor actual no es el escrito: no se tocó.
    Mismatch { current: Option<u32>, written: u32 },
    /// La política bloquea Impr Pant; no se escribió.
    Blocked,
    /// No se pudo leer el registro o el valor.
    Unreadable(String),
}

/// Informe de la reconciliación: qué hizo y cómo quedó el registro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReconcileReport {
    /// Acción decidida (nunca toma Impr Pant por su cuenta).
    pub action: ReconcileAction,
    /// Registro canónico al terminar (activo o histórico); `None` = no hay.
    pub record: Option<Record>,
    /// Se migró un respaldo antiguo al registro nuevo.
    pub migrated: bool,
    /// El instalador y el espejo discrepaban: se conservó el del instalador.
    pub conflict: bool,
}

struct PreparedRecord {
    record: Option<Record>,
    migrated: bool,
    conflict: bool,
}

/// Migra el respaldo antiguo (instalador y espejo) si aún no hay registro.
///
/// El registro existente manda aunque esté inactivo: es histórico y no se
/// reemplaza. Un error al leer la clave antigua no bloquea la migración del
/// espejo; un fallo al escribir el registro sí se propaga.
fn prepare_record<B: Backend + ?Sized>(
    backend: &mut B,
    mirror: Option<LegacyPreferencesMirror>,
) -> Result<PreparedRecord, String> {
    if let Some(record) = backend.read_record()? {
        return Ok(PreparedRecord {
            record: Some(record),
            migrated: false,
            conflict: false,
        });
    }
    let installer = backend.read_legacy_installer().ok().flatten();
    let migration = migrate_record(None, installer, mirror);
    let Some(record) = migration.record else {
        return Ok(PreparedRecord {
            record: None,
            migrated: false,
            conflict: false,
        });
    };
    backend.write_record(&record)?;
    // La clave antigua ya no manda: si no se puede borrar, se reintenta en el
    // siguiente arranque sin duplicar el respaldo (el registro existente gana).
    let _ = backend.clear_legacy_installer();
    Ok(PreparedRecord {
        record: Some(record),
        migrated: true,
        conflict: migration.conflict,
    })
}

/// Toma explícita de Impr Pant: crea el registro **antes** de escribir 0.
///
/// Solo se llama desde una acción del usuario (Ajustes o la tarea del
/// instalador). Nunca desde el arranque. Si la escritura falla se intenta
/// limpiar el registro recién creado; si la relectura falla se conserva (pudo
/// haberse escrito); si la relectura devuelve otro valor el registro queda
/// inactivo porque Capturador ya no es el dueño.
pub fn take<B: Backend + ?Sized>(backend: &mut B, origin: Origin) -> TakeOutcome {
    if matches!(backend.policy(), Policy::Blocked) {
        return TakeOutcome::Blocked;
    }
    let current = match backend.current() {
        Ok(current) => current,
        Err(error) => return TakeOutcome::Unreadable(error),
    };
    let record = match backend.read_record() {
        Ok(record) => record,
        Err(error) => return TakeOutcome::Unreadable(error),
    };
    if current == Some(0) {
        return match record.filter(|record| record.active && record.written == 0) {
            Some(record) => TakeOutcome::AlreadyOwned(record),
            None => TakeOutcome::NothingToClaim,
        };
    }
    let record = Record {
        active: true,
        previous: match current {
            Some(value) => Previous::Value(value),
            None => Previous::Missing,
        },
        written: 0,
        origin: Some(origin),
        changed_at: backend.now(),
        last_change: Some(PrintScreenChange::Applied),
    };
    if let Err(error) = backend.write_record(&record) {
        return TakeOutcome::RecordFailed(error);
    }
    if let Err(error) = backend.write_current(0) {
        let record_cleared = backend.clear_record();
        return TakeOutcome::WriteFailed {
            error,
            record_cleared,
            record,
        };
    }
    match backend.current() {
        Err(error) => TakeOutcome::Unverified { record, error },
        Ok(Some(0)) => TakeOutcome::Taken { record },
        Ok(current) => {
            let mut inactive = record.clone();
            inactive.active = false;
            let deactivated = backend.write_record(&inactive);
            TakeOutcome::NotOwned {
                record: inactive,
                current,
                deactivated,
            }
        }
    }
}

/// Libera Impr Pant: restaura el previo solo si el actual sigue siendo el
/// escrito por Capturador; limpia el registro solo tras confirmar la relectura.
///
/// Si el valor ya es el previo, limpia sin escribir. Si difieren (o no se
/// puede leer), no toca nada y conserva el registro. Antes de decidir migra
/// el respaldo antiguo si aún no hay registro canónico.
pub fn release<B: Backend + ?Sized>(
    backend: &mut B,
    mirror: Option<LegacyPreferencesMirror>,
) -> ReleaseOutcome {
    let record = match prepare_record(backend, mirror) {
        Ok(prepared) => prepared.record,
        Err(error) => return ReleaseOutcome::Unreadable(error),
    };
    let Some(record) = record.filter(|record| record.active) else {
        return ReleaseOutcome::NoRecord;
    };
    let current = match backend.current() {
        Ok(current) => current,
        Err(error) => return ReleaseOutcome::Unreadable(error),
    };
    if record.previous.matches(current) {
        return match backend.clear_record() {
            Ok(()) => ReleaseOutcome::AlreadyRestored(record.previous),
            Err(error) => ReleaseOutcome::ClearFailed {
                previous: record.previous,
                error,
            },
        };
    }
    if current != Some(record.written) {
        return ReleaseOutcome::Mismatch {
            current,
            written: record.written,
            previous: record.previous,
        };
    }
    if let Err(error) = backend.restore_current(record.previous) {
        return ReleaseOutcome::RestoreFailed(error);
    }
    match backend.current() {
        Err(error) => ReleaseOutcome::Unverified {
            previous: record.previous,
            error,
        },
        Ok(current) if record.previous.matches(current) => match backend.clear_record() {
            Ok(()) => ReleaseOutcome::Restored(record.previous),
            Err(error) => ReleaseOutcome::ClearFailed {
                previous: record.previous,
                error,
            },
        },
        Ok(current) => ReleaseOutcome::Unverified {
            previous: record.previous,
            error: format!("la relectura encontró {current:?}, no el valor previo"),
        },
    }
}

/// Reconciliación del arranque (§4.6): **nunca toma** Impr Pant.
///
/// - Sin registro: no hace nada, aunque el atajo sea Impr Pant.
/// - Registro activo y actual == escrito: lo mantiene si el atajo sigue siendo
///   Impr Pant; si no, lo libera.
/// - Registro activo y actual != escrito: no escribe; avisa del desajuste.
/// - Política bloqueante: no toma; solo libera si el atajo ya no es Impr Pant.
///
/// Antes de decidir migra la clave antigua del instalador y el espejo legacy
/// (manda el registro existente) y devuelve el registro final para que el
/// llamador rehidrate el espejo.
pub fn reconcile<B: Backend + ?Sized>(
    backend: &mut B,
    capture_uses_printscreen: bool,
    mirror: Option<LegacyPreferencesMirror>,
) -> ReconcileReport {
    let prepared = match prepare_record(backend, mirror) {
        Ok(prepared) => prepared,
        Err(error) => {
            return ReconcileReport {
                action: ReconcileAction::Unreadable(error),
                record: None,
                migrated: false,
                conflict: false,
            };
        }
    };
    let record = prepared.record;
    let blocked = matches!(backend.policy(), Policy::Blocked);
    let action = match record.clone().filter(|record| record.active) {
        // Sin registro no se toma Impr Pant; si la política bloquea se
        // informa para que la UI ofrezca la alternativa.
        None if capture_uses_printscreen && blocked => ReconcileAction::Blocked,
        None => ReconcileAction::Nothing,
        Some(active) => {
            let current = match backend.current() {
                Ok(current) => current,
                Err(error) => {
                    return ReconcileReport {
                        action: ReconcileAction::Unreadable(error),
                        record,
                        migrated: prepared.migrated,
                        conflict: prepared.conflict,
                    };
                }
            };
            if current == Some(active.written) {
                if capture_uses_printscreen {
                    ReconcileAction::Kept
                } else {
                    ReconcileAction::Released(release(backend, None))
                }
            } else if capture_uses_printscreen {
                // No se toma nada: el desajuste se avisa tal cual, aunque la
                // política bloquee (no cambia la decisión de no escribir).
                ReconcileAction::Mismatch {
                    current,
                    written: active.written,
                }
            } else {
                ReconcileAction::Released(release(backend, None))
            }
        }
    };
    let record = backend.read_record().unwrap_or(record);
    ReconcileReport {
        action,
        record,
        migrated: prepared.migrated,
        conflict: prepared.conflict,
    }
}

fn read_legacy_installer_at(
    root: HKEY,
    subkey: &str,
) -> Result<Option<LegacyInstallerBackup>, String> {
    let was_present = read_dword(root, subkey, "WasPresent")?;
    let previous = read_dword(root, subkey, "PreviousValue")?;
    LegacyInstallerBackup::from_values(was_present, previous)
}

fn read_record_at(root: HKEY, subkey: &str) -> Result<Option<Record>, String> {
    let key = match open_key_checked(root, subkey, KEY_QUERY_VALUE) {
        Ok(key) => key,
        Err(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) => return Ok(None),
        Err(status) => {
            return Err(format!(
                "no se pudo abrir el registro de Impr Pant (código {status})"
            ));
        }
    };
    let schema = read_dword_value(key.0, "Schema")?;
    let active = read_dword_value(key.0, "Active")?;
    let was_present = read_dword_value(key.0, "WasPresent")?;
    let previous = read_dword_value(key.0, "PreviousValue")?;
    let written = read_dword_value(key.0, "WrittenValue")?;
    let origin = read_string_value(key.0, "Origin")?;
    let changed_at = read_dword_value(key.0, "ChangedAt")?;
    let last_change = read_string_value(key.0, "LastChange")?;

    let Some(schema) = schema else {
        let empty = active.is_none()
            && was_present.is_none()
            && previous.is_none()
            && written.is_none()
            && origin.is_none()
            && changed_at.is_none()
            && last_change.is_none();
        return if empty {
            Ok(None)
        } else {
            Err("el registro de Impr Pant no tiene Schema".into())
        };
    };
    if schema != RECORD_SCHEMA {
        return Err(format!(
            "Schema {schema} del registro de Impr Pant no soportado (se espera {RECORD_SCHEMA})"
        ));
    }
    let previous = match (was_present.unwrap_or(0) != 0, previous) {
        (false, _) => Previous::Missing,
        (true, Some(value)) => Previous::Value(value),
        (true, None) => {
            return Err(
                "el registro de Impr Pant dice WasPresent=1 pero no tiene PreviousValue".into(),
            );
        }
    };
    Ok(Some(Record {
        active: active.unwrap_or(0) != 0,
        previous,
        written: written.unwrap_or(0),
        origin: origin.as_deref().and_then(Origin::from_code),
        changed_at: changed_at.map(u64::from),
        last_change: last_change
            .as_deref()
            .and_then(PrintScreenChange::from_code),
    }))
}

fn write_record_at(root: HKEY, subkey: &str, record: &Record) -> Result<(), String> {
    let key = create_key_for_write(root, subkey)?;
    write_dword_value(key.0, "Schema", RECORD_SCHEMA)?;
    write_dword_value(key.0, "Active", record.active as u32)?;
    match record.previous {
        Previous::Value(value) => {
            write_dword_value(key.0, "WasPresent", 1)?;
            write_dword_value(key.0, "PreviousValue", value)?;
        }
        Previous::Missing => {
            write_dword_value(key.0, "WasPresent", 0)?;
            delete_value(key.0, "PreviousValue")?;
        }
    }
    write_dword_value(key.0, "WrittenValue", record.written)?;
    match record.origin {
        Some(origin) => write_string_value(key.0, "Origin", origin.as_str())?,
        None => delete_value(key.0, "Origin")?,
    }
    match record.changed_at {
        Some(at) => write_dword_value(key.0, "ChangedAt", u32::try_from(at).unwrap_or(u32::MAX))?,
        None => delete_value(key.0, "ChangedAt")?,
    }
    match record.last_change {
        Some(change) => write_string_value(key.0, "LastChange", change.as_str())?,
        None => delete_value(key.0, "LastChange")?,
    }
    Ok(())
}

fn clear_record_at(root: HKEY, subkey: &str) -> Result<(), String> {
    let wide = wide(subkey);
    // SAFETY: the subkey is NUL terminated and lives through the call.
    let status = unsafe { RegDeleteTreeW(root, wide.as_ptr()) };
    if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND && status != ERROR_PATH_NOT_FOUND {
        return Err(format!(
            "no se pudo limpiar el registro de Impr Pant (código {status})"
        ));
    }
    // SAFETY: same NUL-terminated subkey.
    let status = unsafe { RegDeleteKeyW(root, wide.as_ptr()) };
    match status {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(()),
        status => Err(format!(
            "no se pudo borrar la clave del registro de Impr Pant (código {status})"
        )),
    }
}

fn create_key_for_write(root: HKEY, subkey: &str) -> Result<Key, String> {
    let wide = wide(subkey);
    let mut key: HKEY = std::ptr::null_mut();
    let mut disposition = 0_u32;
    // SAFETY: the subkey is NUL terminated and lives through the call; key and
    // disposition are valid out pointers.
    let status = unsafe {
        RegCreateKeyExW(
            root,
            wide.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut key,
            &mut disposition,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(Key(key))
    } else {
        Err(format!(
            "no se pudo crear el registro de Impr Pant (código {status})"
        ))
    }
}

/// Lee un valor SZ de una clave abierta. Un tipo inesperado se ignora
/// (los campos de texto del registro son informativos), pero un fallo real
/// de lectura se propaga.
fn read_string_value(key: HKEY, name: &str) -> Result<Option<String>, String> {
    let wide = wide(name);
    let mut kind = 0_u32;
    let mut size = 0_u32;
    // SAFETY: kind/size are valid out pointers; a null data pointer asks for
    // the size only.
    let status = unsafe {
        RegQueryValueExW(
            key,
            wide.as_ptr(),
            std::ptr::null(),
            &mut kind,
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err(format!(
            "no se pudo leer el registro de Impr Pant (código {status})"
        ));
    }
    if kind != REG_SZ {
        return Ok(None);
    }
    let mut data = vec![0_u16; (size as usize / 2) + 1];
    let mut read = size;
    // SAFETY: data is large enough for `read` bytes plus the extra u16.
    let status = unsafe {
        RegQueryValueExW(
            key,
            wide.as_ptr(),
            std::ptr::null(),
            &mut kind,
            data.as_mut_ptr().cast(),
            &mut read,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(format!(
            "no se pudo leer el registro de Impr Pant (código {status})"
        ));
    }
    let len = (read as usize / 2).min(data.len());
    let text = String::from_utf16_lossy(&data[..len]);
    Ok(Some(text.trim_end_matches('\0').to_string()))
}

fn write_string_value(key: HKEY, name: &str, value: &str) -> Result<(), String> {
    let wide_name = wide(name);
    let wide_value = wide(value);
    // SAFETY: name and value are NUL terminated and live through the call.
    let status = unsafe {
        RegSetValueExW(
            key,
            wide_name.as_ptr(),
            0,
            REG_SZ,
            wide_value.as_ptr().cast(),
            (wide_value.len() * 2) as u32,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!(
            "no se pudo escribir el registro de Impr Pant (código {status})"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Mutex, MutexGuard};
    use std::time::{SystemTime, UNIX_EPOCH};

    use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
    use windows_sys::Win32::System::Registry::{
        KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCreateKeyExW, RegDeleteKeyW,
        RegDeleteTreeW,
    };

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
    fn fallback_advice_offers_the_alternate_shortcut_without_promising_it() {
        let advice = fallback_advice();
        assert!(advice.contains("Ctrl+Alt+C"));
        assert!(advice.contains(ALTERNATE_SHORTCUT));
        assert!(advice.contains("ninguna aplicación puede interceptarla"));
        assert!(advice.contains("no hay garantía"));
        assert!(advice.contains("puede seguir sin funcionar"));
        assert!(
            !advice.contains("garantiz"),
            "no debe prometer el resultado"
        );
        assert!(!advice.contains("siempre funcionará"));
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
    fn read_outcome_only_maps_real_absence_to_none() {
        assert_eq!(read_outcome(ERROR_SUCCESS, Some(1)), Ok(Some(1)));
        assert_eq!(
            read_outcome(ERROR_FILE_NOT_FOUND, None),
            Ok(None),
            "clave inexistente = valor sin definir"
        );
        assert_eq!(read_outcome(ERROR_PATH_NOT_FOUND, None), Ok(None));

        let denied = read_outcome(ERROR_ACCESS_DENIED, None);
        assert!(
            denied.is_err(),
            "acceso denegado no puede presentarse como ausencia"
        );
        assert!(matches!(classify(denied), SnippingState::Unavailable(_)));

        let other = read_outcome(87, None); // ERROR_INVALID_PARAMETER
        assert!(other.is_err());
        assert!(matches!(classify(other), SnippingState::Unavailable(_)));

        // Éxito sin DWORD válido tampoco es ausencia.
        assert!(read_outcome(ERROR_SUCCESS, None).is_err());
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

    #[test]
    fn restart_note_demands_a_new_session_and_a_new_instance() {
        assert_eq!(restart_note(), RESTART_NOTE);
        assert!(RESTART_NOTE.contains("cerrar sesión"));
        assert!(RESTART_NOTE.contains("reinícialo"));
        let notice = applied_notice();
        assert!(notice.contains(RESTART_NOTE));
        assert!(notice.contains("Se escribió 0"));
    }

    const TEST_ROOT: &str = "Software\\Capturador-Test";
    static TEST_KEY_LOCK: Mutex<()> = Mutex::new(());

    /// Clave de registro temporal y única por prueba.
    ///
    /// Se crea al construirla y se borra al soltarla, también si la prueba
    /// falla. El candado serializa su uso para poder retirar la clave padre
    /// sin carreras. Nunca apunta al ajuste real de Impr Pant.
    struct TempKey {
        path: String,
        _guard: MutexGuard<'static, ()>,
    }

    impl TempKey {
        fn new() -> Self {
            let guard = TEST_KEY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("reloj del sistema")
                .as_nanos();
            let path = format!("{TEST_ROOT}\\{}-{nanos:x}-{unique:x}", std::process::id());
            create_key(HKEY_CURRENT_USER, TEST_ROOT).expect("clave padre temporal");
            create_key(HKEY_CURRENT_USER, &path).expect("clave temporal");
            Self {
                path,
                _guard: guard,
            }
        }

        fn path(&self) -> &str {
            &self.path
        }
    }

    impl Drop for TempKey {
        fn drop(&mut self) {
            // Solo el subárbol único de esta prueba y, si quedó vacía, la
            // clave padre. La clave real de Impr Pant no se toca nunca.
            let _ = delete_tree(HKEY_CURRENT_USER, &self.path);
            let _ = delete_key(HKEY_CURRENT_USER, &self.path);
            let _ = delete_key(HKEY_CURRENT_USER, TEST_ROOT);
        }
    }

    fn create_key(root: HKEY, subkey: &str) -> Result<(), u32> {
        let wide = wide(subkey);
        let mut key: HKEY = std::ptr::null_mut();
        let mut disposition = 0;
        // SAFETY: the subkey is NUL terminated and lives through the call;
        // key/disposition are valid out pointers.
        let status = unsafe {
            RegCreateKeyExW(
                root,
                wide.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_READ | KEY_WRITE,
                std::ptr::null(),
                &mut key,
                &mut disposition,
            )
        };
        if status == ERROR_SUCCESS {
            // SAFETY: key was created/opened by the call above and is closed once.
            unsafe { RegCloseKey(key) };
            Ok(())
        } else {
            Err(status)
        }
    }

    fn delete_key(root: HKEY, subkey: &str) -> u32 {
        let wide = wide(subkey);
        // SAFETY: the subkey is NUL terminated and lives through the call.
        unsafe { RegDeleteKeyW(root, wide.as_ptr()) }
    }

    fn delete_tree(root: HKEY, subkey: &str) -> u32 {
        let wide = wide(subkey);
        // SAFETY: the subkey is NUL terminated and lives through the call.
        unsafe { RegDeleteTreeW(root, wide.as_ptr()) }
    }

    /// Escribe un valor REG_SZ en la clave temporal (solo pruebas).
    fn write_string(root: HKEY, subkey: &str, name: &str, value: &str) {
        let key = open_key(root, subkey, KEY_SET_VALUE).expect("abrir clave temporal");
        let wide_name = wide(name);
        let wide_value = wide(value);
        // SAFETY: the name and NUL-terminated value are valid for the call.
        let status = unsafe {
            RegSetValueExW(
                key.0,
                wide_name.as_ptr(),
                0,
                REG_SZ,
                wide_value.as_ptr().cast(),
                (wide_value.len() * 2) as u32,
            )
        };
        assert_eq!(status, ERROR_SUCCESS, "escribir valor de prueba REG_SZ");
    }

    /// Ciclo completo en una clave temporal: fija el valor inicial (si lo
    /// hay), captura y escribe 0, comprueba el 0 intermedio y revierte.
    /// Devuelve (previo capturado, valor durante, valor final).
    fn roundtrip(initial: Option<u32>) -> (Previous, Option<u32>, Option<u32>) {
        let key = TempKey::new();
        let path = key.path();
        if let Some(value) = initial {
            write_dword(HKEY_CURRENT_USER, path, VALUE_NAME, value).expect("valor inicial");
        }
        let previous = disable_keeping_previous_at(HKEY_CURRENT_USER, path, VALUE_NAME)
            .expect("capturar y escribir 0");
        let during = read_dword(HKEY_CURRENT_USER, path, VALUE_NAME).expect("lectura intermedia");
        restore_at(HKEY_CURRENT_USER, path, VALUE_NAME, previous).expect("revertir");
        let after = read_dword(HKEY_CURRENT_USER, path, VALUE_NAME).expect("lectura final");
        (previous, during, after)
    }

    #[test]
    fn temporary_key_distinguishes_absent_zero_one_and_other_values() {
        let key = TempKey::new();
        let path = key.path();
        assert_eq!(
            read_dword(HKEY_CURRENT_USER, path, VALUE_NAME),
            Ok(None),
            "ausente"
        );
        write_dword(HKEY_CURRENT_USER, path, VALUE_NAME, 1).expect("escribir 1");
        assert_eq!(read_dword(HKEY_CURRENT_USER, path, VALUE_NAME), Ok(Some(1)));
        write_dword(HKEY_CURRENT_USER, path, VALUE_NAME, 0).expect("escribir 0");
        assert_eq!(read_dword(HKEY_CURRENT_USER, path, VALUE_NAME), Ok(Some(0)));
        write_dword(HKEY_CURRENT_USER, path, VALUE_NAME, 7).expect("escribir 7");
        assert_eq!(
            read_dword(HKEY_CURRENT_USER, path, VALUE_NAME),
            Ok(Some(7)),
            "otro valor no se confunde con 1"
        );
        delete_dword(HKEY_CURRENT_USER, path, VALUE_NAME).expect("borrar");
        assert_eq!(read_dword(HKEY_CURRENT_USER, path, VALUE_NAME), Ok(None));
        delete_dword(HKEY_CURRENT_USER, path, VALUE_NAME).expect("borrar dos veces es idempotente");
    }

    #[test]
    fn reversion_is_exact_when_the_previous_value_was_one() {
        assert_eq!(roundtrip(Some(1)), (Previous::Value(1), Some(0), Some(1)));
    }

    #[test]
    fn reversion_is_exact_when_the_previous_value_was_zero() {
        assert_eq!(roundtrip(Some(0)), (Previous::Value(0), Some(0), Some(0)));
    }

    #[test]
    fn reversion_is_exact_when_the_previous_value_was_absent() {
        assert_eq!(roundtrip(None), (Previous::Missing, Some(0), None));
    }

    #[test]
    fn reversion_keeps_unexpected_values_exactly() {
        assert_eq!(
            roundtrip(Some(0x8000_0001)),
            (Previous::Value(0x8000_0001), Some(0), Some(0x8000_0001))
        );
    }

    #[test]
    fn temporary_key_operations_never_touch_the_real_setting() {
        // Lectura (nunca escritura) del ajuste real, antes y después.
        let before = read_user_value();
        let key = TempKey::new();
        let path = key.path();
        write_dword(HKEY_CURRENT_USER, path, VALUE_NAME, 1).expect("escribir 1 temporal");
        let previous = disable_keeping_previous_at(HKEY_CURRENT_USER, path, VALUE_NAME)
            .expect("capturar y escribir 0 temporal");
        assert_eq!(previous, Previous::Value(1));
        restore_at(HKEY_CURRENT_USER, path, VALUE_NAME, previous).expect("revertir temporal");
        assert_eq!(read_dword(HKEY_CURRENT_USER, path, VALUE_NAME), Ok(Some(1)));
        drop(key);
        let after = read_user_value();
        assert_eq!(before, after, "el ajuste real de Impr Pant no cambia");
    }

    /// Doble en memoria del registro para F3: ninguna prueba toca el HKCU real.
    struct FakeBackend {
        policy: Policy,
        current: Result<Option<u32>, String>,
        /// Relecturas inyectadas: la primera lectura y las posteriores a una
        /// escritura se consumen en orden; si se agotan manda `current`.
        current_reads: std::cell::RefCell<std::collections::VecDeque<Result<Option<u32>, String>>>,
        record: Result<Option<Record>, String>,
        legacy: Result<Option<LegacyInstallerBackup>, String>,
        now: Option<u64>,
        log: Vec<String>,
        fail_write_record: Option<String>,
        fail_write_current: Option<String>,
        fail_clear_record: Option<String>,
        fail_restore: Option<String>,
    }

    impl FakeBackend {
        fn new(current: Option<u32>) -> Self {
            Self {
                policy: Policy::Yieldable,
                current: Ok(current),
                current_reads: std::cell::RefCell::new(std::collections::VecDeque::new()),
                record: Ok(None),
                legacy: Ok(None),
                now: Some(1_700_000_000),
                log: Vec::new(),
                fail_write_record: None,
                fail_write_current: None,
                fail_clear_record: None,
                fail_restore: None,
            }
        }

        fn with_policy(mut self, policy: Policy) -> Self {
            self.policy = policy;
            self
        }

        fn with_record(mut self, record: Record) -> Self {
            self.record = Ok(Some(record));
            self
        }

        fn with_legacy(mut self, legacy: LegacyInstallerBackup) -> Self {
            self.legacy = Ok(Some(legacy));
            self
        }

        fn with_current_reads(
            self,
            reads: impl IntoIterator<Item = Result<Option<u32>, String>>,
        ) -> Self {
            *self.current_reads.borrow_mut() = reads.into_iter().collect();
            self
        }

        fn current_value(&self) -> Result<Option<u32>, String> {
            self.current.clone()
        }

        fn record_value(&self) -> Result<Option<Record>, String> {
            self.record.clone()
        }
    }

    impl Backend for FakeBackend {
        fn policy(&self) -> Policy {
            self.policy.clone()
        }
        fn current(&self) -> Result<Option<u32>, String> {
            match self.current_reads.borrow_mut().pop_front() {
                Some(read) => read,
                None => self.current.clone(),
            }
        }
        fn read_record(&self) -> Result<Option<Record>, String> {
            self.record.clone()
        }
        fn write_record(&mut self, record: &Record) -> Result<(), String> {
            self.log
                .push(format!("write-record:active={}", record.active));
            if let Some(error) = &self.fail_write_record {
                return Err(error.clone());
            }
            self.record = Ok(Some(record.clone()));
            Ok(())
        }
        fn clear_record(&mut self) -> Result<(), String> {
            self.log.push("clear-record".into());
            if let Some(error) = &self.fail_clear_record {
                return Err(error.clone());
            }
            self.record = Ok(None);
            Ok(())
        }
        fn write_current(&mut self, value: u32) -> Result<(), String> {
            self.log.push(format!("write-current:{value}"));
            if let Some(error) = &self.fail_write_current {
                return Err(error.clone());
            }
            self.current = Ok(Some(value));
            Ok(())
        }
        fn restore_current(&mut self, previous: Previous) -> Result<(), String> {
            self.log.push(format!("restore:{previous:?}"));
            if let Some(error) = &self.fail_restore {
                return Err(error.clone());
            }
            self.current = Ok(match previous {
                Previous::Value(value) => Some(value),
                Previous::Missing => None,
            });
            Ok(())
        }
        fn read_legacy_installer(&self) -> Result<Option<LegacyInstallerBackup>, String> {
            self.legacy.clone()
        }
        fn clear_legacy_installer(&mut self) -> Result<(), String> {
            self.log.push("clear-legacy".into());
            self.legacy = Ok(None);
            Ok(())
        }
        fn now(&self) -> Option<u64> {
            self.now
        }
    }

    #[test]
    fn startup_never_takes_print_screen_without_a_record() {
        let mut backend = FakeBackend::new(Some(1));
        let report = reconcile(&mut backend, true, None);
        assert_eq!(report.action, ReconcileAction::Nothing);
        assert!(backend.log.is_empty(), "{:?}", backend.log);
        assert_eq!(backend.current_value(), Ok(Some(1)));
        assert_eq!(report.record, None);
    }

    #[test]
    fn startup_never_takes_even_when_the_value_is_missing() {
        let mut backend = FakeBackend::new(None);
        let report = reconcile(&mut backend, true, None);
        assert_eq!(report.action, ReconcileAction::Nothing);
        assert!(backend.log.is_empty(), "{:?}", backend.log);
        assert_eq!(backend.current_value(), Ok(None));
    }

    #[test]
    fn startup_keeps_its_own_record_while_print_screen_is_the_shortcut() {
        let record = test_record(true, Previous::Value(1), 0);
        let mut backend = FakeBackend::new(Some(0)).with_record(record.clone());
        let report = reconcile(&mut backend, true, None);
        assert_eq!(report.action, ReconcileAction::Kept);
        assert_eq!(report.record, Some(record));
        assert!(backend.log.is_empty(), "{:?}", backend.log);
    }

    #[test]
    fn startup_releases_its_record_when_the_shortcut_is_no_longer_print_screen() {
        let record = test_record(true, Previous::Value(1), 0);
        let mut backend = FakeBackend::new(Some(0)).with_record(record);
        let report = reconcile(&mut backend, false, None);
        assert_eq!(
            report.action,
            ReconcileAction::Released(ReleaseOutcome::Restored(Previous::Value(1)))
        );
        assert_eq!(backend.current_value(), Ok(Some(1)));
        assert_eq!(backend.record_value(), Ok(None));
        assert_eq!(report.record, None);
    }

    #[test]
    fn startup_does_not_overwrite_a_value_changed_by_someone_else() {
        let record = test_record(true, Previous::Value(1), 0);
        let mut backend = FakeBackend::new(Some(7)).with_record(record.clone());
        let report = reconcile(&mut backend, true, None);
        assert_eq!(
            report.action,
            ReconcileAction::Mismatch {
                current: Some(7),
                written: 0
            }
        );
        assert_eq!(report.record, Some(record));
        assert!(backend.log.is_empty(), "no se escribe: {:?}", backend.log);
    }

    #[test]
    fn startup_reports_a_blocking_policy_without_writing() {
        let mut backend = FakeBackend::new(Some(1)).with_policy(Policy::Blocked);
        let report = reconcile(&mut backend, true, None);
        assert_eq!(report.action, ReconcileAction::Blocked);
        assert!(backend.log.is_empty(), "{:?}", backend.log);
    }

    #[test]
    fn startup_still_releases_its_own_record_when_the_policy_blocks_and_the_shortcut_changed() {
        let record = test_record(true, Previous::Value(1), 0);
        let mut backend = FakeBackend::new(Some(0))
            .with_record(record)
            .with_policy(Policy::Blocked);
        let report = reconcile(&mut backend, false, None);
        assert!(matches!(
            report.action,
            ReconcileAction::Released(ReleaseOutcome::Restored(_))
        ));
        assert_eq!(backend.current_value(), Ok(Some(1)));
        assert_eq!(backend.record_value(), Ok(None));
    }

    #[test]
    fn reconcile_with_an_inactive_record_returns_it_for_the_mirror() {
        let record = test_record(false, Previous::Value(1), 0);
        let mut backend = FakeBackend::new(Some(1)).with_record(record.clone());
        let report = reconcile(&mut backend, true, None);
        assert_eq!(report.action, ReconcileAction::Nothing);
        assert_eq!(report.record, Some(record));
        assert!(backend.log.is_empty(), "{:?}", backend.log);
    }

    #[test]
    fn take_saves_the_record_before_writing_and_keeps_the_exact_previous_value() {
        let mut backend = FakeBackend::new(Some(1));
        let outcome = take(&mut backend, Origin::AppSettings);
        let record = match &outcome {
            TakeOutcome::Taken { record } => record.clone(),
            other => panic!("se esperaba Taken: {other:?}"),
        };
        assert_eq!(record.previous, Previous::Value(1));
        assert_eq!(record.written, 0);
        assert!(record.active);
        assert_eq!(record.origin, Some(Origin::AppSettings));
        assert_eq!(record.changed_at, Some(1_700_000_000));
        assert_eq!(record.last_change, Some(PrintScreenChange::Applied));
        assert_eq!(
            backend.log,
            ["write-record:active=true", "write-current:0"],
            "el registro se guarda ANTES de escribir 0"
        );
        assert_eq!(backend.current_value(), Ok(Some(0)));
        assert_eq!(backend.record_value(), Ok(Some(record)));
    }

    #[test]
    fn take_of_a_missing_value_records_that_it_was_absent() {
        let mut backend = FakeBackend::new(None);
        let outcome = take(&mut backend, Origin::AppSettings);
        let record = match outcome {
            TakeOutcome::Taken { record } => record,
            other => panic!("se esperaba Taken: {other:?}"),
        };
        assert_eq!(record.previous, Previous::Missing);
        assert_eq!(backend.current_value(), Ok(Some(0)));
    }

    #[test]
    fn take_rejects_a_blocking_policy_without_writing() {
        let mut backend = FakeBackend::new(Some(1)).with_policy(Policy::Blocked);
        assert_eq!(
            take(&mut backend, Origin::AppSettings),
            TakeOutcome::Blocked
        );
        assert!(backend.log.is_empty(), "{:?}", backend.log);
        assert_eq!(backend.current_value(), Ok(Some(1)));
        assert_eq!(backend.record_value(), Ok(None));
    }

    #[test]
    fn take_does_not_claim_a_zero_it_did_not_write() {
        let mut backend = FakeBackend::new(Some(0));
        assert_eq!(
            take(&mut backend, Origin::AppSettings),
            TakeOutcome::NothingToClaim
        );
        assert!(backend.log.is_empty(), "{:?}", backend.log);
        assert_eq!(backend.record_value(), Ok(None));
    }

    #[test]
    fn take_keeps_the_record_when_the_read_back_fails() {
        let mut backend =
            FakeBackend::new(Some(1)).with_current_reads([Ok(Some(1)), Err("sin acceso".into())]);
        let outcome = take(&mut backend, Origin::AppSettings);
        assert!(
            matches!(outcome, TakeOutcome::Unverified { .. }),
            "{outcome:?}"
        );
        let record = backend.record_value().expect("lectura").expect("registro");
        assert!(
            record.active,
            "la relectura falló: pudo escribirse, se conserva"
        );
    }

    #[test]
    fn take_deactivates_the_record_when_the_read_back_is_foreign() {
        let mut backend = FakeBackend::new(Some(1)).with_current_reads([Ok(Some(1)), Ok(Some(9))]);
        let outcome = take(&mut backend, Origin::AppSettings);
        assert!(
            matches!(
                outcome,
                TakeOutcome::NotOwned {
                    current: Some(9),
                    ..
                }
            ),
            "{outcome:?}"
        );
        let record = backend.record_value().expect("lectura").expect("registro");
        assert!(!record.active, "no somos dueños del valor releído");
    }

    #[test]
    fn take_write_failure_clears_the_fresh_record() {
        let mut backend = FakeBackend::new(Some(1));
        backend.fail_write_current = Some("clave bloqueada".into());
        let outcome = take(&mut backend, Origin::AppSettings);
        assert!(
            matches!(
                outcome,
                TakeOutcome::WriteFailed {
                    record_cleared: Ok(()),
                    ..
                }
            ),
            "{outcome:?}"
        );
        assert_eq!(backend.record_value(), Ok(None));
        assert_eq!(backend.current_value(), Ok(Some(1)), "el valor no se tocó");
    }

    #[test]
    fn release_restores_only_the_value_it_wrote() {
        let record = test_record(true, Previous::Value(1), 0);
        let mut backend = FakeBackend::new(Some(0)).with_record(record);
        assert_eq!(
            release(&mut backend, None),
            ReleaseOutcome::Restored(Previous::Value(1))
        );
        assert_eq!(backend.current_value(), Ok(Some(1)));
        assert_eq!(backend.record_value(), Ok(None));
        assert_eq!(backend.log, ["restore:Value(1)", "clear-record"]);
    }

    #[test]
    fn release_clears_without_writing_when_the_value_is_already_the_previous_one() {
        let record = test_record(true, Previous::Value(1), 0);
        let mut backend = FakeBackend::new(Some(1)).with_record(record);
        assert_eq!(
            release(&mut backend, None),
            ReleaseOutcome::AlreadyRestored(Previous::Value(1))
        );
        assert_eq!(backend.log, ["clear-record"]);
        assert_eq!(backend.record_value(), Ok(None));
    }

    #[test]
    fn release_does_not_touch_a_foreign_value() {
        let record = test_record(true, Previous::Value(1), 0);
        let mut backend = FakeBackend::new(Some(5)).with_record(record.clone());
        assert_eq!(
            release(&mut backend, None),
            ReleaseOutcome::Mismatch {
                current: Some(5),
                written: 0,
                previous: Previous::Value(1)
            }
        );
        assert!(backend.log.is_empty(), "{:?}", backend.log);
        assert_eq!(backend.record_value(), Ok(Some(record)));
    }

    #[test]
    fn release_does_not_touch_on_a_read_error() {
        let record = test_record(true, Previous::Value(1), 0);
        let mut backend = FakeBackend::new(Some(0)).with_record(record.clone());
        backend.current = Err("sin acceso".into());
        assert!(matches!(
            release(&mut backend, None),
            ReleaseOutcome::Unreadable(_)
        ));
        assert!(backend.log.is_empty(), "{:?}", backend.log);
        assert_eq!(backend.record_value(), Ok(Some(record)));
    }

    #[test]
    fn release_keeps_the_record_when_the_restore_read_back_fails() {
        let record = test_record(true, Previous::Value(1), 0);
        let mut backend = FakeBackend::new(Some(0))
            .with_record(record.clone())
            .with_current_reads([Ok(Some(0)), Err("sin acceso".into())]);
        let outcome = release(&mut backend, None);
        assert!(
            matches!(outcome, ReleaseOutcome::Unverified { .. }),
            "{outcome:?}"
        );
        assert_eq!(backend.record_value(), Ok(Some(record)));
    }

    #[test]
    fn release_migrates_the_mirror_before_comparing() {
        let mirror = LegacyPreferencesMirror::from_fields(true, true, Some(1), Some(0), None)
            .expect("espejo");
        let mut backend = FakeBackend::new(Some(0));
        assert_eq!(
            release(&mut backend, Some(mirror)),
            ReleaseOutcome::Restored(Previous::Value(1))
        );
        assert_eq!(backend.current_value(), Ok(Some(1)));
        assert_eq!(backend.record_value(), Ok(None));
    }

    #[test]
    fn reconcile_migrates_the_legacy_installer_backup_before_any_change() {
        let legacy = LegacyInstallerBackup {
            was_present: true,
            previous: Some(1),
        };
        let mut backend = FakeBackend::new(Some(0)).with_legacy(legacy);
        let report = reconcile(&mut backend, true, None);
        assert!(report.migrated);
        assert!(!report.conflict);
        let record = report.record.expect("registro migrado");
        assert_eq!(record.origin, Some(Origin::LegacyInstaller));
        assert_eq!(record.previous, Previous::Value(1));
        assert_eq!(report.action, ReconcileAction::Kept);
        assert_eq!(
            backend.legacy,
            Ok(None),
            "la clave antigua se borra tras migrar"
        );
    }

    #[test]
    fn reconcile_migrates_the_preferences_mirror_when_the_installer_is_absent() {
        let mirror = LegacyPreferencesMirror::from_fields(true, true, Some(1), Some(0), None)
            .expect("espejo");
        let mut backend = FakeBackend::new(Some(1));
        let report = reconcile(&mut backend, true, Some(mirror));
        assert!(report.migrated);
        let record = report.record.expect("registro");
        assert_eq!(record.origin, Some(Origin::LegacyPreferences));
        assert_eq!(
            report.action,
            ReconcileAction::Mismatch {
                current: Some(1),
                written: 0
            },
            "el espejo ya no coincide con el valor actual: no se pisa"
        );
        assert!(
            !backend
                .log
                .iter()
                .any(|entry| entry.starts_with("write-current")),
            "{:?}",
            backend.log
        );
    }

    #[test]
    fn reconcile_reports_a_conflict_between_installer_and_mirror() {
        let legacy = LegacyInstallerBackup {
            was_present: true,
            previous: Some(1),
        };
        let mirror = LegacyPreferencesMirror::from_fields(true, true, Some(0), Some(0), None)
            .expect("espejo");
        let mut backend = FakeBackend::new(Some(0)).with_legacy(legacy);
        let report = reconcile(&mut backend, true, Some(mirror));
        assert!(report.conflict);
        assert_eq!(
            report.record.expect("registro").previous,
            Previous::Value(1)
        );
    }

    #[test]
    fn public_record_api_keeps_its_contract() {
        // Solo referencia las firmas públicas: no toca el HKCU real.
        let _: fn() -> Result<Option<Record>, String> = read_record;
        let _: fn(&Record) -> Result<(), String> = write_record;
        let _: fn() -> Result<(), String> = clear_record;
        assert!(RECORD_SUBKEY.ends_with("PrintScreen"));
        assert!(LEGACY_INSTALLER_SUBKEY.ends_with("Installer"));
    }
    fn test_record(active: bool, previous: Previous, written: u32) -> Record {
        Record {
            active,
            previous,
            written,
            origin: Some(Origin::AppSettings),
            changed_at: None,
            last_change: None,
        }
    }

    #[test]
    fn record_roundtrips_and_clears_in_a_temporary_key() {
        let key = TempKey::new();
        let path = key.path();
        assert_eq!(read_record_at(HKEY_CURRENT_USER, path), Ok(None));

        let records = [
            Record {
                active: true,
                previous: Previous::Value(1),
                written: 0,
                origin: Some(Origin::Installer),
                changed_at: Some(1_700_000_000),
                last_change: Some(PrintScreenChange::Applied),
            },
            Record {
                active: false,
                previous: Previous::Missing,
                written: 7,
                origin: None,
                changed_at: None,
                last_change: None,
            },
            Record {
                active: true,
                previous: Previous::Value(0x8000_0001),
                written: 0,
                origin: Some(Origin::LegacyPreferences),
                changed_at: Some(u32::MAX as u64),
                last_change: Some(PrintScreenChange::Reverted),
            },
        ];
        for record in records {
            write_record_at(HKEY_CURRENT_USER, path, &record).expect("escribir registro");
            assert_eq!(
                read_record_at(HKEY_CURRENT_USER, path),
                Ok(Some(record)),
                "el registro completo va y vuelve"
            );
        }

        clear_record_at(HKEY_CURRENT_USER, path).expect("limpiar");
        assert_eq!(read_record_at(HKEY_CURRENT_USER, path), Ok(None));
        clear_record_at(HKEY_CURRENT_USER, path).expect("limpiar dos veces es idempotente");
    }

    #[test]
    fn record_rejects_a_missing_or_unknown_schema() {
        let key = TempKey::new();
        let path = key.path();
        assert_eq!(
            read_record_at(HKEY_CURRENT_USER, path),
            Ok(None),
            "clave vacía = sin registro"
        );

        write_dword(HKEY_CURRENT_USER, path, "WasPresent", 0).expect("dato sin schema");
        let error = read_record_at(HKEY_CURRENT_USER, path).unwrap_err();
        assert!(error.contains("Schema"), "{error}");

        write_dword(HKEY_CURRENT_USER, path, "Schema", 2).expect("schema futuro");
        let error = read_record_at(HKEY_CURRENT_USER, path).unwrap_err();
        assert!(error.contains("no soportado"), "{error}");
    }

    #[test]
    fn record_rejects_was_present_without_previous() {
        let key = TempKey::new();
        let path = key.path();
        write_dword(HKEY_CURRENT_USER, path, "Schema", 1).expect("schema");
        write_dword(HKEY_CURRENT_USER, path, "WasPresent", 1).expect("was present");
        let error = read_record_at(HKEY_CURRENT_USER, path).unwrap_err();
        assert!(error.contains("PreviousValue"), "{error}");
    }

    #[test]
    fn record_defaults_written_and_active_when_absent() {
        let key = TempKey::new();
        let path = key.path();
        write_dword(HKEY_CURRENT_USER, path, "Schema", 1).expect("schema");
        let record = read_record_at(HKEY_CURRENT_USER, path)
            .expect("lectura")
            .expect("registro");
        assert!(!record.active, "Active ausente = 0");
        assert_eq!(record.written, 0, "WrittenValue ausente = 0");
        assert_eq!(record.previous, Previous::Missing);
        assert_eq!(record.origin, None);
        assert_eq!(record.changed_at, None);
        assert_eq!(record.last_change, None);
    }

    #[test]
    fn record_tolerates_unknown_origin_and_last_change() {
        let key = TempKey::new();
        let path = key.path();
        write_dword(HKEY_CURRENT_USER, path, "Schema", 1).expect("schema");
        write_string(HKEY_CURRENT_USER, path, "Origin", "version-futura");
        write_string(HKEY_CURRENT_USER, path, "LastChange", "mismatch");
        let record = read_record_at(HKEY_CURRENT_USER, path)
            .expect("lectura")
            .expect("registro");
        assert_eq!(record.origin, None, "un origen desconocido no rompe");
        assert_eq!(
            record.last_change, None,
            "mismatch/unreadable no son acciones de la app"
        );

        // Un tipo inesperado en un campo informativo tampoco invalida el registro.
        write_dword(HKEY_CURRENT_USER, path, "Origin", 7).expect("origin no textual");
        let record = read_record_at(HKEY_CURRENT_USER, path)
            .expect("lectura")
            .expect("registro");
        assert_eq!(record.origin, None);
    }

    #[test]
    fn record_origin_codes_are_stable_and_tolerant() {
        for origin in Origin::ALL {
            assert_eq!(Origin::from_code(origin.as_str()), Some(origin));
        }
        assert_eq!(Origin::from_code("version-futura"), None);
        assert_eq!(Origin::from_code("Installer"), None, "no hay alias");
    }

    #[test]
    fn record_changed_at_roundtrips_and_saturates_to_a_dword() {
        let key = TempKey::new();
        let path = key.path();
        let mut record = test_record(true, Previous::Value(1), 0);
        record.changed_at = Some(1_700_000_000);
        write_record_at(HKEY_CURRENT_USER, path, &record).expect("escribir");
        assert_eq!(
            read_record_at(HKEY_CURRENT_USER, path).expect("leer"),
            Some(record.clone())
        );

        record.changed_at = Some(u32::MAX as u64 + 1);
        write_record_at(HKEY_CURRENT_USER, path, &record).expect("escribir");
        let read = read_record_at(HKEY_CURRENT_USER, path)
            .expect("leer")
            .expect("registro");
        assert_eq!(read.changed_at, Some(u32::MAX as u64), "se satura al DWORD");
    }

    #[test]
    fn installer_backup_normalizes_and_rejects_incoherent_data() {
        assert_eq!(LegacyInstallerBackup::from_values(None, Some(1)), Ok(None));
        assert_eq!(
            LegacyInstallerBackup::from_values(Some(0), Some(1)),
            Ok(Some(LegacyInstallerBackup {
                was_present: false,
                previous: None
            }))
        );
        assert_eq!(
            LegacyInstallerBackup::from_values(Some(1), Some(0)),
            Ok(Some(LegacyInstallerBackup {
                was_present: true,
                previous: Some(0)
            }))
        );
        let error = LegacyInstallerBackup::from_values(Some(1), None).unwrap_err();
        assert!(error.contains("PreviousValue"), "{error}");
    }

    #[test]
    fn mirror_normalizes_and_discards_inactive_or_incoherent_data() {
        assert_eq!(
            LegacyPreferencesMirror::from_fields(
                false,
                true,
                Some(1),
                Some(0),
                Some(Origin::Installer)
            ),
            None,
            "un espejo inactivo no se migra"
        );
        assert_eq!(
            LegacyPreferencesMirror::from_fields(true, true, None, Some(0), None),
            None,
            "was_present sin previo es incoherente"
        );
        assert_eq!(
            LegacyPreferencesMirror::from_fields(true, false, None, Some(0), None),
            Some(LegacyPreferencesMirror {
                active: true,
                was_present: false,
                previous: None
            })
        );
    }

    #[test]
    fn migration_from_the_installer_creates_an_active_legacy_record() {
        let installer = LegacyInstallerBackup::from_values(Some(1), Some(1))
            .expect("normalizar")
            .expect("respaldo");
        let migration = migrate_record(None, Some(installer), None);
        assert!(!migration.conflict);
        assert_eq!(
            migration.record,
            Some(Record {
                active: true,
                previous: Previous::Value(1),
                written: 0,
                origin: Some(Origin::LegacyInstaller),
                changed_at: None,
                last_change: None,
            })
        );
    }

    #[test]
    fn migration_from_the_mirror_uses_the_legacy_preferences_origin() {
        let mirror = LegacyPreferencesMirror::from_fields(
            true,
            true,
            Some(1),
            Some(0),
            Some(Origin::AppSettings),
        )
        .expect("espejo");
        let migration = migrate_record(None, None, Some(mirror));
        assert!(!migration.conflict);
        let record = migration.record.expect("registro migrado");
        assert_eq!(record.previous, Previous::Value(1));
        assert_eq!(record.origin, Some(Origin::LegacyPreferences));
        assert_eq!(record.written, 0);
        assert!(record.active);
    }

    #[test]
    fn migration_prefers_the_installer_when_both_are_active_and_differ() {
        let installer = LegacyInstallerBackup::from_values(Some(1), Some(1))
            .expect("normalizar")
            .expect("respaldo");
        let mirror = LegacyPreferencesMirror::from_fields(true, true, Some(0), Some(0), None)
            .expect("espejo");
        let migration = migrate_record(None, Some(installer), Some(mirror));
        assert!(
            migration.conflict,
            "previos distintos: se documenta el conflicto"
        );
        assert_eq!(
            migration.record.expect("registro").previous,
            Previous::Value(1),
            "se conserva el previo del instalador (el más antiguo)"
        );
    }

    #[test]
    fn migration_does_not_conflict_when_both_agree() {
        let installer = LegacyInstallerBackup::from_values(Some(1), Some(1))
            .expect("normalizar")
            .expect("respaldo");
        let mirror = LegacyPreferencesMirror::from_fields(true, true, Some(1), Some(0), None)
            .expect("espejo");
        let migration = migrate_record(None, Some(installer), Some(mirror));
        assert!(!migration.conflict);
        assert_eq!(
            migration.record.expect("registro").origin,
            Some(Origin::LegacyInstaller)
        );
    }

    #[test]
    fn migration_keeps_an_existing_record_even_if_inactive() {
        let existing = test_record(false, Previous::Value(1), 0);
        let installer = LegacyInstallerBackup::from_values(Some(1), Some(0))
            .expect("normalizar")
            .expect("respaldo");
        let migration = migrate_record(Some(&existing), Some(installer), None);
        assert_eq!(migration, Migration::default());
    }

    #[test]
    fn migration_without_legacy_data_is_empty() {
        assert_eq!(migrate_record(None, None, None), Migration::default());
    }

    #[test]
    fn plan_covers_the_decision_matrix() {
        let owned = test_record(true, Previous::Value(1), 0);

        // 1. Impr Pant, valor 1, sin registro: tomar solo si es explícito.
        assert_eq!(
            plan(true, &Policy::Yieldable, Ok(Some(1)), None, true),
            Reconcile::Take {
                previous: Previous::Value(1)
            }
        );
        assert_eq!(
            plan(true, &Policy::Yieldable, Ok(Some(1)), None, false),
            Reconcile::Nothing,
            "el arranque no toma por su cuenta"
        );

        // 2. Impr Pant, ausente, sin registro.
        assert_eq!(
            plan(true, &Policy::Yieldable, Ok(None), None, true),
            Reconcile::Take {
                previous: Previous::Missing
            }
        );

        // 3. Impr Pant, 0, sin registro: no se reclama lo que no cambiamos.
        assert_eq!(
            plan(true, &Policy::Yieldable, Ok(Some(0)), None, true),
            Reconcile::Nothing
        );

        // 4. Impr Pant, 0, registro activo escrito 0.
        assert_eq!(
            plan(true, &Policy::Yieldable, Ok(Some(0)), Some(&owned), true),
            Reconcile::AlreadyOwned
        );

        // 5. Impr Pant, 1, registro activo escrito 0: no se pisa.
        assert_eq!(
            plan(true, &Policy::Yieldable, Ok(Some(1)), Some(&owned), true),
            Reconcile::WarnMismatch {
                current: Some(1),
                written: 0
            }
        );

        // 6. Impr Pant, política bloqueante, registro activo: no se toma.
        assert_eq!(
            plan(true, &Policy::Blocked, Ok(Some(1)), Some(&owned), true),
            Reconcile::Blocked
        );
        // Cambiar de atajo sí libera si el valor sigue siendo el escrito.
        assert_eq!(
            plan(false, &Policy::Blocked, Ok(Some(0)), Some(&owned), true),
            Reconcile::Release {
                previous: Previous::Value(1)
            }
        );

        // 7. Otro atajo, 0, registro activo escrito 0: liberar.
        assert_eq!(
            plan(false, &Policy::Yieldable, Ok(Some(0)), Some(&owned), true),
            Reconcile::Release {
                previous: Previous::Value(1)
            }
        );

        // 8. Otro atajo, 1, registro activo escrito 0 y previo distinto: no se pisa.
        assert_eq!(
            plan(
                false,
                &Policy::Yieldable,
                Ok(Some(1)),
                Some(&test_record(true, Previous::Value(2), 0)),
                true
            ),
            Reconcile::WarnMismatch {
                current: Some(1),
                written: 0
            }
        );

        // 9. Otro atajo, actual == previo: ya restaurado, solo limpiar.
        assert_eq!(
            plan(false, &Policy::Yieldable, Ok(Some(1)), Some(&owned), true),
            Reconcile::ClearRecord
        );
        assert_eq!(
            plan(
                false,
                &Policy::Yieldable,
                Ok(None),
                Some(&test_record(true, Previous::Missing, 0)),
                true
            ),
            Reconcile::ClearRecord
        );

        // 10. Error de lectura: no se escribe.
        assert_eq!(
            plan(
                true,
                &Policy::Yieldable,
                Err("sin acceso".into()),
                Some(&owned),
                true
            ),
            Reconcile::Unreadable("sin acceso".into())
        );

        // 11. Impr Pant, 0, registro activo escrito distinto: incoherente.
        assert_eq!(
            plan(
                true,
                &Policy::Yieldable,
                Ok(Some(0)),
                Some(&test_record(true, Previous::Value(1), 1)),
                true
            ),
            Reconcile::WarnMismatch {
                current: Some(0),
                written: 1
            }
        );
    }

    #[test]
    fn plan_does_not_take_without_allow_take() {
        for current in [Ok(Some(1)), Ok(None), Ok(Some(7))] {
            assert_eq!(
                plan(true, &Policy::Yieldable, current.clone(), None, false),
                Reconcile::Nothing,
                "{current:?}"
            );
        }
    }

    #[test]
    fn plan_blocks_taking_under_a_blocking_policy() {
        assert_eq!(
            plan(true, &Policy::Blocked, Ok(Some(1)), None, true),
            Reconcile::Blocked
        );
        assert_eq!(
            plan(true, &Policy::Blocked, Ok(None), None, true),
            Reconcile::Blocked
        );
        assert_eq!(
            plan(true, &Policy::Blocked, Ok(Some(0)), None, true),
            Reconcile::Nothing,
            "ya vale 0: no hay nada que tomar"
        );
    }

    #[test]
    fn plan_treats_an_unknown_policy_as_not_blocking() {
        assert_eq!(
            plan(
                true,
                &Policy::Unavailable("sin lectura".into()),
                Ok(Some(1)),
                None,
                true
            ),
            Reconcile::Take {
                previous: Previous::Value(1)
            }
        );
    }

    #[test]
    fn plan_ignores_an_inactive_record() {
        let inactive = test_record(false, Previous::Value(1), 0);
        assert_eq!(
            plan(true, &Policy::Yieldable, Ok(Some(1)), Some(&inactive), true),
            Reconcile::Take {
                previous: Previous::Value(1)
            }
        );
        assert_eq!(
            plan(
                false,
                &Policy::Yieldable,
                Ok(Some(0)),
                Some(&inactive),
                true
            ),
            Reconcile::Nothing
        );
    }

    #[test]
    fn ownership_classifies_current_against_the_record() {
        let owned = test_record(true, Previous::Value(1), 0);
        assert_eq!(ownership(Ok(None), None), Ownership::None);
        assert_eq!(
            ownership(Ok(Some(0)), Some(&owned)),
            Ownership::Owned(owned.clone())
        );
        assert_eq!(
            ownership(Ok(Some(1)), Some(&owned)),
            Ownership::Mismatch {
                record: owned.clone(),
                current: Some(1)
            }
        );
        assert_eq!(
            ownership(Err("sin acceso".into()), Some(&owned)),
            Ownership::Unreadable("sin acceso".into())
        );
        assert_eq!(
            ownership(
                Ok(Some(0)),
                Some(&test_record(false, Previous::Value(1), 0))
            ),
            Ownership::None,
            "un registro inactivo no da propiedad"
        );
    }
}
