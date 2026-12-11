# THEME-SYS-01 - Tema Sistema: una sola decisión para contenido y marco

**Estado:** completado. **Fecha:** 2026-12-09.
**Alcance:** `src/settings.rs`, `src/platform.rs`, `src/ui.rs`,
`src/settings_view.rs`, `src/view.rs`, `src/gallery.rs`, `src/toast.rs`.
No se tocó `src/panel_theme.rs` (sus paletas ya eran correctas), ni
`AGENTS.md`, `orchestrator.md`, `printscreen.rs` o `docs/swarm-status.md`.
Sin release, instalador, registro real ni preferencias reales del usuario.

## 1. Qué divergía

Hay dos resoluciones distintas del mismo tema:

1. **Contenido**: cada superficie decide con `Cx::system_dark()`:
   `ui::State::is_dark` (`src/ui.rs:548`), `Settings::is_dark`
   (`src/settings.rs:690`), `Gallery::is_dark` (`src/gallery.rs:267`),
   `ToastStack::is_dark` (`src/toast.rs:492`) y `view::hud`
   (`src/view.rs:495`). Se usan en `settings_view.rs:2128`,
   `panel_view.rs:597`, `gallery.rs:725`, `toast.rs:876`, `view.rs:44` y
   `view.rs:495`.
2. **Marco**: `ui::State::sync_hud` (`src/ui.rs:1185`) traducía
   `Theme` a `rune::ColorScheme` y lo enviaba por el `AppHandle` de la
   galería (`gallery.set_color_scheme`), más el estado del aviso. No usaba
   los `WindowHandle` nativos del panel, HUD, aviso ni Ajustes: el esquema
   viajaba como override **global** del proceso.

`AppHandle::set_color_scheme` es global del proceso para ventanas con esquema
`System` (`window/host/lifecycle/appearance.rs:307-319` de Rune), pero el
problema real está en el **momento de crear** la ventana, no solo en el setter:

- Rune crea la ventana con `attributes_with_theme(..., effective_theme)`
  (`window/host/create/plan.rs:58`), donde `effective_theme` sale de
  `self.window_theme()`, que a su vez resuelve contra
  `app_color_scheme()` global (`window/host/lifecycle/appearance.rs:29-49`).
- winit guarda ese valor como `preferred_theme` y fija
  `current_theme = try_theme(window, preferred_theme)`
  (`vendor/winit/src/platform_impl/windows/window.rs:1137`).
- `Window::set_theme` **solo** llama a `try_theme`; no actualiza
  `preferred_theme` ni emite `ThemeChanged`
  (`window.rs:956-959`).
- `WM_SETTINGCHANGE` ignora la ventana si `preferred_theme` es `Some`
  (`event_loop.rs:2465-2480`).

Consecuencia: si `sync_hud` aplicaba el esquema global explícito (el
valor por defecto es `Dark`) **antes** de crear Ajustes, esa ventana nacía con
`preferred_theme = Some(Dark)` y `Cx::system_dark() == true` aunque Windows
estuviera en claro, y ya no podía volver a leer el tema real del SO. Al elegir
**Sistema**, el marco pasaba a seguir al SO (claro) mientras el contenido seguía
pintándose oscuro: exactamente el `oscuro por dentro y claro por fuera`
reportado. El setter global sí llega a todas las ventanas `System`
(`WakeEvent::AppColorScheme`), pero no deshace el `preferred_theme` fijado al
crear: el marco cambia y el contenido no puede recuperar el valor real.

Esto matiza R-07 §2.3: en Windows, `set_theme` por sí solo no emite
`ThemeChanged`; la contaminación se fija en la **creación** de la ventana bajo
un esquema global explícito y queda pegada en `preferred_theme`.

## 2. Corrección

### Una sola decisión

En `src/settings.rs:1510-1561`:

```rust
pub struct ThemeDecision { dark: bool, scheme: rune::ColorScheme }
pub fn theme_scheme(theme: Theme) -> rune::ColorScheme
pub fn resolve_theme(theme: Theme, system_dark: bool) -> ThemeDecision
pub fn resolve_theme_for(theme: Theme, rune_system_dark: bool) -> ThemeDecision
```

- `dark` alimenta la paleta del contenido.
- `scheme` alimenta el marco nativo. `System` se queda en `System` a
  propósito para que Windows siga sus cambios en vivo; Claro/Oscuro fuerzan
  su variante.
- `resolve_theme_for` usa la lectura real del SO en Windows y deja
  `Cx::system_dark()` como respaldo.

Todas las superficies de contenido (`ui::State`, `Settings`, `Gallery`,
`ToastStack`, `view::hud`) delegan en esa decisión; no queda ningún
`match` de `Theme::System` para oscuro/claro fuera de `settings.rs`
(los demás `Theme::System => 2` son índices del desplegable).

### Fuente del tema del SO

En `src/platform.rs:694-744`:

- `apps_use_light_theme_is_dark(value: u32) -> bool`: clasificador puro;
  Windows escribe `AppsUseLightTheme = 0` para oscuro y distinto de 0 para
  claro.
- `system_theme_dark(fallback: bool) -> bool`: en producción lee
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`
  con `RegGetValueW` (solo lectura); si no puede, devuelve `fallback`.
  En pruebas `read_apps_use_light_theme` no existe (`cfg(not(test))`), así
  que **la suite nunca lee el registro real** y el valor es inyectable.

### Marco por ventana, nunca global

`sync_hud` (`src/ui.rs:1185-1230`) ya no llama a
`AppHandle::set_color_scheme`. Aplica `theme_scheme(theme)` con
`WindowHandle::set_color_scheme` a cada ventana nativa guardada: panel, HUD,
galería, aviso y **Ajustes** (`settings_native`, nuevo campo en
`src/ui.rs:161`). Cada `on_created` aplica el esquema inicial a su ventana
(`src/ui.rs:3649, 3667, 3695, 3719`) y `sync_hud` mantiene el resto.

Así ninguna ventana nace bajo un esquema global explícito: `preferred_theme`
queda en `None`, `WM_SETTINGCHANGE` sigue llegando y `Cx::system_dark()`
no queda clavado. El marco de Ajustes se actualiza al cambiar el tema sin
reiniciar porque `sync_hud` corre tras el despacho de `SetTheme` y ahora
incluye su `WindowHandle`.

## 3. Pruebas (9 nuevas: 762 -> 771)

| Módulo | Prueba | Qué fija |
|---|---|---|
| `settings` | `system_theme_resolves_only_from_the_injected_value` | Sistema -> claro/oscuro desde el valor inyectado; marco `System` |
| `settings` | `explicit_themes_ignore_the_system_value_and_pin_the_frame` | Claro/Oscuro ignoran el sistema y fuerzan el marco |
| `settings` | `content_and_chrome_cannot_resolve_the_same_theme_differently` | Falla si la paleta y el esquema del marco discrepan para los 3 temas x 2 valores del sistema |
| `settings` | `resolve_theme_for_stays_injectable_in_tests` | En pruebas no se consulta el registro |
| `platform` | `apps_use_light_theme_classifies_zero_as_dark` | 0 = oscuro; 1 y 7 = claro |
| `platform` | `system_theme_dark_uses_the_injected_fallback_in_tests` | Sin registro real en pruebas |
| `ui` | `panel_content_and_frame_share_the_theme_decision` | El contenido del panel y el esquema que aplica `sync_hud` coinciden |
| `settings_view` | `system_theme_paints_from_the_injected_os_value` | Árbol headless de Sistema idéntico al tema explícito correspondiente, en oscuro y claro |
| `settings_view` | `changing_the_theme_repaints_the_same_runtime` | Cambiar el tema repinta el mismo runtime, sin reiniciar |

Las pruebas existentes de ambas paletas (`panel_renders_headless_in_every_section_language_and_theme`,
`panel_and_hud_render_in_both_themes_without_desktop_io`,
`rendered_structure_and_geometry_hold_in_both_themes_and_all_scales`...) siguen pasando.

## 4. Capturas

Guardadas en `docs/capturas/theme-sys-01/`:

| Archivo | Superficie | Marco (10,10) | Contenido | SHA-256 (16) |
|---|---|---|---|---|
| `ajustes-nativo-oscuro.png` | Ajustes nativo, tema Oscuro | (32,32,32) | tarjeta (30,34,44), barra lateral (55,57,64) | `306644508D36007B` |
| `ajustes-nativo-claro.png` | Ajustes nativo, tema Claro | (243,243,243) | tarjeta (247,246,242), barra lateral (244,243,239) | `8E33837232F4700B` |
| `ajustes-nativo-sistema.png` | Ajustes nativo, tema **Sistema** | (243,243,243) | tarjeta (247,246,242), barra lateral (244,243,239) | `8E33837232F4700B` |
| `ajustes-headless-general-oscuro.png` | Headless 1600x1280 | - | tarjeta (30,34,44), barra lateral (55,57,64) | `68EBF24E6C9ABA9A` |
| `ajustes-headless-general-claro.png` | Headless 1600x1280 | - | tarjeta (247,246,242), barra lateral (244,243,239) | `62C6C7FA24F9002C` |

- Las nativas se tomaron con `PrintWindow` (`docs/capturas/capture-panel.ps1`),
  `LOCALAPPDATA` redirigido a un perfil temporal y cierre por PID. Cero
  inyección de entrada. La de Sistema usó un `preferences.json`
  `{"version":1,"theme":"system"}` temporal, borrado después; no se tocaron
  las preferencias reales.
- En este equipo el SO está en claro durante la captura: la ventana de Sistema
  salió **byte a byte idéntica** a la de tema Claro (mismo SHA-256), con marco y
  contenido claros. Es la comprobación nativa del caso reportado.
- **No hay captura "antes"**: el binario previo ya no existe en `target` y
  reproducir la secuencia exacta (Oscuro -> Sistema en la misma sesión)
  exigiría inyectar clics/teclas o cambiar el tema real de Windows, ambos
  prohibidos. El "antes" queda documentado por el informe del usuario y la
  cadena de código de la sección 1. La variante nativa de Sistema tampoco se
  puede forzar en oscuro sin cambiar el tema del SO; el árbol headless sí cubre
  ambos valores.
- Las headless se generaron con `CAPTURADOR_SHOT=settings` y
  `--snap ... --scene general|claro --scale 2 --settle`. Difieren de las
  archivadas en `docs/capturas/headless/` porque esas son históricas (previas a
  SET-APPEARANCE-01/DROP-01), no por este cambio.

## 5. Verificación

- `cargo check --locked --tests`: **OK**, 0 errores (40 avisos `dead_code`
  preexistentes).
- `cargo test --locked`: **771 passed, 0 failed, 3 ignored**.
- `cargo build --locked` (debug): **OK**; `target/debug/capturador.exe`
  sustituido sin bloqueo (no había instancia en uso).

## 6. Límites y pendientes

- La captura nativa demuestra el marco y el contenido en el tema del SO actual
  (claro). La variante oscura de Sistema solo está cubierta headless e
  inyectando el valor; confirmarla con ventana real exigiría cambiar el tema de
  Windows.
- `system_theme_dark` consulta el registro en cada resolución de vista. Es
  una lectura barata, pero si el perfilado la señala se puede cachear con
  invalidación por `ThemeChanged`.
- `pin.rs` sigue usando `cx.system_dark()` directo: la ventana de pin no tiene
  preferencia de tema propia y no participa del marco de Ajustes. Queda fuera de
  este encargo.
