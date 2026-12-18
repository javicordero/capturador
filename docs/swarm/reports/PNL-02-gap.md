# PNL-02 — Sobrante vertical de 31 puntos bajo la línea de estado

Redactado por PNL-03 con la evidencia verificada (el explorador original no
podía escribir). Estado: **confirmado y corregido** en `src/ui.rs` (ver
`PNL-03-height.md`).

## Constantes implicadas

- `src/ui.rs:34-35` (antes del fix): `PANEL_SIZE = (660.0, 260.0)`,
  `PANEL_SIZE_EXPANDED = (660.0, 310.0)`. Ahora `:42-43`: 230 / 280.
- `src/panel_view.rs:244-246`: `OUTER_PAD = 16`, `CARD_PAD = 14`,
  `HEADER_HEIGHT = 28` (raíz en `:937`, tarjeta en `:657-666`, cabecera en `:594`).
- `src/panel_view.rs:661`: la columna de la tarjeta usa `gap = 9`.
- Altos de hijos: tira `:761` = 64, botón primario/fila de acciones `:98` = 34,
  línea de estado `:906` = 16.

## Suma reproducible

1. Interior de la tarjeta = 260 − 2·16 (`OUTER_PAD`) − 2·14 (`CARD_PAD`) = **200**.
2. Contenido sin banda = 28 (cabecera) + 64 (tira) + 34 (acciones) + 16 (estado)
   + 3 gaps × 9 = **169**.
3. Sobrante = 200 − 169 = **31** puntos lógicos bajo la línea de estado.
4. Con la base 230: interior 170 − 169 = **1** punto de holgura, idéntico al
   margen que documenta `panel_view.rs:221-229` ("sin banda el contenido acaba
   en y=199", margen inferior 15 con base 230).

Comprobación dinámica: el test `panel_view::tests::ocr_action_keeps_the_actions_row_inside_the_card_with_and_without_band`
renderiza a 660×260 y 660×303 y verifica que la fila de acciones queda dentro de
la tarjeta; con 260 no hay ningún hijo que use el sobrante, porque la tarjeta es
`h_full` y los hijos van arriba (`col`). Nada estira ni ancla al fondo.

## Por qué no era intencionado

- La banda de Impr Pant ya se resuelve sumando `NOTICE_EXTRA_HEIGHT`
  (`panel_view.rs:237` = 43, `panel_height` en `:468-470`), que
  `ui.rs::panel_window_height` (`:1246-1252`) aplica al redimensionar
  (`:1257`, `:1534`). Por tanto la base no necesitaba reservar altura extra:
  subir 260/310 fue un resto histórico respecto a 230/280.
- `panel_view.rs:225-229` documenta la correspondencia base 230 → con banda 273
  con el mismo margen inferior (15 → 15), es decir, 230 es la altura de
  referencia del diseño.
- La fila secundaria (chips `:148` = 28) mide 206 con gaps; a 280 el interior es
  220, holgura 14 (antes 44 a 310). También encaja.