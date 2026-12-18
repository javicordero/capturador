# W3 · panel_frame: marco nativo redondeado del panel

Fecha: 2026-12-08. Modelo: `opencode-go/deepseek-v4.1-flash#high`.
Sin errores de cuota.

## Alcance

- Archivo nuevo: `src/panel_frame.rs`. Único archivo de código tocado.
- Informe: este archivo.
- No se editaron `main.rs`, `Cargo.toml`, `ui.rs`, `view.rs`, `platform.rs`
  ni ningún otro archivo del hub. Sin dependencias nuevas, sin red, sin GUI,
  sin cambiar ajustes de Windows y sin ejecutar DWM desde las pruebas.

## Investigación (checkout de Rune `a32440d`)

- `crates/rune/src/window/spec/options.rs`:
  - `WindowOptions` expone `transparent`, `borderless`, `click_through`,
    `always_on_top`, `visible`, `position`, `physical_size`, mínimos/máximos y
    `resizable`. `WindowOptions::launcher_panel()` es el preset oculto,
    borderless, transparente y no redimensionable.
  - `WindowsWindowOptions` expone `exclude_from_capture`, `no_activate`
    (`WS_EX_NOACTIVATE` + sin activación en cada reveal), `tool_window`,
    `skip_taskbar`, `undecorated_shadow: Option<bool>` y
    `composition_topmost`.
  - `WindowsWindowOptions::apply_attributes` pasa `undecorated_shadow` a winit
    **solo al crear la ventana** (`with_undecorated_shadow`). Rune no expone un
    setter público posterior; por eso `shadow_hint` es un aviso al hub y no algo
    que este módulo pueda aplicar.
- `crates/rune/src/window/win32/*` y `vendor/winit`:
  - Rune no llama a `DWMWA_WINDOW_CORNER_PREFERENCE` en ningún sitio.
  - `platform/win32/backdrop.rs` evita deliberadamente
    `DwmExtendFrameIntoClientArea(-1)`; el módulo nuevo sigue la misma regla.
  - `system_material/windows.rs` está tras la feature
    `windows-system-material` (no habilitada en este proyecto) y exige ventana
    transparente, swap chain DirectComposition premultiplicado, GPU no-WARP y
    política de efectos; si falla, cae a relleno. No se usa.
  - winit mantiene `WS_CAPTION | WS_BORDER | WS_SIZEBOX` en el estilo incluso
    con `decorations: false` y quita el área no-cliente en `WM_NCCALCSIZE`
    (`MARKER_DECORATIONS`). `WS_POPUP` solo se añade cuando hay owner. Por eso
    "tiene `WS_CAPTION`" **no** significa "tiene marco visible": un chequeo por
    estilo sería engañoso (relevante para el modo oscuro, ver decisiones).
  - `undecorated_shadow` desplaza 1 px el área cliente en `WM_NCCALCSIZE`;
    winit documenta que puede aparecer una línea de 1 px en el borde superior.
- Documentación de Microsoft consultada:
  - `DWMWA_WINDOW_CORNER_PREFERENCE` (33) y `DWMWCP_ROUND` (2) existen desde
    build 22000. El radio del sistema es ~8 px a 96 ppp (escala con el DPI).
  - El atributo es una **pista**, no una garantía. DWM no puede redondear
    ventanas con alfa por píxel (`WS_EX_LAYERED` + `UpdateLayeredWindow`) ni con
    regiones de ventana; sí puede redondear las que solo carecen de estilos de
    marco (el caso de una ventana borderless).
  - Se vuelve cuadrado al maximizar/snappear (el panel no lo hace).
- `windows-sys 0.61.2` (ya presente):
  - `DWMWA_WINDOW_CORNER_PREFERENCE = 33`, `DWMWCP_ROUND = 2`,
    `DWMWA_USE_IMMERSIVE_DARK_MODE = 20`, `DwmSetWindowAttribute` están en
    `Win32_Graphics_Dwm`, feature habilitada.
  - `RtlGetVersion` vive en `Win32::Wdk::System::SystemServices` y esa feature
    **no** está habilitada; `GetVersionExW` miente sin manifest. Por eso la
    versión se obtiene resolviendo `RtlGetVersion` de `ntdll.dll` con
    `GetModuleHandleW`/`GetProcAddress` (`Win32_System_LibraryLoader`, ya
    habilitada). Sin admin y sin tocar el registro.

## API

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameReport {
    pub rounded: bool,
    pub shadow_hint: bool,
    pub dark_frame: bool,
}

pub const fn supports_rounded_frame(build: u32) -> bool;

pub fn apply(window: &rune::WindowHandle) -> FrameReport;
```

- `apply` debe llamarse en el hilo de UI que posee la ventana (por ejemplo,
  `WindowSpec::on_created`). Nunca entra en pánico: cualquier fallo de versión,
  handle o DWM se refleja en el informe.
- `rounded`: DWM aceptó `DWMWCP_ROUND` (`HRESULT >= 0`). **No** garantiza
  esquinas visibles (es una pista).
- `shadow_hint`: `true` siempre en Windows; recuerda al hub que debe crear la
  ventana con `undecorated_shadow(true)`. Este módulo no aplica la sombra.
- `dark_frame`: `false` en esta versión (ver decisiones). El campo existe para
  que el hub no asuma un marco teñido.

## Decisiones

1. **Redondeo solo en 22000+.** `supports_rounded_frame(build)` es puro y se
   prueba con 19045 (false), 21999 (false), 22000/22631/26100 (true). Si el
   build es desconocido se intenta la llamada igualmente: en Windows 10 DWM
   devuelve `E_INVALIDARG` y el informe queda en `false`, sin efectos.
2. **`rounded` = petición aceptada.** No se puede comprobar visualmente desde
   DWM; no se reporta como "esquinas visibles".
3. **Sin `DWMWA_USE_IMMERSIVE_DARK_MODE`.** winit conserva `WS_CAPTION` en
   ventanas borderless, así que el estilo no distingue el panel; forzar oscuro
   en el tema claro añadiría un borde/acento oscuro de 1 px. El panel oscuro lo
   dibuja la tarjeta. Si el hub prefiere el marco oscuro incondicional en
   Win11, el cambio es una llamada y está documentado como pendiente.
4. **Sin `DWMWA_BORDER_COLOR`.** El panel es borderless y la tarjeta ya dibuja
   su borde; un borde nativo de 1 px no forma parte del diseño.
5. **Sin `DwmExtendFrameIntoClientArea`.** Añadiría el borde no-cliente que se
   quiere evitar (Rune y winit tampoco lo usan).
6. **Sin Acrylic/Mica.** `windows-system-material` no está compilado y el
   material nativo exige composición DirectComposition elegible y puede fallar
   o degradar; la tarjeta ya lleva tinte y sombra.
7. **Sin admin, sin registro, sin GUI.** Solo `DwmSetWindowAttribute` y la
   consulta de versión del cargador.

## Integración para el hub (sin editar sus archivos)

1. Registrar el módulo (hub, `main.rs`): `mod panel_frame;`.
2. Crear el panel borderless y transparente, con sombra del sistema pedida en
   la creación:

   ```rust
   WindowOptions {
       borderless: true,
       transparent: true,
       resizable: false,
       min_size: Some((0.0, 0.0)),
       ..WindowOptions::default()
   }
   .windows(
       WindowsWindowOptions::default()
           .undecorated_shadow(true)
           .tool_window(true),
   )
   ```

   Mantener `transparent: true`: la tarjeta redondeada se dibuja sobre alfa.
   No añadir `WS_EX_LAYERED` ni regiones de ventana: DWM no redondearía.
3. Aplicar el marco cuando el HWND existe (una vez; el ciclo ocultar/mostrar
   conserva el HWND):

   ```rust
   WindowSpec::from_app("panel", panel)
       .configured_options(/* opciones de arriba */)
       .on_created(|window| {
           let _frame = crate::panel_frame::apply(&window);
           // … cableado actual del hub …
       })
   ```

   Si Rune/winit recreara el HWND (no ocurre en el ciclo normal), volver a
   llamar a `apply`. No hay hook público de recreación que este módulo pueda
   instalar sin editar el hub.
4. `panel_view.rs` (otro worker) ya asume ventana transparente y tarjeta
   propia; las opciones actuales de `ui.rs` para el panel son las de por
   defecto (opaca y con marco), así que el hub debe cambiarlas junto con la
   integración de la vista.

## Límites documentados

- DWM usa ~8 px a 96 ppp; la tarjeta usa 18 pt (~24 px a 96 ppp). DWM solo
  suaviza el rectángulo exterior de la ventana; el redondeo visible lo pone
  Rune. El resultado se ve coherente porque el margen exterior de la ventana es
  transparente.
- Si DWM no redondea (Windows 10, política del sistema, región o alfa por
  píxel), la tarjeta de Rune sigue viéndose bien sobre la ventana transparente:
  no hay borde nativo que delate las esquinas.
- `rounded = true` no demuestra esquinas visibles; DWM documenta que el
  atributo es una pista y puede ignorarlo.
- La sombra de `undecorated_shadow(true)` es del sistema, sigue el rectángulo de
  la ventana (no la tarjeta) y puede dejar una línea de 1 px arriba. La sombra
  difusa de la tarjeta la dibuja Rune dentro del margen transparente.
- El atributo vive en el `HWND`; se pierde si se recrea la ventana nativa.
- No hay verificación visual en esta tarea: sin GUI no se abrió ninguna ventana
  real. El equipo de este entorno es Windows build 26300 (ruta >= 22000), pero
  no se comprobó el resultado en pantalla.

## Verificación

- `cargo check --locked` en el proyecto: **exit 0**, 113 avisos preexistentes
  (ninguno de `panel_frame`, que aún no está registrado en `main.rs`).
- Como `main.rs` es del hub y no se podía editar, el módulo se verificó aislado
  con un crate espejo temporal
  (`C:\Users\Usuario\AppData\Local\Temp\opencode\w3-panel-frame-check`):
  mismo `Cargo.toml` (dependencias y `[patch.crates-io]` idénticos), mismo
  `Cargo.lock`, `src/lib.rs` con
  `#[path = r"C:\Users\Usuario\Desktop\capturador\src\panel_frame.rs"] pub mod panel_frame;`
  y `CARGO_TARGET_DIR` apuntando al `target` del proyecto para reutilizar
  dependencias.
  - `cargo check --locked --offline`: **exit 0**, sin avisos del módulo.
  - `cargo test --locked --offline panel_frame::`: **5 pasan, 0 fallan**.
- `rustfmt --edition 2024 --check src\panel_frame.rs`: **exit 0**.
- Pruebas puras (sin DWM):
  1. `default_report_is_all_false`.
  2. `documented_dwm_values_match_the_windows_sdk` (33/20/2, build 22000).
  3. `rounding_is_gated_on_windows_11_build_22000` (19045/21999/22000/22631/26100).
  4. `dark_frame_is_never_requested_for_the_panel`.
  5. `os_version_info_matches_the_documented_layout` (276 bytes, offset 12).
- No ejecutado: prueba visual, `apply` sobre un HWND real, `cargo test
  --locked` completo del proyecto (el módulo está fuera del árbol compilado
  hasta que el hub añada `mod panel_frame;`).

## Pendiente / decisiones al hub

1. Añadir `mod panel_frame;` a `main.rs` y llamar a `apply` en `on_created`.
2. Cambiar las opciones del panel a borderless + transparent +
   `undecorated_shadow(true)` (hoy son las de por defecto).
3. Decidir si se quiere `DWMWA_USE_IMMERSIVE_DARK_MODE` incondicional en
   Win11+. Este work lo deja en `false` a propósito.
4. Verificación visual real (Windows 10 19045 y 11 22000/22631/26100, DPI
   100/125/150 %, tema claro/oscuro, abrir/ocultar/reabrir): no realizada por
   la restricción de no GUI.
5. Si el hub confirma que el HWND no se recrea al cambiar transparencia/tema,
   una sola llamada basta; si se recrea, reaplicar.
