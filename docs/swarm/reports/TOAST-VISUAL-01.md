# TOAST-VISUAL-01 — Aviso: miniatura grande sin caja, abajo-derecha y siempre visible

Fecha: 2026-12-09. Propietario único de `src/toast.rs` y `src/ui.rs`.
`src/panel_theme.rs` **no** se tocó (los tokens existentes bastan). No se tocó el
registro de Windows ni las preferencias reales.

## Causa raíz

### A) «Recuadro blanco alargado y captura diminuta dentro»

La tarjeta se estiraba a todo el ancho de la ventana (`.w_full()`, 364 pt) con
un alto fijo de 96 pt y dentro pintaba una miniatura fija de 64×64. La tarjeta
se rellenaba con `window_opaque` y un borde de 1 pt: en tema claro eso es una
caja blanca de 364×96 con una captura de 64×64 en el centro (en oscuro, una
caja oscura igual de vacía). Además la ventana era siempre 364 pt de ancho, así
que el hueco horizontal sobrante no tenía nada que ver con la captura.

### B) «A veces no aparece»

Tres carreras reales, no una:

1. **Intención antes que ventana**: `show_toast` (ui.rs) pedía la creación de la
   ventana *antes* de empujar la tarjeta y confiaba en que el drenado de
   updates fuera antes que el de peticiones de ventana. Si el orden se
   invertía, `set_window` veía la pila vacía y ocultaba la ventana.
2. **Tamaño contra colocación**: `place()` usaba la colocación de Rune, que al
   aplicarse pide un tamaño de cliente a partir del *viewport cacheado* del
   runtime. Ese request podía llegar después del `fit_client_size`
   (`SWP_NOMOVE`, tamaño exacto) y devolver la ventana al tamaño viejo (una
   tarjeta) dejando las demás recortadas. `applied_height_pt` ya daba el alto
   por bueno y no se reintentaba: el aviso parecía no salir.
3. **DPI**: `applied_height_pt` se comparaba en puntos; tras cambiar de
   monitor con otra escala, el mismo valor lógico son otros píxeles y no se
   re-aplicaba.

La intención `show_wanted` existía, pero `set_window` decidía con la condición
suelta `cards.is_empty() && !show_wanted`; ahora la decisión es una función
pura probada (`wants_reveal`) y nunca oculta si hay tarjetas o petición.

### C) Posición arriba

`place()` anclaba en `ScreenEdge::Top` con `TOP_OFFSET_PT = 112` y el alto se
aplicaba con `SWP_NOMOVE`: la ventana crecía hacia abajo desde el borde
superior.

## Cambios

### `src/toast.rs`

- **Miniatura con aspecto y grande**: `thumb_size_pt(dimensions, max)` encaja la
  captura en una caja de 360×220 pt como máximo (`THUMB_MAX_WIDTH_PT`,
  `THUMB_MAX_HEIGHT_PT`) conservando su aspecto; una captura 640×400 da
  352×220. La decodificación pide el lado real de la miniatura (antes 64 pt
  fijos), acotada por la caché.
- **Sin caja de fondo**: la tarjeta es solo un contenedor transparente de
  `miniatura + 2×6 pt` de aire (`CARD_PADDING_PT`), sin relleno ni borde. La
  miniatura lleva esquinas redondeadas, contorno fino de 0,5 pt (`border`) y
  una sombra suave (`shadow`); su fondo de respaldo es `surface` del tema
  (oscuro en oscuro, claro en claro). La raíz sigue rellenando la ventana con
  `window_opaque`.
- **Ventana ajustada a la pila real**: `window_width_pt()` = tarjeta más ancha;
  `window_height_pt()` = suma de altos + huecos. `apply_size` fija el cliente
  exacto (`fit_client_size`) y `refresh_size` re-ancla después.
- **Abajo-derecha y creciendo hacia arriba**: `place(window, w, h)` resuelve el
  monitor activo (`DisplayTarget` → `Display` vía `rune::displays()`, con el
  monitor de la ventana como respaldo), lee su **área de trabajo** real
  (`Display::work_area`, que respeta la barra de tareas) y coloca con
  `anchor_position`: `x = derecha − ancho − 16`, `y = abajo − alto − 16`.
  `set_position` es físico y no toca el tamaño; el borde inferior queda fijo al
  crecer.
- **Presupuesto de alto**: `budget_max_thumb(work_area_pt, count)` reparte el
  alto del área de trabajo entre N tarjetas (1..=4) para que la pila entera
  quepa incluso en 800×600; en 1080p N≤4 usan el máximo de diseño.
- **Carreras**: `show()` ordena `refresh_size` antes de `place`; `on_geometry`
  invalida el tamaño aplicado al cambiar el DPI; `set_window` usa
  `wants_reveal(cards, show_wanted)`.
- La pila máx. 4, los 5,5 s sueltos, la fijación en sesión, el desvanecido, el
  hover y la exclusión de captura se conservan.

### `src/ui.rs`

- `show_toast` y `seed_demo_toast`: primero `toast.update(push + show)` y
  después `toast.show()` si la ventana nativa aún no existe. Así la intención
  está dentro de la pila antes de que la ventana pueda crearse, en cualquier
  orden de drenado.
- `on_created` del aviso: ya no fija un tamaño fijo; `set_window` aplica el
  tamaño de la pila real y el anclaje.
- `on_window_geometry` → `ToastStack::on_geometry`, que re-mide miniaturas y
  re-aplica tamaño/posición al cambiar de DPI.

## Pruebas (cifras reales)

Suite completa: **787 passed, 0 failed, 3 ignored** (`cargo test --locked`,
2,58 s). Nuevas/adaptadas de este lote (todas en verde):

- Layout: `the_card_hugs_the_thumbnail_and_follows_the_capture_aspect`
  (640×400 → 352×220, tarjeta 364×232, ventana = tarjeta),
  `one_card_is_364_by_232_and_three_cards_are_364_by_712`,
  `heights_have_no_overlaps_or_gaps_at_common_scales` (1/3/4 tarjetas con
  aspectos alternos a 100/150/175 %), `budget_keeps_the_full_stack_inside_small_work_areas`
  (áreas 1920×1040, 1366×728, 800×560 con 1..4 tarjetas).
- Sin caja de fondo: `the_card_paints_no_background_box_around_the_thumbnail`
  falla si la tarjeta vuelve a pintar relleno/borde o si mide más que la
  miniatura + aire; exige miniatura >300×180 pt.
- Posición: `anchor_position_one_three_or_n_stays_bottom_right_and_grows_upwards`
  (borde derecho e inferior fijos con barra de tareas, el superior sube con N),
  `anchor_position_keeps_negative_origins_inside_the_work_area`,
  `anchor_position_scales_with_dpi_and_clamps_oversized_windows`,
  `resolve_display_picks_the_target_and_falls_back_to_primary`.
- Carreras: `show_intent_survives_n_fast_pushes_and_a_close`,
  `set_window_never_drops_a_pending_intent`,
  `ui::tests::a_push_right_after_the_window_request_is_not_lost` y
  `ui::tests::a_capture_shows_the_toast_instead_of_the_gallery`, que ahora
  exige que el update de la tarjeta vaya antes de `toast.show()`.
- Tema: `switching_dark_and_light_changes_the_surface` (fondo de ventana
  `window_opaque` oscuro en oscuro y claro en claro, tarjeta sin relleno,
  miniatura sobre `surface`).
- Conservadas: pila y tope, 5,5 s suelto / fijo en sesión, hover, acciones,
  miniaturas acotadas y accesibilidad (`role="img"`, etiqueta, sin botones).

## Capturas headless (`CAPTURADOR_SHOT=toast`)

En `%TEMP%\opencode\toast-visual-01` (no se tocaron `docs/capturas` ni preferencias):

| Archivo | Antes (exe 18:25) | Después (build nuevo) |
|---|---|---|
| uno, oscuro | `antes-uno.png` 728×192 | `despues-uno.png` 728×464 |
| tres, oscuro | `antes-tres.png` 728×608 | `despues-tres.png` 728×1424 |
| uno, claro | `antes-claro.png` 728×192 | `despues-claro.png` 728×464 |
| tres, claro | — | `despues-claro-tres.png` 728×1424 |

Muestreo de píxeles del fondo (4,4): oscuro R17 G19 B26 (`window_opaque`) y
claro R252 G251 B248, igual que antes: el fondo de ventana es el token del
tema. La diferencia es el contenido: antes cada tarjeta era una banda de
364×96 con una miniatura de 64×64; después cada tarjeta es la miniatura a
352×220 con 6 pt de aire.

## Verificación única del lote

- `cargo check --locked --tests`: **OK** (exit 0, sin errores; 40 warnings
  preexistentes del binario de pruebas).
- `cargo test --locked`: **787 passed, 0 failed, 3 ignored** en 2,58 s.
- `cargo build --locked` (debug): la compilación y el enlazado terminan (186
  warnings), pero **falla al instalar el exe**: `failed to remove file
  target\debug\capturador.exe` → `Acceso denegado (os error 5)`, porque una
  instancia del usuario (PID 4864) tiene `capturador.exe` en uso. No se mató
  ni se reintentó en bucle.
  - `target\debug\capturador.exe` (el que sigue en su sitio):
    **2026-12-09 18:25:38, 81.298.432 bytes** (build anterior).
  - Binario nuevo producido por ese build (usado para las capturas
    «después»): `target\debug\build\capturador\23554d9b693641f5\out\capturador.exe`,
    **2026-12-09 19:19:42, 125.479.936 bytes**.

## Pendientes

- Cerrar la instancia en marcha y repetir `cargo build --locked` para dejar el
  exe nuevo en `target\debug\capturador.exe`. Mientras siga abierta, Windows
  no deja reemplazarlo.
- Comprobación manual en ventana real (no automatizable aquí): anclaje exacto
  abajo-derecha con barra de tareas, crecimiento hacia arriba con 1/3/4 avisos,
  DPI por monitor, foco intacto y tema claro/oscuro nativo. La aritmética, el
  layout headless y la decisión están cubiertos por pruebas.
