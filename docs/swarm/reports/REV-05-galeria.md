# REV-05 — Galería: revisión a fondo

Fecha: 2026-12-09. Revisión read-only de `src/gallery.rs`, `src/panel_thumbs.rs`
y su integración en `src/ui.rs`. No se editó código: este informe es el único
archivo escrito. Sin ejecución en vivo ni medición de rects en runtime.

Etiquetas: **comprobado** = se deduce del código o de una prueba ejecutada;
**sospecha** = requiere reproducción en vivo, no ejecutada aquí.

## Verificación ejecutada

`cargo test --locked gallery` → **16 passed, 0 failed** (718 filtradas): las 15
pruebas de `gallery` y `ui::tests::a_capture_shows_the_toast_instead_of_the_gallery`.
No se relanzó la suite completa (línea base del encargo: 731/0/3).

## Hallazgos

### 1. Importante · Comprobado (cálculo de layout) · La tarjeta no cabe a 610×230: metadatos y drag-out quedan fuera

Evidencia: `src/gallery.rs:49` (610×230), `:56-58` (padding 10, header 30,
toolbar 30), `:47` (tarjeta 164), `:1042-1064`, `:1016-1038` y `:655`
(`resizable: false`). Cálculo: 230 − 20 − 16 − 60 = **134 pt** de cuerpo frente
a 164 de tarjeta; el pie (metadatos y `render_drag`, `:1112-1122`) empieza en
~135 y queda oculto. En el mínimo 600×210 el cuerpo es 114. La captura real
CAP-00 se tomó a ~644×437 pt, así que 610×230 no está validado visualmente.
Arreglo: `WINDOW_SIZE` ≥ (610, 260) y ajustar el mínimo; o reducir
`THUMB_HEIGHT`/`CARD_HEIGHT`; o hacer la ventana redimensionable.

### 2. Importante · Sospecha · El foco por teclado puede perderse al saltar a filas virtuales no montadas

Evidencia: `src/gallery.rs:1279-1280` usa `tx.focus(...)` y luego
`tx.scroll_into_view(...)`. Rune documenta `focus_when_shown` para «a card that
comes in with the next build» (`rune/src/el/tx/focus.rs:52-58`) y `Tx::focus`
solo resuelve contra nodos ya mostrados (`runtime/input/focus/sync.rs`);
`virtual_grid` solo monta las filas del viewport más overscan. Al bajar con
flechas de la última fila montada a la siguiente, el foco puede perderse.
Arreglo: `tx.focus_when_shown(item_key(target_id), true)`.

### 3. Menor · Comprobado (lógica) · Enter abre la tarjeta enfocada, pero la toolbar abre otra

Evidencia: `src/gallery.rs:821` (`target_id()`), `:835-840` (botón Abrir usa
`target`) y `:1215-1217` (Enter usa el `id` de la tarjeta). `target_id`
(`:537-547`) prioriza el ancla de selección; tras moverse con flechas sin Shift
la selección y el ancla no cambian, así que Enter y el botón difieren.
Arreglo: que Enter use `s.target_id()` (o que las flechas actualicen
selección/ancla) y unificar la ayuda.

### 4. Menor · Comprobado (código) · `THUMB_MAX_PX = 224` limita a escala 2.0 y contradice a `panel_thumbs`

Evidencia: `src/gallery.rs:39` y `:1340-1343` (clamp 0.25..2.0);
`src/panel_thumbs.rs:42-47` permite 112×3 = 336 px. A 300 % la tarjeta pide
336 px y recibe 224 (borrosa). La matriz solo cubre 1.0/1.5/1.75
(`src/gallery.rs:1693`), no 2.0–3.0.
Arreglo: subir `THUMB_MAX_PX` a 336 (o bajar el de `panel_thumbs` y
documentarlo) y añadir 2.0/3.0 a la matriz.

### 5. Importante · Comprobado (código) · El tope de 48 del LRU se desborda con «seleccionar todo»

Evidencia: `src/gallery.rs:397-411` (`evict_lru` no desaloja visibles ni
seleccionadas), `:299-303` (`wanted` = visibles ∪ seleccionadas) y `:419-422`
(`select_all`). Con Ctrl+A cada tarjeta que entra en pantalla se decodifica y
nunca se desaloja; un `set_items` o cambio de escala pide N de golpe. A 224 px
son ~200 KB cada una: 1000 capturas ≈ 200 MB retenidos hasta cambiar selección.
Arreglo: proteger visibles y solo las seleccionadas más recientes; acotar
`wanted` a `MAX_CACHED_THUMBS`; evictar al limpiar la selección.

### 6. Menor · Comprobado (código) · `set_items` descarta el prefetch del LRU

Evidencia: `src/gallery.rs:261-266` incrementa `items_generation`;
`:277-303` reconstruye `wanted` solo con visibles/seleccionadas y descarta el
resto de `old` (`:340-347`). Cualquier `sync_gallery` (captura nueva, sesión,
historial) poda la caché a lo visible y obliga a recodificar al hacer scroll.
Arreglo: conservar entradas válidas `(id, ruta, escala)` hasta llenar el tope y
evictar por LRU después.

### 7. Menor · Comprobado (código) · Acciones descartadas en silencio mientras `busy`

Evidencia: `src/ui.rs:1575-1578` retorna antes del `match`, también para
`Action::Close` (`:1647-1650`), aunque la X de la cabecera sí cierra. El
usuario pulsa y no ocurre nada. Arreglo: dejar pasar siempre Close; para el
resto, deshabilitar la toolbar o publicar «espera a que termine…».

### 8. Menor · Comprobado (código) · El estado vacío no es alcanzable en producción

Evidencia: `src/ui.rs:1434-1435` oculta la galería cuando el lote queda vacío y
`:1443-1445` no la abre con 0 capturas; `src/gallery.rs:986` solo se ve en
demo/pruebas. Al quitar la última captura la ventana desaparece sin mensaje.
Arreglo: mantener la ventana con el estado vacío (quitar el hide) o eliminar el
estado vacío como código muerto.

## Verificado correcto

- Caché acotada y recarga al hacer scroll en el caso normal:
  `thumbnail_cache_is_bounded_and_reloads_a_scrolled_card`
  (`src/gallery.rs:1596`) y `poll` idempotente (`:277-284`, `:631-634`;
  prueba `:1613`).
- Selección simple/Ctrl/Shift, orden visible, ids estables en todas las
  acciones y drag copy-only con rutas reales (ñ/图片): pruebas de `gallery`.
- Quitar del lote es seguro: `src/batch.rs:126-134` solo hace `items.retain`,
  sin E/S; sus pruebas (`:813-885`) cubren orden, desconocidos, vacío y sesión.
  Los leases viven solo en `history_runtime.rs` (sin llamadores fuera), así
  que la acción no toca archivos con lease.
- Las dos vías de cierre (X con `tx.close_window`; toolbar con `Action::Close`
  → `gallery.hide`) ocultan la ventana keep_running (`src/ui.rs:3248-3259`,
  `.windowless()`), reabrible con `show()`.

## No verificado / límites

- Sin ejecución en vivo: interacción real (ratón, teclado, OLE) y arrastre a
  otra aplicación no probados; la evidencia de drag es headless.
- Sin medición de rects en runtime para el recorte del punto 1.
- Escalas 2.0–3.0 no ejercitadas.
- No se tocó registro, preferencias reales, release ni instalador.
