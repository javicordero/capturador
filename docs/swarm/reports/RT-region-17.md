# RT-region-17 - Revisión de color/alfa en `src/capture.rs`

Estado: **completado (solo lectura)**. No se editó `src/capture.rs` ni ningún otro archivo de
código; no se ejecutó `cargo` ni ninguna prueba. Este informe es el único archivo creado.

Alcance: exclusivamente el ángulo **color/alfa** de `src/capture.rs`: conversión BGRX->RGBA
(orden de canales y `alpha = 255`), `BI_BITFIELDS`/máscaras en DIBV5, `LCS_sRGB`,
composición del atenuado (`dim_channel`) y opacidad del `Region` devuelto. No se revisaron
geometría, DPI, reentrancia, teardown, memoria ni rendimiento salvo donde tocaban el color.

Snapshot revisado: `src/capture.rs`, SHA-256
`7128F04BE016E417F56C3E6EBE2A6E4687BE6000D3DACD130763716218478C1E`, 2482 líneas,
mtime 2026-12-08 00:03:13 (local). El archivo **estaba siendo modificado durante la revisión**
(ver "Notas de coordinación"); todas las líneas citadas corresponden a ese snapshot.

## Resumen de hallazgos

| id | severidad | tipo | ubicación | resumen |
|---|---|---|---|---|
| H-01 | info | confirmado | `capture.rs:499-551` (mapa `543-546`), test `2089-2115` | BGRX->RGBA correcto: R<-byte2, G<-byte1, B<-byte0, A=255 siempre; sin premultiplicar; top-down conservado. |
| H-02 | info | confirmado | `capture.rs:701-721`, `806`; contraste `clipboard.rs:104-173` | `capture.rs` no usa `BI_BITFIELDS` ni DIBV5 (crea `BI_RGB` 32 bpp); no hacen falta máscaras porque GDI convierte en `BitBlt`. Entrega a DIBV5 verificada: máscaras de `clipboard.rs` coherentes con el orden RGBA de `capture.rs`. |
| H-03 | bajo | hipotético | `capture.rs:1186-1199` (alfa del DIB original); `439`, `586` | El alfa del DIB **original** no se fuerza a 255 (solo el atenuado y los huecos). Depende del comportamiento documentado de `BitBlt` (ignora alfa en `BI_RGB`). Si algún driver o sesión fuese "alpha-aware", el interior de la selección podría verse transparente o negro en la previsualización. |
| H-04 | info | confirmado | `capture.rs:553-558`, `560-591`, `1629-1655` | Atenuado = multiplicar B,G,R por 45/100 con truncamiento, equivalente a un velo negro al 55 % en espacio sRGB; se aplica tras copiar y tras enmascarar huecos; alfa 255. Error de cuantización <=1 LSB (255->114). |
| H-05 | bajo | confirmado (ya corregido) | `capture.rs:1655` | En una lectura intermedia de la revisión, el `Result` de `darken_dib_bits` se ignoraba; en el snapshot actual se propaga con `?`. Sin acción; se registra por trazabilidad de versiones. |
| H-06 | bajo | confirmado | `capture.rs:502-518` vs test único `2089-2115` | El camino de error de `crop_dib_bgra_to_rgba` (rect vacío, fuera de rango, bits nulos) no tiene pruebas; solo se prueba el camino feliz. |
| H-07 | info | confirmado | `capture.rs:53-54`, `709`; `clipboard.rs:154` | Sin gestión de color: no hay `SetICMMode` ni `LCS_*` ni perfil ICM. La salida son valores del framebuffer (SDR) y los consumidores la **etiquetan** `LCS_sRGB` sin convertir. HDR y perfiles no sRGB quedan etiquetados sRGB. Limitación ya documentada. |
| H-08 | info | confirmado | `capture.rs:1186-1213`, `1236`, `1270`, `1284`; salida `1870` | Borde blanco de 1 px y caja de etiqueta negra se pintan **encima** de píxeles seleccionados en la previsualización; la salida se recorta del original y no los contiene. Solo afecta a lo que ve el usuario, no a los píxeles devueltos. |
| H-09 | info | confirmado | `batch.rs:148-149`, `ui.rs:346-350`, `clipboard.rs:166-169` | Contrato de opacidad respetado aguas abajo: el `rgba` se guarda como PNG `Rgba8` y se publica con alfa 255; nadie reinterpreta los bytes como BGRA. |

No hay hallazgos de severidad media/alta en este ángulo.

## Detalle por hallazgo

### H-01 - Conversión BGRX->RGBA (confirmado, sin defecto)

- El DIB lo crea el propio módulo con `bitmap_info(width, -height)` (`capture.rs:804`): 32 bpp,
  `BI_RGB` (`709`), altura negativa = top-down (`706`). Con `BI_RGB` de 32 bpp el orden en
  memoria es **B, G, R, X**; `BitBlt` del DC de pantalla a ese DIB convierte al formato destino.
- `crop_dib_bgra_to_rgba` recorre solo el rectángulo seleccionado y escribe
  `R = s[2]`, `G = s[1]`, `B = s[0]`, `A = 255` (`543-546`). Índices de fila y columna y
  `stride = ancho*4` correctos (`520-548`); no hay copia de fotograma completo.
- La prueba `crop_dib_bgra_to_rgba_crops_and_converts_only_selection` (`2089-2115`) rellena el
  DIB con B=x, G=y, R=x+y y **X=0**, y verifica píxeles concretos y que todo alfa es 255
  (`2110-2114`). Es exactamente la comprobación de orden de canales y de que el byte X de
  entrada se ignora.
- No hay premultiplicación (irrelevante con A=255) ni escalado (`SRCCOPY` en captura y pintado).
  El contrato del tipo `Region` en `148` (`len == width*height*4`, alfa 255) se cumple.
- `rgba_to_bgra` y `bgra_to_rgba` (`593-622`) son `#[cfg(test)]`: **ninguna ruta de producción
  emite BGRA**.

### H-02 - `BI_BITFIELDS`/DIBV5: no aplica en captura, y la entrega es coherente (confirmado)

- `capture.rs` **no** crea DIBV5 ni usa máscaras: `bmiColors` es un `RGBQUAD` a cero y
  `biCompression: BI_RGB` (`701-721`). Como el formato destino se fija en el `CreateDIBSection`
  (`806`), las máscaras del origen (pantalla) no intervienen: GDI convierte al vuelo. Por tanto,
  no hay máscara que leer en `543-546` y no existe el defecto clásico de asumir BGRX con
  `BI_BITFIELDS`.
- Contraste con el consumidor DIBV5 (solo lectura; `clipboard.rs` es de R-02): la cabecera V5
  declara `BI_BITFIELDS` (`clipboard.rs:149`) con máscaras R=`0x00FF0000`, G=`0x0000FF00`,
  B=`0x000000FF`, A=`0xFF000000` (`150-153`) y `bV5CSType = LCS_sRGB` (`154`). En little-endian
  esas máscaras implican bytes en memoria **B, G, R, A**; `clipboard.rs:166-169` escribe
  justamente `[in[2], in[1], in[0], 255]`, es decir, B,G,R,A a partir del RGBA de `capture.rs`.
  **No hay intercambio R/B** en la entrega. `CF_DIB` de 24 bpp descarta el alfa (`125`, `166`),
  admisible porque la imagen es opaca.
- Conclusión: no falta soporte de máscaras en `capture.rs`; sí conviene dejar escrito que
  cualquier cambio futuro a `CreateDIBSection` con `BI_BITFIELDS` obligaría a leer las máscaras
  en la conversión.

### H-03 - Alfa del DIB original sin forzar (hipotético, bajo)

- Se fuerza X/alfa a 255 en los huecos de monitor (`439`) y en el DIB atenuado (`586`), pero no
  en el resto del DIB **original**. El interior de la selección se pinta con `BitBlt` desde
  `original_dc` (`1186-1199`), por lo que depende de que GDI ignore el byte X.
- Comportamiento documentado de GDI para `BI_RGB`: `BitBlt` no mezcla ni interpreta el alfa; la
  ventana tampoco es `WS_EX_LAYERED` (`WS_POPUP` con `WS_EX_TOPMOST | WS_EX_TOOLWINDOW`), así
  que DWM la compone como opaca. **No se confirma defecto** con la documentación; solo sería
  visible si un driver o una sesión remota o híbrida tratase el blit como alpha-aware.
- Mitigación opcional y barata si el hub quiere eliminar la dependencia: recorrer el DIB original
  una vez tras la captura (o integrarlo en el recorrido de `mask_monitor_holes`) para fijar
  `bits[3] = 255`; coste: una pasada completa adicional, sin cambios en la salida.

### H-04 - Composición del atenuado (confirmado, sin defecto)

- `DIM_PERCENT = 45` (`554`); `dim_channel(v) = v * 45 / 100` con truncamiento entero (`556-558`).
  `darken_dib_bits` recorre B,G,R y fija X=255 (`579-589`), sin allocar.
- Orden real: `BitBlt` original->dimmed (`1632-1644`), `GdiFlush` (`1645`), atenuado in situ
  (`1655`). Los huecos de monitor ya se enmascararon **antes** en el original (`966`), así que
  el negro de hueco (0) sigue negro tras multiplicar.
- Matemáticamente equivale a componer un velo negro con opacidad 0,55 sobre la imagen
  (resultado = 0,45*canal) en espacio **codificado sRGB**, que es lo habitual en una UI; no es
  una mezcla en espacio lineal (no se pide). El truncamiento introduce un error <=1 LSB
  (255->114) y el mismo factor en los tres canales, por lo que no hay desplazamiento de tono
  apreciable. No es defecto.
- `2097-2100` y `2118-2129` cubren el alfa forzado y el factor (100->45). `2472` reutiliza la
  expresión del propio `dim_channel` (redundante), pero `2473` sí fija el factor.
### H-05 - `Result` de `darken_dib_bits` (bajo, ya corregido en el snapshot)

- Lectura intermedia durante la revisión: `unsafe { darken_dib_bits(...) };` sin `?`; un fallo
  habría mostrado el fotograma **sin atenuar** en vez de devolver `Err`.
- Snapshot actual (`1655`): `unsafe { darken_dib_bits(dimmed_dib.bits, width, height)? };`
  con comentario explícito (`1652-1654`) y prueba de error (`2132-2139`). Doy el punto por
  cerrado; lo dejo escrito porque confirma que el archivo cambió mientras lo leía.

### H-06 - Cobertura del camino de error de la conversión (bajo)

- `crop_dib_bgra_to_rgba` valida rect vacío, fuera de rango y bits nulos (`502-518`) y desbordes
  (`524-527`), pero solo existe la prueba del camino feliz (`2089-2115`). No hay pruebas de
  rechazo equivalentes a las de `crop_rgba` (`2182-2196`).
- No es un defecto de color; es cobertura (territorio de R-05 o del dueño del archivo).

### H-07 - `LCS_sRGB` y gestión de color (info, limitación documentada)

- `capture.rs` no fija espacio de color: no hay `SetICMMode`, ni `LCS_*`, ni perfil asociado al
  DC de pantalla o al DIB (`bitmap_info`, `701-721`). El DC `DISPLAY` se crea sin perfil (`744`).
- Resultado: se devuelven los valores del framebuffer SDR tal cual; `clipboard.rs:154` los
  **etiqueta** como `LCS_sRGB` sin conversión. En monitores con perfil no sRGB o con contenido
  HDR (que Windows entrega tone-mapped a GDI), la etiqueta sRGB es una convención, no una
  garantía colorimétrica. Coincide con lo declarado en `53-54` ("no colour management, HDR");
  no es defecto, pero conviene que sea una decisión explícita y no un detalle implícito.

### H-08 - Previsualización con borde y etiqueta sobre la selección (info)

- Tras pintar el marco atenuado y el interior desde el original (`1149-1213`), se dibuja
  `FrameRect` blanco de 1 px **dentro** de la selección (`1236`) y la etiqueta con fondo negro
  (`1284`), que puede quedar dentro del área (`1270`, `r.top + 4` cuando no hay sitio arriba).
- La salida se recorta del **original** (`1870`), no del DC de la ventana: ni borde ni etiqueta
  contaminan los píxeles devueltos (confirmado por código). Es un tema de fidelidad visual del
  selector (el usuario ve 1 px de borde y, a veces, la caja tapando píxeles que sí se capturan),
  no de color del output.

### H-09 - Opacidad del output respetada por los consumidores (info)

- `ui.rs:346-350` pasa `region.rgba` a `Store::record`, que codifica PNG como
  `ExtendedColorType::Rgba8` directamente (`batch.rs:148-149`), y `clipboard.rs:166-169` fuerza
  255 en el alfa del DIBV5. Ningún consumidor interpreta los bytes como BGRA. El contrato
  `alpha = 255` de `148` se sostiene aguas abajo sin conversiones adicionales.

## Verificación realizada

| comprobación | método | resultado |
|---|---|---|
| Orden R/G/B y alfa del output | lectura de `543-546` + test `2089-2115` (X de entrada = 0) | correcto |
| Longitud `width*height*4` y recorte exacto | `520-528`, `535-548`, contrato `148`; consumidores `batch.rs:148-149` | correcto |
| Top-down | `biHeight` negativo `706`, `bitmap_info(width, -height)` `804`, filas `535-548` | correcto |
| DIB de captura es `BI_RGB` 32 bpp | `701-721`, `806` | correcto; máscaras no aplican |
| Coherencia con DIBV5 (máscaras y LCS) | lectura de `clipboard.rs:104-173` (R-02, solo lectura) | coherente (BGRA en memoria <-> máscaras; captura entrega RGBA) |
| Atenuado 45 % y alfa 255 | `553-558`, `579-589`, `1629-1655`; tests `2118-2129`, `2469-2475` | correcto |
| Ausencia de gestión de color | búsqueda de `SetICMMode`, `LCS_` y `BI_BITFIELDS` en `capture.rs` (0 coincidencias) | confirmado; limitación documentada |

No se compiló ni se ejecutó nada: sin `cargo`, sin runtime, sin Windows real. La verificación es
estática (código, pruebas existentes y consumidores leídos).

## Límites de esta revisión

1. Solo lectura estática; no hay reproducción en Windows ni medición de color en pantalla.
   H-03 y H-07 no se pueden confirmar ni descartar empíricamente sin runtime.
2. `src/capture_modes.rs` no se revisó (fuera del encargo); podría contener rutas de color para
   otros modos de captura.
3. `clipboard.rs` se leyó solo para contrastar la entrega RGBA/DIBV5; es propiedad de R-02 y no
   se edita desde esta tarea. No se auditaron allí más aspectos que las máscaras, `LCS_sRGB` y
   el orden de bytes.
4. El archivo cambió durante la revisión (mtime 00:03:13). Si el hub sigue aplicando correcciones
   a `capture.rs`, los números de línea pueden desplazarse: usar el SHA-256 citado y los anclajes
   por nombre de función (`crop_dib_bgra_to_rgba`, `dim_channel`, `darken_dib_bits`,
   `bitmap_info`).

## Bloqueos y decisiones para el hub

1. **H-03 (decisión)**: decidir si se fuerza el byte X del DIB original a 255 para no depender
   del comportamiento de `BitBlt`, o si se acepta la dependencia documentada. Recomendación:
   aceptar y documentarlo (coste cero) salvo que aparezca un caso real; la alternativa es una
   pasada completa adicional por captura.
2. **H-07 (decisión de producto)**: confirmar que "framebuffer SDR etiquetado sRGB sin
   conversión" es aceptable para monitores con perfil no sRGB y para HDR. Si no, hace falta una
   tarea de gestión de color (fuera de `capture.rs`).
3. **H-06 (cobertura)**: decidir si se añaden pruebas de error de `crop_dib_bgra_to_rgba`
   (dueño de `capture.rs` o R-05); no es un defecto funcional.
4. **H-02 (contrato)**: dejar constancia de que `capture.rs` garantiza RGBA opaco y de que el
   DIBV5 de `clipboard.rs` debe mantener las máscaras BGRA coherentes. Ningún cambio necesario
   hoy en ninguno de los dos.

## Notas de coordinación

- Al inicio de la revisión, una lectura intermedia mostró un estado no compilable o antiguo
   (`paint` con dos argumentos y `darken_dib_bits` sin `?`). Una relectura inmediata devolvió
   código coherente y el `?` ya presente: **el archivo se estaba editando** (mtime 23:47:12 y
   después 00:03:13). No concluyo nada de aquel estado transitorio; todo el informe se refiere al
   snapshot con SHA-256 `7128F04B...478C1E`.
- Sugerencia al hub: si va a consolidar, fijar el hash de `capture.rs` al cerrar R-01 y pedir la
   comprobación de color contra ese hash; este informe no debe tomarse como válido para una
   versión posterior sin re-verificar `543-546`, `709` y `1655`.

