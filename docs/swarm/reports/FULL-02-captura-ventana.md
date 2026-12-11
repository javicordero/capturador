# FULL-02 · Captura de ventana (alcance 02)

Fecha: 2026-12-09 · Subagente de solo lectura · Proyecto: `capturador`

Alcance revisado: `src/capture_modes.rs` (modo `CaptureMode::Window`: detección
de la ventana bajo el puntero, rectángulos inválidos/minimizados, exclusión de
ventanas propias, DPI de la ventana y cobertura de pruebas) y las partes de
`src/capture.rs` que usa esa ruta (`ensure_per_monitor_v2`,
`capture_virtual_desktop`, `crop_dib_bgra_to_rgba`, `check_snapshot_size`,
`monitor_rects`). Se consultaron además `src/ui.rs` (despacho y ocultado de
ventanas propias), `docs/plan.md`, `docs/pruebas.md` y los informes previos
`RT-region-12`, `RT-region-02`, `RT-region-06`, `F-03`, `F1-01-region-fix`,
`REV-01-captura` y `FULL-03-captura-monitor`.

Método: lectura de código y de las pruebas existentes. **No se ejecutó
`cargo`, ni build, ni pruebas, ni la aplicación**; no se creó ninguna ventana,
no se capturó la pantalla, no se sintetizó entrada y no se leyó ni escribió el
registro ni preferencias reales.

En este informe:

- **Comprobado** = verificado por lectura de código/pruebas del árbol, no por
  ejecución en pantalla.
- **Sospecha** = plausible con la evidencia disponible, sin medición que lo
  confirme.

---

## Resumen

| # | Severidad | Tipo | Tema |
|---|---|---|---|
| V-01 | Media | Sospecha | Una ventana layered/click-through invisible en el z-order superior secuestra la selección |
| V-02 | Baja | Comprobado | No se revalida «visible / no minimizada» tras confirmar y antes de capturar |
| V-03 | Baja | Comprobado | Cada `WM_MOUSEMOVE` reenumera todas las ventanas del escritorio |
| V-04 | Baja | Comprobado | La región sucia del hover es la caja envolvente de ambos marcos, no «solo el anillo» (la doc lo exagera) |
| V-05 | Baja | Comprobado | Cobertura de pruebas: funciones puras sin probar y vectores DPI tautológicos |
| V-06 | Baja | Comprobado | Código de producción usado solo por pruebas (`HOVER_FRAME_PAD`, `inflate_rect`, `hover_client_rect`) |
| V-07 | Media | Sospecha | DPI mixto: el selector puede cancelarse solo al abrirse (`WM_DPICHANGED` / `WA_INACTIVE`) |
| V-08 | Baja | Comprobado | No hay caso manual del modo Ventana en `docs/pruebas.md` |

La deuda ya conocida que sigue vigente (W-04, W-05, W-06, W-07, FG-05, D-03)
está en su propia sección al final, con líneas actuales, para no confundirla
con hallazgos nuevos. Lo verificado como correcto está en «Sin hallazgo».

---

## Hallazgos

### V-01 · Media · Sospecha · Una ventana layered/click-through invisible en el z-order superior secuestra la selección

**Dónde**: `src/capture_modes.rs:523-563` (`scan_window`), `:634-653`
(`query_window_facts`), `:675-688` (`window_is_cloaked`), `:320-350` (filtro del
shell), contrato en `:12-30`.

**Evidencia**

- La elegibilidad de una ventana bajo el puntero es: `IsWindowVisible`, no
  cloaked, no de este proceso, no del shell, no `IsIconic`, y rectángulo no
  vacío que contenga el punto (`scan_window`, `window_is_eligible`,
  `query_window_facts`).
- **No** se consulta `GWL_EXSTYLE`/`WS_EX_TRANSPARENT`, ni
  `GetLayeredWindowAttributes`, ni se usa el hit-test real del sistema: una
  búsqueda de `WS_EX_TRANSPARENT`, `GetLayeredWindowAttributes`,
  `WindowFromPoint`, `GetAncestor`/`GA_ROOT` en el archivo no devuelve nada.
- `IsWindowVisible` sigue siendo TRUE para una ventana `WS_EX_LAYERED` con
  `LWA_ALPHA = 0` o con color-key, y `DWMWA_CLOAKED` no la marca (no está
  cloaked): es exactamente el tipo de overlay invisible que muchos programas
  (overlays de juegos, sombras de arrastre, herramientas de captura) dejan
  como ventana topmost a pantalla completa. Al ser topmost, es la primera en
  el orden de `EnumWindows` y contiene el punto → se enmarca y se selecciona.
- La captura posterior es un `BitBlt` del rectángulo elegido: en el mejor caso
  devuelve la pantalla completa (o una ventana que el usuario no ve) en vez de
  la ventana que tiene debajo.
- Inconsistencia menor en el mismo filtro: la exclusión propia falla
  **cerrada** si `GetWindowThreadProcessId` no responde (`:295-309`), mientras
  que un fallo de DWM se interpreta como «no cloaked», es decir, falla
  **abierta** (`:675-688`).
- El orden de `EnumWindows` se usa como z-order garantizado; la página de
  Microsoft no lo fija por contrato (ya lo notó `RT-region-12`).

**Tipo**: Sospecha (la falta de comprobación es Comprobada por código; que un
overlay real se seleccione requiere ejecución).

**Impacto**: seleccionar una «ventana» invisible y capturar un rectángulo sin
relación con lo que el usuario ve. No hay peligro de fuga del clic (el overlay
del picker sí recibe el ratón, `:724-762`), pero sí resultado incorrecto.

**Propuesta**:

1. Filtrar `WS_EX_TRANSPARENT` y, para `WS_EX_LAYERED`, consultar
   `GetLayeredWindowAttributes`: saltar capas con alpha 0 o color-key cuando la
   ventana no use `UpdateLayeredWindow` por píxel.
2. Alternativa más robusta: resolver el candidato con
   `WindowFromPoint` + `GetAncestor(GA_ROOT)` (el hit-test real del sistema ya
   ignora ventanas click-through) y saltar los propios; para «el siguiente
   debajo» hace falta el recorrido actual, así que la combinación de ambos es
   lo razonable.
3. Documentar el resto no detectable (superficies con alpha por píxel) y añadir
   una prueba manual con un overlay topmost conocido.

---

### V-02 · Baja · Comprobado · No se revalida «visible / no minimizada» tras confirmar y antes de capturar

**Dónde**: `src/capture_modes.rs:1323-1339` (`confirm_hovered`), `:1729-1769`
(`window_exclusive_rect` / `window_screen_rect`), `:163-176` (ruta del modo
Window), `:656-673` (`IsIconic` solo durante el picking).

**Evidencia**

- `IsIconic` se consulta **en vivo** en cada escaneo durante el picking
  (`:669-672`), que es lo correcto y está documentado.
- Al confirmar (clic o Enter), `confirm_hovered` solo guarda el `HWND` del hover
  vigente. Después del teardown del overlay, `capture()` llama a
  `window_screen_rect(hwnd)` y este a `window_exclusive_rect`, que comprueba
  únicamente `IsWindow` (`:1735-1737`), prefiere DWM y, si no, `GetWindowRect`.
  **No** vuelve a comprobar `IsWindowVisible` ni `IsIconic`.
- Entre la confirmación y la captura hay `DestroyWindow` + `DwmFlush`
  (`:1515`, `:1540`) más la relectura del rect. Si en ese hueco la ventana se
  minimiza u oculta, el rect puede ser el de minimizada (p. ej. coordenadas
  `-32000`) o vacío: se obtendría una imagen negra (BitBlt fuera de pantalla) o
  un `Err` genérico de rectángulo vacío, sin decir que la ventana cambió.
- El contrato del módulo dice que las minimizadas se saltan (`:22`) y que una
  ventana que se cierra devuelve `Err` (`:62-63`), pero no cubre este caso
  intermedio.

**Tipo**: Comprobado (la comprobación falta); el efecto depende de la carrera.

**Propuesta**: en `window_screen_rect`, exigir
`IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0` y devolver un `Err` explícito
(«la ventana seleccionada ya no está visible; repite la captura»), o volver a
abrir el picker si se prefiere. Si se extrae la decisión a una función pura, se
puede probar sin Win32.

---

### V-03 · Baja · Comprobado · Cada `WM_MOUSEMOVE` reenumera todas las ventanas del escritorio

**Dónde**: `src/capture_modes.rs:1425-1428` (`WM_MOUSEMOVE`), `:1295-1321`
(`update_hover`), `:694-713` (`window_at`), `:656-673` y `:634-653`.

**Evidencia**

- `update_hover` llama a `window_at` en **cada** movimiento, sin cortocircuito
  por el objetivo actual.
- `window_at` ejecuta `EnumWindows` sobre todas las ventanas de nivel superior;
  por cada una: consulta de caché, `IsWindowVisible`, `GetWindowThreadProcessId`,
  `IsIconic`, `GetWindowRect` y, si el rectángulo contiene el punto,
  `DwmGetWindowAttribute`. El caché de 250 ms evita las idas a DWM y la lectura
  de clase, no el resto del recorrido ni las llamadas por ventana.
- En un escritorio normal con 100–300 ventanas top-level esto son cientos o
  miles de llamadas al sistema por evento de ratón. Windows coalesce los
  movimientos, pero no elimina el coste.

**Tipo**: Comprobado por código; la magnitud no se ha medido.

**Propuesta**: si el punto sigue dentro de `hovered.1` (rect ya conocido) y la
ventana sigue viva, mantener el hover sin enumerar; o usar `WindowFromPoint`
como camino rápido. Medir con `CAPTURADOR_DIAG=1` antes y después.

---

### V-04 · Baja · Comprobado · La región sucia del hover es la caja envolvente de ambos marcos, no «solo el anillo de 1 px»

**Dónde**: `src/capture_modes.rs:818-841` (`frame_change_dirty`), `:987-1004`
(`set_frame`), `:1011-1047` (`present`, un único `prcDirty`), documentación
`:49-51`.

**Evidencia**

- `frame_change_dirty` devuelve **un único `RECT`**: la unión del marco
  anterior y el nuevo, recortada a la superficie.
- Al cruzar de una ventana situada arriba-izquierda a otra abajo-derecha, ese
  rectángulo es casi todo el escritorio virtual. La propia prueba lo muestra:
  `(10,10,20,20)` + `(50,60,90,80)` → `(10,10,90,80)`
  (`:2046-2054`).
- La doc afirma que se repinta «only the 1 px frame ring that changed»
  (`:49-51`): es inexacto en el caso general, aunque no hay defecto visual
  (los píxeles intermedios se re-suben idénticos).

**Tipo**: Comprobado.

**Propuesta**: o corregir la documentación para decir «la caja envolvente de
ambos marcos», o presentar dos veces (borrar el viejo y dibujar el nuevo) para
que cada subida quede acotada a un anillo.

---

### V-05 · Baja · Comprobado · Cobertura de pruebas: funciones puras sin probar y vectores DPI tautológicos

**Dónde**: módulo de pruebas `src/capture_modes.rs:1775-2918` (38 `#[test]`, 1
ignorada; `src/capture.rs` tiene 67).

**Evidencia**

- **Cubierto** (bien): contrato de las cinco variantes, geometría con origen
  negativo y extremos `i32`, rechazo de rectángulos vacíos/invertidos/overflow,
  comprobación estructural de PMv2 en los cinco modos, premultiplicación y
  hit-test del picker, TTL y clasificación del caché de hechos, igualdad de
  hover, `frame_change_dirty`, contención half-open, mapeo a cliente,
  roundtrip de crop/PNG (T-1…T-12).
- **Sin prueba, siendo funciones puras**:
  `class_name_is_shell_excluded` (`:320-329`), `picker_bitmap_info`
  (`:769-782`), `clip_client_rect` (`:789-806`, solo indirecta),
  `frame_edge_rects` (`:847-875`), y la decisión DWM→`GetWindowRect` de
  `window_exclusive_rect` (`:1745-1763`), que no está extraída como función.
- **Idempotencia de cancelación**: la prueba `:2206-2220` solo cubre
  `done == false`; falta el caso «cancelar con `Selected` ya confirmado no lo
  pisa», que en `capture.rs` sí existe (`:3664-3685`).
- **t3** (`:2434-2464`) y **t10** (`:2687-2727`): el bucle
  `for scale in […]` repite la misma aserción con los mismos números;
  `logical_width` se calcula y solo se compara consigo mismo, nunca con una
  salida de producción. Demuestran aritmética, no comportamiento DPI.
- **t4** (`:2470-2512`) es estructural (cuenta cadenas del fuente): frágil ante
  refactors y no detecta que un `?` se cambie por `let _ =` si la cadena
  sobrevive en un comentario.
- Ninguna prueba crea ventanas (declarado en `:120-121`), así que la máquina de
  estados del wndproc (press/release/Enter/Escape/captura) y `window_at` real
  no tienen cobertura. Es esperable, pero se compensa extrayendo decisiones
  puras.

**Tipo**: Comprobado.

**Propuesta**: añadir pruebas puras de las cuatro funciones; extraer
`choose_window_rect(dwm, user32) -> Result<RECT, String>` y probarla con DWM
válido, DWM vacío + USER32 válido y ambos vacíos; añadir el caso de
idempotencia con `done = true`; sustituir t3/t10 por una prueba que discrimine
(o eliminarlas) y conservar t4 solo como red de seguridad.

---

### V-06 · Baja · Comprobado · Código de producción usado solo por pruebas

**Dónde**: `src/capture_modes.rs:1222-1240` (`HOVER_FRAME_PAD`,
`inflate_rect`, `hover_client_rect`); único uso en la prueba `:2097-2115`.

**Evidencia**: la búsqueda de esos tres símbolos en el archivo solo devuelve su
definición y el test. La región sucia real no los usa (ver V-04), así que la
prueba `hover_invalidation_region_is_the_padded_frame_in_client_space` da una
falsa sensación de cobertura sobre el repintado. Ya lo señaló
`F1-01-region-fix.md:157-159` y sigue presente.

**Tipo**: Comprobado.

**Propuesta**: eliminarlos junto con su prueba, o usarlos en la ruta real si
alguna vez se decide pintar por invalidación con padding.

---

### V-07 · Media · Sospecha · DPI mixto: el selector puede cancelarse solo al abrirse

**Dónde**: `src/capture_modes.rs:1479-1483` (`WM_DISPLAYCHANGE |
WM_DPICHANGED` → cancelar), `:1484-1491` (`WM_ACTIVATE`/`WA_INACTIVE` →
cancelar), `:1563-1617` (overlay de tamaño = escritorio virtual completo).

**Evidencia**

- **Lo verificado y correcto**: los cinco modos exigen PMv2 con `?`
  (`:170,181,188,195`) y todos los rectángulos (cursor, `GetWindowRect`, DWM,
  métricas del escritorio) se leen en píxeles físicos dentro de un hilo PMv2;
  no hay conversión DIP→px ni escalado por el DPI de la ventana objetivo
  (`rect_from_exclusive`, `screen_rect_to_client`). El DPI propio de la
  ventana elegida no altera el recorte.
- **La sospecha**: el overlay abarca, por definición, monitores con DPI
  distinto. Cualquier `WM_DPICHANGED` o `WM_ACTIVATE(WA_INACTIVE)` espurio al
  mostrarse cancela con `Ok(None)` sin que el usuario cancele. Coincide con
  `FULL-03` F-02 y con `docs/plan.md:259`, que ya lo apunta para el overlay de
  región.
- **Relacionado**: `virtual_desktop_rect` (`:425-437`) usa `GetSystemMetrics`
  en un hilo PM-aware, API que Microsoft desaconseja en ese contexto
  (`RT-region-02` D-03): si el valor difiere de la unión real de monitores, el
  overlay no cubriría el mismo rectángulo que se captura.

**Tipo**: Sospecha (no medido).

**Propuesta**: prueba manual con 100 % + 150 % abriendo el modo Ventana y
comprobando si se cierra solo; si se reproduce, ignorar el primer
`WM_DPICHANGED`/`WA_INACTIVE` posterior a la activación inicial. Contrastar
`SM_*VIRTUALSCREEN` con la unión de `EnumDisplayMonitors` usando la sonda
`#[ignore]` ya existente (`:2841-2917`).

---

### V-08 · Baja · Comprobado · No hay caso manual del modo Ventana en `docs/pruebas.md`

**Dónde**: `docs/pruebas.md` (checklist y M-01…M-07); modo accesible desde
`src/panel_view.rs:719` y `src/view.rs:114`.

**Evidencia**: la búsqueda de «modo Ventana» en `docs/` solo encuentra
`docs/plan.md` e informes; la guía manual cubre región (M-07), Impr Pant,
guardado, instalador, etc., pero no hay ningún caso que abra el selector de
ventana ni que defina su criterio de fallo. Las únicas «pruebas» del modo son
las sugerencias de informes (`W-01-fix`, `F-03`, `RT-region-12`).

**Tipo**: Comprobado (documentación).

**Propuesta**: añadir un caso manual M-xx «Ventana»: abrir el modo; pasar el
puntero por ventanas solapadas, multi-monitor y DPI mixto; clic y verificar que
el PNG es 1:1 con lo visible del rectángulo; clic en escritorio desnudo y en la
barra de tareas y comprobar que **sigue eligiendo**; `Esc` cancela; las ventanas
propias no son seleccionables; el clic no llega a la app de debajo; minimizar o
cerrar la ventana elegida a mitad no produce una imagen negra silenciosa.

---

## Deuda conocida que sigue vigente (líneas actuales)

| Id | Severidad | Dónde | Qué sigue pasando |
|---|---|---|---|
| W-04 / REV-01-3 | Media | `capture_modes.rs:1645-1646` | La activación se acepta con `GetFocus()==hwnd` aunque `SetForegroundWindow` falle; `Escape` podría no llegar al overlay |
| W-05 | Media-baja | `capture_modes.rs:1666-1691` | Bucle modal anidado que despacha mensajes de todo el hilo y descarta `WM_HOTKEY` |
| W-06 | Baja | `capture_modes.rs:581`, `:608-631`, `:1323-1339` | El TTL de 250 ms puede confirmar una ventana recién oculta/cloakeada; `HWND` reciclado |
| W-07 | Baja | `capture_modes.rs:1515-1536` | `DestroyWindow` no se comprueba antes de `Box::from_raw` |
| FG-05 | Baja | `capture_modes.rs:1507-1526` | La restauración de foco se decide antes de `DestroyWindow` y se ejecuta después; puede pisar un cambio más reciente |
| D-03 | Baja | `capture_modes.rs:425-437` | `GetSystemMetrics` para `SM_*VIRTUALSCREEN` en hilo PM-aware |
| F-02 (FULL-03) | Media | `capture_modes.rs:1479-1491` | DPI mixto puede cancelar el selector al abrirse (V-07) |

Las correcciones ya aplicadas (W-01 color-key → alpha por píxel, A1 callback
invertido, W-03 shell, W-08 `ensure_per_monitor_v2()?`, W-09 hover inicial,
A11/A12, FG-08 cancelación idempotente) están verificadas por lectura en este
árbol.

---

## Sin hallazgo (verificado correcto por lectura)

- **Exclusión de ventanas propias**: por PID con `GetWindowThreadProcessId`,
  fallando cerrada ante error o PID 0 (`:295-309`, `:634-653`), con prueba de
  la lógica pura (`:1946-1953`). El overlay del picker, panel, HUD, galería,
  pin, aviso y Ajustes son todos del mismo proceso y no se pueden seleccionar.
  (El ocultado adicional de superficies propias antes de capturar lo hace
  `ui.rs:2571-2579`.)
- **Shell**: `Progman`, `WorkerW`, `Shell_TrayWnd` y `Shell_SecondaryTrayWnd`
  excluidos por clase (`:320-350`), lo que hace que escritorio y barra sean
  «espacio vacío» y no objetivos.
- **Minimizadas**: `IsIconic` se consulta en vivo y no se cachea (`:656-673`),
  documentado (`:48-49`).
- **Rectángulos inválidos**: `rect_from_exclusive` opera en `i64`, rechaza
  vacíos, invertidos y dimensiones > `i32::MAX` sin wrap (`:218-268`); DWM se
  prefiere con fallback a `GetWindowRect` y se descartan los vacíos
  (`:1729-1764`); una ventana desaparecida es `Err`, no cancelación
  (`:62-63`, `:1729-1737`).
- **Detección bajo el puntero**: `EnumWindows` en z-order con el mapeo `BOOL`
  correcto (`Continue => 1`, `Stop => 0`, `:497-502`, prueba `:1987-1994`,
  bug A1 corregido), contención half-open con signo (`:460-467`), prefiltro
  barato `GetWindowRect` antes de la ida a DWM (`:538-554`) y primera
  coincidencia.
- **DPI**: `ensure_per_monitor_v2` con `?` en los cinco modos
  (`:170,181,188,195`), sin escalado ni conversión DIP→px en la geometría de la
  ventana.
- **Hit-test y pintado**: vehículo con alpha ≠ 0 en todos los píxeles y marco
  opaco, presentado con `UpdateLayeredWindowIndirect`; primera presentación
  antes de `ShowWindow`; un fallo de pintado (incluida la primera) es `Err`,
  nunca `Ok(None)` (`:724-762`, `:987-1047`, `:1629-1640`,
  `:1703-1716`; pruebas `:1966-1984`, `:2266-2284`).
- **Cancelación idempotente**: `fail_pick`/`cancel_pick` retornan si
  `done` (`:1155-1188`), conservando un `Selected` ya confirmado.
- **Captura del rectángulo**: reutiliza la ruta del padre (`BitBlt` desde el
  DC de pantalla al rect elegido), recorta y convierte solo la selección con
  la única implementación de producción (`capture_screen_rect:356-372`;
  `capture.rs:562-575`, `:585-642`) y aplica el límite de 128 MiB por DIB
  (`capture.rs:2490-2503`).
- **Sin efectos externos**: el picker solo lee cursor, ventanas y métricas; no
  mueve el cursor, no cambia preferencias ni afinidad de captura, y restaura
  captura/foco/cursor de forma condicional.

---

## Límites de este informe

- Solo lectura: no se compiló, no se ejecutaron pruebas y no se lanzó la app.
- No se probó en hardware real: sin DPI mixto, sin multi-monitor con huecos, sin
  overlay transparente real, sin ventanas UWP/elevadas/HDR.
- Los «Comprobado» lo son por código o por pruebas existentes; los «Sospecha»
  necesitan la validación manual indicada.
- No se tocó registro, preferencias reales, portapapeles ni ningún archivo
  fuera de este informe.

## Comandos propuestos (no ejecutados)

Con datos aislados para no tocar preferencias reales:

```powershell
$env:LOCALAPPDATA = "$env:TEMP\opencode\capturador-full02"
New-Item -ItemType Directory -Force $env:LOCALAPPDATA | Out-Null
# Pruebas puras del selector y de los modos (no leen la pantalla)
cargo test --locked capture_modes
# Sonda opt-in de métricas reales frente a la unión de monitores
cargo test --locked reg01_t7_real_virtual_rect -- --ignored --nocapture
```

Y la prueba manual del modo Ventana (V-08) con el binario de desarrollo y
`LOCALAPPDATA` aislado: patrón conocido en pantalla, ventana solapada,
monitor con coordenadas negativas, monitor con DPI distinto, overlay topmost
si hay uno disponible, y comprobación del PNG 1:1 frente a lo visible.
