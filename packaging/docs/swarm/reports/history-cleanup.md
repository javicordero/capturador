# History / autosave / limpieza (Fase 4 backend)

## Estado

Completado dentro de mi propiedad de archivos: `src/history.rs`, `src/history_runtime.rs`,
`src/autosave.rs`. También se escribió este informe. No se editaron `ui.rs`, `view.rs`,
`capture.rs`, `capture_modes.rs`, `main.rs` ni `Cargo.toml`.

La base ya existía en el árbol (formato de historial versionado, verificación PNG/CRC-32,
recuperación no destructiva, limpieza en dos fases con leases, `HistoryService` y
`Destination`). Mi trabajo cierra los huecos de la vista para la UI y refuerza las pruebas
de corrupción parcial, Unicode, colisiones y destino de autoguardado.

## API pública resultante (firmas exactas)

### `src/history_runtime.rs` (nuevo en esta tarea)

```rust
pub struct HistoryItem {
    pub entry: HistoryEntry,
    pub png_path: PathBuf, // images/<id>.png dentro de la raíz
}
impl HistoryItem {
    pub fn id(&self) -> u64;
    pub fn created_unix_ms(&self) -> u64;
    pub fn dimensions(&self) -> (u32, u32);
    pub fn bytes(&self) -> u64;
    pub fn origin_name(&self) -> &str;
    pub fn png_path(&self) -> &Path;
}

pub struct HistoryView {
    pub items: Vec<HistoryItem>, // intactas, más reciente primero
    pub issues: Vec<ScanIssue>,   // dañadas/ausentes/desconocidas, sin descartar el resto
}
impl HistoryView {
    pub fn is_empty(&self) -> bool;
    pub fn len(&self) -> usize;
    pub fn has_damage(&self) -> bool;
    pub fn total_bytes(&self) -> u64;
    pub fn ids(&self) -> Vec<u64>;
    pub fn find(&self, id: u64) -> Option<&HistoryItem>;
    pub fn newest(&self) -> Option<&HistoryItem>;
}

impl HistoryService {
    pub fn view(&self) -> Result<HistoryView, HistoryRuntimeError>;
    pub fn item(&self, id: u64) -> Result<Option<HistoryItem>, HistoryRuntimeError>;
}
```

`view()` usa `History::scan()`: una entrada corrupta o ausente va a `issues` (con su
`ScanIssueKind`) y las demás siguen listándose. Solo falla un problema estructural de la
raíz. `item(id)` devuelve `Ok(None)` para id inexistente o copia/sidecar que no verifica
(`NotFound`/`Corrupt`); propaga seguridad de raíz, versión no soportada o E/S. Ambos
ordenan por `(created_unix_ms, id)` descendente: fecha y, a igualdad, id mayor.

### `src/autosave.rs` (añadido)

```rust
impl Destination {
    pub fn template(&self) -> &str;
}
```

### Ya existente y reutilizado sin duplicar

`History` (`open`, `list`, `scan`, `recover`, `read_png`, `read_metadata`, `import_png`,
`preview_delete`, `plan_cleanup`, `execute_cleanup`, `lease`, `png_path`), `CleanupPolicy`
(`default()` no selecciona nada), `ConfirmExplicitDeletion::explicit()`, y en
`HistoryService`: `list`, `list_newest_first`, `scan`, `png_path`, `read_png`, `read_entry`,
`repair`, `import_png`, `import_batch`, `import_batch_report`, `lease`, `lease_many`,
`preview_delete`, `preview_cleanup`, `execute_cleanup`.

## Cómo lo usa la UI (sin editar `ui.rs` desde aquí)

- Listar/seleccionar: `let vista = servicio.view()?;` → `vista.items` (metadatos, id, ruta,
  fecha, dimensiones, bytes) y `vista.issues` para el aviso de daño.
- Recuperar una entrada: `servicio.item(id)?` o `servicio.read_png(id)?` (bytes) /
  `servicio.png_path(id)?` (ruta). Para usar la ruta después, adquirir antes
  `servicio.lease(id, UsageKind::Editor | Pin | Transfer | Export | Clipboard | Batch)`.
- Limpieza: `preview_delete(&ids)` o `preview_cleanup(RetentionPolicy::...)` y, solo con
  confirmación del usuario, `execute_cleanup(preview, ConfirmExplicitDeletion::explicit())`.
- Autoguardado: `Destination::new(&carpeta_absoluta_existente, plantilla)` y
  `destination.save(&capture)`. No está cableado en la app: no se activa por defecto.

## Retención y recuperación

- **Recuperación:** al abrir, `History::open` reconstruye índice/sidecars derivados de PNGs
  intactos (`repair()` explícito en el servicio). No borra, mueve ni cuarentena nada; lo
  irrecuperable queda en `RecoveryReport::unrecovered` y en `HistoryView::issues`.
- **Retención:** por defecto no hay borrado automático ni temporizador. `RetentionPolicy`
  (`disabled`/`conservative`) no selecciona nada; si se activa, siempre protege al menos la
  copia más reciente (`MIN_KEEP_LATEST = 1`) y todos los ids con lease. La vista previa es
  obligatoria y de un solo uso; la ejecución exige confirmación explícita.
- **Alcance de borrado:** solo `images/<id>.png` + `metadata/<id>.meta` verificados de esta
  raíz. Nunca originales importados, exportaciones, `Capturador/Clipboard`, temporales,
  archivos desconocidos, sidecars huérfanos ni otras raíces. No sigue symlinks/junctions
  (se rechazan), revalida checksum/bytes/raíz/leases justo antes de `remove_file` y si el
  sistema bloquea el archivo, falla y lo deja.

## Pruebas reales

- Añadidas en `history_runtime.rs`: `view_keeps_intact_entries_when_one_entry_is_corrupt`,
  `item_returns_intact_entry_path_and_tolerates_missing_or_corrupt_entries`,
  `unicode_origin_names_roundtrip_through_view` (más `HistoryView`/`HistoryItem` en la
  aserción `Send`).
- Añadidas en `history.rs`:
  `partial_corruption_reports_only_the_damaged_entry_and_keeps_the_rest_listed`,
  `unicode_origin_file_name_roundtrips_through_the_sidecar`.
- Añadidas en `autosave.rs`: `unicode_names_are_suffixed_on_collision_without_overwriting`,
  `templates_cannot_escape_the_directory_or_use_reserved_names`,
  `destination_must_be_an_absolute_existing_directory`.
- Todas usan directorios temporales propios bajo `%TEMP%\opencode` y los eliminan al final.

Verificación:

```text
cargo check --locked            -> OK (solo warnings ajenos existentes)
rustfmt --check (mis 3 archivos) -> OK
Banco aislado (archivos reales por #[path], image 0.25.10 png):
  %TEMP%\opencode\history-cleanup-check  cargo test --offline -> 42 passed; 0 failed
```

El banco compila `autosave.rs`, `batch.rs`, `history.rs`, `history_runtime.rs` y `naming.rs`
reales del repo.

## Bloqueos y riesgos

1. **`cargo test --locked` del repo no compila ahora mismo** por errores en archivos ajenos
   y en curso: `capture.rs:2536` (`#[cfg(test)]`) inicializa `OverlayState` sin el campo
   `buffer` (`error[E0063]`) y `ui.rs` referencia `SHORTCUTS`/`Registration` en transición
   (`E0425`/`E0614`). No toqué ninguno de esos archivos (propiedad de otros workers).
   `cargo check --locked` sí pasa. Hay que reintentar la suite cuando terminen.
2. `view()` verifica cada PNG (decodifica y calcula CRC), así que es seguro pero no gratuito
   con historiales grandes; para miniaturas rápidas la UI puede usar `png_path` de cada
   `HistoryItem` con la galería.
3. Los leases solo coordinan llamadores de este proceso; la app debe pedirlos para editor,
   fijadas, transferencias, exportaciones y portapapeles. Sin lease, la última barrera son
   las revalidaciones de `History` y los bloqueos del sistema operativo.
4. Sin deduplicación por checksum: importar dos veces el mismo PNG crea dos copias (decisión
   de producto no tomada aquí).
