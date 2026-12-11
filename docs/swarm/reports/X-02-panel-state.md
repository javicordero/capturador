# X-02 — `src/panel_state.rs`: máquina de estados de visibilidad del panel

Estado: **entregado**. Archivo nuevo, autocontenido, sin dependencias nuevas, sin
Win32, sin hilos, sin `cfg`. No se editó `main.rs`, `ui.rs`, `view.rs`,
`panel_view.rs`, `platform.rs` ni `Cargo.toml`.

## 1. Qué hay

`src/panel_state.rs` (≈720 líneas con pruebas) define una máquina pura. Lleva
`#![allow(dead_code)]` a nivel de módulo (como `icons.rs`) porque el hub cablea
la API por partes; se retira cuando todo esté usado.

```rust
pub enum Reason { CloseButton, Escape, Toggle, Tray, Hotkey, UserAction,
                  AutoHide, CaptureFinished, Settings, Sync, Suppressed }

pub enum Event { ShowRequested(Reason), HideRequested(Reason), Toggled,
                 CaptureStarted, CaptureFinished, FocusLost,
                 SettingsOpened, SettingsClosed, TrayClicked,
                 ExitRequested, RevealAfterHide(Reason) }

pub enum Effect { Show, Hide, None, Exit }

pub struct PanelState { /* Copy + Default = new(true) */ }

impl PanelState {
    pub const fn new(visible: bool) -> Self;
    pub fn apply(&mut self, event: Event) -> Effect;

    pub const fn is_visible(&self) -> bool;
    pub const fn is_exiting(&self) -> bool;
    pub const fn ignored_reveals(&self) -> u64;
    pub const fn debug_reason(&self) -> Option<Reason>;

    // Apoyo para el cableado y el log de X-01:
    pub fn set_auto_hide(&mut self, enabled: bool);        // = preferences.auto_hide_panel
    pub fn set_reveal_after_capture(&mut self, enabled: bool); // opt-in, hoy no hay preferencia
    pub const fn is_capturing(&self) -> bool;
    pub const fn hidden_reason(&self) -> Option<Reason>;
    pub const fn was_hidden_by_user(&self) -> bool;
}

impl Reason {
    pub const fn is_explicit_user(self) -> bool;
    pub const fn label(self) -> &'static str; // "close-button", "sync", …
}
```

`PanelState` es `Copy`, así que se puede leer en cualquier cierre sin préstamos
ni sincronización. `Default` equivale a `new(true)` (el panel nace visible, con
auto-ocultado y revelado al terminar captura desactivados).

## 2. Reglas implementadas

1. **La X oculta y manda.** `HideRequested(CloseButton)` (también `Escape`,
   `Toggle`, `Tray`, `Hotkey`, `UserAction`) → `Effect::Hide`,
   `was_hidden_by_user() == true`. Ningún `RevealAfterHide` no-usuario ni
   `ShowRequested` no-usuario lo reabre.
2. **Revelados espurios contados.** `RevealAfterHide(Sync|Settings|Suppressed|
   AutoHide|CaptureFinished)` sobre un panel oculto → `Effect::None`,
   `ignored_reveals += 1` y `debug_reason = Some(reason)`. Con el panel visible
   no se cuentan (no son un intento real).
3. **Salir ≠ ocultar.** `ExitRequested` → `exiting = true`, `visible = false`,
   `Effect::Exit`. Después, cualquier show/toggle/tray/reveal devuelve
   `Effect::None` y se cuenta como revelado ignorado. Un segundo
   `ExitRequested` devuelve `Effect::None` (no se sale dos veces).
4. **Captura en curso.** `CaptureStarted` no cambia la visibilidad y bloquea
   todo intento de mostrar (`ShowRequested`, `TrayClicked`, `Toggled` hacia
   visible, `RevealAfterHide`). Al terminar: si la intención era visible →
   `Effect::Show` (restauración del snapshot); si estaba oculto solo se muestra
   con `set_reveal_after_capture(true)` **y** que el ocultado no fuera del
   usuario. `CaptureFinished` duplicado o sin captura en curso no revela nada.
5. **Auto-ocultado.** `FocusLost` solo oculta si `auto_hide == true`, está
   visible, no hay captura y no hay ajustes abiertos. Un segundo `FocusLost`
   con el panel ya oculto es no-op. `SettingsOpened`/`SettingsClosed` marcan
   `dialog_open` (los ajustes roban el foco; el auto-ocultado no debe cerrar el
   panel al abrirlos). `SettingsClosed` es el evento inverso, añadido para que
   `SettingsOpened` no quede pegado; si el hub no lo emite, el único efecto es
   que el auto-ocultado no actúa (conservador: no oculta, nunca revela).
6. **Ocultados no-usuario.** `HideRequested(Sync|Settings|Suppressed|
   CaptureFinished)` es no-op: ocultar la ventana para la captura es una
   operación visual de `platform::CaptureVisibility`, no un cambio de
   intención; por eso la intención sigue siendo visible y la restauración la
   devuelve.
7. **Idempotencia.** Doble X → segundo `Effect::None`; no se pierde
   `was_hidden_by_user`. `ShowRequested(usuario)` con el panel ya visible
   devuelve `Effect::Show` (subir/al frente), sin contar nada.

## 3. Pruebas (26)

Todas en `#[cfg(test)] mod tests` del propio archivo. Cubren, entre otras:
inicio visible/oculto; X y su marca de intención; X→revelado espurio×3→sigue
oculto; registro de `debug_reason`/contador por motivo; X→bandeja→muestra;
X→show de sincronización→ignorado; X→show explícito; X→Exit→nada reabre (tray,
reveal, hotkey, toggle) y exit idempotente; doble X; captura iniciada con panel
oculto (no aparece, ni con refresh); captura terminada no pisa la X ni con la
preferencia activa; captura terminada restaura un panel que estaba visible;
revelado al terminar tras auto-ocultado solo con la preferencia; `CaptureFinished`
duplicado; foco perdido con auto-ocultado on/off; foco perdido durante captura;
foco perdido con ajustes abiertos; toggle dos veces; Escape; `HideRequested` de
sincronización/plataforma ignorados; clic en bandeja durante captura; show de
usuario tras auto-ocultado; reveal con motivo de usuario; revelado espurio con
panel visible no cuenta; show explícito sobre panel visible.

### Comando exacto de verificación (sin registrar el módulo)

`cargo test --locked panel_state --lib` ejecuta **0 pruebas** hoy porque
`main.rs` aún no declara `mod panel_state;` (hecho comprobado leyendo
`src/main.rs`: no aparece). Mientras el hub lo registra, la lógica se validó con
`rustc --test` sobre una copia en Temp (no toca `src`):

```powershell
$tmp = Join-Path $env:LOCALAPPDATA "Temp\opencode\x02-panel-state"
New-Item -ItemType Directory -Force $tmp | Out-Null
Copy-Item src\panel_state.rs (Join-Path $tmp "panel_state.rs") -Force
& "$env:USERPROFILE\.cargo\bin\rustc.exe" --edition 2024 --test -D warnings `
    (Join-Path $tmp "panel_state.rs") -o (Join-Path $tmp "panel_state_tests.exe")
& (Join-Path $tmp "panel_state_tests.exe")
```

Resultado: `test result: ok. 26 passed; 0 failed; 0 ignored`. También
`rustfmt --edition 2024 --check src\panel_state.rs` → OK.

Tras registrarlo, el hub debe ejecutar `cargo test --locked panel_state --lib`
(esperado: 26/26) y luego la suite completa.

## 4. Contrato exacto que debe cablear el hub en `ui.rs`

### 4.1 `main.rs`

```rust
#[cfg(windows)]
mod panel_state;
```
(entre `mod panel_frame;` y `mod panel_theme;`, orden alfabético). No hace falta
`allow(unsafe_code)` ni feature alguna.

### 4.2 `State`

Añadir el campo (nombres sugeridos):

```rust
panel_visibility: crate::panel_state::PanelState,
```

`#[derive(Default)]` ya lo inicializa visible. `new(false)` solo es necesario si
el arranque crea el panel oculto.

Helpers únicos (una sola puerta a la ventana):

```rust
fn run_panel_effect(&mut self, effect: panel_state::Effect) {
    match effect {
        panel_state::Effect::Show => {           // cuerpo actual de show_panel()
            self.place_panel();
            if let Some(handle) = &self.handle { handle.open(); }
        }
        panel_state::Effect::Hide => {
            if let Some(handle) = &self.handle { handle.hide(); }
        }
        panel_state::Effect::None => {}
        panel_state::Effect::Exit => {
            if let Some(handle) = &self.handle { handle.hide(); handle.quit(); }
        }
    }
}

fn apply_panel(&mut self, event: panel_state::Event) {
    // Mantiene la política sincronizada sin eventos extra.
    self.panel_visibility.set_auto_hide(self.preferences.auto_hide_panel);
    let effect = self.panel_visibility.apply(event);
    self.run_panel_effect(effect);
}
```

Con eso, el booleano de visibilidad actual (implícito: la ventana misma) se
sustituye por `self.panel_visibility.is_visible()` en los puntos de decisión y
por `apply_panel` en los puntos de acción. No hay otro booleano que reemplazar:
hoy `State` no guarda visibilidad, solo llama a `handle.hide()`/`handle.open()`.

### 4.3 Puntos de emisión (archivo:línea actual)

| Sitio | Hoy | Emitir |
|---|---|---|
| `ui.rs:1139` `hide_panel()` | `handle.hide()` | `apply_panel(HideRequested(CloseButton))` |
| `ui.rs:1370` `show_panel()` | `place_panel(); handle.open()` | `apply_panel(ShowRequested(Tray))` |
| `ui.rs:2160` Escape en `on_key` | `s.hide_panel()` | `s.hide_panel_because(Reason::Escape)` |
| `ui.rs:2184` `auto_hide_on_blur` | `s.hide_panel()` | `s.apply_panel(FocusLost)` solo si `!focused && !s.busy` (la política la inyecta `apply_panel`) |
| `ui.rs:2312` bandeja `OpenPanel` | `s.show_panel()` | `s.show_panel()` (sin cambio) |
| `ui.rs:2335` bandeja `Quit` | `quit_panel.quit()` | `quit_panel.update(|s, _| s.quit())` |
| `panel_view.rs:587` X | `s.hide_panel()` | sin cambio (ya usa el método) |
| `view.rs:226` botón "ocultar" | `s.hide_panel()` | sin cambio |
| `ui.rs:368` `open_settings()` | `settings.open()` | además `self.apply_panel(SettingsOpened)` |
| `ui.rs:1968` `SettingsAction::Close` | `settings_handle.hide()` | además `panel_handle.update(|s, _| s.apply_panel(SettingsClosed))` |
| `ui.rs:1456` `start_capture` | `hide_windows(...)` | ver 4.4 |
| `ui.rs:1?` `quit` (nuevo) | — | `apply_panel(ExitRequested)` |

Añadir en `State`:

```rust
pub fn hide_panel(&mut self) { self.hide_panel_because(panel_state::Reason::CloseButton); }
pub fn hide_panel_because(&mut self, reason: panel_state::Reason) {
    self.apply_panel(panel_state::Event::HideRequested(reason));
}
pub fn quit(&mut self) { self.apply_panel(panel_state::Event::ExitRequested); }
```

`hide_panel` deja de tocar `handle.hide()` directamente; así el auto-ocultado,
Escape, la X y el botón heredado quedan registrados con su motivo. Los usos de
`show_panel` en la bandeja siguen igual.

### 4.4 Captura: el arreglo central del revelado espurio

Dos cambios en `start_capture` (`ui.rs:1456`):

1. Tras `hide_windows(...)` correcto y antes de `self.busy = true`:
   `self.apply_panel(Event::CaptureStarted);` (efecto `None`; solo bloquea
   reveals). Si `hide_windows` falla, no se emite.
2. En los dos `restore_if` (`ui.rs:1499-1501` y `1547-1549`), el panel debe
   respetar la intención oculta. Como el cierre recibe `&WindowHandle`, capturar
   la clave antes de mover el cierre al hilo:

```rust
let panel_key = panel.key().to_owned();
```

y dentro de `handle.update`:

```rust
handle.update(move |s, _| {
    let effect = s.panel_visibility.apply(panel_state::Event::CaptureFinished);
    restore_after_capture.restore_if(|window| {
        if window.key() == panel_key {
            s.panel_visibility.is_visible()      // X manda: no reabrir
        } else {
            window.key() != "session" || s.batch.in_session()
        }
    });
    s.run_panel_effect(effect);                  // None o Show idempotente
});
```

Igual en la rama de pánico (`restore_on_panic` / `ui.rs:1547`). Si falla el
spawn del hilo (`ui.rs:1554`), `visibility.restore()` puede quedarse como está
(no hubo snapshot) y emitir `CaptureFinished` para cerrar el estado.

Esto convierte el caso reportado «X → oculto → captura por atajo → reaparece»
en: la captura se hace, `is_visible() == false`, `restore_if` no muestra el
panel y `CaptureFinished` no revela (X es intención explícita).

### 4.5 Auto-ocultado

`should_auto_hide` puede quedarse para el test existente (`ui.rs:2718`), pero
`auto_hide_on_blur` debe emitir `FocusLost` en vez de `hide_panel()`. El guard
`!s.busy` sigue en `ui.rs` (los diálogos nativos también quitan el foco); la
máquina añade los guards de captura y ajustes. Los tests de `ui.rs` que hoy
esperan `state.hide_panel()` deben pasar a comprobar `panel_visibility`.

### 4.6 Bandeja

- `OpenPanel` → `show_panel()` (sin cambio) → `ShowRequested(Tray)`.
- `Quit` → `quit()` (nuevo, ver 4.2) para que `exiting` quede marcado antes de
  que Rune destruya ventanas.
- `ToggleSession`, `CaptureRegion`, `OpenSettings`, `OpenHistory`,
  `OpenLastCapture` no cambian la visibilidad del panel por sí mismos.

### 4.7 Decisión pendiente (producto, no técnica)

Si el **atajo de captura** debe contar como acción explícita que reabre el
panel: la máquina ya lo permite (`ShowRequested(Reason::Hotkey)` o
`RevealAfterHide(Reason::Tray/Hotkey)` reabren, hay tests). El cableado
recomendado es **no** mostrar durante la captura y, si se decide que el atajo
cuenta, emitir `ShowRequested(Reason::Hotkey)` **después** de
`CaptureFinished`. Por defecto la máquina mantiene oculto un panel que estaba
oculto (regla 4), que es lo que pide el reporte.

## 5. Diagnóstico para X-01

`ignored_reveals()` + `debug_reason()` permiten registrar, p. ej. en
`CAPTURADOR_DIAG` o en el log del hub:

```rust
if s.panel_visibility.ignored_reveals() > 0 {
    eprintln!("panel: reveal ignorado ({}) x{}",
        s.panel_visibility.debug_reason().map_or("?", |r| r.label()),
        s.panel_visibility.ignored_reveals());
}
```

Un contador que sube justo cuando el panel reaparece prueba que el intento
llegó por el cableado (y con qué motivo); si el panel reaparece sin que suba,
el `open()` viene de fuera de esta máquina (p. ej. Rune reabriendo la ventana
`keep_running`), y ahí debe mirar X-01.

## 6. Bloqueos / incertidumbres

- **No registrado aún**: `cargo check --locked` y la suite no compilan el
  módulo hasta que el hub añada `mod panel_state;`; por eso la verificación se
  hizo con `rustc --test` (26/26) y `rustfmt --check`.
- **Quién reabre hoy**: no verificado en ejecución (sin GUI en esta sesión).
  Solo se ha construido y probado la intención; la localización del `open()`
  espurio es de X-01. El candidato que este contrato neutraliza es el
  `restore_if` de la captura.
- **Cierre de ajustes por la X nativa**: si `settings` no pasa por
  `SettingsAction::Close`, `dialog_open` quedaría en `true`; efecto único:
  el auto-ocultado no oculta el panel (nunca lo revela). El hub puede emitir
  `SettingsClosed` también desde el `on_close`/`on_focus` de la ventana de
  ajustes si existe.
- **Sin preferencia «mostrar al terminar»**: `reveal_after_capture` queda en
  `false`; activarla requiere una preferencia nueva (fuera de mi alcance).
  Aun así, un panel que estaba visible se restaura al terminar la captura.