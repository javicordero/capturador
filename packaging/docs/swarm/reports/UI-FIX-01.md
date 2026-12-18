# UI-FIX-01 — Arreglos de `ui.rs` (REV-01, REV-09, HIST-RETENTION-01)

Fecha: 2026-12-09. Único escritor de `src/ui.rs` durante el plan de arreglos.
No se tocaron otros archivos de código, registro real, preferencias reales ni
datos del usuario. Sin release ni instalador.

## Cambios (archivo:línea)

### 1. Ajustes excluido de las capturas (REV-01) · `src/ui.rs:110-113, 3557`

- Nuevo `settings_windows_options(demo_open_settings)`: aplica
  `exclude_from_capture(CAPTURADOR_DEMO ausente)` con el mismo patrón
  demo-condicional que el panel, y conserva `no_activate` solo en la demo.
- La ventana `settings` usa ese helper (`src/ui.rs:3557`), así que
  `WDA_EXCLUDEFROMCAPTURE` se aplica de verdad.
- Prueba: `settings_window_is_excluded_from_capture` (`src/ui.rs:3748`)
  compara `WindowsWindowOptions` completas para demo y uso normal (con y sin
  `CAPTURADOR_DEMO` en el entorno).

### 2. Panel dentro del área de trabajo (REV-09 H2) · `src/ui.rs:44-45, 1874-1920, 2182-2192, 1925-1932`

- `bottom_right_position` (`src/ui.rs:3601`) calcula el top-left físico
  anclado abajo-derecha del `Display::work_area` real, con `margin`/`inset`
  de 28 pt escalados; es pura.
- `anchor_panel` (`src/ui.rs:1907`) lee el área de trabajo del monitor de la
  ventana (`WindowHandle::display`), el alto final (`panel_window_height`) y
  la escala real, y mueve con `set_position` (pixeles físicos de escritorio).
  Solo mueve: el tamaño lo sigue fijando `sync_panel_height`.
- Se llama tras cada cambio de alto: `place_panel` (`src/ui.rs:1893`),
  `toggle_panel_secondary` (`src/ui.rs:2192`) y `refresh_printscreen`
  (`src/ui.rs:1931`). Ya no depende del viewport cacheado por Rune.
- Pruebas: `the_panel_grows_upwards_inside_the_work_area` (`src/ui.rs:3770`:
  compacto, fila secundaria y fila+banda a 175 % quedan dentro de 1920×1032 y
  el borde inferior no se mueve) y
  `bottom_right_position_keeps_negative_desktop_origins` (`src/ui.rs:3812`).

### 3. `capturing` atascado (REV-01) · `src/ui.rs:2256-2270, 2283, 2394`

- `end_capture_without_worker` centraliza la salida sin hilo: limpia
  `busy`, conserva/actualiza el mensaje y aplica `CaptureFinished`.
- Se usa en las tres rutas: sin handle/panel (`src/ui.rs:2270`), fallo de
  `hide_windows` (`src/ui.rs:2283`) y fallo de spawn del hilo
  (`src/ui.rs:2394`, tras `visibility.restore()`).
- Pruebas: `a_capture_that_cannot_start_finishes_cleanly` (`src/ui.rs:3823`)
  y `ending_a_capture_without_a_worker_clears_busy_and_capturing`
  (`src/ui.rs:3836`).

### 4. Retención real del historial (HIST-RETENTION-01) · `src/ui.rs:2673-2684, 1056-1160`

- `preview_history` (`src/ui.rs:2673`): sin selección explícita llama a
  `HistoryService::preview_retention(prefs.history_retention)`; con selección
  sigue usando `preview_delete(&ids)`. Nunca borra: solo planifica.
- `preview_history_delete` ya no exige selección ni borra ids a ciegas: usa el
  helper y muestra `candidate_ids`, `bytes_to_free` y
  `plan().protected` (protegidas por lease/motivo).
- `confirm_history_cleanup` informa también `report.skipped` además de
  `deleted_ids`/`bytes_freed` (`src/ui.rs:1152`).
- Prueba: `history_preview_without_selection_plans_retention_instead_of_deleting`
  (`src/ui.rs:3852`) con un `HistoryService` real sobre un directorio temporal:
  la ruta sin selección devuelve el candidato del plan de retención, la ruta con
  selección devuelve ese id y el historial conserva sus dos copias.

## Pruebas ejecutadas

- `cargo test --locked ui::tests`: **46 passed, 0 failed**.
- `cargo test --locked`: **776 passed, 1 failed, 3 ignored**. El único fallo es
  `settings_view::tests::printscreen_section_is_one_row_with_the_four_short_states_and_one_button`
  (`src/settings_view.rs:5539`, «nota única»), archivo que no edito: ajeno a
  este encargo (probable cambio concurrente de otro worker). Ningún test de
  `ui.rs` falla.

## Ritmo y aislamiento

- Una sola compilación a la vez; no se mató ningún proceso.
- Las pruebas de historial usan `%TEMP%\opencode` y borran sus directorios.
- Sin registro real ni preferencias reales.

## Pendiente de la cola / bloqueos

1. **Leases Pin/Batch del contrato HIST-RETENTION-01 no cableados.** `PinHost`
   solo expone `PinId`/`open_ids()`, sin la ruta o id de historial de origen, y
   las capturas del lote viven en el almacén temporal del lote, no en
   `HistoryService::png_path(id)`; el mapeo «si solo hay rutas» no se puede
   hacer en `ui.rs` sin un contrato de `pin_runtime`/`batch` (fuera de mi
   propiedad). Mientras tanto la retención puede ofrecer copias fijadas o del
   lote activo; hay que resolverlo antes de dar la retención por segura.
2. **`view.rs` (otro worker)**: el botón «Vista previa de borrado» sigue
   deshabilitado sin selección (`src/view.rs:497-505`), así que la ruta de
   retención desde el panel no es alcanzable hasta que ese botón se habilite
   (la acción de Ajustes con ids vacíos sí llega).
3. **Cuarta ruta de `CaptureFinished`**: la rama `Err(_)` (panic recuperado del
   hilo) también sale sin `CaptureFinished` (`src/ui.rs:2376`). No estaba en
   las tres del encargo; conviene aplicarla en un follow-up.
4. Validación en vivo pendiente: posición del panel en multi-monitor/DPI mixto
   y afinidad `GetWindowDisplayAffinity` de Ajustes (solo hay evidencia de
   código y pruebas puras).
5. El fallo externo de `settings_view` debe verificarse en la consolidación.

## Segunda ronda (2026-12-09, HK-ATOMIC-01 y OCR-CANCEL-01)

### 5. HK-ATOMIC-01 en ui.rs · `src/ui.rs:227-287, 502-535, 1432-1445, 2861-2925`

- `hotkey_route` (`:248`) valida con `validate_global`: Ctrl+S queda
  reservado. `validate_global_hotkey` (`:267`) deja pasar el único caso
  legítimo sin modificador, Impr Pant, que retiene el host de hilo (RC-02) y
  `parse` rechazaría por exigir Ctrl/Alt. `retry_shortcuts` (`:1432`) y el
  bucle de `reregister_hotkeys` (`:2861`) usan el mismo helper: ningún campo
  puede quedarse Ctrl+S, no solo el de guardado.
- `reregister_hotkeys` usa `plan_reregistration`/`apply_reregistration`:
  foto conservadora de ranuras registradas con los valores confirmados,
  liberación de todo lo que cambia antes del primer registro (permutaciones) y
  reversión total si falla. `release` bloquea por operación (es idempotente)
  para no sostener el mutex durante el plan.
- `shortcut_reports` (`:502`) envuelve `ShortcutHealth` con
  `DeliveryState` (Impr Pant `printscreen_delivery(needs_fix)`, resto
  `Unverified`); `shortcut_status` (`:517`) usa `registration_headline` +
  `ShortcutReport::summary` por fallo: nunca un «4/4 atajos» que mezcle
  registro con entrega.
- Alias: `parse_hotkey` (`:227`) usa `hotkeys::translate_chord`, la tabla
  única, en lugar de la propia de ui.rs.
- Pruebas: `ctrl_s_is_reserved_for_the_window_in_every_field`,
  `shortcut_status_separates_registration_from_delivery` y las de atajos
  existentes actualizadas a la cabecera nueva.

### 6. Retención con guarda conservadora · `src/ui.rs:2795-2806, 1134-1178`

- `cleanup_guard(pins_open, batch_count)` (`:2795`) decide cuándo no se puede
  demostrar que un candidato esté libre. `confirm_history_cleanup` (`:1134`)
  no ejecuta (y conserva la vista previa pendiente) si hay ventanas fijadas
  abiertas o capturas en el lote, e informa del motivo, de los ids previstos
  (hasta 8) y de los bytes. Así nunca borra una captura fijada o del lote.
- Prueba: `cleanup_is_guarded_while_pins_or_the_batch_are_alive`.
- API que falta para completarlo: `pin_runtime::PinHost::sources()`
  (`Vec<PathBuf>` de origen por ventana fijada abierta, o sus ids de
  historial) y en `history_runtime` una búsqueda por ruta/checksum
  (`HistoryService::id_for_png_path(&Path) -> Option<u64>`), más
  `Batch::history_ids()` o el mapeo lote→historial por checksum. Con eso se
  adquirirían `UsageKind::Pin`/`UsageKind::Batch` durante la vista previa y
  la guarda podría levantarse con seguridad.

### 7. Cuarta ruta de CaptureFinished · `src/ui.rs:2479-2492`

- La recuperación de panic del hilo de captura aplica ahora
  `CaptureFinished` (antes dejaba `capturing` atascado).

### 8. OCR cancelable · `src/ui.rs:1252-1272, 1274-1352, on_key`

- `cancel_ocr` (`:1252`) toma y cancela el `OcrJobHandle`, cambia la
  generación y, si la imagen aún se estaba cargando, libera `busy`. `run_ocr`
  (`:1274`) guarda el handle de `run_ocr_cancellable`; el callback `done`
  (único, también en cancelación o timeout) limpia `ocr_job` y `busy`. Una
  carga o un resultado de generación vieja no toca el estado nuevo. Escape
  cancela primero y solo oculta si no había OCR; una nueva captura o
  reconocimiento también cancela lo anterior.
- Pruebas con `--features ocr`:
  `cancelling_ocr_clears_a_loading_run_and_ignores_its_late_result`; sin la
  función, `cancelling_ocr_without_the_feature_is_a_no_op`.
- Límite: la cancelación real de `RecognizeAsync` en vivo sigue sin
  ejercitarse (lo declara OCR-CANCEL-01); la prueba cubre la ruta de
  carga/generación.

### 9. view.rs es legacy

- La ruta visible del panel es `panel_view::view` (`src/ui.rs:3235`); de
  `view.rs` solo se usa `view::hud`. El botón «Vista previa de borrado» de
  `src/view.rs:498` no está cableado, así que no se tocó. La retención llega
  por Ajustes (`PreviewHistoryDelete` con ids vacíos).
- Consecuencia de la cabecera nueva: `view::tests::shortcut_row_shows_field_state_and_reason_when_one_fails`
  (`src/view.rs:827`) espera «No se pudo registrar 1 de 4» y ahora falla, y
  `settings_view::hotkey_status_text` ya no reconoce el formato (en EN
  mostraría el texto crudo en español). Ambos son archivos de otros workers.

### Verificación de la segunda ronda

- `cargo test --locked ui::tests`: **50 passed, 0 failed**.
- `cargo test --locked --features ocr ui::tests`: **50 passed, 0 failed**.
- `cargo test --locked`: **786 passed, 1 failed** (el test legacy de
  `view.rs` citado arriba, consecuencia esperada de la cabecera nueva),
  3 ignored.

## Tercera ronda (2026-12-09, PANEL-I18N-01 y textos ES/EN)

### 10. Teclado del panel sin clic previo · `src/ui.rs:1882-1972, 1974-1995, 3451-3461, 3684`

- `apply_panel` (`:1974`) calcula la intención antes de consumir el evento:
  `ShowRequested`/`RevealAfterHide` con `Reason::is_explicit_user()`, y
  `TrayClicked`/`Toggled`; `run_panel_effect` (`:1882`) recibe `keyboard`.
- En `Effect::Show`, tras el show, se aplica
  `ActivationEvent::KeyboardRequested`; solo si la ventana ya es visible se
  ejecuta el efecto (`ArmKeyboard`). Si aún no lo es, `on_visibility(true)`
  reintenta con `ActivationEvent::Visible` (`panel_visibility` `:3451`, cableado
  en `:3684`), y un hide aplica `Hidden` (restaura `WS_EX_NOACTIVATE`).
- Prueba: `a_user_show_requests_the_keyboard_and_visible_arms_it` (`:4030`).

### 11. Textos de ui.rs en ES/EN · `src/i18n.rs:339+`, `src/ui.rs`

- **Inventario traducido** (59 claves `message.*`, ES/EN con los mismos
  marcadores, sin duplicar las 12 del panel): mensajes de estado del panel
  (sesión, lote, portapapeles, rutas, OCR, modos de captura, fallos de
  captura/selector/autoguardado), avisos del historial (lectura, recuperación,
  vista previa, guarda conservadora, limpieza y su resumen) y del autoguardado.
  Se consumen con `i18n::tr`/`i18n::trf` en el idioma de
  `preferences.language`; los textos ES son los originales, así que la UI en
  español no cambia.
- **Inventario pendiente** (visible, aún en español; no caben en esta ronda):
  títulos de diálogo y filtro de `save_paths` («Guardar captura PNG»,
  «Elegir destino del lote», «Imagen PNG»), mensajes de la banda de Impr Pant y
  de reversión (varios nacen en `printscreen.rs`), prefijo «Historial: …» y
  errores internos de worker («El historial está bloqueado.»), mensajes de
  combinación/editor, avisos del callback de Ajustes («Inicio con Windows…»,
  «No se pudo aplicar…»), semillas de demo y títulos de ventana. Los
  diagnósticos `eprintln!` no se traducen.

### Verificación de la tercera ronda

- `cargo test --locked i18n`: **13 passed, 0 failed**.
- `cargo test --locked ui::tests`: **51 passed, 0 failed**.
- `cargo test --locked`: **789 passed, 0 failed, 3 ignored**.

## Corrección de regresión (2026-12-09, OCR)

- `run_ocr`: el callback `done` usaba `self.preferences.language`
  (`src/ui.rs:1348,1351`), lo que exigía `'static` en `done_panel.update`
  (E0521) y movía `self` al hilo de carga (E0382). Ahora usa
  `s.preferences.language` dentro del closure; `self.message` de la salida sin
  hilo queda fuera del `spawn`. Sin cambios en `ocr.rs`/`ocr_worker.rs`.
- Verificación: `cargo check --locked --tests --features ocr` **0 errores**;
  `cargo test --locked --features ocr` **841 passed, 0 failed, 4 ignored**;
  `cargo test --locked` **789 passed, 0 failed, 3 ignored**.

## Cuarta ronda (2026-12-09, PS-LIVE-01 y decisión del usuario sobre Ajustes)

### 12. Ajustes vuelve a salir en la captura · `src/ui.rs:110-119, 4082`

- Decisión explícita del usuario; revierte el punto 1 de la primera ronda.
  `settings_windows_options` ya no pide `exclude_from_capture`: **solo**
  Ajustes es capturable. Panel, HUD, galería, aviso, editor y pin conservan su
  exclusión.
- Ajustes tampoco se oculta al capturar: `start_capture` solo esconde panel,
  HUD y galería, así que no hubo que parametrizar nada.
- La prueba `settings_window_is_excluded_from_capture` se invirtió a
  `settings_is_capturable_while_the_other_own_windows_stay_excluded`: falla si
  Ajustes vuelve a quedar excluida (opciones Win32 exactas) o si aparece en la
  llamada de `hide_windows` (comprobación estructural del texto de
  producción).
- Verificación: `cargo check --locked --tests` 0 errores;
  `cargo test --locked` **793 passed, 0 failed, 3 ignored**;
  `cargo build --locked` OK.

## Quinta ronda (2026-12-09, alternativa Ctrl+Alt+X publicada)

- `src/settings.rs:435-438`: `RuntimeStatus.alternate_capture: bool` (false por
  defecto, `Default`), documentado como «registrado de verdad».
- `src/ui.rs:726`: el estado que consume Ajustes lo rellena con
  `self.alternate_capture().is_some()` (true solo si el registro existe).
- `src/settings_view.rs:1825-1891`: `printscreen_advice` usa
  `status.alternate_capture` en vez de inferirlo del atajo de captura;
  `alternate_capture_available` recibe el estado publicado y devuelve
  Ctrl+Alt+X solo con `true`. La línea «Usar Ctrl+Alt+X.» aparece en nota y
  tooltip únicamente entonces.
- Pruebas: `printscreen_advice_follows_the_state_and_never_promises_an_unregistered_alternate`
  (true aparece, false no, aunque el atajo de captura sea Ctrl+Alt+X),
  `the_alternate_capture_line_is_bilingual` («Usar…»/«Use…») y
  `printscreen_note_is_exactly_one_line_with_a_documented_priority`
  actualizada al estado publicado.
- Verificación: `cargo check --locked --tests` 0 errores;
  `cargo test --locked` **796 passed, 0 failed, 3 ignored**;
  `cargo build --locked` OK (`target\debug\capturador.exe`).

## Sexta ronda (2026-12-09, retiradas y aviso mínimo)

- **Editor retirado de ui.rs**: imports (`editor`, `editor_runtime`,
  `combine`, `MemoryLimits`), campo `editor`, `open_editor_for_last`,
  `open_editor_path`, `combine_batch`, propagación de tema, ventana
  `editor`, menú de bandeja, estado inicial y pruebas. Acciones desaparecidas
  (solo existían por el editor): abrir la última captura en el editor y
  combinar capturas en vertical/horizontal/cuadrícula. `PanelSecondary::Combine`
  se conserva porque `panel_view.rs` (ajeno) aún lo usa.
- **OCR retirado**: `ocr_text`, `ocr_job`, `ocr_loading`, `ocr_generation`,
  `ocr_last`, `ocr_capture`, `cancel_ocr`, `run_ocr`, `ocr_selected`,
  `copy_ocr_text`, acciones de aviso/galería y sus textos. Los comodines de los
  matches cubren variantes ajenas aún existentes (`Action::Ocr`). Prueba
  estructural `ocr_does_not_reappear_in_ui`.
- **Autoguardado retirado**: import, `autosave`/`autosave_notice`,
  `has_autosave`, `autosave_status`, `autosave_notice`, `activate_autosave`,
  `rebuild_autosave`, `open_autosave_picker`, `clear_autosave_destination`,
  `disable_autosave`, campos de `RuntimeStatus` que lo publicaban, validación
  en el callback, guardado automático tras capturar y pruebas. El nombre del
  diálogo de guardado usa la plantilla estándar. Prueba estructural
  `autosave_does_not_reappear_in_ui`.
- **Aviso mínimo al capturar** (`src/ui.rs`, `start_capture`): si el panel está
  visible se oculta con `HideRequested(AutoHide)` antes de `CaptureStarted`, de
  modo que `CaptureFinished` no lo reabre; solo queda el aviso apilado. Pruebas
  `a_capture_hides_the_panel_instead_of_bringing_it_back` y
  `the_stacked_notice_fits_on_screen_for_one_three_or_many` (1/3/N: orden,
  sin solape, dentro de pantalla y del alto calculado).
- **Impr Pant**: ver `PS-LIVE-01.md` (escritura con previo exacto, confirmación,
  reversión y comprobación de entrega con timeout).
- Verificación real: `cargo check --locked --tests` sin errores ni avisos en
  `ui.rs`; `cargo test --locked ui::tests` **54 passed, 0 failed** y suite
  completa **747 passed, 4 failed, 3 ignored** ejecutadas con un stub temporal
  de `combine_batch` (retirado después). Los 4 fallos son de archivos ajenos en
  edición (`settings`, `settings_view` ×2, `toast`). `panel_view.rs`/`view.rs`
  siguen llamando a `combine_batch`, así que el árbol no compila hasta que sus
  dueños terminen; se esperó >6 min sin cambios y no se editó nada ajeno.
