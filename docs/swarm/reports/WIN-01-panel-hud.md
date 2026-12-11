# WIN-01-A1 — Panel y HUD rectos y opacos

## Cambios por archivo
- **`panel_theme.rs`**: token nuevo `Palette::window_opaque` = `window_tint` compuesto en sRGB lineal sobre el `bg` del tema (`over()`), alfa 1.0. Oscuro: rgb(17,19,26) = **#11131A** (≈ #111318; tinte 17,19,26 α236 sobre #111318). Claro: rgb(252,251,248) = **#FCFBF8** exacto (tinte 252,251,248 α244). `window_tint` se conserva; contrastes movidos a `window_opaque` y prueba nueva `window_opaque_is_the_opaque_card_surface` (alfa==1, distinto de `surface`/`border`, Δ lineal >0.005, texto ≥4.5 en ambos temas).
- **`panel_frame.rs`**: `apply` es **no-op documentado** y devuelve `FrameReport{ rounded:false, shadow_hint:false, dark_frame:false }`; borrados `DwmSetWindowAttribute`/corner preference/consulta de build/`with_raw_handle`. Pruebas: no pide redondeo ni sombra y la implementación no reusa DWM (3 ok).
- **`panel_view.rs`**: constante `OUTER_PAD` borrada. Raíz `panel-root`: sin padding, `.fill(window_opaque)` y `.window_drag()` (arrastre y clic en toda la ventana). Tarjeta `panel-card`: mismo `window_opaque` (sin costura), radio 12 y borde 1, sin `.shadow`; padding interno 14 intacto. `header_bottom = CARD_PAD + HEADER_HEIGHT = 42` para el observador de armado. Prueba de que el arrastre de raíz no se come la cabecera (clic en modos → `PanelSecondary::Modes`).
- **`view.rs`** (HUD): `hud-root` sin `.padding(8.0)`, `fill(window_opaque)`, sin arrastre (indicador pasivo, `no_activate` en ui.rs). `hud-card` con el mismo fill, radio 14, borde 1 y padding 10; sin `.shadow(6,18)`.

## Pruebas (cargo test --locked)
- `panel_theme`: 9 ok · `panel_frame`: 3 ok · `panel_view`: 24 ok · filtro `view`: 86 ok (incluye los 3 de `src/view.rs` y los de panel/settings) · `cargo check --locked`: ok.
- Cliente == superficie a escala 1.0/1.5/1.75: `panel-root`=(0,0,628,198) y `hud-root`=(0,0,334,68); primer hijo en (0,0); `root.inset == [0;4]`; `card.rect == root.rect`; `card.fill == root.fill`; radios 12 (panel) y 14 (HUD).
- Holgura inferior de la tarjeta: 1 pt a 198 (sin banda) y a 241 (con banda); a 198 sin `panel_height` la banda recorta 28 pt (prueba existente actualizada).

## Frases exactas para `ui.rs` (otro worker)
- `pub const PANEL_SIZE: (f32, f32) = (628.0, 198.0);`
- `pub const PANEL_SIZE_EXPANDED: (f32, f32) = (628.0, 248.0);`
- `pub const HUD_SIZE: (f32, f32) = (334.0, 68.0);` y `min_size: Some((488.0, 178.0))` en el panel (hoy 210 impediría 198).
- Opciones: `transparent: false`, sin `undecorated_shadow` (no hay halo). `fit_client_size(&window, PANEL_SIZE.0, self.panel_window_height())` y `fit_client_size(&window, HUD_SIZE.0, HUD_SIZE.1)` se quedan.
- Con banda, `panel_height` produce 628×241 / 628×291 pt (1099×422 / 1099×509 px @175 %); HUD 585×119 px @175 %. Eliminar la llamada a `panel_frame::apply` y su `eprintln`.

## Frase para `docs/capturas/README.md`
«Panel 628×241 pt (1099×422 px @175 %); panel expandido 628×291 pt (1099×509 px @175 %); HUD 334×68 pt (585×119 px @175 %). Ventanas rectas y opacas: sin halo, sombra exterior ni margen transparente; el único redondeo es la línea de la tarjeta.»

## Resumen
Panel y HUD quedan rectos y opacos: raíz y tarjeta comparten `window_opaque`, sin padding exterior ni sombra, y solo el borde de la tarjeta redondea. `panel_frame` es no-op y las pruebas fijan cliente==superficie a 1.0/1.5/1.75 sin sleeps. Falta que `ui.rs` aplique constantes/opciones y regenerar capturas; no se hizo muestreo de píxeles ni prueba en DPI nativo.
