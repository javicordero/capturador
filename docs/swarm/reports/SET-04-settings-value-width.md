# SET-04 — Ancho del valor/estado en Ajustes

Worker SET-04. Archivo poseído y único tocado: `src/settings_view.rs`. Sin release, sin app,
sin registro ni preferencias reales.

## Causa

`row_element` aplicaba `.max_w(metrics.px(240.0))` a **todo** `control_element`. El estado de
atajos es `Control::Static` (`max_lines(1).truncate()`, sin tooltip), así que «Registro aceptado
por Windows: 3/3 atajos.» (~43 car., ~251 pt a 12 pt) se cortaba a 240. Medido en headless: antes
del arreglo el valor ocupaba 250,89 pt, ya por encima del presupuesto viejo.

## Cambio

- `right_budget_points`: `STATIC_VALUE_WIDTH = 340` para `Control::Static`; `CONTROL_WIDTH = 240`
  para chip, chevron, botón, interruptor y atajo (anchos interactivos intactos). `right_budget` lo
  escala con `metrics.px` (DPI).
- La etiqueta sigue en columna `.grow(1.0).min_w(0.0)` + `.truncate()` y la fila conserva el
  `.help(detail)` del catálogo: puede truncarse y tiene su tooltip.
- El valor estático lleva `.help(texto_completo)`: si aún se corta, el texto íntegro está a mano.
  Sin diálogos ni estado nuevo; no se tocan textos, filas ni `settings_texts`.
- Tokens del pintado extraídos a constantes (`WINDOW_SIZE`, `CONTENT_PADDING`, `ROW_PADDING_X`,
  `ROW_GAP`, `ROW_ICON`) para que la prueba de ancho no duplique números.
- Sigue siendo una línea por fila: solo cambia el tope del extremo derecho; el texto mantiene
  `max_lines(1).truncate()` y la fila conserva `ROW_HEIGHT`/`ROW_HEIGHT_DESC` y `center_y`.

## Cabida a 800×640 (aritmética de tokens, sin rasterizar)

`row_inner_width(800)` = 800 − 190 (barra) − 1 (hilo) − 40 (padding contenido) − 28 (padding de
fila) − 16 (icono) − 20 (dos gaps) = **505 pt**. 505 − 340 = **165 ≥ MIN_LABEL_WIDTH (140)**: el
valor cabe sin salirse de la tarjeta y la etiqueta conserva sitio; texto estimado 43 × 12 × 0,55 =
**283,8 ≤ 340** (y > 240: era el fallo).

## Pruebas nuevas (patrón del módulo)
- `static_values_get_a_wider_budget_than_interactive_controls`: estático > interactivo (340/240),
  cabe en 800 con ≥140 pt de etiqueta, cubre el estado largo y se escala con el DPI.
- `general_hotkey_status_row_keeps_its_key_and_a_tooltip_with_the_whole_value`: render headless de
  General a 800×640 con el estado largo; existe `ajustes-general-atajos-estado`, el valor lleva
  `help` con el texto completo, `text_cut == false` y `rect.w ≤ 340` (250,89 medido).

Resultados: `cargo test --locked settings_view` 23/23 ok; `cargo test --locked` 599 passed,
0 failed, 3 ignored; `cargo check --locked` y `--features ocr` OK (`unused variable other` es un
warning previo de `src/printscreen.rs`); `rustfmt --check` limpio. Suite con OCR no ejecutada.

## Lo que aún puede truncarse

Estáticos de más de ~51 caracteres (340 pt ≈ 51 car.): `inicio-estado`, `impr-pant-estado`,
`impr-pant-aviso`, `aviso-autoguardado`, `plantilla` y `problemas` si el anfitrión manda textos
largos. Llevan el texto íntegro en el tooltip; ese tooltip sustituye al detalle del catálogo solo
sobre el valor, etiqueta y resto de fila no cambian, y la línea nunca se parte.
