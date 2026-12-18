# PERF-W-W1 · Coalescencia de finalizaciones y drenaje del escritor de preferencias

- **Fecha:** 2026-12-12 · **Alcance:** escritor de preferencias en
  `src/ui/settings_bridge.rs` y persistencia en `src/preferences/store.rs`
  (este último sin cambios: se comprobó que ya cumple).
- **Contexto:** [PERF-A5](PERF-A5-workers.md) A5-03 y [PERF-R1](PERF-R1-graft.md)
  (agrupar finalizaciones por fotograma; drenar al salir).
- **Método:** cambio de código + pruebas. Se ejecutó `cargo check --locked
  --tests`, los 7 tests de `ui::settings_bridge` y los 23 de
  `preferences::store` en este equipo (Windows 11, toolchain stable del repo).
  No se midió el número de updates con la app real.
- **Líneas:** referidas al árbol de trabajo en el momento del informe.

## 1. Resumen

- Las **finalizaciones** dejan de pedir un `update` cada una: el escritor
  encola su trabajo de UI en un buzón y la UI lo drena entero en un solo aviso
  por turno. No se funde ningún aviso: todos se aplican, en orden.
- La **última escritura pendiente** ya no se pierde en la salida normal: se
  registra un gancho de `rune::fast_exit` que espera (con plazo) a que la cola
  llegue a disco. Rune termina el proceso sin destructores, así que el `Drop`
  del escritor nunca corría.
- Se mantiene la escritura fuera del hilo de UI y la semántica de errores:
  cada finalización sigue haciendo su reversión/aviso cuando toca.

## 2. Cambios

### 2.1 Buzón de finalizaciones (coalescencia de updates)

- `src/ui/settings_bridge.rs:298` `Mailbox<T>`: cola `Mutex<VecDeque<Box<dyn
  FnOnce(&mut T) + Send>>>` + `AtomicBool` `scheduled`.
  - `push` (`:313`) encola y devuelve `true` solo para la primera tarea de la
    ráfaga: las demás se consumen con ella.
  - `drain` (`:321`) libera la marca y ejecuta una foto de la cola, en orden.
    Lo que llegue durante el drenaje queda para el siguiente turno (el
    `push` ya lo habrá vuelto a programar); así una ráfaga no alarga el turno
    indefinidamente.
- `src/ui/settings_bridge.rs:339-340`: un buzón para el panel y otro para
  Ajustes.
- `src/ui/settings_bridge.rs:343-356`: `post_panel`/`post_settings` encolan y,
  solo si hace falta, llaman una vez a `AppHandle::update` con el drenaje.
- Finalizaciones reconectadas al buzón:
  - `src/ui/settings_bridge.rs:97` aviso de fallo de `save_preferences`.
  - `src/ui/settings_bridge.rs:699-712` éxito de `settings_save_completion`
    (antes: `settings.update` + `panel.update` por resultado).
  - `src/ui/settings_bridge.rs:741-755` error de la misma finalización.

**Por qué:** N cambios rápidos en Ajustes producían N finalizaciones y ~2N
updates (más los de `sync_hud`). El buzón reduce los updates a uno por turno
de UI sin descartar finalizaciones: la reversión, el aviso de error y el
`Accepted` de cada atajo se siguen aplicando.

### 2.2 Drenaje al cerrar

- `src/ui/settings_bridge.rs:148` `SaveQueue.active`: hay una escritura sacada
  de `pending` y aún sin terminar. El worker lo marca (`:264`) y lo limpia con
  `notify_all` al acabar la E/S (`:279`).
- `src/ui/settings_bridge.rs:212-227` `PreferencesWriter::flush(timeout)`:
  espera a `pending` vacío **y** `active == false`; devuelve `false` si se
  agota el plazo y nunca detiene al escritor.
- `submit` usa `notify_all` en vez de `notify_one`: con un `flush` esperando,
  despertar solo a uno podía dejar al worker dormido con trabajo pendiente.
- `src/ui/settings_bridge.rs:230-245` `Drop`: cierra el canal
  (`stopping = true`), despierta y hace `join`; el worker vacía la cola antes
  de terminar. Ahora tolera el mutex envenenado (antes, si estaba envenenado,
  no marcaba `stopping` y el `join` podía colgar).
- `src/ui/settings_bridge.rs:360-390`: `WRITER` sale a nivel de módulo,
  `EXIT_FLUSH_TIMEOUT` (2 s), `flush_preferences_at_exit` y registro con
  `rune::fast_exit(...)` al inicializar el escritor (`:379`).

**Por qué:** el escritor vive en un `OnceLock`, que nunca se suelta, y la salida
normal de Rune es *fast exit*: termina el proceso sin destructores. El `Drop`
(que ya drenaba) no corría en producción. `rune::fast_exit` es el último punto
público antes de `TerminateProcess`/`_exit` y está pensado para la escritura
final.

### 2.3 Persistencia

- `src/preferences/store.rs` **sin cambios**: `save` ya escribe temporal +
  `sync_all` + rename (`atomic_write`), así que el drenaje solo tenía que
  llevar la cola hasta esa función. `src/preferences/system.rs` tampoco se tocó.

## 3. Pruebas

Añadidas en `src/ui/settings_bridge.rs`:

| Prueba | Línea | Qué fija |
|---|---|---|
| `mailbox_coalesces_a_burst_into_one_drain` | `:903` | 3 avisos → 1 drenaje; solo el primero pide programarlo; todos se aplican en orden y tras drenar se vuelve a programar. |
| `mailbox_keeps_what_arrives_during_a_drain_for_the_next_one` | `:922` | lo encolado durante un drenaje no se pierde ni se ejecuta en el mismo turno. |
| `dropping_the_writer_drains_the_last_pending_write` | `:967` | con una escritura bloqueada en curso, `drop` no vuelve hasta escribir la última pendiente. |
| `flush_waits_for_the_write_in_flight_and_keeps_the_writer_usable` | `:1012` | `flush` espera a la escritura en curso, respeta el plazo y no deja al escritor parado. |

Resultados:

- `cargo test --locked --bin capturador ui::settings_bridge`: **7 passed, 0 failed**
  (incluye las 3 pruebas previas del escritor).
- `cargo test --locked --bin capturador preferences::store`: **23 passed, 0 failed**.
- `cargo check --locked --tests`: **OK**. Los únicos avisos de esa compilación
  son de `src/panel_thumbs.rs`, en edición por otro worker, no de estos cambios.

## 4. Riesgos

- La salida **sigue perdiendo** lo pendiente si el proceso no pasa por el
  *fast exit* de Rune: `TerminateProcess` externo, cierre forzado, pánico,
  error de arranque o una salida ordenada (`orderly_exit`, hoy no usada). Es el
  límite real documentado: sin un `flush` explícito antes de salir no hay otra
  forma de garantizarlo.
- `rune::fast_exit` guarda un único gancho en un `OnceLock`: si otro
  componente lo registra antes, el nuestro no corre. Hoy nadie más lo registra.
- El gancho corre en el hilo del bucle de eventos al salir y puede esperar hasta
  2 s si el disco no responde; el proceso se retrasaría ese plazo como máximo.
- La coalescencia retrasa los avisos al siguiente turno de UI. Ya estaban
  encolados de forma asíncrona, así que no cambia lo que el usuario puede ver
  antes del siguiente fotograma; un aviso pendiente se descarta si el proceso
  termina antes de drenarlo (no hay nada que mostrar entonces).
- El buzón es global y sin cota, como la cola de completions anterior; el
  volumen lo acota el número de acciones del usuario.

## 5. Pendiente

- Medir M6 (latencia de fsync en ráfaga y pérdida al salir) con la app real:
  este informe no trae cifras.
- Si en el futuro se usa una salida ordenada o se quiere drenar también en
  cierres no-`fast_exit`, llamar a `PreferencesWriter::flush` desde el `quit`
  del anfitrión (hoy `src/ui/panel.rs`, fuera de este encargo).
- Si otro worker registra su propio `fast_exit`, componer ambos ganchos en uno.
