# PERF-R1-hex

Estudio de [anomalyco/hex](https://github.com/anomalyco/hex) como referencia de
rendimiento para Capturador. Fecha: 2026-12-11. Subagente PERF-R1.

## 1. Fuentes y método

- Repo clonado en `C:\Users\Usuario\AppData\Local\Temp\opencode\research\hex`,
  commit `3acd4fb` (`local api: POST /processing …`, cabeza de `dev` al clonar).
- Documentos leídos: `AGENTS.md`, `docs/perf.md`, `perf/overlays.md`,
  `perf/interaction.bench.ts`, `strobe.json` y los módulos citados abajo.
- Solo lectura: no se compiló ni se ejecutó Hex, y no se ejecutó nada en el repo
  de Capturador. Los números que aparecen son los que Hex publica en sus
  documentos; no son comparables con Capturador y aquí no se midió nada.
- `archivo:línea` se refiere al commit anterior. Las rutas sin prefijo son de
  Hex.

## 2. Patrones concretos

### 2.1 Estructura por módulos y presupuesto de tamaño

- `src/rune_ui.rs:12-79` es la raíz-fachada: declara los módulos de cada
  superficie (`history`, `captures`, `settings`, `paste_picker`,
  `meeting_capsules`, `capture_capsule`…) y comparte `Ui`, `Pane` y
  `Request`.
- Un panel grande se parte por responsabilidad: `src/rune_ui/history.rs:25-31`
  deja `actions`, `audio`, `heatmap`, `selection`, `stats` y `unified`;
  `src/rune_ui/capture_capsule/` separa `flow/`, `picker/`, `surface`,
  `ink`, `undo_ring`… y cada carpeta conserva su `tests.rs`.
- El tamaño no se deja a la disciplina: `scripts/code-shape.py:21-23` fija
  800 líneas no-test para avisar, 1 500 para fallar y 1 000 para tests; las
  excepciones viven en `scripts/file-size-exceptions.txt` y solo bajan.
- **Aplicabilidad**: Capturador ya hizo esta ronda (`settings_view`,
  `history`, `toast`, `gallery`…). Lo que falta es convertir el criterio en un
  script/test que impida que vuelvan a crecer, sobre todo `ui.rs`,
  `settings_view.rs` y `panel_view.rs`.

### 2.2 Render de listas

- La lista de History se acota antes de dibujar: `MAX_SEARCH_RESULTS = 200`
  (`src/history.rs:49`) y el buscador corta con `.take(MAX_SEARCH_RESULTS)`
  (`src/history.rs:837`). La vista recorre solo ese vector ya acotado
  (`src/rune_ui/history.rs:799-850`) y no vuelve a consultar el disco.
- `src/rune_ui/lists.rs:143-166`: `source_list` usa `focus_follows` y
  `select_at_once` selecciona al press "sin nada animado"; el cambio de fila y
  el detalle ocurren en el mismo frame.
- La identidad de fila es estable y no depende del índice:
  `TermRow { id, term, sounds_like }` (`src/rune_ui/vocabulary.rs:42-48`). Un
  callback creado para una fila borrada no puede alcanzar a otra.
- **Aplicabilidad**: galería y listas de Ajustes deben construir solo el
  snapshot acotado, con clave estable por id; el detalle debe cambiar en el
  mismo frame, sin transición.

### 2.3 Invalidación selectiva (revisiones y "changed")

- History guarda `revision: Option<u64>` (`src/rune_ui/history.rs:47-49`) y
  solo recarga si cambió la búsqueda o la revisión del store
  (`src/rune_ui/history.rs:260-267`). Las stats se releen solo si cambiaron
  las entradas o el interruptor.
- Captures compara `(captures::revision(), annotations::revision())` y el texto
  buscado antes de reescanear (`src/rune_ui/captures.rs:179-201`).
- El historial unificado añade un suelo de 5 s entre lecturas y hace el
  escaneo en un hilo (`src/rune_ui/history/unified.rs:228-256`).
- Las anotaciones exponen una revisión atómica y no reescanean más de una vez
  cada `RESCAN` de 5 s (`src/history/annotations.rs:21,234-262`).
- **Aplicabilidad**: panel (estado de Impr Pant/atajos), galería (archivos
  nuevos o borrados), Ajustes (permisos, micrófonos). Es el patrón que evita
  reescanear en cada tick de 250 ms.

### 2.4 Cachés

- Miniaturas de la galería de capturas: `MAX_THUMBS = 240`
  (`src/rune_ui/captures.rs:39`) con reloj de uso y desalojo de la menos
  reciente (`src/rune_ui/captures.rs:45-70`). La imagen se pide una vez y,
  mientras decodifica, la fila muestra nada: `thumbnail()` comprueba
  `is_ready()/error()` (`src/rune_ui/captures.rs:209-228`).
- `rune::ImageCache` se crea con el waker de la ventana
  (`src/rune_ui/paste_picker.rs:91`): decodifica fuera del hilo de UI y despierta
  al terminar.
- Memo de layout de una entrada: `BadgeLayout` conserva título fuente, estilo,
  ancho disponible, texto recortado y ancho medido
  (`src/rune_ui/capture_capsule/picker/badge_layout.rs:8-37`). Su test exige
  **cero** mediciones de texto en el segundo `get` con las mismas entradas
  (`…/badge_layout.rs:46-63`).
- Caché de escaneo por `(ruta, mtime)` reutilizada entre pasadas
  (`src/history/annotations.rs:126-177`) y caché de geometría de pantalla de 5 s
  (`src/rune_ui/meeting_capsules/screen.rs:344-370`).
- **Aplicabilidad**: Capturador ya tiene `MAX_CACHED_THUMBS = 48`; lo nuevo es
  (a) decodificar con `ImageCache` + waker en vez de bloquear, (b) memoizar
  layout/texto de etiquetas calientes (panel, HUD, fila de galería) con un test
  de "cero remediciones", y (c) reutilizar lecturas por mtime en el historial.

### 2.5 Trabajo por frame y CPU en reposo

- Tick adaptativo: 250 ms con trabajo activo, 2 s en reposo
  (`src/rune_ui.rs:111-114`). `needs_fast_tick` (`src/rune_ui.rs:769-791`)
  decide según pane visible, preparación de modelo, listado en curso, borrador,
  modal, playback o captura de atajo.
- `poll` solo consulta lo que la superficie visible necesita: OpenCode solo en
  Modes/Meetings, `output::poll` solo si el pane es Output, Meetings solo si su
  pane se muestra (`src/rune_ui.rs:1338-1368`).
- `draws_own()` devuelve `false` cuando no hay contenido GPU propio, para que
  Rune omita el envío GPU en polls ociosos sin cambios
  (`src/rune_ui/compositor.rs:63-106`).
- El HUD no dibuja cuando la animación está asentada: `active()` decide y
  `animating` se publica como atómico (`src/rune_hud/classic.rs:672-720`).
- Un poll que puede quedarse quieto devuelve `(changed, next_wake)` en vez de
  correr a 120 FPS: `step_trash` (`src/rune_ui/screenshot_thumbnail/trash_motion.rs:292-315`).
- **Aplicabilidad**: HUD (parar el bucle al asentarse), panel (tick 2 s en
  reposo), pin (no repintar mientras no cambie nada) y galería (no reordenar
  ni redecodificar si no cambió la revisión).

### 2.6 Deadlines de presentación en vez de hilos esperando

- `src/rune_ui/meeting_capsules/deadlines.rs:1-40`: los vencimientos son del
  estado de la vista; `tx.wake_after(due - now)` despierta la UI y no hay hilo
  parqueado. Cada `Pending` lleva generación para que un reemplazo cancele el
  trabajo viejo.
- El aviso de fallo (`src/rune_ui/live_text.rs:341-382`) usa un solo hilo de
  temporizador con `recv_timeout`: un deadline nuevo reemplaza al anterior y
  `hide_expired(deadline)` no oculta un aviso posterior.
- **Aplicabilidad**: expiración de toasts, auto-ocultar del panel, cuenta atrás
  del HUD y preview del pin. Sustituye sondeos por `wake_after` y una
  comprobación de generación.

### 2.7 Arranque

- `src/main.rs:140-145`: el dispositivo GPU y el pipeline de Rune se
  precalientan en un hilo **mientras corre el resto del arranque**; la primera
  ventana los toma y Rune los suelta si no se abre ninguna.
- `History::open_async` (`src/history/worker.rs:174` y siguientes) carga
  `history.json` en el hilo de retención; cualquier acceso antes de terminar
  espera en `ready`, sin carrera ni dictados perdidos.
- `on_visibility` reinicia el reloj del tick y pide un frame al volver a
  mostrarse (`src/rune_ui.rs:290-300`), en vez de mantener sondeos ocultos.
- **Aplicabilidad**: Capturador ya difiere limpieza y registro a `on_ready`.
  El siguiente paso es abrir historial/preferencias en worker con puerta de
  listo y probar `prewarm_gpu` si la revisión de Rune fijada lo expone.

### 2.8 Presupuestos de memoria y cotas duras

- History: 10 000 entradas, 16 KiB por texto, 16 MiB de texto total
  (`src/history.rs:43-49`) con poda explícita por entradas y por bytes
  (`src/history.rs:904-916`); el archivo se rechaza por tamaño antes de leerlo
  (`src/history.rs:277-287`).
- Historial de capturas: 500 entradas y 2 000 palabras temporizadas
  (`src/history/captures.rs:24-26,159`). Versiones de un dictado: 5.
- Dot scope del HUD: 96 columnas, 15 filas, 1 024 puntos
  (`src/rune_hud/dot_scope.rs:22-24`).
- **Aplicabilidad**: cada superficie de Capturador debería declarar su tope
  (miniaturas de galería, previews del pin, toasts, filas del panel) como
  constante con test del desalojo, no como crecimiento implícito.

### 2.9 Workers y concurrencia

- Canal acotado `sync_channel(1)` y coalescing: el worker drena los avisos
  pendientes con `while requests.try_recv().is_ok() {}` antes de escribir una
  vez (`src/history/worker.rs:88-105,145`).
- Hilos con nombre para poder leerlos en un perfil: `history-retention`,
  `hex-captures-scan`, `history-captures`, `hex-microphones`,
  `hex-capture-copy`, `capture-picker-windows`…
- Guarda de época: un resultado de paste picker se descarta si
  `next.revision <= s.view.revision` (`src/rune_ui/paste_picker.rs:97`), y las
  acciones llevan `epoch` para no aplicarse a una invocación posterior
  (`src/rune_ui/paste_picker.rs:139-169`).
- Listado de micrófonos bajo demanda al abrir el menú, en worker, con
  generación de ruta y un único listado en vuelo
  (`src/rune_ui/settings.rs:480-517`).
- **Aplicabilidad**: Capturador ya tiene worker de escritura coalescida y
  generaciones; lo reutilizable es el patrón "una sola petición en vuelo +
  generación + try_recv" para escaneos de galería/historial y para listados del sistema.

### 2.10 HUD: ventana, GPU y reloj

- El HUD se precalienta (`prewarm: true`) pero suelta la GPU tras
  `GPU_IDLE` (5 min; cero en macOS) o al ocultarse
  (`src/rune_hud.rs:781-791,862-872`).
- El primer frame se vigila con presupuestos explícitos: 1,5 s tras existir la
  superficie, 15 s para que exista, y backoff de 60 s que dobla hasta 30 min
  (`src/rune_hud/watch.rs:104-124`). Un hide de recuperación lleva el número
  de intento y la cuenta de presents para no ocultar un HUD posterior
  (`src/rune_hud/watch.rs:213-234`).
- La recolocación del HUD tiene su propio presupuesto: 8 reparaciones, espera
  de 150 ms que dobla hasta 3 s (`src/rune_hud/rehome.rs:12-19`).
- **Aplicabilidad**: HUD de Capturador (si aún se reconstruye en cada captura)
  y aviso flotante: presupuesto de primer frame + backoff, y liberar GPU al ocultar.

### 2.11 Medición

- Arnés nativo con strobe (`docs/perf.md`): dos variantes (`--base`,
  `--head`), arranques alternos, home privado, casos `idle`, `launch` e
  `interaction`; métricas primarias `cpu.work`, `launch.ready`, `ui.cpu` y
  secundarias `cpu.wakes`, GPU y memoria privada. Los casos de interacción
  clican por el árbol de accesibilidad y esperan la clave de la vista siguiente,
  no un tiempo fijo.
- Puertas deterministas, no umbrales de tiempo: los tests de `perf_tests.rs`
  cuentan mediciones de texto y exigen cero al reutilizar la caché
  (`src/rune_ui/capture_capsule/picker/perf_tests.rs:121-122,150-151`); el A/B
  del badge alterna caché fría/caliente en el mismo proceso
  (`…/perf_tests.rs:159-190`).
- Runtime offscreen para medir layout y paint sin ventana
  (`src/rune_ui/offscreen.rs:16-52`), y sondas nativas marcadas `#[ignore]`
  para no depender del escritorio en la suite normal.
- **Aplicabilidad**: extender `perf_bench` de Capturador con contadores
  deterministas (mediciones de texto, decodificaciones, reescaneos) además de
  tiempos; reportar p50/p10/p90/max y descartar warmup, como Hex.

## 3. Candidatos priorizados para Capturador

| # | Candidato | Superficie | Impacto | Riesgo | Esfuerzo |
|---|---|---|---|---|---|
| 1 | Decodificación asíncrona con `ImageCache` + waker y desalojo LRU de miniaturas | Galería, panel, pin | Alto | Bajo | Medio |
| 2 | Revisión + suelo de tiempo para refrescar solo cuando cambió el origen | Galería, panel, Ajustes | Alto | Bajo | Bajo |
| 3 | Contadores deterministas en el arnés (`cero remediciones`, decodificaciones) | Todas | Alto (evita regresiones) | Bajo | Medio |
| 4 | `wake_after` + generación para expiraciones (toasts, auto-ocultar, HUD) | Panel, HUD, toasts | Medio | Bajo | Medio |
| 5 | Memo de layout/texto de una entrada con test de cero mediciones | Panel, HUD, galería | Medio | Bajo | Bajo |
| 6 | Tick adaptativo (250 ms activo / 2 s reposo) y gating por pane visible | Panel, Ajustes | Medio | Medio | Medio |
| 7 | `release_gpu_when_hidden` / liberar GPU al ocultar HUD, pin y panel | HUD, pin, panel | Medio | Bajo | Bajo |
| 8 | Presupuesto de primer frame + backoff para HUD/aviso | HUD | Medio | Bajo | Medio |
| 9 | Apertura asíncrona de historial/preferencias en el arranque | Arranque | Medio | Medio | Medio |
| 10 | Script de forma de código (800/1 500) como test | Repo | Bajo | Bajo | Bajo |

Orden recomendado: 2 → 1 → 5 → 4 → 3. El 2 y el 5 son pequeños, medibles y sin
cambio de comportamiento; el 1 y el 4 tocan hilos y deberían ir con su prueba de
generación. El 9 necesita cuidado porque cambia el orden de arranque.

## 4. Qué no copiar

- **Constantes ajenas**: 240 miniaturas, 200 resultados, 10 000 entradas,
  16 MiB, 5 minutos de GPU o 1 024 puntos no son objetivos de Capturador.
  Copiar el patrón, remedir el número.
- **Dominio de Hex**: transcripción, modelos GGML/Metal, permisos TCC de macOS,
  AppKit, portal de Wayland, actualizador firmado… nada de eso aplica.
- **Tamaño y topología completas**: trasladar la arquitectura entera de Hex
  (cientos de módulos, `Ui` con decenas de paneles, `OnceLock` globales de
  ventanas) contradiría la división que Capturador acaba de hacer.
- **Hilos propios donde Rune ya despierta**: si `Tx::wake_after` cubre el caso,
  no añadir un hilo temporizador por superficie.
- **`release_gpu_after` de 5 min**: es una política de Hex para su HUD y su
  ventana de ajustes; en Capturador la ventana corta indica normalmente si
  liberar al ocultar.
- **Medidas de Hex como baseline**: los ms de `docs/perf.md` no valen como
  "antes" de Capturador; cada app necesita su propio baseline reproducible.

## 5. Límites de este informe

- No se ejecutó Hex ni Capturador; no hay mediciones nuevas. Los números
  citados son de la documentación de Hex.
- Las referencias `archivo:línea` son del commit `3acd4fb` y pueden moverse.
- Falta validar en Capturador qué API de Rune fijada expone `ImageCache`,
  `prewarm_gpu`, `wake_after` y `release_gpu_when_hidden`; si alguna no está,
  el candidato queda bloqueado sin tocar el resto.
