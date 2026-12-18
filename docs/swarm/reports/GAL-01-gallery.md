# GAL-01 — Galería cableada en `ui.rs` y ventanas opacas

Fecha: 2026-12-09. Worker único de `src/ui.rs` (más las expectativas obsoletas de
`src/platform.rs`). No se editaron `gallery.rs`, `batch.rs`, `toast.rs`,
`main.rs`, `settings*`, `panel*`, `view.rs`, `editor*`, `panel_click_diag.rs`,
`Cargo.toml`, docs/capturas, preferencias ni registro.

## API final usada de `gallery.rs`

- `WINDOW_SIZE = (610, 230)`, `WINDOW_MIN_SIZE = (600, 210)`.
- `pub enum Action { Open(u64), Copy(Vec<u64>), CopyPaths(Vec<u64>), Save(Vec<u64>),
  Pin(u64), Ocr(u64), Remove(Vec<u64>), Move(Vec<u64>, Direction), Close }`.
- `pub type OnAction = Arc<dyn Fn(Action, &mut Tx) + Send + Sync + 'static>`.
- `Gallery::new(|action, _tx| ...)` / `Gallery::with_items(|action, _tx| ..., items)`;
  la app se inicializa con `Gallery::new` vacía y `set_items` la sincroniza.
- `window_options()` (borderless, opaca, siempre encima, oculta, mínimo 600×210) y
  `windows_options()` (tool window, skip taskbar, no activate, exclude from capture,
  sin `undecorated_shadow`).
- `Item::with_metadata(id, path, created, dimensions)` alimenta la galería desde el lote.

## Cambios en `src/ui.rs`

- **Helpers extraídos sin duplicar lógica:**
  - `publish_paths(paths, last, expected_sequence)`: mismas guardas `busy`/vacío y
    mismos mensajes que `publish`; `publish` ahora solo resuelve `paths`/`last` y delega.
  - `suggested_name(capture)`: plantilla de autoguardado del usuario con reserva a
    `DEFAULT_TEMPLATE`; la usan panel y galería.
  - `save_paths(paths, suggested_name, tx)`: diálogo de archivo si `paths.len()==1` y
    de carpeta si son varias; marca `busy` antes del diálogo y lo limpia en cada salida.
- **Galería cableada:** `Gallery::new(move |action, _tx| main.update(...))` y
  `apply_gallery_action(action, tx)` con las 9 acciones. El `Tx` que usa el diálogo es
  el del panel (`AppHandle::update`), como exige el ciclo de Rune.
- **Ventana de galería:** `AppSpec` con `gallery::WINDOW_SIZE`;
  `configured_options(gallery::window_options().windows(gallery::windows_options()))`;
  `on_created` guarda el `WindowHandle` y aplica
  `platform::fit_client_size(&window, 610, 230)`. `show_gallery` mantiene el re-fit
  tras `place`.
- **Panel/HUD:** funciones nuevas `panel_window_options()`, `panel_windows_options()`,
  `hud_window_options()`, `hud_windows_options()`; `transparent: false`, sin
  `undecorated_shadow`, panel con `min_size: PANEL_MIN_SIZE (488×178)`, HUD 334×68.
  `spec()` usa `PANEL_MIN_SIZE` y `hud_spec()` `HUD_SIZE`; la creación real usa las
  mismas funciones. Se eliminó `panel_frame::apply` y su `eprintln` de `on_created`.
- Comentario obsoleto de `sync_panel_height` corregido (198/248 + 43 = 241/291).

## `src/platform.rs`

Cinco pruebas fijaban las medidas antiguas (660×230/273). Actualizadas a las nuevas
(628×198, 628×241 con banda, expandido 96 dpi 628×248, 175 % 1099×347/422/509).
No se tocó código de producción de `platform.rs`.

## Pruebas (cifras reales)

| Orden | Resultado |
|---|---|
| `cargo test --locked gallery` | **15 passed**, 0 failed, 687 filtradas |
| `cargo test --locked ui` | **55 passed**, 0 failed, 647 filtradas |
| `cargo test --locked platform` | **7 passed**, 0 failed |
| `cargo check --locked` | `Finished`, exit 0 |
| `cargo test --locked` | **699 passed**, 0 failed, 3 ignorados |

Pruebas nuevas en `ui.rs`:
- `no_own_window_is_transparent`: panel, HUD y galería con `!transparent`,
  `format!("{:?}")` sin `undecorated_shadow: Some(true)` y mínimos correctos; el
  pin queda fuera como única excepción documentada.
- `own_windows_measure_the_expected_client_at_175_percent`: panel 628×241/291 pt →
  1099×422/509 px; HUD 334×68 → 585×119; galería 610×230 → 1068×403.

## Pendiente / riesgos

- **Integración del aviso (`toast.rs`) en `ui.rs`**: sigue pendiente de AVI-01
  (estado, `App`, ventana, `on_created`, acciones y ciclo de vida). No se tocó aquí.
- No se regeneraron capturas ni se probó en DPI nativo; la evidencia es headless y
  aritmética de `client_pixels`. Los warnings de `dead_code` son preexistentes.
- Los fallos de otros módulos vistos a mitad de la tarea quedaron resueltos en
  `platform.rs`; no hubo fallos de `panel_click_diag.rs` en la suite final.
