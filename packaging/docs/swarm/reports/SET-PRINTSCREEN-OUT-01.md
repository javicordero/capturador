# SET-PRINTSCREEN-OUT-01 · Fuera la tarjeta de Impr Pant de Ajustes

Fecha: 2026-12-09. Escritor único de `src/settings.rs`, `src/settings_view.rs`,
`src/settings_texts.rs`, `src/i18n.rs` y `docs/ajustes.md`. No se editaron
`src/ui.rs`, `src/printscreen.rs` ni `AGENTS.md`; tampoco se tocó el registro
real, preferencias del usuario, release ni instalador.

## Decisiones aplicadas

1. La tarjeta «Combinaciones» pasa a «Atajos de teclado» / «Keyboard shortcuts».
2. Se retira la tarjeta suelta de Impr Pant de la sección Capturas (fila
   «Impr Pant», estado corto, botón «Usar Capturador»/«Ya está configurado»/
   «Revertir ajuste de Impr Pant» y su línea informativa), junto con sus textos
   ES/EN y las pruebas que solo la cubrían. El ajuste automático al arrancar se
   mantiene (vive en `ui.rs`/`printscreen.rs`, que no se editan). La reversión
   ya no se ofrece en la app: la guía remite a Configuración de Windows.

## Cambios por archivo

### `src/settings_view.rs`
- Tarjeta `combos` renombrada a «Atajos de teclado» / «Keyboard shortcuts».
- Retirados `capture_cards` y sus ayudantes exclusivos: `printscreen_status_text`,
  `PrintScreenAdvice`, `catalog_detail`, `catalog_hint`, `printscreen_advice`,
  `alternate_line`, `alternate_capture_available`, `printscreen_read_error` y
  `single_line`. También el import de `crate::printscreen` y `PrintScreenPhase`.
- Capturas queda formada solo por `shortcut_cards` (cuatro filas de atajo).
- Se conserva `RowAction::CancelPrintScreen` con su despacho en `activate`/`apply`
  como contrato: ya no lo emite ninguna fila, pero no se borra.
- Pruebas: retiradas las de la tarjeta; recuento de filas de Capturas actualizado a
  `capture`, `capture_append`, `session_toggle`, `save_batch`; la prueba de
  cobertura declara las acciones del anfitrión de forma explícita (ver abajo).
- Pruebas nuevas:
  - `shortcuts_card_is_titled_keyboard_shortcuts` (título ES/EN de la tarjeta).
  - `printscreen_card_is_gone_from_captures_and_never_returns` (falla si vuelve
    la tarjeta, sus filas `impr-pant*` o sus claves de catálogo).
  - `cancel_printscreen_row_action_still_disarms_the_host_dialog` (mantiene
    ejercitado el contrato `CancelPrintScreen`).

### `src/settings.rs`
- `Section::Capturas`: pista y nota al pie actualizadas (ya no gestiona Impr
  Pant; solo atajos de captura, y la nota remite a Configuración de Windows).
- El modelo de respaldo (`rows`) ya no pinta `impr-pant`, `impr-pant-politica`,
  `impr-pant-sesion` ni `impr-pant-atajos`; conserva `modos`, `formato` y
  `exclusion`.
- Se mantienen sin borrar la API interna que consume el anfitrión. Los elementos
  que ya no tienen fila quedan anotados con `#[allow(dead_code)]` y comentario de
  contrato (ver «Contrato conservado»).
- Se mantiene la doble pulsación de `dispatch` para las acciones de Impr Pant y
  el estado `printscreen_confirm`, aunque Ajustes ya no lo pinte.
- Pruebas: retiradas las que solo cubrían filas retiradas; actualizadas las de
  sign-out, política y estado de atajos para no depender de filas. Nueva prueba
  `the_printscreen_card_is_not_painted_in_captures` (modelo declarativo, modelo
  de respaldo y render headless). Se conservan las de la fase, la confirmación y
  el texto de la alternativa.

### `src/settings_texts.rs`
- Retiradas 17 claves de la tarjeta: `settings.captures.printscreen`,
  las nueve `settings.printscreen.*`, `settings.status.not_checked` y las seis
  `settings.status.printscreen_*`.
- `settings.section.captures`: pista y detalle nuevos (atajos de teclado; Impr
  Pant se aplica solo al arrancar y se deshace desde Windows).
- Inventario actualizado (47 entradas), retiradas las aserciones de la tarjeta y
  bajado el mínimo del catálogo de 60 a 45.

### `src/i18n.rs`
- `panel.printscreen.fix_help` ya no promete revertir desde Ajustes: ES «…para
  deshacerlo, usa Configuración de Windows.» / EN «…to undo it, use Windows
  Settings.». Aserción de prueba actualizada.

### `docs/ajustes.md`
- Introducción y tabla de ubicaciones: la reversión de Impr Pant es por
  Configuración de Windows.
- «Usar con Impr Pant» → «Ajuste automático al arrancar»: se aplica una vez por
  ejecución al arrancar; el control manual ya no está en Ajustes; para deshacerlo
  se usa Configuración de Windows → Accesibilidad → Teclado, y se avisa de que
  Capturador vuelve a aplicarlo en el siguiente arranque.
- Retirada la sección «Revertir Impr Pant / Último aviso».
- Se mantiene el aviso de que Windows puede pedir cerrar sesión y volver a entrar,
  sin prometer que la tecla funcione sin esa sesión nueva.

## Contrato conservado (no borrado)

Sigue compilando y disponible para una pasada posterior sobre `ui.rs`:

- `SettingsAction::{UseCapturadorForPrintScreen, RevertPrintScreen, UseAlternateCaptureShortcut}`.
- `RuntimeStatus::{printscreen_status, printscreen_summary, printscreen_needs_fix, printscreen_can_revert, printscreen_notice, alternate_capture}`.
- `PrintScreenPhase` (con `action_label` y `can_apply`) y `PrintScreenConfirm`.
- `Settings::{printscreen_phase, printscreen_requires_signout, printscreen_confirm, cancel_printscreen_confirm, set_printscreen_policy_blocked}`.
- `alternate_shortcut_advice()` y `RowAction::CancelPrintScreen`.

En la prueba de cobertura, esas acciones se agrupan en `HOST_ONLY` con el
comentario de que las emite el anfitrión; no se elimina ninguna cobertura del
resto de acciones (`SetTheme`, `SetLanguage`, `SetStartup`, `SetAutoHidePanel`,
`SetHotkey`, `ResetDefaults`, `RefreshHistory`, `SetHistoryRetention`,
`PreviewHistoryDelete` y `ConfirmHistoryCleanup` siguen exigidas).

## Verificación

- `cargo check --locked --tests` → **OK, 0 errores**.
  - Incidencias transitorias ajenas mientras otros workers editaban: faltaban
    ayudantes en `hotkey_host.rs` y métodos `stale_capture`/`recover_stale_capture`
    en `ui.rs`. No se editaron esos archivos; cuando el otro worker terminó, el
    check pasó.
- `cargo test --locked` → **773 pasadas, 0 falladas, 3 ignoradas**.
  - Una ejecución intermedia falló en `ui::tests::a_wedged_capture_is_released_by_the_next_trigger`
    (prueba de `ui.rs`, ajena): pasó aislada y en la repetición completa.
- `cargo build --locked` → **bloqueado al copiar el artefacto**: `failed to remove
  file C:\Users\Usuario\Desktop\capturador\target\debug\capturador.exe`, porque
  `capturador.exe` (PID 37616) está en ejecución. La compilación en sí no dio
  errores de código; no se reintentó en bucle.

## Límites

- No se validó en pantalla real ni con el registro de Windows: el arranque
  automático y su efecto en la tecla siguen siendo de `ui.rs`/`printscreen.rs`.
- `cargo build` no pudo dejar el binario final por el ejecutable en uso.
