# RT-region-12 · Revisión del modo Ventana (picker de ventanas)

- Fecha: 2026-12-07
- Worker: RT-region-12 (DeepSeek V4.1 Flash 1017), **solo lectura** sobre el código.
- Encargo: revisar `src/capture_modes.rs` **solo** desde el ángulo del modo `CaptureMode::Window` (picker): callback de `EnumWindows` (bug A1 invertido), `DwmGetWindowAttribute(DWMWA_CLOAKED)`, z-order, exclusión de ventanas propias por PID, `GetAncestor`/`DWMWA_EXTENDED_FRAME_BOUNDS`, color-key `WS_EX_LAYERED`, hover/confirm.
- Snapshot revisado: `src/capture_modes.rs`, **1814 líneas**, SHA-256 `FEF752870290A8931FB645852066957975D42FA8960CFB5553F56B7A4E7A394A`, mtime 2026-12-07 23:47:05.

## Aviso de concurrencia (importante para el hub)

`src/capture_modes.rs` **fue modificado por otra sesión mientras yo revisaba** (1635 → 1661 → 1814 líneas; aparecieron `window_cheap_rect`, `pick_outcome_to_result` y tests nuevos). Las líneas citadas corresponden al snapshot con el hash de arriba; si el propietario sigue editando, localizar por **nombre de función**. En un snapshot intermedio los tests no compilaban (literales de `WindowPickState` sin `facts`/`fully_painted`); en el snapshot final ya usan `test_state()`, así que **por lectura no detecto bloqueo de compilación**, pero no ejecuté `cargo`. Conviene que el hub confirme quién tiene el lápiz sobre este archivo (el tablero lo asigna a R-01 como revisión de solo lectura).

## Límites y método

- No ejecuté `cargo`, no creé ventanas, no capturé pantalla, no sinteticé entrada ni clics, no edité `capture_modes.rs` ni el tablero.
- "**Confirmado (lectura)**" = verificado en el código de este snapshot. "**Confirmado (documentación)**" = comportamiento definido por la documentación de Microsoft (citada abajo). "**Hipotético**" = razonamiento sin reproducción en ejecución.
- Revisión acotada al modo Ventana. De `capture.rs` solo se leyó la ruta de captura para validar que admite sub-rectángulos con origen arbitrario.
- No se probó en hardware real (DPI mixto, multi-monitor, escritorio remoto, HDR, sesión bloqueada, elevación/UIPI).

## Resumen

| ID | Severidad | Hallazgo | Estado |
|----|-----------|----------|--------|
| W-01 | **Crítico** | El color-key de `WS_EX_LAYERED` hace el overlay **transparente al ratón**: no llega `WM_MOUSEMOVE`/`WM_LBUTTONDOWN`, el clic se entrega a la app destino y la activación cancela el picker | Confirmado (documentación) |
| W-02 | Alto | Primer frame del overlay sin pintar (`ShowWindow` antes del primer `WM_PAINT`, `WM_ERASEBKGND=1`, clase sin `hbrBackground`) → candidato directo de parpadeo (F1-01) en modo Ventana | Hipotético (coincide con `docs/plan.md:13`) |
| W-03 | Medio | Escritorio/`Progman`/`WorkerW`/`Shell_TrayWnd` son elegibles: no existe "espacio vacío"; el clic en el escritorio selecciona el escritorio completo, no "sigue eligiendo" | Hipotético-alto (verificable manual) |
| W-04 | Medio | Verificación de activación débil (`GetFocus` cuenta como "activado"): si `SetForegroundWindow` falla, Escape puede no llegar y el picker puede quedar sin cancelación | Hipotético |
| W-05 | Medio-bajo | Bomba de mensajes anidada que despacha mensajes de **todas** las ventanas del hilo (reentrancia) y descarta `WM_HOTKEY` | Confirmado (lectura) |
| W-06 | Bajo | TTL de 250 ms puede confirmar una ventana recién oculta/cloakeada; reutilización de `HWND` | Hipotético |
| W-07 | Bajo | Resultado de `DestroyWindow` no comprobado antes de `Box::from_raw` | Hipotético/defensivo |
| W-08 | Bajo | `ensure_per_monitor_v2()` descartado (Result `must_use`) → si el proceso no es PMv2, coordenadas DWM/USER32 pueden virtualizarse y desalinear marco/captura | Hipotético |
| W-09 | Bajo | Sin hover inicial: `hovered = None` hasta el primer `WM_MOUSEMOVE` (que con W-01 nunca llega) | Confirmado (lectura) |
| W-10 | Bajo | Sin filtro de clases del shell ni normalización con `GetAncestor(GA_ROOT)` | Confirmado (lectura) |
| W-11 | Informativo | `CS_DBLCLKS` innecesario; sin `WS_EX_NOACTIVATE`; doble clic no manejado | Confirmado (lectura) |

## Hallazgos

### W-01 · CRÍTICO · Color-key de capa ⇒ el picker no recibe ratón y el clic se filtra a la app destino

**Dónde**: `capture_modes.rs:1226` (`WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED`), `:1251` (`SetLayeredWindowAttributes(hwnd, picker_color_key(), 255, LWA_COLORKEY)`), `:1052-1077` (`WM_MOUSEMOVE` / `WM_LBUTTONDOWN` / `WM_LBUTTONUP`), `:1111-1118` (`WM_ACTIVATE` → cancelar en `WA_INACTIVE`), `:920-932` (fondo magenta en todo el cliente), `:18` y `:49` (contrato declarado).

**Qué ocurre**: el overlay se pinta entero de magenta `RGB(255,0,255)` y ese magenta se declara color-key. Según la documentación de Windows (Layered Windows, ver referencias): *"Hit testing of a layered window is based on the shape and transparency of the window. This means that the areas of the window that are color-keyed or whose alpha value is zero will let the mouse messages through."* Por tanto:

1. Sobre el 99,99 % del cliente (todo menos el borde cian de 1 px) los mensajes de ratón **pasan a la ventana de debajo**. `WM_MOUSEMOVE` nunca llega al overlay ⇒ `update_hover` (`:849-876`) no se ejecuta ⇒ no hay marco de hover.
2. El `WM_LBUTTONDOWN` llega a la **app destino**, que además se activa (o ejecuta el control pulsado). Eso contradice el contrato "clicks/releases are consumed and are **not** delivered to the target application" (`:17-18`) y "The picker's initial click cannot leak to another app" (`:49`).
3. Al activarse la ventana destino, el overlay recibe `WM_ACTIVATE` con `WA_INACTIVE` y ejecuta `cancel_pick` (`:1111-1118`) ⇒ `pick_window` devuelve `Ok(None)` (`:1338-1346`).
4. `Enter` (`:1086-1090`) llama a `update_hover`, que no encuentra objetivo (nunca se fijó `hovered`) ⇒ `confirm_hovered` (`:878-894`) no hace nada. El picker queda "vivo" pero sin forma de seleccionar con ratón.

**Efecto neto**: el modo Ventana es **inutilizable con ratón** en el caso general y, peor, **inyecta un clic real en la aplicación que hay debajo** (puede abrir un enlace, pulsar un botón, arrastrar una ventana, cerrar algo). Es el hallazgo más grave del ángulo revisado y contradice la documentación interna del módulo.

**Estado**: Confirmado por **documentación** de Microsoft; no reproducido en ejecución (no sinteticé entrada). La única zona con hit-test válido es el borde cian de 1 px, que a su vez solo se dibuja tras un hover que no puede ocurrir.

**Corrección sugerida** (decide el hub):
- Opción A (la más simple y segura): dejar de usar color-key; crear el overlay con `LWA_ALPHA` (p. ej. alpha 60-120) y pintarlo con un velo oscuro + marco brillante. `alpha != 0` ⇒ el ratón **sí** llega; el velo desaparece porque la ventana se destruye antes de la captura (ya se hace `DwmFlush` en `:1167`). Es el patrón de Snipping Tool y no cambia el contrato de píxeles capturados.
- Opción B: `UpdateLayeredWindow` con alfa por píxel: fondo `alpha=1` (casi invisible y **atrapa** el ratón, porque solo `alpha==0` es click-through) y borde `alpha=255`. Requiere pintar por DIB y abandonar la ruta `BeginPaint`.
- Opción C (no recomendada aquí): hook de ratón de bajo nivel (`WH_MOUSE_LL`) + sondeo de cursor; añade un hook global y más superficie de fallo.
- En cualquier caso: añadir a las pruebas manuales "el clic de selección no activa ni pulsa nada en la ventana destino".

### W-02 · ALTO · Primer frame sin pintar: mismo patrón que la hipótesis F1-01

**Dónde**: `:669-683` (clase sin `hbrBackground`), `:1043` (`WM_ERASEBKGND => 1` sin borrar), `:1262` (`ShowWindow(hwnd, SW_SHOW)`), `:1274-1279` (`InvalidateRect` + `UpdateWindow` **después** de mostrar y activar), `:1209-1239` (creación sin `WS_VISIBLE`, correcto).

**Qué ocurre**: la ventana se hace visible **antes** de que exista el primer `WM_PAINT`. En una ventana por capas, la superficie redirigida no tiene contenido definido hasta el primer pintado; DWM puede componer uno o más frames con contenido indefinido (típicamente negro) sobre **todo el escritorio virtual**, porque el overlay es topmost y de tamaño completo. Es exactamente el patrón que `docs/plan.md:13` describe como hipótesis principal de F1-01 ("Frame vacío antes del primer pintado"), y la corrección candidata de `docs/plan.md:21` (crear con `DWMWA_CLOAK`, mostrar/activar, primer `WM_PAINT` + `DwmFlush`, descloakar) es aplicable tal cual.

**Estado**: Hipotético (no medido). No aplicarlo sin medición, según la decisión 3 del tablero. Aquí el impacto visual es mayor que en el overlay de región porque cubre todos los monitores.

**Nota adicional**: el comentario de `:98` ("This module makes no phase-1 flicker change") es correcto en cuanto a no tocar la región, pero este picker **introduce** un overlay nuevo con el mismo antipatrón; conviene que el hub lo incluya en la matriz de medición de F1-01 como "modo Ventana".

### W-03 · MEDIO · El escritorio y las ventanas del shell son objetivos válidos; "espacio vacío" no existe

**Dónde**: `:448-488` (`scan_window`), `:573-589` (`window_is_eligible`), `:556-570` (`query_window_facts`), doc `:18` ("Empty-space clicks/Enter keep picking").

**Qué ocurre**: `EnumWindows` devuelve todas las ventanas de nivel superior, incluidas `Progman`/`WorkerW` (escritorio), `Shell_TrayWnd`/`Shell_SecondaryTrayWnd` (barra de tareas) y tooltips/IME visibles. Ninguna se filtra por clase ni por ser ventana del shell. Como `Progman` es visible, no cloakeada y cubre el escritorio virtual, **siempre hay una ventana bajo el puntero**: el "clic en vacío" selecciona el escritorio y captura toda la pantalla virtual, en lugar de seguir eligiendo como promete el doc. El marco de hover en el borde de la pantalla tampoco comunica bien "vas a capturar todo".

**Estado**: Hipotético-alto (depende de la configuración del shell; verificable con una prueba manual de 2 minutos). Tras corregir W-01, este comportamiento será visible.

**Sugerencia**: excluir por `GetClassNameW` las clases del shell (`Progman`, `WorkerW`, `Shell_TrayWnd`, `Shell_SecondaryTrayWnd`) o comparar con `GetShellWindow()`; decidir explícitamente qué hacer con la barra de tareas y documentarlo. Alternativa: mantener el escritorio como objetivo válido pero corregir el doc (`:18`) para no prometer "seguir eligiendo".

### W-04 · MEDIO · La comprobación de activación admite "tiene el foco de mi hilo" como éxito

**Dónde**: `:1262-1272`, `:1111-1118`, `:1136-1153`.

**Qué ocurre**: `activated = GetForegroundWindow() == hwnd || GetFocus() == hwnd`. `GetFocus` devuelve el foco **del hilo llamante** aunque el hilo no sea el de primer plano; la condición puede ser cierta con el overlay no estando en primer plano. Consecuencias: `Escape` iría a la app realmente en primer plano, no llegaría `WM_ACTIVATE(WA_INACTIVE)` al overlay y el picker podría quedarse sin salida por teclado (el `WM_HOTKEY` se descarta en `:1314-1316`). Es el escenario de `SetForegroundWindow` denegado por las reglas del sistema (ver referencias). En teardown, además, `SetFocus(prev_focus)` solo se restaura si `overlay_is_foreground` (`:1144-1153`), así que un overlay con foco pero no foreground pierde el foco previo.

**Estado**: Hipotético (depende de que Windows deniegue la activación; poco frecuente si la app ya era la de primer plano al invocar el hotkey).

**Sugerencia**: exigir `GetForegroundWindow() == hwnd` (o `GetActiveWindow()`); si falla, cancelar con error claro en vez de continuar; restaurar el foco también cuando `overlay_has_focus && !overlay_is_foreground`.

### W-05 · MEDIO-BAJO · Bomba de mensajes anidada que despacha mensajes ajenos y descarta hotkeys

**Dónde**: `:1296-1321` (`GetMessageW(msg_ptr, null, 0, 0)` + `DispatchMessageW`), `:1314-1316`.

**Qué ocurre**: el bucle toma mensajes de **todo el hilo** (no solo del overlay), así que despacha mensajes de la ventana principal de la app (Rune) mientras el picker está abierto: posible reentrancia de la UI/captura desde dentro del picker. Además, `WM_HOTKEY` se descarta sin re-publicar (`continue`), con lo que una segunda pulsación del hotkey se pierde silenciosamente. Los `WM_QUIT` sí se re-publican (`:1306-1312`), correcto.

**Estado**: Confirmado (lectura). Impacto real depende de qué mensajes reciba la app durante el picking; no observado.

**Sugerencia**: documentar la reentrancia como riesgo conocido y, si se quiere cerrar, filtrar por `msg.hwnd` (despachar solo el overlay y re-publicar el resto) o usar `PeekMessage` + `MsgWaitForMultipleObjects` con disciplina de reposteo.

### W-06 · BAJO · Clasificación cacheada 250 ms puede seleccionar una ventana que acaba de ocultarse

**Dónde**: `:503`, `:556-570`, `:573-589`, `:878-894`; test de TTL en `:1665-1693`.

**Qué ocurre**: `visible`/`cloaked`/`own_process` se cachean 250 ms (bien para el storm de `WM_MOUSEMOVE`), pero `confirm_hovered` selecciona el `HWND` cacheado sin revalidar visibilidad/cloak en el instante del clic; `window_screen_rect` (`:1396-1399`) solo comprueba `IsWindow`. Ventana que se oculta/cloakea justo antes del clic: se captura la región de pantalla, no la ventana. Además, un `HWND` reciclado dentro de la ventana de 250 ms conserva la clasificación anterior (rarísimo, pero el mapa no está indexado por generación).

**Estado**: Hipotético. Severidad baja (ventana de 250 ms, requiere carrera).

### W-07 · BAJO · `DestroyWindow` sin comprobar antes de liberar el estado

**Dónde**: `:1140-1163`.

**Qué ocurre**: se llama `DestroyWindow(hwnd)` y se ignora el `BOOL`; acto seguido `Box::from_raw(ctx_ptr)` y `drop`. Si `DestroyWindow` fallara (ventana de otro hilo, HWND ya inválido), la ventana seguiría viva con `GWLP_USERDATA` apuntando a memoria liberada: uso después de liberar en el siguiente mensaje. Mitigación existente: `WM_DESTROY` pone `USERDATA = 0` (`:994-997`) y se destruye en el mismo hilo, por lo que el riesgo práctico es bajo.

**Sugerencia**: comprobar el retorno; si es 0, no liberar el `Box` (o cancelar con `Err`).

### W-08 · BAJO · Conciencia DPI: `ensure_per_monitor_v2()` descartado

**Dónde**: `:144`, `:152`, `:156`, `:160` (`super::ensure_per_monitor_v2();` sin `?`), `:1375-1385` (`DWMWA_EXTENDED_FRAME_BOUNDS`), `:1355` (`GetWindowRect`).

**Qué ocurre**: el `Result` se descarta (warning `unused_must_use`). Si el proceso ya era DPI-aware con otro contexto y la petición no aplica, USER32 y DWM pueden devolver coordenadas virtualizadas; el marco del hover (coordenadas de cliente del overlay, `:393-403`) y el recorte de captura (`:280-296`) quedarían desplazados en configuraciones de DPI mixto. El doc del módulo ya reconoce que no se puede "retrofit" (`:70-78`), pero el código no falla en ese caso.

**Estado**: Hipotético; depende de cómo arranque el proceso. `capture_virtual_desktop` sí acepta origen arbitrario y negativo (`capture.rs:918-970`, `BitBlt` desde `origin`), así que la ruta de captura en sí es correcta.

**Sugerencia**: `let _ = ...` explícito y, si la app puede no ser PMv2, devolver `Err` con mensaje claro en vez de arriesgar desalineación.

### W-09 · BAJO · No hay hover inicial al abrir

**Dónde**: `:1216` (`hovered: None`), `:1052-1055`, `:1274-1279`.

**Qué ocurre**: el primer marco solo aparece cuando llega un `WM_MOUSEMOVE` (o al pulsar Enter, que fuerza `update_hover`). Con W-01 ese mensaje no llega nunca. Aun corregido W-01, el picker abre "sin objetivo resaltado" hasta que el usuario mueve el ratón.

**Sugerencia**: llamar a `update_hover(hwnd, ctx_ptr)` una vez tras el primer pintado (y antes de entrar al bucle).

### W-10 · BAJO · `GetAncestor` no se usa (justificado) pero faltan filtros/normalización

**Dónde**: `:440-446`, `:610-629`; no hay `GetAncestor`, `WindowFromPoint` ni `GetClassNameW` en el archivo (verificado por búsqueda).

**Valoración**: usar `EnumWindows` (solo nivel superior) hace **innecesario** `GetAncestor(GA_ROOT)` para el caso normal; es una decisión correcta y evita depender de `WindowFromPoint`. Dos matices: (a) MS documenta que `EnumWindows` "does not enumerate child windows, **with the exception of a few top-level windows owned by the system that have the WS_CHILD style**"; esas excepciones sí se enumeran y podrían coincidir con el puntero (ventanas internas de IME/CTF). Normalizar con `GetAncestor(hwnd, GA_ROOT)` antes de aceptar el hallazgo sería barato y robusto. (b) No se filtra nada más (tooltips, tool windows del shell), ver W-03.

### W-11 · INFORMATIVO · Detalles menores

- `CS_DBLCLKS` (`:671`) no aporta nada: el segundo clic llega como `WM_LBUTTONDBLCLK`, que no se maneja (`:1119` -> `DefWindowProc`), aunque en la práctica el primer clic ya cerró el picker.
- No se usa `WS_EX_NOACTIVATE` (correcto: se necesita foco para Escape/Enter), pero conviene documentar el robo de foco al abrir.
- `WM_RBUTTONDOWN|WM_RBUTTONUP` se consumen sin cancelar (`:1078`), coherente con el doc; la rueda (`WM_MOUSEWHEEL`) no se consume y, con W-01, desplaza la app de debajo.
- `WM_SETCURSOR` recarga `IDC_CROSS` en cada mensaje (`:1044-1051`): trivial, pero podría usar el cursor de clase.

## Checklist de lo que pidió el coordinador

| Punto | Veredicto | Evidencia |
|-------|-----------|-----------|
| Bug A1 (callback invertido) | **Corregido**: `Continue => 1`, `Stop => 0`; `EnumWindows` continúa con no-cero y para con cero. Ahora además hay test unitario | `:415-426`, `:440-446`, test `:1604-1621` |
| `DwmGetWindowAttribute(DWMWA_CLOAKED)` | Correcto: se consulta solo si `visible && !own`; `HRESULT >= 0 && valor != 0` cubre `APP=1`, `SHELL=2`, `INHERITED=4`; fallo de DWM implica "no cloakeada" (fallback razonable) | `:591-604`, `:556-570`, test `:1695-1730` |
| z-order | El primer match de `EnumWindows` se toma como "ventana visible superior". Correcto en la práctica (orden z descendente), pero el orden no está fijado por contrato en la página de `EnumWindows`; conviene prueba manual y comentario | `:448-488`, `:606-629` |
| Exclusión de ventanas propias por PID | Correcta y **fail-closed** (`GetWindowThreadProcessId` falla o PID 0: se excluye). Mejor que comparar nombres de clase | `:257-274`, test `:1566-1574` |
| `GetAncestor` / `DWMWA_EXTENDED_FRAME_BOUNDS` | `EXTENDED_FRAME_BOUNDS` preferido con fallback a `GetWindowRect`, descartando rectángulos vacíos y devolviendo `Err` si la ventana desapareció. `GetAncestor` no se usa: justificado por `EnumWindows`, con el matiz de las excepciones `WS_CHILD` del sistema | `:474-479`, `:1348-1399` |
| Color-key `WS_EX_LAYERED` | **Falla** (W-01): el color-key hace el overlay click-through, no captura el ratón y filtra el clic | `:1226`, `:1251`, doc MS |
| Hover/confirm | La lógica interna es correcta (invalidación solo de marco viejo y nuevo, comparación por HWND+RECT, confirmación por clic/Enter, `Err` si la ventana desapareció), pero está **inhabilitada por W-01** | `:849-876`, `:878-894`, `:1006-1042`, tests `:1624-1662` |

## Lo que no verifiqué

- Compilación/ejecución de `cargo check --tests` / `cargo test` (prohibido ejecutar cargo en esta tarea). Por lectura, el snapshot final parece compilar, incluidos los tests nuevos.
- Reproducción real de W-01/W-03/W-04 (requiere sesión interactiva y síntesis de entrada; no permitido aquí).
- Comportamiento con DPI mixto, multi-monitor con huecos, HDR, escritorio remoto, sesión bloqueada y apps elevadas (UIPI).
- Interacción con las superficies propias de la app (Rune): el doc delega ocultarlas en el llamador; no lo comprobé en `ui.rs`/`view.rs` (fuera del encargo).

## Handoff al coordinador

1. **W-01 es bloqueante de producto**: el modo Ventana no puede seleccionar con ratón y puede pulsar controles en la app destino. Recomiendo no exponer el modo al usuario hasta corregirlo; es un cambio pequeño pero requiere decisión de diseño (velo con `LWA_ALPHA` vs. alfa por píxel).
2. **W-02**: añadir "modo Ventana" a la matriz de medición de F1-01 (`docs/plan.md:20`); no aplicar `DWMWA_CLOAK` sin medición (decisión 3 del tablero).
3. **W-03**: decidir si escritorio/barra de tareas son objetivos válidos; si no, filtrar clases del shell.
4. **Conflicto de propiedad**: `capture_modes.rs` cambió durante mi revisión (hash distinto en 4 lecturas). Confirmar quién escribe y revalidar W-01 sobre el HEAD definitivo por si ya se hubiera tocado la transparencia.
5. No modifiqué ningún archivo del proyecto salvo este informe.

## Referencias

- `docs/swarm-status.md:23` (propiedad de `capture_modes.rs`: revisión R-01, solo lectura) y decisión 3 (F1-01 abierto, no marcar resuelto sin evidencia).
- `docs/plan.md:13`, `:20`, `:21` (hipótesis y corrección candidata de F1-01: frame vacío antes del primer pintado; `DWMWA_CLOAK` como patrón de Rune).
- `src/capture.rs:112-113` (registro del submódulo), `:159` (`select_region`), `:668` (`ensure_per_monitor_v2`), `:893-970` (`monitor_rects`, `capture_virtual_desktop` con origen arbitrario).
- MS Learn, *Window Features* -> Layered Windows: "Hit testing of a layered window is based on the shape and transparency of the window. This means that the areas of the window that are color-keyed or whose alpha value is zero will let the mouse messages through." <https://learn.microsoft.com/en-us/windows/win32/winmsg/window-features>
- MS Learn, *EnumWindows*: continúa hasta la última ventana o hasta que el callback devuelve FALSE; "does not enumerate child windows, with the exception of a few top-level windows owned by the system that have the WS_CHILD style". <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-enumwindows>
- MS Learn, *DWMWINDOWATTRIBUTE*: `DWMWA_EXTENDED_FRAME_BOUNDS` = "extended frame bounds rectangle in screen space"; `DWMWA_CLOAKED` = 1 app / 2 shell / 4 heredado. <https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute>
- MS Learn, *SetForegroundWindow*: restricciones del sistema para poner una ventana en primer plano (base de W-04).
## Post-scriptum (verificación de cierre)

- Al cerrar el informe, `src/capture_modes.rs` volvió a cambiar: **1831 líneas**, SHA-256 `593A305978D53D87C0C386A73E6D584F4B550858393A3CD8934BC00814D89B15`, mtime 2026-12-08 00:03:07.
- **W-01 sigue presente** en ese snapshot: `:1231` (`WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED`, sin `WS_EX_TRANSPARENT` ni `WS_EX_NOACTIVATE`) y `:1256` (`SetLayeredWindowAttributes(..., LWA_COLORKEY)`). No hay `WM_NCHITTEST` en el archivo.
- El resto de referencias `:NNN` corresponden al snapshot `FEF7...`; el desplazamiento observado es de +5 líneas desde el bloque del picker.
