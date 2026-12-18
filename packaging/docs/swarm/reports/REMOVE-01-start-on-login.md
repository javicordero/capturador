# REMOVE-01 — Retirar «Empezar en sesión» (y dos limpiezas)
Hecho. `cargo check --locked` OK y `cargo test --locked` OK.

## Qué se retiró
- `preferences.rs`: campo `start_on_login` (struct, default, escritura en
  `merge_known`, lectura en `extract_known`), su fila en la tabla de
  documentación y nueva sección «Clave retirada `start_on_login`».
- `settings.rs`: variante `SettingsAction::SetStartOnLogin` y sus brazos en
  `dispatch` y `step` (`is_runtime` no la mencionaba).
- `settings_view.rs`: fila inline `abrir-en-sesion` (etiqueta ES/EN y
  subtítulo «Abre una sesión al entrar» / «Opens a session when you sign in»),
  `ActionClass::SetStartOnLogin` (variante, `ALL` 19→18, `id`,
  `action_class`), su brazo en `step` y sus listas en las pruebas de cobertura.
- `ui.rs`: brazo `Action::SetStartOnLogin` de `apply_settings_action`.

## Migración tolerante
No hay `deny_unknown_fields`: el cargador lee campo a campo, así que un archivo
antiguo carga sin error y el valor se ignora aunque sea inválido (`"sí"`).
`RETIRED_START_ON_LOGIN` + `root.retain(...)` al inicio de `merge_known`
**elimina** la clave al guardar (las demás claves ajenas se preservan), y
`KNOWN_ROOT_KEYS` la conserva para que `has_unknown_fields` no la trate como
ajena al recuperar un corrupto. `CURRENT_VERSION` no cambia.

## Pruebas nuevas
- `preferences::retired_start_on_login_loads_without_error_and_is_dropped_on_save`:
  JSON literal con `true`, `false`, `"sí"`, `null` y objeto; carga OK, el
  resto se respeta, tras `save` la clave desaparece; sin la clave también carga
  y `serialize` nuevo no la escribe.
- `settings_view::the_start_on_login_row_is_gone_in_every_section_language_and_search`:
  ninguna sección/idioma muestra fila, etiqueta o pista; las búsquedas
  «sesión/sesion/session/login» tampoco; `SetStartOnLogin` fuera de `ALL`.
- `settings_view::auto_hide_panel_still_dispatches_one_action_and_reverts_on_reject`:
  acción única y reversión en rechazo.
- `settings::legacy_toggle_puts_the_knob_last_only_when_on`: copia legacy del
  knob corregida (on → `spacer` y luego `knob`).
- Etiqueta de auto-ocultar unificada con `catalog_row`
  (`settings_texts::label(key, Lang::Es)`); fuera el literal duplicado, la pista
  sigue siendo «Oculta el panel al cambiar de ventana».

## Resultado real
- `cargo check --locked`: exit 0, sin errores (solo warnings previos ajenos).
- `cargo test --locked`: **627 passed, 0 failed, 3 ignored** (antes 616/3; el
  delta incluye estas pruebas y las de otros workers ya integradas).
- `cargo test --locked settings_view`: 28 passed (26 de TGL-01 + 2 nuevas).

## Restos de `start_on_login`
Solo documentación de migración, el literal retirado (`KNOWN_ROOT_KEYS`,
`RETIRED_START_ON_LOGIN`, `retain`), su prueba de migración, el JSON de un test
de campos desconocidos y el nombre de la prueba de `settings_view`. Ningún
campo, acción ni fila lo usa. `settings_view.rs` sigue sin trackear en git.
