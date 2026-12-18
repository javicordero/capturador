# F3-TAKE · Tomar/liberar Impr Pant y arranque conciliador

**Proyecto:** Capturador (Windows, Rust, GUI Rune) · **Fecha:** 2026-12-11
**Estado:** implementado en el working tree, **sin commit** (prohibido por el encargo).
**Diseño de referencia:** `docs/swarm/reports/impr-pant-design.md` §4 y §5.6.

## Resumen

El arranque ya **no toma Impr Pant**: solo mantiene o libera el cambio que
Capturador ya posee, rehidrata el espejo desde el registro canónico y migra el
respaldo antiguo. La toma queda reservada a acciones explícitas (el botón de
Ajustes, la tarea del instalador y el cambio de atajo a Impr Pant desde Ajustes).
La restauración compara siempre antes de escribir.

## Archivos

| Archivo | Cambio |
|---|---|
| `src/printscreen.rs` | Integración F3 sobre la API de F2: trait `Backend`, `WindowsBackend`, `take`, `release`, `reconcile` y sus resultados. Se retiró el arranque automático (`StartupGate`, `StartupDecision`, `StartupOutcome`, `apply_startup`). Doble `FakeBackend` y 24 pruebas nuevas. |
| `src/ui/printscreen_setting.rs` | Reconciliación de arranque, toma explícita, liberación condicional, transacción del atajo de captura, espejo y avisos. |
| `src/ui/run.rs` | `on_created` llama a `reconcile_printscreen_startup` en lugar de `enqueue_printscreen_startup`. |
| `src/ui/shortcuts.rs` | Alternativa persistida + reserva: `RESERVE_CAPTURE`, `capture_fallback_candidates`, `first_registrable`, `same_chord`; `alternate_capture_wanted` con el estado del registro; `LiveHotkeys` guarda el chord alternativo real. |
| `src/ui.rs` | `printscreen_startup: Arc<Mutex<StartupGate>>` → `printscreen_reconciled: bool`. |
| `src/ui/settings_bridge.rs` | Al cambiar el campo de atajo «Capturar», el panel completa la transacción de Impr Pant. |
| `src/ui/tests.rs` | Pruebas viejas del arranque automático sustituidas; nuevas pruebas de alternativa/reserva y del espejo. |

No se tocaron `src/settings.rs`, `src/settings_view.rs` ni `src/settings_texts.rs`
(son de F4). `src/hotkeys.rs` y `src/hotkey_host.rs` no necesitaron cambios: el
plan atómico y el host de hilo ya existían.

## Contratos nuevos

### `src/printscreen.rs`

```rust
pub trait Backend {
    fn policy(&self) -> Policy;
    fn current(&self) -> Result<Option<u32>, String>;
    fn read_record(&self) -> Result<Option<Record>, String>;
    fn write_record(&mut self, record: &Record) -> Result<(), String>;
    fn clear_record(&mut self) -> Result<(), String>;
    fn write_current(&mut self, value: u32) -> Result<(), String>;
    fn restore_current(&mut self, previous: Previous) -> Result<(), String>;
    fn read_legacy_installer(&self) -> Result<Option<LegacyInstallerBackup>, String>;
    fn clear_legacy_installer(&mut self) -> Result<(), String>;
    fn now(&self) -> Option<u64>; // por defecto, reloj del sistema
}

pub struct WindowsBackend; // HKCU real, sin administrador

pub fn take<B: Backend + ?Sized>(backend: &mut B, origin: Origin) -> TakeOutcome;
pub fn release<B: Backend + ?Sized>(
    backend: &mut B,
    mirror: Option<LegacyPreferencesMirror>,
) -> ReleaseOutcome;
pub fn reconcile<B: Backend + ?Sized>(
    backend: &mut B,
    capture_uses_printscreen: bool,
    mirror: Option<LegacyPreferencesMirror>,
) -> ReconcileReport;

pub enum TakeOutcome {
    Blocked,
    Unreadable(String),
    AlreadyOwned(Record),
    NothingToClaim,
    RecordFailed(String),
    WriteFailed { error: String, record_cleared: Result<(), String>, record: Record },
    Unverified { record: Record, error: String },
    NotOwned { record: Record, current: Option<u32>, deactivated: Result<(), String> },
    Taken { record: Record },
}

pub enum ReleaseOutcome {
    NoRecord,
    Unreadable(String),
    Mismatch { current: Option<u32>, written: u32, previous: Previous },
    RestoreFailed(String),
    Unverified { previous: Previous, error: String },
    Restored(Previous),
    AlreadyRestored(Previous),
    ClearFailed { previous: Previous, error: String },
}

pub enum ReconcileAction {
    Nothing,
    Kept,
    Released(ReleaseOutcome),
    Mismatch { current: Option<u32>, written: u32 },
    Blocked,
    Unreadable(String),
}

pub struct ReconcileReport {
    pub action: ReconcileAction,
    pub record: Option<Record>,
    pub migrated: bool,
    pub conflict: bool,
}
```

### `src/ui/shortcuts.rs`

```rust
pub(super) const RESERVE_CAPTURE: &str = printscreen::ALTERNATE_SHORTCUT; // Ctrl+Alt+X

pub(super) fn alternate_capture_wanted(
    needs_fix: bool,
    policy_blocked: bool,
    capture_registered: bool,
    capture: &str,
) -> bool;

pub(super) fn capture_fallback_candidates(
    preferences: &Preferences,
    capture: &str,
) -> Vec<String>; // [capture_fallback, Ctrl+Alt+X], sin repetidos ni la captura

pub(super) fn first_registrable(
    candidates: &[String],
    try_register: impl FnMut(&str) -> Result<(), String>,
) -> (Option<String>, Vec<(String, String)>);

pub(super) fn same_chord(first: &str, second: &str) -> bool;
```

`State::alternate_capture()` pasa de `Option<&'static str>` a
`Option<String>`: devuelve el chord que de verdad quedó registrado.

## Decisiones de implementación

1. **El arranque nunca toma.** `reconcile` no escribe 0 en ningún camino. Sin
   registro no hace nada aunque el atajo sea Impr Pant; con registro activo y
   `actual == written` lo mantiene (`Kept`) o lo libera si el atajo ya no es
   Impr Pant; con `actual != written` avisa (`Mismatch`) sin escribir. La
   política bloqueante solo se anuncia cuando no hay registro y el atajo es
   Impr Pant; con registro propio y atajo cambiado se libera igualmente.
2. **Una sola regla de propiedad.** `release` restaura únicamente si el valor
   actual sigue siendo `WrittenValue`; si ya es el previo limpia sin escribir;
   si difiere o no se puede leer no toca nada. Tras escribir relee y solo
   entonces limpia el registro. Un fallo de relectura conserva el registro.
3. **Migración antes de decidir.** `prepare_record` lee la clave antigua
   `HKCU\\Software\\Capturador\\Installer` y el espejo legacy, aplica
   `migrate_record` solo si no hay registro (aunque esté inactivo) y borra la
   clave antigua tras escribir. Si el instalador y el espejo discrepan, gana el
   del instalador y se informa del conflicto.
4. **Registro canónico, espejo derivado.** `mirror_record` copia el registro a
   `preferences.json` (activo o inactivo) y devuelve si cambió; la UI solo
   guarda cuando cambia. Un registro inactivo deja el espejo inactivo.
5. **Orden de la toma:** registro → escribir 0 → releer → espejo. Si falla la
   escritura de 0 se intenta limpiar el registro; si falla la relectura se
   conserva; si la relectura da otro valor el registro se marca inactivo.
6. **Transacción del atajo:** tras re-registrar de forma atómica un cambio del
   campo «Capturar», si el nuevo atajo es Impr Pant se toma; un fallo de toma
   revierte el atajo y lo vuelve a registrar. Si no es Impr Pant se libera; un
   fallo de liberación **no** revierte el atajo, solo se avisa y se conserva el
   registro para reintentar.
7. **Alternativa persistida:** mientras el atajo es Impr Pant y la tecla no
   está disponible (valor de Windows distinto de 0, política bloqueante o
   registro propio rechazado) se registra `hotkeys.capture_fallback`
   (defecto `Ctrl+Alt+C`); si falla se prueba `Ctrl+Alt+X` y el aviso dice cuál
   quedó. La reserva `Ctrl+Alt+X` sigue siendo el último recurso.
8. **La entrega no se presume:** la comprobación de 15 s se arma solo tras una
   toma explícita cuyo valor quedó disponible y el atajo se re-registró; el
   arranque nunca la arma.

## Pruebas

- **Línea base antes de F3:** 850 passed, 0 failed, 3 ignored (853 ejecutadas).
- **Tras F3:** **874 passed, 0 failed, 3 ignored** (877 ejecutadas). Las 3
  ignoradas son las sondas opt-in de siempre (`reg01_t7...`,
  `memory_probe_4k_dib`, `manual_registry_roundtrip`).
- **Dobles:** `FakeBackend` en `src/printscreen.rs` (memoria; nunca HKCU real)
  cubre: arranque que no toma (valor 1 y ausente), arranque que mantiene,
  arranque que libera, desajuste que no pisa, bloqueo de política, liberación
  con política bloqueante y atajo cambiado, registro inactivo devuelto al
  espejo, toma con respaldo exacto y orden registro-antes-de-escritura, toma de
  valor ausente, toma bloqueada sin escribir, valor 0 sin registro no se
  reclama, relectura fallida conserva el registro, relectura ajena desactiva el
  registro, fallo de escritura limpia el registro recién creado, liberación solo
  con coincidencia, `actual == previous` limpia sin escribir, valor ajeno no se
  toca, error de lectura no se toca, relectura de restauración fallida conserva
  el registro, migración del espejo antes de comparar, migración del instalador,
  migración del espejo legacy y conflicto instalador/espejo.
- **UI:** alternativa solo cuando hace falta (incluido registro propio fallido),
  política bloqueante conserva la alternativa, candidatos `Ctrl+Alt+C` →
  reserva `Ctrl+Alt+X`, reserva usada cuando la preferida está ocupada, fallo
  de ambas se informa, aviso de reconciliación honesto, espejo rehidratado desde
  el registro, solo una toma fallida revierte el atajo y el arranque headless no
  se lanza. Las pruebas se leen también por fuente (`ui_source`).

## Verificación

- `cargo fmt --all -- --check`: **limpio**.
- `cargo test --locked`: **874 passed, 0 failed, 3 ignored**.
- `cargo check --locked`: **0 errores, 0 avisos**.
- `cargo check --locked --tests`: **0 errores, 0 avisos**.

## Pendientes para F4

1. **Tarjetas de Ajustes** «Atajo de captura» e «Impr Pant en Windows»: filas,
   estados, textos y accesibilidad (§3.2/§3.3). Las acciones del anfitrión ya
   existen (`UseCapturadorForPrintScreen`, `RevertPrintScreen`,
   `UseAlternateCaptureShortcut`).
2. **Confirmación al elegir Impr Pant en el grabador**: hoy la transacción toma
   tras el cambio del atajo; F4 debe anteponer el aviso/confirmación de §3.2 y
   §4.4 (el diálogo de dos pulsaciones que ya existe en `settings.rs`).
3. **Editor de la alternativa** (`hotkeys.capture_fallback`): no hay fila en
   Ajustes todavía; al cambiarla, re-registrar la alternativa activa de forma
   atómica y revertir si falla.
4. **Interruptor «Usar Impr Pant»** derivado de `hotkeys.capture` (ON =
   `Impr Pant`, OFF = alternativa) y el aviso de AltGr.
5. **Estado del respaldo en la tarjeta**: mostrar `Record`/`ReconcileReport`
   (valor previo, origen, desajuste, bloqueo). `Ownership` y `plan` siguen
   disponibles como contrato puro para esa vista.
6. **Revisión manual en Windows real:** toma con confirmación, cambio de atajo y
   reversión, alternativa `Ctrl+Alt+C`/`Ctrl+Alt+X`, política bloqueante en VM,
   entrega física y cierre de sesión. La suite no simula entrada ni toca el HKCU
   real.
