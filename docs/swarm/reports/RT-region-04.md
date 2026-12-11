# RT-region-04: Reentrancia del WndProc (`src/capture.rs` + `src/capture_modes.rs`)

- **Tarea:** RT-region-04 (subagente de R-01). Angulo exclusivo: reentrancia del `WndProc` -
  `SetCapture`/`ReleaseCapture`/`BeginPaint`/`EndPaint`/`ShowWindow`/`DefWindowProcW` como llamadas
  reentrantes, referencias vivas a `OverlayState`/`WindowPickState` a traves de llamadas sincronas,
  orden `done` frente a `ReleaseCapture` en `WM_LBUTTONUP`, y `catch_unwind` en callbacks FFI.
- **Archivos auditados:** `src/capture.rs` (2 482 lineas) y `src/capture_modes.rs` (1 831 lineas).
- **Snapshot de referencia (obligatorio para leer las lineas):** `capture.rs` SHA256
  `B89BE1000C7466D6...`; `capture_modes.rs` SHA256 `CD0BFFF65FD0084B...` (2026-12-07, ~23:5x).
  **Los dos archivos se editaron mientras revisaba** (ver R4-10): los numeros de linea solo son
  validos para ese snapshot.
- **Modo:** solo lectura estatica. No se compilo, no se ejecuto `cargo`, no se modifico ninguna
  fuente; este informe es el unico artefacto escrito.
- **Metodo:** para cada mensaje del wndproc se siguio el orden real de llamadas sincronas que Windows
  puede re-despachar al mismo wndproc y se comprobo, sentencia a sentencia, si existia un `&`/`&mut`
  vivo al pointee, si `done` se fijaba antes del `ReleaseCapture`, y que ocurre en la ruta de panico.

## Nota de re-anclaje (archivos en cambio)

Este cuerpo se redacto sobre el snapshot `B89BE100...` / `CD0BFFF6...`. Verificacion posterior
(`capture.rs` SHA256 `7128F04BE016E417...`, 2 482 lineas; `capture_modes.rs` SHA256
`B1A1219D95057BBC...`, 1 839 lineas):

- Todas las referencias a `capture.rs` siguen siendo exactas (comprobadas con `grep`: `WM_LBUTTONUP`
  en 1459, `done = true` en 1485, `release_capture_if_ours` en 1492, `WM_CAPTURECHANGED` en 1497,
  `cancel` en 1090, `&*ctx_ptr` en 1175, `EndPaint` en 1402).
- En `capture_modes.rs` el archivo crecio 8 lineas: **sumar +8** a las referencias de este informe
  (`facts_for_with` 543, `query` 554, `fail_pick` 746, `cancel_pick` 762, `confirm_hovered` 887,
  `WM_LBUTTONDOWN` 1069, `WM_LBUTTONUP` 1077, `window_cheap_rect` 1364). El orden
  `ReleaseCapture` antes de `confirm_hovered` y la ausencia de `WM_CAPTURECHANGED` en el picker siguen
  igual (grep sin coincidencias para `WM_CAPTURECHANGED` en `capture_modes.rs`).
- Conclusiones sin cambios: R4-01..R4-10 siguen vigentes con esas lineas.

## Resumen ejecutivo

**El motor de region (`capture.rs`) cumple el invariante central** que pedia el coordinador: en
`WM_LBUTTONUP` fija `outcome` + `done` **antes** de `ReleaseCapture`, y no toca el contexto despues de
esa llamada; el `WM_CAPTURECHANGED` anidado ve `done == true` y solo escribe `selecting = false`.
`cancel()` es idempotente y `cancel_ctx` no hace ninguna llamada Win32 dentro del prestamo. No encontre
ninguna referencia a `OverlayState` viva a traves de `SetCapture`, `ReleaseCapture`, `BeginPaint`,
`EndPaint`, `ShowWindow`, `SetWindowPos`, `DefWindowProcW` ni `SetFocus`/`SetForegroundWindow`.

**El selector de ventana (`capture_modes.rs`) no cumple el mismo invariante**: fija `done` *despues*
de `ReleaseCapture`, y no tiene handler de `WM_CAPTURECHANGED` (la perdida de captura es invisible).
Hoy no corrompe el resultado porque `confirm_hovered` esta guardado por una relectura de `done`, pero la
robustez depende de esa ausencia de handler. Ademas `fail_pick`/`cancel_pick` **no** son idempotentes
(no miran `done`), a diferencia de `cancel()` en region, asi que si pueden pisar una seleccion ya
completada si llegasen a ejecutarse despues.

| ID | Severidad | Estado | Ubicacion (snapshot) | Resumen |
|---|---|---|---|---|
| R4-01 | Media (impacto); disparo hipotetico | **Confirmado** el orden, impacto hipotetico | `capture_modes.rs:1069-1082`, `879-895` | El picker fija `done` en `confirm_hovered` **despues** de `ReleaseCapture`: no se cumple el invariante "done antes de soltar captura" |
| R4-02 | Baja | **Confirmado** estructural, dano hipotetico | `capture_modes.rs:1007-1126` | El picker no maneja `WM_CAPTURECHANGED`: la perdida de captura externa no cancela y deja `left_button_down == true` |
| R4-03 | Media-baja | **Confirmado** estructural, disparo hipotetico | `capture_modes.rs:738-759` frente a `capture.rs:1090-1097` | `fail_pick`/`cancel_pick` no son idempotentes: pueden sobrescribir `Selected` con `Cancelled`/`Failed` |
| R4-04 | Baja | Hecho **confirmado**, UB hipotetico | `capture_modes.rs:535-553`, `556-570`, `577-581` | `facts_for_with` mantiene `&mut WindowFactsCache` vivo durante llamadas Win32/DWM; el comentario SAFETY que lo niega es incorrecto |
| R4-05 | Baja | **Confirmado** estructural, disparo hipotetico | `capture.rs:1384-1408`; `capture_modes.rs:1007-1047` | Un panico dentro del pintado salta a `catch_unwind` sin ejecutar `EndPaint` (par `BeginPaint`/`EndPaint` desbalanceado) |
| R4-06 | Baja | **Confirmado** | `capture.rs:1394-1399` | `BeginPaint` que devuelve `NULL` se trata como pintado correcto: no cancela, no informa, no repinta |
| R4-07 | Baja por probabilidad, alta por impacto | Hipotetico | `capture.rs:1351-1361`, `1329-1341`; `capture_modes.rs:985-997`, `960-974` | Un panico en `WM_CREATE` deja `GWLP_USERDATA = 0`: el fallback no puede cancelar y el overlay queda sin via de cierre |
| R4-08 | Media (impacto) | Hipotetico | `capture.rs:1838`+`1858`, `1756`+`1769`; `capture_modes.rs:1147`+`1161`, `1244` | `DestroyWindow` sin comprobar y `Box::from_raw` immediato: si falla, la ventana viva apunta a un contexto liberado (UAF) |
| R4-09 | Informativa | **Confirmado** | `capture.rs:1417-1430`, `1431-1458`; `capture_modes.rs:1061-1068` | Escrituras al contexto despues de que `done` pudiera estar fijado: inofensivas hoy, pero no son no-op formales |
| R4-10 | Informativa (coordinacion) | **Confirmado** | ambos archivos | Los archivos cambiaron 3 veces durante la revision; el informe queda anclado a un hash |

## Invariantes verificados como correctos

| Invariante | Ubicacion | Evidencia |
|---|---|---|
| `WM_LBUTTONUP` de region fija `outcome`+`done` **antes** de `ReleaseCapture` | `capture.rs:1481-1492` | Escritura en `1481-1486`, `release_capture_if_ours(hwnd)` en `1492`; no hay lectura ni escritura de `ctx` despues |
| El `WM_CAPTURECHANGED` anidado no pisa una seleccion hecha | `capture.rs:1497-1504` | Lee `done` y solo cancela si `!done`; `cancel()` sale temprano con `done` (`1090-1097`) |
| `cancel()` idempotente y `cancel_ctx` sin llamadas Win32 dentro del prestamo | `capture.rs:1090-1107` | El `&mut *ctx_ptr` vive solo lo que dura `cancel(ctx)`, que no invoca Win32 |
| `WM_LBUTTONUP` de region no usa el contexto tras el callback reentrante | `capture.rs:1487-1496` | Comentario y codigo coherentes: nada despues de `release_capture_if_ours` |
| `paint()` no retiene referencias al contexto a traves de GDI | `capture.rs:1141-1216` | Copia escalares; el unico `&*ctx_ptr` (`1175`) se consume en `client_selection()` y produce un `RectI` propio antes del segundo `BitBlt` (`1188-1199`) |
| `WM_PAINT` de region: `BeginPaint`/`EndPaint` sin referencias y relectura de `done` | `capture.rs:1384-1407` | `ps` es local; `paint_ok` es valor propio; `done` se relee en `1403` |
| `WM_MOUSEMOVE` de region copia escalares antes de `invalidate_move` | `capture.rs:1431-1458` | `anchor/origin/width/height` copiados antes de invalidar; sin `&ctx` |
| `ShowWindow`/`SetWindowPos`/`SetForegroundWindow`/`SetFocus` sin contexto prestado | `capture.rs:1745-1747` | Solo `ctx_ptr` crudo en el ambito; lecturas posteriores (`1750-1752`) son nuevas |
| `UpdateWindow` reentrante neutralizado por la condicion del bucle | `capture.rs:1774`, `1784` | Un `done` fijado por mensajes anidados durante el primer pintado termina el bucle sin mas despacho |
| `paint_picker` copia el estado y suelta la referencia antes de GDI | `capture_modes.rs:902-948` | El bloque `let ctx = &*ctx_ptr` (`911-919`) termina con escalares y un `Option<RECT>` copiados |
| `catch_unwind` en los dos wndprocs y en los callbacks FFI | `capture.rs:1323-1342`; `capture_modes.rs:956-975`, `443-446`, `877` | Ningun panico puede cruzar `extern "system"`; `AssertUnwindSafe` no tapa un `&mut` vivo (los prestamos son locales) |
| Un unwind en `facts_for_with` no deja la cache corrupta | `capture_modes.rs:546-552` | `query` corre antes de cualquier mutacion del `HashMap`; si desenrolla, no se inserta nada |

## Hallazgos detallados

### R4-01: el picker fija `done` **despues** de `ReleaseCapture` (Media por impacto; orden confirmado, dano hipotetico)

`src/capture_modes.rs:1069-1082` (`WM_LBUTTONUP`) y `879-895` (`confirm_hovered`).

Traza real del mensaje: `left_button_down = false` (`1072`), `update_hover` (`1074`, hace
`EnumWindows` + DWM), `release_capture_if_ours(hwnd)` (`1075`, puede enviar `WM_CAPTURECHANGED`
sincrono), relectura de `done` (`1077`) y `confirm_hovered` (`1078`), que fija `done` y
`Outcome::Selected` en `891-893`.

Es exactamente el orden inverso al de region (`capture.rs:1481-1492`) y al invariante que pidio el
coordinador. Consecuencia actual: ninguna corrupcion, porque (a) `confirm_hovered` esta guardado por
`if !done` y (b) el picker no tiene handler de `WM_CAPTURECHANGED`, asi que el `ReleaseCapture` no
puede cancelar. Pero el diseno queda **acoplado a esa ausencia**: el dia que se anada R4-02 (handler de
captura perdida, como el de region), este orden convierte cada clic valido en una cancelacion
(`Ok(None)`) en cuanto `SetCapture`/`ReleaseCapture` dispare el mensaje anidado. Ademas, si durante el
`release` se entregase un `WM_ACTIVATE(WA_INACTIVE)` (activacion denegada a mitad), el `done` quedaria
fijado por el cancel y el clic se perderia silenciosamente como "cancelacion de usuario", que es justo
la clase de error que el contrato del modulo dice no cometer.

Sugerencia (no aplicada): copiar `hovered` y escribir `done`/`outcome` **antes** de
`release_capture_if_ours`, igual que region; el `release` pasa a ser lo ultimo (como en
`capture.rs:1492`).

### R4-02: el picker no maneja `WM_CAPTURECHANGED` (Baja; estructural confirmado)

`src/capture_modes.rs:1007-1126` (el match completo no tiene rama `WM_CAPTURECHANGED`; cae en
`_ => DefWindowProcW`, `1124`). Contraste: `capture.rs:1497-1504` si lo trata y cancela.

Efectos: (1) si otra ventana del hilo toma la captura o el sistema la revoca, el picker sigue
"seleccionando" sin captura; (2) `left_button_down` queda en `true` si la perdida ocurre antes del
`WM_LBUTTONUP`, de modo que un `WM_LBUTTONUP` posterior (aunque el boton no se hubiera pulsado sobre el
overlay) pasa por `1073` y confirma el hover actual; (3) el contrato del picker (doc del modulo,
lineas 20-23) enumera cancelacion por perdida de foco, `WM_CANCELMODE`, etc., pero no por perdida de
captura: la omision es deliberada o un olvido, y hoy nadie lo declara.

Sugerencia: decidir el contrato y documentarlo; si se anade la rama, hacerlo junto con R4-01.

### R4-03: `fail_pick`/`cancel_pick` no son idempotentes (Media-baja; estructural confirmado)

`src/capture_modes.rs:738-743` y `754-759` escriben `done = true` y **sobrescriben** `outcome` sin mirar
`done`, al contrario que `capture.rs:1090-1097` (`if ctx.done { return; }`). Rutas que pueden alcanzarlos
despues de una seleccion valida:

- `WM_ACTIVATE(WA_INACTIVE)` (`1116-1123`), `WM_CANCELMODE` (`1101`), `WM_CLOSE`, `WM_DISPLAYCHANGE`
  llaman `cancel_ctx`, y `Selected` se convierte en `Cancelled`.
- La ruta de panico del wndproc (`956-975`) llama `fail_ctx`, y `Selected` se convierte en `Failed`
  (`Err("failed to paint...")`), con un error de pintado que no ocurrio.

En el flujo actual el bucle sale en cuanto `done` se fija y no queda despacho pendiente, por lo que el
disparo requiere un mensaje anidado entregado dentro del mismo handler (por ejemplo durante
`release_capture_if_ours` o `DwmFlush`) o un panico posterior. Se clasifica media-baja: la probabilidad
es baja, pero el resultado (una seleccion valida reportada como cancelacion o error) es exactamente lo
que el contrato prohibe, y el arreglo es de una linea.

Sugerencia: guarda `if ctx.done { return; }` al inicio de `cancel_pick` y `fail_pick` (o un
`done`-check en `cancel_ctx`/`fail_ctx`).
### R4-04: `&mut WindowFactsCache` vivo durante Win32/DWM; comentario SAFETY incorrecto (Baja)

`src/capture_modes.rs:535-553` (`facts_for_with`) y `556-570` (`query_window_facts`).

`facts_for_with` recibe `&mut self` y en `546` llama `query(hwnd, now)`, que en produccion es
`query_window_facts`: `IsWindowVisible` (`559`), `GetWindowThreadProcessId` (`560`, via
`window_is_own_or_unknown_process`) y `DwmGetWindowAttribute` (`563`, via `window_is_cloaked`). Durante
esas llamadas el prestamo mutable al `HashMap` **sigue vivo**. El comentario de seguridad de
`577-579` afirma lo contrario ("no reference is retained across the Win32 calls it makes"): es falso
para el `&mut self` interno, aunque es cierto para el `*mut WindowFactsCache` del llamador.

Hoy no hay UB demostrable: nada mas toca la cache durante esas llamadas y `query` corre antes de la
unica mutacion (`548-551`). El riesgo es de evolucion: si alguno de esos calls despachase un mensaje a
nuestra ventana (USER32/DWM suelen ser locales, pero `GetWindowRect` y DWM pueden reenviar mensajes en
escenarios de no-cliente) y el handler llamara `update_hover`, se crearian dos `&mut` al mismo
`HashMap` (`window_is_eligible:580` llama `facts_for`). Eso es UB real, no una violacion de estilo.

Sugerencia: sacar la consulta fuera del prestamo (devolver "stale" y consultar antes de tomar
`&mut self`), o pasar `query` como campo y ejecutarla antes del `&mut self`; y corregir el comentario.

### R4-05: `BeginPaint`/`EndPaint` desbalanceado en la ruta de panico (Baja; solapa GDI-01 de RT-region-03)

`src/capture.rs:1384-1408` (`EndPaint` en `1402`, despues de `paint` en `1397`) y
`src/capture_modes.rs:1007-1047` (`EndPaint` en `1037`, despues de `paint_picker` en `1036`).

Si `paint`/`paint_picker` desenrolla, el unwind sale de `overlay_wndproc_inner` /
`window_pick_wndproc_inner` y lo captura `catch_unwind` (`capture.rs:1323`, `capture_modes.rs:956`)
**sin ejecutar `EndPaint`**. El par obligatorio queda roto: HDC no liberado, region de actualizacion
no validada (Windows reencola `WM_PAINT`, posible bucle de repintado) y, si el panico ocurre tras
`SelectObject(hdc, resources.font)` (`capture.rs:1262`), el HFONT sigue seleccionado.

Desde el angulo de reentrancia anado un matiz que no estaba en GDI-01: en la ruta de region, el
fallback de panico (`1329-1341`) ejecuta `cancel_ctx` y `release_capture_if_ours` **mientras** el DC de
pintura sigue sin `EndPaint`. Si ese `release` reentra en `WM_PAINT` (posible si el unwind dejo `ps` a
medias y hay invalidacion pendiente), el wndproc anidado vuelve a llamar `BeginPaint` sobre el mismo
HWND con el par anterior abierto. Windows suele tolerarlo, pero es un estado no soportado por el
contrato de GDI. Disparador: solo panico (OOM con `panic=unwind`, aritmetica en debug). Sugerencia:
guard con `Drop` que llame `EndPaint`, o `catch_unwind` local dentro de la rama.

### R4-06: `BeginPaint NULL` tratado como exito en region (Baja; confirmado)

`src/capture.rs:1394-1399`: `let paint_ok = if hdc.is_null() { true } else { paint(...) }`.

Un fallo de `BeginPaint` (sin DC, sin region) no cancela, no devuelve `Err` y no deja constancia; el
overlay puede quedarse con contenido obsoleto o en blanco y el usuario solo ve una ventana que no
responde visualmente. El picker hace lo contrario y correcto (`fail_ctx` en `1012-1013`). No es
reentrancia pura, pero es el par `BeginPaint`/`EndPaint` que el alcance pedia revisar, y la asimetria
entre los dos modulos es un indicio de copia divergente. Sugerencia: tratar `NULL` como fallo de
pintado (cancelar) o, como minimo, documentarlo.

### R4-07: panico en `WM_CREATE` deja el overlay sin contexto y sin via de cierre (Baja por probabilidad, alta por impacto)

`src/capture.rs:1351-1361` y `capture_modes.rs:985-997` guardan el puntero con
`SetWindowLongPtrW(hwnd, GWLP_USERDATA, params)`, y el fallback de panico lo recupera de ahi
(`capture.rs:1332`, `capture_modes.rs:963-968`).

Si el panico ocurre **antes** de esa escritura (o si `create`/`lpCreateParams` fuese nulo), el fallback
obtiene `null`, no cancela nada, y todos los mensajes posteriores caen en `DefWindowProcW`
(`capture.rs:1368-1372`, `capture_modes.rs:1001-1004`). Consecuencia: `Escape` no cancela
(`WM_KEYDOWN` se reenvia a `DefWindowProcW`), `WM_ACTIVATE(WA_INACTIVE)` tampoco, y ni `run_overlay`
ni `pick_window` detectan que el contexto nunca se registro; la ventana modal solo desaparece con
`WM_QUIT` o error de `GetMessageW`, es decir, cerrando la aplicacion. La probabilidad es muy baja (el
tramo entre la creacion de la ventana y `WM_CREATE` no ejecuta codigo Rust), pero el resultado es un
overlay inextinguible, que es el fallo que todo el diseno de cancelacion intenta evitar.

Sugerencia: comprobar tras `CreateWindowExW` que `GetWindowLongPtrW(hwnd, GWLP_USERDATA)` es no nulo;
si no, destruir la ventana y devolver `Err` (el `Box` sigue siendo del llamador, sin ambiguedad).
### R4-08: `DestroyWindow` sin comprobar y `Box::from_raw` immediato (Media por impacto; hipotetico)

`src/capture.rs:1838` + `1858`; ruta de derrota de activacion `1756` + `1769`;
`capture_modes.rs:1147` + `1161`; fallo de `SetLayeredWindowAttributes` en `1244`.

`DestroyWindow` se ignora (devuelve `BOOL`). Si fallara (HWND invalido, ventana de otro hilo, fallo al
destruir hijos), la ventana seguiria existiendo con `GWLP_USERDATA` apuntando al contexto y el codigo
libera el `Box` acto seguido (`capture.rs:1858`, `capture_modes.rs:1161`): cualquier mensaje posterior,
incluido `WM_NCDESTROY` o un `WM_PAINT` pendiente, desreferencia memoria liberada. En el hilo
propietario y con un HWND recien creado no deberia fallar, por eso es hipotetico; ya esta registrado
como GDI-04 en RT-region-03 y lo repito aqui porque `Box::from_raw` es el punto exacto donde la
reentrancia y el teardown se cruzan. Sugerencia: si `DestroyWindow` devuelve 0, no liberar el `Box`
(o liberarlo solo tras comprobar `IsWindow(hwnd) == 0`) y devolver `Err`.

### R4-09: escrituras al contexto despues de `done` (Informativa)

`capture.rs:1417-1430` (`WM_LBUTTONDOWN` escribe `selecting/anchor/current` sin mirar `done`),
`1431-1458` (`WM_MOUSEMOVE` escribe `current` si `selecting_now`) y `capture_modes.rs:1061-1068`
(`left_button_down = true` tras `update_hover`, sin `done`-check). Ninguna corrompe el resultado: el
bucle sale en cuanto `done` esta fijado y los campos escritos no se vuelven a leer para el `outcome`.
Se documenta para que la condicion de carrera "mensaje anidado que llega despues de la cancelacion" no
se reabra al cambiar el orden de salida del bucle. Sugerencia: `if (*ctx_ptr).done { return 0; }` al
inicio de los handlers de entrada.

### R4-10: los archivos cambiaron durante la revision (Informativa; coordinacion)

`capture_modes.rs` paso de 1 661 a 1 831 lineas y `capture.rs` de 2 377 a 2 482 entre dos lecturas
consecutivas (23:41 a 23:5x), con tres hashes distintos. Defectos que observe en snapshots intermedios
y que **ya no existen** en el snapshot final de este informe: `window_cheap_rect` sin definicion,
literales de test de `WindowPickState` sin los campos `facts`/`fully_painted`, `paint(hdc, ctx_ptr)` con
aridad incorrecta (el `dirty` de `ps.rcPaint` no se pasaba) y el primer pintado fallido del picker
devuelto como `Ok(None)` (hoy corregido en `1285-1293` y en `pick_outcome_to_result`, `1347-1355`). Los
numeros de linea de este informe son del snapshot indicado; si el archivo vuelve a cambiar, hay que
re-anclar antes de aplicar fixes. Ademas, `docs/swarm-status.md:23` declara `capture.rs` y
`capture_modes.rs` como "solo lectura; fixes pendientes", pero alguien los esta editando en paralelo.

## Limites de esta revision

- **No compilado ni ejecutado:** no se ejecuto `cargo`, ni pruebas, ni el overlay. Todo es lectura
  estatica; "confirmado" significa "se deduce del codigo", no "reproducido". No se puede afirmar que el
  crate compile ni que los invariantes se sostengan en runtime.
- Solo se revisaron los dos archivos indicados y, como contexto, `docs/swarm-status.md`. No se audito
  `ui.rs`/`view.rs` (quien llama a `select_region` y que mensajes pueden llegar anidados desde el hilo
  de UI), ni el resto de rutas GDI (cubiertas por RT-region-03), ni la correccion funcional de
  geometria, cropping o DPI.
- El razonamiento sobre que mensajes reenvia Windows de forma sincrona se basa en la documentacion de
  USER32/GDI; no se verifico con ganchos ni con `Spy++`.

## Bloqueos y dudas para el coordinador

1. **Churn:** los archivos cambian mientras se revisan. Pido congelarlos (o asignar un escritor unico)
   hasta consolidar los fixes; si no, este informe caduca por numeros de linea.
2. **Propiedad:** `capture.rs`/`capture_modes.rs` figuran como revision de R-01 con fixes pendientes; no
   tengo autorizacion para tocarlos y no lo he hecho. Quien aplica R4-01/R4-03/R4-07?
3. **Decision de contrato (R4-01/R4-02):** debe el picker cancelar al perder la captura (como region)
   o es intencional no hacerlo? De la respuesta depende si R4-01 es un bug o solo un reordenamiento de
   robustez.
4. **R4-06:** se acepta que region trate `BeginPaint == NULL` como exito, o se unifica con el picker
   (fallo que cancela)?

---
*Informe generado en modo solo lectura por RT-region-04 (DeepSeek V4.1 Flash 1017). Unica escritura:
este archivo. Sin ejecucion de `cargo` ni modificacion de fuentes.*
