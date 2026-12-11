# W2 — Historial: importar/adoptar y búsqueda/restauración

Fecha: 2026-12-08
Alcance: solo `src/batch.rs` y `src/history_runtime.rs` (más este informe).
No se modificaron `main.rs`, `Cargo.toml`, `ui.rs`, `view.rs`, `settings.rs`,
`history.rs` ni ningún otro módulo. Sin dependencias, red ni GUI nuevas.

## Estado

Implementado y probado en aislamiento. Las pruebas de ambos módulos pasan
(10/10 en `batch::`, 10/10 en `history_runtime::`, ver más abajo).

`cargo check --locked` del proyecto **no puede completarse ahora mismo** por
errores de compilación en archivos ajenos a este trabajo, presumiblemente en
edición por otros agentes del swarm:

- `src/editor.rs` (`FONT_LINE_HEIGHT` no encontrado, match no exhaustivo)
- `src/edit_engine.rs` (`blend_pixel` con `u32` donde se espera `i32`, enum
  `EditOperation` con variantes nuevas no cubiertas en `editor.rs`)
- `src/ui.rs` (`RuntimeStatus` sin `hotkey_status`)

Ninguno de esos errores apunta a `batch.rs` ni a `history_runtime.rs`; cuando
el árbol compiló parcialmente, `cargo check` no emitió diagnósticos en estos
dos archivos. Para no tocar archivos ajenos, la verificación de mis módulos se
hizo con un crate temporal aislado (fuera del repo) que incluye
`batch.rs`, `history.rs` y `history_runtime.rs` mediante `#[path]`, con
`image 0.25.10` offline y `rustfmt --edition 2024` limpio.

Comandos intentados en el repo:

- `cargo check --locked` → falla solo por los archivos citados.
- `cargo test --locked batch::` / `cargo test --locked history_runtime::` →
  no llegan a compilar el binario de pruebas por esos mismos errores.
- Repetir cuando los agentes de editor/ui terminen; no requiere cambios en
  estos módulos.

## API exacta

### `src/batch.rs`

```rust
#[derive(Clone)] // añadido para poder reutilizar una Capture en tests/UI; no cambia campos
pub struct Capture {
    pub id: u64,
    pub created: SystemTime,
    pub dimensions: (u32, u32),
    pub path: PathBuf,
}

impl Batch {
    /// Incorpora una captura existente sin tocar su archivo ni sus metadatos.
    /// `append` tiene la misma semántica que `complete`. Devuelve `false` sin
    /// modificar el lote si ya hay una entrada con ese id.
    pub fn adopt(&mut self, capture: Capture, append: bool) -> bool;
}

impl Store {
    /// Copia bytes PNG verificables a un PNG nuevo del store.
    /// `Err(String)` si no es un PNG válido o si la escritura falla.
    pub fn import_png(&mut self, bytes: &[u8]) -> Result<Capture, String>;
}
```

### `src/history_runtime.rs`

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HistoryFilter {
    pub min_width: Option<u32>,
    pub min_height: Option<u32>,
    pub since_unix_ms: Option<u64>,
    pub until_unix_ms: Option<u64>,
    pub min_bytes: Option<u64>,
}

impl HistoryFilter {
    pub fn is_active(&self) -> bool;
    pub fn matches(&self, entry: &HistoryEntry) -> bool; // incluye `None` = sin límite
    pub fn with_min_width(self, u32) -> Self;
    pub fn with_min_height(self, u32) -> Self;
    pub fn with_since_unix_ms(self, u64) -> Self;
    pub fn with_until_unix_ms(self, u64) -> Self;
    pub fn with_min_bytes(self, u64) -> Self;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoredCapture {
    pub entry: HistoryEntry,
    pub png_path: PathBuf,
    pub bytes: Vec<u8>,
}

impl RestoredCapture {
    pub fn id(&self) -> u64;
    pub fn dimensions(&self) -> (u32, u32);
    pub fn origin_name(&self) -> &str;
    pub fn png_path(&self) -> &Path;
}

#[derive(Debug, Default)]
pub struct RestoreReport {
    pub restored: Vec<RestoredCapture>,
    pub failed: Vec<RestoreFailure>,
}

impl RestoreReport {
    pub fn is_complete(&self) -> bool;
    pub fn total(&self) -> usize;
    pub fn ids(&self) -> Vec<u64>;
}

#[derive(Debug)]
pub struct RestoreFailure {
    pub id: u64,
    pub index: usize, // posición en la lista pedida (0-based)
    pub error: HistoryError,
}

impl HistoryService {
    pub fn search(
        &self,
        query: &str,
        filter: &HistoryFilter,
    ) -> Result<Vec<HistoryEntry>, HistoryRuntimeError>;

    /// Todo o nada; conserva el orden exacto de `ids` (admite duplicados).
    pub fn restore_bytes(
        &self,
        ids: &[u64],
    ) -> Result<Vec<RestoredCapture>, HistoryRuntimeError>;

    /// Tolerante: restaura los válidos en orden y separa los fallos.
    pub fn restore_report(&self, ids: &[u64]) -> RestoreReport;
}

pub enum HistoryRuntimeError {
    // ...
    RestoreFailed { id: u64, index: usize, error: HistoryError },
}
```

`RestoreFailed` implementa `Display` y `Error::source()` como el resto de
variantes.

## Semántica

### `Store::import_png(bytes)`

- Valida firma PNG + decodificación (`image::load_from_memory_with_format`) y
  dimensiones no nulas **antes** de escribir. Un fallo no deja archivos.
- Escribe los bytes **verbatim** (sin re-codificar) en
  `Captura-<grupo>-<id:04>.png` dentro del directorio del `Store`, con
  `create_new` + `sync_all`. Nunca sobrescribe: si el nombre está ocupado por
  archivo, directorio, dispositivo o entrada bloqueada se prueba el siguiente
  id (`id + 1`, …), reutilizando `error_is_occupied`. El `serial` del store se
  actualiza al id aceptado.
- No lee, mueve, renombra, reescribe ni borra ningún archivo de origen. Si se
  usa para incorporar una copia del historial (`images/<id>.png`), **el
  destino de historial queda intacto: solo se copia**.
- Devuelve una `Capture` nueva: id del lote (no el id de historial),
  `created = now`, `dimensions` reales decodificadas y `path` de la copia.
- En un fallo de escritura solo borra el archivo parcial creado por esa
  llamada.

### `Batch::adopt(capture, append)`

- Coloca la captura **al final**, que es el orden visible que gobierna
  `paths()` / `selected_paths()` / archivos y rutas.
- Conserva `id`, `created`, `dimensions` y `path` intactos: no renumera, no
  copia, no re-encodea y no modifica el archivo.
- `append == false && !session` vacía el lote antes de insertar (idéntico a
  `complete`); dentro de sesión se acumula. `last()` sigue siendo la captura
  de id mayor (la más recientemente adquirida), no la última adoptada.
- Si ya existe una entrada con el mismo id devuelve `false` y no toca nada
  (evita duplicar ids estables). En caso contrario `true`.

### `HistoryService::search(query, filter)`

- Una única llamada `History::scan()` (lee y verifica índice, sidecars, PNG y
  CRC-32 una vez); el filtrado y el orden son puramente en memoria, sin E/S
  por entrada ni lectura por resultado.
- Entradas dañadas/ausentes/desconocidas se omiten (como en `view()`); no
  hacen fallar la búsqueda. Solo se propaga un error estructural de la raíz.
- `query` se recorta y se pasa a minúsculas. Vacía = todo. Si no:
  - `origin_name` contiene la consulta (case-insensitive);
  - el id coincide exactamente cuando la consulta es solo dígitos (evita que
    “3” case con “13” o con “3x2”);
  - dimensiones exactas en forma `anchoxalto`, `ancho×alto` o `ancho alto`
    (p. ej. `1920x1080`, `1920×1080`, `1920 1080`).
- `filter` es AND de todos los campos activos; límites inclusivos:
  `width >= min_width`, `height >= min_height`,
  `since <= created <= until`, `bytes >= min_bytes`.
- Orden final `(created_unix_ms, id)` descendente, idéntico a `view()` /
  `list_newest_first()`.

### `restore_bytes` / `restore_report`

- Para cada id: `read_metadata` + `read_png`, ambas con verificación completa
  (estructura PNG, longitud, dimensiones y CRC-32 del sidecar). Devuelve
  `entry` verificado, `png_path` derivado (`images/<id>.png`, sin E/S) y
  `bytes` verificados.
- `restore_bytes` conserva el orden exacto de `ids` (duplicados incluidos) y
  es todo o nada: al primer id inválido devuelve
  `RestoreFailed { id, index, error }` sin resultados parciales.
- `restore_report` intenta todos, conserva el orden relativo de los
  restaurados y reporta cada fallo con su índice.
- Restaurar solo **lee**: no mueve, reescribe, renombra ni borra nada, no
  repara automáticamente y no crea/libera leases ni cambia la política de
  limpieza. Si la UI quiere protección frente a una limpieza concurrente en
  el proceso, debe adquirir `lease_many(ids, UsageKind::Transfer|Batch)` y
  mantener los leases vivos mientras dura la operación.
- No es una instantánea atómica entre sidecar y PNG (dos lecturas
  verificadas); cualquier cambio entre ambas se detecta como error de la
  segunda verificación, nunca se entrega sin verificar.

## Pruebas

`batch::` (10/10 ok):

- `import_png_copies_bytes_verbatim_and_keeps_the_source_intact` — importa
  bytes de un PNG existente del store: contenido idéntico, ruta distinta, id
  siguiente, original intacto, segundo import con otro id; rechaza bytes no
  PNG sin dejar residuos.
- `import_png_never_overwrites_an_occupied_store_name` — nombre esperado
  ocupado por archivo y por directorio: se salta id, ambos quedan intactos y
  el PNG nuevo decodifica con los píxeles esperados.
- `adopt_preserves_capture_metadata_and_visible_order` — conserva
  id/fecha/dimensiones/ruta, orden visible, rechazo de id duplicado,
  semántica append/sesión y `last()`.
- Las 7 pruebas previas de selección, reemplazo/sesión, roundtrip PNG,
  guardado sin sobrescritura, extensión `.png`, nombres ocupados y reporte
  parcial siguen pasando.

`history_runtime::` (10/10 ok):

- `search_matches_origin_name_id_and_dimensions_newest_first` — texto
  case-insensitive, `3X2`/`4×3`, id exacto, consulta vacía y orden reciente
  primero.
- `search_combines_dimension_date_and_size_filters` — ancho, alto, bytes,
  fechas, combinación AND con consulta y rango imposible (vacío, sin error);
  expectativas calculadas con los metadatos reales para no depender del reloj.
- `search_skips_partially_corrupt_entries_without_failing_the_rest` —
  sidecar corrupto: se omite sin fallar, el resto se lista ordenado, la vista
  sigue marcando daño y el archivo corrupto no se toca.
- `restore_returns_verified_bytes_in_the_requested_order` — orden solicitado,
  bytes idénticos a disco, ruta derivada, duplicados en su posición y copias
  intactas después.
- `restore_reports_unknown_or_corrupt_ids_without_deleting_anything` — id
  inexistente devuelve `RestoreFailed` con índice; la variante tolerante
  restaura el resto; PNG corrupto falla sin borrar nada.
- `cleanup_ignores_foreign_files_and_leased_entries` — con lease activo y
  archivos ajenos en la raíz y en `images/`, `preview_delete`/`execute_cleanup`
  solo borran la copia no protegida; lease y archivos ajenos permanecen.
- Las 4 pruebas previas (`Send`, vista parcial, `item`, Unicode) siguen
  pasando.

Verificación ejecutada (crate aislado, `--offline`):

```text
cargo test batch::            -> 10 passed; 0 failed
cargo test history_runtime::  -> 10 passed; 0 failed
rustfmt --edition 2024 --check -> limpio en ambos archivos
```

## Notas para `ui.rs` / `view.rs`

1. Restaurar al lote:

   ```rust
   let leases = service.lease_many(&ids, UsageKind::Transfer)?; // opcional
   let restored = service.restore_bytes(&ids)?;                  // orden pedido
   for item in &restored {
       let capture = store.import_png(&item.bytes)?; // copia; no toca historial
       batch.adopt(capture, append);                 // conserva id/fecha del lote
   }
   ```

   La UI decide `append` (p. ej. `false` para “reemplazar lote”, `true` para
   “añadir a sesión”). Si un id falla y se quiere continuar, usar
   `restore_report` y mostrar `failed` (id + `error.to_string()`).
2. `search` devuelve `HistoryEntry` sin ruta; si la vista necesita mostrar o
   arrastrar la copia, combinar con `png_path(id)` (sin E/S) o con
   `view().find(id)`. No hay que llamar `item()` por resultado.
3. Para filtros de fecha en UI usar `created_unix_ms` (ms Unix) y recordar
   que `since`/`until` son inclusivos; `HistoryFilter::default()` no filtra.
4. Tras restaurar, el `origin_name` que verá el historial si se re-importa la
   copia del lote es `Captura-<grupo>-NNNN.png`, no el nombre original de
   historial: `Store::import_png` no conserva el nombre de origen. Si se
   quiere conservar ese nombre, habría que ampliar la API del store (fuera de
   este alcance).
5. La restauración no borra ni repara historial y no cambia leases; cualquier
   limpieza sigue siendo explícita y en dos fases.
