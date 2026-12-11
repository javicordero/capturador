# SAVE-SUFFIX-01 — Unificación del sufijo de colisión (REV-04)

**Resumen (≤12 líneas)**

- Decisión: una sola convención, ` (1)`, ` (2)`, ... La numeración vive en
  `batch::collision_name` (ruta de producción) y `save_flow::with_suffix`
  delega en ella.
- Evidencia: el guardado real (`ui.rs` → `batch::save_one`/`save_many`), el
  autoguardado y `docs/pruebas.md` (M-03) usan `(1)`; `save_flow` y
  `hotkeys::plan_batch` usaban `(2)` y no tienen consumidor.
- `save_flow` no se integra en producción: la integración real está en
  `ui.rs`, no editable aquí → contrato exacto abajo. No se retiró porque
  `mod save_flow` vive en `main.rs:78` (fuera de alcance); se documenta por
  qué se conserva.
- Pruebas: `cargo test --locked batch` 30 ok; `cargo test --locked
  save_flow` 24 ok; `cargo test --locked` 772 ok, 2 fallos ajenos de
  `settings_view`, 3 ignoradas.
- Pendiente ajeno: `hotkeys.rs` sigue numerando desde `(2)` y su doc cita a
  `save_flow`; no se editó.

## Decisión y evidencia

La convención canónica es la que ya usa la producción: `nombre.png`,
`nombre (1).png`, `nombre (2).png`...

- **Ruta real.** `src/ui.rs` (función `save_paths`) guarda con
  `batch::save_one`/`batch::save_many`, y `src/autosave.rs` (función
  `Destination::save`) también usa `batch::save_one`. `save_flow::run` no
  tiene ninguna llamada de producción (`rg save_flow src` solo devuelve su
  propio archivo y `main.rs`).
- **Convención visible documentada.** `docs/pruebas.md:438,446` exige que la
  colisión genere ` (1).png`. Las pruebas de `autosave`
  (`copies_within_chosen_directory_without_overwrite`,
  `unicode_names_are_suffixed_on_collision_without_overwriting`,
  `name_variable_uses_the_source_stem_and_matches_preview`) esperan ` (1)`.
- **Los módulos que usaban `(2)` están muertos.** `save_flow` no se llama
  desde producción y `hotkeys::plan_batch` tampoco. Cambiar a `(2)` habría
  cambiado el comportamiento visible del panel y del autoguardado, y habría
  exigido tocar `docs/pruebas.md` y pruebas de otro módulo.
- **Dirección de la dependencia.** La regla compartida se coloca en `batch`
  (producción, ya usa `OsStr` y conserva nombres no Unicode) y `save_flow` la
  importa. Al revés, producción dependería de un módulo sin integración.

## Cambios (archivo:línea)

- `src/batch.rs:326-338`: nuevo `pub(crate) fn collision_name(&OsStr,
  u32) -> OsString`; `attempt == 0` conserva el nombre y el resto inserta
  ` (n).png` antes de la extensión final.
- `src/batch.rs:354`: `save_one` construye cada candidato con
  `collision_name(name, n)` en lugar de duplicar el formateo; la semántica de
  `create_new`, `sync_all` y los mensajes no cambia.
- `src/save_flow.rs:452-458`: `with_suffix` delega en
  `crate::batch::collision_name` (misma numeración, extensión conservada).
- `src/save_flow.rs:15-19,40-52`: invariante 1 actualizado (` (1)` primero) y
  nota de por qué el módulo se conserva sin integración.
- Pruebas actualizadas a `(1)`: `src/save_flow.rs:879`
  (`a_simple_collision_uses_the_parenthesis_one_suffix`), `:919`
  (`multiple_collisions_skip_every_used_suffix`, ahora base + `(1)` + `(2)`
  → `(3)`), `:946` (`collisions_inside_one_batch...`), `:977`
  (`collisions_are_case_insensitive_like_windows`), `:996`
  (`the_suffix_goes_before_the_final_extension`), `:1371`
  (`disk_fs_writes_real_bytes_and_never_overwrites`).
- Pruebas nuevas: `src/save_flow.rs:910`
  (`suffix_numbering_starts_at_one_and_keeps_the_final_extension`) y
  `src/batch.rs:666`
  (`first_collision_suffix_is_one_and_the_original_is_never_overwritten`:
  `(1)`, luego `(2)`, con el original y el primero intactos).

## Contrato exacto para `ui.rs` (integración de `save_flow`)

No se editó `ui.rs`. La integración completa son estos pasos:

1. En `save()` (hoy `ui.rs:2487`), sustituir `let paths =
   self.batch.paths();` por los elementos del motor:

   ```rust
   let items: Vec<save_flow::SaveItem> = self
       .batch
       .entries()
       .map(|capture| save_flow::SaveItem {
           id: capture.id,
           source: capture.path.clone(),
           created_unix: capture
               .created
               .duration_since(std::time::UNIX_EPOCH)
               .unwrap_or_default()
               .as_secs(),
           dimensions: capture.dimensions,
       })
       .collect();
   ```

   y pasar `items` a `save_paths` (misma firma con `Vec<save_flow::SaveItem>`
   en lugar de `Vec<PathBuf>`). `suggested_name` no cambia.
2. En `save_paths` (hoy `ui.rs:2525`), `single` sigue siendo
   `items.len() == 1` (misma regla que `save_dialog_is_file`).
3. Dentro del hilo `capturador-save` (hoy `ui.rs:2550-2557`), reemplazar el
   bloque `batch::save_one`/`save_many` por:

   ```rust
   let request = if single {
       save_flow::SaveRequest::Single { index: 0 }
   } else {
       save_flow::SaveRequest::All {
           indexes: (0..items.len()).collect(),
       }
   };
   let target = if single {
       save_flow::SaveTarget::File(target.clone())
   } else {
       save_flow::SaveTarget::Folder(target.clone())
   };
   // plantilla None: el guardado actual no renombra; usa el nombre del
   // diálogo (una) o el de cada origen (lote).
   let options = save_flow::SaveOptions { template: None, cancel: None };
   let report = save_flow::run(&request, &items, &target, &options,
       &mut save_flow::DiskFs);
   ```

4. Mapear `report` a los textos actuales, sin cambiarlos:
   - una captura guardada: `Ok(format!("Guardada: {}", report.saved[0].1.display()))`;
   - lote completo: `Ok(format!("Guardados {} PNG en {}", report.saved.len(), target.display()))`;
   - fallo total: `Err(report.failed[0].1.clone())`;
   - parcial: `Err(format!("Guardado parcial: {}/{} PNG en {}. {}",
     report.saved.len(), items.len(), target.display(), report.failed[0].1))`.
   El `busy`/`message` y el resto de `save_paths` no cambian.
5. Alternativa de retirada (si se prefiere borrar): quitar `mod save_flow;`
   de `main.rs:78` y borrar `src/save_flow.rs`; `collision_name` ya vive en
   `batch`, así que no se pierde la convención. Si se conserva, la razón está
   documentada en la cabecera de `save_flow.rs`.

## Fuera de alcance detectado (para el coordinador)

- `src/hotkeys.rs:700-706`: su documentación dice que el primer sufijo es
  `(2)` «como en `save_flow::with_suffix`», y `unique_png_path` sigue
  empezando en `(2)` (pruebas en `:1141-1164,1222-1223`). Ahora la
  afirmación es falsa y, si `plan_batch` se activa, planificará nombres
  distintos de los que escribe `save_one`. No se editó: no es un archivo de
  esta tarea.
- `docs/swarm-status.md` y `docs/plan.md` publican recuentos de pruebas
  anteriores a las tareas en curso.

## Pruebas ejecutadas

| Mando | Resultado |
|---|---|
| `cargo test --locked batch` | 30 passed, 0 failed |
| `cargo test --locked save_flow` | 24 passed, 0 failed |
| `cargo test --locked` | 772 passed, 2 failed, 3 ignored |

Los 2 fallos de la suite completa son de `settings_view`
(`printscreen_note_is_exactly_one_line_with_a_documented_priority` y
`printscreen_section_is_one_row_with_the_four_short_states_and_one_button`),
un módulo ajeno en edición concurrente; no usan `batch`, `save_flow` ni el
codificador PNG.

Todas usan directorios temporales bajo `%TEMP%\opencode`: no se tocó el
registro, preferencias ni carpetas reales del usuario. El árbol es compartido y
otros encargos añadieron pruebas fuera de mis archivos entre la línea base y la
última ejecución; los recuentos absolutos incluyen esos cambios, pero las
suites filtradas de `batch` y `save_flow` son mías y están verdes.

## Adopción del codificador PNG de CAP-PNG-01

- `src/batch.rs:192`: `Store::record` usa
  `crate::capture::encode_capture_png(&mut writer, rgba, width, height)` en
  lugar de `PngEncoder::new(...).write_image(..., Rgba8)`. Se conservan la
  validación de dimensiones de `record`, el `flush()`, el `sync_all()`, el
  `drop(writer)` y el borrado del PNG parcial si algo falla (la escritura
  sigue siendo atómica: `create_new` + borrado del parcial).
- `src/batch.rs:584` `record_png_decodes_pixel_identical`: 2×2 opaco
  decodifica exactamente el RGBA de entrada.
- `src/batch.rs:601`
  `record_keeps_rgba_when_translucent_and_drops_the_opaque_alpha`: alfa 0 y
  128 ⇒ `ColorType::Rgba8` con los valores exactos; todos opacos ⇒
  `ColorType::Rgb8` y al decodificar vuelve el mismo RGBA (alfa 255), es decir,
  no se escribe el alfa opaco innecesario.
- No se editó `capture.rs`. Su comentario en `encode_capture_png` («batch.rs
  still calls PngEncoder::new») queda desactualizado; lo actualiza su dueño.
- Verificación: `cargo test --locked batch` 30/30 y `cargo test --locked
  save_flow` 24/24; sin cambios en la decisión de sufijos.
