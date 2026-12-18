# CAP-1 + CAP-2 — retirada de «Estado del inicio» y «Cerrar ajustes»

## Archivos tocados
- `src/settings_view.rs` (vista viva), `src/settings.rs`, `src/settings_texts.rs`, `src/ui.rs`.
- Informe nuevo: este archivo. No se tocó `docs/swarm-status.md`, `docs/capturas/**`,
  Impr Pant, tema ni CAP-3.

## CAP-1 — fila «Estado del inicio»
- Vista viva: eliminada la fila `inicio-estado` de `general_cards`
  (`settings.general.startup_state`, `IconRef::Info`, `static_`).
- Catálogo: eliminada la entrada `settings.general.startup_state` y su clave en
  `INVENTORY`. La prueba de inventario (tamaño/orden/sin huérfanas) sigue verde.
- `RuntimeStatus.startup_status` eliminado con sus únicos consumidores:
  productor en `ui.rs::runtime_status` (match sobre `startup::status()`) y
  `scene_general` en `settings.rs`.
- **Conservado**: lectura real del registro (`startup::status()`), el booleano
  `startup_enabled`, la acción `SetStartup`, su toggle `inicio-sesion` y su
  lectura. `icons::INFO` y `IconRef::Info` se mantienen (más usos).
- Legado: eliminada la `Row` `inicio-estado` de `Settings::rows()`; el resto del
  modelo legado no se toca.

## CAP-2 — fila/botón «Cerrar ajustes»
- Eliminada `footer_rows()` (fila `cerrar`, `IconRef::Close`,
  literales «Cerrar ajustes»/«Close settings», botón «Cerrar»/`SettingsAction::Close`).
  `Model` mantiene `footer` pero siempre vacío: el pintado solo recorre filas, así
  que no hay contenedor, borde, hueco ni separador.
- **Conservado**: `SettingsAction::Close` y el cierre por Escape / petición del
  host (`settings.rs`, `ui.rs`), sin cambios.
- `IconRef::Close` eliminado del enum, de `ALL` (28→27) y de `svg()` al quedar sin
  usos; `icons::CLOSE` se mantiene porque lo usa el panel (`panel_view.rs`).

## Pruebas (actualizadas, ninguna eliminada)
- `settings_view::every_section_keeps_the_rows_it_had`: General sin
  `inicio-estado`; el pie se exige vacío.
- `every_existing_settings_action_has_a_row`: cubre todas las clases salvo
  `ActionClass::Close` y afirma explícitamente que ninguna fila emite Close.
- `labels_hints_and_details...`: inline = solo `quitar-destino`;
  `expected_inline` = Archivos `["quitar-destino"]`, resto vacío.
- `inline_rows_are_the_only_ones_without_a_catalog_key`: solo `quitar-destino`.
- `model_reflects_preferences_and_runtime_status`: sin `startup_status` ni la
  comprobación de `inicio-estado`.
- `settings::spec_mounts_the_declarative_view...`: ahora exige que
  `ajustes-archivos-cerrar` **no** exista.
- Sin claves de catálogo huérfanas y sin paradas muertas: la navegación se
  deriva de `Model::flat()/len()`, que ya no incluye esas filas.

## Verificación ejecutada (2026-12-09)
- `cargo test --locked`: **661 passed, 0 failed, 3 ignored**.
- `cargo test --locked --features ocr`: **698 passed, 0 failed, 4 ignored**.
- `cargo check --locked` y `--locked --features ocr`: **0 errores**.
- `cargo check` no añade avisos `unused`/`never used` en los archivos tocados.

## Riesgos / pendiente
- `docs/capturas/**` puede conservar capturas antiguas con ambas filas: no se
  regeneró por estar fuera de alcance; queda para CAP-03/DOCS si molesta.
- `Model::footer` queda siempre vacío (documentado). Si se prefiere, una
  limpieza posterior puede borrar el campo y sus métodos, con más churn de pruebas.
- No se probó interacción real: solo suite y `check`.
