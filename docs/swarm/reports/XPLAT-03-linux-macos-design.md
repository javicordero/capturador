# XPLAT-03 · Diseño de los backends Linux y macOS

- **Fecha:** 2026-12-11
- **Encargo:** diseñar los backends `linux` (X11 primero, Wayland después) y `macos` de la fachada, con un plan por fases ejecutable sin decisiones pendientes.
- **Alcance:** solo lectura sobre `src/`; no se modificó código. Este informe es el único artefacto escrito.
- **Verificación:** no se ejecutó `cargo test` en esta sesión. Todo criterio «en verde» es un criterio a ejecutar, no un resultado medido.
- **Referencias leídas:** `docs/swarm/reports/XPLAT-00-rune.md`, `XPLAT-00-inventory.md`, `XPLAT-00-baseline.md`, `XPLAT-01-ci.md`, `XPLAT-02-capture-plan.md`, `src/platform/**`, `src/main.rs`, `Cargo.toml`, `docs/plan.md` y `docs/swarm-status.md`.
- **Rune de referencia:** `a32440d3cf787e90bb9eafcf6618ea1b67eadfac` (el mismo fijado en `Cargo.toml`).

---

## Resumen ejecutivo

1. **Rune cubre casi todo el shell de la app**: ventanas, panel, overlays, bandeja, diálogos de fichero, drag-out, atajos globales, instancia única, arranque al inicio, portapapeles, `MessageDialog`, displays y render headless en los tres SO. Repetir eso en Capturador sería deuda, no port.
2. **Lo propio de Capturador queda en seis grupos concretos**: (a) captura de pantalla, (b) activación del panel, (c) tamaño de cliente / silueta redondeada / sincronización con el compositor, (d) portapapeles con formatos y publicación desde un hilo worker, (e) servicios del SO que Rune no expone (sonido, cursor global, registro, hora local, idioma, unidades, layout de teclado, abrir app, diagnóstico) y (f) el atajo desnudo de Impr Pant en Windows.
3. **Linux X11 es la primera meta real** (F2/F3): todo lo necesario ya está en `Cargo.lock` vía Rune (`x11rb 0.13.2`, `arboard 3.7.0`, `libc 0.2.191`). Wayland (F4) degrada de forma honesta: captura por portal, sin lista de ventanas, sin exclusión, sin puntero global y sin posicionar toplevels.
4. **macOS (F5) tampoco necesita crates nuevos**: `core-graphics 0.23.2` ya trae `ScreenCaptureAccess`, `CGDisplayCreateImage`, `CGWindowListCopyWindowInfo` y `CGEvent::location`; `objc2-app-kit/foundation/quartz-core` cubren AppKit, `NSSound`, `NSLocale`, `NSUserDefaults` y el radio de esquina.
5. **La fachada se completa por contrato, no por intuición**: se añade una prueba de paridad que nombra cada símbolo. Hoy `mock.rs` no compila el mismo contrato que Windows: le faltan 12 símbolos y `ThreadHotkey::spawn` devuelve `String` en vez de `HotkeyError`.
6. **Nada de no-ops que aparenten soporte**: cada capacidad se declara en `PlatformCapabilities` (o devuelve `Err` con mensaje de usuario) y la UI oculta o degrada lo que no existe.

---

## 1 · Punto de partida

### 1.1 La fachada hoy

| Pieza | Estado actual |
|---|---|
| `src/platform/mod.rs` | 40 líneas. `api` + `geometry` siempre; `windows` y su reexport con `#[cfg(windows)]`; `mock` en test o no Windows y reexport solo en no Windows (`mod.rs:19–27`). |
| `src/platform/api.rs` | Contrato portable: `SystemLanguage`, `ClipboardFormat`, `CivilTime`, `PlatformResult`, `RegistryHive`, `RegistryError`; reexporta `geometry`. |
| `src/platform/geometry.rs` | Matemática pura (`dpi_scale`, `client_pixels`, `non_client_size`, `plan_client_fit`, `region_radius_px`, `round_region`) con tests que dependen de `ui`. |
| `src/platform/mock.rs` | Backend no Windows **incompleto**: cubre portapapeles, tema, sonido, unidades, idioma, registro, layout, abrir app, cursor/pointer, hora local y `ThreadHotkey`, pero no `Instance`, `initialize`, `report`, `set_panel_no_activate`, `activate_for_keyboard`, `fit_client_size`, `round_window`, `request_rounded_corners`, `active_display`, `CaptureVisibility`, `open_keyboard_settings_without_window` ni `sync_compositor`. |
| `src/platform/windows/` | 16 módulos: `clipboard`, `dpi`, `folder`, `frame`, `hotkeys`, `input`, `lifecycle`, `locale`, `mod`, `naming`, `panel`, `registry`, `shell`, `sound`, `theme`, `window`. |
| `src/main.rs` | Gate maestro `#[cfg(windows)]` para casi todo el árbol (`main.rs:4–88`) y stub «Fase 1 solo admite Windows» (`main.rs:123`). |
| Suite vigente | La línea base XPLAT-00 registró **887 passed, 0 failed, 3 ignored**. `docs/plan.md` conserva cifras históricas (882). |

### 1.2 Qué aporta Rune (resumen de XPLAT-00)

| Área | Windows | Linux | macOS |
|---|---|---|---|
| UI, ventanas, render headless | sí | sí | sí |
| Overlays (`OverlaySpec`/`OverlayHandle`) | sí | X11, Wayland layer-shell, fallback XWayland/toplevel | NSPanel |
| Bandeja (`Tray`) | `Shell_NotifyIcon` | SNI + dbusmenu (necesita host) | `NSStatusItem` (hilo principal) |
| Diálogos de fichero | `IFileDialog` | portal FileChooser | `NSOpenPanel` |
| Drag-out | OLE | XDND / `wl_data_source` | `NSDraggingSource` |
| Atajos globales | `RegisterHotKey` | grabs X11 o portal GlobalShortcuts | Carbon `RegisterEventHotKey` |
| Instancia única | `rune::single_instance` | socket + D-Bus | bundle: siempre `true`; fuera de bundle, socket |
| Arranque al inicio | `rune::login_item` | XDG autostart | `SMAppService` (requiere bundle) |
| Portapapeles | sí | arboard X11 / wl-clipboard-rs | sí |
| `MessageDialog` | sí | zenity/kdialog | NSAlert |
| Exclusión de captura | `WDA_EXCLUDEFROMCAPTURE` | **se ignora** | `NSWindowSharingNone` |
| Posicionar ventana | sí | X11 sí; **Wayland no** | sí |

### 1.3 Principios del diseño

1. **Rune primero.** Si Rune ya lo expone, Capturador no lo reimplementa: se usa la API de Rune o se envuelve.
2. **Las fachadas son los únicos lugares con `cfg` de SO:** `src/platform/mod.rs` y la sub-fachada `src/platform/capture/mod.rs`. Los backends (`windows/`, `linux/`, `macos/`) no llevan `cfg(target_os)`. La elección X11/Wayland es **en tiempo de ejecución**, no una feature.
3. **Contrato completo y probado:** los tres backends exportan el mismo conjunto de nombres que hoy exporta Windows. Un test de paridad lo fija.
4. **Sin éxitos fingidos:** lo que no existe devuelve `Err` con mensaje ya redactado, o una capacidad `false` que la UI consulta antes.
5. **Nada nativo cruza la fachada:** `HWND`, XID, `NSView`, `wl_surface` se quedan dentro del backend.
6. **La lógica compartida se prueba con mocks en cualquier host:** geometría, `CaptureVisibility`, mapeo de formatos, planificación de atajos.

---

## 2 · Mapa de capacidades

Convención: **✅** implementación real; **◐** degradado documentado; **✋** se apoya en Rune; **⛔** `Err`/no-op honesto declarado.

### 2.1 Tipos del contrato (`api.rs`)

| Tipo | X11 | Wayland | macOS | Decisión |
|---|---|---|---|---|
| `SystemLanguage` | `LC_ALL`/`LANG` | igual | `NSLocale.languageCode`, fallback env | Compartido; el backend solo aporta la lectura. |
| `ClipboardFormat` | mapeo a MIME | mapeo a MIME | mapeo a UTI | Ampliar variantes si hace falta (`UriList`, `Utf8Text`); las `Dib*` quedan como Windows-only efectivo. |
| `CivilTime` | compartido | compartido | compartido | Entrada/salida de `local_time`. |
| `PlatformResult<T>` | compartido | compartido | compartido | Sigue siendo `Result<T, String>`; se reevalúa un error tipado cuando haya más de un backend real. |
| `RegistryHive` / `RegistryError` | `Unsupported` | `Unsupported` | `CurrentUser` → `NSUserDefaults`; `LocalMachine` → `Unsupported` | Linux no finge registro; macOS tiene equivalente parcial. |

Las funciones puras `dpi_scale`, `client_pixels`, `non_client_size`, `plan_client_fit`, `region_radius_px` y `round_region` no tienen backend: viven en `geometry.rs` y se prueban igual en los tres SO. `plan_client_fit` solo lo consume el backend Windows para corregir el marco teórico de Rune; en Linux/macOS se conserva como matemática probada y `fit_client_size` no la usa.

### 2.2 Ciclo de vida

| Símbolo | X11 | Wayland | macOS | Reutiliza / decisión |
|---|---|---|---|---|
| `Instance` | struct sin handle; `Drop` no-op | igual | igual | Tipo propio por backend; el mutex Win32 se queda en Windows. |
| `initialize()` | `rune::single_instance(ID)`; `false` → `Err("Capturador ya está abierto.")` | igual | igual | ✋ Rune. `ID = com.capturador.Capturador`. |
| `report(&str)` | `rune::MessageDialog::info(...).title("Capturador").show()`; si el diálogo no es soportado, `eprintln!` | igual | igual (NSAlert) | ✋ Rune; `MessageBoxW` se queda en Windows. |

### 2.3 Ventana, foco, DPI y silueta

| Símbolo | X11 | Wayland | macOS | Reutiliza / decisión |
|---|---|---|---|---|
| `active_display()` | `DisplayTarget::UnderPointer` | igual (Rune degrada a última output, ventana enfocada o primaria) | igual | ✋ Se evita duplicar el mapeo `NativeDisplayId`; `MonitorFromWindow` se queda en Windows. |
| `CaptureVisibility` (+ `hide_windows`, `restore`, `restore_if`) | Lógica genérica en `api.rs` + `X11Host` (token `_NET_ACTIVE_WINDOW`) | `WaylandHost` (token `None`) | `MacHost` (token PID frontal + `NSWorkspace`) | Se mueve la máquina de estados a `api.rs` con un trait `CaptureHost`; el backend solo aporta `foreground`, `hide` y `show`. |
| `cursor_position()` | `x11rb QueryPointer` sobre root | `None` | `CGEvent::location()` (puntos, origen superior izquierdo) | Wayland no tiene observación global: honesto. |
| `pointer_over_window()` | cursor + `window.placement()` | `false` | cursor×`scale` + `window.placement()` | ✋ `placement()` es de Rune. |
| `fit_client_size()` | no-op `Ok(())` | no-op | no-op | La corrección es del defecto Win32 de Rune (`AdjustWindowRectExForDpi` teórico); fuera de Windows el tamaño interior manda. |
| `round_window()` | máscara Shape con rect redondeado (x11rb) en F3 | no-op: el contenido transparente ya dibuja la tarjeta | `contentView.layer.cornerRadius` (objc2-quartz-core) o `MacWindowOptions::corner_radius` al crear | X11 sí; Wayland no tiene recorte de servidor; macOS nativo. |
| `request_rounded_corners()` | no-op `Ok(())` | no-op | no-op | Solo tiene sentido con DWM. |
| `sync_compositor()` | `x11rb` sync (round-trip) | no-op (commit/frame callback) | no-op (orderOut inmediato); `CATransaction::flush` solo si hace falta | Best effort documentado; nunca bloquea la captura más de un round-trip. |
| `set_panel_no_activate()` | `WM_HINTS.input=false` + `_NET_WM_STATE_SKIP_TASKBAR`/`ABOVE`; al hacer clic se revierte | no-op: decide el compositor | no-op: el `NSPanel` ya se crea `nonactivating_panel` | En X11 se implementa con x11rb; macOS por opción de creación; Wayland por token de activación. |
| `activate_for_keyboard()` | `WM_HINTS.input=true` + `XSetInputFocus` + `_NET_ACTIVE_WINDOW` | `window.focus()` si hay token; si no, `Err` | `window.focus()` + `NSApp.activate` best effort | Wayland no garantiza foco sin token. |

### 2.4 Portapapeles, atajos y entrada

| Símbolo | X11 | Wayland | macOS | Reutiliza / decisión |
|---|---|---|---|---|
| `ClipboardOwner` | owner opaco sin HWND | igual | igual | El worker de `ui/clipboard_output.rs` no tiene `Tx`: no se puede usar la API de portapapeles de Rune (ligada a UI). |
| `ClipboardBlock` | `Vec<u8>` | igual | igual | Ya existe en `mock.rs`. |
| `with_clipboard_owner` | ejecuta el callback con el owner | igual | igual | En Windows conserva la ventana oculta y la semántica `HGLOBAL`. |
| `clipboard_sequence` | `0` (X11 no tiene contador) | `0` | `NSPasteboard.changeCount` si se implementa; si no `0` | La guarda de carrera es best effort fuera de Windows. |
| `ClipboardOwner::publish` | `arboard` (X11) / `wl-clipboard-rs` (Wayland): `image/png`, `text/uri-list`, `text/plain;charset=utf-8` | igual | `arboard`/`NSPasteboard`: `public.png`, file URLs, UTF-8 | `CF_DIB`/`CF_DIBV5`: si hay PNG en el mismo lote se omiten; si no, se convierte a PNG. `PreferredDropEffect`, marcas de nube/historial: no-op documentado. |
| `HotkeyError` | variantes Windows + `Unsupported` | igual | igual | **Se mueve a `api.rs`**: hoy `mock` devuelve `String` y rompería `hotkey_host.rs`. |
| `ThreadHotkey::spawn` | `Err(Unsupported)` | igual | igual | ✋ Rune cubre el atajo de ventana con `AppHandle::register_shortcut`. El host de hilo solo existe para Impr Pant desnudo en Win32; `Chord::needs_thread_hotkey` devolverá `false` fuera de Windows. |
| `ThreadHotkey::stop` | no-op | no-op | no-op | Idempotente como el real. |
| `active_layout_char()` | `None` hasta F7 (opción: `xkbcommon-dl 0.4.2`, ya en lock) | `None` | `None` hasta F7 (TIS de Carbon/AppKit) | `ToUnicodeEx` se queda en Windows; el aviso de AltGr es solo Windows por ahora. |

### 2.5 Servicios del sistema

| Símbolo | X11 | Wayland | macOS | Reutiliza / decisión |
|---|---|---|---|---|
| `system_theme_dark(fallback)` | `fallback` | `fallback` | `fallback` | ✋ Rune ya lee GSettings/portal y `NSAppearance`; no se duplica. |
| `apps_use_light_theme_is_dark` | no se exporta | no se exporta | no se exporta | Windows-only (el contrato no lo exige). |
| `play_sound(wav)` | `paplay -` → `pw-play -` → `aplay -q -`; si no hay reproductor, silencio | igual | `NSSound` con `NSData` (objc2-app-kit/foundation) | Sin crate de audio; jamás bloquea ni cambia el resultado de la captura. |
| `logical_drives()` | `/`, `$HOME`, `/mnt`, `/media`, `/run/media` existentes | igual | `/` + entradas de `/Volumes` | Solo lo usa `folder_picker` (hoy módulo de test); se implementa honesto igualmente. |
| `system_ui_language()` | `LC_ALL`/`LANG` (ya en mock) | igual | `NSLocale` → español/otro; fallback env | Una sola regla: primario `es` → `Spanish`. |
| `local_time(utc)` | civil UTC → epoch (algoritmo puro) → `libc::localtime_r` | igual | igual | `libc 0.2.191` ya está en el lock; sin crate de zonas horarias. |
| `read_hkcu_string` / `RegistryKey` | `Unsupported` en todas las operaciones | igual | `NSUserDefaults` (dominio `com.capturador.Capturador`, visible con `defaults`); `LocalMachine` → `Unsupported` | La UI que dependa de registro se oculta en Linux (Impr Pant, tema por registro). |
| `open_keyboard_settings_without_window()` | `Err("Los ajustes de teclado no tienen una página única en Linux")` | igual | `open "x-apple.systempreferences:com.apple.Keyboard-Settings.extension"` | Solo Windows tiene `ms-settings:easeofaccess-keyboard`. |
| `open_in_default_app(path)` | `xdg-open <path>` | igual | `open <path>` | Subproceso corto; error si el comando falta. |
| `diag_mark_external(&str)` | no-op (o `eprintln!` con `CAPTURADOR_DIAG=1`) | igual | igual | El subclass Win32 de `panel_click_diag` no se porta; F7 puede añadir logging portable. |
| `startup` (`login_item`) | ✋ `rune::set_login_item` | igual | ✋ `rune::set_login_item` (bundle) | `startup.rs` pasa a llamar a la fachada; el registro `Run` se queda en Windows. |

### 2.6 Captura

| Símbolo | X11 | Wayland | macOS | Reutiliza / decisión |
|---|---|---|---|---|
| `Region`, `CaptureMode`, `encode_capture_png` | compartidos | compartidos | compartidos | XPLAT-02: contrato portable en `platform/capture/mod.rs`; píxeles y PNG puros. |
| `capture(mode)` | `x11rb GetImage` de root + RandR/EWMH | portal `org.freedesktop.portal.Screenshot` (zbus) | `CGDisplayCreateImage` + `CGWindowListCreateImage`/`Info` | Rune no tiene API de captura de escritorio en ningún SO. |
| `select_region()` | `OverlaySpec` X11 (override-redirect) con frame congelado | portal interactivo (o `OverlaySpec` layer-shell en F7) | `OverlaySpec` NSPanel con frame congelado | ✋ `OverlaySpec` es la pieza que evita portar a mano el overlay Win32. |
| `diag_mark_external(&str)` | no-op | no-op | no-op | Igual que en 2.5. |

**Degradación por modo de captura:**

| Modo | X11 | Wayland | macOS |
|---|---|---|---|
| `Region` | ✅ overlay propio | ◐ portal interactivo (F4) / overlay layer-shell (F7) | ✅ overlay propio |
| `Window` | ✅ picker EWMH | ⛔ `Err` honesto: no hay lista de ventanas | ✅ `CGWindowList` |
| `Monitor` | ✅ RandR | ◐ portal entrega el escritorio completo, no el monitor elegido | ✅ `CGGetActiveDisplayList` |
| `Primary` | ✅ RandR primario | ◐ igual que Monitor | ✅ `CGMainDisplayID` |
| `Desktop` | ✅ root completo | ✅ portal | ✅ unión de displays |

### 2.7 Capacidades declaradas

Se añade a `api.rs` una estructura constante por backend, consultada por la UI antes de ofrecer acciones:

```rust
pub struct PlatformCapabilities {
    pub capture: bool,
    pub window_capture: bool,
    pub capture_exclusion: bool,
    pub global_pointer: bool,
    pub printscreen_setup: bool,
    pub panel_no_activate: bool,
    pub tray: bool,
    pub login_item: bool,
    pub clipboard: bool,
    pub registry: bool,
}
pub fn capabilities() -> PlatformCapabilities;
```

| Capacidad | Windows | Linux X11 | Linux Wayland | macOS |
|---|---|---|---|---|
| `capture` | ✅ | ✅ | ✅ (portal) | ✅ (TCC) |
| `window_capture` | ✅ | ✅ | ⛔ | ✅ |
| `capture_exclusion` | ✅ | ⛔ | ⛔ | ✅ best effort |
| `global_pointer` | ✅ | ✅ | ⛔ | ✅ |
| `printscreen_setup` | ✅ | ⛔ | ⛔ | ⛔ |
| `panel_no_activate` | ✅ | ✅ (hints) | ⛔ | ✅ |
| `tray` | ✅ | ✅ con host SNI | ✅ con host SNI | ✅ |
| `login_item` | ✅ | ✅ XDG | ✅ XDG | ✅ en bundle |
| `clipboard` | ✅ | ✅ | ✅ | ✅ |
| `registry` | ✅ | ⛔ | ⛔ | ◐ NSUserDefaults |

Regla de UI: una capacidad falsa **oculta o deshabilita** el control con un texto breve; nunca deja un botón que falle al pulsarlo.

---

## 3 · Estructura de archivos

### 3.1 Árbol propuesto

```text
src/platform/
├── mod.rs                    # elige backend y reexporta; con capture/mod.rs, único sitio con cfg de SO
├── api.rs                    # contrato portable (tipos, HotkeyError, CaptureVisibility<H>, capabilities)
├── geometry.rs               # puro (sin cambios)
├── mock.rs                   # host no soportado + dobles de prueba; completa el contrato
├── windows/                  # se queda como está (16 módulos)
├── capture/                  # sub-fachada de captura (XPLAT-02)
│   ├── mod.rs                # contrato: Region, CaptureMode, capture, select_region, dispatch cfg
│   ├── geometry.rs           # puro
│   ├── pixels.rs             # puro
│   ├── limits.rs             # puro
│   ├── overlay.rs            # puente OverlaySpec <-> worker de captura (canal)
│   ├── windows/              # XPLAT-02: overlay, modes, picker, gdi, win32
│   ├── linux/
│   │   ├── mod.rs
│   │   ├── x11.rs            # GetImage, RandR, EWMH
│   │   └── wayland.rs        # portal zbus
│   └── macos/
│       ├── mod.rs
│       ├── screen.rs         # CGDisplayCreateImage, monitores, TCC
│       ├── windows.rs        # CGWindowList
│       └── overlay.rs        # OverlaySpec NSPanel
├── linux/
│   ├── mod.rs                # reexporta; elige X11/Wayland en runtime (XDG_SESSION_TYPE/WAYLAND_DISPLAY)
│   ├── lifecycle.rs          # Instance, initialize, report
│   ├── window.rs             # active_display, CaptureVisibility hooks, cursor, pointer
│   ├── dpi.rs                # fit_client_size no-op
│   ├── frame.rs              # round_window, request_rounded_corners, sync_compositor
│   ├── panel.rs              # set_panel_no_activate, activate_for_keyboard
│   ├── clipboard.rs          # owner opaco + formatos MIME (arboard / wl-clipboard-rs)
│   ├── hotkeys.rs            # ThreadHotkey::Unsupported; Rune para el atajo de ventana
│   ├── sound.rs              # paplay/pw-play/aplay
│   ├── shell.rs              # xdg-open, ajustes
│   ├── locale.rs             # LC_ALL/LANG
│   ├── naming.rs             # libc localtime_r
│   ├── folder.rs             # unidades
│   ├── input.rs              # layout char (None hasta F7)
│   ├── desktop.rs            # login item (Rune) y tema (Rune)
│   ├── x11/
│   │   ├── mod.rs
│   │   ├── connection.rs     # conexión x11rb perezosa compartida + sync
│   │   ├── pointer.rs        # QueryPointer, foco, panel hints
│   │   └── shape.rs         # máscara redondeada
│   └── wayland/
│       ├── mod.rs
│       └── portal.rs         # zbus: Screenshot (y GlobalShortcuts solo si Rune no basta)
└── macos/
    ├── mod.rs
    ├── lifecycle.rs
    ├── window.rs
    ├── dpi.rs
    ├── frame.rs
    ├── panel.rs
    ├── clipboard.rs
    ├── hotkeys.rs
    ├── sound.rs
    ├── shell.rs
    ├── locale.rs
    ├── naming.rs
    ├── folder.rs
    ├── input.rs
    └── registry.rs           # NSUserDefaults
```

**Continuidad con XPLAT-02 §3.1:** se mantiene `platform/capture/` como sub-fachada con un backend por SO (`windows/`, `linux/`, `macos/`). Las dos únicas fachadas con `cfg` de SO son `platform/mod.rs` y `platform/capture/mod.rs`; ambas son `mod.rs`. Los backends de captura no llevan `cfg` de SO: `capture/mod.rs` elige y reexporta los ítems (`capture`, `select_region`, `CaptureMode`, `Region`, `diag_mark_external`), nunca el módulo.

### 3.2 Reglas de la fachada

1. Dentro de `src/platform`, solo `platform/mod.rs` y `platform/capture/mod.rs` llevan `cfg` de SO; los backends no lo llevan. En el resto del crate, los `cfg` de SO existentes se retiran en F7 o quedan justificados como hojas Windows-only (`printscreen*`, `panel_click_diag`).
2. Ningún backend importa `windows_sys` si no es el Windows; ningún backend importa `x11rb` fuera de `linux`; ningún backend importa `objc2`/`core-graphics` fuera de `macos`.
3. `api.rs` no importa ningún crate nativo: solo `rune::{WindowHandle, DisplayTarget, Shortcut...}` y `std`.
4. Cada backend exporta exactamente el mismo conjunto de nombres. `mock` también. Durante F2–F4, `platform/mod.rs` mapea macOS a `mock`; F5 introduce el backend `macos`.
5. La elección X11/Wayland es runtime (`XDG_SESSION_TYPE`, `WAYLAND_DISPLAY`), no una feature de Cargo: los dos caminos compilan juntos en Linux y las pruebas pueden forzar la decisión con una variable de entorno interna (`CAPTURADOR_TEST_SESSION=x11|wayland`).

### 3.3 `main.rs`: retirada progresiva del gate

| Etapa | Fase | Se quita el gate de | Sigue gateado | Criterio de salida |
|---|---|---|---|---|
| 0 | F2-pre | `mod platform` (pasa a compilarse siempre; `#[allow(unsafe_code)]` se mantiene) | todo lo demás | La suite de `platform::` corre en los tres SO con `mock`/backend. |
| 1 | F2 | `hotkeys`, `batch`, `combine`, `i18n`, `naming`, `preferences`, `sound`, `history`, `history_runtime`, `gallery`, `pin`, `screenshots`, `panel_state`, `panel_view`, `panel_theme`, `panel_thumbs`, `settings_texts`, `tray_runtime` | `ui`, `toast`, `settings`, `settings_view`, `pin_runtime`, `panel_activation`, `hotkey_host`, `clipboard`, `icons`, `capture`, `printscreen*`, `startup`, `panel_click_diag` | `cargo check` en Linux/macOS y `cargo test` en Ubuntu con backend Linux. |
| 2 | F2 | `ui`, `toast`, `settings`, `settings_view`, `pin_runtime`, `panel_activation`, `hotkey_host`, `clipboard`, `icons` | `capture`, `printscreen*`, `startup`, `panel_click_diag` | La app arranca en Linux X11: panel, bandeja y Ajustes. |
| 3 | F3 | `capture` (con la migración XPLAT-02) | `printscreen*`, `startup`, `panel_click_diag` | Captura X11 bajo Xvfb y manual. |
| 4 | F4 | nada nuevo de `cfg` (el backend Wayland vive dentro de `linux`) | igual | Portal probado manualmente. |
| 5 | F5 | los módulos que macOS implemente | `printscreen*`, `panel_click_diag` (Windows-only) | CI macOS en verde. |
| 6 | F7 | `startup` (fachada), `panel_click_diag` (se mueve a `windows/` o queda Windows-only de hoja) | `printscreen`, `printscreen_setup` (feature Windows) | `main.rs` sin gate salvo `windows_subsystem` y, como mucho, dos módulos Windows-only. |
| 7 | F8 | — | — | Un solo `fn main()` con ramas de plataforma dentro de la fachada. |

Regla: no se retira un gate hasta que el módulo compile contra el backend nuevo **y** sus tests corran en ese SO o se marquen `#[ignore]` con motivo. Nunca se deja un módulo compilando contra `mock` en producción.

---

## 4 · Dependencias

### 4.1 Crates

Todas las versiones citadas están ya en `Cargo.lock` (2026-12-11) a través de Rune: se declaran como dependencias directas por target, sin subir versiones.

| SO | Crate | Versión en lock | Licencia | Para qué | Por qué Rune no lo cubre | Alternativa descartada |
|---|---|---|---|---|---|---|
| Linux | `x11rb` | 0.13.2 | MIT/Apache-2.0 | `GetImage`, RandR, EWMH, Shape, QueryPointer, foco, `WM_HINTS` (`features = ["randr", "shape"]`) | Rune no expone captura de escritorio, lista de ventanas ni máscara Shape | `xcap`/`screenshots`: duplican Rune, sin overlay; `x11` (libx11): FFI más insegura |
| Linux | `zbus` | 5.19.0 | MIT | portal `Screenshot` (y `GlobalShortcuts` solo si Rune no bastara) | Rune usa D-Bus internamente pero no expone el portal de captura | `ashpd` (MIT): se adopta si el cliente portal crece; hoy zbus ya está |
| Linux/macOS | `arboard` | 3.7.0 | MIT/Apache-2.0 | publicar el portapapeles desde el worker en X11/macOS | La API de portapapeles de Rune está ligada al hilo de UI y el worker no tiene `Tx` | `NSPasteboard`/`x11rb` a mano: más FFI para lo mismo |
| Linux Wayland | `wl-clipboard-rs` | 0.9.5 | MIT/Apache-2.0 | portapapeles nativo en Wayland | ídem | `arboard` sobre XWayland: depende del puente X11 |
| Linux/macOS | `libc` | 0.2.191 | MIT/Apache-2.0 | `localtime_r` | Rune no expone conversión de hora local | `chrono`/`time`: más peso para una función |
| macOS | `core-graphics` | 0.23.2 | MIT/Apache-2.0 | `ScreenCaptureAccess`, `CGDisplayCreateImage`, `CGWindowList*`, `CGEvent::location` | Rune no captura la pantalla | `screenshots`/`xcap`; `objc2-screen-capture-kit` (se deja para F7 si hace falta) |
| macOS | `objc2` + `objc2-app-kit` + `objc2-foundation` + `objc2-quartz-core` | 0.6.5 / 0.3.2 / 0.3.2 / 0.3.2 | MIT | NSPanel/NSWindow, NSLocale, NSSound, NSUserDefaults, NSEvent, radio de esquina | Rune encapsula AppKit en su capa interna y no lo expone | `cocoa` (sin mantenimiento); `core-foundation` solo para CFPreferences |
| macOS | `core-foundation` | 0.9.4 | MIT/Apache-2.0 | CFString/CFPreferences si `NSUserDefaults` no basta | ídem | — |

No se añade ningún crate de audio, portapapeles, atajos, diálogos, bandeja, drag-out, instancia única ni arranque: Rune ya los cubre o se resuelven con `std::process::Command`/AppKit.

### 4.2 Librerías y paquetes del sistema

| SO | Compilar | Ejecutar |
|---|---|---|
| Linux | `pkg-config`, `libxkbcommon-dev`, `libwayland-dev` (los mismos de `XPLAT-01-ci.md`); no hacen falta cabeceras de X11 con x11rb | `libxkbcommon0`, `libwayland-client0`, `libxcb1` (si Rune activa `dl-libxcb`), `libvulkan1` + driver Vulkan (Mesa RADV/ANV; lavapipe en CI), `dbus`, `xdg-desktop-portal` + backend (GTK/KDE) para captura/diálogos/atajos Wayland, host StatusNotifier para la bandeja (GNOME requiere extensión), `zenity` o `kdialog` para `MessageDialog`, un reproductor de audio (`paplay`/`pw-play`/`aplay`), `xdg-utils` (`xdg-open`) |
| macOS | Xcode Command Line Tools (SDK + `cc`/`clang` para build scripts de `psm`/`blake3`) | Nada extra: frameworks del sistema. Screen Recording (TCC) se concede en Ajustes del Sistema y puede exigir reiniciar la app. Para notarizar: Developer ID + `notarytool` (cuenta Apple del usuario). |

### 4.3 Dependencias descartadas

- **`global-hotkey`**: Rune ya tiene `register_shortcut` en los tres SO; añadir otra bomba de mensajes sería un conflicto de registros.
- **`rfd`**: Rune ya expone `FileDialogOptions` y el backend nativo por SO.
- **`arboard` directo en Windows**: Rune ya lo usa; en no-Windows sí se declara porque el worker de portapapeles no tiene `Tx`.
- **`rodio`/`cpal`**: un WAV de 30 ms no justifica un grafo de audio; subproceso en Linux y `NSSound` en macOS.
- **`chrono`/`time`**: `localtime_r` con `libc` cubre la conversión pedida.
- **`ashpd`**: se pospone; `zbus` ya está y el portal de captura es una llamada pequeña.

---

## 5 · Plan por fases

### F2 · Shell Linux

**Objetivo:** la app arranca en Linux (X11 real; Wayland bajo XWayland o toplevel) con panel, bandeja, Ajustes, tema, sonido, instancia única y atajos; la captura puede devolver `Err` honesto.

**Entregables**
- `platform/linux/{mod,lifecycle,window,dpi,frame,panel,sound,shell,locale,naming,folder,input,hotkeys,desktop}.rs`.
- `mock.rs` completo y con la misma superficie que el backend Linux (incluido `HotkeyError`).
- `PlatformCapabilities` en `api.rs` y `capabilities()` en cada backend.
- `main.rs`: etapas 0–2 de §3.3.
- `ui/window.rs`: las opciones nativas se construyen para los tres SO y Rune ignora las ajenas (`macos_window`, `windows_window` existen en todos los targets y están documentadas como ignoradas); no se añade `cfg` a `ui`.
- `hotkey_host.rs`: `Chord::needs_thread_hotkey()` → `false` fuera de Windows.
- Sonido no Windows implementado (subproceso) y `src/sound.rs` compilando en todos los SO.

**Aceptación (suite/CI)**
- `cargo test --locked` en Windows sigue ≥ 887 passed / 3 ignored.
- `cargo test --locked` en Ubuntu (Xvfb + lavapipe) pasa con el backend Linux; `cargo check` en macOS pasa con `mock`/backend macOS aún mínimo.
- Test nuevo `platform_contract_parity`: una referencia a cada símbolo de la fachada compila en los tres backends y en `mock`.
- Test nuevo `capture_visibility_restores_only_when_foreground_is_unchanged` con un `FakeCaptureHost`.
- La app abre en X11, la bandeja aparece con host SNI, la segunda instancia sale con «Capturador ya está abierto» y los atajos de ventana se registran con Rune.

**Validación física (usuario):** sesión X11 real (GNOME/KDE/XFCE), DPI 100/150/175 %, bandeja tras reiniciar el shell, sonido audible, foco del panel al hacer clic. En Wayland: arranque sin pánico y degradaciones visibles (posición, foco).

**Criterio de salida:** Linux es un host de primera clase para todo menos captura; el stub de `main.rs` desaparece.

### F3 · Captura X11

**Objetivo:** los cinco modos de captura funcionan en X11 con overlay propio y selección de región.

**Entregables**
- `platform/linux/x11/{connection,pointer,shape}.rs` y `platform/capture/linux/{mod,x11}.rs`; el puente del overlay en `platform/capture/overlay.rs`.
- Migración XPLAT-02 de `capture.rs`/`capture_modes.rs` a `platform/capture/windows/` (si no está hecha en F1/F6) y contrato portable en `platform/capture/mod.rs`.
- Overlay de selección con `OverlaySpec` (`KeyPolicy::OnDemand`, `OverlayInput::Regions`, `exclude_from_capture` best effort) y frame congelado.
- Picker de ventana EWMH (`_NET_CLIENT_LIST`, `_NET_WM_WINDOW_TYPE`, `_NET_WM_PID`, `_NET_FRAME_EXTENTS`).
- `CaptureVisibility` X11 + `sync_compositor` (`XSync`).
- `round_window` con Shape; `set_panel_no_activate`/`activate_for_keyboard` con hints X11.

**Aceptación (suite/CI)**
- Los 105 tests de captura de XPLAT-02 corren en Linux (geometría, píxeles, PNG, límites).
- Test de integración Xvfb: arrancar un servidor X 1280×1024, pintar una ventana de color conocido, capturar `Desktop`/`Monitor`/`Region` programática (sin overlay interactivo) y comprobar dimensiones y píxeles.
- Test EWMH: crear una ventana con nombre y PID conocido; el picker la lista y excluye la propia.
- `select_region()` sin display devuelve `Err`, no pánico.
- `cargo clippy`/`cargo check` sin `windows_sys` en `linux/`.

**Validación física (usuario):** cinco modos en X11 real, multi-monitor, DPI mixto, Escape, panel/HUD/aviso fuera de la captura (ocultados), resultado al portapapeles y a la galería.

**Criterio de salida:** X11 captura y selecciona; Wayland sigue devolviendo `Err` con mensaje claro.

### F4 · Wayland

**Objetivo:** la app funciona en una sesión Wayland con las degradaciones documentadas; la captura de región usa el portal.

**Entregables**
- `platform/linux/wayland/{portal,capture}.rs`: `org.freedesktop.portal.Screenshot` con `interactive=true` para `Region` y `false` para `Desktop`/`Monitor`/`Primary`; lectura del URI devuelto, copia a un temporal propio y limpieza.
- Detección de sesión y selección runtime X11/Wayland.
- `window_capture` → `Err` con texto de usuario; `pointer_over_window`/`cursor_position` → `None/false`.
- Atajos: Rune portal GlobalShortcuts (puede pedir permiso y no garantiza el trigger); bandeja SNI si hay host; `login_item` XDG.
- HUD y aviso como overlays layer-shell cuando el compositor lo soporte (GNOME sin layer-shell: toplevel degradado).
- Panel: toplevel; se documenta que la posición la decide el compositor.

**Aceptación (suite/CI)**
- Tests puros del cliente portal: construcción de opciones, parseo de URI, nombre de temporal, limpieza y errores (sin D-Bus real).
- `cargo test` en Ubuntu pasa; los tests que requieren portal/DBus se marcan `#[ignore]` con motivo.
- Compila con y sin `WAYLAND_DISPLAY` sin `cfg` nuevos.

**Validación física (usuario):** GNOME Wayland, KDE Wayland y sway/wlroots: captura de región (portal), guardado, atajos con consentimiento, bandeja (si hay host), panel visible y sin posición garantizada. Documentar cada degradación.

**Criterio de salida:** Wayland es usable con limitaciones explícitas; ninguna acción promete lo que el portal no da.

### F5 · macOS

**Objetivo:** la app completa funciona en macOS, desde el arranque hasta la captura, con permisos TCC y empaquetado de desarrollo.

**Entregables**
- `platform/macos/*` completo (§3.1) y `platform/capture/macos/{mod,screen,windows,overlay}.rs`.
- `Panel` como `NSPanel` no-activante + `App::accessory`; bandeja en el hilo principal; atajos Carbon de Rune con defaults sin Impr Pant.
- TCC: `ScreenCaptureAccess::preflight()`; si falta, `request()` y mensaje honesto («Concede Grabación de pantalla en Ajustes del Sistema y reabre Capturador»).
- Captura: displays con `CGDisplayCreateImage`, unión de escritorio, ventana con `CGWindowListCreateImage`, overlay `OverlaySpec` NSPanel.
- Exclusión: `set_exclude_from_capture(true)` para panel/HUD/aviso/galería/pin; Ajustes no excluida; además filtrar `window_number()` en la captura.
- `registry.rs` con `NSUserDefaults`; `system_ui_language` con `NSLocale`; `local_time` con `libc`; `sound` con `NSSound`; `open_in_default_app` con `open`; `logical_drives` con `/Volumes`.
- `scripts/mac-app` de desarrollo (bundle `LSUIElement=true`, `CFBundleIdentifier=com.capturador.Capturador`, `LSMinimumSystemVersion=13.0`).

**Aceptación (suite/CI)**
- `cargo check` y `cargo test` en `macos-latest` (tests headless con Metal; sin TCC).
- Tests puros: conversión puntos→píxeles por display, unión de displays, filtro de ventanas propias, mapeo de formatos de portapapeles, `NSUserDefaults` con una suite de prueba aislada.
- Los tests que exigen permiso de captura o sesión gráfica real quedan `#[ignore]` con motivo.

**Validación física (usuario, Mac):** panel/pin/aviso/galería/Ajustes; captura con permiso concedido y denegado; Retina y DPI mixto; portapapeles a Preview/Finder; drag-out; bandeja; atajos; login item desde el bundle; segunda instancia.

**Criterio de salida:** macOS compila, la suite headless pasa y la validación física queda registrada como pendiente o hecha por el usuario, sin marcarla como cerrada por CI.

### F6 · (no cubierta aquí)

Se asume que F6 del plan general es la migración de la captura Windows a `platform::capture` (XPLAT-02) y el CI real de los tres SO. F7 depende de ella. Si F6 no está hecha, F3 la ejecuta antes de escribir el backend X11.

### F7 · Paridad de funciones

**Objetivo:** cada fila del mapa de §2 queda en ✅, ◐ documentado o ⛔ honesto; no queda ningún «lo hace pero no lo dice».

**Entregables**
- Portapapeles completo: formatos MIME/UTI, lista de archivos, secuencia best effort, marcadores Windows no-op.
- Drag-out de galería/aviso en Linux y macOS (Rune ya lo soporta; solo hay que verificar la superficie).
- Diálogos de fichero, bandeja con menú completo, notificaciones/power events si aplica.
- `round_window` Shape X11; radio macOS definitivo; transparencia Wayland.
- `active_layout_char` (xkbcommon-dl en X11; TIS en macOS) si el aviso de AltGr se mantiene; si no, se documenta como Windows-only.
- `panel_click_diag` portable (logging) o Windows-only declarado.
- Atajos por defecto por SO: Windows sin cambios; Linux `Print` (Rune permite teclas desnudas F1–F24/Print Screen) con fallback `Ctrl+Alt+C`; macOS `Cmd+Shift+1` de captura, `Cmd+Shift+2` de sesión, `Cmd+Shift+6` de finalizar, `Ctrl+S` local. Las tarjetas de Impr Pant de Ajustes se ocultan fuera de Windows con `capabilities().printscreen_setup`.
- Textos ES/EN honestos por plataforma (una sola clave con detalle por SO, no textos que digan «Windows» en Linux/macOS).

**Aceptación**
- Matriz de capacidades con cada fila clasificada y enlazada a su test o a su nota manual.
- `cargo test --locked` en los tres SO.
- `cargo check` sin `cfg` de SO fuera de `platform/mod.rs` (grep en CI: `cfg(target_os` solo en `src/platform/mod.rs`; `cfg(windows)` solo en `main.rs` para módulos Windows-only y en sus hojas).
- Ningún `Ok(())` de mentira: test que recorre la lista de funciones «no soportadas» y comprueba que devuelven `Err` o capacidad `false`.

**Validación física:** matriz completa por SO (usuario).

### F8 · Empaquetado

**Objetivo:** artefactos instalables y reproducibles por SO.

**Entregables**
- **Linux:** `.deb` (y AppImage opcional) con binario, `.desktop` (`Exec=capturador`, `Icon=capturador`, `StartupWMClass`, `DBusActivatable=true` si se publica el servicio), icono, AppStream, autostart opcional, dependencias de runtime documentadas. Si se usa D-Bus: `dbus-1/services/com.capturador.Capturador.service`.
- **macOS:** `.app` firmado ad-hoc para desarrollo y `dmg`/`zip`; para release, Developer ID + hardened runtime + notarización (`notarytool` + `stapler`) con la cuenta Apple del usuario. `LSUIElement=true`, icono, `Info.plist` completo.
- **Windows:** instalador Inno actual, sin cambios funcionales; se verifica que el `main()` único sigue compilando.
- **CI de release:** matriz `windows-latest` / `ubuntu-22.04` / `macos-14` (arm64) (+ `macos-13` x64 si se quiere universal), tests y artefactos con checksums.

**Aceptación**
- Build reproducible en CI para los tres SO (artefactos con SHA-256).
- Instalar/desinstalar en Linux limpio (contenedor o VM) y macOS (bundle) sin privilegios de administrador para el uso normal.
- Documentación pública en inglés (README) y notas de release; documentación interna en español.

**Validación física (usuario):** firma/notarización macOS (necesita su certificado), instalación Linux en su distro/VM, instalador Windows sin regresión.

---

## 6 · Riesgos

| Riesgo | Zona | Qué no se puede probar en Windows | Mitigación / documentación |
|---|---|---|---|
| Permiso TCC de Grabación de pantalla | macOS | Todo: concesión, denegación, reinicio tras conceder | Preflight + request + mensaje; test manual en el Mac del usuario; nunca marcar como cerrado por CI. |
| Wayland no permite posicionar toplevels, ni exclusión, ni puntero global, ni lista de ventanas | Linux Wayland | Sí, todo | Capacidades `false` + degradaciones de §2.6; UI oculta; no prometer en README. |
| Foco del panel en X11 | Linux X11 | Sí: `WM_HINTS`, `_NET_ACTIVE_WINDOW`, WM distinto (GNOME/KDE/XFCE) | Implementar hints y probar en 2–3 WMs; si el WM ignora, documentar y ofrecer atajo de teclado. |
| Sin exclusión de captura en Linux | Linux | Sí | Ocultar propias ventanas antes de capturar + `XSync`; documentar que no es frontera de seguridad. |
| DPI y coordenadas | Los tres | Sí: Retina, DPI mixto, monitores con origen negativo | Frame por display con su escala; geometría pura + tests; probar 100/150/175 % y Retina. |
| Impr Pant ocupado o inexistente | Linux/macOS | Sí | Defaults por SO, alternativa configurable, error `Conflict` visible, tarjetas Windows ocultas. |
| Bandeja sin host (GNOME) | Linux | Sí | `capabilities().tray` puede ser true pero el icono solo aparece con host; la app sigue por atajo/panel; documentar extensión. |
| Hilos AppKit | macOS | Sí | `Tray`, diálogos y `NSSound` en el hilo principal; el resto por `handle.update`. |
| Portapapeles en Wayland/X11 | Linux | Sí | arboard X11 / wl-clipboard-rs Wayland; documentar que la persistencia al cerrar depende del gestor de portapapeles. |
| Registro / Impr Pant / tema | Linux | Sí | `Unsupported` + UI oculta; tema vía Rune. |
| Sonido ausente | Los tres | Sí | Silencio best effort; nunca afecta a la captura. |
| CI sin GPU/display | Linux/macOS | No aplica | Xvfb + lavapipe en Ubuntu; Metal en el runner macOS; tests de hardware `#[ignore]`. |
| Cross-check desde Windows | Windows | Ya roto en baseline (`psm`/`blake3`) | La validación cruzada es CI real, no `cargo check` local. |
| Firma / notarización | macOS | Sí | Requiere certificado y cuenta del usuario; F8 lo deja como validación manual. |

**Regla de honestidad documental:** ninguna fila ◐ o ⛔ se describe como «soportado» en README; se usa «funciona con el portal», «sin exclusión de captura en Linux», «sin Impr Pant en macOS».

---

## 7 · Pruebas

### 7.1 Cualquier host, con mocks y código puro

| Qué | Dónde | Cobertura |
|---|---|---|
| Geometría de DPI, cliente y región | `platform::geometry` | Ya existe; debe correr en los tres SO. |
| Recorte, canales, PNG, límites | `platform::capture::{geometry,pixels,limits}` (XPLAT-02) | Los 105 tests de captura. |
| `CaptureVisibility` | `api.rs` con `FakeCaptureHost` | Rollback, restore_if, foco sin cambios. |
| Contrato de la fachada | `platform_contract_parity` | Cada símbolo exportado en cada backend y `mock`. |
| Preferencias, i18n, textos de Ajustes, historial, lote, combinación, guardado | módulos puros | Sin tocar registro, portapapeles ni atajos reales. |
| Parseo y planificación de atajos | `hotkeys.rs` | `plan_reregistration`, colisiones, `Ctrl+S` reservado. |
| Plan/estado de Impr Pant | `printscreen.rs` con registro inyectado | No toca HKCU real en test. |
| Hora local | `naming` con epoch conocido | Mismo resultado en UTC fijo. |
| Formato de portapapeles | mapeo `ClipboardFormat` → MIME/UTI | Sin sistema real. |

### 7.2 CI

| Runner | Qué corre | Qué necesita |
|---|---|---|
| `windows-latest` | `cargo test --locked`, `cargo check --locked --tests`, `cargo check` | Estado actual. |
| `ubuntu-latest` | `cargo test --locked` + `cargo check` con backend Linux | `pkg-config`, `libxkbcommon-dev`, `libwayland-dev`, `xvfb`, `mesa-vulkan-drivers`, `dbus-run-session`; tests X11 bajo Xvfb; los que requieren portal/sesión real se `#[ignore]`. |
| `macos-latest` | `cargo test --locked` + `cargo check` con backend macOS | Metal del runner; sin TCC ni sesión gráfica interactiva. |

### 7.3 Hardware real (matriz manual)

| Función | Windows | Linux | macOS | Quién valida |
|---|---|---|---|---|
| Captura región/ventana/monitor/primario/escritorio | ✅ actual | X11 real / Wayland portal | ✅ con TCC | Usuario (Windows/Mac) + VM Linux |
| Exclusión de ventanas propias | ✅ | ⛔ (ocultar) | ✅ best effort | Usuario |
| Panel sin foco / activación por teclado | ✅ | X11 | ✅ NSPanel | Usuario |
| Atajos globales | ✅ | X11/portal | Carbon | Usuario |
| Bandeja | ✅ | Host SNI | ✅ | Usuario |
| Portapapeles entre apps | ✅ | X11/Wayland | ✅ | Usuario |
| Drag-out a gestor de archivos | ✅ | ✅/◐ | ✅ | Usuario |
| Sonido | ✅ | ◐ | ✅ | Usuario |
| DPI/Retina/multi-monitor | ✅ | ✅ | ✅ | Usuario |
| Permisos (TCC) | n/a | n/a | ✅ | Usuario |
| Login item / segunda instancia | ✅ | ✅ | ✅ bundle | Usuario |

### 7.4 Pruebas que se añaden por fase

- **F2:** paridad de contrato; `CaptureVisibility` con `FakeCaptureHost`; `HotkeyError` único; `capabilities()` por backend; `main.rs` sin stub en Linux.
- **F3:** captura Xvfb; EWMH; Shape; `select_region` sin display.
- **F4:** parseo de URI del portal; opciones; limpieza de temporal; sesión no Wayland no toca zbus.
- **F5:** conversión puntos/píxeles; unión de displays; filtro de ventanas propias; `NSUserDefaults` aislado.
- **F7:** matriz de capacidades y «ningún no-op mentiroso».
- **F8:** smoke de instalación por SO.

---

## 8 · Decisiones cerradas

1. **Rune es la base**: ventanas, overlays, bandeja, diálogos, drag-out, atajos de ventana, instancia única, login item, portapapeles en UI, `MessageDialog`, displays y headless no se reimplementan.
2. **Las fachadas son los únicos puntos de `cfg` de SO:** `platform/mod.rs` y `platform/capture/mod.rs` (más `Cargo.toml` y `windows_subsystem`). Los backends no llevan `cfg(target_os)`.
3. **X11/Wayland se elige en runtime** (`XDG_SESSION_TYPE`/`WAYLAND_DISPLAY`), sin feature nueva; en tests se fuerza con `CAPTURADOR_TEST_SESSION`.
4. **La captura vive en `platform/capture/`** con subcarpetas `windows/`, `linux/` y `macos/` (XPLAT-02); el contrato portable y la geometría/píxeles/límites puros viven en esa misma sub-fachada. Se reexportan ítems, nunca el módulo `capture`, para no colisionar.
5. **`OverlaySpec` es el selector de región** en X11 y macOS (y opción layer-shell en Wayland); el overlay Win32 actual no se porta a mano. El worker de captura pide la selección a través de un `OverlayHandle` instalado al arrancar y espera un canal.
6. **El frame se captura antes de mostrar el overlay** y el overlay pinta el frame congelado: así no se fotografía a sí mismo.
7. **`fit_client_size`, `request_rounded_corners` son no-op fuera de Windows**; `round_window` es real en X11 (Shape) y macOS (layer/corner_radius) y no-op en Wayland.
8. **`sync_compositor`**: `XSync` en X11; no-op en Wayland/macOS, documentado como best effort.
9. **`CaptureVisibility` se comparte en `api.rs`** con un trait `CaptureHost`; el backend aporta `foreground`, `hide` y `show`. Wayland devuelve `None` para foreground y no promete foco.
10. **`active_display` = `UnderPointer`** en Linux y macOS; no se duplica el mapeo de `NativeDisplayId`.
11. **`HotkeyError` se unifica en `api.rs`**; `ThreadHotkey` fuera de Windows devuelve `Unsupported` y `needs_thread_hotkey` es `false`.
12. **Portapapeles no-Windows**: `arboard` en X11/macOS y `wl-clipboard-rs` en Wayland desde el worker; `CF_DIB*` se convierte a PNG o se omite si ya hay PNG; los marcadores Windows son no-op.
13. **Registro**: macOS `NSUserDefaults` (CurrentUser), Linux `Unsupported`; `LocalMachine` no se finge en macOS.
14. **Tema**: `system_theme_dark(fallback)` devuelve `fallback` fuera de Windows porque Rune ya lee el tema del sistema.
15. **Sonido**: subproceso en Linux, `NSSound` en macOS, silencio si falla; nunca bloquea la captura.
16. **Hora local**: `libc::localtime_r` en Unix con conversión civil→epoch pura; sin crate de zonas horarias.
17. **Idioma**: `LC_ALL`/`LANG` en Linux; `NSLocale` en macOS; `GetUserDefaultUILanguage` en Windows.
18. **Unidades**: `/` + hogar + montajes comunes en Linux; `/` + `/Volumes/*` en macOS.
19. **Abrir app**: `xdg-open` en Linux, `open` en macOS, `ShellExecuteW` en Windows.
20. **Atajos por defecto**: Windows igual que hoy; Linux `Print` con fallback; macOS sin Impr Pant (`Cmd+Shift+1/2/6`). Las tarjetas de Impr Pant se ocultan fuera de Windows con `capabilities().printscreen_setup`.
21. **Diagnóstico**: `panel_click_diag` no se porta el subclass; logging portable o Windows-only declarado.
22. **No-ops prohibidos**: un servicio que no existe devuelve `Err` o capacidad `false`; nunca `Ok(())` silencioso salvo que la operación sea realmente innecesaria (p. ej. `fit_client_size` en macOS).
23. **Cero crates nuevos de audio, portapapeles, atajos, diálogos, bandeja, drag-out, instancia única o arranque**; las dependencias nuevas son las ya presentes en el lock por target.
24. **La validación física no se sustituye por CI**: cada fila de §7.3 se marca hecha solo con evidencia del usuario, y las pendientes se quedan pendientes.

---

## Anexo A · Checklist mínimo del contrato de fachada

Símbolos que cada backend (incluido `mock`) debe exportar:

`Instance`, `initialize`, `report`, `active_display`, `CaptureVisibility`, `CaptureVisibility::hide_windows`, `restore`, `restore_if`, `cursor_position`, `pointer_over_window`, `fit_client_size`, `round_window`, `request_rounded_corners`, `sync_compositor`, `set_panel_no_activate`, `activate_for_keyboard`, `ClipboardOwner`, `ClipboardBlock`, `with_clipboard_owner`, `clipboard_sequence`, `HotkeyError`, `ThreadHotkey`, `ThreadHotkey::spawn`, `ThreadHotkey::stop`, `RegistryKey` (todos sus métodos), `delete_key`, `delete_tree`, `read_hkcu_string`, `system_theme_dark`, `open_keyboard_settings_without_window`, `open_in_default_app`, `play_sound`, `active_layout_char`, `local_time`, `logical_drives`, `system_ui_language`, `Region`, `CaptureMode`, `capture`, `select_region`, `diag_mark_external`, `encode_capture_png`, `capabilities`.

Windows conserva además `apps_use_light_theme_is_dark` (privado) y sus helpers de geometría.

## Anexo B · Estado de verificación de este informe

- Solo lectura sobre `src/`: **respetado**.
- `cargo test`: **no ejecutado** en esta sesión.
- Lo que este informe fija: estructura, dependencias, fases y decisiones.
- Lo que falta para cerrar F2: implementar y correr la suite en Ubuntu real (CI), no solo cross-check desde Windows.