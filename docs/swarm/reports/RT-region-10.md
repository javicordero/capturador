# RT-region-10 - Teardown del motor de región (`capture.rs` / `capture_modes.rs`)

## Estado

Revisión **solo lectura**. No edité fuentes, no ejecuté `cargo`, no alteré el entorno. Este informe es el único archivo escrito. Alcance limitado al **teardown**: `DestroyWindow`, `ReleaseCapture`, limpieza de `GWLP_USERDATA`, `UnregisterClassW`, `Box::from_raw` exactamente una vez en todas las salidas, orden de `Drop` y `ClassRegistration`.

**Aviso de concurrencia (bloqueo):** los dos ficheros se modificaron **varias veces durante** mi revisión (mtimes observados 23:39:06, 23:39:12, 23:41:03, 23:43:05/09/12, 23:47:05/12, 00:03:07, 00:03:13 y 00:11:23), aunque `docs/swarm-status.md:23` los declara "revisión (solo lectura)". Revisé y volví a verificar la lógica de teardown sobre el snapshot que fijo abajo. Si los hashes ya no coinciden, los números de línea pueden haberse desplazado y algún hallazgo puede estar corregido. En ventanas intermedias vi y descarté defectos que ya no están: `pick_outcome_to_result` sin definir, literales de test de `WindowPickState` incompletos, `ensure_per_monitor_v2()` ignorado en `capture.rs` y `darken_dib_bits(...)` sin `?`.

Snapshot revisado (última verificación 00:12):

| Archivo | SHA-256 | mtime |
|---|---|---|
| `src/capture.rs` | `7128F04BE016E417F56C3E6EBE2A6E4687BE6000D3DACD130763716218478C1E` | 00:03:13 |
| `src/capture_modes.rs` | `B1A1219D95057BBC68811A5D1C4557BC4C797916E1DAF76485DF92852553C850` | 00:11:23 |

## Resumen

| ID | Severidad | Conf./Hipot. | Ubicación | Hallazgo |
|---|---|---|---|---|
| RT10-01 | Media | lógica confirmada / disparo hipotético | `capture.rs:1838`+`1858`, `1756`+`1769`; `capture_modes.rs:1155`+`1173` | `DestroyWindow` no se comprueba y el `Box` se libera igualmente: si falla, `GWLP_USERDATA` queda apuntando a memoria liberada (UAF latente) y `UnregisterClassW` falla |
| RT10-02 | Baja | confirmado | doc `capture.rs:62-73`; real `1825` -> `1858` -> drop de `class` (`1069`) | El orden de teardown documentado no es el real (`UnregisterClassW` y GDI van **después** de `Box::from_raw`) |
| RT10-03 | Baja | hipotético (solo pánico) | `capture.rs:1386`/`1402`; `capture_modes.rs:1019`/`1045`, `931`/`937`, `947`/`954` | Pánico entre `BeginPaint` y `EndPaint` deja la pintura sin cerrar; brushes locales sin RAII y HFONT posiblemente seleccionado al borrarse |
| RT10-04 | Baja | confirmado (código) / efecto hipotético | `capture.rs:1069`; `capture_modes.rs:708` | `UnregisterClassW` best-effort sin comprobar retorno; si falla, la clase queda registrada hasta el fin del proceso y refuerza RT10-01 |
| RT10-05 | Baja | confirmado, sin defecto | `capture.rs:1362-1364`; `capture_modes.rs:1003-1006` | `GWLP_USERDATA` solo se limpia en `WM_DESTROY`; correcto, pero el teardown depende por completo del éxito de `DestroyWindow` |
| RT10-06 | Baja | observación | `capture.rs:1842-1849`, `1757-1764`; `capture_modes.rs:1157-1166` | El foco solo se restaura si el overlay era foreground; el caso "tengo foco pero no foreground" no se restaura (no es fuga) |
| RT10-07 | Baja | hipotético | cola del hilo tras el teardown | Mensajes ya encolados para el `HWND` destruido quedan en la cola del llamador; inocuos (sin wndproc), pero no se filtran |

No encontré doble `Box::from_raw`, doble `DestroyWindow`, fuga de GDI ni doble liberación en las rutas alcanzables del snapshot.

## Matriz de teardown

### `capture.rs` - `run_overlay` (1618-1878)

RAII creado antes del `Box::into_raw` (contexto construido en `1699`): `original_dib: Dib` (parámetro), `dimmed_dib`, `border_brush`, `label_bg_brush`, `font` y `class: ClassRegistration`. Cualquier `Err` anterior al `into_raw` solo deja caer RAII: correcto.

| Salida | Líneas | ReleaseCapture | DestroyWindow | GWLP_USERDATA | `Box::from_raw` | Restaura fg/foco/cursor |
|---|---|---|---|---|---|---|
| `CreateWindowExW` NULL | 1734-1739 | n/a (no hubo ventana) | n/a | n/a | 1737, una vez | no |
| Activación fallida | 1750-1771 | 1753 (condicional) | 1756, una vez | vía WM_DESTROY | 1769, una vez | sí (condicional) |
| `GetMessageW` == -1 | 1787-1792 -> 1821 | 1825 | 1838, una vez | vía WM_DESTROY | 1858, una vez | sí (condicional) |
| `WM_QUIT` (re-publicado) | 1793-1804 -> 1821 | 1825 | 1838, una vez | vía WM_DESTROY | 1858, una vez | sí (condicional) |
| Cancelación / selección | bucle -> 1821 | 1825 | 1838, una vez | vía WM_DESTROY | 1858, una vez | sí (condicional) |

`WM_CREATE` fija `GWLP_USERDATA` en `1358`; `WM_DESTROY` lo limpia en `1363`. `Box::from_raw` (`1858`) precede a `crop_dib_bgra_to_rgba` (`1870`), que no usa el contexto.

### `capture_modes.rs` - `pick_window` (1200-1344) y `shutdown_window_pick` (1136-1185)

| Salida | Líneas | ReleaseCapture | DestroyWindow | GWLP_USERDATA | `Box::from_raw` |
|---|---|---|---|---|---|
| `CreateWindowExW` NULL | 1253-1258 | n/a | n/a | n/a | 1256, una vez |
| `SetLayeredWindowAttributes` falla | 1265-1273 | 1145 | 1155, una vez | vía WM_DESTROY (1004) | 1173, una vez |
| Activación fallida | 1280-1285 | 1145 | 1155, una vez | vía WM_DESTROY | 1173, una vez |
| `done` tras primer `UpdateWindow` | 1293-1301 | 1145 | 1155, una vez | vía WM_DESTROY | 1173, una vez |
| `GetMessageW` == -1 / `WM_QUIT` / cancelación | 1309-1343 | 1145 | 1155, una vez | vía WM_DESTROY | 1173, una vez |

`shutdown_window_pick` se invoca en `1270`, `1282`, `1298` y `1339`; todas las llamadas van seguidas de `return`, así que nunca se ejecuta dos veces.

## Hallazgos

### RT10-01 - Media - `DestroyWindow` no verificado + liberación incondicional del contexto

`capture.rs:1838` ignora el retorno de `DestroyWindow(hwnd_teardown)` y en `1858` libera el `Box` incondicionalmente; lo mismo en la ruta de activación fallida (`1756` + `1769`) y en `capture_modes.rs` (`1155` + `1173`).

Si `DestroyWindow` devuelve 0 (documentado: falla, por ejemplo, con un `HWND` inválido o de otro hilo), **no se envía `WM_DESTROY`**, así que `GWLP_USERDATA` sigue apuntando al `OverlayState`/`WindowPickState`, y aun así se ejecuta `Box::from_raw`. Consecuencias:

- la ventana (si sigue viva) conserva un puntero a memoria liberada; `overlay_wndproc`/`window_pick_wndproc` haría `GetWindowLongPtrW` -> `*mut OverlayState` liberado y lo desreferenciaría (`cancel_ctx`, `paint`, etc.): **use-after-free**;
- `UnregisterClassW` del `Drop` de la clase fallaría (quedan ventanas) y el overlay podría quedar visible y sin dueño.

**Disparo:** hipotético en el hilo propietario de una ventana válida; no conozco una ruta interna que destruya la ventana antes (`WM_CLOSE`/`WM_CANCELMODE` devuelven 0 sin pasar por `DefWindowProc`: `capture.rs:1505-1511` y `1552-1557`; `capture_modes.rs:1109-1118`). La **ausencia de comprobación está confirmada**; el fallo de `DestroyWindow` no.

**Recomendación (requiere edición, fuera de mi permiso):** comprobar el retorno y, si es 0, no liberar el `Box` (devolver `Err`/registrar) o, como mínimo en depuración, verificar `GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 0` antes de `Box::from_raw`. Un `debug_assert` documentaría el invariante que hoy solo vive en comentarios (`1833-1837`, `1163-1164`).

### RT10-02 - Baja - el orden real de teardown no es el documentado

La cabecera afirma (`capture.rs:69-72`): `ReleaseCapture`, `DestroyWindow`, `GWLP_USERDATA`, clase `UnregisterClassW`, `Box`, GDI + contexto.

Orden real en el snapshot:

1. `ReleaseCapture` condicional (`1825`, helper `1073-1085`).
2. `DestroyWindow` (`1838`); `WM_DESTROY` limpia `GWLP_USERDATA` (`1363`).
3. Restauración foreground/foco/cursor (`1842-1852`).
4. `Box::from_raw` (`1858`).
5. Posible `return Err` por `hard_error` (`1862-1864`) o crop (`1870`).
6. Al retornar, `Drop for ClassRegistration` -> `UnregisterClassW` (`1064-1071`, llamada en `1069`).
7. Al retornar, `GdiObject`s (`font`, brushes) y `Dib`s (`dimmed_dib`, `original_dib`) -> `DeleteObject`/`DeleteDC`.

Funcionalmente es correcto: `UnregisterClassW` exige que no queden ventanas de la clase y ya no queda ninguna; `self.name` sigue vivo dentro de su propio `Drop`; los DIB/brush no dependen del contexto. Pero la documentación describe otro orden, y quien la use para razonar sobre fallos de desregistro se equivoca. Confirmado. Severidad Baja (doc/implementación divergentes).

### RT10-03 - Baja, hipotético (solo ruta de pánico) - `BeginPaint`/`EndPaint` sin cierre garantizado

- `capture.rs:1386` `BeginPaint` y `1402` `EndPaint` viven en `overlay_wndproc_inner` (`1344`); `paint` (`1141-1216`) se llama dentro del `catch_unwind` de `overlay_wndproc` (`1323-1342`). Un pánico en `paint` salta al fallback sin ejecutar `EndPaint`: la ventana queda en estado de pintado y, si el pánico ocurre con el `HFONT` seleccionado (`draw_border_and_dimensions`, `1227-1311`, lo selecciona y lo restaura al final), `Drop for GdiObject` (`857-865`) llamará `DeleteObject` sobre un objeto aún seleccionado en ese DC (falla: el `HFONT` se filtra hasta el fin del proceso).
- `capture_modes.rs:1019`/`1045` igual: `paint_picker` (`910-956`) crea brushes locales (`931`, `947`) y los borra sin guardia RAII (`937`, `954`); un pánico entre la creación y el `DeleteObject` filtra el brush y además se salta `EndPaint`.
- Además, `capture.rs:1386-1402` llama `EndPaint` aunque `BeginPaint` devolviera `NULL` (la `PAINTSTRUCT` no estaría inicializada). Impacto bajo; lo documentado es emparejar siempre la llamada.

No conozco un pánico real en esas rutas (no hay aritmética arriesgada: `r.top >= 0` por el clamp; `paint` no asigna en exceso), por eso **hipotético**. Severidad Baja; el coste de blindarlo (RAII para brush/font o envolver `BeginPaint..EndPaint` completo en el `catch_unwind`) es bajo.

### RT10-04 - Baja - `UnregisterClassW` best-effort sin diagnóstico

`Drop for ClassRegistration` (`capture.rs:1069`) y `Drop for WindowPickClass` (`capture_modes.rs:700`) ignoran el retorno de `UnregisterClassW`. Coherente con "best effort" documentado (`capture.rs:71-72`), pero si falla (p. ej. por RT10-01) la clase y su átomo quedan registrados durante toda la vida del proceso, sin traza. Los nombres incluyen pid + contador atómico (`capture.rs:1038-1042`, `capture_modes.rs:676`), así que no hay colisión entre sesiones; solo acumulación. Confirmado en código; efecto hipotético.

### RT10-05 - Baja - limpieza de `GWLP_USERDATA` solo en `WM_DESTROY` (correcto, con dependencia)

`capture.rs:1362-1364` y `capture_modes.rs:1003-1006` limpian el puntero en `WM_DESTROY`, antes de que `DestroyWindow` retorne y antes de cualquier `Box::from_raw` (`1858`/`1173`). Es el punto correcto: `WM_DESTROY` precede a `WM_NCDESTROY`, y los mensajes intermedios se atienden con `ctx_ptr == null` -> `DefWindowProc`, sin tocar memoria liberada. No hay limpieza defensiva adicional antes de reclamar; toda la garantía depende de que `DestroyWindow` tenga éxito (RT10-01). Confirmado; sin defecto en las rutas normales.

### RT10-06 - Baja - restauración de foco condicionada al foreground (observación)

`capture.rs:1842-1849` (y `1757-1764`) y `capture_modes.rs:1157-1166` restauran foco solo dentro de `if overlay_is_foreground`. Si `GetFocus() == hwnd` pero `GetForegroundWindow() != hwnd` (p. ej. `SetForegroundWindow` denegado por política y `SetFocus` del mismo hilo aceptado; `1748`/`1277`), `prev_focus` no se restaura y, al destruirse la ventana con foco, Windows lo reasigna. No es fuga ni UAF y coincide con la doc ("solo si el overlay era foreground"); se registra para que no se "arregle" a ciegas en R-10. Sin acción.

### RT10-07 - Baja, hipotético - mensajes encolados para el `HWND` destruido

Tras el teardown quedan en la cola del hilo mensajes dirigidos a la ventana (p. ej. `WM_MOUSEMOVE`/`WM_PAINT` pendientes). El bucle del llamador los despachará; al no existir ya la ventana ni la clase, no hay wndproc que los atienda: inocuo, pero no se filtran. `WM_QUIT` sí se re-publica con el código original (`capture.rs:1793-1804`, `capture_modes.rs:1320-1326`). No requiere cambio; consta para el análisis de flicker (R-06/F-01), donde un `WM_PAINT` residual podría importar.

## Verificado correcto (sin hallazgo)

- **`Box::from_raw` exactamente una vez por invocación.** `capture.rs`: 3 sitios mutuamente excluyentes (`1737` NULL, `1769` activación, `1858` normal). `capture_modes.rs`: 2 sitios mutuamente excluyentes (`1256` NULL, `1173` dentro de `shutdown_window_pick`), y `shutdown_window_pick` siempre se llama seguido de `return`.
- **`DestroyWindow` exactamente una vez.** `capture.rs` `1756` XOR `1838`; `capture_modes.rs` solo `1155`.
- **Orden de liberación del contexto correcto.** El `Box` se libera después de `DestroyWindow` y de todo despacho síncrono inducido (`SetForegroundWindow`, `SetFocus`, `SetCursor`, `DwmFlush` en `capture_modes.rs:1180`), y antes del crop/conversión a `Region`, que no usan el contexto.
- **Sin doble liberación de GDI.** `OverlayState` y `WindowPickState` (`capture_modes.rs:730-745`) no implementan `Drop` y solo copian handles (`original_dc`, `dimmed_dc`, `border_brush`, `label_bg_brush`, `font`). Los dueños RAII liberan una sola vez y en orden correcto: `Dib` restaura bitmap -> `DeleteObject` -> `DeleteDC` (`827-846`), `GdiObject` (`857-865`), `ScreenDC` (`753-760`).
- **`ReleaseCapture` idempotente y previo a `DestroyWindow`.** Solo libera si `GetCapture() == hwnd` (`1073-1085`, `778-789`); se llama en teardown (`1825`, `1145`) y en todas las rutas de cancelación (`1405`, `1492`, `1510`, `1521`, `1532`, `1543`, `1549`, `1555`; `1089`, `1103`, `1108`, `1113`, `1120`).
- **Cancelación idempotente:** `WM_CAPTURECHANGED` reentrante provocado por `ReleaseCapture` no pisa `Outcome::Selected` (`1090-1097`, `1459-1504`).
- **`GWLP_USERDATA` se fija en `WM_CREATE`** (`1358`, `999`) y se limpia en `WM_DESTROY` (`1363`, `1004`); los mensajes durante `DestroyWindow` posteriores a `WM_DESTROY` caen en `DefWindowProc` con `ctx_ptr == null`.
- **`catch_unwind` en ambos wndproc** (`capture.rs:1315-1343`, `capture_modes.rs:958-983`): ningún unwind cruza FFI; el fallback cancela, libera captura (p. ej. `capture.rs:1337`) y deja `done` para que el bucle salga y el teardown se ejecute.
- **Teardown garantizado en todas las salidas del bucle:** no hay `return` temprano dentro de `while`/`loop`; `GetMessageW == -1` guarda `hard_error` y hace `break` (`1787-1792`, `1314-1319`); `WM_QUIT` re-publica y cancela (`1793-1804`, `1320-1326`).
- **Fallo de pintura del selector no se enmascara como `Ok(None)`:** `1293-1301` + `1351-1359` convierten `Failed` en `Err` (corregido durante la revisión; ver aviso).
- **`ensure_per_monitor_v2()` ya propaga error en `capture.rs:1583-1586` (`?`)** - corregido durante la revisión respecto al snapshot inicial.

## Fuera de alcance (solo aviso; no es teardown)

- `capture_modes.rs:146`, `156`, `162`, `168`: `let _ = super::ensure_per_monitor_v2();` sigue descartando el `Result` con `let _` (silencia el `must_use`; el contrato de DPI no se aplica en `Window`/`Monitor`/`Primary`/`Desktop`), mientras `capture.rs:1583-1586` ya lo propaga. Asignar a quien lleve R-01/R-10.
- R-01 (motor de región) revisa estos mismos ficheros según `docs/swarm-status.md:39`; este informe se limita al teardown para no duplicar.

## Bloqueos y preguntas para el coordinador

1. **Edición concurrente:** `src/capture.rs` y `src/capture_modes.rs` cambiaron al menos diez veces durante mi revisión pese a ser "solo lectura" en el tablero. ¿Hay un worker corrigiéndolos? Necesito que el hub confirme/congele un snapshot (hashes de arriba) para que los números de línea sean estables y para no duplicar hallazgos.
2. **RT10-01:** ¿se acepta comprobar el retorno de `DestroyWindow` (y no liberar el `Box` si es 0)? Requiere edición, que no me está permitida.
3. **Sin verificación de compilación:** no ejecuté `cargo check`/`cargo test` (prohibido). Todo el informe es análisis estático del snapshot; no hay medición en runtime ni reproducción del defecto de parpadeo (F1-01 sigue abierto y aquí no se toca).