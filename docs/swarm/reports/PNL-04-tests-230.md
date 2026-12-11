# PNL-04 — Pruebas del panel a la altura real (230 / 273 / 280)

**`src/panel_view.rs`**
- Los 8 montajes que usaban `(660.0, 260.0)` pasan a `(660.0, 230.0)` (`PANEL_SIZE.1`
  donde además se comprueba holgura): `panel_without_notice...`, `root_primary_press_armas...`,
  `root_observer...`, `ocr_action_exists...`, `ocr_action_is_disabled_while_busy`,
  `close_button_runs_on_down...`, `primary_press_arms_only_outside_the_header`.
  `secondary_rows_only_exist_when_opened` sigue a `(660.0, 280.0)` (fila secundaria real).
- `notice_panel_size()` = `(PANEL_SIZE.0, panel_height(PANEL_SIZE.1, true))` = 660×273:
  los tests de banda ya no montan a 303.
- `default_state_asks_for_no_printscreen_notice` fija la geometría real:
  `PANEL_SIZE == (660,230)`, `PANEL_SIZE_EXPANDED == (660,280)`, `panel_height(230,false) ==
  230`, `panel_height(230,true) == 273`, `notice_panel_size() == (660,273)`; si `ui.rs`
  cambia de base, la prueba falla.
- `ocr_action_keeps_the_actions_row_inside_the_card...` recorre 230 (sin banda) y 273
  (con banda, vía `panel_height`) y añade la comprobación vertical de holgura.
- Tabla de `NOTICE_EXTRA_HEIGHT` (`~:221-240`): 230→273 y 280→323, con nota de que
  260/310 son medidas **antiguas** sin escena; eliminado el párrafo duplicado.
- Bloque obsoleto «a 260 no se recorta» → prueba
  `notice_band_without_panel_height_would_clip_the_status`: a 230 con banda el estado
  acaba en y=242 y se recorta 12 puntos; a 273 cabe. El resto de aserciones de
  `notice_band_sits_between_header_and_actions...` (banda bajo cabecera, controles dentro,
  texto vs botón, X no tapada) intactas, sin relajar.
**Punto de holgura** — la línea de estado es lo último de la tarjeta: su borde, más el
relleno de tarjeta (14), queda a `OUTER_PAD + 1 = 17` del borde de la ventana, es decir
16 de margen + **1 de holgura**. Las dos pruebas lo afirman con tolerancia 0,5:
`below_card = root.bottom − (status.bottom + CARD_PAD) == OUTER_PAD + 1`, a 230 y a 273
(la banda baja el contenido 43 y la ventana crece 43: la holgura se conserva). El caso de
273 documenta además que sin `panel_height` el recorte sería de 12 puntos.
**`src/panel_click_diag.rs`** — los tres 660×260 (reserva de `client_size_pt` en `:539`/
`:553` y montaje del test `:871`) pasan a `crate::ui::PANEL_SIZE` (compila: `ui` y el
módulo son `cfg(windows)`). `predicted_x_rect`/`predicted_drag_rect` solo dependen del
ancho, así que las coordenadas esperadas del aspa y del arrastre no cambian; sus 4 pruebas
siguen comparando predicción vs render con tolerancia 0,75.
**Resultados**
- `cargo test --locked panel_view`: 19/19 OK (18 antes; +1 por la prueba de recorte).
- `cargo test --locked panel_click_diag`: 4/4 OK.
- `cargo test --locked`: 600 pasan, 0 fallan, 3 ignorados.
- `cargo check --locked` y `--features ocr`: OK (solo warnings previos).
**Fuera de mi alcance**
- `docs/capturas/README.md:108-125,173` sigue afirmando `PANEL_SIZE` 660×260/310 y usa
  `--size 660x260|310` en los comandos (imágenes generadas por CLI a ese tamaño, pero el
  texto contradice `ui.rs`): requiere worker de documentación/capturas.
- No se regeneraron capturas ni se ejecutó la app (prohibido en el encargo).
