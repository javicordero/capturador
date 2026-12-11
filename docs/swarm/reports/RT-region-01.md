# RT-region-01 - Revisión de aritmética de geometría/coordenadas

- **Tarea:** RT-region-01 (revisión R-01, solo lectura)
- **Archivos revisados:** `src/capture.rs`, `src/capture_modes.rs`
- **Enfoque:** aritmética de geometría y coordenadas: overflow `i32`/`u32`/`usize`, coordenadas virtuales negativas, rectángulos invertidos/vacíos, `clamp`, `checked_mul` ausente, conversiones `i32` a `u32` y viceversa.
- **Método:** lectura estática del código. No se ejecutó `cargo`, ni tests, ni se modificó ningún archivo fuente ni de configuración.
- **Fecha:** 2026-12-08
- **Estado:** informe de revisión. Sin cambios en el árbol de fuentes.

## Veredicto

La aritmética de geometría/coordenadas de ambos módulos es sólida en las rutas de producción. No encontré overflow `i32`/`u32`/`usize` alcanzable, ni *wrap* de coordenadas negativas, ni rectángulos invertidos que lleguen a índices de buffer. La normalización, el *clamp* y las diferencias usan `i64`/saturación; los tamaños de buffer usan `checked_mul`; las conversiones `u32`/`i32` usan `try_from`. Los hallazgos son de robustez defensiva, latencia y una omisión de presupuesto en el selector de ventana; ninguno es corrupción de memoria ni UB desde este ángulo.

## 1. Invariantes verificados (correctos, no son defectos)

- `PointI`/`RectI` son enteros con signo en px físicos; `RectI` es semiabierto `[left,right) x [top,bottom)` (`src/capture.rs:167-218`).
- `RectI::width()`/`height()` restan en `i64` y recortan a `[0, i32::MAX]`; un rectángulo invertido da `0`, no negativo (`src/capture.rs:199-205`). `is_empty()` es coherente con eso (`207-209`).
- `normalize_rect` solo usa `min`/`max` (sin aritmética) y `clamp_rect` normaliza primero, asegura `max_w/max_h >= 0` y recorta `right` a `[left,max_w]` y `bottom` a `[top,max_h]` (`src/capture.rs:221-239`).
- `sub_sat` resta en `i64` y satura (nunca *wrap*) (`src/capture.rs:306-309`).
- `selection_rect_client` traslada con `sub_sat`, normaliza y recorta a `[0,w] x [0,h]`; cubierto por pruebas con `i32::MIN`/`i32::MAX` (`src/capture.rs:315-333`, pruebas `2019-2037`).
- `virtual_screen_has_holes` y `rect_contains_i64` calculan en `i64`, sin overflow al sumar `origin + size` (`src/capture.rs:336-400`).
- `mask_monitor_holes` valida `w*h*4` con `checked_mul` y comprueba `pixels.len()` antes de indexar (`src/capture.rs:415-425`); el índice `((y*w)+x)*4` queda acotado por esa validación (`435`). Seguro.
- `crop_dib_bgra_to_rgba` revalida `rect` dentro de la fuente (rechaza negativo, invertido, fuera de rango) y calcula `out_len` con `checked_mul` (`src/capture.rs:499-551`). `crop_rgba` (solo test) valida `src.len() == w*h*4` antes de usar `src_stride` (`446-495`).
- `Dib::new_blank` y `capture_virtual_desktop` convierten `u32` a `i32` con `try_from` y validan `w*h*4` con `checked_mul` (`src/capture.rs:773-802`, `917-928`).
- `MAX_SNAPSHOT_BYTES = 128 MiB` y `check_snapshot_size` (con `checked_mul`) se aplican antes de crear DIB/superficies en la ruta de región (`src/capture.rs:1561-1577`, `1601`) y en `capture_screen_rect` para todos los modos de `capture_modes` (`src/capture_modes.rs:223-233`, `280-296`).
- `rect_from_exclusive` resta en `i64`, rechaza rectángulos vacíos/invertidos y dimensiones mayores que `i32::MAX` (falla cerrado, sin *wrap*) (`src/capture_modes.rs:183-213`; pruebas `1455-1463`).
- `desktop_rect_from_metrics` rechaza `width/height <= 0` y convierte con `try_from` (`src/capture_modes.rs:235-255`).
- `screen_rect_to_client` e `inflate_rect` usan `saturating_sub`/`saturating_add`; no desbordan con rects malformados (`src/capture_modes.rs:393-403`, `803-810`).
- `rect_contains_point` es semiabierto y rechaza rects vacíos/invertidos (`src/capture_modes.rs:384-391`; prueba `1603-1624`).
- `window_exclusive_rect`/`window_screen_rect` filtran rects no vacíos y pasan por `rect_from_exclusive` (`src/capture_modes.rs:1351-1399`).
- Convención semiabierta consistente: `Region.width/height` es `|x1-x0|` y `rgba.len() == w*h*4`; el `output_rect` de `capture_screen_rect` es `(0,0,w,h)` y `right == src_w` no dispara el chequeo con `>` (`src/capture_modes.rs:289-295`, `src/capture.rs:505-527`).

## 2. Hallazgos

| ID | Archivo:línea | Severidad | Estado | Resumen |
|---|---|---|---|---|
| H-01 | `src/capture.rs:1266-1269` | Baja | Hipotético | Resta `i32` sin *checked* al posicionar la etiqueta de dimensiones. |
| H-02 | `src/capture.rs:1256-1257` | Baja | Hipotético | Suma sin *checked* de la extensión de texto GDI más padding. |
| H-03 | `src/capture.rs:1285-1290` | Info/Baja | Confirmado (geométrico) | El rect de texto puede quedar invertido con cliente menor de 4 px; sin overflow ni UB. |
| H-04 | `src/capture_modes.rs:1190-1233` | Media | Hipotético | El overlay del selector de ventana usa ancho x alto del escritorio virtual sin `check_snapshot_size`. |
| H-05 | `src/capture.rs:330-331` (también `509-510`, `1123-1124`, `1146-1147`) | Baja | Hipotético | `u32` a `i32` con `unwrap_or(i32::MAX)` satura en silencio en vez de fallar cerrado. |
| H-06 | `src/capture.rs:364-399`, `428-441` | Baja | Confirmado (seguro aritméticamente) | Complejidad `O(h*m)` / `O(w*h*m)`; riesgo de latencia, no de overflow. |
| H-07 | `src/capture.rs:803` | Info | Confirmado seguro | `-height_i32` depende del invariante `height` en `[1, i32::MAX]`. |
| H-08 | `src/capture.rs:435`, `481-492`, `536-539` | Info | Confirmado seguro | Índices sin *checked* pero acotados por validación previa; no es defecto. |

### H-01 - Resta `i32` sin *checked* en la posición de la etiqueta

`src/capture.rs:1266-1269`:

```rust
let mut ly = if r.top - label_h_total - 2 >= 0 {
    r.top - label_h_total - 2
} else {
    r.top + 4
};
```

`r.top >= 0` y `label_h_total <= max_h`; con `max_h` cerca de `i32::MAX`, `r.top - label_h_total - 2` podría desbordar `i32` (pánico en debug, *wrap* en release). En producción es inalcanzable: `check_snapshot_size` garantiza `w*h*4 <= 128 MiB`, así que `h <= 33_554_432` con `w >= 1`, y la magnitud mínima queda en torno a `-33_554_434`, lejos de `i32::MIN`. Se reporta como **hipotético** porque la corrección depende de ese invariante, no de aritmética defensiva local.

Recomendación: usar `r.top.saturating_sub(label_h_total + 2)` y `r.top.saturating_add(4)`.

### H-02 - Suma sin *checked* de la extensión de texto

`src/capture.rs:1256-1257`:

```rust
let label_w_total = (label_w + pad * 2).max(32);
let label_h_total = (label_h + pad * 2).max(18);
```

`label_w`/`label_h` vienen de `GetTextExtentPoint32W` (i32). Para la cadena `WxH px` el valor es de pocos cientos de px, así que el desbordamiento es inalcanzable en la práctica. **Hipotético**, robustez defensiva: `saturating_add` evitaría depender de que GDI devuelva una extensión pequeña.

### H-03 - Rect de texto invertido con cliente muy estrecho

`src/capture.rs:1285-1290`:

```rust
let mut text_rc = RECT {
    left: lx + pad,
    top: ly + pad,
    right: bg.right - pad,
    bottom: bg.bottom - pad,
};
```

Si `label_w_total < 2*pad` (etiqueta de menos de 8 px, por ejemplo con cliente de menos de 8 px), `bg.right - pad < lx + pad`; el rect queda invertido. No hay overflow, ni UB, ni escritura fuera de rango: `FillRect` usa `bg` (válido) y `DrawTextW` tolera un rect invertido (simplemente no dibuja o recorta). Efecto puramente cosmético en un caso degenerado. **Confirmado geométrico**, severidad baja/informativa.

### H-04 - Selector de ventana sin presupuesto para el escritorio virtual

`src/capture_modes.rs:1190-1233`: `pick_window` toma `virtual_desktop_rect()` y crea una ventana en capas `WS_EX_LAYERED` de tamaño `desktop.width x desktop.height` (posición `desktop.left/top`) **sin** llamar a `check_snapshot_size`. En contraste, la ruta de región lo aplica antes de crear el overlay (`src/capture.rs:1601`) y `capture_screen_rect` lo aplica para todos los modos (`src/capture_modes.rs:231`).

En una disposición multi-monitor dispersa (monitores separados por huecos grandes), el rectángulo delimitador del escritorio virtual puede superar holgadamente 128 MiB: por ejemplo `30000 x 4000 px = 120 Mpx` equivalen a unos 480 MB de superficie `w*h*4` para la ventana en capas. No hay overflow entero (`i32::try_from` y la comprobación `<= 0` lo impiden), pero falta el chequeo de presupuesto y DWM podría fallar la asignación o consumir memoria excesiva. Inconsistencia adicional: el modo `Desktop` sí fallaría cerrado, pero el usuario podría abrir el selector de ventana con el mismo escritorio enorme.

Recomendación: llamar a `super::check_snapshot_size(desktop.width, desktop.height)` antes de `CreateWindowExW` (o usar un límite específico del overlay) y devolver `Err` o cancelación controlada.

### H-05 - `u32` a `i32` que satura en silencio

Patrón `.unwrap_or(i32::MAX)` en `src/capture.rs:330-331` (`max_w`/`max_h` en `selection_rect_client`), `509-510` (validación de crop), `1123-1124` (`invalidate_move`) y `1146-1147` (`paint`). Si un `u32` excediera `i32::MAX`, se recorta a `i32::MAX` en vez de propagar error. Es inalcanzable porque los anchos/altos provienen de `GetSystemMetrics` (`i32 > 0`) y del presupuesto de 128 MiB, pero el modo de fallo sería un *clamp* silencioso en lugar de `Err`. **Hipotético**, baja.

Recomendación: documentar el invariante o usar `try_from` con `Err` donde el valor no esté ya acotado.

### H-06 - Coste de los escaneos de huecos de monitor

`src/capture.rs:364-399` (`virtual_screen_has_holes`) recorre filas `O(h)` y, por fila, monitores `O(m)`; `428-441` (`mask_monitor_holes`) recorre `O(w*h*m)` píxel a píxel. La aritmética es segura (`i64`/`usize` con `checked_mul`), pero con una selección de 128 MiB (unos 33.5 Mpx) y varios monitores el coste combinado puede ser de decenas de millones de iteraciones por cada monitor, con impacto de latencia perceptible. **Confirmado seguro aritméticamente**; severidad baja (rendimiento).

Recomendación: reutilizar el barrido por *spans* de `virtual_screen_has_holes` para el enmascarado, o recortar al *bounding box* de monitores.

### H-07 - Negación `-height_i32` en `BITMAPINFO` (seguro)

`src/capture.rs:803`: `bitmap_info(width_i32, -height_i32)`. `Dib::new_blank` rechaza `height == 0` (`774-776`) y `height_i32 = i32::try_from(height)` acota a `[1, i32::MAX]` (`778`), por lo que `-height_i32` nunca desborda (`-i32::MAX` es válido). **Confirmado seguro**; se documenta porque un futuro cambio que permita `height = i32::MIN` rompería el invariante.

### H-08 - Índices sin *checked* pero acotados (no es defecto)

- `src/capture.rs:435`: `((y as usize) * w + (x as usize)) * 4`, con `y < h`, `x < w` y `needed_len = w*h*4` ya validado con `checked_mul` más la comprobación `pixels.len() >= needed_len` (`420-425`). El índice máximo es `needed_len - 4`. Seguro.
- `src/capture.rs:481-492` (`crop_rgba`, solo test): `out_w <= src_w`, `out_h <= src_h`, y `src.len() == src_w*src_h*4` verificado (`455-465`), así que `out_w*out_h*4` y las posiciones quedan acotadas por `src.len()`. Seguro.
- `src/capture.rs:536-539`: `src_y < src_h`, `src_x < src_w` (validado en `505-515`), y `out_len` con `checked_mul` (`524-528`). Seguro.

## 3. Notas de rendimiento (sin overflow)

- `virtual_screen_has_holes` reserva `Vec<(i64,i64)>` con capacidad `monitors.len()` y hace `sort_unstable` por fila; es correcto, pero `O(h * m log m)`. `m` es pequeño (número de monitores), así que el coste dominante es `h`.
- `mask_monitor_holes` recorre todos los píxeles con `monitors.iter().any(...)`; para DIBs grandes el barrido por *spans* ya existente sería más barato. No afecta a la corrección ni al desbordamiento.

## 4. Observaciones fuera del ángulo solicitado

- **Bloqueo de compilación de tests (no geometría):** en `src/capture_modes.rs`, los literales de `WindowPickState` en las pruebas `hard_painting_failure_is_not_user_cancellation_without_win32` (`1553-1562`) y `cancellation_clears_pending_selection_and_marks_done_without_win32` (`1578-1595`) omiten los campos `facts` y `fully_painted` (struct en `722-736`). Tal como está, `cargo test` no compilaría (E0063) y **no podrían ejecutarse las pruebas de geometría** de este módulo. Existe ya un helper `test_state()` (`1414-1427`) que sí incluye ambos campos y podría reutilizarse. Confirmado por lectura estática; no ejecuté `cargo` según instrucciones.
- `src/capture.rs:426-427`: `let width_i64 = i64::from(width); let _ = width_i64;` es código muerto (posible aviso de lint), sin impacto.
- `src/capture.rs:1645`: el `Result` de `darken_dib_bits` se descarta con `unsafe { ... };`; en la práctica solo fallaría por overflow o puntero nulo ya imposibles aquí, así que la atenuación se aplica o el fotograma queda sin atenuar, sin efecto geométrico.

## 5. Límites de esta revisión

- Revisión **estática y de solo lectura**; no se ejecutó `cargo`, ni pruebas, ni capturas reales. Las garantías de no-desbordamiento se apoyan en el análisis de tipos y en los invariantes de presupuesto (`MAX_SNAPSHOT_BYTES`) y de DPI/px físicos, no en ejecución.
- No se revisaron semántica de parpadeo, reentrancia Win32, teardown ni mensajes, salvo donde tocan geometría.
- Las referencias de línea corresponden al estado del árbol leído en la fecha indicada; pueden desplazarse tras futuras ediciones.
- Ningún hallazgo de este informe implica corrupción de memoria; H-01, H-02, H-04 y H-05 son riesgos de robustez, latencia o recursos, y H-03 es cosmético.
