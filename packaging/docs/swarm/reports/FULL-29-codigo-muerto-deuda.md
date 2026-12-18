# FULL-29 · Código muerto y deuda

- **Tarea:** FULL-29, subagente de revisión de solo lectura.
- **Alcance revisado:** `src/` (39 archivos), `docs/`, `packaging/`, más
  `Cargo.toml`, `Cargo.lock` y `README.md` como contratos y afirmaciones de
  estado.
- **Reglas cumplidas:** no se editó código, documentación ni configuración; no
  se ejecutó `cargo`, ni la app, ni pruebas; no se lanzó el instalador; no se
  tocó el registro real ni preferencias reales. Este informe es el único
  archivo escrito.
- **Método:** lectura de código y documentos y búsquedas literales/regex sobre
  el árbol. Para cada ítem declarado (función, tipo, constante, campo) se contó
  su nombre en todo `src/`, separando además el código de producción de los
  módulos `#[cfg(test)]`. Los números de línea corresponden a esta revisión
  (2026-12-09).
- **Tipo de cada hallazgo:** «Comprobado» = verificado por lectura de archivos;
  «Sospecha» = no verificable sin compilar o ejecutar.

## Resumen ejecutivo

1. **Deuda estructural:** hay **56 concesiones de `dead_code`** (55 atributos
   `#[allow(dead_code)]` más el combinado `#[allow(unsafe_code, dead_code)]` de
   `main.rs:39`) repartidas en 14 archivos. Muchos se añadieron «hasta que el hub cablee» la API y siguen puestos
   aunque el hub ya la cableó; otros tapan módulos enteros sin llamador.
2. **Tres módulos completos sin uso de producción:** `folder_picker.rs` (12,6 KB),
   `panel_frame.rs` (no-op de 4,5 KB) y `save_flow.rs` (1.304 líneas y 24
   pruebas). Los tres siguen declarados en `main.rs`.
3. **`edit_engine.rs` conserva el motor del editor retirado:** ~2.000 de sus
   2.367 líneas de producción solo las usan sus propias pruebas; producción usa
   únicamente `MemoryLimits` (`ui.rs:2402`) y las funciones de `combine`
   (`combine.rs:36,86-88`).
4. **`hotkeys.rs` conserva un contrato de guardado y una especificación de
   registro sin consumidor** (secciones 431-474 y 959-1354), con una regla de
   sufijo `(2)` que ya diverge de la única regla viva, `batch::collision_name`
   `(1)` (`batch.rs:327-337`, reconocido en `docs/plan.md:129`).
5. **`tray_runtime.rs` está documentado al revés:** sus cabeceras dicen que
   `ui.rs` usa `TrayHost::start` y debe migrar a `start_full`
   (`tray_runtime.rs:7-13,70-71`), pero `ui.rs:3837` ya usa `start_full`; el
   contrato mínimo `TrayCommand` quedó solo para pruebas.
6. **`settings.rs` mantiene una vista de respaldo de ~600 líneas** que
   `spec()` no monta (`settings.rs:1865-2462`, `spec` en `1948`) y el triángulo
   de «Impr Pant» de Ajustes, sin ningún productor fuera de pruebas.
7. **35 funciones/constantes/tipos no tienen ninguna referencia en `src/`**, ni
   siquiera en pruebas. Coincide en magnitud con los ~40 avisos `dead_code`
   documentados (`docs/plan.md:16`, `docs/swarm-status.md:170`), aunque la
   atribución exacta exige compilar (Sospecha).
8. **Documentación viva desfasada:** `docs/ajustes.md` describe autoguardado,
  plantilla de nombre, editor y OCR retirados (`:22,107-109,160-183,213-218,233`);
  `docs/plan.md` y `docs/pruebas.md` siguen con 771 pruebas y el binario viejo
  frente a las 776 vigentes de `docs/swarm-status.md:168` y
  `FINAL-VERIFY-02.md:27`.
9. **Higiene del repositorio:** `--scene`, `tests_index.txt` y dos ficheros
  `*.probe*` en `docs/swarm/reports/` son artefactos sueltos; `tests_index.txt`
  indexa módulos ya borrados (`autosave.rs`, `editor.rs`, `ocr.rs`).
10. **No hay marcadores `TODO`/`FIXME`/`XXX`/`HACK` en `src/`**: la deuda se
    expresa como `allow(dead_code)` y comentarios «se conserva…», no como notas
    pendientes.

## 1. Módulos completos sin llamador

### F29-01 · `edit_engine` conserva el motor del editor retirado

- **Tipo:** Comprobado · **Severidad:** Alta
- **Evidencia:** `main.rs:15` declara `mod edit_engine`. Fuera de
  `edit_engine.rs` solo hay referencias a `MemoryLimits` (`ui.rs:2402`) y al
  subconjunto de `combine` (`combine.rs:36,86-88,414,721`). Una búsqueda de
  `EditDocument|EditOperation|Annotation::|Rotation::|from_rgba_image|render_png|export_png|text_pixel_extent`
  fuera de `edit_engine.rs` no devuelve **nada**, ni en producción ni en pruebas
  de otros módulos. El motor del documento (`EditDocument` `:428`, `Annotation`
  `:156`, `EditOperation` `:282`, `Rotation` `:145`, rasterizador de texto
  `:1116-1162`) solo lo ejercitan las 28 pruebas del propio archivo
  (`mod tests` en `:2368`). Producción usa `combine_images` (`:2170`) y los
  helpers de `:2262-2362`.
- **Impacto:** ~2.000 líneas de producción + sus pruebas se compilan y
  mantienen para una función que el usuario retiró (ED-REMOVE-01 documenta la
  retirada); la mitad del módulo no tiene consumidor.
- **Propuesta:** conservar el subconjunto de `combine` y `MemoryLimits`
  (`CombineDirection` `:298`, `MemoryLimits` `:309`, `EditError` `:354`,
  `combine_images`/`combine_images_png` `:2160-2260`, helpers de tamaño/PNG
  `:2262-2362`) y borrar `Color`, `Rect`, `Point`, `Annotation`,
  `EditOperation`, `Rotation`, `EditDocument` y el rasterizador de texto, o
  mover `combine` a `combine.rs` y eliminar `edit_engine` entero. Si se conserva
  el editor «por si vuelve», debe haber una decisión escrita del usuario, no un
  `allow` implícito.

### F29-02 · `save_flow` completo sin llamada de producción

- **Tipo:** Comprobado · **Severidad:** Alta
- **Evidencia:** `main.rs:66-68` declara `mod save_flow;` con
  `#[allow(dead_code)]`. La propia cabecera lo admite: «No hay ninguna llamada
  de producción» (`save_flow.rs:47-54`). `rg save_flow` en `src/` solo devuelve
  su declaración y menciones en docs de otros módulos (`hotkeys.rs:1092,1121`,
  `batch.rs:328`). El panel guarda con `batch::save_one`/`save_many`
  (`ui.rs`), no con `run`. Tiene 24 pruebas (`mod tests` en `:585`).
- **Precedente:** REV-04 §3 ya lo marcó «importante» y SAVE-SUFFIX-01 dejó la
  alternativa de retirada documentada (`SAVE-SUFFIX-01.md:127-130`).
- **Propuesta:** decidir en una sola dirección: **integrarlo** en `ui.rs`
  (contrato en `SAVE-SUFFIX-01.md:69-125`) y borrar el guardado duplicado, o
  **borrarlo** con sus pruebas y su `mod`. Mantener dos motores de guardado, uno
  de ellos sin usar, es la peor opción.

### F29-03 · `folder_picker` sin ningún llamador y comentario huérfano

- **Tipo:** Comprobado · **Severidad:** Media
- **Evidencia:** `main.rs:16-17` declara `mod folder_picker;`. `rg folder_picker`
  solo encuentra una mención en un comentario de `settings_view.rs:2079`;
  `FolderPicker` no se usa fuera de sus propias pruebas
  (`folder_picker.rs:285-369`). Era el selector de carpeta del autoguardado
  retirado. Además, el bloque `settings_view.rs:2075-2080` documenta «Scrim y
  superficie del selector de carpeta…» pero la función que sigue es `sidebar`
  (`:2081`): el comentario quedó pegado al sustituirse la función.
- **Propuesta:** borrar `src/folder_picker.rs`, su `mod` y el bloque de
  comentario huérfano; si vuelve a hacer falta un selector propio, se recupera
  del historial.

### F29-04 · `panel_frame` es un no-op sin llamador

- **Tipo:** Comprobado · **Severidad:** Media
- **Evidencia:** `main.rs:41-43` declara `mod panel_frame;`.
  `panel_frame::apply` (`panel_frame.rs:52`) no se llama en ningún sitio; fuera
  del archivo solo hay menciones en comentarios (`panel_view.rs:13`,
  `panel_click_diag.rs:37`). `FrameReport` (`:36`) y sus tres campos solo los lee
  su propia prueba (`:107`). El doc dice «se mantiene la firma para los llamadores
  actuales» y «mientras otro worker retira la llamada» (`:26-28`), pero la
  llamada ya no existe.
- **Propuesta:** borrar el archivo y su `mod`. Si se quiere conservar el
  contrato histórico, convertirlo en documentación del informe WIN-01, no en
  código compilado.

## 2. APIs retiradas a medias

### F29-05 · `hotkeys`: contrato de guardado antiguo y `RegistrationSpec`

- **Tipo:** Comprobado · **Severidad:** Media
- **Evidencia:** dos bloques sin consumidor de producción:
  - Registro: `RegistrationSpec` (`hotkeys.rs:437`), `registration_spec`
    (`:449`) y `registration_spec_for` (`:465`); solo los usan pruebas
    (`:1528,1531`) y la documentación (`:11,24`).
  - Guardado: `SaveShortcutAction` (`:965`), `on_trigger` (`:996`), `SaveError`
    (`:1006`), `validate_file_name` (`:1052`), `expected_png_name` (`:1093`),
    `unique_png_path` (`:1125`), `SavePlan` (`:1194`), `plan_batch` (`:1209`) y
    `SaveOutcome` (`:1267`), hasta `:1354`. `ui.rs` solo usa de este módulo
    `parse`, `validate_global`, `translate_chord/part`, `plan_reregistration`,
    `apply_reregistration` y los tipos de estado de atajos.
- **Doble regla de sufijo:** `unique_png_path` empieza en `(2)`
  (`hotkeys.rs:1120-1123`) mientras la regla viva empieza en `(1)`
  (`batch.rs:327-337`). `docs/plan.md:129` ya lo anota como helper muerto.
- **Documentación obsoleta:** `hotkeys.rs:22-31` describe un contrato con
  `ui.rs` (`registration_spec_for`, `plan_batch`, `SaveOutcome::cancelled`) que
  ya no existe.
- **Propuesta:** borrar ambos bloques y sus pruebas, conservar
  `parse`/`validate_global`/`plan_reregistration`/`apply_reregistration` y
  reescribir la cabecera del módulo.

### F29-06 · `tray_runtime`: contrato mínimo heredado y documentación invertida

- **Tipo:** Comprobado · **Severidad:** Media
- **Evidencia:** `ui.rs:3837` usa `TrayHost::start_full`. Las cabeceras de
  `tray_runtime.rs:7-13` y `:70-71` dicen que `ui.rs` usa `TrayHost::start` y
  «debe migrar a `start_full`». Quedan sin consumidor de producción:
  `TrayCommand` (`:149`), `menu()` (`:247`), `command_for_event` (`:276`),
  `legacy_command` (`:319`), `start` (`:466`), `start_with_png` (`:472`),
  `start_with_icon` (`:480`), además de `start_full_with_png` (`:502`),
  `has_full_menu` (`:637`) y `set_icon_png` (`:655`).
- **Nota:** TRAY-CLEAN-01 conservó `TrayCommand` «heredado» a propósito
  (`TRAY-CLEAN-01.md:42`); ese motivo caducó al migrar el hub a `start_full`.
- **Propuesta:** borrar el contrato mínimo y los constructores PNG sin uso (o
  marcar `set_icon_png` si se piensa usar), y corregir las cabeceras para decir
  que `start_full` es el contrato vivo.

### F29-07 · `settings`: vista de respaldo y triángulo de Impr Pant sin productor

- **Tipo:** Comprobado · **Severidad:** Media
- **Evidencia:** la vista de respaldo vive en `settings.rs:1854-2462`
  (`#[allow(dead_code)]` en `view` `:1865`, `Look` `:1855`, `sidebar` `:1980`,
  `nav_item` `:2029`, `content` `:2108`, `notice_bar` `:2154`, `card` `:2182`,
  `row_element` `:2208`, `row_key_event` `:2273`, `control` `:2350`, `chip`
  `:2444`). `spec()` monta `settings_view::view` (`:1948`); las pruebas montan
  la de respaldo en `:3109,3170,3180,3202`. SETTINGS-SLIM-01 §8 ya lo reconoce.
- **Triángulo Impr Pant:** variantes `SettingsAction::UseCapturadorForPrintScreen`
  / `RevertPrintScreen` / `UseAlternateCaptureShortcut` (`:331-340`), estado
  `PrintScreenConfirm` (`:455`), campo `:550`, accesores `:794,800`, `PrintScreenPhase`
  (`:415-448`), espejo en `settings_view` (`ActionClass` `:636-700`,
  `RowAction::CancelPrintScreen` `:319,587,1789,2058`) y manejadores en
  `ui.rs:3042-3044,3171-3182`. **Nadie los construye fuera de pruebas**: la
  banda del panel llama directamente a `State::use_capturador_for_printscreen`
  (`panel_view.rs:376`). Por tanto esa ruta de Ajustes es inalcanzable en uso
  real (Sospecha fuerte: requiere que ninguna fila los emita, verificado por
  búsqueda).
- **También sin referencia:** `clear_notice` (`:813`).
- **Propuesta:** borrar la vista de respaldo y las pruebas que solo la usan
  (o repuntarlas a `settings_view`); decidir el triángulo: restaurar una fila
  real de Ajustes o borrar variantes, confirmación, fase y manejadores. La ruta
  de la banda del panel debe quedarse.

### F29-08 · `printscreen`: API de detección/caché y allow de hooks ya usados

- **Tipo:** Comprobado (cero llamadores) · **Severidad:** Media
- **Evidencia:** sin consumidor de producción: `Detection` (`printscreen.rs:246`),
  `detect()` (`:296`), `should_read` (`:305`), `Cache` (`:319`) y
  `verify_after_disable` (`:467`). `Summary` (`:116`) solo viaja al campo muerto
  `RuntimeStatus::printscreen_summary` (`settings.rs:394`, escrito en
  `ui.rs:743`, nunca leído).
- **Allows obsoletos:** 8 funciones sí tienen llamador y siguen con
  `#[allow(dead_code)]`: `disable_keeping_previous` (`:221`, usado
  `ui.rs:2188`), `fallback_advice` (`:230`, usado `settings.rs:1422`),
  `applied_notice` (`:405`, `ui.rs:2905`), `restart_note` (`:413`,
  `ui.rs:2913`), `Verification::is_applied` (`:430`, `ui.rs:2119,2139,2257`),
  `read_user_raw` (`:451`, `ui.rs:2199,2253,3646`), `verify_disabled` (`:460`,
  `ui.rs:2199`) y `verify_state` (`:473`, `ui.rs:2110`).
- **Propuesta:** borrar `detect`/`Cache`/`Detection`/`should_read`/
  `verify_after_disable` (o cablearlos en un diagnóstico concreto) y retirar los
  8 allows obsoletos. Conservar la ruta que escribe/verifica el registro, que sí
  se usa.

### F29-09 · `clipboard`: `publish_text` y `text_bytes` son restos del OCR

- **Tipo:** Comprobado · **Severidad:** Baja-Media
- **Evidencia:** `publish_text` (`clipboard.rs:398`) no tiene ninguna
  referencia. `text_bytes` (`:379`) solo lo usa `publish_text` (`:402`) y sus
  pruebas (`:575-616`). El doc de `:394-397` habla del «OCR result», retirado en
  OCR-REMOVE-01.
- **Propuesta:** borrar ambos y sus tres pruebas; conservar `publish_paths` e
  `publish_image`/DIB.

### F29-10 · `history_runtime`: `UsageKind::Editor` y constructores de prueba

- **Tipo:** Comprobado · **Severidad:** Baja
- **Evidencia:** `UsageKind::Editor` (`history_runtime.rs:718`, etiqueta `:736`,
  doc `:20`) sobrevive al editor retirado; ningún lease de producción usa
  `lease()` todavía (UI-FIX-01 documenta leases completos pendientes). Sin uso
  en producción: `read_entry` (`:303`), `from_cleanup_policy` (`:828`),
  `with_max_age_ms` (`:872`), `with_max_entries` (`:877`),
  `with_max_total_bytes` (`:882`); `selects_nothing` (`:868`) y
  `with_keep_latest` (`:887`) solo los usan pruebas. Producción usa
  `from_history_retention` (`:844`) desde `:437`.
- **Propuesta:** borrar `Editor`; mover a `cfg(test)` (o borrar) los
  constructores sin uso. Conservar la API de leases mientras siga documentada
  como integración pendiente.

### F29-11 · `naming`: `Template` y la ayuda de variables solo para `save_flow`/pruebas

- **Tipo:** Comprobado · **Severidad:** Baja
- **Evidencia:** `Template` (`naming.rs:167`) solo lo usan `save_flow.rs:56,128`
  (módulo muerto) y pruebas. `VariableHelp` (`:74`), `VARIABLES` (`:82`),
  `variables_help` (`:142`) y `example_preview` (`:153`) solo se usan en
  pruebas; el campo `token` (`:76`) solo lo leen pruebas (`:926-952`).
  Producción usa `CaptureName`/`filename`/`DEFAULT_TEMPLATE` (`ui.rs:2805-2815`).
- **Documentación obsoleta:** `naming.rs:162-165` enlaza a
  `crate::autosave::Destination`, módulo que ya no existe.
- **Propuesta:** conservar la parte viva; borrar `Template` y la ayuda si
  `save_flow` se retira (o conservarlas con `cfg(test)`); corregir el enlace.

### F29-12 · `panel_theme::Palette::scrim` nunca se lee

- **Tipo:** Comprobado · **Severidad:** Baja
- **Evidencia:** campo `scrim` (`panel_theme.rs:150`) inicializado en las dos
  paletas (`:203,237`) pero sin ningún acceso `.scrim` en `src/`. El «scrim»
  del desplegable de Ajustes es un `El` local sin relleno
  (`settings_view.rs:1938-1945`). El doc `panel_theme.rs:15-20` lo presenta como
  intención de diseño.
- **Propuesta:** usarlo como relleno del velo modal o borrar el campo; si se
  conserva, documentarlo como reservado y con dueño.

### F29-13 · Campos escritos y nunca leídos

- **Tipo:** Comprobado · **Severidad:** Baja
- **Evidencia (acceso `.campo` cero en producción):**
  - `ui.rs:156` `State.shared_preferences`: se construye (`:3817,3893`) pero no
    se lee en ningún sitio.
  - `settings.rs:394` `RuntimeStatus.printscreen_summary`: lo escribe
    `ui.rs:743-746`; nadie lo lee.
  - `history_runtime.rs:957` `ImportedCapture.capture_id` y `:964`
    `FailedCapture.capture_id`: se escriben (`:361,365`), no se leen.
  - `history.rs:1216-1218` `RecoveryReport.recovered_metadata/unrecovered/index_rebuilt`:
    solo los leen pruebas (`:2413,2436,2465,2853,2934`).
  - `preferences.rs:682-684` `RecoveredCorrupt.backup/preserved_unknown_fields`:
    solo los leen pruebas (`:3239-3319`).
- **Propuesta:** borrar los campos sin uso o exponerlos con un método que la UI
  use; si son diagnóstico, renombrarlos/documentarlos como tal. Los de
  `RecoveryReport`/`RecoveredCorrupt` pueden ser útiles al usuario (ruta de la
  copia), pero hoy no llegan a ninguna parte: o se muestran, o se eliminan.

## 3. `#[allow(dead_code)]` estancados

### F29-14 · Allows sobre código ya cableado

- **Tipo:** Comprobado · **Severidad:** Media
- **Evidencia:** el ítem tiene llamador real pero conserva el allow:
  - `capture.rs:741` `encode_capture_png` → `batch.rs:192`, `ui.rs:2415`.
  - `platform.rs:240` `set_panel_no_activate` → `ui.rs:1690,3910`,
    `toast.rs:812`.
  - `platform.rs:321` `activate_for_keyboard` → `ui.rs:1685`.
  - `panel_view.rs:219` `NOTICE_EXTRA_HEIGHT` → `panel_view.rs:479`.
  - `panel_view.rs:476` `panel_height` → `ui.rs:1777`.
  - `settings.rs:643` `set_printscreen_policy_blocked` → `ui.rs:766`.
  - `gallery.rs:260` `set_theme` → `ui.rs:1339`.
  - `ui.rs:1397` `show_gallery` → `view.rs:142`.
  - `printscreen.rs:221,230,405,413,430,451,460,473` (ver F29-08).
- **Impacto:** un allow «temporal» que nadie retira hace que un día el mismo
  ítem quede muerto sin aviso. Hoy oculta futuras regresiones.
- **Propuesta:** retirar cada allow tras confirmar su llamador; dejar solo los
  que cubran API realmente reservada y con motivo escrito.

### F29-15 · Allows a nivel de módulo que ocultan retiradas

- **Tipo:** Comprobado · **Severidad:** Media
- **Evidencia:**
  - `panel_click_diag.rs:74`: «se retira al integrarla», pero ya está integrado
    (`ui.rs:1736,1751,1754,3911`). Sin uso: `log_hit_test` (`:470`),
    `log_click` (`:493`), `log_file` (`:529`), `predicted_targets` (`:321`).
  - `panel_state.rs:44`: el hub ya lo cablea; solo quedan `set_reveal_after_capture`
    (`:207`) e `is_exiting` (`:218`) sin uso.
  - `panel_activation.rs:40`: el hub ya lo cablea; sin uso
    `PANEL_BASELINE_EX_STYLE` (`:51`), `with_no_activate` (`:54`),
    `style_is_current` (`:64`), `wants_no_activate` (`:154`) y
    `keyboard_pending` (`:160`, solo pruebas de `ui`).
  - `settings_view.rs:69`: sin uso ni en pruebas `without_hint` (`:374`),
    `with_tooltip` (`:435`) y `folder_label` (`:1431`); además hay ~15 helpers
    solo de pruebas (`static_` `:379`, `covered_actions` `:566`, `with_query`
    `:783`, `focus_*` `:857-887`, `for_theme` `:920`, `inline_row` `:1033`,
    `popup_opens_above` `:1893`, `row_inner_width` `:2630`,
    `value_text_width` `:2644`).
  - `icons.rs:49`: catálogo; los 28 iconos tienen uso, pero `CATALOG`/`COUNT`
    solo los usan pruebas. Motivo válido, pero conviene acotarlo.
- **Propuesta:** borrar los ítems muertos, mover helpers de prueba a
  `#[cfg(test)]` y sustituir el allow de módulo por allows por ítem (o
  ninguno). En `icons.rs`, mantener el allow con el motivo de catálogo.

## 4. API sin ninguna referencia

### F29-16 · 35 ítems sin referencia en `src/` (ni en pruebas)

- **Tipo:** Comprobado (búsqueda literal) · **Severidad:** Baja-Media
- **Método:** nombre del ítem con una sola aparición en todo `src/` (la
  definición). No atribuye el aviso del compilador, pero coincide en magnitud
  con los ~40 documentados (Sospecha).

| Archivo:línea | Ítem |
|---|---|
| `clipboard.rs:398` | `publish_text` |
| `edit_engine.rs:78` | `REDACTION_SOLID_BLACK` |
| `edit_engine.rs:99` | `FONT_GLYPH_HEIGHT` |
| `edit_engine.rs:342` | `MemoryLimits::for_max_rgba_bytes` |
| `edit_engine.rs:436` | `type EditEngine` |
| `edit_engine.rs:540` | `EditDocument::original_rgba_copy` |
| `edit_engine.rs:619` | `EditDocument::redo_operations` |
| `edit_engine.rs:623` | `EditDocument::is_modified` |
| `edit_engine.rs:676` | `EditDocument::export_png_with_limits` |
| `gallery.rs:446` | `Gallery::selection_anchor` |
| `history.rs:558` | `History::import_pngs` |
| `history_runtime.rs:303` | `HistoryService::read_entry` |
| `history_runtime.rs:828` | `RetentionPolicy::from_cleanup_policy` |
| `history_runtime.rs:872` | `RetentionPolicy::with_max_age_ms` |
| `history_runtime.rs:877` | `RetentionPolicy::with_max_entries` |
| `history_runtime.rs:882` | `RetentionPolicy::with_max_total_bytes` |
| `panel_click_diag.rs:470` | `log_hit_test` |
| `panel_click_diag.rs:493` | `log_click` |
| `panel_click_diag.rs:529` | `log_file` |
| `pin_runtime.rs:387` | `PinHost::open_content` |
| `pin_runtime.rs:424` | `PinHost::close_all` |
| `pin_runtime.rs:434` | `PinHost::open_ids` |
| `platform.rs:283` | `panel_activation_snapshot` |
| `printscreen.rs:468` | `verify_after_disable` |
| `screenshots.rs:82` | `sample_capture` |
| `settings.rs:813` | `Settings::clear_notice` |
| `settings_view.rs:374` | `Row::without_hint` |
| `settings_view.rs:435` | `Row::with_tooltip` |
| `settings_view.rs:1431` | `folder_label` |
| `toast.rs:132` | `WINDOW_KEY` |
| `toast.rs:425` | `ToastStack::visible_height_pt` |
| `tray_runtime.rs:472` | `TrayHost::start_with_png` |
| `tray_runtime.rs:502` | `TrayHost::start_full_with_png` |
| `tray_runtime.rs:637` | `TrayHost::has_full_menu` |
| `tray_runtime.rs:655` | `TrayHost::set_icon_png` |

- **Propuesta:** borrar la mayoría (accesores y variantes sin plan) o cablear
  los que tengan intención concreta (`read_entry`, `open_content`, `close_all`,
  `set_icon_png`) y añadir prueba de uso. `panel_activation_snapshot` es
  diagnóstico declarado: o se usa en un comando opt-in, o se borra.

## 5. Comentarios obsoletos

### F29-17 · Comentarios que describen módulos o funciones retiradas

- **Tipo:** Comprobado · **Severidad:** Baja
- **Evidencia:**
  - `naming.rs:164`: enlace a `crate::autosave::Destination` (no existe).
  - `save_flow.rs:43`: «el guardado del panel y el autoguardado».
  - `history.rs:34`: «producidos por … autosave».
  - `history_runtime.rs:20,718,736`: el editor como usuario de leases.
  - `clipboard.rs:394-397`: «OCR result».
  - `capture.rs:737-740`: «`batch.rs`'s `Store::record` still calls
    `PngEncoder::new` … should delegate here», pero `batch.rs:192` ya llama a
    `encode_capture_png`.
  - `tray_runtime.rs:7-13,70-71`: «ui.rs usa `start`».
  - `panel_frame.rs:26-28`: «mientras otro worker retira la llamada».
  - `settings_view.rs:2075-2080`: selector de carpeta que ya no existe.
  - `settings_view.rs:3416`: «tras el autoguardado».
  - `ui.rs:4646`: «helpers compartidos (copiar/guardar/OCR)».
  - `edit_engine.rs:80`: «the editor's highlighter tool».
- **Propuesta:** corregir cada uno al tocar el código (o en una pasada de
  documentación); los comentarios de retirada deben decir qué queda vivo, no
  qué existía antes.

## 6. Duplicaciones

### F29-18 · Varias copias de la misma regla

- **Tipo:** Comprobado · **Severidad:** Media
- **Evidencia y propuesta:**
  1. **Sufijo de colisión:** `hotkeys.rs:1120-1123` empieza en `(2)`;
     `batch.rs:327-337` empieza en `(1)`. Borrar el helper muerto (F29-05) para
     que quede una sola regla.
  2. **Atajo alternativo:** `ui.rs:32` define `ALTERNATE_CAPTURE = "Ctrl+Alt+X"`
     y `printscreen.rs:43` define `ALTERNATE_SHORTCUT` con el mismo valor.
     `ui.rs` debe usar la constante de `printscreen` (o al revés).
  3. **Trío de Impr Pant:** `ui.rs` escribe a mano `printscreen_backup_active`/
     `previous`/`was_present` (`:1969-1976,2095-2105,2213-2215,2258-2260`)
     mientras `preferences.rs:481-522` ofrece `printscreen_backup()`,
     `set_printscreen_backup()` y `record_printscreen_change()` sin uso de
     producción. Usar una sola vía.
  4. **Máscara `WS_EX_NOACTIVATE`:** `platform.rs:251-255` repite la lógica de
     `panel_activation::with_no_activate` (`panel_activation.rs:54-60`).
     Llamar al helper puro.
  5. **Geometría de límites:** `combine.rs:223-237,241-...` reimplementa
     `ensure_input_count`/`output_shape`/`check_raster`/`allocate_rgba`, ya
     presentes en `edit_engine.rs:2160-2338`. Consolidar en un solo módulo
     para que no se desvíen.
  6. **Vista de Ajustes:** `settings::view` frente a `settings_view::view`
     (F29-07). Dos renderizadores completos de la misma ventana.
  7. **Constantes del panel:** `panel_click_diag.rs:96-108` copia medidas de
     `panel_view.rs` porque son privadas. Exponerlas desde `panel_view` y
     eliminar la copia (las pruebas ya detectan el desfase, pero es mejor no
     tenerlo).

## 7. Restos mecánicos y artefactos

### F29-19 · Enlaces `let _ =` y parámetros sin uso

- **Tipo:** Comprobado · **Severidad:** Baja
- **Evidencia:** `capture.rs:521-522` (`width_i64`), `:1468` (`needed`),
  `:2854-2855` (`received_quit`/`received_quit_code`); `capture_modes.rs:1692-1693`
  (los mismos flags); `panel_view.rs:934-938` (bloque `if selected > 0 { let _ =
  selected; }`); `history.rs:1456` (`path` en `inspect_png`) y `:1505` (`path`
  en `parse_meta`). RT-region-01/16 ya señalaron los flags de `capture.rs`.
- **Propuesta:** borrar los enlaces y renombrar los parámetros a `_path` o
  usarlos en el mensaje de error. Los flags de salida solo son cosméticos: si
  no se verifican, quitarlos junto con su asignación.

### F29-20 · Artefactos sueltos

- **Tipo:** Comprobado · **Severidad:** Baja
- **Evidencia:** en la raíz, `--scene` (volcado JSON de la escena del aviso,
  2.265 bytes) y `tests_index.txt` (índice que lista `autosave.rs:69`,
  `editor.rs:927` y `ocr.rs:418,990`, archivos ya borrados). En
  `docs/swarm/reports/`: `.rt03-probe.tmp` y `RT-region-05.probe.txt`. El
  `.gitignore` raíz solo ignora `/target`.
- **Propuesta:** borrarlos o añadirlos a `.gitignore` si son temporales de
  herramienta; `tests_index.txt` no debe conservarse porque miente sobre el
  árbol actual.

## 8. Documentación viva

### F29-21 · `docs/ajustes.md` describe autoguardado, editor y OCR retirados

- **Tipo:** Comprobado · **Severidad:** Media
- **Evidencia:** `:22` «Capturas guardadas | La carpeta que elijas para el
  autoguardado»; `:107-109` el editor como parte del flujo; `:160-183`
  «Autoguardado», «Carpeta de autoguardado» (clave `autosave_folder`),
  «Plantilla de nombre»; `:213-218` sección OCR completa; `:233` aviso «Falta el
  idioma de OCR». Las preferencias retiradas ya tienen migración tolerante
  (`preferences.rs:208-229`), así que el documento describe claves que ya no
  existen.
- **Propuesta:** reescribir esas secciones: conservar retención, historial,
  Impr Pant, privacidad y atajos; retirar autoguardado/plantilla/OCR/editor y el
  aviso de idioma OCR. Es documentación de usuario: mantenerla es parte del
  producto.

### F29-22 · Cifras de suite y binario desfasadas entre documentos

- **Tipo:** Comprobado · **Severidad:** Baja
- **Evidencia:** `docs/plan.md:15-18` y `docs/pruebas.md:6-9,172-174` dan
  **771** pruebas y el binario de 81.316.864 bytes (16:02). `docs/swarm-status.md:168-175`
  y `FINAL-VERIFY-02.md:27,52-56` dan **776** y 81.298.432 bytes (18:25) como
  cifras vigentes, con 771 explícitamente histórico. FULL-27 ya lo marcó
  (`FULL-27-documentacion.md:31`, H-04) y sigue sin corregir.
- **Propuesta:** actualizar `plan.md` y `pruebas.md` a 776/0/3 y al binario
  vigente, o etiquetarlos como instantánea histórica con fecha.

### F29-23 · Packaging e instalador mencionan la feature `ocr` retirada

- **Tipo:** Comprobado · **Severidad:** Baja
- **Evidencia:** `packaging/TERCEROS.txt:34-37` («windows 0.62.2 (solo si se
  compila la feature opcional "ocr")»), `packaging/README.md:264`,
  `docs/instalador.md:342` y `:108` (`ocr.rs` en la lista de archivos).
- **Matiz:** `windows` 0.62.2 sigue en `Cargo.lock:4576` como dependencia
  transitiva (rune/wgpu), así que su licencia puede seguir siendo necesaria:
  lo que está mal es el motivo «feature ocr».
- **Propuesta:** corregir el texto; antes de borrar la licencia, confirmar con
  `cargo tree -i windows` (lo ejecuta el dueño, no este informe).

## 9. Qué borrar y qué conservar

| Módulo / API | Decisión propuesta | Motivo |
|---|---|---|
| `combine.rs` | **Conservar** | Ruta viva: `ui.rs:2381-2427` combina el lote y `view.rs:178-202`/`panel_view.rs:655-774` la exponen. |
| `edit_engine` (subconjunto `combine` + `MemoryLimits`) | **Conservar** | Lo usa producción (`ui.rs:2402`, `combine.rs:36`). |
| `edit_engine` (documento, anotaciones, texto, rotación, redacción) | **Borrar** | Sin referencia fuera de sus pruebas desde la retirada del editor (F29-01). |
| `save_flow.rs` | **Integrar o borrar** | 1.304 líneas, 24 pruebas, cero llamadas de producción; mantener dos motores de guardado es deuda (F29-02). |
| `folder_picker.rs` | **Borrar** | Cero llamadores; era del autoguardado (F29-03). |
| `panel_frame.rs` | **Borrar** | No-op sin llamador (F29-04). |
| `hotkeys` bloque de guardado + `RegistrationSpec` | **Borrar** | Solo pruebas y documentación; sufijo divergente (F29-05). |
| `tray_runtime` contrato `TrayCommand` | **Borrar** | `ui.rs` ya usa `start_full` (F29-06). |
| `settings::view` y cadena de respaldo | **Borrar** | `spec()` monta `settings_view`; solo pruebas la usan (F29-07). |
| Triángulo Impr Pant de Ajustes | **Decidir: restaurar fila o borrar** | Sin productor fuera de pruebas; la banda del panel ya ofrece la acción (F29-07). |
| `printscreen` detección/caché | **Borrar o cablear** | Sin llamador; conservar solo la ruta de escritura/verificación (F29-08). |
| `clipboard::publish_text`/`text_bytes` | **Borrar** | Restos de OCR (F29-09). |
| `icons.rs` | **Conservar** | Los 28 iconos se usan; el allow de catálogo se justifica, acotado. |
| `panel_click_diag` | **Conservar acotado** | Diagnóstico opt-in útil tras F1-01; borrar la API no cableada. |
| `capture` diagnóstico (`diag_mark_external`) | **Conservar** | Lo usa `ui.rs:2570-2606`; borrar `diag_timestamp`/`diag_mark_external_at` si no se cablean. |
| `screenshots` | **Conservar** | Fixtures de escenas headless; borrar `sample_capture`. |
| `history`/`history_runtime` API de leases | **Conservar** | Integración de limpieza documentada como pendiente (UI-FIX-01); borrar `UsageKind::Editor`. |
| `settings_view` | **Conservar** | Es la vista montada; limpiar helpers muertos. |

## 10. Validación propuesta (no ejecutada)

Este informe no compila ni lanza la app. Para el dueño de los cambios, en orden
y con el binario cerrado:

```powershell
# 1. Tras borrar módulos/APIs: comprobar que no quedan referencias.
rg -n "panel_frame|folder_picker|save_flow" src
# 2. Compilar y pasar la suite (los ~40 avisos deberían bajar, no subir).
cargo check --locked --tests
cargo test --locked
# 3. Escena headless con datos aislados, sin tocar preferencias reales.
$env:LOCALAPPDATA = Join-Path $env:TEMP 'capturador-FULL-29'
cargo run --locked -- --snap
# 4. Para decidir la licencia de windows: ¿sigue siendo dependencia transitiva?
cargo tree -i windows
```

No se debe escribir en `HKCU\Control Panel\Keyboard` ni usar
`%LOCALAPPDATA%\Capturador` real para estas comprobaciones; la suite de
`printscreen` ya es pura y usa claves temporales.

## Anexo · TODO/FIXME

Búsqueda sobre `src/*.rs` de `TODO|FIXME|XXX|HACK` (sin distinguir mayúsculas):
**ninguna coincidencia real** (los únicos aciertos son la palabra española
«todo»). La deuda del árbol está en allows y comentarios de retirada, no en
marcadores pendientes.
