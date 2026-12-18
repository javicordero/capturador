# FIX-S1 — Ajustes: foco, popup y retención

**Fecha:** 2026-12-09. **Únicos archivos escritos:** `src/settings_view.rs`,
`src/panel_theme.rs`, `src/view.rs` y este informe. No se tocó ningún otro
archivo, ni registro, ni preferencias reales; sin release ni instalador.

**Alcance de verificación:** `cargo check --locked --tests` y las pruebas
enfocadas `cargo test --locked settings_view`, `panel_theme` y `view`. La suite
completa queda para el hub.

---

## 1. FULL-19-01 (alto) — Texto sobre la píldora de foco

**Antes:** la píldora opaca sustituía el fondo de la fila pero el texto
conservaba sus colores: 3.28:1 el texto y 1.78:1 el secundario en oscuro;
1.89:1 en claro.

**Cambios:**

- `src/panel_theme.rs:148-155`: nuevo token `Palette::focus_text`, la tinta de
  texto e iconos sobre `focus_fill`.
- `src/panel_theme.rs:210-212`: en oscuro, `focus_fill` baja de
  `mix(surface, text, 0.25)` a `0.19` y `focus_text` es blanco. En claro
  (`:246-248`) el relleno se conserva (`0.76`) y `focus_text` es casi negro
  (`rgb8(12, 13, 16)`).
- `src/settings_view.rs:949-951`: la barra lateral usa `surface` (con el hilo
  vertical que ya la separa). Un lateral más claro que `surface` en oscuro
  dejaba la píldora sin margen para llegar a 3:1 y a la vez mantener el texto
  a 4.5:1.
- `src/settings_view.rs:966-975`: `focus_tint` aplica `group_color(focus_text)`
  con `group_focus_within(clave de la fila)` y `group_motion(INSTANT, INSTANT)`.
  Así el color sigue **solo al foco de teclado** de esa fila, no al puntero.
- Se aplica a la etiqueta, la pista, el icono, el valor estático, el estado del
  botón y los controles (chip de elección, chevrón, botón, atajo y teclas) de
  cada fila, y al icono/título de la barra lateral. El chip pasa a un relleno
  opaco (`mix(card_fill, text, 0.06)`, el mismo tono que antes sobre la tarjeta)
  para que su texto de foco se mida contra un color conocido.

**Cifras medidas** (WCAG sobre canales lineales de Rune, calculadas con las
mismas funciones de mezcla del módulo):

| Par | Oscuro | Claro | Mínimo |
|---|---|---|---|
| `focus_text` / píldora de foco | **4.657** | **5.172** | 4.5 |
| píldora / `surface` | 3.415 | 3.475 | 3.0 |
| píldora / `card_fill` | 3.165 | 3.567 | 3.0 |
| píldora / `window_opaque` | 3.984 | 3.631 | 3.0 |
| píldora / barra lateral | 3.415 | 3.475 | 3.0 |
| `focus_text` / chip opaco | 8.659 | 17.406 | 4.5 |

La píldora sigue siendo neutra y distinta de la selección de acento: diferencia
máxima de canal 0.155 (oscuro) / 0.625 (claro); croma del foco 0.022 / 0.007
frente a 0.116 / 0.066 de la selección.

**Pruebas:** `panel_theme::tests::focus_text_meets_wcag_on_the_focus_fill` y
`settings_view::tests::focused_row_text_contrasts_on_the_focus_fill_in_both_themes`.
La segunda enfoca de verdad una fila normal (`idioma`) y una con descripción
visible (`confirmar`) en ambos temas, y mide **cada texto e icono pintado dentro
de la fila contra `focus_fill`**: ≥4.5:1 el texto y ≥3:1 los iconos. No sustituye
a la prueba existente del relleno contra los fondos: la conserva.

---

## 2. FULL-21 H1 (alto) — `Tab` escapaba del popup de elección

**Antes:** el `key_layer` del popup consumía `↑`/`↓`/`Enter`/`Esc`, pero `Tab`
caía en `_ => false`, movía el foco a una fila tapada por el scrim y `Enter`
seguía confirmando la opción resaltada del popup.

**Cambio:** `src/settings_view.rs:2053-2059`. `Tab` y `Shift+Tab` cierran la
elección (`close_choice`) y devuelven `false` para que la tabulación siga su
curso normal. El popup nunca queda abierto sobre otra fila enfocada.

**Prueba:** `settings_view::tests::tab_closes_the_choice_and_enter_no_longer_confirms_a_hidden_option`.
Con el popup abierto en «Sistema» y la fila ancla enfocada, pulsa `Tab` y
`Shift+Tab` y comprueba: `open_choice() == None`, el popup ya no está montado,
el foco avanzó a otra fila y un `Enter` posterior **no** cambia el tema a
«Sistema».

---

## 3. FULL-11 H-01 (alto) — Retención no alcanzable desde la UI

**Antes:** `preview_history` ya aplica la retención sin selección
(`selection.is_empty()`), pero los dos botones que lo llaman estaban
deshabilitados justo sin selección.

**Cambios:**

- `src/settings_view.rs:1702`: la vista previa de Ajustes se habilita con
  `!status.busy && (selected > 0 || status.history_entries > 0)`; la acción
  conserva `history_selected_ids` (vacío = planificar retención, con ids =
  borrado explícito).
- `src/view.rs:319-323`: helper `history_preview_enabled(has_entries,
  has_selection, idle)` y uso en `:444-448` para el botón del panel. Sin
  selección se planifica la retención; con selección se conserva el borrado por
  ids; sin historial ni selección sigue deshabilitado.

**Pruebas:**

- `settings_view::tests::retention_preview_is_reachable_without_selection`:
  con `history_entries: 3` y sin selección la fila está habilitada y
  `activate` devuelve `PreviewHistoryDelete([])`; con selección `[4, 5]`
  devuelve `PreviewHistoryDelete([4, 5])`; con historial vacío queda
  deshabilitada.
- `view::tests::history_preview_is_available_for_retention_without_selection`:
  matriz del helper y comprobación en runtime de que el botón no es enfocable
  por defecto y sí lo es con una selección explícita.

---

## Verificación ejecutada

| Comando | Resultado |
|---|---|
| `cargo check --locked --tests` | **OK**, exit 0 (37 avisos `dead_code` preexistentes) |
| `cargo test --locked settings_view` | **59 passed, 0 failed** |
| `cargo test --locked panel_theme` | **16 passed, 0 failed** |
| `cargo test --locked view` | **104 passed, 0 failed** (el filtro de subcadena incluye también `settings_view`) |

No se ejecutó la suite completa (`cargo test --locked`): la hará el hub.

## Límites

- Las cifras salen de los tokens del código y las verifican las pruebas
  headless; falta la validación visual en el escritorio real (DPI 175 %,
  fondos reales).
- No se tocaron `src/ui.rs` ni `src/settings.rs`: el gating del panel se corrige
  en `view.rs` y el helper de `ui.rs` ya aplicaba la retención sin selección.
- Sin release, instalador, registro ni preferencias reales.
