# PREF-REMOVE-01 — Retirada de editor, OCR y autoguardado en preferencias y atajos

Fecha: 2026-12-09. Propietario único de `src/preferences.rs`, `src/hotkeys.rs`
y `src/autosave.rs` (borrado). No se editó ningún otro archivo.

## Campos retirados

- **Autoguardado** (único con presencia real): `Preferences::autosave_template`
  y `Preferences::autosave_folder`, retirados del struct, de `Default`, de
  `merge_known` (escritura) y de `extract_known` (lectura/validación).
  `src/autosave.rs` se eliminó.
- **Editor**: ninguno. `preferences.rs` y `hotkeys.rs` no tenían campos,
  claves ni atajos exclusivos del editor (búsqueda sin coincidencias).
- **OCR**: ninguno. El OCR usaba `Language` (idioma de la interfaz), que
  sigue vivo; no había claves `ocr_*` ni atajos de OCR en estos módulos.
- **`hotkeys.rs`**: ningún atajo o acción de editor, OCR o autoguardado.
  Intactos `capture`, `capture_append`, `session_toggle`, `save_batch` y la
  reserva de `Ctrl+S` local.

## Estrategia de migración

- `KNOWN_ROOT_KEYS` conserva `autosave_template` y `autosave_folder` (igual
  que `start_on_login`): al recuperar un corrupto no se señalan como ajenas.
- La constante única pasó a `RETIRED_ROOT_KEYS = ["start_on_login",
  "autosave_template", "autosave_folder"]`; `merge_known` hace `root.retain`
  sobre ella, así que guardar las elimina del disco.
- Al cargar se ignoran con **cualquier** tipo JSON (número, null, objeto,
  array), sin error ni aviso; el resto del archivo se lee normal.
- `CURRENT_VERSION` **no cambia** (sigue en 1): el mecanismo existente
  (tolerancia a claves desconocidas + retirada al guardar) no exige migración
  de versión, igual que en REMOVE-01.

## Pruebas

- `preferences::retired_autosave_fields_load_without_error_and_are_dropped_on_save`:
  5 JSON antiguos (incl. tipos inválidos) cargan por defecto, se guardan sin
  ambas claves y no se serializan en archivos nuevos.
- `preferences::live_hotkeys_survive_retired_fields`: los 4 atajos vivos
  cargan, sobreviven a la reserialización y conservan sus defectos.
- `preferences::retired_start_on_login_loads_without_error_and_is_dropped_on_save`
  sigue pasando.
- Verificación aislada (harness `rustc --test` fuera del repo, sin tocar el
  árbol): `preferences` 48/48 y `hotkeys` 32/32.
- `cargo test --locked preferences` / `hotkeys`: **no ejecutables con éxito
  todavía**; `cargo check --locked` falla por errores ajenos en curso (abajo).

## Contrato para otros dueños (no editado)

- `src/ui.rs`: sigue usando `crate::autosave` y `autosave_template`/
  `autosave_folder` (`rebuild_autosave`, `activate_autosave`,
  `open_autosave_picker`, acciones de Ajustes y pruebas).
- `src/settings_view.rs`: depende de `autosave_destination`,
  `autosave_notice`, `template_edit/draft`, `folder_picker` y acciones
  `SetAutosave*/ChooseAutosaveFolder`.
- `src/settings.rs`: ya no expone `template_edit/draft`; la vista aún los pide.
- `src/view.rs` (vista legacy): `open_autosave_picker` /
  `clear_autosave_destination`.
- `src/naming.rs` (L164) y `src/history.rs` (L34): solo comentarios de doc.
- `src/i18n.rs` y `src/settings_texts.rs`: textos del autoguardado.
- `src/folder_picker.rs`: tras la retirada solo lo usa el selector de destino
  de autoguardado en `settings_view`; queda candidato a retirar.
- **Retención/limpieza**: el autoguardado no aplicaba retención; la limpieza
  del historial es siempre vista previa + confirmación explícita
  (`HistoryService`), nunca automática tras guardar. No hay nada que
  reconectar.

## Pendiente

Compilar el árbol y ejecutar `cargo test --locked preferences`,
`hotkeys` y la suite completa cuando los demás dueños terminen la retirada.
