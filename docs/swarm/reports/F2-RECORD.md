# F2-RECORD · Registro canónico de propiedad de Impr Pant

**Proyecto:** Capturador (Windows, Rust) · **Fecha:** 2026-12-11
**Archivo asignado y único modificado:** `src/printscreen.rs` (producción y pruebas).
**Estado:** F2 implementada; consumidores pendientes de F3.

## Archivos

| Archivo | Cambio |
|---|---|
| `src/printscreen.rs` | Registro canónico `HKCU\Software\Capturador\PrintScreen`, migración desde el instalador antiguo y el espejo, `plan` puro, documentación del módulo y 22 pruebas nuevas con claves temporales. |
| `docs/swarm/reports/F2-RECORD.md` | Este informe. |

No se tocaron consumidores (`src/ui/*`, `src/hotkeys.rs`, `src/preferences.rs`, instalador) ni el
HKCU real del usuario.

## API pública añadida

```rust
pub const RECORD_SUBKEY: &str = "Software\\Capturador\\PrintScreen";
pub const LEGACY_INSTALLER_SUBKEY: &str = "Software\\Capturador\\Installer";

pub enum Origin { Installer, AppStartup, AppSettings, LegacyInstaller, LegacyPreferences }
// Origin::ALL, Origin::as_str, Origin::from_code

pub struct Record {
    pub active: bool,
    pub previous: Previous,
    pub written: u32,
    pub origin: Option<Origin>,        // ver decisión 1
    pub changed_at: Option<u64>,
    pub last_change: Option<PrintScreenChange>,
}

pub enum Ownership { None, Owned(Record), Mismatch { record: Record, current: Option<u32> }, Unreadable(String) }
pub fn ownership(current: Result<Option<u32>, String>, record: Option<&Record>) -> Ownership;

pub enum Reconcile {
    Nothing, AlreadyOwned, Take { previous: Previous }, Release { previous: Previous },
    ClearRecord, WarnMismatch { current: Option<u32>, written: u32 }, Blocked, Unreadable(String),
}

pub fn read_record() -> Result<Option<Record>, String>;
pub fn write_record(record: &Record) -> Result<(), String>;
pub fn clear_record() -> Result<(), String>;

pub fn plan(
    capture_uses_printscreen: bool,
    policy: &Policy,
    current: Result<Option<u32>, String>,
    record: Option<&Record>,
    allow_take: bool,
) -> Reconcile;

pub struct LegacyInstallerBackup { pub was_present: bool, pub previous: Option<u32> }
// LegacyInstallerBackup::from_values(was_present: Option<u32>, previous: Option<u32>) -> Result<Option<Self>, String>

pub struct LegacyPreferencesMirror { pub active: bool, pub was_present: bool, pub previous: Option<u32> }
// LegacyPreferencesMirror::from_fields(active, was_present, previous, written, origin) -> Option<Self>

pub struct Migration { pub record: Option<Record>, pub conflict: bool }
pub fn migrate_record(
    existing: Option<&Record>,
    installer: Option<LegacyInstallerBackup>,
    mirror: Option<LegacyPreferencesMirror>,
) -> Migration;
```

Las variantes internas `*_at(root, subkey, ...)` permiten a las pruebas usar una clave temporal;
la API pública siempre usa `HKEY_CURRENT_USER` y nunca `HKEY_LOCAL_MACHINE`.

## Decisiones

1. **`Record::origin` es `Option<Origin>`** (el diseño lo dibuja como `Origin`). Un `Origin`
   desconocido no rompe la lectura: se conserva como `None`, igual que F1 hizo con
   `printscreen_origin`. Es un campo informativo y nunca decide la restauración. `write_record`
   borra el valor cuando es `None`.
2. **`last_change` reutiliza `preferences::PrintScreenChange`** (solo `applied`/`reverted`). Los
   códigos `mismatch`/`unreadable` que el desinstalador pueda escribir se leen como `None`
   (informativos, no corrompen el registro). Si la app necesita mostrarlos, habría que ampliar el
   enum en `preferences.rs` o crear uno propio del registro.
3. **`Schema` estricto:** clave inexistente o vacía → `Ok(None)`; datos sin `Schema` → `Err`;
   `Schema != 1` → `Err` con el número leído (no se interpreta un esquema futuro).
4. **`WasPresent=1` sin `PreviousValue` → `Err`** (no se adivina). `WasPresent` ausente se
   interpreta como 0; con `WasPresent=0` se ignora un `PreviousValue` suelto (documentado).
5. **`WrittenValue` ausente = 0** y **`Active` ausente = 0**, como pide el encargo.
6. **`changed_at`**: se lee un DWORD a `u64`; al escribir se satura a `u32::MAX` si no cabe
   (documentado en el código).
7. **`plan`** aplica esta precedencia: error de lectura primero; con registro activo y atajo
   Impr Pant, `actual == written` → `AlreadyOwned` (aunque la política bloquee: no hay nada que
   tomar), política bloqueante → `Blocked`, resto → `WarnMismatch`; con otro atajo,
   `actual == previous` → `ClearRecord`, `actual == written` → `Release`, resto →
   `WarnMismatch`; sin registro, valor 0 → `Nothing`, política bloqueante → `Blocked`,
   `allow_take` → `Take`, y si no → `Nothing`. Un registro inactivo no participa (es histórico) y
   `Policy::Unavailable` no bloquea (no se puede afirmar el bloqueo; el llamador avisa).
8. **Migración (§5.6):** un registro existente (aunque inactivo) bloquea la migración. Con
   instalador y espejo activos gana el instalador (el más antiguo); si los previos difieren se
   marca `Migration::conflict`. El registro migrado queda `active=1`, `written=0`,
   `origin=legacy-installer`/`legacy-preferences`, sin fecha ni última acción.
9. **`clear_record`** borra valores y clave (`RegDeleteTreeW` + `RegDeleteKeyW`); que no exista es
   éxito (idempotente).
10. **`dead_code`:** mientras F3 no conecte la API, los elementos nuevos llevan
    `cfg_attr(not(test), expect(dead_code, reason = ...))`, como el resto del módulo. En la
    compilación de pruebas el contrato público se referencia en una prueba de firmas (sin tocar el
    registro).

## Pruebas

22 pruebas nuevas en `mod tests` (el módulo pasa de 28 a **50**):

- Registro: roundtrip completo (activo/inactivo, previo presente/ausente, origen, fecha, última
  acción), limpieza idempotente, clave vacía = sin registro, `Schema` ausente o futuro, rechazo de
  `WasPresent=1` sin previo, valores por defecto de `WrittenValue`/`Active`, origen desconocido
  tolerado (texto y tipo inesperado), códigos de origen estables, saturación de `changed_at`.
- Migración: normalización/rechazo del instalador, espejo inactivo o incoherente descartado, solo
  instalador, solo espejo, ambos coincidentes, ambos distintos (conflicto), registro existente
  (aunque inactivo) intacto, sin datos legacy.
- `plan`: las 11 filas de §2.6 más `allow_take=false`, política bloqueante, política ilegible y
  registro inactivo.
- `ownership`: `None`, `Owned`, `Mismatch`, `Unreadable` y registro inactivo.

Todas usan `TempKey` (`HKCU\Software\Capturador-Test\<pid>-<nanos>-<contador>`): nunca el HKCU real.

## Verificación (cifras exactas)

| Comando | Resultado |
|---|---|
| `rustfmt --edition 2024 src/printscreen.rs` | OK |
| `cargo fmt --all -- --check` | OK (sin diferencias) |
| `cargo test --locked` | **850 passed, 0 failed, 3 ignored** (853 ejecutadas) |
| `cargo test --locked printscreen::` | **50 passed, 0 failed** (803 filtradas) |
| `cargo check --locked` | OK, **0 errores y 0 avisos** |
| `cargo check --locked --tests` | OK, **0 errores y 0 avisos** |

Las 3 ignoradas son las sondas opt-in preexistentes (`reg01_t7...`, `memory_probe_4k_dib`,
`manual_registry_roundtrip`).

## Pendientes (F3/F5)

- F3: conectar `plan`/`read_record`/`write_record`/`clear_record` al arranque y a Ajustes,
  sustituir la escritura silenciosa de `run.rs`, sincronizar el espejo y leer la clave antigua del
  instalador antes de llamar a `migrate_record`.
- F5: que el instalador/desinstalador Inno escriba y valide el mismo registro (`Schema`, `Active`,
  `WasPresent`, `PreviousValue`, `WrittenValue`, `Origin`, `ChangedAt`, `LastChange`).
- Validación manual en el HKCU real (nunca en pruebas automatizadas): tomar, restaurar, desajuste
  y desinstalación.