# GAL-FIT-01 — Galería: la ventana se deriva del contenido (REV-05)

Fecha: 2026-12-09. Worker: sesión `ses_da7355e3fffe0AAiBtUh67RFve`, tarea
GAL-FIT-01. Único archivo de código escrito: `src/gallery.rs` (más este
informe). No se tocó registro, preferencias reales, release ni instalador.

## Tamaño anterior → nuevo

| Constante | Antes | Ahora |
|---|---|---|
| `WINDOW_SIZE` | 610×230 pt | **560×266 pt** |
| `WINDOW_MIN_SIZE` | 600×210 pt | **560×266 pt** (= tamaño) |

La ventana no es redimensionable (`resizable: false`), así que el mínimo deja
de ser una medida menor que recorta: es el propio tamaño derivado.

## Cálculo

Layout de `view`: tarjeta exterior con padding `CARD_PAD`=10 y `SECTION_GAP`=8
entre cabecera, toolbar y cuerpo; `HEADER_HEIGHT`=30, `TOOLBAR_HEIGHT`=30;
celda `CARD_WIDTH`×`CARD_HEIGHT` = 168×164; `GRID_GAP`=12;
`GRID_MARGIN`=6 (anillo de foco + `scroll_margin`); `GRID_SCROLLBAR_WIDTH`=12;
`WINDOW_COLUMNS`=3 (las mismas columnas que mostraba 610).

- Ancho = 2·10 + 3·168 + 2·12 + 12 = **560**.
- Alto = 2·10 + 30 + 30 + 2·8 + 164 + 6 = **266**.
- Cuerpo visible = 266 − 20 − 16 − 60 = **170 pt** ≥ 164 + 6. Antes: 230 − 96 =
  **134 pt**, 30 pt menos que la tarjeta, que recortaba el pie.

## Prueba de no recorte

`derived_window_fits_a_full_card_with_metadata_and_drag_at_every_scale`
(tests de `gallery`), en 100 %, 150 % y 175 %:

- Aritmética: cuerpo ≥ tarjeta + margen y `grid_columns(560) == 3`.
- Árbol headless: cabecera termina antes de la toolbar, toolbar antes del
  cuerpo y el último botón de la toolbar cabe en el ancho.
- La tarjeta `gallery-item-1` queda dentro de `gallery-scroll`, y
  `visible == rect` para tarjeta, drag-out y texto de metadatos (sin recorte de
  ancestros); los metadatos no se truncan y drag-out y metadatos caen dentro de
  la tarjeta.

## Verificación ejecutada

- `cargo test --locked gallery`: **17 passed, 0 failed** (las 16 anteriores +
  la nueva; 730 filtradas).
- `cargo test --locked`: **744 passed, 1 failed, 3 ignored**. El único fallo
  es ajeno a `gallery.rs`: `ui::tests::own_windows_measure_the_expected_client_at_175_percent`
  (`src/ui.rs:3739-3740`) sigue esperando `(1068, 403)` y ahora mide
  `(980, 466)`.

## Pendiente / contrato para el dueño de `ui.rs`

- No puedo editar `src/ui.rs` (un solo escritor por archivo). El cambio
  necesario es una línea: en la prueba citada, sustituir `(1068, 403)` por
  `(980, 466)` (560·1,75 = 980; 266·1,75 = 465,5 → 466). El resto de pruebas
  de `ui.rs` que usan `gallery::WINDOW_SIZE`/`WINDOW_MIN_SIZE` ya son
  simbólicas y pasan.
- Validación visual real pendiente del usuario: CAP-00 se tomó a ~644×437 pt,
  así que el tamaño nuevo no está confirmado en pantalla; la prueba cubre
  aritmética y árbol headless, no la apariencia.

## Enjambre

- Workers activos: solo este worker (GAL-FIT-01) sobre `src/gallery.rs`; el
  coordinador conserva planificación, compilación, verificación y consolidación.
  No tengo canal peer-to-peer ni sessionID de otros workers.
- Queda pendiente la integración en `ui.rs` y la validación visual del usuario.
