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
//!
//! # Estructura
//!
//! El módulo es una fachada: la API pública se re-exporta aquí y la
//! implementación vive en submódulos por responsabilidad.
//!
//! - `registry`: constantes y acceso de bajo nivel al registro (HKCU y
//!   política de equipo), incluida la traducción de errores nativos.
//! - `state`: estado observable ([`SnippingState`], [`Summary`],
//!   [`Policy`]), detección ([`Detection`]), caché ([`Cache`]) y
//!   verificación de la relectura ([`Verification`]).
//! - `messages`: textos y avisos ([`ALTERNATE_SHORTCUT`],
//!   [`RESTART_NOTE`], [`fallback_advice`], [`applied_notice`],
//!   [`restart_note`]).
//! - `record`: registro canónico de propiedad (F2): [`Record`], [`Origin`],
//!   [`Ownership`], [`plan`], [`Reconcile`] y migración
//!   ([`migrate_record`], [`LegacyInstallerBackup`],
//!   [`LegacyPreferencesMirror`], [`Migration`]).
//! - `integration`: toma/liberación/reconciliación (F3) sobre [`Backend`]
//!   ([`WindowsBackend`]), con [`TakeOutcome`], [`ReleaseOutcome`],
//!   [`ReconcileAction`] y [`ReconcileReport`].
//!
//! Las pruebas viven junto al código que prueban, en el módulo `tests` de
//! cada submódulo; `test_support` concentra los ayudantes compartidos.

mod integration;
mod messages;
mod record;
mod registry;
mod state;
#[cfg(test)]
mod test_support;

#[allow(unused_imports)]
pub use integration::{
    Backend, ReconcileAction, ReconcileReport, ReleaseOutcome, TakeOutcome, WindowsBackend,
    reconcile, release, take,
};
#[allow(unused_imports)]
pub use messages::{
    ALTERNATE_SHORTCUT, RESTART_NOTE, applied_notice, fallback_advice, restart_note,
};
#[allow(unused_imports)]
pub use record::{
    LEGACY_INSTALLER_SUBKEY, LegacyInstallerBackup, LegacyPreferencesMirror, Migration, Origin,
    Ownership, RECORD_SUBKEY, Reconcile, Record, clear_record, migrate_record, ownership, plan,
    read_record, write_record,
};
#[allow(unused_imports)]
pub use state::{
    CACHE_INTERVAL, Cache, Detection, Policy, Previous, SnippingState, Summary, Verification,
    classify, classify_policy, policy, read_user_raw, restore, should_read, state, verify_disabled,
    verify_state,
};
