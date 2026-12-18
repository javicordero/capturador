# SET-TEMPLATE-01 · Plantilla editable, a11y y textos honestos

Fecha: 2026-12-09. Único escritor de `src/settings.rs`, `src/settings_view.rs` y
`src/settings_texts.rs`; no se editó ningún otro archivo de código (ni
`panel_theme.rs` ni `hotkeys.rs`). Sin release, instalador, registro ni
preferencias reales.

## Cambios

### 1. Plantilla de nombre editable en la vista real (REV-04, REV-08)

- `src/settings_view.rs:388` — `Row::text_field`: nueva variante de modelo
  `Control::Text` (`:296-300`) con el borrador en `Row::value`.
- `src/settings_view.rs:1847` — la fila «Plantilla de nombre» de Archivos deja de
  ser `Control::Static` y pasa a `Control::Text`; el botón «Aplicar» sigue
  emitiendo `SetAutosaveTemplate` con el borrador vivo.
- `src/settings_view.rs:3311-3357` — el campo se pinta con `text_input` ligado a
  `Settings::template_edit_mut()`; `on_submit` y `on_focus_change(false)`
  llaman a `commit_template_edit` (Enter o blur aplican de verdad, con la
  validación de `Settings::dispatch` y el aviso de error existente).
- `src/settings_view.rs:2190-2201` y `:790` — `SettingsViewState::template_edit`
  se copia por fotograma en `render`; `render_model` conserva su firma.
- `src/settings.rs:710` y `:716` — getters `template_edit` / `template_edit_mut`.
- `src/settings.rs:100` — `template_preview` valida con
  `naming::filename_with_name(..., Some("Capture"))`, así que `{nombre}`/`{name}`
  se previsualizan y se aceptan en vez de rechazarse.

### 2. Accesibilidad (REV-12)

- `src/settings_view.rs:3082` — los interruptores añaden `.checked(on)` además de
  `role("switch")`.
- `src/settings_view.rs:3068-3102` — un botón deshabilitado conserva
  `role("button")`, su etiqueta (con «no disponible» del catálogo) y
  `.aria_disabled(true)`, pero no recibe `focusable`, foco ni acción. Un
  interruptor deshabilitado conserva rol, estado y la misma regla.
- `src/settings_view.rs:3016` — `row_is_interactive` unifica la regla: el campo
  de texto enfoca su input, no la fila (Tab lo alcanza; ↑/↓ no salta a él).

### 3. Ctrl+Alt+X (REV-10)

- `src/settings_view.rs:1698-1717` — la nota de la tarjeta Impr Pant solo dice
  «Ctrl+Alt+X también captura» si `prefs.hotkeys.capture` es de verdad
  Ctrl+Alt+X; si no, no se pinta nota. Por defecto el atajo es Impr Pant.
- `src/settings_texts.rs:838-841` — la pista con política bloqueada pasa de «Usa
  Ctrl+Alt+X» a «Puedes asignar Ctrl+Alt+X como atajo alternativo»; el detalle
  deja de afirmar que la app ya lo ofrece y remite a Atajos.
- `hotkeys.rs` es de HK-ATOMIC-01: no se tocó.

### 4. Contraste de tarjeta (contrato de THEME-CONTRAST-01)

- `src/settings_view.rs:982-984` — `card_fill()` devuelve `palette.card_fill`
  (token nuevo de `panel_theme.rs`), sin mezclar blanco en espacio lineal.
- `src/settings_view.rs:3410-3418` — la etiqueta de botón habilitado usa
  `palette.text` sobre el tinte de acento (el acento sobre su propio tinte no
  alcanza 4,5:1 en oscuro). Se conserva el borde/relleno de acento (o peligro).
- Contrato documentado en `docs/swarm/reports/THEME-CONTRAST-01.md` (token
  opaco en `Palette::card_fill`; medidos `text_tertiary/card_fill` 5,28 oscuro
  y 4,99 claro). `panel_theme.rs` no se editó.

## Verificación

- `cargo test --locked settings_view` → **53 passed, 0 failed**.
- `cargo test --locked settings` → **113 passed, 0 failed**.
- `cargo test --locked` → **777 passed, 0 failed, 3 ignored**.
- Pruebas nuevas: `switches_announce_checked_and_disabled_buttons_keep_role_and_label`
  (árbol AccessKit real: rol Switch con `Toggled::True`, botón apagado
  deshabilitado con «no disponible» y sin foco) y
  `template_field_edits_and_commits_on_enter_and_blur` (textbox enfocable con el
  borrador; Enter y blur aplican la plantilla). En `settings.rs`,
  `committing_the_template_draft_applies_it_or_keeps_the_previous_one`.

## Pendientes

- Validación manual del usuario: escribir en el campo con ratón/teclado real,
  DPI 175 %, y anuncio del lector de pantalla (la suite comprueba el árbol
  AccessKit, no la voz del lector).
- El botón «Aplicar» se conserva como acción explícita; su duplicación con
  Enter/blur es deliberada y no emite dos veces (dispatch descarta el valor ya
  aplicado).
- No se regeneraron capturas (CAP-03) por el cambio de nota y del campo.

## Seguimiento: formato nuevo de `shortcut_status` (HK-ATOMIC-01/UI-01)

- `src/settings_view.rs:1170` — `hotkey_status_text` reconoce ahora la salida
  nueva (`registration_headline` + resumen por atajo) además de los formatos
  antiguos. En español no reescribe nada; en inglés traduce solo la parte fija.
- `src/settings_view.rs:1220` — `hotkey_headline_text`: «Windows aceptó/rechazó
  N de M registros», «Ojo: … la recibe …; Capturador no la verá», «Entrega
  comprobada en N de M; el resto sin verificar» y la nota de entrega sin
  verificar. Recuentos, campos, combinaciones, destinatario y motivos se
  conservan literales.
- `src/settings_view.rs:1264` — `failure_summaries_text` comparte la traducción
  de las líneas rechazadas entre el formato nuevo y el antiguo
  (`hotkey_failure_text` ahora delega en él).
- `src/settings_view.rs:73` — la nota de entrega se importa de
  `hotkeys::DELIVERY_UNVERIFIED_NOTE` (fuente única), sin editar `hotkeys.rs`.
- `src/settings_view.rs:4268` — prueba nueva con cadenas reales de `ui.rs`
  (aceptado sin verificar, bloqueado por Recortes, entrega comprobada,
  rechazado con motivo y salida, sin atajos); los casos antiguos siguen
  cubiertos por las pruebas existentes.

Verificación tras el cambio: `cargo test --locked settings_view` → **54
passed, 0 failed**; `cargo test --locked` → **788 passed, 0 failed, 3
ignored**.
