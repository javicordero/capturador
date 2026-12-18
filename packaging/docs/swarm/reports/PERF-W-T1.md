# PERF-W-T1 · Presupuesto en bytes de las miniaturas del panel y del aviso

- **Fecha:** 2026-12-12 · **HEAD:** `7b63569` + cambios locales de la ronda.
- **Ámbito de escritura:** `src/panel_thumbs.rs`, `src/toast/thumbs.rs`,
  `src/image_budget.rs` (nuevo) y este informe. `src/ui/panel.rs` se revisó y
  **no necesitó cambios** (ya recorta al ocultar y calienta al mostrar:
  `ui/panel.rs:43`, `ui/panel.rs:103`). `toast.rs`, `toast/{clock,queue,window}.rs`
  son de **PERF-W-F1** en esta ronda: no se tocaron.
- **Reglas:** sin `unsafe`, sin dependencias nuevas, API pública existente
  intacta (solo se añadieron métodos/constantes), misma imagen mostrada, sin
  commits ni push.
- **Base de lectura:** `AGENTS.md`, `docs/lecciones-ecosistema.md`,
  `docs/swarm-status.md` («Ronda de rendimiento») y PERF-A1, PERF-A2, PERF-A3,
  PERF-BASE-2.
- **Etiquetas:** **C** = hecho verificado en código o prueba ejecutada;
  **H** = estimación calculada, **no medida** (no hay sonda de working set en
  esta tarea).
- **Líneas:** referidas al árbol de trabajo en el momento del informe (otros
  workers editan a la vez).

## 1. Resumen

1. **Contabilidad real por bytes:** cada caché mide el raster RGBA8 ya
   decodificado (`w*h*4`) y cuenta una sola vez las decodificaciones
   compartidas por contenido (`Image::id`). Lo pendiente o fallido cuenta 0.
2. **Presupuesto en bytes con desalojo LRU** además del tope de entradas:
   panel 3 MiB, aviso 12 MiB. El panel desaloja de la última de la tira a la
   primera y **nunca** toca las 5 que la vista dibuja; el aviso nunca suelta una
   miniatura que una tarjeta sigue pintando.
3. **En frío se devuelve todo:** el panel ya recortaba a 0 entradas al
   ocultarse; ahora además hace `shrink_to_fit` de sus mapas. El aviso vacía su
   mapa al ocultarse (ruta de F1) y el siguiente `sync` ya no conserva la
   capacidad del mapa vacío.
4. **Dedupe dentro de la ventana:** una sola petición por clave equivalente
   (ruta + escala, y ruta + borde + escala en el aviso); un `sync` idéntico no
   vuelve a tocar la caché de Rune ni re-pide la cola ya desalojada.

## 2. Cambios

### 2.1 Módulo compartido `src/image_budget.rs` (nuevo)

| Archivo:línea | Cambio |
|---|---|
| `image_budget.rs:18` | `raster_bytes([w,h]) = w*h*4` (C). |
| `image_budget.rs:27` | `decoded_bytes(&Image) = Image::size() · w*h*4`; `None` mientras decodifica o si falló (C). |
| `image_budget.rs:34` | `unique_bytes` suma handles contando cada `Image::id` una vez (Rune comparte el raster por contenido) (C). |

Se declara desde `panel_thumbs.rs:51` con `#[path]` porque `main.rs` no es de
este worker en esta ronda; `toast/thumbs.rs` lo consume por el re-export
`panel_thumbs::unique_bytes`. Sin GUI, sin lote y sin estado global.

### 2.2 Panel (`src/panel_thumbs.rs`)

| Archivo:línea | Cambio |
|---|---|
| `panel_thumbs.rs:72` | `MAX_CACHED_BYTES = 3 MiB`. Con el tope de 8 entradas del llamador (`ui/window.rs:41`) el peor caso es 8 × 336² × 4 = 3,4 MiB: los 8 MiB propuestos en PERF-A1 no llegarían a recortar nunca; 3 MiB sí acotan el peor caso y sobran para las 5 visibles (2,1 MiB). |
| `panel_thumbs.rs:77` | `MIN_WARM_ENTRIES = 5`: las que `panel_view` dibuja (`take(5)`). |
| `panel_thumbs.rs:161` | `sync`: salida temprana si ids/rutas/escala/orden no cambiaron (antes reconstruía mapas y recorría `ImageCache`); dedupe de peticiones por `(ruta, escala)`. |
| `panel_thumbs.rs:280` | `evict_bytes`: desaloja desde la cola de la tira mientras `bytes() > limit_bytes` y queden más de 5. |
| `panel_thumbs.rs:306` | `trim`: al recortar (0 en frío) hace `shrink_to_fit` de `entries` y `order`. |
| `panel_thumbs.rs:260` | `bytes()` público para pruebas/diagnóstico. |

### 2.3 Aviso (`src/toast/thumbs.rs`)

| Archivo:línea | Cambio |
|---|---|
| `toast/thumbs.rs:17` | `MAX_CACHED_BYTES = 12 MiB` (PERF-A1 §5). Las 4 tarjetas máximas a escala 3 rondan 11 MiB, así que no desaloja nada visible en uso normal. |
| `toast/thumbs.rs:92` | `cached_thumb_bytes()` (C). |
| `toast/thumbs.rs:102` | `sync_thumbs`: dedupe por `(ruta, borde, escala)` y desalojo por bytes tras reconciliar. |
| `toast/thumbs.rs:166` | `evict_thumbs`: suelta primero lo que ninguna tarjeta dibuja; si solo quedan visibles, se mantienen aunque se supere el tope (igual que los leases del pin). |
| `toast/thumbs.rs:158` | Mapa vacío → `shrink_to_fit`. |

## 3. Presupuesto antes/después

| Superficie | Antes | Después | Tipo |
|---|---|---|---|
| Panel, caliente | 8 entradas como mucho (tope del llamador), sin cuenta de bytes | 8 entradas + **3 MiB** de bytes, LRU desde la cola; 5 visibles protegidas | H (cálculo; sin medir) |
| Panel, frío | 0 entradas, sin encoger mapas | 0 entradas + `shrink_to_fit` | C |
| Aviso, caliente | 8 entradas como mucho, sin cuenta de bytes | 8 entradas + **12 MiB** de bytes; visibles protegidas | H |
| Aviso, oculto | `thumbs.clear()` (F1) | igual + capacidad liberada en el siguiente `sync` | C |

No se midió ningún pico de working set: las cifras son `w*h*4` calculado
(2,1 MiB las 5 del panel a 336 px; ~11 MiB las 4 del aviso a escala 3 como
máximo). La cadena de mips de Rune (~1/3 más) **no** se cuenta aquí (§5).

## 4. Pruebas ejecutadas

- `cargo test --locked panel_thumbs` → **14 passed, 0 failed** (3 nuevas de
  presupuesto/contabilidad + 3 de `image_budget`).
- `cargo test --locked toast::thumbs` → **7 passed, 0 failed** (3 nuevas).
- `cargo test --locked panel` → **139 passed, 0 failed** (incluye
  `ui::panel::tests::hiding_the_panel_trims_thumbs_and_showing_picks_them_up_again`
  y `panel_thumbnail_cache_is_bounded_even_with_a_long_batch`).
- `cargo check --locked --tests` y `cargo check --locked` → **OK, 0 avisos**.

## 5. Riesgos y limitaciones

- **Mips sin contar:** el presupuesto usa `w*h*4` (mip 0); Rune retiene
  además ~1/3 para la cadena de mips. `Image::decoded_bytes()` existe en esta
  revisión y podría adoptarse como cuenta exacta más adelante.
- **Pendientes = 0 B:** una decodificación en vuelo no se contabiliza hasta que
  Rune conoce su tamaño; el número de entradas sigue acotando cuántas hay.
- **Sin dedupe entre ventanas:** panel y aviso tienen `ImageCache` distintos
  (`panel_thumbs.rs`, `toast.rs`), así que el mismo PNG se decodifica una vez
  por superficie. Compartir caché exige tocar `ui.rs`/`ui/run.rs`, fuera de
  mi ámbito.
- **Clave equivalente, no `mtime+tamaño`:** pedir metadatos del archivo en
  `sync` sería E/S en el hilo de UI, contra el contrato del módulo; las capturas
  son archivos inmutables con nombre único y Rune también indexa por
  `(ruta, max_px)`. Un archivo reemplazado en la misma ruta no se detecta (igual
  que hoy).
- **Desalojo del aviso poco frecuente:** con ≤4 tarjetas el tope de bytes no se
  alcanza en uso normal; es una cota dura para el futuro (más tarjetas, cajas
  mayores) y se prueba con entradas inyectadas.
- **Posible re-petición al cambiar el orden:** si el presupuesto del panel ya
  desalojó la cola y entra una captura nueva que desplaza la tira, esas entradas
  de cola pueden volver a pedirse una vez. No afecta a la UI (no se dibujan).
- **Aviso, trabajo en archivos de otro worker:** PERF-W-F1 ya reordenó `poll`
  (pila vacía antes del puntero) y limita `refresh_size` a cambios de tarjetas
  en `toast/clock.rs`/`toast/window.rs`; no lo dupliqué. `hide_window` vacía
  las miniaturas sin `shrink_to_fit` inmediato: se libera en el siguiente
  `sync`.

## 6. Pendiente

- Medir el pico real de working set del panel y del aviso a 100/175/200 % con
  sonda (`H` hoy).
- Decidir si la cuenta adopta `Image::decoded_bytes()` (mips incluidos).
- Compartir una sola `ImageCache` entre panel y aviso (requiere `ui.rs`).
- Si el hub quiere el `shrink_to_fit` en `hide_window`, lo integra el dueño de
  `toast/window.rs` (F1).
