# PERF-W-O1 · Overlay de región: memoria del back buffer y CPU de píxeles

- **Fecha:** 2026-12-12
- **Alcance:** `src/platform/capture/windows/` (gdi, overlay) y sus módulos
  puros (`pixels`, `limits`, docs de `capture/mod.rs`). Sin tocar `ui/`,
  `batch`, `Cargo.toml` ni `perf_bench.rs`. Sin commits ni push.
- **Etiquetas:** **C** = hecho verificado en código o prueba; **H** = hipótesis
  o cálculo, sin medición real de memoria.
- **Unidades:** MB = 10^6 B, MiB = 2^20. `F(w,h) = w·h·4` (1080p = 8,29 MB;
  4K = 33,18 MB; 8K = 132,71 MB = 126,56 MiB).

## 0. Resumen

1. `PaintBuffer` ya no retiene un frame completo durante el bucle modal:
   `release()` lo libera tras los primeros pintados y `plan_paint_buffer`
   encoge cuando la región baja y topa por presupuesto agregado.
2. Presupuesto agregado nuevo: `MAX_OVERLAY_BYTES` = 384 MiB (3× el tope por
   DIB). El back buffer solo recibe lo que resta tras los dos DIB y nunca más
   de un frame.
3. El `dimmed` se libera antes del recorte: el pico en el momento del recorte
   baja de 3F a 2F (a 8K, de 398,1 MB a 265,4 MB).
4. `darken_pixels` y `crop_bgra_to_rgba` reescritos con iteradores seguros
   (`as_chunks`, `zip`, tabla de 256 B): 4K medido ~−23 % y ~−25 % (humo).

## 1. Memoria

### 1.1 Cambios

| Archivo:línea | Cambio |
|---|---|
| `windows/gdi.rs:217` | `PAINT_SHRINK_SLACK = 4` (área): no se reasigna si lo retenido es ≤ 4× lo pedido. |
| `windows/gdi.rs:222` | `PAINT_GROW_FACTOR = 2` por dimensión: al asignar reserva 4× el área, justo el margen de recorte (histéresis, sin reasignar por cada movimiento). |
| `windows/gdi.rs:243` | `plan_paint_buffer(current, w, h, max_bytes)` pura: `Reuse` / `Allocate` / `TooLarge`. |
| `windows/gdi.rs:300` | `ensure` ahora recibe `max_bytes`, encoge y reutiliza según el plan. |
| `windows/gdi.rs:379` | `release()`: libera el bitmap conservando el DC. |
| `windows/gdi.rs:393` | `Drop` delega en `release()` y solo borra el DC. |
| `windows/overlay.rs:727` | `paint` calcula el presupuesto con `overlay_paint_budget(width, height)` antes de `ensure`. |
| `windows/overlay.rs:1526` | Tras `UpdateWindow` (primeros frames completos) se llama `buffer.release()`. |
| `windows/overlay.rs:1630` | `drop(dimmed_dib)` antes de `region_from_outcome`. |
| `limits.rs:22` | `MAX_OVERLAY_BYTES = 3 × MAX_SNAPSHOT_BYTES` = 384 MiB. |
| `limits.rs:31` | `overlay_paint_budget(w,h)`: `min(MAX_OVERLAY_BYTES − 2F, F)`, saturante. |
| `capture/mod.rs:148-159` | Documentación de memoria actualizada al presupuesto agregado. |

### 1.2 Antes / después (teórico, H salvo lo marcado)

| Medida | Antes | Después | Nota |
|---|---:|---:|---|
| `PaintBuffer` retenido tras el primer frame | F (33,18 MB @4K; 132,71 MB @8K) durante todo el bucle modal | 0 B tras `release`; durante el bucle ≤ 4× el `dirty`, topado | Código C, bytes H |
| Pico en el recorte (original + dimmed + salida) | 3F = 99,53 MB @4K; 398,13 MB @8K | 2F = 66,36 MB @4K; 265,42 MB @8K | Código C, bytes H |
| Pico agregado de buffers propios (bucle) | 3F sin tope (A1 estimaba 5F con DWM y salida) | ≤ `MAX_OVERLAY_BYTES` = 384 MiB; back buffer solo con el resto | C |
| Superficie DWM | ~F (fuera del proceso) | ~F, sin cambio | H |

Con los topes actuales (un DIB ≤ 128 MiB) el presupuesto agregado siempre
alcanza para un frame completo de back buffer; el tope se vuelve efectivo si
sube el límite por DIB o si se añade otro buffer. El objetivo de retención lo
resuelve `release`: tras el primer frame el bucle modal ya no guarda un frame.

## 2. CPU

### 2.1 Cambios

| Archivo:línea | Cambio |
|---|---|
| `pixels.rs:31` | `crop_bgra_to_rgba`: por filas con `as_chunks::<4>()` + `zip`; los límites se comprueban una vez por fila y el interior usa arrays `[u8; 4]` sin comprobaciones por píxel. Mismos bytes. |
| `pixels.rs:105` | `DIM_TABLE` de 256 B con `dim_channel` evaluado en compilación. |
| `pixels.rs:119` | `darken_pixels`: dos píxeles por iteración (`as_chunks_mut::<8>`) + cola de 4 B; mismo tratamiento de restos que antes (1-3 B ignorados). |

Sin `unsafe` nuevo fuera de la envoltura GDI existente; sin dependencias nuevas.

### 2.2 Medido (humo, `perf_bench::overlay_pixels_1080p_4k`, release)

Misma máquina, una pasada antes (árbol original) y tres después; con carga de
fondo de otros workers, así que solo es indicativo.

| Fase | Antes (1 pasada) | Después (3 pasadas, mediana; rango) | Lectura |
|---|---:|---:|---|
| overlay/dim 1080p | 2,5 ms | 1,8 (1,8–1,8) | −28 % |
| overlay/crop 1080p completo | 2,6 ms | 1,8 (1,8–2,1) | −31 % |
| overlay/dim 4K | 9,2 ms | 7,1 (6,8–10,5) | −23 % |
| overlay/crop 4K completo | 9,9 ms | 7,4 (6,4–10,4) | −25 % |
| overlay/crop 4K región 1920x1080 | 2,6 ms | 2,4 (1,7–2,9) | −8 % |

La segunda pasada salió peor en todas las métricas (carga ajena): los rangos lo
reflejan. Contra PERF-BASE-2 (dim 4K 9,7; crop 4K 11,3) la mejora es mayor, pero
no es una comparación controlada. El ahorro de `darken` se confirmó además con
un banco aislado fuera del repo: tabla ~1,8× sobre la aritmética por canal.

## 3. Pruebas

- `cargo test --locked platform::capture::` → **151 pasadas, 0 fallidas,
  1 ignorada**.
- `cargo check --locked --tests` → OK (2 avisos `dead_code` en
  `panel_thumbs.rs`, archivo de otro worker, ajenos a este cambio).
- Nuevas pruebas:
  - `gdi::tests::paint_buffer_plan_grows_with_slack_shrinks_and_respects_budget`
    (crecer, reutilizar en el límite 4×, encoger, presupuesto, extents absurdos).
  - `gdi::tests::paint_buffer_release_and_shrink_keep_gdi_handles_balanced`
    (tamaños retenidos y reutilización del DC tras `release`).
  - `pixels::tests::darken_pixels_matches_dim_channel_on_pairs_tail_and_remainder`
    (255 píxeles, cola de 4 B, resto de 3 B intacto y longitudes límite).
  - `pixels::tests::crop_matches_naive_reference_for_every_rect_of_a_small_frame`
    (los ~630 rectángulos de un frame 7×5 contra una referencia ingenua).
  - `limits::tests::*` (tope por DIB, presupuesto agregado 1080p/4K/8K,
    saturación y constante).

## 4. Riesgos

- **Reasignación durante el arrastre:** crecer/encoger con holgura 4× amortiza
  las asignaciones, pero `CreateDIBSection` no está medido en el flujo real;
  si molesta, se puede subir `PAINT_GROW_FACTOR`.
- **`release` antes del bucle:** el siguiente `WM_PAINT` vuelve a asignar. Si
  GDI falla, cae al pintado directo (mismos píxeles).
- **Pintado directo:** al superar el presupuesto se pierde la garantía de
  doble búfer (posible parpadeo), nunca los píxeles. Con los topes actuales no
  ocurre en resoluciones reales.
- **El tope agregado no muerde hoy:** documentado en `limits.rs`; es una
  garantía para cambios futuros, no una reducción medible actual.
- **Sin prueba automática de `run_overlay`:** exige ventana real; `release` y
  `drop(dimmed_dib)` se cubren indirectamente con las pruebas de `gdi` y de
  pintado.

## 5. Pendiente

- Sonda de memoria real (WorkingSet por fase) a 1080p/4K/8K: el arnés actual
  solo imprime bytes teóricos; el antes/después de memoria es H.
- Reconsiderar el pico del bucle en arrastre a pantalla completa: si se quiere
  bajar de 3F, haría falta un tope de back buffer menor que un frame (degradando
  el doble búfer solo para `dirty` enormes) o compartir memoria entre DIBs, que
  GDI no permite de forma segura.
- Medir el coste real de reasignar el DIB durante un arrastre (hoy solo H).