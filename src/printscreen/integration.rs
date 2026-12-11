//! Integración tomar / liberar / reconciliar (F3).
//!
//! [`Backend`] abstrae los efectos sobre el registro ([`WindowsBackend`] es la
//! implementación real y las pruebas usan un doble en memoria). [`take`] toma
//! Impr Pant de forma explícita, [`release`] restaura el previo solo si sigue
//! vigente y [`reconcile`] decide en el arranque sin tomar nunca la tecla por
//! su cuenta. Los resultados se describen con [`TakeOutcome`],
//! [`ReleaseOutcome`], [`ReconcileAction`] y [`ReconcileReport`].

use crate::platform::RegistryHive;
use crate::preferences::PrintScreenChange;

use super::record::{
    LEGACY_INSTALLER_SUBKEY, LegacyInstallerBackup, LegacyPreferencesMirror, Origin, Record,
    clear_record, clear_record_at, migrate_record, read_legacy_installer_at, read_record,
    write_record,
};
use super::registry::{KEYBOARD_SUBKEY, VALUE_NAME, read_user_value, write_dword};
use super::state::{Policy, Previous, policy, restore};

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
        write_dword(
            RegistryHive::CurrentUser,
            KEYBOARD_SUBKEY,
            VALUE_NAME,
            value,
        )
    }
    fn restore_current(&mut self, previous: Previous) -> Result<(), String> {
        restore(previous)
    }
    fn read_legacy_installer(&self) -> Result<Option<LegacyInstallerBackup>, String> {
        read_legacy_installer_at(RegistryHive::CurrentUser, LEGACY_INSTALLER_SUBKEY)
    }
    fn clear_legacy_installer(&mut self) -> Result<(), String> {
        clear_record_at(RegistryHive::CurrentUser, LEGACY_INSTALLER_SUBKEY)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::printscreen::test_support::*;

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
}
