# XPLAT-04 · Plan de implementación del backend Linux

- **Fecha:** 2026-12-11
- **Encargo:** reconocimiento del entorno local y de CI, y plan concreto por archivos para el backend Linux (X11 primero, Wayland después), sin tocar `src/` ni `Cargo.toml`.
- **Alcance respetado:** solo lectura sobre `src/` y `Cargo.toml`; el único artefacto escrito es este informe.
- **Diseño de partida:** `docs/swarm/reports/XPLAT-03-linux-macos-design.md`.
- **Rune de referencia:** `a32440d3cf787e90bb9eafcf6618ea1b67eadfac`, checkout `C:\Users\Usuario\.cargo\git\checkouts\rune-c9b805e9ed8a3730\a32440d`.
- **Verificación ejecutada:** `cargo check --locked --target x86_64-unknown-linux-gnu` (falla), inventario de compiladores C, remoto y credenciales de git, y lectura del checkout de Rune. No se ejecutó la suite de Windows.

---

## Resumen ejecutivo

1. **A · Hoy no se puede verificar Linux en esta máquina.** No hay `clang`, `zig`, `gcc`, `cc` ni MSYS2/MinGW en `PATH`, y el `cargo check` cruzado se detiene en `psm v0.1.32`: `failed to find tool "x86_64-linux-gnu-gcc"`. Es un bloqueo de dependencias, no de nuestro crate. La vía más corta para desbloquearlo es Zig (`zig cc`) o una distro WSL; ninguna instala nada por su cuenta.
2. **B · Hay remoto, pero no hay herramientas ni token de GitHub.** `origin` existe, la rama `main` local va 40 commits por delante, `gh` no está instalado y no hay `GH_TOKEN`/`GITHUB_TOKEN`. Además `ci.yml` solo existe en el `HEAD` local: `origin/main` no tiene `.github/`, así que `gh workflow run ci.yml --ref main` fallaría hasta hacer push.
3. **C · El port es grande pero está bien encajado.** Rune cubre ventanas, overlays, bandeja, diálogos, atajos, instancia única, login item, portapapeles de UI y displays; Capturador aporta captura, activación del panel, silueta, portapapeles del worker y servicios del SO. El plan propone 9 pistas de trabajo y descubre tres dependencias que XPLAT-03 no cubría: rutas de usuario basadas en `%LOCALAPPDATA%`/`%USERPROFILE%`, `printscreen` como tipo compartido por `settings`, y `panel_view` dependiendo de `ui`.

---

## A · ¿Podemos verificar Linux localmente?

### A.1 Inventario del entorno

Comandos ejecutados y resultado exacto:

| Comprobación | Resultado |
|---|---|
| `where.exe clang` | no encontrado |
| `where.exe zig` | no encontrado |
| `where.exe gcc` | no encontrado |
| `where.exe cc` | no encontrado |
| `where.exe clang-cl` | no encontrado |
| `Get-Command clang,zig,gcc,cc` | ninguno |
| `rustup target list --installed` | `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu` |
| `rustc --version` / `cargo --version` | `1.100.1 (20ddd0173)` / `1.100.1 (3acc79c0b)` |
| MSYS2 (`C:\msys64`) | no existe |
| LLVM (`C:\Program Files\LLVM`) | no instalado |
| Visual Studio | VS 2022 Community 17.14 con MSVC; solo `lib.exe`/linker, sin `clang.exe` |
| WSL (`wsl -l -v`) | `wsl.exe` existe pero **sin distribuciones instaladas** |
| Docker / Podman | no instalados |

Nota de método: `where clang` en PowerShell es el alias de `Where-Object` y devuelve éxito sin salida; el inventario se hizo con `where.exe` y `Get-Command`.

### A.2 Resultado del check cruzado

```powershell
cargo check --locked --target x86_64-unknown-linux-gnu
```

Salida relevante:

```text
   Compiling psm v0.1.32
error: failed to run custom build command for `psm v0.1.32`
...
  cargo:warning=Compiler family detection failed due to error: ToolNotFound: failed to find tool "x86_64-linux-gnu-gcc": program not found
  error occurred in cc-rs: failed to find tool "x86_64-linux-gnu-gcc": program not found
```

- **Primer crate que falla:** `psm v0.1.32` (build script con `cc-rs`).
- **Siguiente candidato previsible:** `blake3` (también compila C con `cc`), según la línea base XPLAT-00.
- **Clasificación:** bloqueo de **dependencias**, no de nuestro crate. No se llegó a compilar `capturador`.
- No se instaló nada ni se modificó `Cargo.toml`.

### A.3 Qué haría falta para verificarlo localmente

Opciones por coste/beneficio:

1. **Zig portable (recomendada para `cargo check`).** Descargar Zig de ziglang.org (zip portable, sin instalador), ponerlo en `PATH` y:
   ```powershell
   $env:CC_x86_64_unknown_linux_gnu  = "zig cc"
   $env:CXX_x86_64_unknown_linux_gnu = "zig c++"
   $env:AR_x86_64_unknown_linux_gnu  = "zig ar"
   $env:CFLAGS_x86_64_unknown_linux_gnu = "-target x86_64-linux-gnu"
   cargo check --locked --target x86_64-unknown-linux-gnu
   ```
   Zig trae cabeceras de libc para el target, así que cubre `psm` y `blake3` sin sysroot aparte. Riesgo: `cc-rs` debe aceptar `CC` con argumentos (lo hace en versiones recientes) y la asm de `psm` debe ensamblar con el driver de clang de Zig. Si falla, el error dirá exactamente qué crate y por qué.
2. **Clang de LLVM (`winget install LLVM.LLVM`) + sysroot de Linux.** Clang solo no basta: `blake3` incluye `<string.h>`/`<stdlib.h>` y sin sysroot no hay cabeceras de libc. Habría que añadir un sysroot (paquetes de Ubuntu extraídos, o el que trae Zig). Más piezas y más frágil que Zig.
3. **WSL2 con Ubuntu (`wsl --install -d Ubuntu`).** La verificación **real**: `cargo check` y `cargo test` nativos en Linux. Requiere permisos de administrador, reinicio posible y varios GB de disco. Es la única opción que además ejecuta la suite Linux.
4. **MSYS2/MinGW:** no recomendada. Un gcc de MinGW genera objetos PE, no ELF; seguiría haciendo falta un compilador cruzado y un sysroot Linux.

**Conclusión A:** sin instalar un compilador C cruzado (o WSL) no hay verificación Linux local. El usuario decide; el informe no instala nada. Mientras tanto, el `cross-check` de GitHub Actions en `ubuntu-latest` es la verificación autorizada.

---

## B · CI de GitHub

### B.1 Estado del repositorio

| Comprobación | Resultado |
|---|---|
| `git remote -v` | `origin https://github.com/javicordero/capturador.git` (fetch y push) |
| `git status -sb` | `## main...origin/main [ahead 40]` |
| `git branch --show-current` | `main` |
| `gh` | no instalado (`where.exe gh` falla) |
| `GH_TOKEN` / `GITHUB_TOKEN` | no definidos |
| `credential.helper` | `manager` (Git Credential Manager configurado) |
| `git ls-remote --heads origin` (sin prompt) | funciona: el repositorio es público y la lectura no pide credenciales |

Cambios sin commitear relevantes: los informes XPLAT-00/02/03, `docs/github-actions-release.draft.yml`, `docs/winget-manifest.draft.yaml` y `.opencode/` están sin seguimiento.

### B.2 ¿Se puede ejecutar `ci.yml`?

- El workflow local `.github/workflows/ci.yml` tiene `workflow_dispatch: {}`, pero **no está en `origin/main`**: `git ls-tree origin/main` no muestra ningún archivo `.github/`. Se añadió en el commit local `f4d6804`.
- Por tanto, aun instalando `gh` y autenticándose, `gh workflow run ci.yml --ref main` devolvería «workflow no encontrado»: GitHub ejecuta el workflow del ref remoto, no del árbol local.

Comando exacto una vez subido `ci.yml` a `main`:

```powershell
# Requiere gh instalado y autenticado: gh auth login
gh workflow run ci.yml --ref main
# Seguimiento: gh run watch (o gh run list --workflow=ci.yml)
```

Alternativa sin `gh` (REST, requiere un token con permiso `actions:write`):

```powershell
$headers = @{ Authorization = "Bearer $env:GH_TOKEN"; Accept = "application/vnd.github+json" }
Invoke-RestMethod -Method Post -Headers $headers -Body '{"ref":"main"}'   -Uri "https://api.github.com/repos/javicordero/capturador/actions/workflows/ci.yml/dispatches"
```

Riesgos:
- **Push previo obligatorio:** publicar 40 commits de `main` (incluidos los cambios en curso) en el remoto. No se ha hecho ni se hará sin permiso explícito.
- **El workflow corre el código remoto, no el local:** si el árbol local tiene cambios sin commitear, CI no los ve.
- **El `cross-check` solo hace `cargo check`**, no `cargo test`, en Ubuntu/macOS. Para que el backend Linux se ejecute de verdad convendría añadir `cargo test --locked` en `ubuntu-latest` (con `xvfb` y `dbus-run-session` para los tests X11) cuando la captura esté des-gateada.
- Sin `gh` ni token, hoy la única vía de CI es hacer push y esperar el disparo por `push`.

---

## C · Plan de implementación Linux

### C.1 Hechos del árbol actual que condicionan el plan

1. La fachada ya compila en todos los SO (`src/platform/mod.rs`), con `mock` fuera de Windows. `contract_tests.rs` referencia el contrato completo en `windows` (solo Windows) y `mock` (siempre).
2. **El mock ya cubre el contrato entero**, no los 12 símbolos que faltaban cuando se escribió XPLAT-03: tiene `Instance`, `initialize`, `report`, `CaptureVisibility`, `active_display`, `set_panel_no_activate`, `activate_for_keyboard`, `fit_client_size`, `round_window`, `request_rounded_corners`, `sync_compositor` y `open_keyboard_settings_without_window`. El diseño está desactualizado en ese punto.
3. **Fuera de `src/platform` solo hay 53 apariciones de `cfg` de SO**, casi todas en `main.rs`; los únicos usos directos de `windows_sys` fuera del backend están en `src/platform/capture/mod.rs` (captura Win32 aún no migrada del todo) y `src/clipboard.rs` usa `std::os::windows::ffi::OsStrExt`.
4. **`ui` depende de `startup`, `printscreen`, `panel_click_diag`, `clipboard`, `hotkey_host`, `panel_view`...** Des-gatear `ui` sin más no compila; el orden de la §C.6 lo tiene en cuenta.
5. **`preferences`, `batch` y `ui/history_panel` calculan rutas con `%LOCALAPPDATA%` y `folder_picker` con `%USERPROFILE%`.** En Linux esas variables no existen: sin un servicio de rutas de usuario el perfil no se carga, el almacén del lote falla y el historial no encuentra raíz. XPLAT-03 no lo cubría.
6. **`printscreen.rs` es portable a nivel de tipos** (solo usa la fachada de registro): en Linux compila y devuelve `Unsupported`, pero `settings.rs`/`settings_view.rs` necesitan sus tipos, así que debe des-gatearse con `ui`.

### C.2 Estructura de archivos propuesta

```text
src/platform/
├── mod.rs                     # fachada: elige linux/windows/mock; únicos cfg de SO
├── api.rs                     # contrato + helpers puros (language_from_locale, capabilities)
├── geometry.rs                # matemática DPI/cliente/región (ya existe)
├── mock.rs                    # host no soportado (completo)
├── linux/
│   ├── mod.rs                 # reexporta; detección X11/Wayland en runtime
│   ├── capabilities.rs        # PlatformCapabilities según sesión
│   ├── lifecycle.rs           # Instance, initialize (rune::single_instance), report (MessageDialog)
│   ├── window.rs              # active_display, LinuxCaptureHost, cursor, pointer_over_window
│   ├── dpi.rs                 # fit_client_size no-op documentado
│   ├── frame.rs               # round_window (Shape X11), request_rounded_corners/sync_compositor
│   ├── panel.rs               # set_panel_no_activate, activate_for_keyboard (WM_HINTS + foco X11)
│   ├── clipboard.rs           # owner opaco; arboard (X11) / wl-clipboard-rs (Wayland)
│   ├── hotkeys.rs             # ThreadHotkey::Unsupported (Rune cubre el atajo de ventana)
│   ├── sound.rs               # paplay/pw-play/aplay por subproceso
│   ├── shell.rs               # xdg-open; ajustes de teclado = Err
│   ├── locale.rs              # LC_ALL/LANG
│   ├── naming.rs              # localtime_r (libc) con conversión civil→epoch pura
│   ├── folder.rs              # /, $HOME, /mnt, /media, /run/media existentes
│   ├── input.rs               # active_layout_char = None (F7 xkbcommon-dl)
│   ├── theme.rs               # system_theme_dark = fallback (Rune lee el tema)
│   ├── registry.rs            # Unsupported (XDG no es registro)
│   ├── desktop.rs             # login item con Rune + tema
│   ├── diagnostics.rs         # no-op/log portable (F2)
│   ├── session.rs             # detección pura X11/Wayland (probada en todos los hosts)
│   └── x11/
│       ├── mod.rs
│       ├── connection.rs      # RustConnection perezosa compartida (patrón de Rune query.rs)
│       ├── pointer.rs         # QueryPointer, foco, _NET_ACTIVE_WINDOW
│       ├── wm.rs              # WM_HINTS, _NET_WM_STATE, foco
│       └── shape.rs           # máscara redondeada (rectángulos por barrido)
├── capture/
│   ├── mod.rs                 # contrato portable + dispatch cfg
│   ├── overlay.rs             # puente OverlayHandle <-> worker (canal)
│   ├── portal_wire.rs         # helpers puros del portal (opciones, ruta, URI, respuesta)
│   ├── geometry.rs            # (ya existe) + geometría X11 pura
│   ├── pixels.rs              # (ya existe) + BGRX/BGR24 -> RGBA
│   ├── limits.rs              # (ya existe)
│   ├── windows/               # captura Win32 (XPLAT-02)
│   └── linux/
│       ├── mod.rs             # dispatch X11/Wayland en runtime
│       ├── x11.rs             # root GetImage, RandR, EWMH, picker y overlay de región
│       └── wayland.rs         # portal Screenshot (zbus)
└── macos/                     # fuera del alcance de este informe
```

### C.3 Mapa símbolo de fachada → implementación Linux

Convención: **X11** = implementación real; **Wayland** = real, degradada o `Err` honesto. Todos los archivos viven bajo `src/platform/linux/` salvo los de captura.

| Símbolo | Archivo | X11 | Wayland | API Rune / nota |
|---|---|---|---|---|
| `Instance` | `lifecycle.rs` | struct unitaria, `Drop` no-op | igual | El estado de instancia vive en Rune; no hay handle propio. |
| `initialize()` | `lifecycle.rs` | `rune::single_instance("com.capturador.Capturador")`; `false` → `Err("Capturador ya está abierto.")` | igual | Rune: socket en `$XDG_RUNTIME_DIR` + nombre D-Bus `com.capturador.Capturador`; fallback fuera de `XDG_RUNTIME_DIR` documentado en Rune. |
| `report(&str)` | `lifecycle.rs` | `rune::MessageDialog::info(msg).title("Capturador").show()`; si `None`, `eprintln!` | igual | Rune usa zenity/kdialog en Linux; sin helper no hay diálogo. |
| `active_display()` | `window.rs` | `rune::DisplayTarget::UnderPointer` | igual | Rune resuelve `X11Crtc/X11Output` o el último output; no duplicamos `NativeDisplayId`. |
| `CaptureVisibility` (+ `hide_windows`, `restore`, `restore_if`) | `window.rs` + `api.rs` | `api::CaptureVisibility<LinuxCaptureHost>` | igual | Motor portable ya existente. Host: `foreground()` = `_NET_ACTIVE_WINDOW` (fallback `get_input_focus`); `hide()` = `window.hide_now()`; `show()` = `window.show()` + `window.focus()` si se pide. |
| `cursor_position()` | `window.rs` → `x11/pointer.rs` | `query_pointer(root)` → `Some((root_x, root_y))` | `None` | Wayland no permite observar el puntero global. |
| `pointer_over_window(&WindowHandle)` | `window.rs` | cursor + `window.placement()` (`content_position`, `content_size`, `scale`) | `false` | `placement()` es de Rune; en X11 da píxeles físicos. |
| `fit_client_size(&WindowHandle, f32, f32)` | `dpi.rs` | `Ok(())` documentado | igual | La inflación de `AdjustWindowRectExForDpi` es un defecto Win32; en X11/Wayland manda el tamaño de cliente de Rune. |
| `round_window(&WindowHandle, f32)` | `frame.rs` + `x11/shape.rs` | Shape `BOUNDING` con rectángulos redondeados sobre el XID | `Ok(())` documentado | X11: `with_raw_handle` → XID; `get_geometry`; `shape_rectangles(SO::SET, SK::BOUNDING, ...)`. Wayland no tiene recorte de servidor: la tarjeta transparente ya dibuja el redondeo. |
| `request_rounded_corners(&WindowHandle)` | `frame.rs` | `Ok(())` | `Ok(())` | Solo tiene sentido con DWM. |
| `sync_compositor()` | `frame.rs` | round-trip `get_input_focus().reply()` (o `conn.sync()`) | `Ok(())` | Wayland confirma con commit/frame callback de Rune. |
| `set_panel_no_activate(&WindowHandle, bool)` | `panel.rs` + `x11/wm.rs` | `WM_HINTS.input = !no_activate` + `_NET_WM_STATE` `SKIP_TASKBAR`/`ABOVE` por `ClientMessage` | `Ok(())` documentado | El WM puede ignorar hints tardíos (riesgo §C.8). Wayland: decide el compositor. |
| `activate_for_keyboard(&WindowHandle)` | `panel.rs` + `x11/wm.rs` | `WM_HINTS.input = true`, `set_input_focus(PARENT, xid, CURRENT_TIME)`, `_NET_ACTIVE_WINDOW` | `window.focus()` best effort | Wayland no garantiza foco sin token de activación. |
| `ClipboardOwner` | `clipboard.rs` | tipo opaco | igual | El worker no tiene `Tx`, así que no usa la API de portapapeles de Rune ligada a UI. |
| `ClipboardBlock` + `with_len` | `clipboard.rs` | `Vec<u8>` con relleno en sitio | igual | Igual que el mock actual. |
| `with_clipboard_owner` | `clipboard.rs` | `write(&ClipboardOwner)` | igual | Sin ventana propietaria en Unix. |
| `clipboard_sequence()` | `clipboard.rs` | `0` | `0` | X11 no tiene contador; la guarda de carrera queda best effort. |
| `ClipboardOwner::publish` | `clipboard.rs` | arboard: file list / PNG / texto | wl-clipboard-rs `copy_multi` | Ver §C.4.3: arboard solo ofrece un contenido a la vez; multi-formato X11 completo queda para F7. |
| `HotkeyError` | `hotkeys.rs` | reexport de `crate::platform::HotkeyError` | igual | Ya unificado en `api.rs`. |
| `ThreadHotkey` + `spawn`/`stop` | `hotkeys.rs` | `spawn` → `Err(Unsupported)`; `stop` no-op | igual | Rune cubre el atajo de ventana (`AppHandle::register_shortcut`); `Chord::needs_thread_hotkey()` ya devuelve `false` fuera de Windows. |
| `RegistryKey` + métodos, `delete_key`, `delete_tree`, `read_hkcu_string` | `registry.rs` | `Unsupported` / `None` | igual | XDG no es un registro; los ajustes van a `preferences.json`. |
| `system_theme_dark(fallback)` | `theme.rs` | `fallback` | igual | Rune ya lee GSettings/portal y `ColorScheme`; no duplicamos. |
| `open_keyboard_settings_without_window()` | `shell.rs` | `Err("Los ajustes de teclado no tienen una página única en Linux")` | igual | No hay `ms-settings` equivalente. |
| `open_in_default_app(path)` | `shell.rs` | `xdg-open <path>` | igual | Subproceso corto; error si `xdg-open` falta. |
| `play_sound(wav)` | `sound.rs` | `paplay -` → `pw-play -` → `aplay -q -` | igual | WAV por stdin en un hilo corto; silencio si no hay reproductor. |
| `active_layout_char(vk)` | `input.rs` | `None` | `None` | F7 opcional con `xkbcommon-dl` (ya en lock); `ToUnicodeEx` se queda en Windows. |
| `local_time(utc)` | `naming.rs` | civil→epoch puro + `libc::localtime_r` | igual | `libc 0.2.191` ya en lock; sin crate de zonas horarias. |
| `logical_drives()` | `folder.rs` | `/ `, `$HOME`, `/mnt`, `/media`, `/run/media` existentes | igual | Solo lo usa `folder_picker`; aun así se implementa honesto. |
| `system_ui_language()` | `locale.rs` | `LC_ALL` → `LANG` → `LC_MESSAGES`; primario `es` → Spanish | igual | Helper puro `language_from_locale` compartido con `mock` y probado en todos los hosts. |
| `capabilities()` | `capabilities.rs` | ver §C.4.1 | ver §C.4.1 | Lee la sesión en runtime. |
| `diag_mark_external` (fachada de captura) | `capture/linux/mod.rs` | no-op (o `eprintln` con `CAPTURADOR_DIAG=1`) | igual | El probe QPC de Windows no se porta. |
| `Region`, `CaptureMode`, `encode_capture_png` | `capture/mod.rs` | compartidos | compartidos | Ya portables. |
| `capture(mode)` | `capture/linux/{mod,x11,wayland}.rs` | ver §C.4.2 | portal | Dispatch por sesión en runtime. |
| `select_region()` | `capture/linux/{mod,x11,wayland}.rs` | overlay Rune | portal interactivo | Ver §C.4.2. |

Además, para que la UI existente compile:

| Símbolo auxiliar | Archivo | X11/Wayland | Nota |
|---|---|---|---|
| `data_dir()`, `config_dir()`, `home_dir()` (nuevo en el contrato) | `api.rs` + cada backend | XDG: `$XDG_DATA_HOME`/`$XDG_CONFIG_HOME`/`$HOME` con fallback | Necesario por `preferences`, `batch` y `history_panel` (§C.1.5). |
| `test_support::fake_host()` | `hotkeys.rs` (test) | host falso portable | `hotkey_host.rs:417` lo llama en pruebas; hoy solo existe en Windows. |
| `window_hwnd`, `window_dpi`, `window_state`, `install_window_diagnostics`, `DiagMessage` | `diagnostics.rs` | no-op declarado | Solo los usa `panel_click_diag`, que sigue siendo Windows-only en F2; no entran en el contrato portable. |

### C.4 Detalle por servicio

#### C.4.1 Ciclo de vida, ventana, panel y silueta

**`linux/lifecycle.rs`**
- `const APP_ID: &str = "com.capturador.Capturador";`
- `initialize`: `if !rune::single_instance(APP_ID) { return Err("Capturador ya está abierto.".into()); } Ok(Instance)`.
- `report`: `MessageDialog::info(message).title("Capturador").show()`; `show()` devuelve `Option<usize>`; `None` → `eprintln!`.
- `Instance` sin campo: en Unix el nombre lo libera el proceso al salir (`release_instance` no hace falta en `Drop`).

**`linux/window.rs`**
- `active_display` = `UnderPointer`.
- `LinuxCaptureHost`: `Window = rune::WindowHandle`.
  - `foreground`: `x11::pointer::active_window()` (lee `_NET_ACTIVE_WINDOW`; si es 0, `get_input_focus().focus`). Wayland: `0`.
  - `hide`: `with_raw_handle` para comprobar que existe; `window.hide_now()` (en Linux es `hide()`); devuelve `Ok(Some(focused))` con `focused = foreground() == xid`. Si el handle ya no existe → `Ok(None)`.
  - `show`: `window.show()`; si `focus`, `window.focus()`; devuelve `true` (best effort; X11 puede rechazar el foco).
- `cursor_position`: `query_pointer(root)` en X11; `None` en Wayland.
- `pointer_over_window`: `cursor_position` + `window.placement()`; comparar el punto físico con `content_position..content_position+content_size`.

**`linux/panel.rs` + `linux/x11/wm.rs`**
- `set_panel_no_activate(window, want)`:
  - X11: obtener XID; leer `WM_HINTS` (`get_property(WM_HINTS)` o protocolo TWM); fijar el bit `input` a `!want`; `change_property` `WM_HINTS`; enviar `_NET_WM_STATE` con `SKIP_TASKBAR` y `ABOVE` cuando `want`.
  - Wayland: `Ok(())` documentado (el compositor decide); `capabilities().panel_no_activate = false`.
- `activate_for_keyboard(window)`: X11 `WM_HINTS.input = true`, `set_input_focus(InputFocus::PARENT, xid, x11rb::CURRENT_TIME)`, `_NET_ACTIVE_WINDOW` ClientMessage (source indication 1). Wayland: `window.focus()` y `Ok(())` best effort.

**`linux/frame.rs` + `linux/x11/shape.rs`**
- `round_window`: XID, `get_geometry`, escala vía `placement().scale`, `region_radius_px` (ya existe), `rounded_rect_rects(w, h, radius)` (nueva función pura: rectángulos por barrido que aproximan la curva; probada en todos los hosts), `shape_rectangles(SO::SET, SK::BOUNDING, ClipOrdering::UNSORTED, xid, 0, 0, &rects)` + `check()`.
- `request_rounded_corners`: `Ok(())`.
- `sync_compositor`: X11 `conn.sync()` (round-trip); Wayland `Ok(())`.

#### C.4.2 Captura

Dispatch en `capture/linux/mod.rs`:
```rust
fn wayland() -> bool { crate::platform::linux::session::is_wayland() }
pub fn capture(mode: CaptureMode) -> Result<Option<Region>, String> {
    if wayland() { wayland::capture(mode) } else { x11::capture(mode) }
}
```

**X11 (`capture/linux/x11.rs`)**
1. Abrir `RustConnection` con `x11rb::connect(None)` (por llamada; el worker es un hilo distinto y no comparte la conexión de la UI).
2. `root = conn.setup().roots[screen].root`; geometría con `get_geometry(root)`.
3. Modos:
   - `Desktop`: rect `(0, 0, w, h)`.
   - `Monitor`: `randr_get_monitors(root, true).reply().monitors` (`MonitorInfo { x, y, width, height, primary, .. }`); elegir el monitor que contiene el puntero (`query_pointer`), si no el más cercano.
   - `Primary`: el monitor con `primary == true`; si RandR falla, el rect completo de root.
   - `Window`: picker EWMH (§C.4.2), luego capturar su rect de marco.
   - `Region`: overlay de selección (§C.4.2).
4. `snapshot(rect)`:
   - Recortar `rect` contra `(0,0,w,h)` (en X11 no hay orígenes negativos: el root empieza en 0,0).
   - `check_snapshot_size` (reusar `limits.rs`).
   - `get_image(ImageFormat::ZPixmap, root, x, y, width, height, !0)`.
   - `bits_per_pixel` desde `setup().pixmap_formats` para `reply.depth`.
   - Conversión: 32 bpp → BGRX (LSBFirst) a RGBA; 24 bpp → BGR24 con filas alineadas a 4 bytes; otro → `Err("profundidad de pantalla no soportada: {depth}")`. Alfa siempre 255.
5. Picker de ventana:
   - `_NET_CLIENT_LIST_STACKING` (orden de apilado; fallback `_NET_CLIENT_LIST`), propiedad `WINDOW[]`.
   - Filtrar: `_NET_WM_PID` distinto del propio; `get_window_attributes(win).map_state == MapState::VIEWABLE`; `_NET_WM_WINDOW_TYPE` fuera de `DESKTOP/DOCK/TOOLBAR/MENU/SPLASH`; `_NET_WM_STATE_HIDDEN` fuera.
   - Nombre: `_NET_WM_NAME` (UTF8) o `WM_NAME`.
   - Rect: `translate_coordinates(win, root, 0, 0)` + `get_geometry(win)` + `_NET_FRAME_EXTENTS` (left, right, top, bottom).
   - La UI del picker es un overlay Rune con `OverlayInput::Regions`, rectángulo resaltado y clic para elegir; Escape cancela (igual que el de región).
6. Overlay de región (puente `capture/overlay.rs`):
   - El worker tiene `AppHandle` (ya lo usa `capture_flow` para `handle.update`).
   - `let displays = rune::displays();` elegir el display bajo el puntero (`Display { id, position, size, scale, .. }`).
   - Capturar **antes** de mostrar el overlay el rect del display en píxeles físicos.
   - `let pixels = rune::Pixels::from_rgba(w, h, rgba);`
   - `app.overlay(move || (OverlaySpec { name: "capturador-region", size: (logical_w, logical_h), interactive: true, view, .. }.options(OverlayOptions { placement: Some(FullScreen), display: DisplayTarget::Id(display.id), keys: KeyPolicy::OnDemand, input: OverlayInput::Regions, ..Default::default() }).on_key(|s, ev, _| s.on_key(ev)), RegionState { pixels, start: None, end: None, tx })` (`AppHandle::overlay` es `&self`, hilo-agnóstico y devuelve `OverlayHandle` al instante).
   - La vista usa `el::canvas()` (o imagen) con `El::hit()` y `El::on_drag`: `Drag { phase: Phase::{Down,Move,Up}, x, y, start_x, start_y }`; en `Up` se envía `RegionReply::Selected { left, top, right, bottom }` por un `mpsc` y se pinta el rectángulo de selección + grosor + etiqueta `WxH px` con el frame congelado de fondo.
   - `El::on_escape` (o `on_key`) envía `RegionReply::Cancelled`.
   - El worker espera en `rx.recv_timeout(120 s)`; al recibir, `handle.close()` y devuelve. En timeout: cerrar y `Err`.
   - Conversión puntos→físicos: `px = (x * scale).round()` y sumar `display.position`; luego `crop_rgba` (ya puro) sobre el frame congelado.
   - Limitación consciente de F3: la selección cubre el display bajo el puntero, no el escritorio virtual completo (en X11 todos los monitores forman un único root y Rune coloca overlays por display). Para multi-monitor completo haría falta validar `OverlayPlacement::Rect` sobre `DisplayTarget::Primary` (Rune documenta que el rect puede caer en otro display); queda como mejora posterior y se documenta en la UI.

**Wayland (`capture/linux/wayland.rs`)**
- `org.freedesktop.portal.Screenshot` por `zbus::blocking`:
  - `Connection::session()`; objeto `/org/freedesktop/portal/desktop`, interfaz `org.freedesktop.portal.Screenshot`, método `Screenshot(parent_window: &str, options: HashMap<&str, Value>) -> ObjectPath`.
  - Opciones: `handle_token` (s), `interactive` (b), `modal` (b=false).
  - Suscribirse a `org.freedesktop.portal.Request::Response(u response, a{sv} results)` **antes** de la llamada, a la ruta esperada `/org/freedesktop/portal/desktop/request/{sender}/{token}` (`sender` sin `:`, con `.`→`_`); así no se pierde la respuesta rápida.
  - `response = 0`: `results["uri"]` → decodificar `file://` con porcentaje → leer PNG → `image` → RGBA → borrar el temporal. `1`: cancelado (`Ok(None)`). `2`: `Err`.
- Modos: `Region` → `interactive=true`; `Desktop/Monitor/Primary` → `interactive=false` (el portal da el escritorio completo; `Monitor/Primary` se documentan como degradados); `Window` → `Err("La captura de ventana no está disponible en Wayland.")`.

#### C.4.3 Portapapeles

Contrato del worker: `with_clipboard_owner(|owner| owner.publish(sequence, &mut formats))` con bloques ya serializados.

- `ClipboardBlock`: `Vec<u8>` con `with_len` (idéntico al mock).
- `with_clipboard_owner`: ejecuta el callback; no hay ventana propietaria.
- `clipboard_sequence`: `0`.
- `publish`:
  - **X11**: `arboard::Clipboard` guardado en un `Mutex<Option<_>>` estático del proceso (el servidor X11 exige que el dueño siga vivo para servir la selección; si se suelta, el contenido desaparece al terminar el worker). Prioridad documentada si llegan varios formatos: `FileList` → `set().file_list`, si no `Png` → `set_image` (decodificar PNG a RGBA), si no `UnicodeText` → `set_text`, si no `Dib/DibV5` → convertir a PNG y publicar imagen. `PreferredDropEffect`, `CanUploadToCloudClipboard` y `CanIncludeInClipboardHistory` son no-op documentados.
  - **Limitación real:** arboard sirve un contenido por vez, no varios targets simultáneos. Un lote con imagen + lista de archivos + texto no puede publicarse entero en X11 con arboard. F7 lo resuelve con un dueño de selección propio sobre x11rb que sirva `image/png`, `text/uri-list` y `text/plain;charset=utf-8`.
  - **Wayland**: `wl-clipboard-rs` `copy::Options::copy_multi` con `MimeSource` por formato (`image/png`, `text/uri-list`, `text/plain;charset=utf-8`); por defecto sirve en un hilo.
- `expected_sequence` se ignora en ambas vías (no hay contador fiable): documentar.

#### C.4.4 Servicios del sistema

- **Sonido (`sound.rs`):** elegir el primer reproductor disponible (`paplay`, `pw-play`, `aplay -q`) y escribir el WAV por stdin en un hilo corto; nunca bloquea la captura ni cambia su resultado. Función pura `choose_player(&[bool]) -> Option<Player>` probada en todos los hosts.
- **Shell (`shell.rs`):** `xdg-open` con el path; `open_keyboard_settings_without_window` devuelve `Err` con el texto de usuario.
- **Idioma (`locale.rs`):** `LC_ALL`, luego `LANG`, luego `LC_MESSAGES`; primario `es` → `Spanish`. Helper puro en `api.rs` para compartirlo con `mock`.
- **Hora local (`naming.rs`):** conversión civil→epoch (algoritmo de días desde 1970) probada con fechas conocidas, `libc::localtime_r` para la zona actual; rango de año validado como en Windows.
- **Unidades (`folder.rs`):** candidatas `/`, `$HOME`, `/mnt`, `/media`, `/run/media`; se filtran por existencia y se deduplican; función pura sobre una lista inyectada.
- **Registro (`registry.rs`):** `RegistryKey` vacío con todos los métodos → `RegistryError::Unsupported`; `read_hkcu_string` → `None`; `delete_key`/`delete_tree` → `Unsupported`.
- **Tema (`theme.rs`):** `system_theme_dark(fallback) = fallback`; Rune ya expone `ColorScheme`/`desktop_setting`.
- **Layout de teclado (`input.rs`):** `None`; F7 podría usar `xkbcommon-dl` (en lock) para X11.
- **Login item (`desktop.rs`):** envolver `rune::login_item_status()` / `rune::set_login_item(bool) -> Result<LoginItemStatus, LoginItemError>`; `startup.rs` pasa a llamarlo en F7 (hoy usa el registro bajo `cfg(windows)`).
- **Diagnóstico (`diagnostics.rs`):** `diag_mark_external` no-op o `eprintln` bajo `CAPTURADOR_DIAG`; el subclass Win32 de `panel_click_diag` no se porta. `panel_click_diag` sigue Windows-only.

#### C.4.5 Capacidades

`capabilities()` consulta la sesión en runtime:

| Capacidad | X11 | Wayland |
|---|---|---|
| `capture` | true | true (portal) |
| `window_capture` | true | false |
| `capture_exclusion` | false | false |
| `global_pointer` | true | false |
| `global_hotkeys` | true | true (portal; puede pedir permiso) |
| `printscreen_setup` | false | false |
| `panel_no_activate` | true | false |
| `tray` | true (si hay host SNI) | true (si hay host SNI) |
| `dialogs` | true (zenity/kdialog) | true |
| `login_item` | true (XDG) | true |
| `clipboard` | true | true |
| `registry` | false | false |
| `system_theme` | true (Rune) | true |
| `sound` | true | true |

Prueba: dos literales completos (X11 y Wayland) como en `windows/capabilities.rs`.

### C.5 Descubrimientos que XPLAT-03 no cubría y su plan

1. **Rutas de usuario (`%LOCALAPPDATA%`, `%USERPROFILE%`).**
   - `src/preferences.rs:1006` (`default_path`), `src/batch.rs:152` (`Store::new`), `src/ui/history_panel.rs:417` (`history_root`), `src/folder_picker.rs:220`.
   - Plan: añadir al contrato `data_dir()`, `config_dir()` y `home_dir()`; Windows devuelve `LOCALAPPDATA`, `APPDATA`/`LOCALAPPDATA`, `USERPROFILE`; Linux XDG con fallback (`$XDG_DATA_HOME` o `~/.local/share`, `$XDG_CONFIG_HOME` o `~/.config`, `$HOME`); macOS `~/Library/Application Support`, `~/Library/Preferences`, `$HOME`. Actualizar `mock`, `contract_tests` y llamadores. Sin esto la app arranca en Linux sin preferencias y sin almacén de capturas.
2. **`printscreen` compartido por `settings`.** `settings.rs:394` guarda `Option<printscreen::Summary>` y `settings_view` lo pinta. Plan: des-gatear `printscreen` (compila con el backend de registro `Unsupported`) y mantener `printscreen_setup` Windows-only. Alternativa: `cfg(windows)` en los campos y vistas; más invasiva.
3. **`panel_view` depende de `ui::State`.** El orden de XPLAT-03 (panel_view en etapa 1, ui en etapa 2) no compila; ambos pasan a la etapa 2.
4. **`ui` depende de `startup` y `panel_click_diag`.** Plan: des-gatear `startup` (ya tiene ramas no-Windows) y posteriormente sustituirlo por `rune::set_login_item`; dejar `panel_click_diag` Windows-only y `cfg(windows)` sus 4 llamadas (`ui/run.rs:191`, `ui/panel.rs:71,86,89`).
5. **`src/clipboard.rs` es Windows-only de facto** (`std::os::windows::ffi::OsStrExt`, `CF_HDROP`, DIB). Plan: partirlo en `src/clipboard/mod.rs` (API portable `sequence`, `publish`, `publish_paths`), `windows.rs` (serialización actual) y `linux.rs` (MIME: `text/uri-list`, `image/png`, `text/plain;charset=utf-8`).
6. **`hotkey_host` test_support** usa `platform::test_support::fake_host`, que solo existe en Windows. Plan: `#[cfg(windows)]` en ese módulo de pruebas o un `fake_host` portable en `linux/hotkeys.rs`.

### C.6 Retirada del gate maestro de `main.rs` por etapas

La tabla de XPLAT-03 se corrige con las dependencias reales del árbol:

| Etapa | Módulos que se des-gatean | Se quedan gateados | Criterio de salida |
|---|---|---|---|
| 0 (hecha) | `platform` | resto | La suite de `platform::` corre en los tres SO con `mock`/backend. |
| 1 · núcleo puro | `batch`, `combine`, `hotkeys`, `i18n`, `naming`, `preferences`, `sound`, `history`, `history_runtime`, `gallery`, `pin`, `screenshots`, `panel_state`, `panel_theme`, `panel_thumbs`, `settings_texts`, `tray_runtime`, `printscreen` | `ui` y sus dependientes, `capture`, `printscreen_setup`, `panel_click_diag` | `cargo check` Windows verde y `cargo check --target linux` (con compilador cruzado o CI) verde para estos módulos. |
| 2 · shell de UI | `ui`, `panel_view`, `toast`, `settings`, `settings_view`, `pin_runtime`, `panel_activation`, `hotkey_host`, `clipboard` (partido), `icons`, `startup`; `cfg(windows)` en las llamadas a `panel_click_diag`; `fn main()` único con `#[cfg(windows)]` solo para Impr Pant y el shot `printscreen` | `capture`, `printscreen_setup`, `panel_click_diag` | La app arranca en Linux X11: panel, bandeja, Ajustes, instancia única y atajos de ventana. |
| 3 · captura X11 | `capture`; `platform/capture/linux/{mod,x11}` y puente de overlay | `printscreen_setup`, `panel_click_diag` | Captura X11 bajo Xvfb y manual; 105 tests puros de captura en Linux. |
| 4 · Wayland | nada nuevo de `cfg` (el backend `linux` elige en runtime) | igual | Portal probado manualmente; degradaciones visibles. |
| 5 · macOS | los módulos que macOS implemente; `platform/mod.rs` mapea macOS a `mock` hasta F5 | `printscreen*`, `panel_click_diag` | `cargo check`/`test` en `macos-latest`. |
| 6 · F7 | `startup` pasa a Rune login item; `panel_click_diag` queda Windows-only declarado | `printscreen_setup` (feature Windows) | `main.rs` sin gate salvo `windows_subsystem` y dos hojas Windows-only. |

Regla: no se retira un gate hasta que el módulo compile contra el backend nuevo **y** sus tests corran en ese SO o se marquen `#[ignore]` con motivo.

### C.7 Dependencias de `Cargo.toml`

Todas las versiones ya están en `Cargo.lock` (verificado): `x11rb 0.13.2`, `arboard 3.7.0`, `libc 0.2.191`, `zbus 5.19.0`, `wl-clipboard-rs 0.9.5`, `xkbcommon-dl 0.4.2` (futuro), `core-graphics 0.23.2` y `objc2*` (macOS).

```toml
[target.'cfg(target_os = "linux")'.dependencies]
x11rb = { version = "0.13", features = ["randr", "shape"] }
arboard = { version = "3.7", default-features = false, features = ["wayland-data-control", "image-data"] }
libc = "0.2"
zbus = { version = "5.19", default-features = false, features = ["blocking-api", "async-io"] }
wl-clipboard-rs = "0.9"

# macOS (F5; ya en lock vía Rune)
[target.'cfg(target_os = "macos")'.dependencies]
libc = "0.2"
core-graphics = "0.23"
objc2 = "0.6"
objc2-app-kit = "0.3"
objc2-foundation = "0.3"
objc2-quartz-core = "0.3"
```

Notas:
- `x11rb` con `dl-libxcb`/`allow-unsafe-code` los activa Rune por su feature `x11`; Capturador solo declara las extensiones que usa (`randr`, `shape`). Si se quiere independencia de Rune, añadirlos también.
- `arboard` y `wl-clipboard-rs` ya entran por Rune en Linux; declararlos solo hace explícita la dependencia.
- `image` ya es dependencia directa (se usa para decodificar el PNG del portal).
- No se añade ningún crate de audio, atajos, diálogos, bandeja, drag-out, instancia única, login item ni tema: Rune los cubre o se resuelven con `std::process::Command`.

### C.8 Pruebas puras/mocks que corren también en Windows

| Qué | Archivo | Cómo se prueba sin Linux |
|---|---|---|
| Detección de sesión X11/Wayland (prioridad `WAYLAND_DISPLAY`/`XDG_SESSION_TYPE`/`DISPLAY`) | `src/platform/session.rs` (módulo compartido sin dependencias) | Función pura `detect(|name| Option<String>)` con tabla de entornos. |
| Rutas XDG (`data_dir`, `config_dir`, `home_dir`) | `src/platform/api.rs` o helper compartido | Entrada de entorno inyectada; casos con y sin `XDG_*`. |
| Idioma desde `LC_ALL`/`LANG` | `api.rs` | `language_from_locale("es_ES.UTF-8")`, "C", "en_US", vacío. |
| Geometría X11: clamp al root, monitor bajo el puntero, puntos→píxeles con escala | `capture/geometry.rs` | Funciones puras con rects i32 y escala f64. |
| Rectángulos del redondeo (barrido) | `platform/geometry.rs` | `rounded_rect_rects(w, h, radius)`: cada rect dentro de bounds, área monótona, esquinas vacías. |
| Conversión BGRX/BGR24 → RGBA y recorte | `capture/pixels.rs` | Buffers sintéticos; alfa 255; sin tocar X11. |
| Parseo EWMH: lista de ventanas, tipos, frame extents | `capture/linux/x11.rs` (parte pura) | Bytes `WINDOW[]`/átomos sintéticos inyectados. |
| Portal: opciones, ruta de request esperada, URI `file://` con `%20`, decodificación de `Response` | `capture/portal_wire.rs` | Sin D-Bus: valores `zvariant` construidos a mano. |
| Mapeo de teclas X11 keysym→char (F7) | `linux/input.rs` | Tabla pura de keysyms conocidos. |
| Selección de reproductor de sonido | `linux/sound.rs` | `choose_player(&[bool; 3])`. |
| Unidades existentes | `linux/folder.rs` | `existing_roots(candidatas, |p| bool)`. |
| Capacidades X11 vs Wayland | `linux/capabilities.rs` | Dos literales completos sobre una sesión inyectada. |

Los tests que necesitan servidor X real (GetImage, RandR, EWMH, Shape) se marcan `#[ignore]` y se corren en CI Ubuntu con `Xvfb`.

### C.9 Riesgos X11 concretos y mitigación

| Riesgo | Detalle | Mitigación |
|---|---|---|
| Multi-monitor RandR | Monitores solapados, `automatic`, CRTC sin monitor, `primary` ausente. | `get_monitors` con fallback a root completo; elegir por puntero y si no el más cercano; probar 1/2/3 monitores en Xvfb. |
| Coordenadas | X11 root no tiene orígenes negativos (a diferencia de Win32); los monitores sí pueden estar desplazados dentro del root. | Trabajar siempre en coordenadas de root y recortar; no reutilizar la lógica de "negative origin" de Windows sin probarla. |
| DPI | El root X11 es píxeles físicos, pero el overlay se coloca en puntos lógicos con `Display.scale`. | Capturar por display y convertir puntos→píxeles con `scale`; probar 100/150/175 % y escala fraccional. |
| Captura de ventana EWMH | Ventanas reparentadas, marcos del WM, ventanas ocultas, ventanas propias, ARGB/32-bit. | `_NET_FRAME_EXTENTS` + `translate_coordinates` + filtro de PID propio + clamp; documentar oclusión (GetImage del root ve lo que hay encima). |
| Overlay sin exclusión | En Linux no hay `WDA_EXCLUDEFROMCAPTURE`. | Ocultar panel/HUD/galería antes de capturar (`CaptureVisibility`) + `sync_compositor`; el overlay pinta el frame congelado, no el escritorio vivo. |
| Foco del panel | `WM_HINTS` puede aplicarse solo al mapear; GNOME/KDE/XFCE difieren. | Aplicar antes del primer show si se puede; revertir al hacer clic; probar 2–3 WMs; si el WM ignora, documentar y ofrecer atajo. |
| Portapapeles de selección | X11 exige un dueño vivo que sirva la selección; al terminar el worker se pierde. | `Clipboard` estático del proceso en `linux/clipboard.rs`; documentar que cerrar la app pierde el contenido si no hay clipboard manager. |
| Atajos | `Print` puede estar ocupado por el escritorio; el portal Wayland puede pedir permiso. | Rune `register_shortcut` devuelve `Conflict`/`PermissionDenied`; defaults por SO y fallback `Ctrl+Alt+C`. |
| Overlay de región y foco teclado | X11 override-redirect no recibe foco del WM; Rune lo pide con `KeyPolicy::OnDemand`. | Usar `OverlayInput::Regions` + `KeyPolicy::OnDemand`; Escape por `El::on_escape`; timeout en el worker. |
| Wayland sin portal | Sin `xdg-desktop-portal` no hay captura ni diálogos. | `Err` honesto con mensaje; `capabilities().capture` podría degradarse si la conexión falla en runtime. |
| Hilos de AppKit/GTK | En Linux la bandeja SNI corre en su hilo (Rune lo hace); el overlay debe crearse con `AppHandle::overlay` desde cualquier hilo. | No crear ventanas fuera de Rune; usar el handle. |

### C.10 Pistas de trabajo propuestas

Cada pista es un conjunto de archivos con un criterio de aceptación propio.

1. **L0 · Cimientos portables**
   - Archivos: `src/platform/api.rs`, `src/platform/session.rs` (nuevo), `src/platform/geometry.rs`, `src/platform/mock.rs`, `src/platform/contract_tests.rs`.
   - Trabajo: `language_from_locale`, `data_dir`/`config_dir`/`home_dir` en el contrato, detección de sesión pura, `rounded_rect_rects`.
   - Aceptación: tests puros en Windows; `mock` declara el contrato completo.

2. **L1 · Ciclo de vida y ventana**
   - Archivos: `src/platform/linux/{mod,lifecycle,window,dpi,panel,frame,capabilities}.rs`, `src/platform/linux/x11/{mod,connection,pointer,wm,shape}.rs`.
   - Trabajo: instancia única con Rune, reporte con MessageDialog, CaptureVisibility X11, cursor, hints de panel, Shape.
   - Aceptación: `cargo check` Linux; la segunda instancia sale con «Capturador ya está abierto».

3. **L2 · Portapapeles**
   - Archivos: `src/platform/linux/clipboard.rs`, `src/clipboard/mod.rs`, `src/clipboard/windows.rs`, `src/clipboard/linux.rs`, `src/ui/clipboard_output.rs`.
   - Trabajo: partir `src/clipboard.rs`; arboard X11 con dueño estático; wl-clipboard-rs multi-MIME en Wayland; mapeo de formatos a MIME.
   - Aceptación: tests de serialización MIME en Windows; publicación real probada en Linux.

4. **L3 · Servicios del SO**
   - Archivos: `src/platform/linux/{sound,shell,locale,naming,folder,input,theme,registry,desktop,hotkeys,diagnostics}.rs`.
   - Trabajo: los servicios de la tabla §C.3.
   - Aceptación: tests puros; ningún `Ok(())` mentiroso (cada no-op con doc y capacidad).

5. **L4 · Rutas de usuario y arranque**
   - Archivos: `src/preferences.rs`, `src/batch.rs`, `src/ui/history_panel.rs`, `src/folder_picker.rs`, `src/startup.rs`.
   - Trabajo: usar la fachada de rutas; login item con Rune en F7 (o dejar el stub no-Windows en F2).
   - Aceptación: `preferences::default_path()` funciona con `HOME` en Linux (test puro con entorno inyectado).

6. **L5 · Captura X11**
   - Archivos: `src/platform/capture/{mod,overlay,portal_wire}.rs`, `src/platform/capture/{geometry,pixels,limits}.rs`, `src/platform/capture/linux/{mod,x11,wayland}.rs`.
   - Trabajo: snapshot root, RandR, picker EWMH, overlay Rune de región, portal Wayland.
   - Aceptación: tests puros en Windows; tests X11 bajo Xvfb en CI; captura manual de los 5 modos.

7. **L6 · Des-gate de UI y main**
   - Archivos: `src/main.rs`, `src/ui/run.rs`, `src/ui/panel.rs`, `src/ui/settings_bridge.rs`, `src/hotkey_host.rs`, `src/ui/window.rs` (sin cambios previsibles: `WindowsWindowOptions` existe y se ignora en Linux).
   - Trabajo: etapas de §C.6, único `fn main()`, `cfg(windows)` mínimo.
   - Aceptación: `cargo check` Linux; app arranca en X11.

8. **L7 · CI y pruebas de Linux**
   - Archivos: `.github/workflows/ci.yml` (trabajo `cross-check`) y nuevos tests.
   - Trabajo: añadir `cargo test` en Ubuntu con `xvfb`, `dbus-run-session`, `libxkbcommon-dev`, `libwayland-dev`; marcar `#[ignore]` lo que requiera sesión real.
   - Aceptación: CI Ubuntu ejecuta la suite Linux, no solo `cargo check`.

9. **L8 · Wayland**
   - Archivos: `src/platform/linux/wayland/{mod,portal}.rs` y `src/platform/capture/linux/wayland.rs`.
   - Trabajo: portal de captura, degradaciones de puntero/ventana/panel.
   - Aceptación: parseo del portal probado sin D-Bus; prueba manual en GNOME/KDE/sway.

---

## Anexo · Evidencias de comandos

```text
rustup target list --installed
  aarch64-apple-darwin
  x86_64-pc-windows-msvc
  x86_64-unknown-linux-gnu

where.exe clang|zig|gcc|cc|clang-cl  -> no encontrado
wsl -l -v                            -> "no tiene distribuciones instaladas"
docker --version                     -> no reconocido
gh                                   -> no instalado
git remote -v                        -> origin https://github.com/javicordero/capturador.git
git status -sb                       -> ## main...origin/main [ahead 40]
git ls-remote --heads origin         -> 791e951... refs/heads/main (repositorio público, sin credenciales)
cargo check --locked --target x86_64-unknown-linux-gnu
  -> error: failed to run custom build command for `psm v0.1.32`
     cc-rs: failed to find tool "x86_64-linux-gnu-gcc"
```
