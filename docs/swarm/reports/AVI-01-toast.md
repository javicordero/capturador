# AVI-01 — Aviso flotante tras captura (`src/toast.rs`)

Fecha: 2026-12-09. Validar/compilar `src/toast.rs`, cablear `CAPTURADOR_SHOT=toast` y documentar la integración en `ui.rs`. No se editó `ui.rs`, `gallery.rs`, `batch.rs`, `settings*`, `Cargo.toml` ni `docs/capturas/**`; sin tocar registro, preferencias ni datos del usuario.

## Estado

- `src/toast.rs` (1483 líneas) compila; **23 pruebas pasan** en debug y con `--features ocr`. `cargo check/build --locked` → `Finished` (solo `dead_code` de la API que `ui.rs` aún no usa).
- `src/main.rs`: `mod toast;` en orden alfabético (entre `startup` y `tray_runtime`, con `#[allow(unsafe_code)]` porque el módulo consulta el cursor con Win32), rama `"toast" => rune::run(toast::spec()),` y mensaje de escenas con `toast`. Nada más.

## API pública

- Ciclo: `ToastStack::new(Arc<dyn Fn(Action) + Send + Sync>)`, `Default`, `setup(Waker)`, `poll(&mut ToastStack, seconds, &mut Tx) -> bool`, `spec() -> AppSpec<ToastStack>`.
- Pila: `push(id, path, created, dimensions, session) -> u64`, `dismiss(id)`, `dismiss_and_emit(id)`, `act(Action)`, `set_session(bool)`, `set_notice`, `clear_notice`, `set_available`, `is_available`, `restart_timer`, `tick(delta_ms, pointer_inside) -> bool`.
- Consulta: `count`, `is_empty`, `ids`, `path(id)`, `contains`, `notice_of`, `in_session`, `opacity(id)`, `is_fading`, `next_deadline`, `now_ms`, `desired_height_pt(n)`, `window_height_pt`, `visible_height_pt`, `card_rect(index)`, `card_positions(n)`.
- Tema/miniaturas: `set_theme`, `theme()`, `set_color_scheme(ColorScheme)`, `is_dark(system_dark)`, `connect_waker`, `set_scale(f32)`, `scale()`, `thumbnail(id) -> Option<Image>`, `cached_thumbs()`.
- Ventana: `set_window(WindowHandle)`, `window_handle()`, `apply_height(&WindowHandle, n)`, `place(&WindowHandle)`, `show()`, `hide_window()`, `is_window_visible()`, `sync_window()`, `pointer_inside()`; libres `window_options()`, `windows_options()`.
- `Action { Copy(u64), Save(u64), Ocr(u64), Dismiss(u64) }` con `id()`; el callback lo pone `ui.rs`; el módulo no abre diálogos ni toca el portapapeles.
- **No hay `clear()`**: vaciar es `for id in st.ids() { st.dismiss(id); } st.sync_window();`.

## Constantes y ventana

`TOAST_WIDTH_PT 380`, `TOP_OFFSET_PT 112`, `RIGHT_MARGIN_PT 16`, `CARD_HEIGHT_PT 96`, `CARD_GAP_PT 8`, `STACK_PAD_PT 8`, `MAX_VISIBLE 4`, `AUTO_DISMISS_MS 5500`, `FADE_MS 220`, `THUMB_EDGE_PT 64`, `MAX_CACHED_THUMBS 8`, `WINDOW_KEY "toast"`.

- `window_options()`: borderless, transparente, always_on_top, fija, `visible: false`, `min_size (380, 112)`.
- `windows_options()`: `no_activate`, `tool_window`, `skip_taskbar`, `exclude_from_capture`, `undecorated_shadow`.
- `apply_height` usa `platform::fit_client_size` (SIZE-01); `place` usa `OverlayPlacement::Edge{Top, 112, End, 16}`.

## Temporizador (puro)

- `tick` avanza un reloj simulado: captura suelta 5500 ms y fundido 220 ms (retirada a 5720); con puntero encima no avanza; cualquier acción reinicia el plazo; con ≥2 tarjetas no hay autodesvanecido; en sesión no hay deadline y `set_session(true)` fija las visibles.
- `poll` traduce el reloj de Rune a ms, consulta el puntero (Win32, solo lectura) y despierta a 120 ms con hover, 16 ms en fundido o al vencer.

## Pruebas ejecutadas

| Orden | Resultado |
|---|---|
| `cargo test --locked toast` | **23 passed**, 0 failed, 664 filtradas |
| `cargo test --locked --features ocr toast` | **23 passed**, 0 failed, 702 filtradas |
| `cargo test --locked` (completa) | 687: **669 passed**, 15 failed, 3 ignorados |
| `cargo check --locked` / `build --locked` | `Finished`, sin errores |

Los 15 fallos son de otro worker: `batch.rs` (2), `gallery.rs` (2), `settings.rs` (8), `settings_view.rs` (3); ninguno de `toast`.

## Evidencia headless

```
CAPTURADOR_SHOT=toast; capturador.exe --snap <png> --scene tres|claro-tres --size 380x320 --scale 2 --settle
```

| Archivo | Tamaño | Bytes | SHA-256 (16) |
|---|---|---|---|
| `toast-tres.png` | 760×640 (380×320 pt @2) | 45 787 | `AE0026BD5AE43E70` |
| `toast-claro-tres.png` | 760×640 | 47 416 | `603C0945F79F2383` |

Revisadas: 3 tarjetas completas (96 pt, huecos/padding 8 pt), título, meta `muestra-N.png · ahora`, miniatura 64 pt, botones copiar/guardar/cerrar (sin OCR sin feature), oscuro y claro, sin recorte ni scroll. Fondo negro = ventana transparente sin escritorio en headless. PNG, `LOCALAPPDATA` de demo, script de reintentos y fixtures `%TEMP%\capturador-capturas\aviso` borrados.

## Desviaciones y correcciones

1. `windows-sys 0.61.2` expone `GetCursorPos` en `UI::WindowsAndMessaging`, no en `Input::KeyboardAndMouse`: import corregido.
2. `rune::runtime::elements` es privado; `ElementInfo` se re-exporta como `rune::ElementInfo`: corregido en las pruebas.
3. `El::disabled(true)` **no** marca `ElementInfo.inert`; la prueba exige no enfocable, rol `button`, `help` presente y cero eventos.
4. `help_regions()` solo lista tooltips visibles tras el hover; en headless está vacío: la prueba lee `ElementInfo.help`.
5. `sample_png` trunca el archivo compartido y las pruebas en paralelo decodificaban un PNG a medias: el helper usa directorio por proceso y escribe cada índice una vez; la escena usa `fixture_directory()/aviso`.
6. El hueco de 8 pt es deliberado; la prueba espera `CARD_GAP_PT` ± 1 px.
7. `Tx::hide_window` no existe: se oculta con `WindowHandle::hide()`.
8. `WINDOW_KEY`, `TOP_OFFSET_PT`, `RIGHT_MARGIN_PT` y las `*_options` figuran como `dead_code` hasta que `ui.rs` las use.

## Integración pendiente en `ui.rs`

1. `State` (ui.rs:53): `toast: Option<AppHandle<crate::toast::ToastStack>>` y `toast_native: Option<WindowHandle>` (tipos ya importados, ui.rs:20-22).
2. En `run()` (ui.rs:2721), tras la galería: `let toast = App::new(toast::spec()).windowless().configured_options(toast::window_options().windows(toast::windows_options())).on_window_geometry(|s, g, _| s.set_scale(g.scale_factor as f32));`, guardar `toast.handle()` y `.init(move || ToastStack::new(Arc::new(move |action| main.update(move |s, tx| s.apply_toast_action(action, tx)))))`; pasarlo en `State { toast: Some(...) }` (ui.rs:2887).
3. En `windows` (ui.rs:2910): `WindowSpec::from_app("toast", toast).on_created(move |window| toast_created.update(move |s, _| { if let Some(t) = &s.toast { let w = window.clone(); t.update(move |st, _| { st.set_window(w); if !st.is_empty() { st.show(); } }); } s.toast_native = Some(window); })).boxed()`.
4. Tras captura (ui.rs:1796-1819): copiar `(item.id, item.path.clone(), item.created, item.dimensions)` antes de `s.batch.complete(item, append)`; luego `if let Some(t) = &s.toast { let session = s.batch.in_session(); t.update(move |st, _| { st.push(id, path, created, dims, session); st.show(); }); }`. **Quitar `s.show_gallery();` (ui.rs:1818)**.
5. Tema: en `sync_hud` (ui.rs:1094), junto a la galería: `if let Some(t) = &self.toast { t.update(move |st, _| st.set_color_scheme(scheme)); }`.
6. Limpieza: `clear()` (ui.rs:1233) y `toggle_session()` (ui.rs:1191) vacían la pila (y en sesión `st.set_session(true)`); `finish()` (ui.rs:1221) llama `st.set_session(false)`.
7. Demo: leer `CAPTURADOR_DEMO_TOAST=1|3` junto a `CAPTURADOR_DEMO` (ui.rs:2726) y en `apply_demo` (ui.rs:2903) sembrar N tarjetas con `screenshots::sample_png(&screenshots::fixture_directory(), n)`, `push(n, path, SystemTime::now(), (640, 400), false)` y `show()`.
8. No añadir el aviso a `CaptureVisibility::hide_windows` (ui.rs:1736): ya está excluido de capturas.
9. `apply_toast_action(&mut self, action: toast::Action, tx: &mut Tx)`: `Copy(id)` reutiliza `State::publish` (ui.rs:1851) o `clipboard::publish(owner, &[path], &path, sequence)` (clipboard.rs:293) para una tarjeta; `Save(id)` espeja `State::save` (ui.rs:1929) con `vec![path]`; `Ocr(id)` espeja `ocr_last`/`ocr_selected` (ui.rs:922/981); `Dismiss` solo actualiza `message`. `Action::Ocr` existe siempre; el botón solo con `--features ocr`.

## Pendiente y riesgos

- La suite completa sigue roja por `batch.rs`/`gallery.rs`/`settings*.rs` (otro worker, en curso); `toast` no aporta fallos.
- Sin los pasos 1-8 la ventana no se crea y la captura no muestra el aviso. No se probó la ventana nativa real (sin `CAPTURADOR_SHOT`) ni el hover.
