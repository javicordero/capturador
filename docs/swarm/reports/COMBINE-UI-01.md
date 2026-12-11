# COMBINE-UI-01 — Reimplementar combine_batch sin editor

## Resumen (≤8 líneas)
- Reimplementado `State::combine_batch(layout)` en `src/ui.rs` sin dependencias de editor ni de runtime de editor: combina en el hilo de UI, codifica el PNG en memoria, lo guarda en el almacén del lote y lo adopta como una captura más.
- `src/combine.rs` y `crate::edit_engine::MemoryLimits` se conservan; no se retiró la función «fijar y combinar».
- Añadidas dos claves i18n: `message.combine_failed` y `message.combined` (ES/EN, sin palabras retiradas).
- Añadidas 3 pruebas en `src/ui.rs` (vertical, horizontal y una sola captura).
- `cargo check --locked --tests`: 0 errores (los 6 E0599 de `combine_batch` desaparecen).
- `cargo test --locked ui::tests`: **57 passed, 0 failed** (700 filtradas).
- `cargo test --locked i18n::tests` (verificación extra del catálogo): **13 passed, 0 failed**.
- Solo se escribieron `src/ui.rs`, `src/i18n.rs` y este informe; sin release, instalador, registro ni preferencias reales.

## API
```rust
impl State {
    pub fn combine_batch(&mut self, layout: crate::combine::CombineLayout)
}
```
Comportamiento:
1. Guarda: si `self.busy`, no hace nada. Rutas = selección del panel (`panel_selected_ids` → `batch.selected_paths`) o lote entero (`batch.paths`). Con menos de 2 rutas no combina y deja un aviso breve en `self.message`.
2. `crate::combine::combine_from_paths(&paths, layout, &MemoryLimits::default())` → `image::RgbaImage`; en `Err` el texto ya listo en español se muestra con `message.combine_failed`.
3. Codifica en memoria con `crate::capture::encode_capture_png(&mut bytes, image.as_raw(), image.width(), image.height())`; el error también va a `self.message`.
4. Bloquea `self.store` (`Arc<Mutex<Option<Store>>>`), crea `Store::new()` si está vacío e `import_png(&bytes)`.
5. `self.batch.adopt(capture, true)`, luego `sync_hud()` y `sync_gallery()`, y mensaje de éxito `message.combined` con `count` = número de capturas combinadas.
6. Síncrono, sin hilos: `MemoryLimits` acota el trabajo antes de reservar píxeles.

## i18n
Entre `message.clipboard_preparing` y `message.copy_failed` (orden de bytes del catálogo):
- `message.combine_failed`: ES «No se pudo combinar: {error}» / EN «Could not combine: {error}».
- `message.combined`: ES «{count} capturas combinadas en una sola.» / EN «{count} captures combined into one.».

Ninguno menciona editor, OCR ni autoguardado; la prueba `retired_editor_ocr_and_autosave_strings_do_not_come_back` pasa.

## Pruebas (cifras reales)
En `src/ui.rs`, módulo `tests`, con un `Store` temporal real (`Store::new()`; directorio único borrado por un guard `Drop`, también si falla una aserción):
- `combine_batch_vertical_stacks_the_batch_into_one_capture`: dos PNG 2×1 opacos → lote de 3 capturas, la nueva mide **2×2**; mensaje «2 capturas combinadas».
- `combine_batch_horizontal_joins_the_batch_into_one_capture`: dos PNG 2×1 → lote de 3, la nueva mide **4×1**.
- `combine_batch_with_one_capture_leaves_the_batch_unchanged`: una captura → mismo `count` (1) y mismas rutas; aviso de que hacen falta 2.

## Verificación
- `cargo check --locked --tests` → `EXIT=0`, 0 errores; 41 avisos preexistentes del árbol (incluido el de `ScrollSpec` en `panel_view.rs`, de otro worker), ninguno bloqueante.
- `cargo test --locked ui::tests` → `57 passed; 0 failed; 0 ignored; 700 filtered out` (antes 54; +3 nuevas).
- `cargo test --locked i18n::tests` → `13 passed; 0 failed; 744 filtered out`.
- No se ejecutó la suite completa.

## Pendientes
- `panel_view.rs` y `view.rs` (de otro worker) ya pueden llamar a `combine_batch`; su compilación/verificación final corresponde al hub.
- `Store::new()` es el único constructor público del almacén: las pruebas crean un subdirectorio único bajo el almacén del producto y lo eliminan al terminar. No se modifica ningún dato existente del usuario.
