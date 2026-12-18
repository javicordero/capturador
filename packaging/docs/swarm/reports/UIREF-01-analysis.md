# UIREF-01 · Análisis del refactor de `ui.rs`

> **Tipo:** análisis, sin cambios de código. **Autor:** subagente UIREF-01.
> **Fecha:** 2026-12-10. **Repositorio:** `C:\Users\Usuario\Desktop\capturador`.

## Resumen ejecutivo

- `src/ui.rs` tiene **6.499 líneas** (264 KB) y concentra 19 áreas de
  responsabilidad: un `impl State` principal de L616–3041 con **108 métodos** (más otro
  `#[cfg(test)]` de 1 método), más
  helpers libres, el cableado del anfitrión (`run`), la especificación headless
  y **90 pruebas** en L4235–6485.
- Se propone partirlo en **`ui.rs` + `ui/*.rs`** (estilo Rust 2018, sin
  `mod.rs`) con **16 submódulos** y las pruebas repartidas por módulo (o en un
  `ui/tests.rs` central con visibilidad `pub(super)`). Cada archivo quedaría
  entre ~60 y ~550 líneas de producción; los mayores serían `hotkeys.rs`
  (~550), `history.rs` (~510) y `printscreen.rs` (~505).
- **Vistas legacy:** `settings::view` (settings.rs) y `view::view` (view.rs) son
  código **muerto en producción**, conservado solo por pruebas. La primera ya
  lleva `#[allow(dead_code)]`; la segunda no, y es la única razón por la que
  `show_gallery`, `save_batch_to_history` y `copy_batch_paths` de `ui.rs`
  siguen vivos. Ambas son eliminables sin cambiar comportamiento, moviendo
  antes `view::hud` (producción) a `ui/`.
- **Línea base de avisos:** `cargo check --locked --tests` produce **38
  diagnósticos `dead_code` que cubren 87 ítems** (el «≈89» del encargo se
  corresponde con esta cifra). `ui.rs` **no aporta ningún aviso** en esa línea
  base. Tras borrar los 87 ítems la base queda en **0 avisos** en el target de
  pruebas; los módulos con `#![allow(dead_code)]` en bloque necesitan una
  segunda pasada aparte.
- **Riesgo principal:** privacidad entre submódulos. Si las pruebas siguen
  centralizadas, **37 métodos privados de `State`** (27 por llamadas entre
  grupos + 10 solo por pruebas) y varios tipos deben pasar a `pub(super)`; y
  **9 pruebas que leen `include_str!("ui.rs")`** dejan de funcionar si se
  mueve el código que inspeccionan.

## Método y alcance

- Leídos íntegros `src/ui.rs` y `src/view.rs`; revisados `src/settings.rs`
  (estructura y zonas de vista), `src/main.rs`, `Cargo.toml`, `AGENTS.md` y
  `docs/fase-1.md`;
  consultados `docs/plan.md`, `docs/pruebas.md`, `docs/swarm-status.md` y los
  informes SET-REMOVE/SETTINGS-SLIM/VIEW-FIX/ED-REMOVE/OCR-REMOVE relevantes.
- Se ejecutó **una sola vez** el comando permitido:
  `cargo check --locked --tests`. Cargo terminó correctamente
  (`Finished dev profile … in 7.92s`); el código de salida 1 lo provoca
  PowerShell al tratar el stderr de cargo como error. La salida completa son
  **38 avisos, todos `dead_code`, para el target `bin "capturador" test`**.
- No se editó ningún archivo de código. Este informe es el único artefacto
  escrito.
- **Límite honesto de la medición:** con `--tests` cargo solo reemitió los
  avisos de la unidad de pruebas. Los ítems que únicamente usa el binario
  (p. ej. `view::view`, usado solo por pruebas de `view.rs`) no aparecen en esa
  salida; se identifican por análisis estático en §3.4.

---

# 1. Mapa de `ui.rs`

## 1.1 Estructura por bloques

| Rango | Bloque | Líneas |
|---|---|---:|
| L1–27 | `use` de crate, rune y std | 27 |
| L29–69 | Constantes de tamaño/radio/margen del panel, HUD y galería | 41 |
| L78–132 | Opciones portables y Win32 de las ventanas propias | 55 |
| L135–197 | `pub struct State` (42 campos) | 63 |
| L200–203 | `pub enum PanelSecondary` | 4 |
| L206–226 | `ShortcutAction` + `impl` | 21 |
| L229–399 | Helpers de atajos: handler, parseo, ruta, validación, registro | 171 |
| L402–465 | `Registration` y `LiveHotkeys` | 64 |
| L473–524 | Señal de vida del worker de captura (`CaptureLiveness`, `CaptureWorker`, `CaptureRun`) | 52 |
| L526–614 | `Hud` + helpers del aviso de sesión | 89 |
| **L616–3041** | **`impl State` (108 métodos)** | **2.426** |
| L3045–3448 | Helpers libres de Impr Pant, historial, Ajustes y re-registro | 404 |
| L3450–3775 | Escenas demo, `DemoHook`/`DemoChoice`, `apply_demo`, `spec`, ganchos de ventana, `hud_spec` | 326 |
| L3778–3902 | Diagnóstico opcional de Impr Pant (`CAPTURADOR_DIAG_HOTKEY`) | 125 |
| L3904–4208 | `run()`: cableado del anfitrión (apps, bandeja, pines, ventanas) | 305 |
| L4215–4232 | `bottom_right_position` (aritmética pura de anclaje) | 18 |
| L4235–6485 | `#[cfg(test)] mod tests`: 90 pruebas + 5 helpers + `Drop` de limpieza | 2.251 |
| L6488–6498 | `#[cfg(test)] impl State` con `seed_shortcut_registrations` | 11 |

## 1.2 Tipos e `impl`s

- **`State`** (L135–197, `#[derive(Default)]`): estado compartido del panel.
  Los campos se agrupan por concern:
  - lote/mensajes: `batch`, `busy`, `message`, `keyboard_notice`;
  - preferencias: `preferences`, `prefs_path`, `shared_preferences`;
  - atajos: `shortcuts`, `live_hotkeys`;
  - captura: `capture_run`, `capture_generation`;
  - historial: `history_entries`, `history_selected`, `history_notice`,
    `history_preview`, `history_edit`, `history_filter`, `history`, `store`;
  - Impr Pant: `printscreen`, `printscreen_policy`, `printscreen_notice`,
    `printscreen_delivery_deadline`, `printscreen_startup`;
  - panel: `panel_selected`, `panel_secondary`, `panel_visibility`,
    `panel_activation`, `thumbs`, `thumb_scale`, `panel`;
  - ventanas/servicios: `handle`, `hud`, `gallery`, `toast`, `settings`,
    `pins`, `tray`, `hud_native`, `gallery_native`, `toast_native`,
    `settings_native`.
- **`enum PanelSecondary`** (L200–203): `Modes` / `Combine`; lo consume
  `panel_view.rs`.
- **`enum ShortcutAction`** (L206–226) + `impl`: cuatro ranuras
  (`Replace`, `Session`, `Finish`, `Save`) con `ALL`, `from_index` e `index`.
- **`enum Registration`** (L402–407): `Pending` / `Accepted` / `Refused(String)`.
- **`struct LiveHotkeys`** (L416–465): registros vivos por ventana o hilo
  propio, más la alternativa `Ctrl+Alt+X`.
- **`CaptureLiveness` / `CaptureWorker` / `CaptureRun`** (L473–524): detección
  de un worker de captura colgado.
- **`pub struct Hud`** (L526–569): indicador de sesión; `finish_presses` es una
  costura `#[cfg(test)]`.
- **`DemoHook` / `enum DemoChoice`** (L3513–3578): solo demos de capturas.
- Bloques `impl`: `State` (L616–3041 y L6489–6498, este último `#[cfg(test)]`),
  `Hud` (Default y métodos), `LiveHotkeys` (Default + registro),
  `CaptureLiveness`, `ShortcutAction` y `DemoChoice`.

## 1.3 Métodos de `State` agrupados por responsabilidad

`impl State` ocupa L616–3041: 108 métodos y 2.127 líneas de cuerpo (el resto
son documentación y separación). La tabla resume los grupos; el inventario
completo, método a método con su rango, está en el **Apéndice A**.

| Grupo | Ítems | Métodos de `State` | Rangos que ocupa | Responsabilidad |
|---|---|---:|---|---|
| `window` | 17 | 0 | L29–132 | Constantes de tamaño/radio y opciones de ventana |
| `state` | 2 | 0 | L135–203 | `State` y `PanelSecondary` |
| `hotkeys` | 37 | 14 | L206–6497 | Registro/validación de atajos, `LiveHotkeys`, estado de salud |
| `hotkey_diag` | 4 | 0 | L3778–3902 | Diagnóstico opcional de entrega de Impr Pant |
| `capture` | 17 | 6 | L308–2853 | Worker de captura, liveness, arranque y mensajes |
| `panel` | 20 | 14 | L1794–4232 | Visibilidad, activación, tamaño, anclaje y geometría |
| `hud` | 5 | 1 | L526–1421 | `Hud` y sincronización del indicador |
| `session` | 5 | 5 | L1425–1790 | Iniciar/finalizar sesión, limpiar lote |
| `toast` | 12 | 8 | L578–1636 | Pila de avisos flotantes y acciones |
| `gallery` | 4 | 4 | L1433–1709 | Sincronización y acciones de la galería |
| `history` | 21 | 18 | L740–3180 | Lista, filtros, restauración, vista previa y limpieza |
| `settings` | 9 | 6 | L736–3448 | Puente con Ajustes, guardado de preferencias, callback |
| `printscreen` | 19 | 14 | L2015–3137 | Ajuste de Impr Pant, verificación, reversión, entrega |
| `clipboard` | 5 | 5 | L2855–2936 | Publicación de imágenes/rutas en el portapapeles |
| `save` | 4 | 4 | L2939–3040 | Diálogos y escritura del lote |
| `batch` | 10 | 10 | L825–2625 | Selección, miniaturas, combinar, fijar |
| `demo` | 20 | 0 | L3450–3668 | Escenas de captura y hooks de demo |
| `spec` | 2 | 0 | L3670–3775 | `spec()` y `hud_spec()` |
| `run` | 1 | 0 | L3904–4208 | Cableado del anfitrión |

## 1.4 Dependencias entre grupos

El grafo de llamadas (Apéndice C) no tiene ciclos a nivel de función, pero sí
los tiene a nivel de grupo. Los acoplamientos que condicionan el reparto son:

| Arista | Llamadas | Comentario |
|---|---:|---|
| `printscreen -> settings` | 11 | `sync_settings_status`, `save_preferences`, `refresh_printscreen`… |
| `settings -> printscreen` | 9 | estado publicado, acciones de Impr Pant, reversión |
| `settings -> history` | 5 | acciones de historial reenviadas al panel |
| `history -> settings` | 4 | `sync_settings_status` desde cada operación |
| `hotkeys -> printscreen` | 5 | alternativa de captura y estado de entrega |
| `printscreen -> hotkeys` | 5 | re-registro tras cambiar Impr Pant |
| `capture -> panel` | 5 | `apply_panel(CaptureStarted/Finished)` |
| `session -> toast` | 4 | avisos de sesión |
| `batch -> hud/gallery` | 2 | sincronización tras cambiar el lote |

**Hubs compartidos** (miden el dolor de la extracción):

- `sync_hud` lo llaman **7 grupos** (history, gallery, session, batch, capture,
  settings, run).
- `sync_gallery` lo llaman **5** (history, session, batch, capture; y gallery).
- `sync_settings_status` lo llaman **4** (history, printscreen, run; y settings).
- `apply_panel` (panel), `start_capture` (capture), `save_paths` (save),
  `publish_paths` (clipboard) y `reregister_all_shortcuts` (hotkeys) son
  puertas usadas por dos o más grupos.

Consecuencia: `hud`, `toast`, `panel`, `printscreen` y `settings` no son hojas
independientes; cualquier frontera entre ellos exige visibilidad `pub(super)`
(§2.5) o agruparlos en un mismo archivo.

---

# 2. Reparto propuesto en módulos

## 2.1 Forma del módulo: `ui.rs` + `ui/*.rs`

**Recomendación: `ui.rs` + `ui/*.rs`, sin `ui/mod.rs`.**

- `main.rs` ya declara `mod ui;` y la ruta `src/ui.rs` se conserva; los
  submódulos se declaran dentro de `ui.rs` (`mod history;`) y Rust los busca en
  `src/ui/history.rs`.
- `ui/mod.rs` obligaría a renombrar/mover el archivo raíz y a reescribir rutas
  de documentación e `include_str!`, sin ninguna ventaja funcional.
- Rust 2018 permite las dos formas, pero no ambas a la vez: nunca deben
  coexistir `ui.rs` y `ui/mod.rs`.
- El nombre `ui` se mantiene (`crate::ui::State`), así que los consumidores
  externos no cambian.

## 2.2 Reparto por archivo

Líneas de código medidas sobre los cuerpos; «final» estima documentación,
atributos y separación (factor ~1,19 sobre el total real de 4.232 líneas de
producción). El total de pruebas (2.251 líneas) se suma aparte.

| Archivo | Contenido | Código | Final estimado |
|---|---|---:|---:|
| `ui.rs` | Cabecera, `mod`/`pub use`, `State` y `PanelSecondary` | ~130 | **~200** |
| `ui/window.rs` | Constantes de tamaño/radio/margen y opciones de ventana | 49 | ~70 |
| `ui/hotkeys.rs` | `ShortcutAction`, `Registration`, `LiveHotkeys`, helpers de registro y 14 métodos de `State` | 462 | **~550** |
| `ui/hotkey_diag.rs` | Diagnóstico `CAPTURADOR_DIAG_HOTKEY` | 106 | ~125 |
| `ui/capture.rs` | `CaptureRefusal`, liveness del worker, `start_capture` y 6 métodos | 255 | ~305 |
| `ui/panel.rs` | Visibilidad, activación, tamaño, anclaje, `bottom_right_position`, ganchos de ventana | 248 | ~295 |
| `ui/session.rs` | `Hud`, `sync_hud`, iniciar/finalizar sesión, limpiar, `view::hud` (movido) | 161 | ~195 |
| `ui/toast.rs` | Pila de avisos, acciones, apertura de archivos | 152 | ~180 |
| `ui/gallery.rs` | Sincronización y acciones de la galería | 125 | ~150 |
| `ui/history.rs` | Lista, filtros, restauración, vista previa y limpieza | 427 | **~510** |
| `ui/settings.rs` | Puente con Ajustes, guardado de preferencias, callback | 250 | ~300 |
| `ui/printscreen.rs` | Ajuste de Impr Pant, verificación, reversión, entrega | 423 | **~505** |
| `ui/clipboard.rs` | Publicación en el portapapeles | 75 | ~90 |
| `ui/save.rs` | Diálogos y escritura del lote | 93 | ~110 |
| `ui/batch.rs` | Selección, miniaturas, combinar, fijar, `panel_target` | 145 | ~175 |
| `ui/demo.rs` | Escenas, `DemoHook`/`DemoChoice`, `apply_demo`, `panel_state`, `spec`, `hud_spec` | 222 | ~265 |
| `ui/run.rs` | Cableado del anfitrión (apps, bandeja, pines, ventanas) | 305 | **~365** |
| `ui/tests.rs` o `#[cfg(test)]` por módulo | 90 pruebas + helpers | 2.251 | **2.251** |

Total producción ≈ 4.232 líneas + pruebas 2.251 = **≈ 6.483** (frente a 6.499
actuales; la diferencia es la cabecera y las líneas compartidas que se mueven
una sola vez).

**Módulos opcionales / fusiones defendibles:**

- `session` + `hud`: ya están fusionados arriba; si se prefiere separarlos,
  `hud.rs` (~100) y `session.rs` (~90).
- `settings` + `printscreen`: son la pareja más acoplada (20 aristas). Se
  pueden dejar separados con una interfaz `pub(super)` clara, o fusionar en
  `ui/host.rs` (~805 código, ~960 final). Recomiendo separados porque cada uno
  tiene ya su propio dominio y su propia batería de pruebas.
- `clipboard` + `save`: ambos son «salida» del lote; fusionarlos en
  `ui/output.rs` (~200) es razonable pero pierde la separación actual.
- `window` podría quedarse en `ui.rs` si se prefiere no crear un archivo de 70
  líneas; no aporta dependencias.

## 2.3 Qué se mueve a cada módulo

El detalle ítem a ítem con rangos está en el **Apéndice A**. En resumen:

- **`ui/window.rs`**: `ACTION_COUNT`, `ALTERNATE_CAPTURE`, `PANEL_SIZE`,
  `PANEL_SIZE_EXPANDED`, radios, márgenes, `PANEL_MIN_SIZE`, `HUD_SIZE`,
  `PANEL_THUMB_CACHE_LIMIT`, `panel_window_options`, `panel_windows_options`,
  `hud_window_options`, `hud_windows_options`, `settings_windows_options`.
- **`ui/hotkeys.rs`**: `ShortcutAction` (+impl), `shortcut_handler`,
  `parse_hotkey`, `HotkeyRoute`/`hotkey_route`, `alternate_capture_wanted`,
  `startup_fix_should_run`, `validate_global_hotkey`, `install_hotkey`,
  `display_hotkey`, `registration_error`, `Registration`, `LiveHotkeys`
  (+impls), y de `State`: `can_retry_shortcuts`, `hotkey_specs`,
  `shortcut_health/failures/reports/status`, `register_missing`,
  `retry_shortcuts`, `sync_alternate_capture`, `alternate_capture`,
  `sync_registrations_from_live`, `open_keyboard_settings`,
  `reregister_all_shortcuts`, más `hotkey_field_index`, `hotkey_values`,
  `reregister_hotkeys` y el `#[cfg(test)] impl State` de
  `seed_shortcut_registrations`.
- **`ui/hotkey_diag.rs`**: `HOTKEY_DIAG_WAIT_SECS`, `shortcut_action_for`,
  `describe_shortcut_action`, `run_hotkey_diagnostic`.
- **`ui/capture.rs`**: `CaptureRefusal`/`capture_refusal`, `CAPTURE_STALE_GRACE`,
  `CaptureLiveness`, `CaptureWorker`, `CaptureRun`, y de `State`:
  `capture_mode`, `end_capture_without_worker`, `stale_capture`,
  `recover_stale_capture`, `request_capture_sound`, `start_capture`.
- **`ui/panel.rs`**: de `State`: `run_panel_activation_effect`,
  `arm_panel_keyboard`, `run_panel_effect`, `panel_window_height`,
  `sync_panel_height`, `apply_panel`, `hide_panel`, `hide_panel_because`,
  `quit`, `place_panel`, `anchor_panel`, `show_panel`, `panel_secondary`,
  `toggle_panel_secondary`; libres: `should_auto_hide`, `auto_hide_on_blur`,
  `panel_geometry`, `apply_panel_scale`, `panel_visibility`,
  `bottom_right_position`.
- **`ui/session.rs`**: `Hud` (+Default/impl), `sync_hud`,
  `session_shortcut_label`, `toggle_session`, `session_shortcut`, `finish`,
  `clear`, y el `hud` de `view.rs` (L506–593).
- **`ui/toast.rs`**: `toast_capture`, `session_notice_key/text`,
  `toast_session_notice`, `show_toast`, `show_session_notice`, `clear_toasts`,
  `sync_toast_session`, `seed_demo_toast`, `apply_toast_action`,
  `resolve_open_path`, `open_capture`.
- **`ui/gallery.rs`**: `sync_gallery`, `show_gallery`, `capture_path`,
  `apply_gallery_action`.
- **`ui/history.rs`**: todos los métodos `history_*` de §1.3 más `history_root`,
  `preview_history` y `cleanup_guard`.
- **`ui/settings.rs`**: `is_dark`, `open_settings`, `runtime_status`,
  `sync_settings_status`, `save_preferences`, `publish_shared_preferences`,
  `apply_settings_action`, `handle_runtime_settings_action`,
  `settings_callback`.
- **`ui/printscreen.rs`**: todos los métodos `printscreen_*`, más
  `refresh_printscreen`, `remember_printscreen_previous`,
  `await_printscreen_delivery`, `note_printscreen_delivery`,
  `enqueue_printscreen_startup`, `finish_printscreen_startup`,
  `use_capturador_for_printscreen`, `revert_printscreen_setting`,
  `use_alternate_capture_shortcut`, `PrintScreenChange`,
  `printscreen_change_notice`, `verify_restore`,
  `printscreen_write_confirmed`, `previous_from_backup`.
- **`ui/clipboard.rs`**: `copy`, `copy_batch_paths`, `copy_paths`, `publish`,
  `publish_paths`.
- **`ui/save.rs`**: `save_dialog_is_file`, `save`, `suggested_name`,
  `save_paths`.
- **`ui/batch.rs`**: `panel_target`, `pin_last`, `pin_path`,
  `panel_selected_count`, `panel_is_selected`, `toggle_panel_selection`,
  `panel_selected_ids`, `combine_batch`, `thumb_image`, `sync_thumbs`.
- **`ui/demo.rs`**: escenas `panel_scene_*`, `PANEL_SCENES`, `DemoHook`,
  `DemoChoice` (+impl), `demo_hook`, `demo_hook_with_env`, `demo_toast_count`,
  `demo_preferences`, `apply_demo`, `panel_state`, `panel_setup`, `spec`,
  `hud_spec`.
- **`ui/run.rs`**: `run`.

## 2.4 Orden de extracción

Extraer primero lo que no depende de nada y dejar los hubs para el final
minimiza la visibilidad temporal: mientras un helper sigue en `ui.rs`, un
submódulo hijo puede llamarlo aunque sea privado (la privacidad alcanza a los
descendientes).

1. **Fase 0 · preparación (sin mover código).** Fijar línea base
   (`cargo check --locked --tests`, `cargo test --locked`) y guardar árboles
   headless de referencia (`--tree`/`--snap` por escena) para comparar después.
2. **Fase 1 · módulos sin `impl State` ni dependencias salientes:**
   `ui/window.rs`, `ui/hotkey_diag.rs` y `ui/demo.rs` (incluye `spec` y
   `hud_spec`). Verificar tras cada uno.
3. **Fase 2 · proveedores de `State` con pocas aristas salientes:**
   `ui/clipboard.rs`, `ui/save.rs`, `ui/batch.rs`, `ui/gallery.rs`,
   `ui/toast.rs`, `ui/history.rs`. Sus llamadas a hubs (`sync_hud`,
   `sync_gallery`, `sync_settings_status`) siguen apuntando a `ui.rs`.
4. **Fase 3 · hubs, de dentro hacia fuera:** `ui/session.rs` (Hud + sesión),
   `ui/panel.rs`, `ui/capture.rs`, `ui/hotkeys.rs` y, juntos o coordinados,
   `ui/printscreen.rs` + `ui/settings.rs`. Aquí aparecen los `pub(super)`.
5. **Fase 4 · cableado:** `ui/run.rs`, el último porque consume casi todos los
   grupos.
6. **Fase 5 · pruebas y limpieza:** repartir `mod tests` por módulo (o dejar
   `ui/tests.rs` con `pub(super)`), reescribir las pruebas que leen
   `include_str!("ui.rs")`, eliminar las vistas legacy (§4) y ejecutar la
   limpieza de código muerto (§3).

Cada fase debe ser un commit independiente que compile y pase la suite; el
movimiento debe ser mecánico (cortar/pegar + imports), sin reordenar lógica.

## 2.5 Riesgos de visibilidad e imports

1. **Campos de `State`.** Si `State` se queda en `ui.rs` (recomendado), los
   submódulos hijos acceden a sus campos privados sin cambios: la privacidad de
   Rust incluye a los descendientes. Si `State` se moviera a `ui/state.rs`, los
   módulos hermanos dejarían de verlos y habría que hacer `pub(super)` casi
   todos los campos: **no mover `State` en esta fase**.
2. **Tipos usados por campos de `State`.** `Registration`, `LiveHotkeys` y
   `CaptureRun` viven hoy en `ui.rs`; si se mueven a submódulos, el `State` del
   padre necesita verlos → `pub(super)` (o `pub(crate)`). `CaptureLiveness`
   también lo construyen las pruebas → `pub(super)`. Lo mismo aplica a
   `ShortcutAction`, `CaptureRefusal` y `HotkeyRoute` si las pruebas siguen
   centralizadas.
3. **Métodos privados entre grupos.** Hay **27** llamadas cruzadas a métodos
   privados; con las pruebas centralizadas se añaden **10** más (total
   **37**): `anchor_panel`, `apply_gallery_action`, `apply_panel`,
   `apply_toast_action`, `capture_path`, `clear_toasts`, `copy_paths`,
   `enqueue_printscreen_startup`, `note_printscreen_delivery`, `pin_path`,
   `place_panel`, `publish`, `publish_paths`, `reregister_all_shortcuts`,
   `save_paths`, `save_preferences`, `seed_demo_toast`, `show_session_notice`,
   `show_toast`, `start_capture`, `suggested_name`, `sync_gallery`, `sync_hud`,
   `sync_panel_height`, `sync_registrations_from_live`, `sync_settings_status`,
   `sync_toast_session` y las 10 adicionales de pruebas
   (`end_capture_without_worker`, `hotkey_specs`, `open_capture`,
   `panel_window_height`, `register_missing`, `remember_printscreen_previous`,
   `request_capture_sound`, `resolve_open_path`, `runtime_status`,
   `stale_capture`). Alternativa: mover las pruebas al módulo dueño y reducir
   esa lista.
4. **Re-exports obligatorios en `ui.rs`.** Consumidores externos usan:
   `State` (panel_view, panel_click_diag, view, settings_view, tray_runtime),
   `Hud` (view), `PanelSecondary` (panel_view), `PANEL_SIZE` y
   `PANEL_SIZE_EXPANDED` (panel_view, platform, panel_click_diag), `spec`
   (main), `hud_spec` (main) y `run` (main). `PANEL_MIN_SIZE`, `HUD_SIZE`,
   `PANEL_THUMB_CACHE_LIMIT` y las funciones de opciones de ventana no se usan
   fuera de `ui`, así que pueden quedar privadas del módulo raíz.
5. **Imports por módulo.** Tras el corte, `use super::*` compila pero oculta
   dependencias; recomiendo imports explícitos (`use super::{State, …}`) y
   `use super::*` solo en los módulos de pruebas. Las dependencias circulares
   entre módulos son legales en Rust y no requieren orden especial.
6. **`#[cfg(test)]`.** Deben viajar con su ítem: el campo `Hud::finish_presses`,
   sus incrementos y el `impl State` de `seed_shortcut_registrations`
   (L6488–6498).
7. **Enlaces de documentación.** Los `[`Self::metodo`]` y rutas como
   `crate::ui::State` siguen siendo válidos si se mantienen los re-exports;
   conviene revisar avisos de `cargo doc`.
8. **Orden y rustfmt.** Mover bloques completos y ejecutar `cargo fmt` tras cada
   commit; no mezclar el movimiento con cambios de lógica para que el diff sea
   revisable.

## 2.6 Qué dejar fuera de este refactor

- Partir los 42 campos de `State` en sub-estados (`ShortcutsState`,
  `HistoryState`, `PrintScreenState`, `PanelState`…). Es la modularización
  «real», pero toca cientos de sitios y multiplica el riesgo de cambio de
  comportamiento. Se puede plantear después, con acceso mediante métodos.
- Cambiar la API de `panel_view.rs` o `settings_view.rs`.
- Mover la lógica de vistas: `panel_view` y `settings_view` ya son los dueños
  de producción; `ui` es el estado y el cableado.

---

# 3. Inventario de ítems muertos y avisos `dead_code`

## 3.1 Línea base exacta

Comando ejecutado una vez:

```
cargo check --locked --tests
```

Resultado: **38 diagnósticos `dead_code` que cubren 87 ítems**, todos en la
unidad `bin "capturador" test`; 0 errores de compilación. Recuento por archivo:

| Archivo | Ítems | Archivo | Ítems |
|---|---:|---|---:|
| `history_runtime.rs` | 27 | `pin_runtime.rs` | 14 |
| `tray_runtime.rs` | 15 | `edit_engine.rs` | 13 |
| `toast.rs` | 5 | `panel_theme.rs` | 3 |
| `gallery.rs` | 2 | `history.rs` | 2 |
| `printscreen.rs` | 2 | `clipboard.rs` | 1 |
| `panel_frame.rs` | 1 | `preferences.rs` | 1 |
| `settings.rs` | 1 | **Total** | **87** |

`ui.rs` **no aparece**: no tiene avisos sin silenciar en esta línea base. Los
únicos ítems de `ui.rs` silenciados son `show_gallery`
(`#[allow(dead_code)]`, L1462) y los campos/ramas `#[cfg(test)]` del HUD.

## 3.2 Inventario y decisión propuesta

Regla propuesta: **borrar** si no hay llamador ni prueba que lo use (es el caso
de los 87: el propio target de pruebas los declara muertos). Se conserva un
ítem solo si representa un contrato documentado y aún no cableado, y entonces
se marca con `#[expect(dead_code, reason = "…")]` (no `#[allow]`: `expect`
falla cuando el ítem vuelve a usarse y obliga a retirar la anotación).

| Archivo | Ítem(s) | Decisión | Motivo |
|---|---|---|---|
| `clipboard.rs` | `publish_text` (L398) | Borrar | Sin llamador; `publish`/`publish_paths` son la vía real |
| `edit_engine.rs` | `REDACTION_SOLID_BLACK`, `FONT_GLYPH_HEIGHT`, `Rect::full`, `Operation`, `MemoryLimits::for_max_rgba_bytes`, `EditEngine` | Borrar | Alias/constantes/atajos sin uso |
| `edit_engine.rs` | `EditDocument::{original_width, original_height, original_rgba_copy, redo_operations, is_modified, memory_limits, export_png_with_limits}` | Borrar | API del editor no cableada ni probada; el historial de git la conserva |
| `gallery.rs` | `selection_anchor`, `thumbnail_scale` | Borrar | Getters sin llamador |
| `history.rs` | `History::import_pngs`, `CleanupPolicy::disabled` | Borrar | Sin llamador |
| `history_runtime.rs` | `HistoryService::{scan, read_entry, import_batch, import_batch_report, lease_many}`, `RestoredCapture::origin_name` | Borrar | API del servicio no integrada |
| `history_runtime.rs` | `UsageKind::{Clipboard, Session, Editor, Transfer, Export}` | Borrar variantes | Ajustar los `match` que las nombren; no se construyen nunca |
| `history_runtime.rs` | `HistoryLease::{id, usage}` | Borrar | Sin llamador |
| `history_runtime.rs` | `RetentionPolicy::{conservative, from_cleanup_policy, with_max_age_ms, with_max_entries, with_max_total_bytes, with_keep_latest}` | Borrar | Builders sin uso; la retención real vive en preferencias |
| `history_runtime.rs` | `CleanupPreview::ticket` | Borrar | Sin llamador |
| `history_runtime.rs` | `BatchImportReport` + `is_complete/total/ids`, `ImportedCapture`, `FailedCapture`, `HistoryRuntimeError::BatchImportFailed` | Borrar | API de importación en lote no usada |
| `panel_frame.rs` | `apply` | Borrar | Stub sin llamador |
| `panel_theme.rs` | `Metrics::{gap, pad, icon}` | Borrar | Sin llamador |
| `pin_runtime.rs` | `PinEvent::id`, `open_pin_now` | Borrar | Sin llamador |
| `pin_runtime.rs` | `OpenPin::{key, handle}` | Borrar campos y simplificar `Registry::insert` | `WindowHandle` no tiene `Drop`: no mantiene nada vivo |
| `pin_runtime.rs` | `Registry::{ids, handles, handle, key_of}` | Borrar | Sin llamador |
| `pin_runtime.rs` | `PinHost::{open_content, close, close_all, open_ids, key_of, is_open}` | Borrar | El host integrado solo usa `new`/`open`/`open_count` |
| `preferences.rs` | `extract_known` | Borrar | Sin llamador |
| `printscreen.rs` | `previous`, `disable` | Borrar | Sustituidos por la API que conserva el valor previo |
| `settings.rs` | `Settings::clear_notice` | Borrar | Sin llamador |
| `toast.rs` | `WINDOW_KEY` | Borrar | Sin llamador |
| `toast.rs` | `Action::Save(u64)` | Borrar variante y su rama en `ui::apply_toast_action` | Nunca se construye |
| `toast.rs` | `ToastStack::{visible_height_pt, window_handle, setup}` | Borrar | Sin llamador |
| `tray_runtime.rs` | `icon_from_png` | Borrar | Sin llamador |
| `tray_runtime.rs` | `TrayHost::{start, start_with_png, start_with_icon, start_full_with_png, set_tooltip, status, has_full_menu, refresh, set_icon_png, host_shown, icon_state, re_registrations, quit_requested, tray}` | Borrar | La app usa `start_full`; el resto es API de bandeja no consumida |

**Excepciones posibles (solo si el equipo decide conservarlas):** las API de
`history_runtime`, `pin_runtime`, `tray_runtime` y `edit_engine` podrían
mantenerse con `#[expect(dead_code, reason = "API del servicio X aún no
cableada (ver informe Y)")]`. Eso dejaría 4–5 anotaciones visibles y
justificadas, no 87 avisos. Mi recomendación es borrarlas: son un binario, no
una librería, y el historial de git las recupera cuando se integren.

## 3.3 Código muerto oculto tras `allow` en bloque

La línea base solo mide lo no silenciado. Estos módulos esconden ítems muertos
y hay que tratarlos en una segunda pasada para que el «cercano a 0» sea real:

- `main.rs`: `#[allow(dead_code)]` sobre `hotkeys` (L28), `save_flow` (L67),
  `settings_texts` (L74), `settings_view` (L77) y
  `#[allow(unsafe_code, dead_code)]` sobre `panel_click_diag` (L39).
- `icons.rs` (`#![allow(dead_code)]`): catálogo de iconos; un `#[expect]`
  con motivo «catálogo completo» sería legítimo.
- `panel_activation.rs`, `panel_state.rs`, `panel_click_diag.rs`: máquinas de
  estado/diagnóstico con API completa; convertir a `#[expect]` por módulo con
  motivo concreto o podar.
- `settings_view.rs` (`#![allow(dead_code)]`): vista de producción; el allow
  oculta piezas no cableadas. Debe auditarse al retirar la vista legacy.

Propuesta: retirar cada `allow` en bloque, compilar y sustituirlo por
`#[expect(dead_code, reason = "…")]` solo donde el motivo sea real. Estimación:
la cifra oculta podría ser del mismo orden que los 87 visibles.

## 3.4 Muertos específicos de `ui.rs` que aparecen al retirar las vistas legacy

| Ítem | Situación actual | Tras retirar `view.rs` legacy |
|---|---|---|
| `State::show_gallery` (L1463) | `#[allow(dead_code)]`; solo lo menciona una prueba que comprueba que **no** se llama | Borrar: la galería no se muestra en producción |
| `State::save_batch_to_history` (L855) | Solo lo llama `view::view` (vista legacy) | Pasa a muerto → borrar |
| `State::copy_batch_paths` (L2859) | Solo lo llama `view::view` | Pasa a muerto → borrar |
| `view::{view, button, history_section, history_preview_enabled}` | `view::view` no tiene llamador de producción | Borrar con su módulo de pruebas |
| `settings::view` y su modelo (`rows`, `Row`, `RowKind`, `Activation`, `Metrics`, `Look`, `sidebar`, `content`, `card`, `row_element`, `row_key_event`, `control`, `chip`, `keycaps`, `nav_key`, `row_key`, `pane_key`) | `#[allow(dead_code)]`; solo pruebas | Borrar en una tarea aparte (§4) |

Si se borra `show_gallery`, la ventana de galería queda sin ningún abridor en
producción: o se acepta (la galería se retiró de facto) o se conecta a la
bandeja como paso previo. Decidir explícitamente; no dejar el `allow` como
estado permanente.

## 3.5 Estimación tras la limpieza

- Borrando los 87 ítems del §3.2: **0 avisos** en el target de pruebas.
- Tras retirar las vistas legacy y los 3 métodos de `ui.rs`: **0 avisos
  nuevos** en el binario por ese motivo.
- Si se conservan las 4–5 APIs con `#[expect]`: **0 avisos y 4–5 `expect`
  justificados**.
- La segunda pasada del §3.3 puede revelar más; el objetivo realista es
  **0 avisos y ≤ 5 `expect` con motivo**, no ocultar con `allow` en bloque.

---

# 4. Veredicto sobre las vistas legacy de Ajustes

## 4.1 `settings::view` (settings.rs)

**Quién la referencia**

- `settings.rs`, pruebas: `Runtime::new(settings, view, …)` en L3102, L3163,
  L3175 y L3195.
- Ningún llamador de producción: `settings::spec()` (L1889–1910) monta
  `crate::settings_view::view` (L1906); `settings_view.rs` L1909 solo menciona
  su firma en un doc.
- Lleva `#[allow(dead_code)]` y un doc que la describe como «respaldo y para
  las pruebas sin escritorio».

**Qué es**

La vista monolítica original, con su modelo paralelo: `Settings::rows()`
(L939–1284), `RetentionField` (L1285–1320), `retention_choice` (L1321–1349),
`keep_latest_choice` (L1350–1381), `hotkey_registration_failed` (L1393–1416),
`hotkey_status_value` (L1417–1425), `Metrics` (L1492–1531), `Row`/`RowKind`
(L1533–1565), `impl Row` (L1566–1625), `Activation` (L1626–1699), `keycaps`,
`nav_key`, `row_key`, `pane_key` (L1780–1815), y la vista `Look`/`view`/
`sidebar`/`nav_item`/`content`/`notice_bar`/`card`/`row_element`/
`row_key_event`/`control`/`chip` (L1817–2425). En total ≈ 1.240 líneas de
producción más las pruebas.

**¿Tiene pruebas?** Sí: 18 funciones de prueba de `settings.rs` tocan el modelo
o la vista legacy (entre ellas `every_section_has_unique_rows_and_the_expected
_controls`, `retention_rows_are_editable_and_dispatch_one_action_per_change`,
`panel_renders_headless_in_every_section_and_scale`,
`legacy_toggle_puts_the_knob_last_only_when_on`,
`spec_mounts_the_declarative_view_with_the_same_state_and_scenes`).

**Veredicto: eliminable sin cambio de comportamiento en producción.** No es
un borrado puro: hay que retirar o portar 18 pruebas y conservar las piezas
compartidas (`Section`, `SettingsAction`, `RuntimeStatus`, `Notice`,
`OpenChoice`, `conflict_notice`, `chord_spec_from_event`, `dispatch`, `sync`,
`reject`, `select`, `begin_capture`…). `settings_view.rs` ya es la vista de
producción con 62 pruebas propias.

## 4.2 `view::view` (view.rs)

**Quién la referencia**

- `view.rs`, pruebas: `Runtime::new(State::default(), view, …)` en L604,
  L648, L856, L931 y L952.
- Ningún llamador de producción: el panel monta `crate::panel_view::view`
  (`ui::spec`, L3693). `view::hud` sí es producción: lo usan `hud_spec`
  (L3772) y `run` (L3930).

**Qué es**

La vista antigua del panel: `button` (L11–41), `view` (L43–318),
`history_preview_enabled` (L319–321) y `history_section` (L323–505). El HUD
(L506–593) es independiente y sigue vivo.

**¿Tiene pruebas?** Sí: 8 pruebas en view.rs; 5 usan la vista legacy
(`retired_editor_ocr_and_autosave_actions_do_not_reappear`,
`panel_and_hud_render_in_both_themes_without_desktop_io`,
`shortcut_row_hides_retry_and_status_when_all_registered`,
`shortcut_row_shows_field_state_and_reason_when_one_fails`,
`history_preview_is_available_for_retention_without_selection`). Las 3 exclusivas del HUD
(`hud_uses…`, `hud_finish…`, `hud_client…`) y la mitad HUD de
`panel_and_hud…` se conservan.

**Veredicto: eliminable.** Mover `hud` a `ui/session.rs` (o `ui/hud.rs`),
borrar el resto y retirar `mod view;` de `main.rs`: `view.rs` (967 líneas)
desaparece. Sin cambio de comportamiento en producción; se pierden 5 pruebas
legacy (o se portan a `panel_view`, que ya tiene 26).

## 4.3 Conclusión

Ambas son **duplicados reales, no código vivo**: la producción usa
`settings_view::view` y `panel_view::view`. La de `settings.rs` está silenciada
con `allow`; la de `view.rs` solo sobrevive por sus pruebas. Recomiendo
retirarlas en un encargo aparte (`UIREF-02`), después del troceado, para que el
diff del refactor sea solo movimiento y la eliminación se revise con su propio
conjunto de pruebas.

---

# 5. Pruebas

## 5.1 Cobertura existente de `ui.rs`

- `ui.rs`: **90 pruebas** `#[test]` en L4235–6485 (2.251 líneas con 5 helpers:
  `production_source`, `production_function`, `test_item`, `scratch`,
  `store_with_two`, más `StoreCleanup`).
- Vecinos relevantes: `panel_view.rs` 26, `view.rs` 8, `settings.rs` 40,
  `settings_view.rs` 62, `panel_click_diag.rs` 5. La suite total del crate es
  amplia (capture 67, preferences 55, toast 56, hotkeys 32…).

Por grupo tocado (una prueba puede tocar varios; recuento orientativo, sin
nombres genéricos como `default`/`new`):

| Grupo | Pruebas | Grupo | Pruebas |
|---|---:|---|---:|
| panel | 16 | printscreen | 14 |
| session | 13 | capture | 12 |
| hotkeys | 12 | demo | 9 |
| settings | 8 | toast | 7 |
| batch | 6 | history | 5 |
| save | 3 | window | 2 |
| run / gallery / clipboard / hotkey_diag | 1 cada uno | | |

El Apéndice B lista las 90 con línea, tamaño y grupos que ejercitan.

## 5.2 Módulos extraídos que necesitan cobertura nueva o ajustada

- **Ajuste obligatorio de pruebas existentes:**
  - Las 9 pruebas que hacen `include_str!("ui.rs")` (L4313, 4438, 4516, 4663,
    4718, 4731, 4826, 4872, 5262) y los helpers `production_source` /
    `production_function` dejan de funcionar si el código inspeccionado se
    mueve. Opciones: leer la concatenación de los nuevos archivos, o
    convertir las aserciones de texto en pruebas de comportamiento (mejor).
  - Las pruebas que acceden a métodos privados de varios grupos necesitan que
    las pruebas vivan en el módulo dueño o que el método sea `pub(super)`.
  - Las 5 pruebas de `view.rs` y las 18 de `settings.rs` que usan las vistas
    legacy se borran o se portan.
- **Cobertura que conviene añadir (pequeña, tras el split):**
  - `ui/window.rs`: equivalencia de cada `*_window_options` (tamaño mínimo,
    transparencia, exclusión de captura) si no se cubre ya con
    `only_the_toast_window_is_transparent`,
    `settings_is_capturable…` y `own_windows_measure…`.
  - `ui/panel.rs`: `bottom_right_position` ya tiene prueba; añadir un caso
    DPI 100 % además de 175 %.
  - `ui/toast.rs`: las cuatro acciones (`Copy`, `Save`, `Open` y cierre) tras
    borrar `Action::Save` si se decide conservarla.
  - `ui/history.rs`: limpieza con selección vacía ya está; falta el camino
    `confirm_history_cleanup` con preview vacío y con error del worker.
  - `ui/gallery.rs` (1 prueba), `ui/clipboard.rs` (1), `ui/run.rs` (1):
    grupos con poca cobertura directa; no hace falta cobertura exhaustiva
    porque el refactor no cambia lógica, pero sí un smoke test por módulo.
- **No añadir** pruebas que dependan de la estructura de archivos: son las que
  el propio refactor rompe.

## 5.3 Criterio de pruebas para el refactor

1. Antes: `cargo test --locked` en verde y recuento anotado por archivo.
2. Después de cada fase: misma suite en verde; ninguna prueba nueva en rojo.
3. Al retirar vistas legacy: el recuento baja exactamente por las pruebas
   borradas (documentadas) o las portadas.
4. Las pruebas de árbol headless (`--tree`) deben producir la misma salida para
   cada escena antes y después.

---

# 6. Riesgos del refactor y criterios de verificación

## 6.1 Riesgos y mitigaciones

| Riesgo | Probabilidad | Impacto | Mitigación |
|---|---|---|---|
| Privacidad entre submódulos: métodos/tipos privados dejan de verse | Alta | Compilación | `pub(super)` en los 37 métodos y tipos de §2.5; mover hubs al final |
| Pruebas que leen `include_str!("ui.rs")` | Segura | 9 pruebas | Convertir a comportamiento o leer varios archivos; hacerlo en la fase de pruebas |
| Deriva de comportamiento al mover bloques | Media | Alto | Movimiento mecánico, sin tocar lógica; revisar diff por bloque; commit por módulo |
| `State` y sus campos en un submódulo rompen el acceso | Media | Alto | No mover `State` en esta fase |
| `#[cfg(test)]` olvidado en el movimiento | Media | Compilación/pruebas | Mover campos e impl completos; `cargo check --tests` tras cada fase |
| Enlaces de documentación rotos | Media | Bajo | Mantener re-exports y revisar `cargo doc` |
| Conflictos con trabajo en curso en `ui.rs` | Alta (archivo grande) | Medio | Coordinar por AGENTS.md: un solo worker sobre `ui.rs`; fases cortas |
| Pérdida de trazabilidad git/blame | Segura | Bajo | Commits de solo movimiento; `git log --follow` |
| Borrar código muerto que vuelve a una fase futura | Baja | Bajo | Git conserva la historia; reañadir es barato |
| La galería queda sin abridor al borrar `show_gallery` | Media | Medio | Decidir: conectar a bandeja o aceptar retirada; no dejar `allow` permanente |

## 6.2 Criterios de verificación

**Compilación y avisos**

1. `cargo check --locked --tests` sin errores y sin avisos nuevos respecto a
   la línea base; objetivo final 0 `dead_code`.
2. `cargo build --locked` (binario) sin avisos.
3. `cargo fmt --check`.

**Comportamiento**

4. `cargo test --locked` en verde; el recuento solo baja por pruebas legacy
   borradas explícitamente.
5. **Misma UI**: capturar el árbol headless de cada escena antes y después y
   comparar (`--tree`/`--snap`, o `CAPTURADOR_SHOT` para panel, ajustes, HUD,
   galería, aviso y pin). Escenas del panel: `vacio`, `uno`, `lote`,
   `seleccion`, `sesion`, `claro`, `modos`, `combinar`. De Ajustes: `general`,
   `atajos`, `capturas`, `archivos`, `historial`, `privacidad`, `claro`. HUD:
   `sesion`, `claro`.
6. Prueba manual de humo: captura, añadir en sesión, copiar, guardar (archivo y
   carpeta), fijar, combinar, abrir Ajustes, cambiar un atajo, Impr Pant
   (usar/revertir/alternativa), historial (listar, filtrar, restaurar, vista
   previa, limpiar), bandeja y salir.
7. DPI: ejecutar la humo a 100 %, 150 % y 175 % si hay pantalla disponible; las
   pruebas cubren 175 % en geometría.

**Estructura**

8. Ningún archivo de producción supera ~550 líneas (excepto `tests`).
9. `ui.rs` solo contiene estado raíz, re-exports y declaraciones de módulos.
10. Nada del código movido cambia de firma ni de cuerpo en el mismo commit que
    lo mueve.

## 6.3 Secuencia recomendada de commits

1. `refactor(ui): prepara ui/ y mueve constantes y opciones de ventana`
2. `refactor(ui): extrae diagnóstico de atajos`
3. `refactor(ui): extrae escenas demo, spec y hud_spec`
4. `refactor(ui): extrae portapapeles, guardado, lote, galería, aviso e historial`
5. `refactor(ui): extrae Hud y sesión`
6. `refactor(ui): extrae panel y captura`
7. `refactor(ui): extrae atajos`
8. `refactor(ui): extrae Impr Pant y puente de Ajustes`
9. `refactor(ui): extrae run y adelgaza ui.rs`
10. `test(ui): reparte pruebas y reescribe las de introspección de fuente`
11. `refactor: retira las vistas legacy de settings.rs y view.rs` (UIREF-02)
12. `chore: limpia 87 ítems muertos y convierte allow en expect` (DEAD-01)

---

Los apéndices que siguen contienen el inventario completo por grupo, la tabla
de las 90 pruebas y las aristas entre grupos.

---

# Apéndice A · Inventario de ítems por grupo

Rangos `Lxxx–Lyyy` sobre `src/ui.rs`. `State::` indica método de `impl State`;
`Tipo::` método de otro `impl`. Los rangos de un `impl State` son L616–3041
salvo `seed_shortcut_registrations`, que es L6489–6498 (`#[cfg(test)]`).

#### window
- L29–29 · `ACTION_COUNT`
- L32–32 · `ALTERNATE_CAPTURE`
- L44–44 · `PANEL_SIZE`
- L45–45 · `PANEL_SIZE_EXPANDED`
- L54–54 · `PANEL_WINDOW_RADIUS`
- L55–55 · `HUD_WINDOW_RADIUS`
- L56–56 · `GALLERY_WINDOW_RADIUS`
- L59–59 · `PANEL_EDGE_MARGIN`
- L60–60 · `PANEL_EDGE_INSET`
- L62–62 · `PANEL_MIN_SIZE`
- L65–65 · `HUD_SIZE`
- L69–69 · `PANEL_THUMB_CACHE_LIMIT`
- L78–87 · `panel_window_options`
- L92–98 · `panel_windows_options`
- L102–112 · `hud_window_options`
- L116–121 · `hud_windows_options`
- L130–132 · `settings_windows_options`

#### state
- L135–197 · `State`
- L200–203 · `PanelSecondary`

#### hotkeys
- L206–211 · `ShortcutAction`
- L214–214 · `ShortcutAction::ALL`
- L216–218 · `ShortcutAction::from_index`
- L220–225 · `ShortcutAction::index`
- L229–241 · `shortcut_handler`
- L249–253 · `parse_hotkey`
- L257–263 · `HotkeyRoute`
- L270–282 · `hotkey_route`
- L292–294 · `alternate_capture_wanted`
- L302–304 · `startup_fix_should_run`
- L331–339 · `validate_global_hotkey`
- L347–382 · `install_hotkey`
- L386–390 · `display_hotkey`
- L392–399 · `registration_error`
- L402–407 · `Registration`
- L416–422 · `LiveHotkeys`
- L425–431 · `LiveHotkeys::default`
- L436–438 · `LiveHotkeys::is_registered`
- L444–453 · `LiveHotkeys::release`
- L455–464 · `LiveHotkeys::release_all`
- L617–623 · `State::can_retry_shortcuts`
- L625–649 · `State::hotkey_specs`
- L654–674 · `State::shortcut_health`
- L677–682 · `State::shortcut_failures`
- L696–716 · `State::shortcut_reports`
- L718–734 · `State::shortcut_status`
- L1254–1271 · `State::register_missing`
- L1273–1288 · `State::retry_shortcuts`
- L1294–1330 · `State::sync_alternate_capture`
- L1333–1336 · `State::alternate_capture`
- L1341–1355 · `State::sync_registrations_from_live`
- L1357–1372 · `State::open_keyboard_settings`
- L2077–2098 · `State::reregister_all_shortcuts`
- L3210–3217 · `hotkey_field_index`
- L3219–3226 · `hotkey_values`
- L3234–3285 · `reregister_hotkeys`
- L6490–6497 · `State::seed_shortcut_registrations`

#### hotkey_diag
- L3778–3778 · `HOTKEY_DIAG_WAIT_SECS`
- L3785–3798 · `shortcut_action_for`
- L3801–3808 · `describe_shortcut_action`
- L3820–3902 · `run_hotkey_diagnostic`

#### capture
- L308–313 · `CaptureRefusal`
- L316–324 · `capture_refusal`
- L473–473 · `CAPTURE_STALE_GRACE`
- L477–480 · `CaptureLiveness`
- L483–488 · `CaptureLiveness::new`
- L490–492 · `CaptureLiveness::is_running`
- L495–498 · `CaptureLiveness::ended_ago`
- L501–508 · `CaptureLiveness::mark_ended`
- L512–512 · `CaptureWorker`
- L515–517 · `Drop for CaptureWorker::drop`
- L521–524 · `CaptureRun`
- L2627–2629 · `State::capture_mode`
- L2634–2640 · `State::end_capture_without_worker`
- L2648–2657 · `State::stale_capture`
- L2660–2672 · `State::recover_stale_capture`
- L2680–2686 · `State::request_capture_sound`
- L2688–2853 · `State::start_capture`

#### panel
- L1794–1807 · `State::run_panel_activation_effect`
- L1811–1816 · `State::arm_panel_keyboard`
- L1820–1882 · `State::run_panel_effect`
- L1885–1892 · `State::panel_window_height`
- L1903–1915 · `State::sync_panel_height`
- L1917–1933 · `State::apply_panel`
- L1937–1939 · `State::hide_panel`
- L1943–1945 · `State::hide_panel_because`
- L1952–1960 · `State::quit`
- L1964–1986 · `State::place_panel`
- L1997–2012 · `State::anchor_panel`
- L2457–2462 · `State::show_panel`
- L2465–2467 · `State::panel_secondary`
- L2471–2482 · `State::toggle_panel_secondary`
- L3701–3703 · `should_auto_hide`
- L3705–3715 · `auto_hide_on_blur`
- L3722–3726 · `panel_geometry`
- L3734–3739 · `apply_panel_scale`
- L3744–3752 · `panel_visibility`
- L4215–4232 · `bottom_right_position`

#### hud
- L526–538 · `Hud`
- L541–551 · `Hud::default`
- L555–558 · `Hud::with_theme`
- L560–568 · `Hud::finish`
- L1374–1421 · `State::sync_hud`

#### session
- L1425–1431 · `State::session_shortcut_label`
- L1714–1749 · `State::toggle_session`
- L1755–1761 · `State::session_shortcut`
- L1764–1779 · `State::finish`
- L1781–1790 · `State::clear`

#### toast
- L578–588 · `toast_capture`
- L591–597 · `session_notice_key`
- L600–602 · `session_notice_text`
- L606–614 · `toast_session_notice`
- L1492–1511 · `State::show_toast`
- L1516–1525 · `State::show_session_notice`
- L1530–1538 · `State::clear_toasts`
- L1543–1546 · `State::sync_toast_session`
- L1550–1574 · `State::seed_demo_toast`
- L1578–1610 · `State::apply_toast_action`
- L1614–1618 · `State::resolve_open_path`
- L1621–1636 · `State::open_capture`

#### gallery
- L1433–1458 · `State::sync_gallery`
- L1463–1490 · `State::show_gallery`
- L1638–1643 · `State::capture_path`
- L1645–1709 · `State::apply_gallery_action`

#### history
- L740–742 · `State::history_entries`
- L744–746 · `State::history_notice`
- L748–750 · `State::history_selected_count`
- L752–754 · `State::history_entry_selected`
- L756–758 · `State::has_history_preview`
- L760–764 · `State::toggle_history_entry`
- L766–768 · `State::select_all_history`
- L770–772 · `State::clear_history_selection`
- L855–897 · `State::save_batch_to_history`
- L899–954 · `State::refresh_history`
- L957–959 · `State::history_query`
- L962–964 · `State::history_filter_active`
- L968–977 · `State::history_filter_last_day`
- L980–986 · `State::history_filter_large`
- L989–992 · `State::clear_history_filter`
- L997–1080 · `State::restore_history_selection`
- L1086–1148 · `State::preview_history_delete`
- L1152–1252 · `State::confirm_history_cleanup`
- L3139–3143 · `history_root`
- L3152–3163 · `preview_history`
- L3171–3180 · `cleanup_guard`

#### settings
- L736–738 · `State::is_dark`
- L774–781 · `State::open_settings`
- L785–808 · `State::runtime_status`
- L812–822 · `State::sync_settings_status`
- L2050–2064 · `State::save_preferences`
- L2067–2073 · `State::publish_shared_preferences`
- L3182–3208 · `apply_settings_action`
- L3293–3344 · `handle_runtime_settings_action`
- L3346–3448 · `settings_callback`

#### printscreen
- L2015–2023 · `State::refresh_printscreen`
- L2025–2029 · `State::printscreen_needs_fix`
- L2031–2033 · `State::printscreen_can_revert`
- L2035–2037 · `State::printscreen_policy_blocked`
- L2039–2044 · `State::printscreen_status_label`
- L2046–2048 · `State::printscreen_notice`
- L2101–2109 · `State::remember_printscreen_previous`
- L2117–2140 · `State::await_printscreen_delivery`
- L2143–2150 · `State::note_printscreen_delivery`
- L2159–2204 · `State::enqueue_printscreen_startup`
- L2213–2282 · `State::finish_printscreen_startup`
- L2286–2358 · `State::use_capturador_for_printscreen`
- L2362–2418 · `State::revert_printscreen_setting`
- L2422–2453 · `State::use_alternate_capture_shortcut`
- L3045–3050 · `PrintScreenChange`
- L3056–3092 · `printscreen_change_notice`
- L3100–3113 · `verify_restore`
- L3117–3119 · `printscreen_write_confirmed`
- L3123–3137 · `previous_from_backup`

#### clipboard
- L2855–2857 · `State::copy`
- L2859–2861 · `State::copy_batch_paths`
- L2863–2890 · `State::copy_paths`
- L2892–2901 · `State::publish`
- L2906–2936 · `State::publish_paths`

#### save
- L2939–2941 · `State::save_dialog_is_file`
- L2943–2957 · `State::save`
- L2962–2974 · `State::suggested_name`
- L2979–3040 · `State::save_paths`

#### batch
- L825–833 · `State::panel_target`
- L837–846 · `State::pin_last`
- L848–852 · `State::pin_path`
- L2485–2487 · `State::panel_selected_count`
- L2489–2491 · `State::panel_is_selected`
- L2495–2499 · `State::toggle_panel_selection`
- L2502–2508 · `State::panel_selected_ids`
- L2517–2597 · `State::combine_batch`
- L2601–2606 · `State::thumb_image`
- L2610–2625 · `State::sync_thumbs`

#### demo
- L3450–3450 · `panel_scene_start`
- L3452–3458 · `panel_scene_one`
- L3460–3466 · `panel_scene_batch`
- L3468–3474 · `panel_scene_selection`
- L3476–3482 · `panel_scene_session`
- L3484–3487 · `panel_scene_light`
- L3489–3492 · `panel_scene_modes`
- L3494–3497 · `panel_scene_combine`
- L3499–3508 · `PANEL_SCENES`
- L3513–3522 · `DemoHook`
- L3527–3531 · `DemoChoice`
- L3535–3542 · `DemoChoice::parse`
- L3546–3577 · `DemoChoice::apply`
- L3581–3583 · `demo_hook`
- L3588–3604 · `demo_hook_with_env`
- L3609–3616 · `demo_toast_count`
- L3622–3631 · `demo_preferences`
- L3636–3656 · `apply_demo`
- L3659–3663 · `panel_state`
- L3665–3668 · `panel_setup`

#### spec
- L3670–3696 · `spec`
- L3755–3775 · `hud_spec`

#### run
- L3904–4208 · `run`

---

# Apéndice B · Inventario de las 90 pruebas de `ui.rs`

| Línea | Prueba | Líneas | Grupos tocados (puntuación) |
|---:|---|---:|---|
| L4250 | `stopping_session_leaves_batch_even_while_post_capture_work_is_busy` | 20 | session:2 |
| L4274 | `a_session_change_shows_one_text_notice_in_the_active_language` | 34 | toast:8 |
| L4312 | `session_notice_is_emitted_exactly_once_per_change` | 14 | toast:2 |
| L4330 | `session_toggle_updates_the_panel_message_in_the_active_language` | 15 | session:3 |
| L4349 | `starting_a_session_starts_one_capture_and_finishing_starts_none` | 18 | panel:5 session:2 |
| L4370 | `finishing_without_a_session_requests_no_capture` | 8 | panel:2 |
| L4383 | `a_cancelled_first_capture_keeps_the_session_and_does_not_relaunch` | 20 | panel:2 session:2 capture:1 demo:1 |
| L4408 | `toggling_during_the_first_capture_finishes_the_session_without_relaunching` | 17 | session:2 |
| L4437 | `toggle_session_starts_exactly_one_capture_and_finish_none` | 22 | capture:2 session:1 |
| L4463 | `the_session_shortcut_captures_in_session_and_never_finishes` | 26 | panel:4 session:2 |
| L4493 | `the_finish_shortcut_ends_the_session_and_is_a_no_op_without_one` | 19 | panel:1 session:1 |
| L4515 | `one_session_shortcut_press_captures_exactly_once` | 11 | capture:1 session:1 |
| L4528 | `theme_preference_resolves_dark_light_and_system` | 10 | settings:4 |
| L4542 | `panel_content_and_frame_share_the_theme_decision` | 21 | settings:2 |
| L4565 | `settings_actions_update_the_shared_preferences_copy` | 30 | settings:5 |
| L4599 | `only_a_successful_capture_requests_the_shutter_sound` | 27 | capture:4 |
| L4630 | `a_panel_save_uses_the_configured_path_and_never_the_real_one` | 26 | settings:2 printscreen:1 save:1 |
| L4662 | `the_panel_state_is_built_with_the_preferences_path` | 8 | run:1 |
| L4675 | `a_settings_save_keeps_the_printscreen_backup_saved_by_the_panel` | 38 | settings:2 printscreen:1 save:1 |
| L4717 | `ocr_does_not_reappear_in_ui` | 10 | core |
| L4730 | `autosave_does_not_reappear_in_ui` | 13 | core |
| L4758 | `only_the_toast_window_is_transparent` | 41 | window:6 |
| L4803 | `opaque_windows_round_at_least_at_the_card_radius` | 16 | core |
| L4825 | `window_creation_keeps_the_native_round_calls` | 11 | core |
| L4841 | `settings_is_capturable_while_the_other_own_windows_stay_excluded` | 43 | window:4 |
| L4889 | `the_panel_grows_upwards_inside_the_work_area` | 38 | panel:2 |
| L4931 | `bottom_right_position_keeps_negative_desktop_origins` | 7 | panel:1 |
| L4942 | `a_capture_that_cannot_start_finishes_cleanly` | 9 | capture:1 panel:1 |
| L4955 | `a_capture_hides_the_panel_instead_of_bringing_it_back` | 10 | panel:3 capture:1 |
| L4970 | `the_stacked_notice_fits_on_screen_for_one_three_or_many` | 41 | core |
| L5016 | `a_user_show_requests_the_keyboard_and_visible_arms_it` | 19 | demo:3 panel:2 |
| L5039 | `ending_a_capture_without_a_worker_clears_busy_and_capturing` | 11 | panel:2 capture:1 demo:1 |
| L5055 | `history_preview_without_selection_plans_retention_instead_of_deleting` | 36 | history:2 |
| L5095 | `cleanup_is_guarded_while_pins_or_the_batch_are_alive` | 12 | history:4 |
| L5111 | `own_windows_measure_the_expected_client_at_175_percent` | 36 | panel:3 |
| L5152 | `a_lone_capture_shows_one_card_that_fades_in_session_too` | 37 | session:1 |
| L5193 | `toast_open_resolves_the_png_or_the_materialized_fallback` | 39 | toast:3 |
| L5236 | `toast_open_reports_failures_without_launching_a_viewer` | 19 | toast:2 |
| L5261 | `a_capture_shows_the_toast_instead_of_the_gallery` | 74 | toast:5 capture:2 gallery:2 clipboard:1 |
| L5340 | `a_capture_leaves_one_toast_card_and_n_captures_a_stack` | 52 | toast:3 |
| L5397 | `a_push_right_after_the_window_request_is_not_lost` | 25 | toast:2 |
| L5424 | `retries_only_failed_registrations_with_no_os_calls` | 53 | hotkeys:11 session:1 |
| L5479 | `shortcut_health_reports_field_state_and_reason` | 41 | hotkeys:10 |
| L5522 | `stored_spanish_defaults_translate_to_canonical_chords` | 16 | hotkeys:5 |
| L5542 | `ctrl_s_is_reserved_for_the_window_in_every_field` | 7 | hotkeys:4 |
| L5553 | `the_alternate_capture_is_only_offered_when_printscreen_is_blocked` | 12 | hotkeys:6 |
| L5570 | `a_blocking_policy_keeps_the_alternate_and_skips_the_startup_write` | 16 | hotkeys:7 |
| L5590 | `the_alternate_capture_is_a_real_window_hotkey` | 10 | hotkeys:2 |
| L5603 | `only_the_confirmed_dialog_allows_the_printscreen_write` | 11 | printscreen:3 |
| L5618 | `the_revert_restores_the_exact_previous_value` | 24 | printscreen:6 |
| L5645 | `the_published_state_reflects_revertibility` | 6 | printscreen:2 |
| L5655 | `the_startup_printscreen_fix_is_not_enqueued_headless` | 8 | printscreen:1 |
| L5668 | `an_explicit_revert_closes_the_startup_gate` | 10 | printscreen:1 |
| L5682 | `a_missing_printscreen_value_keeps_the_honest_notice_and_delivery` | 11 | core |
| L5697 | `shortcut_status_separates_registration_from_delivery` | 18 | hotkeys:4 |
| L5720 | `hotkey_route_sends_only_plain_printscreen_to_the_thread_host` | 20 | hotkeys:5 |
| L5744 | `releasing_a_slot_stops_its_thread_host` | 16 | core |
| L5762 | `hotkey_specs_follow_the_loaded_preferences` | 15 | session:3 hotkeys:2 |
| L5781 | `hotkey_field_indices_match_their_values` | 12 | hotkeys:2 |
| L5797 | `the_atomic_plan_covers_the_finish_slot` | 21 | hotkeys:3 |
| L5820 | `hud_keeps_the_dark_default_and_follows_light_preferences` | 7 | core |
| L5845 | `runtime_status_reflects_busy_and_sorted_history_selection` | 13 | settings:2 |
| L5860 | `history_selection_is_explicit_and_toggled_by_id` | 33 | history:11 |
| L5895 | `history_search_and_filters_are_local_and_reversible` | 20 | history:7 |
| L5917 | `restoring_without_selection_only_sets_a_notice` | 6 | history:3 |
| L5925 | `applied_relaectura_is_the_only_branch_that_reports_success` | 20 | printscreen:1 |
| L5947 | `not_applied_says_what_was_read_and_keeps_the_backup_for_reverting` | 29 | printscreen:2 |
| L5978 | `unreadable_relaectura_names_the_error_and_the_way_out` | 17 | printscreen:1 |
| L5997 | `a_failed_reregistration_is_appended_without_inventing_success` | 20 | printscreen:2 |
| L6019 | `restore_verification_accepts_only_the_previous_value_or_its_absence` | 36 | printscreen:8 |
| L6057 | `restored_relaectura_is_the_only_revert_branch_that_reports_success` | 21 | printscreen:1 |
| L6080 | `a_failed_revert_shows_the_read_state_and_keeps_the_backup` | 30 | printscreen:2 |
| L6112 | `auto_hide_needs_the_preference_a_blur_and_an_idle_panel` | 9 | panel:4 |
| L6123 | `hiding_the_panel_keeps_the_batch_selection_and_session` | 12 | panel:1 session:1 batch:1 |
| L6137 | `demo_hook_without_demo_keeps_settings_closed` | 5 | demo:3 settings:2 |
| L6144 | `demo_hook_with_demo_opens_settings` | 5 | demo:3 settings:2 |
| L6151 | `demo_hook_light_theme_accepts_claro_and_light` | 7 | demo:2 |
| L6160 | `demo_preferences_match_the_panel_theme_only_in_demo` | 8 | demo:4 |
| L6170 | `demo_toggles_seed_auto_hide_panel_only_when_asked` | 22 | demo:7 |
| L6194 | `demo_choice_opens_the_row_and_highlights_the_current_value` | 27 | demo:2 |
| L6223 | `panel_thumbnail_cache_is_bounded_even_with_a_long_batch` | 13 | batch:1 |
| L6240 | `panel_scale_feeds_the_thumbnail_requests` | 26 | panel:3 batch:2 |
| L6301 | `combine_batch_vertical_stacks_the_batch_into_one_capture` | 18 | batch:1 |
| L6321 | `combine_batch_horizontal_joins_the_batch_into_one_capture` | 13 | batch:1 |
| L6336 | `combine_batch_with_one_capture_leaves_the_batch_unchanged` | 15 | batch:1 |
| L6355 | `capture_refusals_follow_the_order_of_start_capture` | 17 | capture:5 |
| L6376 | `a_wedged_capture_is_released_by_the_next_trigger` | 29 | capture:1 panel:1 |
| L6408 | `a_capture_that_just_ended_is_not_recovered_yet` | 18 | capture:2 |
| L6430 | `a_live_capture_or_another_busy_operation_still_blocks` | 21 | capture:2 |
| L6456 | `default_printscreen_dispatches_the_replace_capture` | 29 | hotkey_diag:6 |

> Los grupos y su puntuación son orientativos: cuentan menciones de nombres del
grupo en el cuerpo de la prueba, sin nombres genéricos. Una prueba puede tocar
varios grupos; el reparto de §5.1 los cuenta en todos los que aparecen.

---

# Apéndice C · Aristas entre grupos

Llamadas resueltas entre ítems de grupos distintos (grafo de §1.4).

> El grafo se resolvió por nombre de función; unas pocas aristas son ruido de
nombres genéricos compartidos por varios `impl` (`default`, `new`, `finish`…),
por ejemplo `run -> window`. Las aristas que condicionan el reparto son las
destacadas en §1.4.

| Arista | Llamadas |
|---|---:|
| `printscreen -> settings` | 11 |
| `settings -> printscreen` | 9 |
| `hotkeys -> printscreen` | 5 |
| `settings -> history` | 5 |
| `settings -> hotkeys` | 5 |
| `printscreen -> hotkeys` | 5 |
| `capture -> panel` | 5 |
| `run -> window` | 5 |
| `history -> settings` | 4 |
| `session -> toast` | 4 |
| `run -> demo` | 4 |
| `run -> panel` | 4 |
| `demo -> batch` | 3 |
| `gallery -> batch` | 2 |
| `toast -> gallery` | 2 |
| `toast -> save` | 2 |
| `gallery -> clipboard` | 2 |
| `gallery -> save` | 2 |
| `session -> hud` | 2 |
| `session -> gallery` | 2 |
| `session -> capture` | 2 |
| `panel -> printscreen` | 2 |
| `printscreen -> panel` | 2 |
| `settings -> save` | 2 |
| `demo -> panel` | 2 |
| `run -> toast` | 2 |
| `run -> settings` | 2 |
| `run -> printscreen` | 2 |
| `settings -> panel` | 1 |
| `history -> hud` | 1 |
| `history -> gallery` | 1 |
| `history -> clipboard` | 1 |
| `hud -> session` | 1 |
| `toast -> clipboard` | 1 |
| `gallery -> hud` | 1 |
| `batch -> hud` | 1 |
| `batch -> gallery` | 1 |
| `capture -> hud` | 1 |
| `capture -> gallery` | 1 |
| `capture -> toast` | 1 |
| `capture -> clipboard` | 1 |
| `hotkeys -> capture` | 1 |
| `hotkeys -> session` | 1 |
| `hotkeys -> save` | 1 |
| `settings -> hud` | 1 |
| `spec -> save` | 1 |
| `spec -> panel` | 1 |
| `panel -> batch` | 1 |
| `hotkey_diag -> hotkeys` | 1 |
| `hotkey_diag -> capture` | 1 |
| `run -> hotkey_diag` | 1 |
| `run -> spec` | 1 |
| `run -> gallery` | 1 |
| `run -> session` | 1 |
| `run -> capture` | 1 |
| `run -> history` | 1 |
| `run -> hud` | 1 |
| `run -> hotkeys` | 1 |





