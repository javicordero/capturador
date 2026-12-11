# SV-01 — `src/save_flow.rs`: flujo puro de «Guardar como» y «guardar todas»

Estado: **completado**, sin bloqueos. Solo se creó `src/save_flow.rs` (y este
informe). No se editó ningún otro `.rs`, ni `Cargo.toml`, ni `main.rs`.

## Resumen (10 líneas)

1. Nuevo módulo `save_flow` con petición/respuesta independientes de la GUI:
   `SaveRequest`, `SaveTarget`, `SaveReport`.
2. E/S inyectable por el trait `SaveFs` (`encode`, `exists`, `write_new`,
   `check_dir`); `DiskFs` es la implementación real y las pruebas usan un
   sistema de archivos en memoria.
3. Nunca sobrescribe: sufijo ` (2)`, ` (3)`… antes de la extensión, insensible
   a mayúsculas y reservando también nombres ya usados en la misma ejecución.
4. Nombres con `naming::filename_with_name` si hay `Template` validada; si no,
   el nombre del archivo de origen; `.png` se añade sin reemplazar extensiones.
5. Errores por archivo se reportan y no abortan el resto; orden determinista
   (índices deduplicados y ascendentes).
6. Cancelar solo detiene lo pendiente: no borra, no toca el lote (entrada
   inmutable) ni el portapapeles (el trait no tiene acceso).
7. Rutas relativas, carpetas inexistentes o sin permiso y nombres inválidos se
   reportan con motivo visible.
8. 23 pruebas propias trasladadas a `SaveReport`; bytes verificados con mock y
   un caso real en `%TEMP%\opencode` con `DiskFs`.
9. Verificado con `rustc --test` sobre copia en Temp: 37/37 (23 de `save_flow`
   + 15 de la copia de `naming`), 0 fallos.
10. Contrato para `ui.rs`/`settings.rs` abajo; quedan 3 decisiones menores para
    el hub (carpeta Clipboard, sufijo distinto de `batch` legacy, cancelación
    solo entre capturas).

## API pública exacta

```rust
pub const MAX_SUFFIX_ATTEMPTS: u32 = 10_000;
pub const SKIP_CANCELED: &str = "Cancelado por el usuario";
pub const FILE_TARGET_FOR_ALL: &str = "«Guardar todas» necesita una carpeta de destino, no un único archivo";

pub enum SaveRequest { Single { index: usize }, All { indexes: Vec<usize> } }
pub enum SaveTarget { File(PathBuf), Folder(PathBuf) }

pub struct SaveItem {
    pub id: u64,
    pub source: PathBuf,
    pub created_unix: u64,
    pub dimensions: (u32, u32),
}

pub struct SaveOptions<'a> {
    pub template: Option<&'a naming::Template>,
    pub cancel: Option<&'a CancelToken>,
}

pub struct CancelToken { /* Cell<bool> */ }
impl CancelToken {
    pub fn new() -> Self;
    pub fn cancel(&self);
    pub fn is_canceled(&self) -> bool;
}

pub enum WriteError { Occupied, Failed(String) }

pub trait SaveFs {
    fn encode(&mut self, source: &Path) -> Result<Vec<u8>, String>;
    fn exists(&self, path: &Path) -> bool;
    fn write_new(&mut self, path: &Path, bytes: &[u8]) -> Result<(), WriteError>;
    fn check_dir(&self, dir: &Path) -> Result<(), String>;
}

pub struct SkipNote { pub index: usize, pub reason: String }

pub struct SaveReport {
    pub saved: Vec<(u64, PathBuf)>,
    pub failed: Vec<(u64, String)>,
    pub skipped: Vec<SkipNote>,
    pub canceled: bool,
}
impl SaveReport {
    pub fn attempted(&self) -> usize;
    pub fn is_complete(&self) -> bool;
    pub fn summary(&self) -> String;
}

pub struct DiskFs;
impl SaveFs for DiskFs { /* … */ }

pub fn run(
    request: &SaveRequest,
    items: &[SaveItem],
    target: &SaveTarget,
    options: &SaveOptions<'_>,
    fs: &mut dyn SaveFs,
) -> SaveReport;
```

Notas de tipo:

- `SaveReport::skipped` es `Vec<SkipNote>` (no un contador): la UI puede decir
  cuántos y cuáles. `attempted()` = `saved.len() + failed.len()`.
- `is_complete()` exige `failed` vacío, `skipped` vacío y `canceled == false`;
  un lote vacío es «completo» (no había nada que hacer).
- `summary()` produce texto determinista en español:
  `"N guardadas, M con error, K sin guardar."` o
  `"Guardado cancelado: N guardadas, M con error, K sin guardar."`.

## Invariantes (implementados y probados)

1. **No sobrescritura.** Primer sufijo ` (2)` antes de la última extensión
   (`foto.jpg.png` → `foto (2).jpg.png`… en este caso `foto.jpg (2).png`).
   Comprobación insensible a mayúsculas (`CAPTURA.PNG` ocupa `captura.png`).
   Los nombres elegidos en la misma ejecución se reservan en memoria, así que
   dos capturas con el mismo nombre base nunca se pisan aunque el mock no
   materialice disco entre escrituras.
2. **Cancelar no altera nada.** El token se consulta antes de cada captura y
   también antes de validar el destino; el módulo no recibe el lote mutable, no
   conoce el portapapeles y no tiene ninguna operación de borrado. Lo ya escrito
   sigue listado en `saved`.
3. **Fallo por archivo no aborta.** `saved`/`failed` conservan el orden de
   proceso; una captura ilegible o un permiso denegado no impide guardar el
   resto.
4. **Determinismo.** Índices fuera de rango → `skipped` con motivo; duplicados
   se colapsan; se procesa ascendente (orden visible del lote).
5. **Destino inválido.** `check_dir` falla → una entrada en `failed` por cada
   captura pedida con el mismo motivo, sin escribir nada. `All` + `File` se
   rechaza con `FILE_TARGET_FOR_ALL`.
6. **Bytes exactos.** `encode` devuelve los bytes de origen y se escriben tal
   cual; la prueba de mock compara byte a byte y `DiskFs` usa `create_new` +
   `flush` + `sync_all` (sin decodificar PNG).

## Integración (sin modificar `batch.rs` ni `naming.rs`)

Registro que debe hacer el hub en `main.rs` (no lo hice por restricción):

```rust
#[cfg(any(windows, test))]
mod save_flow;
```

(El módulo usa `crate::naming`, que hoy es `#[cfg(windows)]`; en un host no
Windows solo compilaría con el registro `#[cfg(windows)]`.)

No hay API que falte en `batch`/`naming`: el único adaptador es construir
`SaveItem` desde `batch::Capture` en `ui.rs` (3 líneas):

```rust
let item = save_flow::SaveItem {
    id: capture.id,
    source: capture.path.clone(),
    created_unix: capture.created
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs(),
    dimensions: capture.dimensions,
};
```

Posiciones: `items` debe ir en el mismo orden que `batch.entries()`, porque
`SaveRequest::{Single,All}` usa índices, no ids. Para «Guardar como» de la
captura seleccionada basta `entries().position(|c| c.id == id)`. Para la
selección múltiple, los índices de las capturas seleccionadas.

`naming::Template::parse` se llama una vez (Ajustes) y el `Template` resultante
se pasa en `SaveOptions.template`; este módulo no revalida la plantilla.

## Contrato para `ui.rs` / `settings.rs`

Estados visibles recomendados:

| Estado | Qué muestra | Acciones |
|---|---|---|
| `Idle` | Botones «Guardar como…» y «Guardar todas…» habilitados | abrir diálogo |
| `Saving` | Diálogo cerrado; botones deshabilitados; «Cancelar» visible | `CancelToken::cancel()` |
| `Done(report)` | `report.summary()` + lista de `failed` (id/ruta y motivo) | cerrar |

- `run` es **síncrono** y hace E/S de disco: el hub decide dónde llamarlo. No
  crea hilos (restricción de la tarea); si se llama desde el hilo de UI, un lote
  grande puede congelar la ventana. Recomendación: llamarlo desde el mismo
  punto donde hoy se ejecutan `batch::save_many`/`Destination::save` o en el
  worker de E/S existente.
- Errores visibles: no mostrar solo el resumen. Si `failed` no está vacío, la
  UI debe listar cada `(id, motivo)` (el motivo ya incluye la ruta de destino
  cuando aplica). Si `canceled`, mostrar «Guardado cancelado» y **no** decir
  que se guardó todo; `saved.len()` sigue siendo real.
- Nunca borrar el lote, cambiar la selección, escribir el portapapeles ni
  lanzar guardado automático como efecto del resultado. `save_flow` no muta
  estado; el hub debe mantener esa propiedad en `ui.rs`.
- `settings.rs`: única entrada nueva es la plantilla ya existente
  (`preferences.autosave_template`); este módulo no añade ajustes ni campos
  persistentes. Si la plantilla guardada no valida, `Template::parse` ya falla
  en Ajustes y no se llega a `run`.
- Botón «Guardar como» con captura no seleccionada: no llamar a `run`; validar
  en UI. Un índice fuera de rango no rompe nada (sale en `skipped`), pero no es
  un mensaje útil para el usuario.

## Pruebas (23 en `save_flow`)

Mock `MockFs`: directorios, archivos, errores de escritura, error de carpeta y
cancelación automática tras N escrituras. `DiskFs` solo se usa en una prueba
con directorio temporal `%TEMP%\opencode\capturador-save-flow-*`.

1. `single_file_writes_the_exact_bytes_and_reports_the_path`
2. `single_file_adds_png_without_replacing_the_extension`
3. `single_into_folder_uses_the_validated_template`
4. `template_can_use_the_source_base_name`
5. `single_into_folder_without_template_keeps_the_source_name`
6. `all_saves_in_batch_order_and_collapses_repeated_indexes`
7. `a_simple_collision_uses_the_parenthesis_two_suffix`
8. `multiple_collisions_skip_every_used_suffix`
9. `collisions_inside_one_batch_are_reserved_without_touching_disk`
10. `collisions_are_case_insensitive_like_windows`
11. `the_suffix_goes_before_the_final_extension`
12. `a_missing_source_fails_only_that_capture`
13. `a_write_error_is_reported_and_the_rest_continues`
14. `cancel_before_start_writes_nothing_and_validates_nothing`
15. `cancel_mid_batch_leaves_state_intact_and_keeps_saved_files`
16. `an_empty_request_does_nothing_and_is_complete`
17. `an_invalid_name_fails_only_that_capture`
18. `a_missing_folder_is_reported_for_every_requested_capture`
19. `a_folder_without_permission_is_reported`
20. `all_with_a_file_target_is_rejected_without_writing`
21. `indexes_outside_the_batch_are_skipped_with_a_reason`
22. `the_report_summary_is_deterministic_for_partial_and_canceled_runs`
23. `disk_fs_writes_real_bytes_and_never_overwrites`

La prueba 15 compara `items` antes/después (clon) y comprueba que los archivos
ya escritos siguen en el mock y que los pendientes no se escribieron: cancelar
no deshace nada.

## Verificación real

`cargo test --lib save_flow` **no es posible todavía**: el proyecto es solo
binario y el hub aún no registró el módulo. Verificación usada, sobre copia:

```
cd C:\Users\Usuario\AppData\Local\Temp\opencode\save_flow_check
& "$env:USERPROFILE\.cargo\bin\rustc.exe" --edition 2024 --test lib.rs -o save_flow_tests.exe
.\save_flow_tests.exe --test-threads=1
```

Salida: `test result: ok. 37 passed; 0 failed; 0 ignored` — 23 de
`save_flow` y 15 de la copia de `naming` (el original de `naming.rs` sin tocar;
en la copia se sustituyó solo el módulo Win32 de hora local por el respaldo UTC
para compilar sin `windows-sys`).

No verificado aquí: compilación dentro del binario del proyecto (`cargo check`),
porque requiere que el hub registre `mod save_flow;`. El módulo no usa `unsafe`,
no añade dependencias y solo importa `crate::naming` y `std`.

## Decisiones pendientes para el hub

1. **Carpeta del almacén temporal.** `autosave` rechaza guardar dentro de
   `%LOCALAPPDATA%\Capturador\Clipboard`; `save_flow` no lo comprueba (no estaba
   en el encargo). Decidir si «guardar todas» debe rechazarla también.
2. **Sufijo distinto del legado.** `batch::save_one` empieza en ` (1)`; este
   flujo empieza en ` (2)` por requisito. Si el hub mantiene ambos caminos, los
   nombres ante colisión diferirán; no mezclar los dos para el mismo destino.
3. **Granularidad de cancelación.** Se cancela entre capturas, no dentro de la
   escritura de un archivo (evita archivos a medias). Un PNG grande puede tardar
   en cancelarse.
4. **Hilo de ejecución.** `run` bloquea mientras copia; el hub debe elegir el
   contexto (UI actual o worker de E/S) y reflejar `Saving`/`Cancelar`.