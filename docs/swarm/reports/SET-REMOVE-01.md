# SET-REMOVE-01 — Editor, OCR y autoguardado fuera de Ajustes; control de Impr Pant

Fecha: 2026-12-09. Escritor único de `src/settings.rs`, `src/settings_view.rs`,
`src/settings_texts.rs` y `src/i18n.rs`. No se editaron otros archivos de código.
No se escribió el registro real ni preferencias del usuario.

## Retiradas (archivo:línea al editar)

### Editor de capturas
- `src/i18n.rs`: retirada la clave `action.edit_last` («Editar última» / «Edit last») una vez que `view.rs` y `panel_view.rs` dejaron de usarla.
- `src/settings_texts.rs`: el detalle de `settings.captures.format` ya no menciona «Editar».
- No había filas ni ajustes del editor en Ajustes (verificado con búsqueda): no hubo recuentos que cambiar por esto.

### OCR
- `src/settings.rs`: retirada la fila `ocr` de Privacidad.
- `src/settings_view.rs`: retirada la fila OCR de la tarjeta de Privacidad y el token neutro «OCR» de las pruebas.
- `src/settings_texts.rs`: retiradas `settings.privacy.ocr` y `settings.privacy.ocr_missing_language`; el detalle de Privacidad ya no menciona OCR.
- `src/i18n.rs`: retiradas las claves OCR huérfanas (`action.ocr`, `action.ocr_busy`, `action.copy_ocr`, `panel.ocr.title`, `panel.ocr.clear`, `message.ocr_*`) y sus aserciones de prueba.

### Autoguardado
- `src/settings.rs`: retiradas las acciones `SetAutosaveDestination`, `ChooseAutosaveFolder`, `SetAutosaveEnabled` y `SetAutosaveTemplate`; los campos `autosave_destination`/`autosave_notice` de `RuntimeStatus`; el borrador `template_edit` y sus métodos; el selector de carpeta y sus métodos; las filas de autoguardado, plantilla, vista previa y aviso; y `template_preview`.
- `src/settings_view.rs`: retiradas las clases de acción de autoguardado, el selector de carpeta del estado y su overlay, la tarjeta de autoguardado y el campo de plantilla.
- `src/settings_texts.rs`: retiradas las claves `settings.files.autosave`, `autosave_off`, `choose_folder`, `apply_template`, `template`, `template_preview`, `last_notice`, `picker_*` y `settings.notice.template_invalid`.
- `src/i18n.rs`: retiradas `action.autosave_choose`, `action.autosave_disable` y `message.autosave_*` cuando quedaron huérfanas.

## Control de Impr Pant (PS-REG-01)

- `src/settings.rs`: nuevo `PrintScreenConfirm { Disable, Restore }` y estado `printscreen_confirm` con `printscreen_confirm()` / `cancel_printscreen_confirm()`. La primera pulsación de `UseCapturadorForPrintScreen` o `RevertPrintScreen` solo arma el diálogo y no emite; la segunda emite la acción al anfitrión (`ui.rs`), que es quien escribe el registro. Cancelar o cambiar de apartado lo desarma.
- `src/settings_view.rs`: al armarse se añaden `impr-pant-confirmar` (texto del diálogo), `impr-pant-si` (confirmar) e `impr-pant-cancelar` (`RowAction::CancelPrintScreen`). El botón de la fila `impr-pant` solo aparece activo cuando el anfitrión informa que el ajuste lo requiere; con `printscreen_can_revert` ofrece «Restaurar ajuste anterior».
- `src/settings_texts.rs`: `settings.printscreen.confirm_disable`, `confirm_restore` y `confirm_cancel` en ES/EN.

## Pruebas

- `settings_texts`: guardián `retired_editor_ocr_and_autosave_texts_do_not_come_back` (falla si editor, OCR o autoguardado reaparecen en clave, etiqueta, pista o detalle).
- `i18n`: guardián equivalente sobre `LABELS`.
- `settings`: guardián de filas retiradas y `printscreen_change_needs_confirmation_before_emitting`.
- `settings_view`: `printscreen_confirmation_is_armed_then_confirmed_and_restore_needs_previous` (diálogo solo al armar, paridad ES/EN, reversión solo con valor previo).

## Verificación en el repo

- `cargo check --locked --tests`: mis cuatro archivos compilan sin errores ni
  avisos propios. El árbol completo queda bloqueado de forma intermitente por
  errores ajenos en `panel_view.rs`/`view.rs` (`combine_batch` no existe en
  `ui::State`), que no se editan.
- `cargo test --locked settings_view`: última ejecución con el árbol compilando:
  **56 pruebas, 54 pasadas, 2 falladas**. Las dos fallas eran mías y están
  corregidas: una prueba seguía buscando las filas retiradas `plantilla` y
  `vista-previa-plantilla`, y otra buscaba un botón deshabilitado que queda
  fuera del área visible. No se pudo repetir después porque el árbol volvió a
  romperse por archivos ajenos.
- `cargo test --locked settings` y `cargo test --locked`: no ejecutables con el
  árbol actualmente roto.

## Límites

- No se probó contra el registro real: la escritura y la reversión las ejecuta `ui.rs` con el contrato de `printscreen.rs`.
- ¿Surte efecto sin cerrar sesión? Sigue sin verificarse (PS-REG-01).
