# PERF-W-H1 · Historial: una lectura al restaurar, validación por cabecera y workers con guard/ticket

- **Fecha:** 2026-12-12
- **Árbol:** HEAD `7b63569` + estos cambios, **sin commit**.
- **Alcance:** `src/history.rs`/`src/history/*` y `src/ui/history_panel.rs`.
  `src/history_runtime.rs` se tocó **solo en `restore_one`**, porque el
  objetivo de la tarea lo nombra explícitamente. No se tocaron `Cargo.toml`,
  `src/perf_bench.rs` ni `preferences/`.
- **Método:** lectura del código, `cargo check --locked --tests` y la suite
  filtrada por `history`. Sin benchmark nuevo (ver §5).

## 1. Resumen

- Restaurar una entrada leía y verificaba el mismo PNG **dos veces** (metadatos
  y bytes); ahora una sola pasada devuelve ambos.
- Importar un PNG lo **decodificaba entero** solo para obtener dimensiones y
  validarlo; ahora se validan firma, IHDR, CRC de chunks, IEND y CRC-32 global
  sin inflar píxeles.
- Los cuatro workers del historial usan `busy` con **guard RAII** (`BusyOp`)
  en vez de un bool manual, y sus resultados se aplican con **ticket**:
  lista (consulta/filtro) y vista previa (selección/retención). Si el ticket
  cambió, el resultado se descarta y se relanza con el estado actual
  («última gana»).
- La caché de escaneo persistente queda **propuesta, no implementada** (§4).

## 2. Cambios

### 2.1 Restauración con una sola lectura/verificación

- `src/history/entry.rs:416` · `History::read_entry_with_png(id)` devuelve
  `(HistoryEntry, Vec<u8>)` desde un único `read_verified`: una lectura del
  PNG, un recorrido de chunks con CRC, un CRC-32 global y un contraste con el
  sidecar.
- `src/history_runtime.rs:309-316` · `restore_one` usa esa API. Antes hacía
  `read_metadata` + `read_png`, cada una con su `read_verified` completo
  (2 lecturas + 2 verificaciones + 2 CRC-32 por id restaurado).
- La decodificación de píxeles al importar al lote (`Store::import_png`) se
  mantiene: ahí los píxeles sí se consumen.

### 2.2 Importación/validación por cabecera

- `src/history/png.rs:290` · `inspect_png` ya no llama a
  `image::load_from_memory_with_format`. Valida con `parse_png_header`
  (firma + IHDR + CRC del IHDR), `verify_png_container` (CRC de cada chunk e
  IEND final) y CRC-32 global; las dimensiones salen del IHDR.
- `src/history/import.rs:38` lo usa `import_png`: se evita materializar la
  imagen completa (4K ≈ 33 MB RGBA transitorios) solo para validar. Referencia:
  `history/import 4K` = 46,2 ms de mediana en PERF-BASE-2; **no re-medido**
  aquí.

### 2.3 Workers del historial: `busy` RAII y ticket de generación

Todo en `src/ui/history_panel.rs`:

- **Guard RAII:** los cuatro workers toman `self.begin_op()` y el aterrizaje
  hace `s.finish_op(op)` (lista :49, restauración :229, vista previa :336,
  limpieza :395). Ya no hay `busy = true/false` manual. Si el worker entra en
  pánico o error antes de aterrizar, `BusyOp::drop` encola `end_op` y libera
  `busy`; un token viejo no puede apagar una operación nueva.
- **Tickets:** `ListTicket` (:13) y `PreviewTicket` (:21).
  `apply_history_list` (:112) descarta un resultado si la consulta o el filtro
  cambiaron y `refresh_history` relanza con el estado actual;
  `apply_history_preview` (:158) descarta el plan si cambiaron la selección o
  la retención y `preview_history_delete` recalcula. Es coalescing «última
  gana» sin campos nuevos en `State`: el estado pendiente ya vive en
  `history_edit`/`history_filter`/`history_selected`/preferencias.
- **No reconstruir la vista:** `apply_history_list` solo sustituye
  `history_entries` si la lista es distinta.

## 3. Caché de escaneo persistente (propuesta, no implementada)

El `scan_cache` en memoria es `(ruta, mtime, tamaño) → (IHDR, checksum opcional)`.
Persistirlo por raíz con una cabecera de versión propia y una huella de la raíz
sería viable: al cargar se exige versión exacta y se descarta toda entrada cuya
clave no cuadre con el `symlink_metadata` actual; nunca se usaría para borrar
(`execute_cleanup` reverifica checksum, bytes y leases).

Hoy **no** lo implementaría:

- El checksum persistido sobrevive al proceso: un archivo alterado que conserve
  mtime y tamaño podría quedar «verificado» entre reinicios (la caché en
  memoria ya tiene esa limitación documentada, pero muere al cerrar).
- Hay que resolver escrituras concurrentes/multiproceso del archivo derivado,
  su convivencia con `recover()` y la migración de versión.
- La ganancia no está medida: el escaneo en frío de 50×1080p es 7,2 ms
  (PERF-BASE-2). Antes de complicar la recuperación, medir 1000/5000 entradas.

## 4. Pruebas

- `history::entry::tests::read_entry_with_png_returns_the_same_verified_metadata_and_bytes_in_one_pass`
- `history::png::tests::inspect_png_validates_structure_without_decoding_pixels`
- `history::scan::tests::scan_reads_only_the_header_and_never_decodes_pixels`
  (actualizada: el decodificador de píxeles sigue fallando con el IDAT falso;
  la verificación estructural ahora lo acepta).
- `ui::history_panel::tests::list_result_applies_only_while_its_ticket_is_current`
- `ui::history_panel::tests::preview_result_is_dropped_when_selection_or_retention_changed`
- `cargo test --locked history -- --test-threads=4` → **51 passed, 0 failed,
  2 ignored** (las 2 ignoradas son los benchmarks de `perf_bench` del módulo).
- `cargo check --locked --tests` → **OK, 0 errores**. Sin avisos nuevos en mis
  archivos.
- Nota: el árbol compartido estaba a medio editar por otros workers
  (`combine.rs`, `gallery/view.rs` no compilaban por momentos), así que la
  verificación final se repitió sobre una copia aislada de HEAD + solo mis
  archivos, con el `target` compartido (dependencias ya compiladas).

## 5. Riesgos

- **Importación estructural:** un PNG con CRC de chunks válido y zlib dañado
  ahora se importa al historial. El historial nunca decodifica píxeles al leer
  (mismo contrato que `scan`/`read_verified`) y la copia es fiel, pero al
  restaurarla al lote `Store::import_png` fallará. Si se prefiere el rechazo
  temprano, habría que validar el flujo comprimido a un sink (sin retener la
  imagen) sin dependencias nuevas.
- **Reintentos por ticket:** cada aterrizaje obsoleto lanza otro worker. Está
  acotado por los eventos del usuario (no hay bucle sin cambios de estado),
  pero una ráfaga de teclas encadena lecturas.
- **Fallo de `spawn`:** el guard se suelta y su `end_op` llega como update
  encolado, igual que en guardado/portapapeles; `busy` sigue ocupado hasta que
  se procesa.
- **API pública:** `read_entry_with_png` es una adición; la API existente no
  cambia. Retención, leases y verificación de limpieza no se tocaron.

## 6. Pendiente

- Sellar la vista previa también en la **confirmación** (A5-05): hoy el ticket
  evita aplicar una vista previa vieja, pero si la selección cambia entre
  previsualizar y confirmar, el plan guardado sigue siendo el que se ejecuta.
  Propuesta: adjuntar la selección al `CleanupPreview` y revalidarla al
  consumirla.
- Persistencia de la caché de escaneo (§3), si la medición la justifica.
- `set_items`/vista de la galería («no reconstruir si la generación no cambió»)
  pertenece al worker de galería: queda fuera de estos archivos.
- Benchmark de humo: no ejecutado (no hay artefactos release en `target`, la
  compilación release completa excede el alcance de esta tarea).
