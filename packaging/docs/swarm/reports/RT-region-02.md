# RT-region-02 - DPI / PMv2 en `capture.rs` y `capture_modes.rs`

- **Autor:** subagente RT-region-02 (DeepSeek V4.1 Flash), encargo del hub.
- **Fecha:** 2026-12-08 ~00:10 (hora local).
- **Alcance:** SOLO el ángulo DPI/PMv2 de `src/capture.rs` y `src/capture_modes.rs`.
  Fuera de alcance: flicker, cancelación, memoria, teardown, portapapeles, lote.
- **Método:** lectura estática + contraste con la documentación oficial de Win32.
  **No** se compiló, ni se ejecutaron tests ni `cargo`, ni se modificó ningún fuente.
  No se dispone de hardware con DPI mixto para reproducir.
- **Números de línea:** verificados sobre el contenido en disco a la hora indicada
  (los archivos son LF puro; `read`/`grep` mostraron numeraciones dispares, se usó
  el conteo directo de líneas).

## 0. Aviso: el árbol cambió durante la revisión

Ambos archivos están siendo editados en paralelo (mtimes: `capture.rs` 23:47,
93 250 B; `capture_modes.rs` 00:03, 71 663 B), pese a figurar como «revisión
(solo lectura)» en `docs/swarm-status.md:23`. Consecuencia importante:

- **`capture.rs:1586` YA propaga el error** (`ensure_per_monitor_v2()?;`, con
  comentario «Hard requirement» en 1584-1585). El síntoma del encargo
  «retorno ignorado» **ya no existe en `capture.rs`**; sí sigue en los 4 modos de
  `capture_modes.rs` (`144`, `152`, `156`, `160`).
- Si el brief se redactó con una instantánea anterior, conviene confirmar con R-01
  quién hizo ese cambio y si es el fix definitivo.

## 1. Resumen ejecutivo

Bien resuelto: todo el pipeline es de píxeles físicos sin reescalado, admite
orígenes negativos, enmascara huecos, no trunca a `i16`, compara contextos DPI con
`AreDpiAwarenessContextsEqual` (nunca con `==`) y cancela de forma idempotente ante
`WM_DPICHANGED`/`WM_DISPLAYCHANGE` en lugar de mezclar geometría obsoleta.

Riesgo principal: **la garantía «PMv2 / píxeles físicos» no está impuesta ni
verificada**. La comprobación existe (un único contexto de hilo), pero 4 de los 5
modos ignoran su `Err`; la única fijación real de awareness en producción
(`platform.rs:30`) también ignora su resultado; y la geometría del escritorio
virtual se obtiene con `GetSystemMetrics` en un hilo PM-aware, uso que Microsoft
desaconseja explícitamente. En un arranque con awareness distinta de PMv2 el
resultado sería una captura **silenciosamente equivocada** (DPI-virtualizada,
reducida/borrosa) en esos 4 modos, no un error.

## 2. Hallazgos

| ID | Archivo:línea | Severidad | Estado | Resumen |
|---|---|---|---|---|
| D-01 | `src/capture_modes.rs:144`, `152`, `156`, `160` | **Alta** | Confirmado | `super::ensure_per_monitor_v2();` ignora el `Result` (must_use). Window/Monitor/Primary/Desktop continúan sin PMv2 y capturan en unidades lógicas. |
| D-02 | `src/capture.rs:683-694` (+ `src/platform.rs:30`, `src/ui.rs:329-333`) | **Media-Alta** | Confirmado (código) | El intento `SetProcessDpiAwarenessContext` interno no puede tener éxito en el flujo real (el proceso ya tiene ventanas) y su `Err` no se registra; la única fijación efectiva (`platform.rs:30`) ignora su retorno. |
| D-03 | `src/capture.rs:1594-1601`, `src/capture_modes.rs:352-359` | **Media** | Confirmado (API) / Hipotético (efecto) | `GetSystemMetrics` para `SM_*VIRTUALSCREEN` en hilo PM-aware: MS dice que esa API «no es DPI-aware y no debe usarse» ahí (recomienda `GetSystemMetricsForDPI`). Sin contraste contra `monitor_rects()`. |
| D-04 | todo `src/` (ausencia), `src/capture.rs:673-681`, `893-907` | **Media** | Confirmado (ausencia) | No se usa ninguna API por monitor (`GetDpiForMonitor`, `GetDpiForWindow`, `GetSystemMetricsForDPI`). Con DPI mixto no se verifica nada por monitor: se confía ciegamente en PMv2 global. |
| D-05 | `src/capture.rs:1670-1671`, `1256-1258`, `259-266` | **Baja-Media** | Confirmado | Etiqueta `WxH px` con fuente fija `-16` px físicos, `pad=4`, mínimos 32×18 y bandas de repintado fijas de 48 px: a 150-200 % queda diminuta; y si se escala la fuente, las bandas de 48 se quedan cortas. |
| D-06 | `src/capture_modes.rs:70-73` vs `src/capture.rs:1583-1586`; `src/capture.rs:673`, `696` | **Baja** | Confirmado | Divergencia doc/comportamiento: la doc dice «best-effort ... exactamente como región» pero región ahora aborta y los modos no; el mensaje de error habla de «proceso» cuando lo comprobado es el contexto de hilo. |
| D-07 | `src/capture.rs:668-698` | **Baja** | Hipotético | Semántica de `SetProcessDpiAwarenessContext` desde un hilo ya creado: el re-chequeo puede leer un contexto no actualizado; no se registra `GetLastError` (`ERROR_ACCESS_DENIED`), lo que impide diagnosticar. |
| D-08 | `src/capture_modes.rs:1455-1470`, `1823-1829`; tests de `src/capture.rs` | **Baja** | Confirmado (cobertura) | Los tests de DPI son aritmética pura: no ejercitan awareness y no habrían detectado D-01. No hay test del retorno de `ensure_per_monitor_v2` ni de paridad entre modos. |
| D-09 | `src/capture.rs:1546-1551`; `src/capture_modes.rs:1111-1115` | **Baja** | Hipotético | `WM_DPICHANGED` cancela la selección en curso: cambiar la escala a mitad de arrastre descarta el trabajo (documentado, pero UX a revisar). No hay evidencia de entrega espuria al crear el overlay multi-monitor. |

## 3. Detalle

### D-01 - El `Err` de PMv2 se descarta en 4 de 5 modos (Alta, Confirmado)

Evidencia:

- `capture_modes.rs:140-164`: `capture(mode)` llama `super::ensure_per_monitor_v2();`
  como sentencia suelta en `Window` (144), `Monitor` (152), `Primary` (156) y
  `Desktop` (160), y luego sigue con `pick_window()` / `capture_screen_rect(...)`.
- `ensure_per_monitor_v2` devuelve `Err` si el contexto no es PMv2
  (`capture.rs:687-698`). `Result` es `#[must_use]`: esto emite un warning
  `unused_must_use` (el crate no usa `-D warnings`, así que compila) y, sobre todo,
  anula la comprobación.
- `Region` sí aborta (`capture.rs:1586`). Resultado: el mismo `pub fn capture()`
  falla de forma cerrada para `Region` y **sigue adelante** para los otros cuatro.

Consecuencia si el hilo no es PMv2 (system-aware o unaware):

- `GetSystemMetrics(SM_*VIRTUALSCREEN)` (`capture.rs:1594-1601`,
  `capture_modes.rs:352-359`) y `GetMonitorInfoW().rcMonitor`
  (`capture_modes.rs:302-347`) devuelven geometría DPI-virtualizada (p. ej. un 4K a
  150 % se ve como 2560x1440).
- `BitBlt` desde el DC de pantalla en un hilo virtualizado entrega el escritorio
  reducido/borroso, no píxeles físicos.
- El PNG sale con menos resolución de la real y la etiqueta muestra px lógicos:
  viola `docs/fase-1.md:5` («PNG sin reescalado») y el contrato «physical px» de
  ambos módulos. No hay `Err` ni aviso al usuario.
- Con DPI mixto el escalado base es el del primario, así que el error varía por
  monitor (tamaño y nitidez distintos por pantalla).

Recomendación (a decidir por el hub/R-01): propagar con `?` en los cuatro sitios,
igual que `Region`, para fallar cerrado y de forma homogénea. Alternativa
explícitamente peor: continuar y avisar, porque no existe conversión fiable
lógico->físico por monitor cuando el proceso no es PM-aware.

### D-02 - La fijación real de awareness es código muerto y su `Err` no se mira (Media-Alta, Confirmado)

- `capture.rs:683-685`: comentario «only succeeds if the process has not fixed its
  awareness yet (no windows created)» y `let _ = SetProcessDpiAwarenessContext(...)`.
- El flujo real: `main.rs:54` llama `platform::initialize()` (que ya fija PMv2 en
  `platform.rs:30`, ignorando el retorno), luego `ui::run()` (`main.rs:61`) crea la
  UI, y cada captura se lanza en un hilo nuevo (`ui.rs:329-333`) **después** de que
  existan ventanas. Según MS, cualquier llamada posterior a
  `SetProcessDpiAwarenessContext` falla con `ERROR_ACCESS_DENIED` una vez fijado el
  awareness (por API o manifiesto).
- Por tanto, en producción ese intento **nunca** puede arreglar nada; la única
  oportunidad es `platform.rs:30`, cuyo resultado tampoco se comprueba. Si esa
  llamada falla (p. ej. otro componente/winit fijó antes el awareness, o en el
  futuro se añade un manifiesto con otro valor), la app arranca con awareness
  distinta y D-01 se materializa sin diagnóstico.

Recomendación: (a) no confiar en la llamada tardía; (b) comprobar y registrar el
retorno de `platform.rs:30` con `GetLastError` (archivo de R-03, solo handoff);
(c) valorar manifiesto con `dpiAwareness = PerMonitorV2`, que es lo que MS
recomienda frente a fijarlo por API (requiere `build.rs`/enlazador: propiedad del
hub).

### D-03 - `GetSystemMetrics` en hilo PM-aware y sin contraste (Media; API confirmada, efecto hipotético)

- `capture.rs:1594-1601` y `capture_modes.rs:352-359` obtienen el rectángulo
  virtual con `GetSystemMetrics`. La doc oficial de `GetSystemMetrics` dice:
  «This API is not DPI aware, and should not be used if the calling thread is
  per-monitor DPI aware. For the DPI-aware version of this API, see
  GetSystemMetricsForDPI». También advierte «System metrics can vary from display
  to display».
- El código ya enumera los monitores en píxeles físicos con `EnumDisplayMonitors`
  (`capture.rs:893-907`, usado en `1588` y desde `capture_modes.rs:284`), pero
  **no** contrasta ambos orígenes. Si en algún escenario (DPI mixto, cambio de
  escala, awareness inesperada) discrepan, el `origin`/tamaño del snapshot y el
  enmascarado de huecos (`capture.rs:960-966`) quedan mal sin error.

Recomendación robusta y barata: derivar el rectángulo virtual de la **unión de
`monitor_rects()`** (ya calculada) y usar `GetSystemMetrics` solo como
comprobación cruzada que falle cerrado si no coinciden; o `GetSystemMetricsForDPI`
con el DPI del hilo. Confirmar en hardware mixto antes de dar por bueno el
comportamiento actual (efecto no verificado aquí).

### D-04 - Ninguna verificación por monitor (Media, Confirmado)

- Búsqueda en todo `src/`: no aparece `GetDpiForMonitor`, ni `GetDpiForWindow`, ni
  `GetDpiForSystem`, ni `GetSystemMetricsForDPI`; el único chequeo DPI es el
  contexto global del hilo (`capture.rs:673-681`).
- Es coherente con un diseño «1 píxel = 1 píxel» que no necesita DPI para capturar,
  pero implica que el soporte de DPI mixto depende **por completo** de que PMv2
  esté activo y de que la geometría sea física; no hay ninguna comprobación por
  monitor ni de que el overlay que abarca varios monitores se comporte bien en el
  seam (eso lo cubre PMv2, no el código).
- Si más adelante se quiere escalar la etiqueta o el borde (D-05), harán falta
  `GetDpiForWindow(overlay)` / `GetDpiForMonitor`; conviene dejarlo previsto en el
  mismo punto donde vive `ensure_per_monitor_v2`.

### D-05 - Métricas de la etiqueta fijas en px físicos (Baja-Media, Confirmado)

- `capture.rs:1670-1671`: `CreateFontW(-16, ...)` (altura de carácter física).
  `capture.rs:1256-1258`: `pad = 4`, mínimos `32x18`. `capture.rs:259-266`:
  `LABEL_BAND_ABOVE/BELOW = 48` para las bandas de repintado.
- A 150 % la etiqueta mide 16 px físicos (~10.7 px lógicos); a 200 % (~8 px
  lógicos): legible pero muy pequeña; el borde (`FrameRect`, 1 px) es casi
  invisible en 4K. El comentario de `259-260` reconoce que «no está escalada por
  DPI»: es una decisión consciente, pero adversa en la experiencia.
- Trampa si se corrige: `LABEL_BAND_* = 48` está calculado para una fuente de 32 px
  o menos; si se escala la fuente (p. ej. 32-40 px a 200-250 %), `label_h_total`
  puede superar 48 y las bandas de invalidación dejarían restos de etiqueta. Hay
  que derivar las bandas del tamaño real elegido, no de una constante.
- Importante: el escalado debe afectar **solo al feedback** (texto/borde/bandas);
  los píxeles devueltos en `Region` no se tocan. La captura sigue siendo 1:1.

### D-06 - Divergencia entre documentación y comportamiento (Baja, Confirmado)

- `capture_modes.rs:70-73` afirma que `capture` «best-effort requests
  `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`, exactly as region capture does, but
  cannot retrofit». Tras el cambio en `capture.rs:1586`, región **no** es
  best-effort: aborta. La doc de `capture_modes` induce a pensar que los modos
  también fallarán, y no lo hacen.
- `capture.rs:87-92` dice «Caller activates ... at process start ... We verify PMv2
  ... and return `Err` when the process is DPI-aware in any other mode»: correcto
  para `select_region`, no para los modos.
- `capture.rs:673` comprueba el contexto **del hilo**
  (`GetThreadDpiAwarenessContext`), pero el mensaje (`696`) y el docstring (`662`,
  `665`) hablan del **proceso**. Es la comprobación correcta (la virtualización es
  por hilo), pero el texto debería decir «hilo» para no confundir al siguiente
  revisor. Además, rechaza PMv1 aunque PMv1 también da coordenadas físicas: es
  estricto de más; si se mantiene, que sea deliberado y documentado.

### D-07 - Semántica del intento y del re-chequeo (Baja, Hipotético)

- `SetProcessDpiAwarenessContext` fija el **default del proceso para todos los
  hilos**; los hilos pueden desviarse con `SetThreadDpiAwarenessContext`. No está
  documentado que el hilo llamante actualice su contexto materializado tras un
  cambio de default; por eso el re-chequeo (`687-694`) puede seguir viendo el
  valor antiguo aunque el proceso ya sea PMv2 (falso `Err`) o, al revés, un
  override de hilo de winit/Rune en el hilo de UI no se hereda en el hilo de
  captura (nuevo), de modo que lo verificado es el default del proceso. Requiere
  prueba en runtime.
- No se consulta `GetLastError` tras el intento: se pierde el motivo
  (`ERROR_ACCESS_DENIED` vs `ERROR_INVALID_PARAMETER`), lo que hace indiagnosticable
  un fallo de arranque. Recomendación: log estructurado (sin telemetría) o
  `#[cfg(debug_assertions)]`.

### D-08 - Cobertura de pruebas insuficiente para DPI (Baja, Confirmado)

- `capture_modes.rs:1455-1470` y `1823-1829` solo comprueban que la aritmética no
  reescala (`-3840,-240,0,1920` -> 3840x2160). No tocan Win32 ni el awareness.
- No hay test (ni puede haberlo puro) del retorno de `ensure_per_monitor_v2` ni de
  que los 5 modos sean coherentes ante un contexto no PMv2.
- Propuesta para R-01/hub (requiere editar `capture.rs`, que no es mío): test
  `#[ignore]` que en un hilo llame
  `SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_UNAWARE)` y afirme que los 5
  modos devuelven `Err` (fallo cerrado). Es la única forma de fijar D-01.

### D-09 - `WM_DPICHANGED` cancela la selección en curso (Baja, Hipotético)

- `capture.rs:1546-1551` y `capture_modes.rs:1111-1115` cancelan. Es la política
  correcta (el bitmap congelado y los px físicos quedan obsoletos) y está
  documentada (`capture.rs:13-20`).
- Efecto UX: cambiar la escala de pantalla (o mover el overlay si el usuario
  pudiera) a mitad de selección descarta el trabajo sin confirmación. Aceptable,
  pero merece mención en `docs/pruebas.md`.
- Hipotético: no hay evidencia de que Windows entregue `WM_DPICHANGED` espurio al
  crear/mostrar el popup que abarca monitores con DPI distinto; si ocurriera, el
  overlay se cerraría nada más abrir (síntoma parecido a un flicker). Verificar en
  hardware mixto antes de descartarlo. La cancelación está protegida por `done`,
  así que una selección ya confirmada no se pierde (`capture.rs:2403-2437`).

## 4. Lo que está bien (para no re-tocar)

- Todo el pipeline usa `i32` físicos con signo, sin `i16`, sin DIPs y sin
  reescalado; orígenes negativos y huecos preservados (`capture.rs:146-169`,
  `1583-1615`; `capture_modes.rs:170-255`).
- Comparación de contextos DPI correcta (`AreDpiAwarenessContextsEqual`, no `==`) y
  comprobación de punteros nulos (`capture.rs:669-677`, `687-694`).
- `BitBlt` con origen negativo y retorno comprobado (`capture.rs:937-953`).
- Cancelación idempotente ante cambio de pantalla/DPI (`capture.rs:1539-1551`,
  test 2403-2437).

## 5. Referencias

Documentación oficial (consultada en esta revisión):

- `GetSystemMetrics`: «This API is not DPI aware, and should not be used if the
  calling thread is per-monitor DPI aware ... see GetSystemMetricsForDPI»;
  «System metrics can vary from display to display».
  https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getsystemmetrics
- `SetProcessDpiAwarenessContext`: `ERROR_ACCESS_DENIED` si el awareness ya está
  fijado; «any future calls ... will fail»; fija el default de todos los hilos; los
  hilos pueden desviarse con `SetThreadDpiAwarenessContext`; MS recomienda
  manifiesto en lugar de API.
  https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setprocessdpiawarenesscontext
- Contexto de referencia ya citado por el proyecto (`docs/investigacion.md:31`):
  https://learn.microsoft.com/en-us/windows/win32/hidpi/high-dpi-desktop-application-development-on-windows

Proyecto:

- `docs/fase-1.md:5` (PNG sin reescalado, px físicos), `docs/fase-1.md:19`
  (`platform` = borde Win32 para DPI).
- `docs/pruebas.md:62` (prueba manual 100 %/150 %/200 %, coordenadas negativas,
  huecos): es el escenario que materializaría D-01/D-03/D-09.
- `docs/investigacion.md:31` (métricas del escritorio virtual, `BitBlt`).
- `docs/swarm-status.md:23` (propiedad de `capture.rs`/`capture_modes.rs`),
  `docs/swarm-status.md:3` (protocolo de informes del enjambre).

## 6. Límites de este informe

- Sin compilación ni ejecución: D-01/D-02/D-06/D-08 son estáticos y sólidos; el
  warning `unused_must_use` de D-01 se deduce de la semántica de `Result`, no se
  observó en un build.
- Sin hardware con DPI mixto: los efectos de D-01 (imagen reducida/borrosa), D-03
  (discrepancia de métricas) y D-09 (mensaje espurio) son hipótesis razonadas, no
  reproducciones.
- No se revisaron otros ángulos (flicker F1-01, memoria, teardown, portapapeles)
  ni `platform.rs`/`ui.rs` como objetos de revisión; se citan solo como contexto de
  la cadena DPI.
- Los archivos siguen cambiando: revalidar líneas antes de aplicar fixes.

## 7. Preguntas / bloqueos para el coordinador

1. ¿El `?` de `capture.rs:1586` es el fix definitivo de R-01? Si sí, falta el mismo
   cambio en los 4 modos (`capture_modes.rs:144/152/156/160`) o una decisión
   explícita de que esos modos degradan en vez de fallar.
2. Política ante awareness distinta de PMv2: ¿fallar cerrado en los 5 modos
   (recomendado) o continuar con aviso? Si se elige continuar, hace falta una
   conversión lógico->físico por monitor que hoy no existe.
3. ¿Quién añade el manifiesto PMv2 (`build.rs`/enlazador) y comprueba el retorno de
   `platform.rs:30`? Son archivos del hub/R-03; dejo el handoff, no los toco.
4. ¿La etiqueta `WxH` debe escalar con el DPI del monitor del overlay (T-11/DPI)?
   Si sí, hay que escalar también `LABEL_BAND_*`, no solo la fuente.
5. Solicitar prueba en hardware mixto (100 % + 150/200 %, monitor a la izquierda y
   arriba) según `docs/pruebas.md:62`, con verificación de tamaño del PNG y nitidez
   en cada monitor, antes de cerrar D-01/D-03/D-09.