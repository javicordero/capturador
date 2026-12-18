# PERF-BASE-2 · Línea base de los benchmarks nuevos del arnés

- **Fecha:** 2026-12-12
- **Commit medido:** `7b63569` (`7b635692e84722b4956d4eeaf5d9e445f3b0d02f`) **más** `src/perf_bench.rs` modificado sin commit (la ampliación de PERF-W-M1). No es un árbol limpio: el único cambio de código es ese archivo.
- **Árbol:** `M src/perf_bench.rs` e informes sin seguimiento. No se tocó nada más.
- **Alcance:** solo medición. No se modificó código, no se hizo commit ni push; este informe es el único archivo escrito.
- **Perfil:** `--release`, `--locked`, `--test-threads=1`, `--ignored --nocapture`.
- **Convención:** el arnés imprime los decimales con punto; aquí se transcriben con coma, como en PERF-BASE-1. Los bytes van sin separadores.

## 1. Condiciones de la máquina y de la ventana de medida

| Dato | Valor |
|---|---|
| CPU | AMD Ryzen 7 7800X3D (8 núcleos, 16 hilos), verificado con `Win32_Processor` |
| RAM | 32 GB (33515134976 B); libre al terminar: 11,3 GB |
| SO | Windows 11 Pro, 10.0.26300 (win32) |
| Toolchain | rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05) |
| Plan de energía | **Equilibrado** (GUID `381b4222-f694-41f0-9685-ff5bb260df2e`); no se cambió |
| Perfil aislado | `%TEMP%\opencode\perf-base-2\capturador-perf-profile` (contiene `capturador-perf`; nunca el `LOCALAPPDATA` real) |
| Builds ajenos | **Ninguno durante la ronda válida**: 0 procesos `cargo`/`rustc` antes y después de cada una de las 5 pasadas (comprobado con `Get-Process`) |
| Carga | `LoadPercentage` 10–15 % al terminar la ronda; carga de fondo no controlada (Chrome, OpenCode, Explorer) |

Durante la sesión aparecieron builds de **otros proyectos** lanzados por otras sesiones (`mandao --release` y `chivato-ui` test, a las 00:16:07). No se mató ninguno. Por eso se **descartó una primera ronda de 5 pasadas** (no se pudo garantizar que no solapara con esos builds) y se repitió la tanda completa en la ventana limpia descrita arriba. Las cifras de este informe son solo de la ronda válida.

## 2. Comandos exactos

```powershell
$env:LOCALAPPDATA = Join-Path $env:TEMP 'opencode\perf-base-2\capturador-perf-profile'
New-Item -ItemType Directory -Force -Path $env:LOCALAPPDATA | Out-Null

cargo build --release --locked --tests

# 5 veces, cada una en su propia invocación:
cargo test --release --locked -- --ignored --nocapture --test-threads=1 perf_bench

# Repeticiones de varianza (5 invocaciones de cada filtro):
cargo test --release --locked -- --ignored --nocapture --test-threads=1 perf_bench::gallery_frame_items
cargo test --release --locked -- --ignored --nocapture --test-threads=1 perf_bench::gallery_set_items_hidden_visible
cargo test --release --locked -- --ignored --nocapture --test-threads=1 perf_bench::overlay_pixels_1080p_4k
```

El build ya estaba al día (`Finished release profile in 0,42 s`). PowerShell muestra `NativeCommandError` y código de salida 1 porque cargo escribe en stderr; **no es un fallo**: cada pasada del filtro completo terminó con `test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 1035 filtered out` (10 pruebas = 7 benchmarks nuevos + los 2 existentes del módulo + `batch::tests::perf_bench_import_paths_3840x4320`). Binario de pruebas: `target\release\build\capturador\6c6dafd9f6a8c384\out\capturador-6c6dafd9f6a8c384.exe`.

## 3. Tabla resumen de los 7 benchmarks nuevos

n = número de muestras válidas (5 invocaciones; en el pin, 3 pasadas internas por invocación). La mediana de n par es la media de las dos centrales.

| Fase | n | Mediana | Mín | Máx | Bytes impresos |
|---|---:|---:|---:|---:|---|
| gallery/frame 100 sin selección (ms/frame) | 5 | 0 | 0 | 0 | 33400 B por frame (2 clones: Vec 5600 + rutas 11100) |
| gallery/frame 100 1 seleccionado (ms/frame) | 5 | 0,01 | 0,008 | 0,016 | 33400 B por frame |
| gallery/frame 100 todos (ms/frame) | 5 | 0,015 | 0,014 | 0,026 | 33400 B por frame |
| gallery/frame 1000 sin selección (ms/frame) | 5 | 0 | 0 | 0 | 334000 B por frame (Vec 56000 + rutas 111000) |
| gallery/frame 1000 1 seleccionado (ms/frame) | 5 | 0,215 | 0,214 | 0,264 | 334000 B por frame |
| gallery/frame 1000 todos (ms/frame) | 5 | 0,586 | 0,514 | 0,704 | 334000 B por frame |
| gallery/frame 5000 sin selección (ms/frame) | 5 | 0 | 0 | 0 | 1670000 B por frame (Vec 280000 + rutas 555000) |
| gallery/frame 5000 1 seleccionado (ms/frame) | 5 | 0,704 | 0,682 | 0,781 | 1670000 B por frame |
| gallery/frame 5000 todos (ms/frame) | 5 | 7,372 | 7,204 | 9,026 | 1670000 B por frame |
| gallery/set_items oculta 100 (ms) | 5 | 0 | 0 | 0,1 | 0 miniaturas retenidas |
| gallery/set_items visible 100 (ms) | 5 | 0,3 | 0,2 | 0,3 | 48 miniaturas encoladas |
| gallery/set_items oculta 1000 (ms) | 5 | 0,3 | 0,3 | 0,5 | 0 retenidas |
| gallery/set_items visible 1000 (ms) | 5 | 0,4 | 0,4 | 0,6 | 48 encoladas |
| gallery/set_items oculta 5000 (ms) | 5 | 1,4 | 1,3 | 1,6 | 0 retenidas |
| gallery/set_items visible 5000 (ms) | 5 | 1,4 | 1,3 | 2,3 | 48 encoladas |
| pin/decode_preview 1080p (ms) | 15 | 28,1 | 23,3 | 36,3 | PNG 195876; preview 2626560; pico teórico 10920960 |
| pin/decode_preview 4K (ms) | 15 | 64,5 | 59,7 | 74,7 | PNG 756687; preview 2626560; pico teórico 35804160 |
| clipboard/publish decode 4K (ms) | 5 | 43,2 | 40,3 | 48,1 | 33177600 (RGBA8) |
| clipboard/dropfiles 1000 rutas (ms) | 5 | 0,1 | 0,1 | 0,1 | 214022 (CF_HDROP) |
| compositor/DwmFlush (ms/pasada) | 5 | 6,605 | 6,414 | 6,85 | – |
| history/import 4K (ms) | 5 | 46,2 | 44 | 47,1 | 756595 (PNG) |
| overlay/dim 1080p (ms) | 5 | 2,3 | 2,3 | 2,5 | 8294400 |
| overlay/crop 1080p completo (ms) | 5 | 3 | 2,5 | 4,2 | 8294400 |
| overlay/crop 1080p región 1920x1080 (ms) | 5 | 3,3 | 2,5 | 4,6 | 8294400 |
| overlay/dim 4K (ms) | 5 | 9,7 | 9,1 | 11,1 | 33177600 |
| overlay/crop 4K completo (ms) | 5 | 11,3 | 9,7 | 18,4 | 33177600 |
| overlay/crop 4K región 1920x1080 (ms) | 5 | 2,9 | 2,5 | 5 | 8294400 |
| clipboard/DIBs 4K calculados (sin tiempo) | – | – | – | – | CF_DIB 24883240 + CF_DIBV5 33177724 = 58060964 |
| overlay buffers teóricos 1080p (sin tiempo) | – | – | – | – | 5 x 8294400 = 41472000 |
| overlay buffers teóricos 4K (sin tiempo) | – | – | – | – | 5 x 33177600 = 165888000 |

## 4. Benchmarks existentes del módulo (contexto, misma ronda)

No son el objetivo de esta tarea, pero corren en la misma invocación y sirven para comparar con PERF-BASE-1.

| Fase | n | Mediana | Mín | Máx |
|---|---:|---:|---:|---:|
| `combine/decode+combine` (ms) | 5 | 112 | 108,1 | 129,3 |
| `combine/encode PNG` (ms) | 5 | 173,7 | 169,8 | 185 |
| `combine/import_png` (ms) | 5 | 69 | 66,6 | 70,6 |
| `combine/total` (ms) | 5 | 353,9 | 348,4 | 376,8 |
| `history/scan warm` (ms) | 5 | 6,4 | 6 | 6,4 |
| `history/scan cold` (ms) | 5 | 8 | 7,5 | 9,1 |
| `batch import antes` (ms) | 5 | 242,8 | 225,2 | 271,9 |
| `batch import después` (ms) | 5 | 173,8 | 162,6 | 205,9 |

Comparación orientativa con PERF-BASE-1 (mismo equipo, commit anterior, otra carga): combine total 336,3 → 353,9 ms; scan en frío 7,2 → 8,0 ms; lote «después» 163,7 → 173,8 ms. **No es una comparación controlada** (misma máquina, distinta carga y otro commit) y en esta ronda todas las cifras salieron más altas; no se investigó la causa. La primera ronda descartada había dado valores más bajos (combine total 326,8 ms de mediana), lo que apunta a sensibilidad a la carga de fondo.

## 5. Pasadas individuales

Valores tal cual los imprime el arnés (con punto decimal convertido a coma).

### 5.1 `gallery_frame_items` (ms/frame)

- `gallery/frame 100 sin selección`: 0 / 0 / 0 / 0 / 0
- `gallery/frame 100 1 seleccionado`: 0,008 / 0,014 / 0,008 / 0,016 / 0,01
- `gallery/frame 100 todos`: 0,015 / 0,015 / 0,014 / 0,026 / 0,015
- `gallery/frame 1000 sin selección`: 0 / 0 / 0 / 0 / 0
- `gallery/frame 1000 1 seleccionado`: 0,215 / 0,236 / 0,215 / 0,264 / 0,214
- `gallery/frame 1000 todos`: 0,593 / 0,586 / 0,531 / 0,704 / 0,514
- `gallery/frame 5000 sin selección`: 0 / 0 / 0 / 0 / 0
- `gallery/frame 5000 1 seleccionado`: 0,702 / 0,682 / 0,704 / 0,781 / 0,742
- `gallery/frame 5000 todos`: 7,204 / 7,549 / 7,372 / 9,026 / 7,222

### 5.2 `gallery_set_items_hidden_visible` (ms)

- `gallery/set_items oculta 100`: 0,1 / 0 / 0 / 0,1 / 0
- `gallery/set_items visible 100`: 0,3 / 0,3 / 0,3 / 0,3 / 0,2
- `gallery/set_items oculta 1000`: 0,3 / 0,3 / 0,3 / 0,5 / 0,3
- `gallery/set_items visible 1000`: 0,4 / 0,4 / 0,4 / 0,6 / 0,4
- `gallery/set_items oculta 5000`: 1,3 / 1,6 / 1,3 / 1,6 / 1,4
- `gallery/set_items visible 5000`: 1,3 / 1,6 / 2,3 / 1,4 / 1,4

### 5.3 `pin_preview_decode_1080p_4k` (ms; 3 pasadas internas por invocación)

- 1080p: inv 1: 28,6 / 29 / 36,3; inv 2: 28,1 / 23,3 / 23,9; inv 3: 28 / 26,4 / 33,4; inv 4: 31,5 / 32,7 / 25,1; inv 5: 31,2 / 25 / 26,7
- 4K: inv 1: 71,4 / 60,1 / 62,2; inv 2: 69,8 / 59,7 / 64,5; inv 3: 74,7 / 66,6 / 72,8; inv 4: 67,4 / 63,1 / 63,2; inv 5: 68 / 64,2 / 63,2

### 5.4 `clipboard_publish_decode_4k` (ms)

- decode 4K: 40,3 / 43,2 / 43,2 / 47,2 / 48,1
- dropfiles 1000: 0,1 / 0,1 / 0,1 / 0,1 / 0,1

### 5.5 `overlay_pixels_1080p_4k` (ms)

- `overlay/dim 1080p`: 2,3 / 2,4 / 2,5 / 2,3 / 2,3
- `overlay/crop 1080p completo`: 2,9 / 2,5 / 4,2 / 3,7 / 3
- `overlay/crop 1080p región 1920x1080`: 2,5 / 3,3 / 4,4 / 4,6 / 3,1
- `overlay/dim 4K`: 11,1 / 9,3 / 9,1 / 9,7 / 10,1
- `overlay/crop 4K completo`: 11,3 / 9,8 / 9,7 / 13,6 / 18,4
- `overlay/crop 4K región 1920x1080`: 2,9 / 2,5 / 2,5 / 3,5 / 5

### 5.6 `compositor_flush` (ms/pasada) e `history_import_4k` (ms)

- DwmFlush: 6,414 / 6,85 / 6,72 / 6,432 / 6,605
- history/import 4K: 44 / 46,2 / 45 / 47,1 / 46,7

## 6. Repeticiones por varianza

Criterio: algún metric con **máximo > 1,5 x mediana** en la ronda válida. Se repitieron 5 veces más (invocaciones separadas, misma ventana) los tres benchmarks afectados: `gallery_frame_items`, `gallery_set_items_hidden_visible` y `overlay_pixels_1080p_4k`.

| Metric | 5 pasadas (mediana; mín–máx) | 5 repeticiones (mediana; mín–máx) | 10 juntas (n; mediana; máx) |
|---|---|---|---|
| `overlay/crop 4K completo` | 11,3; 9,7–18,4 | 11; 10,3–12,8 | 10; 11,15; 18,4 |
| `overlay/crop 4K región 1920x1080` | 2,9; 2,5–5 | 2,8; 2,7–3,5 | 10; 2,85; 5 |
| `gallery/set_items oculta 1000` | 0,3; 0,3–0,5 | 0,3; 0,3–0,3 | 10; 0,3; 0,5 |
| `gallery/set_items visible 1000` | 0,4; 0,4–0,6 | 0,4; 0,4–0,5 | 10; 0,4; 0,6 |
| `gallery/set_items visible 5000` | 1,4; 1,3–2,3 | 1,4; 1,3–2,1 | 10; 1,4; 2,3 |
| `gallery/frame 100 todos` | 0,015; 0,014–0,026 | 0,017; 0,015–0,024 | 10; 0,015; 0,026 |
| `gallery/frame 100 1 seleccionado` | 0,01; 0,008–0,016 | 0,009; 0,008–0,015 | 10; 0,009; 0,016 |

Lectura: los picos que dispararon el criterio (18,4 ms en crop 4K, 5,0 ms en la región 4K, 2,3 ms en visible 5000, 0,026 ms/frame en 100 ítems) **no se reproducen** en las 5 repeticiones; las medianas de 10 muestras quedan estables. Son ruido de la máquina, no un cambio de coste. Los valores por debajo de ~0,05 ms están en el límite de resolución del cronómetro y son los más dudosos.

## 7. Bytes impresos frente a lo esperado por A1/A2

| Arnés | Bytes impresos | Esperado en A1/A2 | Lectura |
|---|---:|---|---|
| pin pico 1080p | 10920960 | A1 #16: `F` + preview ≤ 4,67 MB; acota el peor caso cuadrado de preview | Coincide por debajo: la preview real es 1080x608 = 2626560 B, no 1080x1080 |
| pin pico 4K | 35804160 | A1 #16: ~37,8 MB @4K como cota | Coincide por debajo por la misma razón (preview no cuadrada) |
| clipboard RGBA 4K | 33177600 | A1 #9: `F(w,h)` = 33,2 MB @4K | Exacto |
| CF_DIBV5 | 33177724 | A1 #10: `F` + 124 B | Exacto |
| CF_DIB | 24883240 | A1 #11: `pitch(w,3)·h + 40` ≈ 3/4·F | Exacto con la fórmula |
| DIBs sumados | 58060964 | A1 #13/#14: retenido ≈ 61 MB + png; pico ≈ 2,75·F + png | Los componentes suman 58,06 MB: ~3 MB menos que el «≈61 MB» del resumen de A1; los sumandos de A1 (33,2 + 24,9) sí cuadran |
| overlay buffers 1080p | 41472000 | A1 #6: ~5·F = 41,5 MB @1080p | Exacto |
| overlay buffers 4K | 165888000 | A1 #6: ~5·F = 165,9 MB @4K | Exacto |
| gallery/frame 5000 (2 clones) | 1670000 | A2-09: n=5000 → ~0,75–0,95 MB clonados por evento | 835000 B por clon, dentro del rango |
| history/import 4K | 756595 | A1 #27: tamaño del PNG | Solo se imprime el PNG; el RGBA de validación es transitorio y no se imprime |

Los bytes del overlay y del pin son **teóricos** (búferes calculados), no picos medidos de working set; los DIB son calculados con la fórmula de cabecera + filas, no verificados contra el bloque real.

## 8. Qué no se pudo medir o es dudoso

- **Nada de memoria real:** no hay sonda de working set en esta ronda; los bytes de §3 y §7 son tamaños de búfer o cálculos, no picos del proceso.
- **`DwmFlush`:** sin ventanas propias ocultas es una cota inferior del coste del compositor (no se puede ocultar ventanas de Rune desde el arnés).
- **Overlay:** solo se miden las fases por píxel (`darken_pixels`, `crop_bgra_to_rgba`) sobre un DIB sintético; el overlay real (modal, captura de escritorio) no se abre.
- **Portapapeles:** no se mide la serialización DIB ni la publicación real; los bytes de los DIB son calculados.
- **Pin:** el pico es teórico; la caché es nueva por pasada y no se mide la re-decodificación tras desalojo ni la latencia del worker.
- **Galería:** las 48 miniaturas se encolan en los decodificadores de Rune y no se esperan; se mide la reconciliación/encolado, no la decodificación.
- **Valores diminutos:** los de galería por debajo de 0,05 ms (y los «0,0 ms») están limitados por la resolución del cronómetro; úsense solo como orden de magnitud.
- **Sensibilidad a la carga:** las cifras de esta ronda son más altas que la primera ronda descartada y que PERF-BASE-1 en combine, pin y lote; no se investigó. No usar para concluir regresiones sin repetir en una ventana comparable.
- **Solo Windows:** no se midió en Linux.

## 9. Reproducir

1. Partir de `7b63569` con `src/perf_bench.rs` de PERF-W-M1 aplicado.
2. `cargo build --release --locked --tests`.
3. Fijar `LOCALAPPDATA` a una ruta que contenga `capturador-perf` y repetir 5 veces el filtro completo del §2, comprobando antes y después de cada pasada que no hay `cargo`/`rustc` ajenos.
4. Repetir 5 veces más los tres filtros de varianza del §2.
