# PERF-W-M1 · Ampliación del arnés de benchmarks

- **Fecha:** 2026-12-12 · **Ámbito:** `src/perf_bench.rs` (único archivo de
  código tocado) y este informe.
- **Reglas respetadas:** sin cambios en producción, `Cargo.toml` ni otros
  módulos; sin dependencias nuevas; sin commits ni push; sin tocar el
  portapapeles, el registro ni las preferencias reales del usuario.
- **Base de lectura:** [PERF-INV](PERF-INV.md), [PERF-A2](PERF-A2-copias.md),
  [PERF-A3](PERF-A3-frame.md), [PERF-A5](PERF-A5-workers.md) y
  [PERF-BASE-1](PERF-BASE-1.md).
- **Etiqueta de cifras:** todas las de §4 son **humo**: una sola pasada, sin
  control de carga, y **no** son línea base comparable con PERF-BASE-1.

## 1. Resumen

Se añadieron siete benchmarks `#[test] #[ignore]` al módulo existente. Todos
imprimen fase y métrica (ms y bytes cuando aplica), usan datos sintéticos y
directorios temporales, y no ejercitan ninguna ruta que escriba estado real del
usuario:

| Ruta de PERF-A* | Estado |
|---|---|
| Frame lógico de galería 100/1000/5000 (A3 F1/F2) | medido |
| `set_items` de galería oculta/visible (A3 P1/P2) | medido |
| Decode/preview del pin 1080p y 4K (A2-15, A5-01) | medido |
| Decode del portapapeles 4K y `dropfiles` (A2-01/A2-04) | medido parcialmente |
| Fases puras del overlay 1080p/4K (INV #4, A2-15) | medido parcialmente |
| `DwmFlush` (INV #3) | medido solo el compositor |
| Importación de un PNG 4K al historial (A2-17/A2-18) | medido |

Las rutas que no son alcanzables desde `perf_bench.rs` sin editar producción se
detallan en §5 con el motivo y qué se midió en su lugar.

## 2. Cómo ejecutar

Todo el arnés (una ejecución, release):

```powershell
cargo test --release --locked -- --ignored --nocapture --test-threads=1 perf_bench
```

`--test-threads=1` es obligatorio: los benchmarks comparten proceso y algunos
encolan decodificaciones asíncronas. Un benchmark concreto:

```powershell
cargo test --release --locked -- --ignored --nocapture --test-threads=1 perf_bench::pin_preview_decode_1080p_4k
```

`LOCALAPPDATA` solo hace falta para la fase `import_png` del benchmark de
combinación que ya existía (debe apuntar a una ruta que contenga
`capturador-perf`); los benchmarks nuevos no lo necesitan.

## 3. Benchmarks añadidos

| Nombre | Qué mide | Fases / métricas | Datos sintéticos |
|---|---|---|---|
| `gallery_frame_items` | Trabajo lógico de un frame visible de la galería: `selected_ids` (cabecera y toolbar), `target_id` y los dos `can_move` de la toolbar. | ms totales y ms/frame para 100/1000/5000 ítems × selección 0/1/todos; bytes de los 2 clones de `Vec<Item>` por frame. | `Item` con rutas bajo un directorio temporal; no se lee ningún archivo. |
| `gallery_set_items_hidden_visible` | Reconciliación de `set_items`: con la galería oculta (A3 P1) y visible (A3 P2, puntuar/ordenar todos para retener ≤48). | ms y miniaturas retenidas/encoladas por tamaño. | 48 PNG de 16×16 reales para las primeras tarjetas; el resto de rutas no se decodifica. |
| `pin_preview_decode_1080p_4k` | `PinContent::from_png`: decode a resolución completa y reducción posterior a 1080 (la ruta real del worker). | 3 pasadas por tamaño: ms, bytes del PNG, dimensiones/bytes de la preview y pico teórico (RGBA original + preview). | PNG generados con `encode_capture_png`; caché nueva por pasada para forzar el decode. |
| `clipboard_publish_decode_4k` | La fase de decode de `clipboard::publish` (PNG → RGBA8) con un PNG 4K, y `dropfiles` con 1000 rutas. | ms y bytes del RGBA; ms y bytes de `CF_HDROP`; tamaño calculado de `CF_DIB` + `CF_DIBV5`. | PNG 4K sintético; no se abre ni se escribe el portapapeles. |
| `overlay_pixels_1080p_4k` | Núcleo por píxel del overlay de región: `darken_pixels` in place y `crop_bgra_to_rgba` completo y de una región 1920×1080. | ms y bytes por fase; bytes teóricos del pipeline (2 DIB + PaintBuffer + superficie DWM = 5×). | Marco BGRX sintético de 1080p y 4K. |
| `compositor_flush` (solo Windows) | `platform::sync_compositor()` = `DwmFlush` sola, sin ventanas propias ocultas. | 10 pasadas: ms totales y ms/pasada. | Ninguno; no hay ventanas que ocultar. |
| `history_import_4k` | `History::import_png` de un PNG 4K: decode de validación + copia + fsync + reescritura del índice. | ms y bytes del PNG. | Historial y PNG bajo directorio temporal. |

Los benchmarks existentes (`combine_pipeline_8x1080p`, `history_scan_50x1080p`)
no se modificaron.

## 4. Cifras de humo (una pasada, NO baseline)

Equipo: Windows 11, AMD Ryzen 7 7800X3D, 32 GB, rustc/cargo 1.100.1, release,
`--test-threads=1`. Una sola pasada con carga moderada de otros procesos (el
benchmark de combinación ya existente dio 328,1 ms frente a la mediana de
336,3 ms de PERF-BASE-1). Sigue siendo **humo**: no hay control de carga ni
repeticiones, así que no es baseline.

| Fase | ms | Bytes |
|---|---:|---:|
| `clipboard/publish decode 4K` | 40,2 | 33 177 600 (RGBA8) |
| `clipboard/dropfiles` 1000 rutas | 0,1 | 214 022 (CF_HDROP) |
| DIBs 4K calculados (`CF_DIB` + `CF_DIBV5`) | – | 24 883 240 + 33 177 724 = 58 060 964 |
| `compositor/DwmFlush` (media de 10) | 6,556 | – |
| `gallery/frame` sin selección (100/1000/5000) | 0,000 | – (sin clonado: `can_move` sale antes) |
| `gallery/frame` 100, 1 seleccionado / todos | 0,009 / 0,017 | 33 400 clonados/frame |
| `gallery/frame` 1000, 1 seleccionado / todos | 0,223 / 0,513 | 334 000 |
| `gallery/frame` 5000, 1 seleccionado / todos | 0,716 / 7,232 | 1 670 000 |
| `gallery/set_items` oculta 100/1000/5000 | 0,0 / 0,5 / 1,3 | 0 miniaturas retenidas |
| `gallery/set_items` visible 100/1000/5000 | 0,3 / 0,6 / 1,4 | 48 miniaturas encoladas |
| `pin/decode_preview` 1080p (mediana de 3) | 37,5 | preview 2 626 560; pico teórico 10 920 960 |
| `pin/decode_preview` 4K (mediana de 3) | 91,1 | preview 2 626 560; pico teórico 35 804 160 |
| `overlay/dim` 1080p / 4K | 2,3 / 9,4 | 8 294 400 / 33 177 600 |
| `overlay/crop` completo 1080p / 4K | 3,0 / 10,3 | 8 294 400 / 33 177 600 |
| `overlay/crop` región 1920×1080 desde 4K | 3,4 | 8 294 400 |
| `overlay` buffers teóricos 1080p / 4K (5×) | – | 41 472 000 / 165 888 000 |
| `history/import` 4K | 46,3 | 756 595 (PNG) |

Rangos de las 3 pasadas del pin: 1080p 29,3–40,8 ms; 4K 82,2–98,0 ms. En la
misma pasada se ejecutaron los benchmarks existentes: combinación 328,1 ms
totales; scan del historial 8,6 ms caliente / 8,0 ms en frío; import del lote
221,2 ms «antes» / 163,0 ms «después». Se listan solo como comprobación de que
la suite sigue corriendo y de la carga de la máquina; su referencia es
PERF-BASE-1.

## 5. Rutas no alcanzables desde `perf_bench.rs` (y qué se midió en su lugar)

| Ruta | Motivo | Qué se mide |
|---|---|---|
| Render/layout real de la galería (`gallery::view`) | `view` recibe un `Cx<Gallery>` de Rune; no se puede construir sin contexto de UI/ventana. | El trabajo lógico por frame que la vista hace antes de pintar (§3, `gallery_frame_items`). |
| `clipboard::publish` completo y serialización DIB | Publicar exige un `ClipboardOwner` vivo y `publish` abre y vacía el portapapeles real. `dib_block`/`dib_into` son privadas de `clipboard::windows`; el backend `platform::mock` no se reexporta en Windows. | El decode PNG→RGBA8 que hace `publish` y `dropfiles`; los bytes DIB se calculan con la misma fórmula de cabecera + filas. |
| Ocultar N ventanas + `DwmFlush` | `CaptureVisibility::hide_windows` necesita `WindowHandle` vivos de Rune por ventana; crearlos exigiría apps/ventanas reales y no hay constructor desde el arnés. | `DwmFlush` sola (`compositor_flush`), como cota inferior del coste del compositor. |
| Overlay/captura de región completo | `select_region()` abre un overlay modal y requiere interacción del usuario; `Dib` es privado de la fachada. | Las dos fases por píxel reales (`darken_pixels` y `crop_bgra_to_rgba`) sobre un DIB sintético, más los bytes teóricos del pipeline. |
| Ráfaga de guardado de preferencias / registro | Tocaría las preferencias y el registro reales del usuario; no hay un almacén aislado expuesto para el arnés. | Nada; sigue siendo un hueco de medición. |
| `sync_hud`, poll/vista del aviso, `PinWindow::wake` | Necesitan apps/ventanas de Rune, `Waker`/`Tx` y en varios casos `WindowHandle` nativos. | Nada en esta pasada; son candidatos para una ola con escena headless de Rune. |
| Scan del historial a 500/1000/5000 | Alcanzable en teoría, pero poblar el historial con `import_png` es O(n²) con fsync por entrada (cada import reescanea y reescribe el índice); 5000 entradas serían inviables en un bench. | El bench existente de 50 entradas. |
| Churn de previews del pin con >6 pins (A5-02) | `PreviewSlot::request` lanza un hilo worker y devuelve `None`; no hay join ni contador de re-decodificaciones que medir de forma determinista. | El decode inicial por tamaño (`pin_preview_decode_1080p_4k`). |
| Pico de memoria real (working set) | El arnés no tiene sonda de memoria; las del proyecto (`memory_probe_4k_dib`) se muestrean desde fuera del proceso. Añadir FFI al bench quedaba fuera del alcance de esta tarea. | Los bytes de los búferes (preview, RGBA, DIB calculado, pipeline teórico). |

## 6. Riesgos y límites

- **Cifras de una pasada:** dependen de la carga de la máquina; no usar para
  comparar con PERF-BASE-1 ni para decidir optimizaciones sin repetir.
- **Galería visible:** las 48 miniaturas se encolan en los decodificadores de
  Rune y no se esperan; el bench mide la reconciliación/encolado, no la
  decodificación. Los hilos de decodificación pueden añadir ruido a benchmarks
  posteriores (por eso `--test-threads=1`).
- **Pin:** se usa una caché nueva por pasada para forzar el decode; no mide la
  re-decodificación tras desalojo LRU ni la latencia del worker.
- **Portapapeles:** no se mide la serialización DIB ni la transferencia; los
  bytes DIB son calculados, no verificados contra el bloque real.
- **Overlay:** los 5× de memoria son teóricos (original + atenuado +
  PaintBuffer + superficie DWM); el PaintBuffer real puede ser menor y la
  superficie DWM no la controla el proceso.
- **`DwmFlush`:** sin ventanas ocultas no hay composición pendiente; el valor
  medido es una cota inferior del coste real tras ocultar.
- **Historial:** el import incluye fsync; el tiempo depende del disco.
- **Sin estado real:** todos los benches usan `TempDir`; no escriben registro,
  preferencias ni portapapeles.

## 7. Verificación

```powershell
$env:LOCALAPPDATA = Join-Path $env:TEMP 'opencode\perf-w-m1\capturador-perf-profile'
New-Item -ItemType Directory -Force -Path $env:LOCALAPPDATA | Out-Null
cargo test --release --locked -- --ignored --nocapture --test-threads=1 perf_bench
```

Resultado: **10 pruebas ejecutadas, 10 correctas** (7 nuevas + los 2 benchmarks
existentes del módulo + `batch::tests::perf_bench_import_paths_3840x4320`), en
3,36 s de ejecución del binario de pruebas.
