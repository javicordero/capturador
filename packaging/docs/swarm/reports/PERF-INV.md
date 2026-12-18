# PERF-INV · Inventario de rutas críticas de rendimiento

- **Fecha:** 2026-12-11 · **HEAD:** `7b63569` · trabajo de **solo lectura**:
  no se ejecutó `cargo`, ni pruebas, ni la aplicación; no se commiteó nada.
- **Fuentes:** el código de `src/` y los informes ya medidos
  [`BASELINE-perf`](BASELINE-perf.md), [`AFTER-perf`](AFTER-perf.md),
  [`W4-auditoria-rendimiento`](W4-auditoria-rendimiento.md),
  [`REV-11-rendimiento`](REV-11-rendimiento.md) y
  [`VERIFICACION-headless`](VERIFICACION-headless.md).
- **Etiquetas:** **CÓDIGO** = hecho verificado leyendo el código;
  **MEDIDO** = cifra publicada en un informe previo (no re-medida aquí);
  **HIPÓTESIS** = magnitud deducida del código sin medición.

## 0. Alcance: qué no es una ruta de rendimiento

- `src/startup.rs` **no es el arranque de la app**: es el inicio en sesión
  (valor `Run` de Windows o `.desktop` XDG). El arranque real es
  `src/main.rs:112` → `src/ui/run.rs`.
- `src/screenshots.rs` **no captura**: genera fixtures sintéticos para escenas
  headless y pruebas (`sample_rgba`, `sample_png`, `sample_batch`).
- Los números de informes anteriores son de otros commits/árbol. W4 y REV-11
  describían una app con más ventanas creadas al arrancar; el código actual
  arranca HUD, galería, aviso y Ajustes con `.windowless()`
  (`src/ui/run.rs:58,67,90,128`), es decir, **sin ventana nativa** hasta que se
  abren. No se equiparan sin volver a medir.

## 1. Tabla de rutas

| # | Ruta | Archivo:línea | Coste actual conocido | Instrumentación existente | Benchmark existente | Hueco de medición |
|---|---|---|---|---|---|---|
| 1 | Arranque del proceso → primer frame | `src/main.rs:112,136,143`; `src/ui/run.rs:12-13,34,98-105,210-227,350` | **MEDIDO** `[startup]`: preferences 0 ms (0–7), ventana 15 ms (14–26), on_created 7 ms (6–8), primer_frame 24 ms (23–35) → suma 47 ms, pared 57 ms (5 arranques). **MEDIDO** headless: gpu init 193,4 ms, first frame 7,0 ms, pared ~350 ms. **CÓDIGO**: se construyen 5 apps Rune (panel con ventana; HUD, galería, aviso y Ajustes diferidas), la bandeja y el host de pins antes del primer frame. | `[startup]` con `CAPTURADOR_DIAG=1` (y `CAPTURADOR_DIAG_FILE`); perfil propio de Rune en stderr (`gpu init`, `first frame`). | Ninguno. | Pared real con ventana **desde el inicio del proceso** (las marcas empiezan dentro del closure); desglose por app/ventana; init de GPU en la ruta con ventana; carga de preferencias separada (E/S, JSON, registro del instalador). |
| 2 | Primer frame del panel | `src/ui/run.rs:24-52,199-231`; `src/ui/panel.rs:136-147,192-222,224-260`; `src/ui/session.rs:56-90` | **MEDIDO** ventana 15 ms y on_created 7 ms. **CÓDIGO**: `on_created` hace `set_panel_no_activate`, arranca el diagnóstico de clics, `place_panel` (place + update anidado → `sync_panel_height` = `fit_client_size` + `round_window`; `anchor_panel` = display/scale + `set_position`) y `sync_hud` (esquema de color en ≤5 ventanas + updates de galería, aviso, HUD y bandeja). | Marcas `ventana`/`on_created`/`primer_frame` (agrupadas, sin desglose interno). | Ninguno. | Tiempo de render/layout del primer frame del panel (no hay marca dentro de la vista) y coste de `sync_hud`. |
| 3 | Ocultar ventanas + esperar compositor antes de capturar | `src/ui/capture_flow.rs:210-220`; `src/platform/api.rs:172-206`; `src/platform/windows/window.rs:49-96,179-190`; `src/platform/windows/frame.rs:123-132` | **CÓDIGO**: en el **hilo de UI**: por ventana `DwmSetWindowAttribute(on)` + `ShowWindow(SW_HIDE)` + atributo off (hasta 3: panel, HUD, galería) y **un** `DwmFlush`. **HIPÓTESIS** (W4 §3, estimación): ~50–67 ms en el peor caso a 60 Hz; nunca medido. | Marcas externas `t_hide_start`/`t_hide_done`/`t_flush_start`/`t_flush_done` (`CAPTURADOR_DIAG=1`). | Ninguno. | Tiempo real de ocultación por ventana y del `DwmFlush`, con 0–3 ventanas visibles. |
| 4 | Snapshot del escritorio virtual + overlay de región | `src/platform/capture/windows/overlay.rs:1212-1281,1322-1360,1427,1470-1487,1614`; `src/platform/capture/mod.rs:436-500`; `src/platform/capture/limits.rs:12-27` | **CÓDIGO**: un `BitBlt` del rectángulo virtual completo a un DIB BGRX; copia a un segundo DIB atenuado; oscurecido in place; el primer frame compone el cliente entero en `PaintBuffer` y lo blitea antes de `ShowWindow`; el `PaintBuffer` **nunca encoge** (tras el primer frame retiene un frame completo); al soltar, el recorte de la selección genera un tercer buffer RGBA. Memoria documentada: **≈5·w·h·4** incluyendo la superficie DWM; `MAX_SNAPSHOT_BYTES` = 128 MiB **por** DIB, sin tope agregado (a 4K, ~640 MiB teóricos). | Marcas `t_entry`, `t_metrics`, `t_snapshot`, `t_dim`, `t_resources`, `t_create`, `t_first_paint`, `t_show`, `t_activate`, `t_update`, `t_loop`, `t_teardown`, `t_destroy`, `t_crop`; contadores de mensajes y de `WM_MOUSEMOVE` que repintaron (`CAPTURADOR_DIAG`). | Ninguno. | Tiempos por marca en hardware real a 1080p/4K/8K; pico de memoria agregado; coste por `WM_MOUSEMOVE`. |
| 5 | Codificar PNG de la captura | `src/platform/capture/pixels.rs:146-199`; `src/batch.rs:254-301`; `src/ui/capture_flow.rs:277-283` | **MEDIDO** (AFTER): encode de 3840×4320 = **161,5 ms** (≈50 % del pipeline de combinar). **CÓDIGO**: `Level(3)` + `Adaptive`; si la imagen es opaca, recorre todos los píxeles y construye un `Vec` RGB (3/4 del tamaño) antes de codificar; escribe con `BufWriter` y hace `sync_all` en el worker de captura. **MEDIDO** (CAP-PNG-01, tamaño de archivo): −71–74 % en texto, −32–44 % en UI real, −12–24 % en foto. | Ninguna en producción. | `perf_bench::combine_pipeline_8x1080p` (fase encode, solo el combinado 3840×4320); `batch::tests::perf_bench_import_paths_3840x4320`. | Encode de **una** captura 1080p/4K real; coste del escaneo de opacidad + copia RGB; coste del `fsync`. |
| 6 | Decodificar el mismo PNG varias veces | `src/clipboard/windows.rs:202-243`; `src/gallery/thumbnails.rs:112,203`; `src/panel_thumbs.rs:173`; `src/toast/thumbs.rs:105`; `src/pin.rs:409-430`; `src/history/import.rs:30-60`; `src/batch.rs:312-333` | **CÓDIGO**: una captura feliz puede decodificar el mismo PNG al menos para: portapapeles (RGBA completo con `into_rgba8`), miniatura del panel, miniatura de la galería y miniatura del aviso; más el pin si se fija. **HIPÓTESIS**: 2–5 decodificaciones del mismo archivo por captura, en workers distintos. | Ninguna. | Ninguno específico. | Contarlas y medirlas; decidir caché compartida o pasar píxeles entre etapas. |
| 7 | Combinar 8×1080p | `src/combine.rs:131-190,209-270,478-487`; `src/ui/batch_actions.rs:69-84,177-190` | **MEDIDO** (AFTER): total **320,2 ms** (decode+combine 95,2; encode 161,5; import 62,9). **CÓDIGO**: las 8 imágenes decodificadas se retienen todas en `images` mientras se construye la salida (66 MB de entradas + 66 MB de salida), después se codifica y se importa. El hilo de UI solo marca `busy` y aplica el informe. | Ninguna. | `perf_bench::combine_pipeline_8x1080p` (ignorado); `batch::tests::perf_bench_import_paths_3840x4320` (ignorado). | Pico de memoria del pipeline; fase de UI; layout Grid; lotes >8; A/B de combinar incremental. |
| 8 | Historial: escaneo, búsqueda y apertura | `src/history/scan.rs:153-260,269-360`; `src/history/png.rs:66-140`; `src/history/recovery.rs:51-130`; `src/history_runtime.rs:130-155,216-228`; `src/ui/history_panel.rs:34-95,140-230` | **MEDIDO** (AFTER): scan de 50×1080p en frío **7,1 ms**, caliente 5,8 ms (antes 500,9 ms). **CÓDIGO**: `search()` y `view()` hacen un `scan()` completo por llamada; `History::open` verifica el CRC-32 de cada PNG entero una vez por proceso (recover); al aplicar resultados, `history_selected.retain(... entries.iter().any ...)` es O(seleccionados × entradas) en el hilo de UI. **HIPÓTESIS**: con 1000 entradas el scan crece lineal y el retain puede ser cuadrático. | Ninguna. | `perf_bench::history_scan_50x1080p` (ignorado). | Escalado del scan (500/1000/5000); coste de `History::open`/recover; tiempo de búsqueda y del retain en UI. |
| 9 | Galería | `src/gallery/thumbnails.rs:64-137,139-187,189-234,236-260,294-300`; `src/gallery/view.rs:71-95,119-174,346-430`; `src/gallery/selection.rs:13-20,113-122`; `src/ui/gallery_actions.rs:8-30` | **CÓDIGO**: `sync_gallery` reconstruye `Vec<Item>` (clona cada `PathBuf`) en cada captura y `set_items` → `sync_thumbnails` reconstruye el `BTreeSet` de ids, clona la selección, puntúa y ordena todos los ítems, **incluso con la galería oculta** (el tope es 0 pero el recorrido sigue). La vista llama `selected_ids()` varias veces por frame y `can_move()` dos veces; cada `can_move` clona el `Vec<Item>` completo. Caché 48 visibles / 0 en frío. En el hub actual ninguna ruta llama a `gallery.open()`, así que ese coste se paga por una ventana que puede no mostrarse nunca. **HIPÓTESIS**: O(n) por captura y O(n) con asignación por frame con lotes grandes. | Ninguna. | Ninguno. | `set_items`/`sync_thumbnails` y frame de la galería con 100/1000/5000 ítems. |
| 10 | Miniaturas del panel y del aviso | `src/panel_thumbs.rs:56,134-190,193-213`; `src/ui/window.rs:55`; `src/toast.rs:179-187`; `src/toast/thumbs.rs:91` | **CÓDIGO**: panel 8 entradas y 0 en frío; aviso 8 miniaturas para ≤4 tarjetas. `Thumbs::sync` solo compara `(id, ruta, escala)` y delega la decodificación en Rune; clonar `Image` es barato. **HIPÓTESIS**: coste bajo; el riesgo es re-decodificar al alternar visibilidad. | Ninguna. | Ninguno. | Confirmar que no se re-decodifica al ocultar/mostrar panel o aviso. |
| 11 | Previews del pin | `src/pin_runtime.rs:338-350,399-402`; `src/pin.rs:75,85-180,289-300,409-430,439-475` | **CÓDIGO**: presupuesto de 6 previews (≤1080² RGBA, ≈28 MB); al desalojar, la vista pide re-decodificación en worker. `decode_preview` decodifica el PNG a **resolución completa** y solo después hace `thumbnail(1080)`: el pico es la imagen original (4K = 33 MB), no la preview. **HIPÓTESIS**: abrir varios pins grandes provoca picos y re-decodificaciones repetidas. | Ninguna. | Ninguno. | Tiempo y pico de memoria por pin 1080p/4K/8K; frecuencia de re-decodificación. |
| 12 | Preferencias | `src/preferences/store.rs:65-90,307-330`; `src/preferences/system.rs:58-90`; `src/ui/settings_bridge.rs:69-103,179-211,214-247,251-258` | **MEDIDO** (arranque): carga 0–7 ms (mediana 0). **CÓDIGO**: la carga de arranque ya no barre temporales (se difiere a un hilo) pero lee el registro del idioma del instalador en el hilo de UI (`installer_ui_language`); el guardado coalesce por ruta en un único hilo y cada escritura hace temporal + rename + `sync_all` + sincronización de directorio. **HIPÓTESIS**: ráfagas de ajustes siguen costando varios `fsync`; la lectura de registro en arranque, µs–ms. | Ninguna. | Ninguno. | Desglose de la carga en arranque frío y latencia/coste de guardado en ráfaga. |
| 13 | Idle / timers | `src/toast/clock.rs:111-149`; `src/gallery/thumbnails.rs:294-300`; `src/ui/printscreen_setting.rs:13,116-150`; `src/printscreen/state.rs:25,279` | **MEDIDO** (W4): 0,031 s de CPU en 95 s oculto (≈0,033 %) y 0,031 s en 65 s visible; WS 102,2 MB estable; 16 hilos; 511 handles; sin crecimiento. **CÓDIGO**: no hay timers propios; el aviso solo programa `wake_after` con tarjetas (120 ms con hover, 16 ms en desvanecido o el plazo), la galería devuelve no-op y la lectura de Impr Pant está limitada a 5 s y solo por evento, no periódica. No re-medido tras la ronda de rendimiento. | Ninguna. | Ninguno; muestreo manual con `Get-Process` (CSV en `docs/swarm/reports/measure-idle-*.csv`). | Repetir idle oculto/visible y con aviso visible en la versión actual. |

## 2. Cachés y topes (CÓDIGO)

| Caché | Tope | Clave | En frío | Lugar |
|---|---|---|---|---|
| Miniaturas del panel | 8 | `(id, ruta, escala)` | 0 | `src/panel_thumbs.rs:56`; `src/ui/window.rs:55` |
| Miniaturas de la galería | 48 | `(id, ruta, escala)` | 0 | `src/gallery/thumbnails.rs:20-22` |
| Miniaturas del aviso | 8 | `id` | se recorta al ocultar | `src/toast.rs:187`; `src/toast/thumbs.rs:91` |
| Tarjetas del aviso | 4 visibles | – | caducan a 4,5 s + 220 ms de desvanecido | `src/toast.rs:179-185` |
| Previews del pin | 6 (≈28 MB) | ruta | LRU | `src/pin.rs:75` |
| Caché de escaneo del historial | 1 metadato por id, sin tope explícito | `(ruta, mtime, tamaño)` | se conserva | `src/history/scan.rs:34-58` |
| Snapshot de captura | 128 MiB **por DIB**, agregado sin tope (≈5×) | – | se libera al terminar | `src/platform/capture/limits.rs:12` |
| Combinar | 256 MB de RGBA de salida; 32 entradas | – | – | `src/combine.rs:60-74` |
| Escritor de preferencias | 1 pendiente por ruta (coalescido) | ruta | – | `src/ui/settings_bridge.rs:135-211` |

## 3. Trabajo por frame y en idle (resumen)

- **Por frame, solo con superficies visibles:** la galería reconstruye `selected_ids()`
  varias veces y clona el lote en `can_move()` (`src/gallery/view.rs:171-174`,
  `src/gallery/selection.rs:13,113`); el panel reconstruye textos y claves con
  `format!` (`src/panel_view.rs:386-420`, `src/panel_view/thumbs.rs:30`).
- **Por captura (no por frame):** `sync_hud` + `sync_gallery` recorren el lote y
  actualizan todas las ventanas (`src/ui/session.rs:56-90`,
  `src/ui/gallery_actions.rs:8-30`).
- **En idle:** sin timers propios; el bucle se despierta por eventos, por el
  reloj del aviso si hay tarjetas o por el poll de la galería si se abre.
  W4 midió CPU ≈0; no hay re-medición posterior.

## 4. Instrumentación y benchmarks existentes

- `CAPTURADOR_DIAG=1` (+ `CAPTURADOR_DIAG_FILE`): marcas del overlay de región
  (`src/platform/capture/windows/overlay.rs:72-205,281-480`) y marcas externas
  de ocultar/compositor (`src/platform/windows/window.rs:176-190`) y de
  arranque (`src/ui/run.rs:337-360`).
- `CAPTURADOR_DIAG_HOTKEY`: diagnóstico de entrega de Impr Pant
  (`src/ui/hotkey_diag.rs:38-107`).
- `panel_click_diag`: diagnóstico de clics/visibilidad del panel
  (`src/panel_click_diag.rs`).
- Benchmarks ignorados: `perf_bench::combine_pipeline_8x1080p`,
  `perf_bench::history_scan_50x1080p` (`src/perf_bench.rs:116,180`) y
  `batch::tests::perf_bench_import_paths_3840x4320` (`src/batch.rs:1218`).
- Sondas ignoradas: `clipboard::tests::memory_probe_4k_dib`
  (`src/clipboard/windows.rs:340`), `startup::tests::manual_registry_roundtrip`
  (`src/startup.rs:662`) y
  `modes::tests::reg01_t7_real_virtual_rect_matches_monitor_union_probe`
  (`src/platform/capture/windows/modes.rs:1112`).

## 5. Diez candidatos por relación impacto/riesgo

Ordenados de mayor a menor prioridad. **M** = medido para esa magnitud;
**H** = hipótesis de código; **C** = hecho de código sin magnitud.

| # | Candidato | Evidencia | Impacto | Riesgo | Tipo |
|---|---|---|---|---|---|
| 1 | Reutilizar los píxeles ya decodificados de la captura al publicar el portapapeles, en vez de re-decodificar el PNG | `src/clipboard/windows.rs:202-215` | Elimina 1 decode completo + RGBA temporal por captura (4K: ~33 MB). W4 midió 104,3 → 72,9 MB de WS al evitar copias de DIB | Bajo-medio (pasar píxeles entre hilos) | **H** (tiempo); **M** (memoria de las copias DIB) |
| 2 | Reconciliar la galería por delta (o saltarla si la ventana no está abierta) en vez de reconstruir todos los ítems en cada captura | `src/ui/gallery_actions.rs:8-30`; `src/gallery/thumbnails.rs:64-137` | O(n) de clonado + BTreeSet + sort por captura; con 1000+ capturas crece con el lote | Bajo | **H** |
| 3 | Calcular `selected_ids`/`can_move` una vez por frame sin clonar el lote | `src/gallery/selection.rs:13,113`; `src/gallery/view.rs:171-174` | 2 clones completos del lote + varias asignaciones por frame con galería abierta | Bajo | **H** |
| 4 | Medir hide + `DwmFlush` con las marcas ya existentes y reducir ventanas ocultas o el trabajo en UI | `src/ui/capture_flow.rs:210-220`; `src/platform/windows/frame.rs:123-132` | Bloquea el hilo de UI antes de cada captura; W4 estimó ~50–67 ms en el peor caso | Medio | **C** (bloqueo); **H** (magnitud) |
| 5 | Reducir el pico agregado del overlay: reutilizar el DIB atenuado como back buffer o topar el agregado | `src/platform/capture/mod.rs:148-160`; `src/platform/capture/windows/overlay.rs:1427,1470-1487` | ~5·w·h·4 sin tope; a 4K ~640 MB teóricos y el `PaintBuffer` retiene un frame completo | Medio (F1-01) | **H** (pico real); memoria documentada en **C** |
| 6 | Acelerar los bucles de píxeles (oscurecido y recorte) con `chunks_exact`/SIMD y añadir un bench | `src/platform/capture/mod.rs:281-300`; `src/platform/capture/pixels.rs:31-110` | Un recorrido escalar por píxel a 4K/8K en cada captura; sin medir | Bajo | **H** |
| 7 | Combinar sin retener las 8 entradas y la salida a la vez; añadir bench de memoria y de Grid | `src/combine.rs:252-270` | Pico ≈ entradas (66 MB) + salida (66 MB) a 8×1080p; el tiempo ya se mide | Bajo | **M** (tiempo 320,2 ms); **H** (memoria) |
| 8 | Redimensionar durante el decode del pin en vez de decodificar entero y después `thumbnail(1080)` | `src/pin.rs:409-430` | Pico de la imagen original (4K: 33 MB) por preview, repetido al desalojar | Bajo-medio | **H** |
| 9 | Reutilizar el último scan del historial entre `view`/`search` y sustituir el retain cuadrático por `BTreeSet::contains` | `src/history_runtime.rs:216`; `src/ui/history_panel.rs:79` | Hoy 7,1 ms/50 entradas; a 1000 crece lineal, y el retain es O(seleccionados × entradas) en UI | Bajo | **M** (50 entradas); **H** (escala) |
| 10 | Cerrar la instrumentación del arranque real y del primer frame (marca fuera del closure, desglose por app/ventana, render del primer frame) y diferir la lectura del registro del idioma del instalador | `src/ui/run.rs:12-13,34,98-105,210-227`; `src/preferences/system.rs:71-78` | Permite atribuir la pared real (57 ms medidos de marcas; ~350 ms headless) y quitar una lectura de registro del hilo de UI | Bajo | **M** (47/57 ms y 193 ms headless); **H** (resto del arranque) |

Nota final: los diez son mejoras de código o de medición; ninguno cambia el
comportamiento visible. Los números MEDIDO son de otros commits y no se
re-midieron en esta tarea; los candidatos HIPÓTESIS necesitan el benchmark que
la columna 7 de la tabla principal identifica como hueco.