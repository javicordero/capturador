# Rendimiento en Windows

Medido el 2026-12-18 sobre la revisión `4888f2c` del árbol de Capturador
(`capturador 0.2.0`, pre-release `v0.2.0-rc2`). El árbol es
idéntico a `7a8001a`, que documenta la medición Linux, y el banco ampliado viene
de `6a8aea4`. El equipo es un sobremesa con AMD Ryzen 7 7800X3D (8 núcleos,
16 hilos), 32 GiB (2 × 16 GiB a 6000 MT/s), NVIDIA GeForce RTX 4080 SUPER,
gráficos integrados AMD Radeon y SSD NVMe Samsung 990 PRO de 2 TB. Windows 11
Pro 10.0.26300, NTFS, plan de energía Equilibrado, salida activa 3840 × 2160
(NVIDIA; Windows informa 143 Hz). Rust 1.100.1, Rune `a32440d`. No se fijó
afinidad de CPU ni se vació la caché del sistema; no se aisló ni registró la
carga ajena del escritorio y no hubo compilaciones ni sincronizaciones en
paralelo durante las pasadas. No se usa el perfil `pavilion-15-v1`: este equipo
no es el portátil de referencia y sus series no llevan `machine`.

Las muestras de este documento y las del catálogo común son las originales, en
orden de ejecución y sin calentamiento. El catálogo tiene las series
[capturador-windows](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-windows.json)
(ms, banco headless),
[capturador-windows-gallery](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-windows-gallery.json)
(µs, selección de galería),
[capturador-windows-scroll](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-windows-scroll.json)
(ms, sonda `scroll_4k`),
[capturador-windows-compositor](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-windows-compositor.json)
(ms, `DwmFlush`) y
[capturador-windows-combine-store](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-windows-combine-store.json)
(ms, combinar con almacén temporal); el arranque histórico queda en
[capturador-windows-startup](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-windows-startup.json).
Se repiten las operaciones del banco ampliado de `6a8aea4` y se añaden las
sondas Windows `compositor_flush` y `scroll_4k`; las sondas
`linux_scroll_probe` y `linux_scroll_png_probe` y el script
`scripts/medir-linux.py` dependen de Linux y no se ejecutan aquí.

## Motor headless (ms)

Pruebas de `src/perf_bench.rs` en `4888f2c`. Cinco pasadas tras una de
calentamiento; cada prueba se ejecutó en un proceso propio dentro de cada pasada
y creó sus archivos sintéticos bajo un directorio temporal en NTFS
(`target\capturador-perf-work`). La variable `LOCALAPPDATA` se eliminó del
entorno, igual que en la reproducción Linux, de modo que la fase `import_png` de
combinar se omite y el total suma solo decodificación, montaje y codificación.
La tabla incluye todas las operaciones cronometradas; las series del catálogo
publican el subconjunto. Los tiempos de `perf_bench` se imprimen con resolución
de 0,1 ms; los de galería salen de la media de 500 fotogramas por pasada.

| Operación (ms) | 1 | 2 | 3 | 4 | 5 | Mediana [mín–máx] |
|---|---:|---:|---:|---:|---:|---:|
| Historial · importar un PNG 4K | 12,9 | 12,8 | 12 | 12,5 | 12,7 | 12,7 [12–12,9] |
| Historial · revisar 50 capturas 1080p con caché | 7,5 | 7,2 | 7,1 | 7,2 | 7 | 7,2 [7–7,5] |
| Historial · revisar 50 capturas 1080p sin caché | 9,1 | 9,9 | 8,9 | 8,9 | 9,6 | 9,1 [8,9–9,9] |
| Historial · vista en caliente (50 capturas) | 8 | 7 | 7,5 | 8,1 | 7 | 7,5 [7–8,1] |
| Historial · búsqueda con filtro (50 capturas) | 7,4 | 7,1 | 7,3 | 7,2 | 7,1 | 7,2 [7,1–7,4] |
| Historial · restaurar ocho capturas 1080p | 6,2 | 5,5 | 5,6 | 5,6 | 5,6 | 5,6 [5,5–6,2] |
| Combinar ocho capturas 1080p y codificar PNG (total) | 235,2 | 239,6 | 239,5 | 242,2 | 240,2 | 239,6 [235,2–242,2] |
| Combinar · decodificar y montar cuadrícula | 76,1 | 76,2 | 76,5 | 80,6 | 76,5 | 76,5 [76,1–80,6] |
| Combinar · codificar PNG 3840 × 4320 | 159 | 163,4 | 163,1 | 161,6 | 163,7 | 163,1 [159–163,7] |
| Guardar lote de ocho capturas 1080p | 15,9 | 15,6 | 14,9 | 15,1 | 17,2 | 15,6 [14,9–17,2] |
| Pin · vista previa de una captura 1080p | 23,7 | 23,3 | 25,7 | 24,2 | 24,8 | 24,2 [23,3–25,7] |
| Pin · vista previa de una captura 4K | 60,9 | 59,9 | 61,8 | 64,3 | 60 | 60,9 [59,9–64,3] |
| Overlay · atenuar fotograma 1080p | 1,7 | 1,7 | 1,8 | 1,8 | 1,7 | 1,7 [1,7–1,8] |
| Overlay · recortar fotograma 1080p completo | 1,6 | 1,6 | 1,7 | 1,6 | 1,8 | 1,6 [1,6–1,8] |
| Overlay · recortar región 1920 × 1080 de 1080p | 1,6 | 1,6 | 1,7 | 1,9 | 2 | 1,7 [1,6–2] |
| Overlay · atenuar fotograma 4K | 6,9 | 6,8 | 7,5 | 7,1 | 6,8 | 6,9 [6,8–7,5] |
| Overlay · recortar fotograma 4K completo | 6,5 | 6,9 | 7,1 | 7 | 6,3 | 6,9 [6,3–7,1] |
| Overlay · recortar región 1920 × 1080 de 4K | 1,6 | 1,7 | 2 | 2,2 | 1,6 | 1,7 [1,6–2,2] |
| Portapapeles · decodificar PNG 4K a RGBA8 | 40,7 | 42 | 40,6 | 44,3 | 41,1 | 41,1 [40,6–44,3] |
| Portapapeles · dropfiles 1000 rutas (sin publicar) | 0,3 | 0,3 | 0,3 | 0,4 | 0,3 | 0,3 [0,3–0,4] |

| Operación (µs salvo indicación) | 1 | 2 | 3 | 4 | 5 | Mediana [mín–máx] |
|---|---:|---:|---:|---:|---:|---:|
| Galería · un elemento seleccionado de 5000 | 6,654 | 6,573 | 6,478 | 7,554 | 6,367 | 6,573 [6,367–7,554] |
| Galería · todos seleccionados de 5000 | 93,952 | 89,684 | 86,113 | 94,429 | 87,248 | 89,684 [86,113–94,429] |
| Galería · actualizar 5000 elementos, oculta (ms) | 1,4 | 1,3 | 1,5 | 1,3 | 2 | 1,4 [1,3–2] |
| Galería · actualizar 5000 elementos, visible (ms) | 1,6 | 1,4 | 1,5 | 1,3 | 1,6 | 1,5 [1,3–1,6] |

Notas de las operaciones:

- **Historial.** Importar un PNG 4K de 756 595 bytes incluye validación, copia,
  sincronización e índice. El escaneo de 50 entradas 1080p compara caché
  caliente y vacía. La vista, la búsqueda con filtro de ancho y la restauración
  de ocho PNG 1080p usan `HistoryService`, con la caché de escaneo caliente;
  restaurar lee y verifica por CRC los bytes.
- **Combinar.** Ocho PNG 1920 × 1080 distintos, cuadrícula de dos columnas y
  salida 3840 × 4320 en memoria. Las fases `decode+combine` y `encode PNG` se
  miden por separado; el total de cada pasada no es la suma de las medianas. No
  se guarda el resultado ni se abre el almacén del lote.
- **Guardar.** `save_many` copia ocho PNG 1080p (1 565 695 bytes) a un
  directorio nuevo sin sobrescribir, con `flush` y `sync_all` por archivo; la
  variación del SSD afecta al resultado.
- **Pin.** `PinContent::from_png` decodifica el PNG completo y reduce a una vista
  previa de 1080 × 608; se publica la segunda pasada interna de las tres que
  hace el banco. El pico teórico del búfer es 10 920 960 bytes en 1080p y
  35 804 160 bytes en 4K (RGBA original + vista previa).
- **Overlay.** Atenuar BGRX in place y recortar BGRX→RGBA sobre un fotograma
  sintético 1080p o 4K; el recorte de región extrae 1920 × 1080. No se abre el
  overlay ni se captura el escritorio.
- **Portapapeles.** La decodificación de un PNG 4K a RGBA8 corresponde a la ruta
  de Windows. `dropfiles` serializa `CF_HDROP` de 1000 rutas (270 022 bytes) sin
  publicar. Los DIB calculados (CF_DIB 24 883 240 B + CF_DIBV5 33 177 724 B =
  58 060 964 B) no se miden porque la serialización es privada. No se toca el
  portapapeles real.
- **Galería (µs).** Solo lógica de selección por fotograma con 5000 elementos;
  no incluye disposición, GPU ni dibujo. Actualizar la galería a 5000 elementos
  (`set_items`) tarda alrededor de 1,4 ms oculta y 1,5 ms visible.

## Compositor y scroll (ms)

La sonda `compositor_flush` (solo Windows) y la sonda `scroll_4k` se ejecutaron
en tandas propias de seis pasadas en procesos separados, después del banco
principal; se descarta la pasada 0 de calentamiento.

- **Compositor.** `DwmFlush` diez veces sin ventanas propias que ocultar; cada
  pasada publica la media por llamada. Es una cota inferior del coste del
  compositor. Muestras (5): `4,119 4,115 4,034 3,999 4,018`; mediana 4,034 ms
  [3,999–4,119].
- **Scroll 4K.** Sonda `scroll_4k` de `src/platform/capture/stitching.rs`:
  cinco fotogramas sintéticos 3840 × 2160 unidos en 3840 × 3600. Cada pasada es
  un proceso propio que imprime cinco muestras internas; las 25 muestras de las
  pasadas 1–5, en orden de ejecución, tienen mediana 16,4573 ms (mín 15,9097,
  máx 19,5795). Muestras (25): `18,6676 16,9852 16,9477 16,4502 16,8717 19,4311 19,5795 19,2755 18,7843 17,7292 16,3277 16,4573 16,1559 16,6139 16,2121 16,3686 16,3274 16,8729 16,8657 16,4306 16,2282 15,9932 16,0262 15,9552 15,9097`

## Combinar con almacén temporal (ms)

Después del banco principal se ejecutó una tanda exploratoria separada con
`LOCALAPPDATA` apuntando a un perfil temporal bajo `target` (ruta con
`capturador-perf`). En esa condición la prueba abre el almacén del lote y suma
`import_png` al total; se descartó la pasada 0 de calentamiento.

| Operación (ms) | 1 | 2 | 3 | 4 | 5 | Mediana [mín–máx] |
|---|---:|---:|---:|---:|---:|---:|
| Combinar · importar el PNG al almacén (CRC + escritura + fsync) | 5,3 | 1,8 | 2,9 | 5,2 | 2 | 2,9 [1,8–5,3] |
| Combinar · total con importación | 254,6 | 285,1 | 284,7 | 254,4 | 256,8 | 256,8 [254,4–285,1] |

La etiqueta que imprime `combine/total` sigue diciendo «sin abrir el almacén»
aunque en esta tanda sí lo abre; el total incluye decodificación, montaje,
codificación e importación. No se midió `import_png` en el banco principal
porque este se iguala a la condición Linux sin `LOCALAPPDATA`.

## Reproducción

Desde la raíz del repositorio, con `target` en el SSD:

```powershell
# Banco headless: seis pasadas (0 = calentamiento); descartar la 0.
$work = Join-Path (Get-Location) 'target\capturador-perf-work'
Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$env:TEMP = $work; $env:TMP = $work
Remove-Item Env:LOCALAPPDATA -ErrorAction SilentlyContinue
cargo test --release --locked --no-run
$tests = @('clipboard_publish_decode_4k','combine_pipeline_8x1080p',
  'gallery_frame_items','gallery_set_items_hidden_visible','history_import_4k',
  'history_scan_50x1080p','history_service_50x1080p','overlay_pixels_1080p_4k',
  'pin_preview_decode_1080p_4k','save_batch_8x1080p')
for ($i = 0; $i -le 5; $i++) {
  "Pasada $i"
  foreach ($t in $tests) {
    cargo test --release --locked -- --ignored --nocapture --test-threads=1 `
      --exact "perf_bench::$t"
  }
}

# Sondas Windows: seis pasadas propias cada una; descartar la 0.
foreach ($i = 0; $i -le 5; $i++) {
  cargo test --release --locked -- --ignored --nocapture --test-threads=1 `
    --exact perf_bench::compositor_flush
}
foreach ($i = 0; $i -le 5; $i++) {
  cargo test --release --locked scroll_4k -- --ignored --nocapture --test-threads=1
}
```

La fase `import_png` de combinar solo se ejecuta si `LOCALAPPDATA` apunta a un
perfil temporal cuya ruta contenga `capturador-perf`; en ese caso el total
impreso incluye la importación. El banco principal registrado la omitió para
mantener la misma condición que Linux. Para la tanda exploratoria con almacén
temporal, manteniendo `TEMP` y `TMP` del bloque anterior:

```powershell
$profile = Join-Path (Get-Location) 'target\capturador-perf-profile'
Remove-Item $profile -Recurse -Force -ErrorAction SilentlyContinue
for ($i = 0; $i -le 5; $i++) {
  $env:LOCALAPPDATA = $profile
  cargo test --release --locked -- --ignored --nocapture --test-threads=1 `
    --exact perf_bench::combine_pipeline_8x1080p
}
Remove-Item Env:LOCALAPPDATA -ErrorAction SilentlyContinue
```

## Límites y próximos pasos

- Las sondas de scroll de Linux (`linux_scroll_probe` y
  `linux_scroll_png_probe`) y el script `scripts/medir-linux.py` dependen de
  Linux/KWin/systemd; en Windows se midió la unión en memoria con `scroll_4k`,
  sin codificar PNG de scroll ni abrir el portal de capturas.
- No se repitieron el arranque con ventana, la CPU ni la memoria en reposo. El
  primer fotograma de Rune del catálogo es histórico de `47af9e8` (2026-12-12,
  Rune con tooling y diagnóstico activo, serie
  [capturador-windows-startup](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-windows-startup.json))
  y la serie
  [capturador-windows-idle](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-windows-idle.json)
  sigue siendo histórica. El pico del cgroup o `VmHWM` de Linux no equivalen al
  working set ni a `PeakWorkingSet64` de Windows.
- La latencia de captura real (BitBlt/PrintWindow, captura por monitor o
  ventana), el tiempo desde el atajo hasta el overlay, la presentación física,
  la GPU/VRAM, la energía y la disposición/pintado de Rune quedan fuera. Los
  benchmarks no son umbrales de CI: sirven para comparar la misma máquina y el
  mismo método.
- Repetir la serie cuando cambien las operaciones del motor o el formato de la
  app; actualizar el mismo archivo del catálogo y conservar las muestras
  anteriores en Git y en este documento.
