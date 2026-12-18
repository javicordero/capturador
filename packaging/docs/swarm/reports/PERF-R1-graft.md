# PERF-R1-graft — Patrones de workers de graft aplicables a Capturador

- **Tarea:** PERF-R1-graft (ronda de rendimiento, lectura de referencia).
- **Fecha:** 2026-12-11.
- **Repo estudiado:** `https://github.com/anomalyco/graft`, clon superficial en
  `C:\Users\Usuario\AppData\Local\Temp\opencode\research\graft`, commit
  `b4514343d61c1306d5278b4e62f929b6dcb92668` (2026-12-02, `Update README.md`).
- **Archivos leídos de graft:** `apps/desktop/src/worker.rs` (1390 líneas),
  `apps/desktop/src/state.rs`, `apps/desktop/src/main.rs`,
  `crates/git-core/src/git_exec.rs`, `crates/git-core/src/persist.rs`.
- **Contexto leído de Capturador:** `AGENTS.md`,
  `docs/lecciones-ecosistema.md` y la sección «Ronda de rendimiento» de
  `docs/swarm-status.md`.
- **Límite:** no se ejecutó cargo/test/build (regla de la tarea). Todo lo que
  sigue sale de leer código; no hay mediciones de graft ni de Capturador en
  este informe.

## 1. Arquitectura de graft, en corto

Un único hilo `graft-worker` (`worker.rs:26-38`) recibe `BgCommand` por un
`mpsc::channel` sin límite y devuelve `BgEvent` por otro canal. La UI drena los
eventos en `poll` una vez por fotograma (`worker.rs:41-64`, enganchado en
`main.rs:105-118`) y cada evento devuelve si cambió algo visible
(`worker.rs:67`). El worker ejecuta **un comando a la vez**
(`worker.rs:545-585`) y, cuando vigila un repositorio, usa
`recv_timeout(FS_TICK)` para atender también el debounce del watcher de
ficheros (`worker.rs:15-18`, `1319-1371`).

Lo que **no** tiene graft, y conviene decir antes de extraer nada:

- **No hay backpressure:** el canal es `mpsc::channel` sin cota
  (`worker.rs:27-28`, `state.rs:780-785`).
- **No hay cola con prioridad** ni cancelación por token: los comandos se
  ejecutan por orden de llegada.
- **No hay generación de worker:** `repo_generation` existe en el estado
  (`state.rs:564`) y se incrementa al cambiar de repositorio
  (`state.rs:868`), pero no se consulta en ningún sitio (grep en `apps`:
  solo declaración, inicialización e incremento).
- **No hay presupuesto de trabajo:** los únicos límites son
  `COMMIT_PAGE = 100` (`worker.rs:19-20`), el debounce de 400 ms y el tick de
  50 ms (`worker.rs:15-18`), y los timeouts de los subprocesos de git
  (`git_exec.rs:14-15`).
- **No hay medición** en `worker.rs`: ni contadores, ni marcas de tiempo.

Es decir: lo aprovechable de graft no es una arquitectura de colas más
avanzada que la de Capturador, sino un puñado de patrones de higiene del
handoff y del descarte de resultados obsoletos.

## 2. Patrones concretos

Leyenda: **Aplica** = hueco real en Capturador; **Parcial** = útil si se da
cierta condición; **Ya cubierto** = Capturador ya lo hace (se cita dónde);
**No copiar** = anti-patrón.

| # | Patrón (graft, archivo:línea) | Qué hace | Aplicabilidad a Capturador |
|---|---|---|---|
| 1 | `worker.rs:1-2`, `26-38`, `595-616` | Toda la E/S (carga del store, inspección del repo, git, GitHub) vive en el worker; la UI solo aplica eventos | **Ya cubierto.** `history_runtime.rs:1-11` documenta que la UI no llama a `History`; `settings_bridge.rs:146-156` escribe preferencias en un hilo propio. |
| 2 | `worker.rs:41-64` | Drena **todos** los eventos pendientes a un `Vec` antes de aplicarlos y acumula `changed \|= apply(...)`; un solo repintado por fotograma | **Parcial.** Capturador actualiza la UI por cada finalización (`history_panel.rs:62, 196, 282, 400`; `batch_actions.rs:181`). Si al medir salen varias actualizaciones por fotograma, agruparlas es el patrón. |
| 3 | `worker.rs:98-100`, `145-148`, `153-160`, `180-191` | Al aplicar un evento comprueba que siga siendo el vigente (ruta activa, fichero activo, commit seleccionado) y lo descarta si no | **Parcial.** Combina (`batch.rs:79-88`), pin (`pin.rs:305-338`) y miniaturas (`gallery/thumbnails.rs:50-68`) ya llevan generación. La lista del historial no: `history_panel.rs:30-33` descarta la petición nueva si `busy`, y `62-87` aplica el resultado sin ticket. |
| 4 | `worker.rs:101-112` | Conserva las selecciones por ruta de fichero al reemplazar el snapshot completo | **Ya cubierto.** `history_panel.rs:79-80` conserva la selección por id existente. |
| 5 | `worker.rs:196-206` | Al añadir páginas, evita duplicados por clave (sha) | **Parcial.** Aplica si el historial se pagina; hoy se relee la lista entera (`history_panel.rs:383`). |
| 6 | `worker.rs:227-233` | `Progress`: si el valor no cambió, no hay repintado | **Aplica (bajo).** Cualquier estado de progreso/busy de Capturador puede beneficiarse; es barato. |
| 7 | `worker.rs:15-18`, `554-584`, `1363-1370` | Watcher con ventana de silencio de 400 ms y `dirty/last_event`; el mismo bucle atiende comandos y vencimiento con `recv_timeout` | **No aplica hoy.** Capturador no vigila la carpeta de capturas; solo si se quiere refresco en vivo de PNG ajenos. Los valores 400/50 ms habría que remedirlos. |
| 8 | `worker.rs:1373-1389` | Ignora `target`, `node_modules`, `.git/objects`, `.git/index`: rutas que no cambian la vista o que se reescriben solas | **Ligado a 7.** Si algún día se vigila el directorio de capturas, hay que ignorar los PNG/índice que escribe la propia app o el watcher se retroalimenta. |
| 9 | `worker.rs:1198-1205` | Re-registrar el watcher es idempotente (`already_watching`) | **Buen patrón si se añade 7.** Hoy no hay watcher que deduplicar. |
| 10 | `worker.rs:19-20`, `682-695` | Paginación por `skip` + tamaño fijo (100) | **Parcial.** El historial carga todo de golpe; con muchos registros, una página inicial y «cargar más» acota latencia y memoria. |
| 11 | `git_exec.rs:14-18`, `286-302`, `306-329` | Todo subproceso tiene timeout; al vencer se hace `kill` **y** `wait` (reap); el progreso se sondea sin bloquear | **Parcial.** Solo si Capturador espera a un hijo (hoy reproduce sonidos y abre apps sin esperar). El patrón correcto es tiempo límite + reap siempre. |
| 12 | `worker.rs:1305-1317` | El waker se invoca solo si el envío del evento tuvo éxito | **Ya cubierto.** `pin.rs:307-336` despierta a las ventanas solo después de aplicar el resultado válido. |
| 13 | `worker.rs:1294-1303` | `run_with_progress` manda `Progress(None)` siempre al terminar, también con error | **Ya cubierto en lo esencial.** Capturador usa guards RAII para `busy` (`batch_actions.rs:183-190`; lección de `docs/lecciones-ecosistema.md` §2). Sirve de checklist: cualquier progreso nuevo debe limpiarse por guard. |
| 14 | `worker.rs:27-28`, `545-567` | Un solo worker serial, canal sin cota: un `clone`/`push` largo bloquea refrescos y diffs; los comandos obsoletos se acumulan y se descartan tarde | **No copiar.** Capturador ya separa por responsabilidad (combine, preferencias, pin, historial); no colapsar en un worker único. |
| 15 | `state.rs:801-806` + `persist.rs:38-59` | `save_prefs` escribe el JSON **en el hilo de UI** (temporal + rename, nombre fijo `store.json.tmp`) | **No copiar.** Capturador ya coalesce por ruta y escribe fuera de la UI (`settings_bridge.rs:140-156`). |
| 16 | `state.rs:564`, `868` | `repo_generation` se incrementa pero nunca se comprueba | **No copiar.** Una generación que no se consulta da falsa seguridad; auditoría de que cada ticket se valida (como `batch.rs:81-88` y `pin.rs:315`). |
| 17 | `state.rs:901-916` | Cada `request_refresh` reenvía `RefreshRepo` **y** `WatchRepo`, aunque el worker deduplica el segundo | **No copiar.** La idempotencia debe estar en el emisor, no solo en el receptor. |

## 3. Candidatos priorizados

Ordenados por impacto/riesgo/esfuerzo. Ninguno se implementó: la tarea es solo
lectura y este informe.

| Prioridad | Candidato | Impacto | Riesgo | Esfuerzo | Evidencia y condición |
|---|---|---|---|---|---|
| 1 | **Coalescencia «última gana» del refresco del historial + ticket de vigencia al aplicar** | Medio | Bajo | Bajo-medio | `history_panel.rs:30-33` descarta la búsqueda nueva si `busy`; `62-87` aplica sin comprobar que siga vigente. Comparar con `settings_bridge.rs:140-156` (mapa por ruta) y `batch.rs:81-88`. |
| 2 | **Agrupar finalizaciones en un solo update por fotograma** | Medio (a confirmar) | Medio | Medio | `worker.rs:41-64` frente a `panel.update` por finalización (`history_panel.rs:62, 196, 282, 400`). Medir primero cuántos updates por fotograma se dan con un lote de 20 capturas. |
| 3 | **Dedupe de progreso** (no repintar si el valor no cambió) | Bajo | Bajo | Bajo | `worker.rs:227-233`. |
| 4 | **Paginación incremental del historial con dedupe por id** | Medio con n grande | Medio | Medio | `worker.rs:19-20`, `196-206`, `682-695`; hoy `history_panel.rs:383` pide `list_newest_first()` completo. Medir con 50/500/5000 entradas antes de decidir. |
| 5 | **Watcher con debounce + rutas ignoradas** (solo si se quiere refresco en vivo) | Bajo (es función, no rendimiento) | Medio | Medio | `worker.rs:15-18`, `554-584`, `1373-1389`. Sin esta función no hay nada que optimizar. |
| 6 | **Auditoría de generaciones/tickets** | Medio (corrección) | Bajo | Bajo | `repo_generation` sin usar (`state.rs:564`, `868`) frente a los tickets que sí se comprueban en Capturador. |
| 7 | **Timeout + kill/reap para cualquier espera de hijo** | Bajo | Bajo | Bajo | `git_exec.rs:14-18`, `286-302`; solo aplica si aparece una espera de subproceso. |

## 4. Qué no copiar

1. **El worker único serial con canal sin cota** (`worker.rs:27-28`,
   `545-567`): head-of-line blocking y pila de comandos obsoletos. La
   separación por responsabilidades de Capturador es mejor; el patrón
   aprovechable es el drenaje por lote (nº 2), no el transporte.
2. **Guardar preferencias en el hilo de UI** (`state.rs:801-806`): es
   exactamente lo que el worker de preferencias de Capturador evita.
3. **Una generación que solo se incrementa** (`state.rs:564`, `868`): si no se
   comprueba en el apply, no protege de nada.
4. **Constantes ajenas**: 400 ms de debounce, 50 ms de tick y 100 commits por
   página son valores de graft; en Capturador habría que medirlos.
5. **Prioridades inexistentes**: graft no tiene cola con prioridad. En
   Capturador la prioridad ya existe donde importa (desalojo de miniaturas
   visible > seleccionado > LRU, `gallery/thumbnails.rs:148-172`); no hay nada
   que importar en ese eje.

## 5. Medición propuesta

Sin medición no se justifica ninguno de los candidatos. Propuesta mínima,
reutilizando `src/perf_bench.rs` y la metodología de
`docs/lecciones-ecosistema.md` §4:

- **Contadores de diagnóstico** (solo debug): comandos encolados por tipo,
  refrescos coalescidos/descartados, eventos aplicados por fotograma,
  resultados obsoletos descartados, llamadas a `update` por segundo y tiempo
  petición→aplicación (p50/p95).
- **Bancos `#[ignore]`**: refresco del historial con 50/500/5000 entradas
  (antes/después de paginar); lote de 20 capturas contando updates por
  fotograma (antes/después de agrupar); coalescencia de búsquedas rápidas.
- **Regla de comparación**: misma metodología y mismo arnés en las dos
  pasadas; reportar mediana, mínimo y máximo de 3 pasadas, no un valor único.

## 6. Conclusión

Graft confirma la dirección de Capturador (E/S fuera de la UI, resultados
obsoletos descartados, trabajo coalescido) y apenas aporta patrones nuevos:
drenaje por lote con `changed`, debounce de watcher con rutas ignoradas,
dedupe de eventos y paginación. Su mayor valor es como **contraste**: muestra
lo que pasa cuando no hay backpressure, prioridad ni generación comprobada.
Los dos huecos reales de Capturador que este estudio deja señalados son la
coalescencia/vigencia del refresco del historial y la agrupación de
finalizaciones por fotograma (a confirmar con medición).
