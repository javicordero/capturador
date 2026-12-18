# RT-region-03 -- Auditoría de lifetime GDI en `src/capture.rs`

- **Tarea:** RT-region-03 (subagente de R-01; ángulo exclusivo: lifetime GDI).
- **Archivo auditado:** `src/capture.rs` (2 352 líneas, leído íntegro).
- **Fecha:** 2026-12-08.
- **Modo:** solo lectura estática. No se compiló ni se ejecutó `cargo` (instrucción del coordinador) y no se modificó ninguna fuente. Este informe es el único artefacto escrito.
- **Método:** se trazó cada handle GDI/Win32 desde su creación hasta su liberación en *todas* las rutas: éxito, error temprano, cancelación por mensaje, derrota de activación, fallo de `CreateWindowExW`, `WM_QUIT`, `GetMessageW == -1` y panic (unwind capturado en el wndproc).

## Resumen ejecutivo

No encontré **fugas GDI incondicionales, doble liberación ni borrado de objetos aún seleccionados** en las rutas normal ni de error. El diseño RAII (`ScreenDC`, `Dib`, `GdiObject`, `ClassRegistration`) es correcto en lo esencial: restaura el objeto previo antes de `DeleteObject`, nunca borra el objeto previo (que no posee), y la construcción parcial de `Dib` libera exactamente lo ya creado.

Lo que sí aparece son **defectos de robustez en caminos de fallo/panic** (ninguno reproducible hoy sin un fallo de Win32 o un panic futuro) y **acoplamientos implícitos** que hacen frágil el teardown. Tabla de hallazgos:

| ID | Severidad | Estado | Línea(s) | Resumen |
|---|---|---|---|---|
| GDI-01 | Baja | Confirmado (estructural), disparo hipotético | `src/capture.rs:1383-1393` | `EndPaint` no se ejecuta si `paint()` entra en panic: HDC de `BeginPaint` sin liberar y HFONT posiblemente aún seleccionado |
| GDI-02 | Baja | Hipotético | `src/capture.rs:832-843` | `Dib::Drop` ignora los `BOOL`; si falla la restauración, `DeleteObject(bmp)` falla en silencio -> fuga de HBITMAP + superficie |
| GDI-03 | Baja | Confirmado | `src/capture.rs:1621` | Resultado de `darken_dib_bits` descartado (`unused_must_use`); hoy inalcanzable, pero el contrato "Err, no frame sin oscurecer" no se cumple |
| GDI-04 | Media | Hipotético | `src/capture.rs:1722, 1804` | `DestroyWindow` ignorado: si falla, la ventana sobrevive con `GWLP_USERDATA` apuntando a un `OverlayState` ya liberado (UAF) y los GDI locales se destruyen antes que la ventana |
| GDI-05 | Informativa | Confirmado | `src/capture.rs:992-996` vs. `1665-1681`, `1824-1845` | `OverlayState` guarda HDC/HGDIOBJ crudos sin Drop: la validez depende del orden de declaración de los locales; hoy correcto, frágil ante reordenaciones |
| GDI-06 | Informativa | Confirmado | `src/capture.rs:840-842` | Rama `else if !self.bmp.is_null()` de `Dib::Drop` inalcanzable (código muerto defensivo) |
| GDI-07 | Informativa | Hipotético (sin defecto) | `src/capture.rs:964-965, 1621` | Se escriben bits de un DIB seleccionado en un DC; hay `GdiFlush` *antes* de las escrituras (949, 1612), no después |
| GDI-08 | Informativa | Confirmado | `src/capture.rs:69-73` | El doc del módulo declara un "orden de Drop" que no coincide con el orden real de destrucción |

## Inventario de handles y propietario de liberación

| Handle | Creación | Liberación | Orden correcto | Estado |
|---|---|---|---|---|
| HDC de pantalla | `CreateDCW("DISPLAY", ...)` :744 | `DeleteDC` en `ScreenDC::drop` :756 | -- | Correcto; se libera al salir de `capture_virtual_desktop` (:969), antes de `run_overlay` |
| HDC de memoria (original) | `CreateCompatibleDC` :789 | `Dib::drop` :839 | deselecciona, `DeleteObject(bmp)`, `DeleteDC` | Correcto |
| HBITMAP original | `CreateDIBSection` :805 | `Dib::drop` :837 | tras restaurar `old` :834 | Correcto; `old` nunca se borra (no es propietario) |
| HDC de memoria (dimmed) | `CreateCompatibleDC` :789 vía `Dib::new_blank` :1596 | `Dib::drop` | ídem | Correcto |
| HBITMAP dimmed | `CreateDIBSection` | `Dib::drop` | ídem | Correcto |
| HBRUSH borde | `CreateSolidBrush` :1623 | `GdiObject::drop` :861 | `DeleteObject` | Correcto; solo se usa con `FrameRect` (no se selecciona de forma persistente) |
| HBRUSH fondo etiqueta | `CreateSolidBrush` :1627 | `GdiObject::drop` | ídem | Correcto (`FillRect`) |
| HFONT | `CreateFontW` :1635 | `GdiObject::drop` | ídem | Correcto; se selecciona/restaura en el DC de pintura (:1247, :1307-1309) |
| HCURSOR `IDC_CROSS` | `LoadCursorW` :1048, :1402 | no se destruye | -- | Correcto: cursor compartido del sistema, no debe borrarse |
| ATOM de clase | `RegisterClassExW` :1055 | `UnregisterClassW` en `ClassRegistration::drop` :1068 | tras `DestroyWindow` | Correcto salvo que `DestroyWindow` falle (ver GDI-04) |

## Hallazgos detallados

### GDI-01 -- `EndPaint` no protegido ante panic durante el pintado (Baja; confirmado estructural, disparo hipotético)

`src/capture.rs:1383-1393`

La rama `WM_PAINT` llama a `paint()` entre `BeginPaint` (:1385) y `EndPaint` (:1393). `paint` no tiene `unwrap`/indexación hoy, pero cualquier panic futuro (o un fallo de asignación configurado para unwind) salta directamente a `catch_unwind` (:1322-1340) sin ejecutar `EndPaint`.

Consecuencia: el HDC devuelto por `BeginPaint` no se libera (el par `BeginPaint`/`EndPaint` es obligatorio), la región de actualización no se valida y Windows vuelve a encolar `WM_PAINT` (posible bucle de repintado), consumiendo HDC/recursos GDI del proceso. Si el panic ocurre después de `SelectObject(hdc, resources.font)` (:1247) y antes de la restauración (:1307-1309), el HFONT queda seleccionado en ese DC de pintura; el `DeleteObject` de `GdiObject::drop` (:861) fallará por objeto seleccionado y el font se filtra.

Disparador: panic dentro de `paint`/`draw_border_and_dimensions`. No reproducible con el código actual. Se clasifica Baja por depender de panic, pero el impacto (bucle de repintado + fuga por iteración) es alto si ocurre.

Sugerencia (no aplicada): garantizar `EndPaint` con un guard cuyo `Drop` lo invoque, o un `catch_unwind` local dentro de la rama `WM_PAINT`; hacer igualmente unwind-safe la restauración del font.

### GDI-02 -- `Dib::Drop` no comprueba los `BOOL` y puede dejar el HBITMAP seleccionado (Baja, hipotético)

`src/capture.rs:826-845` (núcleo en :832-843)

El orden actual es correcto: `SelectObject(self.dc, self.old)` (:834), `DeleteObject(self.bmp)` (:837), `DeleteDC(self.dc)` (:839). `old` es el bitmap por defecto del memory DC y no se borra nunca, que es lo correcto.

Riesgo: se descartan los tres `BOOL`. Si `SelectObject(self.dc, self.old)` falla, `DeleteObject(self.bmp)` falla porque el bitmap sigue seleccionado y a continuación `DeleteDC` destruye el DC, dejando el HBITMAP inaccesible: fuga de handle más superficie DIB (`w*h*4`, hasta 128 MiB por DIB) en cada `select_region` que caiga por esa ruta. No hay ruta actual que lo dispare: `old` solo se asigna tras `gdi_obj_ok` (:816) y proviene de un `SelectObject` exitoso sobre un DC del mismo hilo, así que es defensa en profundidad.

Nota: a diferencia del font (:1307), aquí no se compara `old` con el centinela `HGDI_ERROR`, pero es innecesario porque `gdi_obj_ok` (:726-728) ya lo habría rechazado al guardarlo.

Sugerencia: si la restauración falla, llamar `DeleteDC` antes de `DeleteObject(bmp)` (tras destruir el DC el borrado ya no está bloqueado) y no ignorar el resultado; documentar la fuga como best-effort si se prefiere no complicar el `Drop`.

### GDI-03 -- Resultado de `darken_dib_bits` descartado (Baja, confirmado)

`src/capture.rs:1621`

`unsafe { darken_dib_bits(dimmed_dib.bits, width, height) };` descarta el `Result<(), String>` que devuelve la función (:564-591). Produce el warning `unused_must_use` y contradice el contrato declarado en el módulo ("`Err` (rather than an undimmed frame)", :562-563): `run_overlay` seguiría adelante con un frame sin oscurecer y sin propagar el error.

Impacto hoy: nulo. Los tres caminos de `Err` son inalcanzables: `bits` nulo ya se comprobó en :1616, `width`/`height` > 0 desde `select_region_impl` (:1570) y `check_snapshot_size` (:1539-1550) descarta el overflow de `usize` en `byte_len`. Se registra por robustez y porque ocurre en la misma secuencia GDI del snapshot.

Sugerencia: `darken_dib_bits(...)?;` (o `let _ = ...;` explícito con comentario si se decide que es best-effort).

### GDI-04 -- `DestroyWindow` ignorado: ventana viva apuntando a un `OverlayState` liberado (Media, hipotético)

`src/capture.rs:1722`, `1804`, `1824-1826` (y `1735` en la ruta de derrota de activación)

Ambos `DestroyWindow` ignoran el `BOOL`. Después, en las dos rutas, se recupera y libera el `Box<OverlayState>` (:1735 / :1824-1826) y al retornar caen los locales GDI (`dimmed_dib`, `border_brush`, `label_bg_brush`, `font`, y `original_dib` como parámetro). Todo eso es correcto solo si la ventana ya no existe.

Si `DestroyWindow` falla (documentado como posible; aquí se llama desde el hilo propietario, así que es remoto), la ventana sobrevive con `GWLP_USERDATA` apuntando al `OverlayState` liberado, porque `WM_DESTROY` (:1361-1364) no llegó a limpiarlo. El siguiente mensaje (`WM_PAINT` :1394, `WM_MOUSEMOVE` :1409, `WM_CAPTURECHANGED` :1475, `WM_ACTIVATE` :1495, etc.) desreferencia memoria liberada (UAF). Además `UnregisterClassW` (:1068) fallará por existir aún una ventana de la clase, dejando el ATOM registrado, y los HDC/HBITMAP/HFONT ya destruidos se usarían en el siguiente repintado.

Es el hallazgo de mayor impacto del informe aunque el disparador sea remoto. No es estrictamente "GDI", pero decide el tiempo de vida de los recursos GDI que cuelgan de la ventana; por eso entra en este ángulo.

Sugerencia: comprobar el `BOOL`; si es 0, no liberar el contexto ni los DIB (o limpiar `GWLP_USERDATA` y reintentar/cerrar por otra vía), y no dar por hecho el desregistro de clase.

### GDI-05 -- Acoplamiento implícito entre `OverlayState` y los locales GDI (Informativa, confirmado)

`src/capture.rs:992-996` (campos), `1665-1681` (construcción), `1804-1845` (teardown)

`OverlayState` guarda `original_dc`, `dimmed_dc`, `border_brush`, `label_bg_brush` y `font` como handles crudos, sin `Drop` ni propiedad. Su validez depende de que los locales de `run_overlay` sigan vivos hasta después de `DestroyWindow` (:1804) y de que el `Box` se libere antes (:1824-1826).

El orden real hoy es correcto: `ReleaseCapture` (:1791), `DestroyWindow` (:1804), drop explícito del contexto (:1824-1826), y después los locales en orden inverso de declaración (`class` :1662, `font` :1656, `label_bg_brush` :1627, `border_brush` :1623, `dimmed_dib` :1596) y por último el parámetro `original_dib`.

Riesgo: un `return`/`?` nuevo entre :1662 y :1824, o adelantar el drop de un `Dib` antes de :1804, deja la ventana pintando con handles muertos o el `Box` filtrado. No es un defecto actual: es una invariante no impuesta por el sistema de tipos.

Sugerencia: documentar la invariante junto a los campos ("no liberar estos handles antes de DestroyWindow") y, si se quiere forzar, mover la propiedad a un contenedor cuyo `Drop` se ejecute solo después de la ventana (difícil con la reentrancia actual del wndproc).

### GDI-06 -- Rama inalcanzable en `Dib::Drop` (Informativa, confirmado)

`src/capture.rs:840-842`

La rama `else if !self.bmp.is_null() { DeleteObject(self.bmp); }` nunca se ejecuta: `bmp` solo se asigna cuando `dc` ya es no nulo (:789-809). No hay fuga; es código defensivo/documental. Se puede simplificar o dejar como está.

### GDI-07 -- Escritura directa a bits de un DIB seleccionado en un DC (Informativa, hipotético sin defecto)

`src/capture.rs:964-965` (`mask_monitor_holes` sobre `original.bits`) y `1621` (`darken_dib_bits` sobre `dimmed.bits`)

Ambas escrituras de CPU ocurren mientras el bitmap está seleccionado en su memory DC. El `GdiFlush` se llama tras el `BitBlt` que llena el DIB (:949, :1612), es decir, antes de escribir, no después. No hay operaciones GDI en vuelo que puedan pisar la escritura: el `BitBlt` que llena el bitmap ya se ha vaciado y las lecturas GDI posteriores (`BitBlt` de :1156-1168 y :1187-1199) leen el contenido ya escrito.

No lo considero defecto. Se anota porque MSDN recomienda `GdiFlush` al acceder a los bits y el patrón es correcto solo por el orden actual (flush, escribir, leer por GDI). Mantener ese orden si se añaden más operaciones GDI sobre el mismo bitmap.

### GDI-08 -- El doc del módulo declara un orden de Drop que no se cumple (Informativa, confirmado)

`src/capture.rs:69-73` afirma: "`Drop` + order: `ScreenDC`, `Dib`, `GdiObject`, class; `ReleaseCapture`, `DestroyWindow`, `GWLP_USERDATA`, class `UnregisterClassW`, `Box`, GDI + context."

Realidad: `ScreenDC` se destruye al final de `capture_virtual_desktop` (:969), antes de crear el overlay; dentro de `run_overlay` el orden inverso de declaración es `class`, `font`, brushes, `dimmed_dib` y por último el parámetro `original_dib`. La corrección no depende de ese orden (la ventana ya está destruida en :1804), pero el doc se lee como invariante y no lo es. Conviene precisar que el orden relevante es "ventana destruida antes de liberar DIB u objetos", no la lista concreta.

## Verificaciones negativas (sin hallazgo)

1. Construcción parcial de `Dib::new_blank` (:773-823): `CreateCompatibleDC` nulo devuelve `Err` sin nada que borrar (:790-792); `CreateDIBSection` nulo deja que el `Drop` de `result` ejecute `DeleteDC` (:806-808); bitmap creado y `bits` nulo ya tiene `result.bmp` asignado (:809) y el `Drop` hace `DeleteObject` y `DeleteDC` (:810-812); si `SelectObject` falla, el `Drop` borra el bitmap (no seleccionado) y el DC (:815-819). Sin fuga ni doble liberación en ninguna rama.
2. Rutas de error de `capture_virtual_desktop` (:917-969): `ScreenDC` y el DIB se liberan por `Drop` al propagar `Err` de `BitBlt` (:950-952) o por `bits` nulo (:953-955).
3. Rutas de error de `run_overlay`: `Dib::new_blank` del dimmed (:1596), `BitBlt` de copia (:1613-1615), brushes nulos (:1624-1630), `CreateFontW` nulo (:1653-1655), `ClassRegistration::new` (:1662) y `CreateWindowExW` nulo (:1700-1705) liberan todo por `Drop`; en el fallo de `CreateWindowExW` se recupera además el `Box` (:1703).
4. Sin doble `DeleteObject`/`DeleteDC`: cada handle tiene un único dueño RAII; los campos crudos de `OverlayState` no implementan `Drop` y no liberan nada.
5. `old` no se borra nunca (correcto: pertenece al memory DC). La restauración condicional del font en :1307-1309 es correcta: si `SelectObject` falló no había nada seleccionado que restaurar, y el centinela `HGDI_ERROR` se descarta.
6. `crop_dib_bgra_to_rgba(&original_dib, ...)` (:1836) se ejecuta con el `Dib` aún vivo (los locales caen después) y tras `DestroyWindow`; no hay lectura de bits tras el `Drop` del DIB.
7. `WM_PAINT` no retiene referencias Rust a `OverlayState` a través de GDI: los escalares y el `RectI` se copian antes de `BitBlt`/`FrameRect`/`DrawTextW` (:1146-1213), así que una reentrada no invalida nada; `ctx_ptr` sigue vivo durante todo el bucle modal.
8. `ScreenDC::drop` usa `DeleteDC` (no `ReleaseDC`), correcto para un DC de `CreateDCW`. No hay `GetDC`/`ReleaseDC` en el archivo.

## Fuera del ángulo (para handoff, no evaluado en profundidad)

- `ensure_per_monitor_v2()` se invoca sin `?` en `src/capture.rs:1553`: el `Result` se descarta, de modo que el `Err` prometido en el doc (:87-94) para un proceso no-PMv2 nunca se propaga. No es GDI; corresponde a R-01.
- `darken_dib_bits` descartado ya está en GDI-03.
- `capture_modes.rs` tiene GDI propio (`CreateSolidBrush`/`FillRect`/`FrameRect`/`DeleteObject` en :921-945), fuera del alcance de esta tarea; no lo audité.

## Límites del informe

- Solo análisis estático: no compilé, no ejecuté `cargo` ni la aplicación y no medí handles GDI en runtime (instrucción del coordinador). No puedo confirmar empíricamente ni descartar los escenarios hipotéticos.
- Asumo la semántica documentada de `windows-sys 0.61.2`/Win32: `SelectObject` devuelve `NULL` o `HGDI_ERROR` en fallo (el centinela solo es relevante para regiones), `DeleteObject` falla si el objeto está seleccionado, `CreateDIBSection` sin sección entrega bits válidos de `w*h*4`, y `DestroyWindow` puede fallar sin destruir la ventana.
- No evalué concurrencia: todo el ciclo ocurre en un único hilo Win32 (el módulo lo declara) y no hay `Send`/`Sync` de los handles.
- No evalué corrección de píxeles, DPI ni lógica de selección (otros ángulos de R-01).
- `capture.rs` figura como propiedad de R-01 (solo lectura, fixes pendientes): este informe no aplica cambios. El único archivo escrito es este informe.

## Dudas y bloqueos para el coordinador

1. GDI-04 (Media): ¿se abre un fix en R-01 para comprobar `DestroyWindow` y no liberar el contexto si falla? Toca teardown y wndproc, no solo GDI; conviene que lo decida el hub antes de parchear.
2. GDI-01: ¿entra el endurecimiento unwind-safe de `BeginPaint`/`EndPaint` en el alcance de R-01 o se pospone? Requiere un guard y toca la rama `WM_PAINT`.
3. GDI-03: ¿`?` o best-effort explícito? Cambia el flujo de `run_overlay` (hoy imposible de disparar).
4. `ensure_per_monitor_v2()` sin `?` (:1553) parece un defecto real de contrato; queda señalado, fuera del ángulo GDI, para que R-01 lo incorpore o lo descarte.

No hay bloqueos que impidan la auditoría. No encontré fugas GDI incondicionales ni doble liberación; los hallazgos accionables son de robustez en caminos de fallo y panic, más una nota de contrato (GDI-03) y un UAF hipotético por `DestroyWindow` (GDI-04).

