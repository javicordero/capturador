# SND-SET-01 · Sonido al capturar, idioma/tema por defecto y reestructura de Ajustes

Fecha: 2026-12-10 · Worker único de escritura sobre `preferences.rs`, `settings.rs`,
`settings_view.rs`, `settings_texts.rs`, `i18n.rs`, `panel_theme.rs`,
`docs/ajustes.md`, `docs/plan.md` y `docs/swarm-status.md` (en estos dos últimos,
solo la línea de decisión del tema). **No se compiló ni se ejecutó la suite**: la
verificación única la hace el hub al cerrar el lote.

## Objetivo original

- `Preferences::capture_sound: bool`, por defecto `true`. Un JSON antiguo sin la
  clave carga en `true` (el motor JSON es propio: el equivalente a
  `#[serde(default)]` es `read_bool(root, "capture_sound", defaults.capture_sound, ...)`).
  Se escribe en `merge_known`, se lee en `extract_known` y está en `KNOWN_ROOT_KEYS`.
- `SettingsAction::SetCaptureSound(bool)`, fila de interruptor `sonido` con textos
  ES/EN en el catálogo y brazo en `dispatch` (`self.prefs.capture_sound = on`).
- `i18n`: clave `toast.dismiss` («Cerrar aviso» / «Dismiss notice») con paridad ES/EN.
- `docs/ajustes.md`: sonido documentado y aviso flotante a 4,5 s en captura suelta,
  sin expiración automática en sesión.

## Decisiones nuevas aplicadas

### A. Tema por defecto = Sistema
- `Theme::default()` es `Theme::System` y `Preferences::default().theme` sale de ahí.
- Un valor guardado (`light`, `dark`, `system`) se respeta: no hay migración.
- Prueba `empty_profile_defaults_theme_to_system_and_a_saved_theme_wins`.
- Documentado en `docs/ajustes.md`, `docs/plan.md` y `docs/swarm-status.md`.

### B. Idioma por defecto = idioma de Windows, inyectable
- `Language::from_locale`: primario `es` (con cualquier región, `_` o `-`) → ES;
  cualquier otro → EN. `Language::from_langid`: primario `0x0A` → ES; resto → EN.
- `system_ui_language()` lee `GetUserDefaultUILanguage` (windows-sys,
  `Win32_Globalization`) solo en la ruta de producción.
- `load_with_defaults(path, defaults)` y `load_strict_with_defaults` son la API
  inyectable. `load` usa el idioma del sistema en build de producción y la base
  pura bajo `cfg!(test)`, de modo que ningún test lee el SO real.
- `Preferences::default()` sigue siendo puro (ES, sin leer el sistema).
- Pruebas: `system_locale_maps_to_language_with_spanish_primary_only` y
  `empty_profile_uses_injected_language_and_saved_explicit_values_win`.

### C. Reestructura de secciones
- `Section::ALL` = General, Atajos de teclado (variante interna `Capturas`), Archivos.
- `Section::Apariencia` se conserva (la consume `ui.rs`) y `canonical()` la resuelve
  a General; ya no aparece en la barra lateral.
- El título visible de `Capturas` es «Atajos de teclado» / «Keyboard shortcuts»
  (también en `i18n`). La tarjeta interna pasó de «Atajos de teclado» a
  «Combinaciones» / «Combinations» para no repetir el título.
- Tema y «Sonido al capturar» viven en General; se retiró la sección Apariencia y
  sus filas obsoletas («Texto y foco», «Valor por defecto»).
- No hay icono de teclado en `icons.rs`: se conserva `Camera` para la sección.
- Navegación: `Section::ALL` de 3 apartados; alias y desplazamientos actualizados.
- Guardián: `appearance_and_captures_do_not_come_back_as_sections` falla si
  Apariencia vuelve a la barra lateral o si «Capturas»/«Captures» reaparece como
  título visible.

### D. Foco de Ajustes = selección
- `panel_theme`: `focus_fill = mix(surface, accent, 0.16)` (la misma píldora que la
  selección) y `focus_text = text` en ambos temas. Se eliminó el relleno de foco
  neutro/oscuro distinto.
- `settings_view`: `active_nav_fill` usa `focus_fill`; el icono enfocado usa
  `focus_icon_tint` (acento), igual que el de la fila seleccionada.
- La prueba que exigía foco y selección distinguibles se invirtió
  (`focus_and_selection_share_the_same_pill_in_both_themes`,
  `focus_fill_is_the_same_accent_pill_as_the_selection`,
  `focus_fill_keeps_the_accent_chroma_of_the_selection`). Se mantiene el contraste
  del texto sobre la píldora en ambos temas
  (`focused_row_text_contrasts_on_the_focus_fill_in_both_themes`).
- Sin estados hover nuevos.

## Pruebas añadidas/actualizadas

- `preferences`: defectos (tema Sistema, sonido activo), JSON antiguo sin
  `capture_sound` → `true`, `false` persiste y se relee, tipos inválidos siguen
  siendo corrupción, perfil vacío → Sistema con valor guardado respetado, locale y
  LANGID, idioma inyectado vs guardado.
- `settings`: `capture_sound_is_a_single_preference_action` (fila, dispatch,
  pendiente, sin ser runtime, sync y reactivación), defectos con tema Sistema.
- `settings_view`: filas por sección (3), cobertura de `ActionClass` (15),
  `capture_sound_toggle_is_on_by_default_and_dispatches_both_ways`, guardián de
  secciones, alias Apariencia→General, títulos sin duplicar, foco = selección.
- `settings_texts`/`i18n`: inventario y orden del catálogo, paridad ES/EN,
  `settings.general.capture_sound`, `toast.dismiss`.

## Dependencias cruzadas / pendientes

- `Cargo.toml` ya tiene `Win32_Globalization` (y `Win32_Media_Audio`); no lo edité.
- `ui.rs` no es mío. Tras estos cambios quedan expectativas suyas que su dueño debe
  revisar: el test de `ResetDefaults` espera `Theme::Dark` (ahora Sistema) y el de
  `DemoChoice::Tema` espera `Section::Apariencia` (ahora `show_section` la canoniza
  a General y `open_choice_at` también).
- `docs/swarm-status.md` líneas 89-90 aún dicen «4 apartados»; están fuera de la
  línea de tema que se me asignó.
- Verificación pendiente (hub): `cargo check --tests`, suite completa y build debug.
