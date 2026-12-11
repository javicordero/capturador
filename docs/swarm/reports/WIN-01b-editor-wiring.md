# WIN-01b — Cableado del editor en ui.rs

## Cambios por archivo
- **src/ui.rs:3486-3500** — la ventana del editor (`WindowSpec::from_app("editor", editor_app)`) gana `.on_created(|window| ...)` que llama a `editor_runtime::fit_window(&window)` (que a su vez usa `platform::fit_client_size` con `editor::EDITOR_SIZE`); un fallo se informa con `eprintln!("editor: no se pudo ajustar el área de cliente: ...")`, igual que panel/galería/aviso. No se duplica lógica ni se tocan las opciones de la ventana.
- **src/ui.rs:3603-3608** — `no_own_window_is_transparent` incluye `("editor", editor_runtime::portable_window_options(), editor_runtime::windows_options())`: opaca y sin `undecorated_shadow`.
- **src/ui.rs:3631-3634** — la misma prueba fija `min_size == Some(editor_runtime::EDITOR_MIN_SIZE)`.
- **src/ui.rs:3669-3676** — `own_windows_measure_the_expected_client_at_175_percent` añade el cliente del editor: 952×622 pt @175 % = **1666×1089 px**.
- No se editó `editor.rs` ni `editor_runtime.rs` en esta continuación (el helper `fit_window` ya existía).

## Pruebas
- `cargo test --locked`: **731 passed, 0 failed, 3 ignored** (734 en total).
- Filtros concretos: `ui::tests::no_own_window_is_transparent` **ok** y `ui::tests::own_windows_measure_the_expected_client_at_175_percent` **ok**.
- `--features ocr` no se ejecutó: no se tocó código bajo `cfg(feature = "ocr")`.
- No probado en vivo (ventana real, DPI nativo ni cambio de escala); pendiente manual del usuario.

## Pendiente
- Validación visual/manual; sin release ni instalador.
