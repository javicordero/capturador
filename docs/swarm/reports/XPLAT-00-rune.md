# XPLAT-00 · Rune en Linux y macOS

- **Fecha:** 2026-12-11
- **Encargo:** saber qué ofrece Rune en Linux y macOS para planear el port multiplataforma de Capturador.
- **Checkout investigado:** `C:\Users\Usuario\.cargo\git\checkouts\rune-c9b805e9ed8a3730\a32440d`
- **Revisión:** `a32440d3cf787e90bb9eafcf6618ea1b67eadfac` (https://github.com/anomalyco/rune)
- **Alcance:** solo lectura sobre el checkout de Rune. El único artefacto escrito es este informe.

## Resumen ejecutivo

1. **Rune es multiplataforma de primera clase.** Tiene backends nativos separados para Windows
   (`platform/win32`), macOS (`platform/macos`) y Linux (`platform/x11` + `platform/wayland` +
   `platform/layer_shell`), y CI propio que corre la suite en los tres sistemas
   (`.github/workflows/{linux-windows-tests,macos-tests}.yml`).
2. **Casi todas las APIs que usa Capturador existen en los tres SO**: `AppSpec`, `WindowSpec`,
   `WindowHandle::with_raw_handle`, `DisplayTarget`/`NativeDisplayId`, atajos globales, `drag_out`,
   bandeja del sistema, diálogos de fichero y render headless.
3. **Las excepciones son concretas:** las opciones Win32 (`no_activate`, `tool_window`,
   `skip_taskbar`, sombra sin decorar, jump list) se ignoran fuera de Windows; la **exclusión de
   captura solo funciona en Windows y macOS** (en Linux se ignora); y en **Wayland** no se puede
   posicionar una ventana normal, no hay exclusión de captura ni observación global del puntero.
4. **Capturador seguirá necesitando su propia capa de plataforma** para la captura de pantalla, la
   tecla Impr Pant, la activación del panel, el tamaño de cliente exacto y el redondeo de ventana.
   Rune cubre la UI, las ventanas, los overlays, la bandeja, los atajos, los diálogos, el drag-out,
   el arranque automático, la instancia única y el render headless.

---

## 1. Backends de plataforma del checkout

Rune no tiene un `platform/linux` único ni un `platform/win32` en la raíz del repo: todo vive en
`crates/rune/src/platform/`, junto a la capa de ventanas de `crates/rune/src/window/`.

### 1.1 Inventario de directorios

| Ruta | SO | Qué implementa |
|---|---|---|
| `platform/win32` | Windows | Lo que winit 0.30 no expone: estilos y opciones de ventana (`window_options.rs`), DirectComposition handover (`dcomp_handover.rs`), ventanas layered/`UpdateLayeredWindowIndirect` (`layered.rs`), dibujo DIB (`dib.rs`), ocultación sin fade (`hide_now.rs`), DPI drag (`dpi_drag.rs`), colocación (`placement.rs`), oclusión, puntero, marco, dark mode, backdrop Mica/Acrílico, Taskbar y jump list, sesión bloqueada, entrada táctil, WinRT y drop target OLE (`drop_target/`). |
| `platform/x11` | Linux/BSD con feature `x11` | Overlay override-redirect, activación (startup id), atajos globales (grabs), `WM_STATE`/work area, transient, resize sync, menú de ventana, aspect ratio, puntero, consultas RandR y superficie XWayland. Incluye `drag_source/` (XDND v5). |
| `platform/wayland` | Linux/BSD | Protocolos Wayland propios: activación, output/`zxdg_output_v1`, puntero, `wl_data_device` para drop y drag source, primary selection, presentación, seriales, teardown/transient y blur de backdrop. También `pipe.rs`/`pipe_write.rs` para transferencias por fd. |
| `platform/layer_shell.rs` + `layer_shell_machine.rs` | Linux/BSD Wayland | `zwlr_layer_shell_v1`: superficies overlay ancladas a un output, zonas exclusivas, teclado interactivo, outside-press catcher. Es la base del overlay en Wayland. |
| `platform/macos` | macOS | AppKit: activation policy, `NSPanel` bridge, apariencia, aspect ratio, cursor, documento (`representedURL`), drop (`NSDraggingDestination`), geometría de pantallas, hápticos, ayuda, hold, launch policy, puntero, presencia de panel, presentación (`CAMetalLayer`), restorable state, superficie, botones de tráfico y forma de ventana. |
| `platform/android` / `platform/ios` / `platform/web` | Móvil/web | Fuera del alcance del port de escritorio; existen y se compilan con sus `cfg`. |
| Módulos sueltos de `platform/` | Varios | `accent`, `app_icon`, `caret_blink`, `cpu_frames`, `desktop_settings`, `display_link`, `idle_inhibit`, `ime`, `languages`, `linux_color_scheme`, `portal`/`portal_appearance`, `preferences`, `reopen`, `scroll_bars`, `session_lock`, `text_offsets`, `text_scale`. |

Además, Rune parchea su propio `winit` en `vendor/winit` (ver `[patch.crates-io]`), así que
comportamientos concretos de X11/Wayland/AppKit pueden estar en ese fork y no en `crates/rune`.

### 1.2 Cómo se elige backend

- **En compilación:** features de Cargo (`x11`, `dbus`, `metal-backend`, `accessibility`,
  `native-file-dialog`, `wayland-csd-frame/title`…). `crates/rune/build.rs` define además
  `cfg(x11)` (Linux/BSD con feature `x11`) y `cfg(wayland_only)` (mismos targets sin ella).
- **En ejecución:** la sesión decide X11 o Wayland (`window::is_wayland(event_loop)`, `XDG_SESSION_TYPE`,
  `WAYLAND_DISPLAY`). Para overlays se intenta layer-shell, luego XWayland y, si ambos fallan, un
  toplevel degradado (`crates/rune/src/overlay.rs`, líneas 9–20).

---

## 2. Gates `cfg` por SO

### 2.1 Features que cambian la plataforma (`crates/rune/Cargo.toml`)

| Feature | Default | Efecto |
|---|---|---|
| `x11` | sí | En Linux/BSD: ventanas X11 de winit, overlay XWayland, atajos X11, menú de ventana, WM state, aspect ratio, consultas de puntero/display (x11rb) y portapapeles arboard. Sin ella, solo Wayland y portapapeles por `wl-clipboard-rs`. En macOS/Windows es inocua. |
| `dbus` | sí | En Linux: servicios de escritorio por D-Bus (tema claro/oscuro, bandeja SNI, atajos globales del portal en Wayland, Secret Service y FileChooser con `native-file-dialog`). En Windows/macOS es inocua. |
| `native-file-dialog` | no | Activa `rfd` + `dbus`: `NSOpenPanel`/`NSSavePanel` en macOS, `IFileDialog` en Windows y el portal FileChooser en Linux. Capturador ya la activa. |
| `accessibility` | sí | Adaptadores AccessKit: UIA en Windows, NSAccessibility en macOS, AT-SPI en Linux. |
| `metal-backend` | sí | Backend Metal nativo de Rune en Apple (macOS e iOS). En macOS es el backend por defecto; se opta a wgpu con `App::gpu_backend(GpuBackend::Wgpu)` o `RUNE_GPU_BACKEND=wgpu`. |
| `wayland-csd-frame` / `wayland-csd-title` | sí | Decoración cliente de winit/sctk-adwaita en Wayland (compositor sin SSD, p. ej. GNOME), con o sin título. |
| `macos-background-cursor` | no | Cursor de overlay macOS no-`key` usando API privada de WindowServer (riesgo de revisión App Store). |
| `windows-system-material` | no | Backdrop Mica/Acrílico por elemento en Windows 11 vía `Windows.UI.Composition`. |
| `test-gpu-noop` | no | Backend wgpu noop para pruebas de fallo de superficie en Linux. |
| `hunspell` | sí | Corrector ortográfico en Linux/web; Windows usa `ISpellChecker` y macOS `NSSpellChecker`. |
| `ogg-audio` | sí | Audio Ogg/WebM en macOS decodificado en Rust y entregado a AVPlayer. |

### 2.2 Escala del código por SO

Ocurrencias del literal `target_os = …` en `crates/rune/src` (incluye tests, comentarios y
repeticiones; no es «líneas de código», solo un indicador de masa):

| SO | Ocurrencias |
|---|---:|
| macOS | ≈ 2.499 |
| Windows | ≈ 1.443 |
| Android | ≈ 1.274 |
| iOS | ≈ 1.099 |
| wasm32 | ≈ 2.211 |
| Linux | ≈ 701 |
| `cfg(x11)` | 168 |
| `wayland_only` | 30 |
| `target_vendor = "apple"` | 71 |

Lectura: hay código específico de macOS y de Linux/X11/Wayland de sobra; no es un port
teórico ni un stub. El grueso de lo específico de plataforma está en `platform/` y en las
opciones de ventana, no en la API de UI.

### 2.3 Qué queda Windows-only (superficie pública)

- `WindowsWindowOptions` completo (`crates/rune/src/window/spec/options.rs:631`):
  `no_activate`, `tool_window`, `skip_taskbar`, `undecorated_shadow`, `composition_topmost`,
  `exclude_from_capture`. En macOS/Linux los métodos existen pero se ignoran.
- `App::windows_window(...)` / `WindowSpec::windows_window(...)`: aceptan la opción y la ignoran fuera de
  Windows.
- `rune::set_jump_list`/`JumpList`, `rune::set_dxc_path`, `rune::set_app_icon_resource` y
  `rune::raise_threads` (exportados con `#[cfg(target_os = "windows")]` en `lib.rs`).
- `WindowHandle::hide_now`: existe en todos los SO, pero la garantía de «fuera de pantalla antes
  de volver» (DWM sin fade + `DwmFlush`) es solo Windows; en el resto es un `hide()`.
- `set_concealed` es Windows + macOS; `set_taskbar` es Windows + macOS; `set_exclude_from_capture` es
  Windows + macOS; `window_number` y `restorable_state` son macOS.
- `set_position` / `set_logical_position`: todos menos Wayland.
- `open_inactive`: macOS y Windows; en el resto decide el gestor de ventanas.
- `App::accessory`, `standard_menus`, menú nativo y menú Dock: solo macOS. En Windows/Linux
  `MenuError::Unsupported`.

### 2.4 Qué queda macOS-only

- `MacWindowOptions` (`window/spec/options.rs:203`): sombra, nivel de ventana, collection
  behavior, `nonactivating_panel`, `launcher`, radio de esquina, `accepts_first_mouse`,
  `represented_file`, título desde fichero, `document_edited`, `show_title`, color space y
  `restorable_state`.
- `App::macos_window(...)` / `WindowSpec::macos_window(...)`, `Chrome` (full-size content, traffic lights,
  drag regions), `Titlebar` y `App::accessory`/`standard_menus`.
- `rune::spotlight` (CoreSpotlight), `rune::share` (share sheet; también iOS/web), `rune::embed`
  (Apple/Android), `WindowHandle::window_number` (CGWindowID) y `WindowHandle::restorable_state`.
- Los exports ocultos `macos_appearance` y `macos_panel_bridge`.

### 2.5 Qué queda Linux-only

- `App::app_id` / `WindowSpec::app_id` (Wayland `app_id`, X11 `WM_CLASS`), `float_on_open`,
  `transient_for` y `modal` (Linux/BSD), `single_instance_dbus`.
- Opciones de overlay Wayland: `WaylandLayer`, `ExclusiveZone`, `OutsideArea`, `WaylandSurface`,
  `xwayland_input`, `inhibit_idle`, `inhibit_shortcuts`.
- `session_lock` (ext-session-lock en Wayland) y las APIs gateadas por `x11`.

### 2.6 `NativeDisplayId` no está gateado

`NativeDisplayId` (`crates/rune/src/overlay/options.rs:14`) declara **todas** las variantes en todos los
targets:

```rust
pub enum NativeDisplayId {
    MacOS(u32), Windows(isize),
    X11Crtc(u32), X11Output(u32),
    Wayland(u32),
}
```

Por eso un `match` sobre él debe ser exhaustivo en cualquier SO, aunque en Windows solo lleguen
variantes `Windows`, en macOS solo `MacOS` y en Linux `X11Crtc`/`X11Output`/`Wayland`.

---

## 3. APIs que usa Capturador y disponibilidad multiplataforma

| API | Windows | macOS | Linux | Nota |
|---|---|---|---|---|
| `AppSpec` / `WindowSpec` | ✅ | ✅ | ✅ | Estructuras portables con builders nativos que se ignoran fuera de su SO. |
| `WindowHandle::with_raw_handle` | ✅ HWND | ✅ NSView | ✅ Xlib/Xcb/Wayland | winit `raw-window-handle` 0.6; error si la ventana está cerrada o es headless. |
| `DisplayTarget` / `NativeDisplayId` | ✅ `Windows` | ✅ `MacOS` | ✅ `X11Crtc`/`X11Output`/`Wayland` | Variantes por SO, resueltas vía winit. |
| Atajos globales | ✅ `RegisterHotKey` | ✅ Carbon | ✅ X11 grabs o portal | Impr Pant: no existe en macOS. |
| `drag_out` | ✅ OLE | ✅ `NSDraggingSource` | ✅ XDND v5 o `wl_data_source` | XWayland/overlay toplevel tienen límites. |
| Diálogos de fichero (`native-file-dialog`) | ✅ `IFileDialog` | ✅ `NSOpenPanel` | ✅ portal FileChooser | Sin la feature, error explícito; en headless se responden por script. |
| Bandeja (`Tray`) | ✅ `Shell_NotifyIcon` | ✅ `NSStatusItem` | ✅ SNI + dbusmenu | Linux: feature `dbus` y host de bandeja; macOS: `Tray::new` en el hilo principal. |
| `no_activate` / `tool_window` | ✅ | ⚠️ equivalente `nonactivating_panel` | ⚠️ equivalente overlay `KeyPolicy` | No son opciones portables. |
| Exclusión de captura | ✅ `WDA_EXCLUDEFROMCAPTURE` | ✅ `NSWindowSharingNone` | ❌ se ignora | Mejor esfuerzo, no frontera de seguridad. |
| Render headless | ✅ | ✅ | ✅ | Mismo renderer, sin display server. |

### 3.1 `AppSpec` y `WindowSpec`

- `AppSpec` está en `crates/rune/src/tooling.rs:17` (reexportado en `lib.rs:677`). Campos:
  `title`, `size`, `min_size`, `init`, `view`, `scenes`, `fonts`, `families`,
  `setup`, `poll`, `on_key`. **No tiene ningún campo de plataforma.**
- `WindowSpec` (`crates/rune/src/window/spec.rs:71`) contiene `key`, `app`, `options` y
  `on_created`. Sus builders reenvían a `App`: `macos_window`, `windows_window`,
  `exclude_from_capture`, `app_id`, `transient_for`, `float_on_open`, `open_inactive`, `full_screen`,
  `maximized`, `aspect_ratio`, `fit_content_height`, `resize_anchor`, `keep_awake`, `color_scheme`, `chrome`,
  `titlebar`, `font_smoothing`, `srgb_blend`, `reveal_fps`…
- `RunOptions` (`window/spec/display.rs:177`) solo tiene `accessory`, documentado como «macOS: no Dock
  icon/default menu and no activation at launch. Ignored elsewhere».

Conclusión: `AppSpec`/`WindowSpec` son el 90 % portable. Lo único que hay que ramificar por SO
en Capturador son las llamadas a `macos_window(...)`/`windows_window(...)` y las opciones de overlay.

### 3.2 `WindowHandle::with_raw_handle`

`crates/rune/src/window/handle.rs:624`:

```rust
pub fn with_raw_handle<R>(&self, f: impl for<'a> FnOnce(winit::raw_window_handle::WindowHandle<'a>) -> R)
    -> Result<R, String>
```

- Es portable: devuelve el `RawWindowHandle` de winit.
  - Windows: `RawWindowHandle::Win32` (`hwnd`, `hinstance`).
  - macOS: `RawWindowHandle::AppKit` (`ns_view`). Para llegar a `NSWindow` hay que hacer
    `view.window()` con objc2 (Rune lo hace internamente en `platform::macos`).
  - Linux X11: `RawWindowHandle::Xlib` o `Xcb`; Wayland: `RawWindowHandle::Wayland`
    (`surface` + `display`).
- `with_raw_display_handle` (`handle.rs:638`) da el display nativo (HINSTANCE, NSView/NSApplication,
  `XlibDisplayHandle`, `wl_display`).
- Devuelve `Err("window is closed")` antes de crearse, tras cerrarse, y en runs headless o web.
- Restricción de hilo: es la de winit (hilo de UI en macOS/Windows). Capturador ya lo usa en
  `platform.rs`, `toast.rs` y `panel_click_diag.rs` para Win32.

### 3.3 `DisplayTarget`, `NativeDisplayId` y `Display`

- `DisplayTarget` (`overlay/options.rs:48`): `Primary`, `UnderPointer`, `Id(DisplayId)` y
  `Native(NativeDisplayId)`. `Native` sirve para «ID nativo de captura/display»; si el display ya no
  existe, cae a `Primary`.
- `DisplayId::native_id` se construye con las extensiones de winit:
  - macOS: `MonitorHandleExtMacOS::native_id()` → `MacOS(u32)`.
  - Windows: `MonitorHandleExtWindows::hmonitor()` → `Windows(isize)`.
  - X11: `MonitorHandleExtX11::native_id()` → `X11Crtc(u32)`; también se puede apuntar por
    `X11Output(u32)`.
  - Wayland: `MonitorHandleExtWayland::native_id()` → `Wayland(u32)` (nombre global del registro,
    no ID de objeto local del cliente).
- `Display` (`window/spec/display.rs:185`) expone `position`, `size`, `scale`, `name`, `primary` y
  `id`. `work_area()` consulta `NSScreen.visibleFrame` en macOS, `rcWork` en Windows y
  `_NET_WORKAREA` en X11; en Wayland, web, headless o display desaparecido devuelve la pantalla
  completa. `native_bounds()` usa puntos CGDisplay en macOS, píxeles de escritorio en
  Windows/X11 y coordenadas lógicas del compositor en Wayland.
- `rune::displays()` (`window/displays.rs:82`) funciona en todos los SO; con ninguna ventana
  abierta devuelve la última lista leída (útil para apps solo-bandeja).

### 3.4 Atajos globales

Backends en `crates/rune/src/shortcuts/` (ver `shortcuts/README.md`):

- **Windows** (`shortcuts/windows.rs`): `RegisterHotKey` en una ventana message-only del hilo del
  event loop; sin repetición; `Print Screen` → `VK_SNAPSHOT`; combinaciones reservadas por Windows pueden
  fallar con `Conflict`.
- **macOS** (`shortcuts/macos.rs`): Carbon `RegisterEventHotKey`, sin permiso de
  Accesibilidad; ⌘ es el modificador `Super`; sigue posiciones físicas del layout US;
  **F21–F24 e Impr Pant no tienen keycode Carbon y devuelven `InvalidAccelerator`**. Pide
  `kEventHotKeyExclusive` primero y reintenta sin exclusividad en `eventHotKeyExistsErr` si
  `CopySymbolicHotKeys` lista el atajo como deshabilitado.
- **X11** (`shortcuts/x11.rs`): passive grabs comprobados en cada root, con variantes
  CapsLock/NumLock; se filtra el autorepeat; usa el keymap actual (hay que reregistrar si cambia).
- **Wayland** (`shortcuts/wayland.rs` + `wayland_session.rs`): xdg-desktop-portal
  `GlobalShortcuts`. Sin portal → `Unsupported`. Puede pedir permiso o dejar al usuario
  elegir otro trigger. Una sesión del portal mantiene el conjunto activo de atajos; registrar/quitar en
  runtime cierra y reabre sesión. El token de activación solo está disponible dentro del handler
  (`Tx::activation_token()`). Una app XWayland en sesión Wayland intenta el portal primero y cae a
  grabs X11 si no hay portal o `dbus` está desactivado.
- `Shortcut::parse` soporta `printscreen`/`print`/`prtsc`; `cmd`/`command`/`meta`/`logo`/`win` son alias de
  `super`, `option` de `alt` y `mod` es `super` en macOS y `ctrl` en el resto
  (`KeyPlatform::Mac`).
- Un atajo sin modificador exige `allow_unmodified_shortcuts()` salvo F1–F24 o Impr Pant.
- Errores: `Conflict`, `Unsupported`, `InvalidAccelerator`, `NotRunning`, `UnknownId`,
  `PermissionDenied`, `Backend`.

Para Capturador: su atajo desnudo de **Impr Pant** se puede quedar en Windows (host propio con
`RegisterHotKey`) o pasar a Rune con `allow_unmodified_shortcuts`; en macOS habrá que
elegir otro atajo por defecto (p. ej. una F-key o ⌘⇧…), y en Linux/Wayland el portal puede pedir
permiso y no garantiza el trigger.

### 3.5 `drag_out`

`crates/rune/src/drag_out/mod.rs`:

- API: `El::drag_out(|state| Option<DragItem>)` (`el/handlers.rs:160`), `DragItem`
  (ficheros/URLs, PNG, texto, MIME personalizado, `DragImage`, operaciones), `DragOutcome`,
  `El::on_drag_start`/`on_drag_end`, `DRAG_THRESHOLD`.
- Soporte: macOS (`NSDraggingSource`), Windows (OLE `DoDragDrop`), Wayland
  (`wl_data_source`, comparte `wl_data_device` con el drop), X11 con feature `x11`
  (XDND v5 sobre x11rb).
- No soportado en overlays XWayland ni en el fallback a toplevel Wayland; sí en layer-shell Wayland,
  ventana X11 y overlay X11.
- Usado por Capturador en la galería (`src/gallery.rs:1204`) y el aviso (`src/toast.rs:1560`) para
  arrastrar capturas fuera de la app.

### 3.6 `file_dialog` / `native-file-dialog`

- Feature `native-file-dialog` = `rfd` + `dbus` (no está en default; Capturador la activa).
- Implementaciones: macOS `NSOpenPanel`/`NSSavePanel` (sheet sobre la ventana), Windows
  `IFileDialog`, Linux portal `org.freedesktop.portal.FileChooser` sobre zbus.
- API: `Tx::open_file/open_files/save_file/open_folder`, `Tx::pick_file/pick_files/pick_save_file`
  (`FileHandle` neutro), `FileDialogOptions` (título, directorio, nombre, filtros, `add_to_recent`,
  `allow_directories`, `filter_label`).
- Campos con no-op por plataforma: `add_to_recent` solo Windows; `allow_directories` solo macOS;
  `filter_label` solo macOS. Extensiones vs MIME: el portal Linux y web aceptan MIME; Windows/macOS
  aplican extensiones.
- Headless: el diálogo queda abierto en `--tree` como `fileDialog` hasta que el script responde
  `{"type":"file-dialog","path":…}` / `paths` / `file-dialog-cancel`.
- Capturador lo usa para elegir carpeta de guardado (`src/folder_picker.rs`, `src/ui/save.rs`).

### 3.7 Bandeja del sistema (`Tray`)

`crates/rune/src/tray.rs`:

- Backends: `Shell_NotifyIcon` en una ventana oculta propia (Windows), `NSStatusBar`/`NSStatusItem`
  (macOS) y StatusNotifierItem + `com.canonical.dbusmenu` sobre zbus (Linux).
- Hilos: Linux y Windows corren cada bandeja en su propio hilo; macOS exige `Tray::new` en el hilo
  principal (el resto de métodos puede ir desde cualquier hilo).
- Eventos: `Activate { token }` (el token XDG permite activar la ventana en Wayland),
  `MenuOpened`, `Menu(id)`, `HostChanged(bool)`.
- Ítems: `Action`, `Check`, `Submenu` (máx. 16 niveles), `Separator`, `KeyEquivalent`.
- Linux necesita la feature `dbus` y un host de bandeja (KDE, waybar, la mayoría de barras;
  GNOME requiere extensión). Sin host, `Tray::new` puede tener éxito y el icono aparece cuando el host
  arranque (`Tray::host_shown`/`HostChanged`).
- `TrayError::Unsupported` solo cuando la plataforma/feature no tiene backend.
- Capturador ya envuelve `Tray` en `src/tray_runtime.rs`; el port debe comprobar el hilo principal en macOS.

### 3.8 Opciones de ventana: `no_activate`, `tool_window`, exclusión de captura

Hay tres capas distintas:

1. **`WindowOptions` portable** (`window/spec/options.rs:9`): `transparent`, `borderless`,
   `click_through`, `always_on_top`, `visible`, `position`, `physical_size`, `min_size`,
   `max_size`, `resizable`. En Wayland, `position` se ignora y `visible: false` difiere
   la creación nativa hasta el primer `open`/`show` (Wayland no tiene toplevel oculto).
2. **`WindowsWindowOptions`** (`options.rs:631`): `no_activate` (`WS_EX_NOACTIVATE` +
   sin activación en cada reveal), `tool_window` (`WS_EX_TOOLWINDOW`, fuera de taskbar y Alt-Tab),
   `skip_taskbar` (COM `ITaskbarList`, conserva chrome), `undecorated_shadow`,
   `composition_topmost`, `exclude_from_capture`. **Todo esto se ignora fuera de Windows.**
3. **`MacWindowOptions`** (`options.rs:203`): el equivalente macOS es
   `nonactivating_panel(true)` (NSPanel que puede tomar teclas sin activar la app ni sus otras
   ventanas), `launcher`, `level`, `collection_behavior`, `corner_radius`, `shadow`,
   `exclude_from_capture`, etc. `WindowOptions::launcher_panel()` empaqueta el caso típico
   (oculta, borderless, transparente, `nonactivating_panel`).

Exclusión de captura (portable):

- `App::exclude_from_capture(bool)` (`app/options.rs:373`) y
  `WindowHandle::set_exclude_from_capture(bool)` (`window/handle.rs:454`).
- Windows: `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`. macOS:
  `NSWindow.sharingType = NSWindowSharingNone` (o presencia del panel no-activante mientras se
  muestra). **Linux y web: se ignora.**
- En overlays: `OverlayOptions::exclude_from_capture`; la capacidad se consulta en
  `OverlayHandle::capture_exclusion()` (`OverlaySupport::{Unknown,Supported,Requested,Unsupported,Failed}`).
  Wayland layer-shell y el toplevel reportan `Unsupported`; macOS/Windows pueden pedirlo.
- Es «mejor esfuerzo», no frontera de seguridad. En macOS los clientes de captura deben filtrar además
  `WindowHandle::window_number()`.

Otras opciones relacionadas:

- `open_inactive`: macOS y Windows; en Linux decide el WM.
- `set_concealed`: macOS (`alphaValue` + `ignoresMouseEvents`) y Windows (`DWMWA_CLOAK` +
  `WS_EX_TRANSPARENT`); en Linux devuelve `false`.
- `hide_now`: en macOS/Linux es `hide()` normal.
- `set_taskbar`: progreso/badge en Windows; badge del Dock en macOS; no-op en Linux.

### 3.9 Render headless

- Dos vías: `Runtime::new(state, view, size, Env)` (lo que usan las pruebas de Capturador) y
  `App::headless_runtime` / `App::headless_runtime_with_on_ready` para apps completas.
- La herramienta de agente (`tooling::headless_run`, `--snap`, `--tree`, `--script`, `--video`, `--trace`,
  `--desktop`, `--html`) usa el **mismo renderer y layout** con reloj virtual fijo y escritorio virtual;
  en release se activa con la feature `tooling` (en debug siempre está).
- No requiere display server. Sí requiere un adaptador GPU (o el `CpuPainter`/software: lavapipe en Linux,
  WARP en Windows, Metal en macOS). En CI Linux de Rune instalan `mesa-vulkan-drivers`.
- Es multiplataforma: no hay `cfg` de SO en el bucle headless salvo detalles de presentación.

### 3.10 Otras piezas de Rune útiles para el port

| Pieza | API | Plataformas |
|---|---|---|
| Instancia única | `rune::single_instance(id)` | Windows (named pipe), Linux (socket + D-Bus opcional), macOS (bundle: siempre `true`; fuera de bundle, socket). Sustituye el mutex Win32 de `platform::initialize`. |
| Arranque al inicio | `rune::login_item_status`, `rune::set_login_item` | macOS 13+ `SMAppService` (requiere bundle), Windows `Run`, Linux XDG autostart. |
| Portapapeles | `rune::clipboard` / `Tx` | Windows arboard, macOS pasteboard, Linux arboard/X11 o wl-clipboard-rs. |
| Diálogo modal | `MessageDialog` | macOS `NSAlert`, Windows TaskDialog/MessageBox, Linux `zenity` o `kdialog`. |
| Energía/sesión | `App::on_power`, `PowerEvent` | Linux (dbus), macOS, Windows. |
| Accesibilidad | `accessibility` | UIA/NSAccessibility/AT-SPI. |
| Tema y acento | `ColorScheme`, `desktop_setting`, `system_accent` | Los tres SO (Linux vía portal/GSettings). |
| Mantener despierto | `App::keep_awake`, `Tx::set_keep_awake` | macOS IOPMAssertion, Windows `SetThreadExecutionState`, Wayland idle-inhibit, X11 D-Bus ScreenSaver. |
| Notificaciones | `rune-notify` / `rune_mac::notify` | macOS UNUserNotificationCenter, Windows toast, Linux org.freedesktop.Notifications. |

---

## 4. Dependencias del sistema

### 4.1 Linux

Del README de `crates/rune` («Linux system packages») y del CI:

- **Librerías de runtime cargadas con `dlopen`:** `libxkbcommon.so.0` y
  `libwayland-client.so.0`. No hay dependencia de enlace (`-lxkbcommon`, `-lwayland-client`), así que
  no hacen falta cabeceras `-dev` para compilar.
  - Debian/Ubuntu: `apt-get install libxkbcommon0 libwayland-client0` (+ `libxkbcommon-x11-0`
    y `mesa-vulkan-drivers` para X11/Xvfb o Vulkan software).
  - Fedora: `dnf install libxkbcommon wayland-client`.
  - Arch: `pacman -S libxkbcommon wayland`.
- **Vulkan:** driver Vulkan (Mesa RADV/Intel/ANV; lavapipe para CI) + `libvulkan1`; sin él,
  ventanas opacas/transparentes caen a `CpuPainter` salvo `CpuFirst::Off` o `WGPU_ADAPTER_NAME`.
- **X11 (feature `x11`, default):** X server / XWayland; x11rb enlaza dinámicamente libxcb
  (`dl-libxcb`). El CI de Rune instala `libxkbcommon-dev` y `libwayland-dev` solo para compilar
  sus tests.
- **Servicios de escritorio:**
  - D-Bus de sesión para bandeja SNI, atajos del portal, FileChooser, tema/apariencia y credenciales.
  - `xdg-desktop-portal` + backend (GTK/KDE) para diálogos de fichero y GlobalShortcuts.
  - Un host StatusNotifier para la bandeja (KDE, waybar…; GNOME con extensión).
  - `zenity` o `kdialog` para `MessageDialog`.
  - Compositor con `zwlr_layer_shell_v1` para overlays Wayland de pleno derecho (GNOME no lo trae).
- **musl:** con `+crt-static` por defecto, el `dlopen` stub de musl no carga librerías; un binario
  con ventana en Alpine necesita `RUSTFLAGS="-C target-feature=-crt-static"`.
- **App Wayland-only:** se puede `default-features = false` para no enlazar X11; el portapapeles pasa a
  `wl-clipboard-rs` por data-control.

### 4.2 macOS

- No hace falta instalar librerías de runtime: se usan frameworks del sistema vía `objc2`
  (AppKit, QuartzCore, Metal, Carbon, CoreVideo, ServiceManagement, AVFoundation, CoreSpotlight…).
- Para **compilar** hace falta el SDK de macOS (Command Line Tools de Xcode; un `cc`/`clang`
  funcional para los build scripts de dependencias como `blake3`/`psm`).
- Backend por defecto `metal-backend` (Metal nativo); alternativa wgpu/Metal.
- `scripts/mac-app` genera un bundle de desarrollo con `LSMinimumSystemVersion` **13.0** y firma
  ad-hoc; un bundle notarizable requiere Developer ID, `--options runtime`, entitlements,
  `xcrun notarytool` y `stapler`.
- Para el arranque al inicio con `SMAppService` hace falta ejecutarse desde un `.app`; un binario suelto
  reporta `NotFound`.
- La captura de pantalla propia de Capturador exigirá el permiso TCC de **Grabación de pantalla**
  (no es algo que dé Rune).

### 4.3 Windows (referencia)

El README raíz pide MSVC + Visual Studio C++ build tools; con toolchain GNU además MinGW-w64
`binutils` (`dlltool`) en `PATH`. Capturador ya compila en Windows.

### 4.4 Nota de cross-check

El informe hermano `XPLAT-00-baseline.md` documenta que `cargo check --target x86_64-unknown-linux-gnu`
y `--target aarch64-apple-darwin` desde Windows fallan en build scripts C (`psm`, `blake3`) por no
haber compilador C de cross. Para validar el port conviene CI en runners reales de cada SO, no solo
cross-check local.

---

## 5. Limitaciones y notas documentadas para Linux/macOS

El código de Rune casi no tiene marcadores `TODO`/`FIXME` (2 falsos positivos en JS del backend web);
las limitaciones están documentadas en prosa en los módulos y README.

### 5.1 Wayland

- **No se puede posicionar un toplevel:** `set_position`/`set_logical_position` no hacen nada y
  `WindowOptions::position` se ignora. Para colocar el panel o el HUD hay que usar overlay
  layer-shell (`OverlayPlacement::{Edge, Rect, FullScreen, AtPointer}`).
- `WindowHandle::placement()` devuelve `None` (Wayland oculta posiciones); `display()` sí funciona
  cuando la ventana está mapeada a un output.
- `Display::work_area` cae a la pantalla completa (no hay `_NET_WORKAREA` equivalente).
- **Sin observación global del puntero** en overlays: `OverlayOptions::follow_pointer` no está soportado;
  `DisplayTarget::UnderPointer` usa el último output donde una ventana/superficie Rune vio
  puntero o toque, luego la ventana enfocada y luego el primario.
- **Sin exclusión de captura** (ventana normal ni overlay).
- Overlay: layer-shell si existe; si no (GNOME), XWayland para overlays sin input (o con `xwayland_input`);
  si no, toplevel transparente que reporta `placement`, `always_on_top` y `click_through` degradados.
- `xdg-desktop-portal GlobalShortcuts` puede pedir consentimiento y no garantiza el atajo
  preferido; `PermissionDenied` ≠ `Conflict`.
- La bandeja solo aparece si hay host SNI.
- Los atajos y el diálogo de fichero dependen de portal y `dbus`.
- Drag-out: soportado en layer-shell y X11; **no** en overlay XWayland ni toplevel Wayland.
- El portapapeles sin data-control (GNOME) usa `wl_data_device` con la ventana enfocada.

### 5.2 X11

- X11 sí permite posicionar, grabs de teclado y override-redirect, pero:
  - `_NET_WORKAREA` puede no existir o estar desactualizado.
  - Los atajos usan el keymap actual; hay que reregistrar si cambia la distribución.
  - Sin XWayland no hay overlay en una sesión Wayland; en sesión X11 funciona todo.
- `x11` se puede desactivar; entonces no se enlaza nada de X11.

### 5.3 macOS

- `MenuError::Unsupported` para menús nativos en Windows/Linux; en macOS es el único SO con menú nativo de
  aplicación/Dock.
- Carbon: **Impr Pant y F21–F24 no son aceleradores válidos**; las posiciones son físicas US.
- `exclude_from_capture` es `NSWindowSharingNone`; los clientes de captura deben filtrar por
  `window_number()`. En paneles no-activantes se aplica mientras se muestran.
- `Tray::new` debe correr en el hilo principal; `AppKit`/`NSOpenPanel`/`NSAlert` también son main-thread.
- App accessory (`App::accessory()`) = sin Dock ni menú por defecto; útil para una app de bandeja.
- `macos-background-cursor` usa API privada (riesgo App Store).
- `login_item` requiere bundle para `SMAppService`.
- `share` (share sheet) sí; en Windows/Linux devuelve `Unsupported`.
- `set_concealed`, `window_number` y `restorable_state` son específicos de macOS (o macOS+Windows).
- `ambient_fps`/`unfocused_fps` se aplican en macOS con DisplayLink; otros SO los ignoran.

### 5.4 Generales

- La exclusión de captura es «mejor esfuerzo, no una frontera de seguridad» en todas partes.
- Un overlay sin layer-shell o sin XWayland puede no poder mantener «siempre encima».
- La accesibilidad solo se construye cuando un cliente asistivo la consulta.
- `accessory` es de proceso: con `run_windows_with` se controla en `RunOptions`, no por ventana.

---

## 6. Qué podemos reutilizar por SO

### Windows (ya en uso)

- Todo el stack actual de Capturador sobre Rune: ventanas, panel, HUD, galería, pin, avisos, bandeja
  (`Tray`), diálogos (`FileDialogOptions`), drag-out, atajos y render headless.
- `WindowsWindowOptions`, `hide_now` rápido, `exclude_from_capture`, `set_concealed`, `Taskbar`,
  `JumpList`.
- `with_raw_handle` → HWND, usado por la capa de plataforma actual.

### macOS

- **Reutilizable tal cual:** UI/render/animación/texto, ventanas múltiples, `WindowSpec`, pin windows,
  overlays (`OverlaySpec` → `NSPanel` no-activante), bandeja (`NSStatusItem`), diálogos de fichero
  (`NSOpenPanel`), drag-out (`NSDraggingSource`), atajos Carbon (salvo Impr Pant/F21–24),
  `single_instance`, `login_item` (bundle), portapapeles, `MessageDialog` (`NSAlert`), accesibilidad,
  `PowerEvent`, `Display`/DPI, `with_raw_handle` → NSView, render headless con Metal.
- **Específico reutilizable:** `MacWindowOptions` (`nonactivating_panel`, `corner_radius`,
  `exclude_from_capture`, `collection_behavior`, `level`), `App::accessory`,
  `Chrome`/`Titlebar`, `WindowHandle::window_number`, `restorable_state`,
  `rune_mac` (frame de ventana, fullscreen, relaunch) y `scripts/mac-app`.
- **Lo que no aporta:** las opciones Win32 (`no_activate`, `tool_window`, `skip_taskbar`,
  `undecorated_shadow`, `composition_topmost`).

### Linux

- **Reutilizable tal cual:** UI/render/animación/texto, ventanas múltiples, `WindowSpec`, pin windows,
  bandeja SNI (`Tray` con `dbus`), diálogos de fichero (portal), drag-out (Wayland layer/X11),
  atajos (X11 grabs o portal), `single_instance`, `login_item` (XDG autostart), portapapeles,
  `MessageDialog` (zenity/kdialog), accesibilidad AT-SPI, `PowerEvent`, `Display`/DPI,
  `with_raw_handle` → X11/Wayland, render headless con Vulkan.
- **Overlays:** `OverlaySpec` es la pieza clave para la selección de región y el HUD/toast si se quiere
  layer-shell en Wayland (posición, stacking, input por regiones) y override-redirect en X11.
- **Específico reutilizable:** `app_id`, `float_on_open`, `transient_for`/`modal`,
  `WaylandLayer`/`ExclusiveZone`/`OutsideArea`, `session_lock`.
- **Lo que no aporta:** `WindowsWindowOptions` (incluida la exclusión de captura) y las opciones AppKit.

### Común a los tres

`AppSpec`, `WindowSpec`, `Display`/`DisplayTarget`/`NativeDisplayId`, `with_raw_handle`,
`drag_out`, `Tray`, `FileDialogOptions`, `Shortcut`, `MessageDialog`, `single_instance`,
`login_item`, `clipboard`, `PowerEvent`, accesibilidad y headless.

---

## 7. Qué debe implementar el platform de Capturador

Contexto: en el árbol de trabajo actual (sin commitear) `src/platform.rs` se está partiendo en
`src/platform/{mod,api,geometry,mock}.rs` + `src/platform/windows/{dpi,lifecycle,panel,window}.rs`
(ver `XPLAT-00-inventory.md`). La dirección correcta es completar esa fachada con
`src/platform/macos/` y `src/platform/linux/`, no volver a un único `platform.rs` lleno de `cfg`.

### 7.1 Estructura

- `src/main.rs`: hoy todo el binario está bajo `#[cfg(windows)]`; hay que quitar el gate,
  declarar los módulos en todos los SO y añadir `#[cfg(target_os = ...)]` solo en las hojas de plataforma.
- `src/platform/mod.rs`: fachada; `api.rs` contrato; `geometry.rs` matemática pura compartida;
  `windows/`, `macos/`, `linux/` backends.
- Mantener `mock` para tests y hosts no soportados.
- Dependencias por target en `Cargo.toml`: `windows-sys` ya está bajo `cfg(windows)`; añadir `objc2*`
  para macOS y `x11rb`/`wayland-client` solo si Capturador necesita algo que Rune no exponga.

### 7.2 Por pieza

| Pieza | Windows (hoy) | macOS (a implementar) | Linux (a implementar) |
|---|---|---|---|
| **Captura de pantalla** | GDI `BitBlt`/DIB + overlay Win32 propio (`capture.rs`, `capture_modes.rs`) | ScreenCaptureKit o `CGWindowListCreateImage`; permiso TCC de Grabación de pantalla; `CGWindowListCopyWindowInfo` para el modo ventana; coordenadas en puntos vs píxeles | X11: `XGetImage`/x11rb sobre root + `_NET_CLIENT_LIST`; Wayland: `org.freedesktop.portal.Screenshot` o `wlr-screencopy`/PipeWire; sin lista de ventanas en Wayland |
| **Overlay de selección** | Ventana Win32 propia con `WndProc` modal | `OverlaySpec` (NSPanel) o ventana borderless; eventos de puntero/teclado no-activante | `OverlaySpec` layer-shell (Wayland) u override-redirect (X11); en GNOME sin layer-shell, XWayland |
| **Exclusión de ventanas propias** | `WDA_EXCLUDEFROMCAPTURE` + `hide_now` | `exclude_from_capture(true)` + `window_number()` para filtrar; ocultar antes de capturar si el cliente no filtra | **No existe**: ocultar las ventanas propias antes de capturar (y esperar el frame); en X11 se puede usar shape/composite, en Wayland no hay garantía |
| **Activación del panel** | `WS_EX_NOACTIVATE` toggling desde `platform.rs` | `MacWindowOptions::nonactivating_panel(true)` + `KeyPolicy`/`open_inactive`; no hay que tocar estilos Win32 | Overlay con `KeyPolicy::OnDemand` (Wayland/X11) o toplevel normal; en Wayland el compositor decide |
| **Tamaño de cliente exacto** | `fit_client_size` con `GetClientRect`/`GetWindowRect`/`SetWindowPos` | `WindowOptions`/`inner_size` de Rune; AppKit maneja el frame; comprobar si sigue haciendo falta el ajuste | `WindowOptions`/`inner_size`; en Wayland el compositor manda; en X11 aplicar tamaño de cliente |
| **Redondeo de ventana** | `CreateRoundRectRgn` + `SetWindowRgn` + DWM | `MacWindowOptions::corner_radius` (squircle continuo) | X11: shape extension vía x11rb; Wayland: dibujar el contenido redondeado con transparencia (no hay recorte de servidor) |
| **Sonido** | `PlaySound` (Win32) | `NSSound` o `afplay` | `paplay`/`aplay` o `rune-media` `AudioOutput` |
| **Arranque automático** | Registro `Run` (`startup.rs`) | `rune::set_login_item` (`SMAppService`, bundle) | `rune::set_login_item` (XDG autostart) |
| **Instancia única** | Mutex Win32 en `platform::initialize` | `rune::single_instance` (bundle: `true`) | `rune::single_instance` (socket + D-Bus) |
| **Impr Pant / captura por atajo** | Host propio `RegisterHotKey` (`hotkey_host.rs`) + registro | No existe Impr Pant: elegir atajo alternativo (F-key, ⌘⇧…); Carbon no acepta F21–24 | X11 grab o portal; el escritorio puede tener Impr Pant ocupado; portal puede pedir permiso |
| **Configuración de Impr Pant** | Registro/PowerShell (`printscreen_setup.rs`) | Preferencias del sistema / TCC; en macOS no aplica | Ajustes del compositor o portal; UI propia distinta |
| **Portapapeles** | `with_clipboard_owner` Win32 (OLE/memoria) | `rune::clipboard` o `NSPasteboard` | `rune::clipboard` o `arboard`/`wl-clipboard-rs` |
| **Panel / HUD / aviso** | Ventanas Win32 con estilos | `nonactivating_panel` + `accessory`; `Tray` en main thread | Overlay layer-shell o toplevel; sin `skip_taskbar` salvo overlay |
| **Diagnóstico de clics** | `panel_click_diag.rs` (21 usos Win32) | Se puede dejar fuera o portar solo logging | Se puede dejar fuera o portar solo logging |
| **Empaquetado** | Instalador actual | `.app` + `codesign`/notarización/entitlements; `scripts/mac-app` como referencia | `.deb`/AppImage con `.desktop`, autostart, dependencias X11/Wayland/dbus |
| **Tests** | `cfg(windows)` en casi todos los módulos | Suite en CI macOS; headless funciona | Suite en CI Linux; headless con Vulkan/lavapipe |

### 7.3 Decisiones recomendadas

1. **Usar `OverlaySpec` para la selección de región** en lugar de portar el overlay Win32 a mano: cubre
   macOS `NSPanel`, Wayland layer-shell y X11 override-redirect con input por regiones. Implica pasar
   de un bucle modal síncrono (`run_overlay`) a overlay asíncrono + canal/waker hacia el estado de la app.
2. **Mantener la captura de pantalla fuera de Rune** (Rune no tiene API de captura de escritorio) y separarla
   por SO en `src/platform/{macos,linux}/capture.rs` o módulo hermano.
3. **Aceptar que Linux no tiene exclusión de captura**: el panel/HUD/aviso deben ocultarse antes de
   capturar, o la captura debe filtrar ventanas propias (X11 permite listarlas; Wayland no).
4. **No depender de Impr Pant como atajo por defecto en macOS**; hacer los atajos configurables con
   valores por defecto por SO.
5. **En Wayland, no asumir posicionamiento de toplevel**: colocar con overlay layer-shell o aceptar
   la posición del compositor.
6. **Probar en CI real de cada SO** (macos-latest, ubuntu-latest, windows-latest); el cross-check desde
   Windows no basta (build scripts C).
7. **Conservar la separación `platform/api.rs`/`geometry.rs`**: la geometría de DPI y regiones es pura y se
   comparte; los estilos Win32 y sus equivalentes AppKit/X11 son hojas del backend.

---

## Anexo: rutas de referencia en el checkout

- Fachada y gates de plataforma: `crates/rune/src/platform.rs`, `crates/rune/build.rs`.
- Opciones de ventana: `crates/rune/src/window/spec/options.rs` (`WindowOptions`, `MacWindowOptions`,
  `WindowsWindowOptions`).
- Overlay: `crates/rune/src/overlay.rs`, `overlay/options.rs`, `overlay/toplevel.rs`,
  `overlay/xwayland.rs`.
- Ventana y displays: `crates/rune/src/window/spec.rs`, `window/spec/display.rs`, `window/displays.rs`,
  `window/handle.rs`.
- Atajos: `crates/rune/src/shortcuts/` (README y `{macos,windows,x11,wayland}.rs`).
- Bandeja: `crates/rune/src/tray.rs` y `tray/{win32,macos,sni}.rs`.
- Drag out: `crates/rune/src/drag_out/`.
- Diálogos: `crates/rune/src/file_dialog.rs` y `file_dialog/{macos,windows,portal}.rs`.
- Headless: `crates/rune/src/tooling/headless.rs`, `tooling/headless_run.rs`.
- Backends: `crates/rune/src/platform/{win32,macos,x11,wayland,layer_shell}`.
- Dependencias por SO: `crates/rune/Cargo.toml`, `crates/rune-gpu/Cargo.toml`, README de `crates/rune`.