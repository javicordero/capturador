# PERF-A1 · Auditoría de memoria (bytes) de las rutas de imagen

- **Fecha:** 2026-12-11 · **HEAD:** `7b63569` · trabajo de **solo lectura**:
  no se ejecutó `cargo`, ni pruebas, ni la aplicación; no se commiteó nada.
- **No repite** [`PERF-INV`](PERF-INV.md): se centra en bytes retenidos y picos.
- **Fuentes:** código de `src/` y, para las piezas de Rune que aquí importan
  (`ImageCache`, `Pixels`, decode escalado), el checkout fijado
  `rune a32440d` en `~/.cargo/git/checkouts/rune-*/a32440d/crates/rune-image`.
- **Etiquetas:** **C** = hecho de código (propio o de Rune en esa revisión);
  **H** = hipótesis deducida del código, sin medición.
- **Unidades:** MB = 10^6 bytes, MiB = 2^20. `F(w,h) = w·h·4` bytes de RGBA.
  Referencias: 1080p = 8,29 MB; 4K UHD = 33,18 MB; 8K = 132,71 MB.

## 0. Resumen ejecutivo

1. **Overlay de región:** el pico agregado es ~`5·F(w,h)` (original + atenuado +
   back buffer + salida RGBA + superficie DWM). `MAX_SNAPSHOT_BYTES` (128 MiB)
   limita **cada** DIB, no el agregado: 4K ≈ 166 MB, 8K ≈ 664 MB. El
   `PaintBuffer` crece al primer frame completo y **nunca encoge** (`gdi.rs:240`).
2. **Portapapeles:** publicar una captura decodifica el PNG otra vez
   (`F(w,h)`) y reserva `CF_DIBV5` (`F`) + `CF_DIB` (≈`3/4·F`) + el PNG: pico
   ≈`2,75·F` + PNG (≈96 MB a 4K). Tras `SetClipboardData`, Windows **retiene**
   esos bloques hasta que otra app vacíe el portapapeles (≈61 MB a 4K).
3. **Pins:** el presupuesto de 6 previews acota lo retenido (≈28 MB), pero
   **no hay tope de decodificaciones en vuelo**: cada apertura o desalojo lanza
   un hilo que decodifica el PNG completo antes de reducirlo (≈38 MB de pico a
   4K por hilo; `max_alloc` 256 MB).
4. **Combinar:** se retienen todas las entradas decodificadas **y** la salida a
   la vez (8×1080p: 66,4 + 66,4 = 132,7 MB). El tope es por operación (256 MB de
   salida, 32 entradas): el máximo teórico es ~8,25 GB.
5. **El mismo PNG se decodifica 4–6 veces** por captura (portapapeles, pin,
   historial, validaciones de importación y hasta 3 cachés de miniaturas Rune
   distintas, que no comparten entradas entre ventanas).
6. Las cachés de miniaturas sí están acotadas por **entradas**, no por bytes,
   pero cada entrada es pequeña: galería ≈12,8 MB, panel ≈4,8 MB, aviso
   ≈1,3 MB típico (≈30 MB en el peor caso), ya contando la cadena de mips.

## 1. Tabla de recursos

Riesgo = probabilidad × magnitud con el uso normal (no solo con el peor caso).

| # | Recurso | Archivo:línea | Tope actual | Bytes estimados | Tipo | Riesgo |
|---|---|---|---|---|---|---|
| **Captura y overlay** |||||||
| 1 | DIB original del escritorio virtual | `platform/capture/windows/overlay.rs:1268`; `platform/capture/mod.rs:436-450`; `platform/capture/windows/gdi.rs:122` | 128 MiB por DIB (`platform/capture/limits.rs:12`; comprobado en `overlay.rs:1256`, `modes.rs:193`, `gdi.rs:128`) | `F(w,h)` | C | Medio: el tope es por DIB, no agregado |
| 2 | DIB atenuado | `overlay.rs:1334-1359` | Ninguno propio (mismo chequeo del escritorio virtual) | `F(w,h)` | C | Medio |
| 3 | `PaintBuffer` (doble búfer de pintado) | `gdi.rs:221-287`; `overlay.rs:723,1426,1475` | Ninguno; crece al mayor `dirty` y **nunca encoge** (`gdi.rs:240-241`) | `F(w,h)` tras el primer frame completo | C | Medio-alto: retiene un frame entero durante todo el bucle modal |
| 4 | RGBA recortado de la selección (`Region`) | `platform/capture/mod.rs:261-273,502-513`; `platform/capture/pixels.rs:31-93` | El rectángulo seleccionado | `F(sel)` | C | Medio: coexiste con 1–3 en el momento del recorte |
| 5 | Superficie de redirección DWM | Documentada en `platform/capture/mod.rs:155-157` | Fuera del proceso | ~`F(w,h)` | H | Bajo (no se puede contabilizar en el WS del proceso) |
| 6 | **Agregado del overlay** | `platform/capture/mod.rs:148-158` | **Ninguno** | ~`5·F`: 41,5 MB @1080p, 165,9 MB @4K, 663,6 MB @8K | H (fórmula C) | **Alto** |
| 7 | Captura monitor/ventana/escritorio | `platform/capture/windows/modes.rs:300-316`; chequeo en `:193` | 128 MiB por DIB | DIB + RGBA = `2·F(rect)` = 66,4 MB @4K | C | Medio |
| 8 | Codificación de la captura al lote | `batch.rs:254-295`; `platform/capture/pixels.rs:146-199` | Ninguno | `F` + `3/4·F` (copia RGB si es opaca) = 58,1 MB @4K | C | Medio |
| **Portapapeles** |||||||
| 9 | PNG decodificado para el DIB | `clipboard/windows.rs:211-215` | Ninguno | `F(w,h)` = 33,2 MB @4K | C | Alto |
| 10 | Bloque `CF_DIBV5` | `clipboard/windows.rs:219-222`; `platform/windows/clipboard.rs:77` | Ninguno | `F` + 124 B | C | Alto |
| 11 | Bloque `CF_DIB` (24 bpp) | `clipboard/windows.rs:223-226`; `platform/windows/clipboard.rs:77` | Ninguno | `pitch(w,3)·h + 40` ≈ `3/4·F` = 24,9 MB @4K | C | Alto |
| 12 | Bloque PNG del archivo | `clipboard/windows.rs:218,41-53` | Ninguno | Tamaño del PNG (H) | C | Bajo |
| 13 | **Retenido por el SO tras publicar** | `platform/windows/clipboard.rs:139-175` (`SetClipboardData`) | Hasta que otra app vacíe el portapapeles | `F + 3/4·F + png` ≈ 61 MB + png @4K | C (semántica Win32) | Medio |
| 14 | **Pico del publicador** | `clipboard/windows.rs:202-244` | Un worker a la vez (guardia `busy`) | ~`2,75·F` + png ≈ 96 MB @4K | C/H | **Alto** |
| **Pins** |||||||
| 15 | Previews retenidas | `pin.rs:75,85-180` | 6 entradas (`MAX_DECODED_PREVIEWS`) | 6 × 1080²×4 = 27,99 MB | C | Bajo-medio |
| 16 | Pico de una decodificación de preview | `pin.rs:409-429` | `max_alloc` 256 MB (`pin.rs:414`) | `F(w,h)` original + preview ≤ 4,67 MB ≈ 37,8 MB @4K | C | Alto si concurren |
| 17 | **Decodificaciones concurrentes** | `pin_runtime.rs:338-358`; `pin.rs:286-303` | **Ninguno**: un hilo por apertura y por re-decodificación | `N × ~38 MB` @4K | H | **Alto** |
| 18 | Slots y metadatos del presupuesto | `pin.rs:136-179` | 6 con píxeles; el mapa es por ruta | ~1 KB por pin | H | Bajo |
| **Galería, panel y aviso** |||||||
| 19 | Miniaturas de la galería | `gallery/thumbnails.rs:17-22,112,203`; `gallery/view.rs:420` | 48 entradas; 0 en frío | 48 × 224²×4 = 9,63 MB; con mips ≈ 12,8 MB | C (base) / H (mips) | Bajo |
| 20 | Miniaturas del panel | `panel_thumbs.rs:56,173`; `ui/window.rs:41`; `ui/panel.rs:103` | 8 entradas; 0 en frío | 8 × 336²×4 = 3,61 MB; con mips ≈ 4,8 MB (a escala 1: 0,53 MB) | C | Bajo |
| 21 | Miniaturas del aviso | `toast.rs:179,187`; `toast/thumbs.rs:91,105` | 8 entradas; 4 tarjetas | Típico ≈ 1,3 MB; peor ≈ 22,8 MB (con mips ≈ 30,4 MB) | C/H | Bajo-medio |
| 22 | Ítems de galería y lote | `gallery.rs:72-83`; `ui/gallery_actions.rs:8-33`; `gallery/selection.rs:113-121` | Ninguno (metadatos) | ~100–250 B por captura; 5000 ≈ 1 MB | H | Bajo |
| **Combinar** |||||||
| 23 | Entradas decodificadas | `combine.rs:253-263` | 32 entradas (`combine.rs:73`) | Suma de `F`; 8×1080p = 66,4 MB | C | Alto (agregado) |
| 24 | Salida combinada | `combine.rs:60-75,166,288` | 256 MB de RGBA (`max_rgba_bytes`) | `F(salida)` = 66,4 MB @8×1080p | C | Medio |
| 25 | Pico del pipeline | `ui/batch_actions.rs:63-80`; `combine.rs:265` | Sin tope agregado | Entradas + salida = 132,7 MB; después salida + RGB = 116,1 MB | C/H | Medio-alto |
| 26 | Máximo teórico | `combine.rs:60-75` | 32 × 256 MB + 256 MB | ~8,25 GB | H (cálculo) | **Alto** |
| **Historial y guardado** |||||||
| 27 | Import: bytes PNG en memoria | `history/import.rs:37` | Sin tope explícito | Tamaño del PNG | C | Bajo |
| 28 | Import: decodificación solo para dimensiones | `history/png.rs:283-306` (decode en `:291`) | Límites por defecto de `image` | `F(w,h)` = 33,2 MB @4K | C | Medio (evitable: ya existe `parse_png_header`) |
| 29 | Restaurar: PNG + decodificación de validación | `history_runtime.rs:309-320`; `history/entry.rs:393-399`; `batch.rs:312-325`; `ui/history_panel.rs:178-193` | Streaming, uno a uno | png + `F` ≈ 38 MB @4K | C | Medio |
| 30 | Restaurar en bloque (API `restore_bytes`) | `history_runtime.rs:255-263,606-613` | Sin tope | `N × png` | C | Medio (hoy solo pruebas) |
| 31 | Caché de escaneo | `history/scan.rs:54-69` | Una entrada por id | ~200 B/entrada | H | Bajo |
| 32 | Guardar captura | `save_flow.rs:521-524` | Uno a uno | Tamaño del PNG | C | Bajo |

## 2. Picos agregados por escenario

| Escenario | Componentes | Total estimado | Tipo |
|---|---|---|---|
| Captura de región 4K (overlay abierto) | overlay ~166 MB (incl. DWM) → recorte 33 MB → encode 58 MB | ~258 MB en el proceso + DWM | H |
| Captura 4K + portapapeles de la anterior + miniaturas | 166 + ~61 retenidos + ~15–30 | ~245–260 MB | H |
| Todo a 8K (overlay + portapapeles + 6 pins) | 664 + ~252 retenidos + ~228 en vuelo + ~30 aviso | **~1,2 GB** | H |
| Combinar 8×1080p | 8 entradas 66,4 + salida 66,4 | 132,7 MB | C |
| Abrir 6 pins 4K a la vez | 6 × 37,8 | ~227 MB de pico; 28 MB retenidos | H |
| Restaurar 100 PNG 4K | streaming | ~38 MB constante | C |
| Importar un PNG 8K al historial | png + `F` | ~140 MB + png | H |

Los agregados **no se miden hoy**: no hay sonda de memoria por marca del
overlay ni contador de pico del proceso.

## 3. Decodificaciones del mismo PNG en varios sitios

Decodificación **completa** (todo el raster):

- `clipboard/windows.rs:211-215` — cada publicación al portapapeles.
- `pin.rs:418` (`decode_preview`) — al abrir un pin y en cada re-decodificación tras desalojo.
- `history/png.rs:291` (`inspect_png`) — al importar al historial, **solo para leer dimensiones**.
- `batch.rs:316` (`import_png`) — al restaurar/importar al lote, **solo para validar dimensiones**.
- `combine.rs:478` (`decode_png`) — cada entrada al combinar (necesario).
- `history/entry.rs:393` no decodifica: solo lee y verifica bytes.

Decodificación **escalada** (Rune `file_scaled`):

- `gallery/thumbnails.rs:112,203`, `panel_thumbs.rs:119,173`, `toast/thumbs.rs:43,105`.

Cada superficie crea **su propio** `ImageCache` (`gallery.rs:102`,
`panel_thumbs.rs:104`, `toast.rs:208`): Rune deduplica por `(ruta, max_px)`
dentro de una instancia (`rune-image cache.rs:330-365`), **no entre ventanas**.
Por captura típica: 1 completa (portapapeles) + 2 escaladas (panel y aviso) +
1 completa si se fija + 1 completa si se archiva + 1 completa al restaurar,
más 1 escalada de galería si está abierta → **4–6 decodificaciones**.

## 4. Buffers retenidos más de lo necesario o liberables

- **`PaintBuffer`** (`gdi.rs:221-287`): tras el primer frame guarda un frame
  completo y no encoge nunca. Se libera al cerrar el overlay, no al terminar de
  pintar. Podría soltarse tras el primer frame y re-crearse por `dirty` (con
  respaldo de pintado directo), o limitarse a un tamaño máximo.
- **Copia RGB del codificador** (`pixels.rs:191-197`): para imágenes opacas crea
  un `Vec` de `3/4·F` mientras el RGBA sigue vivo. Se podría codificar por filas
  sin materializar el RGB completo.
- **Dos DIB + PNG en el portapapeles** (`clipboard/windows.rs:216-239`): se
  publican `CF_DIBV5`, `CF_DIB` y PNG a la vez y el SO los retiene. Podría
  publicarse un solo DIB (o PNG + lista de archivos) por encima de un umbral.
- **Entradas de combinar** (`combine.rs:253-263`): se decodifican todas antes de
  escribir la salida. `combine_linear` y la rejilla podrían decodificar, blitear
  y soltar una a una: el pico bajaría a salida + 1 entrada.
- **`inspect_png`** (`history/png.rs:291`): decodifica entero solo para obtener
  ancho/alto; `parse_png_header` ya lo hace sin píxeles.
- **`Store::import_png`** (`batch.rs:316`): igual, decodifica para validar; bastaría
  `ImageReader::into_dimensions` (como ya hace `combine.rs:470-476`).
- **Clon del lote por frame** (`gallery/selection.rs:118` en `can_move`, llamado
  dos veces desde `gallery/view.rs:173-174`): asigna `Vec<Item>` completo por
  frame; se puede calcular sin clonar.
- **`restore_bytes`** (`history_runtime.rs:255`): devuelve todos los PNG a la vez;
  producción usa `restore_stream`, pero la API sigue expuesta.
- **Pins en vuelo** (`pin.rs:286-303`): los resultados viejos se descartan, pero
  el hilo ya lanzado y su pico de decodificación no se pueden interrumpir.

## 5. Propuesta de presupuesto en bytes y desalojo (sin implementar)

| Recurso | Presupuesto propuesto | Política |
|---|---|---|
| Overlay (agregado) | `min(384 MiB, 5·F)` configurable | Rechazar la captura con error claro si `5·F` no cabe; compartir el DIB atenuado como back buffer; `PaintBuffer` ≤ 64 MiB y si el `dirty` lo supera, pintado directo; soltar buffers al cerrar la selección |
| Portapapeles (por publicación) | 96 MiB | Si `F + 3/4·F > presupuesto`, publicar solo un DIB (o PNG + `CF_HDROP`); reutilizar los píxeles de la captura; documentar los bloques cedidos al SO como memoria externa |
| Previews de pin | 32 MiB retenidos, LRU por bytes | Máximo 2 decodificaciones concurrentes (semáforo); `max_alloc` ≤ 64 MiB y rechazar por cabecera fuentes > 16 MP; una preview en uso (lease) nunca se desaloja |
| Galería | 16 MiB, LRU por bytes | Prioridad visible > seleccionada > LRU (ya existe); 0 en frío |
| Panel | 8 MiB, LRU por bytes | 0 en frío (ya existe) |
| Aviso | 12 MiB, LRU por bytes | Conservar las 4 visibles; 0 al ocultar |
| Combinar | 256 MiB totales (entradas + salida) | Decodificar y blitear una a una; rechazar si `F(salida) + mayor entrada` no cabe |
| Importar al historial | Solo bytes PNG ≤ 128 MiB | Validar con cabecera; nunca decodificar píxeles para dimensiones |
| Restaurar del historial | Un PNG a la vez (ya) | Mantener `restore_stream` como única vía de producción; retirar o documentar `restore_bytes` |
| Caché de escaneo | 8 MiB o 10 000 entradas | LRU por id; invalidar por `(ruta, mtime, tamaño)` (ya) |
| Global de decodificación | 2 permisos | Semáforo compartido por pin, historial, portapapeles y combinar para acotar el pico agregado |

## 6. Huecos donde falta medición real

- **Overlay:** no hay sonda de memoria; solo marcas de tiempo (`t_snapshot`,
  `t_dim`, `t_first_paint`, `t_crop`). Falta WS/privados por marca a 1080p, 4K y
  8K, con selección pequeña y a pantalla completa.
- **Superficie DWM:** se estima `F(w,h)` pero no se puede leer desde el proceso.
- **Portapapeles:** `clipboard::tests::memory_probe_4k_dib` mide solo el bloque
  DIB; faltan el pico de `publish` completo y los bytes retenidos por el SO
  después de `SetClipboardData`.
- **Pins:** pico real al abrir N pins a la vez y frecuencia de re-decodificación
  tras desalojo.
- **Combinar:** no hay bench de memoria del pipeline (el de tiempo existe).
- **Aviso:** tamaño real del raster al peor escala (3×) y cuántas tarjetas
  conviven durante el desvanecido.
- **Rune/GPU:** las texturas del atlas y las mips en GPU no forman parte de este
  inventario (memoria de GPU, no RGBA en CPU).
- **PNG de entrada:** tamaños reales por resolución y si algún PNG real cae en
  el camino de Rune sin decodificación escalada (entrelazado, 16 bits o
  indexado → decodifica completo, `rune-image scaled.rs:233-305,412-443`).
- **Importar al historial:** pico `png + F` real a 4K/8K.
- **Agregado del proceso:** no existe una medición de pico WS durante una
  captura con todas las superficies activas; los escenarios de la sección 2 son
  todos H.