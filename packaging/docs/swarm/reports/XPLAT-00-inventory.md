# XPLAT-00 · Inventario del uso de Win32

- Fecha: 2026-12-11
- Repo: `C:\Users\Usuario\Desktop\capturador`
- Tarea: análisis de solo lectura; **no se modificó ningún archivo de `src/`**
- Herramientas: recorrido de `src/**/*.rs`, `Select-String` sobre `windows_sys`,
  `platform::`, gates `#[cfg(...)]` y `unsafe`, lectura de los bloques afectados y
  de `Cargo.toml`.

## Resumen ejecutivo

| Cifra | Valor |
|---|---|
| Archivos `.rs` en `src/` | 55 |
| Archivos que mencionan `windows_sys` | **14** |
| Ocurrencias del token `windows_sys` | **99** |
| … en código de producción | **93** |
| … en bloques `#[cfg(test)]` | **6** |
| Bloques/funciones `unsafe` aproximados | **378** |
| … concentrados en `capture.rs` + `capture_modes.rs` | **289 (76 %)** |
| Features de `windows-sys` habilitadas / usadas | 17 / 16 (`Win32_Security` sin uso) |
| Ítems en la superficie de `platform` | 15 |
| Archivos consumidores de `platform::` (código) | 11 |
| Partición propuesta | **23 archivos en 10 grupos funcionales** |

Lectura corta: `platform.rs` ya es la fachada principal, pero **no** es el único
punto de contacto con Win32. La captura de pantalla (`capture.rs` +
`capture_modes.rs`, 46 usos y 289 bloques `unsafe`) es, con diferencia, el mayor
y más arriesgado; el resto son usos pequeños y localizados (registro,
portapapeles, atajos, sonido, entrada, tiempo, shell, diagnóstico). La partición
propuesta los agrupa por servicio del SO y deja la captura para el final.

---

## 1. Inventario por archivo (`windows_sys`)

### 1.1 Tabla resumen

| Archivo | Usos | Prod. / Test | Grupos Win32 usados | Rangos aproximados |
|---|---:|---|---|---|
| `src/platform.rs` | 8 | 8 / 0 | Foundation, Dwm, Gdi, Threading, HiDpi, KeyboardAndMouse, Shell, WindowsAndMessaging, Registry (solo `not(test)`) | import 3–24; `w!` 46, 67, 711–746; Registry 795; producción 1–822, tests 823–1005 |
| `src/capture.rs` | 6 | 6 / 0 | Foundation, Gdi, LibraryLoader, HiDpi, KeyboardAndMouse, WindowsAndMessaging | imports 173–192; implementación 327–2880; tests 2881–4146 |
| `src/capture_modes.rs` | 40 | 39 / 1 | Foundation, Dwm, Gdi, KeyboardAndMouse, WindowsAndMessaging, HiDpi (solo test) | imports 134–143; 689; 1070–1653; test 2849; producción 1–1781, tests 1782–2926 |
| `src/panel_click_diag.rs` | 21 | 21 / 0 | Foundation, HiDpi, WindowsAndMessaging, Shell, Gdi | 195–199; 241–280; 456–484; 562–720; 721; 785–796; producción 1–796, tests 797–921 |
| `src/clipboard.rs` | 3 | 2 / 1 | Foundation, System::DataExchange, System::Memory, System::Ole | import 29–37; 105 (test); 117 (Drop); producción 1–455, tests 456–697 |
| `src/hotkey_host.rs` | 3 | 1 / 2 | Foundation, Threading, KeyboardAndMouse, WindowsAndMessaging | import 43–53; test 349; test_support 582; producción 1–345, pruebas 346–665 |
| `src/preferences.rs` | 2 | 2 / 0 | Globalization, Registry (+ Foundation) | 993; 1018–1050 |
| `src/printscreen.rs` | 3 | 1 / 2 | Foundation, System::Registry | import 42–47; tests 1708–1711; producción 1–1700, tests 1701–3189 |
| `src/sound.rs` | 4 | 4 / 0 | Media::Audio | 91–119; producción 1–180, tests 181–282 |
| `src/toast.rs` | 4 | 4 / 0 | Foundation, WindowsAndMessaging, Shell | 1188–1198; 1238–1270; 1382–1423; tests 1731–3523 |
| `src/startup.rs` | 2 | 2 / 0 | Foundation, System::Registry | 224–400; producción 1–401, tests 402–567 |
| `src/naming.rs` | 1 | 1 / 0 | Foundation (`SYSTEMTIME`) + enlace directo a `kernel32` | `mod local` 436–510; producción 1–521, tests 522–981 |
| `src/folder_picker.rs` | 1 | 1 / 0 | Storage::FileSystem | 214–233; módulo declarado solo bajo `cfg(test)` en `main.rs` |
| `src/settings.rs` | 1 | 1 / 0 | KeyboardAndMouse | 105–137; tests 1413–2485 |

**Total: 99 usos** (6 + 40 + 21 + 3 + 3 + 2 + 3 + 4 + 4 + 2 + 1 + 1 + 1 + 8 = 99).
Producción: **93**; test: **6** (`capture_modes` 1, `clipboard` 1,
`hotkey_host` 2, `printscreen` 2).

> Nota sobre `folder_picker`: su uso de Win32 está en código de producción del
> módulo (no dentro de `mod tests`), pero `main.rs` declara el módulo con
> `#[cfg(test)]`: hoy ese código Windows solo se compila al correr pruebas.

### 1.2 Detalle por archivo

#### `src/platform.rs` (8 usos; 1005 líneas)

No hay usos indirectos fuera del propio archivo: todo el Win32 de `platform` está
aquí. El import de `WindowsAndMessaging` es un **glob** (`::*`), así que el
conteo por símbolo solo puede hacerse leyendo el código.

- Import principal (3–24): Foundation, Dwm, Gdi, Threading, HiDpi,
  KeyboardAndMouse, Shell, WindowsAndMessaging.
- `windows_sys::w!`: mutex de instancia (46), título de `MessageBoxW` (67),
  verbo `open` y URI de Configuración (711–712), clase `STATIC` y título vacío
  del propietario del portapapeles (745–746).
- Registry: `RegGetValueW` en `read_apps_use_light_theme`, bajo
  `#[cfg(not(test))]` (793–820).
- Secciones funcionales:
  - 29–70: `Instance`, `initialize` (DPI, mutex, error ya abierto),
    `report` (`MessageBoxW`).
  - 72–175: ocultar/mostrar y primer plano (`DwmSetWindowAttribute` para
    desactivar transiciones, `ShowWindow`, `DwmFlush`, `IsWindowVisible`,
    `IsIconic`, `GetForegroundWindow`, `SetForegroundWindow`,
    `AllowSetForegroundWindow`).
  - 176–334: activación del panel (`GWL_EXSTYLE`, `SetWindowLongPtrW`,
    `SetWindowPos`, foco).
  - 335–466: tamaño exacto de cliente (`GetDpiForWindow`, `GetClientRect`,
    `GetWindowRect`, `SetWindowPos`).
  - 467–595: silueta redondeada (`CreateRoundRectRgn`, `SetWindowRgn`,
    `DeleteObject`, `DWMWA_BORDER_COLOR`, `DWMWA_WINDOW_CORNER_PREFERENCE`).
  - 596–692: monitor activo (`MonitorFromWindow`) y `CaptureVisibility`
    (ocultar/restaurar ventanas propias, foco de reserva).
  - 693–735: `ShellExecuteW` para abrir Configuración y `DwmFlush`.
  - 736–770: propietario oculto del portapapeles (`CreateWindowExW` de clase
    `STATIC` con `HWND_MESSAGE`, `DestroyWindow`).
  - 771–820: tema del SO (`RegGetValueW` sobre
    `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`).
  - 823–1005: pruebas puras de geometría, radios y clasificación del tema; no
    llaman a Win32.

#### `src/capture.rs` (6 usos; 4146 líneas)

- Import único 173–192: Foundation, Gdi, LibraryLoader (`GetModuleHandleW`,
  `GetProcAddress`), HiDpi, KeyboardAndMouse, WindowsAndMessaging.
- Producción: módulo completo bajo `#[cfg(windows)]` en `main.rs`.
  - 327–740: geometría, DIB/bitmap, GDI (fuentes, pinceles, monitores).
  - 1082–1290: estado del overlay, mensajes, primer pintado.
  - 1297–1718: DPI por hilo, `bitmap_info`, monitores, captura del escritorio
    virtual.
  - 1756–2467: selección en cliente, liberación de captura, pintado,
    `overlay_wndproc`.
  - 2468–2880: `select_region_impl`, `abort_overlay`, `run_overlay`.
- Pruebas: 2881–4146 (geometría pura, recortes, PNG, DIB sintético). Las
  costuras de prueba en 547, 685, 702, 880, 948, 1245, 1869 son funciones/tipos
  de apoyo, no llamadas Win32 nuevas.
- 172 bloques/funciones `unsafe`: el archivo más delicado del repo.
- Contiene `#[path = "capture_modes.rs"] pub mod capture_modes;` (171): la
  captura por modos es un submódulo de `capture`, no un módulo raíz.

#### `src/capture_modes.rs` (40 usos; 2926 líneas)

- Import 134–143: Foundation, Dwm, Gdi, KeyboardAndMouse, WindowsAndMessaging.
- Producción (1–1781):
  - 689: `DWMWA_CLOAKED`.
  - 1078–1124: registro de la clase de ventana del selector
    (`WNDCLASSEXW`, `LoadCursorW`, `RegisterClassExW`, `UnregisterClassW`,
    `GetModuleHandleW`).
  - 1213–1214, 1441: captura/liberación del ratón.
  - 1351–1441: `wndproc`, pintado (`BeginPaint`/`EndPaint`).
  - 1510–1653: foco y teclado (`GetFocus`/`SetFocus`), `DwmFlush`.
- Test: 2849 (`SetThreadDpiAwarenessContext`), sonda ignorada
  `reg01_t7_real_virtual_rect_matches_monitor_union_probe`.
- 117 bloques/funciones `unsafe`.

#### `src/panel_click_diag.rs` (21 usos; 921 líneas)

- Todo en producción (módulo `#[cfg(windows)]` en `main.rs`), aunque el archivo
  conserva ramas `#[cfg(not(windows))]` en 281, 485 y 526.
- Foundation (`HWND`, `RECT`, `POINT`, `WPARAM`, `LPARAM`, `LRESULT`), HiDpi
  (`GetDpiForWindow`), WindowsAndMessaging (`IsWindow`, `IsWindowVisible`,
  `IsIconic`, `GetWindowLongPtrW(GWL_EXSTYLE)`, `GetClientRect`,
  `GetWindowRect`, `GetForegroundWindow`, mensajes `WM_NCHITTEST`/
  `WM_NCDESTROY`/`WM_SHOWWINDOW`/`WM_WINDOWPOSCHANGED`/`WM_ENTERSIZEMOVE`/
  `WM_ACTIVATE`/`WM_SETFOCUS`/`WM_DPICHANGED`, `WINDOWPOS`), Shell
  (`SetWindowSubclass`, `DefSubclassProc`, `RemoveWindowSubclass`), Gdi
  (`ScreenToClient`).
- **Estado global**: `static ACTIVE: AtomicBool` y
  `static SLOT: OnceLock<Mutex<Option<Diag>>>`; **callback** `subclass`
  instalado en el `HWND` del panel y retirado en `WM_NCDESTROY`.
- 17 bloques/funciones `unsafe`.

#### `src/clipboard.rs` (3 usos; 697 líneas)

- Import 29–37: Foundation (`HGLOBAL`, `HWND`), System::DataExchange,
  System::Memory, System::Ole.
- 105: `GlobalSize` dentro de `fn copy_bytes` (`#[cfg(test)]`, 100).
- 117: `GlobalFree` en `impl Drop for Memory` (producción).
- Formatos Ole: `CF_DIB`, `CF_DIBV5`, `CF_HDROP`, `CF_UNICODETEXT`.
- Fuga de fachada: `publish(owner: HWND)` (305), `publish_paths(owner: HWND)`
  (380), `transfer(owner: HWND)` (409), `OpenClipboard(owner)` (419).
- 8 bloques/funciones `unsafe`.

#### `src/hotkey_host.rs` (3 usos; 665 líneas)

- Import 43–53: Foundation, Threading (`GetCurrentThreadId`), KeyboardAndMouse
  (`RegisterHotKey`/`UnregisterHotKey`), WindowsAndMessaging (`GetMessageW`,
  `MSG`, `PostThreadMessageW`, `WM_HOTKEY`, `WM_QUIT`).
- Test: 349 (`WM_KEYDOWN`) y 582 (`PeekMessageW`/`PM_NOREMOVE`, en
  `test_support`).
- Hilo propio con cola de mensajes; atajo de hilo para Impr Pant
  (`needs_thread_hotkey`); parada con `PostThreadMessageW(WM_QUIT)`.
- 14 bloques/funciones `unsafe`.

#### `src/preferences.rs` (2 usos; 4759 líneas)

- 993: `GetUserDefaultUILanguage` (Globalization), en
  `#[cfg(windows)] system_ui_language` (989–996).
- 1018–1050: `RegGetValueW` + `HKEY_CURRENT_USER` + `RRF_RT_REG_SZ` en
  `read_installer_language_marker`, bajo `#[cfg(all(windows, not(test)))]`
  (1015). En test o fuera de Windows devuelve `None` (1052).

#### `src/printscreen.rs` (3 usos; 3189 líneas)

- Import 42–47: Foundation (`ERROR_FILE_NOT_FOUND`, `ERROR_PATH_NOT_FOUND`,
  `ERROR_SUCCESS`) y System::Registry (`RegCloseKey`, `RegCreateKeyExW`,
  `RegDeleteKeyW`, `RegDeleteTreeW`, `RegDeleteValueW`, `RegOpenKeyExW`,
  `RegQueryValueExW`, `RegSetValueExW`, `HKEY*`, `KEY_*`, `REG_*`).
- Test 1708–1711: `ERROR_ACCESS_DENIED` y permisos/formatos para las pruebas de
  registro.
- Claves reales: `HKCU\Control Panel\Keyboard`,
  `HKCU\Software\Capturador`, directiva
  `HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer`.
- **Las pruebas escriben en HKCU real** bajo `HKCU\Software\Capturador-Test`,
  con `static TEST_KEY_LOCK: Mutex` y limpieza (2005–2047). Hay que preservarlo
  al mover el código.
- 16 bloques/funciones `unsafe`.

#### `src/sound.rs` (4 usos; 282 líneas)

- 102–107: `PlaySoundW` con `SND_MEMORY | SND_ASYNC | SND_NODEFAULT`
  (Media::Audio), dentro de `#[cfg(windows)] pub fn play_capture` (91).
- **No existe variante `#[cfg(not(windows))]`**: `play_capture` desaparece
  fuera de Windows, pero `ui/capture_flow.rs:265` lo usa como valor de función
  (`let mut play = crate::sound::play_capture;`). Es un hueco real para el
  backend no-Windows.
- 1 bloque `unsafe`.

#### `src/toast.rs` (4 usos; 3523 líneas)

- 1188–1198: `cursor_position` (Foundation `POINT` + `GetCursorPos`), con
  variante `not(windows)` en 1201.
- 1238–1270: `open_in_default_app` (`ShellExecuteW` + `SW_SHOWNORMAL`, verbo
  `w!("open")`), con variante no-Windows en 1272.
- 1382–1423: `pointer_over_window` (`HWND`, `POINT`, `RECT`, `GetCursorPos`,
  `GetWindowRect`, `IsWindowVisible`), con variante no-Windows en 1424.
- 3 bloques `unsafe`.

#### `src/startup.rs` (2 usos; 567 líneas)

- `mod registry` (224–400): Foundation (`WIN32_ERROR` y errores) y
  System::Registry (`RegCloseKey`, `RegDeleteValueW`, `RegOpenKeyExW`,
  `RegQueryValueExW`, `RegSetValueExW`, `HKEY_CURRENT_USER`,
  `KEY_QUERY_VALUE`, `KEY_SET_VALUE`, `REG_SZ`).
- Clave: `HKCU\...\Run\Capturador`. Envoltorios `cfg(windows)` en 185–197 y
  stubs en 202–218.
- 6 bloques/funciones `unsafe`.

#### `src/naming.rs` (1 uso; 981 líneas)

- `mod local` (436–510): `SYSTEMTIME` y un `unsafe extern "system"` con
  `#[link(name = "kernel32")]` que declara `SystemTimeToTzSpecificLocalTime`
  directamente porque la feature `Win32_System_Time` no está habilitada.
- `#[cfg(not(windows))] fn local_time` (517) cae a UTC.

#### `src/folder_picker.rs` (1 uso; 377 líneas)

- 216: `GetLogicalDrives` (Storage::FileSystem) dentro de `#[cfg(windows)]`
  (214), con rama `#[cfg(not(windows))]` en 234 (`/`).
- `main.rs` solo declara el módulo bajo `#[cfg(test)]` (14): es código de
  prueba del selector de carpetas, no parte del binario.

#### `src/settings.rs` (1 uso; 2485 líneas)

- 105–137: `active_layout_char` con KeyboardAndMouse (`GetKeyboardLayout`,
  `GetKeyboardState`, `ToUnicodeEx`, `VK_CONTROL`, `VK_MENU`), bajo
  `#[cfg(windows)]`; variante `#[cfg(not(windows))]` en 138 que devuelve `None`.
- 1 bloque `unsafe`.

---

## 2. Gates `#[cfg(...)]` por archivo

Solo se listan los gates que separan plataformas (o que afectan directamente al
código Win32). Los `#[cfg(test)]` puros se resumen al final de cada archivo
cuando tienen relación con el inventario.

| Archivo | Línea | Gate | Qué cubre |
|---|---:|---|---|
| `main.rs` | 4 | `any(windows, test)` | `mod batch` |
| | 6 | `windows` | `mod capture` |
| | 9 | `windows` | `mod clipboard` |
| | 12 | `windows` | `mod combine` |
| | 14 | `test` | `mod folder_picker` |
| | 17 | `windows` | `mod gallery` |
| | 19 | `windows` | `mod history` |
| | 21 | `windows` | `mod history_runtime` |
| | 23 | `windows` | `mod hotkey_host` |
| | 26 | `any(windows, test)` | `mod hotkeys` |
| | 28–88 | `windows` | `i18n`, `icons`, `naming`, `panel_activation`, `panel_click_diag`, `panel_frame`, `panel_state`, `panel_theme`, `panel_thumbs`, `panel_view`, `pin`, `pin_runtime`, `platform`, `preferences`, `printscreen`, `printscreen_setup`, `screenshots`, `settings`, `settings_texts`, `settings_view`, `sound`, `startup`, `toast`, `tray_runtime`, `ui` |
| | 64 | `test` | `mod save_flow` |
| | 123 | `not(windows)` | `fn main` que imprime «Fase 1 solo admite Windows» |
| `platform.rs` | 784 | `not(test)` | rama que lee el registro en `system_theme_dark` |
| | 793 | `not(test)` | `fn read_apps_use_light_theme` (todo el bloque Win32 del registro) |
| | 823 | `test` | `mod tests` (geometría, radios, tema inyectado) |
| `folder_picker.rs` | 214 | `windows` | rama `GetLogicalDrives` de `root_paths` |
| | 234 | `not(windows)` | rama `/` de `root_paths` |
| `naming.rs` | 436 | `windows` | `mod local` (`SYSTEMTIME` + `kernel32`) |
| | 512 | `windows` | `use local::local_time` |
| | 517 | `not(windows)` | `fn local_time` que devuelve UTC |
| `preferences.rs` | 989 | `windows` | `system_ui_language` con `GetUserDefaultUILanguage` |
| | 998 | `not(windows)` | `system_ui_language` = inglés |
| | 1015 | `all(windows, not(test))` | `read_installer_language_marker` con `RegGetValueW` |
| | 1052 | `any(not(windows), test)` | `read_installer_language_marker` = `None` |
| | 2308 | `unix` | `sync_directory_best_effort` (fsync del directorio) |
| | 2312 | `not(unix)` | no-op en Windows |
| `printscreen.rs` | 1701 | `test` | `mod tests` (usa registro HKCU de prueba) |
| `settings.rs` | 105 | `windows` | `active_layout_char` (`ToUnicodeEx`) |
| | 138 | `not(windows)` | `active_layout_char` = `None` |
| `sound.rs` | 91 | `windows` | `play_capture` (sin rama no-Windows) |
| `startup.rs` | 185, 191, 197 | `windows` | envoltorios `read/write/delete_run_value` |
| | 202, 206, 212, 218 | `not(windows)` | stubs que devuelven `NOT_WINDOWS` |
| | 224 | `windows` | `mod registry` |
| `toast.rs` | 1188 / 1201 | `windows` / `not(windows)` | `cursor_position` |
| | 1238 / 1272 | `windows` / `not(windows)` | `open_in_default_app` |
| | 1382 / 1424 | `windows` / `not(windows)` | `pointer_over_window` |
| `hotkey_host.rs` | 346 | `test` | `mod tests` (importa `WM_KEYDOWN`) |
| | 575 | `test` | `pub(crate) mod test_support` (`PeekMessageW`) |
| `panel_click_diag.rs` | 98 | `windows` | `SUBCLASS_ID` |
| | 193 / 281 | `windows` / `not(windows)` | `Diag::dpi` |
| | 239 / 485 | `windows` / `not(windows)` | `Diag::state_fields` |
| | 456 / 526 | `windows` / `not(windows)` | `client_size_pt` |
| | 492 / 526 | `windows` / `not(windows)` | `decode_exstyle` |
| | 427 | `windows` | llamada a `install` |
| | 562 | `windows` | `fn install` |
| | 572 | `windows` | `unsafe extern "system" fn subclass` |
| | 597 | `windows` | `fn observe` |
| | 785 | `windows` | `fn screen_to_client_opt` |
| `history.rs` | 1750 / 1756 | `windows` / `not(windows)` | `has_reparse_point` (`MetadataExt`) |
| | 1763 / 1768 | `unix` / `not(unix)` | `has_multiple_links` |
| | 1949 / 1953 | `windows` / `not(windows)` | `component_key` (minúsculas en Windows) |
| | 2946 / 2948 / 2950 | `windows` / `unix` / otro | symlinks en pruebas |
| | 2961 / 2963 / 2965 | `windows` / `unix` / otro | symlinks de directorio en pruebas |
| `history_runtime.rs` | 929 / 934 | `windows` / `not(windows)` | `case_folded` |

`capture.rs`, `capture_modes.rs`, `clipboard.rs`, `panel_click_diag.rs` y el
resto de módulos Windows no tienen gates internos de plataforma: el gate es el
`mod` de `main.rs`. `capture_modes.rs` y `clipboard.rs` sí tienen `#[cfg(test)]`
para sus costuras y pruebas.

### 2.1 Observaciones sobre los gates

- `main.rs` es el **gate maestro**: casi todo el árbol queda fuera de la
  compilación no-Windows antes de llegar a los módulos. Un backend `mock` no
  sirve de nada mientras `mod platform` siga bajo `#[cfg(windows)]`.
- Varios módulos Windows ya tienen ramas `not(windows)` internas (`toast`,
  `startup`, `settings`, `naming`, `preferences`, `folder_picker`,
  `panel_click_diag`): la intención multiplataforma existe, pero el gate maestro
  la deja muerta hoy.
- `sound.rs` es la excepción: no tiene rama no-Windows y su función se
  referencia como valor desde `ui/capture_flow.rs`.
- Los gates `#[cfg(unix)]` de `history`/`history_runtime`/`preferences` no usan
  Win32, pero muestran que el código de sistema de archivos ya está pensado para
  ambos mundos.

---

## 3. API pública de `platform` y consumidores

### 3.1 Superficie actual

| Ítem | Firma / tipo | Consumidores (archivo:línea) |
|---|---|---|
| `Instance` | `pub struct Instance(HANDLE)` con `Drop` | `main.rs` (solo a través de `initialize`) |
| `initialize` | `fn() -> Result<Instance, String>` | `main.rs:113` |
| `report` | `fn(&str)` | `main.rs:116` |
| `set_panel_no_activate` | `fn(&WindowHandle, bool) -> Result<(), String>` | `toast.rs:895`, `ui/panel.rs:23`, `ui/run.rs:190` |
| `activate_for_keyboard` | `fn(&WindowHandle) -> Result<(), String>` | `ui/panel.rs:18` |
| `fit_client_size` | `fn(&WindowHandle, f32, f32) -> Result<(), String>` | `pin_runtime.rs:245`, `toast.rs:925`, `ui/panel.rs:125`, `ui/run.rs:212,231` |
| `round_window` | `fn(&WindowHandle, f32) -> Result<(), String>` | `ui/panel.rs:131`, `ui/run.rs:216,239` |
| `request_rounded_corners` | `fn(&WindowHandle) -> Result<(), String>` | `ui/run.rs:286` |
| `active_display` | `fn() -> rune::DisplayTarget` | `toast.rs:1180`, `ui/panel.rs:181`, `ui/session.rs:136` |
| `CaptureVisibility` | `#[derive(Clone, Default)] pub struct` | `ui/capture_flow.rs:178` (`hide_windows`), `230`/`304` (`restore_if`), `323` (`restore`) |
| `CaptureVisibility::hide_windows` | `fn(impl IntoIterator<Item = &WindowHandle>) -> Result<Self, String>` | `ui/capture_flow.rs:178` |
| `CaptureVisibility::restore` | `fn(self) -> bool` | `ui/capture_flow.rs:323` |
| `CaptureVisibility::restore_if` | `fn(self, impl Fn(&WindowHandle) -> bool) -> bool` | `ui/capture_flow.rs:230,304` |
| `open_keyboard_settings_without_window` | `fn() -> Result<(), String>` | `printscreen_setup.rs:39` |
| `sync_compositor` | `fn() -> Result<(), String>` | `ui/capture_flow.rs:222` |
| `with_clipboard_owner` | `fn<R>(impl FnOnce(HWND) -> Result<R, String>) -> Result<R, String>` | `ui/clipboard_output.rs:23,82` |
| `system_theme_dark` | `fn(bool) -> bool` | `settings.rs:1169` |
| `apps_use_light_theme_is_dark` | `fn(u32) -> bool` | Solo `platform.rs` (interna y pruebas); podría dejar de ser `pub` |
| `dpi_scale` | `pub(crate) fn(u32) -> f64` | `toast.rs:514` |
| `client_pixels` | `pub(crate) fn(f32, f32, u32) -> (i32, i32)` | `toast.rs:1871,1882`, `ui/panel.rs:225`, `ui/tests.rs:707–950` |
| `non_client_size` | `pub(crate) fn((i32,i32),(i32,i32)) -> (i32,i32)` | Solo `platform.rs` (interna y pruebas) |
| `plan_client_fit` | `pub(crate) fn(...) -> Option<(i32,i32)>` | Solo `platform.rs` (interna y pruebas) |
| `region_radius_px` | `pub(crate) fn(f32, u32) -> i32` | Solo `platform.rs` |
| `round_region` | `pub(crate) fn((i32,i32), i32) -> (i32,i32,i32)` | Solo `platform.rs` |

Consumidores reales: `main.rs`, `pin_runtime.rs`, `printscreen_setup.rs`,
`settings.rs`, `toast.rs`, `ui/capture_flow.rs`, `ui/clipboard_output.rs`,
`ui/panel.rs`, `ui/run.rs`, `ui/session.rs` y `ui/tests.rs` (11 archivos). Hay
menciones solo en documentación en `gallery.rs:666`, `panel_view.rs:14`,
`panel_activation.rs:18–19` y `ui/window.rs:23,48`.

### 3.2 Notas de riesgo de la API

1. **`with_clipboard_owner` filtra `HWND`**: el callback recibe un tipo Win32
   crudo y `clipboard::publish` lo vuelve a exigir. Es la única firma de la
   fachada que no es portable tal cual. Opciones: (a) mover también
   `clipboard.rs` a `platform/windows/clipboard.rs` y que el `HWND` no salga;
   (b) definir un `ClipboardOwner` opaco en `api.rs` con operaciones de alto
   nivel.
2. **`CaptureVisibility` es estado con `WindowHandle` dentro** y se clona para
   restaurar tras pánico (`ui/capture_flow.rs`). Debe seguir viviendo en la
   fachada portable, no en el backend Windows; el backend solo aporta
   `hide`/`show`/`foreground`.
3. **`active_display` devuelve `rune::DisplayTarget`**, que ya tiene variantes
   nativas por SO. El contrato es portable; la implementación Windows usa
   `MonitorFromWindow`.
4. **`apps_use_light_theme_is_dark` ya no lo usa nadie fuera de `platform`**: se
   puede volver privado al partir el archivo.
5. Los tests de `platform.rs` dependen de constantes de `ui` (`PANEL_SIZE`,
   `PANEL_SIZE_EXPANDED`, `panel_view::panel_height`): al mover geometría a
   `platform/geometry.rs` hay que conservar esa dependencia (o invertirla con
   parámetros) para no crear un ciclo `platform -> ui -> platform`.

---

## 4. Partición propuesta de `src/platform/`

### 4.1 Árbol

```text
src/platform/
├── mod.rs              # fachada estable: reexporta API y elige backend por cfg
├── api.rs              # tipos portables compartidos (Instance, CaptureVisibility, ClipboardOwner…)
├── geometry.rs         # puro, sin Win32: dpi_scale, client_pixels, non_client_size,
│                       #   plan_client_fit, region_radius_px, round_region + sus tests
├── mock.rs             # backend no-Windows (y modo test): no-ops con las mismas firmas
└── windows/
    ├── mod.rs          # agrupa y reexporta los submódulos Windows
    ├── lifecycle.rs    # Instance, initialize, report
    ├── window.rs       # hide/show/foreground, CaptureVisibility, sync_compositor, active_display,
    │                   #   cursor_position, pointer_over_window
    ├── dpi.rs          # fit_client_size (GetDpiForWindow + SetWindowPos)
    ├── frame.rs        # round_window, request_rounded_corners
    ├── panel.rs        # set_panel_no_activate, activate_for_keyboard
    ├── clipboard.rs    # with_clipboard_owner + publicación al portapapeles (mover clipboard.rs)
    ├── hotkeys.rs      # hotkey_host (RegisterHotKey + cola de mensajes)
    ├── registry.rs     # helpers RegGetValueW/RegSetValueExW (tema, startup, Impr Pant, idioma)
    ├── theme.rs        # system_theme_dark (usa registry)
    ├── shell.rs        # open_keyboard_settings_without_window, open_in_default_app
    ├── sound.rs        # play_capture (+ stub no-Windows)
    ├── input.rs        # active_layout_char (distribución de teclado)
    ├── naming.rs       # local_time (SYSTEMTIME + kernel32)
    ├── folder.rs       # root_paths / GetLogicalDrives
    ├── diagnostics.rs  # panel_click_diag (subclase, estado global)
    └── capture/
        ├── mod.rs      # API de captura (select_region)
        ├── overlay.rs  # capture.rs (ventana, GDI/DIB, bucle de mensajes)
        └── modes.rs    # capture_modes.rs (selector ventana/monitor)
```

Son 23 archivos: 4 raíz, 16 bajo `windows/` y 3 bajo `windows/capture/`.

### 4.2 Reglas de la fachada

1. `mod.rs` conserva **los mismos nombres públicos** que hoy
   (`crate::platform::fit_client_size`, `…::client_pixels`,
   `…::CaptureVisibility`…) mediante `pub use`. Los llamadores no deberían
   cambiar de ruta en cada fase.
2. `api.rs` no importa `windows_sys`: solo tipos portables y
   `rune::WindowHandle`.
3. `geometry.rs` no importa `rune` ni `windows_sys`: es matemática pura y debe
   compilar y testearse en cualquier host.
4. Cada backend exporta el **mismo conjunto de nombres**; `mod.rs` elige con
   `#[cfg(windows)] pub use windows::*;` y
   `#[cfg(not(windows))] pub use mock::*;`. No hace falta un trait hoy: los
   tipos concretos de Rune (`WindowHandle`) y los callbacks genéricos hacen que
   un trait añada ruido sin beneficio. Si más adelante se quieren probar ambos
   backends en un mismo host, se introduce entonces.
5. `main.rs` pasa a `mod platform;` sin `#[cfg(windows)]` en la fase final.

### 4.3 Mapa llamador → submódulo

| Archivo llamador | Qué aporta hoy | Submódulo(s) destino |
|---|---|---|
| `main.rs` | `initialize`, `report`, gates de módulos | `windows/lifecycle.rs`, `mod.rs` |
| `capture.rs` | overlay, GDI/DIB, bucle de mensajes, monitores | `windows/capture/overlay.rs` |
| `capture_modes.rs` | selector de ventana/monitor, DWM, GDI, foco | `windows/capture/modes.rs` |
| `clipboard.rs` | `HGLOBAL`, formatos, `OpenClipboard` | `windows/clipboard.rs` |
| `folder_picker.rs` | `GetLogicalDrives` | `windows/folder.rs` |
| `hotkey_host.rs` | `RegisterHotKey`, cola de hilo | `windows/hotkeys.rs` |
| `naming.rs` | `SYSTEMTIME`, hora local | `windows/naming.rs` |
| `panel_click_diag.rs` | consultas de `HWND`, subclase, DPI | `windows/diagnostics.rs` |
| `preferences.rs` | `RegGetValueW` (idioma del instalador), `GetUserDefaultUILanguage` | `windows/registry.rs`, `windows/input.rs` (o `locale.rs`) |
| `printscreen.rs` | registro de Impr Pant y directiva | `windows/registry.rs` |
| `settings.rs` | `ToUnicodeEx`, `system_theme_dark` | `windows/input.rs`, `windows/theme.rs` |
| `sound.rs` | `PlaySoundW` | `windows/sound.rs` |
| `startup.rs` | registro `Run` | `windows/registry.rs` |
| `toast.rs` | cursor, shell, hit-test, DPI/tamaño | `windows/window.rs`, `windows/shell.rs`, `windows/dpi.rs`, `geometry.rs` |
| `panel_activation.rs` | política pura (sin Win32) | Ninguno: se queda y usa `windows/panel.rs` a través de la fachada |
| `ui/panel.rs` | activación, tamaño, redondeo, monitor | `windows/panel.rs`, `windows/dpi.rs`, `windows/frame.rs`, `windows/window.rs`, `geometry.rs` |
| `ui/run.rs` | estilos, tamaño, redondeo | `windows/panel.rs`, `windows/dpi.rs`, `windows/frame.rs` |
| `ui/session.rs` | monitor activo | `windows/window.rs` |
| `ui/capture_flow.rs` | ocultar ventanas, sincronizar compositor | `windows/window.rs` (+ `api.rs` para `CaptureVisibility`) |
| `ui/clipboard_output.rs` | propietario del portapapeles | `windows/clipboard.rs` |
| `pin_runtime.rs` | `fit_client_size` | `windows/dpi.rs` |
| `printscreen_setup.rs` | abrir Configuración | `windows/shell.rs` |
| `ui/tests.rs` | `client_pixels` + aserciones de texto fuente | `geometry.rs` (y revisar las aserciones) |
| `ui/window.rs` | radios lógicos; `WindowsWindowOptions` (Rune) | `api.rs`/`geometry.rs` para constantes; Rune para opciones |
| `gallery.rs`, `panel_view.rs` | solo documentación | Ninguno |

### 4.4 Dependencias entre submódulos

```text
mod.rs ──> api.rs
   │
   ├──> geometry.rs         (sin dependencias)
   │
   └──> windows/mod.rs
            ├── lifecycle.rs
            ├── window.rs ──> api.rs
            ├── dpi.rs ─────> geometry.rs, window.rs (with_window_hwnd)
            ├── frame.rs ───> geometry.rs, window.rs (with_window_hwnd)
            ├── panel.rs ───> window.rs (with_panel_hwnd, foreground)
            ├── clipboard.rs
            ├── hotkeys.rs
            ├── registry.rs
            ├── theme.rs ───> registry.rs
            ├── shell.rs
            ├── sound.rs
            ├── input.rs
            ├── naming.rs
            ├── folder.rs
            ├── diagnostics.rs ──> window.rs (o consultas propias)
            └── capture/mod.rs ──> capture/overlay.rs, capture/modes.rs
```

`geometry.rs` no debe depender de `ui`; los tests que hoy usan
`ui::PANEL_SIZE` se pueden mover a `ui/tests.rs` o parametrizar.

### 4.5 Riesgos por grupo

| Grupo | Riesgo | Motivo |
|---|---|---|
| `api`/`geometry` | Bajo | Funciones puras ya probadas. Único cuidado: conservar rutas y constantes de UI en los tests. |
| `window` | Medio | `CaptureVisibility` guarda estado (ventanas ocultas, foco de reserva) y debe correr en el hilo de UI; se clona para el guard de pánico. `hide`/`show` tocan DWM y `DwmFlush`. |
| `dpi` | Bajo-medio | Una sola llamada `SetWindowPos`, idempotente y con tests de 24×64 px a 175 %. |
| `frame` | Bajo | Propiedad de la región GDI: el sistema la posee si `SetWindowRgn` funciona; solo se libera en el fallo. |
| `panel` | Alto | Máquina de estado de foco/primer plano (`WS_EX_NOACTIVATE`), solo hilo de UI; cualquier error deja el panel sin teclado o robando foco. |
| `clipboard` | Alto | `HWND` en la API pública; transferencia de propiedad de `HGLOBAL`; hilo trabajador con ventana oculta; tests con `GlobalSize`. |
| `hotkeys` | Alto | Hilo propio con cola de mensajes, `RegisterHotKey`, caso especial Impr Pant, handshake de `thread_id` y parada con `PostThreadMessageW`. |
| `registry` | Medio-alto | Toca HKCU real; las pruebas de `printscreen` escriben bajo `Software\Capturador-Test` con mutex y limpieza. Mantener la inyección `cfg(not(test))`. |
| `theme` | Bajo-medio | Lee el registro real en producción; en test se inyecta el fallback. |
| `shell` | Bajo | `ShellExecuteW` con retorno > 32; sin estado. |
| `sound` | Bajo | Dispara y olvida en un hilo corto; falta el stub no-Windows. |
| `input` | Bajo | `ToUnicodeEx` solo lee la distribución; sin efectos. |
| `naming` | Bajo | `SYSTEMTIME` y enlace directo a `kernel32`; ya hay rama UTC. |
| `folder` | Bajo | Una llamada; módulo hoy solo de pruebas. |
| `diagnostics` | Medio | Estados globales (`ACTIVE`, `SLOT`), callback de subclase sobre un `HWND` vivo, retirada en `WM_NCDESTROY`. Solo se activa con variable de entorno. |
| `capture/` | **Muy alto** | Clase de ventana y bucle de mensajes propios, estado global, DIBs GDI, 289 bloques `unsafe` (76 % del total), interacción con el hilo de UI de Rune, ocultación de ventanas, atajos y monitores. |

---

## 5. Orden de migración sugerido

El criterio es: primero lo mecánico y puro, luego los servicios pequeños,
después lo que tiene estado global o hilos, y al final la captura. Cada fase
debe terminar con `cargo test --locked` en verde y un commit pequeño
(AGENTS.md).

### Fase 0 · Línea base
- Ya hecha: 887 tests en verde (ver `XPLAT-00-baseline.md`).
- El `check` cruzado a Linux/macOS está bloqueado por toolchains C de
  dependencias (`psm`, `blake3`), no por este crate. Para verificar la fachada
  no-Windows hará falta un `cargo check` en un host/CI Linux con `gcc`, o
  instalar el toolchain C de cross-compilación.

### Fase 1 · Partir `platform.rs` sin cambiar comportamiento
1. `git mv src/platform.rs src/platform/mod.rs`.
2. Extraer `geometry.rs` (funciones puras + tests) y reexportar desde
   `mod.rs`. Es la fase más segura: no toca Win32.
3. Mover el cuerpo Win32 a `platform/windows/mod.rs` (un solo archivo).
4. Partir ese archivo por secciones en el orden: `lifecycle`, `window`,
   `dpi`, `frame`, `panel`, `registry`+`theme`, `shell`, `clipboard` (solo el
   propietario). Tras cada paso: compilar y tests.
5. Añadir `mock.rs` bajo `not(windows)` con las mismas firmas (no-ops y `Err`
   donde no haya equivalente). Aún no se usa, pero deja la fachada lista.

Criterio de salida: `crate::platform::*` expone exactamente los mismos nombres y
`cargo test --locked` sigue en verde.

### Fase 2 · Servicios pequeños y locales
Orden recomendado (cada uno independiente):
1. `sound.rs` → `windows/sound.rs` + stub `not(windows)` (hoy falta).
2. `naming.rs` (`mod local`) → `windows/naming.rs`.
3. `folder_picker.rs` (`GetLogicalDrives`) → `windows/folder.rs`.
4. `settings.rs` (`ToUnicodeEx`) → `windows/input.rs`.
5. `toast.rs` cursor/shell/hit-test → `windows/window.rs` y
   `windows/shell.rs` (la UI del aviso se queda en `toast.rs`).
6. `preferences.rs` registro + LANGID → `windows/registry.rs` /
   `windows/input.rs`.

### Fase 3 · Registro con efectos reales
- `startup.rs` (`Run`) → `windows/registry.rs`.
- `printscreen.rs` → `windows/registry.rs` conservando el `TEST_KEY_LOCK` y el
  árbol de pruebas `Software\Capturador-Test`.
- Revisar que las pruebas sigan sin tocar las claves reales de producción.

### Fase 4 · Familia del panel (tamaño, silueta, activación)
- `ui/panel.rs`, `ui/run.rs`, `pin_runtime.rs` y `toast.rs` ya consumen
  `fit_client_size`/`round_window`/`set_panel_no_activate`.
- Antes de mover las llamadas, arreglar las pruebas de `ui/tests.rs` que buscan
  texto fuente exacto (`platform::round_window(panel, PANEL_WINDOW_RADIUS)`,
  etc.) o moverlas junto con las llamadas. Son frágiles por diseño y romperán
  en cuanto cambie la ruta.
- Mantener `panel_activation.rs` como política pura; solo cambia el import de
  la fachada.

### Fase 5 · Atajos globales
- `hotkey_host.rs` → `windows/hotkeys.rs`. Probar el hilo real y la parada antes
  y después; no tocar el registro real de atajos en pruebas (hoy no lo hacen).

### Fase 6 · Portapapeles
- Rediseñar `with_clipboard_owner` para que `HWND` no cruce la fachada
  (`ClipboardOwner` opaco o mover `clipboard.rs` dentro).
- Mover `clipboard.rs` a `windows/clipboard.rs`. Conservar la semántica de
  transferencia de `HGLOBAL` (solo tras `SetClipboardData` correcto) y el
  `Drop`.

### Fase 7 · Diagnóstico
- `panel_click_diag.rs` → `windows/diagnostics.rs`. Es dev-only y está tras
  variable de entorno; se puede posponer sin afectar al usuario. Cuidado con
  los `static` y la subclase.

### Fase 8 · Captura de pantalla (la última)
- Mover `capture.rs` y `capture_modes.rs` a `windows/capture/` conservando el
  `#[path]` o moviendo ambos archivos juntos.
- Hacerlo en subpasos: primero mover el archivo tal cual (sin tocar código),
  luego separar `overlay.rs`/`modes.rs`, y solo después intentar abstraer.
- Es la fase con más `unsafe` y la única que crea su propia clase de ventana y
  bucle de mensajes; no mezclarla con cambios de comportamiento.

### Fase 9 · Retirar el gate maestro
- Cambiar `main.rs` para que los módulos portables dejen de estar bajo
  `#[cfg(windows)]` (empezando por `platform`, `ui` y los que ya tienen stubs).
- Compilar en Linux con un toolchain C disponible y correr al menos los tests
  de `geometry` y de módulos puros con el backend `mock`.
- Actualizar `docs/plan.md`/`docs/swarm-status.md` cuando la app deje de ser
  Windows-only.

---

## 6. Cifras clave (resumen final)

| Métrica | Valor |
|---|---|
| Archivos `.rs` | 55 |
| Archivos afectados directamente por `windows_sys` | **14** |
| Usos totales de `windows_sys` | **99** (93 producción, 6 test) |
| Bloques/funciones `unsafe` | **378** (289 en captura) |
| Gates de plataforma listados | **~90** (la mayoría, gates de módulo en `main.rs`) |
| Grupos Win32 distintos | **16** (Foundation, Dwm, Gdi, Threading, HiDpi, KeyboardAndMouse, Shell, WindowsAndMessaging, Registry, Memory, DataExchange, Ole, Audio, FileSystem, Globalization, LibraryLoader) |
| API de `platform` consumida desde fuera | 15 ítems, 11 archivos |
| Partición propuesta | **23 archivos en 10 grupos funcionales** |
| Fase más arriesgada | **captura** (`capture/overlay.rs` + `capture/modes.rs`) |

---

## Anexo A · Dependencias Win32 indirectas a través de Rune

No son `windows_sys`, pero un backend por SO también tendrá que abordarlas:

- `rune::WindowsWindowOptions`: `ui/window.rs` (64, 88, 102), `gallery.rs`
  (682), `toast.rs` (1318, 2434), `pin_runtime.rs` (202, 477) y `ui/tests.rs`
  (654, 659). Opciones como `no_activate`, `tool_window`, `skip_taskbar` y
  `exclude_from_capture` son específicas de Windows.
- `rune::raw_window_handle::RawWindowHandle::Win32`: `platform.rs` (105, 158,
  195, 399), `toast.rs` (1390), `panel_click_diag.rs` (553).
- `rune::NativeDisplayId::Windows`: `platform.rs` (611) y prueba de `toast.rs`
  (2680).
- `rune::DisplayTarget`: `toast.rs`, `ui/panel.rs`, `ui/session.rs`.

## Anexo B · Observaciones menores

- `Cargo.toml` habilita `Win32_Security`, pero no se encontró ningún uso en
  `src/`. Se puede retirar cuando se limpien las features.
- `Win32_Storage_FileSystem` solo lo usa `folder_picker.rs`, que hoy solo se
  compila en pruebas.
- `Win32_Globalization` solo lo usa `preferences.rs`.
- `Win32_System_Ole` solo lo usa `clipboard.rs`.
- `Win32_Media_Audio` solo lo usa `sound.rs`.
- `panel_frame.rs` conserva `#[allow(unsafe_code)]` en `main.rs` aunque ya no
  contiene `unsafe`: es un no-op documentado desde WIN-01. Al consolidar la
  fachada conviene retirar los `allow` que sobren y que `#![deny(unsafe_code)]`
  vuelva a cubrir todo lo que no sea `platform`.
- `ui/tests.rs` inspecciona el texto fuente de otros módulos con `include_str!`
  (por ejemplo 637–640 y 687): cualquier refactor que cambie una llamada de
  `platform::` puede romper esas pruebas aunque el comportamiento sea idéntico.