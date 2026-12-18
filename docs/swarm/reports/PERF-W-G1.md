# PERF-W-G1 · Galería: selección una vez por frame, can_move sin clones, memo de tarjetas y trabajo oculto

- **Fecha:** 2026-12-12
- **Alcance:** solo `src/gallery.rs` y `src/gallery/` (`selection.rs`,
  `thumbnails.rs`, `view.rs`). No se tocó ningún otro archivo.
- **Estado:** cambios y pruebas en el árbol de trabajo; **sin commit ni push**.
- **Regla de cifras:** no se presentan mediciones como resultado. El A/B
  centralizado lo hará otra ola. El humo del banco de este informe es solo
  «indicativo».

## 1. Cambios

### 1.1 Eliminar el trabajo de la galería oculta (`thumbnails.rs`)

- **`src/gallery/thumbnails.rs:78`** (`sync_thumbnails`): si
  `cache_limit() == 0` (galería oculta; `MAX_COLD_THUMBS = 0`) se vacían
  `thumbnails` y `used` y se sale **antes** de construir el `BTreeSet` de ids,
  clonar la selección y aplicar los `retain` de selección/visibilidad/ancla.
  Antes ese trabajo se pagaba en cada `set_items` aunque la ventana nunca se
  abriera (PERF-A3 P1).
- **`prune_pending`** (`src/gallery.rs:90`): marca que la reconciliación de
  selección/visibilidad/ancla quedó aplazada. Se limpia en la siguiente
  sincronización visible (`thumbnails.rs:88`).
- **`src/gallery/selection.rs:37`** (`is_selected`): mientras
  `prune_pending` esté activo filtra ids que ya no están en el lote, para que
  lo observable por la API pública sea idéntico a la poda inmediata anterior.
  `selected_ids`, `target_id` y `can_move` ya filtraban o comprobaban
  pertenencia por id, así que no cambian.
- **`src/gallery/thumbnails.rs:51`** (`set_items`): si la lista entrante es
  idéntica a la actual se sale sin incrementar `items_generation` y sin
  reconciliar nada. Así `sync_gallery` (que reenvía el lote en cada captura o
  acción) no provoca generación nueva ni re-decodificación cuando el lote no
  cambió (PERF-A3 S2). El llamador sigue llamando a `update` (archivo ajeno a
  esta tarea), pero el estado ya no hace trabajo.

### 1.2 `wanted_ids` sin ordenar todos los ítems (`thumbnails.rs:154`)

- Antes: `Vec` con todos los candidatos + `sort_by_key` O(n log n) + `take(48)`.
- Ahora (`thumbnails.rs:180-189`): se conserva el comparador
  (prioridad, recencia, id) pero, si hay más candidatos que hueco, se usa
  `select_nth_unstable_by(limit, …)` (partición lineal esperada) y
  `truncate(limit)`. Con «todo seleccionado» ya no se ordenan 5000 entradas
  para retener 48. El conjunto resultante es el mismo (desempate total por id).

### 1.3 `can_move` sin clonar el lote ni O(n·m) (`selection.rs:138`)

- `apply_move` solo intercambia un seleccionado con el no seleccionado
  adyacente que lo precede (antes) o lo sigue (después); el orden cambia
  exactamente cuando existe ese par. Ahora se recorre `items.windows(2)` con
  pertenencia sobre el `BTreeSet` ya guardado: **sin clonar `Vec<Item>`**, sin
  `item_ids` y en O(n·log m) en vez de O(n·m) (O(n²) con todo seleccionado).
- Se mantiene la semántica con ids repetidos (la pertenencia es por id).

### 1.4 Una sola `selected_ids()` por frame (`view.rs`)

- **`src/gallery/view.rs:198`**: `view` calcula `selected` una vez.
- `render_header` (`view.rs:239`) recibe solo la cuenta; `render_toolbar`
  (`view.rs:289`) recibe la rebanada y usa `target_id_in`
  (`selection.rs:158`) en lugar de `target_id`. `can_move` ya no reconstruye
  la selección.
- Las API públicas `selected_ids`, `target_id` y `can_move` se conservan;
  `target_id` pasa a delegar en `target_id_in`.

### 1.5 Memo por tarjeta de textos y claves (`view.rs:83-190`)

- `CardMemo` (`RefCell<HashMap<u64, CardTexts>>`) vive en `Gallery`
  (`gallery.rs:87`). Cada `CardTexts` guarda la **revisión** con la que se
  creó (ruta, fecha, dimensiones e idioma) y los textos/claves derivados:
  nombre, `item_key`, `toggle_key`, `drag_key`, claves de miniatura, etiqueta
  de miniatura, etiqueta/ayuda de arrastre, pie (`meta`) y las dos variantes de
  etiqueta accesible (seleccionada / no).
- `render_card` (`view.rs:497`) pide la entrada; si la revisión no coincide se
  rehace (`matches`), y el pie solo se recalcula al cambiar de minuto
  (`meta_bucket`), porque los umbrales de `relative_label` son múltiplos de
  60 s.
- Invalidación: `set_items` y `set_language` (`gallery.rs:144`) vacían el
  memo; además la comprobación de revisión cubre mutaciones directas de
  `items` (campo público). Tope `CARD_MEMO_CAP = 512` entradas para acotar
  memoria si se recorre un lote enorme.
- `render_thumb` (`view.rs:573`) y `render_drag` (`view.rs:648`) consumen el
  memo en vez de reformatear claves ni rehacer `i18n::trf`.

## 2. Pruebas

Todas en los módulos de prueba del propio código:

- `selection::tests::can_move_matches_apply_move_for_every_selection_subset`:
  oráculo con la implementación anterior (clonar + `apply_move` + comparar
  ids) para **todos** los subconjuntos de 5 ítems y también con ids repetidos.
- `selection::tests::can_move_with_the_whole_batch_selected_is_false`: 5000
  ítems todos seleccionados y un hueco posterior.
- `selection::tests::target_id_in_reuses_the_selection_and_matches_target_id`:
  ancla presente, ausente, fuera del lote y selección vacía.
- `thumbnails::tests::wanted_ids_selects_the_same_top_as_a_full_sort`:
  compara la partición con la versión anterior (puntuar, ordenar, cortar) con
  empates de recencia y con menos candidatos que hueco.
- `thumbnails::tests::hidden_set_items_skips_reconciliation_until_shown_again`:
  el aplazamiento no pierde la selección y `is_selected` no inventa ids.
- `thumbnails::tests::identical_set_items_keeps_the_generation_and_thumbnails`:
  misma generación, misma clave `synced` y mismas miniaturas.
- `view::tests::a_frame_rebuilds_the_selection_once`: contador de pruebas en
  `selected_ids`; un frame con selección lo llama **una** vez.
- `view::tests::card_memo_follows_item_revision_and_language`: detecta cambio
  de ruta sin `set_items` y se rehace tras cambiar de idioma.
- `view::tests::card_meta_is_rebuilt_only_when_the_minute_changes`.

Resultados ejecutados:

- `cargo test --locked gallery`: **35 pasadas, 0 fallos, 2 ignoradas**
  (los dos benchmarks de galería).
- `cargo test --locked`: **1058 pasadas, 0 fallos, 13 ignoradas**.
- `cargo check --locked --tests`: sin errores ni avisos.

## 3. Humo del banco (indicativo, no resultado)

Se ejecutó una vez `cargo test --release --locked -- --ignored --nocapture
--test-threads=1 perf_bench::gallery`: los dos bancos de galería terminan en
verde. **No se interpretan sus cifras**: además, como `set_items` ahora corta
cuando la lista es idéntica, el banco `gallery_set_items_hidden_visible` (que
pasa dos veces la misma lista) mide sobre todo esa comparación y ya no es
comparable con PERF-BASE-2; el A/B centralizado debe tenerlo en cuenta.

## 4. Riesgos

- **Poda aplazada:** con la galería oculta, `selected`/`visible`/`anchor`
  pueden conservar ids ausentes hasta mostrarse. `is_selected` los filtra y
  `selected_ids`/`target_id`/`can_move` ya los trataban por pertenencia, así
  que la API pública no cambia; el conjunto interno sí queda sucio de forma
  transitoria. Al mostrarse, la primera sincronización lo limpia.
- **Memo con `RefCell`:** la vista pasa a tener mutabilidad interior. `Gallery`
  sigue siendo `Send` (no se exige `Sync`; ya hay `RefCell` en `ui::State`).
  La clave de revisión es por id + campos del ítem + idioma; un cambio de
  metadatos por mutación directa también se detecta.
- **Coste del corte por igualdad:** comparar `Vec<Item>` es O(n) en el peor caso
  (listas iguales); con un lote que crece, la longitud difiere y sale antes. Es
  mucho menor que la reconciliación completa y evita generaciones falsas.
- **`select_nth_unstable_by`:** O(n) esperado, O(n²) en el peor caso teórico de
  la implementación de la std; el comparador es total y determinista.
- **Una `selected_ids` por frame:** depende de que `view` siga siendo el único
  punto que la pide; la prueba con contador lo fija.

## 5. Pendiente

- A/B centralizado de `gallery_frame_items` y del camino oculto de
  `set_items` en una ventana limpia; no hay cifras propias que presentar.
- `sync_gallery` (en `src/ui/gallery_actions.rs`, ajeno a esta tarea) todavía
  llama a `gallery.update` aunque `set_items` no haga nada: el repintado de la
  ventana sigue pidiéndose. Exponer un `bool` y usar `update_if` sería el paso
  siguiente en esa ola.
- El callback de clave del `virtual_grid` sigue formateando
  `gallery-item-{id}` por fila cuando Rune reconstruye sus claves; no estaba en
  el alcance asignado y no se tocó.
