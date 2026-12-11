# TXT-02 + HOV-01 — Ajustes

**Estado:** cerrado. Único archivo de código tocado: `src/settings_view.rs`
(`src/settings_texts.rs` no necesitó cambios: las pistas retiradas siguen en el
catálogo para tooltip y documentación).

## Cambios

- **Hover fuera de filas y chips** (HOV-01): eliminados los cuatro
  `hover_fill` de la vista (antiguos 2216 opción del desplegable, 2484 fila del
  selector de carpeta, 2731-2735 ítem de navegación y 2956 fila de ajuste).
  `rg hover_fill src/settings_view.rs` no devuelve nada. Se conservan los
  rellenos de activo (`active_nav_fill`), selección (`is_highlight`) y foco
  (`focused_fill`). Los botones reales del selector y del popup tampoco tienen
  hover de fila.
- **Pistas visibles recortadas a 3** (TXT-02): política en
  `VISIBLE_HINTS`/`visible_hint` (settings_view.rs:1085-1090), aplicada en
  `row_with_text`. El resto de pistas del catálogo no se pinta bajo el título.
- **↑/↓ saltan filas informativas**: `nearest_interactive_row`
  (settings_view.rs:2921) sustituye al vecino crudo en `row_element`
  (2950-2954). Solo destinos enfocables (habilitados y no `Static`).
- **Fila de atajos solo si hace falta**: `shortcut_needs_attention`
  (1518) decide con datos de las preferencias (algún campo vacío o
  `preferences::find_conflicts` no vacío); la fila `registro` se empuja solo
  entonces (1543). Se retiró la fila info `atajos-estado` de General, que solo
  duplicaba ese estado; queda la contextual en Atajos.
- **«General»**: añadido a `is_language_neutral` (3813) con comentario; es la
  misma palabra en ES y EN. No se añadió ninguna otra excepción.
- **Filas informativas**: siguen sin `focusable` (solo las interactivas lo
  reciben) y ahora hay prueba de render que lo asegura por sección.

## Las 3 pistas que quedan y por qué

1. `autoguardado` (solo cuando no hay carpeta): el valor es un interruptor sin
   texto; sin la pista, apagado parece un fallo y no «falta elegir carpeta».
2. `vista-previa-plantilla`: el valor es un nombre; la pista aclara que es un
   ejemplo y que no escribe nada.
3. `confirmar`: acción destructiva; aclara que borra solo lo previsualizado.

Regla aplicada: renombrar antes que explicar; el resto de información vive en
el valor a la derecha o en el tooltip (`detail`).

## Pruebas

- `cargo test --locked settings_view`: **50 passed, 0 failed**.
- `cargo test --locked`: **720 passed, 0 failed, 3 ignored**.
- `rustfmt --edition 2024 --check src/settings_view.rs`: OK.
- Nuevas: `arrow_navigation_skips_informative_rows`,
  `the_shortcut_status_row_only_appears_when_a_shortcut_needs_attention`,
  `rows_and_nav_items_keep_their_fill_under_the_pointer`,
  `informative_rows_are_not_focusable_nor_tabbed`.
- La prueba de hover se validó de verdad: al reintroducir temporalmente
  `hover_fill` en la fila falló (`hover` 1.0 ≠ 0.0) y volvió a verde al
  retirarlo.
- Ajustadas las pruebas que asumían pistas o filas retiradas (catálogo de
  pistas, cambio de idioma, estado de atajos, filas por sección).

## Pendiente / contrato con el anfitrión

- `RuntimeStatus` solo lleva `hotkey_status: String`; la vista no lo parsea.
  Para avisar de un rechazo de Windows **sin** conflicto local, el anfitrión
  debe exponer un booleano estructurado (p. ej.
  `hotkey_registration_failed: bool`, calculado en `ui.rs` desde
  `Registration::Refused`). Hoy la fila se decide con los datos locales
  (valores vacíos o duplicados) y se documenta el hueco.
- La apertura hacia arriba del popup y la interacción real siguen siendo
  validación manual del usuario (DROP-01), fuera de esta tarea.
