# W2 — Diagnóstico opcional + pruebas del flujo de recorte + medición de `WM_MOUSEMOVE`

- **Alcance escrito:** `src/capture.rs` (único archivo de código modificado). `src/capture_modes.rs`
  se leyó y **no necesitó cambios** (motivo en §2.6). No se tocaron `main.rs`, `Cargo.toml`, `ui.rs`,
  `view.rs` ni otros módulos. No se añadieron dependencias (la prueba PNG usa la crate `image`
  0.25.10 con feature `png`, ya presente en `Cargo.toml`). No se cambió ningún ajuste de Windows,
  no se usó red y **no se ejecutó la GUI**.
- **Estado de los defectos:** **F1-01 sigue ABIERTO** y **R-01b sigue ABIERTO**. Este informe separa
  «comprobado por prueba» (§4) de «requiere matriz manual» (§6). No hay confirmación del usuario ni
  reproducción visual.
- **Verificación:** ejecutada en el repo. `cargo check --locked` → OK (exit 0);
  `cargo test --locked capture::` → **89 passed, 0 failed** (280 filtrados). Durante la sesión el
  árbol estuvo temporalmente roto por ediciones ajenas en curso (`editor`, `edit_engine`, `ui`,
  `pin`, `tray`, `view`); mientras tanto verifiqué mis dos archivos en un crate aislado (§3.2), y más
  tarde el repo quedó verde y repetí las dos órdenes exigidas (§3.1).

## 1. Instrumentación de diagnóstico (`CAPTURADOR_DIAG`)

### 1.1 Activación / desactivación (documentado también en la cabecera del módulo)

```powershell
# PowerShell
$env:CAPTURADOR_DIAG = "1"                            # activa
$env:CAPTURADOR_DIAG_FILE = "$env:TEMP\capturador-diag.txt"  # opcional
Remove-Item Env:CAPTURADOR_DIAG                       # desactiva
```

- **Apagada por defecto.** Sólo el literal `1` activa (`diag_enabled_value`: `1` sí; sin definir,
  `""`, `0`, `true`, `1 ` no). La variable se lee **una vez por proceso** (`OnceLock`), antes de la
  primera captura.
- Sin `CAPTURADOR_DIAG_FILE`, el informe va a **stderr**. Con la variable, se abre en modo *append*
  y se escribe el informe al terminar la captura (o al soltar el `Diag` en cualquier salida/panic).
  Si el archivo no se puede abrir, se avisa por stderr y se usa stderr; **no** se imprime la ruta.
- **Coste con el diagnóstico apagado:** un `bool` cacheado por captura y un *load* + *branch* por
  mensaje en el wndproc (`(*ctx_ptr).diag` nulo). Cero timestamps, asignaciones, formato o E/S.
  Encendido, cada marca/mensaje cuesta una lectura de `QueryPerformanceCounter` y un contador
  `u32`; no hay asignaciones por mensaje (las marcas son un `Vec` de capacidad 24; el informe se
  formatea una sola vez al final).
- **Privacidad:** el informe no contiene píxeles, títulos de ventana, nombres de archivo ni rutas de
  usuario. Sólo perfil (`debug`/`release`), PID, número de monitores, rectángulo virtual, marcas y
  contadores.

### 1.2 Qué se registra y con qué nombre

Requiere `QueryPerformanceCounter`/`QueryPerformanceFrequency`; se resuelven con
`GetProcAddress(kernel32)`, **sin añadir la feature `Win32_System_Performance`** (no hace falta tocar
`Cargo.toml`). Si no se pudieran resolver, el diagnóstico se autodesactiva con un aviso por stderr.

Marcas (µs desde `t_entry`): `t_entry`, `t_monitors`, `t_metrics`, `t_snapshot`, `t_dim`,
`t_resources`, `t_create`, `t_first_paint` (frame compuesto **antes** de `ShowWindow`), `t_show`,
`t_activate`, `t_update`, `t_loop`, `t_first_wm_paint` (primer `WM_PAINT` real, con su `rcPaint`),
`t_teardown`, `t_destroy`, `t_crop`; y `total_us` en el resumen.

- **`t_hide` y `t_flush`: `unavailable`.** `hide_windows` ocurre en `ui.rs` (hilo UI) **antes** de
  crear el worker; `sync_compositor`/`DwmFlush` ocurre al inicio de ese worker (`ui.rs:934-936`),
  justo antes de `capture(mode)`. El probe no los emite por sí mismo: la línea
  `[diag] caller_marks t_hide=unavailable t_flush=unavailable` se conserva **intacta** (formato
  existente) y significa «no emitida internamente». El hub puede cablearlas con la API externa
  (§1.4); cuando lo haga, aparecerán como líneas `[diag] external t_hide_done us=...` relativas a
  `t_entry` (negativas, porque ocurren antes). Sin cableado, no se inventa nada. Referencia: como
  `select_region` se invoca inmediatamente después de `DwmFlush` en el mismo hilo worker,
  `t_entry ≈ fin de t_flush` dentro del coste de la llamada; `t_hide` queda antes del *spawn*.

Además, por captura:

- **Contador de mensajes**: total, antes de `ShowWindow`, y **en los primeros 500 ms tras
  `ShowWindow`**; desglose por clase (`WM_PAINT`, `WM_ERASEBKGND`, `WM_MOUSEMOVE`, `WM_SETCURSOR`,
  `WM_ACTIVATE(WA_INACTIVE)`, `WM_CAPTURECHANGED`, `WM_CANCELMODE`, `WM_CLOSE`,
  `WM_DISPLAYCHANGE`, `WM_DPICHANGED`, `WM_KEYDOWN`, botones, otros). `WM_CREATE`/`WM_DESTROY` no se
  cuentan (el contexto aún no existe / ya se limpió); la creación queda en `t_create`.
- **Motivo de teardown/cancelación** (`reason`, el primero gana; una selección completada no se
  sobrescribe): `escape`, `empty-drag`, `selected`, `capture-changed`, `cancel-mode`,
  `activate-inactive`, `display-change`, `dpi-changed`, `close`, `quit`, `getmessage-error`,
  `paint-failed`, `first-paint-failed`, `activation-failed`, `create-failed`, `panic`,
  `dpi-not-pmv2`, `virtual-bounds`, `snapshot-too-big`, `snapshot-error`. `pending` significa que la
  captura terminó con un error de preparación antes de crear el overlay (el error concreto lo
  devuelve `select_region` al llamador).
- **Repintados por `WM_MOUSEMOVE`**: `moves_selecting` (movimientos de puntero atendidos durante el
  arrastre) y `move_repaints` (los que realmente invalidaron región).

Formato (todas las líneas con prefijo `[diag]`):

```text
[diag] start profile=debug pid=1234 monitors=2 virtual=(-1920,0,3840x1080)
[diag] mark t_entry us=0
[diag] mark t_monitors us=41
...
[diag] external t_hide_start us=-4211
[diag] external t_hide_done us=-3902
[diag] external t_flush_done us=-187
[diag] first_wm_paint after_show_us=1832 rc=(0,0,3840,1080)
[diag] summary reason=selected total_us=12043 msg_total=57 msg_before_show=0 msg_first_500ms=57 wm_paint=3 wm_erase=0 wm_mousemove=12 moves_selecting=10 move_repaints=9 wm_setcursor=12 activate_inactive=0 capturechanged=0 cancelmode=0 close=0 displaychange=0 dpichanged=0 keydown=0 lbutton_down=1 lbutton_up=1 other=28
[diag] caller_marks t_hide=unavailable t_flush=unavailable note=caller-side-not-instrumented
[diag] end
```

### 1.3 API interna exacta (todo privado a `capture.rs`; nada público nuevo)

```rust
fn diag_enabled_value(value: Option<&str>) -> bool;          // puro, probado
mod diag {
    type QpcFn = unsafe extern "system" fn(*mut i64) -> i32;
    struct Clock { counter: QpcFn, freq: i64 }               // now(), micros_since()
    fn resolve_clock() -> Option<Clock>;                     // GetProcAddress
    enum Sink { File(File), Stderr, #[cfg(test)] Discard }
    fn enabled() -> bool;                                    // OnceLock
    #[cfg(test)] fn test_diag() -> Diag;
}
struct MsgCounters { /* 19 contadores u32 */ }
struct Diag { clock, t0, marks, sink, emitted, geometry, reason, show_at,
              first_paint_at, first_paint_rc, counters }
impl Diag {
    fn start() -> Option<Self>;
    fn mark(&mut self, name: &'static str);
    fn set_geometry(&mut self, monitors: usize, origin: PointI, width: u32, height: u32);
    fn set_reason(&mut self, reason: &'static str);
    fn note_message(&mut self, msg: u32, wparam: WPARAM);
    fn note_first_paint(&mut self, rc: RECT);
    fn note_move(&mut self, repainted: bool);
    fn render(&self) -> String;
    fn flush(&mut self);
}                                                            // Drop = flush una vez
```

`OverlayState` gana `diag: *mut Diag` (nulo si apagado); sólo se desreferencia mientras viva la
ventana (`run_overlay` posee el `Diag` y la ventana se destruye antes de soltarlo).

### 1.4 API pública para marcas del llamador (`ui.rs` / `platform.rs`)

```rust
pub fn diag_timestamp() -> Option<i64>;              // QPC en µs; None si CAPTURADOR_DIAG no está activo
pub fn diag_mark_external(name: &'static str);        // marca "ahora"
pub fn diag_mark_external_at(name: &'static str, us: i64); // marca con un `us` de diag_timestamp
```

- **Época:** la primera llamada al diagnóstico en el proceso (QPC). Sólo importan las diferencias;
  es común al hilo UI y al worker. `diag_mark_external_at` espera un valor de esa misma época.
- **Apagado:** las tres comprueban el flag cacheado y vuelven; **sin** lectura de reloj, **sin**
  lock, **sin** asignación y **sin** salida.
- **Encendido:** las marcas se guardan en un `static Mutex<Vec<(i64, &'static str)>>` acotado a
  `EXTERNAL_LIMIT = 128` (el desbordamiento se descarta en silencio; es diagnóstico). Se pueden
  emitir **antes** de que exista el probe (p. ej. `t_hide_*` en el hilo UI).
- **Atribución:** `Diag::start` drena las marcas previas y guarda el valor de la época externa en
  `t_entry`; `flush` drena además las emitidas durante la captura. El informe las imprime como
  `[diag] external <name> us=<n>` con `n` relativo a `t_entry` (las previas, negativas). El formato
  de las demás líneas no cambia.
- **Límite documentado:** si el probe nunca llega a crearse (otro modo de captura, app ocupada, o el
  selector no se alcanza), las marcas no producen salida; quedan en el buffer acotado y el siguiente
  informe las drena. No se sintetiza salida. El buffer asume una captura de región a la vez, que la
  app ya serializa (`busy`).
- **Aviso de compilación:** hasta que el hub las cablee, las tres funciones llevan
  `#[allow(dead_code)]` con comentario (API pública de un módulo privado, aún sin llamadas) para no
  añadir warnings nuevos; al cablearlas se puede retirar.

Cableado propuesto en `ui.rs` / worker (lo integra el hub; este archivo no lo edita):

```rust
crate::capture::diag_mark_external("t_hide_start");
let visibility = /* ...hide_windows(...) */;
crate::capture::diag_mark_external("t_hide_done");
// worker:
platform::sync_compositor();
crate::capture::diag_mark_external("t_flush_done");
let result = capture(mode);
```

## 2. Cambios de producción (fuera del diagnóstico)

### 2.1 Camino único de resultado: `region_from_outcome`

`run_overlay` ya no duplica el mapeo `Outcome → Region`; ambos (producción y pruebas) pasan por:

```rust
fn region_from_outcome(outcome: Outcome, dib: &Dib) -> Result<Option<Region>, String>
```

`Selected(rect)` → `crop_dib_bgra_to_rgba` (la ruta real, que delega en `crop_bgra_to_rgba`) y
`Region { width, height, rgba }`; `Cancelled`/`Pending` → `Ok(None)` sin leer píxeles. Es la
factorización pura mínima que permite ejercitar el paso final del flujo real sin escritorio: la
prueba crea una `Dib` GDI (memoria, sin pantalla), escribe un patrón sintético en sus bits y llama a
esta función tal cual.

### 2.2 Invalidez por `WM_MOUSEMOVE` extraída y **defecto corregido**

Nueva función pura usada por el wndproc:

```rust
fn mousemove_invalidation(selecting, anchor, previous, current, origin, width, height) -> Vec<RectI>
```

Devuelve vacío si no hay arrastre o si el puntero no cambió; si no, delega en
`move_invalidation_rects` (unión anterior∪nueva + bandas de etiqueta), nunca la superficie completa.
`invalidate_move` se sustituye por `invalidate_rects(hwnd, &rects)`.

**Defecto demostrado y corregido** en `move_invalidation_rects`: antes, dos rectángulos **ya
recortados** distintos antes del *clamp* pero **iguales tras el clamp** (p. ej. seguir arrastrando
más allá del borde del escritorio) devolvían la unión no vacía y volvían a invalidar la selección +
dos bandas de ancho completo en **cada** `WM_MOUSEMOVE`, aunque nada en pantalla cambiase. Ahora
ambos rects se recortan primero y `old == new` devuelve **cero** rectángulos: la invalidación previa
sigue en la región de actualización y se pinta una sola vez. La prueba
`mousemove_with_unchanged_clamped_selection_does_not_repaint` falla por construcción contra el código
anterior (devolvía una unión no vacía) y pasa ahora; no ejecuté la versión anterior, la conclusión es
por lectura del código previo más la aserción.

### 2.3 Motivo de cancelación/teardown

`cancel(ctx)` (sólo pruebas) pasa a `cancel_with_reason(ctx, reason)`, idempotente: si `done` ya está
puesto no cambia nada (mantiene `Selected` y el primer motivo). Cada ruta del wndproc y del bucle
modal pasa su motivo. `diag_note_reason` registra fallos de primer pintado/activación/creación sin
tocar el resultado.

### 2.4 Marcas en el flujo real

En `select_region_impl`: `t_entry`, `t_monitors`, `t_metrics`, `t_snapshot` (y motivo en cada `Err`
temprano). En `run_overlay`: `t_dim` tras el oscurecido, `t_resources` tras pinceles/fuente,
`t_create` tras `CreateWindowExW`, `t_first_paint` tras el pintado pre-`ShowWindow`, `t_show` tras
`ShowWindow` (antes de `SetWindowPos`/activación), `t_activate` tras `SetForegroundWindow`/
`SetFocus` y la comprobación, `t_update` tras `InvalidateRect`+`UpdateWindow`, `t_loop`, y al final
`t_teardown`, `t_destroy`, `t_crop`. No se añadió `Sleep`, `DwmFlush` ni pintados extra, ni se alteró
el orden de teardown.

### 2.5 Prueba de recorte ahora contra la función real

`crop_rgba` (sólo pruebas) duplicaba el recorrido de filas/stride y **no forzaba alfa**; era una
segunda implementación que podía ocultar una regresión de canal/alfa en la ruta de producción.
Ahora convierte RGBA→BGRX y llama a `crop_bgra_to_rgba`, la función de producción (salida opaca).
Esto destapó de inmediato un error mío en la delegación (doble conversión de canal, 5 pruebas rojas)
que corregí antes de cerrar; confirma que la comparación byte a byte detecta inversiones de canal.

### 2.6 `capture_modes.rs`: sin cambios

Sus rutas de recorte ya usan `super::crop_dib_bgra_to_rgba` y su hover ya tiene el cálculo puro
`frame_change_dirty` (devuelve `None` si el objetivo no cambió) con pruebas. La instrumentación
pedida es del selector de **región**; duplicarla en el picker habría ampliado el alcance sin pruebas
nuevas. El picker sigue teniendo el patrón «primer frame» (W-02), ya tratado con presentación previa
a `ShowWindow`; F1-01 debe incluir el modo Ventana en la matriz manual.

## 3. Verificación ejecutada

### 3.1 En el repo (resultado final)

```
$env:PATH="$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo check --locked
→ Finished `dev` profile; exit 0. 0 errores en capture.rs/capture_modes.rs.

cargo test --locked capture::
→ test result: ok. 89 passed; 0 failed; 0 ignored; 280 filtered out.
```

No ejecuté `cargo build` ni la suite completa. Durante los primeros intentos el árbol no compilaba
por errores ajenos en módulos en integración (`editor.rs`, `edit_engine.rs`, `ui.rs`, `pin.rs`,
`pin_runtime.rs`, `tray_runtime.rs`, `view.rs`; cambiantes en cada reintento); **nunca apareció un
error en `capture.rs`/`capture_modes.rs`**. No edité esos archivos. Cuando el árbol quedó verde,
repetí las dos órdenes exigidas con el resultado de arriba.

### 3.2 Verificación aislada previa (corroboración, fuera del repo)

Mientras el crate raíz estaba roto por otras ediciones, copié `src/capture.rs` y
`src/capture_modes.rs` a un crate temporal (`%TEMP%\opencode\capture-diag-check`) con las mismas
dependencias (`windows-sys 0.61.2` con las mismas features e `image 0.25.10` `png`):

```
cargo check --offline  → exit 0 (sólo warnings de dead-code preexistentes en capture_modes.rs)
cargo test  --offline --lib capture:: → 89 passed; 0 failed
```

## 4. Comprobado por prueba (nuevas pruebas y resultado)

| Prueba | Qué demuestra |
|---|---|
| `crop_pipeline_synthetic_dib_negative_origin_reverse_drag_holes_and_png_roundtrip` | DIB sintética 10×8 con patrón B/G/R distinto por píxel y byte X alternando `0`/`0xA5`; origen virtual **negativo** `(-7,-4)`; monitores con **hueco** real (`[0,7)×[6,8)` en cliente) enmascarado antes del recorte con `mask_monitor_holes`; arrastre **inverso** `(2,3)→(-6,-2)` → rect `(1,2,9,7)`; `drag_outcome` + `region_from_outcome` (ruta de producción); comparación **píxel a píxel** contra el valor esperado y con el hueco en negro opaco; alfa 255 en todos (si el byte X se usara como alfa, la mitad serían transparentes); R≠B para detectar inversión de canal. Después: **PNG** con `image` (mismo `PngEncoder`/`Rgba8` que producción), decodificación, dimensiones y **todos los bytes** idénticos. Redacción opaca `[0,0,0,255]` sobre una copia: sobrevive al PNG, sigue opaca, no sangra al vecino y no muta la captura original. |
| `crop_pipeline_clamped_release_and_cancel_through_the_production_path` | Desvío de arrastre muy fuera del escritorio → **clamp** `(3,1,6,4)`, 3×3, primera y última fila/columna exactas; `Cancelled`/`Pending` → `Ok(None)` sin píxeles; clic sin arrastre → `Cancelled` (nunca una imagen 0×0). |
| `mousemove_inside_selection_invalidates_only_the_union_not_the_surface` | Superficie 3840×2160; movimiento dentro/sobre la selección (`(1400,900)→(1600,900)`) invalida la unión y sus bandas, **no** toda la superficie: puntos lejanos `(10,10)`, `(3839,2159)`, `(3000,1800)` fuera; cota superior de área sucia < 1/4 de la superficie. |
| `mousemove_with_unchanged_clamped_selection_does_not_repaint` | El rectángulo recortado idéntico (movimiento más allá del borde) **no** invalida nada (defecto corregido, §2.2); un cambio real sí; sin arrastre, nada; sin movimiento, nada. |
| `diag_switch_is_strictly_opt_in` | Sólo `Some("1")` activa; sin definir/`""`/`0`/`true`/`1 ` no. |
| `diag_report_has_the_documented_shape_and_no_paths` | Prefijo `[diag]` en todas las líneas; contiene `reason`, marcas, `first_wm_paint`, `move_repaints`, `moves_selecting`, `msg_total`, `t_hide=unavailable`; el primer motivo no se sobrescribe; **no** contiene la secuencia dos-puntos + barra invertida (sin rutas de usuario); el `Drop` del probe de prueba no imprime. |
| `external_marks_are_bounded_buffered_and_rendered_relative_to_entry` | API externa sin entorno, reloj real ni stderr: `push_external`/`drain_external` conservan orden y vacían el buffer; el buffer se limita a `EXTERNAL_LIMIT` (el desbordamiento se descarta); el informe las emite como `[diag] external <name> us=<n>` **relativas a `t_entry`** (previas al probe = negativas), mantiene el prefijo y el formato del resto, no contiene rutas, y `flush` incorpora las marcas emitidas después de crear el probe. |

**Hipótesis del repintado por `WM_MOUSEMOVE`: medida y acotada por prueba.** En el código del
selector de región, un `WM_MOUSEMOVE` **sin arrastre** no invalida nada (la rama exige
`selecting`), y durante el arrastre sólo se invalida unión + bandas. El contador del diagnóstico
permitirá confirmarlo en la máquina del usuario (`moves_selecting` vs `move_repaints`).

## 5. Hipótesis medidas y lo que **no** queda cubierto

1. **Movimiento de ratón → repintado completo (F1-01):** *falso* para movimientos sin arrastre y
   *acotado* durante el arrastre, según código y pruebas puras. Queda sin cubrir la **presentación
   real de DWM**: que un único `BitBlt` a la superficie de redirección se componga atómicamente, que
   `UpdateLayeredWindowIndirect` respete `prcDirty` en el picker, el cursor/sombra, la composición
   por frame, y cualquier animación z-order. No se puede medir sin ventana real y grabación externa.
2. **Coste por movimiento:** las bandas de etiqueta son de **ancho completo** (la posición X de la
   etiqueta se recorta al cliente y no se conoce su ancho en la función pura). Se deja como coste
   medido, no como defecto: no hay prueba de que produzca frames parciales; las pruebas sólo acotan
   el área. Candidato a medir en la matriz (banda de 96 px × ancho virtual por movimiento).
3. **Primer frame / dead air:** el diagnóstico da `t_create→t_show→t_activate→primer WM_PAINT` y
   `t_snapshot`/`t_dim`; con eso se puede atribuir el hueco a H1/H2/H3 en la sesión interactiva, pero
   **no** se ha ejecutado. `DwmFlush`/`hide` siguen sin marca propia (§1.2).
4. **Cancelación espuria:** el contador de mensajes y `reason` discriminan `activate-inactive`,
   `dpi-changed`, `capture-changed`, `paint-failed`, etc. en los primeros 500 ms, pero la prueba de
   que no ocurren en una configuración concreta es manual.
5. **R-01b (recorte):** el camino completo (DIB→huecos→recorte→RGBA→PNG→redacción) está probado byte
   a byte con origen negativo, arrastre inverso y clamp. Lo que no cubre la prueba es el **snapshot
   real** (`BitBlt` del escritorio compuesto por DWM, contenido ocluido/protegido/HDR) ni la
   secuencia hide/flush/snapshot en hardware.

## 6. Matriz manual pendiente (no ejecutable aquí)

1. **F1-01 apertura**, con `CAPTURADOR_DIAG=1` y grabación externa 120/240 fps: ratón quieto y
   moviéndolo; anotar `t_entry/t_snapshot/t_dim/t_create/t_show/t_activate/primer WM_PAINT`,
   `msg_first_500ms`, `reason` y `move_repaints`; clasificar frames (`blank`, `bare`, `partial`,
   `ghost`, `flash`). Criterio de cierre del plan: 0 frames no pintados/parciales en toda la matriz.
2. **Variantes:** panel visible/minimizado/detrás; Capturador vs otra app en foreground;
   `dev`/`release`; 1 monitor; 2 con DPI mixto; 2 con refresco mixto; origen negativo; hueco en L;
   animaciones on/off; HDR on/off; 100/150/200 %.
3. **Modo Ventana** (picker) en la misma campaña: `UpdateLayeredWindowIndirect` con `prcDirty`, primer
   frame y hover; comprobar que un fallo de `present` no se confunde con cancelación.
4. **Cableado de `t_hide`/`t_flush`:** ya no hace falta duplicar el probe. El hub solo debe llamar
   `crate::capture::diag_mark_external("t_hide_start"/"t_hide_done")` alrededor de `hide_windows` y
   `"t_flush_done"` tras `sync_compositor()` en el worker (ejemplo en §1.4). Sin ese cableado, el
   informe muestra `caller_marks ... unavailable` y no se inventa nada.
5. **R-01b:** en sistema con monitores negativos/DPI mixto, arrastrar en las cuatro direcciones
   cruzando el *seam*, pegar y comparar el contenido con el marco; si el overlay se cerrase solo,
   mirar `reason` (`activate-inactive`/`dpi-changed`) y `msg_first_500ms`.

## 7. Riesgos y decisiones

- **Riesgo:** el diagnóstico encendido añade ~1 llamada QPC por mensaje; puede alterar
  marginalmente los tiempos que mide. Apto para atribuir causas, no para un *baseline* de rendimiento
  absoluto (usar la variante sin probe para el baseline si se necesita).
- **Riesgo:** `CAPTURADOR_DIAG_FILE` crece por *append* sin límite; es responsabilidad de quien mide.
- **Riesgo:** la resolución dinámica de QPC depende de que kernel32 exporte los símbolos (siempre en
  Windows soportado); si faltara, el probe se desactiva y avisa.
- **Riesgo:** `move_invalidation_rects` ahora devuelve vacío con rects recortados iguales. Es
  correcto porque la región de actualización previa sigue pendiente; probado. No se cambió el orden
  de pintado ni el contrato de `WM_LBUTTONUP`.
- **Riesgo:** `crop_rgba` (sólo pruebas) ahora fuerza alfa opaco como producción; cualquier prueba
  futura que espere alfa no opaco en ese helper fallará a propósito.
- **Riesgo (API externa):** las marcas se guardan en un `Mutex` global acotado a 128; si el probe no
  se ejecuta nunca, produce no salida y el siguiente informe drena lo acumulado (posible atribución a
  una captura posterior; es una herramienta de diagnóstico de una captura a la vez). Un mutex
  envenenado se ignora (no hay `panic`). La época es la primera llamada en el proceso; no mezclar
  valores entre procesos.
- **Riesgo:** las tres funciones públicas llevan `#[allow(dead_code)]` hasta que el hub las cablee
  (API pública de un módulo privado, aún sin llamadas) para no añadir warnings; retirar el atributo
  tras el cableado.
- **No aplicado:** `DWMWA_CLOAK`, `SWP_NOACTIVATE`, quitar el `SetWindowPos` redundante ni tocar
  `prcDirty`: siguen siendo candidatos sin medición; F1-01 y R-01b **no** se marcan resueltos.
- **Decisión pendiente para el hub:** aplicar el cableado de §1.4 (marcas `t_hide*`/`t_flush_done`) y
  decidir si el contador de repintados se expone también para el picker de ventana.
