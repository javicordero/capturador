# UI-integration — Cableado de módulos en `src/ui.rs` y `src/view.rs`

**Territorio respetado:** solo se editaron `src/ui.rs` y `src/view.rs`. No se tocaron
`main.rs`, `Cargo.toml`, `capture_modes.rs` ni módulos de otros workers.

## Qué se cableó

### `src/ui.rs`

| Archivo/módulo | Función o punto de integración |
|---|---|
| `preferences` | `State::preferences: Preferences`; carga al arrancar en `run()` (`preferences::load(preferences::default_path())`, defectos si falla). `State::is_dark(system_dark)` resuelve `Theme::{Dark,Light,System}`. |
| `settings` | Ventana Rune propia (`WindowSpec::from_app("settings", …)`) oculta al inicio y reabrible con `AppHandle::open`; `App::keep_running` para que cerrar oculte. Botón «Ajustes» → `State::open_settings()`. `settings_callback(...)` aplica `SettingsAction` a una copia compartida (`Arc<Mutex<Preferences>>`), guarda en un hilo `capturador-preferences` con `preferences::save` y confirma con `Settings::sync` o revierte con `Settings::reject`. `SettingsAction::Close` oculta la ventana. `apply_settings_action(...)` mapea tema, idioma, inicio de sesión, atajos y restablecer. |
| `tray_runtime` | `TrayHost::start(...)` en `run()` con `OpenPanel → AppHandle::open` y `Quit → AppHandle::quit`; se conserva vivo en `State.tray`. El panel pasa a `App::keep_running()` y se eliminó `on_close(tx.quit())`, de modo que cerrar oculta y «Salir» (menú de bandeja o botón del panel) termina el proceso. Si la bandeja falla, se registra en stderr y el panel sigue visible. |
| `pin_runtime` | `PinHost::new(main, events)` guardado en `State.pins`; `State::pin_last()` fija la última captura. Los eventos `Opened/Failed/Closed` se reenvían a `State.message` con `AppHandle::update`. |
| `editor` + `editor_runtime` | Ventana Rune del editor (`WindowSpec::from_app("editor", …)`) oculta al inicio, `keep_running`, decorada y excluida de captura. `State.editor` guarda su `AppHandle`. `State::open_editor_for_last()` lee el PNG en un hilo y lo carga con `Editor::apply_loaded_png`, luego abre la ventana. |
| `combine` + `edit_engine::MemoryLimits` | `State::combine_batch(layout)`: en un hilo, `combine_from_paths(&paths, layout, &MemoryLimits::default())`, codifica el `RgbaImage` a PNG en memoria (`encode_png`) y lo carga en el editor, que se abre. |
| `history_runtime` | `State.history: Arc<Mutex<Option<HistoryService>>>`; `State::save_batch_to_history()` abre el servicio en `%LOCALAPPDATA%\\Capturador\\History` (una sola instancia por raíz) e importa el lote con `import_png`, informando en `State.message`. |
| `ocr` + `ocr_worker` (feature `ocr`) | `State::ocr_last()` (gateado con `#[cfg(feature = "ocr")]`): lee y decodifica el PNG de la última captura en un hilo, y entrega la imagen a `ocr_worker::run_ocr`, cuyo callback actualiza `State.ocr_text`/`State.message` con `ocr_worker::ui_message`. Sin la feature no se compila ningún uso. |
| `i18n` | `view()` usa `i18n::tr(lang, …)` para título y acciones principales, `i18n::capture_count` para el contador y `lang = s.preferences.language`. |
| `naming` | El diálogo de guardado propone el nombre de archivo con `naming::filename(naming::DEFAULT_TEMPLATE, CaptureName { … })` a partir de la última captura. |
| `gallery` | Se mantiene el cableado existente (ventana, acciones `CopyPaths`/`Move`). La galería no expone acciones de pin/edición, así que esas acciones viven en el panel. |

### `src/view.rs`

- Tema del panel según `State::is_dark(cx.system_dark())` (oscuro por defecto, claro/sistema desde Ajustes).
- Etiquetas traducidas con `i18n` en título, contador y acciones principales.
- Nuevas filas de acciones con claves estables para pruebas headless:
  `open-settings` (Ajustes), `edit-last` (Editar última), `pin-last` (Fijar última),
  `combine-vertical`, `combine-horizontal`, `save-history`, `quit` (Salir) y, con la feature,
  OCR de la última.
- Bloque `ocr-text` cuando hay texto reconocido.

## Módulos que faltaban registrar en `main.rs`

Al empezar el trabajo `ocr_worker` era el único módulo referenciado por los informes que no
aparecía en `main.rs`. El hub lo registró mientras se trabajaba; al terminar la comprobación
final, todos los módulos usados por la UI están declarados. `capture_modes` no es un módulo de
primer nivel: cuelga de `capture` (`#[path = "capture_modes.rs"] pub mod capture_modes;`), por eso
no debe aparecer en `main.rs`. No edité `main.rs`.

## Verificación

Comandos ejecutados en el repo con `C:\\Users\\Usuario\\.cargo\\bin\\cargo.exe`:

```text
cargo check                         → OK
cargo check --features ocr          → OK
cargo test                          → ok. 261 passed; 0 failed
cargo test --features ocr           → ok. 286 passed; 0 failed
```

Las 2 pruebas nuevas de `ui.rs` cubren la resolución de tema y el mapeo de `SettingsAction`;
la prueba headless de `view.rs` ahora comprueba también que el panel contiene los controles
`open-settings` y `quit` en ambos temas.

## Riesgos y pendientes

- **No se abrió ninguna ventana real.** No se probó visualmente la ventana de Ajustes, la del
  editor, las capturas fijadas ni la bandeja; solo se validó compilación y pruebas headless.
  `exclude_from_capture`, DPI, foco y multimonitor requieren prueba manual.
- **Re-registro de atajos al cambiarlos en Ajustes:** el panel registra los atajos una vez y no
  guarda los `ShortcutId`; cambiar atajos en Ajustes se persiste pero no se re-registra hasta
  reiniciar. Pendiente de una API de baja/re-registro en `ui.rs`.
- **`autosave`** no tiene acción de UI cableada (solo `naming` se usa en el diálogo de guardado).
- **Historial:** el servicio vive en `State` y retiene la raíz hasta el cierre del proceso; no hay
  vista de historial, ni vista previa/limpieza desde la UI (solo importación del lote).
- **OCR:** usa `ocr_worker` si está disponible; la feature debe estar activa. El idioma sigue a
  `Preferences.language`. No hay cancelación ni límite de cola (heredado del worker).
- **Bandeja:** si `TrayHost::start` falla, cerrar el panel lo oculta sin bandeja; el botón «Salir»
  del panel sigue permitiendo terminar el proceso.
- **Tema del indicador de sesión:** el HUD sigue usando `cx.system_dark()`; solo el panel y
  Ajustes respetan la preferencia de tema.
