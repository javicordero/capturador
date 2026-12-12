# PERF-R1-furiten — Patrones de rendimiento de furiten aplicables a Capturador

- **Tarea:** PERF-R1-furiten (ronda de rendimiento, lectura de referencia).
- **Fecha:** 2026-12-11.
- **Repo estudiado:** `https://github.com/anomalyco/furiten`, clonado en
  `C:\Users\Usuario\AppData\Local\Temp\opencode\research\furiten\furiten`,
  commit `455c79b8ca5e6f38f765476855813f2e4341e552` (2026-12-08,
  «feat(desktop): closing the window leaves it hosting with no Dock icon (#15)»).
- **Contexto leído de Capturador:** `AGENTS.md`,
  `docs/lecciones-ecosistema.md` y la sección «Ronda de rendimiento» de
  `docs/swarm-status.md`.
- **Contexto leído de furiten:** `AGENTS.md`, `README.md`, `PLAN.md`,
  `docs/contract.md` (referido) y los archivos citados abajo.
- **Límite:** solo lectura. No se ejecutó cargo/test/build en Capturador ni en
  furiten, no se modificó el clon y no se hicieron commits. Todo lo que sigue
  sale de leer código; no hay mediciones de furiten en este informe.
- **Red:** disponible; el clon se completó sin incidencias.

## 0. Resumen

Furiten es una app de repetición espaciada (Rust + Rune en escritorio) con un
núcleo de dominio propio, SQLite y sincronización. No tiene pipeline de imágenes
(las tarjetas son Markdown), así que lo aprovechable no es su tratamiento de
imágenes sino cuatro cosas:

1. **Planificación de frames por vencimiento:** `tick` calcula el próximo
   plazo y llama a `wake_after`, sin bucles de repintado
   (`apps/desktop/src/app.rs:405-468`).
2. **Coalescencia de notificaciones:** un `AtomicBool` que la UI consume una
   vez por frame (`app.rs:81-82, 519-534`) y un hilo escritor que funde los
   `changed` pendientes en uno (`crates/core/src/server.rs:298-356`).
3. **Memoización por versión + filas virtuales:** solo se reconstruye lo que
   cambia y solo se montan las filas visibles
   (`apps/desktop/src/ui/cards.rs:103-130, 202-220, 227-241, 246-275`).
4. **Datos derivados materializados:** tabla `schedules` recalculada por
   tarjeta dentro de la misma transacción, índices parciales para el outbox y
   sincronización delta por cursor
   (`crates/core/src/store/schema.rs:27-36`,
   `store/queue.rs:255-290`, `store/syncing.rs:133-182, 263-297`).

Lo que **no** conviene importar: su servidor HTTP crea un hilo por petición sin
cota (`server/web.rs:96-103`), su cliente de socket no tiene timeouts
(`client.rs:45-57`) y la UI llama a ese socket de forma bloqueante
(`app.rs:549-577`). Tampoco tiene arnés de benchmarks: Capturador ya está por
delante ahí con `src/perf_bench.rs`.

## 1. Estructura por responsabilidades

Furiten organiza el producto en capas con una regla explícita: **los clientes
son finos y el dominio vive en el núcleo** (`AGENTS.md`, «Rules»).

- `crates/srs`: planificador FSRS-6 puro, sin dependencias, con `Schedule`
  `Copy` y cálculo determinista (`crates/srs/src/lib.rs:1-13, 58-68`).
- `crates/core`: store SQLite, cola de repaso, cliente de sincronización,
  lado hub y servidor de socket. `store/` se parte por responsabilidad
  (`mod.rs`, `queue.rs`, `syncing.rs`, `importing.rs`, `schema.rs`).
- `apps/desktop`: capa Rune fina. `main.rs` cablea; `app.rs` tiene estado y
  acciones; `core/` es la única fachada contra el núcleo; `ui/` son vistas.
- La UI nunca toca SQLite: habla JSON-lines con el núcleo por socket
  (`apps/desktop/src/core/mod.rs:1-5`) y el núcleo corre en un hilo aparte
  (`crates/core/src/server.rs:110-126`).

**Aplicabilidad a Capturador: ya cubierto en lo esencial.** Capturador ya
tiene fachada de plataforma (`src/platform/`), módulos por responsabilidad y
un hilo de UI separado de los workers. Lo que furiten añade como disciplina es
que *toda* la E/S de dominio quede detrás de una sola fachada cliente
(`Core`), de modo que la UI no conoce ni SQLite ni hilos: solo peticiones y
eventos. Si Capturador crece en superficies (historial, galería, ajustes, pin),
merece la pena auditar que ninguna vista llame directamente a un servicio de
E/S.

## 2. Patrones concretos

Leyenda: **Aplica** = hueco real en Capturador; **Parcial** = útil bajo cierta
condición; **Ya cubierto** = Capturador ya lo hace; **No aplica** = específico
de furiten o de otra plataforma; **No copiar** = anti-patrón.

### 2.1 Trabajo fuera del hilo de UI

| # | Patrón (furiten, archivo:línea) | Qué hace | Aplicabilidad a Capturador |
|---|---|---|---|
| 1 | `apps/desktop/src/main.rs:323-365` | El núcleo se hospeda en un hilo propio «para que la ventana nunca espere por él (abrir el store puede tardar segundos)». La ventana sube primero y la conexión llega después con `handle.update`. | **Aplica (con matiz).** Capturador ya difiere trabajo a `on_ready` (`src/ui/run.rs:33`), pero cargar preferencias sigue en el camino del primer frame (`src/ui/run.rs:100-104`). El patrón completo es: ventana mínima → conectar/cargar en hilo → actualizar estado. Útil si alguna carga crece. |
| 2 | `apps/desktop/src/app.rs:549-552` | `refresh` no hace nada mientras el núcleo está `Pending`: no martillea un subsistema que aún no está listo. | **Parcial.** Buen hábito para cualquier recurso que arranca en segundo plano (historial, servicio de Impr Pant, bandeja). |
| 3 | `apps/desktop/src/main.rs:355-363` | `on_ready` arranca el actualizador y el núcleo después del primer frame; el actualizador además espera `STARTUP_DELAY = 10 s` (`updater.rs:43`) antes de su primera comprobación. | **Ya cubierto en Capturador** para registro/reconciliación/atajos/temporales (`src/ui/run.rs:33-46`). El matiz nuevo es el *delay* del trabajo de red, no aplicable hoy (Capturador no consulta red al arrancar). |
| 4 | `apps/desktop/src/updater.rs:120-131, 172-233, 307-320, 333-380` | Worker de fondo con estado compartido (`Mutex`), `Condvar` para despertar a demanda, `wait` con plazo y parada limpia; la UI solo consulta `status()`. | **Parcial.** Capturador ya tiene el escritor de preferencias con `Mutex + Condvar` (`src/ui/settings_bridge.rs:141-156`). Reutilizar esa forma para cualquier chequeo periódico nuevo (estado de atajos, bandeja, actualizador) en vez de `wake_after` de la UI. |
| 5 | `crates/core/src/server/host.rs:24-40` | Runtime tokio dedicado (`worker_threads(2)`, nombre propio) para la red del host; el store sigue en hilos normales. | **Parcial.** Es el reparto correcto para Capturador si algún día hay tareas de red: runtime propio para la red, hilos para la E/S bloqueante, UI aparte. |
| 6 | `crates/core/src/hub/host/node.rs:193` | `tokio::task::spawn_blocking` para la parte bloqueante del store dentro del camino async. | **Parcial / regla general.** Ningún trabajo bloqueante dentro de un runtime async. |
| 7 | `crates/core/src/sync.rs:22-33` | El mutex del store se toma solo para leer el outbox y el cursor, **se suelta durante la petición de red** y se vuelve a tomar para aplicar la respuesta. | **Aplica como auditoría.** En Capturador: no mantener el estado compartido bloqueado mientras se lee un PNG, se espera a DWM o se escribe en disco. |
| 8 | `crates/core/src/server.rs:559-568` | La importación lee y parsea el archivo **antes** de tomar el store: «un archivo grande no frena a otros clientes». | **Aplica.** Mismo criterio para importar PNGs al historial o al lote: decodificar/validar fuera del lock y entrar solo a escribir. |

### 2.2 Coalescencia, invalidación y presupuestos

| # | Patrón (furiten, archivo:línea) | Qué hace | Aplicabilidad a Capturador |
|---|---|---|---|
| 9 | `apps/desktop/src/app.rs:81-82, 519-534` | El hilo de eventos del núcleo enciende un `Arc<AtomicBool>`; `poll_changed` hace `swap(false)` una vez por frame y refresca una sola vez aunque hayan llegado N eventos. | **Aplica.** Capturador actualiza la UI por cada finalización (historial, lote, galería, toasts). Un flag por ventana y un refresco por frame elimina ráfagas. Medir antes con un lote de 20 capturas. |
| 10 | `crates/core/src/server.rs:298-356` | Cada conexión tiene un hilo escritor con cola; los `changed` pendientes se funden en una sola línea (`changed` booleano en `Outgoing`). Un cliente lento no bloquea al núcleo. | **Aplica (parcial).** Si Capturador tiene canales worker→UI, el productor no debe bloquearse y el consumidor debe fundir eventos. |
| 11 | `crates/core/src/server/web.rs:286-310` | SSE: al primer evento drena la cola con `while rx.try_recv().is_ok() {}` y manda un solo `changed`; ping cada 25 s para mantener viva la conexión. | **Parcial.** No hay servidor HTTP en Capturador, pero el patrón «drenar antes de notificar» y el keep-alive aplican a cualquier flujo de eventos. |
| 12 | `crates/core/src/server.rs:24-25, 612-646, 649-650` | Tras escritura, sincronización con `DEBOUNCE = 2 s`; además periódica cada 60 s; `sync_lock` impide dos rondas a la vez. | **Parcial.** El patrón (debounce tras cambio + latido periódico + un solo ejecutor) sirve para retención del historial, reconciliación de Impr Pant o re-registro de atajos. No copiar los 2 s/60 s: remedir. |
| 13 | `apps/desktop/src/app.rs:141, 445-457, 795-796` | La búsqueda no se aplica por tecla: `SEARCH_DEBOUNCE = 0.15 s`; `tick` comprueba el vencimiento y programa `wake_after` si aún no toca. | **Aplica.** Capturador tiene búsqueda en historial/ajustes; si filtra en cada tecla, este es el patrón exacto (debounce + un solo `wake_after`). |
| 14 | `apps/desktop/src/app.rs:351-370` | El muelle de la barra lateral se avanza solo mientras se mueve; al asentarse deja de pedir frames. | **Aplica.** Cualquier animación de Capturador (toast, panel, HUD) debe dejar de llamar a `wake_after` al llegar al estado final. |
| 15 | `apps/desktop/src/ui/mod.rs:99-105` | La raíz desactiva animaciones por defecto: `instant_changes()`, `motion(Spring::NONE)`, `hover_motion_within(Anim::INSTANT, Anim::INSTANT)`. Solo animan las excepciones explícitas. | **Aplica.** Capturador usa `motion::SNAP` en Ajustes pero no `instant_changes()` en las raíces de panel/galería. Excluir toast y cualquier transición intencional. |
| 16 | `apps/desktop/src/ui/mod.rs:52-53` | `cx.layout_with("shell", ...)` lee el layout una vez y lo cachea para decidir el modo empujar/superponer. | **Parcial.** Evitar recalcular medidas en cada rama de la vista; capturar una vez por frame. |
| 17 | `apps/desktop/src/ui/cards.rs:103-130, 246-275` | `memo(id, version, build)`: la clave es el id del elemento y la versión es una tupla de entradas relevantes (`updated_at`, `reps`, vencimiento, selección, foco, ancho). Si nada de eso cambia, no se reconstruye. | **Aplica.** `memo` existe en Rune a32440d (`crates/rune/src/memo.rs:430`). Capturador no lo usa: candidato para tiles de galería, filas de historial y tarjetas del panel. La versión debe incluir todo lo que cambia el píxel (escala DPI incluida). |
| 18 | `apps/desktop/src/ui/cards.rs:202-220, 227-241, 282-296` | `virtual_rows(filas, alto, clave_por_fila, construir_fila)`: rejilla, lista y columna solo montan lo visible; la clave estable permite reciclar. | **Parcial.** La galería de Capturador ya usa `virtual_grid` (`src/gallery/view.rs:346-368`); la lista del historial del panel no parece virtualizar. Aplica si el historial puede mostrar muchas filas. |
| 19 | `apps/desktop/src/ui/review.rs:231-240` | La tarjeta respondida se queda oculta en su sitio para no reflotar el layout detrás, y se dibuja en la capa overlay mientras sale volando. | **Parcial.** Útil en toasts/pin: mantener el hueco hasta que acabe la salida evita relayouts en cascada. |

### 2.3 Datos grandes: SQLite, índices y derivados

| # | Patrón (furiten, archivo:línea) | Qué hace | Aplicabilidad a Capturador |
|---|---|---|---|
| 20 | `crates/core/src/store/mod.rs:63-76` | `journal_mode=WAL`, `synchronous=NORMAL`, `busy_timeout=5 s` al abrir; migraciones con `user_version`. | **Parcial.** Capturador no usa SQLite, pero el principio es el mismo para cualquier índice propio: modo que tolere lectores concurrentes, sin fsync por operación, y timeout en vez de fallar. |
| 21 | `crates/core/src/store/schema.rs:27-36` | Tabla `schedules` derivada de `reviews` (una fila por tarjeta) e índices que sirven las consultas reales (`(card_id, reviewed_at, id)`, `(state, due)`); índices **parciales** `WHERE dirty > 0` para el outbox. | **Aplica (fuerte).** Es el patrón que Capturador ya intuye con su caché de escaneo por `(ruta, mtime, tamaño)`: materializar el derivado que se consulta a menudo y mantenerlo en la misma operación que lo invalida. Los índices parciales son el equivalente a un «conjunto pendiente» pequeño para retención/borrado. |
| 22 | `crates/core/src/store/queue.rs:255-290` | Al registrar un repaso se recalcula el schedule cacheado de esa tarjeta plegando sus reviews en orden, dentro de la misma transacción; nunca se pliega en la lectura de la cola. | **Aplica.** Capturador ya tiene la lógica de escaneo incremental de PNG; el refuerzo es que el derivado se actualice en el mismo paso que valida la fuente, no en un barrido posterior. |
| 23 | `crates/core/src/store/queue.rs:18-35` | La cola de repaso es SQL con CTE y `ROW_NUMBER() OVER (PARTITION BY deck ...)`, con tope por mazo y día; el «restante» es `COUNT(*) FROM (DUE)`. | **Parcial.** Si Capturador filtra/ordena el historial en memoria, pasar el filtro y el tope a la capa que ya tiene el índice evita materializar entradas que no se muestran. |
| 24 | `crates/core/src/store/syncing.rs:133-182, 263-297` | Outbox por secuencia (`dirty`), limpieza solo hasta la marca leída tras un push correcto, y respuesta delta `WHERE dirty > cursor OR id IN (json_each(ids))` ordenada por secuencia. | **Parcial.** El patrón «marca de agua + solo lo pendiente» es directamente trasladable a un journal de cambios propio del historial (p. ej. retención incremental) si algún día hay necesidad. |
| 25 | `crates/core/src/store/importing.rs:17-71` | Importación entera en **una transacción**, con `next_dirty` una sola vez y schedule recalculado por tarjeta. | **Aplica.** Capturador importa lotes de PNG al historial/almacén: agrupar en una sola escritura ordenada reduce fsyncs y deja el estado consistente ante fallo. |
| 26 | `crates/core/src/store/mod.rs:194-231` | La consulta pagina en SQL para el orden por creación; para otros órdenes trae todos los resultados y ordena/pagina en Rust. | **No copiar (ver §4).** |

### 2.4 Arranque y red

| # | Patrón (furiten, archivo:línea) | Qué hace | Aplicabilidad a Capturador |
|---|---|---|---|
| 27 | `apps/desktop/src/main.rs:380-382` | `rune::prewarm_gpu()` antes de crear la app, para que la GPU se prepare en paralelo al resto del arranque. | **No aplica hoy.** Comprobado en Rune a32440d: `prewarm_gpu` existe (`crates/rune/src/render/device/policy.rs:20`) pero **solo hace algo en macOS**; en Windows/Linux no hace nada porque la surface de la ventana decide el adaptador (`policy.rs:6-14, 47-53`). Capturador es Windows/Linux. Reservarlo para un backend macOS real. |
| 28 | `crates/core/src/hub/link.rs:132-152` | Reconexión con backoff 1 s → doble → máximo, reiniciando al conectar. | **Parcial.** Aplica a cualquier reintento de Capturador (bandeja tras reiniciar Explorer, host de atajos, relectura de Impr Pant). Evita reintentos en bucle cerrado. |
| 29 | `apps/desktop/src/updater/transport.rs:85-130` | Caché de manifiesto con `ETag`: guarda URL + ETag + cuerpo; `If-None-Match` y 304 reutiliza el cuerpo sin descargar. En 200 valida tamaño máximo. | **Parcial.** No hay descargas en Capturador, pero «cachear el último valor crudo y revalidar barato» sirve para lecturas repetidas del registro de Impr Pant o de preferencias: guardar valor + clave de versión y releer solo si la clave cambió. |
| 30 | `crates/core/src/server/web.rs:313-335` | Recursos estáticos: `Cache-Control: public, max-age=3600`; `index.html` con `no-cache`. | **No aplica.** Sin servidor web en Capturador. |
| 31 | `crates/core/src/client.rs:62-90` | `connect_or_spawn`: si no hay núcleo, lanza la app en segundo plano y sondea la conexión cada 25 ms hasta `SPAWN_TIMEOUT`, comprobando también si el proceso murió. | **Parcial.** Es el patrón opuesto a bloquear esperando: reintento con plazo y detección de fallo del proceso. Sin embargo, ver §4: el cliente no tiene timeout por petición. |

## 3. Candidatos priorizados

Ninguno se implementó: la tarea es solo lectura y este informe.

| Prioridad | Candidato | Impacto | Riesgo | Esfuerzo | Evidencia / condición |
|---|---|---|---|---|---|
| 1 | **Coalescer eventos worker→UI con un flag por ventana y refrescar una vez por frame** | Medio | Bajo | Bajo | `app.rs:81-82, 519-534`; en Capturador hay varios `panel.update` por finalización (`src/ui/history_panel.rs`, `src/ui/batch_actions.rs`). Medir updates/frame con un lote de 20 capturas. |
| 2 | **`memo` por versión en tiles de galería, filas de historial y tarjetas del panel** | Medio | Bajo | Medio | `cards.rs:103-130, 246-275`; `memo` disponible en Rune a32440d (`memo.rs:430`). La versión debe incluir DPI, selección y contenido. Medir hit/miss. |
| 3 | **`instant_changes()` en raíces sin animación intencional** | Bajo-medio | Bajo | Bajo | `ui/mod.rs:99-105`; Capturador usa `motion::SNAP` puntual. Excluir toast y salidas animadas. Medir tiempo de construcción de vista. |
| 4 | **Auditoría de plazos: todo vencimiento programa `wake_after` y `poll` devuelve `true` solo si cambió algo visible** | Medio (CPU/energía) | Bajo | Bajo | `app.rs:405-468`; la idea del medidor de Rune (`perf_warn/idle.rs:7-14, 89-120`) es un contador debug, no una funcionalidad. Capturador ya lo hace bien en `src/toast/clock.rs:105-147`; extender a `gallery::poll` (`src/gallery/thumbnails.rs:294`). |
| 5 | **Disciplina de locks: soltar el estado compartido durante E/S y una transacción por lote** | Medio | Medio | Medio | `sync.rs:22-33`, `server.rs:559-568`, `importing.rs:17-71`. Auditar historial/almacén/preferencias. |
| 6 | **Materializar el derivado del historial + índice parcial de pendientes** | Medio-alto con historial grande | Medio-alto | Alto | `schema.rs:27-36`, `queue.rs:255-290`. Capturador ya tiene `index.txt` y caché por `(ruta, mtime, tamaño)`; el paso siguiente sería un journal incremental, solo si las mediciones lo piden. |
| 7 | **Backoff de reconexión en reintentos** | Bajo | Bajo | Bajo | `hub/link.rs:132-152`; aplicable a bandeja/hotkeys/Impr Pant. |
| 8 | **Caché de revalidación para lecturas repetidas de registro/preferencias** | Bajo | Medio (corrección) | Medio | `updater/transport.rs:85-130`; solo si hay lecturas repetidas medibles. |
| 9 | **Worker con `Condvar` para chequeos periódicos futuros** | Bajo | Bajo | Bajo | `updater.rs:120-131, 307-380`; Capturador ya tiene la forma en `settings_bridge.rs:141-156`. Sin función nueva, no hay nada que optimizar. |
| 10 | **`prewarm_gpu` para un futuro macOS** | Bajo hoy | Bajo | Bajo | `main.rs:380-382`; no-op en Windows/Linux (`policy.rs:6-14`). No presentarlo como mejora de arranque en Windows. |

## 4. Qué no copiar

1. **Un hilo por petición HTTP y por conexión de socket, sin cota**
   (`crates/core/src/server/web.rs:96-103`;
   `crates/core/src/server.rs:113-120`). Para un servidor local de un usuario
   es tolerable; como modelo general es un generador de picos de hilos. Si
   Capturador abre un servidor así, usar un pool acotado o un modelo de pocas
   conexiones.
2. **Ordenar todos los resultados en Rust y paginar después** para todo orden
   distinto de «creación» (`crates/core/src/store/mod.rs:219-229`). Con una
   biblioteca grande es O(n) por consulta y bloquea la conexión única. Capturador
   debería paginar/filtrar donde ya tiene el índice.
3. **Repetir la misma CTE varias veces por llamada:** `next_review` ejecuta
   `DUE` y `NEW_QUEUE` para contar y otra vez para elegir la primera tarjeta
   (`crates/core/src/store/queue.rs:65-92`). Es una optimización fácil que
   furiten todavía no hizo; no copiar el patrón, copiar la lección de medir
   cuántas veces se ejecuta cada consulta.
4. **Una sola conexión SQLite detrás de un `Mutex`**
   (`crates/core/src/server.rs:261-262, 381`): todas las lecturas se
   serializan y una importación larga bloquea a todos. Es suficiente para un
   app de usuario único, pero en Capturador la regla equivalente es no meter
   E/S lenta bajo el mutex del estado.
5. **Cliente sin timeouts y UI que llama al socket de forma bloqueante**
   (`crates/core/src/client.rs:45-57`; `apps/desktop/src/app.rs:549-577`).
   Si el núcleo se atasca (import grande, disco lento), la UI se congela. En
   Capturador: plazo en toda espera y trabajo de E/S fuera del hilo de UI.
6. **Agregación O(n²) de padres:** `decks()` recorre con
   `decks.iter().position` dentro de un bucle por mazo
   (`crates/core/src/store/mod.rs:110-126`). Con pocos mazos no importa; si
   el árbol crece, un mapa id→índice es O(n).
7. **Tests con `sleep` fijo** (`crates/core/src/server/tests.rs:360`):
   esperan 20 ms a que algo ocurra. Capturador usa esperas con plazo y
   condición; mantenerlo.
8. **La ausencia de arnés de benchmarks.** Furiten no tiene criterion ni
   bancos `#[ignore]` (grep sin resultados). Capturador ya tiene
   `src/perf_bench.rs` y `[startup]` (`src/ui/run.rs:354`): no perder eso.
9. **Las constantes ajenas:** 2 s de debounce de sync, 60 s periódicos,
   150 ms de búsqueda, 10 s de retraso del actualizador y 500 tarjetas de
   listado (`apps/desktop/src/core/mod.rs:18`) son valores de furiten. Se
   copia la forma, no el número.

## 5. Medición propuesta

Sin medición no se justifica ningún candidato. Reutilizando `src/perf_bench.rs`,
las marcas `[startup]` y la metodología de `docs/lecciones-ecosistema.md` §4:

- **Contadores de diagnóstico (solo debug):** updates de UI por frame;
  eventos coalescidos/descartados; `poll` que devuelve `true` sin cambio
  visible; `wake_after` encadenados sin cambio; aciertos y fallos de `memo`;
  filas virtuales construidas por frame; ms de construcción de vista.
- **Bancos `#[ignore]`:**
  - construir la vista de galería con 200/1000 entradas, con y sin `memo`;
  - construir la lista del historial con 50/500/5000 entradas, virtualizada y sin virtualizar;
  - lote de 20 capturas contando updates por frame antes/después de coalescer;
  - arranque con `instant_changes` activado/desactivado en las raíces.
- **Regla de comparación:** baseline primero, misma metodología y mismo arnés,
  mediana/mínimo/máximo de varias pasadas. Nada de comparar contra números de
  furiten, que no se midió.

## 6. Fuentes

**Furiten (commit `455c79b8`, 2026-12-08):**
`AGENTS.md`, `README.md`, `PLAN.md`;
`crates/core/src/{server.rs, sync.rs, client.rs, cram.rs}`;
`crates/core/src/server/{web.rs, host.rs}`;
`crates/core/src/store/{mod.rs, queue.rs, schema.rs, syncing.rs, importing.rs}`;
`crates/core/src/hub/{link.rs, host/node.rs}`;
`crates/srs/src/lib.rs`;
`apps/desktop/src/{main.rs, app.rs, updater.rs}`;
`apps/desktop/src/core/mod.rs`;
`apps/desktop/src/ui/{mod.rs, cards.rs, review.rs}`;
`apps/desktop/src/updater/transport.rs`;
`apps/desktop/vendor/rune/crates/rune/src/perf_warn/{launch.rs, idle.rs}`;
`apps/desktop/Cargo.toml`.

**Capturador:**
`AGENTS.md`, `docs/lecciones-ecosistema.md`,
`docs/swarm-status.md` (sección «Ronda de rendimiento»),
`Cargo.toml`, `src/ui/run.rs`, `src/ui/settings_bridge.rs`,
`src/ui/history_panel.rs`, `src/gallery/view.rs`,
`src/gallery/thumbnails.rs`, `src/toast/clock.rs`, `src/perf_bench.rs`.

**Rune:**
- Furiten vendoriza Rune desde `77dd9132` (más el parche de parpadeo del cursor;
  `apps/desktop/Cargo.toml:16-18`).
- Capturador fija `a32440d3cf787e90bb9eafcf6618ea1b67eadfac`
  (`Cargo.toml`). Comprobado en su checkout local:
  `crates/rune/src/memo.rs:430` (`memo`),
  `crates/rune/src/el/virtual_rows.rs:105` (`virtual_rows`),
  `crates/rune/src/el/motion.rs:207` (`instant_changes`),
  `crates/rune/src/render/device/policy.rs:20` (`prewarm_gpu`, solo macOS).
  `perf_warn` no existe en a32440d: los medidores de launch/idle son de la
  revisión más nueva que vendoriza furiten.
