# RG-02 — Pruebas deterministas del recuadro (vectores T-1…T-8 de REG-01)

- **Worker:** RG-02. Encargo del hub; modelo `opencode-go/deepseek-v4.1-flash`.
- **Fecha:** 2026-12-08.
- **Archivo editable usado:** solo `src/capture_modes.rs` (únicamente su
  `#[cfg(test)] mod tests`; no se tocó código de producción). Informe en este
  archivo.
- **No tocados:** `capture.rs`, `platform.rs`, `ui.rs`, `view.rs`, `main.rs`,
  `Cargo.toml`, `clipboard.rs`, `batch.rs` ni ningún documento salvo este
  informe. Sin dependencias nuevas, sin hilos nuevos, sin ventanas, sin entrada
  sintética, sin portapapeles real, sin registro.
- **Regla de evidencia:** distingo lo que ejecuta una prueba real, lo que es un
  escaneo estructural del código y lo que sigue sin evidencia.

## 1. Qué se añadió

13 pruebas nuevas en `src/capture_modes.rs` (bloque `#[cfg(test)] mod tests`,
líneas ~2270–2880 de las 2880 del archivo). El módulo `capture_modes` es hijo de `capture`, así que las
pruebas reutilizan **la implementación de producción** (`drag_outcome`,
`selection_rect_client`, `crop_bgra_to_rgba`, `crop_dib_bgra_to_rgba`,
`region_from_outcome`, `mask_monitor_holes`, `virtual_screen_has_holes`,
`Dib::new_blank`, `bitmap_info`) en lugar de duplicarla.

| Prueba (línea) | Vector | Qué demuestra |
|---|---|---|
| `t1_single_pixel_drag_is_cropped_to_exactly_one_pixel` (2327) | REG-01 T-1 / encargo «1×1» | `drag_outcome` con ancla/release de 1 px → `Selected(r(1,1,2,2))`, en orden y en orden inverso; `crop_bgra_to_rgba` devuelve exactamente 4 bytes; esquina inferior derecha; y `region_from_outcome` produce `Region` 1×1 con esos bytes. |
| `t2_one_pixel_selection_at_virtual_edges_and_seam` (2364) | REG-01 T-2 / «clamp en bordes» | Origen virtual `(-1920,0)`: primer píxel, último píxel, 2×1 cruzando el *seam* en x=0, ancla fuera del escritorio (clamp sin desplazar) y arrastre que sale por abajo-derecha (mismo último píxel). Se comprueba que cada rect es un recorte válido de 3840×1080. |
| `t3_mixed_dpi_layout_keeps_physical_bounds` (2399) | REG-01 T-3 | `desktop_rect_from_metrics(-3840,-240,5760,2160)` y `rect_from_exclusive(-3840,-240,1920,1920)` coinciden en `ScreenRect{-3840,-240,5760,2160}`; `checked_output_dimensions` devuelve el tamaño físico para `scale_factor` 1.0 / 1.5 / 2.0. |
| `t4_dpi_awareness_check_is_fail_closed_in_all_five_modes` (2434) | REG-01 T-4 (parcial) | **Escaneo estructural** (ver §7): una sola `ensure_per_monitor_v2`, comparación contra PMv2 del contexto actual y del posterior, mensaje de error único, `Region` propaga `Err`, y los 4 modos explícitos usan `ensure_per_monitor_v2()?` (regresión D-01). No ejecuta Win32. |
| `t5_png_of_the_production_crop_decodes_to_identical_pixels` (2480) | REG-01 T-5 (mitad PNG) | Recorte real (arrastre inverso) → PNG con el mismo `PngEncoder`/`Rgba8` que `batch::Store::record` → decodificación byte a byte igual; los píxeles decodificados conservan las coordenadas **de origen** (anti-tautología) y alfa 255. |
| `t6_reverse_drag_with_release_outside_is_clamped_not_shifted` (2505) | «arrastre inverso con release fuera del recorte» | Release muy fuera por arriba-izquierda y por abajo-derecha: el rect se recorta al snapshot, sin traslación; primer/último píxel del PNG son los del borde correspondiente. |
| `t7_monitor_hole_between_frames_is_opaque_black_and_selectable` (2535) | «huecos» (lectura A: hueco entre monitores) | DIB 12×6 con dos monitores y un hueco de 2 px de ancho entre ellos: `virtual_screen_has_holes` lo detecta, `mask_monitor_holes` lo pinta negro opaco **antes** de recortar, y la selección puede incluir el hueco; los píxeles vecinos conservan el patrón (no hay corrimiento). |
| `t8_release_not_last_move_is_the_rectangle_that_gets_cropped` (2588) | «huecos» (lectura B: último frame pintado ≠ release) | El rect que se recorta es el del **release**, no el del último `WM_MOUSEMOVE`; se demuestra que ambos rects difieren y que el recorte sigue al release. |
| `t9_degenerate_zero_width_or_height_selection_yields_no_image` (2610) | «selección degenerada 0 px» | Arrastres de 5×0 y 0×3, y arrastres totalmente fuera (clamp a extensión 0) → `Cancelled`; el recorte rechaza rects vacíos; `Selected(empty)` es `Err`, nunca un `Region` 0×0. |
| `t10_dpi_scale_factors_never_rescale_the_same_synthetic_dib` (2650) | «DPI 1.0/1.5/2.0 sobre el mismo DIB» | El mismo DIB y el mismo rect producen bytes idénticos con 1.0/1.5/2.0; el tamaño lógico sí cambia (se comprueba que difiere), el físico no. Además comprueba que ni `capture.rs` ni `capture_modes.rs` (código de producción) contienen `scale_factor`, `GetDpiForMonitor`, `GetSystemMetricsForDpi`, `as f32` ni `as f64`. |
| `t11_padded_stride_snapshot_is_rejected_not_misread` (2700) | «snapshot con stride/padding ≠ width*4» | El snapshot es DIB 32 bpp top-down (`bitmap_info(w,-h)`: `biBitCount=32`, `biHeight=-h`, `BI_RGB`) ⇒ stride **exactamente** `width*4`; un buffer con padding sobrante o truncado se rechaza con `width*height*4` en el error (no se lee mal); la fila `y` empieza en `y*width*4`. |
| `t12_single_production_crop_route_and_png_file_roundtrip` (2732) | Tarea 2 del encargo | Una sola implementación de recorte (`fn crop_bgra_to_rgba(` aparece 1 vez en `capture.rs` y 0 en `capture_modes.rs`; `capture_screen_rect` llama `super::crop_dib_bgra_to_rgba`), y el mismo rect por los tres puntos de entrada (`region_from_outcome`, `crop_dib_bgra_to_rgba`, `crop_bgra_to_rgba`, `crop_rgba`) da bytes idénticos; PNG en memoria **y en archivo temporal** decodificado con `image::open` = mismos píxeles. Incluye una comprobación de sensibilidad: un desplazamiento de 1 px del rect produce bytes distintos. |
| `reg01_t7_real_virtual_rect_matches_monitor_union_probe` (2804) | REG-01 T-7 | **Opt-in (`#[ignore]`)**: lee `SM_*VIRTUALSCREEN` y `EnumDisplayMonitors` en el contexto actual y, solo en su hilo (restaurado antes de cualquier `assert`), en PMv2; imprime ambos y comprueba `SM_* == caja envolvente de monitores` en cada contexto. No lee píxeles, no abre ventanas, no mueve el ratón. |

### Mapeo con los ocho vectores del encargo

| Vector del encargo | Dónde queda cubierto |
|---|---|
| Origen negativo | `t1`, `t2`, `t3`, `t5`, `t6`, `t7`, `t12` (de extremo a extremo, no solo aritmética) |
| Arrastre inverso con release fuera del recorte | `t6` (y `t1`/`t8` en orden inverso) |
| Huecos entre frames | `t7` (hueco entre monitores) **y** `t8` (release ≠ último frame pintado); la frase es ambigua y se cubren las dos lecturas |
| Clamp en bordes de monitor | `t2` (bordes del escritorio virtual/seam), `t6` (bordes del snapshot) |
| Selección 1×1 | `t1`, `t2` |
| Selección degenerada (0 px de ancho/alto) | `t9` |
| DPI lógico↔físico con `scale_factor` 1.0/1.5/2.0 sobre el mismo DIB | `t3`, `t10` |
| Snapshot con stride/padding ≠ `width*4` | `t11` (se demuestra que el pipeline **solo** acepta 32 bpp sin padding y rechaza lo demás; el padding de 4 bytes por fila existe únicamente en el `CF_DIB` de 24 bpp de `clipboard.rs`) |

## 2. Resultados reales (comandos y cifras de esta sesión)

Ejecutados en `C:\Users\Usuario\Desktop\capturador` con
`C:\Users\Usuario\.cargo\bin\cargo.exe` (no está en `PATH` de esta shell).

| Comando | Resultado |
|---|---|
| `cargo test --locked capture::` **antes** de mi cambio | `89 passed; 0 failed; 0 ignored` |
| `cargo test --locked capture::` **después** | **`101 passed; 0 failed; 1 ignored`** (89 + 12 que corren + 1 opt-in ignorada) |
| `cargo check --locked` | OK (`Finished dev profile`), 128 warnings preexistentes, 0 errores |
| `cargo test --locked` (suite completa, después) | **`571 passed; 0 failed; 3 ignored`** |
| `cargo test --locked reg01_t7_real_virtual_rect -- --ignored --nocapture` | `1 passed` (sonda opt-in, ver §3) |

- `capture_modes::tests` pasa de **25 a 38** pruebas (`#[test]`), todas verdes.
- La suite completa no la ejecuté antes de mi cambio. REG-01 midió 516/516 con
  otro estado del árbol; en mis dos últimas ejecuciones dio **536/0/3** y
  **571/0/3**: el árbol crece porque otros workers añaden pruebas en paralelo
  (el filtro de `capture::` pasó de 437 a 472 pruebas ajenas entre ambas
  ejecuciones). Mis 13 pruebas explican 13 de esa diferencia; ninguna falla, así
  que no hay nada que atribuir.
- `cargo build` no se usó (hay una instancia de la app en ejecución; no la cerré).

## 3. Evidencia real de DPI en este equipo (sonda T-7)

Salida literal de la sonda en este hardware (solo lectura de métricas):

```
antes: SM_*VIRTUALSCREEN = (0,0) 4114x1234
antes: monitor = (0,0) 2194x1234
antes: monitor = (2194,0) 1920x1080
PMv2:  SM_*VIRTUALSCREEN = (0,0) 7680x2160
PMv2:  monitor = (0,0) 3840x2160
PMv2:  monitor = (3840,0) 3840x2160
```

Lectura (hechos y una deducción marcada):

- **Hecho:** el mismo escritorio se reporta como **4114×1234** en el contexto
  previo y **7680×2160** en PMv2. Eso es exactamente la virtualización DPI que
  `ensure_per_monitor_v2` impide capturar: en el contexto no-PMv2 el `BitBlt`
  cubriría ~13 Mpx en vez de ~16,6 Mpx y todo el sistema de coordenadas sería
  lógico.
- **Hecho:** `SM_*VIRTUALSCREEN` coincide con la caja envolvente de
  `EnumDisplayMonitors` en ambos contextos (la aserción de la sonda pasa).
- **Deducción (no medida directamente):** los dos monitores físicos son
  3840×2160 y la relación 3840/2194 ≈ 2194/1234 ≈ 1,75 y 3840/1920 = 2,0, lo
  que corresponde a escalas del 175 % y 200 %. Es una inferencia a partir de
  las dos lecturas; no se ha leído ninguna configuración de Windows.

## 4. Ruta de producción única (tarea 2 del encargo)

Evidencia doble en `t12`:

1. **Estructural** (sobre el código fuente, sin ejecutar Win32):
   `capture.rs` define `fn crop_bgra_to_rgba(` una sola vez y
   `fn crop_rgba(` una sola vez (este segundo es solo un helper de test que
   delega); `capture_modes.rs` no define ningún recorte y llama exactamente una
   vez a `super::crop_dib_bgra_to_rgba(`, que es el que usa
   `region_from_outcome` en la ruta real de selección.
2. **Comportamental:** para el mismo rect, `region_from_outcome` (ruta de
   selección), `crop_dib_bgra_to_rgba` (DIB→slice), `crop_bgra_to_rgba`
   (slice directa) y `crop_rgba` (helper de test) devuelven **el mismo
   `Vec<u8>`**; el PNG en memoria y el PNG escrito en un archivo temporal y
   releído con `image::open` decodifican **exactamente** esos píxeles. Se añade
   una comprobación de sensibilidad: desplazar el rect 1 px cambia los bytes,
   así que la igualdad byte a byte no es tautológica.

## 5. Correcciones

- **No hubo ninguna corrección en código de producción.** No encontré desfase
  de un píxel ni un clamp incorrecto: `selection_rect_client`, `clamp_rect` y
  `crop_bgra_to_rgba` se comportaron como documentan REG-01 y sus pruebas.
- **Corrección de un vector mío (antes/después, en la prueba, no en el
  producto).** En la primera versión de `t2` escribí
  `at((3839, 1079), (5000, 5000))` esperando `r(3839,1079,3840,1080)`.
  Con `origin = (-1920, 0)`, la coordenada de **pantalla** 3839 es la cliente
  **5759**, fuera del escritorio; la producción devolvió correctamente
  `r(3840,1079,3840,1080)` y la prueba falló (`left: 3840, right: 3840`).
  - Antes: `assert_eq!(at((3839, 1079), (5000, 5000)), rr(3839, 1079, 3840, 1080));` — **incorrecto** (mezclaba pantalla y cliente).
  - Después: `assert_eq!(at((1919, 1079), (5000, 5000)), rr(3839, 1079, 3840, 1080));` — coordenada de pantalla correcta, mismo píxel final.
  - Conclusión: fallo del vector, no del código; no se cambió producción.
- **Formato:** `rustfmt --check src/capture_modes.rs` sigue reportando diffs
  **preexistentes** en líneas 125, 137, 318, 916, 1268, 1434, 2026–2053 y 2126
  (imports y cuerpos anteriores a este worker). No reformateé el archivo para
  no generar ruido; mis líneas nuevas sí son `rustfmt`-limpias (no aparecen en
  el informe de diffs).

## 6. Lo que estas pruebas **no** demuestran

- No ejecutan Win32: `t4` comprueba la **estructura** del chequeo PMv2, no la
  awareness real del hilo de captura. `t3`/`t10` documentan «1 px = 1 px», pero
  no pueden detectar por sí solas una virtualización DPI del proceso.
- No hay `BitBlt` real: contenido ocluido, DRM/protegido, HDR, RDP,
  fullscreen-exclusive y la secuencia hide→`DwmFlush`→snapshot siguen sin
  evidencia automática (solo manual).
- No se prueba la transacción real del portapapeles (guard de secuencia,
  `EmptyClipboard`, aceptación de los 7 formatos, pegado en otra app).
- `t10` es sensible a texto: si `capture.rs`/`capture_modes.rs` introdujeran
  más adelante un `as f32` legítimo (p. ej. en el feedback visual), la prueba
  fallaría y habría que revisar el caso, no «arreglarlo» a ciegas.

## 7. Bloqueos y propuestas (archivos con otro dueño)

1. **T-4 completo (decisión pura de DPI) — `src/capture.rs:1271-1302`.**
   Propuesta mínima: extraer
   `fn dpi_outcome(current_is_pm_v2: bool, after_attempt_is_pm_v2: bool) -> Result<(), String>`
   y usarla en `ensure_per_monitor_v2`; prueba `(true,false) → Ok`,
   `(false,true) → Ok`, `(false,false) → Err` con «DPI-aware por monitor».
   Mientras tanto, `t4` es un escaneo estructural y se romperá si ese archivo
   se reformatea; conviene sustituirlo por la prueba pura al refactorizar.
2. **`platform.rs:30` ignora el retorno de `SetProcessDpiAwarenessContext`**
   (G-02): el único respaldo es la comprobación del hilo. Propuesta (dueño
   ACT-01): capturar el `BOOL` de retorno y, si falla, dejar que
   `ensure_per_monitor_v2()` decida con su `Err` actual, sin cambiar el flujo.
3. **T-5 (mitad DIB), T-6 y T-8 — `src/clipboard.rs`.** No son accesibles desde
   `capture_modes` (`dib` es `fn` privada en `clipboard.rs:268`,
   `transfer` en `:396` y `Memory::from_dib` en `:88`). Propuestas concretas
   para el dueño de ese archivo:
   - T-6: `transfer(null_mut(), 1, [(1, "X", Memory::new(&[0u8]).unwrap())])`
     debe devolver `Err` con «ventana propietaria»; el guard está en
     `clipboard.rs:401-406`, **antes** de `OpenClipboard` (`:413`), así que no
     toca el portapapeles real.
   - T-5: grabar un `rgba` 3×2 con `Store` (directorio temporal propio) y
     comparar `dib(3,2,&decodificado,false/true)` con `dib(3,2,&rgba,...)`,
     más offsets explícitos (offset 40/43/46/52 en `CF_DIB`, 124 en V5).
   - T-8: extraer de `publish` (`:293-344`) un helper `#[cfg(test)]` que
     construya los arrays `(formato, bytes)` sin `OpenClipboard`; comprobar que
     el PNG del formato `PNG` es idéntico al archivo y que los DIB
     corresponden al PNG decodificado.

## 8. Qué debe validar el usuario manualmente

En este equipo hay dos monitores 4K a escalas distintas (≈175 % y ≈200 %), que
es justo el caso de riesgo:

1. **Impr Pant** con una ventana de tamaño conocido: un rectángulo de 100×100 px
   físicos debe salir como 100×100 px en el PNG (ni 57×57 ni 200×200).
2. **Arrastre cruzando el *seam*** de x = 3840 (del monitor 1 al 2): el borde
   del PNG debe coincidir exactamente con el borde dibujado, sin escalado ni
   desplazamiento de 1 px.
3. **Arrastre de 1 px** real (clic y mover 1 px) → PNG de 1×1 (checklist de
   `docs/pruebas.md:50`; el vector automático ya cubre el camino aritmético).
4. **Release fuera de pantalla**: arrastrar más allá del borde inferior derecho;
   el PNG debe terminar exactamente en el último píxel.
5. **Contraste visual fino**: seleccionar texto pequeño y comparar el PNG con lo
   que se veía en el overlay (un desfase de 1 px se nota ahí, no en las pruebas).
6. **Portapapeles real**: pegar (Ctrl+V) en Paint/Word y comprobar tamaño y
   contenido (G-04 sigue sin evidencia automática).
7. **F1-01 (parpadeo)** sigue abierto: estas pruebas no lo tocan.

## 9. Resumen (10 líneas)

1. Añadí 13 pruebas deterministas en `src/capture_modes.rs` (25 → 38 en el
   módulo), reutilizando la implementación de producción de `capture`, sin
   duplicar recorte, sin ventanas, sin entrada sintética, sin portapapeles y sin
   dependencias nuevas.
2. Cubren los ocho vectores del encargo y T-1/T-2/T-3/T-5(PNG)/T-7 de REG-01:
   1×1, bordes/seam, arrastre inverso con release fuera, huecos (monitores y
   release≠último frame), clamp, selección degenerada, DPI 1.0/1.5/2.0 y
   stride/padding.
3. La prueba de ruta única demuestra, estructural y comportamentalmente, que el
   recorte es `crop_bgra_to_rgba` y que el PNG (memoria y archivo, `image`)
   decodifica exactamente los píxeles capturados, con comprobación de
   sensibilidad a 1 px.
4. **No hubo correcciones en producción:** no apareció ningún desfase ni clamp
   incorrecto; el único fallo fue un vector mío mal planteado (coordenada de
   pantalla vs cliente), corregido en la prueba y documentado.
5. Verificación real: `cargo check --locked` OK; `cargo test --locked capture::`
   **101 passed / 0 failed / 1 ignored** (antes 89/0/0); suite completa
   **571 passed / 0 failed / 3 ignored** (536 en la ejecución anterior; el
   árbol crece por otros workers, 0 fallos en ambas).
6. La sonda opt-in midió este equipo: no-PMv2 4114×1234 frente a PMv2
   7680×2160 con dos monitores 3840×2160 — evidencia directa de la
   virtualización DPI que el chequeo PMv2 evita.
7. T-4 completo, T-5 (DIB), T-6 y T-8 quedan **bloqueados por propiedad de
   archivo** (`capture.rs:1271-1302`, `clipboard.rs:88/268/293-344/396-413`),
   con propuesta mínima escrita en §7 para el dueño.
8. Siguen sin evidencia automática el `BitBlt` real (oclusión, DRM, HDR, RDP),
   la transacción de portapapeles y el desfase de `GetCursorPos` frente al
   `lParam` (G-06).
9. R-01b no debe cerrarse con esto: aporta la parte determinista de contenido y
   DPI de métricas, no la captura física ni la interacción real.
10. Pendiente humano: los siete puntos de §8, sobre todo el arrastre a través
    del *seam* y la captura real a 175 %/200 %.