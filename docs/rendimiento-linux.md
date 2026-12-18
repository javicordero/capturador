# Rendimiento en Linux

Medido el 2026-12-18 sobre la revisión `6a8aea4` del árbol de Capturador
(`capturador 0.2.0`, pre-release 0.2.0-rc2; no es todavía la 1.0). El equipo
es `pavilion-15-v1`: HP Pavilion 15-eg2xxx, Intel Core i7-1255U, Intel Iris
Xe, 16 GiB DDR4-3200 y SSD NVMe Kioxia de 512 GB. Arch Linux x86_64, kernel
7.3.8-arch1-1, ext4, KDE Plasma 6.8.4 sobre Wayland, conectado a la red
eléctrica y gobernador `powersave`. Rust 1.100.1, Rune `a32440d`, systemd
262.2, cgroup v2 y KWin 6.8.4. No se fijó afinidad de CPU ni se vació la caché
del sistema. La sesión real tenía sus servicios habituales y una instancia de
desarrollo de Capturador en segundo plano, fuera de los scopes medidos; la
carga media rondaba 0,4 y no hubo compilaciones ni sincronizaciones durante
las mediciones.

Las muestras de este documento y las del catálogo común son las originales,
en orden de ejecución y sin calentamiento. El catálogo tiene una serie por
unidad: [capturador-linux](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-linux.json),
[capturador-linux-galeria](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-linux-galeria.json),
[capturador-linux-scroll](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-linux-scroll.json),
[capturador-linux-memoria](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-linux-memoria.json),
[capturador-linux-cpu](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-linux-cpu.json) y
[capturador-linux-arranque](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-linux-arranque.json).

## Qué se puede medir: referencia de otros proyectos

No hay una norma única para medir una app de capturas. Estos son los
indicadores que ya usan proyectos del mismo ecosistema y herramientas
externas:

| Fuente | Qué mide | Qué se aprovecha aquí |
|---|---|---|
| Grabador ([docs/rendimiento.md](../../grabador/docs/rendimiento.md)) | Motor listo para grabar (ms), CPU acumulada del scope (ms), memoria actual y pico del cgroup (MiB), primera presentación virtual y panel en reposo. | Arranque hasta confirmación del compositor, CPU y memoria por cgroup con un scope nuevo por proceso y medición a 90 s. |
| Marco ([docs/rendimiento.md](../../marco/docs/rendimiento.md)) | Primer fotograma presentado, tiempo hasta presentar una imagen, RSS y pico del proceso, CPU, pico del cgroup, apertura de PNG/JPEG y latencia de navegación con flechas; comparaciones A/B alternando orden. | Separar tiempo de presentación, memoria del proceso y del grupo; no confundir pintado con presentado; muestras alternas y descartar el calentamiento cuando se compara. |
| Folio ([folio-search.json](../../rune-desktop-guidelines/rendimiento/folio/folio-search.json)) | Mediana de búsquedas literal, regex y hacia atrás sobre texto sintético, sin disco ni interfaz. | Trabajo de motor en memoria con datos sintéticos y mediana de varias muestras. |
| Capturador en Windows ([rendimiento-historial-galeria.md](rendimiento-historial-galeria.md)) | Arranque, importación 4K, escaneo caliente del historial, combinación de 8 × 1080p, selección de galería por fotograma en µs, overlay 4K y memoria en reposo. | Mantener paridad de operaciones entre plataformas y separar unidades (`ms` y `µs`). |
| screencapturekit-rs | Latencia al primer fotograma y CPU por resolución del flujo de captura. | Medir el arranque por hitos reales y no confundir captura del escritorio con procesado sintético. |
| ShareX ([incidencia de rendimiento](https://github.com/ShareX/ShareX/issues/8956)) | Tiempo desde el atajo hasta el overlay, arranque hasta estar listo, RAM tras varias capturas y apertura del overlay por versión. | La latencia de entrada a overlay y el crecimiento de memoria son indicadores de usuario; hoy solo se mide la parte headless. |
| Cleave, Xray y Satty / wayshot | Arranque rápido, poca memoria y baja latencia como argumentos de producto; pocos publican método reproducible. | Declarar siempre condiciones y no comparar cifras sin el mismo equipo y método. |
| Criterion y CodSpeed | Calentamiento, repeticiones, mediana y dispersión; separar benchmark de CI. | Los números son referencias de esta máquina, no umbrales de CI. |

En Linux se puede ampliar la medición sin abrir ventanas ni tocar el
escritorio: el motor de historial, combinación, guardado, pin, overlay X11,
scroll, galería, arranque en un compositor virtual, CPU y memoria del proceso.
Quedan fuera, y se anotan como límites, la latencia real de pulsar el atajo y
ver el overlay, la captura X11 o por portal, el portapapeles real (no se debe
tocar el del usuario), la presentación en el panel físico, GPU/VRAM y energía.

## Motor headless (ms)

Pruebas de `src/perf_bench.rs` y `src/ui/scroll.rs` en `6a8aea4`. Cinco
pasadas tras una de calentamiento; cada prueba se ejecutó en un proceso
propio dentro de cada pasada para aislar el writeback y la caché, y cada
proceso crea sus propios archivos sintéticos bajo un directorio temporal en
ext4. La tabla incluye todas las operaciones cronometradas; las series del
catálogo publican el subconjunto indicado en la sección anterior. Los tiempos de `perf_bench` se imprimen con
resolución de 0,1 ms; los de galería salen de la media de 500 fotogramas por
pasada.

| Operación (ms) | 1 | 2 | 3 | 4 | 5 | Mediana [mín–máx] |
|---|---:|---:|---:|---:|---:|---:|
| Historial · importar un PNG 4K | 4,9 | 5,8 | 4,9 | 6,5 | 7,9 | 5,8 [4,9–7,9] |
| Historial · revisar 50 capturas 1080p con caché | 1 | 1,1 | 1 | 1 | 0,6 | 1 [0,6–1,1] |
| Historial · revisar 50 capturas 1080p sin caché | 1,2 | 1,5 | 1,3 | 1,2 | 0,9 | 1,2 [0,9–1,5] |
| Historial · vista en caliente (50 capturas) | 0,9 | 0,8 | 0,9 | 0,8 | 0,6 | 0,8 [0,6–0,9] |
| Historial · búsqueda con filtro (50 capturas) | 0,8 | 0,7 | 0,9 | 0,8 | 0,6 | 0,8 [0,6–0,9] |
| Historial · restaurar ocho capturas 1080p | 1,5 | 1,4 | 1,9 | 1,7 | 1,2 | 1,5 [1,2–1,9] |
| Combinar ocho capturas 1080p y codificar PNG (total) | 257,2 | 262,3 | 261,2 | 257,3 | 274,2 | 261,2 [257,2–274,2] |
| Combinar · decodificar y montar cuadrícula | 88,7 | 87,4 | 87,9 | 91 | 92,6 | 88,7 [87,4–92,6] |
| Combinar · codificar PNG 3840 × 4320 | 168,5 | 174,8 | 173,3 | 166,3 | 181,7 | 173,3 [166,3–181,7] |
| Guardar lote de ocho capturas 1080p | 11,6 | 10 | 10,7 | 46,2 | 29,2 | 11,6 [10–46,2] |
| Pin · vista previa de una captura 1080p | 27,4 | 27,6 | 27,8 | 28,3 | 30,7 | 27,8 [27,4–30,7] |
| Pin · vista previa de una captura 4K | 68,8 | 65,6 | 66,8 | 119 | 73,5 | 68,8 [65,6–119] |
| Overlay X11 · atenuar fotograma 1080p | 2 | 4,6 | 4,3 | 4,5 | 2,3 | 4,3 [2–4,6] |
| Overlay X11 · recortar fotograma 1080p completo | 2,1 | 2,1 | 4,2 | 2,1 | 3,2 | 2,1 [2,1–4,2] |
| Overlay X11 · recortar región 1080 × 1080 | 2,2 | 2,1 | 2,1 | 2,1 | 3,3 | 2,1 [2,1–3,3] |
| Overlay X11 · atenuar fotograma 4K | 5,7 | 5,8 | 5 | 5,2 | 5,9 | 5,7 [5–5,9] |
| Overlay X11 · recortar fotograma 4K completo | 8,1 | 7,1 | 7,5 | 7,1 | 7,8 | 7,5 [7,1–8,1] |
| Overlay X11 · recortar región 1920 × 1080 de 4K | 2,6 | 2,4 | 2,4 | 2,3 | 2,7 | 2,4 [2,3–2,7] |
| Portapapeles · decodificar PNG 4K a RGBA8 (ruta Windows) | 44,2 | 45,2 | 44,4 | 44,4 | 47,9 | 44,4 [44,2–47,9] |

| Operación (µs salvo indicación) | 1 | 2 | 3 | 4 | 5 | Mediana [mín–máx] |
|---|---:|---:|---:|---:|---:|---:|
| Galería · un elemento seleccionado de 5000 | 11,549 | 6,613 | 7,271 | 6,694 | 14,45 | 7,271 [6,613–14,45] |
| Galería · todos seleccionados de 5000 | 146,951 | 153,317 | 152,915 | 145,93 | 177,039 | 152,915 [145,93–177,039] |
| Galería · actualizar 5000 elementos, oculta (ms) | 1,9 | 1,8 | 1,7 | 1,1 | 1,2 | 1,7 [1,1–1,9] |
| Galería · actualizar 5000 elementos, visible (ms) | 1,5 | 1,7 | 1,7 | 1,1 | 1,1 | 1,5 [1,1–1,7] |

Notas de las operaciones:

- **Historial.** Importar un PNG 4K de 756 595 bytes incluye validación,
  copia, sincronización e índice. El escaneo de 50 entradas 1080p compara
  caché caliente y vacía. La vista, la búsqueda con filtro de ancho y la
  restauración de ocho PNG 1080p usan `HistoryService`, con la caché de
  escaneo caliente; restaurar lee y verifica por CRC los bytes.
- **Combinar.** Ocho PNG 1920 × 1080 distintos, cuadrícula de dos columnas y
  salida 3840 × 4320 en memoria. Las fases `decode+combine` y `encode PNG`
  se miden por separado; el total de cada pasada no es la suma de las medianas.
  No se guarda el resultado ni se abre el almacén del lote.
- **Guardar.** `save_many` copia ocho PNG 1080p a un directorio nuevo sin
  sobrescribir, con `flush` y `sync_all` por archivo; la variación del SSD
  afecta al resultado.
- **Pin.** `PinContent::from_png` decodifica el PNG 4K completo y reduce a una
  vista previa de 1080 × 608; se publica la segunda pasada interna de las tres
  que hace el banco. El pico teórico del búfer es 35 804 160 bytes (RGBA 4K +
  vista previa).
- **Overlay X11.** Atenuar BGRX in place y recortar BGRX→RGBA sobre un
  fotograma sintético 4K; el recorte de región extrae 1920 × 1080. No se abre
  el overlay ni se captura el escritorio.
- **Galería (µs).** Solo lógica de selección por fotograma con 5000 elementos;
  no incluye disposición, GPU ni dibujo. Actualizar la galería a 5000
  elementos (`set_items`) tarda alrededor de 1 ms en la misma máquina.
- **Portapapeles.** La decodificación de un PNG 4K a RGBA8 (mediana 44,4 ms)
  corresponde a la ruta de Windows; en Linux copiar publica los bytes PNG por
  MIME sin decodificarlos, por lo que no se publica como métrica de Linux.

## Captura con scroll (ms)

Muestras originales en orden de ejecución, sin calentamiento. Cada pasada
descarta la primera muestra interna de cada sonda; hay cinco muestras por
pasada en cinco pasadas (25 por caso). El avance es de 120 filas por
fotograma sobre recortes de 1800 × 1000 en imágenes de 1920 × 1080. La sonda
PNG une cuatro fotogramas hasta 1800 × 1480 y codifica el PNG; no incluye
portal, interfaz ni disco.

- **Región quieta · unir cuatro fotogramas** — mediana 1,413 ms (mín 1,299, máx 4,081). Muestras (25): `1,329 1,299 1,341 1,524 4,081 1,299 1,342 1,374 1,391 1,379 1,393 1,328 1,403 1,374 1,413 1,497 1,477 1,529 1,452 1,497 1,857 2,076 2,434 2,307 1,833`
- **Desplazamiento · unir cuatro fotogramas** — mediana 3,867 ms (mín 3,623, máx 7,516). Muestras (25): `4,585 3,867 3,75 3,917 3,732 3,63 3,65 3,768 3,782 3,659 3,681 3,865 3,806 3,747 3,623 5,291 6,274 7,437 6,406 5,733 6,463 6,548 7,067 5,911 7,516`
- **Desplazamiento · codificar PNG 1800 × 1480** — mediana 16,08 ms (mín 15,814, máx 18,19). Muestras (25): `16,027 15,996 16,033 15,848 15,873 16,08 16,249 16,052 16,064 16,485 15,879 16,022 15,814 16,052 15,873 16,986 16,779 17,253 16,84 17,722 17,808 18,19 17,558 17,339 17,622`

La comparación A/B histórica del 2026-12-15 (`11cf866` → `88db53b`) sigue
en [rendimiento-scroll.md](rendimiento-scroll.md); no se mezcla con esta
medición absoluta.

## Arranque, CPU y memoria en KWin virtual

`scripts/medir-linux.py` arranca un KWin 6.8.4 virtual (1920 × 1080 a 60 Hz
y 125 %, backend virtual, GPU Intel Iris Xe), un bus D-Bus privado y un scope
de usuario `systemd-run` nuevo por muestra, con `MemoryAccounting=yes`. Cada
muestra usa un perfil XDG vacío y `RUNE_CPU_FIRST=off` para que Rune publique
`frame.first.presented`. La primera muestra es de calentamiento. A los 90 s
se leen una vez `memory.current`, `memory.peak` y `cpu.stat` (`usage_usec`)
del cgroup, además de `VmRSS` y `VmHWM` del proceso; después se detiene solo
ese scope. El compositor virtual, la sesión real y el lanzador quedan fuera.
La presentación es del compositor virtual, no del panel físico.

| Operación | 1 | 2 | 3 | 4 | 5 | Mediana [mín–máx] |
|---|---:|---:|---:|---:|---:|---:|
| Arranque en caliente · primera presentación virtual (ms) | 429 | 377 | 343 | 359 | 362 | 362 [343–429] |
| CPU acumulada · inicio y 90 s de reposo (ms) | 421,322 | 364,287 | 343,102 | 351,532 | 352,664 | 352,664 [343,102–421,322] |
| Memoria actual del grupo a los 90 s (MiB) | 46,469 | 46,492 | 46,461 | 46,438 | 46,359 | 46,461 [46,359–46,492] |
| Pico del grupo en los 90 s (MiB) | 86,383 | 88,941 | 88,441 | 88,91 | 89,098 | 88,91 [86,383–89,098] |
| Referencia de proceso · VmRSS a los 90 s (MiB) | 61,469 | 72,809 | 70,465 | 72,438 | 72,152 | 72,152 [61,469–72,809] |
| Referencia de proceso · pico VmHWM (MiB) | 115,012 | 115,981 | 116,188 | 116,25 | 115,894 | 115,981 [115,012–116,25] |

Muestras crudas en [docs/resultados/rendimiento-linux-recursos.jsonl](resultados/rendimiento-linux-recursos.jsonl)
(incluye la fila de calentamiento). El pico del cgroup incluye caché y kernel
y no equivale al working set de Windows; `VmHWM` es el pico del proceso.

## Reproducción

Desde la raíz del repositorio, con `target` en disco (no en tmpfs):

```bash
# Banco headless: seis pasadas (0 = calentamiento) y descartar la 0.
set -e
mkdir -p target
export TMPDIR="$(mktemp -d "$PWD/target/capturador-perf.XXXXXXXX")"
trap 'rmdir "$TMPDIR"' EXIT
findmnt -T "$TMPDIR" -no FSTYPE
unset LOCALAPPDATA
cargo test --release --locked --no-run
tests=(clipboard_publish_decode_4k combine_pipeline_8x1080p gallery_frame_items
  gallery_set_items_hidden_visible history_import_4k history_scan_50x1080p
  history_service_50x1080p overlay_pixels_1080p_4k pin_preview_decode_1080p_4k
  save_batch_8x1080p)
for i in 0 1 2 3 4 5; do
  echo "Pasada $i"
  for t in "${tests[@]}"; do
    cargo test --release --locked -- --ignored --nocapture --test-threads=1 \
      --exact "perf_bench::$t"
  done
  cargo test --release --locked -- --ignored --nocapture --test-threads=1 linux_scroll_
done
```

Para el scroll aislado, las mismas sondas se ejecutan con
`cargo test --release --locked linux_scroll_probe -- --ignored --nocapture --test-threads=1`
o `linux_scroll_png_probe`; en la serie las dos sondas comparten un proceso
propio, separado de cada prueba headless, al final de cada pasada y en el
orden mostrado.

Para recursos y arranque (requiere `kwin_wayland`, `dbus-daemon`, sesión
systemd de usuario, cgroup v2 y `python3`):

```bash
cargo build --release --locked
python3 scripts/medir-linux.py --repeticiones 6 --reposo 90 \
  > docs/resultados/rendimiento-linux-recursos.jsonl
```

El script usa el binario `target/release/capturador`, un directorio temporal
propio para KWin y su bus privado, y no abre ventanas en la sesión real. Si
`kwin_wayland` o el bus de usuario no están disponibles, falla antes de
producir una cifra.

## Límites y próximos pasos

- La latencia de captura real (X11, portal Screenshot o ScreenCast), el
  tiempo desde el atajo hasta el overlay y la presentación física quedan
  fuera; necesitan una sesión interactiva o virtual con entrada y portal
  controlados. Se pueden añadir como sonda aparte sin mezclarlas con estas
  series.
- El portapapeles real no se toca en pruebas automáticas; se mide solo la
  decodificación/codificación de bytes.
- No se midieron energía (RAPL exige root en esta máquina), VRAM, GPU de
  escritorio ni el coste de disposición/pintado de Rune. Los benchmarks no
  son umbrales de CI: sirven para comparar la misma máquina y el mismo método.
- Repetir la serie cuando cambien las operaciones del motor o el formato de
  la app; actualizar el mismo archivo del catálogo y conservar las muestras
  anteriores en Git y en este documento.
