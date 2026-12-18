# Integración de autoguardado e historial en Ajustes

## Alcance y archivos

- Escrito: `src/settings.rs` (contrato, estado y vista) y este informe.
- Cableado mínimo: `src/ui.rs` (manejador de acciones y sincronización de estado).
- No se tocaron `capture.rs`, `capture_modes.rs`, `history*.rs` ni `autosave.rs`.
- No se abrió ningún diálogo real, no se borró historial real ni se cambió
  ningún ajuste de Windows.

## Variantes exactas de `SettingsAction`

```rust
SetAutosaveDestination(Option<PathBuf>), // Some activa (validado), None desactiva
ChooseAutosaveFolder,                    // abre el selector nativo
SetAutosaveEnabled(bool),                // true sin destino no inventa ruta
RefreshHistory,
PreviewHistoryDelete(Vec<u64>),          // vacío = selección actual del panel
ConfirmHistoryCleanup,
```

`SettingsAction::is_runtime()` distingue estas acciones de las que sí cambian
`preferences.json`. En `dispatch` no tocan la copia de trabajo, no quedan como
`pending` y no pasan por `sync`/`reject`: su resultado llega como
`RuntimeStatus`.

## Estado mostrado en Ajustes

`RuntimeStatus` es un snapshot de solo lectura que envía el anfitrión con
`Settings::set_status`:

- destino de autoguardado y su último aviso;
- número de copias, ids seleccionados, último aviso del historial y si hay
  vista previa pendiente;
- `busy`.

La vista usa ese snapshot en los apartados **Archivos** e **Historial** y
deshabilita (`RowKind::Button { enabled: false }`) las acciones imposibles:

- elegir carpeta mientras `busy`;
- desactivar sin destino o mientras `busy`;
- actualizar mientras `busy`;
- previsualizar sin selección o mientras `busy`;
- confirmar sin vista previa o mientras `busy`.

La selección de copias sigue viviendo en el panel principal; Ajustes solo la
refleja y la reenvía en `PreviewHistoryDelete`.

## Cableado en `ui.rs`

`handle_runtime_settings_action` se ejecuta antes del camino de preferencias y
delega en los métodos que ya existían, sin duplicarlos:

- `SetAutosaveDestination` → `activate_autosave` (usa `autosave::Destination`)
  o `disable_autosave`.
- `ChooseAutosaveFolder` → `choose_autosave_folder` (diálogo `tx.open_folder`).
- `SetAutosaveEnabled` → desactiva o explica que falta destino.
- `RefreshHistory` → `refresh_history` (hilo trabajador + `list_newest_first`).
- `PreviewHistoryDelete(ids)` → fija la selección indicada, si la hay, y llama
  a `preview_history_delete` (`HistoryService::preview_delete`).
- `ConfirmHistoryCleanup` → `confirm_history_cleanup` (`execute_cleanup` con
  `ConfirmExplicitDeletion::explicit()`).

`State::sync_settings_status` empuja el snapshot tras elegir/desactivar
autoguardado, al abrir Ajustes y al terminar (o fallar) refresco, vista previa
y limpieza. Es un estado orientativo: cada acción se revalida en el panel, así
que un snapshot desfasado no abre caminos nuevos de borrado.

## Verificación real

- `cargo check --locked`: OK (solo avisos preexistentes de código muerto).
- `cargo test --locked`: **286 pasan, 0 fallan**.
- Pruebas nuevas:
  - `settings::tests::runtime_status_feeds_file_and_history_rows`
  - `settings::tests::runtime_actions_are_forwarded_without_touching_preferences`
  - `settings::tests::status_is_informational_and_does_not_touch_preferences`
  - `ui::tests::runtime_status_reflects_busy_and_sorted_history_selection`
- `cargo fmt` no se aplicó al proyecto entero porque ya hay diferencias de
  formato previas en archivos de otros workers.

## Pendiente manual (no comprobable aquí)

- Abrir Ajustes con una carpeta real elegida por el diálogo del sistema y ver
  el destino reflejado en Archivos.
- Previsualizar y confirmar un borrado sobre un historial de prueba (nunca el
  del usuario) y comprobar que leases y archivos ajenos no se borran.
- Comprobar a mano que los botones se deshabilitan durante una operación larga
  y que un snapshot desfasado no permite repetirla (el panel la rechaza).
