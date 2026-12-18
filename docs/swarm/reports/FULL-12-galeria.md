# FULL-12 · Galería (revisión de solo lectura)

Fecha: 2026-12-09. Alcance: `src/gallery.rs` completo (2034 líneas), su
integración en `src/ui.rs`, y `src/batch.rs` / `src/panel_thumbs.rs` /
`docs/plan.md` como referencia. Único archivo escrito: este informe.

**No se ejecutó `cargo`, build, tests ni la app** (regla del encargo). Todo lo
etiquetado «Comprobado» se deduce del código y de la API de Rune en la revisión
`a32440d`; «Sospecha» necesita reproducción en vivo. No se tocó registro,
preferencias reales ni el portapapeles.

## Resumen

- No quedan restos de editor ni OCR en `gallery.rs`: ni variantes de `Action`,
  ni botones, ni textos, ni claves (`gallery-open`, `gallery-ocr`). La prueba
  dedicada lo cubre.
- La ventana derivada (560×266) y el no-recorte de la tarjeta están probados en
  headless a 100/150/175 %.
- Quedan tres problemas importantes: navegación de foco en filas virtuales no
  montadas, tope de miniaturas no acotado y elección de la imagen a pegar tras
  reordenar.
- El resto son incoherencias menores de estado, accesibilidad y cobertura.

## Hallazgos

### 1. Importante · Comprobado · El foco se pierde al navegar a filas virtuales no montadas

**Evidencia:** `src/gallery.rs:1259-1260` hace `tx.focus(item_key(target_id), true)`
y después `tx.scroll_into_view(item_key(target_id))`. Las flechas, Home y End
(`:1222-1233`) pueden apuntar a índices que aún no están montados por
`virtual_grid` (`:1016-1022`). En Rune, `Tx::focus` solo enfoca un elemento que
ya se muestra y `focus_when_shown` existe justamente para «a card that comes in
with the next build» (`crates/rune/src/el/tx/focus.rs:43-60`). La petición de
scroll se resuelve después del commit (`runtime/frame.rs:490` y `:499-501`),
mientras el foco se resuelve dentro de él (`runtime/commit.rs:724-730`); si el
objetivo no está montado, la petición `Focus` se descarta y el foco se queda en
la tarjeta anterior.

**Impacto:** al cruzar el borde de la ventana montada (con overscan), la flecha
desplaza la vista pero el foco no avanza; el siguiente evento puede caer en una
tarjeta desmontada. La navegación por teclado se bloquea en lotes grandes.

**Propuesta:** usar `tx.focus_when_shown(item_key(target_id), true)` y añadir
una prueba con `Runtime::key` sobre un lote de 200 ítems que compruebe que el
foco avanza al cambiar de fila.

### 2. Importante · Comprobado · El tope de 48 miniaturas deja de cumplirse

**Evidencia:** `src/gallery.rs:321-330` construye `wanted = visibles ∪
seleccionadas` (solo se acota a la primera pantalla si está vacío) y `:336-362`
pide `file_scaled` para cada elemento de `wanted`. `evict_lru` (`:419-431`) nunca
desaloja visibles ni seleccionadas y hace `break` si no hay víctima.
`select_all` (`:459-462`) selecciona todo: tras Ctrl+A y cualquier cambio de
generación o escala (una captura nueva, `connect_waker`, un DPI distinto) se
solicita una miniatura por cada ítem y ninguna se puede desalojar; el tope de 48
(`:40-41`) deja de existir.

Además, `visible` solo se reduce con `set_thumbnail_visible(id, false)`
(`:404-417`), que llega desde `on_visible` (`:1073-1077`). Rune solo entrega
`on_visible` para elementos presentes en el árbol (`runtime/visible.rs:30-42`):
una tarjeta desmontada por un salto de scroll (barra, Home/End, rueda rápida)
nunca recibe `false` y queda protegida para siempre en `evict_lru`.

**Magnitud:** no medida aquí; REV-11 estimó decenas de MB con 1000 ítems.

**Propuesta:** acotar `wanted` a `MAX_CACHED_THUMBS` priorizando visibles y,
dentro de seleccionadas, las últimas usadas; permitir desalojar seleccionadas
fuera de pantalla (prioridad visible > selección reciente > LRU); limpiar
`visible` en `set_items` y para filas que ya no se dibujan. Prueba:
`100 ítems + select_all + set_items → thumbnail_count() <= 48`.

**Nota:** REV-05 #5 y REV-11 #1 ya señalaban el desbordamiento con select-all;
sigue abierto. El mecanismo de `visible` sin `false` al desmontar es lo nuevo.

### 3. Importante · Comprobado · Copiar pega como imagen la última visible, no la captura más reciente

**Evidencia:** `src/ui.rs:1558-1563` hace `let paths =
self.batch.selected_paths(&ids); let Some(last) = paths.last()...;`
`publish_paths(paths, last, ...)`. `selected_paths` respeta el orden visible
(`src/batch.rs:41-48`), mientras que `Batch::last()` es la captura de
adquisición más reciente por id, no la adoptada/reordenada (`src/batch.rs:30-32`
y `:100-106`). `docs/plan.md:271` exige que la representación de imagen al pegar
siga siendo la captura de adquisición más reciente «aunque se reordene».
`src/clipboard.rs:297-347` publica `last` como PNG y CF_DIB/CF_DIBV5.

**Impacto:** tras «Mover antes/después», el destino pega la imagen de otra
captura. El panel no tiene el problema porque usa `batch.last()`
(`src/ui.rs:2734-2743`).

**Propuesta:** elegir para la imagen el id mayor entre los ids copiados (o
`batch.last()` si el contrato es todo el lote), manteniendo `paths` en orden
visible; prueba de integración con el lote reordenado.

### 4. Menor · Comprobado · Guardar propone el nombre de la última visible, no de la más reciente

**Evidencia:** `src/ui.rs:1573-1578` toma `.filter(|capture|
ids.contains(&capture.id)).last()` (orden visible), frente a
`src/ui.rs:2794-2798` (panel: `batch.last()`) y el comentario
`src/ui.rs:2801-2803`, que promete el mismo nombre en ambos diálogos.
Reordenando o con selección parcial difieren.

**Propuesta:** usar el id mayor entre `ids` para el nombre sugerido y compartir
la misma helper que el panel.

### 5. Menor · Comprobado · Acciones descartadas en silencio mientras `busy`

**Evidencia:** `src/ui.rs:1553-1556` retorna antes del `match`; eso incluye
`Action::Close` (`:1608-1612`), `Pin` y acciones puramente locales (mover,
seleccionar todo, limpiar). La barra no se deshabilita (`src/gallery.rs:827-932`)
porque la galería no conoce `busy`; en cambio la X de la cabecera
(`src/gallery.rs:812-824`) y Escape (`:749-755`) actúan por otra vía (cierran o,
con selección, la limpian) sin pasar por la guarda.

**Impacto:** el usuario pulsa y no ocurre nada; el cierre es incoherente según
la vía usada.

**Propuesta:** no bloquear `Close` ni las acciones locales; deshabilitar la
barra o mostrar «espera a que termine…»; unificar el cierre en un solo camino.

### 6. Menor · Comprobado · Fijar ignora la tarjeta enfocada con el teclado

**Evidencia:** `target_id` prioriza el ancla (`src/gallery.rs:559-569`); las
flechas solo mueven el foco (`:1259-1260`), no tocan ancla ni selección;
`select_all` ancla a la primera (`:459-462`); el botón Fijar se habilita con
cualquier ítem aunque no haya selección (`:865-876`).

**Impacto:** con flechas hasta otra tarjeta, Fijar fija la anterior (o la última
si no había ancla); Ctrl+A + Fijar fija la primera.

**Propuesta:** actualizar el ancla al mover el foco sin Shift (o guardar un
`focused` aparte y usarlo en `target_id`), y deshabilitar Fijar sin selección o
indicar claramente cuál es el objetivo.

### 7. Menor · Comprobado · El asa de arrastre es enfocable pero no responde al teclado

**Evidencia:** `src/gallery.rs:1173-1189`: `role("button")`, `focusable(true)` y
`drag_out`, sin `on_press` ni `on_key`. Rune consume Espacio en un control
enfocado (`runtime/input/focus/keys.rs:353-370`), así que Espacio/Enter no
exportan nada; el usuario de teclado llega a un botón muerto.

**Propuesta:** darle una acción de teclado (por ejemplo copiar rutas o abrir un
menú) o sacarlo del orden de tabulación y ofrecer otra vía accesible de
exportación.

### 8. Menor · Comprobado · Los atajos anunciados solo funcionan con foco en una tarjeta

**Evidencia:** el hint `src/gallery.rs:927` anuncia «Supr quita · Ctrl+A todo ·
Ctrl+C rutas», pero el `on_key` está solo en la tarjeta (`:1072`, `:1191-1262`).
La raíz (`:744-769`) no tiene `on_key`: con foco en la barra de herramientas,
Supr/Ctrl+A/Ctrl+C no hacen nada.

**Propuesta:** mover esos atajos a la ventana (un `on_key` en la raíz) o matizar
el hint.

### 9. Menor · Comprobado · El estado vacío no es alcanzable en producción

**Evidencia:** `render_empty` (`src/gallery.rs:970-998`) y su prueba
(`:1914-1947`) existen, pero `sync_gallery` oculta la ventana cuando el lote
queda vacío (`src/ui.rs:1389-1392`) y `show_gallery` no la abre con 0 capturas
(`:1398-1401`). Al quitar la última captura la ventana desaparece sin mostrar la
tarjeta explicativa.

**Propuesta:** decidir y documentar: mantener la ventana con el estado vacío
(quitar el hide y permitir abrir) o retirar `render_empty` y su prueba como
código muerto.

### 10. Menor · Comprobado · La miniatura se pide por debajo de su tamaño de dibujo y se topa a 2.0

**Evidencia:** `THUMB_EDGE_PT = 112` (`src/gallery.rs:43`) frente a una
miniatura de `CARD_WIDTH - 2*CARD_PAD = 148` pt (`:45`, `:76`, `:1109-1119`).
`ImageCache::file_scaled` limita el lado mayor a `size_pt * scale`
(rune-image `cache.rs:340-365`): a 100 % una imagen apaisada se dibuja a 148
desde 112 (1,32×). Además `MAX_THUMB_RENDER_SCALE = 2.0` (`:73`, `:1320-1322`)
mientras `panel_thumbs` acepta 3.0 (`src/panel_thumbs.rs:42-47`); a 225-300 %
la galería se queda en 224 px.

**Propuesta:** derivar el lado de la tarjeta real (148) o subir `THUMB_MAX_PX` a
336 como el panel; añadir 2.0 y 3.0 a la matriz de
`rendered_structure_and_geometry_hold_in_both_themes_and_all_scales`
(`:1665-1756`).

### 11. Menor · Sospecha · «No disponible» no tiene sitio propio

**Evidencia:** `src/gallery.rs:1120-1134`: cuando hay error se añade la imagen
`w_full().h_full()` y, como hermano, el texto «No disponible», dentro de un
`el()` (fila) de 96 pt fijo y `.center()` (`el()` es `FlexDirection::Row`,
`el.rs:499-503`). El texto compite con la imagen a tamaño completo: o se encoge
la imagen o el texto queda fuera/recortado. No se verificó visualmente.

**Propuesta:** si hay error, no montar `pixels_fit`; dibujar solo icono+texto y
añadir el fallo al `.label` de la tarjeta. Añadir prueba headless con un PNG
ausente.

### 12. Menor · Comprobado · La vista lee el registro pese al contrato «la vista no hace E/S»

**Evidencia:** `Gallery::is_dark` (`src/gallery.rs:267-269`) llama a
`settings::resolve_theme_for`, que en producción llama a
`platform::system_theme_dark` (`src/settings.rs:1521-1526`) y este a
`RegGetValueW` (`src/platform.rs:704-710`, `:714-730`), sin depender del tema
elegido. El módulo promete «La vista no hace E/S» (`src/gallery.rs:1-8`).

**Propuesta:** resolver el booleano una vez en `ui.rs` al cambiar preferencias o
ventana y pasarlo a `Gallery`, o usar `resolve_theme(self.theme,
cx.system_dark())` (decisión pura) en la vista; dejar la lectura del registro
para el marco nativo. Nota: el mismo patrón está en `src/view.rs:495`,
`src/toast.rs:717` y `src/settings.rs:703`; no es exclusivo de la galería.

### 13. Menor · Comprobado · La rejilla no tiene nombre accesible

**Evidencia:** `src/gallery.rs:1010-1022`: `role("listbox")`,
`multiselectable(true)` y ningún `.label(...)`; las opciones sí llevan etiqueta
(`:1043-1047`).

**Propuesta:** `.label("Capturas del lote")`; opcionalmente
`virtual_row_set_pos` para anunciar posición y total.

### 14. Menor · Comprobado · Textos de la galería fuera de i18n

**Evidencia:** `src/gallery.rs:706` (título de ventana), `:803` («Galería»),
`:846-931` (tooltips y hint), `:988-995` (estado vacío), `:1138`,
`:1147-1151`, `:1178-1179`. La app tiene idioma ES/EN
(`preferences.language`), pero estas cadenas no pasan por `i18n::tr`.

**Propuesta:** añadir el idioma al estado de la galería y claves i18n, o
documentar que la galería es solo ES.

### 15. Menor · Comprobado · Cobertura de pruebas incompleta en lo interactivo

**Evidencia:** el módulo de pruebas (`src/gallery.rs:1382-2034`) cubre modelo de
selección, emisión de acciones, movimiento, drag, caché normal, estructura y
geometría, retiradas, estado vacío, identidad y tema. No hay pruebas de:
eventos de teclado (flechas, Home/End, Supr, Ctrl+A, Ctrl+C, Espacio), LRU con
`select_all` o muchas visibles, escalas 2.0/3.0, `apply_gallery_action` de
`ui.rs` (ninguna prueba lo menciona), `busy` + cierre, ni propagación del tema
desde preferencias.

**Propuesta:** añadir esas pruebas; en particular una que reproduzca el salto de
foco (#1) y otra que fije el tope de 48 (#2).

### 16. Menor · Comprobado · Menores de limpieza

- `set_theme` lleva `#[allow(dead_code)]` aunque se usa desde
  `src/ui.rs:1337-1340` (`src/gallery.rs:260-263`): sobra el atributo.
- `can_move` clona todo el lote y aplica `apply_move` dos veces por render
  (`src/gallery.rs:547-555`, llamado en `:830-831`); `shift_before` es O(n·m)
  (`:1347-1359`). Se puede decidir sin clonar y con un `HashSet` de ids.
- Las ayudas de Escape se contradicen: «Cerrar galería (Esc)» (`:815`, `:921`)
  frente a «Limpiar selección (Esc)» (`:913`) y `:749-755`, donde Escape primero
  limpia la selección. Mejor «Esc: limpia selección o cierra».
- `on_card_key` comprueba `s.items.is_empty()` después de haber encontrado el
  índice (`:1214-1219`): es código muerto.
- `ui.rs` conserva un brazo `_ => {}` con `#[allow(unreachable_patterns)]` en
  `apply_gallery_action` (`src/ui.rs:1613-1615`). Ahora que editor y OCR no
  existen, el match es exhaustivo y ese brazo silenciaría una futura variante
  olvidada; conviene retirarlo.

## Retiradas de editor/OCR

- `gallery.rs` no contiene variantes `Open`/`Ocr`, botones `gallery-open`/
  `gallery-ocr` ni textos de editor/OCR; `Action` solo tiene Copy, CopyPaths,
  Save, Pin, Remove, Move y Close (`src/gallery.rs:145-161`).
- La prueba `editor_and_ocr_do_not_reappear_as_gallery_actions`
  (`src/gallery.rs:1884-1912`) comprueba claves y textos en el árbol renderizado.
- `ui.rs` ya no referencia esas variantes; solo queda el brazo inalcanzable
  citado en #16.

## Verificado correcto

- Ids estables en todas las acciones y en orden visible; selección vacía no
  emite (`src/gallery.rs:1426-1482`, `:1613-1662`).
- Selección simple/Ctrl/Shift/ancla y no contigua; toggle ignora ids
  desconocidos (`:1425-1448`).
- `apply_move` conserva todas las entradas y el orden relativo, y coincide con
  `Batch::move_selection` (misma semántica de desplazamiento por bloque);
  pruebas `:1503-1544`.
- Drag-out solo copia, con rutas reales Unicode, sin PNG ni Move
  (`:1546-1573`).
- Retirar del lote no borra PNG ni toca el portapapeles: `batch.remove_ids`
  solo hace `retain` (`src/batch.rs:127-135`) y la galería se limita a emitir.
- La ventana 560×266 se deriva del contenido y la tarjeta completa cabe a
  100/150/175 % en ambos temas (`:1664-1880`).
- La caché normal está acotada y recarga al hacer scroll; `poll` es idempotente
  (`:1575-1597`).
- El tema comparte la decisión única de `settings` (`:2013-2033`) y las
  paletas de `panel_theme` tienen contraste probado.

## Verificación propuesta (no ejecutada)

Para el dueño, con el entorno aislado que exige el encargo:

```powershell
$env:LOCALAPPDATA = Join-Path $env:TEMP 'capturador-full-12'
cargo test --locked gallery
```

Y, si se añaden las pruebas de los puntos #1, #2 y #3, comprobar también
`cargo test --locked ui` (para `apply_gallery_action`).

## Límites de esta revisión

- Sin ejecución: los tres importantes están deducidos del código y de la
  semántica de Rune, no reproducidos en vivo.
- No se midió memoria ni tiempos; las magnitudes son estimaciones de REV-11.
- No se probó arrastre OLE real, ni escalas 200-300 %, ni DPI mixto, ni la
  interacción teclado/ratón en la ventana real.
- No se tocó el registro de Windows, ni preferencias reales, ni se publicó nada.
