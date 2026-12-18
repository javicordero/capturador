# RT-region-07 - Memoria y asignación en capture.rs y capture_modes.rs

## Estado

Revisión de **solo lectura**. No se editó código fuente (`capture.rs`, `capture_modes.rs`
ni ningún otro módulo) ni se ejecutó `cargo`/`rustc`. El único archivo escrito es este
informe. El ángulo revisado es exclusivamente **memoria/asignación**.

Archivos revisados (íntegros):

- `src/capture.rs` (2344 líneas).
- `src/capture_modes.rs` (1635 líneas).

Puntos solicitados por el coordinador:

1. Tope de 128 MiB por DIB frente al pico **agregado** (2 DIB + salida RGBA + superficie
   de redirección DWM).
2. Picker que crea una ventana del escritorio virtual completo **sin chequeo**.
3. Ausencia de `try_reserve`.
4. `checked_mul` ausente en `from_raw_parts` / `darken`.

## Resumen de hallazgos

| ID | Gravedad | Estado | Archivo:línea | Resumen |
|---|---|---|---|---|
| H-01 | Media | Confirmado (documentado) | `capture.rs:1537,1544-1549,1596,1836,95-104` | El tope de 128 MiB es **por DIB**; el pico agregado en modo Región llega a ~512 MiB (2 DIB + salida RGBA + superficie DWM). Está reconocido en los docs del módulo, pero no hay tope agregado en código. |
| H-02 | Media-Alta | Confirmado (ausencia); impacto hipotético | `capture_modes.rs:1184-1194,1206-1236` | El picker de ventana (`pick_window`) crea una ventana de tamaño = escritorio virtual completo **sin** llamar a `check_snapshot_size`; su superficie de composición no está acotada por el presupuesto de 128 MiB. |
| H-03 | Baja | Confirmado (ausencia) | `capture.rs:487,528,599,613,288,362`; `capture_modes.rs:551` | No se usa `try_reserve`/`reserve_exact`; las asignaciones grandes usan `vec!`/`Vec::with_capacity`/`HashMap::insert` **infalibles**, que abortan el proceso ante OOM en lugar de devolver `Err`. |
| H-04 | Info | **Refutado** | `capture.rs:925-928,964,571-574,524-527` | La premisa «`checked_mul` ausente en `from_raw_parts`/`darken`» **no se cumple**: ambas rutas usan `checked_mul`. `crop_rgba` (solo test) usa multiplicación no comprobada pero con cotas validadas. |
| H-05 | Info | Confirmado | `capture_modes.rs:84-91,280-296,231` | En rutas no-Región solo hay **1 DIB + salida RGBA** (~2*w*h*4 + superficie DWM); los docs no cuantifican ese pico agregado. |

## H-01 - Tope de 128 MiB por DIB, sin tope agregado (pico ~512 MiB en Región)

**Gravedad:** Media. **Estado:** Confirmado (comportamiento real; reconocido en la
documentación del módulo, no acotado en código).

Evidencia:

- `capture.rs:1537`: `const MAX_SNAPSHOT_BYTES: usize = 128 * 1024 * 1024;`
- `capture.rs:1539-1550`: `check_snapshot_size` calcula `w*h*4` con `checked_mul` y
  devuelve `Err` si `bytes > MAX_SNAPSHOT_BYTES`. Es un chequeo **por buffer**.
- `capture.rs:1577`: `select_region_impl` llama `check_snapshot_size(width, height)`
  una sola vez antes de capturar.
- `capture.rs:1596`: `run_overlay` crea el **segundo** DIB (`dimmed_dib`) del **mismo**
  tamaño `w*h*4`, mientras `original_dib` sigue vivo.
- `capture.rs:1836`: al confirmar la selección, `crop_dib_bgra_to_rgba` asigna la salida
  RGBA (`<= w*h*4`) **antes** de que `original_dib`/`dimmed_dib` salgan de ámbito.
- `capture.rs:95-104`: los docs del módulo ya documentan el pico real:
  `original <=128 MiB + dimmed <=128 MiB + salida RGBA <=128 MiB + superficie de
  redirección DWM ~w*h*4 <=128 MiB = ~512 MiB (~4*w*h*4)`, y aclaran explícitamente que
  `MAX_SNAPSHOT_BYTES` limita «*each* snapshot / DIB, **not** the aggregate».

**Conclusión:** el chequeo es correcto y coherente con lo documentado, pero **no existe
ningún tope del pico agregado**. En el peor caso (selección a pantalla completa con ambos
DIB en el tope) el proceso propio puede retener ~3*128 MiB = ~384 MiB, y el pico real
incluye además la superficie de redirección del popup topmost que gestiona el compositor
(~128 MiB más, ~512 MiB totales). En sistemas con poca RAM o procesos de 32 bits esto es
presión de memoria relevante; en OOM el proceso **aborta** (ver H-03), no devuelve `Err`.

**Sugerencia (no aplicada):** o bien se añade un presupuesto agregado (p. ej. rechazar si
`k * w * h * 4 > PRESUPUESTO`, con `k` = número de buffers propios + margen DWM), o se
registra como decisión de producto (límite per-DIB aceptado, pico ~512 MiB documentado).
El pico está documentado, así que la severidad queda en Media y no en Alta.

## H-02 - El picker de ventana crea ventana del escritorio virtual completo sin chequeo

**Gravedad:** Media-Alta. **Estado:** Ausencia **confirmada**; impacto **hipotético**
(sólo se materializa en configuraciones multi-monitor extremadamente dispersas o con mucha
memoria comprometida).

Evidencia:

- `capture_modes.rs:1184-1194`: `pick_window()` obtiene `virtual_desktop_rect()`, valida
  `width > 0 && height > 0` e `i32::try_from`, pero **no** llama a
  `super::check_snapshot_size`.
- `capture_modes.rs:1206-1219`: crea la clase y el `WindowPickState`; no hay chequeo de
  tamaño.
- `capture_modes.rs:1221-1236`: `CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW |
  WS_EX_LAYERED, WS_POPUP, desktop.left, desktop.top, width, height, ...)` crea una
  ventana **del tamaño del escritorio virtual completo**.
- `capture_modes.rs:1247-1257`: `SetLayeredWindowAttributes(... LWA_COLORKEY)` configura
  la transparencia por clave de color; una ventana layered de ese tamaño implica una
  superficie de composición de ~`width*height*4` bytes (propiedad del compositor, fuera de
  `MAX_SNAPSHOT_BYTES`).

Contraste con las rutas de captura (que sí están acotadas):

- `capture_screen_rect` -> `checked_output_dimensions` (`capture_modes.rs:231`) ->
  `super::check_snapshot_size(rect.width, rect.height)`.
- El overlay de Región sólo se crea tras `check_snapshot_size` (`capture.rs:1577`), por lo
  que su superficie DWM queda acotada a 128 MiB.

**Riesgo:** `virtual_desktop_rect()` devuelve el **rectángulo envolvente** de todos los
monitores (`SM_*VIRTUALSCREEN`). Con monitores muy separados (huecos grandes) el envolvente
puede superar holgadamente el presupuesto de 128 MiB, pero el picker crea igualmente la
ventana y su superficie. No hay rechazo previo; si Windows falla al crearla, el código lo
trata como `Err` (`capture_modes.rs:1237-1242`), pero el fallo puede llegar **después** de
comprometer/reservar memoria grande, no como «fail-closed» barato.

**Sugerencia (no aplicada):** llamar `super::check_snapshot_size(desktop.width,
desktop.height)?` (o un presupuesto equivalente para la superficie del picker) antes de
`CreateWindowExW`, devolviendo `Err` coherente con el resto de modos. Nota: la superficie
del picker no es un DIB propio, pero su magnitud es la misma `w*h*4`.

## H-03 - Sin `try_reserve`: OOM aborta en lugar de devolver `Err`

**Gravedad:** Baja. **Estado:** Ausencia **confirmada** (sólo se manifiesta si la
asignación falla, escenario hipotético).

Búsqueda en ambos archivos: **no aparece** `try_reserve` ni `reserve_exact`. Las
asignaciones relevantes son:

- `capture.rs:528`: `let mut out = vec![0u8; out_len];` en `crop_dib_bgra_to_rgba`
  (`out_len` ya calculado con `checked_mul` en `524-527`, hasta 128 MiB).
- `capture.rs:487`: `let mut out = vec![0u8; out_w * out_h * 4];` en `crop_rgba`
  (solo `#[cfg(test)]`).
- `capture.rs:599` y `capture.rs:613`: `vec![0u8; src.len()]` en conversores
  `#[cfg(test)]`.
- `capture.rs:288`: `Vec::with_capacity(3)` (invalidation rects; trivial).
- `capture.rs:362`: `Vec::with_capacity(monitors.len())` (spans; cotas por nº monitores).
- `capture_modes.rs:548-552`: `self.entries.insert(hwnd, facts)` del `HashMap`
  `WindowFactsCache` (acotado a `WINDOW_FACTS_CACHE_LIMIT = 4096`, `capture_modes.rs:506`;
  al superar el límite hace `clear`, `capture_modes.rs:548-550`).

**Conclusión:** todas las asignaciones grandes son **infalibles**; en Rust un fallo de
`vec!`/`insert` provoca *abort* del proceso, no `Err`. Esto es coherente con la práctica
habitual, pero **contradice parcialmente** la documentación que sugiere degradación
controlada: `capture.rs:56-57` («Err, not truncation; huge screens can fail allocation»)
y `capture_modes.rs:87-88` («huge dimensions fail closed rather than truncate... allocation,
driver... limits still apply»). Con el tope de 128 MiB el fallo es improbable en 64 bits,
pero posible con memoria fragmentada/baja o en un proceso de 32 bits.

**Sugerencia (no aplicada):** para buffers de hasta 128 MiB, usar
`Vec::new()` + `try_reserve_exact(out_len)` y mapear el error a `Err(String)`; o, si se
prefiere mantener `vec!`, corregir la redacción de los docs para decir explícitamente
«OOM aborta el proceso». El `HashMap` acotado es aceptable tal cual.

## H-04 - `checked_mul` en `from_raw_parts` / `darken`: la premisa no se sostiene

**Gravedad:** Info. **Estado:** **Refutado** (el código ya está protegido).

Evidencia de que `checked_mul` **sí** está presente:

- `from_raw_parts_mut` - `capture.rs:964`:
  `std::slice::from_raw_parts_mut(original.bits.cast::<u8>(), needed)`, donde `needed`
  se calcula con `checked_mul` en `capture.rs:925-928`
  (`(width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4))`), y
  `capture_virtual_desktop` devuelve `Err` si desborda.
- `darken_dib_bits` - `capture.rs:571-574`: `byte_len` se calcula con
  `checked_mul(height).and_then(|n| n.checked_mul(4))` y devuelve
  `Err("dim: size overflows usize")` en desbordamiento. El bucle usa `off += 4` con
  `off < byte_len`, y `byte_len` es múltiplo de 4.
- Conversión de salida - `capture.rs:524-527`: `out_len` con `checked_mul`.

Única salvedad (menor, **solo test**): `crop_rgba` (`#[cfg(test)]`, `capture.rs:487`) usa
`out_w * out_h * 4` **sin** `checked_mul`. No es un overflow explotable porque antes
valida `src.len() == src_width*src_height*4` (con `checked_mul`, `455-458`) y exige que
`rect` quede dentro de `src`; pero es una **inconsistencia de estilo** frente a
`crop_dib_bgra_to_rgba` y sólo afecta a código de prueba.

**Conclusión:** no hay que «añadir checked_mul» en esas rutas de producción; ya está.
Si el coordinador quería verificar especialmente ese punto, queda verificado y correcto.

## H-05 - Pico agregado en rutas no-Región (~2 buffers) no cuantificado en docs

**Gravedad:** Info. **Estado:** Confirmado.

- `capture_modes.rs:280-296`: `capture_screen_rect` crea **1** DIB vía
  `capture_virtual_desktop` y luego la salida RGBA vía `crop_dib_bgra_to_rgba`; **no**
  crea DIB «dimmed».
- `capture_modes.rs:84-91`: los docs dicen que el límite «está comprobado para el
  rectángulo de salida», pero no cuantifican que el pico propio es ~`2*w*h*4` (1 DIB +
  salida), más la superficie de composición que sea aplicable.

**Conclusión:** ninguna ruta no-Región excede 2 buffers propios; el pico propio es menor
que en Región, pero conviene documentarlo con la misma honestidad que `capture.rs:95-104`.

## Notas y límites del análisis

- No se ejecutó `cargo` ni `rustc`; no hay medición empírica de memoria, sólo análisis
  estático de las asignaciones y de los topes en código.
- La cifra de «superficie de redirección DWM ~w*h*4» es la que ya asume el propio módulo
  (`capture.rs:99-103`); no se ha verificado en un equipo real. Se trata, por tanto, como
  **hipótesis de dimensionado razonable**, no como medición.
- `virtual_screen_has_holes` (`capture.rs:348-400`) itera `y0..y1` filas por monitores; es
  coste de CPU, no de memoria, y su `Vec` de spans está acotado por el número de
  monitores. Fuera del eje de este informe.
- El `HashMap` de `WindowFactsCache` está bien acotado (4096 entradas + `clear`), por lo
  que no es un riesgo de crecimiento sin límite.

## Bloqueos / dudas para el coordinador

1. **H-01**: ¿se acepta el pico agregado de ~512 MiB como decisión documentada (ya está
   en `capture.rs:95-104`) o se quiere un tope agregado en código? Es la única decisión de
   producto real; el resto son mejoras de robustez.
2. **H-02**: ¿se autoriza añadir `check_snapshot_size(desktop.width, desktop.height)` en
   `pick_window` antes de `CreateWindowExW`? Es un cambio de una línea en
   `capture_modes.rs` (propiedad de R-01, solo lectura para mí); no lo he aplicado.
3. **H-03**: ¿se prefiere `try_reserve` para los buffers grandes o corregir la redacción
   de los docs (OOM aborta)? Cambia la API de error sólo si se elige `try_reserve`.
4. **H-04**: la premisa de `checked_mul` queda **refutada**; si el coordinador esperaba un
   defecto ahí, conviene reencauzar la revisión (no hay nada que corregir en producción).
5. Ningún bloqueo impide cerrar esta revisión: todos los hallazgos son de solo lectura y
   quedan para que el hub decida el fix.
