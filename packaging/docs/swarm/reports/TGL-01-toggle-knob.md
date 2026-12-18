# TGL-01 — Orden del knob del interruptor (worker TGL-01)

## Causa

En `Control::Toggle(on)` el knob se añadía como **primer** hijo cuando `on`,
así que el interruptor activo pintaba la bolita a la izquierda.

## Fix

- Invertir el orden de hijos: `on` → `spacer` y luego `knob` (al
  final/derecha); `off` → `knob` y luego `spacer` (izquierda).
- Colores, tamaños y lógica intactos: solo cambia el orden.
- Helper puro `fn knob_is_last(on: bool) -> bool { on }` en
  `settings_view.rs`, contrastado en las pruebas con el árbol pintado.
- La posición sale del layout del track (relleno flexible), sin px fijos: vale a
  cualquier escala/DPI. Sin animación de deslizamiento (salto, igual que antes).

## Pruebas añadidas

- `toggle_knob_is_last_when_on_and_first_when_off_in_both_themes`: 4
  combinaciones (on/off × oscuro/claro) con orden de hijos, posición respecto al
  centro, tamaño 14×14, no recorte (`visible` == `rect`) y color exacto del
  track (acento con `on`; `surface/text_tertiary` al 35 % con `off`).
- `toggle_knob_stays_inside_the_track_at_higher_scales`: lo mismo a 1.25, 1.5
  y 2.0.
- `toggle_shows_the_persisted_state_of_each_row`: estado mostrado
  (`Control::Toggle`) == valor persistido en `Preferences`, y lo pintado
  coincide con el modelo.

## Resultado

`cargo test --locked settings_view` → 26 passed; `cargo check` OK.
Tras REMOVE-01 (retirada de «Empezar en sesión», uno de los dos interruptores de
estas pruebas) el mismo filtro da 28 passed: las tres pruebas siguen verdes con
el único interruptor persistido que queda (`auto_hide_panel`), sin tocar sus
aserciones.
