# PERF-W-S1 · Arranque: instrumentación honesta y trabajo diferido

- **Fecha:** 2026-12-12 · **HEAD de trabajo:** `586b844` (árbol compartido: otros
  workers tienen cambios en curso; este informe solo describe `src/ui/run.rs`).
- **Archivos propios:** `src/ui/run.rs` y `src/startup.rs`.
- **Cambio:** `src/ui/run.rs` únicamente. `src/startup.rs` no se modifica (ver §3.4).
- **Sin cifras de arranque:** las mediciones de esta ronda van en otra ola; aquí
  solo hay cambios de código, pruebas y su lectura.
- **Reglas respetadas:** sin `unsafe` nuevo, sin dependencias nuevas, API pública
  igual, sin commits ni push.

## 0. Resumen

1. Se añade un **origen de reloj único** derivado de `rune::process_age()` y marcas
   propias (`capturador.*`) en el mismo libro que Rune.
2. Se añade una **marca de primer frame real** leída de las marcas de Rune
   (`frame.first.*`), no de `on_ready`: el nombre legado `primer_frame` se
   conserva como alias al final, explícitamente documentado como lo que es.
3. Con `CAPTURADOR_DIAG=1` se **vuelca el libro de marcas de Rune**
   (`rune::marks::marks()`, más métricas y notas) relativo al inicio del proceso:
   eso atribuye GPU / Rune / Capturador sin tocar Rune.
4. El fichero de diagnóstico se abre **una vez** por proceso
   (`BufWriter<File>` en un `OnceLock<Mutex<…>>`) en vez de abrir/cerrar en cada
   anotación.
5. Se elimina un `sync_panel_height` duplicado en `on_created` del panel.
6. Se difiere a `on_ready`: la creación de la bandeja y las partes de
   `sync_hud` que no hacen falta para el primer frame (el esquema del panel sí
   se aplica antes de pintar).

## 1. Cambios, con archivo:línea

### 1.1 t0 del proceso y reloj único

- `src/ui/run.rs:14-30`: con el diagnóstico activo se inicializa
  `startup_trace()` antes de entrar en Rune y se escribe
  `[startup] t0_proceso <N> ms antes de run()`.
- `src/ui/run.rs:390-411`: `StartupTrace` guarda `origin` y la edad leída.
  `process_origin(now, age) = now.checked_sub(age).unwrap_or(now)`.
- `src/ui/run.rs:413-416`: `ms_since(origin, at)` con
  `saturating_duration_since` (una marca anterior al origen vale 0, no se
  inventa un negativo).
- **Límite honesto:** `main.rs` no es de este worker, así que `process_age()` se
  toma en `run()`, después de `platform::initialize()`. Cubre loader, `main` y
  DPI/mutex, pero no puede separar esos tramos. Capturarlo al inicio de `main`
  queda pendiente para quien tenga `main.rs`.

### 1.2 Marcas nuevas y primer frame real

Marcas propias (mismo libro que Rune, solo con `CAPTURADOR_DIAG=1`):

| Marca | Dónde |
|---|---|
| `capturador.run` | `run.rs:29` |
| `capturador.factory` | `run.rs:33` |
| `capturador.prefs` | `run.rs:110` |
| `capturador.apps` | `run.rs:130` |
| `capturador.on_ready` | `run.rs:158` |
| `capturador.on_ready.work` | `run.rs:183` |
| `capturador.created.panel` | `run.rs:216` |
| `capturador.created.session` | `run.rs:241` |
| `capturador.created.gallery` | `run.rs:261` |
| `capturador.created.toast` | `run.rs:284` |
| `capturador.created.settings` | `run.rs:318` |
| `capturador.factory_return` | `run.rs:344` |

- `src/ui/run.rs:433-457`: `FIRST_FRAME_MARKS` ordena las marcas que cierran el
  primer frame, de la más real a la más aproximada:
  `frame.first.on_display` > `frame.first.presented` >
  `frame.first.cpu` > `frame.first.painted`.
  Hacía falta más de un nombre: en Windows el panel opaco puede abrir en
  CPU-first y esa ruta nunca marca `presented`.
- `src/ui/run.rs:485-501`: `[startup] primer_frame_real <N> ms desde proceso (<marca>)`,
  o `ausente` si `on_ready` llegó antes del frame (fallback de 1 s).
- `src/ui/run.rs:156-166`: el alias legado `[startup] primer_frame` se escribe
  **al final** del callback `on_ready`, después del volcado, para que un arnés
  que cierre el proceso al verlo no se pierda la marca real. Sigue midiendo desde
  el inicio de la factory, como antes; **no es el primer frame**.

### 1.3 Volcado de `rune::marks`

- `src/ui/run.rs:466-483` (`dump_marks`): con el diagnóstico activo escribe, en
  una sola anotación, todas las marcas de `rune::marks::marks()` como
  `[marks] <nombre> <N> ms`, más `edad_proceso`, `rune::marks::metrics()` y
  `rune::marks::notes()`.
- Se vuelca dos veces: en `on_ready` (`run.rs:165`) y al salir del bucle
  (`run.rs:350`). El segundo recoge lo que llegó tarde (workers, atajos,
  reconciliación, entrada).
- Lectura por prefijo: `gpu.*`, `renderer.*` y `window.*` son GPU/Rune;
  `loop.*` y `frame.*` son Rune; `capturador.*` es nuestro.

### 1.4 Fichero de diagnóstico bufferizado

- `src/ui/run.rs:513-525` (`startup_diag_file`): `OnceLock<Option<Mutex<Option<BufWriter<File>>>>>`.
  El fichero de `CAPTURADOR_DIAG_FILE` se abre una vez y se conserva.
- `src/ui/run.rs:527-542` (`startup_diag_write`): escribe y hace `flush` tras cada
  anotación. Se mantiene el vaciado por línea a propósito: el arnés externo lee el
  fichero mientras la app corre y la cierra por PID; sin `flush` se perderían las
  últimas marcas. La ganancia es no abrir/cerrar el fichero por marca (y el volcado
  completo sale en una sola escritura). Sin `CAPTURADOR_DIAG_FILE` sigue yendo a
  stderr, como antes.
- `src/ui/run.rs:544-549` (`startup_diag_mark`): misma línea por fase de antes,
  ahora sobre el escritor persistente.

### 1.5 Trabajo duplicado en `on_created`

- `src/ui/run.rs:227`: se elimina el `s.sync_panel_height()` que seguía a
  `s.place_panel()`. `place_panel` ya encola un update con
  `sync_panel_height()` (`fit_client_size` + `round_window`) y `anchor_panel()`
  (`src/ui/panel.rs:209-212`), que drena antes de pintar. Era un segundo fit +
  round en el mismo turno.
- `src/ui/run.rs:231-233`: en su lugar se aplica solo el esquema del panel
  directamente, porque es lo único de `sync_hud` que hace falta para el primer
  frame. `sync_hud` completo pasa a `on_ready`.

### 1.6 Diferido a `on_ready`

- `src/ui/run.rs:156-186`: `on_ready` se registra ahora después de crear los
  handles de Ajustes (antes se registraba al principio de la factory).
- `src/ui/run.rs:355-384` (`start_tray`): la bandeja se crea en `on_ready` y se
  guarda en `State.tray` (`run.rs:194` lo inicializa a `None`). El menú y los
  callbacks son los mismos que tenía la factory.
- El orden dentro del update es: crear bandeja → `sync_hud` → resto del trabajo
  diferido ya existente (Impr Pant, atajos, estado de Ajustes, limpieza).
- `sync_hud` deja de correr en `on_created` del panel. HUD, galería, aviso y
  bandeja no se tocan antes del primer frame.

## 2. Cómo leer el diagnóstico

Con `CAPTURADOR_DIAG=1` y `CAPTURADOR_DIAG_FILE=<ruta>`:

1. `[startup] t0_proceso …`: ms que el proceso llevaba vivo al entrar en `run()`.
   Si dice «no disponible», el origen es la entrada de `run()` y las marcas
   anteriores a él se recortan a 0.
2. `[startup] preferences|ventana|on_created|on_ready|primer_frame|factory …`:
   fase medida **desde su propio inicio**, igual que antes (no son acumulativas
   entre sí).
3. `[startup] primer_frame_real … (<marca>)`: ms desde el inicio del proceso
   hasta la marca de primer frame de Rune.
4. `[marks] …`: todas las marcas (GPU, bucle, ventanas, frame y Capturador) en
   ms desde el inicio del proceso, en el orden en que ocurrieron.

## 3. Qué se difirió y qué no

### 3.1 Hecho

- Bandeja: de la factory a `on_ready`. El icono aparece tras el primer frame;
  callbacks, menú, error y exclusividad (`SingleTray`) no cambian.
- `sync_hud` (HUD, galería, aviso, estado de bandeja): de `on_created` del panel
  a `on_ready`. El esquema del panel se sigue aplicando antes de pintar.

### 3.2 Ya estaba diferido: las 4 ventanas secundarias

HUD, galería, aviso y Ajustes usan `App::windowless()`. En el Rune fijado eso
significa `ResumeAction::Defer`: **no se crea ventana nativa** hasta el primer
`open()/show()` (`crates/rune/src/window/state/reveal.rs:116-128` y
`crates/rune/src/window/host/events/mod.rs:55-62`). Por tanto sus `on_created`
no corren al arrancar y no hay «alta de 4 ventanas ocultas» que diferir. Esto
corrige lo que decía PERF-A4 §2.4 y coincide con PERF-INV §0. Las marcas
`capturador.created.*` de esas ventanas solo aparecerán en el volcado si se
abren durante la ejecución (el de salida las recoge).

### 3.3 No hecho: lecturas de registro en el hilo de UI

`sync_settings_status` (`src/ui/settings_bridge.rs`) llama a
`runtime_status()`, que llama a `crate::startup::status()`, y la reconciliación
de Impr Pant aterriza con una lectura síncrona en `src/ui/printscreen_setting.rs`.
Esos dos archivos son de otros workers en esta ola: no se tocan. Propuesta para
sus dueños: worker con generación que devuelva el resultado por `AppHandle::update`
(y un mensaje/mailbox como el que ya usa `settings_bridge`), dejando
`startup::status()` síncrono solo dentro del worker. `startup.rs` no necesita
cambiar para eso.

### 3.4 No hecho: inicialización perezosa de Ajustes

La app de Ajustes se construye en la factory con `.init(...)` para inyectarle
preferencias y callback. Diferirlo exige no incluir su `WindowSpec` al arrancar y
crear la app en el primer `open()`, lo mismo que el «alta diferida» de ventanas:
un rediseño con más riesgo que ganancia (la ventana nativa ya se difiere). Queda
como propuesta.

### 3.5 No hecho: `sync_hud` por dentro

El «compara antes de actualizar» dentro de `sync_hud` vive en
`src/ui/session.rs`, de otro worker. En el árbol compartido ya aparece hecho por
él (`scheme_needs_update`, `Hud::apply` con `update_if`, `update_if` del aviso).
Este worker solo cambió **cuándo** se llama. El doble envío inicial del esquema
al panel (uno directo antes del frame y otro desde `sync_hud` después) es un
`WakeEvent` idempotente y no se persigue.

## 4. Pruebas

Ejecutadas en el árbol compartido, con el lock de cargo esperado cuando otro
worker compilaba:

- `cargo test --locked ui::run::tests` → **5 pasadas**, 0 fallidas.
  Cubren: origen = `now - age` cuando cabe; fallback a `now` sin edad; recorte a
  0 de marcas anteriores al origen; preferencia `on_display` > `presented` >
  `cpu` > `painted` y ausencia; formato de línea de fase.
- `cargo test --locked startup::tests` → **9 pasadas**, 0 fallidas, 1 ignorada
  (la prueba manual del registro, que exige `CAPTURADOR_ALLOW_REGISTRY_TEST=1`).
- `cargo test --locked ui:: -- --test-threads=1` → **153 pasadas**, 0 fallidas
  (incluye las pruebas de panel y SIZE-01, que siguen verdes sin el fit
  duplicado).
- `cargo check --locked --tests` → **exit 0**. Los avisos que imprime no son de
  `run.rs` ni de `startup.rs` (vienen de archivos de otros workers en curso).

## 5. Riesgos

- **Bandeja en `on_ready`:** si `on_ready` no llegara a correr, no habría
  bandeja; Rune tiene fallback de 1 s, así que el riesgo es bajo. `s.tray.is_none()`
  evita crear una segunda bandeja.
- **`sync_hud` diferido:** HUD, galería y aviso están ocultos y no pueden
  mostrarse antes de `on_ready` (los atajos y la bandeja se crean allí). El panel
  recibe su esquema directamente antes del frame.
- **`primer_frame` legado:** se mantiene el nombre para no romper arneses, pero se
  documenta como `on_ready`. La lectura honesta es `primer_frame_real`.
- **`process_age`** es aproximado si el reloj de pared cambió entre la creación
  del proceso y `run()`; `checked_sub` evita el pánico y el origen nunca queda
  en el futuro.
- **Fichero de diagnóstico abierto:** si se borra/rota durante la ejecución se
  sigue escribiendo en el handle viejo; es diagnóstico opt-in, aceptable.

## 6. Pendiente

- Capturar `process_age()` al inicio de `main` (`main.rs`, otro worker) y marcar
  DPI/mutex por separado.
- Worker + generación para `startup::status()` en `sync_settings_status` y la
  lectura de aterrizaje de la reconciliación de Impr Pant
  (`settings_bridge.rs` / `printscreen_setting.rs`).
- Inicialización perezosa de Ajustes, si se decide asumir el rediseño.
- Validar el volcado `[marks]` y `primer_frame_real` en ejecución real: esta ola
  no mide arranque ni lanza la app con ventana.
