# RT-region-15: Cobertura de pruebas vs. producción (`capture.rs`, `capture_modes.rs`)

Estado: **completado** (auditoría de solo lectura). Fecha: 2026-12-08.
Ángulo único encargado: qué cubren realmente los tests frente a lo que se ejecuta en producción.
No se ejecutó `cargo` ni se editó código; el único archivo escrito es este informe.

## 0. Alcance, método y límites

- Leído `docs/swarm-status.md`. `src/capture.rs` figura como "revisión R-01 (solo lectura); fixes
  pendientes", así que no toqué fuente ni tablero.
- No se ejecutó la suite ni el compilador: **no afirmo que compile ni que pase**. "Confirmado"
  significa verificado por lectura de código; "hipotético", riesgo inferido sin reproducción.
- **Instantánea usada**: copia local de ambos archivos fuera del repositorio (no versionada), con
  estos hashes:
  - `capture.rs`: 2482 líneas, SHA-256 `B89BE1000C7466D61B837EB9EE930C766425DDB49F24FC665369F6FC1882BD39`
  - `capture_modes.rs`: 1814 líneas, SHA-256 `FEF752870290A8931FB645852066957975D42FA8960CFB5553F56B7A4E7A394A`
  - Conteo en la instantánea: 51 `#[test]` en `capture.rs`, 24 en `capture_modes.rs`, 0 `#[ignore]`.
- **Deriva concurrente:** ambos archivos estaban siendo editados durante la revisión (mtimes de las
  23:43 y 23:45; el hash de `capture.rs` cambió al menos dos veces y aparecieron tests nuevos: ramas
  de error de `darken_dib_bits`, `move_invalidation_rects`, `cancel` idempotente, caché de
  `WindowFacts`, `pick_outcome_to_result`, etc.). La numeración `archivo:línea` es la de la
  instantánea y puede desplazarse; los hallazgos se anclan además por nombre de función.
- Límite: no puedo atribuir los cambios a un worker concreto; el hub debe consolidarlos.

## 1. Resumen de hallazgos

| ID | Archivo:línea (instantánea) | Severidad | Estado | Hallazgo |
|---|---|---|---|---|
| RT15-01 | `capture.rs:446-495` vs `capture.rs:499-551` | **Alta** | Confirmado | `crop_rgba` es una **copia test-only** del algoritmo; 9 tests de "crop" validan la copia, no el `crop_dib_bgra_to_rgba` real. |
| RT15-02 | `capture.rs:2089-2114` | **Alta** | Confirmado | Única prueba del crop real: 2x2 interior; no cubre ninguna rama de error ni bordes; uno de los 4 píxeles ni se comprueba. |
| RT15-03 | `capture.rs:594-622`, `2442-2467` | Media | Confirmado | `rgba_to_bgra`/`bgra_to_rgba` son test-only y ajenos al pipeline; el "roundtrip" es tautológico. |
| RT15-04 | `capture.rs:2211`, `2236`, `2470`; `capture_modes.rs:1435`, `1807` | Media | Confirmado | Tests tautológicos o de bajo valor que aparentan contrato (detalle en sección 2.4). |
| RT15-05 | `capture.rs:159`, `668`, `894`, `918`, `1583`; `capture_modes.rs:140`, `976`, `1187`, `1359`, `1396` | **Alta** | Confirmado | Cero cobertura de Win32 real del pipeline (ventana, bucle de mensajes, `BitBlt`, DPI, DWM, `GetWindowRect`); matiz GDI en sección 2.5. |
| RT15-06 | `capture_modes.rs:144,152,156,160` | Media | Confirmado (código) / efecto hipotético | `capture()` descarta el `Result` de `ensure_per_monitor_v2()`; al no haber ningún test del dispatch, la inconsistencia con `Region` (`?` en `select_region_impl`) pasa desapercibida. |
| RT15-07 | `capture_modes.rs:287-290` | Baja | Confirmado | El comentario "through the parent's tested BGRX->opaque-RGBA path" es inexacto: ese camino solo tiene 1 test de 2x2, no el full-frame que usa este llamador. |
| RT15-08 | `capture_modes.rs:1552`, `1567` | Baja | Confirmado | Nombres de test sobrestiman: dicen "win32 wrapper" y prueban solo predicados puros; el wrapper Win32 sigue sin cobertura. |

Severidades: Alta = puede dar falsa confianza sobre el camino que produce la imagen entregada;
Media = cobertura atribuida a código que no corre en producción o tautología; Baja = comentario o
nombre engañoso sin impacto funcional directo.

## 2. Detalle

### 2.1 RT15-01: El crop que se prueba no es el crop que se ejecuta (Alta, confirmado)

Producción:

- `src/capture.rs:499` `fn crop_dib_bgra_to_rgba(dib: &Dib, rect: RectI)` es la **única**
  implementación que corre:
  - modo Región: `src/capture.rs:1870` (`select_region_impl`).
  - modos Ventana/Monitor/Primario/Escritorio: `src/capture_modes.rs:290` (`capture_screen_rect`,
    full-frame).
- `src/capture.rs:446-447` `#[cfg(test)] pub(crate) fn crop_rgba(...)` **no se usa en producción**.
  Búsqueda en todo `src/`: el identificador solo aparece en su definición y en tests. Lo mismo para
  `rgba_to_bgra` (`:594`) y `bgra_to_rgba` (`:611`).

La copia test-only replica casi línea por línea la producción (validación de vacío/límites en
`:466-479`, copia por filas en `:483-494`), pero sobre un `&[u8]` seguro y con una comprobación
extra de longitud (`:455-465`) que la función real no puede hacer porque lee de un `*mut c_void`.

Consecuencia confirmada: si `crop_dib_bgra_to_rgba` cambia (orden de canales, `src_stride`,
`dst_stride`, validación de `rect`, tratamiento de `bits` nulo) o se rompe, **los 9 tests de crop
siguen verdes** porque ejercitan la copia:

- `crop_full_frame_returns_identical_pixels` (`:2142`)
- `crop_interior_rect_preserves_rows_and_alpha` (`:2149`)
- `crop_single_pixel` (`:2168`)
- `crop_last_row_and_column` (`:2176`)
- `crop_rejects_empty_rect` (`:2183`)
- `crop_rejects_out_of_bounds` (`:2192`)
- `crop_rejects_wrong_source_len` (`:2202`)
- `crop_simulated_multi_monitor_virtual_desktop_with_negative_origin` (`:2211`)
- `crop_region_output_len_matches_contract` (`:2236`)

Además, la copia no es un oráculo independiente: reproduce el mismo algoritmo, así que un error
conceptual compartido (p. ej. asumir top-down o stride = `w*4`) no se detectaría.

### 2.2 RT15-02: La única prueba real del crop es mínima y no toca errores (Alta, confirmado)

`crop_dib_bgra_to_rgba_crops_and_converts_only_selection` (`src/capture.rs:2089`, llamada en
`:2108`) es la **única** prueba que construye un `Dib` real y llama a la función de producción.

Lo que sí valida (positivo, hay que reconocerlo): crea un DIB con `Dib::new_blank`
(`CreateCompatibleDC`/`CreateDIBSection`/`SelectObject`), escribe BGRX conocido, recorta 2x2 desde
(1,1) y comprueba el intercambio BGR->RGB, el forzado de alfa a 255 y `out.len()`.

Lo que **no** valida:

- Ramas de error de la función real (`:502-518`): rect vacío, `left/top < 0`, `left > right`,
  `right/bottom` fuera de `src_w/src_h`, `bits` nulo. Cero tests.
- Bordes: rect que toca la última fila/columna (`rect.right == src_w`, `rect.bottom == src_h`),
  full-frame (que es justo el que usan 4 de 5 modos vía `capture_screen_rect`), 1x1.
- Se comprueban 3 de los 4 píxeles de salida: falta `out[8..12]` (fila 1, columna 0). Solo el alfa
  se recorre completo (`:2113`).
- Lecturas fuera del rect: la función lee con punteros crudos (`:533-549`); un off-by-one en
  `src_row`/`dst_row` en el borde no lo detecta este test (y Miri no puede ejecutar FFI/GDI).

Riesgo (hipotético, sin bug observado): la ruta full-frame que entrega la imagen de 4 modos se
ejecuta por primera vez en runtime real; cualquier regresión ahí no tiene red de seguridad.

### 2.3 RT15-03: Conversores test-only y roundtrip tautológico (Media, confirmado)

`rgba_to_bgra` y `bgra_to_rgba` están tras `#[cfg(test)]` (`:594`, `:611`) y **no participan en el
pipeline**. La conversión real está inline en `crop_dib_bgra_to_rgba` (`:543-546`) y en
`darken_dib_bits` (`:583-586`).

- `rgba_bgra_roundtrip_opaque` (`:2442`): la parte `bgra_to_rgba(&bgra) == rgba` (`:2453-2454`) es
  **tautológica**: compone dos funciones inversas y pasaría con cualquier permutación simétrica de
  canales (incluida una incorrecta pero consistente). Solo aporta la aserción del vector `bgra`
  esperado (`:2447-2452`).
- `bgra_to_rgba_forces_alpha_and_orders_channels` (`:2458`) y
  `rgba_to_bgra_rejects_non_multiple_of_4` (`:2465`) prueban código que no se ejecuta en release.
  El segundo valida una comprobación que producción no hace ni necesita.

Efecto: el "coverage" de conversión de canales no cubre la conversión de producción; el único test
que sí la cubre es el 2x2 de RT15-02.

### 2.4 RT15-04: Tests tautológicos o que aparentan más contrato del que comprueban (Media, confirmado)

- `capture_modes.rs:1435` `contract_variants_are_exactly_the_five_requested_modes`: construye un
  array con los 5 variantes y afirma que los contiene y que mide 5. Es autocontenido; no toca
  `capture()` ni ningún mapeo modo->captura. El contrato real (`capture_modes.rs:140-164`) queda sin
  ejecutar.
- `capture_modes.rs:1807` `geometry_never_rescales_for_dpi_and_output_len_matches_rgba_contract`:
  calcula `width*height*4` y lo compara con el literal `2160*1920*4`. Aritmética tautológica; no
  llama a `checked_output_dimensions` ni produce una `Region`, pese al nombre.
- `capture.rs:2236` `crop_region_output_len_matches_contract`: `out.len() == w*h*4` está garantizado
  por la construcción de `crop_rgba`; no verifica la `Region` real ni sus metadatos.
- `capture.rs:2470` `dim_channel_darkens_but_stays_opaque`: `dim_channel(255) == (255*DIM_PERCENT/100)`
  replica la fórmula; solo `100 -> 45` y `< 255` aportan fijación independiente. Menor.
- `capture.rs:2211` "multi-monitor virtual desktop": no interviene ningún rectángulo de monitor ni
  `monitor_rects`; es un crop de un búfer sintético. El nombre sugiere cobertura de multi-monitor
  que no existe.

### 2.5 RT15-05: Cero cobertura Win32 real del pipeline (Alta, confirmado, con matiz)

Sin ningún test que los invoque (búsqueda en el `mod tests` de ambos archivos):

`capture.rs`
- `select_region` (`:159`) / `select_region_impl` (`:1583`): snapshot, `GetSystemMetrics`,
  `ensure_per_monitor_v2`, bucle modal, activación, teardown.
- `ensure_per_monitor_v2` (`:668`), `monitor_rects`/`EnumDisplayMonitors` (`:894`),
  `capture_virtual_desktop`/`BitBlt` (`:918`, `:936-949`).
- Overlay: `CreateWindowExW`, `overlay_wndproc`, pintura, `SetCapture`/`ReleaseCapture`, hotkeys,
  foco/cursor, `DestroyWindow`.

`capture_modes.rs`
- `capture(mode)` (`:140`): ningún test despacha por modo.
- `pick_window` (`:1187`), `window_pick_wndproc_inner` (`:976`), `window_screen_rect` (`:1396`),
  `window_exclusive_rect` (`:1359`, `DwmGetWindowAttribute` en `:1376`), lectura DWM de facts
  (`:596`), `GetWindowRect`, `MonitorFromPoint`, `GetSystemMetrics`,
  `GetWindowThreadProcessId` (`:260`).

Matiz importante para no exagerar: **sí** hay Win32/GDI real en tests, indirectamente. Tres tests
crean un `Dib` con `Dib::new_blank` (`:2108` y los dos de `darken_dib_bits`), lo que ejecuta
`CreateCompatibleDC`, `CreateDIBSection`, `SelectObject` y el `Drop` con `DeleteObject`/`DeleteDC`.
Lo que no existe es cobertura de ventanas, bucle de mensajes, captura de pantalla, DPI o DWM.

El único callback Win32 rozado es `enum_window_find(null, 0)`
(`capture_modes.rs:1615`), que retorna antes de llamar a Win32. El diseño lo declara explícito
(`capture_modes.rs:100-101`: "No real windows are created by tests..."): es una decisión consciente,
pero no hay ninguna prueba de integración/smoke que compense.

### 2.6 RT15-06: Consecuencia de la falta de tests de dispatch: `Result` descartado (Media, confirmado/hipotético)

En `capture_modes.rs:144,152,156,160`:

```rust
super::ensure_per_monitor_v2();
```

El `Result<(), String>` se descarta (no hay `let _ =` ni `?`), mientras que el modo Región sí lo
propaga (`capture.rs:1586`: `ensure_per_monitor_v2()?;`). Efecto: Ventana/Monitor/Primario/Escritorio
continúan aunque el proceso no sea PMv2, justo lo que el módulo dice que no debe ocurrir
(`capture_modes.rs:70-78`); las coordenadas físicas podrían mezclarse con lógicas en monitores
escalados. El compilador debería avisar por `unused_must_use` (no verificado, no ejecuté cargo).

Esto cae fuera del ángulo estricto de cobertura, pero lo reporto porque es exactamente el tipo de
inconsistencia que un test del dispatch/modo habría puesto en evidencia. Decisión para R-01/hub.

### 2.7 RT15-07: Comentario "tested path" inexacto (Baja, confirmado)

`capture_modes.rs:287-289` afirma que el full-frame pasa "through the parent's tested
BGRX->opaque-RGBA path". El camino existe, pero "tested" solo es cierto para un rect 2x2 interior;
el full-frame que usa este llamador no tiene test. El comentario puede inducir a no añadir la prueba.

### 2.8 RT15-08: Nombres de test que sobrestiman (Baja, confirmado)

- `capture_modes.rs:1552` `win32_exclusive_rect_conversion_does_not_assume_zero_origin`: no llama a
  Win32; solo convierte un `RECT` sintético con `win_rect_from_exclusive`.
- `capture_modes.rs:1567` `process_exclusion_requires_same_nonzero_pid_but_fails_closed_in_win32_wrapper`:
  prueba solo `process_is_own_or_unknown`; el wrapper `window_is_own_or_unknown_process`
  (`:260`, con `GetWindowThreadProcessId`) no se ejecuta. Además el propio test acepta `Some(0)`
  como propio/desconocido, lo que matiza el "requires same nonzero pid" del nombre.

## 3. Qué sí cubre la suite (para no sobregeneralizar)

Con funciones de producción reales (no copias):

- `capture.rs`: geometría pura (`normalize_rect`, `clamp_rect`, `selection_rect_client`),
  `check_snapshot_size`, `virtual_screen_has_holes`, `mask_monitor_holes`,
  `darken_dib_bits` (incluidas ramas de error añadidas durante la revisión), `move_invalidation_rects`
  y `cancel` idempotente; **un** test de `crop_dib_bgra_to_rgba`.
- `capture_modes.rs`: `rect_from_exclusive`, `win_rect_from_exclusive`,
  `checked_output_dimensions` (incluye presupuesto), `desktop_rect_from_metrics`, `key_down_action`,
  `screen_rect_to_client`, `hover_client_rect`/`inflate_rect`, predicados y caché de `WindowFacts`,
  `pick_outcome_to_result`, `enum_proc_result`, guardas de `enum_window_find`, `hover_target_eq`,
  `rect_contains_point`, colores del picker, `cancel_pick`/`fail_pick`.

Es decir: la lógica pura y de estado está razonablemente cubierta; el **camino que produce la
imagen** y todo lo que depende de Win32 no.

## 4. Recomendaciones (para hub / R-01; no aplicadas)

1. **Sustituir la cobertura de `crop_rgba` por pruebas del crop real.** Helper de test que cree un
   `Dib` (patrón BGRX conocido) y llame a `crop_dib_bgra_to_rgba` con: full-frame, interior, 1x1,
   última fila/columna, rect vacío, `left<0`, `top<0`, `right>w`, `bottom>h`, `bits` nulo, y
   comparación byte a byte (incluido `out[8..12]` del caso actual). Eliminar `crop_rgba` o marcarla
   como no-oráculo; hoy solo añade 9 tests verdes que no protegen producción.
2. **Decidir el destino de `rgba_to_bgra`/`bgra_to_rgba`**: o se eliminan (código solo-test) o se
   documentan como helpers de expectativas, sin usarlas para generar el valor esperado del propio
   crop (circular). Eliminar el roundtrip tautológico.
3. **Test de dispatch de `capture()`** con un modo que no toque pantalla (p. ej. verificar que
   `Region` delega) o, como mínimo, revisar el `Result` descartado de `ensure_per_monitor_v2`.
4. **Un smoke test manual/integration documentado** (no unitario) para `select_region` y cada modo:
   abrir, cancelar con Escape, seleccionar 1x1, comprobar `rgba.len() == w*h*4`. No puede ser
   unitario por el bucle modal; debe quedar como prueba de aceptación reproducible.
5. Corregir los nombres/comentarios de secciones 2.4, 2.7 y 2.8 para que la cobertura declarada
   coincida con la real.

## 5. Bloqueos / dudas para el coordinador

- **Deriva de archivos:** `capture.rs` y `capture_modes.rs` cambiaron mientras auditaba (tests
  nuevos de darken/move-invalidation/cancel/WindowFacts). Confirmar con el hub si esos cambios son
  de R-01 y si alguno ya cubre parte de RT15-01/02; mi informe es contra la instantánea indicada.
- **Propiedad:** no edité `capture.rs` ni `capture_modes.rs`; cualquier fix debe asignarse a su
  propietario (R-01 / hub).
- **Verificación pendiente:** no ejecuté `cargo` (prohibido por el encargo), así que no confirmo
  compilación, warnings de `unused_must_use` ni resultado de la suite. Tampoco reproduje ningún
  defecto de imagen: todo lo marcado "hipotético" requiere runtime real en Windows.
- **Fuera de ángulo:** RT15-06 (DPI) es un hallazgo de producción, no de tests; lo elevo porque la
  ausencia de cobertura lo hace invisible. Que el hub decida si lo absorbe R-01.

## 6. Revalidación tras la instantánea (2026-12-08, misma sesión)

Los archivos siguieron cambiando después de tomar la instantánea. Revalidé los hallazgos
principales contra el estado vivo en este momento:

- `capture.rs`: 2482 líneas, SHA-256 `7128F04BE016E417F56C3E6EBE2A6E4687BE6000D3DACD130763716218478C1E`; 51 tests.
- `capture_modes.rs`: 1831 líneas, SHA-256 `593A305978D53D87C0C386A73E6D584F4B550858393A3CD8934BC00814D89B15`; 24 tests.

Siguen presentes, sin cambios, los hechos que sustentan RT15-01, RT15-02, RT15-03, RT15-05 y RT15-06:

- `crop_rgba` sigue siendo `#[cfg(test)]` en `src/capture.rs:446-447` y el crop real sigue en
  `src/capture.rs:499`, con una sola prueba en `src/capture.rs:2089`.
- Los 9 tests de `crop_rgba` y los 3 de conversión test-only siguen en pie.
- `capture_modes.rs:144,152,156,160` sigue descartando el `Result` de `ensure_per_monitor_v2()`.
- Lo único que se movió son números de línea en `capture_modes.rs` (p. ej.
  `geometry_never_rescales_for_dpi_and_output_len_matches_rgba_contract` pasó de `:1807` a `:1824`).

Por tanto, el diagnóstico no cambia; solo la numeración. Cualquier corrección posterior debe
verificarse contra el hash vivo, no contra el de la instantánea.
