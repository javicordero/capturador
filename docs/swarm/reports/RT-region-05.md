# RT-region-05 - Auditoría de cancelación/idempotencia en `src/capture.rs`

- Fecha: 2026-12-07/08 (hora local del sistema, ~23:47).
- Worker: DeepSeek V4.1 Flash 1017 (`opencode-go/deepseek-v4.1-flash#high`), subagente de revisión.
- Alcance: **solo** `src/capture.rs`, **solo** desde el ángulo cancelación/idempotencia.
- Método: lectura estática. **No** se ejecutó `cargo`, ni binarios, ni pruebas; no se editó código.
- Snapshot analizado: SHA256 `B89BE1000C7466D61B837EB9EE930C766425DDB49F24FC665369F6FC1882BD39`,
  `LastWriteTime = 2026-12-07 23:47:12`, 2482 líneas.
- **Aviso de concurrencia**: el archivo cambió al menos tres veces durante esta lectura
  (`paint` pasó a recibir `dirty`; `ensure_per_monitor_v2()` pasó de resultado ignorado a
  propagado con `?`; el bloque de `run_overlay` se desplazó +31 líneas y luego ±1). Los números
  de línea son válidos solo para el snapshot anterior. Por eso cada hallazgo cita además el
  mensaje/función y el fragmento de código; **revalidar líneas antes de aplicar cualquier fix**.

## Veredicto

Para las rutas auditadas, `capture.rs` cumple el contrato de idempotencia del encabezado del
módulo (líneas 12-20): **ningún mensaje auditado puede sobrescribir `Outcome::Selected` ya
fijado por `WM_LBUTTONUP`**. La propiedad no está repartida por handler: está centralizada en
`cancel()` y en el orden interno de `WM_LBUTTONUP`. No se encontraron defectos confirmados de
severidad alta o media en este ángulo. Los hallazgos restantes son de robustez, documentación,
cobertura de pruebas y una observación colateral fuera de alcance.

## Matriz «¿respeta `done == true`?»

| Mensaje / ruta | Línea aprox. | ¿Comprueba `done` en el handler? | Efecto con `done == true` y `Outcome::Selected` |
|---|---|---|---|
| `WM_LBUTTONUP` | 1459-1496 | Sí (`already_done`, 1465) | No-op; no reescribe `outcome` |
| `WM_CAPTURECHANGED` | 1497-1504 | Sí (1498) | No-op sobre el resultado; solo `selecting = false` |
| `WM_CANCELMODE` | 1505-1512 | Sí (1506) | No-op sobre el resultado; libera captura |
| `WM_ACTIVATE(WA_INACTIVE)` | 1513-1524 | No local; guarda en `cancel()` | No-op sobre el resultado; libera captura |
| `WM_DISPLAYCHANGE` | 1539-1545 | No local; guarda en `cancel()` | No-op sobre el resultado |
| `WM_DPICHANGED` | 1546-1551 | No local; guarda en `cancel()` | No-op sobre el resultado |
| `WM_CLOSE` | 1552-1557 | No local; guarda en `cancel()` | No-op sobre el resultado; la ventana sigue viva hasta el teardown |
| fallo de `WM_PAINT` | 1403-1406 | Sí (1403) | No cancela |
| `GetMessageW == -1` | 1788-1790 | No local; guarda | No-op |
| `WM_QUIT` | 1801-1803 | No local; guarda | No-op; se re-publica el quit |
| fallback de pánico | 1329-1340 | No local; guarda | No-op; `Selected` se conserva |

Invariante comprobado por lectura: `done == true` implica `outcome` en {Selected, Cancelled};
`Pending` solo antes de terminar. La rama `Outcome::Cancelled | Outcome::Pending => Ok(None)`
(1877) es defensa en profundidad.

## Detalle de hallazgos

### RT05-01 - Idempotencia centralizada en `cancel()`; los handlers no comprueban `done` - Baja - Confirmado (no es defecto hoy)

`cancel()` (1090-1097):

```rust
fn cancel(ctx: &mut OverlayState) {
    if ctx.done {
        return;
    }
    ctx.selecting = false;
    ctx.outcome.cancel();
    ctx.done = true;
}
```

`WM_ACTIVATE` (1513-1524), `WM_DISPLAYCHANGE` (1539-1545), `WM_DPICHANGED` (1546-1551) y
`WM_CLOSE` (1552-1557) llaman a `cancel_ctx` sin comprobar antes `done`, y a continuación
`release_capture_if_ours(hwnd)`. El resultado es correcto **solo** por el early return de
`cancel()`. Es la garantía que exige el contrato (encabezado, líneas 16-19) y se cumple, pero
el patrón es frágil ante mantenimiento: cualquier refactor de `cancel()` (o un handler nuevo
que escriba `outcome` directamente) reintroduciría la pérdida de `Selected` sin que ninguna
prueba de handler lo detecte (ver RT05-08). Sugerencia (para el dueño del archivo, no aplicada):
usar una única función `cancel_if_pending`/`finish_cancel` y que todos los handlers la llamen,
o repetir el `if !done` local como en `WM_CAPTURECHANGED`.

Nota menor: tras un `Selected`, esos handlers siguen ejecutando `release_capture_if_ours`
(innecesario: la captura ya se soltó en `WM_LBUTTONUP`; `GetCapture() != hwnd` implica no-op).
Es inocuo, pero un `WM_CAPTURECHANGED` anidado (si alguna vez hubiera captura retenida) vuelve
a entrar en el handler con `done == true`, que está protegido.

### RT05-02 - `WM_CAPTURECHANGED` y `WM_CANCELMODE` sí respetan `done`; el `selecting = false` posterior es inocuo - Informativo - Confirmado

`WM_CAPTURECHANGED` (1497-1504):

```rust
WM_CAPTURECHANGED => {
    let done = unsafe { (*ctx_ptr).done };
    if !done {
        unsafe { cancel_ctx(ctx_ptr) };
    }
    unsafe { (*ctx_ptr).selecting = false };
    0
}
```

`WM_CANCELMODE` (1505-1512) es equivalente más `release_capture_if_ours`. Con `Selected` ya
fijado no se toca `outcome`; escribir `selecting = false` es inerte (el camino `Selected` ya
la puso a `false` en 1483). Confirmado: **no descartan `Selected`**.

Única observación teórica: `WM_CAPTURECHANGED` es síncrono y puede reentrar desde cualquier
`SetCapture`/`ReleaseCapture`. Si en el futuro `WM_LBUTTONDOWN` llamara a `SetCapture` cuando
la captura ya fuera nuestra (hoy no ocurre: la captura previa nunca es de este overlay), el
mensaje anidado podría poner `selecting = false` justo tras iniciar el arrastre. Hoy no es
alcanzable; se deja como nota de mantenimiento, no como defecto.

### RT05-03 - Reentrada síncrona durante `WM_LBUTTONUP`: orden correcto - Informativo - Confirmado

Secuencia real (1459-1496, `release_capture_if_ours` en 1073-1085):

1. `selecting` leído al entrar (1459); si es `false`, no hace nada.
2. `cursor_pos` (1462) usa `GetCursorPos`, que **no** despacha mensajes: no hay reentrada antes
   de fijar `done`.
3. Se releen `selecting` y `done` (1463-1465); si ya hay `done`, no se reescribe nada.
4. `selection_rect_client` es puro (sin Win32, sin asignaciones que puedan entrar en pánico).
5. Se escriben `current`, `selecting = false`, `outcome` y **por último** `done = true`
   (1480-1485). Entre esas escrituras no hay ninguna llamada.
6. `release_capture_if_ours(hwnd)` (1491): `GetCapture() == hwnd`, entonces `ReleaseCapture()`,
   que **envía síncronamente** `WM_CAPTURECHANGED` a esta ventana. El handler anidado (1497)
   lee `done == true`, no cancela, pone `selecting = false` y retorna.
7. El handler externo no lee ni escribe `ctx` después de la llamada reentrante (comentario
   1486-1490) y devuelve `0`.

No hay `&mut`/`&` a `OverlayState` vivo durante `ReleaseCapture`: todo son lecturas/escrituras
por puntero crudo antes o después, por lo que no hay aliasing ni UB. Además `overlay_wndproc`
envuelve **cada** invocación en `catch_unwind` (1322-1341); un pánico en el handler anidado se
captura allí y su fallback llama a `cancel_ctx`, que con `done == true` es no-op: no hay doble
cancelación ni pérdida de `Selected`.

**Conclusión**: la ventana de reentrada está cerrada correctamente. Condición a preservar: fijar
`done` **antes** de cualquier `ReleaseCapture`/`InvalidateRect`/`DefWindowProcW` y no tocar `ctx`
después de la llamada reentrante. El comentario 1467-1469 ya lo documenta.

### RT05-04 - `SetCapture` no se verifica - Baja - Hipotético

En `WM_LBUTTONDOWN` (1427):

```rust
unsafe { SetCapture(hwnd) };
invalidate(hwnd);
```

No se comprueba el retorno ni `GetCapture() == hwnd`. Si `SetCapture` fallara (los casos
documentados de fallo son raros, p. ej. ventana no activa), el overlay quedaría con
`selecting = true` **sin** captura: el `WM_LBUTTONUP` liberado fuera del cliente no llegaría,
el arrastre se quedaría «pegado» y habría que salir con Escape, Alt+Tab o cierre (que sí
cancelan). No afecta a una selección ya completada ni descarta `Selected`; es robustez de
entrada, no idempotencia. Probabilidad baja; severidad baja. Fix sugerido (no aplicado):
tras `SetCapture`, si `GetCapture() != hwnd`, `cancel_ctx` + `invalidate`.

### RT05-05 - `WA_INACTIVE` síncrono durante la apertura puede cancelar antes de la primera pintura - Baja - Hipotético

Secuencia de apertura (1744-1748): `ShowWindow(SW_SHOW)`, `SetWindowPos(HWND_TOPMOST)`,
`SetForegroundWindow`, `SetFocus`, verificación `activated`. `ShowWindow`/`SetForegroundWindow`
pueden despachar `WM_ACTIVATE(WA_INACTIVE)` síncronamente; el handler (1513) llama a `cancel()`,
fija `done = true` y el bucle modal (1783) no llega a ejecutarse. Resultado: ventana mostrada y
destruida casi de inmediato, `Ok(None)`. Es coherente con «pérdida de activación cancela», pero
produce un abrir/cerrar visible que podría contribuir al defecto de parpadeo F1-01 (abierto,
sin resolver; ver `docs/swarm-status.md`, decisión 3). El orden real de mensajes no se verificó
en runtime (prohibido en esta revisión): hipótesis a medir por quien reproduzca F1-01.

### RT05-06 - `WM_ACTIVATE(WA_INACTIVE)` durante `DestroyWindow` - Informativo - Confirmado (protegido)

`DestroyWindow` (1837) puede entregar `WM_ACTIVATE(WA_INACTIVE)`/`WM_KILLFOCUS` antes de
`WM_DESTROY`. En `capture.rs` esto está cubierto: `done == true` (por `Selected` o por
cancelación) hace que `cancel()` retorne sin tocar `outcome` (1091-1093). Tras `WM_DESTROY`,
`GWLP_USERDATA` queda a 0 (1362) y todo cae en `DefWindowProcW`, sin acceso al contexto.
No hay uso después de liberar: `Box::from_raw` ocurre después de `DestroyWindow` (1858).
Escenario que justifica el guard; se documenta como verificación positiva.

### RT05-07 - Cabecera del módulo imprecisa sobre `Ok(None)` - Baja - Confirmado (documentación)

Líneas 12-19: se enumeran `WM_CAPTURECHANGED`, `WM_CANCELMODE`, `WM_ACTIVATE(WA_INACTIVE)`,
`WM_DISPLAYCHANGE`, `WM_DPICHANGED`, `WM_CLOSE` como productores de `Ok(None)`, y después se
aclara que solo cancelan con `done == false`. Ambas frases se leen contradictorias: si ya hay
`Selected`, esos mensajes **no** producen `Ok(None)`. Además la frase «only cancel while
`done == false`» describe el efecto de `cancel()`, no una comprobación en cada handler.
Sugerencia: «cancela si la selección sigue pendiente; no altera un `Selected` ya completado».
No afecta al comportamiento.

### RT05-08 - Hueco de cobertura: se prueba `cancel()`, no los handlers - Baja - Confirmado

Existe `cancel_is_idempotent_and_keeps_a_completed_selection` (2403-2438) que construye
`OverlayState` con `done: true, outcome: Selected` y verifica que `cancel()` no lo pisa, más el
doble cancel. Es una buena prueba de la **función**, pero:

- No ejercita `overlay_wndproc_inner` ni el orden de `WM_LBUTTONUP` (requiere `HWND`; no hay
  prueba de integración Win32).
- No detectaría que un handler nuevo escriba `outcome` sin pasar por `cancel()`.
- No cubre el orden «`done` antes de `ReleaseCapture`».

Propuesta (para el dueño del archivo): extraer la decisión de `WM_LBUTTONUP` a una función pura
`click_outcome(selecting, already_done, anchor, p, origin, w, h) -> Option<(Outcome, bool)>` y
probarla; y, si se quiere cobertura de handlers, un `#[cfg(test)]` que simule la secuencia de
estados con un `cancel_if_pending` compartido. No se ejecutó nada: la suite no se corrió en esta
revisión.

### RT05-09 - Colateral, FUERA DE ALCANCE: `capture_modes.rs` no tiene guarda de idempotencia - Media - Hipotético (no auditado)

`src/capture_modes.rs` es un módulo incluido por `capture.rs` (`#[path]`) y contiene su propio
overlay (selector de ventana). Su `cancel_pick` (754-759) **no** comprueba `done`:

```rust
fn cancel_pick(ctx: &mut WindowPickState) {
    ctx.done = true;
    ctx.outcome.cancel();   // sobrescribe también un Selected ya fijado
    // ...
}
```

y sus handlers `WM_CANCELMODE`/`WM_CLOSE`/`WM_DISPLAYCHANGE`/`WM_DPICHANGED`/`WM_ACTIVATE`
(1096-1118) lo llaman directamente. Tampoco maneja `WM_CAPTURECHANGED`. Si Windows entrega un
`WM_ACTIVATE(WA_INACTIVE)` durante `DestroyWindow` **antes** de `WM_DESTROY` (mismo escenario de
RT05-06, donde `capture.rs` sí está protegido), `WindowPickOutcome::Selected` se convertiría en
`Cancelled` y `shutdown_window_pick` (1123-1172) devolvería `Ok(None)`. No verifiqué el orden
real de mensajes ni ejecuté nada; el archivo además estaba siendo modificado (23:47:05). **No
forma parte de RT-region-05 y no debe corregirse desde esta tarea**: requiere tarea propia y
coordinación con R-01 (propietario de `capture.rs`/`capture_modes.rs`). Se reporta solo como
handoff.

## Límites del informe

- Análisis estático; sin compilación, sin `cargo test`, sin ejecución del binario (por
  instrucción). No hay evidencia empírica del orden de mensajes de Windows; las afirmaciones
  sobre `WM_CAPTURECHANGED`/`WM_ACTIVATE` síncronos se basan en la documentación Win32 y en el
  propio contrato del módulo, no en medición.
- El archivo se editó concurrentemente durante la revisión; los números de línea pueden haber
  cambiado. Se citan mensaje + fragmento para reubicarlos.
- No se revisaron otras propiedades (pintado incremental, GDI, DPI, memoria, crop) salvo lo
  imprescindible para el ángulo de cancelación.
- RT05-09 queda explícitamente fuera de alcance y sin confirmar; no editar `capture_modes.rs`
  desde aquí.
