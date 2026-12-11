# WIN-01 — Ventanas rectas y opacas (decisión: opción 1, sin halo)

Antes medido a 175 % con copia `%TEMP%\opencode\win01\capturador.exe` (mtime 01:45) vía `PrintWindow` por PID+título: panel real 28 px de canal en los 4 lados; HUD 24 px a `--scale 3` (=8 pt); Ajustes, galería, editor y pin 0 px (solo su marco nativo).
`toast.rs` apareció durante el diagnóstico y la copia no lo incluye (`CAPTURADOR_SHOT desconocido: toast`): su 8 pt sale del código (`STACK_PAD_PT`), sin medir.

| Ventana | antes: cliente pt | canal medido | después: cliente pt | px @175 % |
|---|---|---|---|---|
| Panel | 660×273 = 230+43 banda | 28 px = 16 pt ×4 | **628×241** = 198+43 | 1099×422 (antes 1155×478) |
| Panel expandido | 660×323 = 280+43 | ídem | **628×291** = 248+43 | 1099×509 (antes 1155×565) |
| HUD | 350×84 | 24 px @scale 3 = 8 pt | **334×68** | 585×119 |
| Toast | 380×112 (1 tarjeta) | 8 pt (código) | **364×96**; 3 → 364×304 | 637×168 / 637×532 |
| Galería · Editor · Ajustes · Pin | 630×250 · 980×650 · 800×640 · 440×310 | 0 (10/14 pt internos; pin con `fill`) | **610×230 · 952×622 · 800×640 · 440×310** | 1068×403 · 1666×1089 · 1400×1120 · 770×543 |

«Antes» es la referencia dura SIZE-01 (panel 660×273 pt = 1155×478 px). Se resta 2×inset (16 panel y toast/HUD 8, galería 10, editor 14) para que el contenido mida idéntico: panel 600×170 (213 con banda), HUD 314×48, galería 610×230, editor 952×622. A 150 %: panel 942×362 / 942×437, HUD 501×102, toast 546×144, galería 915×345, editor 1428×933; a 100 %: los pt de la tabla (redondeo de `client_pixels`).

## Cambios por archivo

- **`panel_view.rs`**: raíz `panel-root` sin `.padding(OUTER_PAD)` (`:954`; borrar la constante `:242`), con `.fill(palette.window_opaque)` y `.window_drag()` (arrastre y clic en toda la ventana); tarjeta `.fill(palette.window_opaque)` (mismo token, sin costura), conservar `.radius(radius_lg()=12)` y `.border(px(1), palette.border)`, quitar `.shadow(10,30)` (`:663`); `header_bottom = px(CARD_PAD+HEADER_HEIGHT)` (`:963`, 58→42) y tests `:1714-1720`/`:1247`; el observador `on_any_press` sigue armando fuera de esa cabecera.
- **`ui.rs`**: opciones del panel y del HUD con `transparent: false` (`:2914`, `:2747`) y sin `undecorated_shadow`; extraer `panel_window_options()`/`hud_window_options()` (función, no bloque inline) para poder probarlas; `PANEL_SIZE=(628,198)`, `PANEL_SIZE_EXPANDED=(628,248)`, `min_size=(488,178)` (`:2658`/`:2932`; hoy 210 impediría el alto 198); `HUD_SIZE=(334,68)`; `panel_height` (+43) intacto; `sync_panel_height`/`fit_client_size` siguen leyendo las constantes y deben dejar 628×241 pt (1099×422 px); eliminar la llamada a `panel_frame::apply` y su `eprintln` en `on_created`; corregir el comentario `:37-41`; crear la ventana del aviso con `toast::window_options()`.
- **`panel_frame.rs`**: `apply` pasa a **no-op documentado** que devuelve `FrameReport{rounded:false, dark_frame:false}`; borrar `DwmSetWindowAttribute(DWMWA_WINDOW_CORNER_PREFERENCE)` y actualizar el doc («el panel es opaco y recto; el redondeo lo dibuja solo el borde de la tarjeta»).
- **`panel_theme.rs`** (dependencia del color): `window_tint` es translúcido (alfa 236/244) y hay test que lo exige; añadir `window_opaque` = `window_tint` compuesto sobre el `bg` del tema (oscuro ≈ #111318, claro ≈ #FCFBF8) y usarlo en raíz **y** tarjeta de panel/HUD/toast; actualizar `window_tint_is_translucent_but_legible` y los contrastes a ese token.
- **`view.rs`** (HUD): quitar `.padding(8.0)` (`:470`) y `.shadow(6,18)` (`:480`); raíz `.fill(window_opaque)`; tarjeta interior con radio 14 y borde 1; sin arrastre (indicador pasivo, `no_activate`); `HUD_SIZE` queda 334×68 (585×119 px @175).
- **`toast.rs`**: `window_options()` con `transparent: false`, `min_size = (TOAST_WIDTH_PT, desired_height_pt(1))`; `windows_options()` sin `.undecorated_shadow(true)` (`:763`); `TOAST_WIDTH_PT = 364`; `desired_height_pt` = `count×96 + (count−1)×8` sin `STACK_PAD_PT*2` (`:231`); raíz `toast-root` sin padding, `fill(window_opaque)` y `window_drag()`; tarjeta `toast-card-*` sin `.shadow(3,12)` (`:1032`), con su radio y borde; `layer_opacity` por tarjeta se queda (atenúa hacia el fondo de ventana, que es el mismo color).
- **`gallery.rs`** (en reescritura): quitar `.padding(10.0)` de la raíz (`:599`/`:595`) dejando el `fill(t.bg)`; `AppSpec` (610,230) y `SUGGESTED_MIN_SIZE` −20 en ambos ejes (`:94`); exponer `window_options()` con `transparent:false` explícito (hoy depende del defecto).
- **`editor.rs`/`editor_runtime.rs`**: raíz `editor-root` sin `.padding(14.0)` (`:1272`); `AppSpec` (952,622), `EDITOR_MIN_SIZE=(692,492)` (`:67`); exponer `window_options()`.
- **Contrato — `settings_view.rs`/`settings_texts.rs`**: la raíz (`:2058`) no tiene inset: NO añadir padding, margen ni sombra; se queda `w_full().h_full().fill(palette.surface)`; `WINDOW_SIZE` 800×640 (`:112`) y `min_size` 640×480 no cambian; solo se expone `settings::window_options()` (transparent:false) para la prueba global; `settings_texts.rs` sin geometría.
- **Excepción — `pin.rs`/`pin_runtime.rs`**: sigue `transparent: true` (la opacidad ajustable es `layer_opacity` sobre superficie transparente) y su raíz conserva `layer_opacity`; ya no tiene canal porque el `fill` cubre el padding 9. Documentarlo como única excepción.

## Pruebas

1. **Ninguna ventana transparente**: en `src/ui.rs` tests, `no_own_window_is_transparent` itera `(panel_window_options(), hud_window_options(), gallery::window_options(), settings::window_options(), editor_runtime::window_options(), toast::window_options())` y afirma `!transparent`, `!undecorated_shadow`, y `min_size` nuevos; excluye explícitamente el pin con comentario. Falla si se reintroduce transparencia u halo.
2. **Geometría cliente == superficie**: un test por módulo (`panel_view`, `view`, `gallery`, `toast`, `editor`, `settings_view`) con `Runtime::new` a escala 1.0/1.5/1.75: `presented("x-root").0 == (0,0,w,h)` y primer hijo `x==0 && y==0`; `panel-root`/`panel-card` con `key` para el aserto. En `panel_frame.rs`, test de que `apply` no pide redondeo.

## Riesgos, capturas y qué falta

- Costura de 1 px: raíz y tarjeta usan **el mismo** `window_opaque`; el borde va dibujado por dentro del radio; no hay antialiasing en el borde de ventana porque el `fill` cubre el rect completo. Verificar con muestreo de píxeles a 1 px del borde.
- El token opaco cambia el color actual ~4 % (el tinte era 236/244 de alfa sobre el escritorio); hay que actualizar contrastes, no solo el test de alfa. Redondeo: solo la línea del borde; la ventana queda recta (decisión) incluso en Win11, y `settings`/`gallery`/`editor` conservan marco nativo recto.
- Min size: ninguno debe superar el alto nuevo (panel 210>198 hoy); si el hub prefiere mantener 660×273 de cliente, el contenido crece 32×32 pt y `PANEL_SIZE` no cambia (alternativa válida).
- Capturas a regenerar: panel (vacio/uno/lote/seleccion/modos), Ajustes (general), galería (4 tarjetas) y editor (documento) reales a 175 % en oscuro y claro; toast y HUD no son capturables (excluidos), usar `--snap` a `--scale 1/1.5/1.75`. `docs/capturas/README.md` debe cambiar: tamaños (panel 1099×422, modos 1099×509, HUD 585×119, galería 1068×403), borrar el párrafo del «margen inferior 16 pt», añadir sección del aviso y reescribir los límites de translucidez/DWM.
- Sin verificar: captura real `toast` (la copia no lo trae), 100/150 % reales (solo headless), costura en claro y comportamiento del arrastre de raíz sobre botones.

## Comprobaciones delegables

1. `rg -n "transparent: true" src` → solo `pin_runtime.rs`/`pin.rs` (excepción con comentario).
2. `rg -n "undecorated_shadow|DWMWA_WINDOW_CORNER_PREFERENCE" src` → sin usos y `panel_frame::apply` no-op con test.
3. Script de píxeles sobre copia fresca: canal L/T/R/B = 0 en panel, Ajustes, galería, editor y toast; primer píxel == color de la tarjeta.
4. `cargo test` filtrado a `panel_view`, `view`, `gallery`, `toast`, `editor`, `settings_view`, `panel_frame`, `platform`, `ui`.
5. Diff de tamaños: `client_pixels` con las constantes nuevas a 96/144/168 ppp (628×198 pt → 628×198 / 942×297 / 1099×347 px) y `min_size` ≤ alto.
