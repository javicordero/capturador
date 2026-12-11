# W2 — Editor no destructivo: elipse, resaltador y texto bitmap

Fecha: 2026-12-08
Alcance: **solo** `src/edit_engine.rs` y `src/editor.rs`.
No se modificaron `main.rs`, `Cargo.toml`, `ui.rs`, `view.rs` ni otros módulos.
Sin dependencias nuevas, sin red, sin GUI. Recorte, rotación, rectángulo, flecha,
trazo, redacción, deshacer/rehacer y la exportación `render_png` + `create_new`
se mantienen y siguen cubiertos por sus pruebas.

---

## 1. API exacta (motor, `crate::edit_engine`)

### Constantes nuevas

```rust
pub const HIGHLIGHT_ALPHA: u8 = 96;        // alfa por defecto del rotulador
pub const MAX_HIGHLIGHT_ALPHA: u8 = 160;   // techo duro: el resaltado nunca es opaco
pub const MAX_TEXT_SCALE: u32 = 16;
pub const MAX_TEXT_CHARS: usize = 512;
pub const FONT_GLYPH_WIDTH: u32 = 5;       // fuente bitmap embebida
pub const FONT_GLYPH_HEIGHT: u32 = 7;
pub const FONT_ADVANCE: u32 = 6;           // 5 + 1 columna de separación
pub const FONT_LINE_HEIGHT: u32 = 8;       // 7 + 1 fila de separación
```

### `enum Annotation` (variantes nuevas y constructores)

```rust
pub enum Annotation {
    Rectangle { rect: Rect, color: Color, stroke_width: u32 },
    Ellipse   { rect: Rect, color: Color, stroke_width: u32, fill: Option<Color> },
    Arrow     { start: Point, end: Point, color: Color, stroke_width: u32 },
    Stroke    { points: Vec<Point>, color: Color, stroke_width: u32 },
    Highlight { rect: Rect, color: Color },
    Text      { position: Point, text: String, color: Color, scale: u32 },
}
```

Constructores nuevos (los existentes no cambian):

```rust
impl Annotation {
    pub fn ellipse(rect: Rect, color: Color, stroke_width: u32) -> Self;              // solo contorno
    pub fn ellipse_filled(rect: Rect, color: Color, stroke_width: u32,
                          fill: Color) -> Self;                                      // contorno + relleno
    pub fn highlight(rect: Rect, color: Color) -> Self;
    pub fn text(position: Point, text: impl Into<String>, color: Color,
                scale: u32) -> Self;
}
```

Detalles contractuales:

- **Elipse**: inscrita en `rect`. Centro geométrico
  `(x + width/2, y + height/2)`, semiejes `width/2`, `height/2`. Un píxel está
  dentro si el centro del píxel (`esquina + 0.5`) cumple
  `(dx/rx)^2 + (dy/ry)^2 <= 1`. El contorno es la banda entre la elipse
  ampliada y la reducida en `stroke_width/2`. El relleno se dibuja primero
  (admite alfa; alfa 0 = sin efecto) y el contorno encima. Caja de iteración
  recortada al lienzo antes de convertir/recorrer: `u32::MAX` no desborda ni
  recorre miles de millones de píxeles.
- **Resaltador**: relleno por *source-over* del rectángulo intersectado con el
  lienzo. `Annotation::highlight` conserva el RGB y fuerza alfa: color opaco
  (`a == 255`) → `HIGHLIGHT_ALPHA` (96); otro valor → `clamp(1, MAX_HIGHLIGHT_ALPHA)`.
  La validación de `apply` rechaza `a == 0` y `a > 160`, de modo que una
  variante construida a mano tampoco puede quedar opaca. No es redacción.
- **Texto**: ancla `position` = esquina superior izquierda de la primera celda
  de glifo. `scale` multiplica ambos ejes, válido `1..=16`. `\n` salta de
  línea (alto 8 × escala), `\r` se ignora; cualquier otro carácter sin glifo
  (incluidos `\t` y controles) se rasteriza como `'?'`. Máximo 512 caracteres
  Unicode (`chars()`), texto vacío rechazado. Se compone con el mismo
  *source-over* que el resto (color con alfa funciona).
- `pub fn text_pixel_extent(text: &str, scale: u32) -> Option<(u32, u32)>`:
  extensión en píxeles con el mismo layout que el rasterizador
  (`None` si texto vacío o escala inválida). Útil para posicionar/clipar antes
  de aplicar.
- `validate_annotation` rechaza: elipse/rectángulo vacíos, `stroke_width == 0`,
  resaltado con alfa fuera de rango, texto vacío, escala fuera de rango y texto
  demasiado largo. `apply` valida **antes** de tocar el log y sigue sin limpiar
  redo si la operación falla.

### Fuente bitmap embebida

`GLYPHS: &[(char, [u8; 7])]` en `edit_engine.rs`, 5 × 7, un byte por fila
(bit 4 = columna izquierda). Glifos incluidos:

- ASCII imprimible 32..=126 (95 glifos).
- Españoles habituales: `á é í ó ú ü ñ Á É Í Ó Ú Ü Ñ ¿ ¡`.

Fallback documentado: `'?'`. **No** es tipografía vectorial ni usa la fuente del
sistema: es una cara fija, sin *shaping*, sin antialias y sin cursivas/negritas.
No hay `€`, `«»`, `º`, `ª` ni otros idiomas; cualquier otro punto de código cae
al fallback.

### Operaciones

No se añadió ninguna variante a `EditOperation`: todas las herramientas viajan
como `EditOperation::Annotate(Annotation::...)`, por lo que el log, el hash, el
undo/redo y la serialización futura no cambian. `EditOperation` sigue
derivando `Clone, Debug, PartialEq, Eq, Hash`; `Annotation::Text` usa `String`.

---

## 2. Editor (`crate::editor`): herramientas, botones y claves

`enum Tool` ahora:

```rust
pub enum Tool { Crop, #[default] Rectangle, Ellipse, Arrow, Stroke,
                Highlight, Text, Redact }
```

Métodos nuevos:

```rust
impl Editor {
    pub fn set_text(&mut self, text: impl Into<String>); // trunca a MAX_TEXT_CHARS, caret al final
    pub fn text(&self) -> &str;
    pub fn set_text_scale(&mut self, scale: u32);        // clamp 1..=MAX_TEXT_SCALE
    pub fn text_scale(&self) -> u32;
    pub fn cycle_text_scale(&mut self);                  // 1 → 2 → 3 → 4 → 6 → 8 → 1
    pub fn set_ellipse_fill(&mut self, enabled: bool);
    pub fn ellipse_fill(&self) -> bool;
    pub fn toggle_ellipse_fill(&mut self);
}
```

Estado nuevo de `Editor`: `text_edit: TextEdit` (campo de texto Rune),
`text_scale: u32` (por defecto 3) y `ellipse_fill: bool` (por defecto `false`).

### Gestos

| Herramienta | Gesto | Resultado |
|---|---|---|
| Elipse | arrastre | `Annotation::ellipse` (o `ellipse_filled` si el toggle está activo, relleno `ELLIPSE_FILL_ALPHA = 64`) con el color/ancho actuales |
| Resaltador | arrastre | `Annotation::highlight(rect, color.with_alpha(HIGHLIGHT_ALPHA))`; mensaje «alfa compuesto, no opaco» |
| Texto | **clic** | ancla en el punto pulsado, escala = `text_scale` configurada |
| Texto | **arrastre vertical** | ancla en el punto de pulsación; escala = `round(|Δy| / 8)` limitada a `1..=16` (Δy < 8 usa la escala configurada) |

El texto vacío no crea operación y deja un mensaje explícito. El resto de gestos
(recorte, rectángulo, flecha, trazo, redacción) no cambia.

### Controles nuevos en la vista y sus claves (`El::key`)

- `editor-tool-ellipse` — botón «Elipse».
- `editor-tool-highlight` — botón «Resaltador».
- `editor-tool-text` — botón «Texto».
- `editor-ellipse-fill` — alterna «Elipse sin relleno» / «Elipse con relleno».
- `editor-text-input` — campo de texto de la anotación
  (`rune::text_input` + `TextEdit`, `single_line`, `max_len(512)`, `on_edit`
  enlaza a `Editor::text_edit`).
- `editor-text-field` — contenedor del campo (fondo/medida).
- `editor-text-scale` — botón «Texto ×N» que cicla la escala por defecto.

Se mantienen todas las claves previas (`editor-tool-*`, `editor-rotate-*`,
`editor-color-*`, `editor-stroke-width`, `editor-undo`, `editor-redo`,
`editor-export-png`, `editor-canvas`, `editor-operations`, `editor-status`).
`operation_description` describe las tres anotaciones nuevas (la vista previa del
panel lateral).

La exportación no cambia: `rendered_png_bytes` → `render_png()`;
`export_rendered_to`/`request_export` escriben con `save_rendered_png`
(`create_new`), nunca el original, y la vista sigue mostrando el render cacheado.

---

## 3. Pruebas ejecutadas

Comandos (PowerShell, `$env:PATH="$env:USERPROFILE\.cargo\bin;$env:PATH"`):

```
cargo check --locked                  → EXIT=0
cargo test --locked edit_engine::     → 28 passed; 0 failed; 322 filtered out
cargo test --locked editor::          → 14 passed; 0 failed; 336 filtered out
```

No se ejecutó la suite completa, `cargo build` ni ninguna GUI (por instrucción).

### Pruebas nuevas en `edit_engine::`

1. `ellipse_outline_and_translucent_fill_have_expected_pixels` — píxel a píxel
   contorno (banda), hueco central, esquinas fuera, relleno azul α128 sobre
   blanco = `[127,127,255,255]`, original intacto, elipse degenerada/fuera del
   lienzo segura y `stroke_width = u32::MAX` recortado.
2. `highlight_is_translucent_source_over_and_never_opaque` — amarillo sobre
   blanco = `[255,255,159,255]`, fuera del rect sin tocar, alfa máximo sigue
   mezclando, y redacción posterior tapa el resaltado con negro real.
3. `text_bitmap_renders_expected_pixels_scales_and_alpha` — píxeles exactos de
   `'A'` a escala 1, bloques a escala 2, color con alfa (`[128,128,128,255]`),
   original intacto.
4. `text_handles_newlines_spanish_glyphs_and_unknown_fallback` — segunda línea
   en `y = 8`, hueco entre líneas, `ñ` ≠ `n` ≠ `?`, `á` ≠ `a`, `¿` ≠ `?`,
   `€`/`\t` = fallback `'?'`, `text_pixel_extent`.
5. `invalid_highlight_and_text_operations_are_rejected_without_side_effects` —
   alfa opaco/0/>techo, rect vacío, texto vacío, escala 0/>16 y texto >512 se
   rechazan sin tocar historial; valores máximos aceptados; posiciones
   `i32::MIN/MAX` y `(-3,-3)` se recortan sin pánico.
6. `mixed_new_operations_undo_redo_restore_exact_views_and_original` — secuencia
   mixta recorte → giro → elipse → elipse rellena → resaltador → texto →
   redacción; undo/redo comparan **cada** vista intermedia exacta; RGBA y PNG
   originales intactos; PNG renderizado decodifica con las dimensiones del
   render (no las del original).

### Pruebas nuevas en `editor::`

- `ellipse_highlight_and_text_tools_apply_expected_annotations` — gestos
  sintéticos en coordenadas de origen: rect de elipse, resaltador con
  `color.a == 96`, texto por clic (posición + escala configurada) y por arrastre
  (Δy 24 → escala 3), toggle de relleno (alfa 64).
- `empty_text_gesture_is_ignored_with_an_explicit_message`.
- `text_state_is_bounded_and_scale_button_cycles` — truncado a 512, clamp de
  escala, ciclo 3 → 4 → … → 3.
- `new_annotations_export_render_and_undo_redo_mixed_in_editor` — 4 operaciones
  nuevas mezcladas, vista previa del panel, export decodificado 16×16, redacción
  opaca, undo total = bytes PNG originales, redo total = bytes exactos editados.
- `exported_rendered_png_has_rendered_dimensions_and_never_replaces_files` —
  recorte+giro (8×6 → 4×5) con elipse/resaltador/texto, PNG exportado decodifica
  4×5, original 8×6, segundo export al mismo destino falla con «No se
  sobrescribe» y no altera el archivo.
- `default_spec_and_visible_actions_are_headless` amplía la lista con
  `editor-tool-ellipse`, `editor-tool-highlight`, `editor-tool-text`,
  `editor-text-input`, `editor-text-scale`, `editor-ellipse-fill`.

Toda la cobertura es headless y sintética; ninguna prueba crea ventanas reales.

---

## 4. Límites y decisiones documentadas

- **Fuente**: 5 × 7 fija, ASCII 32..=126 + 14 caracteres españoles; fallback
  `'?'`. Sin fuentes del sistema, sin TTF, sin vectorización, sin kerning
  (avance fijo 6 × escala) ni antialias. No promete calidad tipográfica.
- **Texto**: escala 1..=16, ≤ 512 caracteres, una operación por gesto (no hay
  edición de texto ya aplicado dentro del documento: undo/redo sí).
- **Resaltador**: alfa se limita a 160 y por defecto es 96; el constructor
  convierte colores opacos. No es redacción: los píxeles subyacentes se mezclan
  y siguen siendo recuperables del original/documento hasta exportar.
- **Elipse**: el contorno es simétrico respecto a la elipse nominal (banda de
  `stroke/2` interior y exterior); con rectángulos de 1–2 px y `stroke_width`
  enorme la banda cubre todo el lienzo. Relleno opcional con alfa libre (0 = sin
  efecto).
- **Memoria**: no se añaden buffers por anotación; elipses/resaltados iteran
  únicamente la intersección recortada con el canvas; el texto itera
  `glifos × 35 × escala²` con escala acotada a 16 (≤ ~9 k operaciones por
  glifo). Se respetan `MemoryLimits` existentes porque el raster de salida no
  crece con estas anotaciones.
- **Coordenadas**: rects de anotación solo requieren ser no vacíos (igual que
  rectángulo/redacción); el dibujo recorta al lienzo. Elipse y texto manejan
  `u32::MAX` / `i32::MIN/MAX` sin desbordar.
- **Texto por arrastre**: se ignora el ancho del arrastre; el texto puede
  sobresalir por la derecha y se recorta (no hay auto-ajuste).

---

## 5. Notas de integración para `ui.rs` / `view.rs`

- No se requiere ningún cambio: `ui.rs` abre el editor vía
  `editor_runtime::app()` / `Editor::default` y no enumera `Tool`; `view.rs` no
  referencia claves del editor. Grep comprobado: no hay `match` exhaustivo sobre
  `Tool` ni sobre `Annotation` fuera de `editor.rs`.
- Si en el futuro `ui.rs` expone atajos o un selector de herramientas, `Tool`
  añade `Ellipse`, `Highlight` y `Text`; los botones/claves están listados
  arriba para enlazar acciones.
- Para texto personalizado (i18n, ajustes o dictado) usar
  `Editor::set_text(...)` antes del gesto; el campo `editor-text-input` ya
  permite escribirlo en la propia ventana. `set_text_scale`/`set_ellipse_fill`
  permiten fijar valores sin depender de los botones.
- `apply_loaded_document` sigue sin resetear herramienta/color/texto (solo el
  gesto transitorio), comportamiento previo; si el hub quiere un editor «limpio»
  por captura, basta un `Editor::default()` o `set_text("")`.
- `operation_preview` ahora incluye descripciones de elipse, resaltador y texto;
  cualquier consumidor que muestre la lista no necesita cambios.
- La exclusión de captura, ventana y exportación (`editor_runtime`) no se tocó.

---

## 6. Pendiente / no verificado

- No se ejecutó la GUI ni se validó visualmente el campo de texto Rune
  (`text_input`) en una ventana real; solo se comprueba que la vista headless
  construye y localiza las claves.
- No se ejecutó la suite completa del proyecto ni `cargo build` (fuera de
  alcance por instrucción).
- La legibilidad estética de la fuente 5 × 7 es una decisión de producto;
  cualquier ampliación de glifos debe añadirse a `GLYPHS` y a la lista
  documentada.

## 7. Addendum — interferencia externa en la verificación final

La última ejecución verde de este trabajo fue:

```
cargo test --locked edit_engine::   → 28 passed
cargo test --locked editor::        → 14 passed
cargo check --locked                → EXIT=0
```

Posteriormente, y sin tocar este agente más que sus dos archivos, el
`cargo check --locked` empezó a fallar con errores **exclusivamente** en
`src/pin.rs` y `src/pin_runtime.rs` (módulos de otro trabajo, en edición
concurrente):

```
error[E0592]: duplicate definitions with name `nudge_once`   (src/pin.rs)
error[E0034]: multiple applicable items in scope             (src/pin.rs)
error[E0063]: missing fields `opacity`, `window` and `zoom`  (src/pin_runtime.rs)
```

`src/pin.rs` cambió de fecha de modificación entre reintentos
(10:32:28 → 10:33:47) y los errores no mencionan `edit_engine.rs` ni
`editor.rs`. No se modificó ningún archivo fuera del alcance para corregirlo:
es un bloqueo del agente paralelo que debe resolver su dueño. Cuando esa
edición concurrente esté completa, basta repetir los tres comandos de arriba.

