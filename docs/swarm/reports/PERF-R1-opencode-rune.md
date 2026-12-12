# PERF-R1-opencode-rune

Estudio de patrones de rendimiento en `anomalyco/opencode-rune` aplicables a Capturador.
Solo lectura: no se modificó Capturador ni ningún repo hermano, y no se ejecutó build ni
test en ninguno de los dos. Único archivo escrito: este informe.

## 1. Fuentes leídas

Clon temporal de solo lectura en
`C:\Users\Usuario\AppData\Local\Temp\opencode\research\opencode-rune`, commit
`9cd7400133986b5b88cc26c54683a32d1bdc587c` (2026-12-12,
`docs(upstream-sync): ledger Round 587 (UP-564..UP-565 ...)`). Hubo red; no hizo falta el
skill de navegación.

Documentos:

- `ARCHITECTURE.md` (267 líneas): capas, reglas estructurales, límites de tamaño.
- `AGENTS.md` (77 líneas): política del repo, guardrails de memoria y rendimiento.
- `docs/memory-and-performance.md` (111 líneas): invariantes por subsistema.
- `docs/fast-builds.md` (79 líneas): perfiles, sccache, límites `dyn`.
- `perf/README.md` y `strobe.json`: metodología del banco de arranque.

Código y configuración citados:

- `crates/session-view/src/images/budget.rs` y `budget/store.rs`
- `crates/session-view/src/timeline/{mod.rs,stamp_cache.rs,group_hash.rs}`
- `crates/opencode-ui/src/lib.rs`
- `crates/opencode-code-view/src/lib.rs`
- `crates/terminal/src/publish.rs`
- `crates/opencode-runtime/src/{catalog.rs,machines/pages.rs}`
- `crates/opencode-storage/src/machine/write_behind.rs`
- `features/terminal-surface/src/{retained.rs,grid/mod.rs,idle_detach/mod.rs}`
- `features/connect/src/picker_reads.rs`
- `features/files/src/markdown/cache.rs`
- `features/office/src/registry/bitmaps.rs`
- `apps/desktop/src/{tick.rs,lib.rs}`
- `apps/desktop/src/plugin_host/{runtime/first_screen.rs,runtime/boot.rs,ui/window_slots.rs,aux_windows/host.rs}`
- `apps/desktop/src/shell/{memory_reclaim/maintenance.rs,memory_reclaim/maintenance/media.rs,memory_reclaim/keep.rs,perf/mod.rs,perf/breakdown/mod.rs,view/session.rs,view/composer.rs}`
- `apps/desktop/src/session/pages/mod.rs`
- `apps/desktop/src/workspace/lifecycle/launch/trace.rs`

## 2. Patrones concretos

Cada patrón lleva un id para la tabla de aplicabilidad de la sección 3.

### A. Invalidación selectiva

- **A1. Caché de filas asentadas con clave estrecha.** Durante streaming,
  `virtual_rows` reconstruye cada fila montada por cada token. El cache guarda
  `(shape, ver_hash)` solo de filas históricas asentadas y las invalida por los límites de
  `transcript_changed_from` y stamps dinámicos, saltándose `row_height::shape`,
  `text_scan`, `group_hash` y el hashing del prompt completo.
  Ref.: `crates/session-view/src/timeline/stamp_cache.rs:1-10`; topes en
  `stamp_cache.rs` (`KEPT = 8`, `ROW_CAP = 256`, `ROW_REST_CAP = 64`).
- **A2. Versión de lista derivada de la proyección.** `let version = specs.generation` se
  pasa a `.virtual_rows_version(version)`: si la proyección no cambió, la lista no vuelve a
  recolectar claves.
  Ref.: `crates/session-view/src/timeline/mod.rs:433-437` y `:517`.
- **A3. Épocas estrechas en el catálogo.** `CatalogEpochs` separa linaje y coste para que
  una escritura de metadatos o de coste evite el rescaneo O(N) del catálogo.
  Ref.: `crates/opencode-runtime/src/catalog.rs:18-38` y `:227-235`.
- **A4. Generación y coalescencia por lista y por directorio.** `PickerReads` mantiene una
  generación por catálogo y ubicación; refrescar una lista no descarta la respuesta en vuelo
  de otra, y `rev` avanza en cada mutación.
  Ref.: `features/connect/src/picker_reads.rs:442-458`.
- **A5. Lectura no rastreada de estado ajeno.** `Tracked::untracked` se usa para consultar
  estado de otra sesión sin suscribirse a sus invalidaciones.
  Ref.: `crates/session-view/src/pickers/cache.rs:332`.

### B. Regiones retenidas

- **B1. Dos niveles: cáscara estructural + islas retenidas.** La terminal separa la cáscara
  (chrome, find, input, IME) proyectada con `rune::Selector` y corte temprano por igualdad,
  de islas `RetainedRegion` (`screen` + `scrollbar`) empalmadas con
  `Tx::invalidate_region` sin llamar a la raíz `App::view()`.
  Ref.: `features/terminal-surface/src/retained.rs:1-12`.
- **B2. Una región retenida por slot de ventana.** `window.bottom` y `window.right` tienen
  dueños `RetainedRegion` y máquinas explícitas de estado por borde.
  Ref.: `apps/desktop/src/plugin_host/ui/window_slots.rs:86-97`.
- **B3. Nunca envolver scroll, sticky ni input.** `session` y `composer-dock` se quedan en
  `region_with`, no en `RetainedRegion`: el empalmador retenido rechaza subárboles que
  cambian de bounds y anidar una región limpia `reusable` del cache de página envolvente.
  Ref.: `apps/desktop/src/shell/view/session.rs:47-50` y
  `apps/desktop/src/shell/view/composer.rs:127-130`.
- **B4. Panel de rendimiento en su propia isla.** El `PerfPanel` nativo se monta dentro de
  una `RetainedRegion` dedicada por borde.
  Ref.: `apps/desktop/src/shell/perf/mod.rs:197-198` y `:505-508`.

### C. Virtualización

- **C1. Overscan por presupuesto de viewport, no por número fijo de filas.** La lista usa
  `.virtual_rows(...)` con versión y `.virtual_overscan(BOTTOM_OVERSCAN, 0.25)`; el
  comentario explica que el default de Rune fuerza al menos 32 filas montadas y que una fila
  de chat puede medir varias pantallas.
  Ref.: `crates/session-view/src/timeline/mod.rs:463`, `:517-523` y `BOTTOM_OVERSCAN` en
  `:332`.
- **C2. Alturas conocidas para filas estables.** `.virtual_row_heights(...)` devuelve la
  altura ya medida de filas estables para que volver a una pestaña no monte una pantalla de
  estimaciones de 80 pt.
  Ref.: `crates/session-view/src/timeline/mod.rs:526-535`.
- **C3. Visor de código virtualizado en trozos de 128 líneas.** `SyntaxSessionPool` mantiene
  estado multilínea por trozos para que diffs de 50 000 líneas sigan suaves a 120 Hz.
  Ref.: `crates/opencode-code-view/src/lib.rs:1-6`.

### D. Presupuestos de memoria por recurso

- **D1. Presupuesto multidimensional y por nivel de actividad.** Píxeles decodificados,
  bytes codificados y markdown tienen topes separados, locales y globales, con niveles
  `Active`, `Rest` y `Parked`; el módulo coordina varios `MediaStore` para que N servidores
  no multipliquen el techo.
  Ref.: `crates/session-view/src/images/budget.rs:1-35` y `:46-132`.
- **D2. Suelo de un servidor aparcado.** `PARKED_PIXEL_BUDGET = 0` (suelta RGBA
  re-decodificable) y `PARKED_REF_BYTES_BUDGET = 1 MiB` (conserva bytes codificados para
  volver instantáneo).
  Ref.: `crates/session-view/src/images/budget.rs:89-99`.
- **D3. Nivel oculto más estricto.** En reposo oculto solo se conservan 1 MiB de refs de la
  sesión activa; el resto cae a cero.
  Ref.: `crates/session-view/src/images/budget.rs:132`.
- **D4. Tope global de bitmaps compartidos.** Los bitmaps de Office se cargan y expulsan
  contra un techo global de 32 MiB, no por documento.
  Ref.: `features/office/src/registry/bitmaps.rs:5`, `:29` y `:295`.
- **D5. Cachés acotadas con nivel de reposo.** `group_hash` guarda 8 sesiones, 256 detalles
  de parte por sesión y 64 en reposo; al vaciar se llama `shrink_to`.
  Ref.: `crates/session-view/src/timeline/group_hash.rs:21-25`.
- **D6. Candados de tamaño en compilación.** Los structs calientes fijan su tamaño con
  `const _: () = assert!(size_of::<T>() == N)`; nadie los engorda sin medir.
  Ref.: `crates/opencode-storage/src/machine/write_behind.rs:53`.

### E. Workers y backpressure

- **E1. Handoff de un solo snapshot pendiente.** El worker solo extrae un snapshot cuando la
  UI leyó el anterior; una pestaña oculta cuesta una extracción tras su último frame y nunca
  despierta a la UI.
  Ref.: `crates/terminal/src/publish.rs:1-12`.
- **E2. Coalescencia solo bajo presión medida.** Bajo lag sostenido (>18 ms) se agrupan
  snapshots visuales reemplazables en una ventana acotada de 16 a 33 ms, con histéresis de
  salida a 12 ms; la entrada de teclado y los comandos interactivos no se agrupan.
  Ref.: `crates/terminal/src/publish.rs:25-37`.
- **E3. Pools de tareas con nombre.** `opencode-fetch`, `opencode-write`, `bg-drop` y
  workers de ráfaga que se retiran al quedar ociosos.
  Ref.: `apps/desktop/src/lib.rs:545`.
- **E4. Write-behind como máquina explícita.** La escritura se difiere con payload boxeado y
  estado `Idle/Scheduled/Flushing/Closed`; la UI no espera al disco.
  Ref.: `crates/opencode-storage/src/machine/write_behind.rs:1-2`, `:44-53` y `:81-102`.
- **E5. Trabajo de arranque en worker tras el primer frame.** Las carpetas de plugins se leen
  en un worker después del primer frame; en headless se leen antes de dibujar.
  Ref.: `apps/desktop/src/plugin_host/runtime/boot.rs:124`.

### F. Cancelación por generación

- **F1. Época de conexión.** Una lectura de historial en vuelo de una conexión anterior se
  descarta al llegar: lleva la época y no toca el estado nuevo.
  Ref.: `crates/opencode-runtime/src/machines/pages.rs:167`.
- **F2. Generación por lista y ubicación.** Cada respuesta de catálogo lleva su generación;
  una respuesta vieja no pisa la nueva (ver A4).
  Ref.: `features/connect/src/picker_reads.rs:442-458`.
- **F3. Generación del cache de markdown.** El cache incrementa una generación en cada
  mutación y las alturas y la virtualización se invalidan contra ella.
  Ref.: `features/files/src/markdown/cache.rs:264-312`.

### G. Arranque y primer frame

- **G1. Primer frame decidido desde el estado de arranque.** Antes de arrancar ningún plugin
  se decide cuáles dibujan en el primer frame (según ruta, pestañas, pane abierto y
  contribuciones); el resto arranca después.
  Ref.: `apps/desktop/src/plugin_host/runtime/first_screen.rs:1-8`.
- **G2. Preview de arranque decodificado para el primer frame.** Si hay transcript guardado,
  se decodifica su preview antes de dibujar.
  Ref.: `apps/desktop/src/plugin_host/runtime/first_screen.rs:262`.
- **G3. Tick en cuatro fases con etapas declaradas.** `Ingest -> Derive -> React -> Persist`,
  con etapas nombradas y orden resuelto por dependencias, no por orden de registro.
  Ref.: `apps/desktop/src/tick.rs:1-8`, `:23` y `:63`.
- **G4. Marcas de arranque comparables.** `frame.first.presented` es la marca primaria; se
  registran además `main`, `window`, `input_ready`, `server` y `content_live`.
  Ref.: `apps/desktop/src/workspace/lifecycle/launch/trace.rs:166`.

### H. Liberación fuera del hilo de UI

- **H1. Cola serial de drops.** `drop_off_ui` envía el valor a una cola `bg-drop` de
  `rune::task::queue`: la UI no libera estado de tamaño proporcional ni crea hilos durante
  el swap, y en reposo no quedan hilos OS ociosos.
  Ref.: `crates/opencode-ui/src/lib.rs:44-60`.
- **H2. Uso sistemático en la limpieza de memoria.** Los buffers expulsados de media,
  páginas y caches se sueltan por esa cola.
  Ref.: `apps/desktop/src/shell/memory_reclaim/maintenance/media.rs:66-70`,
  `apps/desktop/src/shell/memory_reclaim/keep.rs:195` y
  `apps/desktop/src/session/pages/mod.rs:118`.

### I. Cachés y GPU

- **I1. Menos drawables en ventanas auxiliares.** Las ventanas auxiliares de plugins se
  limitan a 2 drawables `CAMetalLayer` en macOS; las principales conservan 3.
  Ref.: `apps/desktop/src/plugin_host/aux_windows/host.rs:395`.
- **I2. Residencia GPU separada de heap y RSS.** `memory.residency` (GPU lógica) no se
  mezcla con `heapLive` ni con la memoria privada del SO, y las filas fuera del allocador se
  reconcilan aparte.
  Ref.: `apps/desktop/src/shell/perf/breakdown/mod.rs:1-16`.
- **I3. N calientes + detach por inactividad.** La terminal mantiene montados el workspace
  activo y 4 MRU; los demás se desmontan tras 90 s ocultos.
  Ref.: `features/terminal-surface/src/idle_detach/mod.rs:27-31` y `:330-337`.

### J. Metodología de benchmarks

- **J1. El banco no compila: compara ejecutables.** Variantes `--base exe:A --head exe:B`,
  casos `first`, `first-desktop`, `first-new-build`, `cold`, `warm`, tamaños `small`/`big`
  y métrica primaria `launch.first_frame` (= `frame.first.presented`).
  Ref.: `perf/README.md:1-40`.
- **J2. Condiciones controladas.** En caliente se tocan todas las páginas del exe antes de
  medir; en frío se reemplaza el archivo por otro con los mismos bytes; pares balanceados.
  Ref.: `perf/README.md`, sección «What it needs».
- **J3. Spans anidados no se suman.** Cada fila nombra su span más ajustado; se exigen al
  menos 10 arranques fríos y 10 calientes con el mismo exe, tamaño, sesión y caché.
  Ref.: `perf/README.md`, sección «launch-spans.ts».
- **J4. A/B de PGO con tres builds del mismo commit.** `PGO-off`, perfil vigente y
  candidato; no se reemplaza el perfil sin verificación held-out contra los dos.
  Ref.: `perf/README.md`, sección «PGO A/B & held-out verification».
- **J5. Desglose de memoria solo al exportar.** Corre bajo demanda, con
  `Tracked::untracked`, claves `&'static str`, deduplicación de `Arc` y atomics por `TabSurface`.
  Ref.: `apps/desktop/src/shell/perf/breakdown/mod.rs:1-16`.
- **J6. Herramienta fijada.** `perf/package.json` fija `@hona/strobe` 0.44.1 para que el
  banco no dependa de la versión instalada.
  Ref.: `perf/README.md`, sección «The pinned strobe».

## 3. Aplicabilidad a Capturador

| Patrones | Veredicto | Por qué |
|---|---|---|
| A1, A2, A5 | **Sí** | Capturador ya usa `Tracked` y generaciones en combinar/captura; faltan stamps estrechos y versiones de lista para historial y galería. |
| A3 | **Condicional** | Solo si el catálogo de historial crece a miles de entradas; hoy el escaneo ya es incremental por (ruta, mtime, tamaño). |
| A4 | **Sí** | Las lecturas de miniaturas y rescans por carpeta se benefician de generación/coalescencia por clave. |
| B1, B2, B4 | **Condicional** | Las ventanas de Capturador son pequeñas; solo si un perfil muestra que reconstruir la raíz domina. Empezar por una hoja (reloj del toast o preview del pin), no por el panel entero. |
| B3 | **No** | Envolver scroll/input en regiones retenidas empeora; el propio opencode-rune lo evita. |
| C1, C2 | **Sí, donde la lista exceda el viewport** | Historial y galería sí; el panel flotante (pocas filas) no lo necesita. |
| C3 | **No** | Capturador no tiene visor de código ni diffs. |
| D1, D2, D5 | **Sí** | Capturador ya tiene tope (48 miniaturas, 0 en frío) y presupuesto del pin; faltan dimensiones separadas (RGBA decodificado vs PNG codificado), nivel de reposo más estricto y `shrink_to`. |
| D3 | **No aplica** | Es específico de `wasm32`; Capturador es nativo. |
| D4 | **No** | No hay Office ni bitmaps de documentos. |
| D6 | **Sí** | Candados `size_of` baratos en structs calientes (entrada de historial, miniatura, ticket). |
| E1 | **Sí, para previews** | Un solo snapshot pendiente por decode de preview evita trabajo duplicado; el patrón ya encaja con el worker de combinar. |
| E2 | **Condicional** | Solo con un consumidor lento medido; hoy los decodes son por lotes pequeños. |
| E3, E4 | **Sí** | Nombrar pools y extender el write-behind coalescido a caches de historial; preferencias ya lo usan. |
| E5 | **Ya hecho** | El arranque de Capturador difiere trabajo secundario a `on_ready` (ronda de rendimiento). |
| F1, F2, F3 | **Sí** | Extender la generación a preview del pin, rescans de historial y regeneración de miniaturas; ya existe en combinar, captura y galería (`items_generation`). |
| G1, G2 | **Condicional** | Decidir el primer frame desde el estado de arranque y pintar la última captura/preview antes de dibujar; medir primero. |
| G3 | **Sí como disciplina** | Capturador ya tiene `on_ready`; separar ingesta/derivación/reacción/persistencia ayuda a no mezclar IO con UI. |
| G4 | **Sí** | Adoptar marcas de arranque comparables y A/B sobre el mismo commit. |
| H1, H2 | **Sí** | Soltar buffers RGBA/PNG grandes (miniatura desalojada, PNG combinado descartado, buffer de escaneo) fuera del hilo UI. Bajo riesgo y bajo esfuerzo. |
| I1 | **No aplica** | Es específico de Metal/macOS; Capturador es Windows/Linux. |
| I2 | **Sí si se instrumenta** | Separar GPU de heap y RSS evita conclusiones falsas al medir. |
| I3 | **Sí, adaptado** | Mantener N previews calientes y soltar las frías tras un tiempo, en lugar de una caché ilimitada o todo-o-nada. |
| J1-J5 | **Sí, metodología** | Adaptable al arnés Rust ignorado de Capturador: A/B sobre el mismo commit, condiciones controladas, mediana/mín/máx y no sumar spans anidados. |
| J6 | **No** | No se usa strobe; el arnés es `cargo test --release` con benchmarks `#[ignore]`. |

## 4. Candidatos priorizados

| # | Candidato | Patrón | Impacto esperado | Riesgo | Esfuerzo |
|---|---|---|---|---|---|
| 1 | Soltar buffers grandes fuera del hilo UI | H1/H2 | Medio: elimina picos al desalojar miniaturas o descartar el PNG de un combine obsoleto | Bajo: solo datos `Send` de propiedad | Bajo |
| 2 | Presupuesto por dimensión + nivel reposo + `shrink_to` para miniaturas y previews | D1/D2/D5 | Medio-alto: menos pico de memoria y menos re-decodificación | Bajo-medio: hay que re-medir constantes | Medio |
| 3 | Virtualizar historial/galería con overscan por viewport y versión | C1/C2/A2 | Alto si las listas crecen; bajo si siempre son cortas | Medio: cambia montaje y foco | Medio |
| 4 | Generación en todo resultado asíncrono (pin, rescan, miniaturas) | F1/F2/F3 | Medio: evita aplicar resultados obsoletos y trabajo huérfano | Bajo | Bajo-medio |
| 5 | Handoff de un solo snapshot para decodes de preview | E1 | Bajo-medio: no duplica decodes cuando la UI va por detrás | Medio: concurrencia y descarte | Medio |
| 6 | Marcas de arranque + A/B de primer frame con la misma metodología | G4/J1-J4 | Medio: convierte el arranque en algo medible y comparable | Bajo | Bajo |
| 7 | Candados `size_of` y contabilidad `retained_bytes` | D6/J5 | Bajo: evita regresiones silenciosas | Bajo | Bajo |
| 8 | `RetainedRegion` en una hoja de alta frecuencia | B1/B2 | Incierto: solo si el perfil muestra reconstrucción de raíz | Alto: el empalmador rechaza contenedores y anidamientos | Alto |

## 5. Qué NO copiar

- **La política «No tests»** de `AGENTS.md` de opencode-rune. Capturador tiene suite y
  exige verde antes de commitear.
- **El techo de 200 MB, los allocadores y las constantes de GPU/Metal.** Son de una app de
  chat grande y de otro SO; en Capturador hay que remedir, no heredar.
- **`RetainedRegion` en contenedores de scroll, sticky o input.** El propio repo lo prohíbe.
- **`backdrop_blur` persistente y efectos GPU equivalentes.** En macOS desactivan la
  compresión AFBC y fijan slabs de blit; en general son coste sin beneficio claro aquí.
- **La dormancia de VMs de plugins JS y el `plugin_host`.** Capturador no tiene plugins JS.
- **El límite literal de 800 líneas por archivo** como regla. Capturador ya hizo sus
  divisiones; el número es del tamaño de aquel repo.
- **El pipeline completo de PGO/LTO, sccache multi-máquina y strobe.** Es infraestructura de
  build y de medición de otro proyecto; copiar la metodología, no la herramienta.
- **Las constantes concretas** (4 MiB, 24 MiB, 48 miniaturas, 90 s, 2 drawables): cada app
  debe remedirlas con su propio arnés y su propio hardware.
