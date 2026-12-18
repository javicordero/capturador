# CAP-5 — Coherencia de idioma en Ajustes

Estado: implementado, **sin compilar** (prohibido `cargo`).

## Causa (evidencia)
- «Name template» y «File name for each capture» son el **inglés del catálogo**
  (`settings_texts.rs:324,326`); sus pares ES («Plantilla de nombre»,
  «Nombre de archivo de cada captura.») están en `:323,325`. «Close settings»
  ya no existe (CAP-2).
- La vista resuelve el idioma con `lang_from(s.preferences().language)`
  (`settings_view.rs:2548-2564`). El `preferences.json` real (leído en crudo)
  declara `"language": "es"`; `Language::default()` es `Es`
  (`preferences.rs:253-256`). Con este código, ES nunca produce esos literales.
- Causa real: binario anterior al catálogo ES **o** perfil con `language=en`
  persistido. En EN sí había fugas de español (literales y estado del
  anfitrión), corregidas aquí; no se cambió ningún texto a ciegas.

## Literales fijos auditados (antes)
- `settings_view.rs:3234` «Pulsa el atajo… (Esc cancela)».
- `settings_view.rs:3001` aviso «Esa tecla no sirve como atajo…».
- `settings_view.rs:2903` `description_static("Fila de Ajustes")` (a11y).
- `settings_view.rs:3300` `"Sin asignar"` (atajo vacío).
- `settings_view.rs:3117` `status.hotkey_status` del anfitrión
  (`ui.rs:307-330`), p. ej. «Registro aceptado por Windows: 4/4 atajos.».
- No tocados (runtime): avisos de `settings.rs` (`:759,768,905,918,929,957,998`)
  y errores del selector (`folder_picker.rs:55,67,130`).
- Correctos: `card`/`text_of`, `value`, `button_label`, tema/retención
  (bilingües), «Español»/`"English"` (endónimos) y datos del usuario.

## Cambios (solo `src/settings_view.rs`)
- `hotkey_status_text`/`hotkey_rejections`: traducen la parte fija del
  estado y las etiquetas de campo; recuentos, rechazos y errores intactos.
- Captura de atajo y aviso de tecla no válida desde
  `settings.hotkeys.capturing` y `settings.notice.key_unusable`.
- `keycaps(value, lang)`: atajo vacío desde
  `settings.status.hotkey_unassigned`; a11y «Fila de Ajustes»/«Settings row».
- Sin claves nuevas ni cambios en `settings_texts.rs`.

## Pruebas añadidas (headless, sin ejecutar)
- `every_visible_text_is_translated_in_both_languages`: 7 secciones × ES/EN;
  título, tarjetas, etiquetas, pistas, valores, botones y notas; falla si algo
  no cambia salvo datos (atajos, plantilla, vista previa) o neutrales
  (`PNG`/`Local`/`OCR`/`MB`); y si un EN repite un ES.
- `no_two_rows_share_a_label_within_a_section`: duplicados por sección e idioma
  (verificado a mano: ninguno; sin lista blanca).
- `switching_language_retranslates_every_section_without_reopening`:
  `SetLanguage(En)` → modelo + `render` de 7 secciones sin español
  superviviente; vuelta a ES; comprueba `Name template` ↔ ES.
- `host_shortcut_status_is_translated_and_keeps_its_data`: «3/4», «Capturar»
  y error de Windows preservados; parte fija traducida; caso «sin comprobar».
- Se conservan las pruebas de inventario y de etiqueta/pista por clave.
## Verificación
- **No se ejecutó `cargo`** (build/test/check/fmt): sin compilación ni salida
  de pruebas. Revisión estática: `control_element`/`keycaps` reciben `Lang` y
  sus únicos llamadores están actualizados.

## Límites y pendiente
- No tocados: Impr Pant (CAP-6), selector (CAP-3), `naming`, capturas y tablero.
- Avisos de `settings.rs` y errores de `folder_picker.rs` siguen en español
  con `language=en` (runtime); el catálogo tiene `settings.notice.*` sin usar.