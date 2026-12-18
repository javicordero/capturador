# PERF-A5 · Workers, asincronía y backpressure

- **Fecha:** 2026-12-11 · **HEAD:** `7b63569` · trabajo de **solo lectura**:
  no se ejecutó `cargo`, ni pruebas, ni la aplicación; no se commiteó nada.
- **Alcance:** workers y canales de `src/batch.rs`/`src/combine.rs`,
  `src/ui/settings_bridge.rs`, `src/pin_runtime.rs` y previews del pin
  (`src/pin.rs`), historial (`src/ui/history_panel.rs`,
  `src/history_runtime.rs`, `src/history/*`), miniaturas de galería/panel/aviso
  y guardado (`src/ui/save.rs`, `src/save_flow.rs`).
- **Método:** lectura del código del repo y, solo para fijar la semántica de los
  decodificadores, del checkout de Rune `a32440d` en Cargo. Nada se midió.
- **Etiquetas:** **CÓDIGO** = hecho verificado leyendo el código; **HIPÓTESIS**
  = magnitud deducida sin medir; **MEDIDO** = cifra de otro informe, no re-medida.
- **Relación con otros informes:** no se repite [PERF-INV](PERF-INV.md); los
  hallazgos que ya están allí se marcan `[INV #n]` y solo se añade el detalle de
  worker/canal/backpressure. Lo que es trabajo por frame o poll de la vista se
  marca `[A3]` y remite a [PERF-A3](PERF-A3-frame.md).

## 1. Resumen

- **Cuatro familias de concurrencia (CÓDIGO):**
  1. un hilo propio por operación pesada, serializada por el `busy` global
     (captura, combinar, guardar, portapapeles, historial);
  2. un hilo propio **por pin** (decodificación) y otro **por preview** de pin,
     sin tope de admisión;
  3. un único escritor de preferencias con cola coalescida por ruta
     (`Mutex` + `Condvar`);
  4. los decodificadores de Rune compartidos por todas las `ImageCache`
     (cola global sin cota, 4 hilos como máximo).
- **Lo que está bien (CÓDIGO):** `busy` es una sola operación; captura,
  combinar y preview de pin comprueban generación; combinar, guardar y
  portapapeles tienen guard RAII; combinar borra el PNG descartado; las cachés de
  miniaturas están acotadas (48 / 8 / 8) y se vacían en frío; el escritor de
  preferencias funde ráfagas en una última escritura.
- **Huecos principales (HIPÓTESIS de magnitud):** admisión de pins sin tope;
  presupuesto de previews que desaloja entradas **en uso** y puede provocar
  re-decodificación continua; finalizaciones de preferencias no coalescidas y
  última escritura perdida al salir; workers de historial sin RAII ni
  generación; PNG de captura huérfano al descartar por generación; directorios
  del lote sin limpiar; decodificaciones duplicadas del mismo PNG.

## 2. Tabla worker → archivo:línea → canal → generación → coalescing → riesgo

| # | Worker | Archivo:línea | Canal y cota | Generación / vigencia | Coalescing | Riesgo |
|---|---|---|---|---|---|---|
| W1 | `capturador-capture` | `src/ui/capture_flow.rs:250-354` | hilo propio; 1 a la vez por `busy`; updates por `AppHandle` | **sí**: `capture_generation` (:221, comprobada en :290) | no; ~7 updates por captura (A5-09) | PNG huérfano si el resultado se descarta; `busy` recuperable a los 750 ms (`CAPTURE_STALE_GRACE` :69, :150-171) |
| W2 | `capturador-combine` | `src/ui/batch_actions.rs:177-191` | hilo propio; 1 por `busy`; guard `CombineGuard` (:21-60) | **sí**: ticket generación+revisión (:155, :222-260) | 1 update | PNG descartado se borra; si el `Mutex` del Store está ocupado, el borrado va a otro hilo (:295-299); con él libre, `fs::remove_file` en UI (:283-293) |
| W3 | `capturador-discard` | `src/ui/batch_actions.rs:295-299` | hilo corto por descarte; sin cota explícita | n/a (solo borra) | n/a | puede acumularse si se encadenan combines obsoletos; cada uno es breve |
| W4 | `capturador-save` | `src/ui/save.rs:78-104` | hilo propio; 1 por `BusyOp` (`src/ui.rs:172-236`) | no hace falta: `busy` serializa | 1 update | un diálogo nativo sin respuesta deja `busy` ocupado |
| W5 | `capturador-paths` | `src/ui/clipboard_output.rs:11-47` | hilo propio; 1 por `BusyOp` | no hace falta | 1 update | bajo |
| W6 | `capturador-clipboard` | `src/ui/clipboard_output.rs:68-108` | hilo propio; 1 por `BusyOp` | no hace falta | 1 update | decodifica el PNG entero y construye 2 DIBs antes de soltar el RGBA (`src/clipboard/windows.rs:211-235`) |
| W7 | `capturador-history-list` | `src/ui/history_panel.rs:45-92` | hilo propio; `busy` manual | **no** | 1 update + `sync_settings_status` | pánico del worker deja `busy=true` sin recuperación |
| W8 | `capturador-history-restore` | `src/ui/history_panel.rs:161-236` | hilo propio; mantiene el `Mutex` del historial todo el bucle (:170-195) e importa al Store en cada PNG | **no** | 1 update + settings | retiene el historial durante N×(decode+encode+fsync); sin RAII |
| W9 | `capturador-history-preview` | `src/ui/history_panel.rs:261-308` | hilo propio; `busy` manual | **no**: el preview aplica la selección del arranque (:251) | 1 update + settings | preview obsoleto si la selección cambió; sin RAII |
| W10 | `capturador-history-cleanup` | `src/ui/history_panel.rs:368-416` | hilo propio; `busy` manual | **no** | 1 update + settings + segundo scan (`list_newest_first` :383) | sin RAII |
| W11 | `capturador-preferences` (escritor persistente) | `src/ui/settings_bridge.rs:158-175,214-250` | `Mutex<SaveQueue>` + `Condvar`; cola por ruta (1 ruta real) | `superseded` solo en la rama de error (:588-596) | **sí la escritura**; **no las finalizaciones** (:179-199, :241-249) | pérdida de la última escritura al salir (el estático :252 nunca hace `Drop`); `Vec` de completions sin cota |
| W12 | hilos cortos de preferencias (sonda de atajo, reversión, guardado sin ruta) | `src/ui/settings_bridge.rs:415-424,470-490,505-535` | hilo por evento; sin cota | n/a | n/a | ráfagas de cambios pueden crear varios; todos hacen `update` al terminar |
| W13 | `capturador-pin-decode` | `src/pin_runtime.rs:338-361` | **hilo por apertura, sin cota**; comparte `PreviewCache` de 6 (`src/pin.rs:75`) | **no** hay cancelación; el id es monótono (`Registry` :264-280) | no | N pins abiertos = N decodes completos a la vez (límite 256 MB cada uno, `src/pin.rs:412-415`); mismo PNG puede decodificarse dos veces |
| W14 | `capturador-pin-preview` | `src/pin.rs:286-301` | hilo por slot; sin cota global | **sí**: `generation` + `in_flight` + `leases` (`request` :258-283, `land` :307-340) | 1 por slot, salvo que `evict` invalide y otra petición lance otro (:382-389) | con >6 pins el presupuesto desaloja en uso → re-decode y placeholder sin `wake` |
| W15 | miniaturas (decoders de Rune) | `src/panel_thumbs.rs:134-190`; `src/gallery/thumbnails.rs:64-127,189-216`; `src/toast/thumbs.rs:91-118` | `ImageCache` por ventana → cola global `VecDeque` **sin cota**, 4 decoders (`rune-image/src/decode.rs:40-70`); cachés 8 / 48 / 8 | por clave `(id, ruta, escala[, borde])`; una entrada soltada se salta (`decode.rs:110-114`) | sí: reutiliza handle si la clave no cambió | `Thumbs::sync` no recorta por sí mismo (la cota la pone el llamador); al ocultar se sueltan ≤64 handles en UI |
| W16 | `capturador-preferences-cleanup` | `src/preferences/store.rs:82-90` | 1 hilo al arranque; sin join | n/a | n/a | si el proceso sale antes, no termina; best-effort |
| W17 | (sin worker) Store del lote | `src/batch.rs:224-240,359-372` | `Arc<Mutex<Option<Store>>>` compartido por W1/W2/W3/W8 | n/a | n/a | **no hay limpieza** de los directorios `Clipboard/<nanos>-<pid>-<n>`: crecen una vez por ejecución |

**Patrón de referencia ya presente (CÓDIGO):** la lectura de Impr Pant usa
generación + `in_flight` + TTL de instantánea y descarta la respuesta vieja
(`src/ui/printscreen_setting.rs:24-107,114-166`). Es el patrón que falta en
historial y, en parte, en las finalizaciones de preferencias.

## 3. Hallazgos

### A5-01 · Pins: decodificación sin admisión, deduplicación ni cancelación
- **Evidencia (CÓDIGO):** `PinHost::open` lanza `thread::Builder` por apertura
  (`src/pin_runtime.rs:338-352`); el número de pins no está limitado
  (`src/ui/batch_actions.rs:103-106`, `src/ui/gallery_actions.rs:70`). El
  presupuesto de 6 (`src/pin.rs:75`) limita lo **retenido**, no los decodes en
  vuelo. Cada decode usa `max_alloc = 256 MB` y lado 32768
  (`src/pin.rs:412-415`) y decodifica a resolución completa antes de reducir
  (`src/pin.rs:419-425`). Dos aperturas del mismo PNG decodifican por separado:
  la deduplicación ocurre al insertar en la caché (`src/pin.rs:439-467`).
- **Impacto (HIPÓTESIS):** pico de memoria y CPU proporcional al número de pins
  abiertos a la vez, con un techo por hilo de 256 MB; un PNG 8K son ~132 MB.
- **Propuesta:** admisión acotada (1-2 decoders o semáforo) con cola y
  *latest-wins* por id; dedupe por ruta en vuelo; decodificar escalado (por
  ejemplo con `ImageCache::file_scaled_with_limits` de Rune) o bajar
  `max_alloc` al tamaño de preview aceptado.
- **Riesgo:** medio (hay que conservar el contrato «la ventana se abre al
  decodificar» y emitir `Failed`/`Opened` en orden).

### A5-02 · El presupuesto de previews del pin desaloja entradas en uso
- **Evidencia (CÓDIGO):** `PreviewCache::enforce_budget` no mira `leases`
  (`src/pin.rs:168-183`); `evict` limpia `wakers` e invalida la generación
  (`src/pin.rs:382-389`); `request` relanza si `rgba` es `None`
  (`src/pin.rs:258-283`) y la vista lo llama en cada repintado
  (`src/pin.rs:1007-1030`). Con más de 6 pins abiertos, al menos una entrada no
  cabe por definición.
- **Impacto (HIPÓTESIS):** con 7+ pins y repintados, re-decodificación repetida
  de imágenes completas; la ventana desalojada puede quedarse en «Cargando
  vista previa…» porque `evict` borró su waker y el resultado en vuelo se
  descarta sin despertar.
- **Propuesta:** no desalojar slots con `leases > 0` (o dimensionar el
  presupuesto por pins abiertos); desalojar solo los no usados; al invalidar,
  despertar a los wakers para que la vista vuelva a pedir. Alternativa: retener
  una preview de menor resolución para que quepan más.
- **Riesgo:** bajo-medio (sube la memoria retenida, hoy ~28 MB como máximo).

### A5-03 · Finalizaciones de preferencias no coalescidas y pérdida al salir
- **Evidencia (CÓDIGO):** `submit` encadena todas las `completions` pendientes
  (`src/ui/settings_bridge.rs:179-199`) y el worker las ejecuta una a una
  (:241-249). Cada finalización de éxito hace `settings.update` + `panel.update`
  y el panel ejecuta `sync_hud` (:547-622). El escritor vive en un `OnceLock`
  (:252) cuyo `Drop` (:201-212) nunca corre, y `quit` no drena nada
  (`src/ui/panel.rs:181-190`).
- **Impacto:** CÓDIGO para la pérdida (la última escritura pendiente no llega a
  disco al salir; el archivo anterior queda válido porque la escritura es
  temporal + rename); HIPÓTESIS para el coste de una ráfaga de N cambios:
  hasta N finalizaciones y ~2N updates, más los de `sync_hud`.
- **Propuesta:** conservar solo la última finalización por ruta (aplicar la
  acción sobre el estado actual hace idempotentes las intermedias) o marcar las
  viejas como superadas; añadir `flush`/`join` con plazo en el cierre.
- **Riesgo:** bajo (cuidar la rama de error que revierte).

### A5-04 · Workers del historial sin RAII ni generación
- **Evidencia (CÓDIGO):** W7-W10 ponen `busy = true` a mano
  (`src/ui/history_panel.rs:41,157,257,365`) y lo bajan en su update
  (:90,234,306,414). No usan `BusyOp` ni `catch_unwind`; solo la captura tiene
  recuperación por liveness (`src/ui/capture_flow.rs:69,150-171`).
- **Impacto (CÓDIGO):** un pánico antes del update deja `busy` ocupado para
  siempre: la app no vuelve a capturar ni a operar hasta reiniciar.
- **Propuesta:** envolver con `BusyOp` (`src/ui.rs:172-236`) o un guard con
  `catch_unwind`, y añadir generación por operación para descartar
  aterrizajes viejos.
- **Riesgo:** bajo.

### A5-05 · Preview de borrado del historial obsoleto respecto a la selección
- **Evidencia (CÓDIGO):** `preview_history_delete` clona la selección al
  arrancar (`src/ui/history_panel.rs:251`) y al terminar guarda el preview sin
  comprobar la selección actual (:283-298); la selección puede cambiar mientras
  el worker corre. `confirm_history_cleanup` ejecuta el preview guardado
  (:317-360).
- **Impacto (CÓDIGO):** se puede confirmar el borrado de ids que ya no están
  seleccionados. El preview lista los ids, así que no es silencioso, pero la
  pantalla puede mostrar una selección distinta de la que se borra.
- **Propuesta:** sellar el preview con la selección (o su generación) y
  revalidarla antes de aplicarlo y de ejecutarlo.
- **Riesgo:** bajo.

### A5-06 · PNG de captura huérfano al descartar por generación; Store sin limpieza
- **Evidencia (CÓDIGO):** el worker de captura graba el PNG antes de enviar su
  update (`src/ui/capture_flow.rs:271-286`); si la generación cambió, el update
  se ignora (:290-292) y el `Capture` se suelta sin adoptar ni borrar. Combinar
  sí borra sus descartes (`src/ui/batch_actions.rs:222-301`). El Store no tiene
  `Drop` ni limpieza de directorios (`src/batch.rs:224-240`), y cada ejecución
  crea `Clipboard/<nanos>-<pid>-<n>`.
- **Impacto (HIPÓTESIS):** disco; un PNG por recuperación de captura colgada o
  pánico tardío, más un directorio por ejecución. [INV #12] ya señala que el
  historial no toca `Clipboard`.
- **Propuesta:** borrar el PNG en la rama de descarte (respetando rutas del lote,
  como hace combinar) y limpiar por antigüedad los directorios del Store al
  arrancar.
- **Riesgo:** medio (nunca borrar archivos referenciados, de otra instancia viva
  o del usuario; usar edad y comprobación de proceso).

### A5-07 · El mismo PNG se decodifica en varios workers
- **Evidencia (CÓDIGO):** `src/clipboard/windows.rs:211-215` decodifica
  `last` completo; `src/panel_thumbs.rs:173`, `src/gallery/thumbnails.rs:112,203`
  y `src/toast/thumbs.rs:105` piden su miniatura a `ImageCache` **distintas**;
  `src/pin.rs:409` decodifica si se fija. [INV #6] lo inventaría; el detalle de
  worker es que la deduplicación de Rune es por instancia de caché
  (`rune-image/src/cache.rs:1-12`), aunque los hilos decodificadores sí son
  compartidos (`decode.rs:40-48`).
- **Impacto (HIPÓTESIS):** 2-5 decodes completos del mismo archivo por captura,
  en colas/workers distintos, más los 2 DIBs del portapapeles.
- **Propuesta:** una `ImageCache` compartida para panel/galería/aviso con un
  waker compuesto, o pasar los píxeles ya decodificados entre etapas; reutilizar
  el decode del portapapeles para el DIB.
- **Riesgo:** medio (lifetime de la caché compartida y wakers de varias
  ventanas).

### A5-08 · Portapapeles: RGBA y dos DIBs vivos a la vez
- **Evidencia (CÓDIGO):** `src/clipboard/windows.rs:211-235` construye
  `DibV5` y `Dib` antes de soltar `pixels`.
- **Impacto (HIPÓTESIS):** pico ≈ 3× RGBA (a 4K, ~100 MB) dentro del worker,
  sin bloquear la UI.
- **Propuesta:** construir un solo DIB o reutilizar el búfer; medir qué
  formatos leen realmente las apps destino.
- **Riesgo:** bajo-medio (compatibilidad con apps que solo leen el DIB clásico).

### A5-09 · N updates encolados por captura y por acción de ajustes
- **Evidencia (CÓDIGO):** por captura: restore (`src/ui/capture_flow.rs:260`),
  resultado (:289), `sync_hud` → galería/aviso/HUD (`src/ui/session.rs:76,81,97`),
  `sync_gallery` → galería (`src/ui/gallery_actions.rs:32`) y `show_toast`
  → aviso (`src/ui/notices.rs:66`): **7 updates**. Por acción de ajustes:
  `settings.update` + `panel.update` + `sync_hud`
  (`src/ui/settings_bridge.rs:547-622`): **≥5**. Cada fin de `BusyOp`:
  **1** (`src/ui.rs:192-198,225-230`). [A3] S1/S2 documentan el trabajo de frame que hay
  detrás de estos updates.
- **Impacto (HIPÓTESIS):** cola de updates y repintados N por evento; no
  bloquea, pero multiplica el trabajo por frame con ráfagas.
- **Propuesta:** coalescer por ventana (un flag pendiente y un solo update),
  dejar una sola finalización viva en preferencias y usar `update_if` cuando la
  vista pueda decir si cambió algo.
- **Riesgo:** bajo.

### A5-10 · Liberación de recursos grandes en el hilo de UI
- **Evidencia (CÓDIGO):** al ocultar panel/galería/aviso se sueltan handles
  `Image` en UI (`src/ui/panel.rs:101-103`;
  `src/gallery/thumbnails.rs:236-257` vía `set_window_visible`;
  `src/toast/window.rs:102-109`): hasta 48+8+8 handles (a 224 px, ~10 MB de
  píxeles) más el bookkeeping de GPU. Al cerrar un pin, `PinContent::drop`
  → `release_lease` puede soltar ≤4,6 MB en UI (`src/pin.rs:358-376`). El
  borrado del PNG descartado de combinar se hace en UI si el mutex está libre
  (`src/ui/batch_actions.rs:283-293`).
- **Impacto (HIPÓTESIS):** pausa de UI no medida; es el único lugar donde se
  liberan búferes grandes en el hilo de UI.
- **Propuesta:** medir; si duele, mover los drops a un worker de liberación o
  reciclar las cachés.
- **Riesgo:** bajo.

### A5-11 · Miniaturas: cota por convención y sin cancelación
- **Evidencia (CÓDIGO):** `Thumbs::sync` no recorta por sí mismo
  (`src/panel_thumbs.rs:134-190`); el tope 8 lo aplica el llamador
  (`src/ui/batch_actions.rs:315-322`). La galería sí recorta
  (`src/gallery/thumbnails.rs:236-257`). Las peticiones van a la cola global de
  Rune, sin cota (`decode.rs:48-64`); una entrada soltada antes de decodificar
  se salta (`decode.rs:110-114`), así que no quedan RGBA huérfanos, pero el
  trabajo ya pedido no se cancela.
- **Impacto (HIPÓTESIS):** hasta 48+8+8 decodes encolados tras un lote grande;
  la latencia hasta la primera miniatura visible no está medida.
- **Propuesta:** recortar dentro de `Thumbs`; medir la longitud máxima de la
  cola de Rune y el tiempo hasta la primera miniatura.
- **Riesgo:** bajo.

### A5-12 · Registro de pins sin cancelación ni `close` programático
- **Evidencia (CÓDIGO):** el id se inserta en el registro cuando se encola la
  ventana (`src/pin_runtime.rs:364-372`) y solo se retira en
  `on_window_released` (:385-406). La documentación menciona `PinHost::close`
  (:164-165) pero no existe tal método; `open_count` (:375) alimenta la guarda
  de retención del historial (`src/ui/history_panel.rs:330`).
- **Impacto (CÓDIGO):** si la ventana nunca llega a crearse (cierre en curso),
  el id queda en el registro para siempre y bloquea la limpieza del historial.
  Además no hay forma de cancelar un decode pendiente.
- **Propuesta:** no insertar hasta `on_created`; añadir `close(id)` que cancele
  el decode y libere el registro.
- **Riesgo:** bajo.

## 4. Propuestas (sin implementar): impacto y riesgo

| # | Propuesta | Hallazgos | Impacto | Riesgo | ¿Medir antes? |
|---|---|---|---|---|---|
| P1 | Admisión acotada + *latest-wins* para decodes de pin | A5-01 | Acota el pico a N×preview en vez de N×imagen completa | Medio | sí (M2) |
| P2 | Decodificar escalado o `max_alloc` proporcional al destino | A5-01 | Reduce el pico por decode | Medio | sí (M3) |
| P3 | No desalojar previews con `leases > 0`; despertar al invalidar | A5-02 | Evita churn y placeholders atascados | Bajo-medio | sí (M2) |
| P4 | Coalescer finalizaciones de preferencias y drenar al salir | A5-03 | Menos updates; no perder la última escritura | Bajo | sí (M6) |
| P5 | `BusyOp`/guard + generación en workers de historial | A5-04 | Elimina el bloqueo permanente por pánico | Bajo | no |
| P6 | Sellar el preview de historial con la selección | A5-05 | Evita borrar algo distinto de lo mostrado | Bajo | no |
| P7 | Borrar el PNG de captura descartado; limpiar Store por edad | A5-06 | Evita huérfanos en disco | Medio | sí (M5) |
| P8 | Compartir decodificación entre panel/galería/aviso/portapapeles | A5-07, A5-08 | 2-5 decodes menos por captura | Medio | sí (M1) |
| P9 | Coalescer updates por ventana | A5-09 | Menos repintados por evento | Bajo | sí (M1) |
| P10 | Recortar dentro de `Thumbs`; medir cola de Rune | A5-11 | Cota real y latencia conocida | Bajo | sí (M7) |
| P11 | `PinHost::close` y registro solo tras `on_created` | A5-12 | Cancelación y registro honesto | Bajo | no |

## 5. Qué necesita medición

| # | Qué | Dónde | Para qué |
|---|---|---|---|
| M1 | Updates/repintados encolados por captura y por ráfaga de ajustes; decodes del mismo PNG por captura | A5-07, A5-09 | Magnitud real antes de coalescer |
| M2 | Memoria y frecuencia de re-decode con 6, 7, 10 pins abiertos (1080p/4K/8K) | A5-01, A5-02 | Dimensionar el presupuesto y la admisión |
| M3 | Tiempo y pico de `decode_preview` a resolución completa vs escalada | A5-01 | Justificar P2 |
| M4 | Coste de soltar ≤64 handles de miniatura en UI al ocultar | A5-10 | Decidir si hace falta un worker de liberación |
| M5 | Tamaño acumulado de `Capturador/Clipboard` y PNG huérfanos por ejecución | A5-06 | Justificar P7 |
| M6 | Latencia de fsync de preferencias en ráfaga y pérdida al salir | A5-03 | Decidir flush con plazo |
| M7 | Longitud máxima de la cola de decodificación de Rune y tiempo a la primera miniatura | A5-11 | Confirmar que no hace falta backpressure |
| M8 | Pico del worker de portapapeles a 4K | A5-08 | Decidir si reducir formatos |
| M9 | Retención/scan del historial con 1000/5000 entradas | W7-W10 | Ya identificado en [INV #8]; aquí solo confirmar que el worker sigue siendo el sitio correcto |

## 6. Lo que este informe no cubre

- Trabajo por frame, poll e idle de las vistas: [A3] y [INV #13].
- Benchmarks: no se ejecutó ninguno (regla de la tarea).
- Atajos, bandeja y plataforma fuera de los workers listados; sus hilos no se
  auditaron aquí.
