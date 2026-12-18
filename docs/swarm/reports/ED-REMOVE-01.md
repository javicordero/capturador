# ED-REMOVE-01 — Retirada de editor, OCR y autoguardado (main.rs)

## Resumen (≤8 líneas)
- Retirados de `src/main.rs`: `mod editor`, `mod editor_runtime`, `mod ocr`, `mod ocr_worker` y `mod autosave`, con sus `cfg`/`allow`; también el hook `CAPTURADOR_SHOT=editor` y su mención en el mensaje de error.
- Borrados por mí: `src/editor.rs` y `src/editor_runtime.rs`. `src/ocr.rs` y `src/ocr_worker.rs` ya no existen (los retiró su worker); `src/autosave.rs` sigue en disco y no es mío.
- `combine` y `edit_engine` se conservan: no son exclusivos del editor.
- `naming` **no** queda huérfano: lo usan `ui.rs`, `settings.rs`, `settings_view.rs`, `preferences.rs` y `save_flow.rs`.
- `cargo check --locked --tests`: 3 errores, todos en `src/ui.rs`; ningún error en `main.rs` ni en otros archivos.
- Sin release/instalador; sin registro ni preferencias reales.

## Cambios en src/main.rs
- Fuera `#[cfg(windows)] mod editor;` y `mod editor_runtime;`.
- Fuera `#[cfg(all(windows, feature = "ocr"))] mod ocr;` y `#[cfg(windows)] mod ocr_worker;`.
- Fuera `#[cfg(windows)] mod autosave;`.
- Fuera `"editor" => rune::run(editor::spec())`; el mensaje de `CAPTURADOR_SHOT` ya no menciona `editor`.
- main.rs no tenía hooks ni pruebas de OCR/autosave más allá de los `mod`.

## Módulos conservados y por qué
- `combine`: lo usan `view.rs`, `panel_view.rs` y `ui.rs` (`CombineLayout`, `combine_from_paths`).
- `edit_engine`: lo usan `combine.rs`, `ui.rs` (`MemoryLimits`) y las pruebas de `ocr.rs` (hoy ya borrado; si nadie más lo usa, su dueño decide).

## Huérfanos reportados (no borrados)
- `src/autosave.rs`: su dueño debe retirarlo.
- `combine`/`edit_engine`: no son huérfanos hoy (referencias vivas arriba).

## Contrato para otros workers (referencias vivas a retirar)
- Editor: `crate::editor::{Editor, Tool, spec, EDITOR_SIZE, save_rendered_png}`, métodos públicos de `Editor`; `crate::editor_runtime::{app, app_with, load_from_path, export, fit_window, window_options, portable_window_options, windows_options, EDITOR_MIN_SIZE, MAX_INPUT_PNG_BYTES}`.
- `ui.rs`: campo `State.editor`, `open_editor_for_last`, `open_editor_path`, propagación de tema, ventana `"editor"`, entradas de opciones/diagnóstico y prueba con `EDITOR_SIZE` (`:4349`/`:4350`); `combine_batch` necesita destino nuevo o retirada.
- `view.rs:206` y `panel_view.rs:942`: `State::open_editor_for_last`. `gallery.rs:866`: acción «Abrir en el editor (Enter)».
- `tray_runtime.rs`: `TrayRequest::OpenLastCapture` y comentarios del editor. `history_runtime.rs`: `UsageKind::Editor`, hoy sin llamadores.
- OCR: `ui.rs` aún referencia `crate::ocr`/`crate::ocr_worker` (`OcrJobHandle`, `OcrLanguage`, `run_ocr_cancellable`, `ui_message`); con features por defecto parecen bajo `cfg`. `Cargo.toml` conserva la feature `ocr` (no es mío).
- Autosave: `ui.rs` usa `crate::autosave::Destination` y campos/métodos `autosave`, `has_autosave`, `autosave_status`, `autosave_notice`, `activate_autosave`, `rebuild_autosave`, `open_autosave_picker`, `clear_autosave_destination`; `view.rs` usa acciones/estado de autosave; quedan claves i18n `action.autosave_*`/`message.autosave_*` y preferencias `autosave_folder`/`autosave_template`.

## Estado de compilación
`cargo check --locked --tests` (2026-12-09, tras retirar autosave):
- `E0432` `ui.rs:2` unresolved imports `crate::autosave`, `crate::editor`, `crate::editor_runtime`.
- `E0433` `ui.rs:4349` y `:4350` cannot find `editor` (`EDITOR_SIZE`).

Los 3 errores están en `src/ui.rs` (archivo ajeno, pendiente de su worker). No se ejecutó `--features ocr`; la verificación final la hace el hub. No se tocaron errores ajenos.
