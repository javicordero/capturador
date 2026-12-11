# FULL-01 · Captura de región (`capture.rs` + `capture_modes.rs`)

- **Subagente:** FULL-01 (solo lectura). Revisión encargada por la sesión principal.
- **Fecha:** 2026-12-09.
- **Alcance:** flujo completo de `CaptureMode::Region`: overlay, selección, cancelación,
  devolución RGBA, límites de memoria, manejo de errores y restauración de ventanas.
  Se leyeron `src/capture.rs`, `src/capture_modes.rs`, sus `#[cfg(test)] mod tests`, la
  integración en `src/ui.rs` (`start_capture`, restauración) y `src/platform.rs`
  (`CaptureVisibility`), y los informes RG-02, REG-01, RT-region-01…18, F1-01 y REV-01.
- **Modo:** solo lectura estática. No se ejecutó `cargo`, ni pruebas, ni el binario; no se
  tocó ninguna preferencia ni el registro. El único archivo escrito es este informe.
- **Instantánea:** el árbol está sin commitear (`git status`: fuentes `??`). Los números de
  línea de este informe corresponden a la copia leída el 2026-12-09 y pueden desplazarse.
- **Regla de evidencia:** «Comprobado» = hecho verificado en el código leído (aunque el
  impacto en ejecución sea hipotético); «Sospecha» = depende de comportamiento de Windows
  o de una carrera que no se ha reproducido.

## 1. Veredicto

No he encontrado ningún defecto **bloqueante** nuevo en el flujo de región. La estructura es
sólida: una sola ruta de recorte de producción, aritmética con saturación y `checked_*`,
cancelación idempotente que nunca pisa una selección ya completada, teardown con orden
explícito y liberación RAII de GDI. Los hallazgos son: dos riesgos de corrección condicionados
a comportamiento de Windows (coherencia de geometría y verificación de activación), un grupo
de defectos de robustez/rendimiento ya conocidos por informes anteriores que **siguen
presentes**, y varias pruebas que aparentan más de lo que prueban.

## 2. Flujo revisado (anclas)

| Paso | Ancla | Nota |
|---|---|---|
| Ocultar superficies propias | `src/ui.rs:2571-2580`, `src/platform.rs:547-566` | El panel/HUD/galería se ocultan antes del snapshot; rollback si falla un hide. |
| Flush de composición | `src/ui.rs:2605-2606`, `src/platform.rs:648-658` | `DwmFlush` en el hilo worker, no en el de UI. |
| Despacho del modo | `src/capture_modes.rs:163-165` | `Region` delega en `super::select_region()`: no hay segunda ruta. |
| PMv2 | `src/capture.rs:1334-1365`, `:2514-2519` | `ensure_per_monitor_v2()?`; ahora el `Err` sí se propaga (antes se descartaba). |
| Virtual bounds + presupuesto | `src/capture.rs:2521-2554` | `i32` con signo; `u32` de salida; 128 MiB por DIB. |
| Snapshot | `src/capture.rs:1679-1731` | `BitBlt` a DIB BGRX top-down; `GdiFlush`; máscara de huecos en el DIB original. |
| Overlay congelado | `src/capture.rs:2615-2740` | Copia + atenuado, recursos, clase, ventana `WS_POPUP` topmost del tamaño virtual. |
| Primer frame antes de mostrar | `src/capture.rs:2756-2781` | Compone todo el cliente en back buffer y lo blitea con `GetDC` antes de `ShowWindow` (fix F1-01 H1). |
| Mostrar/activar | `src/capture.rs:2786-2803` | `ShowWindow`, `SetWindowPos`, `SetForegroundWindow`, `SetFocus`, chequeo OR. |
| Bucle modal | `src/capture.rs:2820-2853` | Descarta `WM_HOTKEY` anidado; re-publica `WM_QUIT`. |
| Selección | `src/capture.rs:2316-2417` | Ancla/release por `GetCursorPos`; rect final del release normalizado y clampado. |
| Cancelación | `src/capture.rs:1916-1928` y handlers `:2418-2479` | Idempotente por `done`. |
| Devolución RGBA | `src/capture.rs:1756-1768` → `:562-575` → `:585-642` | Única conversión BGRX→RGBA opaca, solo el rect seleccionado. |
| Teardown/restauración | `src/capture.rs:2857-2911`, `src/ui.rs:2609-2621` | Muestrea foreground/foco antes de `DestroyWindow`; restaura solo si el overlay aún los tenía. |

## 3. Hallazgos

| ID | Tipo | Severidad | Archivo:línea | Resumen |
|---|---|---|---|---|
| FULL01-R-01 | Sospecha | importante | `src/capture.rs:2521-2537`, `:2556`, `:1721-1727` | `GetSystemMetrics` y `EnumDisplayMonitors` no se contrastan; si discrepan, la máscara de huecos puede ennegrecer contenido real o desalinearse. |
| FULL01-R-02 | Sospecha | importante | `src/capture.rs:2793-2803` | La activación se acepta con solo `GetFocus()`, que es por cola de hilo: se puede abrir el overlay sin primer plano y sin Escape. |
| FULL01-R-03 | Comprobado | menor | `src/capture.rs:503-537`, `:521-522`, `:1721-1727` | `mask_monitor_holes` es O(ancho×alto×monitores), por píxel, tras una segunda pasada completa; además hay una variable muerta. |
| FULL01-R-04 | Comprobado | menor | `src/capture.rs:1655-1668` | Una enumeración de monitores parcial se usa como completa: puede ennegrecer zonas de pantalla válidas. |
| FULL01-R-05 | Comprobado | menor | `src/capture.rs:2326-2327` | `SetCapture` no se comprueba: si falla, el arrastre fuera del cliente se pierde y queda «pegado» hasta Escape. |
| FULL01-R-06 | Comprobado | menor | `src/capture.rs:2723-2911` (`:2877`, `:2899`), `:2585-2613`, `:2277-2307` | Sin guard RAII entre `CreateWindowExW` y el teardown; `DestroyWindow` no se comprueba antes de liberar el contexto; un pánico en `WM_PAINT` salta `EndPaint`. |
| FULL01-R-07 | Comprobado | menor | `src/capture.rs:2490-2503`, `:1521-1587`, `:619-627` | El presupuesto es por DIB, no agregado; el back buffer nunca decrece; la `Vec` de salida no es fallible. |
| FULL01-R-08 | Comprobado | menor | `src/capture.rs:2829-2855`, `:2842-2847` | El re-post de `WM_QUIT` ocurre en la cola del hilo worker, que muere al terminar; estado `received_quit*` y `nested_hotkeys_discarded` sin uso real. |
| FULL01-R-09 | Comprobado | menor | `src/capture.rs:2763-2781`, `:2805-2806` | Tras pintar el primer frame completo antes de mostrar, se invalida y repinta todo otra vez: doble coste de apertura. |
| FULL01-R-10 | Comprobado | menor | `src/capture.rs:2317-2322`, `:2333-2334`, `:2368-2369` | Se usa `GetCursorPos` en el handler en vez del `lParam` del mensaje (G-06): ancla/release pueden diferir del clic real. |
| FULL01-R-11 | Comprobado | menor | `src/capture.rs:12-15` vs `:1712-1714`, `:2644-2646`, `:2302-2305`; `:726-741` | El contrato dice `Ok(None)` ante «BitBlt failure» pero el snapshot y la copia atenuada devuelven `Err`; el doc/`allow(dead_code)` de `encode_capture_png` está obsoleto. |
| FULL01-R-12 | Comprobado | menor | `src/capture.rs:3525-3534`; `src/capture_modes.rs:1813-1828`, `:2286-2293`, `:2434-2464`, `:2470-2512`, `:2517-2538`, `:2686-2727`, `:2768-2833` | Pruebas vacuas, tautológicas o divergentes de la ruta de producción. |
| FULL01-R-13 | Comprobado | menor | `src/capture.rs:562-565`, `:515-520`; sin cobertura `:1989-2098`, `:2217-2911` | Ramas de error y todo el wndproc/bucle/teardown/paint sin prueba (RT-region-15 RT15-05 sigue vigente). |
| FULL01-R-14 | Sospecha | menor | `src/capture.rs:2468-2473` | Un `WM_DPICHANGED` al abrir el overlay multi-monitor cancelaría la captura; no reproducido (RT-region-02 D-09). |

### FULL01-R-01 · Coherencia entre métricas de escritorio y monitores (importante, Sospecha)

- **Evidencia:** `select_region_impl` enumera monitores (`src/capture.rs:2521`) y por
  separado lee `SM_X/Y/CX/CYVIRTUALSCREEN` (`:2530-2537`) para fijar `origin` y tamaño
  (`:2556`). Esos valores alimentan el snapshot y la máscara (`capture_virtual_desktop`,
  `:1679-1731`: `virtual_screen_has_holes` en `:1721`, `mask_monitor_holes` en `:1727`).
  Nada compara ambas fuentes. La documentación de Microsoft desaconseja `GetSystemMetrics`
  en hilos per-monitor DPI-aware.
- **Por qué importa:** si discrepan (virtualización DPI, hotplug entre las dos llamadas,
  monitores parciales), la máscara se aplica en coordenadas que no corresponden al
  rectángulo capturado. El peor caso es ennegrecer franjas de contenido real (o todo el
  overlay si el rectángulo métrico queda desplazado respecto a la unión de monitores);
  el otro es dejar huecos sin enmascarar.
- **Propuesta:** derivar `origin/width/height` de la unión de `monitors` cuando no esté
  vacía y usar `GetSystemMetrics` solo como respaldo; o contrastar ambos y devolver `Err`
  (falla cerrada) si no coinciden. Referencia: RT-region-08 H-02, REG-01 §4, T-7.

### FULL01-R-02 · Activación aceptada con solo foco (importante, Sospecha)

- **Evidencia:** `let activated = GetForegroundWindow() == hwnd || GetFocus() == hwnd;`
  (`src/capture.rs:2793`). Si `activated` es falso se aborta con `Err` (`:2797-2803`).
  `GetFocus`/`SetFocus` operan sobre la cola de mensajes del hilo que llama; el overlay vive
  en el hilo worker de captura, no en el hilo de UI.
- **Por qué importa:** `SetFocus(hwnd)` puede tener éxito dentro del hilo worker aunque
  `SetForegroundWindow` sea denegado. Entonces el chequeo OR da verdadero, el overlay se
  queda abierto pero el teclado sigue en la app anterior: **Escape no llega**. El contrato
  (`src/capture.rs:21-22`) promete justo lo contrario («Failed activation at open returns
  `Err`, not an unkillable overlay»). El ratón sí funciona (el overlay es topmost), así que
  no es inutilizable, pero se incumple una propiedad declarada.
- **Propuesta:** exigir `GetForegroundWindow() == hwnd` para considerar la activación
  exitosa; registrar `GetFocus() == hwnd` solo como diagnóstico. Si solo hay foco, tratar
  como fallo (teardown + `Err`) o como cancelación documentada, y no dejar el cursor cruz.
  Referencia: RT-region-06 FG-02, REV-01 §3, RT-region-18 H5.

### FULL01-R-03 · `mask_monitor_holes` O(w·h·m) y doble pasada (menor, Comprobado)

- **Evidencia:** `mask_monitor_holes` recorre cada píxel y, dentro, cada monitor con
  `monitors.iter().any(...)` (`src/capture.rs:523-536`). Antes, `virtual_screen_has_holes`
  (`:443-495`) ya recorrió fila a fila el mismo rectángulo para decidir si hay huecos
  (`:1721`). Queda código muerto: `let width_i64 = ...; let _ = width_i64;` (`:521-522`).
- **Impacto:** en escritorios grandes con huecos (el caso real de monitores de alturas
  distintas u orientaciones mixtas) es una pasada escalar antes de crear el overlay. En
  `dev` puede ser de cientos de ms; en release es menor pero evitable. No altera píxeles.
- **Propuesta:** reutilizar el cálculo por tramos de `virtual_screen_has_holes` para rellenar
  solo los tramos no cubiertos por fila (o fusionar detección y máscara en una sola pasada),
  y borrar `width_i64`. Referencia: RT-region-08 H-03, RT-region-16 P6.

### FULL01-R-04 · Enumeración parcial de monitores usada como completa (menor, Comprobado)

- **Evidencia:** `monitor_rects()` (`src/capture.rs:1655-1668`) devuelve lo acumulado incluso
  si `EnumDisplayMonitors` devuelve 0; el propio comentario dice «possibly partial; we
  return what we got». `mask_monitor_holes` trata esa lista como cobertura conocida.
- **Impacto:** si la enumeración falla a medias, las zonas de los monitores que faltan se
  consideran huecos y se pintan de negro opaco: contenido real perdido en el PNG. Es
  preferible no enmascarar (el `BitBlt` ya trae el contenido de los monitores reales) que
  enmascarar con datos incompletos.
- **Propuesta:** en `monitor_rects`, si `ok == 0` devolver `Vec::new()` (huecos desconocidos,
  la máscara es no-op) o devolver un `Option<Vec<RectI>>` que distinga «sin monitores» de
  «enumeración fallida». Añadir prueba con un callback inyectado que simule fallo parcial.
  Referencia: RT-region-08 H-04.

### FULL01-R-05 · `SetCapture` sin comprobar (menor, Comprobado)

- **Evidencia:** `WM_LBUTTONDOWN` hace `SetCapture(hwnd)` y descarta el resultado
  (`src/capture.rs:2326-2327`). `SetCapture` devuelve la ventana que tenía la captura, y si
  otra ventana/hilo la conserva, la nuestra no la obtiene.
- **Impacto:** sin captura, al salir del cliente se dejan de recibir `WM_MOUSEMOVE` y
  `WM_LBUTTONUP`; el arrastre queda «pegado» (sin repintar) hasta que el usuario pulse
  Escape o vuelva a entrar en la ventana y suelte. No corrompe la imagen.
- **Propuesta:** tras `SetCapture`, comprobar `GetCapture() == hwnd`; si no, cancelar con
  motivo (`cancel_ctx_with(ctx_ptr, "capture-failed")`) y liberar. Referencia: RT-region-05,
  F1-01 §3 candidato 3.

### FULL01-R-06 · Teardown sin guard RAII y `DestroyWindow` sin comprobar (menor, Comprobado)

- **Evidencia:** entre `Box::into_raw` (`src/capture.rs:2723`) y `Box::from_raw`
  (`:2899`) no hay un guard que en `Drop` destruya la ventana y recupere el contexto. En el
  teardown se llama `DestroyWindow(hwnd_teardown)` sin comprobar el retorno (`:2877`) y
  después se libera el `Box` (`:2899`). `abort_overlay` hace lo mismo (`:2598-2612`). Un
  pánico en `WM_PAINT` (capturado por `catch_unwind`, `:2205-2223`) salta `EndPaint`
  (`:2301`) y puede dejar el `HFONT` seleccionado en el DC de pintura; su `DeleteObject`
  posterior falla y se filtra.
- **Impacto:** solo ante pánico o fallo de `DestroyWindow`; en ese caso la ventana podría
  seguir viva con `GWLP_USERDATA` apuntando a memoria liberada (o con handles GDI ya
  borrados), es decir UAF potencial. Es robustez, no un fallo del camino normal.
- **Propuesta:** un guard `OverlayGuard { hwnd, ctx: *mut OverlayState }` con `Drop` que
  libere captura, destruya la ventana (si sigue viva) y recupere el `Box`; comprobar el
  retorno de `DestroyWindow` antes de liberar; garantizar `EndPaint` con un guard
  (`PaintGuard`) o cerrando el par en un `Drop`. Referencia: RT-region-03 GDI-04,
  RT-region-10, REV-01 §5.

### FULL01-R-07 · Memoria agregada y back buffer que no decrece (menor, Comprobado)

- **Evidencia:** `MAX_SNAPSHOT_BYTES = 128 MiB` se aplica **por** DIB (`src/capture.rs:2490-2503`).
  Conviven el DIB original, el atenuado, el back buffer (`PaintBuffer::ensure`,
  `:1542-1586`; crece al mayor rect sucio y «never shrinks», `:1521`) y la salida RGBA
  (`vec![0u8; out_len]`, `:627`). El módulo ya documenta un pico agregado de ~5×w×h×4
  (`:148-158`).
- **Impacto:** en un escritorio justo por debajo del límite (p. ej. 7680×4320 = 126,5 MiB
  por DIB) el pico puede superar ~630 MiB más la superficie de redirección de DWM. En
  máquinas con poca memoria, `CreateDIBSection` puede fallar (se maneja como `Err`), pero la
  reserva de la `Vec` de salida no es fallible y un OOM abortaría el proceso.
- **Propuesta:** (a) presupuestar el agregado, no solo cada DIB (bajar el cap o comprobar
  memoria disponible); (b) liberar el `PaintBuffer` antes del recorte final, que ya no pinta;
  (c) usar `try_reserve` para la salida y devolver `Err` si no hay memoria. Documentar el
  pico real ya está hecho, lo que falta es acotarlo.

### FULL01-R-08 · Re-post de `WM_QUIT` en el hilo equivocado (menor, Comprobado)

- **Evidencia:** el bucle del overlay corre en el hilo worker `capturador-capture`
  (`src/ui.rs:2600-2607`). Al recibir `WM_QUIT` (retorno 0 de `GetMessageW`) se hace
  `PostQuitMessage(received_quit_code)` (`src/capture.rs:2829-2839`), que publica el mensaje
  en la cola **del hilo actual**; ese hilo termina al volver de `select_region`. Además
  `received_quit`/`received_quit_code` se neutralizan con `let _ =` (`:2854-2855`) y
  `nested_hotkeys_discarded` (`:2845`) nunca se lee.
- **Impacto:** el re-post no llega al bucle de mensajes de la UI; el comentario «Caller's
  message loop sees it» (`:27-29`) solo sería cierto si el llamador siguiera bombeando en el
  mismo hilo. No hay daño (el `WM_QUIT` del hilo worker moriría con él de todas formas), pero
  es lógica defensiva muerta que aparenta una garantía inexistente.
- **Propuesta:** o devolver el código de salida a `ui.rs` para re-publicarlo en el hilo de UI,
  o eliminar el re-post y corregir el contrato; borrar los campos muertos. Referencia:
  RT-region-11 H1/H6.

### FULL01-R-09 · Doble primer pintado completo (menor, Comprobado)

- **Evidencia:** antes de mostrar se pinta el cliente entero (`src/capture.rs:2763-2781`);
  inmediatamente después de activar se hace `InvalidateRect(hwnd, null(), 0)` +
  `UpdateWindow(hwnd)` (`:2805-2806`), que fuerza un segundo `WM_PAINT` de todo el cliente
  (mismo back buffer, mismo `BitBlt` de frame completo desde `dimmed_dc`).
- **Impacto:** duplica el coste GDI del primer frame y contribuye al «dead air» de F1-01 H2.
  No es un defecto de corrección (el fix F1-01 §3 candidato 5 ya lo señalaba como coste).
- **Propuesta:** si el primer frame pre-show se pintó, no invalidar todo después de mostrar;
  medir F1-01 con y sin esa invalidación antes de quitarla.

### FULL01-R-10 · `GetCursorPos` en el handler en vez de `lParam` (menor, Comprobado)

- **Evidencia:** `WM_LBUTTONDOWN` (`src/capture.rs:2317-2322`), `WM_MOUSEMOVE`
  (`:2333-2334`) y `WM_LBUTTONUP` (`:2368-2369`) leen la posición actual con
  `GetCursorPos`, no la del mensaje (`lParam`, que sí es i32 y no requiere `i16`).
- **Impacto:** si el puntero se mueve entre la generación y el despacho del mensaje (cola
  ocupada por un repintado lento), el ancla o el release pueden diferir ~1 px del clic real.
  Ya documentado como G-06 en REG-01.
- **Propuesta:** usar `GET_X_LPARAM/GET_Y_LPARAM` (i32) del `lParam` para down/move/up y
  sumar `origin` para pasar a coordenadas de pantalla; mantener `GetCursorPos` solo donde
  no hay mensaje (posición inicial). Añadir prueba pura de la conversión.

### FULL01-R-11 · Contrato `BitBlt` ambiguo y doc/allow obsoleto (menor, Comprobado)

- **Evidencia:** el encabezado lista «BitBlt failure» entre los casos de `Ok(None)`
  (`src/capture.rs:12-15`), pero el `BitBlt` del snapshot devuelve `Err` (`:1712-1714`), el
  de la copia atenuada devuelve `Err` (`:2644-2646`) y solo los de pintado cancelan
  (`:2302-2305`). Por otro lado, `encode_capture_png` sigue documentado como «batch.rs
  todavía usa PngEncoder::new … debe delegar aquí» y con `#[allow(dead_code)]`
  (`:726-741`), cuando ya se usa en `src/batch.rs:192` y `src/ui.rs:2415`.
- **Impacto:** el contrato público es ambiguo para quien llame a `select_region`; el
  `allow(dead_code)` y el comentario engañan al siguiente lector.
- **Propuesta:** precisar en el encabezado que un fallo de `BitBlt` de snapshot/copia es
  `Err` y que solo el de pintado cancela; actualizar el doc de `encode_capture_png` y quitar
  el `allow`.

### FULL01-R-12 · Pruebas vacuas, tautológicas o divergentes (menor, Comprobado)

- **`virtual_screen_has_holes_detects_vertical_and_horizontal_gaps`**
  (`src/capture.rs:3525-3534`): el último caso (`shorter_bottom`) es cobertura completa y
  afirma `!has_holes`; el propio comentario duda («Actually right monitors cover it»). El
  nombre y el comentario prometen un hueco que no existe. Propuesta: sustituirlo por un caso
  con hueco real en la fila inferior (p. ej. monitores `[0,0,4,4],[4,0,8,3]` con alto 5) o
  renombrarlo.
- **`contract_variants_are_exactly_the_five_requested_modes`**
  (`src/capture_modes.rs:1813-1828`): comprueba que el enum tiene las variantes que el enum
  declara; no ejercita `capture()`. Propuesta: eliminar o sustituir por una prueba del
  despacho (la parte estructural de `t4` ya cubre `Region`).
- **`geometry_never_rescales_for_dpi_and_output_len_matches_rgba_contract`**
  (`src/capture_modes.rs:2286-2293`): `required_len == 2160*1920*4` es aritmética de
  constantes, no del código. Propuesta: eliminarla o reemplazarla por un recorte real.
- **`t3_mixed_dpi_layout_keeps_physical_bounds`** (`:2434-2464`) y sobre todo
  **`t10_dpi_scale_factors_never_rescale_the_same_synthetic_dib`** (`:2686-2727`): el bucle
  sobre `scale` llama a la misma función pura con los mismos argumentos; no hay ninguna ruta
  que reciba el factor de escala, así que las tres iteraciones son idénticas. Lo único con
  valor es el escaneo textual de `t10`. Propuesta: renombrar `t10` a lo que realmente hace
  («sin conversiones float/DPI en las fuentes de captura») y eliminar el bucle fingido, o
  introducir una función que acepte DPI y probarla.
- **`t4_dpi_awareness_check_is_fail_closed_in_all_five_modes`** (`:2470-2512`): escaneo de
  texto fuente, no ejecuta el chequeo; el propio RG-02 ya lo admite. Es frágil ante
  reformateos. Propuesta: extraer `dpi_outcome(current_is_pm_v2, after_is_pm_v2) -> Result`
  pura y probarla con vectores; mantener el escaneo solo como regresión estructural.
- **`t5_png_of_the_production_crop_decodes_to_identical_pixels`** (`:2517-2538`) y
  **`t12_single_production_crop_route_and_png_file_roundtrip`** (`:2768-2833`): usan el
  `encode_png` local con `PngEncoder::new` (RGBA8), pero la producción ahora guarda con
  `capture::encode_capture_png` (Level 3 + Adaptive + RGB8 si opaco, `src/batch.rs:192`).
  El roundtrip de píxeles sigue siendo válido, pero ya no prueban el encoder que se usa.
  Propuesta: usar `super::super::encode_capture_png` en ambas y corregir el comentario de
  `t12` que dice que es el encoder de `batch`.

### FULL01-R-13 · Ramas de error y superficie Win32 sin cubrir (menor, Comprobado)

- **Evidencia:** `crop_dib_bgra_to_rgba` rechaza bits nulos (`src/capture.rs:562-565`) pero
  ninguna prueba lo ejercita (RT-region-17 H-06). `mask_monitor_holes` retorna en silencio
  con buffer corto u overflow (`:515-520`) y no hay prueba de ese no-op. Todo el
  `overlay_wndproc_inner` (`:2226-2482`), `paint`/`PaintBuffer` (`:1989-2098`), el bucle
  modal (`:2820-2853`), el teardown (`:2857-2911`) y `abort_overlay` (`:2585-2613`) no tienen
  prueba porque requieren ventana real; RT-region-15 RT15-05 lo sigue registrando.
- **Propuesta:** pruebas puras de las ramas de error (bits nulos, slice corta, overflow de
  tamaño) y, para el wndproc, al menos pruebas del estado puro ya extraído
  (`drag_outcome`, `cancel_with_reason`) con motivos de cancelación; no es necesario crear
  ventanas para eso. Para el bucle/teardown, la validación en vivo queda manual.

### FULL01-R-14 · `WM_DPICHANGED` cancela al abrir en DPI mixto (menor, Sospecha)

- **Evidencia:** `WM_DPICHANGED` cancela incondicionalmente (`src/capture.rs:2468-2473`). El
  overlay cubre todo el escritorio virtual, que en el equipo del usuario tiene monitores a
  ≈175 % y ≈200 % (RG-02 §3). RT-region-02 D-09 no encontró evidencia de entrega espuria al
  crear el overlay multi-monitor, pero tampoco la descartó en hardware real.
- **Impacto si ocurre:** la captura de región se cancelaría siempre en configuraciones de
  DPI mixto, justo el caso del usuario.
- **Propuesta:** no cambiar el código a ciegas; medir con el probe (`dpichanged=` en la
  línea `summary`) en una corrida aislada y, si aparece, re-snapshotear con la nueva
  geometría o ignorar el mensaje cuando el rect sugerido coincida con el cliente actual.

## 4. Lo que sí está bien (verificado)

- **Ruta única de producción:** `crop_bgra_to_rgba` es la única conversión de pipeline
  (`src/capture.rs:585-642`); `crop_rgba` es test-only y delega (`:547-558`);
  `capture_modes::capture_screen_rect` usa `super::crop_dib_bgra_to_rgba` (`:356-372`).
  RT-region-15 RT15-01 (copia test-only del algoritmo) está corregido.
- **Aritmética:** `i64` + saturación en geometría (`:257-297`, `:402-428`), `checked_mul` en
  tamaños (`:566-569`, `:662-665`, `:1446-1449`), `try_from` en las fronteras `i32/u32/usize`.
  Sin `i16`, sin `GET_X_LPARAM` truncado, sin `as` silencioso de coordenadas.
- **Cancelación idempotente:** `cancel_with_reason` retorna si `done` (`:1916-1928`); los
  handlers `WM_ACTIVATE`/`WM_DISPLAYCHANGE`/`WM_DPICHANGED`/`WM_CLOSE` no pueden pisar un
  `Outcome::Selected` ya fijado por `WM_LBUTTONUP` (`:2365-2417`). Confirmado por lectura y
  por RT-region-05.
- **Recorte devuelto:** solo el rect del release, normalizado y clampado; `Region.width/height`
  coinciden con `rgba.len()`; alfa 255 forzado (`:585-642`, `:1756-1768`).
- **DPI:** `ensure_per_monitor_v2()?` se propaga en región y en los otros cuatro modos
  (`:2514-2519`; `src/capture_modes.rs:170,181,188,195`). RT-region-08 H-01 / RT15-06
  corregidos.
- **Teardown:** orden `ReleaseCapture` → muestreo foreground/foco → `DestroyWindow` →
  restauración condicionada → reclamo del `Box` (`:2857-2911`); GDI con `Drop` en orden
  (`:1419-1426`, `:1493-1512`, `:1589-1607`, `:1618-1626`).
- **Pruebas fuertes:** `crop_pipeline_*` (origen negativo, arrastre inverso, huecos, clamp,
  PNG), los vectores T-1…T-12 de RG-02 y `cancel_is_idempotent_and_keeps_a_completed_selection`
  (`:3664-3685`).

## 5. Contraste con informes previos

- **Corregido desde su informe:** RT-region-08 H-01 (se descartaba `ensure_per_monitor_v2`),
  RT-region-15 RT15-01 (crop test-only era la ruta probada), RT15-06 (`?` ausente en los
  cuatro modos), REV-01 #2 (panel atascado en `capturing`: ahora `end_capture_without_worker`,
  `src/ui.rs:2498-2504`), REV-01 #1 (Ajustes no se excluía: ahora es una decisión explícita
  de que Ajustes **sí** salga en las capturas, `src/ui.rs:108-117`).
- **Sigue abierto:** F1-01 (parpadeo; el fix H1 está en el código pero falta medición real),
  el bug «no captura el recuadro» (validación manual), R-01b visual, DPI mixto real,
  transacción real de portapapeles.
- **Este informe reconfirma con líneas actuales:** RT-region-08 H-02/H-03/H-04/H-11,
  RT-region-06 FG-02, RT-region-15 RT15-05, RT-region-16 P1-P6, RT-region-17 H-06,
  RT-region-18 H1/H5 y REV-01 #3/#4/#5/#6.

## 6. Pruebas propuestas

### 6.1 Automáticas (sin ventana, sin pantalla)

1. `dpi_outcome(true, _) == Ok`, `dpi_outcome(false, true) == Ok`,
   `dpi_outcome(false, false) == Err` con «DPI-aware por monitor» (RG-02 §7, T-4 real).
2. `monitor_rects` con callback inyectado: éxito completo / fallo parcial → lista vacía o
   `Err`, nunca cobertura parcial (FULL01-R-04).
3. `mask_monitor_holes` por tramos: comparar contra el resultado del bucle actual en grids
   aleatorios pequeños (propiedad: mismo buffer) y medir que no toca filas cubiertas
   (FULL01-R-03).
4. `crop_dib_bgra_to_rgba` con bits nulos y `mask_monitor_holes` con slice corta/overflow:
   no-op o `Err` documentado, sin pánico (FULL01-R-13).
5. Repost de `WM_QUIT`: prueba pura de la decisión (`quit_seen`, `done`) con el código que
   se elija tras FULL01-R-08.
6. `t5`/`t12` de `capture_modes` usando `encode_capture_png` (FULL01-R-12).

### 6.2 En vivo (solo si el hub lo autoriza; no ejecutado aquí)

El mutex de instancia única es `Local\Capturador.Phase1.9d018c` (`src/platform.rs:37-48`),
así que **no** se puede tener una segunda instancia aunque se aísle `LOCALAPPDATA`; hay que
cerrar la instancia del usuario (decisión humana) o usar otra sesión de Windows. Con
`LOCALAPPDATA` aislado no se tocan preferencias ni historial reales:

```powershell
$root = Join-Path $env:TEMP 'capturador-full01'
Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $root | Out-Null
$env:LOCALAPPDATA = $root
$env:CAPTURADOR_DIAG = '1'
$env:CAPTURADOR_DIAG_FILE = Join-Path $root 'diag.log'
& 'C:\Users\Usuario\Desktop\capturador\target\debug\capturador.exe'
# Con el selector abierto: arrastrar un recuadro cruzando el seam de DPI,
# y repetir con Escape. Después revisar:
#   Select-String -Path "$root\diag.log" -Pattern 'summary'
# Criterio: reason=selected / cancel esperado, activate_inactive=0,
# dpichanged=0, displaychange=0; si aparece alguno, es la reproducción de
# FULL01-R-02 (activación) o FULL01-R-14 (DPI).
```

Sonda opt-in de métricas (no abre la app, no captura píxeles):

```powershell
cargo test --locked --bin capturador reg01_t7_real_virtual_rect -- --ignored --nocapture
```

### 6.3 Manual imprescindible

Arrastre real con ratón a través del seam, selección de 1 px, release fuera de pantalla,
comparación visual del PNG con el marco dibujado, y apertura/cierre mirando si hay parpadeo
o frame vacío (F1-01 sigue abierto).

## 7. Límites de este informe

- Solo lectura estática: no se compiló, no se ejecutó nada, no hay medición de tiempos ni
  reproducción del parpadeo. Los hallazgos de rendimiento son estimaciones de complejidad,
  no medidas.
- El comportamiento de Windows (entrega de `WM_DPICHANGED`, denegación de primer plano,
  coherencia de `SM_*VIRTUALSCREEN` con `EnumDisplayMonitors`) no se ha probado aquí: por eso
  esos puntos son «Sospecha», no «Comprobado».
- Las referencias de línea de informes anteriores (RT-region-*) son de instantáneas
  distintas; este informe usa las líneas de la copia actual.
- No se revisó a fondo el editor, el portapapeles ni la galería; solo su frontera con la
  captura de región.
