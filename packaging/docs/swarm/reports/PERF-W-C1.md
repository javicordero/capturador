# PERF-W-C1 · Portapapeles: una lectura del PNG, sin RGBA forzado y sin los tres búferes a la vez

- **Fecha:** 2026-12-12 · **HEAD:** `7b63569` + cambios locales de la ronda.
- **Ámbito:** `src/clipboard/windows.rs`, `src/platform/windows/clipboard.rs`.
  `src/ui/clipboard_output.rs` se revisó y no necesitó cambios (§3). Este informe
  es el único documento escrito.
- **Reglas respetadas:** sin dependencias nuevas, sin `unsafe` fuera de la
  envoltura Win32 (`src/platform/windows/clipboard.rs`), API pública intacta
  (`publish`, `publish_paths`, `dropfiles`, `sequence`), mismos formatos
  ofrecidos al portapapeles, sin commits ni push.

## 0. Nota sobre los archivos asignados

El encargo decía que la serialización estaba en `src/platform/windows/clipboard.rs`
y `src/ui/clipboard_output.rs`, pero en el árbol actual
`src/platform/windows/clipboard.rs` solo contiene la envoltura de `HGLOBAL`,
propietario y `publish`, y `src/ui/clipboard_output.rs` solo lanza el worker que
la llama. El decode del PNG, `file_block`, `dib_block` y `dropfiles` viven en
`src/clipboard/windows.rs` (la división XPLAT los movió allí). Se trabajó en ese
archivo porque es la ruta de publicación del portapapeles descrita en el
encargo y ningún otro worker de la ronda lo reclama; no se tocó
`capture_flow.rs`, `batch.rs`, `Cargo.toml` ni `perf_bench.rs`. Si el hub
considera ese archivo ajeno, basta con revertirlo: los cambios de
`src/platform/windows/clipboard.rs` son independientes.

## 1. Resumen

1. El PNG se lee **una sola vez**: los mismos bytes del bloque `HGLOBAL`
   alimentan la decodificación y el formato `PNG` (antes `ImageReader::open` lo
   leía para decodificar y `file_block` lo volvía a leer).
2. Si el PNG decodifica a **RGB8** (capturas opacas, CAP-PNG-01) el DIB se
   serializa directo desde RGB: se evita el `into_rgba8()` que copiaba 33,2 MB
   a 4K.
3. `CF_DIB` (24 bpp) se construye primero; se sueltan los píxeles decodificados;
   `CF_DIBV5` se **deriva del `CF_DIB`** ya materializado. RGBA + DIBV5 + DIB ya
   no coinciden en memoria: el pico estimado baja de 91,2 MB a 58,1 MB a 4K.
4. `dropfiles` escribe directo en el bloque (sin `Vec` intermedio ni copia).

## 2. Cambios

| # | Archivo:línea | Cambio | Por qué |
|---|---|---|---|
| C1 | `src/clipboard/windows.rs:44` (`file_block`) | Devuelve `(ClipboardBlock, usize)`. | Publicar el PNG y decodificarlo comparten los mismos bytes. |
| C2 | `src/clipboard/windows.rs:301-352` (`publish`) | Decodifica desde el bloque con `with_bytes`; usa `image::load_from_memory`. | Elimina la segunda lectura del archivo (§0 de PERF-A2, A2-01). |
| C3 | `src/clipboard/windows.rs:66` (`dib_block_from`) y `:228` (`dib_into`) | `dib_into` acepta `pixel_bytes` 3 (RGB) o 4 (RGBA). | Un PNG opaco ya llega RGB8: no hace falta materializar el RGBA. |
| C4 | `src/clipboard/windows.rs:83` (`dib_v5_from_dib`) y `:97` (`dib_v5_into`) | El DIBV5 se expande desde el DIB 24 bpp (BGR→BGRA, alfa 255). | Suelta el búfer fuente antes del segundo DIB; bytes idénticos (probado). |
| C5 | `src/clipboard/windows.rs:123` (`dropfiles_len`), `:145` (`dropfiles_into`) y `:165` (`dropfiles`) | La lista de archivos se escribe directa en el bloque; `dropfiles()` se conserva para el arnés y las pruebas. | Evita el `Vec` y su `memcpy` (A2-04). |
| C6 | `src/platform/windows/clipboard.rs:113` (`with_bytes`) | Lectura del `HGLOBAL` por cierre, con `GlobalLock`/`GlobalUnlock` dentro de la envoltura. | C4 necesita leer el bloque origen sin copiarlo a un `Vec`. Único `unsafe` añadido, en la envoltura Win32. |
| C7 | `src/clipboard/windows.rs:173` (`dib_geometry`), `:204` (`write_dib_header`) | Se extraen geometría y cabecera compartidas por los tres caminos (directo, RGB y derivado). | Sin duplicar validaciones ni campos de cabecera. |

Los formatos y su orden (`FileList`, `Png`, `DibV5`, `Dib`,
`PreferredDropEffect`, `CanUploadToCloudClipboard`,
`CanIncludeInClipboardHistory`) son los mismos que antes.

## 3. `src/ui/clipboard_output.rs`

Revisado sin cambios. El único coste evitable que queda ahí es el clon de
`Vec<PathBuf>` del lote en cada publicación (`publish` → `batch.paths()`);
evitarlo requiere que el lote comparta las rutas (`Arc<[PathBuf]>` en
`batch.rs`) porque el worker vive en otro hilo. `batch.rs` no estaba asignado,
así que se documenta y no se toca.

## 4. Pruebas

| Comando | Resultado |
|---|---|
| `cargo test --locked clipboard::` | **14 passed, 0 failed, 1 ignored** (la sonda manual `memory_probe_4k_dib`); 1056 filtradas |
| `cargo check --locked --tests` | OK, sin errores (0 avisos en la pasada limpia) |
| `cargo check --locked` | OK (los avisos que aparecieron eran de `combine.rs`, en edición por otro worker) |
| `cargo test --locked platform::contract` | 3 passed, 0 failed |

Pruebas nuevas en `src/clipboard/windows.rs`:

- `derived_v5_matches_the_direct_builder` (`:452`): el DIBV5 derivado es
  byte a byte igual al directo en 1×1, 3×3, 5×3, 7×3, 8×2 y 9×4 (cubre relleno
  de fila).
- `rgb_source_builds_the_same_dib_as_rgba` (`:463`): el DIB desde RGB es igual
  al DIB desde RGBA para 24 y 32 bpp, y rechaza un ancho de píxel inválido.
- `file_list_block_is_written_directly_with_the_same_bytes` (`:480`): la
  escritura directa de `CF_HDROP` coincide con `dropfiles()`.

La prueba de `file_block` se actualizó para comprobar también la longitud.

Nota de entorno: el árbol compartido no compilaba por ediciones en curso de
otros workers (`gallery`, `combine`, `history`, `pin`); se reintentó sin tocar
esos archivos. No se ejecutó el banco de rendimiento: mide la fase de decode
(que no cambia de algoritmo) y un build release compartido no daría cifras
atribuibles a este cambio.

## 5. Pico de memoria estimado (4K UHD, 3840×2160)

`F` = 33 177 600 B (33,18 MB); DIB 24 bpp = 24 883 240 B (24,88 MB);
DIBV5 = 33 177 724 B (33,18 MB). Todo **H**: son tamaños de búfer calculados,
no working set medido.

| Momento | Antes | Después |
|---|---:|---:|
| Decode + conversión | RGB 24,88 + RGBA 33,18 = **58,06 MB** | RGB 24,88 MB |
| Construcción de DIB | RGBA 33,18 + V5 33,18 + DIB 24,88 = **91,24 MB** | DIB 24,88 + V5 33,18 = **58,06 MB** |
| Máximo con el bloque PNG (~0,76 MB) | **~92,0 MB** | **~58,8 MB** |

Reducción estimada: **−33,18 MB (−36 %)**. Con un PNG con transparencia el
camino es RGBA y el máximo tras el cambio sigue siendo 58,06 MB. Lo retenido
por el SO tras `SetClipboardData` (≈58,06 MB + PNG) no cambia: los mismos
formatos se ceden a Windows.

## 6. Tiempo (H, no medido)

Baseline del publish/decode 4K: **43,2 ms** de mediana (PERF-BASE-2). Este
cambio no acelera el inflado del PNG, pero elimina del camino una segunda
lectura del archivo (~0,76 MB de PNG a 4K), la copia `into_rgba8` (33,18 MB) y
~16,6 MB de tráfico de memoria al construir los DIB. No hay cifra nueva
medida; el bench queda pendiente en una ventana limpia.

## 7. Riesgos

- **Detección de formato:** `load_from_memory` deduce por contenido, no por
  extensión como `ImageReader::open`. Para los PNG reales del lote es
  equivalente; un archivo con extensión `.png` y contenido de otro formato
  ahora se aceptaría si el decodificador puede con él.
- **`file_block`:** sigue dependiendo de `metadata().len()`; si el archivo
  cambia entre metadata y lectura se devuelve error (antes igual).
- **Bloqueo durante el decode:** `with_bytes` mantiene el `HGLOBAL` bloqueado
  mientras decodifica; no hay otro acceso a ese bloque en el proceso.
- **DIBV5 derivado:** asume que el DIB 24 bpp contiene el mismo BGR que el
  fuente. El DIBV5 directo ya forzaba alfa 255, así que el resultado es
  idéntico (probado); si algún día se quisiera conservar alfa en V5 habría que
  revisar esta derivación.
- Sin medición real de working set: las cifras de §5 son de búferes.

## 8. Pendiente y propuestas

1. **Reutilizar los píxeles de la captura** (objetivo principal): `Capture`
   solo guarda metadatos (`batch.rs:21-26`) y `publish` corre en la UI después
   de `batch.complete`, con el RGBA ya consumido. Haría falta conservar
   `Arc<[u8]>`/`Pixels` en el lote o publicar desde el worker de captura antes
   de soltarlo: toca `capture_flow.rs`/`batch.rs`, fuera de este encargo.
2. **Publicar un solo DIB:** reduciría más el pico y lo retenido por el SO,
   pero cambia los formatos ofrecidos (`CF_DIB` o `CF_DIBV5`). No se hizo por
   contrato; se propone consulta antes de cambiarlo.
3. **Evitar el zerado del `HGLOBAL`** en `with_len` antes de rellenarlo: el DIB
   sobrescribe casi todo el bloque. Saltarlo exige un contrato de
   inicialización completa (`MaybeUninit`) que hoy no existe; pendiente.
4. Medir el working set real de `publish` (la sonda actual solo mide un DIB) y
   repetir el bench del portapapeles en una ventana sin carga.