# RT-region-06 - Foco / foreground en el motor de captura (solo lectura)

- **Tarea:** RT-region-06, subagente de R-01. Ángulo exclusivo: foco/foreground.
- **Archivos auditados:** `src/capture.rs`, `src/capture_modes.rs` y `src/platform.rs` (lectura íntegra). Contexto de llamada leído en `src/ui.rs` (no auditado; solo para fijar el modelo de hilos).
- **Fecha:** 2026-12-08.
- **Modo:** solo lectura estática. No se compiló, no se ejecutó `cargo`, no se reprodujo ningún caso y no se modificó ninguna fuente ni documento del tablero. Este informe es el único artefacto escrito.
- **Método:** traza del flujo ocultar -> capturar -> restaurar; contraste con la documentación oficial de `GetFocus`, `GetCursor`, `SetFocus`, `SetForegroundWindow` y `DestroyWindow`. Las afirmaciones "Confirmado" se refieren a la semántica documentada de la API y al flujo de código; las "Hipotético" dependen de tiempos de activación de Windows o de política de primer plano no medida en ejecución.

## Contexto de hilos (verificado)

- `ui.rs:308-316` oculta panel/HUD/galería **en el hilo de UI** con `platform::CaptureVisibility::hide_windows`.
- `ui.rs:329-333` crea el hilo `capturador-capture` y allí ejecuta `platform::sync_compositor()` (`DwmFlush`) y luego `capture(mode)`. Por tanto `select_region` y `pick_window` corren **fuera del hilo de UI, en una cola de mensajes sin ventanas propias todavía**.
- `ui.rs:335-338` restaura las superficies con `handle.update(...)`, de nuevo **en el hilo de UI**.
- `capture.rs:33` documenta "Dedicated Win32 service thread", coherente con lo anterior.

Consecuencia clave: cualquier `GetFocus()` / `GetCursor()` ejecutado **antes** de crear la ventana del overlay se hace en una cola sin foco y sin cursor propios.

## Resumen

| ID | Severidad | Estado | Ubicación | Resumen |
|---|---|---|---|---|
| FG-01 | Media (UX) | Confirmado (mecanismo); impacto visual condicionado a Rune | `capture.rs:1658-1660`, `capture_modes.rs:1196-1204` | `GetFocus`/`GetCursor` se muestrean en el hilo trabajador: `prev_focus` es NULL y `prev_cursor` casi siempre NULL; la restauración de foco/cursor es inoperante |
| FG-02 | Media | Confirmado (la comprobación no prueba primer plano); Hipotético el efecto | `capture.rs:1713-1715`, `capture_modes.rs:1259-1268` | La verificación de activación usa `GetForegroundWindow()==hwnd` o `GetFocus()==hwnd`; `SetFocus` sobre ventana propia pasa aunque `SetForegroundWindow` haya sido denegado |
| FG-03 | Baja | Confirmado | `capture.rs:1713,1725,1810`, `capture_modes.rs:1146,1260`, `platform.rs:90` | Se descarta el `BOOL` de todos los `SetForegroundWindow`; no hay señal de éxito/denegación ni `GetLastError` |
| FG-04 | Baja | Confirmado | `capture.rs:1796-1815`, `capture_modes.rs:1136-1153` | La restauración de foco está anidada en `overlay_is_foreground`; un foco tomado sin foreground no se restaura (además, `SetFocus` cruzado de hilo fallaría) |
| FG-05 | Baja | Hipotético (ventana estrecha) | `capture.rs:1793-1811`, `capture_modes.rs:1132-1152` | Se decide la restauración antes de `DestroyWindow` y no se revalida; un cambio de ventana en ese hueco puede ser pisado |
| FG-06 | Media | Confirmado en lógica; Hipotético en ocurrencia | `platform.rs:143`, `platform.rs:154`, `capture.rs:1659`, `ui.rs:308-338` | Hay dos "foreground previo" distintos: `fallback_focus` (demasiado pronto) y `prev_foreground` (tras `DwmFlush`); si discrepan, el panel vuelve sin foco |
| FG-07 | Media | Confirmado en lógica; efecto según política de Windows | `platform.rs:149-161`, `ui.rs:335-338`, `capture.rs:1490-1499` | La guardia "el usuario no cambió de app" se cumple también si el usuario vuelve a la app previa; roba el foco al panel (o hace parpadear la taskbar) |
| FG-08 | Media (Alta si se reproduce) | Mecanismo hipotético; inconsistencia confirmada | `capture_modes.rs:754-759, 1111-1118, 1142-1163` vs `capture.rs:1089-1096` | `cancel_pick` no es idempotente: un `WM_ACTIVATE(WA_INACTIVE)` durante `DestroyWindow` puede sobrescribir una selección ya confirmada |
| FG-09 | Baja | Confirmado en lógica; Hipotético en manifestación | `platform.rs:102-117`, `ui.rs:213,258` | `active_display()` usa el foreground para elegir monitor; tras capturar puede colocar galería/HUD en otro monitor |
| FG-10 | Informativa | Confirmado | `capture.rs:30-35`, `capture_modes.rs:22-27` | El doc promete restauración de foco/cursor "best effort"; con FG-01 no se intenta nunca |

## Hallazgos detallados

### FG-01 - `GetFocus`/`GetCursor` se muestrean en un hilo sin foco

**Ubicación:** `capture.rs:1658-1660` (muestreo), `capture_modes.rs:1196-1204` (muestreo del selector de ventana); consumidores en `capture.rs:1714,1727-1729,1731-1733,1808-1818` y `capture_modes.rs:1144-1156`.

**Severidad:** Media (UX; no hay pérdida de datos). **Estado:** Confirmado el mecanismo y los valores; el impacto visible exacto depende de si Rune repone por su cuenta el foco de teclado al panel (no verificado; fuera de alcance).

**Qué pasa.** El hilo `capturador-capture` no ha creado ninguna ventana cuando ejecuta:

```rust
let (prev_foreground, prev_focus, prev_cursor) =
    unsafe { (GetForegroundWindow(), GetFocus(), GetCursor()) };
```

Según la documentación, `GetFocus` devuelve el foco **de la cola del hilo llamante** y NULL si esa cola no tiene ventana con foco. El hilo trabajador no tiene ventanas todavía, así que `prev_focus` es NULL. `GetCursor` no es el cursor global (la propia doc remite a `GetCursorInfo` para el cursor global "even if it is not owned by the current thread"); en un hilo recién creado que aún no ha mostrado ventana lo esperable es NULL. Por tanto las ramas `if !prev_focus.is_null()` / `if !prev_cursor.is_null()` no se ejecutan nunca en producción, y el contrato de `capture.rs:30-35` / `capture_modes.rs:22-27` ("focus/cursor best effort") no se cumple de facto.

**Agravante.** Aun si `prev_focus` no fuera NULL, `SetFocus(prev_focus)` desde el hilo trabajador fallaría: la doc exige que la ventana esté adjunta a la cola del hilo llamante y devuelve NULL si no lo está; el foco previo pertenece a la cola del hilo de UI. La llamada (`capture.rs:1728,1813`; `capture_modes.rs:1151`) descarta ese retorno, así que el fallo es invisible.

**Qué sí funciona.** El **foreground** sí se restaura: `GetForegroundWindow` es global y `prev_foreground` es válido (salvo FG-06). Lo que no se restaura es el foco de teclado ni la forma del cursor.

**Sugerencia (sin editar).** O se muestrea/restaura el foco en el hilo propietario de la ventana destino (o con `GetGUIThreadInfo`/`AttachThreadInput`, respetando el contrato "sin trucos"), o se retira la promesa de foco/cursor del doc y se documenta que solo se restaura el foreground. El cursor, si se restaura, debe hacerse en el hilo que lo posee; `SetCursor` en el hilo trabajador solo cambia el cursor de ese hilo.

### FG-02 - La comprobación de activación no demuestra que el overlay reciba el teclado

**Ubicación:** `capture.rs:1708-1715` (verificación) y `capture.rs:1500-1509` (Escape); `capture_modes.rs:1259-1268`.

**Severidad:** Media. **Estado:** Confirmado que la comprobación no verifica el primer plano; Hipotético que se materialice el overlay sin teclado.

**Qué pasa.** Tras mostrar la ventana se hace:

```rust
let _ = unsafe { SetForegroundWindow(hwnd) }; // verify actual state below
let _ = unsafe { SetFocus(hwnd) };            // returns previous focus, not success
let activated = unsafe { GetForegroundWindow() } == hwnd || unsafe { GetFocus() } == hwnd;
```

`SetFocus(hwnd)` se aplica a una ventana de la propia cola, por lo que normalmente tiene éxito aunque `SetForegroundWindow` haya sido denegado (la doc de `SetForegroundWindow` admite denegación incluso cumpliendo las condiciones, y en tal caso Windows hace parpadear el botón de la barra de tareas). En ese escenario `GetFocus()==hwnd` es verdadero y `activated` pasa; pero `GetFocus` solo acredita el foco **de nuestra cola**, no que la cola sea la de entrada. Si la activación fue denegada, los `WM_KEYDOWN` (incluido Escape) siguen yendo a la aplicación en primer plano y el overlay no los recibe. El comentario `1708-1710` dice que la comprobación existe para no dejar un overlay "invisible al teclado"; no lo garantiza.

Mitigación accidental: un clic sin arrastre produce rectángulo vacío y cancela, de modo que el usuario puede salir con el ratón; y `WM_ACTIVATE(WA_INACTIVE)` no reactiva (`capture.rs:1490-1499`). Aun así, el estado "sin teclado" contradice el contrato `capture.rs:21-22` ("Failed activation at open returns Err, not an unkillable overlay").

**Sugerencia.** Si se quiere garantizar teclado, exigir `GetForegroundWindow()==hwnd` (o el retorno de `SetForegroundWindow`) y no el OR con `GetFocus`; medir antes de cambiar, porque puede aumentar los `Err` espurios.

### FG-03 - Retorno de `SetForegroundWindow` ignorado en todas las rutas

**Ubicación:** `capture.rs:1713,1725,1810`; `capture_modes.rs:1146,1260`; `platform.rs:90`.

**Severidad:** Baja. **Estado:** Confirmado.

**Qué pasa.** Todos los intentos descartan el `BOOL` (0 = no se trajo al primer plano; Windows parpadea la taskbar). No se consulta `GetLastError`. En `show()` (`platform.rs:82-95`) esto deja el panel visible sin foco sin ninguna señal; en `capture.rs:1810` / `capture_modes.rs:1146` la restauración puede fallar en silencio. No es un fallo de seguridad ni de datos: es pérdida de la única señal disponible para diagnóstico y para explicar "el panel aparece sin foco". El retorno se ignora incluso en la ruta de activación fallida (`capture.rs:1716-1736`), donde la ventana ya no debería estar en primer plano.

**Sugerencia.** Capturar el valor y reflejarlo en el estado/mensaje de la UI (sin bucles de reintento ni trucos de `AttachThreadInput`), o al menos registrarlo en una build de diagnóstico.

### FG-04 - Restauración de foco condicionada al foreground, y `SetFocus` cruzado de hilo

**Ubicación:** `capture.rs:1796-1815`; `capture_modes.rs:1136-1153`.

**Severidad:** Baja. **Estado:** Confirmado.

**Qué pasa.** La restauración de foco está anidada:

```rust
if overlay_is_foreground {
    if !prev_foreground.is_null() && prev_foreground != hwnd_teardown {
        unsafe { SetForegroundWindow(prev_foreground) };
    }
    if overlay_has_focus && !prev_focus.is_null() {
        unsafe { SetFocus(prev_focus) };
    }
}
```

`overlay_has_focus` puede ser true con `overlay_is_foreground` false: `SetFocus` sobre una ventana propia puede tener éxito sin que la activación de primer plano se haya concedido (ver FG-02). En ese caso se omite la restauración de foco aunque el overlay haya tomado el foco de su cola. Hoy es inalcanzable por FG-01 (`prev_focus` NULL), pero si se corrige FG-01 esta condición seguiría impidiendo restaurar el foco cuando solo se tomó el foco. Además, como se dijo en FG-01, `SetFocus(prev_focus)` fallaría por ser otra cola.

**Sugerencia.** Decidir explícitamente si la restauración de foco se condiciona al foco (no al foreground) y documentarlo; el teardown ya muestrea ambos campos por separado.

### FG-05 - Carrera entre la muestra de propiedad y el `SetForegroundWindow` de cierre

**Ubicación:** `capture.rs:1793-1811`; `capture_modes.rs:1132-1152`.

**Severidad:** Baja. **Estado:** Hipotético (ventana de pocos milisegundos).

**Qué pasa.** Se muestrea `overlay_is_foreground` / `overlay_has_focus` en `1796-1797` y se decide/ejecuta la restauración en `1808-1811`, **después** de `DestroyWindow` (`1804`). Entre la muestra y el `SetForegroundWindow` el usuario puede cambiar de ventana (Alt+Tab, clic); la decisión ya está tomada y el `SetForegroundWindow(prev_foreground)` puede pisar esa elección (o ser denegado y hacer parpadear la taskbar). El contrato `capture.rs:31-32` promete "never override newer user focus"; solo se cumple si no hay cambio en ese hueco, porque no se revalida justo antes del `Set`. Mismo patrón en el selector de ventana.

**Sugerencia.** Revalidar `GetForegroundWindow()` inmediatamente antes del `SetForegroundWindow` (y usar su retorno), sin bucles ni reintentos.

### FG-06 - Dos instantáneas distintas del "foreground previo"; `fallback_focus` se toma demasiado pronto

**Ubicación:** `platform.rs:128-145` (`fallback_focus` en `143`), `platform.rs:149-161` (`restore_focus` en `154`); `capture.rs:1658-1660` y `1808-1811`; `ui.rs:308-338` (orden real).

**Severidad:** Media. **Estado:** Confirmado en lógica; Hipotético en ocurrencia (depende de cuándo complete Windows la transferencia de activación al ocultar).

**Qué pasa.** El flujo real es:

1. `hide_windows` oculta panel/HUD/galería en el hilo de UI y, **acto seguido**, guarda `fallback_focus = foreground()` (`platform.rs:143`).
2. El hilo trabajador hace `DwmFlush` (`ui.rs:333` -> `platform.rs:190-200`) y **más tarde** guarda `prev_foreground = GetForegroundWindow()` (`capture.rs:1659`).
3. Al terminar, `restore_if` compara `foreground() == fallback_focus` (`platform.rs:154`) para decidir si reenfoca el panel.

Al ocultar la ventana en primer plano, Windows puede (a) activar otra ventana antes de que `ShowWindow(SW_HIDE)` retorne, (b) dejar la transferencia pendiente y activarla después, o (c) dejar el primer plano en NULL. En (b)/(c), `fallback_focus` puede quedar como el HWND recién oculto o 0, mientras que `prev_foreground` (más tarde, tras `DwmFlush`) ya es otro valor. Entonces `restore_if` no reenfoca el panel aunque el usuario no haya cambiado de app; y `capture.rs` puede haber restaurado el otro valor, produciendo una transición de foco extra. El camino de error de `hide_windows` (`platform.rs:137-139`) toma una **tercera** muestra (`fallback_focus = foreground()` justo antes de revertir), con el mismo problema.

El `DwmFlush` previo a la captura hace que `prev_foreground` sea la muestra más fiable y `fallback_focus` la más expuesta. Este es el hallazgo más directamente relacionado con "el panel vuelve sin foco".

**Sugerencia.** Tomar una sola instantánea del foreground previo en un punto definido (p. ej., justo antes de ocultar, en el hilo de UI) y usarla para las dos decisiones, o no usar `fallback_focus` como prueba de "no cambió el usuario" (ver FG-07).

### FG-07 - La guardia de `restore_if` no detecta el regreso a la app previa

**Ubicación:** `platform.rs:147-161` (`restore_focus` en `154`, `show` en `157`); `ui.rs:335-338,373-375`; `capture.rs:1490-1499`.

**Severidad:** Media. **Estado:** Confirmado en lógica; el efecto final depende de si `SetForegroundWindow` se concede.

**Qué pasa.** `restore_focus = foreground() == fallback_focus` no demuestra que el usuario no cambiara de app; solo demuestra que el foreground **actual** coincide con el previo a la captura. Caso concreto: el usuario está en Chrome, pulsa el atajo, el panel se oculta y aparece el overlay. Pulsa Alt+Tab para cancelar: el overlay recibe `WM_ACTIVATE(WA_INACTIVE)` y cancela (`capture.rs:1490-1499`), y Windows activa la ventana siguiente, que típicamente es la anterior = Chrome = `fallback_focus`. Al volver del hilo de captura, `restore_if` ve `foreground()==fallback_focus`, muestra el panel y le da el foco: se lo quita a Chrome, que es justo la app a la que el usuario acababa de ir. Si Windows deniega el `SetForegroundWindow`, en su lugar parpadea el botón de la barra de tareas (documentado), que también es un artefacto visible.

El comentario `platform.rs:147-148` promete lo contrario ("If the user switched apps during the selection, don't restore focus to one of ours"). La igualdad de HWND no distingue "no hubo cambio" de "volvió".

**Sugerencia.** No derivar "no hubo cambio" de una igualdad de HWND. Alternativas: recordar si el overlay llegó a estar en primer plano y no reenfocar si la captura terminó por pérdida de activación; o comparar contra el foreground inmediatamente anterior al cierre; o usar el retorno de `SetForegroundWindow` para el mensaje.

### FG-08 - `cancel_pick` no es idempotente: pérdida de activación en teardown puede descartar una selección confirmada

**Ubicación:** `capture_modes.rs:754-759` (`cancel_pick`), `770-781` (`release_capture_if_ours`), `1096-1118` (`WM_CANCELMODE`/`WM_CLOSE`/`WM_ACTIVATE`), `1123-1163` (`shutdown_window_pick`). Contraste: `capture.rs:1086-1096` (`cancel` idempotente).

**Severidad:** Media (Alta si se reproduce). **Estado:** Hipotético el mecanismo (depende de que `DestroyWindow` entregue `WM_ACTIVATE(WA_INACTIVE)`); Confirmada la inconsistencia con `capture.rs`.

**Qué pasa.** En `capture.rs`, `cancel()` retorna si `done` ya está puesto, precisamente para que los mensajes de display/DPI/close/desactivación no sobrescriban `Outcome::Selected` (`capture.rs:1086-1096`). En `capture_modes.rs`, `cancel_pick` **no** comprueba `done`:

```rust
fn cancel_pick(ctx: &mut WindowPickState) {
    ctx.done = true;
    ctx.outcome.cancel();   // sobrescribe Selected si ya estaba hecho
    ctx.hovered = None;
    ctx.left_button_down = false;
}
```

Secuencia de riesgo: el usuario confirma con clic o Enter (`confirm_hovered`, `878-894`, deja `done=true`, `Selected`); el bucle sale; `shutdown_window_pick` llama a `release_capture_if_ours`, muestrea foreground/foco y ejecuta `DestroyWindow` (`1142`); la doc de `DestroyWindow` dice que desactiva la ventana y le quita el foco, lo que puede entregar sincrónicamente `WM_ACTIVATE(WA_INACTIVE)`/`WM_CANCELMODE`; el wndproc llama a `cancel_ctx` -> `cancel_pick` -> `Selected` pasa a `Cancelled`; `shutdown_window_pick` lee `ctx_final.outcome` **después** de `DestroyWindow` (`1160-1163`) y `pick_window` devuelve `Ok(None)` (`1324-1326`): una captura de ventana válida se descarta en silencio. Lo mismo aplica a `WM_CLOSE`/`WM_CANCELMODE` (`1096-1105`) y a `fail_pick` en la ruta de panic (`738-743`, `961-971`).

**Sugerencia.** Hacer `cancel_pick`/`fail_pick` idempotentes respecto de `done` (como `capture.rs`), o fijar/leer el `outcome` antes de `DestroyWindow`; añadir una prueba pura de que un cancel posterior no pisa `Selected`.

### FG-09 - `active_display()` usa el foreground para elegir monitor

**Ubicación:** `platform.rs:102-117`; llamadas en `ui.rs:212-213` (galería tras capturar) y `ui.rs:257-258` (HUD al abrir sesión).

**Severidad:** Baja. **Estado:** Confirmado en lógica; Hipotético en manifestación.

**Qué pasa.** `active_display` deriva el monitor de `GetForegroundWindow()` y, si es NULL, usa `DisplayTarget::UnderPointer`. Tras una captura, el foreground puede ser el panel (si la restauración funcionó), otra app, o NULL, según FG-03/FG-06/FG-07; la galería o el HUD pueden aparecer en un monitor distinto del que el usuario estaba usando. No es un problema de foco puro, pero comparte el mismo proxy ("el foreground dice dónde está el usuario").

**Sugerencia.** Elegir el monitor por la ventana propia correspondiente o por el punto del cursor, no por el foreground de otra app.

### FG-10 - Documentación vs implementación (informativa)

`capture.rs:30-35` y `capture_modes.rs:22-27` prometen liberar/restaurar foco y cursor "best effort" sin pisar el foco nuevo del usuario. Con FG-01, el foco y el cursor no se intentan restaurar en absoluto (muestras NULL). No es un defecto funcional adicional, pero el doc describe una capacidad que el hilo elegido no puede ejercer; conviene corregir el doc o el hilo, no ambos a medias.

## Lo que sí está bien (evita relecturas)

- `capture.rs:1089-1096`: cancelación idempotente; un `Selected` ya confirmado no se pisa.
- `capture.rs:1490-1499`: `WM_ACTIVATE(WA_INACTIVE)` cancela y **no** llama a `SetForegroundWindow`/`SetFocus` de vuelta (respeta "no reactivar").
- `capture.rs:1791-1797`: libera captura antes de muestrear la propiedad del foreground, y el muestreo es inmediatamente anterior a `DestroyWindow`.
- `capture.rs:1724,1809`: no restaura si el foreground previo es el propio overlay.
- `capture.rs:1072-1084` / `capture_modes.rs:770-781`: `ReleaseCapture` solo si la captura es nuestra.
- `capture.rs:1759-1768`: `WM_QUIT` se re-publica con el código original, no se consume.
- `platform.rs:61-95,149-161`: no escribe preferencias; oculta/muestra ventanas propias y el cursor se trata como compartido (no se destruye).

## Relación con F1-01 (sin cerrarlo)

Según la decisión 3 del tablero, F1-01 (parpadeo al abrir el selector) sigue abierto. Este informe **no** aporta evidencia de reproducción ni medición, así que no lo marca como resuelto. Solo deja dos mecanismos candidatos a contrastar, ambos condicionados a escenarios de denegación/tiempo:

- FG-02: si la activación se concede parcialmente (foco sin primer plano) o el estado se comprueba antes de que Windows lo refleje, el overlay podría abrirse y cerrarse de inmediato por `activated == false` (`capture.rs:1716-1737`), produciendo un parpadeo. **Hipotético; no medido.**
- FG-06/FG-07: las transiciones de foco al cerrar (restaurar `prev_foreground` y luego reenfocar el panel, o el rebote al volver a la app previa) pueden verse como parpadeo/robo de foco, pero ocurren al **cerrar**, no al abrir, y no explican por sí solas F1-01.

## Propuestas de verificación (no ejecutadas)

No se ejecutó nada. Si el coordinador quiere convertir lo hipotético en confirmado, una build de diagnóstico podría registrar, sin cambiar comportamiento:

- valor de retorno y `GetLastError` de cada `SetForegroundWindow`;
- `GetForegroundWindow()`, `GetFocus()` y `GetCursor()` en los puntos 1659, 1715, 1720-1721, 1796-1797 y 1808-1818, junto con el hilo;
- `fallback_focus` (`platform.rs:143`) y `prev_foreground` (`capture.rs:1659`) en la misma captura, para ver si discrepan;
- reproducir: (1) panel en primer plano en multi-monitor, (2) Alt+Tab durante la selección de región, (3) clic de ventana con el picker recién confirmado, (4) `SetForegroundWindow` forzado a fallar (sin trucos de producción, solo en prueba).

## Límites

- Análisis estático y documentación oficial; **sin compilación, sin ejecución, sin instrumentación y sin reproducción**. Las severidades "Media/Baja" son de impacto esperado, no medidas.
- Solo el ángulo foco/foreground. No se auditaron GDI, geometría, píxeles, DPI, clipboard ni preferencias, salvo lo imprescindible para explicar el flujo.
- No se revisó el interior de Rune para saber si repone el foco de teclado del panel tras `SetForegroundWindow`; eso puede enmascarar parte del impacto de FG-01/FG-04.
- No se verificó el comportamiento exacto de activación al ocultar una ventana en cada versión de Windows/escritorio; FG-06/FG-07/FG-08 quedan como hipótesis de tiempo hasta que se midan.
- Fuera de este ángulo y no reportado aquí: `select_region_impl` descarta el `Result` de `ensure_per_monitor_v2()` (`capture.rs:1553`); pertenece a otra revisión.

## Referencias

- `GetFocus` - devuelve el foco de la cola del hilo llamante; NULL si esa cola no tiene ventana con foco: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getfocus
- `GetCursor` - cursor del hilo; para el cursor global aunque no lo posea el hilo, usar `GetCursorInfo`: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getcursor
- `GetCursorInfo`: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getcursorinfo
- `SetFocus` - la ventana debe estar adjunta a la cola del hilo llamante; devuelve NULL si falla: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setfocus
- `SetForegroundWindow` - retorno 0 = no se trajo al primer plano; Windows restringe qué procesos pueden activar y parpadea la taskbar si se deniega: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow
- `DestroyWindow` - desactiva la ventana y le quita el foco al destruirla: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-destroywindow
- `GetForegroundWindow`: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getforegroundwindow

## Bloqueos / dudas para el coordinador

- Ningún bloqueo para este informe.
- Decisión pendiente: si se corrige FG-01/FG-04, ¿la restauración de foco debe hacerse en el hilo de UI (donde viven las ventanas propias) o se retira la promesa del doc de `capture.rs`/`capture_modes.rs`? Afecta a la propiedad de archivos (R-01).
- Decisión pendiente: FG-08 requiere tocar `cancel_pick`/`fail_pick` en `capture_modes.rs`; no se editó por ser solo lectura y por propiedad de R-01.
- No se propone cambiar la política de `SetForegroundWindow` (sin `AttachThreadInput` ni bucles); el informe solo señala la pérdida de señal y las carreras.
