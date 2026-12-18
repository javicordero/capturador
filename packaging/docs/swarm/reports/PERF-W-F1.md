# PERF-W-F1 · Avisos, HUD y sesión

- **Fecha:** 2026-12-12
- **Ámbito de escritura:** `src/ui/session.rs`, `src/ui/notices.rs`,
  `src/toast.rs` y los submódulos `src/toast/{clock,queue,layout,view,window}.rs`.
- **Reglas:** sin `unsafe`, sin dependencias nuevas y sin cambiar la API
  pública existente. No se hizo commit ni push.
- **Leído antes de trabajar:** `AGENTS.md`, `docs/lecciones-ecosistema.md` y
  los informes PERF-A3, PERF-A5, PERF-BASE-2 y PERF-R1-hex.
- **Árbol compartido:** otros workers editan a la vez; los números de línea de
  mis archivos son de este árbol y los de archivos ajenos pueden desplazarse.

## 1. Cambios

### 1.1 Aviso (`src/toast/`)

| Archivo:línea | Cambio | Por qué |
|---|---|---|
| `src/toast/clock.rs:111` | `poll` comprueba la pila vacía **antes** de consultar el puntero, avanzar el reloj o pedir geometría (antes se hacía después de `pointer_inside`). Con la pila vacía oculta la ventana solo si está visible o hay intención pendiente, olvida `last_poll_ms` y devuelve `false`. | A3 P3: con la pila vacía no hay plazo que seguir, ni monitores, ni ventana, ni cursor que consultar. Mantiene la semántica de FULL-13-01 (el ocio no se aplica de golpe al aviso siguiente). |
| `src/toast/clock.rs:138` y `:154` | `poll` guarda el número de tarjetas antes de `tick` y solo llama a `refresh_size` si cambió. | A3 P3: el tamaño de la pila solo cambia al retirarse una tarjeta; la opacidad del desvanecido (60 Hz × 220 ms) y la pausa por hover no lo mueven. Antes cada poll enumeraba monitores y consultaba ventana activa y cursor aunque nada hubiera cambiado. Un cambio de DPI/monitor llega por `on_geometry`/`show`, que sí reajustan. |
| `src/toast/queue.rs:102` | La evicción al llegar a `MAX_VISIBLE` usa un solo `drain(..overflow)` en vez de un `remove(0)` por tarjeta. | A3/A5: mismo resultado (cae la más antigua) con menos desplazamientos; `sync_thumbs` suelta después las miniaturas de las desalojadas (probado). |
| `src/toast/queue.rs:143` | Nuevo `language()` (aditivo) junto a `set_language`. | Permite comparar antes de actualizar la vista del aviso desde `session.rs`; `model.rs` (fuera de mis archivos) no lo tenía. |
| `src/toast/window.rs:71` | `show` coloca la ventana una sola vez: `refresh_size` ya re-ancla si el tamaño cambió; solo si no cambió se llama a `place`. | Antes, con cambio de tamaño, se hacían dos colocaciones (`refresh_size` + `place`); ahora la segunda solo cubre el caso de monitor activo distinto. |
| `src/toast/window.rs:106` | `hide_window` solo pide `window.hide()` si `window_visible` y solo vacía la caché si tiene miniaturas. | A3 P3/H3: el poll con la pila vacía llega aquí a menudo; no debe mandar un mensaje nativo de más. El vaciado de miniaturas al ocultar se conserva (A5-10). |
| `src/toast/window.rs:138` | `on_geometry` unifica el doble ajuste/colocación igual que `show` (reajuste y, solo si no colocó, una colocación). | A3 S3 (misma pauta en el aviso): un solo `SetWindowPos`/anclaje por evento de geometría. |
| `src/toast/window.rs:172` | `refresh_size` devuelve `bool` (`true` si aplicó tamaño y posición). Es `pub(super)`, no API pública. | Permite a `show`/`on_geometry` saber si ya se colocó y no repetirlo. |
| `src/toast/window.rs:248` | `target_display` solo llama a `cursor_position()` si el objetivo es `DisplayTarget::UnderPointer` (antes siempre). | A3 P3: `GetCursorPos` no hace falta cuando el monitor se resuelve por ventana activa o id nativo. |

No hizo falta tocar `layout.rs` ni `view.rs`: el layout ya es puro y la vista se
reconstruye solo con la ventana visible y sucia; los hallazgos F5 de A3 quedan
como pendientes de medición (≤4 tarjetas).

### 1.2 HUD y sesión (`src/ui/session.rs`)

| Archivo:línea | Cambio | Por qué |
|---|---|---|
| `src/ui/session.rs:9` y `:22` | Memo por hilo del último esquema nativo enviado (`thread_local` + `Cell`) y `scheme_needs_update`. | A3 S1: `sync_hud` reenviaba `set_color_scheme` a hasta 5 ventanas en cada captura o cambio de ajustes aunque el tema no cambiara. Las ventanas nuevas ya aplican el esquema al crearse (`ui/run.rs`). Por hilo, cada prueba queda aislada. |
| `src/ui/session.rs:135` | El bucle de `set_color_scheme` solo se ejecuta si el esquema cambió. | Mismo motivo; se conserva el envío por ventana (nunca `AppHandle::set_color_scheme`). |
| `src/ui/session.rs:35` y `:156` | `apply_toast_theme_language` compara tema e idioma y devuelve si cambió; `sync_hud` usa `toast.update_if`. | A3 S1: `update` siempre repinta. Con `update_if` el aviso no se marca sucio si el tema y el idioma ya eran los mismos. |
| `src/ui/session.rs:82` y `:169` | `Hud::apply` aplica los cuatro campos (recuento, atajo, tema, idioma) y devuelve si cambió; `sync_hud` usa `hud.update_if`. | A3 S1: el HUD se repintaba en cada captura aunque el recuento y el resto no cambiaran. |
| `src/ui/session.rs:199` y `:241` | `toggle_session`/`finish` dejan un solo update del aviso: se quitó el `clear_toasts` + `sync_toast_session` previos y el aviso de sesión hace ambas cosas en su mismo update. | A5-09: eran 3 updates de la misma ventana por cambio de sesión; `push_message` ya sustituye todas las tarjetas. |

### 1.3 Avisos desde el panel (`src/ui/notices.rs`)

| Archivo:línea | Cambio | Por qué |
|---|---|---|
| `src/ui/notices.rs:54` y `:90` | `apply_session_notice` (puro) fija el modo de sesión y empuja el aviso de texto; `show_session_notice` lo ejecuta en un único update. | Coalescing del cambio de sesión y prueba sin `AppHandle`. |
| `src/ui/notices.rs:98` | `clear_toasts` usa `update_if` y devuelve si alguna tarjeta se descartó. | Sin tarjetas no hay nada que cambiar ni que repintar. |

## 2. Pruebas

Nuevas:

- `src/toast/clock.rs:207` `an_empty_stack_poll_does_nothing_and_keeps_no_clock_base`:
  poll vacío no toca reloj ni base; el aviso siguiente conserva sus 4,5 s.
- `src/toast/queue.rs:342` `the_language_is_readable_after_setting_it`.
- `src/toast/queue.rs` (existente, ampliada): la tarjeta desalojada suelta su
  miniatura.
- `src/ui/session.rs:354` `the_native_scheme_is_only_sent_when_it_changes`.
- `src/ui/session.rs:368` `applying_the_same_hud_state_reports_no_change`.
- `src/ui/session.rs:392` `the_toast_is_only_updated_when_its_theme_or_language_changes`.
- `src/ui/notices.rs:195` `a_session_notice_resets_the_stack_in_one_step`.

Comandos y resultado (árbol compartido, con el lock de cargo respetado):

- `cargo test --locked --bin capturador toast::` → 61 pasadas, 0 fallidas.
- `cargo test --locked --bin capturador ui::session::` → 7 pasadas.
- `cargo test --locked --bin capturador ui::notices::` → 1 pasada.
- `cargo test --locked --bin capturador ui::tests` → 102 pasadas (incluye la
  prueba estructural `session_notice_is_emitted_exactly_once_per_change`).
- `cargo check --locked --tests` → OK (repetido al final, con el árbol ya
  cambiado por otros workers). Los avisos que quedan son de código en curso
  ajeno (`src/toast.rs`, `src/panel_thumbs.rs`, `src/toast/thumbs.rs`:
  `decoded_bytes` sin usar, `budget_bytes`, `budget_dirty` sin leer y
  `release_thumbs` sin uso), ninguno de mis cambios.

## 3. Riesgos

- **Memo de esquema por hilo:** si `sync_hud` se llamara desde otro hilo se
  reenviaría el esquema una vez por hilo (correcto, solo menos eficiente). Las
  ventanas creadas después aplican el esquema vigente en `ui/run.rs`.
- **Refresh condicionado en `poll`:** mientras el aviso está visible, un
  cambio de área de trabajo del monitor (barra de tareas, resolución) ya no se
  relee en cada poll; se relee en el siguiente cambio de tarjetas,
  `on_geometry` o `show`. La posición tampoco seguía a ese cambio antes, así
  que no hay regresión visible nueva.
- **`hide_window` con guarda:** depende de que `window_visible` siga el estado
  real; se mantiene en `show`/`hide_window`/`set_window`.
- **`sync_toast_session` retirado:** era `pub(super)` y solo lo usaba
  `session.rs`; el modo sesión ahora se fija en el mismo update del aviso.
- **Árbol compartido:** mientras trabajaba, otro worker añadió a la vez un
  presupuesto de bytes de miniaturas en `src/toast.rs`, `src/toast/model.rs`,
  `src/toast/thumbs.rs` y `src/panel_thumbs.rs` (campo `budget_dirty`,
  `MAX_CACHED_BYTES`). No toqué ese trabajo; si lo consume desde
  `refresh_size` (`src/toast/window.rs`), debe integrarse sobre esta versión.

## 4. Pendiente (fuera de mis archivos)

- **Doble `keep_awake` del pin** (`src/pin.rs:945`): alterna dos veces para
  forzar repintado (A3 S5). No está en mis archivos; necesita un
  `request_redraw` de Rune o una medición de frames antes de tocarlo.
- **Doble pasada al mostrar el panel** (A3 S3): `src/ui/panel.rs:52` +
  `:210` y `:192`; unificar altura/colocación toca `panel.rs`/`run.rs`, de
  otro worker.
- **`gallery.update` en `sync_hud`** (`src/ui/session.rs:151`): sigue
  repintando siempre porque `Gallery` no expone `theme()` ni un `set_theme`
  que devuelva si cambió; sería `update_if` cuando `gallery.rs` lo añada.
- **Sondeo por hover cada 120 ms** (A3 P4): se conserva porque Rune no expone
  un evento de salida del puntero en esta revisión.
- **F5 de A3 (vista del aviso)**: sin cambio por ser ≤4 tarjetas; queda para
  medir antes de memoizar.
