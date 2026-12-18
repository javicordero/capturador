# WIN-01-C — Predicción de clics sin inset exterior

## Causa
`panel_click_diag.rs` replicaba `OUTER_PAD = 16.0` (margen exterior de la raíz) en
`predicted_x_rect`/`predicted_drag_rect`. WIN-01 lo borró: la raíz `panel-root` es opaca y
ocupa el cliente entero, así que toda predicción quedaba desfasada (+16, −16).

## Cambio (solo `src/panel_click_diag.rs`)
- Borrada `OUTER_PAD`. Nueva `header_start_y() = CARD_PAD` (origen del cliente 0 + relleno),
  equivalente al `header_bottom = CARD_PAD + HEADER_HEIGHT` de `panel_view.rs`.
- `predicted_x_rect`: `right = width_pt - CARD_PAD`; `top = header_start_y() + (HEADER_H − ICON_BUTTON)/2`.
- `predicted_drag_rect`: `left = header_start_y() + MARK + TITLE_GAP`; mismo origen vertical.
- Constantes documentadas como espejo de `panel_view.rs` (privadas allí, no importables).
- Pruebas: usan `crate::ui::PANEL_SIZE.0` en vez del 660 fijo; nueva
  `the_prediction_uses_the_client_origin_without_inset` (contenido en (0,0), desplazamiento
  1:1 con la anchura, sin inset fijo).

## Cifras
- `cargo test --locked panel_click_diag`: **5 passed, 0 failed** (antes 2 failed).
- `cargo test --locked`: **694 passed, 5 failed, 3 ignored**. Los 5 fallos son
  `platform::tests` (espera 230 + 43 con banda; PANEL_SIZE ya 198/248): ajenos a este módulo,
  no tocados.
