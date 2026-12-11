# TIPS-TOOLTIPS-01 · Consejos de atajos y tooltips accesibles de panel/galería

Fecha: 2026-12-10 · Escritor único de `src/settings_view.rs`, `src/settings_texts.rs`,
`src/i18n.rs`, `src/panel_view.rs` y `src/gallery.rs`. No se tocó `src/settings.rs`,
`src/ui.rs`, el registro de Windows ni las preferencias reales. Sin release ni instalador.

## Cambios

### src/settings_texts.rs
- `:536` nuevo `TipText` (clave + línea ES/EN) para consejos estáticos que no son ajustes.
- `:559` `TIPS` con los cuatro consejos del apartado de atajos, ordenados por clave:
  copiar/pegar con Ctrl+V, arrastrar desde la galería, dónde se guardan las capturas y
  los avisos de sesión que se apilan.
- `:623` `tip(key, lang)` con búsqueda binaria y `None` si falta.
- `:903` y `:944` pruebas: orden, paridad ES/EN, una sola línea, sin tokens técnicos y búsqueda.

### src/settings_view.rs
- `:520` `Model::tips`: consejos ya resueltos al idioma. No son filas: no tienen control,
  clave de fila, foco ni hover.
- `:568` el filtro de búsqueda también criba los consejos.
- `:1781` solo `Section::Capturas` (visible como «Atajos de teclado») llena los consejos;
  los demás apartados los dejan vacíos.
- `:2430` `tips_block`: bloque estático con clave `ajustes-atajos-consejos` y una línea por
  consejo (`ajustes-atajos-consejos-1..4`), sin tarjeta, título, subtítulo ni acción. Cada
  línea se trunca a una línea y lleva su texto íntegro como ayuda.
- `:3197` prueba de los cuatro consejos en ES y EN, sin entrar en el modelo de filas.
- `:3222` prueba de render: bloque y líneas no enfocables, texto presente y **sin hover**
  al mover el puntero. El guardián `no_section_or_row_without_an_interactive_control_comes_back`
  sigue en verde porque los consejos no son filas ni tarjetas.

### src/panel_view.rs
- `:131` `chip` recibe `tooltip`: el texto visible sigue corto, pero `label` (nombre
  accesible) y `help` (tooltip) llevan la explicación completa.
- `:252` claves nuevas del catálogo para los controles menos obvios: arrastrar, modos,
  combinar, fijar, guardar todo, sesión y disposiciones.
- `:644` el título arrastrable (`panel-drag-title`) explica la zona de arrastre con ayuda.
- Chips de modo y disposición: tooltip propio en cada uno (región, ventana, monitor,
  principal, escritorio; vertical, horizontal, cuadrícula).
- Botones por icono de modos, combinar, fijar, guardar y sesión (iniciar/finalizar) usan
  sus claves ES/EN; los chips siguen siendo enfocables.
- `:1953` y `:2024` pruebas: en ES y EN la etiqueta accesible y el tooltip coinciden con el
  catálogo, y los chips conservan el foco de teclado.

### src/gallery.rs
- `:215` campo `language` (español por defecto), `:272` `set_language` y `language()`.
- Tooltips y etiquetas de control pasan por `i18n`: X de cabecera, toolbar completa
  (copiar imagen, copiar rutas, guardar selección, fijar, quitar, mover antes/después,
  seleccionar todo, limpiar selección, cerrar), pista de teclas, casilla de selección,
  miniatura y el asa de arrastre (`gallery.drag.label` con `{name}` y `gallery.drag.help`).
- `:2006` prueba: ambos idiomas, etiqueta y tooltip accesibles, arrastre y casilla enfocables.

### src/i18n.rs
- 18 claves `gallery.*` y 16 `panel.*` nuevas con ES/EN (los marcadores `{name}`/`{n}`
  coinciden en ambos idiomas). `:1258` prueba de que todas resuelven y difieren entre ES y EN.

## Notas
- Los consejos son un bloque de texto, no filas: se mantiene el guardián que prohíbe filas
  sin control interactivo y no hay hover de fila en Ajustes.
- La galería no recibe aún el idioma desde `ui.rs` (solo el tema): `set_language` está
  listo y probado, y el cableado de una línea queda para quien tenga `ui.rs`. El panel sí
  usa el idioma real de las preferencias.

## Verificación (2026-12-10)
- `cargo check --locked --tests`: **OK**, exit 0, sin errores (avisos `dead_code` preexistentes).
- `cargo test --locked`: **847 passed, 0 failed, 3 ignored** (850 ejecutadas; 8 pruebas nuevas).
- `cargo build --locked` debug: **OK**, exit 0, un intento, sin proceso en uso; 188 avisos
  `dead_code` preexistentes. `target\debug\capturador.exe`: **81 442 304 bytes**,
  LastWriteTime **2026-12-10 07:43:39**.
