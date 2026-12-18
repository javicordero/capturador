# X-01 — Diagnóstico instrumentado del clic en la X del panel

Estado: **entregado**. Solo se ha creado `src/panel_click_diag.rs` (no registrado) y este
informe. No se ha editado `ui.rs`, `main.rs`, `view.rs`, `panel_view.rs`, `panel_frame.rs`,
`platform.rs`, `settings.rs`, `Cargo.toml` ni `panel_state.rs`.

Resumen en 10 líneas:

1. La X del panel **no está tapada por la zona de arrastre**: medido en headless, X =
   [600, 29, 630, 59] y `window_drag()` = [56, 35.875, 127.4, 52.125] puntos; 472.6 pt de
   separación. La hipótesis del drag handler queda refutada a nivel de layout.
2. El cableado vista→estado es el correcto: la X llama `hide_panel()` → `HideRequested(
   CloseButton)` → `Effect::Hide` → `AppHandle::hide()` (asíncrono, `WakeEvent`).
3. Con `panel_state` ya integrado, **la app solo puede volver a mostrar el panel** desde la
   bandeja (`ShowRequested(Tray)`), desde `CaptureFinished` si la máquina lo cree visible, o
   desde `CaptureVisibility::restore_if` (ya condicionado a `is_visible()`). No hay otro
   `open()` en `ui.rs`.
4. `WS_EX_NOACTIVATE` no impide por sí solo recibir `WM_LBUTTONDOWN` y no se usa
   `WS_EX_TRANSPARENT`; pero el `panel_activation` recién integrado lo modifica en el primer
   clic (H5, §7.5), lo que sí puede comerse el clic. El log guarda el `exstyle` real.
5. El verdadero punto ciego es **nativo**: si el clic llega, si Rune lo enruta a la X y si
   algo re-muestra la ventana. Eso no se puede deducir leyendo: se mide.
6. `src/panel_click_diag.rs` (904 líneas, opt-in, sin hilos ni timers) registra
   `WM_NCHITTEST`/`WM_LBUTTONDOWN`/`UP`/`WM_NCLBUTTONDOWN`, `WM_MOUSEACTIVATE`,
   `WM_SHOWWINDOW`, `WM_WINDOWPOSCHANGED`, foco y `WM_DPICHANGED` con coordenadas físicas,
   DPI, puntos, rectángulos de X y arrastre y motivos de show/hide.
7. Sin `CAPTURADOR_CLICK_DIAG` es no-op (una carga atómica por llamada); no toca el registro,
   ni preferencias, ni entrada del usuario.
8. Verificado compilando el módulo **registrado en una copia temporal** del proyecto:
   `cargo check --locked --offline --all-targets` OK y 4/4 pruebas propias; `rustfmt --check`
   OK. El hub solo debe añadir `#[cfg(windows)] mod panel_click_diag;`.
9. Trampa detectada para informes futuros: `CAPTURADOR_SHOT=panel` y `--snap` también corren
   `ui::spec()`, donde `State.handle` es `None`; ahí la X **no puede** ocultar nada aunque la
   lógica sea correcta. No sirve para reproducir este defecto.
10. Quedan 4 hipótesis priorizadas (H5 nace del `panel_activation` concurrente) con
    predicción medible y parche concreto para X-02/hub en §7; la prueba manual está en §9.

---

## 1. Alcance y método

- Lectura del código actual (2026-12-08 ~22:25; los archivos están cambiando en caliente, por
  eso cada cita lleva ancla de código además del número de línea).
- Lectura del código de Rune en
  `C:\Users\Usuario\.cargo\git\checkouts\rune-c9b805e9ed8a3730\a32440d` (rev `a32440d`,
  la de `Cargo.toml`): `window/host/lifecycle*`, `window/handle.rs`, `app/requests.rs`,
  `runtime/input/titlebar.rs`, `platform/win32/frame.rs`, `platform/win32/press_point.rs`,
  `vendor/winit/src/platform_impl/windows/{event_loop,window_state}.rs`.
- Medición real de geometría con el runtime headless de Rune (`Runtime::elements()`), sin GUI
  ni inyección de entrada, ejecutada en una copia del proyecto en
  `%LOCALAPPDATA%\Temp\opencode\x01-check` con el módulo registrado.
- **No** se ha ejecutado la aplicación ni se ha automatizado entrada de usuario.

## 2. Traza real del clic (archivo:línea + ancla)

1. **Botón X** — `src/panel_view.rs:600-608` (ancla `&icons::CLOSE` / `|s, _| s.hide_panel()`):
   es el último `icon_button` de `panel-header` (`panel_view.rs:548`, `.window_drag()` solo en
   el texto del título, `panel_view.rs:564`). `icon_button` registra `on_press_tx`, que en Rune
   dispara **al soltar dentro** del elemento (`runtime/input/pointer/press.rs`,
   `press_on_down` es falso por defecto), no al presionar.
2. **Estado** — `src/ui.rs:1243` `hide_panel()` → `hide_panel_because(CloseButton)` (:1249) →
   `apply_panel(HideRequested)` (:1234) → `panel_state::apply` (`src/panel_state.rs:250`,
   `HideRequested` en :278) → `Effect::Hide` → `run_panel_effect` (:1180) → **`handle.hide()`**
   (:1201).
3. **Rune** — `AppHandle::hide()` = `SharedCore::hide()`, que solo escribe
   `WindowRequests.window = Some(Hide)` y despierta el bucle (`app/requests.rs:176-190`). Es
   **asíncrono y "last wins"**: una petición `Show/Open` posterior en el mismo turno sustituye
   a la ocultación. El host la aplica en `window/host/lifecycle.rs:135` →
   `Host::hide` → `hide_window` (`window/host/lifecycle/close.rs:277`) → `stop_showing` +
   `wind_down` → `w.hide()` (winit `set_visible(false)` → `ShowWindow(SW_HIDE)`).
4. **Win32** — la ventana del panel (`WindowSpec::from_app("panel", …)`, `ui.rs:2530-2555`) es `borderless + transparent +
   always_on_top + resizable(false)`, `no_activate(true)` (⇒ `WS_EX_NOACTIVATE`),
   `tool_window(true)`, `skip_taskbar(true)`, `exclude_from_capture(true)`.

Consecuencia: `WS_EX_NOACTIVATE` evita activar la ventana al clicarla, pero Windows **sí**
entrega `WM_MOUSEMOVE`/`WM_LBUTTONDOWN`/`WM_LBUTTONUP` (DevWindowProc devuelve
`MA_NOACTIVATE`, no `...ANDEAT`). No hay `WS_EX_TRANSPARENT` salvo que alguien llame
`set_cursor_hittest(false)`; el panel no lo hace. El módulo anota el `exstyle` real para
confirmarlo.

## 3. Evidencia estática: TODOS los puntos que muestran/ocultan el panel

`Select-String` sobre `src/ui.rs` con `apply_panel|place_panel|handle\.(open|show|hide)`:

| Línea (hoy) | Ancla | Efecto |
|---|---|---|
| :1192 | `handle.open();` dentro de `run_panel_effect(Effect::Show)` | **único** `open()` del panel |
| :1201 | `handle.hide();` (`Effect::Hide`) | único `hide()` normal |
| :1207-1210 | `handle.hide(); handle.quit();` (`Effect::Exit`) | salir |
| :1260 | `fn place_panel` (`handle.place(Edge{Bottom, End})`) | mover, no muestra |
| :1487-1493 | `show_panel()` → `ShowRequested(Tray)` | bandeja |
| :1572 | `CaptureStarted` | no cambia visibilidad |
| :1613 / :1666 | `restore_if(|w| match w.key() { "panel" => machine.is_visible(), ... })` | restauración **nativa** (`ShowWindow(SW_SHOWNA)`, `platform.rs:145-157`, `:450-470`) ya condicionada a la intención |
| :1638 | `CaptureFinished` | `Effect::Show` **solo si la máquina cree el panel visible** (`panel_state.rs:313-331`) |
| :2291 | Escape → `hide_panel_because(Escape)` | oculta |
| :2321 | `auto_hide_on_blur` → `FocusLost` | oculta (nunca muestra) |
| :2449-2451 | bandeja `OpenPanel` → `show_panel()` | muestra |
| :2548 | `on_created` → `s.place_panel()` | una sola vez, al crear |

`Effect::Show` solo lo producen `ShowRequested(usuario)`, `TrayClicked`, `Toggled` y
`CaptureFinished` con `visible == true` (`panel_state.rs:250-380`). Tras la X, `visible` es
`false`, `hidden_by_user == true`, y `CaptureFinished`/`RevealAfterHide` no muestran. **No hay
bucle de sincronización que re-derive la visibilidad del panel**: `sync_hud`, `sync_gallery`,
`sync_thumbs`, `sync_settings_status` y `retry_shortcuts` no tocan la ventana del panel (solo
`gallery`/`hud`/`tray`/`settings`). Confirmado también `view.rs:43` (`pub fn view`, el panel
antiguo con su botón «ocultar») es **código muerto**: solo se usa `view::hud` (`ui.rs:2301`
usa `crate::panel_view::view`).

Conclusión estática: si el panel reaparece tras la X, **no es la lógica de la app con el
`panel_state` actual** (salvo la carrera de §7-H2, que exige una captura en curso), sino el
nivel nativo (Rune/winit/Win32) o que el clic nunca llegue al handler.

## 4. Evidencia medida: geometría real (headless, sin GUI)

Con `Runtime::elements()` sobre `crate::panel_view::view` y `State::default()`, ventana
660×260, `scale = 1.0` (puntos lógicos):

| Elemento | `rect` `[x, y, w, h]` | `target` |
|---|---|---|
| X (`panel-cap-close`) | `[600, 29, 30, 30]` | `[600, 29, 30, 30]` |
| Zona de arrastre (texto «Capturador») | `[56, 35.875, 71.40625, 16.25]` | idéntico |
| Cabecera (`panel-header`) | `[30, 30, 600, 28]` | — |

- Centro de la X: **(615, 44)**. Borde derecho de la zona de arrastre: **127.4**.
  Separación horizontal: **472.6 pt ≈ 472.6 px a 96 ppp** (591 px a 120 ppp, 709 px a 144 ppp).
- Pila de elementos en el centro de la X (`elements_at(615,44)`): icono 16×16 sin clave
  `[607,36,16,16]` → `panel-cap-close` `[600,29,30,30]` → `panel-header` → tarjeta sin clave →
  `panel-root`. No hay ningún elemento ajeno encima de la X.
- `Runtime::try_click("panel-cap-close")` devuelve `Ok(())`: el elemento es clicable
  (no recortado, tamaño finito).

Estos números son la base de `predicted_x_rect`/`predicted_drag_rect` del módulo y están
fijados por dos pruebas (`predicted_x_rect_matches_the_rendered_panel`,
`predicted_drag_rect_matches_the_rendered_title`). La anchura del título depende de la fuente:
la prueba solo la acota (40–120 pt) y compara x0/y0/y1 exactos.

## 5. Respuestas a las preguntas del encargo

1. **¿Llega el clic?** No se puede afirmar sin ejecutar. La traza es correcta y Rune usa el
   punto del mensaje (`platform/win32/press_point.rs` → `window/host/events/window/pointer.rs`
   `button_at`), no el último `WM_MOUSEMOVE`. El módulo lo demuestra con `CLICK(subclass) kind=
   down/up` y, si Windows convierte el clic en arrastre, con `NCCLICK`/`MOVELOOP`.
2. **¿Se lo come `window_drag()`?** **Refutado a nivel de layout** (§4): la región de arrastre
   es solo el texto del título y está a 472 pt de la X. El log lo confirma en ejecución con
   `predicted=HTCLIENT` y la presencia de `WM_LBUTTONDOWN`; si en su lugar aparecen
   `WM_NCLBUTTONDOWN hit=2 (HTCAPTION)` y `MOVELOOP enter`, la hipótesis revive y entonces
   habría que mirar la inflación de la *hit tree* (no visible en `ElementInfo`).
3. **¿Lógicas vs físicas (DPI)?** Rune convierte con `input_scale = window_scale × zoom`
   (`runtime/input/pointer/map.rs`), y su subclase de arrastre con `GetDpiForWindow`
   (`platform/win32/frame.rs:643-648`). Si ambos factores discrepan, el punto del clic cae
   desplazado (predicción cuantificada en §7-H1). El módulo anota `dpi`, `scale`, `phys` y
   `pt` de cada evento y de cada `WM_DPICHANGED`.
4. **¿`WS_EX_NOACTIVATE`/`TRANSPARENT`?** `NOACTIVATE` no bloquea el clic; `TRANSPARENT` no se
   usa (el `exstyle` se registra al arrancar y en cada `VIS`). `WM_MOUSEACTIVATE` se anota con
   `MA_*`. `exclude_from_capture` (`SetWindowDisplayAffinity`) no afecta a la entrada.
5. **¿Algo vuelve a mostrar la ventana?** Estáticamente no, con el `panel_state` integrado
   (§3). El módulo detecta cualquier re-show nativo con `SHOWWINDOW shown=1` y
   `WINDOWPOS show_flag=1` después de una marca `VIS want=hide`.

## 6. El módulo `src/panel_click_diag.rs`

### 6.1 Activación

| Variable | Valor | Efecto |
|---|---|---|
| `CAPTURADOR_CLICK_DIAG` | ausente / `0` / `off` / `false` / `no` | no-op total |
| | `1` / `compact` / `basic` | compacto: clics, transición de región (X/arrastre/cliente/fuera), visibilidad, foco |
| | `2` / `all` | además **todos** los `WM_NCHITTEST`, sin deduplicar |
| `CAPTURADOR_CLICK_DIAG_FILE` | ruta | salida; por defecto `%TEMP%\capturador-click-diag-<pid>.log` (append) |

Sin la variable, `start()` sale antes de tocar el `HWND`; el resto de funciones comprueban un
`AtomicBool` (una carga) y vuelven. No crea hilos ni timers; cada línea se descarga al momento.

### 6.2 API pública (para `ui.rs`)

```rust
pub fn start(window: &rune::WindowHandle);      // on_created del panel
pub fn refresh(window: &rune::WindowHandle);    // tras el primer frame: ver respuesta final de Rune
pub fn log_hit_test(physical: (i32, i32), answer: i64);
pub fn log_click(kind: &str, physical: (i32, i32));
pub fn log_visibility(visible: bool, reason: &str);
pub fn note(reason: &str);
pub fn set_targets(x_rect: [f32; 4], drag_rect: [f32; 4]);
pub fn predicted_targets(width_pt: f32) -> ([f32; 4], [f32; 4]);
pub fn is_active() -> bool;
pub fn log_file() -> Option<PathBuf>;
pub fn flush();
```

### 6.3 Qué registra la subclase (hilo de UI, siempre reenvía el mensaje intacto)

`WM_NCHITTEST` (pantalla→cliente→puntos, `chain`, `predicted`, región), `WM_LBUTTONDOWN/UP/
DBLCLK`, `WM_NCLBUTTONDOWN/UP` (código HT), `WM_MOUSEACTIVATE` (resultado `MA_*`),
`WM_SHOWWINDOW`, `WM_WINDOWPOSCHANGED` (solo si lleva `SWP_SHOWWINDOW`/`SWP_HIDEWINDOW`),
`WM_ENTERSIZEMOVE`/`EXITSIZEMOVE`, `WM_ACTIVATE`/`WM_SETFOCUS`/`WM_KILLFOCUS`,
`WM_DPICHANGED`, y `WM_NCDESTROY` (retira la subclase).

### 6.4 Cableado mínimo que debe hacer el hub

```rust
// main.rs, junto a panel_frame
#[cfg(windows)]
mod panel_click_diag;

// ui.rs, hide_panel_because / run_panel_effect (una sola puerta)
run_panel_effect: crate::panel_click_diag::log_visibility(true | false, "effect");
// y si `self.handle.is_none()` → crate::panel_click_diag::note("effect sin AppHandle");

// ui.rs, on_created del panel
crate::panel_click_diag::start(&window);

// ui.rs, State::show_panel / hide_panel: una marca con motivo
crate::panel_click_diag::log_visibility(false, "X/Escape/auto-hide");
crate::panel_click_diag::log_visibility(true, "tray");
```

### 6.5 Verificación realizada

En la copia temporal (no toca `src/main.rs` del repo):

- `cargo check --locked --offline --all-targets` → OK (sin errores; solo warnings previos).
- `cargo test --locked --offline panel_click_diag` → **4/4 OK** (geometría de X, geometría de
  arrastre, disjunción y dentro de ventana, parseo del flag).
- `rustfmt --edition 2024 --check` → OK.

En el repo el módulo **no está registrado**, así que `cargo check` no lo compila hasta que el
hub añada la línea de `main.rs`; el archivo ya lleva `#![allow(unsafe_code)]` (el crate usa
`#![deny(unsafe_code)]`) y `#![allow(dead_code)]` mientras la API no esté completa.

### 6.6 Límite conocido

Rune instala su subclase `DragRegions` en el primer frame, **después** de `on_created`; las
subclases se llaman de la última a la primera. Si la nuestra entra antes, `chain` es la
respuesta de winit (`HTCLIENT`) y no la final de Rune (`HTCAPTION`). `refresh(window)` tras el
primer frame lo corrige. La evidencia decisiva no depende de eso: un clic comido por el
arrastre produce `WM_NCLBUTTONDOWN` + `WM_ENTERSIZEMOVE` y **ningún** `WM_LBUTTONDOWN`.

## 7. Hipótesis priorizadas (predicción medible + parche para X-02/hub)

### H1 (alta) — El clic no llega al handler: la ventana nunca oculta porque `handle` es `None` (modo `CAPTURADOR_SHOT`/`--snap`) o porque el evento se pierde

`main.rs` ejecuta `ui::spec()` en `CAPTURADOR_SHOT=panel` y en `--snap/--tree`; en ese camino
el estado es `panel_state()` (`State::default()`), con `handle == None`, así que
`run_panel_effect(Hide)` no llama a nadie y **la X no puede ocultar**. Si algún informe previo
se validó así, el defecto es del método, no del producto.

Predicción medible con el módulo: dos líneas `VIS want=hide reason="hide_panel"` con
`visible=1` y **ninguna** `SHOWWINDOW shown=0` / `WINDOWPOS hide_flag=1` después; además
`note("effect sin AppHandle")` si se cablea. En la app real, en cambio, aparece
`SHOWWINDOW shown=0` en < 1 ms.

Parche (hub/X-02, no aplicado aquí):
- `ui.rs` `run_panel_effect` (:1180-1226): al entrar en `Hide`, `crate::panel_click_diag::
  log_visibility(false, "effect:hide")`; si `self.handle.is_none()`, `note("effect sin
  AppHandle")` y `return` visible en el log. En `Show`, ídem con `"effect:show"`.
- `ui.rs` `hide_panel_because` (:1249): `log_visibility(false, reason.label())` antes y
  después de `apply_panel`.

### H2 (alta) — La X oculta y algo re-muestra la ventana en el mismo turno (revelado nativo)

Con `panel_state` integrado, la app no tiene ruta que reabra (excepto bandeja). Los candidatos
nativos que quedan: una petición `Show/Open` ya encolada antes del `Hide` (**el slot
`WindowRequests.window` es "last wins"**, `app/requests.rs:176-190`), o un
`ShowWindow(SW_SHOWNA)` de `CaptureVisibility::restore_if` ejecutado **después** del `Hide`
(carrera con `handle.update` del hilo de captura, `ui.rs:1613-1615` / `:1666-1668`,
`platform.rs:450-470`), o un `reveal` de Rune.

Predicción medible: tras `VIS want=hide ... visible=1` aparece, en el mismo turno (< 16 ms),
`SHOWWINDOW shown=1` y/o `WINDOWPOS show_flag=1 ... visible=1`, y `ignored_reveals` de
`panel_state` **no** sube (el show vino de fuera de la máquina). Si sube, el culpable es un
`ShowRequested/RevealAfterHide` de la app y el motivo queda en `debug_reason()`.

Parche (X-02 en `panel_state.rs`, hub en `ui.rs`):
- `panel_state.rs:278-289` (`HideRequested`): sin cambios; la política ya es la correcta.
- `ui.rs:1201`: usar `handle.hide_now()` (Rune: oculta y espera a que DWM componga, con
  transiciones desactivadas) en lugar de `hide()`, y justo después
  `crate::panel_click_diag::log_visibility(false, "hide_now returned")`; si
  `handle.is_visible()` sigue siendo `true`, `note("still visible after hide_now")`.
- `ui.rs:1613-1615` y `:1666-1668`: además de `s.panel_visibility.is_visible()`, exigir
  `!s.panel_visibility.was_hidden_by_user()` para el panel (defensa en profundidad: aunque la
  máquina se desincronice, una X explícita nunca se deshace).
- `ui.rs:1180-1193` (`Effect::Show`): no llamar `open()` si `handle.is_visible()` (un `Show`
  idempotente no debe reabrir una ventana que el usuario acaba de ocultar).

### H3 (media) — El clic llega, pero el `on_press` no dispara porque el puntero se mueve o la ventana se mueve entre `down` y `up`

Rune activa `on_press` al **soltar dentro** (`press_on_down == false`). Si entre el
`WM_LBUTTONDOWN` y el `WM_LBUTTONUP` la ventana se desplaza (p. ej. un `place`/`resize`
pendiente aplicado justo entonces) o el puntero sale del botón, no hay acción. La X está a
30 px del borde derecho: un desplazamiento de la ventana durante el clic basta.

Predicción medible: `CLICK(subclass) kind=down ... region=X` seguido de **ningún** `kind=up`
(o un `kind=up` con `region=client/fuera`) y, entre ambos, un `WINDOWPOS` con posición
distinta o un `MOVELOOP enter`.

Parche (hub, `panel_view.rs:600-608`): la X debe actuar en el `down`, no en el `up`. Opciones:
`El::press_on_down(true)` en `icon_button` **solo** para la X, o un `on_press` que además
registre el `down`. Alternativa en `ui.rs`: `log_click("handler:hide_panel", ...)` dentro de
`hide_panel_because` para separar "llegó el clic" de "llegó la acción".

### H4 (baja, casi refutada) — `WS_EX_NOACTIVATE`/`TRANSPARENT` impiden el clic

Predicción si fuera cierta: `ACTIVATE result=3 (MA_NOACTIVATE)` (o `4`), `exstyle` con
`TRANSPARENT`, y **ningún** `CLICK(subclass)` en toda la sesión, ni siquiera en botones que el
usuario da por buenos. Parche: quitar `no_activate` es un cambio de producto (robaría foco);
no se propone.


### 7.5 Cambio concurrente detectado durante la tarea: `panel_activation`

A las 22:17 apareció `src/panel_activation.rs` y `ui.rs` ya lo aplica (:1154-1175):
`ActivationEvent::Clicked` en **cualquier** `on_any_press` del panel arma el teclado
(`ActivationEffect::ArmKeyboard`: limpia `WS_EX_NOACTIVATE`, `SetForegroundWindow` +
`SetFocus`), y `FocusLost`/`Hidden` lo desarman. Es un cambio de otro worker y no lo he
tocado.

Interacción relevante para la X (nueva hipótesis, H5, prioridad alta mientras no se mida):
el **primer** clic en el panel ahora cambia el estilo extendido y toma el foco *durante
`WM_LBUTTONDOWN`*. Si ese cambio de activación consume el clic (o provoca un
`WM_KILLFOCUS`/`WM_ACTIVATE` que mueve el foco antes del `WM_LBUTTONUP`), la X no recibiría
su `on_press` (que se dispara al soltar). Predicción medible: en el log aparece
`ACTIVATE`/`FOCUS` con `exstyle` cambiado entre `CLICK kind=down` y `kind=up`, y falta el
`kind=up` o llega con `region` distinta; el `exstyle` de las líneas `VIS` ya no contiene
`NOACTIVATE`. El propio `panel_activation` documenta que Rune **re-aplica**
`WS_EX_NOACTIVATE` tras operaciones de estilo, así que el log debe mirar el `exstyle` real y
no el estado de la política.

Recomendación al hub: medir con el módulo **antes** de tocar más la política; si el clic se
pierde, la solución es armar el teclado en `WM_MOUSEACTIVATE`/al mostrar (no en cada
`on_any_press`), o mantener `NOACTIVATE` y no depender del teclado para la X.

## 8. Correspondencia log → veredicto

| Secuencia en el log | Veredicto |
|---|---|
| `HIT ... pt≈(615,44) region=X chain=HTCLIENT` → `CLICK(subclass) kind=down region=X` → `kind=up region=X` → `VIS want=hide` → `SHOWWINDOW shown=0` | Todo correcto: el defecto (si lo hay) es de percepción/DWM, no de entrada |
| `HIT ... region=client` con el usuario sobre la X | H1/DPI: el punto se mapea mal |
| `NCCLICK kind=down hit=2 (HTCAPTION)` + `MOVELOOP enter`, sin `WM_LBUTTONDOWN` | La zona de arrastre (o un HTCAPTION de DefWindowProc) se comió el clic |
| `CLICK kind=down` sin `kind=up` | H3: release perdido / ventana movida |
| `VIS want=hide` + `SHOWWINDOW shown=0` + después `SHOWWINDOW shown=1` sin `VIS want=show` | H2: re-show nativo |
| `VIS want=hide` y nunca `SHOWWINDOW shown=0` | H1: no se pidió ocultar (handle `None`) o la petición se perdió |
| `ACTIVATE result=3` y ningún `CLICK` | H4 |

## 9. Procedimiento manual exacto (no ejecutado aquí)

```powershell
cd C:\Users\Usuario\Desktop\capturador
cargo build --release --locked
$env:CAPTURADOR_CLICK_DIAG = "1"
$env:CAPTURADOR_CLICK_DIAG_FILE = "$env:TEMP\click-diag.log"
Remove-Item $env:CAPTURADOR_CLICK_DIAG_FILE -ErrorAction SilentlyContinue
.\target\release\capturador.exe
# 1) Mover el ratón sobre la X (sin clic): debe aparecer una línea HIT con region=X.
# 2) Clic en la X una sola vez. ¿Se oculta el panel? (anotar).
# 3) Si reaparece, anotar cuánto tarda (aproximado).
# 4) Abrir el panel desde la bandeja y repetir con CAPTURADOR_CLICK_DIAG=2.
# 5) Bandeja > Salir (para cerrar sin dejar el proceso).
Get-Content $env:TEMP\click-diag.log -Tail 80
```

Para ver la respuesta final de `WM_NCHITTEST` de Rune (y no solo la de winit), añadir
`crate::panel_click_diag::refresh(&window)` en el primer `hide_panel`/`show_panel` y repetir.

**No** usar `CAPTURADOR_SHOT=panel`, `--snap` ni `--tree` para reproducir: ahí `State.handle`
es `None` (ver H1) y la X no puede ocultar nada.

## 10. Limitaciones y pruebas no realizadas

- No se ha ejecutado la app: no hay grabación real de `WM_*` ni confirmación de que el clic
  llegue en el equipo del usuario. Todo lo nativo queda instrumentado, no medido.
- La predicción de la zona de arrastre depende de la fuente; la prueba solo fija x0/y0/y1 y
  acota la anchura. Con otra fuente, `predicted` puede diferir unos puntos (sin afectar a la
  conclusión: el hueco hasta la X es de ~470 pt).
- No se ha podido observar en headless si el `on_press` de la X dispara (el campo
  `State::panel_visibility` es privado de `ui` y `hide_panel` no deja rastro observable sin
  AppHandle). `try_click("panel-cap-close")` devuelve `Ok(())`, lo que prueba que el elemento
  es objetivo válido, no que el handler se ejecute.
- La inflación de la *hit tree* de Rune no es visible desde `ElementInfo`; por eso el log
  registra la respuesta real de `WM_NCHITTEST` y los `WM_NCLBUTTONDOWN`.
- Las líneas citadas se re-anclaron el 2026-12-08 ~22:30; `ui.rs`/`platform.rs` están siendo
  editados por otros workers (durante esta tarea apareció `panel_activation.rs`, ver §7.5),
  así que prevalece el ancla de código sobre el número.