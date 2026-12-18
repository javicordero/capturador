# RT-region-09 — Viabilidad de `DWMWA_CLOAK` para el fix del parpadeo (F1-01)

- **Tarea:** RT-region-09 (subagente de R-01; ángulo exclusivo: viabilidad de ocultar la ventana con `DWMWA_CLOAK` hasta que su primer frame esté pintado).
- **Fecha:** 2026-12-07.
- **Modo:** solo lectura estática. No se ejecutó `cargo`, no se lanzó la aplicación y no se modificó ninguna fuente ni configuración del sistema. Este informe es el único artefacto escrito.
- **Fuentes leídas:** `docs/swarm-status.md`, `docs/plan.md` (§ F1-01), `src/capture.rs`, `src/platform.rs`, `src/ui.rs`, `Cargo.toml`, y el checkout de Rune `a32440d`: `platform/win32/cloak.rs`, `window/host/create/first_frame.rs`, `window/state/first_frame.rs`, más su contexto de uso en `window/host/create/mod.rs`, `window/host/render.rs`, `window/win32/cpu_frame.rs`, `window/surface/win.rs` y `vendor/winit/src/platform_impl/windows/window_state.rs`.
- **Nota de deriva:** `src/capture.rs` cambió mientras se redactaba este informe (mtime 2026-12-07 23:47:12, 2 482 líneas; el informe RT-region-03 lo midió con 2 352 líneas). Los números de línea de abajo son los del árbol de trabajo en el momento de la última lectura. La secuencia `ShowWindow → SetWindowPos → SetForegroundWindow → SetFocus → InvalidateRect → UpdateWindow` no cambió; sí cambió su numeración (p. ej. `ShowWindow` en :1745, no en :1711).

## Veredicto

**Viable, alineado con el precedente de Rune, pero no es un fix completo de F1-01 ni se puede declarar resuelto sin la medición.** `DWMWA_CLOAK` ataca directamente la hipótesis H1 (frame vacío antes del primer `WM_PAINT`) y neutraliza el *efecto visible* de H3 (primer `BitBlt` de frame completo no atómico): la ventana no llega a pantalla hasta que el contenido está en su superficie de redirección. No ataca H2 (dead air tras ocultar el panel), H4 (`DwmFlush` no garantiza el snapshot), H6/H7 (z-order/restauración).

Dos condiciones técnicas que no aparecen en el plan y son críticas:

1. **`GdiFlush()` después del primer `WM_PAINT` y antes de descloakar.** El `BitBlt` de `paint()` puede quedar en el batch de GDI después de `EndPaint`/`UpdateWindow`; sin `GdiFlush` es posible descloakar un frame aún vacío y reintroducir H1 de forma intermitente. `capture.rs` ya importa `GdiFlush` (:122) y ya lo usa tras los otros `BitBlt` (:950, :1645), pero **no** tras el pintado.
2. **Decidir si se activa antes o después de descloakar.** Rune nunca activa una ventana cloaked: la muestra sin activar y activa al levantar el cloak (`cloak.rs:1-13`, `:288-303`). `SetForegroundWindow` sobre una ventana cloaked no está documentado; hay que medirlo, no asumirlo.

`DwmFlush` **no es imprescindible** con este diseño: en Rune solo se llama al descloakar cuando se suprimieron transiciones DWM (`cloak.rs:236-259`); la ruta normal no lo hace. Añadirlo antes de descloakar cuesta hasta un refresco (4-17 ms según monitor) y debe tratarse como variante a medir, no como parte del fix por defecto.

`windows-sys = "0.61.2"` **ya tiene** la feature `Win32_Graphics_Dwm` en `Cargo.toml:24`, así que el fix no requiere tocar dependencias.

## 1. Secuencia actual del overlay y por qué puede parpadear

En `run_overlay()` (`src/capture.rs`):

1. `CreateWindowExW` con `WS_POPUP` (sin `WS_VISIBLE`), `WS_EX_TOPMOST | WS_EX_TOOLWINDOW` — :1718-1736.
2. `ShowWindow(hwnd, SW_SHOW)` — :1745. `SW_SHOW` activa además de mostrar (MSDN); no se usa `SW_SHOWNA`.
3. `SetWindowPos(hwnd, HWND_TOPMOST, ..., SWP_NOMOVE | SWP_NOSIZE)` — :1746.
4. `SetForegroundWindow` + `SetFocus` y verificación de activación — :1747-1753; si falla, se destruye la ventana y se devuelve `Err` — :1754-1766.
5. `InvalidateRect(hwnd, NULL, 0)` + `UpdateWindow(hwnd)` — :1773-1774; aquí ocurre el primer `WM_PAINT` — :1384-1399.

La clase no registra `hbrBackground` (`WNDCLASSEXW::default()` — :1043-1051) y `WM_ERASEBKGND` devuelve 1 sin borrar — :1409. Entre `ShowWindow` y el final del primer `WM_PAINT` hay, por tanto, una ventana topmost, visible y activada cuya superficie puede contener el frame blanco/indefinido que DWM compone antes de que GDI pinte. Es exactamente lo que el comentario de Rune describe: «Windows shows a window before anything presents into it, and DWM fills that empty client area white for a frame or more» (`cloak.rs:1-3`).

| Hipótesis F1-01 | ¿La cubre el cloak? | Comentario |
|---|---|---|
| H1 frame vacío antes del primer pintado | **Sí, de raíz** | La ventana está cloaked desde antes de `ShowWindow` hasta después del primer `WM_PAINT`; DWM la compone pero no la muestra (`cloak.rs:5-10`). |
| H2 dead air panel→overlay | **No** | El cloak no acorta la espera; un `DwmFlush` extra podría alargarla. Medir extremo a extremo. |
| H3 BitBlt de frame completo no atómico | **Mitiga el efecto visible** | El pintado sigue tardando, pero ocurre sin estar visible. Requiere `GdiFlush` para que el contenido esté en la superficie antes de descloakar. |
| H4 `DwmFlush` no garantiza ocultación del panel | **No** | Es un problema de `sync_compositor`/`hide()`, anterior a este módulo (`src/platform.rs:80-113`, `:288`). |
| H5 activación denegada → destello | **Parcial** | Variante B (activar cloaked y verificar antes de descloakar) puede dar **cero** destello; la variante A muestra un frame *pintado* antes de destruir. |
| H6/H7 z-order/restauración | **No** | Sin cambios. |
## 2. Cómo lo resuelve Rune (precedente directo)

`platform/win32/cloak.rs` es una máquina de estados explícita (`CloakState::Lifted | Held`, `:25-49`):

- **Hold**: `DWMWA_CLOAK = TRUE` con `DwmSetWindowAttribute`; si el atributo falla, el estado no pasa a `Held` y se activa de inmediato (fallback al comportamiento actual) — `:236-245`, `:264-269`.
- En la creación de ventana: se crea el cloak, se hace `hold(window, now + READY_FALLBACK, focus)` **antes** de `set_visible(true)`, y se muestra sin activar — `window/host/create/mod.rs:136-145`. El `focus` se aplica al levantar el cloak, no al mostrar.
- `READY_FALLBACK = 1 s` (`window/surface/win.rs:18`); cada vuelta del bucle comprueba el plazo y descloaca al vencer (`lift_if_due`, `cloak.rs:214-221`; uso en `window/host/transparency.rs:199`), de modo que un frame que nunca llega no deja la ventana invisible para siempre.
- **Ruta GPU**: la ventana permanece cloaked hasta que el frame presentado coincide con el tamaño actual y la GPU terminó el trabajo; entonces `cloak.lift(...)` (`window/host/render.rs:640-652`, `Cloak::size_matches` en `cloak.rs:183-190`).
- **Ruta CPU**: hold → `set_visible(true)` → copiar el primer frame a la ventana por GDI → `lift` inmediatamente (`window/win32/cpu_frame.rs:545-559`). Es el caso más parecido al overlay: **el frame se copia con la ventana ya visible pero cloaked, y se descloaca después**.
- **Activación**: `set_visible` en winit usa `SW_SHOWNOACTIVATE` la primera vez (`vendor/winit/src/platform_impl/windows/window_state.rs:362-367`), y Rune activa al levantar el cloak (`cloak.rs:288-303`). La razón documentada es que activar al mostrar arranca TSF (~7 500 µs) antes del frame (`cloak.rs:9-13`); en este overlay no hay TSF, pero el orden sigue siendo el más seguro.
- **`DwmFlush`**: solo se llama al descloakar cuando se suprimieron transiciones (`DWMWA_TRANSITIONS_FORCEDISABLED`), para que el frame descloakado se componga antes de rehabilitar animaciones (`cloak.rs:250-259`). En la apertura normal no se usa.
- **`first_frame.rs`** (`window/host/create/first_frame.rs`): implementa el «primer frame, ya, para que la ventana llegue a pantalla con él en vez de vacía» para macOS; en Windows el equivalente lo hace el cloak, no este archivo. **`window/state/first_frame.rs`** es la máquina portátil de *reveal*: un reveal solicitado antes de un frame completo queda detrás de una valla, con plazo de reserva, y se cancela al ocultar (`:1-16`, `:129-144`, `:202-206`). Conceptualmente es el mismo contrato que el cloak: «no mostrar hasta que haya un frame completo, con un plazo máximo». Windows no usa esa máquina para levantar el cloak; usa `size_matches` + espera de GPU/CPU. Para el overlay, la lección aplicable es el **plazo máximo** (aquí `UpdateWindow` es síncrono y el plazo natural es «si no hubo pintado, no descloakar»).
- Rune también consulta `DWMWA_CLOAKED` para detectar cloaks ajenos (shell) en sus overlays (`platform/win32.rs:587-592`); útil para el diagnóstico de la medición, no para el fix.

## 3. Secuencia propuesta (a implementar solo tras la medición)

Situación de partida: ventana creada oculta, sin `WS_VISIBLE`, con `ctx`, DIBs y recursos ya listos. La secuencia sustituye el bloque :1745-1774.

```rust
// Tras CreateWindowExW (hwnd válido, aún sin WS_VISIBLE):
let cloak_ok = set_cloak(hwnd, true);          // DwmSetWindowAttribute(DWMWA_CLOAK, BOOL)
ShowWindow(hwnd, SW_SHOWNA);                   // visible para GDI/DWM, sin activar
SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
InvalidateRect(hwnd, null(), 0);
UpdateWindow(hwnd);                            // primer WM_PAINT completo, aún cloaked
GdiFlush();                                    // imprescindible: el BitBlt del paint sale del batch
// if (*ctx_ptr).done { destruir cloaked; return Err(...) }  // paint falló
// Variante A2 opcional: DwmFlush();
if cloak_ok { set_cloak(hwnd, false); }        // descloak: el próximo compose ya tiene el frame
SetForegroundWindow(hwnd); SetFocus(hwnd);     // activar (ver variante B)
// verificación de activación existente; si falla, teardown como hoy
```

Con:

```rust
unsafe fn set_cloak(hwnd: HWND, on: bool) -> bool {
    let value: i32 = i32::from(on);
    DwmSetWindowAttribute(hwnd, DWMWA_CLOAK as u32, (&raw const value).cast(), 4) >= 0
}
```

Detalles de implementación:

- `DWMWA_CLOAK = 13` (`windows-sys-0.61.2/.../Graphics/Dwm/mod.rs:76`); `cbAttribute` debe ser 4. Comprobar `HRESULT >= 0`, como Rune.
- **Fallback si `set_cloak(true)` falla** (composición apagada, sesión rara, API no disponible): continuar con la secuencia actual sin cloak y registrar el HRESULT; no convertir el fallo del atributo en `Err`. Rune hace exactamente eso (`cloak.rs:236-245`).
- **Orden show/paint**: `ShowWindow` antes de `InvalidateRect`/`UpdateWindow` es obligatorio; `UpdateWindow` no pinta ventanas ocultas. La ventana debe tener `WS_VISIBLE` (`SW_SHOWNA` lo pone) para que GDI pinte y DWM componga.
- **Comprobación de pintado**: contabilizar los `WM_PAINT` reales. Si `UpdateWindow` vuelve sin pintar (región vacía, fallo), no descloakar: intentar una vez `RedrawWindow(hwnd, NULL, NULL, RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN)`, y si sigue sin pintar, destruir cloaked y devolver `Err` (nunca mostrar vacío). Alternativa de rescate si se confirma que `UpdateWindow` no pinta en cloaked: pintar con `GetDC(hwnd)`/`BitBlt` directo, como el `dib.present(hwnd, ...)` de Rune CPU (`cpu_frame.rs:535-558`).
- **Teardown**: si hay que cancelar antes de descloakar (fallo de paint, activación denegada en variante B), destruir la ventana **sin** descloakar; el atributo desaparece con la ventana y no hay destello.
- **Sin `Sleep`**, sin bucles de reintento de activación y sin cambiar la política de foco; se mantiene el contrato actual (si no hay activación, `Err`, Escape disponible).

### Variantes a comparar (A/B)

| Variante | Orden | Ventaja | Coste/riesgo |
|---|---|---|---|
| **A1 (recomendada como candidata)** | cloak → `SW_SHOWNA` → topmost → paint → `GdiFlush` → **descloak** → activar | Refleja la ruta normal de Rune; sin `DwmFlush`; latencia mínima | Si la activación falla, se ve un frame pintado antes del teardown (mejor que el frame vacío actual) |
| **A2 (la del plan)** | igual, pero `DwmFlush` **antes** de descloakar | Garantiza una composición con el frame ya pintado antes de mostrarlo | +hasta 1 refresco; `DwmFlush` global y puede bloquear en RDP/sesión bloqueada |
| **B** | cloak → `SW_SHOW` (activa) o `SW_SHOWNA` + `SetForegroundWindow` → paint → `GdiFlush` → verificar activación → descloak | Cero destello si la activación falla; permite destruir sin mostrar nada | Depende de `SetForegroundWindow`/foreground sobre ventana cloaked (no documentado); posible estado «foreground invisible» y efectos en UIA/z-order |

No adoptar B sin evidencia de que la activación cloaked funciona de forma consistente en la matriz. A1 es la que menos supuestos nuevos introduce.

## 4. Riesgos

| ID | Riesgo | Prob. | Impacto | Mitigación / medición |
|---|---|---|---|---|
| C-01 | `BitBlt` del primer `WM_PAINT` queda en el batch de GDI y se descloaca vacío | Media | Alto (reintroduce H1) | `GdiFlush()` tras `UpdateWindow`; verificar en la medición que el paint terminó antes de `set_cloak(false)` |
| C-02 | `SetForegroundWindow` sobre ventana cloaked se rechaza o se comporta distinto | Media | Medio | A1 (activar tras descloacar); B solo si se mide éxito/fracaso y efecto en foco previo |
| C-03 | `UpdateWindow` no pinta porque la ventana no está «visible» para GDI | Baja | Alto | `SW_SHOWNA` primero; contador de `WM_PAINT`; `RedrawWindow` de rescate; nunca descloacar sin paint |
| C-04 | `DwmFlush` añade latencia o bloquea (RDP, sesión bloqueada, composición idle) | Media (si A2) | Medio | A1 sin flush; si se usa, medir p50/p95/máx y no incluirlo en el fix por defecto |
| C-05 | `DwmSetWindowAttribute(DWMWA_CLOAK)` falla (p. ej. composición no disponible) | Baja | Bajo/medio | Fallback a la secuencia actual; registrar HRESULT; jamás dejar la ventana cloaked sin descloacar si se va a mostrar |
| C-06 | Código de teardown descloaca antes de destruir y provoca destello | Baja | Medio | Destruir cloaked en todas las rutas de error previas al descloak |
| C-07 | `SW_SHOWNA` cambia la probabilidad de activación respecto de `SW_SHOW` | Baja | Medio | Medir `GetForegroundWindow`/`GetFocus`; el hotkey ya concede foreground, pero verificar |
| C-08 | Transición/animación DWM al descloacar (fundido) | Baja | Bajo | Grabar con animaciones on/off; si aparece, evaluar `DWMWA_TRANSITIONS_FORCEDISABLED` (`hold_without_transitions`, `cloak.rs:168-172`, `:271-279`) con `DwmFlush` al descloacar |
| C-09 | Monitor HFR/DPI mixto: `DwmFlush` y composición varían por monitor | Media | Bajo | Matriz de refresco/DPI; medir por celda |
| C-10 | `WM_ACTIVATE(WA_INACTIVE)` se entrega entre show y paint y cancela (H5) | Baja | Medio | Con `SW_SHOWNA` no se activa al mostrar; en B, contabilizar mensajes y motivo de teardown |
| C-11 | Atributo cloaked se queda «pegado» si `DestroyWindow` falla (ver GDI-04 de RT-region-03) | Baja | Medio | Es una ventana condenada; comprobar en la prueba de estrés que no quedan ventanas cloaked huérfanas (`EnumWindows` + `DwmGetWindowAttribute(DWMWA_CLOAKED)`) |
| C-12 | Deriva concurrente de `capture.rs` (ya observada) hace que el parche se aplique sobre líneas distintas | Alta | Medio | Congelar el archivo/coordinar con R-01 antes de editar; el hub es el único integrador |
| C-13 | El fix se confunde con la solución completa de F1-01 | Alta | Alto | No marcar resuelto sin 0 frames no pintados en toda la matriz (ver §5) |

## 5. Qué medir

### 5.1 Instrumentación (build de medición, sin tocar el comportamiento normal)

Usar `QueryPerformanceCounter`/`Instant` (no `Sleep`) en una compilación de medición y volcar a un archivo local temporal (sin telemetría). Eventos mínimos:

| Marca | Punto | Para qué |
|---|---|---|
| `t_hotkey` | entrada de `start_capture` (`src/ui.rs:297`) | latencia percibida extremo a extremo |
| `t_hide_start/t_hide_done` | `platform::hide()` (`src/platform.rs:91-113`) | coste de ocultar panel/HUD/galería + `DwmFlush` |
| `t_sync` | `sync_compositor()` (`src/platform.rs:288`) | otro frame compuesto antes del snapshot |
| `t_snapshot` | `BitBlt` de `capture_virtual_desktop` (`capture.rs:942-958`) | coste del snapshot |
| `t_dim` | copia + `darken_dib_bits` (`:1630-1654`) | coste del frame atenuado |
| `t_create` | `CreateWindowExW` (`:1718`) | coste de crear overlay |
| `t_cloak_on` | `DwmSetWindowAttribute(CLOAK=TRUE)` + HRESULT | confirmar que el cloak existe antes de mostrar |
| `t_show` | `ShowWindow` (`:1745`) | ventana mostrada (aún invisible) |
| `t_topmost` | `SetWindowPos` | z-order |
| `t_update_in/t_update_out` | `UpdateWindow` (`:1774`) | duración del primer paint síncrono |
| `t_first_paint_in/out` | entrada/salida de `WM_PAINT` (`:1384-1399`) | saber si pintó y cuánto tardó el `BitBlt` |
| `t_gdiflush` | `GdiFlush` | forzar el batch |
| `t_dwmflush` | `DwmFlush` (solo A2) | coste y bloqueo |
| `t_uncloak` | `DwmSetWindowAttribute(CLOAK=FALSE)` + HRESULT | momento en que DWM puede mostrar el frame |
| `t_activate` | `SetForegroundWindow`/`SetFocus` + resultado | latencia y éxito |
| `t_loop` | primer `GetMessageW` | fin de la ruta de apertura |

Contadores en los primeros 500 ms: `WM_PAINT`, `WM_ERASEBKGND`, `WM_SHOWWINDOW`, `WM_WINDOWPOSCHANGED`, `WM_ACTIVATE`/`WM_NCACTIVATE` (con `wParam`), `WM_SETFOCUS`/`WM_KILLFOCUS`; motivo de teardown; `paint_full` (¿`ps.rcPaint` cubre el cliente?); si el primer `WM_PAINT` ocurrió antes de `t_uncloak` (debe ser siempre sí). Diagnóstico DWM: leer `DWMWA_CLOAKED` antes y después (`DWM_CLOAKED_APP = 1` mientras esté cloaked; `0` tras descloacar), como hace Rune en `platform/win32.rs:587-592`.

### 5.2 Verdad visual (la única que decide)

- Grabación externa a **120/240 fps** con escritorio de prueba no sensible, en cada celda de la matriz; revisión frame a frame (script, no a ojo) contando:
  - frames sin overlay antes del primer frame con overlay (dead air);
  - frames con overlay **vacío/blanco/negro** o **parcialmente pintado** (objetivo: 0);
  - frames con contenido incorrecto (p. ej. snapshot con panel rezagado, H4).
- Repetir 30 aperturas por celda y reportar el peor caso, no solo la mediana.

### 5.3 Matriz

La del plan (`docs/plan.md:20`): panel minimizado vs visible; `--release` vs `dev`; modo Región (`capture.rs`) vs Ventana (`capture_modes.rs`, código distinto: este fix **no** lo cubre); monitores con hueco/negativo/DPI mixto/refresco distinto; animaciones DWM on/off; 1 vs 2+ monitores. Añadir: variantes A1/A2/B y A1 sin `DwmFlush`; 10/11 si hay acceso; sesión RDP o pantalla bloqueada como caso de fallback (no como criterio de éxito).

### 5.4 Criterios de aceptación (para poder hablar de «arreglado»)

1. **0 frames** con overlay vacío o parcial en la grabación de 240 fps, en toda la matriz y en 30/30 aperturas por celda.
2. `t_hotkey → t_visible` sin regresión superior a ~1 frame + el coste medido de `DwmFlush` (si se adopta); documentar p50/p95.
3. El primer frame visible contiene el frame atenuado completo (comprobar píxeles en las esquinas y en el centro).
4. Comportamiento funcional intacto: selección, `Escape`, cancelación por `WM_ACTIVATE(WA_INACTIVE)`, `WM_CLOSE`, `WM_DISPLAYCHANGE`, restauración de foco y cursor; fallo de activación sigue devolviendo `Err` sin ventana inmatable.
5. Fallback probado con el cloak forzado a fallar (inyección en el build de medición): mismo comportamiento que hoy, sin `Err` nuevo.
6. Estrés de 200 aperturas/cancelaciones: sin ventanas cloaked huérfanas ni handles GDI crecientes.
7. Sin `Sleep` ni cambios de configuración de Windows en las pruebas.

## 6. Límites y lo que este informe no puede decidir

- **No se puede medir en esta sesión** (solo lectura, sin ejecutar binarios): la viabilidad visual queda condicionada a la matriz de §5 en una sesión interactiva.
- El fix cubre **solo** el selector de región de `capture.rs`. Los modos Ventana/Monitor/Escritorio de `capture_modes.rs` tienen sus propias ventanas y pueden parpadear por la misma causa; requerirían un análisis/parche análogo, fuera del alcance de RT-region-09.
- `DWMWA_CLOAK` depende de DWM; Windows 8+ y Windows 10/11 siempre componen, pero el fallback es obligatorio. No se ha probado composición deshabilitada ni RDP.
- El efecto de `SetForegroundWindow` sobre una ventana cloaked **no está documentado**; este informe lo trata como hipótesis a medir (variante B), no como base del fix.
- El cloak no sustituye la medición de H2/H4: si la grabación muestra sobre todo escritorio desnudo entre ocultar el panel y abrir el overlay (sin frames vacíos del overlay), el problema dominante es otro y el cloak no lo resolverá.

## 7. Integración y dependencias

- `capture.rs` es un módulo Windows-only; no hay cambios de API pública. `select_region()` y el contrato de `Region`/cancelación no cambian.
- Añadir imports de `windows_sys::Win32::Graphics::Dwm::{DwmFlush, DwmSetWindowAttribute, DWMWA_CLOAK, DWMWA_CLOAKED}`. La feature `Win32_Graphics_Dwm` ya está en `Cargo.toml:24`; **no** hace falta tocar `Cargo.toml`.
- `capture.rs` figura como «revisión R-01 (solo lectura); fixes pendientes» en `docs/swarm-status.md:23`: la edición debe coordinarla el hub, no este subagente.
- No hay prueba unitaria posible del efecto DWM; las pruebas puras existentes no se ven afectadas. La verificación es la medición manual + la prueba de fallback.
- Sugerencia para el build de medición: `#[cfg(feature = "measure-flicker")]` o una variable de entorno leída una vez, con salida a archivo temporal; nunca en la ruta normal ni en `release` de distribución.

## 8. Bloqueos y decisiones para el coordinador

1. **Bloqueo de medición:** no puedo reproducir ni grabar desde aquí; hace falta una sesión interactiva y autorización para un build de medición.
2. **Deriva de archivo:** `capture.rs` cambió durante la lectura (23:47:12; 2 482 líneas) y ya hay otros informes con numeración distinta. Congelar/coordinar antes de aplicar el parche; el hub debe decidir el punto de inserción final.
3. **Decisión A1 vs A2 vs B:** recomiendo A1 (Rune-like, sin `DwmFlush`) como candidata; A2 solo si la grabación muestra que el primer compose tras descloakar no siempre tiene el frame, y B solo si se demuestra que la activación cloaked es fiable y elimina el destello de fallo.
4. **`DwmFlush`:** no incluirlo por defecto; medir su coste y su utilidad real antes de aceptarlo como parte del fix.
5. **Cierre de F1-01:** el cloak no debe marcarse como solución sin la matriz de §5 completa; el tablero ya exige «evidencia real de reproducción+medición» (`docs/swarm-status.md:14`).

## Referencias

- `src/capture.rs`: :1043-1051 (clase sin `hbrBackground`), :1384-1399 (`WM_PAINT`), :1409 (`WM_ERASEBKGND => 1`), :1718-1736 (`CreateWindowExW`), :1745-1753 (`ShowWindow`/`SetWindowPos`/`SetForegroundWindow`/`SetFocus`), :1754-1766 (teardown por activación fallida), :1773-1774 (`InvalidateRect`/`UpdateWindow`); `GdiFlush` ya importado :122 y usado :950/:1645.
- `src/platform.rs`: :67-78 (`DWMWA_TRANSITIONS_FORCEDISABLED`), :80-113 (`hide()` con `DwmFlush`), :288 (`sync_compositor`).
- `src/ui.rs`: :297-354 (hilo de captura: ocultar → `sync_compositor` → `capture` → restaurar).
- `Cargo.toml`: :23-29 (`windows-sys` ya incluye `Win32_Graphics_Dwm`).
- Rune `crates/rune/src/platform/win32/cloak.rs`: :1-13 (motivo), :25-49 (estados/eventos), :161-172 (`hold`/`hold_without_transitions`), :205-221 (`lift`/plazo), :230-259 (`apply_with`; uncloak + flush condicional), :264-269 (`set_cloaked`), :271-279 (transiciones), :288-303 (activación diferida y reglas de foreground).
- Rune `crates/rune/src/window/host/create/mod.rs`: :136-145 (hold antes de mostrar), :465 (extensión del plazo), :145/:304 (`set_visible`).
- Rune `crates/rune/src/window/host/render.rs`: :640-652 (lift tras frame GPU y tamaño).
- Rune `crates/rune/src/window/win32/cpu_frame.rs`: :143-147, :243-245, :545-559 (hold → mostrar → copiar frame → lift).
- Rune `crates/rune/src/window/surface/win.rs`: :18 (`READY_FALLBACK = 1 s`), :296-299 (hold al re-mostrar).
- Rune `crates/rune/src/window/host/create/first_frame.rs`: :1-10 y bloque de primer frame (equivalente macOS; en Windows lo cubre el cloak).
- Rune `crates/rune/src/window/state/first_frame.rs`: :1-16, :129-144, :202-206 (valla de reveal con plazo; concepto aplicable).
- Rune `vendor/winit/src/platform_impl/windows/window_state.rs`: :362-367 (`SW_SHOWNOACTIVATE` en el primer show).
- `windows-sys-0.61.2/src/Windows/Win32/Graphics/Dwm/mod.rs`: :76-77 (`DWMWA_CLOAK`/`DWMWA_CLOAKED`), :94 (`DWMWA_TRANSITIONS_FORCEDISABLED`), :10/:30 (`DwmFlush`/`DwmSetWindowAttribute`), :1-3 (`DWM_CLOAKED_APP/SHELL/INHERITED`).



