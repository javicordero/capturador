# SIZE-01 — Tamaño de cliente exacto en ventanas sin marco

**Hecho:** panel, HUD y pin ajustan su cliente en píxeles reales con el no-cliente medido de
cada ventana, sin tocar `rune` ni `Cargo.toml`. `cargo test --locked`: 607 pasan, 0 fallan, 3
ignoradas; `check --locked`, `check --locked --features ocr` y `build --locked`: OK. Sin
release, sin ejecutar la app, sin registro.

## Helper (`src/platform.rs:388-509`)

- `dpi_scale` (`:388`) dpi→escala, 0→96; `client_pixels` (`:394`) puntos→px con el redondeo de
  Rune (`273·1,75 = 477,75 → 478`) y mínimo 1; `non_client_size` (`:405`) **delta real**
  exterior−cliente de esa ventana, acotado a ≥0 (borderless 0, con marco 24×64 px a 168 dpi);
  `plan_client_fit` (`:412`) exterior = cliente pedido + delta, o `None` si ya es exacto.
- `pub fn fit_client_size(&WindowHandle, w_pt, h_pt) -> Result<(), String>` (`:451`):
  `GetClientRect`+`GetWindowRect`+`GetDpiForWindow`, `SetWindowPos` con
  `SWP_NOMOVE|SWP_NOZORDER|SWP_NOACTIVATE|SWP_NOOWNERZORDER` (no mueve ni roba foco), no-op si
  está minimizada/maximizada, `unsafe` confinado con SAFETY, todo error como `Err(String)`, sin
  pánicos.
- **Idempotente** porque el objetivo sale del delta medido de la propia ventana: si el cliente ya
  mide lo pedido, `plan_client_fit` es `None` y no hay `SetWindowPos`. Aplicarlo dos veces no
  cambia nada, y si Rune corrige `placement.rs` este helper pasa a no-op sin cambios aquí.

## Sitios corregidos

- Panel, `on_created` (`src/ui.rs:2661`): `sync_panel_height()` tras `place_panel()`.
- Panel, resize (`src/ui.rs:1274-1282`): `panel.resize(...)` → fit con `panel_window_height()`
  (660×230; 660×273 con banda). Cubre `Show` (`:1213`), `refresh_printscreen` (`:1330`) y
  `toggle_panel_secondary` (`:1555-1564`, `tx.resize_window` fuera; firma pública igual, el
  parámetro pasa a `_tx`).
- Panel, posición: `place_panel` (`:1309-1333`) se conserva, pero encola un `update` que
  re-aplica el fit después (`:1332`): un `place` de Rune lleva su tamaño cacheado y lo deshacía.
- Panel, red de seguridad (`src/ui.rs:2417-2420`, enganchada en `:2454`): `on_window_geometry`
  re-aplica el fit cuando el sistema cambia el tamaño aplicado (creación, DPI, banda); no-op si
  ya coincide, se estabiliza en una muestra.
- HUD, `on_created` (`src/ui.rs:2673`): fit a `HUD_SIZE` (`:46`), usada también por su spec
  (`:2437`) y su ventana fija (`:2459`, `:2471`).
- Pin (`src/pin_runtime.rs:243-248`): fit a `PIN_SIZE` (`:132`, 440×310) en el `on_created` de
  `pinned_window_with`.

## No cubierto (a propósito)

- `src/pin.rs:374` conserva el literal `(440.0, 310.0)` de su `AppSpec`: no es mi archivo y el pin no tiene `on_created` allí. `PIN_SIZE` lo replica con prueba; su dueño debería usarlo.
- HUD y pin sin `on_window_geometry`: el pin lo redimensiona el usuario (el hook pelearía con su
  arrastre) y el HUD recibe su `place` mucho después de crearse, con el viewport ya correcto.
- Ventanas con marco (Ajustes, galería, editor): su delta real ya es correcto; el fit es no-op.

## Pruebas añadidas

`src/platform.rs:674+`, aritmética pura sin abrir ventanas: puntos→px a 96 y 168 dpi con
`PANEL_SIZE` (660×230→1155×403), banda 273→478, delta 0 de PNL-05 (1179×542→1155×478),
idempotencia (cliente exacto ⇒ `None`), marco 24×64 con su no-op, medidas negativas acotadas.
`src/pin_runtime.rs:490+`: `PIN_SIZE == (440, 310)`.

## Pendiente de comprobar (hub, demo a 175 %)

1. Cliente real del panel: **660×273** con banda (1155×478 px a 168 dpi) y 660×230 sin ella; el
   vacío bajo el estado debe quedar en ~15 pt (PNL-04).
2. HUD 350×84 pt (613×147 px) y pin 440×310 pt en su primera apertura.
3. Confirmar que el ajuste diferido tras `place_panel` (los `update` encolados se drenan después del `place`) deja el panel bien a la primera, sin salto visible.