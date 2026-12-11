# TRAY-CLEAN-01 · Restos de la retirada del editor

Fecha: 2026-12-09 · Proyecto: capturador (Rust 2024, Windows)

## Alcance

Único escritor de `src/panel_view.rs` y `src/tray_runtime.rs`. No se tocó
ningún otro archivo.

## Tarea 1 · `src/panel_view.rs`

- Comprobado con `findstr` que `ScrollSpec` solo aparecía en la línea 39
  (`use rune::{...}`); ninguna otra mención en el archivo.
- Retirado del import: queda
  `use rune::{Cx, El, Icon, PointerButton, TextStyle, col, el, icon, row, text};`.
- Nada más cambiado. Los chips de combinar siguen llamando a `s.combine_batch(...)`.

## Tarea 2 · `src/tray_runtime.rs`

Comprobado que `LABEL_OPEN_LAST`, `ID_OPEN_LAST`, `TrayRequest::OpenLastCapture`
y `open_editor_for_last` no se referenciaban fuera de este archivo. Retirado de
forma coherente:

- Documentación del módulo: `OpenLastCapture` fuera de la lista de variantes
  (línea ~12) y línea del ejemplo `TrayRequest::OpenLastCapture => ... open_editor_for_last()`
  eliminada (línea ~64).
- `LABEL_OPEN_LAST` (línea ~109) y `ID_OPEN_LAST` (línea ~130), con sus doc comments.
- Viñeta de documentación de `TrayRequest` (línea ~175), doc de la variante y
  variante `OpenLastCapture` (líneas ~189-190).
- Documentación de `menu_for` (ya no menciona «Última captura») y el ítem de
  menú `TrayItem::action(ID_OPEN_LAST, LABEL_OPEN_LAST).enabled(...)` (línea ~280).
- Mapeo `ID_OPEN_LAST => Some(TrayRequest::OpenLastCapture)` en
  `request_for_event` (línea ~319).
- Pruebas: `full_menu_orders_actions_and_separators` (8 ítems, ids sin
  `ID_OPEN_LAST`, separadores en índices 3 y 6, «Salir» en 7),
  `full_menu_reflects_session_state` (renombrada desde
  `full_menu_reflects_session_and_capture_state`; se quitó la aserción de
  habilitado de la última captura),
  `full_menu_labels_and_ids_are_distinct_and_win32_safe` (ids únicos 7 → 6),
  `picks_map_to_requests` y `picks_map_to_legacy_commands`.

Se conservó `TrayCommand` heredado (`OpenPanel`, `Quit`) y el resto del menú
intacto.

## Verificación (en orden, una compilación a la vez)

### 1. `cargo check --locked --tests` → OK

- 0 errores. Terminó en `Finished dev profile ... in 2.45s`.
- 40 avisos, todos `dead_code` (`never used`) preexistentes de otros módulos
  (clipboard, edit_engine, gallery, history*, panel_frame, panel_theme,
  pin_runtime, printscreen, screenshots, settings, toast, ui y elementos
  públicos no usados de tray_runtime). Ningún `unused import`: el aviso de
  `ScrollSpec` desapareció y no se añadió ningún aviso nuevo.

### 2. `cargo test --locked` → FAILED (4 pruebas, todas ajenas a mis archivos)

`test result: FAILED. 750 passed; 4 failed; 3 ignored; 0 measured; 0 filtered out`

Las pruebas de `tray_runtime` pasan tras actualizar las que fijaban el menú
antiguo. Fallan:

1. `settings::tests::printscreen_rows_track_runtime_status_without_touching_preferences`
   - `src/settings.rs:3175` · `assertion \`left == right\` failed`
   - left: `[UseAlternateCaptureShortcut]`
   - right: `[UseCapturadorForPrintScreen, RevertPrintScreen, UseAlternateCaptureShortcut]`
2. `settings_view::tests::switching_language_retranslates_every_section_without_reopening`
   - `src/settings_view.rs:3325` · `falta la fila plantilla`
3. `settings_view::tests::switches_announce_checked_and_disabled_buttons_keep_role_and_label`
   - `src/settings_view.rs:4969` · `botón Borrar en el árbol accesible`
4. `toast::tests::one_three_and_many_cards_render_only_the_preview_without_controls`
   - `src/toast.rs:1418` · `falta la tarjeta 1 (n=6, dark=true)`

No se tocaron: están fuera de mis dos archivos.

### 3. `cargo build --locked` → BLOQUEADO por un proceso en ejecución

La compilación llega al final (solo emite avisos preexistentes); falla al
sustituir el binario:

```text
error: failed to remove file `C:\Users\Usuario\Desktop\capturador\target\debug\capturador.exe`
Caused by:
  Acceso denegado. (os error 5)
```

Causa: el proceso `capturador` PID 5208 (iniciado 2026-12-09 11:15:34) se está
ejecutando desde ese mismo `target\debug\capturador.exe`. Se esperó 45 s
acotados (`Wait-Process`) y se reintentó una vez: el proceso sigue vivo y el
error se repite sin avanzar. Conforme a las reglas no se mató ningún proceso.
Para completar este paso hay que cerrar esa instancia de capturador y volver a
lanzar `cargo build --locked`.

## Resumen

- Tarea 1 y Tarea 2 aplicadas y acotadas a los dos archivos asignados.
- `cargo check --locked --tests`: 0 errores, 0 avisos nuevos.
- `cargo test --locked`: 750 passed / 4 failed / 3 ignored; fallos ajenos
  listados arriba.
- `cargo build --locked`: bloqueado por la instancia en ejecución del propio
  binario (PID 5208); no se mató el proceso.
