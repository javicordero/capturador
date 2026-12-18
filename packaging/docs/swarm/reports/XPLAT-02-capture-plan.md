# XPLAT-02 · Plan de migración de la captura a `crate::platform`

- Fecha: 2026-12-11
- Repo: `C:\Users\Usuario\Desktop\capturador`
- Alcance: solo lectura sobre `src/`; el único artefacto escrito es este informe.
- Verificación: **no se ejecutó `cargo test`** en esta sesión (otro worker está compilando).
  Todos los criterios «en verde» son criterios a ejecutar, no resultados medidos.

## Resumen ejecutivo

1. La captura son dos archivos y 7.070 líneas: `src/capture.rs` (4.145) y
   `src/capture_modes.rs` (2.925), con **295 apariciones de `unsafe`** (176 + 119)
   y **46 usos de `windows_sys`** (6 + 40). `capture_modes.rs` no es un módulo raíz:
   `capture.rs:170` lo declara con `#[path = "capture_modes.rs"]`.
2. La superficie que cruza la fachada es pequeña y ya es portable: `Region`,
   `CaptureMode`, `capture`, `select_region`, `diag_mark_external` y
   `encode_capture_png`, más ayudas puras `pub(crate)`. **Ningún ítem público
   expone HWND, HDC, HBITMAP, RECT, POINT, MSG ni WNDCLASSEXW.**
3. Todo lo arriesgado (GDI/DIB, ventana, WndProc, bucle de mensajes, picker, DWM,
   foco, DPI) puede quedarse dentro del backend Windows; la fachada solo necesita
   tipos portables y un `Err` explícito en el mock.
4. Secuencia propuesta: **11 subpasos (0–10)**, cada uno compilable y con su filtro
   de pruebas. Los de mayor riesgo son GDI/RAII, overlay y picker; ninguno mezcla
   cambio de comportamiento con movimiento.
5. La verificación cruzada a Linux sigue bloqueada por el toolchain C de
   `psm`/`blake3` (línea base XPLAT-00), no por esta migración.

## 1. Superficie que cruza la fachada

### 1.1 Inventario de ítems

| Ítem | Visibilidad hoy | Firma / tipo | Consumidores | Win32 en el tipo | Destino |
|---|---|---|---|---|---|
| `Region` | `pub` | `{ width: u32, height: u32, rgba: Vec<u8> }` | `capture_modes.rs:170,363,374`; `ui/capture_flow.rs` (campos `width/height/rgba`) | No | Fachada `platform::capture` |
| `CaptureMode` | `pub` | `enum { Region, Window, Monitor, Primary, Desktop }` | `ui.rs:3`, `panel_view.rs:36`, `ui/capture_flow.rs:90,144,197`, `ui/session.rs:151,159`, `ui/shortcuts.rs:46`, `ui/run.rs:122`, `ui/tests.rs` (5 usos) | No | Fachada `platform::capture` |
| `capture` | `pub` | `fn(CaptureMode) -> Result<Option<Region>, String>` | `ui.rs:3`, `ui/capture_flow.rs:225` | No | Fachada; backend Windows + mock |
| `select_region` | `pub` | `fn() -> Result<Option<Region>, String>` | `capture_modes.rs:172`; t4 fija la ruta | No | Fachada; backend Windows + mock |
| `diag_mark_external` | `pub` | `fn(&'static str)` | `ui/capture_flow.rs:177,187,223` | No (la impl usa QPC) | Fachada; impl Windows, no-op en mock |
| `encode_capture_png` | `pub(crate)` | `fn<W: Write>(W, &[u8], u32, u32) -> Result<(), String>` | `batch.rs:199`, `ui/batch_actions.rs:96` | No | Fachada (puro) |
| `PointI`, `RectI` | `pub(crate)` | enteros `i32` | `capture_modes.rs` y pruebas | No | `capture::geometry` (puro) |
| `normalize_rect`, `clamp_rect`, `union_rects`, `selection_rect_client`, `virtual_screen_has_holes`, `mask_monitor_holes`, `dim_channel`, `rgba_to_bgra`, `bgra_to_rgba`, `crop_rgba`, `dimension_label` | `pub(crate)` | varias, sin handles | `capture_modes.rs`, pruebas | No | `capture::geometry` / `capture::pixels` (puro) |
| `check_snapshot_size` | privada | `fn(u32,u32) -> Result<(),String>` | `capture_modes.rs:273,1592` | No | `capture::limits` (puro) |
| `monitor_rects` | privada | `fn() -> Vec<RectI>` | `capture_modes.rs:367,2888` | No en el tipo; sí en la impl | Backend Windows |
| `capture_virtual_desktop` | privada | `fn(PointI,u32,u32,&[RectI]) -> Result<Dib,String>` | `capture_modes.rs:368` | `Dib` contiene HDC/HBITMAP | Backend Windows |
| `crop_dib_bgra_to_rgba` | privada | `fn(&Dib, RectI) -> Result<Vec<u8>,String>` | `capture_modes.rs:373`; pruebas | `Dib` | Backend Windows |
| `bitmap_info` | privada | `fn(i32,i32) -> BITMAPINFO` | prueba `t11` | Sí | Backend Windows |
| `ensure_per_monitor_v2` | privada | `fn() -> Result<(),String>` | `capture_modes.rs:177,188,195,202` | Contexto DPI | Backend Windows (política de captura) |
| `Dib`, `ScreenDC`, `PaintBuffer`, `GdiObject` | privadas | estructuras con handles | overlay y pruebas | Sí | Backend Windows (`gdi.rs`) |
| `PickerSurface` | privada | DC + bitmap + píxeles | picker y pruebas | Sí | Backend Windows (`picker.rs`) |
| `OverlayState`, `ClassRegistration`, `DrawResources` | privadas | estado de ventana | overlay | Sí | Backend Windows (`overlay.rs`) |
| `WindowPickState`, `WindowPickClass`, `WindowFacts(Cache)` | privadas | estado del picker | picker | Sí | Backend Windows (`picker.rs`) |
| `Diag`, `MsgCounters`, `Outcome` | privadas | diagnóstico / decisión | overlay y pruebas | `RECT`, constantes `WM_*` | `Diag` dentro; `Outcome` puede ser puro |

### 1.2 Tipos Win32 en la superficie

| Tipo | Dónde aparece | ¿Cruza la fachada? |
|---|---|---|
| `HWND` | `WindowPickState.hovered`, `WindowPickOutcome::Selected`, `OverlayState` (indirecto), `pick_window` | No: todo es privado |
| `HDC`, `HBITMAP`, `HGDIOBJ`, `HINSTANCE`, `HMONITOR` | `Dib`, `PaintBuffer`, `PickerSurface`, `ScreenDC`, `ClassRegistration` | No |
| `RECT`, `POINT`, `SIZE`, `MSG`, `PAINTSTRUCT` | WndProc, pintado, bucle, picker | No |
| `WNDCLASSEXW`, `CREATESTRUCTW`, `WPARAM`, `LPARAM`, `LRESULT` | registro de clase y callbacks | No |
| `BITMAPINFO`, `BITMAPINFOHEADER`, `RGBQUAD`, `COLORREF` | DIB y `bitmap_info` | No |

Conclusión: la fachada puede ser 100 % portable sin un tipo opaco de ventana.
El único tipo opaco necesario hoy es `Region` (datos) y `CaptureMode` (enum).

### 1.3 Qué es fachada y qué se queda dentro

**Fachada portable (`platform::capture`):**

- `Region`, `CaptureMode`.
- `capture(mode)`, `select_region()`: mismas firmas; backend Windows real, mock con `Err`.
- `diag_mark_external(name)`: impl Windows; no-op en mock.
- `encode_capture_png`, geometría de selección, conversión de canales, límite de snapshot.

**Dentro del backend Windows:**

- Todo lo que toca `windows_sys`: GDI/DIB, DC, ventanas, clases, WndProc, bucles
  `GetMessageW`, DWM, foco, captura de ratón, DPI context, monitores, picker.
- `Diag` completo (usa `QueryPerformanceCounter` resuelto por `GetProcAddress` y
  constantes `WM_*`), salvo el punto de entrada `diag_mark_external`.

## 2. Estado global, hilos, callbacks y recursos GDI

### 2.1 Estáticos

| Estático | Dónde | Tipo | Quién lo toca | Garantía al mover |
|---|---|---|---|---|
| `CLASS_COUNTER` | `capture.rs:1800` | `AtomicU32` | cualquier hilo que cree el overlay | nombre de clase único; se queda con el overlay |
| `WINDOW_PICK_CLASS_COUNTER` | `capture_modes.rs:724` | `AtomicU32` | cualquier hilo que cree el picker | igual, con el picker |
| `diag::ENABLED` | `capture.rs:884` | `OnceLock<bool>` | hilo UI + worker | cachea `CAPTURADOR_DIAG`; una sola lectura por proceso |
| `diag::CLOCK` | `capture.rs:892` | `OnceLock<Option<Clock>>` | hilo UI + worker | punteros QPC resueltos una vez |
| `diag::EXTERNAL` | `capture.rs:911` | `Mutex<Vec<(i64,&'static str)>>` | hilo UI + worker | marcas externas acotadas a 128 |
| `diag::EXT_EPOCH` | `capture.rs:917` | `OnceLock<i64>` | hilo UI + worker | epoch común para comparar marcas |

No hay ningún otro estático mutable. `OnceLock` garantiza inicialización única;
`Mutex` protege `EXTERNAL`; el resto son atómicos o inmutables tras init.

### 2.2 Hilos y afinidad

- El hilo de UI de Rune crea el worker `capturador-capture` en
  `ui/capture_flow.rs`; el worker ejecuta `capture(mode)`. Ahí se crea la ventana
  overlay o picker y se corre su bucle `GetMessageW`. **No hay hilos dentro de
  `capture.rs` ni `capture_modes.rs`.**
- Todas las llamadas de ventana, GDI, foco y captura de ratón ocurren en ese
  worker. La afinidad de hilo es un invariante que el traslado no puede romper
  (nada de mover llamadas al hilo de UI ni crear hilos nuevos).
- El único estado que cruza hilos es el de diagnóstico (`OnceLock`/`Mutex`).
  `Diag` en sí se crea y se destruye en el hilo de captura.

### 2.3 Callbacks

| Callback | Registro | Vida | Garantía |
|---|---|---|---|
| `overlay_wndproc` | `RegisterClassExW` | hasta `DestroyWindow` | `catch_unwind`; en pánico cancela y libera captura |
| `window_pick_wndproc` | `RegisterClassExW` | hasta `DestroyWindow` | `catch_unwind`; en pánico `fail_ctx` + `ReleaseCapture` |
| `collect_monitor` | `EnumDisplayMonitors` | síncrona | `catch_unwind`; copia `RECT` a un `Vec` |
| `enum_window_find` | `EnumWindows` | síncrona | `scan_window` con `catch_unwind` |
| `fake_counter` (test) | `diag::test_diag` | test | QPC falso, sin Win32 |

Ningún callback retiene `&mut` a través de FFI: el contexto va como puntero en
`GWLP_USERDATA`, se re-lee y las referencias son de corta duración. Esa
disciplina debe conservarse al partir el archivo.

### 2.4 Recursos GDI y propiedad

| Tipo | Posee | Presta / no libera | Liberación |
|---|---|---|---|
| `ScreenDC` | `HDC` | — | `DeleteDC` |
| `Dib` | `HDC`, `HBITMAP`, `HGDIOBJ old`, `bits` (del bitmap) | `bits` se presta en slices | `SelectObject(old)` → `DeleteObject(bmp)` → `DeleteDC` |
| `PaintBuffer` | `HDC`, `HBITMAP`, `HGDIOBJ previous` | — | restaura `previous` → `DeleteObject` → `DeleteDC`; crece, nunca decrece |
| `GdiObject` | `HGDIOBJ` (pincel/fuente) | `raw()` presta el handle | `DeleteObject` |
| `PickerSurface` | `HDC`, `HBITMAP`, `HGDIOBJ previous` | `pixels` (del bitmap) | restaura `previous` → `DeleteObject` → `DeleteDC` |
| `OverlayState` | `PaintBuffer` | `original_dc`, `dimmed_dc`, `border_brush`, `label_bg_brush`, `font`, `diag` | solo cae su `PaintBuffer`; el resto lo libera `run_overlay` |
| `WindowPickState` | `Option<PickerSurface>`, `WindowFactsCache` | `hovered: (HWND, RECT)` | `shutdown_window_pick` reclama el `Box`; el `Option` libera la superficie |
| `ClassRegistration` / `WindowPickClass` | nombre `Vec<u16>` + `HINSTANCE` | — | `UnregisterClassW` en `Drop` |
| Ventana `HWND` | El SO | El contexto la referencia | `DestroyWindow` exactamente una vez |
| `Box<OverlayState>` / `Box<WindowPickState>` | Memoria del contexto | WndProc la referencia por `GWLP_USERDATA` | `into_raw`/`from_raw` exactamente una vez |

### 2.5 Reglas para moverlo sin doble liberación ni fugas

1. **Un recurso, un `Drop`, un módulo:** mover los `Drop` junto con sus campos y
   no repartirlos entre archivos.
2. **No derivar `Clone`/`Copy` para propietarios.** Si algo debe compartirse,
   se presta.
3. **Propiedad vs préstamo explícitos en el tipo:** newtypes `BorrowedHdc` /
   `BorrowedGdiObj` sin `Drop` para los campos de `OverlayState`, o como mínimo
   nombres `borrowed_*` y documentación en cada campo.
4. **Mantener el orden de teardown:** `ReleaseCapture` → muestrear foco →
   `DestroyWindow` → restaurar foco/cursor → `Box::from_raw` → Drop de locales
   GDI/clase. `run_overlay` y `shutdown_window_pick` ya lo hacen así.
5. **Ningún `return` temprano puede saltarse el Drop:** RAII, nunca limpieza manual
   duplicada.
6. **`catch_unwind` en cada callback y en el worker:** un pánico no cruza FFI ni
   salta el Drop.
7. **Probar construcción parcial:** `Dib::new_blank` y `PickerSurface::new`
   fallan dejando campos nulos; su `Drop` debe ser seguro.
8. **Medir handles GDI:** `GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS)`
   antes/después de crear y soltar N objetos (la feature `Win32_System_Threading`
   ya está habilitada). En un test serializado, tolerancia 0.

### 2.6 Cómo verificarlo

- Test de fuga GDI (nuevo, solo Windows) descrito en §4.2.
- Test de `std::mem::needs_drop`: nuevo tipo prestado = `false`; propietario = `true`.
- Los tests existentes de DIB sintética y de Drop parcial.
- Comprobación manual: Task Manager → columna GDI objects antes/después de 100
  selecciones; `CAPTURADOR_DIAG=1` sigue reportando.

## 3. Secuencia propuesta

### 3.1 Estructura destino

```text
src/platform/
├── mod.rs                 # + pub(crate) mod capture;
├── api.rs
├── geometry.rs            # matemática DPI/cliente/región redondeada (ya existe)
└── capture/
    ├── mod.rs             # contrato portable: Region, CaptureMode, dispatch cfg
    ├── geometry.rs        # PointI/RectI, selección, invalidación, huecos (puro)
    ├── pixels.rs          # crop, canales, dim, PNG (puro)
    ├── limits.rs          # MAX_SNAPSHOT_BYTES, check_snapshot_size
    └── windows/
        ├── mod.rs         # ex-capture.rs: entradas + reexport interno
        ├── overlay.rs     # overlay, WndProc, pintado, bucle, run_overlay
        ├── modes.rs       # ex-capture_modes.rs: modos y snapshot de pantalla
        ├── picker.rs      # selector de ventana + PickerSurface
        ├── gdi.rs         # ScreenDC, Dib, PaintBuffer, GdiObject
        └── win32.rs       # wide, os_error, DPI, monitores, helpers comunes
```

Los wrappers de ventana/monitor/DWM no forman un paso propio: se van a
`windows/win32.rs` dentro de los pasos 5–8, cuando se mueve su primer consumidor
y sus tests, para no trasladar código sin cobertura. La regla es que `win32.rs`
solo acumule llamadas Win32 genéricas; la lógica de overlay/picker se queda en
su archivo.

Se elige `platform/capture/` (con su propio `cfg`) en lugar de
`platform/windows/capture/` para evitar la colisión de nombres: `platform/mod.rs`
hace `pub use windows::*;` y un módulo `windows::capture` chocaría con el módulo
`platform::capture`. La estructura espeja el patrón ya existente
`platform/mod.rs` → `windows` + `mock`.

### 3.2 Resumen de subpasos

| # | Subpaso | Archivos tocados | Riesgo | Filtro de pruebas |
|---|---|---|---|---|
| 0 | Congelar la línea base | solo `docs/` | Nulo | `cargo test --locked` |
| 1 | Mover ambos archivos tal cual | `capture.rs`, `capture_modes.rs`, `platform/mod.rs`, `main.rs` | Bajo | `cargo test --locked capture` |
| 2 | Extraer el contrato portable | `capture/mod.rs`, `modes.rs` | Bajo-medio | `capture` |
| 3 | Extraer geometría pura | + `capture/geometry.rs` | Medio-bajo | `platform::capture::geometry` |
| 4 | Extraer píxeles y PNG | + `capture/pixels.rs` | Bajo | `capture` |
| 5 | Extraer RAII GDI/DIB | + `windows/gdi.rs` | **Alto** | `capture` |
| 6 | Extraer overlay y bucle | + `windows/overlay.rs` | **Muy alto** | `capture` + manual |
| 7 | Extraer picker de ventana | + `windows/picker.rs` | **Muy alto** | `capture` + manual |
| 8 | Modos finales + mock | `windows/modes.rs`, `capture/mock.rs`, `capture/mod.rs` | Medio | `capture` |
| 9 | Limpiar llamadores y pruebas estructurales | 5 llamadores, tests t4/t10/t12 | Medio | suite completa |
| 10 | Auditoría y documentación | `docs/` | Bajo | checklist §7 |

### 3.3 Detalle

#### Paso 0 · Congelar la línea base

- **Archivos:** este informe; `docs/swarm/reports/XPLAT-00-baseline.md`.
- **Cambios:** anotar HEAD, `cargo test --locked` (887 passed, 3 ignored) y los
  105 tests de captura. Nada de `src/`.
- **Riesgo:** nulo.
- **Verde:** la línea base está escrita y `git status` no muestra cambios en `src/`.

#### Paso 1 · Mover ambos archivos tal cual

- **Archivos:** `src/capture.rs` → `src/platform/capture/mod.rs`;
  `src/capture_modes.rs` → `src/platform/capture/modes.rs`;
  `src/platform/mod.rs`; `src/main.rs`; `src/platform/capture/modes.rs`.
- **Cambios:**
  - `git mv` de los dos archivos.
  - En el nuevo `capture/mod.rs`: `#[path = "modes.rs"] pub mod capture_modes;`
    (se conserva el nombre del módulo para no tocar `super::` ni los imports de `ui`).
  - En `platform/mod.rs`: `pub(crate) mod capture;`.
  - En `main.rs`: quitar `#[cfg(windows)] #[allow(unsafe_code)] mod capture;` y añadir
    el alias temporal `#[cfg(windows)] pub(crate) use platform::capture;`.
  - `include_str!("capture.rs")` → `include_str!("mod.rs")` y
    `include_str!("capture_modes.rs")` → `include_str!("modes.rs")` (t4, t10, t12).
- **Riesgo:** bajo (movimiento mecánico; los únicos puntos delicados son `#[path]`
  e `include_str!`).
- **Pruebas:** `cargo test --locked capture` (105 passed, 1 ignored) y suite completa.
- **Verde:** 887 passed / 3 ignored; `cargo check --locked --tests` sin avisos;
  `crate::capture::…` sigue resolviendo por el alias.

#### Paso 2 · Extraer el contrato portable

- **Archivos:** `capture/mod.rs`, `capture/modes.rs`, `capture/limits.rs` (nuevo).
- **Cambios:**
  - Mover `Region` y `CaptureMode` a `capture/mod.rs`.
  - Mover `MAX_SNAPSHOT_BYTES` + `check_snapshot_size` a `capture/limits.rs` y
    reexportarlos desde `capture/mod.rs`.
  - `modes.rs`: `use super::CaptureMode;`; `crate::capture::Region` sigue
    funcionando por el alias, pero se cambia a `super::Region` para no depender de él.
- **Riesgo:** bajo-medio (la prueba `contract_variants…` y t4 fijan rutas).
- **Pruebas:** `capture`; `contract_variants_are_exactly_the_five_requested_modes`;
  `snapshot_budget_caps_extreme_virtual_bounds`.
- **Verde:** 105 tests; `Region` y `CaptureMode` no mencionan tipos Win32 y
  `limits.rs` no importa `windows_sys` (el resto de `capture/mod.rs` sigue siendo Win32 hasta el paso 6).

#### Paso 3 · Extraer geometría pura

- **Archivos:** `capture/geometry.rs` (nuevo), `capture/mod.rs`,
  `capture/modes.rs` (solo imports de pruebas si hace falta).
- **Cambios:**
  - Mover `PointI`, `RectI`, `normalize_rect`, `clamp_rect`, `union_rects`,
    `label_band`, `move_invalidation_rects`, `mousemove_invalidation`, `sub_sat`,
    `selection_rect_client`, `rect_contains_i64`, `virtual_screen_has_holes`,
    `mask_monitor_holes`, `Outcome`, `drag_outcome`.
  - `capture/mod.rs`: `pub(crate) use geometry::*;` para que `super::PointI` etc.
    sigan resolviendo.
  - Mover los tests con su código (normalize, clamp, selection, holes,
    move_invalidation, mousemove) y duplicar los helpers mínimos `p`, `r`, `covers`.
- **Riesgo:** medio-bajo (puro, pero se parte el `mod tests`).
- **Pruebas:** `cargo test --locked platform::capture::geometry`.
- **Verde:** los 105 tests siguen pasando; `geometry.rs` no contiene `windows_sys`.

#### Paso 4 · Extraer píxeles y PNG

- **Archivos:** `capture/pixels.rs` (nuevo), `capture/mod.rs` (reexport y wrapper de
  `darken_dib_bits`).
- **Cambios:**
  - Mover `crop_bgra_to_rgba`, `DIM_PERCENT`, `dim_channel`, `rgba_to_bgra`,
    `bgra_to_rgba`, `rgba_is_opaque`, `encode_capture_png`, `crop_rgba`.
  - Sustituir el núcleo de `darken_dib_bits` por un `darken_pixels(&mut [u8])`
    seguro; el wrapper que convierte el puntero del DIB en slice se queda en Windows.
  - Mover los tests de crop/canales/PNG; `crop_pipeline_synthetic_dib…` se queda
    (usa `Dib`).
- **Riesgo:** bajo.
- **Pruebas:** familia `crop_*`, `rgba_bgra_*`, `dim_channel`, `*_capture_png_*`.
- **Verde:** 105 tests; `pixels.rs` sin `windows_sys`.

#### Paso 5 · Extraer RAII GDI/DIB

- **Archivos:** `windows/gdi.rs` (nuevo), `windows/mod.rs`, `capture/mod.rs`.
- **Cambios:**
  - Mover `ScreenDC`, `Dib`, `PaintBuffer`, `GdiObject`, `bitmap_info`,
    `gdi_obj_ok`, `GDI_ERROR_SENTINEL`, `gdi_handle_ok`. `PickerSurface` se queda en
    `modes.rs` hasta el paso 7 (su `present` usa `UpdateLayeredWindowIndirect`).
  - Deduplicar `gdi_obj_ok` / `gdi_handle_ok` con una sola implementación y un test
    de los dos sentinelas (NULL y `-1`).
  - En un subcommit dentro del paso: newtypes `BorrowedHdc` / `BorrowedGdiObj` sin
    `Drop` para los campos prestados de `OverlayState`; actualizar
    `test_overlay_state`.
- **Riesgo:** **alto** (raw pointers y `Drop`).
- **Pruebas:** `darken_dib_bits_*`, `crop_pipeline_synthetic_dib…`; nuevos
  `gdi_owners_do_not_leak_handles` y `only_owners_need_drop`.
- **Verde:** 105 tests + 2 nuevos; conteo de handles GDI estable; `needs_drop`
  correcto.

#### Paso 6 · Extraer overlay y bucle de mensajes

- **Archivos:** `windows/overlay.rs` (nuevo), `windows/mod.rs`, `capture/mod.rs`.
- **Cambios:**
  - Mover `OverlayState`, `ClassRegistration`, `paint`, `paint_dirty`,
    `draw_border_and_dimensions`, `DrawResources`, `overlay_wndproc(_inner)`,
    `abort_overlay`, `run_overlay`, `select_region_impl`, `select_region`.
  - `windows/mod.rs`: reexportar `select_region` y, como `pub(super)`, lo que
    `modes.rs` necesite (`capture_virtual_desktop`, `monitor_rects`,
    `crop_dib_bgra_to_rgba`, `Dib`); `check_snapshot_size` ya se usa desde
    `capture::limits`.
  - Mover los tests de overlay (`drawn_selection…`, `cancel_is_idempotent…`,
    `diag_report…`, `external_marks…`).
  - Añadir el test de pintado en DC de memoria (§4.2).
- **Riesgo:** **muy alto** (WndProc, reentrancia, bucle modal).
- **Pruebas:** `capture` + manual de región: arrastrar, Escape, clic sin arrastre,
  Alt+Tab, cambio de monitor/DPI, multi-monitor, `CAPTURADOR_DIAG=1`.
- **Verde:** 105+ tests; el overlay sigue cancelando y devolviendo `Ok(None)`; no
  se cuelga ni deja la ventana sin destruir.

#### Paso 7 · Extraer picker de ventana

- **Archivos:** `windows/picker.rs` (nuevo), `windows/mod.rs`, `modes.rs`.
- **Cambios:**
  - Mover `PickerSurface`, `WindowPickClass`,
    `WindowFacts`, `WindowFactsCache`, `WindowPickState`, `WindowPickOutcome`,
    `window_pick_wndproc(_inner)`, `shutdown_window_pick`, `pick_window`,
    `update_hover`, `repaint_picker`, `confirm_hovered`, `window_*_rect`.
  - `modes.rs` importa `super::picker::…`.
  - Mover los tests del picker.
- **Riesgo:** **muy alto** (ventana layered, captura de ratón, foco).
- **Pruebas:** `capture` + manual: clic en ventana, Enter, Escape, escritorio,
  taskbar, ventana minimizada/oculta, Alt+Tab, multi-monitor.
- **Verde:** 105+ tests; el clic nunca llega a la app de debajo; cancelar devuelve
  `Ok(None)`; un fallo de pintado devuelve `Err`.

#### Paso 8 · Modos finales y backend mock

- **Archivos:** `windows/modes.rs`, `capture/mock.rs` (nuevo),
  `capture/mod.rs`, `windows/mod.rs`.
- **Cambios:**
  - Dejar en `modes.rs` `capture()`, `capture_screen_rect`, `ScreenRect`,
    `rect_from_exclusive`, `checked_output_dimensions`, `desktop_rect_from_metrics`,
    `monitor_rect_under_pointer`, `primary_monitor_rect`, `virtual_desktop_rect`,
    `key_down_action`, `class_name_is_shell_excluded`, `process_is_own_or_unknown`.
  - `capture/mod.rs`:
    `#[cfg(windows)] mod windows;` +
    `#[cfg(windows)] pub use windows::{capture, select_region, diag_mark_external};`
    `#[cfg(any(test, not(windows)))] mod mock;` +
    `#[cfg(not(windows))] pub use mock::{capture, select_region, diag_mark_external};`.
  - Al mover `modes.rs` bajo `windows/`, `super::super` de sus tests pasa de
    `capture` a `windows` y los `include_str!` cambian de ruta relativa: actualizar
    imports y rutas en el mismo commit.
  - Mock: `Err("La captura de pantalla todavía no está disponible en esta plataforma.".into())`
    para `capture` y `select_region`; `diag_mark_external` no-op.
- **Riesgo:** medio.
- **Pruebas:** nuevos tests del mock (§4.2).
- **Verde:** 105+ tests + mock tests; `CaptureMode` y `Region` existen también sin backend.

#### Paso 9 · Limpiar llamadores y pruebas estructurales

- **Archivos:** `ui.rs`, `panel_view.rs`, `ui/capture_flow.rs`, `batch.rs`,
  `ui/batch_actions.rs`, `tray_runtime.rs` (doc), `main.rs`,
  `capture/modes.rs` (t4/t10/t12).
- **Cambios:**
  - `ui.rs`: `capture::capture_modes::{CaptureMode, capture}` →
    `platform::capture::{CaptureMode, capture}`.
  - `panel_view.rs`: `capture::capture_modes::CaptureMode` →
    `platform::capture::CaptureMode`.
  - `ui/capture_flow.rs`: `crate::capture::diag_mark_external` →
    `crate::platform::capture::diag_mark_external` (3 sitios).
  - `batch.rs` y `ui/batch_actions.rs`: `crate::capture::encode_capture_png` →
    `crate::platform::capture::encode_capture_png`.
  - Eliminar el alias `pub(crate) use platform::capture;` de `main.rs`.
  - Renombrar `capture_modes` → `modes` (opcional en este paso, ya sin cambio de profundidad).
  - Actualizar t4/t10/t12: leer todos los archivos de producción del subsistema
    con un helper único; cambiar las rutas esperadas
    (`super::select_region()` → `super::overlay::select_region()` o equivalente).
- **Riesgo:** medio (las pruebas estructurales son frágiles por diseño).
- **Pruebas:** suite completa; t4/t10/t12.
- **Verde:** 887+ passed; `rg "crate::capture" src` solo devuelve documentación o
  nada; `windows_sys` ya no aparece en la parte portable ni en los llamadores.

#### Paso 10 · Auditoría y documentación

- **Archivos:** `docs/swarm-status.md`, `docs/plan.md`, este informe.
- **Cambios:** anotar la estructura final, el estado de `platform::capture` y las
  verificaciones manuales; actualizar el inventario si cambia la partición.
- **Riesgo:** bajo.
- **Verde:** checklist de §7 completo y suite en verde.

## 4. Pruebas

### 4.1 Existentes

Hoy hay **105 tests de captura** (67 en `capture.rs` + 38 en `capture_modes.rs`),
1 de ellos `#[ignore]`. Todos son sintéticos: no crean ventanas reales, no leen la
pantalla, no sintetizan entrada y no pulsan teclas. Se pueden agrupar así:

| Familia | Archivo | Tests (nombres) | Qué garantiza |
|---|---|---|---|
| Geometría de selección | `capture.rs` | `normalize_forward_drag`, `normalize_reverse_drag_all_directions`, `normalize_negative_coordinates`, `normalize_empty_drag_is_empty`, `clamp_rect_inside_unchanged`, `clamp_rect_negative_origin_screen_localized`, `clamp_rect_beyond_far_edge`, `clamp_rect_fully_outside_left_top_becomes_empty_at_edge`, `clamp_rect_fully_outside_right_bottom_becomes_empty_at_edge`, `clamp_rect_reverse_then_clamp`, `clamp_rect_zero_max`, `selection_with_negative_virtual_origin`, `selection_drag_across_monitor_boundary_negative_to_positive`, `selection_drag_across_vertical_monitors`, `selection_reverse_drag_across_monitors_normalized`, `selection_clamps_outside_virtual_screen_on_all_sides`, `selection_drag_starting_outside_clamps_anchor`, `selection_accounts_for_positive_origin`, `selection_i32_extremes_do_not_overflow`, `selection_monitor_holes_are_geometrically_selectable_area`, `no_i16_truncation_for_large_physical_coordinates` | Normalización, clamp, origen negativo, extremos `i32`, sin truncamiento `i16` |
| Huecos de monitores | `capture.rs` | `virtual_screen_has_holes_false_when_monitors_cover_bounding_rect`, `…_false_when_no_monitor_rects`, `…_detects_vertical_and_horizontal_gaps`, `…_detects_one_row_gap_only`, `…_negative_origin_and_irrelevant_outside_rects`, `mask_monitor_holes_blacks_uncovered_pixels_only`, `…_uses_screen_space_with_negative_origin`, `…_noop_without_monitors`, `…_vertical_hole_pixels` | Detección y enmascarado de huecos en coordenadas de pantalla |
| Recorte y canales | `capture.rs` | `crop_bgra_to_rgba_crops_and_converts_only_selection`, `crop_bgra_to_rgba_rejects_bad_buffers_and_rectangles`, `crop_pipeline_negative_virtual_origin_reverse_drag_maps_bytes_exactly`, `crop_pipeline_clamps_drag_leaving_the_virtual_desktop`, `crop_pipeline_masks_monitor_holes_before_cropping_with_negative_origin`, `crop_full_frame_returns_identical_pixels`, `crop_interior_rect_preserves_rows_and_alpha`, `crop_single_pixel`, `crop_last_row_and_column`, `crop_rejects_empty_rect`, `crop_rejects_out_of_bounds`, `crop_rejects_wrong_source_len`, `crop_simulated_multi_monitor_virtual_desktop_with_negative_origin`, `crop_region_output_len_matches_contract`, `rgba_bgra_roundtrip_opaque`, `bgra_to_rgba_forces_alpha_and_orders_channels`, `rgba_to_bgra_rejects_non_multiple_of_4`, `dim_channel_darkens_but_stays_opaque`, `dimension_label_format` | Stride `width*4`, BGRX→RGBA opaco, rechazo de buffers mal formados, orden de canales |
| Invalidación incremental | `capture.rs` | `move_invalidation_covers_old_new_frames_and_label_bands`, `move_invalidation_rects_clip_to_client_and_skip_empty`, `mousemove_inside_selection_invalidates_only_the_union_not_the_surface`, `mousemove_with_unchanged_clamped_selection_does_not_repaint` | Solo se repinta lo que cambia; nunca la superficie entera |
| Drag y cancelación | `capture.rs` | `drag_outcome_ignores_stale_releases_and_normalizes_real_drags`, `drawn_selection_matches_the_rectangle_captured_on_release`, `cancel_is_idempotent_and_keeps_a_completed_selection` | La liberación manda sobre el último move; cancelar es idempotente |
| Límite de memoria | `capture.rs` | `snapshot_budget_caps_extreme_virtual_bounds` | 128 MiB por DIB |
| Diagnóstico | `capture.rs` | `diag_switch_is_strictly_opt_in`, `diag_report_has_the_documented_shape_and_no_paths`, `external_marks_are_bounded_buffered_and_rendered_relative_to_entry` | Solo `CAPTURADOR_DIAG=1`; sin rutas; marcas acotadas |
| DIB/GDI sintética | `capture.rs` | `darken_dib_bits_darkens_color_in_place_and_sets_x`, `darken_dib_bits_rejects_null_bits_zero_extent_and_overflow`, `crop_pipeline_synthetic_dib_negative_origin_reverse_drag_holes_and_png_roundtrip`, `crop_pipeline_clamped_release_and_cancel_through_the_production_path` | DIB real en memoria, sin ventana; oscurecido in place |
| PNG | `capture.rs` | `opaque_capture_png_is_rgb8_and_decodes_pixel_identical`, `capture_png_keeps_rgba8_when_any_pixel_has_real_transparency`, `capture_png_rejects_mismatched_dimensions_and_partial_pixels` | RGB8 si opaco, RGBA8 si hay transparencia; rechazo de dimensiones |
| Contrato y geometría de pantalla | `capture_modes.rs` | `contract_variants_are_exactly_the_five_requested_modes`, `exclusive_rect_preserves_*) (3)`, `output_validation_*) (2)`, `virtual_desktop_metrics_*) (2)`, `win32_exclusive_rect_conversion_does_not_assume_zero_origin`, `process_exclusion_requires_same_nonzero_pid_but_fails_closed_in_win32_wrapper`, `hard_painting_failure_is_not_user_cancellation_without_win32`, `failed_overlay_paint_surfaces_as_error_while_only_cancel_returns_none`, `enum_callback_*) (2)` | Cinco modos exactos; origen negativo; fallo duro ≠ cancelación |
| Picker puro | `capture_modes.rs` | `hover_target_equality_compares_hwnd_and_every_rectangle_edge`, `frame_change_dirty_is_only_the_changed_union_and_none_when_unchanged`, `hover_invalidation_region_is_the_padded_frame_in_client_space`, `window_facts_cache_reuses_fresh_entries_and_requeries_after_ttl`, `window_facts_classification_skips_hidden_cloaked_and_own_windows`, `keyboard_cancel_confirm_and_wait_are_distinguished_without_sending_keys`, `cancellation_clears_pending_selection_and_marks_done_without_win32`, `hit_testing_is_half_open_signed_and_rejects_empty_rectangles`, `hover_frame_maps_signed_screen_rect_to_virtual_overlay_without_scaling`, `premultiplied_pixels_keep_every_picker_pixel_hit_testable`, `geometry_never_rescales_for_dpi_and_output_len_matches_rgba_contract` | Hit-testing, caché TTL, teclas, cancelación, alfa premultiplicado |
| Vectores REG-01 | `capture_modes.rs` | `t1_single_pixel_drag…`, `t2_one_pixel_selection_at_virtual_edges_and_seam`, `t3_mixed_dpi_layout_keeps_physical_bounds`, `t4_dpi_awareness_check_is_fail_closed_in_all_five_modes`, `t5_png_of_the_production_crop_decodes_to_identical_pixels`, `t6_reverse_drag_with_release_outside_is_clamped_not_shifted`, `t7_monitor_hole_between_frames_is_opaque_black_and_selectable`, `t8_release_not_last_move_is_the_rectangle_that_gets_cropped`, `t9_degenerate_zero_width_or_height_selection_yields_no_image`, `t10_dpi_scale_factors_never_rescale_the_same_synthetic_dib`, `t11_padded_stride_snapshot_is_rejected_not_misread`, `t12_single_production_crop_route_and_png_file_roundtrip` | Extremo a extremo sintético del pipeline de producción |
| Sonda real | `capture_modes.rs` | `reg01_t7_real_virtual_rect_matches_monitor_union_probe` (`#[ignore]`) | Métricas reales vs unión de monitores; opt-in |

### 4.2 Pruebas nuevas necesarias

| Nombre propuesto | Qué garantiza | Dónde |
|---|---|---|
| `mock_capture_is_an_explicit_error_not_cancellation` | `capture(any)` en mock devuelve `Err`, nunca `Ok(None)` | `capture/mock.rs` |
| `mock_region_selection_is_an_explicit_error` | `select_region()` en mock devuelve `Err` | `capture/mock.rs` |
| `mock_diag_mark_is_a_noop` | `diag_mark_external` no entra en pánico ni imprime en mock | `capture/mock.rs` |
| `portable_png_encoding_works_without_a_windows_backend` | `encode_capture_png` + decode con `image` en cualquier host | `capture/pixels.rs` |
| `portable_signatures_do_not_mention_win32_types` | Compila solo si `capture`/`select_region` tienen firmas portables | `capture/mod.rs` |
| `gdi_owners_do_not_leak_handles` | `GetGuiResources(GR_GDIOBJECTS)` estable tras crear/soltar N DIB/pinceles/superficies | `capture/windows/gdi.rs` (DIB/pinceles) y `picker.rs` (superficie) |
| `only_owners_need_drop` | `needs_drop::<BorrowedHdc>() == false`, `needs_drop::<Dib>() == true` | `gdi.rs` |
| `paint_composes_selection_and_label_into_a_memory_dc` | `paint_dirty` pinta sobre un DC de memoria con DIBs reales y produce píxeles esperados, sin ventana | `overlay.rs` |
| `capture_callers_do_not_name_the_legacy_module` | Ningún llamador contiene `crate::capture` ni `windows_sys` | `ui/tests.rs` o test de plataforma |

### 4.3 Comandos de verificación

- `cargo check --locked --tests` → 0 errores, 0 avisos.
- `cargo test --locked` → 887+ passed, 3 ignored (sonda real, sonda de clipboard,
  registro manual de startup).
- `cargo test --locked capture` → 105+ passed, 1 ignored.
- `cargo test --locked platform::capture` → geometría, píxeles, mock.
- `cargo check --locked --target x86_64-unknown-linux-gnu` → **pendiente**:
  hoy falla en `psm` (sin `x86_64-linux-gnu-gcc`) y `blake3` (sin `cc`),
  antes de llegar a este crate.
- `cargo fmt --check`.
- `rg "windows_sys" src --glob "!src/platform/**"` → sin altas nuevas.
- `rg "crate::capture" src` → solo documentación (o vacío) tras el paso 9.

## 5. Sin equivalente portable

| Capacidad | ¿Portable? | Backend mock/Linux | ¿Trait? |
|---|---|---|---|
| `Region`, `CaptureMode` | Sí | Disponibles | No |
| Geometría de selección, huecos, crop, canales, PNG | Sí | Disponibles y probados | No |
| `encode_capture_png` | Sí | Disponible | No |
| `diag_mark_external` | Firma sí; reloj no | No-op | No |
| `select_region` | No | `Err` explícito | No hoy |
| `capture(Region)` | No (hereda overlay) | `Err` explícito | No hoy |
| `capture(Window)` | No (picker, DWM, layered) | `Err` explícito | No hoy |
| `capture(Monitor/Primary/Desktop)` | El concepto sí; la fuente de métricas y el snapshot no | `Err` explícito | No hoy |
| `ensure_per_monitor_v2` | No (PMv2 es Windows) | No-op interno | No |
| GDI/DIB, DC, `HBITMAP` | No | No existen | No |
| Ventana, clase, WndProc, bucle | No | No existen | No |
| Captura de ratón, foco, foreground | No | No existen | No |

**Recomendación:** no introducir un trait todavía. La fachada mantiene funciones
libres con las mismas firmas y el mock devuelve un `Err` explícito (nunca
`Ok(None)`, que significa cancelación del usuario). Cuando exista un backend
Linux real, el trait natural sería:

```text
trait ScreenCapture {
    fn select_region(&self) -> Result<Option<Region>, String>;
    fn capture(&self, mode: CaptureMode) -> Result<Option<Region>, String>;
}
```

con `WindowId` y `CapturedFrame` opacos si el picker o el snapshot tienen que
cruzar. Introducirlo antes de tener la segunda implementación solo añadiría ruido
(la misma conclusión del inventario XPLAT-00 para `platform`).

## 6. Trampas conocidas

1. **`ui/tests.rs` compara texto fuente.** `ui_source("capture_flow")` se usa en
   `ui/tests.rs:685` (busca exactamente `platform::CaptureVisibility::hide_windows(`)
   y en `ui/tests.rs:1071` (exige `s.show_gallery();` ausente,
   `s.show_toast(id, path, created, dimensions, session);` presente y
   `Self::request_capture_sound(` exactamente una vez, en ese orden). Cualquier
   renombrado de `diag_mark_external` o reordenación en `capture_flow.rs` puede
   romperlas aunque el comportamiento sea idéntico.
2. **`#[path]`.** `capture.rs:170` declara `#[path = "capture_modes.rs"]`. Si se
   mueve solo uno de los dos archivos, el módulo deja de compilar. Mantener el
   `#[path]` relativo al nuevo directorio o mover ambos juntos.
3. **`include_str!` relativo al archivo.** `capture_modes.rs` lee
   `include_str!("capture.rs")` y `include_str!("capture_modes.rs")` en t4, t10 y
   t12. Tras el movimiento hay que apuntarlos a los nuevos nombres; un
   `include_str!` que resuelve a otro archivo del mismo directorio compila pero
   prueba lo que no es.
4. **`production_source` corta en `"mod tests {"`.** Si un archivo movido gana un
   `mod tests` anidado antes del principal, las pruebas estructurales miran solo
   la mitad del fuente. Mantener un único `mod tests` por archivo o cambiar el
   helper.
5. **t4/t10/t12 se debilitan al partir el archivo.** t4 cuenta
   `fn ensure_per_monitor_v2(`, `AreDpiAwarenessContextsEqual(current/after` y
   `ensure_per_monitor_v2()?` (4) en los dos archivos; t10 prohíbe
   `GetDpiForMonitor`, `GetSystemMetricsForDpi`, `as f32/f64`, etc. en el fuente
   de producción; t12 cuenta `fn crop_bgra_to_rgba(` (1), `fn crop_rgba(` (1) y
   `super::crop_dib_bgra_to_rgba(` (1). Si el código se reparte en más archivos,
   hay que escanearlos todos o las pruebas pasan por vacuidad.
6. **Dependencia circular `platform ↔ capture`.** La dirección permitida es
   `platform::capture::windows` → `platform::capture::{geometry,pixels}`; la
   fachada `platform::capture::mod` reexporta el backend. Nunca al revés: la
   geometría pura no debe importar `platform::windows` ni `ui`.
7. **`#[allow(unsafe_code)]` en `main.rs`.** El crate tiene `#![deny(unsafe_code)]`
   y cada módulo con `unsafe` lleva su `allow`. Al mover captura bajo
   `platform` hay que quitar el `allow` de `mod capture` (lo hereda de
   `platform`) y no tocar el de `platform`. Si queda un shim `#[path] mod capture`,
   necesita su propio `allow`.
8. **Colisión de nombres `capture`.** `platform/mod.rs` hace `pub use windows::*;`.
   Si `platform/windows/mod.rs` declara `pub mod capture`, el glob puede crear
   `platform::capture` y chocar con la fachada `platform::capture`. Por eso el
   backend vive en `platform/capture/windows/`.
9. **Nombres duplicados entre los dos archivos.** `os_error`, `wide`,
   `release_capture_if_ours`, `cursor_pos`, `gdi_obj_ok`/`gdi_handle_ok` existen
   en ambos con firmas parecidas pero no idénticas (`cursor_pos` devuelve `PointI`
   con fallback en overlay y `Option<POINT>` en el picker). Un `pub use overlay::*;`
   + `pub use modes::*;` produce ambigüedad. Deduplicar en `win32.rs` o exportar
   solo las entradas.
10. **Propiedad GDI.** `OverlayState` **no** posee `original_dc`, `dimmed_dc`,
    pinceles ni fuente: los toma prestados de locales de `run_overlay`; solo posee
    `PaintBuffer`. Convertirlo en propietario “por comodidad” produce doble
    liberación. `PickerSurface` sí posee DC+bitmap.
11. **Orden de teardown.** Destruir la ventana antes de reclamar el `Box`, y
    reclamar el `Box` antes de que caigan los locales GDI/clase. Cambiar el orden
    deja un WndProc con contexto colgante o una clase registrada con ventana viva.
12. **Reentrancia de Win32.** `SetCapture`, `ReleaseCapture`, `DefWindowProcW`,
    `BeginPaint`, `EndPaint`, `SetFocus`, `SetForegroundWindow`, `DestroyWindow`
    pueden reenviar mensajes. No mantener `&`/`&mut` a `OverlayState`/
    `WindowPickState` a través de esas llamadas (el código actual ya lo documenta).
13. **`WM_QUIT` y `WM_HOTKEY`.** El bucle re-postea `WM_QUIT` con el `wParam`
    original y descarta `WM_HOTKEY` anidados. No “simplificar” esto al mover.
14. **DPI.** `ensure_per_monitor_v2` debe ejecutarse antes de crear ventanas y
    devolver `Err` con el mismo mensaje si el proceso no es PMv2; t4 lo fija.
15. **Afinidad de hilo.** La captura corre en el worker `capturador-capture`;
    mover llamadas al hilo de UI o crear hilos nuevos rompe foco/captura.
16. **`CAPTURADOR_DIAG` es global y cacheado.** Los tests de diagnóstico comparten
    `OnceLock`/`Mutex`; si se reparten en módulos de test distintos pueden
    ejecutarse en paralelo y contaminarse. Mantenerlos juntos o serializarlos.
17. **`#![cfg_attr(not(test), expect(dead_code, …))]` en `capture_modes.rs`.**
    Al partir el archivo, algunos ítems pasan a usarse desde otro módulo y el
    `expect` puede dejar de cumplirse (o quedarse corto). Ajustarlo al final del
    paso, no eliminarlo a ciegas.
18. **El gate maestro sigue en `main.rs`.** `mod platform` es `#[cfg(windows)]`,
    así que esta migración no hace la app multiplataforma por sí sola: prepara la
    fachada. No prometer compilación no-Windows hasta la fase que quite el gate.

## 7. Criterio de salida

- [ ] `src/capture.rs` y `src/capture_modes.rs` ya no existen.
- [ ] `main.rs` ya no declara `mod capture;` ni tiene el alias `crate::capture`.
- [ ] Ningún ítem de `platform::capture` expone un tipo Win32.
- [ ] `platform::capture` compila en Windows con el backend real y en mock con `Err`.
- [ ] `cargo test --locked`: 887+ passed, 3 ignored, 0 failed.
- [ ] `cargo check --locked --tests`: 0 avisos.
- [ ] t4/t10/t12 siguen mordiendo (no pasan por vacuidad) tras el split.
- [ ] Test de fugas GDI en verde y conteo manual de GDI objects estable.
- [ ] Manual: región, ventana, monitor, primario, escritorio; Escape; Alt+Tab;
      multi-monitor; `CAPTURADOR_DIAG=1`.
- [ ] `cargo check` cruzado a Linux: **pendiente** del toolchain C (no es un
      fallo de esta migración).

## Anexo · Diferencias de conteo con XPLAT-00

El inventario XPLAT-00 contaba «≈378 bloques/funciones `unsafe`» y 289 en captura;
este informe cuenta apariciones del token `unsafe` (295 en captura: 176 + 119),
incluyendo declaraciones `unsafe fn` y comentarios. Los usos de `windows_sys`
(46) y el número de tests (105) coinciden con la lectura del código.
