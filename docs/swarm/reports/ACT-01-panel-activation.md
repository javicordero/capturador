# ACT-01 — Activación de teclado del panel (`WS_EX_NOACTIVATE`)

- **Worker:** ACT-01
- **Archivos escritos:** `src/panel_activation.rs` (nuevo, 17 pruebas) y `src/platform.rs` (sección nueva + un import).
- **Archivos NO tocados:** `main.rs`, `ui.rs`, `view.rs`, `panel_view.rs`, `settings.rs`, `preferences.rs`, `Cargo.toml`, cualquier otro `.rs`.
- **Estado:** política y capa Win32 completas y verificadas de forma aislada; la integración en `ui.rs`/`panel_view.rs`/`main.rs` queda para el hub (contrato exacto en §6). La comprobación real de Ctrl+S es manual (§7): este entorno no puede inyectar ni observar entrada de usuario.

## Resumen (10 líneas)

1. `no_activate(true)` pone `WS_EX_NOACTIVATE` al crear la ventana y hace que Rune omita todo `focus`/`activate` en cada reveal; por eso el panel nunca recibe teclado y el `Ctrl+S` de `ui.rs` no se ejecuta.
2. `WindowHandle::focus()` sí enfoca una ventana ya visible (`WakeEvent::Focus` → `Host::focus`), pero pasa por winit, que inyecta un Alt sintético con `SendInput`; no se usa.
3. `SetWindowLongPtrW(GWL_EXSTYLE)` sobrevive a `hide()`/`open()` de la misma ventana nativa: winit no reescribe estilos cuando solo cambia `VISIBLE`.
4. Sí se pierde tras operaciones que cambian estilos (maximizar, always-on-top, fullscreen, recreación), porque Rune reaplica los bits de la opción; la política re-arma en cada clic.
5. Se añadió `panel_activation.rs` puro (sin Win32, hilos ni timers): `NoActivate` ↔ `KeyboardArmed` con clic → armar; mostrar/ocultar/X/Escape/perder foco → `NoActivate`.
6. Se añadió a `platform.rs`: `set_panel_no_activate`, `activate_for_keyboard` y `panel_activation_snapshot`, con `unsafe` confinado, comentarios SAFETY y errores `Err(String)` sin pánicos.
7. La activación exige ventana **visible y no minimizada**; no exige ser foreground de antemano (el clic da el permiso de `SetForegroundWindow`), pero se verifica el resultado.
8. No se registra ningún atajo global de Ctrl+S: sigue siendo el `on_key` local de la ventana.
9. Verificado: `cargo check --locked` OK; 17/17 pruebas de política con `rustc --test` sobre copia; el módulo aún no está registrado, así que `cargo test --locked panel_activation` filtra 0 de 526.
10. No hace falta cambiar Rune ni quitar `no_activate(true)`; si Windows rechazara la activación, §8 deja una alternativa concreta y quirúrgica.

## 1. Qué hace exactamente Rune (evidencia)

Rutas relativas a `C:\Users\Usuario\.cargo\git\checkouts\rune-c9b805e9ed8a3730\a32440d\`.

### 1.1 `.no_activate(true)`

| Qué | Evidencia |
|---|---|
| Documentación: pone `WS_EX_NOACTIVATE` y **omite la activación en cada reveal** (create, show, open); se reaplica tras operaciones que cambian estilos y en la recreación. | `crates/rune/src/window/spec/options.rs:667-680` (campo en `:642`) |
| Al crear la ventana: `configure_window` antes del primer show. | `crates/rune/src/window/host/create/mod.rs:104` |
| `configure_window` → `configure_hwnd` → `apply_hwnd_styles` → `apply_ex_style` (añade `WS_EX_NOACTIVATE`). | `crates/rune/src/platform/win32/window_options.rs:356-371`, `:340-353`, `:44-72`, `:31-42` |
| Rune consulta la opción en cada reveal. | `crates/rune/src/window/host/lifecycle.rs:187-192` |
| `reveal_focus`: con `no_activate` no hay foco ni en `Open`. | `crates/rune/src/window/host/lifecycle.rs:126-128` |
| Creación: `focus && !no_activate()`; `OrderIn`: `focus && !no_activate()`; `RevealEffect::Focus` se salta entero. | `crates/rune/src/window/host/create/plan.rs:168`; `crates/rune/src/window/host/lifecycle/show.rs:104`, `:112`, `:143` |

Consecuencia: el panel nace y se muestra como ventana no activable; el ratón llega a Rune (clic, botones, arrastre), pero `WM_KEYDOWN` no, porque Windows no le da el foco de teclado.

### 1.2 `WindowHandle::focus()`

| Qué | Evidencia |
|---|---|
| Encola `WakeEvent::Focus` (asíncrono, siguiente turno del bucle). | `crates/rune/src/window/handle.rs:605-607` |
| Enrutado del evento. | `crates/rune/src/window/handler.rs:165`, `:241` |
| `AnyHost::focus` solo actúa si la ventana está creada, mostrada y viva. | `crates/rune/src/window/host/any_host.rs:84-88` |
| `Host::focus` desminimiza y llama a `w.focus()`; **no** comprueba `no_activate`. | `crates/rune/src/window/host/lifecycle/show.rs:200-210` |
| `Win::focus` → `winit::window::Window::focus_window`. | `crates/rune/src/window/surface/win.rs:525-529` |
| winit solo actúa si está visible, no minimizada y no es ya foreground; si no, `force_window_active` **inyecta un Alt sintético** (`SendInput`) y luego `SetForegroundWindow`. | `vendor/winit/src/platform_impl/windows/window.rs:1010-1020`, `:1553-1591` |

Por eso `activate_for_keyboard` no usa `handle.focus()`: inyectaría entrada sintética (prohibido en las restricciones) y es asíncrono.

### 1.3 ¿Sobrevive `SetWindowLongPtrW` a `open()`/`hide()`?

**Sí, mientras la ventana nativa no se recree ni cambie de estilo por otra vía.**

- Mostrar/ocultar en winit es solo `ShowWindow(SW_SHOWNOACTIVATE)`/`SW_HIDE`: `WindowFlags::apply_diff` vuelve en cuanto el único cambio es `VISIBLE`, sin tocar `GWL_STYLE`/`GWL_EXSTYLE`. `vendor/winit/src/platform_impl/windows/window_state.rs:357-366`, `:430-447`.
- Rune, al revelar (`OrderIn`), solo reaplica `skip_taskbar` y el backdrop; no llama a `apply_window_styles`. `crates/rune/src/window/host/lifecycle/show.rs:108-121`.
- **No** sobrevive a las operaciones que reescriben estilos: maximize/fullscreen (`host/lifecycle.rs:600-614`), always-on-top (`:194-201`), zoom/decoraciones (`host/lifecycle/outer_frame.rs:118`), click-through (`host/create/mod.rs:229`), apertura CPU (`window/win32/cpu_frame.rs:148`), `open_as` (`create/mod.rs:148`) y la **recreación** de la ventana (`create/mod.rs:104`). En todas, Rune vuelve a aplicar los bits de `WindowsWindowOptions` (`platform/win32/window_options.rs:72-88`), es decir, reañade `WS_EX_NOACTIVATE`.
- Mitigación en la política: cada clic reemite la activación (idempotente) y cada show/hide reafirma el estado; el caso "Rune reañade el bit" solo endurece el comportamiento (vuelve a no robar foco), nunca lo rompe.

### 1.4 Precedente dentro de Rune

Rune ya hace exactamente este patrón para overlays: `KeyPolicy::OnDemand` **no** pone `WS_EX_NOACTIVATE` porque un clic o `request_keys` debe poder activarlo (`crates/rune/src/overlay/keys.rs:1-8`, `:93-97`; `crates/rune/src/platform/win32.rs:654-671`, `:603-609`), y su forma de tomar el foreground es `AllowSetForegroundWindow(GetCurrentProcessId())` + `SetForegroundWindow` (`crates/rune/src/platform/win32/cloak.rs:294-303`). Eso confirma que un clic del usuario basta para que Windows conceda el foreground.

## 2. API creada

### 2.1 `src/panel_activation.rs` (puro)

```rust
pub const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
pub const PANEL_BASELINE_EX_STYLE: u32; // TOOLWINDOW | TOPMOST
pub const fn with_no_activate(ex_style: u32, no_activate: bool) -> u32;
pub const fn style_is_current(ex_style: u32, no_activate: bool) -> bool;
pub const fn windows_can_focus(visible: bool, minimized: bool) -> bool; // visible && !minimized

pub enum PanelActivation { NoActivate, KeyboardArmed } // Default = NoActivate
pub enum ActivationEvent { Clicked, Shown, Hidden, FocusLost }
pub enum ActivationEffect { None, ArmKeyboard, RestoreNoActivate }

pub struct PanelActivationPolicy; // Copy + Default
impl PanelActivationPolicy {
    pub const fn new() -> Self;
    pub const fn state(&self) -> PanelActivation;
    pub const fn is_armed(&self) -> bool;
    pub const fn wants_no_activate(&self) -> bool; // !is_armed()
    pub const fn arms(&self) -> u64;
    pub const fn restores(&self) -> u64;
    pub fn apply(&mut self, event: ActivationEvent) -> ActivationEffect;
}
```

Transiciones (probadas):

| Evento | Estado previo | Efecto | Estado nuevo |
|---|---|---|---|
| `Clicked` | cualquiera | `ArmKeyboard` (siempre; reintenta tras un reset de estilo de Rune) | `KeyboardArmed` |
| `Shown` | `KeyboardArmed` | `RestoreNoActivate` | `NoActivate` |
| `Shown` | `NoActivate` | `None` | `NoActivate` |
| `Hidden` / `FocusLost` | `KeyboardArmed` | `RestoreNoActivate` | `NoActivate` |
| `Hidden` / `FocusLost` | `NoActivate` | `None` | `NoActivate` |

Propiedades: mostrar nunca arma; ocultar/X/Escape/perder foco vuelven siempre a la línea base; un clic nunca registra atajos globales. No usa `std` más allá de tipos primitivos.

### 2.2 `src/platform.rs` (Win32, UI thread)

```rust
pub fn set_panel_no_activate(window: &WindowHandle, no_activate: bool) -> Result<(), String>;
pub fn activate_for_keyboard(window: &WindowHandle) -> Result<(), String>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PanelActivationSnapshot {
    pub visible: bool, pub minimized: bool, pub foreground: bool,
    pub keyboard_focus: bool, pub no_activate: bool,
}
pub fn panel_activation_snapshot(window: &WindowHandle) -> Result<PanelActivationSnapshot, String>;
```

Detalles:

- `with_raw_handle` + `GetWindowLongPtrW/SetWindowLongPtrW(GWL_EXSTYLE)`; conserva todos los demás bits (`WS_EX_TOOLWINDOW`, `WS_EX_TOPMOST`; la exclusión de capturas es `SetWindowDisplayAffinity`, aparte).
- `SetWindowPos` sin `SWP_FRAMECHANGED` (solo `NOMOVE|NOSIZE|NOZORDER|NOACTIVATE`) para vaciar el estilo cacheado sin recalcular el marco: `WS_EX_NOACTIVATE` no afecta al non-client y `WM_NCCALCSIZE` repintaría el panel en cada clic.
- `activate_for_keyboard`: comprueba `IsWindow`/`IsWindowVisible`/`IsIconic`; limpia el bit; `SetForegroundWindow`, con reintento previa sonda `AllowSetForegroundWindow(GetCurrentProcessId())` (la misma que Rune); verifica `GetForegroundWindow() == hwnd`; `SetFocus` y verifica `GetFocus() == hwnd`.
- Todos los `unsafe` están en bloques con comentario SAFETY; ningún camino hace `panic!`/`unwrap`; ventana cerrada u oculta devuelve `Err`.
- Solo deben llamarse en el hilo de UI de Rune (documentado en cada doc comment); no hay hilos, timers ni registro de Windows. No bloquean: son llamadas Win32 síncronas de microsegundos, sin `DwmFlush` ni esperas (a diferencia de `hide_now`).
- `GetFocus` es por hilo: `keyboard_focus` del snapshot solo es fiable en el hilo de UI.

## 3. Qué exige Windows (respuesta documentada)

- **Visible y no minimizada**: sí es requisito. Windows no activa una ventana oculta y `SetFocus` sobre una oculta no enruta teclas. La función lo rechaza con error descriptivo (`windows_can_focus`).
- **Ser foreground antes**: no. `SetForegroundWindow` se concede cuando el proceso recibió el último evento de entrada, cosa que garantiza un clic dentro del panel. Si Windows lo rechaza igualmente (bloqueo de foreground), se devuelve `Err` y el siguiente clic reintenta; nunca se cae a un atajo global.
- **Hilo**: `SetFocus` exige que la ventana pertenezca al hilo llamante; de ahí la restricción de UI thread.

## 4. Pruebas

`src/panel_activation.rs` incluye 17 pruebas:

1. `starts_in_no_activate`
2. `click_arms_the_keyboard`
3. `every_click_rearms_even_when_already_armed`
4. `showing_an_armed_panel_returns_to_no_activate`
5. `showing_a_panel_that_was_never_armed_is_a_no_op`
6. `hiding_an_armed_panel_returns_to_no_activate`
7. `hiding_a_panel_that_was_never_armed_is_a_no_op`
8. `losing_focus_returns_to_no_activate`
9. `hide_show_cycles_never_rearm_by_themselves`
10. `each_new_show_requires_a_new_click`
11. `restore_effect_is_never_emitted_without_an_arm`
12. `style_math_sets_only_the_documented_bit`
13. `style_math_is_idempotent_and_reversible`
14. `style_is_current_matches_the_bit`
15. `no_activate_bit_matches_win32` (0x0800_0000, un solo bit)
16. `windows_requires_visibility_but_not_prior_foreground`
17. `full_lifecycle_keeps_the_focus_contract`

La prueba 12–15 demuestra el cálculo del estilo con los bits correctos **sin abrir ventana**: parte de `TOOLWINDOW|TOPMOST`, comprueba que solo cambia el bit documentado y que todos los demás sobreviven; no hay llamada Win32.

## 5. Verificación ejecutada (comandos reales)

| Comando | Resultado |
|---|---|
| `C:\Users\Usuario\.cargo\bin\cargo.exe check --locked` | **exit 0**. Sin errores; los 128 warnings son preexistentes (ninguno en `platform.rs`/`panel_activation.rs`; las funciones nuevas llevan `allow(dead_code)` hasta que el hub cablee). |
| `C:\Users\Usuario\.cargo\bin\rustc.exe --edition 2024 --test C:\Users\Usuario\AppData\Local\Temp\opencode\panel_activation_test.rs -o ...\panel_activation_test.exe` y ejecución | **17 pasaron, 0 fallaron**. |
| `C:\Users\Usuario\.cargo\bin\cargo.exe test --locked panel_activation` | Compila y enlaza OK; **0 pruebas ejecutadas, 526 filtradas**: el módulo aún no está registrado en `main.rs` (el hub lo registra). |
| `cargo test --locked panel_activation --lib` | **No es el comando correcto en este repo**: no hay target `lib` (solo `src/main.rs`); el comando real es sin `--lib`, como arriba. |
| `rustfmt --edition 2024 --check src\panel_activation.rs src\platform.rs` | Limpio. |

No ejecutado: `cargo test --locked` completo (526 pruebas; hay un fallo ajeno conocido en editor, ED-01) y la comprobación manual con ventanas reales (§7).

## 6. Contrato exacto para el hub

### 6.1 Registrar el módulo

En `src/main.rs`, junto a `mod panel_state;`:

```rust
#[cfg(windows)]
mod panel_activation;
```

### 6.2 Estado y dos métodos en `ui.rs`

En `State` (junto a `panel_visibility`):

```rust
panel_activation: crate::panel_activation::PanelActivationPolicy,
```

`PanelActivationPolicy` es `Copy + Default`, así que `..Default::default()` sigue valiendo.

Importante: las funciones de `platform` reciben `&WindowHandle`, no `AppHandle`. En `State` el campo correcto es **`self.panel`** (el `WindowHandle` que guarda `on_created`), no `self.handle` (el `AppHandle` que usan `open()`/`hide()`).

Métodos (nombres a elección del hub, misma semántica):

```rust
/// Única puerta a la activación: aplica la política y ejecuta su efecto Win32.
fn run_panel_activation_effect(&mut self, effect: crate::panel_activation::ActivationEffect) {
    let Some(window) = &self.panel else { return };
    match effect {
        crate::panel_activation::ActivationEffect::None => {}
        crate::panel_activation::ActivationEffect::ArmKeyboard => {
            // Best effort: si Windows lo rechaza, no hay atajo global ni pánico; el
            // siguiente clic lo reintenta porque `Clicked` siempre reemite el efecto.
            if let Err(error) = platform::activate_for_keyboard(window) {
                eprintln!("panel: no se pudo armar el teclado: {error}");
            }
        }
        crate::panel_activation::ActivationEffect::RestoreNoActivate => {
            let _ = platform::set_panel_no_activate(window, true);
        }
    }
}

/// Un clic deliberado dentro del panel: puede activarse y recibir Ctrl+S.
pub fn arm_panel_keyboard(&mut self) {
    let effect = self
        .panel_activation
        .apply(crate::panel_activation::ActivationEvent::Clicked);
    self.run_panel_activation_effect(effect);
}
```

### 6.3 Disparador del clic: `El::on_any_press` en la raíz de `panel_view::view`

`on_any_press` es un observador **pasivo**: recibe cualquier botón abajo en cualquier punto de la ventana, se ejecuta antes de la acción normal y no consume el clic ni cambia foco/hover (`crates/rune/src/el/handlers.rs:665-710`, doc y firma de `on_any_press`). Por eso arma también al pulsar botones o miniaturas, sin tocarlos.

En el elemento raíz `panel-root` que `panel()` devuelve (`src/panel_view.rs:865-871`, el `col()` exterior que envuelve `card`), añadir `.on_any_press(...)` antes de `.child(card)`:

```rust
.on_any_press(
    |s: &mut State, button: rune::PointerButton, _p: rune::PointerEvent, _tx: &mut rune::Tx| {
        if button == rune::PointerButton::Primary {
            s.arm_panel_keyboard();
        }
    },
)
```

(Importar `rune::{PointerButton, PointerEvent}` según el estilo de `panel_view.rs`. Filtrar `Primary` evita armar con botón central/derecho.)

### 6.4 Mostrar / ocultar / salir en `run_panel_effect`

```rust
crate::panel_state::Effect::Show => {
    // Antes de open(): la ventana aparece ya con WS_EX_NOACTIVATE.
    let effect = self.panel_activation.apply(crate::panel_activation::ActivationEvent::Shown);
    self.run_panel_activation_effect(effect);
    self.place_panel();
    if let Some(handle) = &self.handle { handle.open(); }
}
crate::panel_state::Effect::Hide => {
    let effect = self.panel_activation.apply(crate::panel_activation::ActivationEvent::Hidden);
    self.run_panel_activation_effect(effect);
    if let Some(handle) = &self.handle { handle.hide(); }
}
crate::panel_state::Effect::Exit => {
    let effect = self.panel_activation.apply(crate::panel_activation::ActivationEvent::Hidden);
    self.run_panel_activation_effect(effect);
    if let Some(handle) = &self.handle { handle.hide(); handle.quit(); }
}
```

Esto cubre X (`hide_panel`), Escape (`hide_panel_because(Reason::Escape)`) y auto-ocultado, porque todos pasan por `apply_panel` → `run_panel_effect`. También cubre el `Show` tras una captura y el toggle de bandeja.

### 6.5 `on_created` del panel

Añadir, antes del `main.update(...)`:

```rust
// Línea base explícita: la ventana nace no-activable.
let _ = platform::set_panel_no_activate(&window, true);
```

y dentro del update (o al crear el `State`) reiniciar la política: `s.panel_activation = crate::panel_activation::PanelActivationPolicy::new();`. Rune ya pone el bit, pero así la invariante no depende de la opción.

### 6.6 Perder foco (recomendado)

Extender el callback ya existente `on_focus(auto_hide_on_blur)`:

```rust
fn auto_hide_on_blur(s: &mut State, focused: bool, _tx: &mut Tx) {
    if !focused {
        let effect = s.panel_activation.apply(crate::panel_activation::ActivationEvent::FocusLost);
        s.run_panel_activation_effect(effect);
    }
    if should_auto_hide(s, focused) {
        s.apply_panel(crate::panel_state::Event::FocusLost);
    }
}
```

No es imprescindible para Ctrl+S, pero devuelve la ventana a la línea base en cuanto el usuario se va, sin esperar a ocultarla.

### 6.7 Qué NO tocar

- No quitar `.no_activate(true)` de `WindowsWindowOptions` del panel: es lo que garantiza que aparecer no robe foco, y quitarlo haría que `handle.open()` activara en cada show (y en el arranque).
- No llamar a `WindowHandle::focus()` para esto: es asíncrono y, en Windows, winit inyecta un Alt sintético (`force_window_active`).
- No registrar `Ctrl+S` como atajo global: `hotkeys.rs` ya lo prohíbe (`ReservedForLocalEditing`).

## 7. Procedimiento manual exacto (sin automatizar entrada)

Preparación: `cargo build --locked`; cerrar cualquier instancia previa (el mutex de instancia única muestra «Capturador ya está abierto»). Abrir Notepad, hacer clic en él y escribir `marca` (dejar el cursor allí).

1. **No roba foco al aparecer.** Arrancar Capturador y abrir el panel por bandeja/atajo (no clicándolo). Notepad sigue con el cursor y su barra de título activa; escribir `abc` debe seguir apareciendo en Notepad, no perderse.
2. **Ctrl+S sin clic no es global.** Con el panel visible y Notepad en primer plano, pulsar Ctrl+S. Debe abrirse el diálogo de guardado **de Notepad**; Capturador no debe abrir nada. Cancelar el diálogo de Notepad.
3. **Captura disponible.** Hacer una captura (Impr Pant o el atajo configurado) para que el lote tenga 1 elemento (el panel lo muestra).
4. **Clic arma.** Hacer un clic en una zona neutra del panel (fondo de la tarjeta; también vale una miniatura). Comprobar que Notepad deja de recibir teclas: escribir `xyz` no debe aparecer en Notepad.
5. **Ctrl+S local funciona.** Pulsar Ctrl+S. Debe abrirse el diálogo nativo «Guardar captura PNG» de Capturador con nombre sugerido. Cancelar (no se escribe archivo). Este es el criterio de aceptación del bug.
6. **Escape vuelve a la línea base.** Pulsar Escape: el panel se oculta y el foco vuelve a Notepad; escribir sigue yendo a Notepad.
7. **Reaparecer no rearma.** Volver a abrir el panel por bandeja/atajo sin clic: escribir sigue en Notepad y Ctrl+S abre el diálogo de Notepad (no el de Capturador).
8. **Perder foco devuelve la línea base (si el hub cablea 6.6).** Clic en el panel → clic en Notepad → escribir funciona en Notepad; clic en el panel → Ctrl+S vuelve a abrir el diálogo de Capturador.
9. **Inspección opcional del estilo (sin admin, sin automatizar).** Con Spy++ o Accessibility Insights, mirar las propiedades de la ventana «Capturador»: `WS_EX_NOACTIVATE` presente antes de cualquier clic, ausente tras el clic, presente otra vez tras ocultar/mostrar. Si no hay inspector disponible, los pasos 1–8 son la prueba observable.

Registrar en el informe del hub: versión de Windows, DPI, si el panel estaba en modo compacto/expandido, y si el auto-ocultado estaba activo.

## 8. Riesgos y decisiones pendientes

1. **Reaplicación de Rune.** Cualquier operación que reescriba estilos (maximizar, always-on-top, fullscreen, recreación de la ventana nativa, DPI) reañade `WS_EX_NOACTIVATE` mientras la política cree estar armada. Mitigado rearmando en cada clic; no hay pérdida de la garantía «aparecer no roba foco». El único efecto es que el teclado puede perderse en ese caso raro hasta el siguiente clic.
2. **`SetForegroundWindow` rechazado.** Con entrada sintética o bloqueo de foreground, devuelve `Err` y se registra en stderr; no hay fallback global. Se reintenta con el siguiente clic del usuario.
3. **Reentrada de activación.** `SetForegroundWindow`/`SetFocus` se llaman dentro del turno de entrada (fuera de `WndProc`, porque los handlers de Rune se ejecutan en el frame). Windows entrega `WM_ACTIVATE`/`WM_SETFOCUS` de forma anidada; es el patrón normal de una app que activa otra ventana desde un clic. Si apareciera inestabilidad, la alternativa es encolar `handle.focus()`, pero eso inyecta Alt sintético (no recomendado).
4. **`SetWindowPos` sin `SWP_FRAMECHANGED`.** Se asume que el bit de estilo surte efecto sin recalcular el marco (no afecta al non-client). Si en una build real de Windows se observara que no surte efecto, añadir `SWP_FRAMECHANGED` (coste: `WM_NCCALCSIZE`/repintado).
5. **`on_any_press` en la raíz.** Debe ir en el elemento que cubre toda la ventana. Si el hub lo pone en un hijo, los clics en botones/miniaturas no armarían. Filtrar `Primary`.
6. **Auto-ocultado y diálogos.** Si la preferencia está activa, al perder foco el panel se oculta (comportamiento existente); durante `save()` el diálogo nativo no lo oculta porque `busy` está activo. Además, si se cablea `FocusLost`, el diálogo de guardado desarma la política al quitar el foco: al cerrarlo el panel puede quedar sin teclado hasta el siguiente clic. Es el comportamiento previsto (el Ctrl+S ya se ejecutó) y el paso manual 8 debe hacerse con el auto-ocultado desactivado o aceptando que el panel desaparezca.
7. **Sin prueba de integración automatizada.** La capa Win32 solo se prueba manualmente; la política tiene 17 pruebas puras. No se ha abierto ninguna ventana real en este worker (restricción de no tocar datos/preferencias del usuario).
8. **`PanelActivationSnapshot` sin uso.** Es diagnóstico; el hub puede ignorarlo. `GetFocus` solo es fiable en el hilo de UI.
9. **Alternativa si se demostrara inviable (no es el caso hoy).** No hace falta cambiar Rune ni quitar la opción de forma global. Si Windows rechazara la activación incluso tras un clic real, la alternativa concreta es: quitar solo `.no_activate(true)` del panel, crear la ventana con `visible: false`, sustituir `handle.open()` de `Effect::Show` por `handle.show()` (revelado `Show`, que nunca pide foco: `reveal_focus(Reveal::Show, ..)` es siempre falso, `host/lifecycle.rs:126-128`) y mantener la política para Ctrl+S. Implica tocar `ui.rs` y aceptar que un clic active la ventana por sí solo; más cirugía y más riesgo que la solución actual.
10. **Atajo global.** Descartado por restricciones y por `hotkeys.rs`; Ctrl+S sigue siendo local de ventana.

## 9. Pendiente para el hub

- Registrar `mod panel_activation;` (§6.1) y cablear §6.2–6.6.
- Tras cablear: `cargo check --locked` y `cargo test --locked panel_activation` (debería ejecutar 17 pruebas) y `cargo test --locked` completo.
- Prueba manual §7 en Windows real y anotar el resultado (la garantía «no roba foco al aparecer» depende de pasos 1, 2 y 7).
- Si el hub prefiere que `activate_for_keyboard` no tome el foreground de forma síncrona, discutir antes de cambiar el contrato: la alternativa (`handle.focus()`) inyecta entrada sintética.