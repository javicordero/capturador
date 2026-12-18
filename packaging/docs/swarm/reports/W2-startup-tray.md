# W2 — Inicio en sesión (`startup.rs`) y bandeja completa (`tray_runtime.rs`)

## Estado

Completados ambos módulos. No se editó `main.rs`, `Cargo.toml`, `ui.rs`, `view.rs` ni archivos de
otros workers; no se añadieron dependencias (solo `windows-sys 0.61.2` ya presente, feature
`Win32_System_Registry` ya declarada). No se ejecutó la app, no se escribió el registro real de
esta máquina y no se lanzó la suite completa.

Verificación ejecutada en el repo (12-08-2026, tras estabilizarse los archivos de otros workers):

| comando | resultado |
|---|---|
| `cargo check --locked` | OK (`Finished dev profile`, solo warnings previos/ajenos y avisos de `dead_code` de lo nuevo aún sin cablear) |
| `cargo test --locked startup::` | 5 passed, 0 failed, 1 ignored (el manual) |
| `cargo test --locked tray_runtime::` | 16 passed, 0 failed |

Nota: durante la primera verificación el árbol no compilaba por cambios en curso de otro worker
(`src/edit_engine.rs`, E0308 y E0004); mis módulos no tenían diagnósticos. Se comprobó además en
un crate aislado temporal con copias exactas de los dos archivos, con idénticos resultados; el
crate temporal ya se eliminó.

---

# 1. `src/startup.rs` — inicio en sesión por usuario

## API pública exacta

```rust
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const VALUE_NAME: &str = "Capturador";

pub enum StartupStatus { Disabled, Enabled, Stale(String), Unavailable(String) }
impl StartupStatus {
    pub fn is_enabled(&self) -> bool;          // solo Enabled
    pub fn stored_command(&self) -> Option<&str>; // Some solo en Stale
}

pub fn command_line(executable: &std::path::Path) -> Result<String, String>;
pub fn is_enabled() -> Result<bool, String>;
pub fn set_enabled(enabled: bool) -> Result<bool, String>;
pub fn status() -> StartupStatus;
```

Privado (con pruebas): `classify(Option<String>, &str) -> StartupStatus`,
`expected_command()`, `read_run_value()`, `write_run_value()`, `delete_run_value()` y el
submódulo `registry` con las llamadas Win32.

## Comportamiento

- **Solo** `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, valor `Capturador`, tipo `REG_SZ`.
  La clave se abre con `KEY_QUERY_VALUE | KEY_SET_VALUE` (sin `KEY_ALL_ACCESS`, sin `HKLM`, sin
  elevación, sin otras claves). El `HKEY` se cierra con un guard RAII también en errores.
- `command_line` valida (ruta no vacía, UTF-8, sin comillas) y **siempre** entrecomilla, sin
  argumentos: `"C:\Program Files\Capturador\capturador.exe"`.
- `expected_command()` usa `std::env::current_exe()`; si falla devuelve un error explícito
  («No se pudo obtener la ruta del ejecutable actual: …») y no escribe/adivina nada.
- `set_enabled(true)`: escribe el comando del ejecutable en curso, lo vuelve a leer y solo
  devuelve `Ok(true)` si coincide. Idempotente. `set_enabled(false)`: borra únicamente ese valor;
  si no existía, termina bien y devuelve `Ok(false)`.
- `is_enabled()`: `true` solo si el valor existe, es exactamente el comando esperado y se pudo
  leer. Nunca escribe.
- `status()`: clasifica `Disabled` (ausente), `Enabled` (coincide), `Stale(comando guardado)`
  (existe y difiere, incluido un valor vacío o de otro tipo) o `Unavailable(error)` (no se pudo
  leer o no se pudo calcular el ejecutable). No falla y no escribe.
- Lectura robusta: consulta tamaño + tipo, reintenta hasta 3 veces si el valor crece entre
  consulta y lectura (`ERROR_MORE_DATA`), decodifica UTF-16 con `from_utf16_lossy` y corta en el
  primer NUL. Un valor de otro tipo se trata como texto y quedará `Stale`; nunca se convierte ni
  se reescribe salvo que el usuario llame a `set_enabled`.
- **Nada se ejecuta al arrancar**: no hay `init`/`Drop`/lectura automática. La app solo escribe
  cuando Ajustes llama a `set_enabled`.

## Errores (texto que Ajustes puede mostrar tal cual)

| situación | resultado |
|---|---|
| No se puede abrir la clave (política, perfil) | `Err("No se pudo abrir HKCU\…\Run con permiso de lectura y escritura: …")`; `status()` → `Unavailable`. No se modifica nada. |
| `RegQueryValueExW` falla | `Err("No se pudo consultar/leer Capturador en HKCU\…\Run: …")`; `status()` → `Unavailable`. |
| `RegSetValueExW` falla (p. ej. acceso denegado) | `Err("No se pudo escribir Capturador en HKCU\…\Run: …")`; el valor previo no se toca aparte de la escritura fallida. |
| Escritura OK pero la relectura no coincide o el valor desaparece | `Err` explicando que el valor puede haber quedado escrito y que se revise a mano; no se intenta una segunda escritura. |
| Borrado falla (distinto de «no existe») | `Err("No se pudo borrar Capturador en HKCU\…\Run: …")`. |
| No Windows (stub compilable) | `Err("el inicio en sesión solo está disponible en Windows")`. |

Los errores Win32 se traducen: «la clave no existe», «el valor no existe», «acceso denegado para
el usuario actual», o `código Win32 N`; nunca hay pánico.

## Pruebas

Automáticas (puras, no tocan registro):
- `quotes_paths_with_spaces_and_rejects_quotes`
- `value_name_and_key_are_stable` (clave relativa a HKCU, sin raíz absoluta)
- `classify_reports_disabled_enabled_and_stale` (incluye diferencias mínimas y cadena vacía)
- `status_helpers_describe_the_classification`
- `command_line_always_quotes_and_keeps_unicode`

Manual/destructiva, **`#[ignore]` y con doble guarda**:
`startup::tests::manual_registry_roundtrip` exige `CAPUTURADOR_ALLOW_REGISTRY_TEST=1`, guarda el
valor previo, activa, comprueba, desactiva, comprueba y restaura el valor previo (o su ausencia).
No se ejecutó aquí. Uso:

```text
$env:CAPUTURADOR_ALLOW_REGISTRY_TEST = "1"
cargo test --locked startup::manual_registry_roundtrip -- --ignored --exact
```

Si el proceso se mata a mitad, puede quedar el ejecutable de pruebas en `Run`; el doc de la
prueba indica cómo revisarlo/borrarlo.

## Cómo revertir

- Datos del usuario: `startup::set_enabled(false)` desde Ajustes, o
  `reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v Capturador /f`.
- Código: restaurar el stub anterior de `src/startup.rs`. Como nadie lo llama todavía, no hay
  cambio de comportamiento ni escrituras al revertir. `main.rs` no requiere cambios.

---

# 2. `src/tray_runtime.rs` — bandeja completa

## Decisión de contrato: `TrayCommand` intacto + `TrayRequest`

`ui.rs` (propiedad del hub) tiene hoy un `match` **exhaustivo** sobre las dos variantes de
`TrayCommand`. Añadir variantes ahí rompería `cargo check` sin poder tocar `ui.rs`. Por eso:

- `TrayCommand { OpenPanel, Quit }` queda **sin cambios**, y `TrayHost::start`,
  `start_with_png`, `start_with_icon` conservan firma y **menú mínimo actual** (Abrir panel /
  Salir). `ui.rs` sigue compilando y funcionando sin tocarlo.
- El menú completo se expone con un enum nuevo `TrayRequest` y los constructores
  `start_full`, `start_full_with_png`, `start_full_with_icon`. Cuando el hub integre, cambia una
  llamada y mapea los siete comandos. Mientras tanto, ninguna acción visible queda muda: el menú
  mínimo solo ofrece lo que el callback heredado sabe entregar.

## API pública exacta

```rust
pub const TRAY_ID: &str = "es.capturador.bandeja";
pub const TOOLTIP: &str = "Capturador — capturas de pantalla";

pub const LABEL_OPEN_PANEL: &str = "Abrir panel";
pub const LABEL_SESSION_START: &str = "Iniciar sesión";
pub const LABEL_SESSION_STOP: &str = "Finalizar sesión";
pub const LABEL_CAPTURE_REGION: &str = "Capturar región";
pub const LABEL_OPEN_SETTINGS: &str = "Abrir ajustes";
pub const LABEL_OPEN_HISTORY: &str = "Abrir historial";
pub const LABEL_OPEN_LAST: &str = "Abrir última captura";
pub const LABEL_QUIT: &str = "Salir";

pub const ID_OPEN_PANEL: &str = "abrir-panel";
pub const ID_SESSION_TOGGLE: &str = "sesion";
pub const ID_CAPTURE_REGION: &str = "capturar-region";
pub const ID_OPEN_SETTINGS: &str = "ajustes";
pub const ID_OPEN_HISTORY: &str = "historial";
pub const ID_OPEN_LAST: &str = "ultima";
pub const ID_QUIT: &str = "salir";

pub enum TrayCommand { OpenPanel, Quit }            // heredado, sin cambios
pub enum TrayRequest {
    OpenPanel, ToggleSession, CaptureRegion, OpenSettings,
    OpenHistory, OpenLastCapture, Quit,
}

pub struct TrayStatus { pub session_active: bool, pub captures: usize }
impl TrayStatus { pub fn new(); pub fn with_session(bool); pub fn with_captures(usize); }

pub fn session_label(session_active: bool) -> &'static str;
pub fn tooltip_for(status: &TrayStatus) -> String;

pub fn menu() -> Vec<rune::TrayItem>;                    // mínimo heredado (3 ítems)
pub fn menu_for(status: &TrayStatus) -> Vec<rune::TrayItem>; // completo (9 ítems)
pub fn command_for_event(&rune::TrayEvent) -> Option<TrayCommand>;
pub fn request_for_event(&rune::TrayEvent) -> Option<TrayRequest>;

pub fn default_icon() -> rune::TrayIcon;
pub fn icon_from_png(png: &[u8]) -> Result<rune::TrayIcon, String>;

pub enum IconState { Pending, Registered, Removed }
pub struct IconLifecycle { /* privado */ }
impl IconLifecycle {
    pub fn new();
    pub fn state(&self) -> IconState;
    pub fn registrations(&self) -> usize;
    pub fn observe(&mut self, event: &rune::TrayEvent);
    pub fn remove(&mut self);
}

pub struct TrayHost { /* dueño único, no Clone */ }
impl TrayHost {
    pub fn start(on_event: impl Fn(TrayCommand) + Send + Sync + 'static) -> Result<Self, String>;
    pub fn start_with_png(png: &[u8], on_event: impl Fn(TrayCommand) + Send + Sync + 'static)
        -> Result<Self, String>;
    pub fn start_with_icon(icon: rune::TrayIcon, on_event: impl Fn(TrayCommand) + Send + Sync + 'static)
        -> Result<Self, String>;

    pub fn start_full(on_request: impl Fn(TrayRequest) + Send + Sync + 'static)
        -> Result<Self, String>;
    pub fn start_full_with_png(png: &[u8], on_request: impl Fn(TrayRequest) + Send + Sync + 'static)
        -> Result<Self, String>;
    pub fn start_full_with_icon(icon: rune::TrayIcon, on_request: impl Fn(TrayRequest) + Send + Sync + 'static)
        -> Result<Self, String>;

    pub fn set_tooltip(&self, tooltip: impl Into<String>);
    pub fn set_status(&self, status: TrayStatus);
    pub fn status(&self) -> TrayStatus;
    pub fn has_full_menu(&self) -> bool;
    pub fn refresh(&self);
    pub fn set_icon_png(&self, png: &[u8]) -> Result<(), String>;
    pub fn host_shown(&self) -> Option<bool>;
    pub fn icon_state(&self) -> IconState;
    pub fn re_registrations(&self) -> usize;
    pub fn quit_requested(&self) -> bool;
    pub fn tray(&self) -> &rune::Tray;
}
```

## Menú

`menu_for` (en orden):

1. Abrir panel (`abrir-panel`)
2. Iniciar sesión / Finalizar sesión (`sesion`, etiqueta según `TrayStatus::session_active`)
3. Capturar región (`capturar-region`)
4. Separador
5. Abrir ajustes (`ajustes`)
6. Abrir historial (`historial`)
7. Abrir última captura (`ultima`; **deshabilitado** si `captures == 0`)
8. Separador
9. Salir (`salir`)

- Clic primario = Abrir panel (`menu_on_primary_click(false)`); el menú queda en botón secundario
  o teclado. Ids desconocidos se ignoran.
- **Capturar región sí es viable**: el callback corre en el hilo de la bandeja, pero la intención
  se encola con `AppHandle::update` y la captura ocurre en el hilo de la UI (nunca en el de la
  bandeja). El módulo no captura ni abre ventanas.
- Etiqueta de sesión dinámica: el ícono nunca muestra «Finalizar» sin sesión ni al revés.
- Etiquetas sin `&`, `\t` ni `\0` (Win32 los interpreta como mnemónico/columna/truncado); hay
  prueba para ambas variantes de estado.

## Tooltip, accesibilidad y estado

Modelo **push**: la UI es la fuente de verdad. `set_status` (idempotente) actualiza tooltip,
etiqueta de accesibilidad y, en el menú completo, la etiqueta de sesión y la disponibilidad de
«última captura»:

- sin sesión y 0 capturas → `Capturador — capturas de pantalla`;
- con capturas → `Capturador — N capturas` (singular correcto);
- con sesión → `Capturador — sesión activa · N capturas` / `sin capturas`.

Se mantiene corto (<128 unidades UTF-16, límite de `szTip`). `set_tooltip` sigue disponible como
control de bajo nivel; `set_status` lo restaura con el estado real.

## Icono, re-registro y salida (sin fugas ni dobles iconos)

- Un único `Tray` por `TrayHost`, no `Clone`/`Copy`; el módulo no llama a `Shell_NotifyIcon`
  directamente: todo pasa por Rune. Una guarda de proceso (`SingleTray`) rechaza un segundo
  `TrayHost` simultáneo con error («Ya hay una bandeja activa…») en lugar de registrar un icono
  duplicado; se libera al soltar el host o si la creación falla.
- `IconLifecycle` (máquina de estados pura) observa `HostChanged`: `Pending` (Explorer arrancando
  o reiniciado) → `Registered` y contador de re-registros; `HostChanged(false)` vuelve a
  `Pending`. `remove()` (Quit o `Drop`) → `Removed` e ignora eventos posteriores. `host_shown()`
  devuelve `None` tras retirar.
- Tras el primer `Quit` se ignoran más eventos y `quit_requested()` queda en `true`: doble clic
  o clic durante la salida no encolan dos salidas ni reabren el panel.
- `Drop` marca retirado y Rune retira el icono al soltar `Tray`; en la salida normal del proceso
  Rune ya ejecuta `remove_all()` antes de terminar. Soltar `TrayHost` fuera del hilo de la
  bandeja (documentado).
- `refresh()` sigue siendo el reintento idempotente (`NIM_MODIFY`, o `NIM_ADD` si quedó
  pendiente). `set_icon_png` permite icono de aviso sin recrear la bandeja.

## Integración en `ui.rs` (pendiente; lo hace el hub)

### 1. Migrar el cableado de la bandeja

Hoy (`ui.rs:1566`) se usa `TrayHost::start` y el menú mínimo. Para el menú completo:

```rust
let panel = main.clone();
let panel_for_status = main.clone();
let tray = tray_runtime::TrayHost::start_full(move |request| {
    use tray_runtime::TrayRequest;
    match request {
        TrayRequest::OpenPanel => panel.open(),
        TrayRequest::ToggleSession => panel.update(|s, _| s.toggle_session()),
        TrayRequest::CaptureRegion => panel.update(|s, _| {
            s.capture_mode(crate::capture::CaptureMode::Region)
        }),
        TrayRequest::OpenSettings => panel.update(|s, _| s.open_settings()),
        TrayRequest::OpenHistory => panel.update(|s, _| s.open_history()),
        TrayRequest::OpenLastCapture => panel.update(|s, _| s.open_editor_for_last()),
        TrayRequest::Quit => panel.quit(),
    }
})?;
```

- `AppHandle::open`/`quit` son seguros desde el hilo de la bandeja; el resto **debe** ir por
  `update` (encolado). No capturar ni tocar `State` desde el callback.
- `main.rs`/`view.rs` no requieren cambios; `start` puede quedarse hasta migrar.

### 2. Métodos que `ui.rs` debe exponer/ajustar

| comando | método actual | acción requerida |
|---|---|---|
| `OpenPanel` | `AppHandle::open()` | ninguna |
| `ToggleSession` | `State::toggle()` **privado** | hacerlo público `pub fn toggle_session(&mut self)` (o wrapper) |
| `CaptureRegion` | `State::capture_mode(CaptureMode::Region)` público | ninguna (llamar vía `update`) |
| `OpenSettings` | `State::open_settings()` público | ninguna |
| `OpenHistory` | `State::open_settings()` + `settings.update(|s, _| s.select(Section::Historial))` + `refresh_history()` | añadir `pub fn open_history(&mut self)` (hoy la sección Historial vive en Ajustes) |
| `OpenLastCapture` | `State::open_editor_for_last()` público | ninguna (no-op si lote vacío o `busy`) |
| `Quit` | `AppHandle::quit()` | ninguna |

### 3. Empujar estado (tooltip/menú coherentes)

Llamar `tray.set_status(TrayStatus { session_active: batch.in_session(), captures: batch.count() })`
al iniciar/finalizar sesión, tras adoptar/descartar capturas y al vaciar el lote. Sin esto, la
etiqueta «Iniciar/Finalizar» y el tooltip pueden quedar desfasados; el menú completo se
reconstruye solo (Rune lo lee al abrirse). `set_status` es idempotente.

### 4. Acción `SetStartup…` en Ajustes

`settings::SettingsAction::SetStartOnLogin(bool)` existe y hoy solo persiste la preferencia (su
doc dice «No crea entradas de inicio»). Para el comportamiento real hay dos opciones; recomiendo
la segunda:

1. **No recomendada**: que `ui.rs` llame a `startup::set_enabled(value)` al procesar
   `SetStartOnLogin`. Mezcla preferencia y estado real: si el registro falla, la UI ya guardó
   «sí».
2. **Recomendada**: añadir en `settings.rs` una acción de runtime (p. ej.
   `SetStartup(bool)` con `SettingsAction::is_runtime() == true`, análoga a autosave/historial)
   que el host resuelva: llamar `startup::set_enabled`, y
   - en `Ok`, notificar el estado con `startup::status()` y confirmar en la vista;
   - en `Err`, mostrar el mensaje del error y **revertir** el control a
     `startup::status()` (nunca fingir éxito).
   Ajustes debe mostrar `Disabled`/`Enabled`/`Stale`/`Unavailable` desde `startup::status()`
   (`Stale` incluye el comando guardado vía `stored_command()`), y no llamar a nada al arrancar.
   `settings.rs`/`ui.rs` son del hub y otro worker los está tocando (`RuntimeStatus` ya cambió
   con `hotkey_status`): coordinar el campo de estado de inicio antes de editar.

Nunca se escribe el registro al arrancar; la casilla de Impr Pant del instalador no se toca
desde aquí.

## Pruebas (puras; sin Explorer ni escritorio)

16 pruebas, todas pasan: icono generado/tamaños/determinismo/alfa; menú mínimo intacto; orden y
separadores del menú completo; etiqueta de sesión y habilitación de «última» según estado; ids y
etiquetas únicos y seguros para Win32; tooltip con singular/plural/sesión; mapeo de los siete ids
a `TrayRequest`; ids desconocidos/`MenuOpened`/`HostChanged` sin comando; proyección al contrato
heredado; activación por clic primario; exclusividad de un `TrayHost`; ciclo de icono
`Pending→Registered→Pending→Registered→Removed` con contador de re-registros y eventos tardíos
ignorados.

No se probó: bandeja real, reinicio de Explorer, DPI, tooltip renderizado, doble instancia real
(el contrato es «uno por proceso»), ni la integración con `ui.rs`.

## Cómo revertir

- **Tray**: volver a `TrayHost::start` (menú mínimo) sin tocar nada más; el código nuevo es
  aditivo. Si se revierte el archivo completo al T-17 anterior, `ui.rs` sigue compilando porque
  `TrayCommand::start` se conservó.
- **Startup**: ver arriba; el registro solo cambia si alguien llamó a `set_enabled`.

## Bloqueos / decisiones pendientes

1. `toggle_session` y `open_history` deben exponerse en `ui.rs` para el mapeo completo (Tabla 2).
2. Decidir la acción de Ajustes para el registro (punto 4); hoy `SetStartOnLogin` no escribe.
3. La verificación se hizo cuando el árbol de otros workers ya compilaba; si vuelve a romperse,
   repetir los tres comandos cuando esté estable.
4. Sin errores de cuota del proveedor durante la tarea.
