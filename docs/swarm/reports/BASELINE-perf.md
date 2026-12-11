# BASELINE de rendimiento (arnés `perf_bench`)

- **Fecha:** 2026-12-11
- **Commit base:** `71e1e4c` (rama `main`), árbol de trabajo con cambios ajenos a
  este informe (ver `git status`).
- **Módulo del arnés:** `src/perf_bench.rs`, declarado en `src/main.rs` como
  `#[cfg(all(test, any(windows, target_os = "linux")))] mod perf_bench;`. No se
  compila fuera de `cfg(test)` y no entra en el binario.
- **Informe:** este documento. No se commitea nada; el arnés solo se ejecuta con
  `--ignored`.

## 1. Para qué sirve

Punto de partida reproducible antes de optimizar. Reutiliza la metodología de
`W4-auditoria-rendimiento.md` (medir en release, no presentar estimaciones como
mediciones), el hallazgo de `REV-11-rendimiento.md` (no había medición en vivo
de estos caminos) y los hallazgos de `FULL-22-rendimiento-memoria.md`:

- **H-01:** el pipeline de combinar (`State::combine_batch`) decodifica, combina,
  codifica e importa en serie.
- **H-02:** cada `History::scan()` decodifica entero cada PNG del historial.

Estos benchmarks miden esos caminos headless con las funciones reales. No
repiten las mediciones de W4 (reposo, arranque, working set), que siguen
vigentes en lo esencial.

## 2. Arnés

`src/perf_bench.rs` contiene dos `#[test] #[ignore]`:

### `combine_pipeline_8x1080p`

Replica la parte pura de `State::combine_batch` (`src/ui/batch_actions.rs`),
sin estado de UI:

1. Genera 8 PNG sintéticos de 1920x1080 RGBA (gradiente determinista, alfa
   255) codificados con `encode_capture_png`.
2. **`decode+combine`:** `combine_from_paths(paths, Grid { columns: 2 },
   MemoryLimits::default())` de `src/combine.rs`: lee dimensiones, decodifica
   los 8 PNG con límites y construye la salida 3840x4320.
3. **`encode`:** `encode_capture_png` de `src/platform/capture/pixels.rs`
   sobre la salida combinada (RGB8 opaco, `Level(3)` + `Adaptive`).
4. **`import_png`:** `Store::import_png` de `src/batch.rs` sobre el PNG
   codificado: valida decodificando el PNG, escribe el archivo y hace
   `sync_all`.

**Qué no mide:** `busy`, mensajes, `Batch::adopt`, `sync_hud`/`sync_gallery` ni
el bloqueo del hilo de UI; esos pasos no tocan píxeles o dependen de Rune. El
total excluye abrir el almacén (`Store::new`).

### `history_scan_50x1080p`

1. Crea un PNG de 1920x1080 con `encode_capture_png`.
2. Abre un historial real (`History::open`) en un directorio temporal e
   importa ese PNG 50 veces con `History::import_png` (API real, con fsync).
   Layout resultante: `.capturador-history`, `index.txt`, `images/<id>.png`,
   `metadata/<id>.meta` y `.tmp`. Las 50 entradas comparten los bytes PNG de
   origen; cambian id y sidecar.
3. Mide **una pasada completa de `History::scan()`**: verificación de índice,
   sidecars, estructura PNG y CRC, más la decodificación entera de cada PNG
   para obtener dimensiones (FULL-22 H-02).

**Qué no mide:** `view`, `search`, restauración, vista previa ni limpieza; solo
el escaneo. Los directorios temporales se borran al terminar.

## 3. Entorno

| Dato | Valor |
|---|---|
| CPU | AMD Ryzen 7 7800X3D (8 núcleos, 16 hilos) |
| RAM | 32 GB (31,2 GiB) |
| GPU | NVIDIA RTX 4080 SUPER + AMD Radeon integrada (no usadas: arnés CPU) |
| SO | Windows 11 Pro 10.0.26300 |
| Toolchain | rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 |
| Perfil | `--release` (optimizado), `--locked` |

## 4. Números medidos

Tres ejecuciones completas, `--test-threads=1`. Mediana, mínimo y máximo en ms.

| Benchmark / fase | Mediana | Mínimo | Máximo |
|---|---:|---:|---:|
| combine / decode+combine (8x1080p → 3840x4320) | **98,1** | 98,0 | 99,0 |
| combine / encode PNG (RGB8 Level(3) Adaptive) | **162,4** | 161,3 | 165,4 |
| combine / import_png (decode + escritura + fsync) | **65,2** | 64,2 | 67,4 |
| combine / total (sin abrir el almacén) | **326,7** | 325,6 | 328,7 |
| history / scan (50 entradas 1080p) | **500,9** | 498,7 | 534,6 |

Ejecuciones individuales (ms):

| Ejecución | decode+combine | encode | import_png | total combine | history scan |
|---|---:|---:|---:|---:|---:|
| 1 | 98,1 | 161,3 | 67,4 | 326,7 | 500,9 |
| 2 | 99,0 | 165,4 | 64,2 | 328,7 | 498,7 |
| 3 | 98,0 | 162,4 | 65,2 | 325,6 | 534,6 |

Lectura: en el pipeline de combinar domina la codificación PNG (≈50 % del
total), seguida de decodificar+combinar (≈30 %) e importar (≈20 %). En el
historial, el escaneo de 50 entradas cuesta ≈10 ms por entrada en este equipo,
coherente con que cada entrada se decodifica entera. Son cifras de este árbol y
este equipo; sirven de referencia relativa, no como objetivo absoluto.

## 5. Limitaciones

- **Datos sintéticos:** gradientes deterministas, no fotos ni capturas reales.
  El contenido afecta a cuánto comprime el PNG y a la decodificación; los
  tiempos absolutos no son los de una captura real.
- **Contenido repetido en el historial:** las 50 entradas son el mismo PNG.
  El trabajo por entrada es el mismo, pero la caché del sistema puede
  favorecerlas.
- **Caché del sistema operativo:** la configuración escribe los archivos justo
  antes de medir, así que las lecturas salen de caché (no hay E/S de disco
  fría). En `import_png` el `fsync` sí mide escritura real.
- **Sin GPU ni UI:** no se mide render, ventanas, hilos de Rune ni el hilo de
  UI; solo CPU y E/S de los caminos puros.
- **Ruido:** una máquina de escritorio con procesos de fondo. La tercera pasada
  del historial (534,6 ms) es un valor alto frente a las otras dos; por eso se
  reporta mediana y rango, no un único número.
- **Un solo equipo:** no hay comparación entre CPUs ni sistemas.
- **No cubre memoria:** este arnés mide tiempo. Los picos de memoria de
  FULL-22 (H-01/H-03) no se miden aquí.

## 6. Reproducir

PowerShell, desde la raíz del repo, una ejecución:

```powershell
$env:LOCALAPPDATA = Join-Path $env:TEMP 'capturador-perf-profile'
cargo test --release --locked perf_bench -- --ignored --nocapture --test-threads=1
```

- `LOCALAPPDATA` solo hace falta para la fase `import_png` del benchmark de
  combinación: `Store::new` escribe bajo el perfil del usuario y el arnés se
  niega a tocar el perfil real. Si la ruta no contiene `capturador-perf`, la
  fase se imprime como `OMITIDO` y el resto se mide igual.
- El perfil temporal es desechable; se puede borrar con
  `Remove-Item -Recurse (Join-Path $env:TEMP 'capturador-perf-profile')`.
- Repetir el comando tres veces y quedarse con mediana/mínimo/máximo de las
  líneas `[perf_bench] ...`.
- La suite normal sigue en verde sin ejecutar el arnés:
  `cargo test --locked` → **971 pasadas, 0 fallidas, 5 ignoradas** (incluye los
  dos benchmarks nuevos como ignorados).