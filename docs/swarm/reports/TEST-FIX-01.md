# TEST-FIX-01 — Reparar las 4 pruebas en rojo

Estado: **hecho**. Suite completa: **754 passed, 0 failed, 3 ignored**
(antes: 750 passed, 4 failed, 3 ignored).

## Alcance

Solo se editaron las pruebas dentro de los archivos asignados:
`src/settings.rs`, `src/settings_view.rs` y `src/toast.rs`. No se tocó
código de producción, no se usó `#[ignore]`, `#[allow]` ni se borró la
intención de ninguna prueba. Sin registro real, preferencias reales, release ni
instalador. No se ejecutó `cargo build`.

## Diagnóstico y corrección

### 1. `settings::tests::printscreen_rows_track_runtime_status_without_touching_preferences`

Confirmado: `Settings::dispatch` exige doble pulsación para
`UseCapturadorForPrintScreen` y `RevertPrintScreen` (la primera arma el
diálogo y no emite). La prueba despachaba una sola vez cada acción.

Corrección: se conserva la intención (acciones de runtime que no tocan
preferencias y dejan `pending` en None) y se comprueba el flujo real:
armar no emite, cancelar no emite, la segunda pulsación emite exactamente una
vez, la reversión sigue el mismo flujo y `UseAlternateCaptureShortcut` no pide
confirmación. El registro final sigue siendo las tres acciones en orden.

### 2. `settings_view::tests::switching_language_retranslates_every_section_without_reopening`

Confirmado: buscaba `plantilla` y `vista-previa-plantilla`, filas retiradas con
el autoguardado. `Section::Archivos` solo conserva `carpeta` (verificado en
`settings.rs` y en `file_cards`).

Corrección: se comprueba `carpeta` en ES/EN (etiqueta y valor) y su vuelta a ES
tras cambiar el idioma, sin reabrir la vista.

### 3. `settings_view::tests::switches_announce_checked_and_disabled_buttons_keep_role_and_label`

El diagnóstico previo (botón fuera del área visible) **no se confirmó**: volcando
el árbol accesible se ve `("Button", "Confirmar borrado: no disponible")` incluso
con `WINDOW_SIZE` normal. El desfase real era la búsqueda: la prueba buscaba un
nodo con etiqueta que empiece por «Borrar» (texto del chip), pero el nodo
accesible de la fila se anuncia con la etiqueta de la fila, «Confirmar borrado»,
más el estado.

Corrección: se busca `Confirmar borrado`. No se debilita nada: se siguen
comprobando rol Button, `is_disabled()`, etiqueta con «no disponible» y que la
fila `confirmar` no sea enfocable.

### 4. `toast::tests::one_three_and_many_cards_render_only_the_preview_without_controls`

Confirmado: al pasar de `MAX_VISIBLE` la pila expulsa la más antigua, así que
con 6 tarjetas quedan los ids 3..6, no 1..4.

Corrección: los ids se capturan con `ToastStack::ids()` antes de `render`
(que consume la pila) y se itera sobre ellos. Se conservan las aserciones:
tarjeta y miniatura existen; título, metadatos, copiar, guardar, ocr y descartar
no; ningún botón.

## Verificación

Filtradas por nombre (cada una):

- `settings::tests::printscreen_rows_track_runtime_status_without_touching_preferences` → ok, 1 passed.
- `settings_view::tests::switching_language_retranslates_every_section_without_reopening` → ok, 1 passed.
- `settings_view::tests::switches_announce_checked_and_disabled_buttons_keep_role_and_label` → ok, 1 passed.
- `toast::tests::one_three_and_many_cards_render_only_the_preview_without_controls` → ok, 1 passed.

Completa (`cargo test --locked`):

```
test result: ok. 754 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out
```

Los ~40 avisos `dead_code` preexistentes siguen ahí; no se tocaron.
