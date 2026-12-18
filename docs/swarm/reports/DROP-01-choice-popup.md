# DROP-01 — desplegables de elección en Ajustes

Estado: **completo y en verde**. Tocados `src/settings_view.rs` y `src/settings.rs` (sin tocar `settings_texts.rs`,
`ui.rs`, `preferences.rs`, `printscreen.rs` ni `panel_state.rs`).

## Diseño final

- **Estado en `Settings`**: `OpenChoice { section, row: &'static str, highlight }` y `Settings::open_choice`.
  La vista se recrea cada fotograma, así que el estado no cabe en `SettingsViewState`: este recibe una copia por
  fotograma (`with_open_choice`, rellenada en `view()`) y `render`/`render_model` conservan firma. Métodos:
  `open_choice()`, `toggle_choice` (toggle y un solo popup), `open_choice_at`, `close_choice()`, `move_choice`
  (envolvente con `rem_euclid`, sin emitir). Se limpia en `select`/`show_section`; **no** en `sync`/`reject`.
- **`RowAction::OpenChoice { section, row, selected }`**: variante propia de la vista, no de `SettingsAction`
  (no se toca `ui.rs`). `apply` la resuelve con `toggle_choice`; `activate` deja de ciclar y `step` da `None`
  para `Control::Choice`.
- **Popup**: scrim `absolute(0,0).w_full().h_full().anchored_backdrop(ancla)` con `on_press_tx(close_choice)`;
  superficie `col().anchored_fit(ancla, Side::Bottom, Align::End, 4)` + `El::on_escape` + `El::key_layer`
  (↑/↓ con vuelta, Enter despacha la opción resaltada y cierra, Esc cierra, ←/→ devuelven `false`). Ítems no
  enfocables con `role("option")` y `checked`: el foco sigue en la fila y `key_layer` recibe las teclas.
  Opción actual con texto en `accent` + icono `Check`; resaltado `accent.alpha(0.16)`; fondo `surface`,
  borde `border_strong`, `shadow`.
- **Raíz reestructurada**: `render_model` devuelve `el().w_full().h_full()` con el panel dentro y
  scrim/superficie como hijos de la raíz, fuera del scroll y del borde de la tarjeta; el chip abierto se
  pinta en `accent` con el chevron en `accent`.
- **Escape**: `El::on_escape` corre antes del `on_key` de ventana y cierra solo el popup; `window_key` guarda el
  mismo caso como red si el popup aún no se montó.

## Desviaciones del plan

1. **Dos fotogramas para montar el overlay anclado en headless**: `anchored_fit` necesita medir su ancla; con un
   solo `frame` el popup no aparece.
2. **Press en liberación y sin reproyección al cerrar**: `on_press` dispara al soltar; al cerrar en el handler la
   liberación no se reproyecta debajo (verificado: tras `runtime.click` queda `open_choice == None` y una sola
   acción). No hizo falta `local_only` ni diferir el cierre.
3. **`ElementInfo` no expone el color de trazo de un icono** (el check tiene `fill` transparente): la prueba
   comprueba el acento en el **texto** de la opción frente a las demás, y que la marca cae dentro de la elegida.
4. **`popup_opens_above(sup, inf, alto)`** se prueba como contrato del criterio (cabe abajo / no abajo y sí
   arriba / ninguno), pero **la vista no la usa**: decide `anchored_fit`, que además acota la altura.

## Pruebas (salida real)

- `cargo check --locked` → `Finished dev profile`, sin errores.
- `cargo test --locked settings_view` → `36 passed; 0 failed`.
- `cargo test --locked settings` → `91 passed; 0 failed` (antes 87).
- `cargo test --locked` → `646 passed; 0 failed; 3 ignored` (base 631; +15).

Cubren apertura sin ciclado en todas las filas `Choice`, `step` nulo, ítems exactos de `tema`/`idioma` (modelo y
DOM), marca del valor persistido, ratón y toggle por clic, teclado con vuelta + Enter, Escape sin cambio ni
emisión, clic fuera, `popup_opens_above`, render oscuro/claro a 1.25/1.5/2.0 sin recorte, persistencia a través
de `sync`/`reject` y cierre al cambiar de apartado.

## Riesgos

- **Scroll**: la rueda sobre el scrim se consume y la lista no se desplaza bajo el popup (2–5 opciones:
  aceptable; para listas largas, scroll interno + `wheel_dismiss_below(true)`).
- **Ventanas pequeñas**: `anchored_fit` acota la altura; si la ventana es menor que la lista el contenido se
  comprime (los ítems no scrollean). El mínimo 640×480 deja sitio.
- **Foco**: los ítems no son enfocables a propósito; el lector de pantalla oye `listbox`/`option` con `checked`,
  pero el foco no entra en la lista.
- La precedencia de Escape depende de `El::on_escape`; `window_key` es la red de seguridad.
