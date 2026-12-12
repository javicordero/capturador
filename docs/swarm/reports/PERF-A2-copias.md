# PERF-A2 · Copias, clones y decodificaciones repetidas

- **Fecha:** 2026-12-11 · **HEAD:** `7b63569` · **Solo lectura:** no se ejecutó
  `cargo`, pruebas ni la aplicación; no se commiteó nada.
- **Base:** [`PERF-INV`](PERF-INV.md) ya inventarió las rutas críticas. Aquí no se
  repite el inventario: se auditan las **copias** dentro de esas rutas.
- **Etiquetas:** **C** = hecho comprobado leyendo el código (con `archivo:línea`);
  **H** = hipótesis de coste: magnitud estimada del código, **no medida** en esta
  tarea.
- **Método:** `rg` de `.clone()`, `to_vec`, `copy_from_slice`, `bytes()`,
  `to_rgba8`, `decode`, `load_from_memory`, `Arc` sobre `src/`; lectura de
  galería, portapapeles, panel/aviso, pin, historial, lote y combinar. Para las
  semánticas de Rune se leyó su checkout en
  `~/.cargo/git/checkouts/rune-*/a32440d/crates/rune-image/src/`.
- **Tamaños de referencia:** 1080p = 2,07 Mpx · 4K = 8,29 Mpx · 8K = 33,2 Mpx ·
  RGBA8 = 4 B/px · RGB8 = 3 B/px.

## 1. Resumen

1. **La misma captura se decodifica hasta 5 veces.** El PNG se codifica una vez
   y después lo vuelven a abrir: el portapapeles (decode completo a RGBA), el
   panel, la galería y el aviso (cada uno con su `ImageCache`), y el pin si se
   fija (decode completo antes de reducir).
2. **La galería paga O(n) por captura y O(n·m) por frame**, incluso aunque su
   ventana nunca se abra: `sync_gallery` reconstruye todo el lote en cada
   captura, y la vista llama `can_move` dos veces por frame, que clona el lote
   entero y compara ids con búsqueda lineal.
3. **El portapapeles vuelve a pasar por PNG→RGBA justo después de RGBA→PNG**, y
   además materializa dos DIB completos del mismo RGBA (7 B/px).

## 2. Frontera con PERF-INV

Ya cubierto allí y **no** se repite aquí: buffers del overlay y `PaintBuffer`
(≈5·w·h·4), ocultar ventanas + `DwmFlush`, encode de captura (161,5 ms medidos a
3840×4320), scan del historial (7,1 ms medidos con 50×1080p), arranque, idle y
los diez candidatos generales. Este informe añade el detalle de **qué se copia,
cuántas veces y en qué camino**, y propone alternativas concretas.

## 3. Hallazgos

### 3.1 Portapapeles

| ID | Hallazgo | Archivo:línea | Veces / camino | Coste estimado (H) | Alternativa | Riesgo | Tipo |
|---|---|---|---|---|---|---|---|
| A2-01 | El PNG que la captura acaba de codificar se decodifica entero otra vez a RGBA para el portapapeles. | `src/clipboard/windows.rs:211-215`; llamadores `src/ui/clipboard_output.rs:55-66`; origen `src/ui/capture_flow.rs:279-284,318` y `src/batch.rs:254-280` | 1 decode completo por publicación; además el mismo PNG se lee otra vez en `file_block` (`clipboard/windows.rs:218`) | 4K: PNG RGB8 24,9 MB → RGBA 33,2 MB (pico transitorio ~58 MB con el buffer RGB8 vivo). 8K: 99,5 → 132,7 MB | Pasar el RGBA ya decodificado desde el worker de captura (`Arc<[u8]>` / `Pixels::from_shared`) y usarlo para los DIB; conservar el decode como respaldo. Reutilizar los bytes PNG ya escritos para `file_block`. | Medio (propiedad entre hilos, vigencia, API de `publish`) | **C** (re-decode) + **H** (ms/MB) |
| A2-02 | Del mismo RGBA se materializan dos DIB completos (V5 32 bpp y 24 bpp) además del PNG. | `src/clipboard/windows.rs:56-60,116-176,219-226` | 2 escrituras completas por publicación: 4 B/px + 3 B/px = 7 B/px | 4K: 58,1 MB en `HGLOBAL` (33,2 + 24,9). 8K: 232 MB. Bucle escalar por píxel | Publicar solo `CF_DIBV5` (Vista+) y, si se conserva `CF_DIB`, derivarlo del bloque V5 sin releer el RGBA; acelerar el bucle con `chunks_exact`/SIMD | Medio (compatibilidad con consumidores antiguos de `CF_DIB`) | **C** |
| A2-03 | En Linux el portapapeles vuelve a decodificar el PNG a RGBA. | `src/platform/linux/clipboard.rs:106-115` | 1 decode por publicación; mismo patrón que A2-01 | Igual que A2-01 en la ruta Linux | Misma que A2-01: pasar el RGBA ya decodificado | Medio | **C** + **H** |
| A2-04 | `publish_paths` clona todas las rutas del lote en cada publicación. | `src/batch.rs:62-64`; `src/ui/clipboard_output.rs:59-63` | n `PathBuf` por captura publicada | 1000 capturas ≈ 0,1 MB por publicación | `Arc<[PathBuf]>` o iterador de `&Path` para usos síncronos; el worker puede recibir solo lo que necesita | Bajo-medio (lifetimes) | **C** |

### 3.2 Miniaturas: panel, aviso y galería

| ID | Hallazgo | Archivo:línea | Veces / camino | Coste estimado (H) | Alternativa | Riesgo | Tipo |
|---|---|---|---|---|---|---|---|
| A2-05 | Tres `ImageCache` independientes decodifican la misma captura: panel, galería y aviso no comparten caché. Rune deduplica por contenido solo **dentro** de una caché. | `src/panel_thumbs.rs:100`; `src/gallery.rs:103`; `src/toast/model.rs:119`; pedidos `src/panel_thumbs.rs:173`, `src/gallery/thumbnails.rs:112,203`, `src/toast/thumbs.rs:105` | Hasta 3 `file_scaled` de la misma ruta por captura (+1 decode completo del portapapeles +1 del pin si se fija) = hasta 5 lecturas/decodes del mismo PNG | Cada `file_scaled` lee el PNG entero a un `Vec` y lo infla por filas (Rune `image.rs:285-287`, `scaled.rs:233`): memoria acotada al destino, CPU de inflado completa. 4K → ~8 Mpx de inflado por petición | Una caché compartida entre superficies (misma clave ruta+`max_px`) o decodificar una vez en la captura y repartir el handle `Pixels` | Medio (el waker es por app; compartir caché cambia a quién despierta) | **C** (cachés separadas) + **H** (CPU) |
| A2-06 | El panel suelta todas sus miniaturas al ocultarse y las redecodifica al mostrarse; cada captura oculta el panel. | `src/ui/panel.rs:101-103` (trim a `COLD_BUDGET` = 0), `43-44` (warm + sync); `src/panel_thumbs.rs:134-176,193-213`; ocultar en `src/ui/capture_flow.rs:192-198` | Hasta 8 por mostrar (la tira enseña 5, el tope es 8) | 8 inflados de PNG por mostrar; memoria retenida 0 en frío, hasta ~3,6 MB en caliente (8 × 336² × 4 B a escala 3) | Conservar 1-2 entradas calientes o no vaciar hasta que haga falta memoria; caché por (ruta, mtime, tamaño) a nivel de proceso | Bajo (memoria en reposo) | **C** (vaciado) + **H** (coste) |
| A2-07 | El aviso vacía sus miniaturas al ocultarse y las vuelve a pedir en el siguiente push/show. | `src/toast/window.rs:102-108`; `src/toast/queue.rs:73-111,139-145`; `src/toast/thumbs.rs:81-115` | Hasta 4 tarjetas por show; fuera de sesión el push sustituye tarjetas y deja 1. Con capturas separadas >4,5 s (auto-dismiss) se redecodifica en cada una | Caja máxima 360×220 pt × escala (hasta 1080 px de lado) → hasta 4,6 MB por miniatura y ~18 MB con 4 tarjetas a escala 3 | Retener mientras la tarjeta viva (caducan a los 4,5 s igualmente) o compartir decodificación con el panel | Bajo | **C** + **H** |
| A2-08 | `Gallery::new` arranca con `shown: true`; si el `poll` de la galería no corre mientras no hay ventana, el primer `set_items` puede pedir hasta 48 miniaturas de golpe. | `src/gallery.rs:111`; `src/gallery/thumbnails.rs:139-152` | Hasta 48 decodes en el primer lote tras arrancar, antes de que `poll`→`set_window_visible(false)` deje la caché en frío | 48 inflados de PNG concurrentes; destino ≤48 × 200 KB ≈ 9,6 MB (más mips) | `shown: false` por defecto hasta que exista ventana o `poll` confirme visibilidad | Bajo | **H** (depende de si Rune corre `poll` sin ventana: hay que medirlo) |

### 3.3 Galería

| ID | Hallazgo | Archivo:línea | Veces / camino | Coste estimado (H) | Alternativa | Riesgo | Tipo |
|---|---|---|---|---|---|---|---|
| A2-09 | Cada captura reconstruye el lote entero de la galería aunque la ventana nunca se haya abierto. Hoy **ninguna** ruta llama a `gallery.open()`. | `src/ui/gallery_actions.rs:8-33`; llamador `src/ui/capture_flow.rs:316`; también `src/ui/session.rs:128,172,188` | Por captura/cambio: n `PathBuf` clonados, un `BTreeSet` de n ids y un `update` a la app | n=5000 → ~0,75-0,95 MB clonados y ~5000 `PathBuf` + 5000 nodos de árbol por evento | Saltar si la galería no está abierta (bandera del hub) y sincronizar al mostrarla; o enviar un delta / `Arc<Vec<Item>>` | Bajo | **C** (trabajo) + **H** (coste) |
| A2-10 | `set_items` construye un `BTreeSet` de ids y `sync_thumbnails` lo vuelve a construir de inmediato; además clona la selección y recorre todos los ítems. | `src/gallery/thumbnails.rs:48-62` (primer set) y `64-100` (segundo set en 74-78, `selected.clone()` en 79, retiene visibles 80-84, recorre 90-118) | 3 `BTreeSet` de n por captura (el de `gallery_actions` + estos 2), 2 clones de selección (hasta n u64), n iteraciones | n=5000 → ~15k inserciones de árbol + 2 × 40 KB de selección por captura | Calcular `retained_ids` una vez en `set_items` y pasarlo a `sync_thumbnails`; salir antes si `cache_limit()==0`; reconciliar por delta | Bajo | **C** |
| A2-11 | Para retener como mucho 48 miniaturas se puntúan y ordenan **todos** los ítems. | `src/gallery/thumbnails.rs:139-173` | Por sincronización visible: n tuplas, `sort_by_key` O(n log n) y `cache_priority` O(log n) por ítem | n=5000 → 5000 tuplas y ~60k comparaciones por sync | `select_nth_unstable`/heap de 48; no ordenar si n ≤ límite; prioridad incremental | Bajo | **C** + **H** |
| A2-12 | La vista llama `can_move` dos veces por frame; cada una clona el `Vec<Item>` completo y compara ids con búsqueda lineal (O(n·m)). | `src/gallery/view.rs:171-174`; `src/gallery/selection.rs:113-119`; `src/gallery/model.rs:152-186` (`ids.to_vec()` en 158, `selected.contains` en 153/171) | Por frame visible: 2 clones profundos de n `Item` (con sus `PathBuf`), 2 `ids.to_vec`, 4 `item_ids` y 2 recorridos O(n·m). Con “seleccionar todo”, m=n → O(n²) cada uno | n=5000, todo seleccionado → 12,5 M comparaciones por `can_move`, 25 M por frame, más 10k clones de `PathBuf` por frame | Decidir una vez por frame sin clonar: recorrer `items` con un `HashSet`/bitset de ids y comprobar si algún seleccionado tiene vecino no seleccionado en la dirección pedida. Si se conserva `apply_move`, usar `HashSet` y `Item.path: Arc<Path>` | Bajo | **C** (estructura) + **H** (tiempo) |
| A2-13 | `selected_ids()` se reconstruye 4-5 veces por frame. | `src/gallery/view.rs:123,171,172,173,174`; `src/gallery/selection.rs:13-19,131-137` | 4-5 `Vec<u64>` de longitud m por frame | n=5000 → ~200 KB/frame, ~12 MB/s a 60 fps | Cachear por generación/selección (dirty flag), o exponer iterador/`&BTreeSet` y filtrar en el consumidor; calcular una vez en `view` | Bajo | **C** |
| A2-14 | `Item` guarda `PathBuf`; cada clon de `Item` copia la cadena en el heap. Falta `Arc`. | `src/gallery/model.rs:20-30,156-186`; `src/gallery/thumbnails.rs:108,207`; `src/ui/gallery_actions.rs:23` | n copias por `set_items`; 2n por frame en `can_move`; 1 por miniatura retenida | n=5000 → ~0,75-0,95 MB por clone de lote | `path: Arc<Path>` (inmutable durante la vida del ítem): clonar pasa a refcount | Bajo-medio (toca pruebas; `file_name()`/`display()` por deref) | **C** |

### 3.4 Pin

| ID | Hallazgo | Archivo:línea | Veces / camino | Coste estimado (H) | Alternativa | Riesgo | Tipo |
|---|---|---|---|---|---|---|---|
| A2-15 | La preview del pin se decodifica a resolución completa y solo después se reduce a 1080. | `src/pin.rs:409-430` (decode 418, `thumbnail(1080,1080)` 421, `into_rgba8` 421/423, `from_rgba` 427); llamada `src/pin_runtime.rs:408-414` | 1 decode completo al abrir y 1 por cada re-decodificación tras desalojo LRU (`src/pin.rs:168-178,382-392`); hasta 6 previews vivas | Pico = imagen original: 4K RGBA 33,2 MB (8K 132,7 MB) + preview 4,6 MB. El PNG de captura es RGB8: decode intermedio 24,9 MB (8K 99,5) y `into_rgba8` añade la copia | Usar el decode escalado por filas de Rune (`ImageCache::file_scaled`) y conservar el `Pixels` resultante (`Image::pixels()`), o un downsampler por filas; como mínimo convertir a RGBA una sola vez al tamaño final | Medio (el pin depende de `Pixels` y la caché necesita waker/ventana) | **C** (decode completo) + **H** (pico) |

### 3.5 Historial

| ID | Hallazgo | Archivo:línea | Veces / camino | Coste estimado (H) | Alternativa | Riesgo | Tipo |
|---|---|---|---|---|---|---|---|
| A2-16 | Restaurar una entrada lee y verifica el mismo PNG **dos veces**, y luego lo decodifica entero al importarlo al lote. | `src/history_runtime.rs:309-318` (`restore_one`: `read_metadata` + `read_png`); `src/history/entry.rs:50-119,393-410` (ambos llaman a `read_verified`); `src/ui/history_panel.rs:180-190`; `src/batch.rs:312-320` | Por id: 2 lecturas completas + 2 CRC-32 + 1 decode RGBA; el PNG se escribe verbatim después | 4K: 2 × bytes del PNG leídos + 2 CRC + 24,9 MB decodificados (transitorio) por entrada; con 50 seleccionadas, ×50 | `read_verified` una vez y devolver `(entry, bytes)` (el struct `Verified` ya tiene ambos); añadir `Store::import_verified_png` que confíe en bytes ya verificados y lea dimensiones del IHDR o decodifique a un sink | Medio (contrato de verificación) | **C** |
| A2-17 | Importar un PNG externo al historial lo decodifica entero solo para validarlo. | `src/history/import.rs:37-40`; `src/history/png.rs:283-300` (`load_from_memory_with_format` en 291) | 1 decode completo por importación, además de leer el archivo entero (`fs::read`, 37) y escribir la copia (50) | 4K RGB8 24,9 MB (8K 99,5 MB) transitorios; contenedor y CRC ya validados antes | `parse_png_header` + `verify_png_container` (ya hechos) y validar el flujo comprimido decodificando a un sink o con `into_dimensions()`; decode completo solo si la política lo exige | Medio (un PNG con CRC válido y zlib corrupto pasaría la validación barata) | **C** |
| A2-18 | Cada importación recorre los dos directorios para el id máximo y reescribe el índice con un scan completo. | `src/history/import.rs:84,118-151` | Por importación: `read_dir` + `symlink_metadata` de todos los PNG/META + scan del historial + escritura atómica del índice | 5000 entradas → ~10k entradas de directorio y un scan O(n) por cada PNG importado | Cachear el id máximo (el scan ya conoce los ids) y añadir al índice en vez de reconstruirlo | Bajo | **C** (complejidad) + **H** |
| A2-19 | El escaneo clona la clave (`PathBuf`) y la entrada cacheada (checksum `String`) por cada entrada, en cada búsqueda/vista. | `src/history/scan.rs:289-292,321-323`; `search()`/`view()` hacen un scan por llamada (`src/history_runtime.rs:222-230,257-263`) | 2 clones por entrada y scan | 1000 entradas → 1000 `PathBuf` + 1000 `String` por scan; pocos bytes, pero es la ruta caliente de la UI | Comparar por referencia y extraer solo campos `Copy` (`PngHeader`) + `checksum.as_deref()`; insertar solo en el fallo de caché | Bajo | **C** |
| A2-20 | La vista previa de limpieza clona las entradas y hace búsquedas lineales repetidas por id. | `src/history/retention.rs:259-345` (`scan.entries.clone()` 263, `selectable` 273-279, `find`/`sum` 283-303 y 330-341) | Por preview; con k seleccionados, `ordered.iter().find` dentro de bucles → O(n·k) | 5000 entradas con muchos candidatos → decenas de millones de comparaciones por preview | `BTreeMap<id, entry>` una vez; acumular `selected_bytes` incrementalmente | Bajo | **H** |

### 3.6 Combinar y lote

| ID | Hallazgo | Archivo:línea | Veces / camino | Coste estimado (H) | Alternativa | Riesgo | Tipo |
|---|---|---|---|---|---|---|---|
| A2-21 | Combinar retiene todas las imágenes decodificadas y la salida al mismo tiempo. | `src/combine.rs:253-260` (decodifica todas), `267-269` (combina con todas vivas); `src/ui/batch_actions.rs:63-80` | 8×1080p → 8 entradas de 8,3 MB = 66,4 MB + salida 66,4 MB ≈ 133 MB de pico (más el RGB de A2-22 al importar) | El tiempo ya está medido en PERF-INV (320,2 ms el pipeline); el pico no | Reservar la salida tras la primera pasada y decodificar+pegar una entrada a la vez, soltándola después: pico salida + 1 entrada (≈74 MB a 8×1080p) | Bajo (se conserva orden y comprobación de dimensiones) | **C** + **H** |
| A2-22 | Cada entrada se convierte a RGBA con copia extra y la salida se zeroa antes de copiarla. | `src/combine.rs:478-486` (`into_rgba8`), `445-458` (`resize(length, 0)`), `170-175,316-321` (`imageops::replace`) | Por entrada: RGB8→RGBA (4/3 de copia); por salida: 1 pasada de ceros + 1 de copia | 8×1080p → ~16,6 MB extra al convertir entradas y 66,4 MB de ceros + 66,4 MB de copia en la salida | Decodificar directo a RGBA (o combinar en RGB8 y convertir una vez al final); saltar el zeroing cuando el layout cubre toda la salida | Medio (unsafe si se usa memoria sin inicializar; cambia el formato) | **C** |
| A2-23 | `DiskFs::encode` lee el PNG entero a un `Vec` antes de escribirlo. | `src/save_flow.rs:521-524` | 1 copia completa del PNG por captura guardada; hoy `save_flow::run` no tiene llamadores de producción (solo pruebas): el guardado real usa `batch::save_one`, que ya hace `io::copy` en streaming (`src/batch.rs:496-545`) | Bytes del PNG (1-10 MB) por captura | `io::copy` como `save_one`, manteniendo `create_new` + `sync_all` | Bajo | **C** (ruta sin uso) + **H** |
| A2-24 | Materializar la miniatura del aviso copia su RGBA en el hilo de UI. | `src/toast/capture.rs:38-52` (`to_rgba` en 40) | Solo al abrir una captura cuyo PNG ya no existe: 1 copia de hasta 4,6 MB | Hasta 4,6 MB en UI | Codificar desde el handle `Pixels` o hacerlo en worker | Bajo | **C** |

## 4. Top 10 por impacto

1. **A2-01 + A2-02 + A2-03 · Portapapeles.** Elimina 1 decode completo y 1 lectura del mismo PNG por captura; los DIB son 58 MB a 4K (232 MB a 8K). Empezar por reutilizar el RGBA; decidir `CF_DIB` después.
2. **A2-16 · Restauración del historial.** 2 lecturas + 2 CRC + 1 decode por entrada; con una selección de 50 es 50×.
3. **A2-15 · Pin.** Pico de la imagen original (33 MB a 4K, 133 MB a 8K) por cada preview y cada re-decode.
4. **A2-05 · Tres cachés de miniaturas.** Hasta 5 decodificaciones del mismo PNG por captura; la CPU de inflado se multiplica aunque la memoria esté acotada.
5. **A2-12 · `can_move` por frame.** 2 clones profundos del lote y O(n·m) por frame; con seleccionar-todo es O(n²).
6. **A2-09 · `sync_gallery` por captura.** O(n) de clones y árboles por captura para una ventana que hoy nunca se abre.
7. **A2-21 · Combinar retiene entradas y salida.** Pico ≈ 2× el tamaño de la salida a 8×1080p; alternativa de bajo riesgo.
8. **A2-17 · Import al historial.** Decode completo solo para validar; el CRC barato ya se hizo.
9. **A2-06 + A2-07 · Panel y aviso.** Cada ciclo ocultar/mostrar redecodifica sus miniaturas.
10. **A2-10 + A2-11 · `set_items`.** 3 `BTreeSet` y un sort completo del lote por captura.

## 5. Qué necesita medición antes de tocarlo

Nada de esto se midió aquí. Propuesta mínima, reutilizando lo existente:

| Qué | Por qué | Cómo |
|---|---|---|
| Decodes por captura y por ruta | Es la magnitud del punto 1 y 4 del resumen | Contador temporal en `Thumbs::sync`, `Gallery::sync_thumbnails`, `ToastStack::sync_thumbs` y `clipboard::publish` (ruta + tamaño pedido). Comparar con las peticiones reales. |
| ms y pico WS de `publish` a 1080p/4K/8K | A2-01/A2-02 | Extender `clipboard::tests::memory_probe_4k_dib` con marcas `Instant` y pico de memoria; repetir con y sin `CF_DIB`. |
| Pin: tiempo y pico al abrir 4K/8K, y tras desalojo LRU | A2-15 | Probe nuevo con `GetProcessMemoryInfo`; no hay bench hoy. |
| Frame de galería con 100/1000/5000 ítems y selección 0/1/todos | A2-12/A2-13 | Bench ignorado nuevo sobre `Runtime::new(Gallery::with_items(...), view, ...)`; medir también `set_items` con la ventana oculta vs visible. |
| ¿Corre `Gallery::poll` sin ventana? ¿Cuántas miniaturas pide la primera captura? | A2-08 | Arranque instrumentado: contar `file_scaled` antes del primer `set_window_visible(false)`. |
| Historial: restaurar 50×4K, importar 1 PNG, preview de limpieza con 5000 entradas | A2-16/A2-17/A2-20 | Extender `perf_bench::history_scan_50x1080p` o probe nuevo con tiempo y pico. |
| Combinar: pico WS con 8×1080p | A2-21 | El bench `perf_bench::combine_pipeline_8x1080p` ya mide tiempo; añadir pico de memoria. |

## 6. Falsos positivos revisados y microcopias

- **Clones de `Image`/`Pixels` no son copias de píxeles.** `Thumbnail.image.clone()`
  (`src/toast/thumbs.rs:69`), `state.rgba.clone()` (`src/pin.rs:262`),
  `thumb_image` (`src/ui/batch_actions.rs:307-311`) y `pixels_fit(...)` comparten
  el buffer: Rune guarda el RGBA en `Arc` (`rune-image/src/pixels.rs:226`).
- **Bien resuelto:** `block()`/`file_block()`/`dib_block()` escriben directo en
  el `HGLOBAL` sin `Vec` intermedio (`src/clipboard/windows.rs:32-60`); el RGBA
  se suelta antes de publicar (`242`); `save_one` copia en streaming
  (`src/batch.rs:496-545`); `import_image` evita re-decodificar
  (`src/batch.rs:335-350`); `restore_stream` libera cada entrada antes de la
  siguiente (`src/history_runtime.rs:292-306`); las previews del pin comparten
  RGBA por `Arc` (`src/pin.rs:75-180`).
- **Microcopias descartadas:** `dropfiles`/`path_lines` construyen un `Vec`
  pequeño y luego lo copian al bloque; `ToastStack::materialize_png` ya está en
  A2-24; el `checksum.clone()` de `history/import.rs:82` y el `Capture::clone`
  de `batch_actions.rs` son unos pocos bytes.