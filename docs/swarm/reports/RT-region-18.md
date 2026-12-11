# RT-region-18 - Timing del parpadeo al abrir el selector de región

- **Tarea:** RT-region-18 (subagente de R-01; ángulo exclusivo: timing del flicker al abrir el selector).
- **Estado:** **ABIERTO / NO RESUELTO.** Este informe no confirma ni descarta ninguna hipótesis de F1-01; solo ordena la secuencia real, identifica dónde instrumentar y concreta un plan de medición.
- **Alcance:** `src/capture.rs` y `src/ui.rs`, leídos desde el ángulo hide -> flush -> snapshot -> oscurecido -> creación -> show -> activación -> invalidación -> `UpdateWindow` -> primer `WM_PAINT`. Se usa `src/platform.rs` y `src/capture_modes.rs` solo como contexto de llamada/comparador.
- **Modo:** solo lectura estática. No se compiló, no se ejecutó `cargo` y no se modificó ninguna fuente. El único artefacto escrito es este informe.
- **Referencias de estado:** `docs/swarm-status.md:14` (F1-01 abierto, no marcar resuelto sin reproducción + medición) y `docs/plan.md:9-21` (hipótesis y plan de medición).
- **Líneas:** verificadas sobre la copia leída el 2026-12-07 (`capture.rs` = 2344 líneas). Otros informes pueden citar líneas desplazadas; este informe usa las de la copia actual.

## 1. Resumen ejecutivo

1. La secuencia real **no** es un único `BitBlt` ni un único `DwmFlush` pegado al hide. El hide ocurre en el hilo de UI; el `DwmFlush` ocurre después en el hilo `capturador-capture`; y antes de crear la ventana hay **dos BitBlt de frame completo** (snapshot del escritorio y copia a la DIB atenuada), un `GdiFlush` por BitBlt, un oscurecido por píxel de todo el escritorio virtual, reserva de dos DIB de frame completo, enumeración de monitores, brushes/fuente y registro de clase.
2. El tramo más sospechoso para H1 sigue siendo el mismo: `ShowWindow(SW_SHOW)` en `capture.rs:1733` ocurre **antes** de `InvalidateRect`/`UpdateWindow` (`:1761-1762`); la clase no tiene `hbrBackground` (`:1042-1051`) y `WM_ERASEBKGND` devuelve 1 sin borrar (`:1408`). Entre el show y el primer `WM_PAINT` la ventana topmost cubre todo el escritorio virtual sin contenido definido.
3. El tramo más sospechoso para H2 es el "dead air": el escritorio queda sin panel desde `ui.rs:301-309` hasta el primer frame atenuado. Incluye thread spawn, `DwmFlush` (`platform.rs:192`), enumeración de monitores, dos DIB, BitBlt #1 (`capture.rs:937`), `GdiFlush` (`:949`), `mask_monitor_holes` si hay huecos (`:959-966`), BitBlt #2 (`:1621`), `GdiFlush` (`:1634`), `darken_dib_bits` (`:1643`, bucle escalar en `:564-591`), recursos, registro de clase, `CreateWindowExW`, show, `SetWindowPos`, `SetForegroundWindow`, `SetFocus`, chequeo de activación, invalidación y `UpdateWindow`.
4. Hay dos puntos de activación no evidentes en el plan: `ShowWindow(SW_SHOW)` ya activa (`SW_SHOW`, no `SW_SHOWNA`) y `SetWindowPos(HWND_TOPMOST, SWP_NOMOVE + SWP_NOSIZE)` en `:1734` **no** incluye `SWP_NOACTIVATE`; después se llama `SetForegroundWindow` (`:1735`) y `SetFocus` (`:1736`). El chequeo `GetForegroundWindow()==hwnd || GetFocus()==hwnd` (`:1737`) mezcla dos conceptos distintos; si falla se muestra y se destruye la ventana (`:1738-1758`), que es el camino de destello de H5.
5. No hay instrumentación actual. Para medir hacen falta marcas QPC dentro de la app (build de medición) y, en paralelo, un arnés externo con `SetWinEventHook` + grabación a 120/240 fps. Las marcas QPC prueban cuándo el hilo llamó a Win32/GDI, **no** cuándo DWM presentó el frame; la grabación externa es la única prueba de lo que ve el usuario.
6. Bloqueo principal: `ui.rs` y `platform.rs` son del hub, `capture.rs` está en revisión R-01 y `Cargo.toml` es del hub. Añadir QPC crudo requiere la feature `Win32_System_Performance`, que hoy no está en `Cargo.toml:23-29`; como alternativa sin tocar Cargo se puede usar `std::time::Instant` (respaldado por QPC en Windows), pero no es QPC crudo.

## 2. Secuencia real observada en código

### 2.1. Hilo de UI (Rune), antes de lanzar el worker

| # | Paso | Anclaje | Notas de timing |
|---|---|---|---|
| 0 | `start_capture` entra, comprueba `busy`, guarda `panel`/`handle`, lee secuencia del portapapeles | `ui.rs:290-298` | `t0` lógico del flujo |
| 1 | `CaptureVisibility::hide_windows(panel, hud, gallery)` | `ui.rs:301-309` | Llamada síncrona en el hilo de UI |
| 1.1 | Por ventana: `IsWindowVisible`, `IsIconic`, `GetForegroundWindow`, `ShowWindow(SW_HIDE)`, verificación `IsWindowVisible==0` | `platform.rs:61-80` | Si está minimizada u oculta, `hide` devuelve `Ok(None)` y no hay `SW_HIDE` (`platform.rs:69-70`) |
| 1.2 | `fallback_focus = GetForegroundWindow()` | `platform.rs:143` | Se usa al restaurar, no al abrir |
| 2 | `busy = true`; `thread::Builder::new().name("capturador-capture").spawn(...)` | `ui.rs:310-322` | El spawn es el único paso entre el hide y el worker |
| 3 | En el worker: `platform::sync_compositor()` y luego `capture(mode)` | `ui.rs:324-326` | El `DwmFlush` no ocurre en el hilo de UI |

### 2.2. Hilo worker: `DwmFlush` y snapshot

| # | Paso | Anclaje | Notas de timing |
|---|---|---|---|
| 4 | `platform::sync_compositor()` -> `DwmFlush()` | `platform.rs:190-200`, llamada en `:192` | Puede esperar hasta el siguiente vblank; se llama **una vez**, antes de enumerar monitores y antes de cualquier BitBlt |
| 5 | `capture(Region)` -> `capture::select_region()` -> `select_region_impl()` | `capture_modes.rs:140-142`; `capture.rs:159-161`, `:1574` | `Region` delega en `select_region` |
| 6 | `ensure_per_monitor_v2()` | `capture.rs:1575` | Comprobaciones de DPI; normalmente no hace trabajo pesado |
| 7 | `monitor_rects()` (`EnumDisplayMonitors`) | `capture.rs:1577`, `:893-906` | Enumeración síncrona |
| 8 | `GetSystemMetrics(SM_*VIRTUALSCREEN)` y `check_snapshot_size` | `capture.rs:1583-1599` | Calcula el rectángulo virtual, puede tener origen negativo y huecos |
| 9 | `capture_virtual_desktop`: `ScreenDC::new`, `Dib::new_blank` (DIB original), **BitBlt #1** del escritorio virtual, `GdiFlush` | `capture.rs:1602`, `:917-968` | BitBlt en `:937`; `GdiFlush` en `:949`; es el snapshot real |
| 10 | Si `virtual_screen_has_holes`: `mask_monitor_holes` sobre toda la DIB original | `capture.rs:959-966`, `:408-442` | Bucle por píxel del rectángulo virtual completo; solo si hay huecos |
| 11 | `run_overlay(origin, width, height, original_dib)` | `capture.rs:1604`, `:1607` | Empieza la preparación del overlay |

### 2.3. Hilo worker: preparación, creación, show y primer pintado

| # | Paso | Anclaje | Notas de timing |
|---|---|---|---|
| 12 | `Dib::new_blank` para la DIB atenuada | `capture.rs:1618` | Segunda reserva de frame completo |
| 13 | **BitBlt #2**: copia `original_dc` -> `dimmed_dc`; `GdiFlush` | `capture.rs:1621-1634` | Frame completo otra vez; `GdiFlush` en `:1634` |
| 14 | `darken_dib_bits(dimmed_dib.bits, w, h)` | `capture.rs:1643`, `:564-591` | Bucle escalar por píxel de todo el escritorio virtual; en `dev` puede ser dominante |
| 15 | Brushes de borde/fondo, `CreateFontW`, `GetForegroundWindow`/`GetFocus`/`GetCursor` | `capture.rs:1645-1682` | Recursos y snapshot de foco previo |
| 16 | `ClassRegistration::new()` (`RegisterClassExW`) | `capture.rs:1684`, `:1030-1060` | Nombre de clase `CapturadorSelectRegion_{pid}_{id}` (`:1039`) |
| 17 | `Box::new(OverlayState)` y `Box::into_raw` | `capture.rs:1687-1703` | El contexto existe antes de crear la ventana |
| 18 | **`CreateWindowExW`** con `WS_EX_TOPMOST + WS_EX_TOOLWINDOW`, `WS_POPUP`, **sin `WS_VISIBLE`** | `capture.rs:1705-1720` | `WM_CREATE` guarda `ctx_ptr` (`:1350-1360`) |
| 19 | **`ShowWindow(hwnd, SW_SHOW)`** | `capture.rs:1733` | `SW_SHOW` activa; la ventana ya es visible, pero aún no se ha pintado |
| 20 | `SetWindowPos(hwnd, HWND_TOPMOST, 0,0,0,0, SWP_NOMOVE + SWP_NOSIZE)` | `capture.rs:1734` | Redundante con `WS_EX_TOPMOST`; sin `SWP_NOACTIVATE`; puede generar z-order/activación extra |
| 21 | `SetForegroundWindow(hwnd)` | `capture.rs:1735` | Puede bloquear o ser denegado por la política de foreground |
| 22 | `SetFocus(hwnd)` | `capture.rs:1736` | Foco por hilo; el retorno no se comprueba |
| 23 | Chequeo de activación: `GetForegroundWindow()==hwnd || GetFocus()==hwnd` | `capture.rs:1737` | Mezcla foreground y foco de hilo; registrar ambos por separado |
| 24 | Si no está activada: teardown, `DestroyWindow`, restaurar foco/cursor y `Err` | `capture.rs:1738-1758` | Camino de destello H5; `DestroyWindow` en `:1744` |
| 25 | **`InvalidateRect(hwnd, NULL, 0)`** | `capture.rs:1761` | `bErase=0`: no borra fondo |
| 26 | **`UpdateWindow(hwnd)`** | `capture.rs:1762` | Envía el primer `WM_PAINT` de forma síncrona si la ventana es visible y hay región de actualización |
| 27 | **Primer `WM_PAINT`** | `capture.rs:1383-1407` -> `paint()` `:1140-1214` | `BeginPaint` `:1385`; BitBlt de `ps.rcPaint` desde `dimmed_dc` `:1156-1168`; BitBlt de la selección desde `original_dc` `:1187-1199`; borde/etiqueta `:1213`; `EndPaint` `:1401` |
| 28 | Bucle modal | `capture.rs:1772-1805` | Primeros 500 ms: aquí se ven cancelaciones espurias |
| 29 | Teardown y restauración | `capture.rs:1809-1848`; `ui.rs:328-332` | Fuera del flicker de apertura, pero relevante para H7 |

### 2.4. Correcciones a la secuencia mental del plan

- **Hay dos BitBlt de frame completo antes de crear la ventana**, no uno: snapshot (`capture.rs:937`) y copia a la DIB atenuada (`:1621`).
- **El oscurecido ocurre antes de `CreateWindowExW`** (`:1643` vs `:1705`), no después del show. Eso reduce trabajo después de mostrar, pero no elimina el hueco show -> primer paint.
- **`mask_monitor_holes` ocurre antes de la copia atenuada** (`:959-966` vs `:1621`), y solo si hay huecos. El plan lo cita después del oscurecido; el orden real es snapshot -> máscara -> copia -> oscurecido.
- **`DwmFlush` está en el hilo worker** (`platform.rs:192`), no en el hilo que hace `ShowWindow(SW_HIDE)` (`platform.rs:73`). No hay un flush en el hilo de UI después del hide.
- **Entre `ShowWindow` y `SetForegroundWindow` hay `SetWindowPos`** (`:1734`), y después `SetFocus` (`:1736`) y un chequeo de activación (`:1737`). El plan no los enumera.
- **`UpdateWindow` no garantiza que el frame esté compuesto por DWM**: solo fuerza el `WM_PAINT` de GDI. El primer frame visible puede ser posterior a `UpdateWindow` y a `EndPaint`.

## 3. Ventanas de riesgo de flicker (hipótesis, ninguna confirmada)

### H1 - Frame vacío entre `ShowWindow` y el primer `WM_PAINT`

- Ventana: `t_show` (`capture.rs:1733`) -> `t_first_paint` (`capture.rs:1383`).
- La clase se registra sin `hbrBackground` (`WNDCLASSEXW::default()` en `:1042-1051`), `WM_ERASEBKGND` devuelve 1 sin pintar (`:1408`) y la ventana se crea sin `WS_VISIBLE` (`:1710`) pero se muestra con `SW_SHOW` antes de invalidar/pintar (`:1761-1762`).
- Discriminador: si el primer `WM_PAINT` entra dentro de `UpdateWindow` (entre `t_update_begin` y `t_update_end`) y la grabación muestra >=1 frame negro/indefinido entre el hide y el primer frame atenuado, H1 gana peso. Si el primer `WM_PAINT` ocurre durante `ShowWindow`/`SetWindowPos` (antes de `t_show_end`/`t_topmost_end`), el hueco lógico es menor, pero DWM aún puede componer un frame vacío.

### H2 - "Dead air" entre el hide y el primer frame atenuado

- Ventana: `t_hide_end` (`ui.rs:309`) -> `t_first_paint_end` (`capture.rs:1401`).
- Contiene: spawn, `DwmFlush` (hasta un vblank), enumeración de monitores, dos reservas de DIB de frame completo, BitBlt #1, `GdiFlush`, máscara de huecos opcional, BitBlt #2, `GdiFlush`, oscurecido por píxel, brushes/fuente, registro de clase, creación, show, `SetWindowPos`, `SetForegroundWindow`, `SetFocus`, chequeo, invalidación y `UpdateWindow`.
- `darken_dib_bits` (`:564-591`) y `mask_monitor_holes` (`:408-442`) son bucles escalares sobre el rectángulo virtual completo; en `dev`, multi-monitor grande o huecos, pueden dominar. Medir por separado.

### H3 - Primer `WM_PAINT` no atómico

- Ventana: `t_paint_bitblt_begin` (`capture.rs:1156`) -> `t_paint_bitblt_end` (`:1168`), y el BitBlt interior (`:1187-1199`).
- El primer paint copia `ps.rcPaint` (normalmente todo el cliente) desde `dimmed_dc`; si el driver/DWM parte la operación o el `rcPaint` no cubre todo el cliente, la grabación puede mostrar mitad atenuada/mitad vacía.
- Medir `ps.rcPaint` (left/top/right/bottom), si es igual al cliente, y la duración del BitBlt.

### H4 - `DwmFlush` no sincroniza la ocultación de Rune

- `ShowWindow(SW_HIDE)` se ejecuta en el hilo de UI (`platform.rs:73`); `DwmFlush` se ejecuta después en el worker (`platform.rs:192`). No hay flush en el hilo de UI ni una espera explícita a que la composición retire el panel.
- Si el snapshot (`capture.rs:937`) contiene píxeles del panel, el overlay atenuado mostrará un "fantasma" del panel. Discriminador barato: patrón de prueba con un marcador de color único detrás/donde está el panel; comprobar el píxel correspondiente en la DIB original antes de crear el overlay, o buscar el color del panel en la grabación del primer frame atenuado.

### H5 - Activación denegada / cancelación espuria

- `ShowWindow(SW_SHOW)` ya intenta activar; `SetWindowPos` sin `SWP_NOACTIVATE` puede volver a intentarlo; `SetForegroundWindow` puede fallar; `SetFocus` puede dar foco de hilo aunque no haya foreground. El chequeo OR (`capture.rs:1737`) puede dar falso positivo/negativo.
- Si el chequeo falla, la ventana se muestra y se destruye en `:1744`; el usuario ve un destello. Si `WM_ACTIVATE(WA_INACTIVE)` llega después del show, `capture.rs:1512-1522` cancela y el teardown ocurre igual.
- Medir `activated`, `fg_eq`, `focus_eq`, retorno de `SetForegroundWindow`/`SetFocus`/`SetWindowPos`/`ShowWindow`, y motivo/tiempo de teardown. Probar con Capturador en foreground y con otra app en foreground (hotkey global).

### H6 - Z-order/activación extra por `SetWindowPos`

- `SetWindowPos(HWND_TOPMOST, ...)` en `:1734` es redundante con `WS_EX_TOPMOST` y no lleva `SWP_NOACTIVATE`; puede generar `WM_WINDOWPOSCHANGING/CHANGED` y activación adicional. Medir cuántos `WM_ACTIVATE`/`WM_WINDOWPOSCHANGED` llegan entre `t_show_end` y `t_setfg_end`; comparar una variante sin esa llamada solo como experimento, no como fix.

### H7 - Restauración con frame viejo (más al cerrar)

- `show()` usa `SW_SHOWNA` (`platform.rs:88`) y la restauración ocurre después del teardown y del `handle.update` (`ui.rs:328-332`). Fuera del alcance de apertura, pero la misma instrumentación de teardown puede medirlo.

## 4. Dónde instrumentar `QueryPerformanceCounter`

### 4.1. Requisito de build y propiedad

- `Cargo.toml:23-29` habilita `Win32_Graphics_Dwm`, `Win32_Graphics_Gdi`, etc., pero **no** `Win32_System_Performance`. Para QPC crudo hay que añadir esa feature y usar:

```rust
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
```

  (`QueryPerformanceCounter`/`QueryPerformanceFrequency` están en `windows-sys-0.61.2/src/Windows/Win32/System/Performance/mod.rs:129-130`.)
- `Cargo.toml` es del hub: la feature debe autorizarla el coordinador. Alternativa sin tocar Cargo: `std::time::Instant` (en Windows está respaldado por QPC). No usar `GetTickCount64` (resolución ~15.6 ms).
- `capture.rs` y `platform.rs` ya tienen `#[allow(unsafe_code)]` (`main.rs:9-12`, `:31-32`); `ui.rs` no (`main.rs:36`). Para no añadir `unsafe` a `ui.rs`, exponer un wrapper seguro desde un módulo de probe y llamarlo desde `ui.rs`, o instrumentar el hide desde el arnés externo con WinEvents.
- El probe debe compilarse solo en un build de medición (feature `flicker-probe` o rama separada), no en producción. Nada de `println!`/`OutputDebugString` dentro del wndproc; almacenar y volcar al final.

### 4.2. Marcas mínimas y marcas completas

Las marcas mínimas para responder al plan son: `t0`, `t_hide_end`, `t_flush_end`, `t_snapshot_end`, `t_dim_copy_end`, `t_darken_end`, `t_create_end`, `t_show_end`, `t_activate_check`, `t_invalidate_end`, `t_update_end`, `t_paint_msg_enter`, `t_paint_bitblt_end`, `t_paint_end`. Las marcas completas permiten separar culpas:

| ID | Marca | Anclaje exacto | Hilo | Qué mide |
|---|---|---|---|---|
| T0 | `t0` | `ui.rs:290` (entrada de `start_capture`) | UI | Origen del flujo |
| T1 | `t_hide_begin` | `ui.rs:301` (antes de `hide_windows`) | UI | Inicio del hide |
| T2 | `t_hide_end` | `ui.rs:309` (después de `hide_windows`) | UI | Hide lógico completo |
| T3 | `t_hide_win_begin` | `platform.rs:73` (antes de `ShowWindow(SW_HIDE)`) | UI | Coste del hide por ventana |
| T4 | `t_hide_win_end` | `platform.rs:76` (después de verificar `IsWindowVisible`) | UI | Hide verificado, no composición |
| T5 | `t_spawn` | `ui.rs:322` (antes de `spawn`) | UI | Coste de crear el worker |
| T6 | `t_worker_start` | `ui.rs:324` (inicio de la closure) | worker | Arranque real del worker |
| T7 | `t_flush_begin` | `ui.rs:326` / `platform.rs:190` | worker | Antes de `DwmFlush` |
| T8 | `t_flush_end` | `platform.rs:192` (después de `DwmFlush`) | worker | Espera de composición; registrar HRESULT |
| T9 | `t_capture_begin` | `capture.rs:1574` | worker | Entrada a `select_region_impl` |
| T10 | `t_monitors_done` | `capture.rs:1577` | worker | Enumeración de monitores |
| T11 | `t_metrics_done` | `capture.rs:1590` | worker | Métricas del escritorio virtual |
| T12 | `t_snapshot_alloc_end` | `capture.rs:931` | worker | DIB original reservada |
| T13 | `t_snapshot_bitblt_begin` | `capture.rs:936` | worker | Antes del BitBlt #1 |
| T14 | `t_snapshot_bitblt_end` | `capture.rs:948` | worker | BitBlt #1 terminado |
| T15 | `t_snapshot_gdiflush_end` | `capture.rs:949` | worker | GDI flush del snapshot |
| T16 | `t_holes_begin` | `capture.rs:959` | worker | Inicio de máscara (solo si hay huecos) |
| T17 | `t_holes_end` | `capture.rs:966` | worker | Fin de máscara |
| T18 | `t_snapshot_end` | `capture.rs:968` / `:1602` | worker | Snapshot completo |
| T19 | `t_dim_alloc_end` | `capture.rs:1618` | worker | DIB atenuada reservada |
| T20 | `t_dim_copy_begin` | `capture.rs:1621` | worker | Antes del BitBlt #2 |
| T21 | `t_dim_copy_end` | `capture.rs:1633` | worker | BitBlt #2 terminado |
| T22 | `t_dim_gdiflush_end` | `capture.rs:1634` | worker | GDI flush de la copia |
| T23 | `t_darken_begin` | `capture.rs:1643` | worker | Antes del bucle de oscurecido |
| T24 | `t_darken_end` | `capture.rs:1643` | worker | Fin del oscurecido |
| T25 | `t_resources_done` | `capture.rs:1678` | worker | Brushes/fuente |
| T26 | `t_class_done` | `capture.rs:1684` | worker | `RegisterClassExW` |
| T27 | `t_create_begin` | `capture.rs:1705` | worker | Antes de `CreateWindowExW` |
| T28 | `t_create_end` | `capture.rs:1720` | worker | Ventana creada (incluye `WM_CREATE`) |
| T29 | `t_show_begin` | `capture.rs:1733` | worker | Antes de `ShowWindow` |
| T30 | `t_show_end` | `capture.rs:1733` | worker | Ventana mostrada; registrar `IsWindowVisible` |
| T31 | `t_topmost_end` | `capture.rs:1734` | worker | `SetWindowPos` terminado; registrar `WM_ACTIVATE` acumulados |
| T32 | `t_setfg_end` | `capture.rs:1735` | worker | `SetForegroundWindow` terminado; registrar retorno |
| T33 | `t_setfocus_end` | `capture.rs:1736` | worker | `SetFocus` terminado; registrar `GetFocus` |
| T34 | `t_activate_check` | `capture.rs:1737` | worker | Guardar `activated`, `fg_eq`, `focus_eq` por separado |
| T35 | `t_activate_fail` | `capture.rs:1738-1758` | worker | Marca del camino de fallo |
| T36 | `t_invalidate_end` | `capture.rs:1761` | worker | `InvalidateRect` hecho |
| T37 | `t_update_begin` | `capture.rs:1762` | worker | Antes de `UpdateWindow` |
| T38 | `t_update_end` | `capture.rs:1762` | worker | Después de `UpdateWindow`; si el primer paint fue síncrono, queda entre T37 y T38 |
| T39 | `t_paint_msg_enter` | `capture.rs:1383` | worker | Entrada al primer `WM_PAINT` (solo el primero) |
| T40 | `t_paint_begin` | `capture.rs:1385` | worker | `BeginPaint` hecho |
| T41 | `t_paint_bitblt_begin` | `capture.rs:1156` | worker | Antes del BitBlt de `rcPaint` |
| T42 | `t_paint_bitblt_end` | `capture.rs:1168` | worker | BitBlt de `rcPaint` terminado |
| T43 | `t_paint_inside_end` | `capture.rs:1199` | worker | BitBlt de la selección (normalmente no hay selección en el primero) |
| T44 | `t_paint_draw_end` | `capture.rs:1213` | worker | Borde/etiqueta |
| T45 | `t_paint_end` | `capture.rs:1401` | worker | `EndPaint`; **no** implica presentación DWM |
| T46 | `t_loop_begin` | `capture.rs:1772` | worker | Bucle modal |
| T47 | `t_destroy` | `capture.rs:1826` | worker | Teardown |
| T48 | `t_restore` | `ui.rs:328-332` | UI | Restauración del panel (cierre) |

### 4.3. Esquema de probe recomendado

- Un módulo `probe` con `now()` que llame a `QueryPerformanceCounter` y `mark(id)`. Para las marcas de UI y worker, usar un `static` de `AtomicI64` por marca (o un array fijo) para que ambos hilos escriban sin locks; QPC es system-wide y comparable entre hilos.
- Para el contador de mensajes y muestras del wndproc, usar un `Probe` dentro de `OverlayState` (el `ctx_ptr` ya existe antes de `CreateWindowExW`). En `WM_CREATE`, leer `lpCreateParams` de `CREATESTRUCTW` y registrar `t_create`/`WM_CREATE` antes de `SetWindowLongPtrW`; así no se pierde el primer mensaje.
- `now()` debe ser `#[inline(always)]`; no formatear ni reservar memoria en el camino caliente. Volcar a CSV al final del teardown, con `BufWriter` y `flush`, a `%TEMP%\capturador-flicker\`.
- Frecuencia: leer `QueryPerformanceFrequency` una vez y guardarla; convertir ticks a us/ms solo al volcar. Incluir `freq`, `cfg!(debug_assertions)`, PID, arquitectura, número/rects de monitores, `GetSystemMetrics` virtuales, DPI, y `DwmGetCompositionTimingInfo` si se quiere mapear a vblank.
- `DwmGetCompositionTimingInfo(NULL, &mut info)` (feature `Win32_Graphics_Dwm` ya activa) puede dar `qpcVBlank`, `cRefresh` y `qpcRefreshPeriod`; útil para saber si `t_first_paint` cae antes/después del vblank y si el `DwmFlush` costó un periodo. Es opcional y de solo lectura.

### 4.4. Advertencia de orden

No añadir `Sleep`, `GdiFlush`, `DwmFlush` ni `UpdateWindow` extra en la corrida base: cambiaría el fenómeno. Las marcas QPC deben ser observacionales. Si se quiere estimar la presentación, hacer una **variante separada** que llame `DwmFlush` después del primer paint (y registrar ese `t_present_est`), nunca mezclarla con la base.

## 5. Contador de mensajes (primeros 500 ms y ciclo de vida)

### 5.1. Qué contar

En `overlay_wndproc_inner` (`capture.rs:1343`), antes del `match`, contar y fechar cada mensaje. En el bucle (`:1772-1805`), contar las iteraciones de `GetMessageW` y los mensajes descartados (`WM_HOTKEY` en `:1794`), para distinguir mensajes **enviados** (p. ej. `WM_PAINT` de `UpdateWindow`) de **encolados**.

Clases mínimas:

- `WM_CREATE` (`:1350`), `WM_DESTROY` (`:1361`).
- `WM_PAINT` (`:1383`): contar todos, guardar el primero, `ps.rcPaint`, si `paint()` devolvió `false`, y si el paint fue dentro de `UpdateWindow`.
- `WM_ERASEBKGND` (`:1408`): contar; recordar que devuelve 1 sin borrar.
- `WM_ACTIVATE` (`:1512`): guardar `wparam` bajo (`WA_ACTIVE`/`WA_CLICKACTIVE`/`WA_INACTIVE`) y tiempo.
- `WM_CAPTURECHANGED` (`:1496`), `WM_CANCELMODE` (`:1504`), `WM_CLOSE` (`:1551`), `WM_DISPLAYCHANGE` (`:1538`), `WM_DPICHANGED` (`:1545`).
- `WM_KEYDOWN` (`:1524`) para Escape; `WM_LBUTTONDOWN`/`WM_LBUTTONUP` (`:1416`, `:1458`) para input real.
- `WM_WINDOWPOSCHANGING`/`WM_WINDOWPOSCHANGED`, `WM_SHOWWINDOW`, `WM_NCACTIVATE`, `WM_SETFOCUS`/`WM_KILLFOCUS`, `WM_SIZE`, `WM_MOVE`, `WM_SYNCPAINT`, `WM_NCPAINT`, `WM_SETCURSOR`, `WM_MOUSEMOVE` (solo contar, no muestrear cada uno).
- Desconocidos: contar `other` y guardar el primer `msg` crudo.

### 5.2. Ventana de 500 ms

- Anclar `t_show_end` (`T30`) como origen de la ventana. Registrar todos los mensajes de ciclo de vida siempre; para `WM_MOUSEMOVE`/`WM_SETCURSOR` dejar de muestrear a los 500 ms.
- Guardar un ring buffer fijo (p. ej. 128 entradas) de `(qpc, msg, wparam, lparam)` para los primeros mensajes, sin heap. Si se llena, seguir contando y guardar solo el primero/último por clase.
- Para `WM_PAINT`, guardar hasta 32 muestras con `rcPaint`, `paint_ok` y si fue el primero; si hay un bucle de repintado (paint fallido), quedará visible.

### 5.3. Motivo de teardown

Hoy `cancel()` (`capture.rs:1089-1096`) no registra motivo. En el build de medición, añadir un enum y asignarlo en cada llamada, sin sobrescribir un `Selected` ya completado:

| Motivo | Punto |
|---|---|
| `UserEscape` | `WM_KEYDOWN` con `VK_ESCAPE` (`:1526-1532`) |
| `EmptyDrag` | `WM_LBUTTONUP` con rect vacío (`:1475-1476`) |
| `Selected` | `WM_LBUTTONUP` con rect no vacío (`:1478`) |
| `CaptureChanged` | `WM_CAPTURECHANGED` (`:1496-1500`) |
| `CancelMode` | `WM_CANCELMODE` (`:1504-1509`) |
| `ActivateInactive` | `WM_ACTIVATE(WA_INACTIVE)` (`:1512-1521`) |
| `DisplayChange` | `:1538-1543` |
| `DpiChanged` | `:1545-1549` |
| `Close` | `:1551-1555` |
| `Quit` | `GetMessageW == 0` (`:1781-1791`) |
| `GetMessageError` | `GetMessageW == -1` (`:1775-1779`) |
| `PaintFailed` | `!paint_ok` (`:1402-1404`) |
| `ActivationFailed` | chequeo `:1737-1758` |
| `Panic` | fallback `catch_unwind` (`:1328-1337`) |

Registrar también `t_teardown` y `t_destroy` para saber si el destello dura pocos ms y si el motivo fue una cancelación no intencionada.

### 5.4. Volcado

CSV/JSONL con una fila por marca, una por mensaje muestreado y una de resumen:

```text
run,pid,profile,freq,t0_qpc,monitors,virtual_rect,dpi
mark,id,name,qpc,us_since_t0
msg,qpc,us_since_show,msg,wparam,lparam,class
paint,qpc,us_since_show,index,rc_left,rc_top,rc_right,rc_bottom,full,ok
summary,teardown,activated,fg_eq,focus_eq,first_paint_qpc,total_us,msg_total,paint_count,erase_count,activate_inactive,close,displaychange,dpi
```

No escribir el archivo dentro del wndproc; hacerlo al final del teardown, después de `DestroyWindow` y de recuperar el contexto. Si se quiere `OutputDebugString`, hacerlo también al final, no por mensaje.

## 6. Plan de medición concreto

### 6.1. Matriz

| Variable | Valores | Prioridad | Qué discrimina |
|---|---|---|---|
| Perfil | `dev` vs `--release` | P0 | Coste CPU de darken/mask/paint vs composición |
| Panel | visible/foreground, minimizado, detrás de otra ventana | P0 | Hide real (`SW_HIDE`) vs `Ok(None)`; H2/H4 |
| Foreground al disparar | Capturador vs otra app | P0 | Denegación de `SetForegroundWindow`; H5 |
| Modo | Región vs Ventana | P1 | Overlay opaco con snapshot/darken vs picker layered con color key (`capture_modes.rs:1191-1293`) |
| Monitores | 1; 2 mismo DPI/refresh; 2 DPI mixto; 2 refresh mixto; origen negativo; hueco en L | P1 | `mask_monitor_holes`, tamaño virtual, superficie DWM |
| Refresh | 60, 120, 144, 240 Hz | P1 | ¿El fallo se mide en frames o en ms? |
| Animaciones | on / off | P1 | Transición DWM (H6) vs contenido (H1/H2) |
| HDR | off / on (si existe) | P2 | BitBlt/formato de superficie |
| Escalado | 100 %, 150 %, 200 % | P2 | PMv2 y tamaño de superficie |
| GPU | integrada / dedicada (portátil) | P2 | Composición/driver |
| Sesión | normal / sesión activa (HUD) | P2 | Superficies propias ocultadas (panel, HUD, galería) |

Celdas P0: al menos 20 repeticiones por combinación; P1: 10; P2: 5. Aleatorizar el orden para evitar sesgo térmico. Descartar la primera captura de cada arranque (cold start) y registrar el arranque.

### 6.2. Procedimiento por corrida

1. Escritorio de prueba estático, sin contenido sensible: fondo de alto contraste (cuadrícula/gradiente), un marcador de color único donde se coloca el panel, y un reloj de milisegundos en una esquina (app local, sin red). Desactivar notificaciones, wallpaper animado, Night light, suspensión y protector de pantalla.
2. Fijar la configuración de pantalla antes de grabar. **No** cambiar resolución/refresh/HDR durante la corrida: `WM_DISPLAYCHANGE`/`WM_DPICHANGED` cancelan el overlay y contaminan la medición.
3. Arrancar la grabación; verificar `avg_frame_rate` y que no hay frames perdidos durante 10 s.
4. Calentar con 5 capturas no medidas; luego ejecutar las repeticiones.
5. Disparar siempre igual: tecla Impr Pant física o botón del panel; registrar cuál. No mover el ratón durante los primeros 500 ms. A los ~1 s, cancelar con Escape o seleccionar un rectángulo fijo de 100 x 100; para métricas de apertura, Escape a 1 s.
6. Guardar por corrida: CSV del probe, vídeo, configuración, PID, hora, perfil, estado del panel, foreground, monitores, DPI, refresh, HDR, GPU/driver.
7. Analizar offline; unir CSV y vídeo por `run_id`.

### 6.3. Grabación externa

- **OBS Studio** (WGC/duplicador de monitor) a 120 o 240 fps, CQP 0/lossless o códec intra, sin preview, sin audio, cursor desactivado, notificaciones desactivadas; codificador hardware para no cargar la CPU que se está midiendo. Si se puede, grabar en un segundo equipo con capturadora para no competir por GPU.
- **ffmpeg** alternativo: `ddagrab` (Desktop Duplication) a 240 fps con `-c:v libx264rgb -qp 0 -preset ultrafast` o NVENC; `gdigrab` puede no sostener 240 fps a 4K.
- Para multi-monitor, grabar cada monitor por separado o usar una capturadora; el overlay cubre el rectángulo virtual completo, no solo un monitor. Para el baseline, empezar por un solo monitor.
- Un monitor de 60 Hz no puede mostrar más de 60 frames distintos por segundo; grabar a 120/240 reduce la probabilidad de perder un destello de un refresco, pero para sub-frame real hace falta un monitor de 120/240 Hz o cámara de alta velocidad. Documentar esta limitación.
- Análisis de frames:
  - `frame_panel`: panel visible (marcador/reloj).
  - `frame_bare`: panel oculto, escritorio sin atenuar (dead air).
  - `frame_dim`: overlay atenuado (~45 % de luminancia, `DIM_PERCENT` en `capture.rs:554`).
  - `frame_blank`: overlay visible pero negro/indefinido (H1).
  - `frame_partial`: parte atenuada y parte vacía/desnuda (H3).
  - `frame_ghost`: primer frame atenuado contiene el panel (H4).
  - `frame_flash`: overlay visible y destruido en <100 ms sin selección (H5).
- Extraer frames con `ffmpeg -vsync 0` y analizar por regiones (tiles) para detectar parciales; usar el marcador de color para detectar ghost/panel. No enviar imágenes a servicios.
- Sincronización: el vídeo y QPC no comparten época. Alinear por el último frame con panel y el primero sin panel (aprox. `t_hide_end`), y comparar duraciones/ordinales. Para correlación exacta, opción: un contador de frames visible en una esquina (ventana del arnés) que muestre un ID y registre `(id, qpc)`; la grabación captura el ID y permite mapear frame <-> QPC. Es opcional y añade una ventana; no usarlo en la corrida base si altera el z-order/activación.

### 6.4. Arnés externo sin editar la app (recomendado en paralelo)

Un ejecutable aparte puede observar el ciclo de vida sin tocar `ui.rs`/`platform.rs`:

- `SetWinEventHook(EVENT_MIN, EVENT_MAX, ..., WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)` y filtrar por PID de Capturador y por clase `CapturadorSelectRegion_` (`capture.rs:1039`) / `CapturadorPickWindow_` (`capture_modes.rs:668`).
- Eventos: `EVENT_OBJECT_CREATE`, `EVENT_OBJECT_DESTROY`, `EVENT_OBJECT_SHOW`, `EVENT_OBJECT_HIDE`, `EVENT_OBJECT_LOCATIONCHANGE`, `EVENT_SYSTEM_FOREGROUND`, `EVENT_OBJECT_CLOAKED`/`UNCLOAKED` (si se prueba el candidato con `DWMWA_CLOAK`).
- En el callback: QPC, `hwnd`, clase, `IsWindowVisible`, `GetWindowRect`, `GetForegroundWindow`, `GetFocus` (si aplica). Volcar CSV.
- Esto da `t_hide`/`t_show`/`t_create`/`t_destroy`/foreground sin modificar la app y sirve para validar las marcas internas. La latencia de WinEvents es de milisegundos, no de frame; para frame exacto, usar la grabación.

### 6.5. Análisis y criterio

- Si la grabación muestra `frame_blank` entre panel y dim, y `t_show_end -> t_paint_end` cubre ese hueco, H1 gana peso. Si además el primer `WM_PAINT` entra dentro de `UpdateWindow`, el hueco lógico es show -> update.
- Si hay `frame_bare` (dead air) y el intervalo dominante es `t_snapshot`/`t_darken`/`t_create`, H2 gana peso. Comparar `dev` vs release y panel minimizado vs visible.
- Si hay `frame_partial` y `t_paint_bitblt_end - t_paint_bitblt_begin` es grande o `rcPaint` no cubre el cliente, H3 gana peso.
- Si el primer frame atenuado contiene el panel o el marcador, H4 gana peso; comprobar también si `DwmFlush` duró ~0 ms (no esperó composición) o un periodo.
- Si `activated == false` o `WM_ACTIVATE(WA_INACTIVE)`/`WM_CLOSE` aparece en los primeros 500 ms sin input, H5 gana peso; revisar `fg_eq` y `focus_eq` por separado.
- Si el fallo desaparece con animaciones off o solo con `SetWindowPos` presente, H6 gana peso; no convertirlo en fix sin A/B.
- **Criterio de cierre del plan (no de este informe):** 0 frames no pintados y 0 parciales en toda la matriz; el umbral de dead air se fija después del baseline (propuesta: <=1 periodo de refresco en release, p95, y documentar p50/p95/max). Este informe no cierra F1-01.

## 7. Límites de este informe

- Solo lectura estática: no se ejecutó el binario, no se midió nada y no se compiló. No hay evidencia de reproducción en esta sesión.
- Las marcas QPC miden llamadas del hilo (hide, flush, BitBlt, darken, create, show, update, paint), **no** la presentación de DWM. `UpdateWindow`/`EndPaint` pueden haber pintado en la superficie de redirección y el frame visible puede llegar después.
- `DwmFlush` no garantiza por sí solo que la ocultación de Rune esté compuesta; H4 sigue siendo hipótesis hasta el marcador/ghost test.
- La grabación a 120/240 fps no ve más allá del refresco del monitor; un monitor de 60 Hz puede ocultar un destello de un solo frame si la muestra no coincide. Para sub-frame real hace falta monitor de alto refresco o cámara de alta velocidad.
- Los WinEvents tienen latencia de milisegundos y no son frame-accurate; sirven para ordenar eventos, no para medir el primer paint.
- La instrumentación añade ramas/contadores; QPC es barato (~decenas de ns), pero el contador de mensajes y el volcado pueden perturbar. Medir con y sin probe en una muestra pequeña para estimar el sesgo.
- `dev` puede ser mucho más lento que `release` por `darken_dib_bits`/`mask_monitor_holes`/GDI; no extrapolar tiempos de `dev` a release.
- No se verificó el comportamiento de Rune al ocultar/mostrar sus ventanas (wgpu/DWM) ni la política exacta de `SetForegroundWindow` en la máquina del usuario.
- No se probó HDR, VRR, multi-GPU, suspensión de GPU ni drivers concretos; son variables de la matriz, no conclusiones.
- El escritorio de prueba no debe contener datos sensibles; no se envía nada a servicios. No se cambia configuración de Windows desde pruebas automatizadas.

## 8. Bloqueos y decisiones pendientes para el coordinador

1. **Propiedad de archivos:** `ui.rs` y `platform.rs` son del hub; `capture.rs` está en revisión R-01; `Cargo.toml` es del hub. El build de medición necesita autorización para tocar esos archivos o una rama/copia de medición. Sin eso, solo se puede hacer el arnés externo (WinEvents + grabación), que no cubre marcas internas ni contador de mensajes.
2. **Feature QPC:** añadir `Win32_System_Performance` a `Cargo.toml:23-29` para `QueryPerformanceCounter`/`QueryPerformanceFrequency`, o aceptar `std::time::Instant` como respaldo (QPC por debajo, sin cambio de Cargo). Decidir cuál se usa en el informe de resultados.
3. **Dónde vive el probe:** módulo nuevo `src/timing.rs` (requiere `main.rs`, hub) o submódulo `capture::probe` (requiere `capture.rs`, R-01). Para `ui.rs`, llamar a un wrapper seguro o instrumentar el hide desde el arnés externo; no añadir `unsafe` a `ui.rs`.
4. **Instrumentar o no el picker de ventana:** `capture_modes.rs:1191-1293` tiene su propia secuencia (`DwmFlush` al final, `CreateWindowExW` con `WS_EX_LAYERED`, `ShowWindow`, `SetForegroundWindow`, `SetFocus`, `InvalidateRect`, `UpdateWindow`) y un `fully_painted`. Es el comparador natural Región vs Ventana; decidir si entra en el mismo build.
5. **Alcance de F1-01:** el plan se centra en la apertura; H7 (restauración con `SW_SHOWNA`) es más de cierre. Decidir si se mide en la misma campaña o se separa.
6. **A/B del candidato:** si se quiere probar `DWMWA_CLOAK` (`CreateWindow` cloaked -> show/activate -> primer paint + `DwmFlush` -> uncloak), hacerlo como variante separada y con la misma matriz; no aplicarlo a producción ni marcarlo resuelto sin 0 frames no pintados. Requiere `DwmSetWindowAttribute`/`DWMWA_CLOAK` (feature `Win32_Graphics_Dwm` ya activa).
7. **Sesión interactiva:** hace falta una sesión con display físico, escritorio de prueba, grabador y acceso a la tecla Impr Pant; este subagente no puede ejecutarla (solo lectura, sin `cargo`).
8. **Umbral de dead air:** no fijarlo antes del baseline. Propuesta para discutir: <=1 periodo de refresco en release (p95) y 0 frames `blank`/`partial`; el plan exige 0 frames no pintados para cerrar.
9. **Duda de foco:** el chequeo `GetForegroundWindow()==hwnd || GetFocus()==hwnd` (`capture.rs:1737`) puede dar verdadero con solo foco de hilo aunque el overlay no sea foreground; eso cambiaría el teardown observado. Confirmar con `fg_eq`/`focus_eq` separados y, si se confirma, tratarlo como hallazgo aparte (no como causa de flicker sin medición).

## 9. Referencias

- `docs/swarm-status.md:14` - F1-01 abierto, no marcar resuelto sin reproducción + medición.
- `docs/plan.md:9-21` - hipótesis H1-H7 y plan de medición (marcas, 500 ms, grabación 120/240 fps, discriminadores).
- `src/ui.rs:290-380` - `start_capture`, hide, spawn, `sync_compositor`, `capture`, restauración.
- `src/platform.rs:61-95` - `hide`/`show` (`SW_HIDE`, `SW_SHOWNA`).
- `src/platform.rs:190-200` - `DwmFlush`.
- `src/capture.rs:1574-1605` - `select_region_impl`, snapshot, `run_overlay`.
- `src/capture.rs:917-968` - `capture_virtual_desktop`, BitBlt #1, `GdiFlush`, máscara.
- `src/capture.rs:1607-1762` - DIB atenuada, BitBlt #2, `GdiFlush`, darken, recursos, clase, `CreateWindowExW`, show, `SetWindowPos`, `SetForegroundWindow`, `SetFocus`, activación, invalidación, `UpdateWindow`.
- `src/capture.rs:564-591` - `darken_dib_bits` (bucle escalar).
- `src/capture.rs:408-442` - `mask_monitor_holes` (bucle escalar).
- `src/capture.rs:1042-1051` - `WNDCLASSEXW` sin `hbrBackground`.
- `src/capture.rs:1140-1214` - `paint`, BitBlt de `rcPaint` y de la selección.
- `src/capture.rs:1343-1559` - wndproc: `WM_CREATE`, `WM_PAINT`, `WM_ERASEBKGND`, `WM_ACTIVATE`, `WM_CLOSE`, etc.
- `src/capture.rs:1772-1805` - bucle modal y `WM_HOTKEY` descartado.
- `src/capture.rs:1809-1848` - teardown y restauración.
- `src/capture_modes.rs:140-164` - `Region` delega en `select_region`.
- `src/capture_modes.rs:1191-1293` - picker de ventana (comparador Región vs Ventana).
- `Cargo.toml:23-29` - features de `windows-sys`; falta `Win32_System_Performance`.
- `main.rs:9-12`, `:31-32`, `:36` - `allow(unsafe_code)` de `capture`/`platform`; `ui` sin allow.

**Conclusión:** la secuencia está ordenada y los puntos de instrumentación están localizados, pero **no hay medición ni causa confirmada**. F1-01 sigue abierto.
