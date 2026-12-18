# PERF-BASE-1: línea base de rendimiento del HEAD actual

- **Fecha:** 2026-12-11
- **Commit medido:** `7b63569` (`7b635692e84722b4956d4eeaf5d9e445f3b0d02f`, «docs: track the XPLAT research reports»)
- **Árbol:** sin cambios de fuente. Había informes sin seguimiento de otros workers; no se tocaron.
- **Alcance:** solo medición. No se modificó código, no se hizo commit ni push. Este informe es el único archivo escrito.
- **Perfil:** `--release`, `--locked`, `--test-threads=1`, `--ignored --nocapture`.
- **Conversión de unidades:** 1 MiB = 1 048 576 bytes. Los decimales van con coma (documentación en español); las cifras del arnés se transcribieron tal cual.

## 1. Condiciones de la máquina

| Dato | Valor |
|---|---|
| CPU | AMD Ryzen 7 7800X3D (8 núcleos, 16 hilos) |
| RAM | 32 GB (31,2 GiB visibles); libre en la primera lectura 9,1 GiB, tomada con un build ajeno en marcha |
| SO | Windows 11 Pro (win32) |
| GPU | NVIDIA GeForce RTX 4080 SUPER (línea que imprime Rune) |
| Toolchain | rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05) |
| Plan de energía | **Equilibrado** (GUID `381b4222-f694-41f0-9685-ff5bb260df2e`); no se cambió |
| Perfil aislado | `%TEMP%\opencode\perf-base\...` (nunca el `LOCALAPPDATA` real) |

Al empezar había otro `cargo`/`rustc` en marcha (rustc con ~422 MB y CPU acumulada; carga del 100 %). Se esperó a que terminara y **no se mató**. Las mediciones se hicieron sin otros `cargo`/`rustc` en marcha (comprobado). Durante la sesión la carga instantánea varió entre el 1 % y el 49 % por procesos ajenos (Chrome, OpenCode, Explorer); el plan de energía es el indicado arriba.

## 2. Comandos exactos

```powershell
# Perfil aislado para los benchmarks (la ruta debe contener "capturador-perf":
# si no, el benchmark de combinación omite la fase import_png).
$env:LOCALAPPDATA = Join-Path $env:TEMP 'opencode\perf-base\capturador-perf-profile'
New-Item -ItemType Directory -Force -Path $env:LOCALAPPDATA | Out-Null

# Una invocación = una pasada de un benchmark. Se repitió 5 veces cada filtro.
cargo test --release --locked -- --ignored --nocapture --test-threads=1 perf_bench::combine_pipeline_8x1080p
cargo test --release --locked -- --ignored --nocapture --test-threads=1 perf_bench::history_scan_50x1080p
cargo test --release --locked -- --ignored --nocapture --test-threads=1 batch::tests::perf_bench_import_paths_3840x4320
cargo test --release --locked -- --ignored --nocapture --test-threads=1 memory_probe_4k_dib
```

Builds usados:

- `cargo build --release --locked` (binario normal; usado para arranque con ventana e idle).
- `cargo build --release --locked --features rune/tooling` (necesario para los flags headless de Rune; comprobado con `--list-scenes`).

Antes de la tanda de idle se ejecutó `cargo clean -p capturador` y se reconstruyó con `cargo build --release --locked` (2,1 s) para no medir el binario que el target compartido tenía compilado con `rune/tooling`. No se tocó ningún archivo fuente.

## 3. Benchmarks del arnés (5 pasadas cada uno)

Única invocación por pasada, `--test-threads=1`. La primera invocación compila el binario de pruebas; esos segundos quedan fuera de las cifras internas.

### 3.1 `perf_bench::combine_pipeline_8x1080p` (ms)

| Pasada | decode+combine | encode PNG | import_png | total |
|---:|---:|---:|---:|---:|
| 1 | 103,2 | 177,9 | 65,6 | 346,7 |
| 2 | 100,6 | 164,1 | 71,6 | 336,3 |
| 3 | 97,3 | 163,4 | 64,4 | 325,0 |
| 4 | 95,3 | 167,5 | 64,2 | 327,0 |
| 5 | 102,4 | 183,3 | 65,1 | 350,8 |
| **Mediana** | **100,6** | **167,5** | **65,1** | **336,3** |
| Mínimo | 95,3 | 163,4 | 64,2 | 325,0 |
| Máximo | 103,2 | 183,3 | 71,6 | 350,8 |

### 3.2 `perf_bench::history_scan_50x1080p` (ms)

| Pasada | scan warm | scan cold |
|---:|---:|---:|
| 1 | 5,6 | 7,2 |
| 2 | 5,7 | 7,0 |
| 3 | 6,0 | 7,3 |
| 4 | 5,9 | 7,1 |
| 5 | 6,3 | 8,4 |
| **Mediana** | **5,9** | **7,2** |
| Mínimo | 5,6 | 7,0 |
| Máximo | 6,3 | 8,4 |

### 3.3 `batch::tests::perf_bench_import_paths_3840x4320` (ms)

| Pasada | «antes» (encode en memoria + import_png) | «después» (import_image) |
|---:|---:|---:|
| 1 | 240,9 | 164,5 |
| 2 | 221,4 | 161,4 |
| 3 | 219,6 | 159,9 |
| 4 | 223,1 | 164,6 |
| 5 | 222,4 | 163,7 |
| **Mediana** | **222,4** | **163,7** |
| Mínimo | 219,6 | 159,9 |
| Máximo | 240,9 | 164,6 |

A/B interno de la misma ejecución: **−58,7 ms (−26,4 %)** a favor de `import_image` (medianas).

### 3.4 `memory_probe_4k_dib` (pico de working set, bytes)

La prueba no imprime métricas: dura 3,42 s (40 iteraciones de 4K con 75 ms de espera). Las 5 pasadas por `cargo test` tardaron 3,41–3,43 s. El pico se midió lanzando el binario de pruebas directamente y muestreando `PeakWorkingSet64` cada 40 ms, con `CAPTURADOR_MEM_PROBE=old|new` (5 pasadas por modo):

| Pasada | `old` (DIB + Vec intermedio) | `new` (dib_block) |
|---:|---:|---:|
| 1 | 110039040 | 76836864 |
| 2 | 110018560 | 76836864 |
| 3 | 110034944 | 76845056 |
| 4 | 110030848 | 76849152 |
| 5 | 110026752 | 76832768 |
| **Mediana** | **110030848** (104,9 MiB) | **76836864** (73,3 MiB) |
| Mínimo | 110018560 | 76832768 |
| Máximo | 110039040 | 76849152 |

Diferencia de medianas: **33193984 bytes (31,7 MiB; −30,2 %)**. Incluye el coste base del arnés de pruebas, que no se resta.

## 4. Arranque con ventana real (marcas `[startup]`)

`CAPTURADOR_DIAG=1` y `CAPTURADOR_DIAG_FILE` a un archivo temporal; se esperó a que apareciera `primer_frame` (sondeo cada 5 ms) y se cerró **solo el proceso lanzado** por PID. 5 arranques. La semántica de las marcas es la del código (`src/ui/run.rs`): `preferences` desde el inicio de su propia carga; `ventana` y `primer_frame` desde el inicio del cierre de arranque; `on_created` desde la creación de la ventana. No existen marcas en la ruta headless.

| Pasada | preferences | ventana | on_created | primer_frame | suma de fases | pared hasta primer_frame |
|---:|---:|---:|---:|---:|---:|---:|
| 1 | 0 | 18 | 8 | 28 | 54 | 68 |
| 2 | 0 | 15 | 8 | 25 | 48 | 46 |
| 3 | 0 | 15 | 8 | 25 | 48 | 49 |
| 4 | 0 | 15 | 7 | 25 | 47 | 52 |
| 5 | 0 | 15 | 8 | 26 | 49 | 49 |
| **Mediana** | **0** | **15** | **8** | **25** | **48** | **49** |
| Mínimo | 0 | 15 | 7 | 25 | 47 | 46 |
| Máximo | 0 | 18 | 8 | 28 | 54 | 68 |

La pared incluye creación del proceso y el sondeo del archivo; la suma de fases es interna. La pasada 1 (perfil nuevo) es la más alta en pared y en `ventana`; `preferences` marca 0 ms en las cinco porque la lectura de preferencias se difiere (`load_deferring_cleanup`).

## 5. Idle (3 pasadas de 90 s)

`target\release\capturador.exe` (build normal) con `LOCALAPPDATA` aislado, sin otra instancia de Capturador. Tras 5 s se leyó el working set; a los 90 s se leyó CPU acumulada, working set, pico y memoria privada con `Get-Process`, y se cerró **solo ese PID** (`Stop-Process`). No hubo problema de mutex de instancia única.

| Pasada | CPU acumulada (s) | WS a 5 s (bytes) | WS a 90 s (bytes) | Pico WS (bytes) | Privada (bytes) |
|---:|---:|---:|---:|---:|---:|
| 1 | 0,234 | 107167744 | 107163648 | 114544640 | 109514752 |
| 2 | 0,281 | 107122688 | 107114496 | 114716672 | 110788608 |
| 3 | 0,328 | 107405312 | 107401216 | 114700288 | 109441024 |
| **Mediana** | **0,281** | **107167744** | **107163648** | **114700288** | **109514752** |
| Mínimo | 0,234 | 107122688 | 107114496 | 114544640 | 109441024 |
| Máximo | 0,328 | 107405312 | 107401216 | 114716672 | 110788608 |

Lectura: 0,281 s de CPU en 90 s = **0,31 % de un núcleo** de mediana. Working set estable ~102,2 MiB tras el arranque; pico ~109,4 MiB.

## 6. Memoria (resumen en bytes)

| Momento | Mediana | Mínimo | Máximo |
|---|---:|---:|---:|
| Working set a 5 s del arranque | 107167744 | 107122688 | 107405312 |
| Working set a 90 s | 107163648 | 107114496 | 107401216 |
| Pico de working set en idle | 114700288 | 114544640 | 114716672 |
| Pico de `memory_probe_4k_dib` (`old`) | 110030848 | 110018560 | 110039040 |
| Pico de `memory_probe_4k_dib` (`new`) | 76836864 | 76832768 | 76849152 |

Los benchmarks de combinación, historial y lote **no reportan memoria**; no se les midió pico (no está instrumentado).

## 7. Qué no se pudo medir y por qué

- **Arranque headless (`--snap`): NO MEDIDO.** En el HEAD actual el proceso no termina: tras la línea de inicialización del adaptador de GPU (`rune: GPU "NVIDIA GeForce RTX 4080 SUPER" ...`) no aparece `first frame`, no escribe PNG y se queda con una ventana «Capturador» viva. Se probaron **13 intentos** (panel, hud y settings; con y sin `--settle`/`--tree`; con y sin redirección de stdout/stderr; esperas de 10 a 60 s) y todos se cerraron por PID. `--list-scenes` sí funciona, así que la feature `rune/tooling` y el parseo de flags están activos. `VERIFICACION-headless.md` (commit `e47efd3`) sí lo midió; aquí puede haber una regresión entre ambos commits, pero **no se investigó la causa ni se puede afirmar**.
- **Tiempo de GPU / primer frame headless:** no medido por lo anterior.
- **Captura real e interacción:** fuera de alcance de esta ola.
- **Picos de memoria de los benchmarks de combine/history/batch:** no medidos porque el arnés no los reporta.

## 8. Contexto frente a AFTER-perf (mismo equipo y metodología, commit distinto)

`AFTER-perf.md` se midió en `e47efd3` con 3 pasadas; esto es `7b63569` con 5. **No es una comparación controlada** (otro commit, otra carga de máquina, distinto número de pasadas); solo orienta.

| Camino | AFTER-perf (mediana) | PERF-BASE-1 (mediana) |
|---|---:|---:|
| combine total | 320,2 ms | 336,3 ms |
| combine encode | 161,5 ms | 167,5 ms |
| combine decode+combine | 95,2 ms | 100,6 ms |
| combine import_png | 62,9 ms | 65,1 ms |
| history scan cold | 7,1 ms | 7,2 ms |
| batch «después» | 165,1 ms | 163,7 ms |
| arranque, suma de fases | 47 ms | 48 ms |
| arranque, pared | 57 ms | 49 ms |

## 9. Reproducir

1. Partir de `7b63569`, `cargo build --release --locked`.
2. Para los benchmarks, fijar `LOCALAPPDATA` a una ruta que contenga `capturador-perf` y repetir 5 veces cada filtro del §2.
3. Para el arranque con ventana, `CAPTURADOR_DIAG=1` + `CAPTURADOR_DIAG_FILE`, lanzar el exe, esperar `primer_frame` y cerrar por PID.
4. Para idle, lanzar el exe con `LOCALAPPDATA` aislado, esperar 90 s, leer `Get-Process` y cerrar por PID.
5. Para los picos de memoria, localizar el binario de pruebas con `cargo test --release --locked --no-run` y muestrear `PeakWorkingSet64` con `CAPTURADOR_MEM_PROBE=old|new`.

Los perfiles temporales se pueden borrar con `Remove-Item -Recurse (Join-Path $env:TEMP 'opencode\perf-base')`.