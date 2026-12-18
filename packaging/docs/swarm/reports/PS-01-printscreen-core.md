# PS-01 — Núcleo de `printscreen.rs` (detección en caliente, fallback y verificación)

Fecha: 2026-12-08. Worker: PS-01. Archivo editado: **solo `src/printscreen.rs`**
(no se tocaron `main.rs`, `ui.rs`, `view.rs`, `settings.rs`, `panel_view.rs`,
`preferences.rs`, `Cargo.toml` ni `printscreen_setup.rs`).

## 1. API pública exacta (firmas)

Preexistente y sin cambios de firma: `SnippingState`, `classify`, `Policy`,
`classify_policy`, `state()`, `policy()`, `previous()`, `disable()`, `restore()`,
`Previous`, `SnippingState::{needs_fix,label}`.

```rust
use std::time::{Duration, Instant};

pub const ALTERNATE_SHORTCUT: &str = "Ctrl+Alt+X";
pub const CACHE_INTERVAL: Duration = Duration::from_secs(5);
pub const RESTART_NOTE: &str = "Windows puede pedir cerrar sesión y volver a entrar (o reiniciar) para aplicar el cambio; además, Capturador solo registra Impr Pant al abrir su ventana, así que reinícialo después.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detection {
    pub state: SnippingState,
    pub policy: Policy,
    pub needs_fix: bool,   // state.needs_fix()
    pub blocked: bool,     // matches!(policy, Policy::Blocked)
}
impl Detection {
    pub fn new(state: SnippingState, policy: Policy) -> Self;
    pub fn actionable(&self) -> bool;            // needs_fix && !blocked
    pub fn fallback(&self) -> Option<&'static str>; // Some(fallback_advice()) si blocked
    pub fn label(&self) -> String;               // bloqueo manda, salvo Unavailable
}
pub fn detect() -> Detection;                    // una sola instantánea (2 lecturas)

pub fn should_read(last_at: Option<Instant>, now: Instant, interval: Duration) -> bool;

#[derive(Debug)]
pub struct Cache { /* interval, last_at, last */ }
impl Default for Cache { fn default() -> Self; }  // CACHE_INTERVAL
impl Cache {
    pub fn new(interval: Duration) -> Self;      // Duration::ZERO = lee siempre
    pub fn interval(&self) -> Duration;
    pub fn cached(&self) -> Option<&Detection>;  // aunque esté caducada
    pub fn age(&self, now: Instant) -> Option<Duration>;
    pub fn is_stale(&self, now: Instant) -> bool;
    pub fn poll(&mut self) -> &Detection;        // lee solo si caducó
    pub fn poll_with<F: FnOnce() -> Detection>(&mut self, now: Instant, read: F) -> &Detection;
    pub fn refresh(&mut self) -> &Detection;     // lee siempre
    pub fn refresh_with<F: FnOnce() -> Detection>(&mut self, now: Instant, read: F) -> &Detection;
    pub fn invalidate(&mut self);                // fuerza relectura en el próximo poll
}

pub fn fallback_advice() -> &'static str;         // texto de política bloqueada
pub fn applied_notice() -> String;                // éxito + RESTART_NOTE
pub fn restart_note() -> &'static str;            // RESTART_NOTE

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verification { Applied, NotApplied(SnippingState), Unreadable(String) }
impl Verification {
    pub fn is_applied(&self) -> bool;
    pub fn message(&self) -> String;              // incluye requisito de reinicio
}
pub fn read_user_raw() -> Result<Option<u32>, String>;  // solo lectura
pub fn verify_disabled(read_back: Result<Option<u32>, String>) -> Verification; // pura
pub fn verify_after_disable() -> Verification;           // lee el registro, no escribe
pub fn verify_state(state: &SnippingState) -> Verification; // pura
```

Detalles de comportamiento:

- `detect()` hace exactamente dos lecturas (HKCU ajuste + HKLM directiva);
  nunca escribe, no pide elevación, no lanza hilos ni temporizadores.
- `Cache::poll()` es la vía barata desde el hilo de UI: dentro de `interval`
  no toca el registro y devuelve la última `Detection`. `invalidate()` se
  llama tras escribir y el siguiente `poll` relee sin esperar los 5 s.
- `poll_with`/`refresh_with` inyectan reloj y lectura: toda la lógica de
  caducidad se prueba sin registro real.
- `fallback_advice()` nombra `Ctrl+Alt+X` y dice explícitamente que **no hay
  garantía** de que funcione (puede chocar con otra app o con la directiva).
- `RESTART_NOTE` documenta el doble requisito: sesión nueva de Windows y
  reinicio de Capturador (los atajos se registran al crear la ventana).
- Los ítems nuevos llevan `#[allow(dead_code)]` con comentario de hook público,
  igual que `capture.rs`, para no añadir ruido hasta que el hub los cablee.

## 2. Qué debe cablear el hub

### `ui.rs`

1. Añadir a `State` un `printscreen: printscreen::Cache` (o `printscreen_cache`),
   inicializado con `Default`.
2. `refresh_printscreen()`: `let d = self.printscreen_cache.refresh().clone();`
   y volcar `d.state`, `d.policy`, `d.needs_fix`, `d.blocked` en los campos
   existentes (`printscreen`, `printscreen_policy`). Alternativa mínima:
   `self.printscreen = Some(printscreen::detect().state)`.
3. Sondeo en caliente: en el tick de UI, `let d = cache.poll().clone();` y
   actualizar solo si cambió. Coste real: 2 `RegOpenKeyExW` cada 5 s como
   máximo; dentro del intervalo es comparación de `Instant`.
4. `printscreen_needs_fix()` → `d.needs_fix`; `printscreen_policy_blocked()` →
   `d.blocked`; el botón «Usar Capturador…» debería usar `d.actionable()` para
   no ofrecer un cambio inútil cuando la directiva está en 0.
5. Rama `Policy::Blocked` de `use_capturador_for_printscreen()`: sustituir el
   texto en línea por `printscreen::fallback_advice()`, y llamar a
   `settings.set_printscreen_policy_blocked(true)` (ya existe en `settings.rs`).
6. Tras `printscreen::disable()` correcto:
   `self.printscreen_cache.refresh(); match printscreen::verify_after_disable() {
   Verification::Applied => notice = printscreen::applied_notice(),
   other => notice = other.message() }`; si no es `Applied`, no marcar el
   respaldo como aplicado. Tras `restore()`: `cache.invalidate()`.

### `settings.rs`

- Ya delega `alternate_shortcut_advice()` → `printscreen::fallback_advice()`
  (trabajo de otro worker): no hay que cambiar nada. Si se muestra el estado,
  usar `Detection::label()` y `Detection::fallback()` en lugar de textos
  duplicados; `applied_notice()`/`Verification::message()` ya traen el aviso
  de cierre de sesión.

### `panel_view.rs`

- Opcional: si el panel muestra un aviso de Impr Pant, usar `Detection::label()`
  y, con `blocked`, `fallback()`. No requiere estado nuevo: puede recibir el
  `String` ya calculado por `ui.rs`, como el resto del panel.

### `main.rs`

- Nada: `mod printscreen;` ya está registrado con `#[allow(unsafe_code)]`.

## 3. Pruebas añadidas (11 nuevas; 14 en el módulo)

1. `detection_derives_actionable_and_blocked_without_io`
2. `detection_keeps_read_errors_visible_when_the_policy_blocks`
3. `unknown_policy_does_not_block_the_offer`
4. `should_read_only_after_the_interval` (incluye reloj que retrocede y `ZERO`)
5. `cache_reads_once_per_interval_and_tracks_its_age` (contador de lecturas inyectado)
6. `invalidate_and_refresh_force_a_fresh_read`
7. `zero_read_back_confirms_the_write_and_anything_else_does_not`
8. `verification_accepts_only_a_disabled_state`
9. `verification_messages_state_the_outcome_and_the_restart`
10. `fallback_advice_offers_the_alternate_shortcut_without_promising_it`
11. `restart_note_demands_a_new_session_and_a_new_instance`

Más las 3 preexistentes. Ninguna prueba lee ni escribe el registro: la
clasificación, la caché y la verificación reciben valores y relojes inyectados.

## 4. Comandos y resultado real

`cargo` no está en el PATH de la sesión; se invocó
`C:\Users\Usuario\.cargo\bin\cargo.exe`. En PowerShell `cargo check` devuelve
código 1 porque los warnings van a stderr; el resultado real es `Finished`.

| Comando | Resultado |
|---|---|
| `cargo check --locked` | `Finished dev profile`, sin errores; ningún warning nuevo de `printscreen.rs` (solo el preexistente `unused variable: other` de `classify`, línea 108) |
| `cargo test --locked printscreen::tests` | **14 pasadas, 0 fallidas** |
| `cargo test --locked printscreen` | **32 pasadas, 0 fallidas** (incluye pruebas de `preferences`, `settings` y `ui` que casan con el filtro) |
| `cargo test --locked` (suite completa) | **465 pruebas: 463 pasadas, 0 fallidas, 2 ignoradas** |
| `rustfmt --edition 2024 --check src/printscreen.rs` | solo señala el reajuste de un `use` preexistente (líneas 23-27), no tocado; todo el código nuevo está limpio |

## 5. Bloqueos y decisiones pendientes

1. **`cargo test --locked printscreen --lib` no es ejecutable**: el paquete es
   solo binario (`error: no library targets found in package capturador`).
   Se sustituyó por `cargo test --locked printscreen` y
   `cargo test --locked printscreen::tests`.
2. **El baseline 404/429 del encargo está desfasado**: antes de este worker el
   árbol ya tenía ~421 pruebas (otros workers añadieron durante la sesión; el
   recuento subió de 432 a 465 mientras se verificaba). No hay pérdida: 0
   fallos en la suite completa medida y 11 pruebas más en este módulo.
3. **Fallo transitorio ajeno**: con `settings.rs` a medio editar por otro worker
   fallaron 2 pruebas de `settings` (una esperaba «no hay garantía»). No se
   tocó ese archivo; `fallback_advice()` ya incluye esa frase y la suite quedó
   verde. Si otro worker vuelve a cambiar el texto esperado, el contrato es
   `settings::alternate_shortcut_advice() == printscreen::fallback_advice()`.
4. **Sin verificación física**: nada de esto demuestra que Impr Pant entregue la
   tecla tras escribir 0. Sigue pendiente la prueba manual de
   `docs/pruebas.md` (pasos 3-5) y el cierre de sesión real.
5. **Cableado pendiente (hub)**: `ui.rs` sigue llamando a `state()`/`policy()`
   sueltos; `Cache` y `Detection` están listos pero sin usar hasta que el hub
   integre. `Capture` de arranque no cambia: `Cache` solo lee cuando el hub
   pregunta, y `ui.rs` decide cuándo.
6. **Formato**: no se aplicó `rustfmt` al bloque `use` preexistente para no
   mezclar churn ajeno; no hay CI de formato en el repo.
