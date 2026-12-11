# RT-region-16 - Rendimiento del motor de región y del selector de ventana

- **Tarea:** RT-region-16 (subagente de R-01; ángulo exclusivo: rendimiento).
- **Archivos:** `src/capture.rs`, `src/capture_modes.rs`.
- **Modo:** solo lectura estática. No se compiló, no se ejecutó `cargo` ni el binario, no se modificó ninguna fuente. Este informe es el único artefacto escrito.
- **Ventana de revisión:** 2026-12-07 23:39 -> 23:53 (hora local).
- **Alcance:** `darken_dib_bits`, `InvalidateRect(NULL)`/BitBlt por `WM_MOUSEMOVE`, `mask_monitor_holes` O(w·h·m), `EnumWindows` por movimiento, ausencia de LUT/debounce/caché.

## Instantáneas y advertencia de concurrencia

Ambos archivos **cambiaron durante la revisión** (otros procesos del enjambre escriben). Todo se ancla a la instantánea B.

| Instantánea | `capture.rs` | `capture_modes.rs` |
|---|---|---|
| A (<=23:41) | 2 344 líneas; `WM_MOUSEMOVE` llamaba `invalidate()` (`InvalidateRect(NULL)`, l. 1439) | 1 635 líneas |
| B (23:53:41) | 2 482 líneas; mtime 23:47:12 | 1 830 líneas; mtime 23:51:10 |

sha256 de B, `capture.rs`:
`B89BE1000C7466D61B837EB9EE930C766425DDB49F24FC665369F6FC1882BD39`

sha256 de B, `capture_modes.rs`:
`7E350899042B12D5CF88A4AB951E48ED9D44D458C70CA98BB5BCB425951F842B`

En A, `invalidate_move` existía (l. 1119) pero era **código muerto**; en B ya se llama desde `WM_MOUSEMOVE` (l. 1454). Por tanto, «`InvalidateRect(NULL)` por movimiento» **es histórico en esta instantánea**, no actual. Todas las líneas citadas son de B y pueden desplazarse si siguen las ediciones.

## Resumen ejecutivo

1. El repintado por movimiento es incremental (B), pero la geometría anula casi toda la ganancia: `union_rects(old, new)` con rectángulos **anidados** (mismo ancla) devuelve el rectángulo grande, así que cada movimiento repinta el área de la selección completa, no la franja nueva (`capture.rs:285-304`). **Confirmado en código; coste hipotético sin medir.**
2. Se invalida además una **banda de ancho completo** (todo el cliente × 96 px) para la etiqueta `WxH px` en cada movimiento (`label_band`, `capture.rs:269-276, 294-301`): ~1,5 MB por repintado en 4K. Es lo más claramente evitable.
3. `darken_dib_bits` recorre byte a byte, 3 `dim_channel` por píxel, **sin LUT** (`capture.rs:556-558, 564-591`). Matiz: `/100` con constante no genera `idiv` (LLVM la baja a multiplicación + desplazamiento) y la función corre **una vez por sesión** (l. 1655), no por frame.

4. `mask_monitor_holes` es O(w·h·m) con `i64` y `any()` por píxel (`capture.rs:408-442`), pero **solo corre si `virtual_screen_has_holes` detecta huecos** (l. 960-967) y una vez por captura.
5. El selector de ventana ejecuta **`EnumWindows` completo por cada `WM_MOUSEMOVE`** (`capture_modes.rs:1057-1060 -> 849-877 -> 610-628`). Ya hay caché de elegibilidad de 250 ms, prefiltro de rectángulo barato y supresión de repintado si el objetivo no cambia; faltan debounce/fast-path y caché de candidatos.
6. No hay **debounce** (temporal ni espacial) en ninguno de los dos selectores, ni LUT de dimming, ni caché de métricas de etiqueta/pinceles en región.

## Tabla de hallazgos

Severidad = impacto esperado en fluidez/latencia. «Mecanismo» = verificado leyendo el código; «impacto» = magnitud no medida.

| ID | Hallazgo | Archivo:línea (B) | Severidad | Mecanismo / impacto |
|---|---|---|---|---|
| P1 | Invalidación por movimiento = unión old∪new; con ancla fija los rects están anidados, así que `union` = rectángulo mayor: se repinta la selección completa en cada paso | `capture.rs:285-304` (290), `242-255`, `1438-1454` | Media-Alta | Confirmado / hipotético |
| P2 | Banda de etiqueta de ancho completo (0..client_w × 96 filas) invalidada en cada movimiento | `capture.rs:269-276`, `294-301` | Media | Confirmado / hipotético |
| P3 | `paint()` pide `BitBlt` de la selección entera en cada `WM_PAINT`, sin intersecar con el rect sucio | `capture.rs:1188-1200` | Baja | Confirmado / mitigado por el clip del DC |
| P4 | Etiqueta reconstruida en cada pintado: `format!`, `wide()`, `GetTextExtentPoint32W`, `FillRect`, `SetBkMode`, `SetTextColor`, `DrawTextW` | `capture.rs:1238-1310` | Baja | Confirmado |
| P5 | `darken_dib_bits` sin LUT: 3 `dim_channel` por píxel, byte a byte | `capture.rs:554-558`, `564-591`, `1655` | Baja | Confirmado / una vez por sesión |
| P6 | `mask_monitor_holes` O(w·h·m): bucle por píxel con `monitors.iter().any(rect_contains_i64)` en `i64` | `capture.rs:408-442`, `958-967` | Baja-Media | Confirmado / hipotético |
| P7 | `EnumWindows` completo por `WM_MOUSEMOVE` (y otra vez en down/up) | `capture_modes.rs:1057-1060`, `849-877`, `610-628`, `1062`, `1074` | Media | Confirmado / hipotético |
| P8 | `scan_window` consulta elegibilidad (HashMap + `IsIconic`, DWM en fallo de caché) antes del rectángulo barato; `Instant::now()` por ventana y movimiento | `capture_modes.rs:458`, `571-589` (573) | Baja | Confirmado |
| P9 | `CreateSolidBrush`/`DeleteObject` dos veces por repintado del selector de ventana | `capture_modes.rs:922`, `938` | Baja | Confirmado |
| P10 | Sin debounce temporal/espacial en ninguno de los dos selectores | ambos | Informativa (Media si P7 duele) | Confirmado |
| P11 | Apertura síncrona en el hilo UI: 2 DIB de frame completo + `BitBlt` + dimming + `UpdateWindow` | `capture.rs:1629-1655`, `1773-1774` | Media (latencia de apertura) | Hipotético; no es F1-01 por sí solo |

## Detalle

### P1. La invalidación «incremental» repinta la selección completa

`move_invalidation_rects` (`capture.rs:285-304`) empuja primero `clamp_rect(union_rects(old, new), ...)` (l. 290) y después una banda por selección (l. 294-301). En un arrastre normal el ancla no se mueve, así que `old` y `new` comparten esquina y uno contiene al otro; `union_rects` (`capture.rs:242-255`) devuelve el mayor. Es decir, **el delta es la selección entera**, no la franja añadida/retirada.

Consecuencia: trabajo por movimiento O(área de la selección) y total del arrastre O(área × pasos). Solo se ahorra frente al frame completo con selecciones pequeñas. La mejora real sería invalidar `new \ old` (crecer) o `old \ new` (decrecer) más el anillo de bordes de 1 px de ambos rectángulos.

Matiz no obvio: `ps.rcPaint` es el **rectángulo envolvente** de la región de actualización, no la región. El `BitBlt` de `paint` pide ese envolvente (`capture.rs:1157-1169`), pero el DC de `BeginPaint` está recortado a la región, así que las escrituras efectivas se limitan a la unión de los tres rectángulos. Por eso P1 y P2 se suman como **área**, no como envolvente. (El comentario de `capture.rs:1387` dice «update region», impreciso: es el envolvente; el recorte lo hace el DC.)

### P2. Banda de etiqueta de ancho completo en cada movimiento

`label_band` (`capture.rs:269-276`) devuelve `left = 0`, `right = max_w` (todo el cliente) y 96 filas (`LABEL_BAND_ABOVE`/`BELOW`, l. 262-266). Se invalida para `old` y `new` en cada movimiento (l. 294-301), aunque la caja real mida ~80×24 px. En 4K: 3 840 × 96 × 4 B = **1,47 MB por repintado**.

La caja real ya se calcula en `draw_border_and_dimensions` (`capture.rs:1255-1284`). Extraer ese cálculo a una función pura (o cachear el ancho de texto de la fuente fija de -16 px, l. 1659-1676) permitiría invalidar solo la caja vieja y la nueva. Es la mejor relación beneficio/riesgo del informe.

### P3. BitBlt de la selección completa por `WM_PAINT` (confirmado, mitigado)

`paint` pide `BitBlt(hdc, r.left, r.top, rw, rh, original_dc, ...)` (`capture.rs:1188-1200`) sin intersecar `r` con `dirty`. El recorte del DC evita escrituras fuera de la región, así que el coste real es la intersección; pero el rectángulo solicitado puede ser enorme y depende del driver que el recorte por scanline sea eficiente. Intersecar `r` con `dirty` es barato. El comentario de l. 1151-1152 es cierto para el fondo, no para la capa original.

### P4. Etiqueta reconstruida por pintado (confirmado)

Cada `paint` ejecuta `dimension_label` -> `format!` (asignación), `wide()` (segunda), `SelectObject`, `GetTextExtentPoint32W`, `FillRect`, `SetBkMode`, `SetTextColor`, `DrawTextW` y restauración (`capture.rs:1238-1310`). Son 2 asignaciones + ~8 llamadas GDI por evento, con texto casi siempre igual al anterior. Cachear `(width,height) -> (texto UTF-16, ancho)` en `OverlayState` quita el ruido. Severidad baja.

### P5. `darken_dib_bits`: sin LUT, pero una sola vez (impacto bajo)

`dim_channel` (`capture.rs:556-558`) hace `(u32::from(v) * 45) / 100`; `darken_dib_bits` (l. 564-591) recorre `byte_len` de 4 en 4 y aplica B, G y R más `*p.add(3) = 255`.

- **No hay división de hardware por píxel**: el divisor es constante (`DIM_PERCENT = 45`, l. 554) y LLVM la convierte en multiplicación alta + desplazamiento. No verifiqué el ensamblador (no se compiló); es el comportamiento estándar con divisores constantes.
- **No ocurre por frame**: se llama una vez en `run_overlay` (l. 1655) sobre la copia `dimmed`; `paint` usa esa copia. El DIB `original` no se toca.

Coste: 4K, 8,29 Mpx × 3 = ~24,9 M evaluaciones, una vez por apertura. Mejora: LUT constante `[u8; 256]` y/o procesar por palabra de 32 bits, sin tocar la firma.

### P6. `mask_monitor_holes` O(w·h·m) (confirmado; impacto bajo por el guard)

`mask_monitor_holes` (`capture.rs:408-442`) recorre todas las filas/columnas en `i64` (l. 428-431) y por píxel llama `monitors.iter().any(|m| rect_contains_i64(...))` (l. 432). Escribe solo los píxeles descubiertos, pero decide para todos: O(w·h·m) con `m` comparaciones `i64` por píxel.

Atenuantes: solo se llama si `virtual_screen_has_holes` (l. 348-400, ya por spans) detecta huecos (l. 958-967); en disposición rectangular completa no se ejecuta; es una vez por captura. `virtual_screen_has_holes` demuestra que el algoritmo por spans ya existe: reutilizarlo para rellenar tramos descubiertos daría O(w·h + h·m·log m) y eliminaría el `any` por píxel.

Resta: `let width_i64 = ...; let _ = width_i64;` en `capture.rs:426-427` es código muerto, señal de zona en movimiento.

### P7. `EnumWindows` por cada movimiento en el selector de ventana

Ruta: `WM_MOUSEMOVE` (`capture_modes.rs:1057-1060`) -> `update_hover` (l. 849-877) -> `window_at` (l. 610-628) -> `EnumWindows` (l. 623), con `scan_window` (l. 447-487) por ventana. `update_hover` se repite en `WM_LBUTTONDOWN` (l. 1062) y `WM_LBUTTONUP` (l. 1074): 2-3 enumeraciones completas por clic.

Ya está bien (no reportar): caché de elegibilidad por `HWND` con TTL 250 ms y tope 4 096 (l. 489-554, TTL l. 502); prefiltro `GetWindowRect` antes del round-trip DWM (l. 462-476); corte en el primer acierto Z (l. 486); sin repintado si el objetivo no cambia (l. 863-865); repintado solo de los dos marcos (l. 869-876).

Camino caliente por movimiento: `EnumWindows` + un `catch_unwind` por ventana (l. 443-445); por ventana: `HashMap::get` (l. 542), `Instant::now()` (l. 573), `IsIconic` (l. 587), `GetWindowRect` (l. 467); O(k) con k = posición Z del primer acierto, y k = n en escritorio vacío. Sin debounce espacial: 1 px de temblor reenumera todo.

Mejoras propuestas (no implementadas): fast-path si el punto sigue dentro del rect del objetivo anterior e `IsWindow(prev)` es cierto; debounce espacial (no reenumerar si el cursor no se movió >=2 px) o lista de candidatos refrescada a intervalo; reordenar `scan_window` (rect barato antes de elegibilidad, l. 458 vs 467); un solo `Instant::now()` por pasada; evaluar `WindowFromPoint` como sondeo O(1) con `EnumWindows` de respaldo.

### P8. Orden de comprobaciones y reloj por ventana

Elegibilidad antes del rect (l. 458/467) y `Instant::now()` dentro del callback (l. 573). Coste pequeño por ventana, multiplicado por n y por movimiento. El TTL no tiene temporizador: tras cada 250 ms, el primer movimiento reconsulta todas las ventanas (pico periódico, no coste distribuido).

### P9. Objetos GDI por repintado

`paint_picker` crea y destruye pincel de fondo (`capture_modes.rs:921-931`) y de borde (l. 937-946) en cada pintado: 2 creaciones + 2 borrados por cambio de objetivo. Son colores constantes; podrían crearse una vez en `WindowPickState` y liberarse en el teardown.

### P10. Inventario de ausencias

Sin `SetTimer`/`WM_TIMER`/`Sleep`/`timeBeginPeriod` (grep negativo); sin debounce espacial; sin LUT. En región, pinceles/fuente/DIBs se crean una vez por sesión (caché correcta), pero no hay caché de etiqueta ni de rectángulos. En el selector de ventana solo hay caché de elegibilidad por `HWND`.

Paliativo real en región: no se llama `UpdateWindow` por movimiento y la región de actualización se acumula; la tasa de repintado está acotada por la velocidad de pintado, no por la del ratón. Hay que preservarlo en cualquier refactor.

### P11. Coste de apertura (hipotético, relacionado con F1-01)

Antes del primer `UpdateWindow` (l. 1774), en el hilo de UI: `Dib::new_blank` ×2, `BitBlt` de frame completo con `GdiFlush` (l. 1632-1648), dimming O(w·h) (l. 1655), pinceles/fuente y creación de ventana. A 4K: ~66 MB de DIBs + ~33 MB de copia + ~33 MB de lectura/escritura del dimming. Coherente con apertura lenta, pero **no atribuyo F1-01 a esto**: sigue abierto sin evidencia de reproducción+medición.

## Lo que NO se confirma

- **`InvalidateRect(NULL)` por `WM_MOUSEMOVE`**: falso en B (l. 1454 usa `invalidate_move`); cierto en A (l. 1439).
- **BitBlt de frame completo por movimiento en el fondo**: falso en B (`capture.rs:1157-1169` blita el rect sucio).
- **Dimming por frame**: falso (una vez, l. 1655).
- **`/100` como división de hardware**: no sostenible con divisor constante.
- **`mask_monitor_holes` siempre**: falso (guard en l. 960).
- **Copia RGBA de frame completo**: no existe (`capture.rs:497-551`).
- **Repintado de escritorio completo en el selector**: falso (`capture_modes.rs:920-932`); solo el primer pintado es completo (l. 1026-1030).
- **`EnumWindows` en el módulo de región**: no existe.

## Estimaciones aritméticas (NO son mediciones)

No hay profiling, contadores ni ETW; solo aritmética de píxeles para dimensionar.

| Escenario | Cuenta | Resultado |
|---|---|---|
| Frame 4K (3840×2160) | 8,29 Mpx × 4 B | 33,2 MB |
| Banda de etiqueta 4K | 3840 × 96 × 4 B | 1,47 MB |
| Arrastre 1000×800 (P1+P2) | 3,2 MB + 1,47 MB | ~4,7 MB por repintado; ~9,4 MB de tráfico; la banda es ~31 % |
| Arrastre a pantalla completa 4K | 33,2 + 1,47 MB | ~34,7 MB por movimiento; ×2 = ~69 MB; a 125 mov/s = ~8,7 GB/s (techo teórico inalcanzable) |
| `darken_dib_bits` 4K (una vez) | 8,29 Mpx × 3 | ~24,9 M evaluaciones; hipotético 10-30 ms |
| `mask_monitor_holes` 4K, 3 monitores (una vez, solo con huecos) | 8,29 Mpx × 3 comparaciones | ~25 M iteraciones; hipotético 20-60 ms |
| `EnumWindows` n=200, escritorio vacío, 125 mov/s | 200 × (HashMap + IsIconic + GetWindowRect) | hipotético 0,3-1 ms/movimiento: 4-12 % de un núcleo |

Las cifras de ms/% son conjeturas de orden de magnitud; no deben citarse como evidencia.

## Plan de medición propuesto (no ejecutado)

En una copia fuera del repo (precedente: `docs/swarm/reports/F-05.md:150-164`): (1) QPC alrededor de cada `BitBlt` de `paint` y de `draw_border_and_dimensions`, acumulando área y repintados; (2) contador de `WM_PAINT` y área invalidada con arrastre sintético de N px en M pasos; (3) QPC alrededor de `EnumWindows` y callbacks por movimiento; (4) A/B de P2 (banda vs caja exacta) y P1 (unión vs franjas delta).

## Límites

- Análisis **estático**: sin compilar, sin `cargo`, sin ejecutar el binario, sin profiler ni ETW.
- No se verificó el ensamblador; lo de `/100` -> multiplicación es inferencia del comportamiento habitual de LLVM.
- No hay mediciones de hardware; los tiempos son estimaciones marcadas.
- Las líneas son de la instantánea B y **caducarán** con nuevas ediciones (3-5 cambios durante la revisión).
- No se evalúa corrección ni lifetimes (eso es RT-region-03 y otras tareas); este informe solo añade el eje rendimiento.
- El recorte del DC de `BeginPaint` se toma de la semántica documentada de Win32; no se verificó con un driver concreto.

## Bloqueos / dudas para el coordinador

1. **Propiedad en disputa**: `docs/swarm-status.md:23` marca ambos archivos como «revisión R-01 (solo lectura)», pero se editaron durante mi ventana (`capture.rs` 23:41 -> 23:43 -> 23:47; `capture_modes.rs` 23:45 -> 23:51). Confirmad quién escribe y si hay que reanclar los hallazgos a un estado posterior.
2. **Cambios ajenos observados** (no duplicar): `invalidate(NULL)` -> `invalidate_move` en `WM_MOUSEMOVE`; `darken_dib_bits(...)?` con propagación de error; `update_hover` que pone `hovered = None` si falla `GetCursorPos`.
3. **Alcance**: P1/P2 tocan geometría de invalidación, no solo rendimiento; si R-01 es solo lectura, propongo tickets separados para (P1+P2), (P7) y (P5+P6).
4. **Prioridad recomendada**: P2 (mejor beneficio/riesgo) -> P1 (mayor impacto, más delicado) -> P7 -> P5/P6 -> P4/P9 -> P8. P3 es higiene.
5. **F1-01 sigue abierto** (`docs/swarm-status.md:14`); P11 puede ser insumo, pero aquí no se afirma nada sobre su causa.
6. En la carpeta de informes quedan residuos de sondeo (`.probe3`, `.probe5`, `.probe6`, `.probe7`, `.probeA`, `.probeB`, `.probeD`, `.probeE`, `.rt02-probe.tmp`, `.rt03-probe.tmp`, `RT-region-05.probe.txt`); no son informes y conviene ignorarlos o limpiarlos. Los antiguos `RT-region-07/08/10/12` ya son informes reales (ver «Nota de deriva»).

## Referencias

- `docs/swarm-status.md`: propiedad (l. 23), estado de R-01 (l. 39), F1-01 (l. 14).
- `docs/swarm/reports/RT-region-03.md`: auditoría de lifetimes GDI de `capture.rs` (instantánea de 2 352 líneas); eje distinto.
- `docs/swarm/reports/F-01.md`: estilo de informe y verificación aislada sin `cargo` en el repo.
- `docs/swarm/reports/F-05.md:150-164`: precedente de compilación/pruebas en directorio temporal.

## Nota de deriva de la instantánea (añadida al cerrar)

Al terminar de escribir (00:12), los fuentes habían vuelto a cambiar:

- `capture.rs`: 2 482 líneas, mtime 00:03:13, sha256 `7128F04BE016E417F56C3E6EBE2A6E4687BE6000D3DACD130763716218478C1E`. Los símbolos auditados siguen en las mismas líneas: `label_band` 269, `union_rects` 290, `mask_monitor_holes` 408, `invalidate_move` 1120 y su llamada 1454, `darken_dib_bits` 1655.
- `capture_modes.rs`: 1 839 líneas, mtime 00:11:23, sha256 `B1A1219D95057BBC68811A5D1C4557BC4C797916E1DAF76485DF92852553C850`. La zona interactiva se desplazó ~+9 líneas: `EnumWindows` 631, `update_hover` 857, `CreateSolidBrush` 931 y 947; los mecanismos descritos no cambian.

Las líneas de este informe son de la instantánea B; re-verificadlas contra el estado final. P1, P2, P5, P6 y P7 se comprobaron en B y siguen presentes en la instantánea de 00:12, pero cualquier edición posterior puede invalidarlos.