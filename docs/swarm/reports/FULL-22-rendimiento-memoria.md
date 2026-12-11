# FULL-22 · Rendimiento y memoria

- **Fecha:** 2026-12-09
- **Alcance:** asignaciones y copias en captura (`src/capture.rs`, `src/capture_modes.rs`), codificación PNG (`src/batch.rs`, `src/capture.rs`), historial (`src/history.rs`, `src/history_runtime.rs`, uso en `src/ui.rs`), miniaturas (`src/panel_thumbs.rs`, `src/gallery.rs`, `src/toast.rs`), combinación (`src/combine.rs`, `src/edit_engine.rs`, `src/ui.rs`) y aviso flotante; límites de memoria declarados frente a los aplicados; posibles fugas; y qué cifras de rendimiento de `docs/plan.md` están medidas y cuáles no.
- **Contexto:** `docs/swarm/reports/W4-auditoria-rendimiento.md` (W4), `docs/swarm/reports/REV-11-rendimiento.md` (REV-11), `docs/swarm/reports/CAP-PNG-01.md`, `docs/swarm/reports/COMBINE-UI-01.md` y `docs/swarm/reports/HIST-RETENTION-01.md`. Cada afirmación previa se contrastó con el código actual; no se reutiliza ninguna sin comprobarla.
- **Método:** lectura estática completa de los módulos citados y búsquedas `grep`/`glob`; también se leyó el código de la dependencia `rune-image` fijada en `Cargo.toml` para verificar el comportamiento de `ImageCache` y de la decodificación escalada de PNG.
- **Restricciones:** revisión de **SOLO LECTURA**. No se ejecutó `cargo`, build ni tests, y no se lanzó la app. No se tocaron capturas reales, preferencias ni el registro. Las cantidades de memoria marcadas como *estimación* son aritmética a partir del código; no son mediciones.
- **Escritura:** solo este informe.

## Resumen

| # | Tipo | Severidad | Ubicación | Hallazgo |
|---|---|---|---|---|
| H-01 | Comprobado | Media-Alta | `src/ui.rs:2381-2461`; `src/batch.rs:230`; `src/capture.rs:764-772` | `combine_batch` corre entero en el hilo de UI y solapa varios presupuestos de 256 MB (entradas + salida + temporal RGB + re-decodificación del PNG). |
| H-02 | Comprobado | Media | `src/history.rs:199-222, 1311-1335, 1440-1449` | Cada `scan()` del historial lee y **decodifica entero** cada PNG; `view`/`search`/preview/limpieza lo repiten. W4 afirma «Cargar el historial no lee imágenes» y es falso. |
| H-03 | Comprobado | Media | `src/history_runtime.rs:248-269`; `src/ui.rs:713, 947, 974-985` | Restaurar acumula en RAM los bytes PNG de **todas** las entradas seleccionadas antes de importarlas; existe seleccionar todo. |
| H-04 | Comprobado | Media | `src/gallery.rs:321-322, 419-431, 459-462` | La LRU de 48 miniaturas no se cumple con selección múltiple (select-all): `wanted` incluye todas las seleccionadas y `evict_lru` no puede desalojarlas. Sigue abierto desde REV-11. |
| H-05 | Comprobado | Media | `src/batch.rs:230`; `src/clipboard.rs:306-310`; `src/history.rs:1448` | Tres decodificaciones de PNG no fijan `MemoryLimits`: quedan con el máximo por defecto de `image` (512 MiB), el doble del presupuesto de 256 MB que usa el resto del proyecto. |
| H-06 | Comprobado | Media | `src/capture.rs:720-724, 764-772` | Codificar en RGB8 asigna una copia RGB completa (3/4 del RGBA) y recorre el búfer dos veces; 25 MB por captura 4K y 192 MB en el tope de 64 Mpx. El plan cita el ahorro de bytes pero no el coste de tiempo medido. |
| H-07 | Comprobado | Media | `docs/plan.md:209-212`; W4:120-122 | El plan y W4 dicen que combinar «ya no codifica/decodifica PNG de más» y que corre en worker; el código actual codifica, importa y decodifica de nuevo, en el hilo de UI. |
| H-08 | Comprobado | Baja | `docs/plan.md:204-208`; W4:16-24 frente a W4:226-228 | Las cifras de reposo/arranque del plan son medidas antiguas: W4 final mide 61 ms de arranque y 20 hilos/519 handles, no 107 ms y 16/511. |
| H-09 | Comprobado | Baja | `src/capture.rs:2486-2490` frente a `148-158` | El comentario del tope dice «~4×», pero los docs del módulo y W4 documentan «~5×w·h·4» (incluye el back buffer de pintado). |
| H-10 | Comprobado | Baja | `src/capture.rs:737-742` | Comentario obsoleto: dice que `batch.rs` aún usa `PngEncoder::new`; ya usa `encode_capture_png` (`batch.rs:192`). El `#[allow(dead_code)]` también sobra. |
| H-11 | Comprobado | Baja | `src/history.rs:683-704` | La comprobación del límite de tamaño recalcula la suma de bytes seleccionados recorriendo todas las entradas en cada candidato: O(candidatos × entradas). |
| H-12 | Comprobado | Baja | `src/history.rs:825-876` | `execute_cleanup` conserva los bytes del PNG verificado y vuelve a leer el mismo archivo completo para el segundo CRC: 2 copias del PNG a la vez por candidato. |
| H-13 | Comprobado | Baja | `src/save_flow.rs:521-524, 531-545` | `DiskFs::encode` lee el PNG completo a un `Vec` antes de escribirlo; `write_new` ya recibe los bytes. |
| H-14 | Comprobado | Baja | `src/capture.rs:1514-1520, 1540-1586` | El back buffer de pintado crece al rectángulo sucio mayor y nunca se reduce; al crecer, el bitmap viejo sigue vivo hasta después de crear el nuevo (2× transitorio). |
| H-15 | Comprobado | Baja | `src/capture.rs:627-640, 670-680`; `src/edit_engine.rs:2224-2230` | Bucles byte a byte/píxel a píxel en rutas calientes (recorte, atenuado y combinación vertical/horizontal) en lugar de copias por fila o por `u32`. |

No se encontró una fuga de memoria confirmada: las cachés revisadas son acotadas (o lo serían con H-04), las entradas de `ImageCache` son `Weak` y se liberan al soltar el último handle, y el registro de pins y la reserva de raíz del historial se retiran al cerrarse. Los problemas reales son picos y trabajo evitables, no retención ilimitada.

---

## Hallazgos

### H-01 · `combine_batch` bloquea la UI y solapa varios presupuestos de memoria

- **Tipo:** Comprobado (flujo y código); la magnitud es estimación.
- **Severidad:** Media-Alta.
- **Archivo:línea:** `src/ui.rs:2381-2461` (2399-2403 combina, 2414-2427 codifica, 2428-2440 importa); `src/batch.rs:226-278` (230 decodifica); `src/capture.rs:764-772`; `src/combine.rs:29-31, 139-165`; `src/edit_engine.rs:323-339`.

**Evidencia**

- `State::combine_batch` se invoca desde la vista (`src/view.rs:181, 191, 202`) y es síncrono en el hilo de UI; su propio informe lo dice: «combina en el hilo de UI» (`docs/swarm/reports/COMBINE-UI-01.md:4`) y «Síncrono, sin hilos» (`:25`). No marca `busy` ni permite cancelar mientras dura.
- La secuencia completa en un solo hilo es: `combine_from_paths` decodifica **todas** las entradas a RGBA y mantiene ese vector vivo mientras construye la salida (`combine.rs:150-165`); luego `encode_capture_png` hace una copia RGB si la imagen es opaca (`capture.rs:766-771`); y por último `Store::import_png` vuelve a decodificar el PNG entero para validarlo (`batch.rs:230`).
- `MemoryLimits::default()` permite 64 Mpx y 256 000 000 B de RGBA (`edit_engine.rs:327-336`). El módulo de combinación documenta que la suma de entradas cabe en la salida (`combine.rs:29-31`), lo que acota **cada** etapa, no el agregado:
  - combinación: entradas ≤256 MB + salida ≤256 MB ≈ **512 MB**;
  - codificación: salida ≤256 MB + copia RGB ≤192 MB + bytes PNG ≈ **448 MB + PNG**;
  - importación: bytes PNG + imagen decodificada ≤192 MB (RGB8) ≈ **200-450 MB**.
- En el peor caso permitido por los límites, el proceso puede acercarse a **0,5-0,7 GB** en el hilo de UI (estimación aritmética, no medida). Siete capturas 4K (~58 Mpx) ya llenan el presupuesto: ~232 MB de entradas + ~232 MB de salida, más la copia RGB y el PNG al codificar; en debug eso son segundos de bloqueo.

**Propuesta**

1. Mover `combine_batch` a un worker como la captura (ya usa el mismo `busy` y un `Store` con `Mutex`), con resultado por `handle.update`.
2. Combinar de forma incremental: reservar la salida una vez y copiar cada entrada según se decodifica, soltándola después; el pico baja a salida + una entrada.
3. Sustituir la validación de `import_png` por lectura de IHDR + escritura, o pasarle las dimensiones ya conocidas, para no decodificar el PNG recién codificado.
4. Probar: con una captura de prueba grande, `combine_batch` no bloquea el hilo de UI y el contador de bytes vivos no supera salida + una entrada.

### H-02 · El historial decodifica entero cada PNG en cada pasada

- **Tipo:** Comprobado.
- **Severidad:** Media.
- **Archivo:línea:** `src/history.rs:199-222` (`scan`), `1311-1335` (`read_verified`), `1440-1449` (`inspect_png`); `src/history_runtime.rs:148-157, 166-178, 213-227`.

**Evidencia**

- `History::scan` recorre todos los ids y llama `read_verified` por cada uno (`history.rs:211-222`).
- `read_verified` hace `read_regular_file` (lee el PNG completo, `history.rs:1319-1330`) y `inspect_png`, que ejecuta `image::load_from_memory_with_format(raw, Png)` (`history.rs:1448-1449`): una decodificación completa de píxeles solo para obtener ancho, alto y validar.
- `HistoryService::view`, `search` y `list_newest_first` llaman a `scan` (`history_runtime.rs:167, 218, 154`); la vista previa de retención y la limpieza también (`history.rs:645`; `history_runtime.rs:437`). Tras borrar, `ui.rs:1163` vuelve a pedir `list_newest_first`, otra pasada completa.
- `History::read_metadata` (`history.rs:481-487`) también pasa por `read_verified`: pedir solo los metadatos de una entrada cuesta una lectura y decodificación completas del PNG.
- W4 dice «Cargar el historial no lee imágenes» (`W4:107`), pero el código lee y decodifica cada PNG. Lo que sí es cierto es que la vista no retiene píxeles: `ScanReport` solo guarda metadatos (`history.rs:1205-1210`).
- Memoria transitoria por entrada: bytes del PNG + imagen decodificada (hasta el máximo por defecto de `image`, ver H-05) ≈ decenas de MB por PNG 4K. El pico no crece con el historial, pero el tiempo sí es O(historial) y se paga en cada operación.

**Propuesta**

- Verificar con cabecera IHDR + CRC de chunks + checksum del sidecar sin descomprimir IDAT (la estructura y el CRC ya se comprueban en `verify_png_container`, `history.rs:1388-1438`). Mantener la decodificación completa solo en una operación explícita de «reparar/verificar a fondo».
- O cachear el resultado del `scan` por `(id, bytes, mtime)` para que `view`/`search`/preview no repitan el trabajo.
- Aplicar `image::Limits` derivados de un presupuesto propio al decodificador.

### H-03 · Restaurar el historial acumula todos los PNG seleccionados

- **Tipo:** Comprobado.
- **Severidad:** Media.
- **Archivo:línea:** `src/history_runtime.rs:248-257` (`restore_bytes`), `263-269` (`restore_report`), `651` (`RestoredCapture.bytes`); `src/ui.rs:713` (seleccionar todo), `947` (ids), `974-985` (bucle de importación).

**Evidencia**

- `restore_report` recorre todos los ids y acumula `RestoredCapture` con `bytes: Vec<u8>` completo en `report.restored` antes de devolver el informe (`history_runtime.rs:263-269`).
- La UI solo empieza a copiar los bytes al almacén después, en un bucle sobre `report.restored` (`ui.rs:981-985`), así que todos los PNG están vivos a la vez.
- `history_selected` puede llenarse con todos los elementos: `select_all_history` hace `self.history_selected = self.history_entries.iter().map(...)` (`ui.rs:713`), y la restauración usa exactamente ese conjunto (`ui.rs:947`).
- Estimación: N × tamaño del PNG. Con 200 capturas de 3 MB son ~600 MB; con capturas 4K de 10-30 MB, varios GB.

**Propuesta**

- Restaurar en streaming o por lotes: para cada id, leer, verificar, `import_png`, adoptar y soltar los bytes antes del siguiente.
- Si se quiere conservar el contrato «todo o nada» de `restore_bytes`, aplicar el límite opuesto: número máximo de ids o bytes acumulados, con error explícito.
- Probar con almacenes sintéticos: restaurar 100 ids mantiene el pico acotado a un PNG.

### H-04 · La LRU de 48 de la galería no se cumple con select-all

- **Tipo:** Comprobado por código (no reproducido en vivo en esta revisión).
- **Severidad:** Media.
- **Archivo:línea:** `src/gallery.rs:321-322` (wanted), `419-431` (evict), `459-462` (select_all); prueba existente `1576-1590`.

**Evidencia**

- `sync_thumbnails` construye `wanted = visible ∪ selected` (`gallery.rs:321-322`). Con Ctrl+A, `selected` es todo el lote (`gallery.rs:459-462`).
- `evict_lru` solo elige víctimas no visibles y no seleccionadas y hace `break` si no hay ninguna (`gallery.rs:419-431`). Tras un cambio de generación (nueva captura o escala), se piden miniaturas para todas las seleccionadas y no se puede desalojar ninguna: `MAX_CACHED_THUMBS = 48` (`gallery.rs:41`) deja de cumplirse y crece con el lote.
- La prueba `thumbnail_cache_is_bounded_and_reloads_a_scrolled_card` (`gallery.rs:1576-1590`) no cubre select-all; REV-11 ya lo reportó (`REV-11:14-30`) y sigue igual en el árbol actual.
- Magnitud: W4 midió ~61 KB por miniatura; 1000 seleccionadas son decenas de MB de mapa, más las imágenes vivas en `ImageCache`.

**Propuesta**

- Acotar `wanted` a `MAX_CACHED_THUMBS` con prioridad visible > seleccionada más reciente > LRU, y hacer que `evict_lru` pueda superar el tope aunque haya seleccionadas (la visibilidad manda).
- Añadir la prueba: 100 ítems, `select_all`, cambio de generación → `thumbnail_count() <= 48`.

### H-05 · Tres decodificaciones PNG no aplican límites propios

- **Tipo:** Comprobado.
- **Severidad:** Media.
- **Archivo:línea:** `src/batch.rs:230`; `src/clipboard.rs:306-310`; `src/history.rs:1448`; contraste con `src/combine.rs:348-355` y `src/edit_engine.rs:445-451`.

**Evidencia**

- `Store::import_png` valida con `image::load_from_memory_with_format(bytes, Png)` sin fijar límites (`batch.rs:230`).
- `clipboard::publish` decodifica el último PNG con `image::ImageReader::open(last).decode()` sin límites (`clipboard.rs:306-310`).
- `history::inspect_png` decodifica con `load_from_memory_with_format` sin límites (`history.rs:1448`).
- `image 0.25.10` aplica por defecto `max_alloc = Some(512 MiB)` (dependencia, `image-0.25.10/src/io/limits.rs:49-55`), el doble del presupuesto de 256 MB que sí usan `combine` (`combine.rs:348-355`) y `edit_engine` (`edit_engine.rs:445-451`).
- No hay una ruta demostrada de entrada maliciosa: los PNG vienen del propio Capturador o del historial propio. Pero cualquier PNG de hasta 512 MB decodificado en un worker (o en UI, en el caso de `import_png` desde `combine_batch`) puede provocar un pico no previsto por los demás topes del proyecto.

**Propuesta**

- Donde solo se necesitan dimensiones, usar `ImageReader::into_dimensions()` (lee IHDR, no píxeles) en lugar de decodificar.
- Donde sí se necesitan píxeles, fijar `image::Limits` con `max_alloc = 256 MB` (o el presupuesto que se decida) y rechazar con error legible.
- Prueba: un PNG sintético por encima del presupuesto debe devolver error, no asignar.

### H-06 · El codificador PNG hace una copia RGB completa y dos pasadas

- **Tipo:** Comprobado; los tiempos vienen de CAP-PNG-01/REV-14 (medidos en arnés externo, no re-medidos aquí).
- **Severidad:** Media.
- **Archivo:línea:** `src/capture.rs:720-724` (`rgba_is_opaque`), `764-772` (copia RGB y `write_image`).

**Evidencia**

- Para una imagen opaca (todas las capturas reales: el recorte fuerza alfa 255, `capture.rs:638`), `encode_capture_png` recorre el búfer para comprobar la opacidad y luego crea `Vec::with_capacity(rgba.len() / 4 * 3)` y copia píxel a píxel los tres canales (`capture.rs:766-771`).
- Coste extra: 3/4 del tamaño de la imagen. 4K = 24 883 200 B (~25 MB); el máximo de 64 Mpx = 192 MB. Es transitorio y corre en el worker de captura (`ui.rs:2600-2634`), no en UI.
- Tiempo: CAP-PNG-01 midió que `Level(3)+Adaptive` tarda entre ~3,6× (texto 4K) y ~6,5× (foto 1080p) más que el codificador anterior Fast, ~5,2-5,4× en UI real; foto 4K release: ~236-246 ms frente a ~43-67 ms (`CAP-PNG-01:31-51`; `REV-14:50-60`). En debug, CAP-PNG-01 avisa de foto 4K de ~4,6 s a ~5,2 s (`CAP-PNG-01:98-102`). El plan cita solo el ahorro de bytes (`docs/plan.md:130`), no este coste.

**Propuesta**

- Evitar la copia: codificar por filas convirtiendo a RGB en un búfer pequeño reutilizable, o mantener RGBA8 si el ahorro de bytes no compensa (medirlo con el arnés de CAP-PNG-01).
- Si se mantiene, al menos convertir con `chunks_exact(4)` y `extend_from_slice` por bloque de fila en lugar de por píxel, y reutilizar un búfer entre capturas.
- Decidir explícitamente el nivel de compresión según el perfil (debug/release) o documentar el retraso añadido al resultado de la captura.

### H-07 · El plan y W4 afirman que combinar ya no codifica/decodifica y corre en worker; no es cierto

- **Tipo:** Comprobado.
- **Severidad:** Media (documentación que describe una mejora inexistente).
- **Archivo:línea:** `docs/plan.md:209-212`; `W4:120-122`; `src/ui.rs:2414-2439`.

**Evidencia**

- El plan dice «**Corregido** ... combinar ya no codifica/decodifica PNG de más» (`plan.md:209-210`).
- W4 dice «Combinar: antes combinaba → codificaba PNG → lo volvía a decodificar en UI; ahora combina en worker y crea el `EditDocument` en el mismo worker. Se eliminan una codificación y una decodificación completas» (`W4:120-122`).
- El código actual: `combine_batch` combina en UI (`ui.rs:2399`), codifica en memoria (`ui.rs:2414-2427`) e `import_png` vuelve a decodificar (`batch.rs:230`). El editor al que aludía W4 ya no existe en el árbol (`src/editor.rs` no está) y COMBINE-UI-01 documenta la reimplementación síncrona (`COMBINE-UI-01.md:4,25`).

**Propuesta**

- Corregir plan y W4 (no se hace aquí: solo lectura) o resolver H-01 para que la afirmación vuelva a ser cierta. Mientras tanto, no presentar la combinación como optimizada.

### H-08 · Las cifras de reposo/arranque del plan están desfasadas

- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Archivo:línea:** `docs/plan.md:204-208`; `W4:16-24`; `W4:226-228`.

**Evidencia**

- El plan copia las cifras de la primera medición de W4: 107 ms de ventana nativa, 102 MB WS a ~410 ms, 16 hilos y 511 handles (`plan.md:204-208`).
- La medición final de W4, después de los cambios de portapapeles y galería, es: ventana nativa **61 ms**, WS **101,8 MB**, privada 105,0 MB, **20 hilos**, **519 handles** (`W4:226-228`). La sección 1 conserva 16/511 porque se tomó antes (`W4:20-23`).
- Ambas son medidas; el problema es que el plan cita la superada sin fecha de corte.

**Propuesta**

- Actualizar el plan con la medición final e indicar release/fecha, o citar ambas como «antes/después».

### H-09 · El comentario del tope de captura dice «~4×» y los docs «~5×»

- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Archivo:línea:** `src/capture.rs:2486-2490` frente a `src/capture.rs:148-158`.

**Evidencia**

- El comentario junto a `MAX_SNAPSHOT_BYTES` dice: «It caps *one* snapshot/DIB: `original`, `dimmed`, the RGBA output and the DWM redirection surface coexist, so the real aggregate peak is ~4× this» (`capture.rs:2486-2490`).
- Los docs del módulo incluyen además el back buffer de pintado y calculan ~640 MiB = ~5·w·h·4 (`capture.rs:148-158`). W4 también usa ~5× (`W4:54`).

**Propuesta**

- Unificar la cifra y el desglose en un solo sitio (docs del módulo) y referenciarla desde el comentario.

### H-10 · Documentación obsoleta del codificador en `capture.rs`

- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Archivo:línea:** `src/capture.rs:737-742`; `src/batch.rs:192`.

**Evidencia**

- El doc de `encode_capture_png` afirma que `Store::record` «still calls `PngEncoder::new` ... and should delegate here instead» (`capture.rs:737-741`) y mantiene `#[allow(dead_code)]` (`capture.rs:741`).
- `batch.rs:192` ya llama `crate::capture::encode_capture_png`, y CAP-PNG-01 fue el contrato que lo pidió.

**Propuesta**

- Retirar el `#[allow(dead_code)]` y actualizar el doc (tras el cambio, el aviso de dead code real volvería a verse si el helper deja de usarse).

### H-11 · Cálculo O(n²) del presupuesto de bytes en `plan_cleanup`

- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Archivo:línea:** `src/history.rs:683-704`.

**Evidencia**

- Por cada entrada candidata se recalcula `selected_bytes` recorriendo `selected.keys()` y buscando cada id en `ordered` con `iter().find` (`history.rs:685-703`): O(candidatos × seleccionados × entradas) en el peor caso.
- Con historiales de miles de entradas y una retención que seleccione la mayoría, son cientos de millones de comparaciones dentro de un worker; no bloquea la UI pero retrasa la vista previa.

**Propuesta**

- Mantener `selected_bytes` como acumulador incremental (sumar al insertar, en vez de recalcular), y un `BTreeMap<id, bytes>` en vez de `iter().find`.

### H-12 · `execute_cleanup` mantiene dos copias del PNG por candidato

- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Archivo:línea:** `src/history.rs:825-876`.

**Evidencia**

- `read_verified` devuelve `Verified { entry, png_bytes }` (`history.rs:1299-1303, 1370-1374`) y `execute_cleanup` conserva `verified` para comparar metadatos (`:840-852`).
- Acto seguido vuelve a leer el archivo completo con `read_regular_file` para recalcular el CRC (`:856-876`), mientras `verified.png_bytes` sigue vivo: 2× tamaño del PNG por candidato (la decodificación interna de `read_verified` es transitoria y no se retiene).

**Propuesta**

- Soltar o consumir `verified.png_bytes` antes de la segunda lectura, o calcular el CRC en streaming sobre el mismo archivo reabierto sin materializar el segundo `Vec`.

### H-13 · Guardado de archivos con copia completa en memoria

- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Archivo:línea:** `src/save_flow.rs:521-524` (`DiskFs::encode`), `531-545` (`write_new`).

**Evidencia**

- `DiskFs::encode` hace `fs::read(source)` (PNG completo a `Vec`) y `write_new` luego lo escribe. Es una copia evitable por archivo; en un lote de N se hace una a la vez, no todas.
- El tamaño está acotado por el PNG de una captura (≤128 MiB de DIB comprimido), así que no es un pico grave.

**Propuesta**

- Hacer `io::copy` de origen a destino con `create_new` y `sync_all`, conservando la lógica de colisión por nombre; el trait `SaveFs` de pruebas puede mantener la variante en memoria.

### H-14 · El back buffer de pintado no se reduce y duplica al crecer

- **Tipo:** Comprobado.
- **Severidad:** Baja (vive solo durante una captura; se libera al terminar el overlay).
- **Archivo:línea:** `src/capture.rs:1514-1520` (documentado «grows ... never shrinks»), `1540-1586` (`ensure`).

**Evidencia**

- `PaintBuffer::ensure` solo sustituye el bitmap si el nuevo rectángulo es mayor (`capture.rs:1555`), y al crear el nuevo mantiene el antiguo seleccionado y vivo hasta `DeleteObject` (`:1559-1571`): pico transitorio 2× del tamaño del buffer (hasta 128 MiB extra si el rectángulo llega al tope).
- No es una fuga entre capturas: `OverlayState` se destruye al final de cada `select_region` (`capture.rs:2610-2612`).

**Propuesta**

- Restaurar el bitmap anterior y borrar el viejo antes de crear el nuevo, o reutilizar el bitmap si el nuevo rectángulo cabe dentro del anterior aunque sea más pequeño. Opcional: reducir al finalizar el arrastre.

### H-15 · Bucles byte a byte/píxel a píxel en rutas calientes

- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Archivo:línea:** `src/capture.rs:627-640` (recorte BGRX→RGBA), `670-680` (atenuado), `src/edit_engine.rs:2224-2230` (combinación vertical/horizontal).

**Evidencia**

- `crop_dib_bgra_to_rgba` asigna `vec![0u8; out_len]` y luego escribe los 4 bytes de cada píxel con índices calculados a mano (`capture.rs:627-640`): un cero-inicializado del que se sobrescribe todo, más una multiplicación por píxel.
- `darken_dib_bits` procesa 4 bytes por iteración con `base.add(off)` (`capture.rs:670-680`); se haría igual de seguro con `chunks_exact_mut(4)` o `u32`.
- `combine_images` copia píxel a píxel con `get_pixel`/`put_pixel` (`edit_engine.rs:2224-2230`), mientras `combine_grid` usa `imageops::replace` (`combine.rs:209-214`). En 64 Mpx y perfil debug la diferencia es grande.

**Propuesta**

- Usar `as_chunks_mut::<4>()`/`u32` en el atenuado, `copy_from_slice` por fila en el recorte y `imageops::replace` por fila (o `copy_from_slice` de la fila útil) en la combinación.
- Medir con el arnés de CAP-PNG-01/REV-14, no en la app real.

---

## Lo que está bien (comprobado)

- **Miniaturas PNG escaladas de verdad:** Rune decodifica PNG en streaming por filas y remuestrea al tamaño pedido, sin materializar el RGBA completo (`rune-image/src/scaled.rs:2-3, 233-298`). Una miniatura de 224 px de una captura 4K no cuesta 33 MB.
- **Las cachés de imagen liberan al desalojar:** `ImageCache` guarda entradas `Weak` y los píxeles decodificados se liberan al soltar el último `Image` (`rune-image/src/cache.rs:117-119, 557-565`). La LRU de la galería, la del aviso y la del panel no dejan píxeles retenidos por el mapa interno de Rune.
- **Topes de miniaturas:** panel 8 (`ui.rs:55`, aplicado en `2474-2488`; prueba en `5520-5528`), aviso 8 (`toast.rs:130`, aplicado en `768-801`), galería 48 en scroll normal (`gallery.rs:41, 419-431`; prueba en `1576-1590`), tarjetas de aviso ≤4 (`toast.rs:122, 579-581`).
- **Pins:** el registro y el contenido se retiran en `on_window_released` (`pin_runtime.rs:459-480`), sin fuga por abrir/cerrar (coincide con REV-11).
- **Reserva de raíz del historial:** `RootClaim` elimina la raíz de `OPEN_ROOTS` en su `Drop` (`history_runtime.rs:1083-1105`), no crece sin límite.
- **Deshacer/rehacer del motor de edición:** guarda operaciones, no copias de píxeles (`edit_engine.rs:279`), así que no multiplica la imagen por cada paso.
- **Objetos GDI y DIB:** `Dib` y `PaintBuffer` restauran y borran bitmap/DC en `Drop` (`capture.rs:1493-1511, 1589-1607`); el lote guarda solo metadatos y rutas (`batch.rs:9-21`).
- **Reposo:** W4 midió 0,031 s de CPU en 95 s oculto (`W4:16-24`); el sondeo de la galería y el aviso no programan alarmas sin trabajo (`gallery.rs:639-642`; `toast.rs:1180-1215`).

## Límites declarados frente a aplicados

| Límite declarado | Dónde | ¿Aplicado? |
|---|---|---|
| 128 MiB por snapshot/DIB | `capture.rs:2490-2503` | **Sí, por búfer** (región, modos y picker: `capture_modes.rs:266, 1585`). El agregado (~5×, H-09) **no** está topado; es decisión registrada y descartada por el usuario (`W4:173-176`; `plan.md:219`). |
| 256 MB de RGBA por operación (`MemoryLimits`) | `edit_engine.rs:323-339` | **Parcial**: se aplica a la salida de combinación y al decodificador por entrada (`combine.rs:292-327, 348-355`), no al agregado del flujo (H-01) ni a las decodificaciones de H-05. |
| Galería: 48 miniaturas | `gallery.rs:41` | **No con select-all** (H-04); sí en scroll normal. |
| Panel: 8 miniaturas | `ui.rs:55, 2474-2488` | Sí, en el único llamador. El tope vive en `ui.rs`, no en `panel_thumbs.rs`. |
| Aviso: 8 miniaturas / 4 tarjetas | `toast.rs:122, 130, 768-801` | Sí. |
| Retención de historial: días, entradas, MB, conservar N | `preferences.rs:353-370`; `history_runtime.rs:844-853` | **Solo en vista previa explícita + confirmación**, nunca automática. Es lo documentado en la propia UI (`settings_texts.rs:264-265`; `HIST-RETENTION-01.md:85-86`). |
| Decodificación de PNG importado/pegado/historial | H-05 | **No hay límite propio**: queda el `max_alloc` por defecto de `image` (512 MiB). |
| Restaurar historial | H-03 | **Sin tope**: ni de ids ni de bytes acumulados. |

## `docs/plan.md`: qué cifras están medidas y cuáles no

Advertencia transversal: `plan.md:18` declara que la release existente está desfasada respecto a esta ronda. Las cifras de W4 se midieron en release sobre una revisión anterior del árbol; las de CAP-PNG-01/REV-14, en un arnés externo. Ninguna corresponde al binario debug que hoy se compila, así que incluso las filas «Medida» son historia, no una medición del código actual.

| Afirmación del plan | Estado | Fuente / matiz |
|---|---|---|
| Reposo: 0,031 s CPU en 95 s, 102 MB WS, 105 MB privados, sin crecimiento (`plan.md:204-206`) | **Medida** | W4 §1 con CSV (`W4:9-29`). |
| Reposo: 16 hilos, 511 handles (`plan.md:205-206`) | **Medida pero desfasada** | W4 final mide 20 hilos/519 handles (`W4:226-228`); 16/511 era la medición anterior (`W4:20-23`). |
| Arranque: ventana nativa 107 ms, WS 102 MB a ~410 ms, CPU 0,219 s (`plan.md:207-208`) | **Medida pero desfasada** | W4 final: 61 ms y 101,8 MB (`W4:226`). |
| PNG: −71-74 % texto, −32-44 % UI real, −12-24 % foto (`plan.md:130`) | **Medida (no end-to-end)** | Arnés externo de CAP-PNG-01/REV-14 (`CAP-PNG-01:31-51`). No mide el coste de codificación, que sí está medido y es mucho mayor que Fast (H-06). |
| Portapapeles: pico 104,3→72,9 MB en sonda 4K (`plan.md:214-215`) | **Medida una vez, manual** | La sonda es `#[ignore]` y exige `CAPTURADOR_MEM_PROBE` (`clipboard.rs:535-536`); no corre en la suite por defecto. |
| Portapapeles: pico de publicación completa ~180-200 MB a 4K (solo en W4, no en el plan) | **Estimada** | W4 §4 (`W4:72-92`); el plan solo cita la sonda de un DIB. |
| Galería: 200 ítems → 105,2 MB frente a 4 → 102,5 MB (`plan.md:215-216`) | **Medida** | W4 §10 con `CAPTURADOR_GALLERY_DEMO` release (`W4:199-205`); ~61 KB/miniatura. |
| Overlay: pico ~5·w·h·4 (`plan.md:219`) | **Estimada** | W4 §3 la marca como estimación (`W4:45-70`); el plan no la etiqueta. |
| Ventanas/GPU perezosas revertidas; reabrir panel 128,5 MB (`plan.md:216-218`) | **Medida** | W4 §10 (`W4:207-222`). |
| «Combinar ya no codifica/decodifica PNG de más» (`plan.md:209-210`) | **No medida y contradicha** | El código actual sí codifica e importa/decodifica (H-07). |
| «`gallery::poll` no reconstruye mapas si nada cambió» (`plan.md:210-211`) | **Comprobada por código/prueba** | No es una cifra de rendimiento; `gallery.rs:304-306`. |
| «Caché de miniaturas del panel limitada a 8» (`plan.md:211`) | **Comprobada por prueba** | `ui.rs:5520-5528`; no hay medición de memoria. |
| F1-01 validado (`plan.md:221-222`) | **No es medición** | Observación manual del usuario; no hay matriz visual (`plan.md:110-112`). |
| Tamaños de panel/HUD/galería/aviso (`plan.md:104-107, 137-139`) | **Constantes + pruebas headless** | El propio plan dice que no son medidas de pantalla (`plan.md:104-107`). |
| Latencia atajo→overlay | **No medida** | W4 §3 lo admite (`W4:45-70`); pendiente de instrumentar. |

Desde fuera de `plan.md`, W4 afirma «Cargar el historial no lee imágenes» (`W4:107`); es la única afirmación de memoria del historial en la auditoría y el código la contradice (H-02).

## Contraste con W4 y REV-11

- **Sigue vigente:** el pico del overlay ~5·w·h·4 sin tope agregado (H-09; `capture.rs:148-158`), el pico del portapapeles eager (`W4:72-92`; detalle actualizado en `FULL-06`), las cachés acotadas de panel y aviso, la decodificación de miniaturas en workers de Rune y el reposo sin timers.
- **Corregido desde entonces:** la galería pasó de cachear todas las miniaturas a LRU 48 (`W4:96-104` frente a `gallery.rs:41`), aunque con el fallo de select-all de H-04.
- **Ya no aplica:** las secciones de editor y «combinar en worker» de W4 (`W4:111-127, 137-138, 149-154`). El módulo `editor.rs` no existe en el árbol actual y la combinación es síncrona en UI (H-07).
- **Desfasado:** las cifras de arranque/reposo iniciales frente a las finales de W4 §10 (H-08), y el recuento de pruebas de W4 (404/429) frente al actual del plan (771).
- **REV-11:** su hallazgo #1 (galería con select-all) sigue abierto (H-04); sus hallazgos #2 y #3 sobre el editor ya no se pueden comprobar porque el editor no está en el árbol; su #5 (cifras de estado desfasadas) parece resuelto en los recuentos de pruebas, aunque el plan todavía mezcla cifras antiguas de arranque (H-08).

## Propuestas priorizadas

1. **H-01** mover `combine_batch` a worker y combinar de forma incremental; validar el PNG por cabecera en vez de decodificarlo. Es el que más reduce bloqueo de UI y pico de memoria.
2. **H-02** evitar la decodificación completa en `scan` (cabecera + CRC + caché de scan). Afecta a cada apertura/búsqueda/limpieza del historial.
3. **H-03** restaurar en streaming o por lotes acotados. Evita un OOM fácil de provocar con «seleccionar todo».
4. **H-04** hacer que la LRU de la galería cumpla el tope aunque haya selección múltiple.
5. **H-05** fijar `image::Limits` en las tres decodificaciones y usar `into_dimensions` cuando solo se necesitan dimensiones.
6. **H-06** medir y decidir si se evita la copia RGB (o se baja el nivel de compresión en debug).
7. **H-07/H-08/H-09/H-10** corregir la documentación; no hay que tocar código para la mayoría.

## No ejecutado

No se ejecutaron `cargo`, compilación, pruebas ni la aplicación; no se hicieron mediciones en vivo en esta revisión. Las cifras de pico de H-01, H-02 y H-03 son aritmética a partir de los límites del código y deben confirmarse con las pruebas o el arnés propuestos. Para cualquier reproducción futura en Windows, usar `LOCALAPPDATA` aislado (por ejemplo `%TEMP%\opencode\full22-profile`) y nunca preferencias ni capturas reales.
