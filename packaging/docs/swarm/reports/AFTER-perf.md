# AFTER de rendimiento (arnés `perf_bench`)

- **Fecha:** 2026-12-11
- **Commit medido:** `e47efd3` (HEAD, rama actual), máquina ociosa y sin otros
  workers activos.
- **Referencia:** `docs/swarm/reports/BASELINE-perf.md` (commit base
  `71e1e4c`).
- **Alcance:** solo medición. No se modifica código de producción ni se
  commitea nada; este documento es el único artefacto nuevo.

## 1. Metodología

La misma que el baseline:

- Perfil `--release` (optimizado), `--locked`, `--test-threads=1`,
  `--ignored --nocapture`.
- `$env:LOCALAPPDATA` apuntando a un perfil temporal
  (`$env:TEMP\capturador-perf-profile`) para que la fase `import_png` del
  benchmark de combinación se ejecute (en esta campaña se ejecutó: aparecen sus
  cifras, no `OMITIDO`).
- Tres ejecuciones completas del filtro `perf_bench`:

```powershell
$env:LOCALAPPDATA = Join-Path $env:TEMP 'capturador-perf-profile'
cargo test --release --locked perf_bench -- --ignored --nocapture --test-threads=1
```

Ese filtro ejecuta los tres benchmarks ignorados: `perf_bench::combine_pipeline_8x1080p`,
`perf_bench::history_scan_50x1080p` y
`batch::tests::perf_bench_import_paths_3840x4320`. Se toma mediana, mínimo y
máximo de las tres pasadas. La primera pasada compiló (24,7 s) pero el tiempo
de compilación queda fuera de las mediciones, que son internas a cada test.

Qué mide cada uno (sin cambios en el arnés):

- **combine:** 8 PNG sintéticos 1920x1080 → `combine_from_paths` (fase
  `decode+combine`) → `encode_capture_png` (fase `encode`) →
  `Store::import_png` (fase `import_png`, decodifica, escribe y `fsync`).
- **history:** 50 entradas 1920x1080 importadas con `History::import_png`;
  una pasada de `History::scan()` con caché (`warm`) y otra tras
  `clear_scan_cache()` (`cold`).
- **batch:** A/B interno del almacén: codificar 3840x4320 en memoria +
  `import_png` (antes) frente a `import_image` (después).

## 2. Números medidos (3 ejecuciones)

| Benchmark / fase | Mediana | Mínimo | Máximo |
|---|---:|---:|---:|
| combine / decode+combine (8x1080p → 3840x4320) | **95,2** | 94,8 | 96,5 |
| combine / encode PNG (RGB8 Level(3) Adaptive) | **161,5** | 161,1 | 162,9 |
| combine / import_png (decodifica + escritura + fsync) | **62,9** | 62,4 | 63,9 |
| combine / total (sin abrir el almacén) | **320,2** | 318,7 | 322,3 |
| history / scan warm (50 entradas 1080p) | **5,8** | 5,7 | 6,0 |
| history / scan cold (50 entradas 1080p) | **7,1** | 7,0 | 7,1 |
| batch / import store "antes" (encode memoria + import_png) | **223,9** | 223,6 | 223,9 |
| batch / import store "después" (import_image) | **165,1** | 163,0 | 169,5 |

Ejecuciones individuales (ms):

| Ejecución | decode+combine | encode | import_png | total combine | history warm | history cold | batch antes | batch después |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 96,5 | 162,9 | 62,9 | 322,3 | 6,0 | 7,0 | 223,9 | 169,5 |
| 2 | 94,8 | 161,5 | 62,4 | 318,7 | 5,7 | 7,1 | 223,6 | 163,0 |
| 3 | 95,2 | 161,1 | 63,9 | 320,2 | 5,8 | 7,1 | 223,9 | 165,1 |

## 3. Antes / después

Solo se comparan fases medidas con la misma metodología y el mismo arnés en
el mismo equipo. Delta = mediana después − mediana baseline.

| Benchmark / fase | Baseline | Después | Delta (ms) | Delta (%) | ¿Comparable? |
|---|---:|---:|---:|---:|---|
| combine / decode+combine | 98,1 | 95,2 | −2,9 | −3,0 % | Sí |
| combine / encode PNG | 162,4 | 161,5 | −0,9 | −0,6 % | Sí |
| combine / import_png | 65,2 | 62,9 | −2,3 | −3,5 % | Sí |
| combine / total | 326,7 | 320,2 | −6,5 | −2,0 % | Sí |
| history / scan (frío) | 500,9 | 7,1 | −493,8 | −98,6 % | Sí, con matiz |

Lectura:

- El pipeline de combinar mejora entre un 2 % y un 3,5 % en cada fase; el
  total baja un 2,0 %. Las diferencias son pequeñas y del orden del ruido de
  una máquina de escritorio, pero las tres ejecuciones quedan por debajo de
  las del baseline en todas las fases. El código de `src/combine.rs` no
  cambió entre el baseline y este commit, así que la comparación es directa.
- El escaneo del historial en frío baja de 500,9 ms a 7,1 ms (−98,6 %). El
  matiz: entre ambos informes se aplicó `43a2622` (*scan without decoding and
  cache entries incrementally*), que es justo la optimización que se quiere
  medir. La fase es la misma (`History::scan()` sobre 50 entradas), pero la
  implementación ya no decodifica cada PNG; el propio arnés etiqueta la
  pasada en frío como comparable con el baseline. La pasada en caliente no
  tiene equivalente anterior.

## 4. Qué NO es comparable

- **history / scan warm:** fase nueva (caché de escaneo), sin cifra en el
  baseline. No se compara.
- **batch / import store "antes" y "después":** el baseline no mide este
  benchmark, así que no hay antes/después contra `BASELINE-perf.md`. Solo es
  válido el A/B interno de la misma ejecución: 223,9 → 165,1 ms de mediana
  (−58,8 ms, −26,3 %) a favor de `import_image`. Además, el "antes" de este
  benchmark (codificar 3840x4320 + importar) no equivale a la fase
  `import_png` del baseline (importar un PNG ya codificado).
- **Recuento de la suite:** el baseline documenta 971 pasadas y 5 ignoradas;
  ahora son 1032 pasadas y 6 ignoradas. La diferencia es por tests nuevos
  añadidos desde entonces, no una comparación de rendimiento.
- **Datos sintéticos, caché del sistema operativo y ruido:** igual que en el
  baseline, los tiempos absolutos no representan capturas reales y las
  lecturas salen de caché (salvo el `fsync` de la importación). Los rangos
  del baseline eran más anchos (la tercera pasada del historial fue 534,6 ms);
  aquí las tres ejecuciones fueron muy estables.

## 5. Entorno

| Dato | Valor |
|---|---|
| CPU | AMD Ryzen 7 7800X3D (8 núcleos, 16 hilos) |
| RAM | 32 GB (31,2 GiB) |
| SO | Windows 11 Pro (win32) |
| Toolchain | rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05) |
| Perfil | `--release` (optimizado), `--locked`, `--test-threads=1` |
| Commit | `e47efd3` |

## 6. Reproducir

Desde la raíz del repo, en PowerShell, una ejecución:

```powershell
$env:LOCALAPPDATA = Join-Path $env:TEMP 'capturador-perf-profile'
cargo test --release --locked perf_bench -- --ignored --nocapture --test-threads=1
```

Repetir tres veces y quedarse con mediana/mínimo/máximo de las líneas
`[perf_bench] ...`. El perfil temporal se puede borrar con
`Remove-Item -Recurse (Join-Path $env:TEMP 'capturador-perf-profile')`.

## 7. Suite

`cargo test --locked` (debug, una vez):

```
test result: ok. 1032 passed; 0 failed; 6 ignored; 0 measured; 0 filtered out
```

En verde: 1032 pasadas, 0 fallidas, 6 ignoradas.
