# FRAME-ROUND-01 · PANEL-COMPACT-01 · TOAST-RIM

Fecha: 2026-12-10. Build final: `cargo build --locked` (debug),
`target\debug\capturador.exe` de **81.419.264 B**, 2026-12-10 01:06:02,
SHA-256 `29E2D01E9A3F1B09A18C5B5161606A45EE8F34E9A670296D0D7136F8EA25E9DB`.
Windows 11 Pro 26H2 (10.0.26300), escala 175 % (DPI 168). Sin release, sin
instalador, sin registro real y sin preferencias reales: las capturas usan
`LOCALAPPDATA` redirigido a `%TEMP%\opencode\...`.

---

## 1. FRAME-ROUND-01 — un único borde redondeado

### Diagnóstico (confirmado con píxeles)

La queja era real en el panel: la raíz `panel-root` rellena **todo** el cliente
con `window_opaque` (cuadrado) y `panel-card`, encima y con el mismo color,
dibuja un borde redondeado a 12 pt. En la ventana nativa se veía el cuadrado
exterior de la raíz bajo la curva de la tarjeta.

Evidencia «antes» (`docs/capturas/frame-round/antes-panel-demo.png`, 1099×347
px = 628×198 pt a 175 %, exe anterior):

| Punto | Color |
|---|---|
| (0,0), (2,2), (8,8), centro del borde | `(252,251,248)` = relleno del panel |
| Mapa 44×34 del vértice | cuadrado: toda la esquina es relleno claro |

El mismo patrón estaba en HUD (`view::hud`: raíz opaca + tarjeta radio 14),
galería (raíz opaca + tarjeta radio 12) y pin (ventana translúcida pero raíz
opaca cuadrada). El aviso no: su raíz no pinta fondo y la ventana es
translúcida, así que su único borde es el de las tarjetas. Ajustes conserva el
marco nativo, que DWM ya redondea.

### Qué hace DWM y por qué no basta

Prueba real en esta máquina con una ventana `WS_POPUP | WS_EX_TOOLWINDOW`
(`DwmSetWindowAttribute` atributo 33 = `DWMWCP_ROUND`, valor 2):

- La llamada devuelve `S_OK` y DWM **sí** redondea la ventana en Windows 11.
- Mapa de píxeles del vértice: curva con antialiasing y radio medido de
  **≈20 px a 175 %** (≈11,4 pt), frente a los 21 px de la tarjeta (12 pt).
- Ese radio es una preferencia del sistema: no hay API para leerlo ni fijarlo,
  así que no se puede garantizar que coincida con la tarjeta en otra escala o
  versión de Windows; y Windows 10 no redondea en absoluto.
- Si se combinan DWM y región, la intersección es la curva **menor** (DWM), y la
  banda entre ambas volvería a verse.

Por eso la ventana sin marco se recorta con una **región Win32** al radio exacto
de la tarjeta, y DWM solo se usa en Ajustes (ventana con marco nativo).

### Cambios

- `src/platform.rs`
  - `region_radius_px(radius_pt, dpi)`: radio físico, redondeado, mínimo 1.
  - `round_region(size, radius_px)`: rectángulo semiabierto (+1) y diámetro 2r.
  - `round_window(window, radius_pt)`: `CreateRoundRectRgn` +
    `SetWindowRgn` sobre el HWND real; después pide
    `DWMWA_BORDER_COLOR = DWMWA_COLOR_NONE` para quitar el borde nativo de 1 px.
    Idempotente y reaplicable tras cada cambio de tamaño/DPI. En el camino de
    error borra la región; en éxito la región pasa a ser del sistema.
  - `request_rounded_corners(window)`: `DWMWA_WINDOW_CORNER_PREFERENCE =
    DWMWCP_ROUND` para ventanas con marco (Ajustes).
- `src/ui.rs`
  - Constantes `PANEL_WINDOW_RADIUS = 12.0`, `HUD_WINDOW_RADIUS = 14.0`,
    `GALLERY_WINDOW_RADIUS = 12.0` (el radio de la tarjeta de cada vista).
  - `sync_panel_height` reaplica `round_window` tras el ajuste exacto de cliente
    (cubre creación, expansión, banda de Impr Pant y cambios de DPI).
  - `on_created` del HUD, galería y Ajustes aplica el redondeo correspondiente.
- `src/pin.rs`: `pin-root` se dibuja con `WINDOW_RADIUS = 12.0` y
  `clip_rounded(WINDOW_RADIUS)`. La ventana del pin ya es translúcida, así que
  las esquinas quedan transparentes sin región nativa.
- `src/toast.rs`: sin cambio de ventana (raíz sin fondo, ventana translúcida:
  no hay cuadrado que quitar).
- `src/gallery.rs`: solo documentación.

### Evidencia «después»

`docs/capturas/frame-round/despues-panel-demo.png` (1001×308 px = 572×176 pt a
175 %, app real con ajuste exacto de cliente):

```
region[kind=3 (COMPLEXREGION) corner=False near(6,6)=True center=True]
px(0,0)=(46,49,69) = escritorio   px(2,2)=(46,49,69)
diagonal: escritorio hasta d=5, borde (221,220,215) en d=6, relleno desde d=7
fila y=0: escritorio hasta x=19, borde desde x=20
```

Es decir: fuera se ve el escritorio, luego **un** borde redondeado y dentro el
relleno. Ya no hay cuadrado exterior.

Otras capturas:

- `despues-ajustes.png` (1424×1184): Ajustes nativo; esquina exterior
  `(12,12,12)` (fuera de la ventana), contenido claro. Sin región (correcto:
  conserva el marco).
- `despues-pin.png` (794×607, modo `CAPTURADOR_SHOT=pin`): esa ruta crea la
  ventana con las opciones por defecto, **no** translúcida, así que la esquina
  no puede enseñar escritorio. La esquina mide `(42,42,42)`, distinto del
  relleno de la raíz `(12,12,12)`: el recorte de `pin-root` deja ver el fondo de
  la ventana en vez del relleno. En la ventana real (translúcida) ese hueco es
  escritorio; la prueba `pin_root_is_rounded...` fija radio y clip.
- `headless-despues/`: panel, modos, HUD, galería, pin, Ajustes y aviso. El
  render headless dibuja la vista, **no** la región nativa: la esquina del panel
  sigue siendo cuadrada ahí por diseño; el recorte solo se ve en ventana real.

### Pruebas

- `platform::tests::rounded_region_radius_scales_with_the_window_dpi`
- `platform::tests::rounded_region_covers_the_whole_window_half_open`
- `ui::tests::opaque_windows_round_at_least_at_the_card_radius`
- `ui::tests::window_creation_keeps_the_native_round_calls` (falla si se retira
  alguna llamada nativa aunque las constantes sigan).
- `pin::tests::pin_root_is_rounded_so_the_window_has_no_square_corners`

### Límites

- La región recorta sin antialiasing (limitación de `SetWindowRgn`). Es la
  única opción que garantiza el radio exacto en todas las versiones; DWM daría
  AA pero con un radio del sistema no controlable.
- El panel reaplica la región en cada evento de geometría; HUD y galería la
  aplican al crearse. Un cambio de DPI en vivo sin reaplicación dejaría la
  región antigua en esas dos ventanas fijas.
- `src/panel_frame.rs` sigue documentando la decisión anterior («ventana
  recta», sin DWM). No está en mi lote de archivos; su dueño debe actualizar
  ese comentario y su prueba `supports_no_rounded_frame_on_any_build`.

---

## 2. PANEL-COMPACT-01 — panel más compacto

### Inventario de medidas (pt)

| Elemento | Antes | Después |
|---|---:|---:|
| `PANEL_SIZE` | 628×198 | **572×176** |
| `PANEL_SIZE_EXPANDED` | 628×248 | **572×208** |
| `PANEL_MIN_SIZE` | 488×178 | **488×160** |
| `CARD_PAD` | 14 | 12 |
| Hueco de la columna de la tarjeta | 9 | 7 |
| `HEADER_HEIGHT` | 28 | 26 |
| Hueco de la cabecera | 8 | 7 |
| Marca (pastilla) | 18, radio 5, icono 11 | 16, radio 4, icono 10 |
| Título «Capturador» | 13/650 | 12,5/650 |
| `icon_button` | 30, icono 16 | 26, icono 14 |
| Botón primario «Capturar» | 34 alto, px 13, hueco 7, icono 16, 12,5/600 | 30, px 11, hueco 6, icono 15, 12/600 |
| Chip de modo/combinar | 28 alto, px 10, hueco 6, icono 14, 11,5 | 26, px 8, hueco 5, icono 13, 11 |
| Insignia de contador | 20 alto, px 8, radio 10, 10,5 | 18, px 7, radio 9, 10 |
| Miniatura | 104×64 | **96×60** |
| Hueco de la tira | 7 | 5 |
| Alto de la tira / tira vacía | 64 | 60 |
| Indicador «+N» | 46×64, 12 | 42×60, 11,5 |
| Hueco de la fila de acciones | 6 | 5 |
| Línea de estado | 16 alto, 10,5 | 14, 10 |
| Banda Impr Pant (`NOTICE_HEIGHT`) | 34 | 30 |
| `NOTICE_EXTRA_HEIGHT` | 43 | **37** |
| Botones de la banda | 22 alto, px 9/6, radio 11, 10,5 | 24, px 8/5, radio 10, 10 |

La altura se deriva del contenido: 12 + 26 + 7 + 60 + 7 + 30 + 7 + 14 + 12 =
**175** (+1 de holgura = 176). La expandida añade el chip (26) y su hueco (7):
**208**. Con banda: **213 / 245**.

### Tira de 5 miniaturas (FULL-14 PNL14-02)

Antes: 5×104 + 4×7 + 7 + 46 = **601** pt en 600 de contenido.
Ahora: 5×96 + 4×5 + 5 + 42 = **547** pt en 548 (572 − 2×12).
La prueba `panel_view::tests::five_thumbnails_plus_more_fit_inside_the_panel`
falla si la tira se sale del relleno o si las tarjetas se solapan.

Las pruebas de layout del panel corren ahora al tamaño real (`PANEL_SIZE`), no
en un viewport más grande: 11 usos de 660×230 y el de 660×280 se cambiaron por
las constantes reales. Se actualizaron las geometrías fijas: cabecera
`42 → 38`, recorte de la banda `28 → 24`, hueco banda/cuerpo `9 → 7`, y los
píxeles de cliente a 175/150 % en `platform.rs` y `ui.rs`.

Como la cabecera cambia, también se actualizaron las constantes espejo de
predicción de `src/panel_click_diag.rs` (no era de mis archivos, pero sus dos
pruebas de layout fallaban por esta compactación; solo cambiaron números:
relleno 14→12, botón 30→26, cabecera 28→26, marca 18→16, hueco 8→7,
título 71,4→68,7 y alto 16,25→15,625).

---

## 3. TOAST-RIM — contorno del vidrio más fino

En `src/toast.rs`:

```rust
/// Grosor del contorno del vidrio, en puntos.
///
/// Token único para afinarlo: lo comparten la tarjeta de captura y la de
/// texto. Antes era `1.0`; `0.75` conserva el contorno visible en claro y en
/// oscuro sin el aspecto de marco grueso que reportó el usuario.
const GLASS_RIM_PT: f32 = 0.75;
```

Las dos llamadas `border_gradient` (tarjeta de captura y tarjeta de texto) usan
el token. Se mantienen el brillo superior (`glass_sheen`) y los colores de
contorno claro/oscuro. Prueba nueva:
`toast::tests::glass_rim_uses_one_thin_documented_token` (rango 0,5 ≤ token < 1
y las dos tarjetas usando el mismo token; la prueba existente de vidrio sigue
comprobando el contorno translúcido y las esquinas redondeadas).

---

## Verificación final del lote

Ejecutada sobre el árbol final:

```
cargo check --locked --tests   -> Finished dev profile in 1.73s (solo warnings previos)
cargo test --locked            -> 837 passed; 0 failed; 3 ignored; finished in 2.07s
cargo build --locked           -> Finished dev profile in 0.41s
```

`target\debug\capturador.exe`: **81.419.264 B**, 2026-12-10 01:06:02,
SHA-256 `29E2D01E9A3F1B09A18C5B5161606A45EE8F34E9A670296D0D7136F8EA25E9DB`.

Un fallo y un reintento único: la primera pasada de `cargo test` dio 2 fallos en
`panel_click_diag` (predicciones de la X y del título) por la cabecera nueva;
tras actualizar sus constantes, la segunda pasada quedó en 837/837.

No hay procesos `capturador` en ejecución al terminar el lote.