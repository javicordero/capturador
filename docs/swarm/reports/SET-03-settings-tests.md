# SET-03 · pruebas de `src/settings.rs` sin comparar punteros de función

## Qué cambió (solo `#[cfg(test)] mod tests`)

En `spec_mounts_the_declarative_view_with_the_same_state_and_scenes` se retiraron
las dos aserciones con `unpredictable_function_pointer_comparisons`:

- `spec.init == Settings::default as fn() -> Settings` → se **llama** a
  `(spec.init)()` y se verifica el estado real (tema oscuro, idioma ES, apartado
  General, sin aviso, sin pendiente, plantilla por defecto).
- `spec.view == crate::settings_view::view as fn(...)` → se **monta**
  `spec.view` en `Runtime` headless (tamaño de la spec) y se exige lo que solo
  pinta la vista declarativa, no la de respaldo: con idioma EN y
  `Section::Archivos`, la barra lateral dibuja `"Files"` del catálogo y **no**
  el literal `"Archivos"`; existe la fila de pie `row_key(Archivos, "cerrar")`
  (solo la añade `settings_view::footer_rows`); y existen `nav_key`, `pane_key`
  y todas las filas de `SettingsView::model` del apartado.

Se conservan título, tamaño, `min_size`, `on_key` y las claves compartidas
(`row_key`/`pane_key`/`nav_key`). Las escenas ya no se comprueban solo por
nombre: la lista debe ser exactamente la esperada y **cada función se ejecuta**,
su modelo declarativo no queda vacío y se pinta con `spec.view` exigiendo barra
lateral y primera fila del apartado. Sin cambios en producción (el `AppSpec`
sigue montando `crate::settings_view::view`; literal verificado).

## Cobertura y huecos

- Las 19 `ActionClass` y "una fila por apartado" ya las cubre
  `settings_view::tests::every_existing_settings_action_has_a_row` (pasa con el
  filtro `settings`); no se duplica, se referencia en un comentario.
- No vacuidad probada: apuntando temporalmente `spec.view` a la vista de
  respaldo, la prueba falla en la aserción EN (línea 3897, `Files`); revertido.
- No se cubre la *identidad* de la función de vista más allá de su comportamiento
  observable: otra vista que pintara lo mismo pasaría.
- Avisos ajenos: `unused variable` de `panel_view.rs:1304` (otro worker) y
  `clear_notice` never used (`settings.rs:757`, producción preexistente).

## Comandos y resultados (ruta completa a cargo.exe, PATH sin cargo)

- `cargo.exe test --locked settings` → 3 verdes consecutivos (70 passed,
  0 failed, 530 filtered). Un primer intento falló al enlazar (`LNK1104`: no
  puede abrir el .exe del test, bloqueo transitorio de Windows); las 5
  siguientes verdes.
- `cargo.exe test --locked` → **597 passed, 0 failed, 3 ignored**.
- `unpredictable_function_pointer_comparisons`: 0 apariciones en el log
  completo; sin avisos nuevos en `src/settings.rs`.

Archivos: `src/settings.rs` editado (solo pruebas); este informe.
