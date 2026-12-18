# PS-DISPATCH-01 — Despacho de Impr Pant dentro de la app

Fecha: 2026-12-09. Propietario único de `src/ui.rs` y `src/hotkey_host.rs`.
No se tocó el registro de Windows ni las preferencias del usuario.

## Evidencia real (instancia viva del usuario)

Proceso `capturador` PID 37616, arrancado a las 16:58:22 con
`target\debug\capturador.exe` (mtime 16:02:31). Lectura **solo de lectura** con
UI Automation y sondas Win32 temporales:

- UIA del panel (`hwnd 0x12D09CE`): `panel-status` = **«Capturando.»**
  (`panel.busy`), `panel-capture` = «Capturar» **deshabilitado**, igual que
  Recopiar/Guardar/Fijar/Historial/Sesión/Limpiar; Ajustes y Ocultar siguen
  habilitados. El lote muestra **0 capturas**. Es decir: `busy = true` y
  `capturing = true` desde hace minutos.
- Hilos del proceso (nombres leídos con `GetThreadDescription`):
  **`hotkey-host` vivo** (tid 26836) y **ningún `capturador-capture`**. Todos los
  hilos son de 16:58:22 salvo los que crea UIA al conectar.
- Sonda `RegisterHotKey(NULL, id, MOD_NOREPEAT, VK)` liberada al instante:
  `Impr Pant` **HELD** (1409), `Ctrl+Impr Pant` **HELD**, `F13` **FREE**
  (control). El host de Impr Pant conserva la tecla.
- Ventanas del proceso: panel (oculto), `RuneSession` (oculta), `RuneTray`,
  event target de winit e IME. **No hay ventana del overlay**
  (`CapturadorSelectRegion_*`) ni ventana del aviso.
- `%TEMP%\capturador-capturas`: ningún PNG nuevo del arranque; el último es de
  las 02:04.

## Veredicto de la evidencia

1. El registro y la entrega funcionan: `hotkey-host` vive y la tecla está
   reclamada por el proceso (coincide con el `CAPTURADOR_DIAG_HOTKEY` del
   usuario: 5 `WM_HOTKEY`).
2. El despacho llegó a `start_capture` **al menos una vez**: solo esa función
   pone `busy=true` + `capturing=true` + el mensaje de captura. El panel quedó
   así, en «Capturando.».
3. El worker terminó (no queda hilo) pero su actualización de fin
   (`busy=false`) no se aplicó. La causa de esa pérdida está en el drenado de
   actualizaciones de Rune (no probada con depurador: no hay cdb/windbg en el
   equipo). La consecuencia sí está medida: todas las pulsaciones posteriores
   mueren en la guarda `if self.busy { return; }` sin avisar.

## Cambios

### `src/hotkey_host.rs`

- `HostMessage`/`classify_message` (puro): única regla que convierte un `MSG`
  en disparo (`WM_HOTKEY` con `HOTKEY_ID`). El bucle real la usa.
- `test_support::triggerable_host` + `post`: hilo con cola real y **sin**
  `RegisterHotKey`; cuenta disparos con la misma clasificación.

### `src/ui.rs`

- `CaptureRun`/`CaptureLiveness`/`CaptureWorker`: señal de vida del worker con
  `ended_at` inyectable y guard que la marca al soltarse (también al
  desenrollar).
- `capture_generation`: una actualización tardía de una captura vieja ya no
  puede limpiar el `busy` de una nueva.
- `start_capture`: si `busy` lo puso una captura cuyo worker terminó hace más de
  `CAPTURE_STALE_GRACE` (750 ms) y su fin no llegó, se libera y se atiende la
  pulsación en vez de ignorarla para siempre. Si la captura sigue viva, se
  escribe `message.capture_in_progress` (antes: silencio).
- `capture_refusal` (puro): las guardas de `start_capture` en orden
  (`Busy` antes que `NoRuntime`).
- `shortcut_action_for`/`describe_shortcut_action` (puros): qué acción
  despacharía cada chord según los campos de atajos.
- `run_hotkey_diagnostic`: imprime la acción por preferencias **por defecto**
  (sin leer el archivo del usuario), las guardas de `start_capture` y, en cada
  `WM_HOTKEY`, «→ despacharía <acción>».

## Pruebas

- `hotkey_host`: `classification_triggers_only_for_our_hotkey_id` y
  `one_wm_hotkey_with_the_host_id_runs_the_handler_exactly_once` (un
  `WM_HOTKEY` propio dispara una vez; id ajeno y otra tecla, ninguna).
- `ui`: `capture_refusals_follow_the_order_of_start_capture`,
  `a_wedged_capture_is_released_by_the_next_trigger`,
  `a_capture_that_just_ended_is_not_recovered_yet`,
  `a_live_capture_or_another_busy_operation_still_blocks`,
  `default_printscreen_dispatches_the_replace_capture`.
- Verificación ejecutada antes del lote de aviso:
  `cargo check --locked --tests` OK; `cargo test --locked`
  **773 passed, 0 failed, 3 ignored**.
- `cargo build --locked` **no se pudo completar**: `capturador.exe` está en uso
  por la instancia del usuario (os error 5). No se reintentó ni se mató el
  proceso.

## Límites

- No se puede pulsar Impr Pant ni inyectar teclas: la prueba del disparo usa la
  costura `WM_HOTKEY` → host (hilo de prueba) y la de estado (`capture_run`).
- No se pudo arrancar una instancia instrumentada: el mutex de instancia única
  está tomado por la app del usuario y el `.exe` está bloqueado.
- Que la actualización de fin se pierda es un hecho medido; el porqué dentro de
  Rune no se pudo determinar sin depurador. La recuperación no lo oculta: el
  siguiente disparo funciona y queda anotado en `message` y stderr.
