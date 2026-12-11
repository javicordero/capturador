# WIN-01-E — Editor recto y opaco

## Cambios por archivo
- **src/editor.rs**
  - `EDITOR_SIZE: (f32, f32) = (952.0, 622.0)` (`editor.rs:127`) y `spec()` lo usa (`editor.rs:132`): el cliente coincide con el contenido, sin aire muerto. Antes la spec era 980×650 con 14 pt de padding por lado; 952 = 980 − 2×14 y 622 = 650 − 2×14.
  - `Look::bg` pasa de `panel_theme::alpha(window_tint, 255)` a `palette.window_opaque` (`editor.rs:854`), el mismo token opaco del panel/HUD/aviso/galería; alfa 1.0 exacto y sin costura con la superficie.
  - Raíz `editor-root` sin `.padding(14.0)` (`editor.rs:1271-1278`): `w_full/h_full`, `gap(9)`, `fill(look.bg)`; borde recto (radio 0 por defecto). No hay tarjeta exterior que redibujar.
  - Prueba nueva `editor_root_is_opaque_straight_and_fills_the_client` (`editor.rs:1481`): `app.size == EDITOR_SIZE`, `root.rect == [0,0,952,622]`, `root.inset == [0;4]`, `radius == 0`, `fill == look(true).bg` y `fill.a == 1.0`.
  - Las dos pruebas de runtime que fijaban 980×650 usan ahora `EDITOR_SIZE` (`editor.rs:2061` y `editor.rs:2123`).
- **src/editor_runtime.rs**
  - `EDITOR_MIN_SIZE` de (720, 520) a **(692, 492)** (`editor_runtime.rs:67`): misma superficie útil que antes, ya sin el marco de 14 pt.
  - `portable_window_options()` (`editor_runtime.rs:77`) con `transparent: false` explícito, borderless, always-on-top, resizable y `min_size: EDITOR_MIN_SIZE`. Ninguna `undecorated_shadow` ni llamada DWM.
  - `windows_options()` (`editor_runtime.rs:93`): tool window, no-activate y exclude-from-capture; sin sombra nativa.
  - `window_options()` compone ambas (`editor_runtime.rs:106`).
  - `fit_window(&WindowHandle)` (`editor_runtime.rs:115`): `platform::fit_client_size(window, EDITOR_SIZE.0, EDITOR_SIZE.1)`, idempotente, para el `on_created` del host.
  - Pruebas: `window_options_are_opaque_without_native_shadow` (`editor_runtime.rs:289`) y `editor_client_measures_the_spec_size_at_175_percent` (`editor_runtime.rs:306`; 952×622 @175 % = 1666×1089 px, mínimo 692×492 @175 % = 1211×861 px).

## Tamaños antes/después
| Elemento | Antes | Después |
|---|---|---|
| Spec headless (`editor::spec`) | 980×650 pt | **952×622 pt** |
| Mínimo de ventana (`EDITOR_MIN_SIZE`) | 720×520 pt | **692×492 pt** |
| Padding exterior de la raíz | 14 pt por lado | **0** |
| Cliente @175 % (spec) | 1715×1138 px (teórico con marco inflado) | **1666×1089 px** |

## Pruebas
- `cargo test --locked editor`: **27 passed, 0 failed** (incluye `editor_root_is_opaque_straight_and_fills_the_client`, `window_options_are_opaque_without_native_shadow` y `editor_client_measures_the_spec_size_at_175_percent`).
- `cargo test --locked`: **727 passed, 0 failed, 3 ignored**.
- No se probó en vivo (DPI nativo, arrastre/redimensión) ni se regeneraron capturas: pendiente manual.

## Handoff a otros workers (no editado por mí)
- `src/ui.rs` crea la ventana del editor con sus propias `WindowOptions` (~3353) y **no** llama a `fit_client_size` para ella. Para cerrar WIN-01 en la app real: añadir `transparent: false` (ya es el defecto), mantener sin `undecorated_shadow` y llamar `editor_runtime::fit_window(&window)` en `on_created`. El test global `no_own_window_is_transparent` de `ui.rs` aún no incluye al editor.
- `docs/capturas/README.md` puede necesitar regenerar la captura headless del editor con el tamaño nuevo.

## Pendiente
- Integración en `ui.rs` (otro worker) y validación visual manual del usuario; sin release ni instalador.
