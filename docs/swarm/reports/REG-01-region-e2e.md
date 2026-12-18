# REG-01 - Auditoría E2E del recuadro: selección → recorte → RGBA → PNG → portapapeles

- **Worker:** REG-01 (solo lectura). Encargo del hub; modelo `opencode-go/deepseek-v4.1-flash`.
- **Fecha:** 2026-12-08 ~22:00 (hora local).
- **Alcance:** flujo de `CaptureMode::Region` de extremo a extremo y caso DPI mixto. No se editó ningún fuente ni se ejecutó la app, ni se automatizó entrada. El único archivo escrito es este informe.
- **Método:** lectura estática de `src/capture.rs`, `src/capture_modes.rs`, `src/ui.rs`, `src/batch.rs`, `src/clipboard.rs`, `src/platform.rs`; contraste con `docs/plan.md`, `docs/pruebas.md`, `docs/fase-1.md`, `docs/swarm-status.md` y los informes RT-region-*/W2-capture-diag. Intentos de verificación con `cargo` (resultado en §7).
- **Criterio de evidencia:** distingo «cubierto por prueba automática», «cubierto solo manualmente según docs» y «sin evidencia». No doy por resuelto nada que no tenga prueba ejecutada en este árbol.

## 1. Traza real de producción (con `archivo:línea`)

| # | Paso | Evidencia | Detalle |
|---|---|---|---|
| 1 | Disparo | `src/ui.rs:111-112` (`ShortcutAction::Replace/Append`), `src/ui.rs:1452-1454` (panel/bandeja), `src/view.rs:120-129` | `Impr Pant` y `Ctrl+Impr Pant` llaman `start_capture(CaptureMode::Region, …)`. Es el flujo principal; los demás modos son acciones explícitas. |
| 2 | Ocultar superficies propias + flush | `src/ui.rs:1467-1477` (`hide_windows`), `src/ui.rs:1494-1496` (`sync_compositor`), `src/platform.rs:203-222`, `src/platform.rs:304-314` | Se ocultan panel/HUD/galería antes del snapshot y se hace `DwmFlush`; si falla el hide no se captura. |
| 3 | Despacho al worker | `src/ui.rs:1490-1496`, `src/capture_modes.rs:163-165` | Hilo `capturador-capture`; `CaptureMode::Region` delega en `super::select_region()` (sin segunda implementación). |
| 4 | Comprobación PMv2 | `src/capture.rs:2448` → `src/capture.rs:1271-1302` | `ensure_per_monitor_v2()?`: si el contexto del hilo no es `PER_MONITOR_AWARE_V2`, devuelve `Err` (falla cerrado). No intenta convertir DIP→px. |
| 5 | Geometría virtual | `src/capture.rs:2455` (`monitor_rects`), `2464-2471` (`SM_*VIRTUALSCREEN`), `2481-2488` (presupuesto 128 MiB), `2490` (`origin`) | Origen con signo (`i32`), tamaño `u32`, sin truncar a `i16`. |
| 6 | Snapshot | `src/capture.rs:2495` → `1616-1668`; `BitBlt` `1635-1648`, `GdiFlush` `1648`, huecos `1658-1665` → `mask_monitor_holes` `503-537` | Un DIB BGRX top-down del rectángulo virtual completo. Los píxeles no cubiertos por monitor se fuerzan a negro opaco. |
| 7 | Overlay congelado | `src/capture.rs:2549-2583` (copia + atenuado), `2659-2674` (ventana en `origin` con tamaño físico), `2697-2712` (primer frame antes de mostrar), `2720-2737` (mostrar/activar) | Ventana `WS_POPUP` sin borde: cliente = rectángulo virtual; no hay área no-cliente que desplace coordenadas. |
| 8 | Entrada de selección | `src/capture.rs:2249-2262` (`WM_LBUTTONDOWN`, `GetCursorPos` en `2251`), `2263-2298` (`WM_MOUSEMOVE`), `2299-2351` (`WM_LBUTTONUP`, `GetCursorPos` en `2303`) | Ancla y posición actual se guardan en coordenadas **de pantalla** físicas. No se usa `GET_X_LPARAM`/`i16`. |
| 9 | Rectángulo final | `src/capture.rs:1754-1772` (`drag_outcome`) → `410-428` (`selection_rect_client`) → `279-285` (`normalize_rect`) + `288-297` (`clamp_rect`) | Normaliza arrastre inverso, resta `origin` con saturación, recorta a `[0,w]×[0,h]`. El rectángulo del **release** es el que se recorta. Clic sin arrastre = cancelar. |
| 10 | Recorte + RGBA | `src/capture.rs:1693-1705` (`region_from_outcome`) → `562-575` (`crop_dib_bgra_to_rgba`) → `585-642` (`crop_bgra_to_rgba`); canales `635-638`, alfa `639` | **Única** conversión de píxeles de pantalla a RGBA opaco. `Region { width, height, rgba }` con `len == w*h*4`. |
| 11 | Resultado al UI | `src/capture.rs:2841`, `src/ui.rs:1502-1516` | `Ok(None)` no produce imagen; solo `Ok(Some(Region))` continúa. |
| 12 | PNG | `src/ui.rs:1505-1513` → `src/batch.rs:151-192`; encoder `173-174`; `flush`+`sync_all` `176-180` | `Store::record` valida `rgba.len() == w*h*4` (`153-157`) y escribe `RGBA8` con `image::codecs::png::PngEncoder`. |
| 13 | Publicación | `src/ui.rs:1537` → `1600-1618`; `src/clipboard.rs:293-344` | `clipboard::publish` **vuelve a leer y decodificar el PNG** (`302-306`); no usa el `Region.rgba` original. Ese RGBA decodificado alimenta los DIB. |
| 14 | Formatos | `src/clipboard.rs:307-339` | `CF_HDROP`, formato registrado `PNG` (bytes del archivo), `CF_DIBV5`, `CF_DIB`, `Preferred DropEffect`, `CanUploadToCloudClipboard`, `CanIncludeInClipboardHistory`. |
| 15 | Serialización DIB | `src/clipboard.rs:164-264`; cabecera/filas `233-262`; máscaras V5 `240-246` | `CF_DIB` = 24 bpp, filas de abajo arriba con relleno a múltiplo de 4; `CF_DIBV5` = 32 bpp BGRX con alfa 255 y máscaras sRGB. |
| 16 | Transferencia | `src/clipboard.rs:396-454`; `OpenClipboard` `411-421`; guard de secuencia `422-428`; `EmptyClipboard` `431`; `SetClipboardData` `435-445` | Solo eager (cada `HGLOBAL` ya relleno), una sola transacción; si un `Set` falla, error nombrando formatos. |

### Ruta de producción única

- No hay un segundo recorte de píxeles de pantalla: `crop_rgba` (`src/capture.rs:547-558`) es un **helper de test** que convierte RGBA→BGRX y delega en `crop_bgra_to_rgba`; `capture_modes::capture_screen_rect` (`src/capture_modes.rs:351-367`) recorta `(0,0,w,h)` con **la misma** función. El `crop` de `edit_engine.rs`/`editor.rs` es del editor y no toca esta ruta.
- `src/screenshots.rs` solo genera fixtures sintéticos para escenas headless y usa `Store::record`; no captura la pantalla ni es una ruta alternativa de recorte.

## 2. Pruebas existentes y qué comprueban exactamente

Recuento estático en este árbol: **64 `#[test]` en `capture.rs`**, **25 en `capture_modes.rs`** (89 en total), **10 en `clipboard.rs`** (1 `#[ignore]`) y **10 en `batch.rs`**. Ninguna crea ventanas, captura la pantalla, sintetiza entrada ni pulsa teclas (declarado en `capture_modes.rs:120-121`; los tests de `capture.rs` usan DIB de memoria, no el escritorio).

| Área | Pruebas | Qué demuestran | Estado |
|---|---|---|---|
| Normalización y clamp | `normalize_*` (4), `clamp_*` (8) | Arrastre inverso, coordenadas negativas, vacío, bordes, `i32::MIN/MAX` | Automática |
| Selección con `origin` | `selection_with_negative_virtual_origin`, `selection_drag_across_monitor_boundary_negative_to_positive`, `selection_drag_across_vertical_monitors`, `selection_reverse_drag_across_monitors_normalized`, `selection_clamps_outside_virtual_screen_on_all_sides`, `selection_drag_starting_outside_clamps_anchor`, `selection_accounts_for_positive_origin`, `selection_i32_extremes_do_not_overflow`, `selection_monitor_holes_are_geometrically_selectable_area`, `no_i16_truncation_for_large_physical_coordinates` | Traslación pantalla→cliente, normalización, clamp, sin `i16` | Automática (aritmética pura) |
| Decisión del release | `drag_outcome_ignores_stale_releases_and_normalizes_real_drags`, `drawn_selection_matches_the_rectangle_captured_on_release` | `WM_LBUTTONUP` usa el release; clic sin arrastre cancela; si el release difiere del último frame pintado, el rect capturado difiere (documentado) | Automática (aritmética pura) |
| Recorte + canales + alfa | `crop_bgra_to_rgba_crops_and_converts_only_selection`, `crop_bgra_to_rgba_rejects_bad_buffers_and_rectangles`, `crop_pipeline_negative_virtual_origin_reverse_drag_maps_bytes_exactly`, `crop_pipeline_clamps_drag_leaving_the_virtual_desktop`, `crop_full_frame_returns_identical_pixels`, `crop_interior_rect_preserves_rows_and_alpha`, `crop_single_pixel`, `crop_last_row_and_column`, `crop_rejects_empty_rect`, `crop_rejects_out_of_bounds`, `crop_rejects_wrong_source_len`, `crop_simulated_multi_monitor_virtual_desktop_with_negative_origin`, `crop_region_output_len_matches_contract` | Byte a byte: R/G/B desde BGRX, alfa 255, 1×1, última fila/columna, rechazo fuera de rango | Automática |
| Huecos de monitor | `virtual_screen_has_holes_*` (5), `mask_monitor_holes_*` (5), `crop_pipeline_masks_monitor_holes_before_cropping_with_negative_origin` | Detección y pintado negro opaco en coordenadas de pantalla, con origen negativo | Automática |
| Recorte real + PNG | `crop_pipeline_synthetic_dib_negative_origin_reverse_drag_holes_and_png_roundtrip`, `crop_pipeline_clamped_release_and_cancel_through_the_production_path` | DIB 10×8, origen `(-7,-4)`, hueco real, arrastre inverso, `drag_outcome` + `region_from_outcome`, comparación píxel a píxel; PNG con el mismo `PngEncoder`/`Rgba8`, decodificación y **todos los bytes** iguales; `Cancelled/Pending` → `Ok(None)` | Automática |
| Presupuesto / overflow | `snapshot_budget_caps_extreme_virtual_bounds`, `dim_*`, `selection_i32_extremes_*` | Límite 128 MiB, atenuado, sin overflow | Automática |
| Paridad de modos | `contract_variants_are_exactly_the_five_requested_modes`, `exclusive_rect_*`, `output_validation_*`, `virtual_desktop_metrics_*`, `win32_exclusive_rect_conversion_*`, `geometry_never_rescales_for_dpi_and_output_len_matches_rgba_contract` | Geometría física de `ScreenRect`, origen negativo, longitud del contrato | Automática (aritmética pura; **no** ejercita Win32 ni awareness) |
| Portapapeles: DIB/DIBV5 | `dib_is_bottom_up_bgr_and_has_required_headers`, `dib_header_is_a_24_bit_bottom_up_bitmap`, `dib_rows_are_padded_to_a_multiple_of_four_bytes`, `dib_v5_header_has_masks_cstype_and_graphics_intent`, `dib_rejects_pixel_buffers_that_do_not_fit_width_and_height`, `direct_dib_memory_matches_the_vec_builder` | Cabeceras, filas BGR de abajo arriba, relleno a 4 bytes, máscaras V5, alfa 255, rechazo de buffers incompletos | Automática (serializador, no transacción real) |
| Portapapeles: PNG/archivos | `file_memory_matches_the_file_bytes_without_an_intermediate_vec`, `file_list_keeps_order_and_utf16`, `path_text_is_unicode_with_one_path_per_line` | Copia byte a byte del PNG al `HGLOBAL`; `CF_HDROP`/texto UTF-16 | Automática (helpers) |
| PNG del lote | `png_roundtrip_and_no_overwrite` | `Store::record(2,1, [7,0,0,255, 0,7,0,255])` → PNG → decodificación devuelve exactamente esos RGBA | Automática |

## 3. Huecos priorizados (lo que **no** está cubierto)

| ID | Hueco | Evidencia de la ausencia | Prioridad | Estado real |
|---|---|---|---|---|
| G-01 | **DPI mixto 100/150/200 % y coordenadas físicas vs lógicas**: ninguna prueba demuestra que una captura real salga a resolución física. Todas las pruebas «DPI» son aritmética pura con números físicos ya elegidos. | `capture.rs` tests citados; `capture_modes.rs:1815-1829` y `2241-2247`; búsqueda sin `GetDpiForMonitor`/`GetSystemMetricsForDpi` (solo `ensure_per_monitor_v2`). RT-region-02 D-03/D-04/D-08 lo documentan. | **Alta** | Sin evidencia (solo manual) |
| G-02 | **`ensure_per_monitor_v2` no tiene prueba**: ni del camino «ya es PMv2», ni del fallo cerrado. Además `platform.rs:30` ignora el retorno de `SetProcessDpiAwarenessContext`; la comprobación del hilo es la única red. | `capture.rs:1271-1302` sin `#[test]`; `platform.rs:27-31`. RT-region-02 D-02/D-08. | **Alta** | Sin evidencia |
| G-03 | **Cadena `Region.rgba` → PNG grabado → RGBA decodificado → bytes DIB del portapapeles** no se prueba de una pieza. `capture` prueba RGBA→PNG→RGBA; `batch` prueba un PNG 2×1; `clipboard` prueba el serializador con su propio patrón. Nadie verifica que el DIB publicado corresponda al PNG grabado de una captura. | `capture.rs:3877-3977`, `batch.rs:535-556`, `clipboard.rs:456-677`; `clipboard.rs:302-306` decodifica el archivo. | **Media** | Parcial (composición de pruebas, no E2E) |
| G-04 | **Transacción real de portapapeles** (`publish`/`transfer`): guard de secuencia, `EmptyClipboard`, orden y aceptación de los 5-7 formatos, y lectura posterior por otra app. Solo se prueban los serializadores. | `clipboard.rs:396-454` sin test; `docs/pruebas.md:12` explica que la publicación Win32 no se pudo probar. | **Media** | Sin evidencia |
| G-05 | **Selección de 1 px de extremo a extremo**: `crop_single_pixel` solo prueba el recorte (helper), no `drag_outcome`+`selection_rect_client` con 1×1, ni en esquinas/`seam`. El checklist manual pide «arrastre de un píxel» (`docs/pruebas.md:50`). | `capture.rs:3363-3368` vs ausencia en tests de `drag_outcome`. | **Media** | Parcial (recorte sí; arrastre no) |
| G-06 | **Posición del clic tomada de `GetCursorPos` en el handler**, no del `lParam` del mensaje. Si el puntero se mueve entre la generación y el manejo, el ancla/release puede diferir ~1 px del clic real. No hay prueba ni reproducción; es un candidato de R-01b. | `capture.rs:2251` y `2303`; `docs/plan.md:109` ya lista «desfase entre el último frame dibujado y el rectángulo del release» como candidato. | **Baja-Media** | Sin evidencia (hipotético) |
| G-07 | **`capture_screen_rect` de los otros 4 modos** (`capture_modes.rs:351-367`) no tiene prueba: solo su geometría pura. El `output_rect` `(0,0,w,h)` no se verifica con un DIB real. | `capture_modes.rs` tests; ninguno llama a `capture_screen_rect` (requiere Win32). | **Baja** | Sin evidencia (composición trivial) |
| G-08 | **Snapshot real** (`BitBlt` del escritorio compuesto, contenido ocluido/DRM/HDR/RDP) y secuencia hide→flush→snapshot. | `docs/pruebas.md:13`, `61-63`; `W2-capture-diag §5.5`. | **Media** | Solo manual |
| G-09 | **Etiqueta `WxH px` a 150/200 %** con fuente fija `-16` px físicos: queda diminuta. Es solo feedback, no altera píxeles de salida. | `capture.rs:2601-2628`, `2071-2090`; RT-region-02 D-05. | **Baja** | Sin evidencia visual (no afecta al PNG) |

Nota: el hallazgo D-01 de RT-region-02 («4 de 5 modos ignoran el `Err` de PMv2») **ya está corregido en este árbol**: `capture_modes.rs:170,181,188,195` usan `?`. No hay prueba de regresión; si se quitara el `?`, solo quedaría un warning `unused_must_use`, no un fallo de test.

## 4. Búsqueda de rutas alternativas, redondeos y desfase de 1 px

- **Recorte alternativo:** no existe. `crop_bgra_to_rgba` (`capture.rs:585-642`) es la única implementación; `crop_dib_bgra_to_rgba` solo convierte los bits en slice; `crop_rgba` (test) delega. `capture_modes::capture_screen_rect` usa la misma. El recorte del editor (`edit_engine.rs:567`, `editor.rs:288`) opera sobre el documento del editor, no sobre la captura.
- **`as i32` / conversiones:** en `capture.rs` solo aparecen tras clamp/`try_from` (`258`, `262`, `403`, `2770`) o en valores GDI constantes (`2110`, `2610`). En `capture_modes.rs`, `796-799` convierte `i64` ya recortado a `i32`; `334` acota la longitud de clase a 64; `1672` conserva el código de salida de `WM_QUIT`. No hay truncación silenciosa de coordenadas.
- **`floor`/`ceil`/`round`/`scale_factor`:** no hay ninguna operación de coma flotante en `capture.rs` ni `capture_modes.rs` (solo `dim_channel` con división entera `/100` y `premultiplied_pixel` con redondeo, ambos **feedback visual**, no salida). No hay conversión DIP→px en ningún punto.
- **Convención semiabierta:** `RectI` es `[left,right)×[top,bottom)`; `width = right-left`; el rect del release se normaliza y recorta antes de recortar el DIB. El DIB es top-down (`bitmap_info(width, -height)`, `capture.rs:1304-1326`) y el stride es `w*4` sin relleno (32 bpp), así que `src_start = (top+row)*w*4 + left*4` no tiene padding que desplazar.
- **DIB del portapapeles:** es bottom-up (positivo) y las filas se invierten **una vez** con `.rev()` (`clipboard.rs:248-262`); el `CF_DIB` 24 bpp añade relleno por fila, cubierto por pruebas con `w=3,5`. No hay doble inversión ni desplazamiento.
- **Riesgo real de desfase:** no es aritmético sino de **adquisición**: (a) `GetCursorPos` en el handler en vez de `lParam` (G-06); (b) si el release no coincide con el último `WM_MOUSEMOVE` pintado, la vista previa y el rectángulo capturado difieren; el código captura el release (correcto) y la prueba `drawn_selection_matches_the_rectangle_captured_on_release` lo documenta; (c) si PMv2 no está activo, todas las coordenadas y el `BitBlt` serían lógicos (G-01/G-02), no un error de ±1 px sino una captura reducida/borrosa.
- **`GetSystemMetrics` en hilo PM-aware:** sigue usándose para `SM_*VIRTUALSCREEN` (`capture.rs:2464-2471`, `capture_modes.rs:423-431`). Microsoft desaconseja esa API en hilos PM-aware (RT-region-02 D-03). No hay contraste con la unión de `EnumDisplayMonitors`; si discreparan, el snapshot y el overlay podrían no cubrir el mismo rectángulo. Sin evidencia en hardware mixto.

## 5. Pruebas concretas propuestas (implementables sin tocar la sesión del usuario)

Todas son deterministas y no abren ventanas, no leen la pantalla, no sintetizan entrada ni tocan el registro. Salvo T-7 (opt-in, solo lectura), no requieren hardware especial.

### T-1 · `single_pixel_region_through_release_and_production_crop` - `src/capture.rs::tests`

- Vector: `src = make_bgrx(4,3)`, `origin = (-2,-1)`.
- `drag_outcome(true,false,p(-1,0),p(0,1),origin,4,3)` → `Some(Outcome::Selected(r(1,1,2,2)))`.
- `crop_bgra_to_rgba(&src,4,3,r(1,1,2,2))` → `[0,1,1,255]` (`expected_rgba(1,1)`).
- Repetir con ancla/release invertidos → mismo resultado.
- Caso esquina inferior derecha: `r(3,2,4,3)` → `[1,2,3,255]`.
- **Determinista:** solo `Vec<u8>` y aritmética entera; sin GDI.

### T-2 · `one_pixel_selection_at_virtual_edges_and_seam` - `src/capture.rs::tests`

- `origin=(-1920,0)`, `w=3840`, `h=1080`.
- `(-1920,0)→(-1919,1)` ⇒ `r(0,0,1,1)`.
- `(-1,1079)→(0,1080)` ⇒ `r(1919,1079,1920,1080)`.
- `(-1,500)→(1,501)` ⇒ `r(1919,500,1921,501)` (2×1 cruzando el seam).
- Ancla fuera `(-1925,-5)` y release `(-1919,1)` ⇒ `r(0,0,1,1)`.
- **Determinista:** pura.

### T-3 · `mixed_dpi_layout_keeps_physical_bounds` - `src/capture_modes.rs::tests`

- `desktop_rect_from_metrics(-3840,-240,5760,2160)` ⇒ `ScreenRect{left:-3840, top:-240, width:5760, height:2160}`.
- `rect_from_exclusive(-3840,-240,1920,1920)` ⇒ `5760×2160`.
- **Determinista:** pura. **Límite honesto:** documenta la intención «1 px = 1 px»; no puede detectar virtualización DPI (para eso hace falta T-7 o hardware).

### T-4 · `dpi_verification_outcome_is_fail_closed` - `src/capture.rs::tests`

- Requiere extraer de `ensure_per_monitor_v2` una función pura, p. ej. `fn dpi_outcome(already_pm_v2: bool, after_attempt_pm_v2: bool) -> Result<(), String>` y usarla en producción.
- Casos: `(true,false)` ⇒ `Ok`; `(false,true)` ⇒ `Ok`; `(false,false)` ⇒ `Err` que contiene «DPI-aware por monitor».
- **Determinista y sin Win32.** Cierra G-02 a nivel de decisión; no demuestra awareness real.

### T-5 · `clipboard_dib_matches_rgba_decoded_from_recorded_png` - `src/clipboard.rs::tests` (usando `crate::batch::Store`)

- `rgba` 3×2: `[10,20,30,255, 40,50,60,255, 70,80,90,255, 100,110,120,255, 130,140,150,255, 160,170,180,255]`.
- `Store::under(<temp único>).record(3,2,&rgba)`; `image::open(path).to_rgba8().as_raw() == rgba`.
- `Memory::from_dib(3,2,&decoded,false)` y `(…,true)`; comparar con `dib(3,2,&rgba,false/true)` byte a byte.
- Aserciones explícitas anti-tautología: `CF_DIB` offset 40 (primera fila = y=1, píxel 0) = `[120,110,100]`, offset 43 = `[150,140,130]`, offset 46 = `[180,170,160]`; offset 52 (y=0, píxel 0) = `[30,20,10]`; `CF_DIBV5` offset 124 (y=1, píxel 0) = `[120,110,100,255]`; el alfa de las 6 entradas V5 es 255.
- Limpiar el directorio temporal al final.
- **Determinista:** contenido fijo, ruta temporal única; sin portapapeles real.

### T-6 · `transfer_rejects_missing_owner_before_opening_clipboard` - `src/clipboard.rs::tests`

- `transfer(std::ptr::null_mut(), 1, [(1,"X", Memory::new(&[0u8]).unwrap())])` ⇒ `Err` con «ventana propietaria».
- Verifica el orden: el guard (`396-403`) corre antes de `OpenClipboard` (`411-421`), así que **no** se toca el portapapeles del usuario.
- **Determinista.**

### T-7 · `real_virtual_rect_matches_monitor_union` - `src/capture.rs::tests`, `#[ignore]` opt-in

- En un hilo dedicado: `SetThreadDpiAwarenessContext(PER_MONITOR_AWARE_V2)` (solo ese hilo), leer `SM_*VIRTUALSCREEN` y `EnumDisplayMonitors`; comprobar que el rectángulo virtual coincide con la caja envolvente de los monitores e imprimir ambos.
- **No** abre ventanas, no lee píxeles, no mueve el ratón. Se ejecuta solo con `--ignored` y consentimiento, en una máquina con DPI mixto; es la forma de obtener evidencia real de G-01 sin automatizar la app.
- **Determinista por disposición de pantalla** (no en CI genérica).

### T-8 (opcional) · `publish_*_bytes` sin portapapeles - `src/clipboard.rs`

- Extraer un helper `#[cfg(test)]` que construya los arrays `(formato, bytes)` de `publish` sin `OpenClipboard`/`SetClipboardData`, y comprobar que el PNG del formato registrado es idéntico al archivo y que los DIB corresponden al PNG decodificado.
- Cierra G-03/G-04 en la parte determinista; la aceptación real por otra app sigue siendo manual.

## 6. Qué queda cubierto y qué no (veredicto por afirmación)

| Afirmación | Estado |
|---|---|
| El recorte de un rectángulo dado produce exactamente esos píxeles, con canales R/G/B correctos y alfa 255 | **Cubierto por prueba automática** (byte a byte, origen negativo, arrastre inverso, huecos, clamp) |
| Un clic sin arrastre cancela y no produce imagen parcial | **Cubierto por prueba automática** |
| Un arrastre de 1 px se captura como 1×1 | **Parcial**: el recorte 1×1 sí; el arrastre 1×1 no (G-05) |
| La vista previa dibujada coincide con el rectángulo capturado | **Cubierto solo si el release es el último move**; la divergencia está documentada y probada (`drawn_selection_matches_…`) |
| El PNG grabado conserva los píxeles RGBA | **Cubierto** (`crop_pipeline_…png_roundtrip`, `png_roundtrip_and_no_overwrite`) |
| El portapapeles publica DIB y DIBV5 con el contenido correcto | **Serializadores cubiertos**; **transacción real sin evidencia** (G-04) |
| El PNG del portapapeles es byte a byte el archivo | **Cubierto** (`file_memory_matches_the_file_bytes…`); no se prueba `publish` |
| DPI mixto 100/150/200 % produce píxeles físicos sin reescalado | **Sin evidencia**; solo aritmética pura y checklist manual (`docs/pruebas.md:62`) |
| Monitor secundario a la izquierda/arriba (origen negativo) y huecos | **Cubierto por prueba** en geometría/recorte sintético; **sin validación en hardware** |
| Selección fuera de límites se recorta sin desplazarse | **Cubierto por prueba** |
| La captura real del escritorio (BitBlt/DWM, oclusión, HDR, RDP) coincide con lo visto | **Sin evidencia** (solo manual) |

## 7. Verificación ejecutada (cifras reales de esta sesión)

- `cargo test --locked capture --lib` no es aplicable: el crate es solo binario y Cargo responde `no library targets found in package capturador`. El filtro correcto es `--bin capturador`.
- `cargo test --locked --bin capturador capture` (ejecutado ~22:05, con el árbol ya verde): **107 passed; 0 failed; 0 ignored; 411 filtered out**.
- `cargo test --locked --bin capturador capture::` (módulo de captura y submódulo de modos): **89 passed; 0 failed; 0 ignored** (64 de `capture::tests` + 25 de `capture::capture_modes::tests`).
- `cargo test --locked --bin capturador clipboard::tests`: **9 passed; 0 failed; 1 ignored** (la sonda manual de memoria).
- `cargo test --locked --bin capturador batch::tests`: **10 passed; 0 failed; 0 ignored**.
- `cargo test --locked --bin capturador` (todo el binario): **516 passed; 0 failed; 2 ignored**.
- Nota de reproducibilidad: las dos primeras tentativas (~22:01 y ~22:02) **no compilaron** por ediciones concurrentes en `src/preferences.rs` (`E0063` por campos `printscreen_*` sin inicializar en `preferences.rs:1319,1777,1924,2000,2147`). Al terminar ese worker, el árbol quedó verde y las cifras de arriba son las reales. No modifiqué `preferences.rs`.
- `cargo build --locked --bin capturador` llegó al enlace pero no pudo reemplazar `target\debug\capturador.exe` («Acceso denegado», instancia en ejecución). No se cerró la app del usuario.
- `git status`: los fuentes figuran como no rastreados (el repo solo tiene el commit de andamiaje) y `preferences.rs` estaba en edición concurrente. No puedo demostrar por git que no toqué archivos, pero mi única escritura es este informe.

## 8. Bloqueos y handoff al coordinador

1. **Bloqueo transitorio resuelto:** el árbol no compilaba en perfil test por `Preferences` (campos `printscreen_*`); al terminar el worker de preferencias, `cargo test --locked --bin capturador` da **516 passed / 0 failed / 2 ignored**. No queda bloqueo de verificación.
2. **App en ejecución:** `cargo build` no puede reemplazar `target\debug\capturador.exe`. No la cerré (sesión del usuario).
3. **Decisión pendiente (hub):** si se quiere cerrar G-01/G-02 con evidencia, encargar T-4 (refactor puro de `ensure_per_monitor_v2`) y T-7 (sonda `#[ignore]` de métricas reales). T-1/T-2/T-3/T-5/T-6 son delegables ya a un worker de `capture.rs`/`clipboard.rs` sin tocar la sesión.
4. **R-01b:** no debe cerrarse con este informe. La ruta de contenido está bien probada; siguen sin evidencia el DPI mixto real, el ratón real, la transacción de portapapeles y el snapshot del escritorio.

## 9. Resumen honesto (10 líneas)

1. La ruta de producción es única y clara: `Region` → `select_region` → snapshot DIB → overlay → `drag_outcome`/`selection_rect_client` → `crop_bgra_to_rgba` → `Region` → `Store::record` (PNG) → `clipboard::publish` (DIB/DIBV5/PNG/HDROP).
2. La aritmética de selección y el recorte están probados byte a byte con origen negativo, arrastre inverso, huecos, clamp y PNG; 89 tests estáticos cubren esa parte.
3. No encontré ninguna segunda ruta de recorte ni redondeo/`scale_factor` que pueda desplazar un píxel en la salida.
4. El riesgo residual de desfase no es aritmético: es `GetCursorPos` en el handler frente al `lParam` del mensaje, y el release frente al último frame pintado (este último ya documentado y probado).
5. **DPI mixto 100/150/200 % no tiene ninguna prueba automática**: solo aritmética pura y checklist manual; `ensure_per_monitor_v2` tampoco se prueba y `platform.rs:30` ignora su retorno.
6. `GetSystemMetrics` en hilo PM-aware sigue sin contraste con `EnumDisplayMonitors`; si discrepan, snapshot y overlay podrían no cubrir el mismo rectángulo.
7. La cadena `Region.rgba` → PNG grabado → DIB publicado está cubierta solo por composición de pruebas, no por una prueba E2E.
8. La transacción real de portapapeles (dos DIB + PNG + CF_HDROP) no está probada; solo sus serializadores.
9. Tests ejecutados en este árbol: `capture::` **89/89**, `clipboard::tests` **9/9 + 1 ignorada**, `batch::tests` **10/10**, binario completo **516/516 + 2 ignoradas**; el bloqueo inicial por `preferences.rs` se resolvió durante la sesión.
10. **Veredicto:** contenido del recorte bien cubierto; flujo E2E y DPI mixto **no demostrados**. R-01b debe seguir abierto hasta ejecutar T-1/T-2/T-4/T-5/T-6 y la matriz manual (o T-7) en hardware real.
