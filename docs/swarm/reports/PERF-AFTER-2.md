# PERF-AFTER-2 · A/B de rendimiento de la ronda (arnés `perf_bench`)

- **Fecha:** 2026-12-12
- **Alcance:** solo medición. No se modificó el árbol principal ni su historial; no se hizo commit ni push en `main`. El único archivo escrito en el repositorio es este informe. Los worktrees temporales no se borran.
- **Perfil de medida:** `--release`, `--locked`, `--test-threads=1`, `--exact --ignored --nocapture`.
- **Convención:** 1 ms = 1 milisegundo; los decimales van con coma en la prosa y con punto dentro de las tablas (transcripción del arnés). Se muestran hasta 3 decimales (el arnés imprime 1 decimal en ms y 3 en ms/frame). Δ = mediana new − mediana old; Δ % sobre la mediana old; negativo = mejora.

## 1. Worktrees, commits y comandos

| Lado | Worktree | Commit | Contenido |
|---|---|---|---|
| `old` | `C:\Users\Usuario\AppData\Local\Temp\opencode\perf-ab\old` | `3a83fb5` | `7b63569` (base de la ronda) + cherry-pick de `a499644` (solo `src/perf_bench.rs`) |
| `new` | `C:\Users\Usuario\AppData\Local\Temp\opencode\perf-ab\new` | `47af9e8` | `main` (HEAD): «docs(swarm): record the performance round 3c2 worker reports and integration» |

`git cherry-pick a499644` aplicó **sin conflictos** (1 archivo, 370 inserciones y 1 borrado). El arnés es idéntico en ambos lados (`git diff a499644 HEAD -- src/perf_bench.rs` vacío), así que la comparación es válida para la ronda completa: cubre todos los commits de rendimiento entre `7b63569` y `47af9e8`, no solo el tramo posterior al arnés.

Builds (uno por worktree, con `CARGO_TARGET_DIR` distinto para conservar ambos binarios):

```powershell
# en ...\perf-ab\old
$env:CARGO_TARGET_DIR = '...\perf-ab\target-old'
cargo build --release --locked --tests

# en ...\perf-ab\new
$env:CARGO_TARGET_DIR = '...\perf-ab\target-new'
cargo build --release --locked --tests
```

Ambos builds terminaron sin errores. El binario de pruebas es el mismo nombre en los dos lados:
`target-<lado>\release\build\capturador\6c6dafd9f6a8c384\out\capturador-6c6dafd9f6a8c384.exe`.
Cada lado contiene los 10 benchmarks (verificado con `--list`).

Cada medición es una invocación del binario de pruebas con el filtro exacto:

```powershell
$env:LOCALAPPDATA = '...\perf-ab\capturador-perf-<lado>'   # contiene "capturador-perf": la fase import_png de combine se ejecuta
& '<exe>' 'perf_bench::gallery_frame_items' --exact --ignored --nocapture --test-threads=1
```

En la campaña se usa `Start-Process -Wait -PassThru` en lugar de `&` para esperar al binario (es de subsistema GUI y PowerShell no espera con `&`; ver §5). Antes y después de cada ejecución se comprueba `Get-Process cargo,rustc`: si aparece alguno ajeno, el par completo se descarta y se repite. 5 pares válidos por benchmark, alternando old,new,old,new…; ningún benchmark necesitó reducir n.

## 2. Condiciones de la máquina

| Dato | Valor |
|---|---|
| CPU | AMD Ryzen 7 7800X3D (8 núcleos, 16 hilos) |
| RAM | 32 GB (32729624 KB visibles); libre al terminar la campaña: 16321068 KB |
| SO | Windows 11 Pro 10.0.26300 |
| Toolchain | cargo 1.100.1 (3acc79c0c 2026-11-05), rustc 1.100.1 (20ddd0171 2026-11-25) |
| Plan de energía | **Equilibrado** (`381b4222-f694-41f0-9685-ff5bb260df2e`); no se cambió |
| Perfiles usados | `...\perf-ab\capturador-perf-old` y `...\perf-ab\capturador-perf-new` (nunca el perfil real) |
| Carga | 26 % al terminar; procesos ajenos no controlados (Chrome, OpenCode, Explorer y builds de otras sesiones) |

No se tocó el registro de Windows, ni el portapapeles real, ni las preferencias reales. Los benchmarks usan datos sintéticos y directorios temporales.

## 3. Tabla resumen

n = muestras válidas por lado (5 invocaciones; en el pin, 3 pasadas internas por invocación = 15). Mediana de n impar = valor central. «Ruido» = máximo > 1,5 × mediana en algún lado.

| Benchmark (métrica principal) | n | old mediana | new mediana | Δ ms | Δ % | old mín–máx | new mín–máx | Ruido |
|---|---:|---:|---:|---:|---:|---|---|---|
| `combine/total (sin abrir el almacén)` | 5 | 341.7 | 260.2 | −81.5 | −23.9 % | 338.4–343.8 | 258.9–263 | no |
| `history/scan cold (50 entradas 1920x1080)` | 5 | 141 | 142.9 | +1.9 | +1.3 % | 139.8–145.4 | 142.6–156.4 | no |
| `import store/antes (encode memoria + import_png)` | 5 | 225.1 | 169.2 | −55.9 | −24.8 % | 224.6–227.1 | 166.6–175 | no |
| `gallery/frame 5000 ítems, todos [ms/frame]` | 5 | 7.18 | 0.681 | −6.499 | −90.5 % | 7.061–7.403 | 0.622–0.84 | no |
| `gallery/set_items visible 5000 ítems` | 5 | 1.4 | 1.3 | −0.1 | −7.1 % | 1.3–1.5 | 1.3–1.4 | no |
| `pin/decode_preview 4K (15 pasadas internas)` | 15 | 60.8 | 61.8 | +1 | +1.6 % | 59.6–76.6 | 59.8–66.8 | no |
| `clipboard/publish decode 4K (PNG -> RGBA8)` | 5 | 42.3 | 41.6 | −0.7 | −1.7 % | 42–45 | 41–42 | no |
| `overlay/crop 4K completo -> RGBA` | 5 | 9.8 | 6.8 | −3 | −30.6 % | 9.6–10.2 | 6.5–6.9 | no |
| `compositor/DwmFlush [ms/pasada]` | 5 | 6.665 | 6.461 | −0.204 | −3.1 % | 6.289–6.958 | 6.314–6.839 | no |
| `history/import 4K (decode de validación + copia + fsync + índice)` | 5 | 48.8 | 17.6 | −31.2 | −63.9 % | 46.6–49.6 | 17–18.4 | no |

## 4. Detalle por benchmark (todas las métricas y todas las pasadas)

Cada celda «pasadas» lista las n muestras en orden cronológico. ⚠ = máximo > 1,5 × mediana en algún lado (ruido según el criterio).

### combine_pipeline_8x1080p

| Métrica | old (pasadas) | new (pasadas) | old mediana | new mediana | Δ mediana |
|---|---|---|---:|---:|---:|
| `combine/decode+combine (8x1920x1080 -> 3840x4320)` | 117.1 / 116 / 114.8 / 118.2 / 115.3 | 95.4 / 95.3 / 95 / 95.1 / 95.5 | 116 | 95.3 | −20.7 ms (−17.8 %) |
| `combine/encode PNG (RGB8 Level(3) Adaptive)` | 158.3 / 160.4 / 161.6 / 159.8 / 161.9 | 160.3 / 158.9 / 160.4 / 160.1 / 160.7 | 160.4 | 160.3 | −0.1 ms (−0.1 %) |
| `combine/import_png (decodifica + escribe + fsync)` | 63 / 62.4 / 65.3 / 65.7 / 65.5 | 4.5 / 4.6 / 7.7 / 4.9 / 4.2 | 65.3 | 4.6 | −60.7 ms (−93.0 %) ⚠ |
| `combine/total (sin abrir el almacén)` | 338.4 / 338.8 / 341.7 / 343.8 / 342.7 | 260.2 / 258.9 / 263 / 260.1 / 260.4 | 341.7 | 260.2 | −81.5 ms (−23.9 %) |

### history_scan_50x1080p

| Métrica | old (pasadas) | new (pasadas) | old mediana | new mediana | Δ mediana |
|---|---|---|---:|---:|---:|
| `history/scan warm (50 entradas 1920x1080)` | 6.3 / 6.4 / 6.4 / 6.5 / 6.1 | 6.2 / 6 / 6.5 / 6 / 6.6 | 6.4 | 6.2 | −0.2 ms (−3.1 %) |
| `history/scan cold (50 entradas 1920x1080)` | 139.8 / 141 / 145.4 / 145 / 140.9 | 142.9 / 142.6 / 149.1 / 142.9 / 156.4 | 141 | 142.9 | +1.9 ms (+1.3 %) |

### batch::tests::perf_bench_import_paths_3840x4320

| Métrica | old (pasadas) | new (pasadas) | old mediana | new mediana | Δ mediana |
|---|---|---|---:|---:|---:|
| `import store/antes (encode memoria + import_png)` | 227.1 / 225.1 / 224.6 / 225.1 / 226.7 | 169.4 / 175 / 166.6 / 168 / 169.2 | 225.1 | 169.2 | −55.9 ms (−24.8 %) |
| `import store/después (import_image)` | 164.2 / 162.3 / 162.9 / 163.3 / 165.1 | 165.1 / 164 / 163.9 / 162.8 / 161.4 | 163.3 | 163.9 | +0.6 ms (+0.4 %) |

### gallery_frame_items

| Métrica | old (pasadas) | new (pasadas) | old mediana | new mediana | Δ mediana |
|---|---|---|---:|---:|---:|
| `gallery/frame 100 ítems, sin selección [total]` | 0 / 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 / 0 | 0 | 0 | 0 ms (–) |
| `gallery/frame 100 ítems, sin selección [ms/frame]` | 0 / 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 / 0 | 0 | 0 | 0 ms (–) |
| `gallery/frame 100 ítems, 1 seleccionado [total]` | 0.8 / 0.8 / 0.8 / 0.9 / 0.9 | 0.1 / 0.1 / 0.1 / 0.1 / 0.1 | 0.8 | 0.1 | −0.7 ms (−87.5 %) |
| `gallery/frame 100 ítems, 1 seleccionado [ms/frame]` | 0.008 / 0.008 / 0.008 / 0.009 / 0.009 | 0.001 / 0.001 / 0.001 / 0.001 / 0.001 | 0.008 | 0.001 | −0.007 ms (−87.5 %) |
| `gallery/frame 100 ítems, todos [total]` | 1.4 / 1.4 / 1.4 / 1.5 / 1.5 | 0.4 / 0.5 / 0.4 / 0.4 / 0.4 | 1.4 | 0.4 | −1 ms (−71.4 %) |
| `gallery/frame 100 ítems, todos [ms/frame]` | 0.014 / 0.014 / 0.014 / 0.015 / 0.015 | 0.004 / 0.005 / 0.004 / 0.004 / 0.004 | 0.014 | 0.004 | −0.01 ms (−71.4 %) |
| `gallery/frame 1000 ítems, sin selección [total]` | 0 / 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 / 0 | 0 | 0 | 0 ms (–) |
| `gallery/frame 1000 ítems, sin selección [ms/frame]` | 0 / 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 / 0 | 0 | 0 | 0 ms (–) |
| `gallery/frame 1000 ítems, 1 seleccionado [total]` | 4 / 4.1 / 4.2 / 4.4 / 4.3 | 0.1 / 0.1 / 0.1 / 0.1 / 0.1 | 4.2 | 0.1 | −4.1 ms (−97.6 %) |
| `gallery/frame 1000 ítems, 1 seleccionado [ms/frame]` | 0.2 / 0.206 / 0.21 / 0.221 / 0.214 | 0.004 / 0.005 / 0.004 / 0.004 / 0.004 | 0.21 | 0.004 | −0.206 ms (−98.1 %) |
| `gallery/frame 1000 ítems, todos [total]` | 5.2 / 5.3 / 5.2 / 5.4 / 5.2 | 0.9 / 0.9 / 0.9 / 0.8 / 0.7 | 5.2 | 0.9 | −4.3 ms (−82.7 %) |
| `gallery/frame 1000 ítems, todos [ms/frame]` | 0.517 / 0.533 / 0.517 / 0.54 / 0.518 | 0.088 / 0.086 / 0.089 / 0.078 / 0.071 | 0.518 | 0.086 | −0.432 ms (−83.4 %) |
| `gallery/frame 5000 ítems, sin selección [total]` | 0 / 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 / 0 | 0 | 0 | 0 ms (–) |
| `gallery/frame 5000 ítems, sin selección [ms/frame]` | 0 / 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 / 0 | 0 | 0 | 0 ms (–) |
| `gallery/frame 5000 ítems, 1 seleccionado [total]` | 3.8 / 3.5 / 3.4 / 3.5 / 3.5 | 0.1 / 0.1 / 0.1 / 0.1 / 0.1 | 3.5 | 0.1 | −3.4 ms (−97.1 %) |
| `gallery/frame 5000 ítems, 1 seleccionado [ms/frame]` | 0.768 / 0.693 / 0.683 / 0.698 / 0.705 | 0.02 / 0.019 / 0.02 / 0.02 / 0.019 | 0.698 | 0.02 | −0.678 ms (−97.1 %) |
| `gallery/frame 5000 ítems, todos [total]` | 21.2 / 22.2 / 22.1 / 21.4 / 21.5 | 1.9 / 1.9 / 2 / 2.5 / 2.2 | 21.5 | 2 | −19.5 ms (−90.7 %) |
| `gallery/frame 5000 ítems, todos [ms/frame]` | 7.061 / 7.403 / 7.375 / 7.126 / 7.18 | 0.622 / 0.65 / 0.681 / 0.84 / 0.726 | 7.18 | 0.681 | −6.499 ms (−90.5 %) |

### gallery_set_items_hidden_visible

| Métrica | old (pasadas) | new (pasadas) | old mediana | new mediana | Δ mediana |
|---|---|---|---:|---:|---:|
| `gallery/set_items oculta 100 ítems` | 0 / 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 / 0 | 0 | 0 | 0 ms (–) |
| `gallery/set_items visible 100 ítems` | 0.3 / 0.2 / 0.2 / 0.2 / 0.2 | 0 / 0 / 0 / 0 / 0 | 0.2 | 0 | −0.2 ms (−100.0 %) |
| `gallery/set_items oculta 1000 ítems` | 0.3 / 0.3 / 0.3 / 0.3 / 0.3 | 0.3 / 0.3 / 0.3 / 0.3 / 0.3 | 0.3 | 0.3 | 0 ms (0.0 %) |
| `gallery/set_items visible 1000 ítems` | 0.4 / 0.5 / 0.4 / 0.4 / 0.4 | 0.3 / 0.3 / 0.3 / 0.3 / 0.3 | 0.4 | 0.3 | −0.1 ms (−25.0 %) |
| `gallery/set_items oculta 5000 ítems` | 1.4 / 1.4 / 1.4 / 1.4 / 1.3 | 1.4 / 1.3 / 1.4 / 1.3 / 1.4 | 1.4 | 1.4 | 0 ms (0.0 %) |
| `gallery/set_items visible 5000 ítems` | 1.5 / 1.3 / 1.4 / 1.5 / 1.3 | 1.3 / 1.3 / 1.4 / 1.3 / 1.4 | 1.4 | 1.3 | −0.1 ms (−7.1 %) |

### pin_preview_decode_1080p_4k

| Métrica | old (pasadas) | new (pasadas) | old mediana | new mediana | Δ mediana |
|---|---|---|---:|---:|---:|
| `pin/decode_preview 1080p pasada 1` | 28.3 / 28.9 / 28 / 27.8 / 28.2 | 27.4 / 28.2 / 28.4 / 28 / 28.8 | 28.2 | 28.2 | 0 ms (0.0 %) |
| `pin/decode_preview 1080p pasada 2` | 23.2 / 23.5 / 23.5 / 24.4 / 23.9 | 23.2 / 23.6 / 23.7 / 23.6 / 23.2 | 23.5 | 23.6 | +0.1 ms (+0.4 %) |
| `pin/decode_preview 1080p pasada 3` | 23.3 / 23.8 / 23.5 / 24.4 / 23.9 | 23.3 / 24.1 / 24.1 / 26.1 / 23.1 | 23.8 | 24.1 | +0.3 ms (+1.3 %) |
| `pin/decode_preview 4K pasada 1` | 64.5 / 65.1 / 66.1 / 76.6 / 67.1 | 64.8 / 66.1 / 66.8 / 66.2 / 64.6 | 66.1 | 66.1 | 0 ms (0.0 %) |
| `pin/decode_preview 4K pasada 2` | 59.6 / 60.7 / 60.5 / 76.1 / 59.9 | 61.8 / 61.1 / 61.7 / 61 / 65.3 | 60.5 | 61.7 | +1.2 ms (+2.0 %) |
| `pin/decode_preview 4K pasada 3` | 60 / 60.7 / 60.8 / 62.2 / 59.9 | 60.1 / 63 / 61.5 / 61.4 / 59.8 | 60.7 | 61.4 | +0.7 ms (+1.2 %) |

### clipboard_publish_decode_4k

| Métrica | old (pasadas) | new (pasadas) | old mediana | new mediana | Δ mediana |
|---|---|---|---:|---:|---:|
| `clipboard/publish decode 4K (PNG -> RGBA8)` | 42.1 / 42.5 / 45 / 42.3 / 42 | 41.2 / 41 / 41.8 / 41.6 / 42 | 42.3 | 41.6 | −0.7 ms (−1.7 %) |
| `clipboard/dropfiles 1000 rutas (sin publicar)` | 0.1 / 0.1 / 0.1 / 0.1 / 0.1 | 0.3 / 0.3 / 0.3 / 0.3 / 0.3 | 0.1 | 0.3 | +0.2 ms (+200.0 %) |

### overlay_pixels_1080p_4k

| Métrica | old (pasadas) | new (pasadas) | old mediana | new mediana | Δ mediana |
|---|---|---|---:|---:|---:|
| `overlay/dim 1080p BGRX in place` | 2.4 / 3 / 2.3 / 2.3 / 2.3 | 1.9 / 1.8 / 1.7 / 1.7 / 1.7 | 2.3 | 1.7 | −0.6 ms (−26.1 %) |
| `overlay/crop 1080p completo -> RGBA` | 2.4 / 2.9 / 2.5 / 2.5 / 2.5 | 1.8 / 2.3 / 1.7 / 1.7 / 1.7 | 2.5 | 1.7 | −0.8 ms (−32.0 %) |
| `overlay/crop 1080p región 1920x1080 -> RGBA` | 2.5 / 2.5 / 3.1 / 2.5 / 2.6 | 1.7 / 1.7 / 1.8 / 1.7 / 1.7 | 2.5 | 1.7 | −0.8 ms (−32.0 %) |
| `overlay/dim 4K BGRX in place` | 9.3 / 9.2 / 9.1 / 9.1 / 9.2 | 6.9 / 6.9 / 6.9 / 6.9 / 7.3 | 9.2 | 6.9 | −2.3 ms (−25.0 %) |
| `overlay/crop 4K completo -> RGBA` | 9.8 / 10.2 / 9.6 / 9.8 / 10.1 | 6.5 / 6.9 / 6.5 / 6.8 / 6.8 | 9.8 | 6.8 | −3 ms (−30.6 %) |
| `overlay/crop 4K región 1920x1080 -> RGBA` | 2.4 / 3.5 / 2.6 / 2.5 / 2.7 | 1.7 / 2 / 1.7 / 1.9 / 2.3 | 2.6 | 1.9 | −0.7 ms (−26.9 %) |

### compositor_flush

| Métrica | old (pasadas) | new (pasadas) | old mediana | new mediana | Δ mediana |
|---|---|---|---:|---:|---:|
| `compositor/DwmFlush [ms/pasada]` | 6.763 / 6.289 / 6.958 / 6.449 / 6.665 | 6.461 / 6.839 / 6.476 / 6.418 / 6.314 | 6.665 | 6.461 | −0.204 ms (−3.1 %) |

### history_import_4k

| Métrica | old (pasadas) | new (pasadas) | old mediana | new mediana | Δ mediana |
|---|---|---|---:|---:|---:|
| `history/import 4K (decode de validación + copia + fsync + índice)` | 47.8 / 48.8 / 49.6 / 49 / 46.6 | 18.4 / 17.3 / 17.6 / 17.9 / 17 | 48.8 | 17.6 | −31.2 ms (−63.9 %) |

## 5. Rondas descartadas

**Ronda 0 (completa, descartada).** La primera tanda se lanzó con `& '<exe>'` desde PowerShell. En Windows, PowerShell no espera a binarios de subsistema GUI, así que el proceso del test seguía corriendo cuando arrancaba el siguiente: old y new se solaparon y la comprobación de carga ajena se hacía antes de que el test terminara. Se descartaron todas sus cifras (5 pares de combine, 5 de gallery_frame, 10 intentos de history_scan, 10 de batch y 3 ejecuciones sueltas de compositor). Ninguna cifra de esa ronda aparece en este informe. La campaña se rehízo con `Start-Process -Wait -PassThru`.

**Pares descartados en la ronda válida** (por `cargo`/`rustc` ajenos; nunca se mató ningún proceso):

| Benchmark | Intentos | Pares válidos | Pares descartados |
|---|---:|---:|---:|
| `combine_pipeline_8x1080p` | 5 | 5 | 0 |
| `history_scan_50x1080p` | 6 | 5 | 1 |
| `perf_bench_import_paths_3840x4320` | 7 | 5 | 2 |
| `gallery_frame_items` | 5 | 5 | 0 |
| `gallery_set_items_hidden_visible` | 5 | 5 | 0 |
| `pin_preview_decode_1080p_4k` | 6 | 5 | 1 |
| `clipboard_publish_decode_4k` | 5 | 5 | 0 |
| `overlay_pixels_1080p_4k` | 6 | 5 | 1 |
| `compositor_flush` | 5 | 5 | 0 |
| `history_import_4k` | 8 | 5 | 3 |

En total: 50 pares válidos (100 ejecuciones) y 8 pares descartados. Todos los pares descartados tenían algún `cargo`/`rustc` de otra sesión en la comprobación previa o posterior.

## 6. Qué no es comparable o es dudoso

- **Bytes impresos** por el arnés (tamaños de búfer, DIB calculados, pico teórico del pin): son tamaños, no tiempos; no se comparan.
- **Portapapeles:** solo se mide el decode del PNG 4K y `dropfiles` (serialización de 1000 rutas). La serialización DIB y la publicación real no se miden: `dib_block` es privada y publicar abriría el portapapeles real. Los tamaños de CF_DIB/CF_DIBV5 son calculados.
- **`compositor_flush`:** `DwmFlush` sin ventanas propias que ocultar es una cota inferior; ocultar ventanas de Rune no es alcanzable desde el arnés.
- **Pin:** el pico de memoria es teórico (RGBA original + preview); la caché es nueva por pasada y no se mide la latencia del worker ni la re-decodificación tras desalojo.
- **Galería:** las 48 miniaturas se encolan en los decodificadores de Rune y no se esperan; se mide reconciliación/encolado, no decodificación. Los valores por debajo de ~0,05 ms (los «0» y 0,1–0,3) están en el límite del cronómetro.
- **`clipboard/dropfiles 1000 rutas`:** 0,1 → 0,3 ms (+200 %). La diferencia absoluta es de 0,2 ms, en el límite de resolución: no es una regresión significativa.
- **`gallery/set_items visible 100`:** 0,2 → 0,0 ms (−100 %): artefacto de resolución, no una mejora real.
- **`history/scan cold`:** 141 → 142,9 ms (+1,3 %): sin diferencia atribuible. No reproduce los 7,1 ms publicados en `AFTER-perf.md` (otra sesión y otra fecha); no hay una explicación verificada y no se atribuye a la ronda.
- **`combine/import_png`:** la mediana new está marcada como ruido (máx 7,7 > 1,5 × 4,6), pero la caída (−93 %) es mucho mayor que la dispersión.
- **`compositor_flush`** (−3,1 %) y **`clipboard/publish decode`** (−1,7 %): del orden del ruido; no se leen como mejoras.
- **Datos sintéticos y caché del SO:** los tiempos absolutos no representan capturas reales. Solo Windows; no se midió en Linux.
- **Carga ajena:** hubo builds de otras sesiones durante la ventana de medida; los pares afectados se descartaron. Los pares válidos no tenían `cargo`/`rustc` antes ni después de cada ejecución, pero no se puede descartar una carga no detectable que empiece y termine dentro de una ejecución.

## 7. Reproducir

1. `git worktree add --detach <tmp>\old 7b63569` y `git -C <tmp>\old cherry-pick a499644`.
2. `git worktree add --detach <tmp>\new main`.
3. Compilar cada worktree con `cargo build --release --locked --tests` y un `CARGO_TARGET_DIR` propio.
4. Fijar `LOCALAPPDATA` a una ruta que contenga `capturador-perf` y ejecutar cada filtro con `--exact --ignored --nocapture --test-threads=1`, alternando old/new y comprobando `cargo`/`rustc` ajenos antes y después de cada ejecución.
