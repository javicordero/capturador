# PS-AUTO-01 — Desactivar Recortes para Impr Pant al arrancar (una vez, reversible)

Fecha: 2026-12-09. Escritor único de `src/printscreen.rs`, `src/ui.rs` y
`docs/ajustes.md`. Sin release/instalador; las pruebas no escribieron el ajuste
real de Impr Pant ni preferencias del usuario (solo la clave temporal
`HKCU\Software\Capturador-Test` que ya usaban los tests existentes).

## Decisión implementada

Al arrancar la app real, una sola vez por ejecución y sin preguntar: si
`PrintScreenKeyForSnippingEnabled` no es `0` (vale `1`, otro número o no
existe) se escribe `0` con `disable_keeping_previous()`; si ya es `0` o la
lectura falla no se escribe nada. El valor previo exacto queda guardado para
que el botón de Ajustes lo revierta. Una reversión explícita se respeta hasta
la siguiente ejecución.

## Cambios (archivo:línea)

- `src/printscreen.rs:482-568`: puerta pura `StartupGate`
  (`pending`, `decision(read) -> StartupDecision::{Skip, Apply}`,
  `reverted`/`is_reverted`), `StartupOutcome::{Skipped, Applied(Previous),
  Failed}` y `apply_startup`/`apply_startup_at` (lee, decide y solo entonces
  captura el previo y escribe `0`).
- `src/printscreen.rs:9-18`: la documentación del módulo ya no dice «nunca
  aplica cambios al arrancar»; describe el arreglo único y reversible.
- `src/ui.rs:138-142`: `State.printscreen_startup:
  Arc<Mutex<StartupGate>>` (compartida con el worker).
- `src/ui.rs:1850-1898`: `enqueue_printscreen_startup` encola el trabajo
  en el hilo `capturador-printscreen-startup`.
- `src/ui.rs:1900-1972`: `finish_printscreen_startup` aterriza el resultado
  con `panel.update`.
- `src/ui.rs:2050-2058`: `revert_printscreen_setting` cierra la puerta
  (`gate.reverted()`) antes de revertir.
- `src/ui.rs:3621`: el panel lo encola en su `on_created`, junto a
  `refresh_printscreen`/`sync_hud`/`retry_shortcuts` (solo con ventana real;
  los estados headless no tienen `handle` y no tocan el registro; las
  ejecuciones de capturas/demo tampoco).
- `docs/ajustes.md`: guía actualizada (aviso general de cambio automático,
  tabla de ubicación, secciones «Impr Pant», «Usar con Impr Pant» y
  «Revertir Impr Pant / Último aviso»).

## Diseño

- `StartupGate` cierra en la **primera** decisión, se aplique o no: no se
  relee ni se reescribe en cada vuelta. Con `0` o error de lectura decide
  `Skip`; con `1`, otro valor o ausente decide `Apply`.
- El worker mantiene la puerta bloqueada durante la escritura, así una
  reversión del usuario espera y se aplica después; si el usuario revierte
  antes de que aterrice el resultado, `finish_printscreen_startup` rearma el
  respaldo con el previo capturado y usa la misma reversión verificada de
  Ajustes en vez de registrar el cambio.
- Al aplicar: `remember_printscreen_previous` + `save_preferences`,
  `refresh_printscreen`, `reregister_all_shortcuts` y, solo si el registro
  real quedó bien, `await_printscreen_delivery` (escucha de 15 s; el éxito de
  registro no se anuncia como entrega). `note_printscreen_delivery` confirma
  la entrega cuando la tecla dispara la captura.

## Pruebas

- `startup_gate_skips_zero_read_errors_and_second_decisions`: (a) `0` →
  Skip; (b) segunda llamada tras Apply → Skip; (d) error de lectura → Skip.
- `startup_gate_respects_an_explicit_reversion`: (c) `reverted()` → Skip
  aunque el valor sea `1`.
- `startup_cycle_writes_zero_and_keeps_the_exact_previous_value`: (e) `1` y
  ausente → `Applied(Value(1))`/`Applied(Missing)`, valor final `0`.
- `startup_cycle_does_not_rewrite_after_a_reversion` y
  `startup_cycle_skips_zero_and_unreadable_values_without_writing`: el ciclo
  real sobre `TempKey` no reescribe tras revertir, y con `0` o un valor no
  DWORD no escribe nada.
- `ui.rs`: `the_startup_printscreen_fix_is_not_enqueued_headless` y
  `an_explicit_revert_closes_the_startup_gate` (sin registro real: la
  reversión sin respaldo solo cierra la puerta).

## Verificación

- `cargo check --locked --tests`: OK.
- `cargo test --locked`: **754 passed, 7 failed, 3 ignored** en la última
  ejecución (una anterior dio 749/12/3). Los fallos son todos de
  `settings_view` (filas y textos de Ajustes que otra tarea está
  reestructurando en paralelo; cambian entre ejecuciones:
  `printscreen_section_is_one_row_with_the_four_short_states_and_one_button`,
  `printscreen_confirmation_is_armed_then_confirmed_and_restore_needs_previous`,
  `model_reflects_preferences_and_runtime_status`, etc.). No se tocaron esos
  archivos en esta tarea y ninguno de esos tests depende de este cambio.
- Filtradas: `cargo test --locked startup` → 12 passed, 1 ignored (la prueba
  manual existente que exige `CAPUTURADOR_ALLOW_REGISTRY_TEST=1`).
- `cargo build --locked`: OK.

## Pendiente manual

- La entrega real de la tecla solo la confirma el usuario pulsando Impr Pant
  cuando la app la pide (si no llega en 15 s, el aviso dice «NO verificada»).
- Windows puede exigir cerrar sesión y volver a entrar; no se promete que la
  tecla funcione sin esa sesión nueva.
