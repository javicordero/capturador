# PERF-W-FIX1 · Última tanda de correcciones menores de PERF-R1

- **Fecha:** 2026-12-12 · **Rama:** `main` (Windows 11) · **Sin commits.**
- **Ámbito:** hallazgos menores M-2, M-3, N-3, N-4 y M-1/N-5 de
  `PERF-R1-review.md`. Sin dependencias nuevas y sin tocar `Cargo.toml`.
- **Archivos tocados:** `src/image_budget.rs`, `src/panel_thumbs.rs`,
  `src/toast/thumbs.rs`, `src/platform/windows/clipboard.rs`,
  `src/ui/history_panel.rs` y `docs/swarm-status.md`.

## Resumen

| Id | Arreglo | Archivo:línea | Prueba |
|---|---|---|---|
| M-2 | LRU real en la caché del panel (`Usage`/`UseMark`); en el aviso se corrige el doc porque su estado no se puede ampliar | `src/image_budget.rs:36`, `src/image_budget.rs:51`, `src/panel_thumbs.rs:110`, `src/panel_thumbs.rs:289`, `src/toast/thumbs.rs:162` | `panel_thumbs::tests::byte_budget_evicts_the_least_recently_used_tail_entry`, `image_budget::tests::usage_marks_grow_and_are_kept_per_entry` |
| M-3 | Refresco pendiente coalescido y reintento al terminar la operación del historial | `src/ui/history_panel.rs:27`, `src/ui/history_panel.rs:69`, `src/ui/history_panel.rs:132` | `ui::history_panel::tests::pending_refresh_is_coalesced_and_retried_when_busy_ends` |
| N-3 | Guard RAII para `GlobalLock`/`GlobalUnlock` en `with_bytes` (y `with_len`) | `src/platform/windows/clipboard.rs:74`, `src/platform/windows/clipboard.rs:126` | `clipboard::windows::tests::with_bytes_unlocks_after_a_panic_in_read` |
| N-4 | `raster_bytes` con `checked_mul` y saturación explícita a `usize::MAX` | `src/image_budget.rs:23` | `image_budget::tests::raster_bytes_saturates_instead_of_overflowing` |
| M-1/N-5 | Wording de zlib precisado (lote e historial); recuento de commits revisado sin cambios | `docs/swarm-status.md:500` | Revisión documental |

## Detalle

### M-2 · Desalojo de miniaturas

- **Hallazgo:** se anunciaba «LRU» pero `evict_thumbs` recorría `HashMap::keys()`
  sin ninguna marca de recencia.
- **Arreglo en el panel:** `image_budget` expone un reloj monótono (`Usage`) y una
  marca por entrada (`UseMark`), ambos con `Cell` para poder marcar desde
  `Thumbs::get(&self)` sin cambiar su firma. `Thumbs::sync` asigna un tick a cada
  entrada en el orden de la tira y `evict_bytes` desaloja la marca mínima entre
  las que no son las `MIN_WARM_ENTRIES` primeras (las que la vista dibuja). A
  igualdad de marca se desaloja la más lejana de la tira, así un `sync`
  idéntico conserva el resultado anterior.
- **Arreglo en el aviso:** `Thumb` y `ToastStack` viven en `src/toast/model.rs`
  y `src/toast.rs`, fuera de los archivos asignados, así que no se puede añadir
  la marca de uso sin tocar otros archivos. Se corrige el comentario para decir
  lo que hace de verdad (desalojo por bytes entre las no dibujadas, sin orden
  de recencia) y el tablero deja de anunciar LRU para el aviso.
- **Docs:** `docs/swarm-status.md:424` ahora distingue «LRU en el panel» de
  «por bytes entre las no dibujadas» en el aviso.

### M-3 · Refresco del historial durante otra operación

- **Hallazgo:** `refresh_history` retornaba si `busy` estaba ocupado y la lista
  podía quedar desactualizada respecto al filtro escrito.
- **Arreglo:** una petición pendiente por hilo de UI (`PENDING_REFRESH`) guarda
  solo el último `ListTicket` (coalescido, última gana). `refresh_history` la
  registra en vez de descartar, y `retry_pending_history_refresh` la consume al
  terminar las operaciones de lista, restauración, vista previa y limpieza. Si
  al reintentar sigue habiendo otra operación, la petición se vuelve a guardar
  sin bucle.
- **Límite:** el pendiente vive en un `thread_local` porque `State` está en
  `src/ui.rs`, fuera de los archivos asignados; hay un panel por hilo de UI y
  cada prueba corre en su propio hilo. El reintento se engancha a operaciones
  del historial: si el pendiente se pidiera durante una captura o guardado, se
  atendería en la siguiente operación del historial o al volver a pedir el
  refresco.

### N-3 · Desbloqueo ante pánico

- **Hallazgo:** `with_bytes` no ejecutaba `GlobalUnlock` si `read` entraba en
  pánico.
- **Arreglo:** `GlobalLockGuard` desbloquea en `Drop`; se usa en `with_bytes` y
  también en `with_len`. El contrato no cambia (`Ok(read(...))` o `Err` si no
  se pudo bloquear).
- **Prueba:** tras un pánico capturado, un segundo `GlobalUnlock` devuelve 0
  (ya no había lock); si el guard no hubiera actuado, habría devuelto distinto
  de 0.

### N-4 · Desbordamiento de bytes

- **Hallazgo:** `raster_bytes` multiplicaba sin comprobar.
- **Arreglo:** `checked_mul` encadenado y `unwrap_or(usize::MAX)`. En 32 bits el
  producto de píxeles satura; en 64 bits lo hace el producto por 4 si las
  dimensiones son absurdas. Nunca envuelve a un valor pequeño que burlaría el
  presupuesto.

### M-1/N-5 · Documentación

- **Validación zlib:** `docs/swarm-status.md:500` decía que un IDAT con CRC
  correcto y zlib dañado se acepta, sin decir dónde. Ahora precisa que es al
  importar, tanto en el lote como en el historial.
- **Recuento de commits:** revisada la sección 3c1/3c2. La tabla «Commits de
  código» tiene 11 filas y es correcta (11 de código + 2 documentales = 13); no
  se cambia nada. N-5 señala una redacción confusa en `PERF-V1.md`, un informe
  histórico que no se toca por encargo.

## Lo que no se arregla

- **LRU en el aviso:** requeriría un campo de uso en `Thumb`/`ToastStack`
  (`src/toast/model.rs`, `src/toast.rs`), fuera de los archivos asignados. Se
  documenta el comportamiento real.
- **Contrato de `inspect_png`:** aceptar zlib dañado con contenedor íntegro es
  el contrato deliberado de la ronda (evita decodificar al importar); M-1 solo
  pedía precisar el texto. Volver a validar zlib supondría decodificar otra vez.
- **N-1 y N-2:** son notas de diseño de pin y overlay, no forman parte de esta
  tanda.

## Verificación

- `rustfmt --edition 2024 --check` de los cinco archivos Rust: OK.
- `cargo check --locked --tests`: exit 0, sin avisos.
- `cargo test --locked`: **1098 passed, 0 failed, 13 ignored** (1111 ejecutadas).
  Las 13 ignoradas siguen siendo las 3 sondas opt-in y los 10 benchmarks.
- Sin commits ni push.