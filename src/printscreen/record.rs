//! Registro canónico de propiedad de Impr Pant (F2) y migración.
//!
//! El respaldo duradero vive en `HKCU\\Software\\Capturador\\PrintScreen`
//! ([`RECORD_SUBKEY`]): [`Record`] guarda el valor previo exacto y el escrito
//! por Capturador ([`Origin`] solo informa). [`ownership`] clasifica la
//! relación con el valor actual, [`plan`] decide sin tocar el registro y
//! [`migrate_record`] resuelve la migración desde los almacenes antiguos
//! ([`LegacyInstallerBackup`], [`LegacyPreferencesMirror`], [`Migration`]).
//! La lectura/escritura real está en `read_record_at`/`write_record_at`/
//! `clear_record_at`.

use crate::platform::{
    RegistryError, RegistryHive, RegistryKey, delete_key as registry_delete_key,
    delete_tree as registry_delete_tree,
};
use crate::preferences::PrintScreenChange;

use super::registry::{delete_value, read_dword, read_dword_value, status_text, write_dword_value};
use super::state::{Policy, Previous};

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
    read_record_at(RegistryHive::CurrentUser, RECORD_SUBKEY)
}

/// Escribe (crea o reemplaza) el registro canónico completo.
pub fn write_record(record: &Record) -> Result<(), String> {
    write_record_at(RegistryHive::CurrentUser, RECORD_SUBKEY, record)
}

/// Borra el registro canónico; que no exista no es error.
pub fn clear_record() -> Result<(), String> {
    clear_record_at(RegistryHive::CurrentUser, RECORD_SUBKEY)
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

pub(super) fn read_legacy_installer_at(
    hive: RegistryHive,
    subkey: &str,
) -> Result<Option<LegacyInstallerBackup>, String> {
    let was_present = read_dword(hive, subkey, "WasPresent")?;
    let previous = read_dword(hive, subkey, "PreviousValue")?;
    LegacyInstallerBackup::from_values(was_present, previous)
}

pub(super) fn read_record_at(hive: RegistryHive, subkey: &str) -> Result<Option<Record>, String> {
    let key = match RegistryKey::open_query(hive, subkey) {
        Ok(key) => key,
        Err(RegistryError::NotFound | RegistryError::PathNotFound) => return Ok(None),
        Err(error) => {
            return Err(format!(
                "no se pudo abrir el registro de Impr Pant (código {})",
                status_text(error)
            ));
        }
    };
    let schema = read_dword_value(&key, "Schema")?;
    let active = read_dword_value(&key, "Active")?;
    let was_present = read_dword_value(&key, "WasPresent")?;
    let previous = read_dword_value(&key, "PreviousValue")?;
    let written = read_dword_value(&key, "WrittenValue")?;
    let origin = read_string_value(&key, "Origin")?;
    let changed_at = read_dword_value(&key, "ChangedAt")?;
    let last_change = read_string_value(&key, "LastChange")?;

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

pub(super) fn write_record_at(
    hive: RegistryHive,
    subkey: &str,
    record: &Record,
) -> Result<(), String> {
    let key = RegistryKey::create(hive, subkey).map_err(|error| {
        format!(
            "no se pudo crear el registro de Impr Pant (código {})",
            status_text(error)
        )
    })?;
    write_dword_value(&key, "Schema", RECORD_SCHEMA)?;
    write_dword_value(&key, "Active", record.active as u32)?;
    match record.previous {
        Previous::Value(value) => {
            write_dword_value(&key, "WasPresent", 1)?;
            write_dword_value(&key, "PreviousValue", value)?;
        }
        Previous::Missing => {
            write_dword_value(&key, "WasPresent", 0)?;
            delete_value(&key, "PreviousValue")?;
        }
    }
    write_dword_value(&key, "WrittenValue", record.written)?;
    match record.origin {
        Some(origin) => write_string_value(&key, "Origin", origin.as_str())?,
        None => delete_value(&key, "Origin")?,
    }
    match record.changed_at {
        Some(at) => write_dword_value(&key, "ChangedAt", u32::try_from(at).unwrap_or(u32::MAX))?,
        None => delete_value(&key, "ChangedAt")?,
    }
    match record.last_change {
        Some(change) => write_string_value(&key, "LastChange", change.as_str())?,
        None => delete_value(&key, "LastChange")?,
    }
    Ok(())
}

pub(super) fn clear_record_at(hive: RegistryHive, subkey: &str) -> Result<(), String> {
    registry_delete_tree(hive, subkey).map_err(|error| {
        format!(
            "no se pudo limpiar el registro de Impr Pant (código {})",
            status_text(error)
        )
    })?;
    registry_delete_key(hive, subkey).map_err(|error| {
        format!(
            "no se pudo borrar la clave del registro de Impr Pant (código {})",
            status_text(error)
        )
    })
}

/// Lee un valor SZ de una clave abierta. Un tipo inesperado se ignora
/// (los campos de texto del registro son informativos), pero un fallo real
/// de lectura se propaga.
fn read_string_value(key: &RegistryKey, name: &str) -> Result<Option<String>, String> {
    key.read_string(name).map_err(|error| {
        format!(
            "no se pudo leer el registro de Impr Pant (código {})",
            status_text(error)
        )
    })
}

fn write_string_value(key: &RegistryKey, name: &str, value: &str) -> Result<(), String> {
    key.write_string(name, value).map_err(|error| {
        format!(
            "no se pudo escribir el registro de Impr Pant (código {})",
            status_text(error)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use crate::printscreen::registry::write_dword;
    use crate::printscreen::test_support::*;

    #[test]
    fn public_record_api_keeps_its_contract() {
        // Solo referencia las firmas públicas: no toca el HKCU real.
        let _: fn() -> Result<Option<Record>, String> = read_record;
        let _: fn(&Record) -> Result<(), String> = write_record;
        let _: fn() -> Result<(), String> = clear_record;
        assert!(RECORD_SUBKEY.ends_with("PrintScreen"));
        assert!(LEGACY_INSTALLER_SUBKEY.ends_with("Installer"));
    }

    #[test]
    #[cfg(windows)]
    fn record_roundtrips_and_clears_in_a_temporary_key() {
        let key = TempKey::new();
        let path = key.path();
        assert_eq!(read_record_at(RegistryHive::CurrentUser, path), Ok(None));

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
            write_record_at(RegistryHive::CurrentUser, path, &record).expect("escribir registro");
            assert_eq!(
                read_record_at(RegistryHive::CurrentUser, path),
                Ok(Some(record)),
                "el registro completo va y vuelve"
            );
        }

        clear_record_at(RegistryHive::CurrentUser, path).expect("limpiar");
        assert_eq!(read_record_at(RegistryHive::CurrentUser, path), Ok(None));
        clear_record_at(RegistryHive::CurrentUser, path).expect("limpiar dos veces es idempotente");
    }

    #[test]
    #[cfg(windows)]
    fn record_rejects_a_missing_or_unknown_schema() {
        let key = TempKey::new();
        let path = key.path();
        assert_eq!(
            read_record_at(RegistryHive::CurrentUser, path),
            Ok(None),
            "clave vacía = sin registro"
        );

        write_dword(RegistryHive::CurrentUser, path, "WasPresent", 0).expect("dato sin schema");
        let error = read_record_at(RegistryHive::CurrentUser, path).unwrap_err();
        assert!(error.contains("Schema"), "{error}");

        write_dword(RegistryHive::CurrentUser, path, "Schema", 2).expect("schema futuro");
        let error = read_record_at(RegistryHive::CurrentUser, path).unwrap_err();
        assert!(error.contains("no soportado"), "{error}");
    }

    #[test]
    #[cfg(windows)]
    fn record_rejects_was_present_without_previous() {
        let key = TempKey::new();
        let path = key.path();
        write_dword(RegistryHive::CurrentUser, path, "Schema", 1).expect("schema");
        write_dword(RegistryHive::CurrentUser, path, "WasPresent", 1).expect("was present");
        let error = read_record_at(RegistryHive::CurrentUser, path).unwrap_err();
        assert!(error.contains("PreviousValue"), "{error}");
    }

    #[test]
    #[cfg(windows)]
    fn record_defaults_written_and_active_when_absent() {
        let key = TempKey::new();
        let path = key.path();
        write_dword(RegistryHive::CurrentUser, path, "Schema", 1).expect("schema");
        let record = read_record_at(RegistryHive::CurrentUser, path)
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
    #[cfg(windows)]
    fn record_tolerates_unknown_origin_and_last_change() {
        let key = TempKey::new();
        let path = key.path();
        write_dword(RegistryHive::CurrentUser, path, "Schema", 1).expect("schema");
        write_string(RegistryHive::CurrentUser, path, "Origin", "version-futura");
        write_string(RegistryHive::CurrentUser, path, "LastChange", "mismatch");
        let record = read_record_at(RegistryHive::CurrentUser, path)
            .expect("lectura")
            .expect("registro");
        assert_eq!(record.origin, None, "un origen desconocido no rompe");
        assert_eq!(
            record.last_change, None,
            "mismatch/unreadable no son acciones de la app"
        );

        // Un tipo inesperado en un campo informativo tampoco invalida el registro.
        write_dword(RegistryHive::CurrentUser, path, "Origin", 7).expect("origin no textual");
        let record = read_record_at(RegistryHive::CurrentUser, path)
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
    #[cfg(windows)]
    fn record_changed_at_roundtrips_and_saturates_to_a_dword() {
        let key = TempKey::new();
        let path = key.path();
        let mut record = test_record(true, Previous::Value(1), 0);
        record.changed_at = Some(1_700_000_000);
        write_record_at(RegistryHive::CurrentUser, path, &record).expect("escribir");
        assert_eq!(
            read_record_at(RegistryHive::CurrentUser, path).expect("leer"),
            Some(record.clone())
        );

        record.changed_at = Some(u32::MAX as u64 + 1);
        write_record_at(RegistryHive::CurrentUser, path, &record).expect("escribir");
        let read = read_record_at(RegistryHive::CurrentUser, path)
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
