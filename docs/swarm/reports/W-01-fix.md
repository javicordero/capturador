# W-01 — Overlay del selector de ventana transparente al ratón (corregido a nivel de código)

## Causa (confirmada por RT-region-12)
`pick_window()` creaba el overlay `WS_EX_LAYERED` y lo configuraba con
`SetLayeredWindowAttributes(hwnd, magenta, 255, LWA_COLORKEY)`. Windows hace
hit-test por píxel en ventanas layered: los píxeles color-key (y los de alpha 0)
son click-through. Resultado: no llegaban `WM_MOUSEMOVE`/`WM_LBUTTONDOWN`, no
había marco hover y el clic activaba la app de debajo.

## Corrección aplicada (`src/capture_modes.rs`)
- Se elimina el color-key. El overlay se presenta con `UpdateLayeredWindow`
  (`ULW_ALPHA`) sobre una superficie DIB 32-bpp BGRA premultiplicada
  (`PickerSurface`), con:
  - velo de alpha 1 (0,4 %, imperceptible) en todo el cliente → todo píxel
    recibe ratón (`alpha != 0`),
  - marco hover a alpha 255 (cian opaco).
- `PICKER_VEIL_ALPHA = 1`; `premultiplied_pixel()` y
  `pixel_receives_mouse_events()` documentan y prueban la semántica.
- `set_frame()` borra el anillo anterior y dibuja el nuevo; `present()` sube la
  superficie. Solo se repinta el marco que cambia.
- `WM_PAINT` ahora solo re-presenta la superficie (`repaint_picker`), sin
  pintado GDI con color-key.
- Hover inicial tras activar el overlay (`update_hover`), cerrando también W-09.
- Se conservan las validaciones y teardown existentes: fallo de presentación es
  `Err` duro, nunca `Ok(None)`; cancelación idempotente; restauración condicional
  de foco/captura/cursor.

## Pruebas
- `cargo test`: 259 pruebas, 0 fallos.
- `cargo test --features ocr`: 284 pruebas, 0 fallos.
- Pruebas unitarias nuevas: píxeles del picker siempre hit-testables,
  premultiplicación, `is_skippable` con `shell`.

## Límite / pendiente
La verificación real de que el ratón llega al overlay y el clic no se filtra a
la app destino requiere sesión interactiva con entrada sintética, que no está
permitida en este entorno. **W-01 queda corregido por diseño y pruebas puras,
pendiente de prueba manual.** F1-01 (parpadeo) sigue abierto: no se marca
resuelto.

## Prueba manual sugerida
1. `cargo run --locked` → elegir modo Ventana (Impr Pant).
2. Comprobar que aparece marco cian al pasar el ratón sobre ventanas.
3. Clic en una ventana: debe seleccionarla y capturarla; la app de debajo no
   debe recibir el clic.
4. Escape cancela; el escritorio/barra de tareas no seleccionan el escritorio
   completo (W-03 ya cubierto por filtro de clases shell).
