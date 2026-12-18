# F1-01 (parpadeo) + «no captura el recuadro» — correcciones y evidencia

- **Alcance:** `src/capture.rs` y `src/capture_modes.rs` (único escritor). Este informe es el
  único archivo nuevo. `src/ui.rs` se leyó (solo lectura) para el guard de secuencia.
- **Método:** lectura de código, refactor puro y `cargo check`/`cargo test` reales. **No** se
  crearon ventanas ni objetos GDI en las pruebas nuevas, no se sintetizó entrada y no se
  ejecutó el binario.
- **Causa confirmada:** solo las de código. El defecto **F1-01** y el de **«no captura el
  recuadro»** quedan **ABIERTOS**: la validación final con ratón es manual y no se ha hecho.

## 1. Compilación y pruebas (resultado real)

PowerShell desde la raíz del repo, con
`$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"`:

| Comando | Resultado |
|---|---|
| `cargo check --locked` | **OK**, exit 0 (solo warnings de dead-code de otros módulos y de este) |
| `cargo test --locked` (final) | **282 passed; 0 failed** |

Nota de concurrencia: el primer `cargo test` falló al compilar el binario de test por un
error ajeno en `src/view.rs` (`field panel of struct ui::Hud is private`), que otro worker
corrigió mientras yo corría los míos. No edité ese archivo. El resultado final es la tabla.

Pruebas que tocan estos archivos: todas las `capture::tests::*` y
`capture::capture_modes::tests::*` en verde, incluidas las 6 nuevas y la reescrita.

## 2. Causas encontradas y cambios

### 2.1 Edición parcial rota (compilación)

`cancel_is_idempotent_and_keeps_a_completed_selection` construía `OverlayState` sin el campo
nuevo `buffer` → `E0063`. Corregido con `buffer: PaintBuffer::empty()` y, de paso, el literal
duplicado se sustituye por el helper `test_overlay_state()`.

### 2.2 Primer frame vacío antes del primer pintado (F1-01 H1)

Es la hipótesis H1 de `docs/plan.md` y RT-region-18 H1, y está confirmada **por lectura de
código**, no por medición:

- La ventana se crea **oculta** (`WS_POPUP`, sin `WS_VISIBLE`), la clase no tiene
  `hbrBackground` y `WM_ERASEBKGND` devuelve `1` sin borrar.
- El código anterior hacía `ShowWindow(SW_SHOW)` + activación **antes** de
  `InvalidateRect(NULL)`/`UpdateWindow`.

Por tanto DWM puede componer ≥1 frame de superficie vacía/indefinida entre el `Show` y el
primer `WM_PAINT`. Cambio aplicado en `run_overlay`:

1. Tras `CreateWindowExW`, se compone **todo el cliente** en el back buffer y se pinta con
   `GetDC(hwnd)` + una sola pasada `paint(hdc, ctx_ptr, cliente completo)` + `ReleaseDC`,
   **antes** de `ShowWindow`.
2. Si ese pintado falla es un `Err` duro (`"overlay: failed to paint the first frame"`), nunca
   una cancelación silenciosa, y se hace teardown seguro.
3. Se extrajo `abort_overlay(hwnd, ctx, prev_foreground, prev_focus, prev_cursor)`, que
   centraliza el teardown de las rutas que no llegan al bucle modal (fallo de primer pintado y
   fallo de activación). Conserva el orden y la semántica existentes: `release_capture_if_ours`,
   muestrear foreground/foco **antes** de `DestroyWindow`, restaurar solo si el overlay aún los
   tenía, restaurar la forma del cursor y reclamar el `Box` una sola vez.
4. La comprobación de activación posterior (`GetForegroundWindow()==hwnd || GetFocus()==hwnd`)
   se mantiene sin cambios.

Esto **no** cierra F1-01: quedan H2 (dead air), H3 (BitBlt no atómico), H4 (`DwmFlush`), H5
(activación) y la animación z-order. La corrección elimina la contribución del frame vacío.

### 2.3 El recorte de producción no era el que se probaba

Hallazgo previo RT15-01 (Alta): `crop_dib_bgra_to_rgba` era la única ruta de producción y las
pruebas ejercitaban una copia test-only (`crop_rgba`). Refactor en `capture.rs`:

- `crop_bgra_to_rgba(src: &[u8], src_width, src_height, rect)` es ahora la **única**
  implementación: segura, con validación exacta de longitud, rect vacío/invertido/negativo/
  fuera de límites, stride `w*4`, orden BGRX→RGBA y alfa forzado a 255.
- `crop_dib_bgra_to_rgba(dib, rect)` solo convierte los bits del DIB en un slice y delega
  (misma firma pública dentro del crate, usada por `capture_modes::capture_screen_rect`).

### 2.4 Decisión de `WM_LBUTTONUP` extraída y probada

`drag_outcome(selecting, already_done, anchor, release, origin, width, height) -> Option<Outcome>`
concentra la decisión del botón izquierdo (ignorar releases obsoletos, cancelar un clic sin
arrastre, normalizar/clamp un arrastre real). El `WM_LBUTTONUP` la usa tal cual; el orden de
escritura (`current`, `selecting=false`, `outcome`, `done=true`) y el `ReleaseCapture`
reentrante posterior no cambian.

## 3. Bug «no captura lo del recuadro»: investigación

### Comprobado (sin defecto confirmado)

- **Geometría y origen virtual:** `selection_rect_client` resta `origin` (i32 saturante) antes
  de normalizar y recortar a `[0,width]×[0,height]`; el overlay se crea en `origin` con el
  tamaño del escritorio virtual. El DIB se captura con `BitBlt` desde el DC de pantalla en
  `origin`, así que cliente (0,0) = `origin`. Consistente, sin escalado DPI
  (`ensure_per_monitor_v2()?` se comprueba antes de leer monitores y métricas).
- **Recorte DIB→RGBA:** filas top-down (`biHeight` negativo), stride `w*4`, R←byte 2, G←byte 1,
  B←byte 0, alfa 255; el rect se valida dentro del DIB. Un rect vacío/negativo/invertido/fuera
  es `Err`, nunca una imagen truncada o desplazada.
- **Huecos de monitor:** `mask_monitor_holes` trabaja en coordenadas de pantalla con origen
  negativo; píxeles sin monitor ⇒ negro opaco.
- **Snapshot antes del overlay:** `select_region_impl` captura el escritorio y solo después crea
  la ventana; el propio overlay no puede salir en la imagen.
- **Rect final:** es el punto de *release* (`GetCursorPos` en `WM_LBUTTONUP`), no el último
  `WM_MOUSEMOVE`. En un arrastre normal coinciden; puede haber un desfase de pocos píxeles si
  el último move se coalesce (documentado y fijado en la prueba
  `drawn_selection_matches_the_rectangle_captured_on_release`).
- **Idempotencia/teardown:** `cancel()` no pisa `Selected`; `WM_CAPTURECHANGED` durante el
  `ReleaseCapture` del `WM_LBUTTONUP` reentra con `done=true` y no cancela.
- **Guard de secuencia del portapapeles** (`ui.rs` + `clipboard.rs`): `sequence()` se toma
  antes de abrir el selector y `transfer` aborta si la secuencia cambió. Solo puede impedir
  publicar (con mensaje explícito «Otro programa cambió el portapapeles»), **nunca** publicar
  una imagen de otra región. No es causa de «captura mal recortada».
- **W-01 (`PickerSurface`):** `set_frame` devuelve la unión del anillo anterior y el nuevo
  (helper puro `frame_change_dirty`, con prueba) y `present` la sube con
  `UpdateLayeredWindowIndirect` + `prcDirty`. La aritmética es correcta por prueba; que
  `prcDirty` limite de verdad la subida es comportamiento en runtime no verificado.

### No confirmado: mecanismos candidatos (requieren prueba manual)

No encontré un defecto de contenido reproducible, así que no inventé una corrección. Los
candidatos, con su discriminador:

1. **Cancelación espuria por `WM_ACTIVATE(WA_INACTIVE)` durante la apertura** (RT05-05;
   `WM_ACTIVATE` en `capture.rs`). Si ShowWindow/SetForegroundWindow entregan un WA_INACTIVE
   transitorio, `cancel()` fija `done=true` y el bucle modal no llega a correr: se ve un
   destello y el mensaje «Captura cancelada». Discriminador: contar mensajes/motivo de teardown
   en los primeros 500 ms, y ver si el overlay se cierra solo.
2. **`WM_DPICHANGED` al mostrar en monitores de DPI mixto.** El handler cancela por contrato
   (la geometría congelada puede ser obsoleta). Si Windows lo entrega al abrir una ventana
   grande entre monitores de DPI distinto, la captura de región se cancelaría siempre en esas
   configuraciones. Discriminador: prueba con monitores a 100 % y 150 %, registro del mensaje.
3. **`SetCapture` no comprobado** (RT05-04). Si fallara, soltar fuera del cliente no llegaría
   al overlay y el arrastre quedaría «pegado». Discriminador: `GetCapture()==hwnd` tras el
   press en un build de diagnóstico.
4. **Desfase entre el último frame pintado y el rect de release** (véase arriba).
5. **Doble pintado de apertura:** al primer frame pre-show le sigue el
   `InvalidateRect(NULL)`+`UpdateWindow` existente (dos `BitBlt` de frame completo). Es coste
   (H2, dead air), no corrección; no se ha quitado para no alterar el orden actual.

### Pruebas añadidas (`capture.rs`, puras, sin Win32 ni GDI)

- `crop_bgra_to_rgba_crops_and_converts_only_selection` (reescrita sobre la ruta real).
- `crop_bgra_to_rgba_rejects_bad_buffers_and_rectangles`.
- `crop_pipeline_negative_virtual_origin_reverse_drag_maps_bytes_exactly`: DIB sintético,
  origen `(-5,-3)`, arrastre inverso de pantalla `(1,2)` a `(-4,-2)`, recorte 5×4 y verificación
  **byte a byte** de cada píxel RGBA.
- `crop_pipeline_clamps_drag_leaving_the_virtual_desktop`.
- `crop_pipeline_masks_monitor_holes_before_cropping_with_negative_origin`.
- `drag_outcome_ignores_stale_releases_and_normalizes_real_drags`.
- `drawn_selection_matches_the_rectangle_captured_on_release`.

## 4. Riesgos

- `UpdateLayeredWindowIndirect` con `psize` y `prcDirty` a la vez: si Windows ignorase
  `prcDirty`, no habría error, solo se subiría de más (el parpadeo no empeora por ello).
- La pintura pre-show depende de que la superficie GDI de una ventana oculta se conserve al
  mostrarla (comportamiento estándar de DWM); no se verificó en runtime.
- Memoria: el back buffer reutilizable puede llegar a un frame completo; la documentación del
  módulo se actualizó a ~`5*w*h*4` en el peor caso agregado (antes decía `4*w*h*4`).
- Código muerto heredado en `capture_modes.rs` (`HOVER_FRAME_PAD`, `inflate_rect`,
  `hover_client_rect`, solo usados por su test) deja warnings; no se tocó para no reducir
  cobertura en esta tarea.

## 5. Pendiente de prueba manual (con ratón)

- **F1-01:** abrir el selector con el ratón quieto y moviéndolo; comprobar que desaparece el
  frame vacío inicial y que no hay parpadeo por movimiento. Repetir con panel minimizado/
  visible, `dev`/`release`, monitores con hueco/origen negativo/DPI mixto y refrescos distintos.
  Instrumentar `QueryPerformanceCounter` (`hide→flush→snapshot→dim→create→show→activate→primer
  WM_PAINT`) y contar mensajes/motivo de teardown según `docs/plan.md` y RT-region-18.
- **«No captura el recuadro»:** en un sistema con monitores de DPI mixto y origen negativo,
  arrastrar en las cuatro direcciones cruzando el *seam*; pegar el resultado y comprobar que el
  contenido coincide con lo que se vio dentro del marco. Si el overlay se cerrara solo,
  registrar si fue cancelación (mensaje) o error, y si hubo `WM_DPICHANGED`/`WA_INACTIVE`.
- W-01: que el ratón llegue al picker y que el clic no se filtre (ya era manual desde
  `W-01-fix.md`).

**F1-01 y el bug del recuadro NO se marcan como resueltos: la validación final es manual.**
