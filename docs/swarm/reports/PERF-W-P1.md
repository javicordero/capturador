# PERF-W-P1 · Pin: admisión acotada, generación y presupuesto sin desalojo en uso

- **Fecha:** 2026-12-12 · **Ámbito:** `src/pin.rs` (único archivo de código
  tocado) y este informe. `src/pin_runtime.rs` se leyó y no necesitó cambios:
  su `open` ya decodifica en un hilo worker y la admisión se aplica dentro de
  `PinContent::from_png`.
- **Reglas respetadas:** sin `unsafe`, sin dependencias nuevas, API pública
  igual (solo se añadió estado privado), misma imagen final, sin commits ni
  push. `perf_bench.rs`, `Cargo.toml` y los archivos de otros workers no se
  tocaron.
- **Base de lectura:** `AGENTS.md`, `docs/lecciones-ecosistema.md`,
  `docs/swarm-status.md` («Ronda de rendimiento») y los informes
  [PERF-A1](PERF-A1-memoria.md), [PERF-A2](PERF-A2-copias.md),
  [PERF-A5](PERF-A5-workers.md) y [PERF-BASE-2](PERF-BASE-2.md).
- **Etiquetas:** **C** = hecho comprobado en código o en una prueba ejecutada;
  **H** = estimación deducida, **no medida** (no hay sonda de working set).

## 1. Resumen

Tres cambios en el camino de previsualizaciones del pin:

1. **Admisión acotada** de decodificaciones concurrentes (2) compartida por la
   apertura de pins y la re-decodificación de previews desalojadas.
2. **Cancelación por generación más estricta:** además de descartar el
   resultado viejo al llegar (ya existía), un worker que esperaba turno
   comprueba la generación **antes de decodificar** y abandona si la petición
   dejó de ser la vigente.
3. **El presupuesto ya no desaloja previews en uso:** cada pin mantiene un
   lease (referencia) sobre la suya mientras su ventana vive, y el LRU solo
   desaloja entradas sin uso. Se acabó el ciclo desalojo → re-decode → desalojo
   con más de 6 pins abiertos.

Además, el decode suelta la imagen completa antes de materializar el RGBA de la
preview, que es la única reducción de pico alcanzable sin cambiar la imagen
mostrada con el decodificador disponible (ver §3).

## 2. Cambios (archivo:línea)

| Archivo:línea | Cambio | Por qué |
|---|---|---|
| `src/pin.rs:93` | `MAX_CONCURRENT_DECODES = 2` | Acotar decodes simultáneos: cada uno materializa el PNG completo (A5-01). |
| `src/pin.rs:97-165` | `DecodeGate` (`Mutex<GateState>` + `Condvar`), `GateState::try_acquire/release` y `DecodePermit` RAII | Admisión sin dependencias ni hilos nuevos: los que esperan son los workers ya lanzados. El permiso se suelta también en error o pánico. |
| `src/pin.rs:174-193` | `PreviewCache` guarda `Arc<DecodeGate>`; `new()` lo crea; `decodes()` privado | Una sola admisión por presupuesto, compartida por aperturas y re-decodes. |
| `src/pin.rs:264-295` | `enforce_budget` elige víctima solo entre entradas `!is_in_use()` (con presupuesto 0 se conserva el modo explícito «no retener nada») | No desalojar previews en uso (A5-02): sin churn ni placeholders atascados. |
| `src/pin.rs:399-433` | `spawn` espera el permiso y comprueba `is_current` antes de decodificar | Admisión en la re-decodificación y cancelación por generación antes de gastar CPU/memoria. |
| `src/pin.rs:511-521` | `PreviewSlot::is_in_use` (leases > 0) e `is_current(generation)` | Lógica pura del desalojo y de la cancelación, comprobable sin hilos. |
| `src/pin.rs:565-568` | `decode_preview`: `drop(original)` entre `thumbnail` y `into_rgba8` | El RGBA de la preview no coexiste con la imagen completa: menos pico (ver §3). |
| `src/pin.rs:586-630` | `from_png` toma permiso de admisión antes de decodificar y hace el lease **antes** de insertar en el presupuesto | La entrada recién abierta ya está en uso cuando `enforce_budget` la evalúa; si otra ventana registró la misma ruta, usa la canónica y suelta la copia. |

`pin_runtime.rs` no cambia: la apertura sigue siendo un hilo worker por pin y
la ventana se abre al decodificar; la admisión acota cuántos decodifican a la
vez.

## 3. Pico de decode: qué se redujo y qué no es posible

**Sí se redujo (C el cambio, H la magnitud):** antes, `thumbnail(...)` y
`into_rgba8()` se encadenaban con la imagen completa aún viva. Ahora la imagen
completa se suelta antes de crear el RGBA final. Con preview 1080×608
(2 626 560 B RGBA) y miniatura RGB de 1 969 920 B:

| Fuente | Antes (H) | Después (H) | Ahorro |
|---|---:|---:|---:|
| 1080p PNG RGB8 (6,22 MB original) | ~10,82 MB | ~8,19 MB | ~2,63 MB |
| 4K PNG RGB8 (24,88 MB original) | ~29,48 MB | ~26,85 MB | ~2,63 MB |
| 8K PNG RGB8 (99,53 MB original) | ~104,13 MB | ~101,50 MB | ~2,63 MB |
| PNG RGBA con alfa | F·4 + 2,63 MB | igual | 0 (la miniatura ya es RGBA) |

El ahorro es constante en bytes (el RGBA de la preview), así que pesa más a
1080p (−24 %) que a 8K (−2,5 %). Las capturas reales son RGB8 si son opacas
(CAP-PNG-01), que es el caso que mejora. Los «picos» de PERF-BASE-2
(10 920 960 B a 1080p y 35 804 160 B a 4K) son la convención teórica
«RGBA original + preview» que imprime el arnés; el arnés es de otro worker y no
se tocó. **Ninguna de estas cifras es una medición de working set** (H).

**No es posible más reducción sin cambiar la imagen mostrada (C):**

- `image` 0.25.10 (feature `png`) no ofrece decode escalado ni por filas del
  PNG en su API pública: `PngDecoder` solo decodifica la imagen completa
  (`ImageDecoder::read_image`) y en esta versión ni siquiera existe
  `ImageDecoder::thumbnail` (solo hay un TODO en el decodificador APNG).
- El decodificador escalado por filas de Rune (`rune_image::ImageCache::file_scaled`)
  no se reexporta públicamente desde `rune` (solo `pub(crate) use
  rune_image::pixels`), y este módulo usa el crate `image`, no `rune_image`;
  usarlo exigiría una dependencia nueva (prohibida).
- Bajar `max_alloc` (hoy 256 MB) o el lado máximo (32768) rechazaría capturas
  grandes que hoy se abren: sería un cambio de comportamiento visible.
- Reproducir la miniatura fila a fila requeriría el lector de filas del crate
  `png` (transitivo, no declarado) y replicar bit a bit el filtro de
  `thumbnail`; riesgo alto para una ganancia que ya no es la dominante.

**Admisión:** con el tope 2, el pico agregado de decodificaciones en vuelo pasa
de «N × pico por decode» (N pins abiertos) a «≈2 × pico por decode» (H). Es el
efecto que no se puede medir con el arnés actual.

## 4. Pruebas

- `cargo test --locked pin::tests` → **25 passed, 0 failed** (C).
- `cargo test --locked pin_runtime::tests` → **10 passed, 0 failed** (C).
- `cargo check --locked --tests` → OK, 0 errores. Los 2 avisos que salieron son
  de `gallery/selection.rs` y `gallery/view.rs`, archivos de otro worker en
  curso; `pin.rs` no generó ninguno (C).
- Pruebas nuevas de la lógica pura:
  - `admission_gate_bounds_concurrent_decodes` (`pin.rs:1455`): el tope no se
    supera y el permiso se libera.
  - `admission_gate_wakes_a_waiter_when_a_permit_is_released`
    (`pin.rs:1479`): un worker bloqueado despierta al soltar el permiso.
  - `queued_request_is_no_longer_current_after_eviction_or_close`
    (`pin.rs:1507`): la generación deja de ser vigente al desalojar o cerrar.
  - `preview_budget_never_evicts_a_preview_in_use` (`pin.rs:1256`): 3 pins con
    presupuesto 2 siguen decodificados; al cerrar uno se libera.
  - `preview_budget_evicts_the_least_recently_used_unused_entry`
    (`pin.rs:1298`): las entradas sin uso sí se desalojan por LRU y sueltan el
    RGBA.
- **Humo del bench** (`perf_bench::pin_preview_decode_1080p_4k`, release, una
  pasada, sin control de carga; **no es resultado**): 1080p 30,0–32,4 ms y 4K
  62,3–70,1 ms, frente a la mediana de PERF-BASE-2 28,1 y 64,5 ms. Está dentro
  del ruido: con un solo decode la admisión no añade coste apreciable.

## 5. Riesgos

- **Memoria retenida con muchos pins:** al no desalojar previews en uso, con
  más de 6 pins el presupuesto se supera a propósito (≤ ~4,67 MB por pin
  abierto). Es el precio de no re-decodificar en bucle; al cerrar un pin se
  libera su entrada. Si se quisiera un tope duro habría que decidir producto
  (¿cerrar o degradar pins?), no hacerlo en silencio.
- **Latencia de apertura:** con más de 2 decodes en vuelo, la apertura espera
  turno. La UI no se bloquea (los workers esperan), pero una ráfaga de pins
  tarda más en abrirse.
- **Presupuesto 0:** conserva el modo explícito «no retener nada» (lo usan
  escenas y pruebas); en ese modo sí puede desalojar una preview en uso.
- **Orden de cerrojos:** se mantiene `caché → estado`; la puerta de admisión
  nunca se toma con la caché bloqueada. Revisado a mano; las pruebas de
  async/desalojo lo ejercitan.
- **Comportamiento visible:** idéntico (misma miniatura y mismo RGBA final); solo
  cambia cuándo se retiene o suelta memoria.

## 6. Pendiente

- **Medir** el pico real de working set (falta sonda de memoria, hueco de
  PERF-A1 §6) para confirmar el ahorro estimado y el efecto de la admisión con
  6/7/10 pins a 1080p/4K/8K.
- **Liberación de buffers grandes fuera del hilo de UI:** no existe hoy un
  patrón de cola de liberación y no se añadieron hilos sin evidencia; cerrar un
  pin sigue soltando ≤ ~4,6 MB en el hilo de UI (A5-10).
- Validación en vivo con varios pins abiertos y en Linux (la lógica es
  independiente de plataforma, pero solo se ejecutó la suite en Windows).
