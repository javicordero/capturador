# RT-region-11 - Bucle modal de `src/capture.rs`

## Estado

Revisión completada en **solo lectura**. No se modificó ningún archivo existente y no se ejecutó `cargo` (ni la aplicación); este informe es el único archivo creado. Todas las conclusiones son análisis estático de código; ninguna se verificó en ejecución.

## Alcance

Ángulo pedido: bucle modal de `capture.rs` - `GetMessageW`, `WM_QUIT` re-postado con `PostQuitMessage`, `WM_HOTKEY` anidados descartados, retornos `-1`, `0` y mayores de cero, `TranslateMessage`/`DispatchMessageW`, y si el hilo de captura recibe realmente `WM_HOTKEY`.

## Contexto verificado (necesario para interpretar los hallazgos)

1. `select_region` corre en un **hilo dedicado**: `ui.rs:329-333` crea `thread::Builder::new().name("capturador-capture")` y dentro llama a `capture(mode)`; `capture_modes.rs:142` delega `CaptureMode::Region` en `super::select_region()`. El bucle no corre en el hilo de UI/Rune. Coincide con `capture.rs:33`.
2. Ese hilo no posee más ventanas que el overlay (`capture.rs:1707-1722`), así que `GetMessageW(msg, NULL, 0, 0)` (`capture.rs:1785`) solo puede devolver mensajes de la cola de ese hilo: los de la ventana overlay y los mensajes de hilo (`WM_HOTKEY`, `WM_QUIT`, `PostThreadMessage`).
3. En todo el repo **no existe ninguna llamada a `RegisterHotKey` ni `UnregisterHotKey`** (búsqueda en `src\*.rs` y `*.rs` de la raíz). Los atajos se registran vía Rune (`ui.rs:149`, `handle.register_shortcut`) y `docs/investigacion.md:8,40` confirma que Rune usa `RegisterHotKey` con `VK_SNAPSHOT` y `MOD_NOREPEAT`.
4. `WM_DESTROY` del overlay (`capture.rs:1361-1364`) **no** llama a `PostQuitMessage`; el de `capture.rs:1800` es el único de este módulo.

## Hallazgos

### H1 - Media - Confirmado (código) / consecuencia hipotética: el `WM_QUIT` re-postado no lo consume nadie

`capture.rs:1792-1802`: con `ret == 0` se hace `PostQuitMessage(received_quit_code)` y se rompe el bucle. Pero:

- `PostQuitMessage` encola `WM_QUIT` en la cola del hilo **actual**, que es el hilo `capturador-capture`.
- Tras el `break`, ese hilo solo ejecuta el teardown (`capture.rs:1820-1868`) y termina su closure en `ui.rs:331-354`; no queda ningún bucle de mensajes en ese hilo.
- El bucle de Rune corre en otro hilo, con otra cola: nunca verá ese `WM_QUIT`.

Por tanto, el comentario "Caller's message loop sees it" (`capture.rs:1794`) y el doc "never permanently consumed" (`capture.rs:27-28`) **no se cumplen** con la arquitectura actual: el mensaje re-postado se destruye con la cola del hilo al salir. Impacto práctico hoy: nulo, porque nada envía `WM_QUIT` a ese TID (el wndproc no hace `PostQuitMessage` y el módulo no usa `PostThreadMessage`), lo que además hace la rama prácticamente inalcanzable. Los dos flags `received_quit` / `received_quit_code` (`capture.rs:1776-1777`, `1795`, `1799`) son cosméticos (`1817-1818`).

### H2 - Media - Confirmado (ausencia de registro) / hipotético (hilo de registro de Rune): el hilo de captura no recibe `WM_HOTKEY`; la rama es código muerto

`capture.rs:1805-1810` descarta todo `WM_HOTKEY` que llegue a este bucle. Requisito de Win32: `WM_HOTKEY` se entrega **al hilo que llamó a `RegisterHotKey`** (o a la ventana indicada). Este módulo nunca registra atajos y el hilo de captura solo existe durante `select_region`; Rune registra en su propio hilo al crear el panel (`docs/investigacion.md:40`: "el panel registra las tres combinaciones al crear la ventana mediante Rune"), así que las pulsaciones van a la cola de Rune, no aquí.

Consecuencias:

- El contrato del doc `capture.rs:26-29` ("Nested `WM_HOTKEY`: discarded + counted") describe un camino que hoy no puede ocurrir.
- El filtrado real del "segundo atajo" con overlay abierto está en `ui.rs:297-300` (guardia `busy`), no en este bucle.
- Un `WM_HOTKEY` llegaría aquí solo si (a) un futuro código llamase `RegisterHotKey` en el hilo de captura, o (b) alguien hiciese `PostMessage(WM_HOTKEY)` al `hwnd` del overlay; en (b) también se descartaría.

Límite de evidencia: no se pudo leer el fuente de Rune en la caché de cargo: el permiso `external_directory` fue denegado sobre la ruta del checkout. El hilo concreto de registro es inferencia desde `docs/investigacion.md` y el contrato de Win32, no lectura de código.

### H3 - Baja - Confirmado: descarte silencioso sin diagnóstico

`capture.rs:1805-1810` hace `continue` sin `DispatchMessageW` (correcto para no entregar el mensaje al wndproc) pero sin ningún rastro: `nested_hotkeys_discarded` (`capture.rs:1002`, incrementado en `1808`) no se lee nunca; el `OverlayState` se libera en `1848-1850` y el contador se pierde. Si algún día se registra un atajo en este hilo, la pulsación se traga sin efecto, sin aviso al usuario y sin posibilidad de comprobarlo en pruebas o logs (el módulo no registra logs, `capture.rs:35`). Además se descarta el `wParam` (id/VK/modificadores), que sería lo único útil para diagnosticar.

### H4 - Baja - Confirmado (código) / disparador hipotético: la salida por `done` no drena la cola

El `while !(*ctx_ptr).done` (`capture.rs:1783`) comprueba la salida **antes** de `GetMessageW`. Si `done` se pone dentro de `DispatchMessageW` (`1814`) - `WM_LBUTTONUP`, Escape, `WM_CLOSE`, `WM_ACTIVATE`, `WM_CAPTURECHANGED`, `WM_DISPLAYCHANGE`, `WM_DPICHANGED` - el bucle termina sin volver a bombear. Cualquier `WM_QUIT` ya encolado en ese instante no se re-postea ni se lee: se destruye con la cola del hilo. Es el mismo fallo de contrato que H1 por el orden de llegada inverso. Mismo disparador improbable.

### H5 - Baja - Confirmado (truncación) / hipotético (origen de 64 bits): `msg.wParam as i32`

`capture.rs:1799`. Para un `WM_QUIT` originado por `PostQuitMessage(int)` el round-trip es correcto: el código se guarda como `int` en `wParam` con extensión de signo y `as i32` recupera el valor, incluidos negativos (como dice el comentario `1796-1798`). Si el `WM_QUIT` llegase por `PostThreadMessageW` con un `wParam` de 64 bits, se pierde la mitad alta. También se pierde el `lParam` original (`PostQuitMessage` no lo transporta). Sin impacto actual.

### H6 - Informativa - Confirmado: estado `received_quit*` sin uso real

`capture.rs:1776-1777` declara `received_quit` y `received_quit_code`; `1795` y `1799` los asignan; `1817-1818` los neutraliza con `let _ =`. No hay aserción ni error si el re-post no ocurre (no puede detectarse: `PostQuitMessage` no devuelve estado), ni efecto en el resultado. Si la intención era verificar el re-post, no se verifica.

### H7 - Baja - Confirmado (solo texto de error): `last_os_error()` tras `GetMessageW == -1`

`capture.rs:1786-1788` construye el error con `os_error` (`capture.rs:633-635`), que usa `std::io::Error::last_os_error()`. `GetMessageW` no documenta `SetLastError` de forma fiable, así que el texto puede arrastrar un código de una llamada anterior ("operación completada con éxito" o un error ajeno). El flujo es correcto (cancela y devuelve `Err` en `1852-1854`, como promete `capture.rs:11-12`); solo el texto puede inducir a error.

### H8 - Informativa - Confirmado, sin defecto: `TranslateMessage` + `DispatchMessageW`

`capture.rs:1812-1815`. En la ventana overlay, un `WM_KEYDOWN` (`1525-1538`) genera un `WM_CHAR` que cae en `_ => DefWindowProcW` (`1558`); inocuo. `TranslateMessage` se omite correctamente para `WM_HOTKEY` (`continue` en `1809`). El retorno mayor que cero es el único camino que despacha; `-1` y `0` no leen `msg`.

### H9 - Informativa - Confirmado: contrato de fallo de pintura incoherente entre módulos (afecta a la salida del bucle)

En `capture.rs`, un fallo de `BitBlt` al pintar cancela (`1402-1405`) y la salida del bucle lo convierte en `Ok(None)` (`1867`: `Outcome::Cancelled | Outcome::Pending => Ok(None)`), es decir, el usuario ve "cancelado". El selector de ventanas hermano, con el mismo patrón de bucle, trata el fallo de la primera pintura como `Err` (`capture_modes.rs:1280-1288`). Los propios docs de `capture.rs` se contradicen: `11-12` incluye "GDI ... hard failure" en `Err` y `15` lista "BitBlt failure" como `Ok(None)`. Fuera del bucle estricto, pero es el punto donde el bucle decide cómo reportar.

### H10 - Baja - Hipotético (no verificado en ejecución): apagado del sistema

La ventana del overlay es `WS_POPUP` de nivel superior (`1709-1712`), así que recibirá `WM_QUERYENDSESSION` y `WM_ENDSESSION`; no se manejan, así que van a `DefWindowProcW` (`1558`). El bucle seguiría bloqueado en `GetMessageW` durante el apagado; Windows terminará el proceso igualmente, pero la limpieza ordenada por `Drop` (DIBs, clase) no está garantizada en ese escenario. No se reprodujo; no se afirma.

### Confirmaciones negativas (revisado, sin defecto)

- `-1` -> `cancel_ctx` + `hard_error` -> `Err`; `0` -> `cancel_ctx` + re-post -> `Ok(None)`; mayor que cero -> despacho. Coincide con `capture.rs:1775-1815`.
- El `continue` de `WM_HOTKEY` reevalúa la condición del `while`, no salta la comprobación de `done` (`1783`/`1809`).
- No queda ninguna referencia `&` ni `&mut` a `OverlayState` viva entre `GetMessageW`, `TranslateMessage` y `DispatchMessageW`; el bucle solo usa `*mut`.
- `cancel` es idempotente (`1089-1096`): un `WM_QUIT` o error posterior a una selección completada no la sobrescribiría (aunque ese orden es inalcanzable).
- Mensajes de hilo distintos de `WM_QUIT` (`PostThreadMessage`) se descartan en silencio porque `DispatchMessageW` con `MSG.hwnd == NULL` no hace nada. Sin emisores actuales (hipotético).

## Pruebas

No hay prueba ejecutable para este ángulo: la cobertura del módulo es geometría y recorte (`capture.rs:1875+`) y no existe test del bucle ni forma de inyectar mensajes sin un `HWND` real. No se ejecutó `cargo` (instrucción del encargo) ni la aplicación, así que **no hay observación en ejecución** de entrega de `WM_HOTKEY` ni de re-post de `WM_QUIT`.

## Recomendaciones (no aplicadas; requieren editar `capture.rs`, propiedad de R-01/hub)

- R1: decidir el contrato del re-post. Si `select_region` corre en hilo propio, no hay bomba que reciba el `WM_QUIT`: o se documenta la limitación (sustituyendo "Caller's message loop sees it") o se devuelve un indicador para que el llamador propague el cierre.
- R2: retirar el bloque `WM_HOTKEY` o registrar de verdad el atajo en este hilo; si se conserva, leer `nested_hotkeys_discarded` al terminar (por ejemplo en el mensaje de diagnóstico) para que no sea un contador muerto.
- R3: antes del teardown, si se sale con `WM_QUIT` pendiente (o con `done` y `PeekMessageW` devolviendo `WM_QUIT`), re-postear una vez; hoy el orden `done`-primero pierde el mensaje.
- R4: alinear `capture.rs:26-29` con el comportamiento real y resolver la contradicción `11-12` frente a `15` sobre fallo de `BitBlt`.

## Límites y dudas al coordinador

- Análisis solo estático (sin `cargo`, sin ejecución). H1, H2 y H4 dependen del modelo de hilos tal como está escrito en `ui.rs:329-333`, no de una traza real.
- No pude leer el fuente de Rune en la caché de cargo del repo fijado: el permiso `external_directory` fue denegado. El hilo donde Rune llama a `RegisterHotKey` es inferencia, no lectura.
- No revisé el resto de `capture.rs` (pintado, GDI, recorte) salvo lo imprescindible para interpretar la salida del bucle.
- Pregunta para el hub: ¿R-01 (propietario de `capture.rs`) aplica R1-R3, o esto queda como informe de solo lectura? No toqué `capture.rs` ni `docs/swarm-status.md`.