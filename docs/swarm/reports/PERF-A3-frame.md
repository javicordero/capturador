# PERF-A3 · Trabajo por frame y en idle

- **Fecha:** 2026-12-11 · **HEAD:** `7b63569` · trabajo de **solo lectura**:
  no se ejecutó `cargo`, ni pruebas, ni la aplicación; no se commiteó nada.
- **Alcance revisado:** `src/ui/run.rs`, `src/gallery.rs` y `src/gallery/*`,
  `src/ui/panel.rs`, `src/ui/session.rs` (HUD), `src/toast.rs` y `src/toast/*`,
  `src/ui/history_panel.rs`, `src/ui/gallery_actions.rs` y el pin
  (`src/pin.rs`, `src/pin_runtime.rs`).
- **Método:** lectura del código del repo y, para fijar la semántica de
  frecuencias, del checkout de Rune `a32440d` en Cargo (también solo lectura).
  Nada se midió en esta tarea.
- **Etiquetas:** **CÓDIGO** = hecho verificado leyendo el código;
  **HIPÓTESIS** = magnitud deducida sin medir; **MEDIDO** = cifra de otro
  informe, no re-medida aquí.
- **Relación con PERF-INV:** este informe no repite su inventario. Cuando un
  hallazgo ya está allí se marca `[INV #n]` y solo se añade el detalle de
  frame/poll/idle que falta.

## 1. Semántica que fija la frecuencia (Rune `a32440d`)

- `AppHandle::update` = `update_if(... true)`
  (`crates/rune/src/app/handle.rs:147`): siempre re-ejecuta la vista y repinta
  la ventana si es visible.
- `AppHandle::update_if` (`handle.rs:159`): si el cierre devuelve `false`,
  la vista **no** se re-ejecuta ni la ventana repinta; una ventana oculta
  tampoco refresca.
- `AppSpec::poll` se llama por eventos y plazos, no por fotograma; su `bool`
  pide repintado. `Tx::wake_after` solo despierta: no redibuja por sí mismo
  (comentario en `src/toast/clock.rs:93-95`).
- La vista solo corre con la ventana visible y sucia. Por eso «por frame»
  significa «con la superficie visible»; «por poll» puede ocurrir también
  oculta.

## 2. Trabajo por frame (vista)

| ID | Hallazgo | Archivo:línea | Frecuencia | Trabajo | ¿Compara antes? | Alternativa | Riesgo |
|---|---|---|---|---|---|---|---|
| F1 | `selected_ids()` recorre todo el lote para contar la selección de la cabecera | `src/gallery/view.rs:123`; `src/gallery/selection.rs:13-18` | frame de galería visible | O(n) + `Vec<u64>` | no | Calcular una vez y pasar el resultado a cabecera y toolbar; o contador incremental en `Gallery` | Bajo: el contador debe actualizarse en todas las mutaciones de selección |
| F2 | La toolbar vuelve a pedir selección y lote: `has_selection`, `target_id` y dos `can_move`; cada `can_move` clona el `Vec<Item>` entero y llama `apply_move` + `item_ids` dos veces | `src/gallery/view.rs:171-174`; `src/gallery/selection.rs:113-122` | frame visible | ≈5 recorridos de items + 2 clones completos (cada `Item` con `PathBuf`) + 2 `apply_move` + 4 `item_ids` | no | `can_move` sobre índices/ids sin clonar (o sobre una copia una vez por frame); calcular `selected_ids` una vez; memoizar por `(items_generation, selected)` | Bajo: la lógica de movimiento debe seguir siendo la misma, solo deja de copiar |
| F3 | Por tarjeta visible se reconstruyen textos y claves: `item_name`, `meta_text`/`relative_label`, etiqueta accesible, `item_key`, `toggle_key`, `drag_key` y claves de miniatura, más las traducciones | `src/gallery/view.rs:372-430,456-470,621-630,640-668` | frame visible × tarjeta visible | ≈8–10 asignaciones `String`/`format!` por tarjeta; con 48 visibles ≈400–500/frame | no | Memo por `(id, items_generation)` de nombre/etiqueta/claves; fijar tiempo relativo a un cubo de minuto | Bajo-medio: invalidar al cambiar ruta, dimensiones o selección |
| F4 | `SystemTime::now()` por frame y etiquetas relativas recalculadas; nada repinta cuando cambia el minuto, así que el texto queda viejo hasta el siguiente repintado | `src/gallery/view.rs:78,640-668` | frame visible | 1 `now()` + una etiqueta por tarjeta | no | Modelar con plazo: `tx.wake_after` al siguiente límite de minuto en `gallery::poll` solo con galería visible; memo de la etiqueta | Bajo: un plazo de ≤60 s por ventana visible |
| F5 | La vista del aviso reconstruye cada tarjeta: `opacity(id)` (búsqueda lineal), `card_size_pt`, `thumbnail(id)` (hash + clon), claves `format!` y traducciones | `src/toast/view.rs:91,101,109,120-128,160-176,199-216` | frame visible durante desvanecido (60 Hz × 220 ms ≈ 14 frames) o al cambiar la pila | ≤4 tarjetas: búsquedas lineales y ~3 claves por tarjeta | no | Indexar tarjetas por id o guardar la opacidad ya calculada; el resto es barato con ≤4 tarjetas | Bajo |
| F6 | La vista del pin formatea título/etiquetas y recorre `Zoom::ALL`; pide la preview al `PreviewSlot` (mutex) y clona `PinWindow` (Arc) cada frame | `src/pin.rs:924-1032,1009`; `src/pin.rs:258-284,739-741` | frame sucio del pin (no hay poll ni animación) | 2 bloqueos de mutex cortos + formateos; sin trabajo periódico | sí para `rgba`: si está retenido devuelve sin tocar wakers | Cachear el texto de la barra en el estado; el mutex es inevitable con la API actual | Bajo; el bloqueo es breve salvo que el worker esté aplicando un resultado |

**Nota buena:** la rejilla es virtual (`src/gallery/view.rs:362-368`): solo se construyen las tarjetas visibles, no los 1000 ítems.

## 3. Trabajo por poll

| ID | Hallazgo | Archivo:línea | Frecuencia | Trabajo | ¿Compara antes? | Alternativa | Riesgo |
|---|---|---|---|---|---|---|---|
| P1 | Con la galería **oculta**, `set_items` fuerza la reconciliación: antes del atajo de tope 0 se reconstruye `retained_ids` (BTreeSet), se clona la selección y se aplican dos `retain` | `src/gallery/thumbnails.rs:48-62,74-82,139-145` | poll siguiente a cada captura/cambio de lote, aunque la ventana no exista | O(n) + BTreeSet + clon de selección por cambio | no: el tope 0 se comprueba **después** | Si `cache_limit()==0`: limpiar caché y salir antes de `retained_ids`; reconciliar selección/ancla en `set_items` reutilizando el BTreeSet que ya construye (`thumbnails.rs:52-56`) | Bajo: la limpieza de selección debe seguir ocurriendo (una vez, no dos) |
| P2 | `wanted_ids()` puntúa y ordena **todos** los ítems cuando la galería está visible, para quedarse con ≤48 | `src/gallery/thumbnails.rs:139-167` | por generación de items o cambio de escala | O(n log n) + `Vec<(u8,u64,u64)>` | no | Prioridad por cubos (visibles + seleccionados + LRU) y cortar sin ordenar el resto; memo por generación | Bajo-medio: el desalojo LRU debe conservar el orden |
| P3 | `poll` del aviso consulta el puntero incluso con la pila vacía, y con ventana visible llama `refresh_size` → `refresh_budget` → `target_display` → `rune::displays()` + `active_display()` (GetForegroundWindow/MonitorFromWindow) + `cursor_position()` (GetCursorPos) **antes** de comparar el tamaño | `src/toast/clock.rs:124,132,136-140`; `src/toast/window.rs:142-158,160-174,232-243`; `src/platform/windows/window.rs:134-148,191-201` | cada poll visible: 16 ms durante 220 ms de desvanecido (≈14), 120 ms con hover, y en cada plazo | 3–4 llamadas Win32 + enumeración de monitores por poll, aunque el tamaño no cambie | el tamaño sí (`applied_size_pt`, 164-168), pero el presupuesto se recalcula antes | Memo del presupuesto por `(cards.len(), id/área de trabajo del monitor, escala)`; comprobar primero si algo que lo afecte cambió; mover la consulta del puntero después del caso vacío | Bajo: hay que invalidar al cambiar de monitor, DPI o número de tarjetas |
| P4 | Con hover el reloj se mantiene con sondeo cada 120 ms solo para detectar la salida del puntero | `src/toast/clock.rs:143`; `src/toast.rs:195` | 120 ms mientras el puntero está encima | 1 consulta Win32 de puntero por poll | no | Si Rune expone `pointer_leave`/hover de ventana, usar evento y cancelar el sondeo; si no, mantener (es el único sondeo real) | Medio: el arrastre saca el puntero de la ventana; ya lo cubre `dragging` |

**Nota buena:** `gallery::poll` es no-op barato cuando nada cambió: `set_window_visible` compara el booleano y `sync_thumbnails` corta por la clave `(items_generation, render_scale)` (`src/gallery/thumbnails.rs:68-72,259-262,294-300`). `toast::poll` ya usa plazos (`wake_after`) en vez de un bucle fijo (`src/toast/clock.rs:143-148`).

## 4. Al ocultar y mostrar

| ID | Hallazgo | Archivo:línea | Frecuencia | Trabajo | ¿Compara antes? | Alternativa | Riesgo |
|---|---|---|---|---|---|---|---|
| H1 | Ocultar el panel vacía la caché de miniaturas (`trim(0)`); mostrar la repuebla bajo demanda | `src/ui/panel.rs:43-44,101-103` | al ocultar/mostrar | suelta ≤8 RGBA; al mostrar vuelve a decodificar hasta 8 PNG | sí en `Thumbs::sync` (id, ruta, escala) | Mantener el recorte en frío (memoria) y medir el coste de re-decodificación al mostrar; si duele, conservar 1–2 | Bajo; decisión memoria/CPU ya razonada |
| H2 | Ocultar la galería desaloja a 0 (`MAX_COLD_THUMBS`) e invalida `synced`; al mostrarse se re-sincroniza y decodifica lo visible | `src/gallery/thumbnails.rs:22,128-133,259-273,294-300` | al ocultar/mostrar | ≤48 miniaturas re-decodificadas al mostrar | sí por clave; el cambio de visibilidad fuerza `None` | Igual que H1: medir la latencia de re-apertura antes de cambiar el presupuesto | Bajo |
| H3 | Ocultar el aviso vacía sus miniaturas; al mostrarse se piden otra vez | `src/toast/window.rs:102-109`; `src/toast/thumbs.rs:81` | al ocultar/mostrar | ≤8 miniaturas | sí en `sync_thumbs` (id, ruta, escala, borde) | Medir; probablemente irrelevante por el volumen | Bajo |
| H4 | Si el lote queda vacío, `sync_gallery` llama `gallery.hide()` aunque ya esté oculta | `src/ui/gallery_actions.rs:29-31` | cada sincronización con lote vacío | 1 petición de ocultar a la ventana | no | Comprobar `is_visible()` antes, como hace el panel (`src/ui/panel.rs:56-59`) | Bajo |

## 5. Sincronizaciones y repintados redundantes

| ID | Hallazgo | Archivo:línea | Frecuencia | Trabajo | ¿Compara antes? | Alternativa | Riesgo |
|---|---|---|---|---|---|---|---|
| S1 | `sync_hud` reenvía `set_color_scheme` a hasta 5 ventanas nativas sin comparar el esquema actual, y hace `gallery.update(set_theme)`, `toast.update(set_theme,set_language)` y `hud.update(...)`; `update` siempre repinta | `src/ui/session.rs:56-105` (72, 76, 81-85, 97); Rune `window/handle/appearance.rs:30-33` | cada captura, cambio de sesión, limpiar, restaurar historial, cambio de ajustes | 5 WakeEvent de esquema + 3 vistas marcadas sucias (`update`, no `update_if`) | solo la bandeja compara estado (`src/tray_runtime.rs:531-540`) | Guardar el último esquema aplicado por ventana y omitir si es igual; que `set_theme/set_language` devuelvan `bool` y usar `update_if` | Bajo: el envío por ventana debe mantenerse (motivo documentado en 58-61) |
| S2 | `sync_gallery` reconstruye `ids` (BTreeSet), clona cada ruta en `Vec<Item>` y llama `set_items` sin comparar; `set_items` incrementa la generación y fuerza la reconciliación completa, aunque el lote no haya cambiado (p. ej. `finish_session` conserva las capturas) y aunque la galería nunca se haya abierto | `src/ui/gallery_actions.rs:8-33`; `src/gallery/thumbnails.rs:48-62`; `src/batch.rs:138-143` `[INV #2/#9]` | cada captura y cada acción que relee el lote | O(n) clonado + BTreeSet + reconciliación O(n) u O(n log n) | no | Exponer una revisión del lote (ya existe `revision` interna, `src/batch.rs:33,91`) y saltar si no cambió; o `set_items` → `bool` + `update_if`; sincronizar al mostrar la galería | Bajo-medio: la galería debe estar al día al abrirse |
| S3 | Mostrar el panel hace `sync_panel_height` y `place_panel`, y `place_panel` encola otro `sync_panel_height` + `anchor_panel`: por show se repiten `fit_client_size`, `round_window`, consulta de monitor y `set_position` | `src/ui/panel.rs:52-53,192-214` | cada mostrar (bandeja/atajo/tras captura) | 2 ajustes de cliente + 2 regiones redondeadas + 2 colocaciones | `fit_client_size` sí compara (`src/platform/windows/dpi.rs:46-96`); `round_window` no (`src/platform/windows/frame.rs:50-97`) | Calcular la altura final una vez y colocar una sola vez; si hace falta, `place` sin el `update` anidado | Bajo: el orden actual existe por el viewport en caché de Rune (SIZE-01/REV-09) |
| S4 | `panel_geometry` reaplica el ajuste de cliente y la región redondeada en cada evento de geometría, y `sync_thumbs` en cada evento aunque la escala no cambie | `src/ui/panel.rs:291-295,303-308` | cada evento de geometría (creación, DPI, resize) | `SetWindowRgn` + `DwmSetWindowAttribute` + consultas, y `sync_thumbs` | `fit`: sí; `round_window`: no; `sync_thumbs`: sí por clave | Memo de la región por `(tamaño exterior en px, DPI, radio)` y no recrearla si no cambió | Bajo: la región debe reaplicarse tras cambiar tamaño o DPI |
| S5 | `PinWindow::wake` fuerza repintado alternando `keep_awake` dos veces; cada alternancia envía un `WakeEvent::KeepAwake` y el host repinta al cambiar | `src/pin.rs:783-793` | cada aterrizaje de preview desalojada (evento, no frame) | 2 WakeEvent por repintado deseado; posible doble frame | no hay API de redraw en `a32440d` | Usar `request_redraw` cuando Rune lo exponga; mientras tanto, medir cuántos frames provoca | Medio: es un rodeo documentado; alternar inhibición de reposo puede tener efecto lateral |
| S6 | La vista del aviso no tiene animación propia salvo el desvanecido: el cambio de opacidad justifica el repintado a 60 Hz durante 220 ms | `src/toast/clock.rs:71-97` | desvanecido | reconstruye la vista ≤4 tarjetas × 14 frames | no | Si Rune expone animación de opacidad por elemento, delegar; si no, es el coste mínimo para animar | Bajo |

## 6. Timers y despertares

| Superficie | Timer propio | Intervalo | Qué despierta estando oculta | Nota |
|---|---|---|---|---|
| Panel | ninguno | – | eventos externos: bandeja, atajos, fin de captura, `AppHandle::update` | sin `poll` |
| HUD (`session`) | ninguno | – | `sync_hud` desde el panel; sin `poll` | la vista solo corre visible |
| Galería | ninguno | – | `poll` al mostrarse/ocultarse (Rune) y `tx.request_poll()` desde `on_visible` | `poll` no-op si nada cambió |
| Aviso (`toast`) | `wake_after` | 120 ms con hover; 16 ms en desvanecido; o el plazo restante (4,5 s) | plazos de tarjetas mientras existan | sin tarjetas no programa nada (`src/toast/clock.rs:143-148`) |
| Pin | ninguno | – | worker de decode/preview vía `AppHandle::update` y `keep_awake` | sin `poll` |
| Historial | ninguno | – | resultado del hilo worker vía `panel.update` | sin `poll` |

No aparece ningún bucle periódico nuevo en las superficies revisadas: el aviso es el único que programa plazos, y solo con tarjetas. El idle medido de PERF-INV #13 no se re-midió aquí; este informe solo confirma **CÓDIGO** que no se añadieron timers.

## 7. `gallery::poll` en concreto: ¿compara antes de reconstruir?

**Sí para polls repetidos, no para cambios de items.**

- `sync_thumbnails` corta por `(items_generation, render_scale)` antes de reconstruir mapas
  (`src/gallery/thumbnails.rs:68-72`). Un poll sin cambios devuelve `false` y no repinta.
- `set_window_visible` compara el booleano y solo actúa al cambiar
  (`src/gallery/thumbnails.rs:259-262`).
- Dentro de la reconciliación sí compara antes de re-decodificar: reutiliza la entrada si
  `path` y `render_scale` coinciden (`src/gallery/thumbnails.rs:97-115`).
- Pero `set_items` **siempre** incrementa la generación (`thumbnails.rs:50`), así que el
  poll siguiente nunca puede cortar por la clave aunque la lista sea idéntica. Además el
  trabajo previo al tope 0 (P1) y el orden completo (P2) se pagan en esa pasada.
- El mapa de miniaturas no se reconstruye si no hay `wanted`: el bucle recorre `self.items`
  y sale sin insertar cuando el tope es 0 (`thumbnails.rs:86-118,139-145`), pero el
  `HashMap` `next` y el `BTreeSet` `retained_ids` sí se crean.

## 8. Lo que necesita medición

| # | Qué medir | Dónde | Por qué |
|---|---|---|---|
| M1 | Frame de galería con 100/1000/5000 ítems: `selected_ids` ×5, clones de `can_move` ×2, asignaciones por tarjeta | F1–F3 | Magnitud desconocida; el coste es O(n) por frame y el lote puede crecer |
| M2 | `set_items` con galería oculta a 1000 ítems | P1, S2 | Confirma cuánto se paga por una ventana que puede no abrirse |
| M3 | `wanted_ids` visible a 1000 ítems | P2 | O(n log n) frente a 48 retenidas |
| M4 | Poll del aviso durante desvanecido: Win32 por poll y A/B con el presupuesto memoizado | P3 | 14 polls × (monitores + puntero) por cada desvanecido |
| M5 | `sync_hud` por captura: mensajes de esquema y repintados de galería/aviso/HUD | S1 | Puede ser 5 mensajes + 3 frames por captura sin cambio visual |
| M6 | Cuántos frames provoca `PinWindow::wake` por aterrizaje | S5 | El doble `KeepAwake` podría duplicar el repintado |
| M7 | Mostrar panel: nº de `SetWindowRgn`/`SetWindowPos` y milisegundos | S3, S4 | Hoy son 2 regiones + 2 colocaciones por show |
| M8 | Re-decodificación al mostrar panel/galería/aviso | H1–H3 | Confirma el equilibrio memoria/CPU del presupuesto en frío |
| M9 | Repetir idle oculto/visible con aviso visible en este HEAD | §6 | PERF-INV #13 está medido en otro árbol |

## 9. Lo que ya está bien (no tocar sin motivo)

- `refresh_size` compara el tamaño aplicado antes de llamar a `fit_client_size`/`place`
  (`src/toast/window.rs:160-174`).
- `fit_client_size` compara el cliente real antes de `SetWindowPos`
  (`src/platform/windows/dpi.rs:46-96`).
- `Thumbs::sync` reutiliza por `(id, ruta, escala)`; la bandeja compara antes de actualizar.
- El aviso ya modela el tiempo con plazos (`wake_after`), no con un bucle fijo.
- La galería virtualiza la rejilla y no programa ningún poll periódico.
