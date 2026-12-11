# PERF-I1 · Integración de la tanda 3c1

- **Fecha:** 2026-12-12 · **Rama:** `main` · **Base:** `7b63569`.
- **Ámbito:** reconciliar y commitear los cambios sin commit de cinco workers
  (galería, portapapeles, combinar/lote, historial, pin) y el arnés de
  benchmarks. Único escritor del árbol durante la tarea. Sin push.
- **Reglas:** AGENTS.md (commits pequeños, en inglés, suite en verde; documentos
  internos en español), sin dependencias nuevas, sin cambios de la revisión de
  Rune, sin tocar repos hermanos.

## 1. Inventario inicial

15 archivos modificados y `src/png.rs` nuevo (tras la reconciliación); ningún
cambio en `Cargo.toml` ni `Cargo.lock`. Informes de la ronda en
`docs/swarm/reports/PERF-W-*.md`.

## 2. Diff por área (commits de código)

| Área | Commit | Archivos | |
|---|---|---|---|
| Galería (G1) | `b6c2b6e` | `gallery.rs`, `gallery/selection.rs`, `gallery/thumbnails.rs`, `gallery/view.rs` | +593/−?, poda por frame, memo de tarjetas, `can_move` O(n·log m) |
| Portapapeles (C1) | `2802637` | `clipboard/windows.rs`, `platform/windows/clipboard.rs` | una lectura del PNG, DIB desde RGB, DIBV5 derivado, `with_bytes` |
| Historial (H1) + helper común | `02c8a3d` | `history.rs`, `history/entry.rs`, `history/png.rs`, `history/scan.rs`, `history_runtime.rs`, `ui/history_panel.rs`, `main.rs`, `png.rs` (nuevo) | una lectura al restaurar, validación estructural, tickets/guard RAII |
| Combinar/lote (B1) | `f0bade5` | `batch.rs`, `combine.rs` | streaming por filas, presupuesto agregado, `import_png` valida el contenedor |
| Pin (P1) | `43f25c1` | `pin.rs`, `pin_runtime.rs` | admisión de decodes, generación, leases en el LRU |
| Arnés (M1) | `a499644` | `perf_bench.rs` | 7 benchmarks `#[ignore]` nuevos |

## 3. Reconciliación de contratos

### 3.1 Validación de `batch::Store::import_png` vs `history::inspect_png`

Antes de integrar, `import_png` (B1) solo comprobaba firma + IHDR con
`ImageReader::into_dimensions`, mientras el historial (H1) ya tenía un
verificador estructural (firma, IHDR, longitudes de chunk, CRC de cada chunk,
IEND final y CRC-32 global).

Decisión: **unificar**, no mantener IHDR-only. Se extrajo el núcleo de
`history::png` a un módulo común `src/png.rs`:

- `PNG_SIGNATURE`, `PNG_HEADER_LEN`, `PngHeader`, `parse_png_header`.
- `verify_png_container` (CRC por chunk, IEND, datos sobrantes).
- `Crc32` incremental y `crc32`.

`history/png.rs` ahora reexporta esos elementos y conserva solo lo que es
propio del historial (recorrido en streaming por `seek`, clasificación de
fallos de reparación, CRC-32 global, `inspect_png`). `batch::import_png` llama
a `parse_png_header` + `verify_png_container` antes de escribir nada, así que
un IDAT con CRC roto ya **no** se acepta en silencio.

La prueba de B1 que fijaba el contrato anterior se actualizó: un IDAT con CRC
obsoleto se rechaza; un IDAT con CRC recalculado pero zlib dañado se sigue
aceptando, porque la verificación es estructural y no infla el flujo comprimido
(mismo contrato documentado del historial). Validar zlib exigiría una
dependencia de inflado o materializar píxeles a un sumidero, fuera de las
reglas de esta tarea.

### 3.2 Otros helpers del mismo concepto

- `combine::read_png_dimensions` leía la cabecera con `ImageReader`; ahora lee
  los 33 bytes iniciales y usa `crate::png::parse_png_header` (mismos mensajes
  «No se pudo abrir» / «PNG ilegible»). No queda ningún `into_dimensions`.
- `pin_runtime` tenía una copia local de CRC-32 en sus pruebas; usa
  `crate::png::crc32`.
- `history/test_support` ya usaba el CRC del historial, que ahora es el común.
- `history::inspect_png_header` (streaming desde ruta) y
  `history::verify_png_file` (con comprobaciones de reparse point) siguen en el
  historial porque son propios de su contrato de archivos.
- Se añadió `#[cfg_attr(not(test), allow(dead_code))]` a `combine` y
  `CombineLayout::validate`: tras el streaming de B1 solo los usan las pruebas,
  y el `cargo check` había quedado con dos avisos de código muerto.

## 4. Verificación

| Comando | Resultado |
|---|---|
| `cargo check --locked --all-targets` | OK, 0 errores, 0 avisos |
| `cargo test --locked` | **1061 pasadas, 0 fallos, 13 ignoradas** (1074 lanzadas) |
| `rustfmt --edition 2024 --check` | ver nota |

`rustfmt`: el árbol base **ya no era rustfmt-clean** en HEAD para
`gallery*.rs`, `history*.rs`, `main.rs` y `pin_runtime.rs` (se comprobó con un
worktree temporal en HEAD). No se reformateó código ajeno a la ronda. De los
archivos tocados, todos los que estaban limpios en HEAD siguen limpios
(`batch.rs`, `clipboard/windows.rs`, `combine.rs`, `history_runtime.rs`,
`perf_bench.rs`, `platform/windows/clipboard.rs`, `ui/history_panel.rs`) y
`png.rs` es nuevo y limpio. La única regresión de formato de la ronda
(`pin.rs`, limpio en HEAD) se corrigió con `rustfmt`.

## 5. Auditoría de unsafe, dependencias y API

- `unsafe`: un único bloque añadido, en `platform/windows/clipboard.rs`
  (`ClipboardBlock::with_bytes`), dentro de la envoltura Win32 permitida. No hay
  `unsafe` nuevo en módulos no exentos.
- Dependencias: ninguna nueva; `Cargo.toml` y `Cargo.lock` sin cambios; la
  revisión de Rune no se toca.
- API: cambios aditivos justificados: `MemoryLimits::max_total_bytes` (con
  `Default`), `History::read_entry_with_png`. `ClipboardBlock::with_bytes` es
  interno del módulo privado. El resto de cambios de visibilidad son de pruebas.

## 6. Commits

| Hash | Mensaje | Archivos |
|---|---|---|
| `b6c2b6e` | perf(gallery): prune selection once per frame and memoize card texts | `src/gallery.rs`, `src/gallery/{selection,thumbnails,view}.rs` |
| `2802637` | perf(clipboard): build DIB formats from a single PNG read | `src/clipboard/windows.rs`, `src/platform/windows/clipboard.rs` |
| `02c8a3d` | perf(history): verify PNG containers without decoding and read entries once | `src/png.rs`, `src/main.rs`, `src/history.rs`, `src/history/{entry,png,scan}.rs`, `src/history_runtime.rs`, `src/ui/history_panel.rs` |
| `f0bade5` | perf(combine): stream layout rows and validate batch imports by container | `src/combine.rs`, `src/batch.rs` |
| `43f25c1` | perf(pin): cap concurrent decodes and lease previews in use | `src/pin.rs`, `src/pin_runtime.rs` |
| `a499644` | test(perf): extend the benchmark harness for the new hot paths | `src/perf_bench.rs` |

Commit documental aparte con los informes `PERF-W-*.md` y este `PERF-I1.md`.

## 7. Riesgos restantes

- **Validación estructural, no de flujo:** un PNG con CRC de chunks correctos y
  zlib dañado se importa al lote y al historial; fallará al decodificar el
  consumidor. Es el mismo contrato que ya tenía el historial.
- **Dimensiones de cabecera sin tope en `import_png`:** al no asignar píxeles no
  se aplica el límite de asignación del decodificador; un IHDR absurdo se
  almacena y los consumidores aplican sus propios límites.
- **Formato base:** `rustfmt --check` global seguirá fallando por archivos
  ajenos a esta ronda hasta que se haga una pasada de formato dedicada.
- **Cifras de rendimiento:** los benchmarks nuevos y los informes de los
  workers son humo de una pasada; no son comparables con PERF-BASE-1/2 sin
  repetirlos en una ventana limpia.
- **Working set:** sigue sin haber sonda de memoria real; las cifras de pico de
  los informes son cálculo sobre búferes.
