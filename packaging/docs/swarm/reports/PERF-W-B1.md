# PERF-W-B1 · Combinar en streaming, sin zeroing ni copia RGB→RGBA, y presupuesto de memoria; importación del lote sin decodificar

- **Fecha:** 2026-12-12
- **Ámbito:** `src/combine.rs` (mío; no existe `src/combine/` en este árbol) y
  `src/batch.rs`, más este informe. Sin cambios en otros archivos, sin
  dependencias nuevas, sin `unsafe`, sin commits ni push.
- **Base de lectura:** [PERF-A1](PERF-A1-memoria.md) (#23-#26, #28, §4-§5),
  [PERF-A2](PERF-A2-copias.md) (A2-17, A2-21, A2-22),
  [PERF-A5](PERF-A5-workers.md) (W2, A5-07) y
  [PERF-BASE-1](PERF-BASE-1.md) (§2, §8).
- **Etiquetas:** **C** = hecho de código; **H** = estimación, sin medir. Las
  cifras de tiempo de §4 son **humo** de una pasada, no línea base.

## 1. Resumen

1. **Combinar ya no retiene todas las entradas y la salida a la vez**: la ruta
   por archivos decodifica, pega y suelta. Vertical retiene 1 entrada; la
   cuadrícula, 1 fila de celdas; horizontal, 1 entrada (a cambio de mantener el
   zero-fill).
2. **La salida se escribe una sola vez**: vertical y cuadrícula añaden filas
   completas a un `Vec` con capacidad exacta, sin la pasada de ceros previa; la
   versión en memoria hace lo mismo en los tres layouts.
3. **RGB8→RGBA se convierte durante el pegado**, no con `into_rgba8()` sobre la
   imagen entera: una captura opaca se queda en sus 3 B/px nativos y no
   materializa una copia RGBA de 4 B/px.
4. **Presupuesto agregado**: `MemoryLimits::max_total_bytes` (384 MB por
   defecto) limita el pico real (salida + entradas retenidas) con un error
   explícito que nombra el presupuesto. Antes solo había topes por búfer y el
   máximo teórico era ~8,25 GB.
5. **Importar al lote ya no decodifica el PNG entero solo para leer ancho/alto**:
   usa `ImageReader::into_dimensions` (cabecera IHDR) y copia los bytes
   verbatim, como antes.

## 2. Cambios

### 2.1 `src/combine.rs`

| Archivo:línea | Cambio | Por qué |
|---|---|---|
| `combine.rs:57-66` | `MemoryLimits` gana `max_total_bytes` (aditivo, con `Default`); documentación de cada límite actualizada | A1 #25/#26: los topes por búfer no acotaban el pico agregado |
| `combine.rs:71-88` | `Default`: `MAX_TOTAL_BYTES = 384_000_000` junto a los valores existentes | Cubre combinar capturas 8K con margen y sigue rechazando dos búferes máximos (2 × 256 MB) |
| `combine.rs:148-222` | `combine()` unificado: valida una vez y escribe fila a fila en los tres layouts; sin `allocate_rgba` ni `imageops::replace` | A2-22: elimina el zeroing de la salida y la copia intermedia; la ruta en memoria queda como referencia exacta de la de archivos |
| `combine.rs:233-280` | `combine_from_paths()` mantiene la primera pasada de cabeceras y ahora llama a `check_operation_budget` y despacha a los flujos por layout | A2-21: decidir antes de decodificar |
| `combine.rs:308-340` | `check_operation_budget()`: salida + entradas retenidas (1 en vertical/horizontal, una fila en cuadrícula) contra `max_total_bytes`; error «supera el presupuesto «max_total_bytes» de N bytes» | Presupuesto real del pico, no suma de todas las entradas |
| `combine.rs:344-365` | `stream_vertical()`: decodifica una entrada, añade sus filas + relleno, la suelta | A1 #23: pico de 8 entradas + salida |
| `combine.rs:369-395` | `stream_horizontal()`: búfer con un zero-fill y escritura por columnas; suelta cada entrada tras su columna | No hay forma segura de llenar un `Vec` fuera de orden; se conserva el único zero-fill |
| `combine.rs:399-437` | `stream_grid()`: bloque por fila de celdas; retiene como mucho `columns` entradas y suelta el bloque antes del siguiente | Reduce 8 retenidas a 2 en la cuadrícula de 2 columnas del panel, sin zeroing |
| `combine.rs:566-595` | `rgba_length`/`begin_output`/`zeroed_output`/`finish_output`: reserva exacta y sin inicializar; el zeroing queda solo donde se escribe fuera de orden | A2-22 |
| `combine.rs:598-620` | Trait privado `Rows` (ancho, alto, canales, fila) para `RgbaImage` | Compartir el pegado entre memoria y archivos |
| `combine.rs:624-664` | `SourceImage` (`Rgb`/`Rgba`) expone filas en su formato nativo | Evita la copia RGB→RGBA completa |
| `combine.rs:668-700` | `append_row` (convierte RGB→RGBA al pegar), `append_zeros` y `write_row` | Una sola conversión, en el destino final |
| `combine.rs:722-735` | `decode_source()` sustituye a `decode_png()`: `DynamicImage::ImageRgb8` se conserva; el resto se convierte una vez | A2-22 |

No cambian `CombineLayout`, `CombineError`, `CombineResult`, la firma de
`combine` ni la de `combine_from_paths`. Los PNG de salida son idénticos: hay
una prueba nueva que compara ruta y memoria byte a byte en seis layouts y las
pruebas de píxeles existentes siguen pasando.

### 2.2 `src/batch.rs`

| Archivo:línea | Cambio | Por qué |
|---|---|---|
| `batch.rs:316-336` | `Store::import_png` valida firma + IHDR + dimensiones no nulas con `ImageReader::into_dimensions`; ya no decodifica el raster | A1 #28/A2-17: el decode completo solo servía para leer ancho/alto de unos bytes que se copian verbatim |
| `batch.rs:976` | Prueba nueva: un IDAT corrupto (que el decode completo rechaza) no impide importar; dimensiones de cabecera y bytes verbatim | Fijar el contrato nuevo |
| `batch.rs:379-540` (`store_png:379`, `collision_name:483`, `save_one:501`) | **Sin cambios**: numeración ` (1)`, `create_new`, `sync_all` y salto de id ocupado siguen igual | Semántica de colisiones y nombres intacta |

## 3. Pruebas

- `cargo test --locked combine::` → **26 passed, 0 failed** (20 previas + 6
  nuevas: paridad ruta/memoria en 6 layouts, RGB8 opaco, presupuesto de pico en
  vertical, presupuesto por fila de cuadrícula, presupuesto no aplicado en
  memoria, `append_row`).
- `cargo test --locked batch::tests::` → **23 passed, 0 failed, 1 ignored**
  (la nueva de cabecera + las existentes de colisiones, nombres, importación).
- `cargo test --locked combine` (incluye las de UI que combinan) → **35
  passed, 0 failed, 1 ignored**.
- `cargo check --locked --tests` → OK, 0 errores y 0 avisos en los archivos
  tocados (el árbol tiene cambios sin commit de otros workers; la comprobación
  se hizo sobre el estado presente).
- `rustfmt --edition 2024 --check src\combine.rs src\batch.rs` → OK.

## 4. Pico de memoria y tiempo (antes/después)

Referencia 1080p: entrada RGBA `1920·1080·4 = 8 294 400 B`; salida de
8 capturas en cuadrícula 2 = `3840·4320·4 = 66 355 200 B`.

| Medida | Antes | Después | Tipo |
|---|---:|---:|---|
| Pico al combinar 8×1080p (todas las entradas + salida) | 132,7 MB | 82,9 MB en cuadrícula 2; 74,6 MB en vertical/horizontal | H (cálculo sobre A1/A2-21) |
| Entrada RGB8 opaca real (3 B/px) | se convertía a RGBA (4 B/px) | se queda en 3 B/px y se convierte en el pegado | C |
| Máximo teórico del pipeline | ~8,25 GB (A1) | duro 512 MB (2 × `max_rgba_bytes`); con el defecto, rechazo por encima de 384 MB | H (cálculo) |
| Importar al lote un PNG 4K: raster transitorio | ~33,2 MB RGBA (A1 #28) | 0 B de píxeles (solo cabecera) | H |
| Combinar 8×1080p, decode+combine | 100,6 ms (PERF-BASE-1) | 76,7 ms (humo, 1 pasada) | H/smoke |
| Combinar 8×1080p, import_png | 65,1 ms (PERF-BASE-1) | 2,3 ms (humo, 1 pasada) | H/smoke |
| Combinar 8×1080p, encode PNG | 167,5 ms (PERF-BASE-1) | 160,5 ms (humo) | H/smoke |
| Combinar 8×1080p, total | 336,3 ms (PERF-BASE-1) | 239,5 ms (humo) | H/smoke |

El humo se ejecutó en release con `LOCALAPPDATA` temporal
(`%TEMP%\opencode\perf-w-b1\capturador-perf-profile`); una sola pasada, con
otros workers usando el árbol, así que no es comparable estrictamente con la
mediana del baseline. La mejora de `import_png` es la esperada (quitar el
decode de validación); el encode no cambia por este trabajo.

## 5. Riesgos

- **Validación de `import_png` más débil (C):** un PNG con cabecera válida y
  datos corruptos se acepta en el lote; el fallo se difiere al consumidor
  (combinar, portapapeles). La restauración del historial ya verifica el
  contenedor completo antes de llamar. Si se quiere validación fuerte sin
  inflar píxeles, hace falta un verificador de chunks/CRC (hoy privado en
  `history::png`).
- **Dimensiones de cabecera sin tope (C):** `import_png` ya no rechaza por el
  límite de asignación del decode (512 MB por defecto) porque no asigna. Un
  IHDR absurdo se almacena con esas dimensiones; los consumidores tienen sus
  propios límites.
- **Campo público nuevo (C):** `max_total_bytes` es aditivo y `Default` lo
  cubre, pero un literal completo de `MemoryLimits` fuera de este módulo
  tendría que añadirlo. En el árbol actual nadie más construye literales.
- **Cuadrícula con muchas columnas (H):** retiene una fila entera de entradas
  (`columns`). El presupuesto la cuenta, pero con `columns` grande el pico se
  acerca al límite aunque el número de entradas sea pequeño.
- **Horizontal conserva el zero-fill (C):** es el único layout que no puede
  escribir en orden sin retener todas las entradas. Se documenta en el módulo.
- **Humo no reproducible (C):** una pasada con carga ajena; no sirve para
  afirmar porcentajes.

## 6. Pendiente

- Medir el pico real de working set de combinar con una sonda (el arnés no
  reporta memoria); hoy es solo cálculo H.
- Decidir si `import_png` debe verificar el contenedor (chunks/CRC/IEND) sin
  inflar píxeles; hoy solo firma + IHDR.
- Llevar el presupuesto agregado a un permiso compartido de decodificación
  (A1 §5) si otras rutas (pin, portapapeles, historial) deben coordinarse con
  combinar.
- Repetir el bench de combinar con varias pasadas y máquina en reposo para
  tener una comparación controlada con PERF-BASE-1.
