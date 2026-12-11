# CAP-4 — Nombre por defecto en inglés (alias de tokens)

Estado: implementado, **sin compilar** (prohibido `cargo` en este turno).

## Decisión

- `DEFAULT_TEMPLATE` = `Capture-{date}-{id}-{width}x{height}`; solo para
  usuarios nuevos o sin `autosave_template`. **Sin migración**: una plantilla
  guardada (también la vieja `Captura-{fecha}-{id}-{ancho}x{alto}`) se
  conserva byte a byte. `{fecha}` sigue siendo segundos Unix.

## Archivos

- `src/naming.rs`: constante nueva; alias `date/time/datetime/width/height/name`
  en `render_with_parts` (reutiliza `format_date/time/date_time` y los mismos
  validadores); `uses_local_time` incluye `{date}`, `{time}`, `{datetime}`;
  `VARIABLES` con los 14 tokens; `EXAMPLE_TEMPLATE` =
  `Capture-{date}_{time}-{id}` (preview `Capture-2024-12-31_23-59-58-0042.png`);
  doc de módulo con los alias; `EXAMPLE_BASE_NAME` = `Capture`.
- `src/settings_texts.rs`: detalle ES/EN de `settings.files.template` con la
  lista real (`{hora}/{time}`, …) y ejemplo corto (238/245 caracteres; en el
  catálogo hay detalles de hasta 392, no es el más largo).
- `src/preferences.rs`: literal del default actualizado + prueba de
  conservación byte a byte. `CURRENT_VERSION` y la carga/serialización no cambian.
- `src/settings.rs`: la prueba de vista previa comprueba la forma
  `Capture-AAAA-MM-DD-0007-1920x1080.png` (la fecha local depende de la zona).
- Docs: `docs/ajustes.md` (tokens ES/EN, default y “no se migra”),
  `docs/plan.md` (lista de tokens), `docs/pruebas.md` (ejemplo del diálogo).
  `README.md` no citaba el default.
- **No tocados**: `settings_view.rs` (fila de plantilla, para TXT-02), Impr
  Pant, selector de CAP-3, `docs/swarm-status.md`, `docs/capturas/**`.
  Informes históricos (`W2-naming.md`, `W2-settings.md`,
  `P-printscreen-prefs.md`) quedan como registro fechado de lo entregado.

## Pruebas añadidas/actualizadas (sin ejecutar)

- `english_aliases_…`: cada alias equivale a su token español con hora fija;
  `{date}` → `2024-02-29`; `{fecha}` → `1700000000`.
- `default_template_is_english_and_names_the_capture`: forma
  `^Capture-\d{4}-\d{2}-\d{2}-0007-1920x1080\.png$` (sin crate de regex) para
  `id: 7, 1920×1080, 1_700_000_000` y expansión exacta con `FIXED`.
- `uses_local_time_covers_both_spellings_and_skips_raw_unix` (directo y vía
  `filename("A-{date}", …)`).
- `unknown_token_is_an_error_and_never_produces_a_name`: `{nope}` falla con
  «Campo de plantilla desconocido»; `validate_filename` sigue rechazando vacío
  y `: / \ * ? " < > |`. `{nope}`, `{Date}`, `{fecha_cortas}` añadidos al
  parser estricto; `{name}` sin base falla y con base funciona.
- `expands_typed_values_and_preserves_unicode` usa hora fija para el default.
- `help_lists_every_supported_variable` cubre los 14 tokens y el nuevo preview.
- `a_saved_legacy_template_is_preserved_byte_for_byte`: carga
  `"Captura-{fecha}-{id}-{ancho}x{alto}"`, guarda y comprueba el mismo valor.

## Verificación

- **No se ejecutó `cargo`** (build/test/check/fmt), según el encargo.
- Revisión de literales del default viejo en `src` y `docs`: solo quedan
  plantillas de ejemplo de terceros en pruebas y los informes históricos.
- Riesgo: la prueba de `settings.rs` y el preview comprueban la forma de la
  fecha (zona horaria real), no un literal.
