# RT-region-08 - Huecos de monitor en `src/capture.rs` (solo lectura)

## Estado

Revisión estática completada. **No se editó ningún archivo de código** y **no se ejecutó `cargo`/`rustc`/binarios**: todos los hallazgos proceden de lectura de código, de la documentación del propio módulo y de documentación oficial de Microsoft. Este informe es el único artefacto nuevo.

## Alcance (ángulo pedido por el coordinador)

1. `EnumDisplayMonitors` / `collect_monitor` / `monitor_rects`.
2. Coste `O(w·h·m)` de `mask_monitor_holes`.
3. `virtual_screen_has_holes`.
4. Origen negativo.
5. Rectángulos fuera de monitores.
6. `BitBlt` desde DC de pantalla con rect fuera del escritorio.

Archivo revisado íntegro: `src/capture.rs` (2344 líneas). Contexto leído: `docs/swarm-status.md`, `docs/plan.md`, `docs/pruebas.md`, `docs/investigacion.md`, `src/capture_modes.rs`, `src/platform.rs`, `src/main.rs`, `Cargo.toml`, `docs/swarm/reports/F-01.md`.

## Resumen

| ID | Severidad | Estado | Hallazgo | Ubicación |
|---|---|---|---|---|
| H-01 | Media | Confirmado | El resultado de `ensure_per_monitor_v2()` se descarta; el contrato "Err si el proceso no es PMv2" no se aplica | `src/capture.rs:1553` |
| H-02 | Media | Confirmado (falta de cruce) / Hipotético (discrepancia) | Geometría del snapshot (`GetSystemMetrics`) y cobertura de monitores (`EnumDisplayMonitors`) no se contrastan; `GetSystemMetrics` está documentado como no apto para hilos PMv2 | `src/capture.rs:1555-1580` |
| H-03 | Media | Confirmado (complejidad) / Hipotético (latencia) | `mask_monitor_holes` es `O(w·h·m)` por píxel y corre antes de crear/mostrar el overlay; además hay doble pasada (`has_holes` + `mask`) | `src/capture.rs:408-442`, `959-966` |
| H-04 | Baja | Confirmado (código) / Hipotético (ocurrencia) | Una enumeración parcial de monitores se usa como si fuera completa; contradice `:22` y `:892` | `src/capture.rs:893-906` |
| H-05 | Baja | Hipotético | `BitBlt` solo recorta en el DC destino: el éxito no garantiza píxeles válidos fuera del escritorio; el negro de huecos depende por completo de la máscara | `src/capture.rs:936-966` |
| H-06 | Baja | Confirmado (carrera posible) / impacto hipotético | Métricas y enumeración se leen antes del `BitBlt` sin revalidar; `WM_DISPLAYCHANGE` solo llega cuando ya existe ventana | `src/capture.rs:1514-1518`, `1555-1580` |
| H-07 | Baja | Confirmado | `mask_monitor_holes` devuelve sin señal si el buffer es corto o hay overflow (fallo silencioso) | `src/capture.rs:415-425` |
| H-08 | Baja | Confirmado | Cobertura de pruebas incompleta en el ángulo de huecos (lista abajo) | `src/capture.rs:2203-2299` |
| H-09 | Informativo | Hipotético | `EnumDisplayMonitors` incluye pseudo-monitores de drivers de espejo; solo se filtran rects vacíos | `src/capture.rs:884-886` |
| H-10 | Informativo | Hipotético | Tamaño/posición del overlay derivados del escritorio virtual; escritorios extremos podrían chocar con límites de ventana de Win32 | `src/capture.rs:1683-1698` |
| H-11 | Informativo | Confirmado | Código muerto `width_i64` | `src/capture.rs:426-427` |
| H-12 | Informativo | Confirmado | El test "no i16" usa coordenadas fuera de los límites documentados del escritorio virtual; el comentario del módulo invita a mala lectura | `src/capture.rs:56-58`, `2024-2030` |

**Conclusión global:** el diseño del ángulo es correcto (rects de monitor half-open, aritmética en `i64`, máscara aplicada al DIB *original* antes de atenuar, `crop` desde el mismo DIB). No he encontrado ninguna ruta de memoria insegura ni desbordamiento en este ángulo. Los riesgos reales son: (a) el contrato DPI no se cumple, (b) no se valida la coherencia entre las dos fuentes de geometría, (c) coste de la máscara en el camino crítico de apertura, y (d) garantías documentadas ("negro") que descansan en supuestos no verificados sobre la enumeración y sobre `BitBlt`.

---

## H-01 - Se descarta el `Err` de `ensure_per_monitor_v2()` (Media, confirmado)

**Ubicación:** `src/capture.rs:1553` (`select_region_impl`).

```rust
1552: fn select_region_impl() -> Result<Option<Region>, String> {
1553:     ensure_per_monitor_v2();
1554:
1555:     let monitors = monitor_rects();
```

**Evidencia:** `ensure_per_monitor_v2()` devuelve `Result<(), String>` (`:668`) y su doc declara que devuelve `Err` cuando el proceso es DPI-aware en cualquier modo distinto de PMv2 (`:88-92`). El valor se descarta; `Result` es `#[must_use]`, así que esto además genera un aviso `unused_must_use` (el proyecto no tiene `deny(warnings)` global: `src/main.rs:2` solo niega `unsafe_code`). El mismo patrón aparece en `src/capture_modes.rs:144,152,156,160` (fuera de mi alcance, citado como contexto).

**Impacto:** si el proceso no está en PMv2, todo este módulo mezcla unidades lógicas y físicas: `EnumDisplayMonitors` y `SM_*VIRTUALSCREEN` devolverían la geometría en el espacio del contexto de conciencia vigente, y el `BitBlt` del DC de pantalla no daría píxeles físicos. Efecto observable: overlay desplazado/escalado, recorte con resolución distinta de la real y máscara de huecos desalineada (se cruza con H-02). La comprobación existe precisamente para impedir eso.

**Mitigación:** `ensure_per_monitor_v2()?;` (o, si se quiere degradar, registrar el motivo y devolver `Err` como dice el contrato).

**Límite:** el arranque ya pide PMv2 en `platform::initialize` (`src/platform.rs:28-30`), así que en el flujo normal la comprobación pasaría; el defecto es que la red de seguridad no dispara nunca (fallo del manifiesto/orden de arranque/DLL inyectada, o arranque sin pasar por `platform::initialize`). No verificado en ejecución.

---

## H-02 - Dos fuentes de geometría sin contraste (Media, confirmado en código; discrepancia hipotética)

**Ubicación:** `src/capture.rs:1555` (`monitor_rects()`) y `src/capture.rs:1561-1568` (`GetSystemMetrics`), consumidas en `:1580`.

```rust
1555:     let monitors = monitor_rects();
...
1561:     let (vx, vy, vw, vh) = unsafe {
1562:         (
1563:             GetSystemMetrics(SM_XVIRTUALSCREEN),
...
1568:     };
...
1580:     let original_dib = capture_virtual_desktop(origin, width, height, &monitors)?;
```

**Evidencia documental:** la página oficial de `GetSystemMetrics` termina con: "This API is not DPI aware, and should not be used if the calling thread is per-monitor DPI aware. For the DPI-aware version of this API, see GetSystemMetricsForDPI". El módulo lo usa en un hilo que exige PMv2. Las dos fuentes describen el mismo objeto (el escritorio virtual es el rectángulo envolvente de todos los monitores), pero el código no comprueba que coincidan: `origin/size` salen de `GetSystemMetrics` y la cobertura para la máscara sale de `EnumDisplayMonitors`.

**Impacto si discrepan** (p. ej. por el escenario de H-01, por virtualización de DPI o por un cambio de configuración entre las dos llamadas): la máscara se aplica en coordenadas de monitor que no corresponden al rectángulo capturado. Consecuencias: franjas negras sobre contenido real (peor que no enmascarar) o zona de hueco sin enmascarar (píxeles indefinidos dentro del PNG). El preview y el PNG seguirían siendo coherentes entre sí (misma máscara y mismo DIB), pero incorrectos respecto al escritorio.

**Mitigación sugerida (para R-01/hub, no aplicada):** derivar `origin`/`width`/`height` de la unión de `monitors` (min `left`/`top`, max `right`/`bottom`) cuando la enumeración no esté vacía, y usar `GetSystemMetrics` solo como respaldo; o contrastar ambas y devolver `Err`/cancelar si no coinciden. Alternativa: `GetSystemMetricsForDpi` con el DPI del primario, aunque para `SM_*VIRTUALSCREEN` la unión de rects es más directa y autoconsistente.

**Límite:** no he podido medir qué devuelve `GetSystemMetrics(SM_*VIRTUALSCREEN)` bajo PMv2 en este equipo ni en una configuración mixta 100 %/200 %; la discrepancia es plausible pero **no reproducida**. La recomendación es de robustez, no una corrección de un fallo demostrado.
---

## H-03 - `mask_monitor_holes` `O(w·h·m)` en el camino crítico de apertura (Media, complejidad confirmada; impacto hipotético)

**Ubicación:** `src/capture.rs:408-442` (bucle por píxel y por monitor) y `src/capture.rs:959-966` (invocación antes de `run_overlay`).

```rust
428:     for y in 0..height as i64 {
429:         let sy = i64::from(origin.y) + y;
430:         for x in 0..width as i64 {
431:             let sx = i64::from(origin.x) + x;
432:             if monitors.iter().any(|m| rect_contains_i64(*m, sx, sy)) {
433:                 continue;
434:             }
```

**Evidencia:** coste por píxel x número de monitores, con `i64::from` por comparación (`:336-341`). Para un escritorio virtual 7680x4320 (33,2 Mpx) y `m = 2..3` son ~66-100 M evaluaciones de `rect_contains_i64`; en `debug` el coste se multiplica. Se ejecuta **antes** de crear la ventana y mostrar el primer frame (`:1580` -> `run_overlay`), es decir, dentro del intervalo que `docs/plan.md:14` identifica como causa del "dead air" del defecto F-01 ("...+ (si hay huecos) `mask_monitor_holes` + creación de ventana"). Además hay doble recorrido: `virtual_screen_has_holes` (`:348-400`) ya recorre filas y fusiona intervalos, y luego `mask_monitor_holes` vuelve a recorrer píxel a píxel sin reutilizar esa información.

**Impacto:** latencia perceptible en aperturas con huecos (justo el caso de la prueba de `docs/pruebas.md:62`: disposición con huecos). No es un fallo funcional; es un coste evitable en la ruta que el usuario percibe como "parpadeo/retraso".

**Mitigación sugerida:** unificar detección y pintado en una sola pasada por filas: calcular los intervalos cubiertos por fila (como hace `has_holes`) y rellenar a negro solo los complementos con `fill` de 4 bytes repetidos (o `write_bytes`/`chunks_exact_mut`), sin consultar monitores por píxel. Complejidad resultante ~`O(h·m log m + píxeles de hueco)`. Alternativa mínima: si `has_holes` devuelve `false`, no llamar a la máscara (ya se hace) y, si devuelve `true`, reutilizar sus intervalos.

**Límite:** **no medido**. No ejecuté el binario ni benchmarks; el orden de magnitud es estimación a partir del bucle. La latencia real depende de `m`, del tamaño del escritorio y del perfil (`dev`/`release`).

---

## H-04 - Enumeración parcial usada como completa (Baja, confirmado en código)

**Ubicación:** `src/capture.rs:893-906`.

```rust
899:     let ok =
900:         unsafe { EnumDisplayMonitors(null_mut(), null(), Some(collect_monitor), data as LPARAM) };
901:     if ok == 0 {
902:         // Requirement: holes black *if possible*; enumeration failure just
903:         // leaves `out` (possibly partial); we return what we got.
904:     }
905:     out
```

**Evidencia:** el propio comentario admite "possibly partial". La documentación del módulo dice lo contrario: "Failed monitor enumeration only means holes unknown" (`:22`) y el doc de la función dice "Empty on failure" (`:892`). Con una lista parcial, `virtual_screen_has_holes`/`mask_monitor_holes` consideran huecos los monitores que faltan y **pintan de negro contenido real**. Es el modo de fallo peor: silencioso y con apariencia de correcto.

**Mitigación sugerida:** si `ok == 0`, vaciar `out` antes de devolverlo (tratar como desconocido) o condicionar a `out.len() >= SM_CMONITORS` (los pseudo-monitores de espejo pueden hacer que el conteo sea mayor, nunca menor; sirve como cota inferior de integridad). Actualizar `:892` en consecuencia.

**Límite:** que `EnumDisplayMonitors` falle *a mitad* dejando rects ya entregados es poco probable (el callback siempre devuelve 1 y los parámetros son válidos), por lo que la severidad es baja; el defecto confirmado es que el código no distingue "vacío por fallo" de "parcial".

---

## H-05 - `BitBlt` desde DC de pantalla: éxito != píxeles válidos (Baja, hipotético)

**Ubicación:** `src/capture.rs:936-966`; contrato en `:49-52` ("Black = known uncovered holes or BitBlt black").

**Evidencia documental:** MSDN, `BitBlt`: "**BitBlt** only does clipping on the destination DC". No hay contrato de que un rect origen fuera de la superficie del escritorio haga fallar la llamada ni de que el contenido sea negro: la función puede devolver distinto de cero y dejar píxeles indefinidos. El código solo trata como error `ok == 0` (`:950-952`). Para el área de huecos, la única defensa es la máscara, y esta no se aplica cuando `monitors` está vacío (`:415-417`, `:959`), lo que es coherente con "holes unknown" pero deja el contenido a merced del driver/GPU.

**Impacto:** en el caso de enumeración vacía (o en regiones fuera de la superficie real pese a una enumeración no vacía), el PNG puede contener color/basura en lugar de negro en huecos, incumpliendo la expectativa del usuario ("huecos negros") sin que nadie lo detecte. En el caso normal (lista de monitores correcta) no hay impacto.

**Mitigación sugerida:** mantener el contrato actual pero documentar explícitamente que el negro solo está garantizado con enumeración completa (ya se insinúa, pero `:49-52` puede leerse como garantía universal); opcionalmente, si `SM_CMONITORS > 0` y `monitors.is_empty()`, devolver `Err`/cancelar en lugar de entregar una captura con huecos de contenido indefinido.

**Límite:** **no verificado empíricamente**. Requiere una prueba en sesión interactiva con una disposición con huecos y, p. ej., sustituyendo temporalmente la enumeración por una lista vacía, inspeccionando los píxeles del hueco (¿negros estables? ¿contenido del escritorio?). No lo ejecuté.
---

## H-06 - Carrera entre métricas/enumeración y `BitBlt` (Baja, confirmado estructuralmente)

**Ubicación:** `src/capture.rs:1555-1580`; cancelación por cambio de pantalla en `:1514-1518`.

**Evidencia:** `monitor_rects()` y `GetSystemMetrics` se leen antes del `BitBlt` (`:936`), sin revalidación posterior. `WM_DISPLAYCHANGE`/`WM_DPICHANGED` solo pueden cancelar cuando ya existe la ventana del overlay, es decir, **después** de tomada la foto. Un hotplug/DPICHANGE entre ambas lecturas produce un snapshot con tamaño obsoleto y un rect origen que ya puede no existir; como `BitBlt` no falla por ello (H-05), no se detecta.

**Impacto:** snapshot de una geometría que ya no existe (contenido negro o de otro monitor repetido en el borde) y PNG correspondiente; la UI ya se cancela al recibir el mensaje, pero la captura ya está hecha. Ventana de carrera muy estrecha (milisegundos).

**Mitigación sugerida:** re-consultar `SM_*VIRTUALSCREEN` inmediatamente después del `BitBlt` y comparar con `(vx,vy,vw,vh)`; si cambió, cancelar (`Ok(None)`) en lugar de devolver la foto. Coste despreciable.

**Límite:** no reproducible sin hotplug real durante la llamada; no medido.

---

## H-07 - Fallo silencioso en `mask_monitor_holes` (Baja, confirmado)

**Ubicación:** `src/capture.rs:415-425`.

```rust
420:     let Some(needed_len) = w.checked_mul(h).and_then(|n| n.checked_mul(4)) else {
421:         return;
422:     };
423:     if pixels.len() < needed_len {
424:         return;
425:     }
```

**Evidencia:** overflow o buffer corto -> `return` sin resultado ni log; el contrato de la función ("huecos negros") se incumple en silencio. Hoy es inalcanzable desde `capture_virtual_desktop` (la slice se construye exactamente con `needed`, `:964`) y desde `capture_modes` (el `Dib` tiene ese tamaño), así que es defensa en profundidad; pero al ser `pub(crate)` y no devolver `Result`, una futura llamada con otra fuente fallaría muda.

**Mitigación sugerida:** devolver `bool`/`Result` y propagar, o al menos `debug_assert!`.

**Límite:** sin impacto actual demostrable.

---

## H-08 - Cobertura de pruebas del ángulo (Baja, confirmado)

**Ubicación:** tests en `src/capture.rs:2203-2299` (huecos/máscara); `:2015-2021` (hueco seleccionable); `:2024-2030` (i16).

Existen pruebas sólidas de: cobertura completa con dos monitores y con solape; sin monitores; hueco horizontal y vertical; hueco de una sola fila; origen negativo con cobertura completa; máscara de hueco horizontal y vertical; no-op sin monitores. **Faltan** (sin proponer cambios de código, solo cobertura):

1. `mask_monitor_holes` con monitores solapados (el solape solo se prueba en `has_holes`).
2. `mask_monitor_holes` con buffer de longitud incorrecta (comportamiento silencioso de H-07, hoy no fijado por test).
3. `virtual_screen_has_holes` con origen negativo y cobertura **parcial** por la izquierda (solo hay cobertura completa en `:2240-2244`).
4. `has_holes`/`mask` con un monitor totalmente fuera del rectángulo (hay un monitor fuera en `:2241`, pero dentro del mismo test de cobertura; conviene un caso aislado con hueco real).
5. `has_holes` con `width`/`height` enormes y `monitors` vacíos (solo se prueba 8x8).
6. Un caso "enumeración parcial" no es testeable por ser Win32; sí lo sería extraer la decisión (`ok`, longitud, `SM_CMONITORS`) a una función pura.

**Límite:** no ejecuté `cargo test`; el inventario es por lectura.

---

## H-09 - Pseudo-monitores de espejo cuentan como cobertura (Informativo, hipotético)

**Ubicación:** `src/capture.rs:870-890`.

**Evidencia documental:** `EnumDisplayMonitors` "enumerates display monitors (including invisible pseudo-monitors associated with the mirroring drivers)"; `SM_CMONITORS` cuenta solo monitores visibles. `collect_monitor` solo descarta rects vacíos (`:885`). Un pseudo-monitor con rect no vacío y no idéntico a un monitor real se trataría como cobertura y podría impedir enmascarar una zona que no se está mostrando. En la práctica los pseudo-monitores de espejo replican el rect del monitor real (solape benigno).

**Impacto:** bajo y no verificado. **Mitigación:** no hay flag público fiable en el callback para distinguirlos; documentar el supuesto. **Límite:** no probado en hardware con driver de espejo.

---

## H-10 - Tamaño/posición del overlay en escritorios extremos (Informativo, hipotético)

**Ubicación:** `src/capture.rs:1683-1698` (`CreateWindowExW(..., origin.x, origin.y, width_i32, height_i32, ...)`).

**Evidencia:** los límites del escritorio virtual son, según MSDN ("The Virtual Screen"), valores con signo de 16 bits (`SHORT_MIN <= left/right/top/bottom <= SHORT_MAX`), lo que acota el tamaño del overlay a ~65535 px en el peor caso teórico. `check_snapshot_size` (`:1539-1550`) permite, por ejemplo, 65535x512, y no hay comprobación de que el tamaño/posición estén dentro de los límites prácticos de ventana de Win32 (no documentados con precisión; evidencia anecdótica de recorte en ~32767). Si `CreateWindowExW` recortara en silencio, el área cliente sería menor que el snapshot: la selección podría extenderse fuera del cliente (el `capture` de ratón entrega coordenadas fuera) y el `crop` devolvería píxeles del snapshot no visibles en el overlay. Sin corrupción de memoria (todo se recorta contra `width/height` del snapshot).

**Impacto:** cosmético/incoherencia visual en disposiciones patológicas; hoy casi inalcanzable. **Mitigación:** si `GetClientRect` no coincide con el snapshot, cancelar. **Límite:** no medido; el límite real de tamaño de ventana no está documentado oficialmente.

---

## H-11 - Código muerto (Informativo, confirmado)

**Ubicación:** `src/capture.rs:426-427`.

```rust
426:     let width_i64 = i64::from(width);
427:     let _ = width_i64;
```

Resto de una versión anterior del bucle. Sin efecto; ruido de revisión. **Límite:** ninguno.

---

## H-12 - Test y comentario "no i16" frente a los límites documentados (Informativo, confirmado)

**Ubicación:** `src/capture.rs:56-58` (doc) y `:2024-2030` (test).

El test usa `origin = (-40000, -30000)` y coordenadas de pantalla de -39900, es decir, fuera del rango que Windows documenta para el escritorio virtual (16 bits con signo, MSDN "The Virtual Screen"). Como prueba de propiedad de una función pura es válida (aritmética saturante), pero no representa un caso alcanzable: Windows no entrega coordenadas de monitor de +/-40000. El comentario del módulo ("No `i16`, `GET_X/LPARAM`; `GetCursorPos` `i32`") es correcto respecto al uso de APIs de 32 bits, pero puede leerse como que Windows produce esos valores. Recomendación: aclarar en el doc que el límite práctico lo impone Windows (i16) y que el test es una propiedad defensiva. **Sin impacto funcional.**

---

## Sin hallazgos en el ángulo (verificado por lectura)

- **Origen negativo:** `PointI`/`RectI` son `i32`; la traducción a cliente usa `sub_sat` (`:306-333`) y `clamp_rect` normaliza antes de recortar; `anchor/current` se inicializan en `origin` (`:1675-1676`); `CreateWindowExW` recibe `origin` sin conversión a sin signo. Los tests cubren origen negativo, arrastre inverso y cruce de monitores (`:1943-2013`). No hay casts a `u32` de coordenadas de pantalla.
- **Aritmética de la máscara:** `rect_contains_i64` y los límites `x0/x1/y0/y1` se calculan en `i64` (`:336-400`), sin desbordamiento para los rangos reales.
- **Semántica half-open:** consistente entre `has_holes` (`:364-398`) y `mask` (`:428-441`); `right`/`bottom` exclusivos en ambos.
- **Stride del DIB:** 32 bpp top-down implica `stride = width*4` exacto; la indexación `((y*w)+x)*4` coincide con `CreateDIBSection` (`:803-805`) y con el `BitBlt` (`:936-948`). No hay desalineación.
- **Coherencia preview/PNG:** la máscara se aplica al DIB `original` antes de generar el `dimmed` (`:1580`, `:1596-1621`) y el recorte final sale del mismo `original` (`:1836`); un hueco es negro en ambos.
- **Rect fuera de monitores:** los spans se recortan a `[x0,x1)` (`:372-376`) y los monitores irrelevantes se ignoran; probado en `:2240-2244`.
- **Dimensiones:** `check_snapshot_size` acota a 128 MiB y devuelve `Err` en vez de truncar (`:1539-1550`, `:1570-1577`).

## Pruebas propuestas (para la sesión interactiva; no ejecutadas)

1. **Coste de la máscara:** disposición con hueco real (p. ej. monitor más bajo) a 4K; instrumentar `QueryPerformanceCounter` alrededor de `monitor_rects` -> `has_holes` -> `mask` -> `CreateWindowExW` -> primer `WM_PAINT`; comparar `dev` vs `release`. Encaja con el plan de medición de F-01 (`docs/plan.md:20`).
2. **Negro en huecos:** capturar en modo Escritorio con hueco visible; comprobar que el PNG tiene negro opaco exacto en el hueco y que no depende del contenido (fondo distinto, ventana maximizada, HDR off).
3. **Enumeración vacía:** instrumentación temporal que ignore la lista de monitores; observar los píxeles del hueco (valida/refuta H-05).
4. **DPI:** PMv2 con monitores 100 % + 150 % y origen negativo a la izquierda; verificar que el PNG mide píxeles físicos y que el borde derecho no muestra franja negra (valida H-01/H-02).
5. **Hotplug durante apertura:** desenchufar/conmutar monitor justo al invocar la selección; comprobar que no se entrega una foto de geometría obsoleta (H-06).

## Bloqueos y dudas para el coordinador

- **Sin bloqueos** para este informe: toda la evidencia es estática y está referenciada. No ejecuté nada que altere el entorno (ni `cargo`, ni binarios, ni cambios de configuración de pantalla).
- **Duda 1:** H-02/H-09/H-10 quedan como hipótesis que exigirían hardware o instrumentación; si el hub prefiere, pueden degradarse a notas de documentación en lugar de tareas de corrección.
- **Duda 2:** H-03 y H-06 son candidatos naturales para el seguimiento de F-01; no los presento como causa demostrada del parpadeo, solo como coste/ventana en la ruta de apertura.
- **Propiedad:** `capture.rs` está en revisión por R-01. No propongo parches aplicados; las mitigaciones son sugerencias para que R-01/hub decidan. No toqué `docs/swarm-status.md` ni archivos de otros workers.

## Referencias

- Código: `src/capture.rs` (líneas citadas en cada hallazgo); `src/capture_modes.rs:144,152,156,160,284-285`; `src/platform.rs:28-30`; `src/main.rs:2,10`.
- Contrato interno: `src/capture.rs:1-104` (especialmente `:20-22`, `:46-60`, `:85-104`), `:892` (doc de `monitor_rects`).
- `docs/plan.md:11-20` (F-01, "dead air" y plan de medición); `docs/pruebas.md:54,62` (casos de monitores/huecos); `docs/investigacion.md:10,31`.
- Microsoft Learn, `EnumDisplayMonitors`: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-enumdisplaymonitors (hdc NULL implica rects en coordenadas de pantalla virtual; incluye pseudo-monitores de espejo).
- Microsoft Learn, `MONITORENUMPROC`: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nc-winuser-monitorenumproc (rect = rectángulo del monitor en coordenadas de pantalla virtual cuando `hdcMonitor` es NULL).
- Microsoft Learn, `GetSystemMetrics`: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getsystemmetrics ("no DPI aware... no debe usarse si el hilo es per-monitor DPI aware"; `SM_*VIRTUALSCREEN`; `SM_CMONITORS` no cuenta pseudo-monitores).
- Microsoft Learn, `BitBlt`: https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-bitblt ("BitBlt only does clipping on the destination DC"; `SRCCOPY`; `CAPTUREBLT` para ventanas en capas).
- Microsoft Learn, "Multiple Monitor Applications on Different Systems": https://learn.microsoft.com/en-us/windows/win32/gdi/multiple-monitor-applications-on-different-systems ("BitBlt works well for multiple monitor systems").
- Microsoft Learn, "The Virtual Screen": https://learn.microsoft.com/en-us/windows/win32/gdi/the-virtual-screen (límites del escritorio virtual en 16 bits con signo).
- `docs/swarm/reports/F-01.md` (informe leído como contexto del proyecto; no se usa como evidencia técnica de este ángulo).