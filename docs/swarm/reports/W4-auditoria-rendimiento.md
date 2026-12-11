# Auditoría real de rendimiento y fiabilidad

Fecha: 2026-12-08. Build auditado: `cargo build --release --locked`
(`target\release\capturador.exe`, 35.774.464 bytes). Windows 11 26300,
1920×1080 lógicos al 200 % (DPI 192), GPU RTX 4080 SUPER. Todo lo marcado como
**medido** sale de `Get-Process`/`Stopwatch` sobre el binario release; lo marcado
como **estimado** es cálculo a partir del código y no se presenta como medición.

## 1. Reposo (medido)

Método: se lanzó el binario release, se ocultó la ventana principal con
`ShowWindow(SW_HIDE)` a los 6 s (equivalente a quedar en bandeja) y se muestreó
cada 5 s durante 95 s. CSV: `docs/swarm/reports/measure-idle-final.csv`
(se conservan `measure-idle-tray.csv` y `measure-idle-visible.csv`).

| Métrica | Valor medido |
|---|---|
| CPU total en 95 s oculto | **0.031 s** (≈0.033 % de un núcleo) |
| CPU en 65 s con panel visible | **0.031 s** (≈0.048 %) |
| Working set estable | **102.2 MB** |
| Memoria privada | **105.0 MB** |
| Hilos | 16 (21 al arrancar, baja al estabilizarse) |
| Handles | 511 (520 al arrancar) |
| Crecimiento durante la muestra | 0 MB de WS, 0 s de CPU acumulada |

Conclusión: **no hay timers ni sondeos periódicos** en reposo. El coste es el
baseline de Rune/wgpu y de las ventanas ocultas (panel, HUD, galería, ajustes,
editor), no trabajo propio. El único `poll` de la app era `gallery::poll`, que
solo corre con la galería visible y ahora es no-op si nada cambió.

## 2. Arranque (medido)

| Hito | Medido |
|---|---|
| Ventana nativa creada (`MainWindowHandle`) | **107 ms** |
| WS a los 240 ms | 56 MB |
| WS estabilizado (≈410 ms) | **102 MB** |
| CPU acumulada hasta estabilizar | **0.219 s** |

Los módulos se crean todos al arrancar: panel, HUD, galería, ajustes, editor,
bandeja y PinHost. La carga de preferencias es pequeña; no se leen capturas ni
miniaturas hasta que hay lote. El registro de atajos ocurre en `on_created` del
panel y en la sesión real midió «3/3 atajos».

## 3. Captura (diseño + estimación; sin medición end-to-end)

No se midió hotkey→overlay porque exige inyectar una pulsación o cancelar el
overlay con entrada sintética, prohibido en esta sesión. Lo que sí está en el
código:

- `capture.rs` mantiene **dos DIB BGRX completos** (original + atenuado), un
  **back buffer de pintado** del mismo tamaño y el **RGBA del recorte**; el
  peor caso documentado es **≈5·w·h·4** (cabecera del módulo, líneas 148–160).
  Para 3840×2160: **≈166 MB** de pico; el tope por DIB es 128 MiB, pero el
  agregado no está topado (peor caso teórico ≈640 MiB).
- `hide_windows` hace `DwmFlush` por superficie propia (hasta 3: panel, HUD,
  galería) y el worker hace otro `sync_compositor` → hasta ~4 refrescos; a
  60 Hz son **≈67 ms** de espera de composición en el peor caso (estimado).
  El informe F-06 ya cifraba hasta ~50 ms por las ocultaciones.
- El snapshot es un `BitBlt` de frame completo + copia/oscurecido; a 4K son
  ~33 MB por DIB (estimado 10–40 ms de GDI, no medido).
- Tras `capture()` retorna, los DIB y el back buffer se liberan **antes** de
  escribir PNG y publicar el portapapeles; el snapshot no se retiene. El RGBA
  del recorte sí se copia al `Store` (PNG) y se libera.
- `WM_MOUSEMOVE` invalida solo la unión anterior/nueva + banda de etiqueta; se
  corrigió el caso de rectángulos ya recortados idénticos (W2), que reinvalidaba
  la banda completa.
- **Estimación**: hotkey→primer pintado ~**80–200 ms** en release a 4K, dominado
  por DwmFlush + creación del overlay; no validado visualmente. F1-01 sigue
  abierto.

## 4. Portapapeles (código + estimación)

`clipboard::publish` lee el PNG, lo decodifica a RGBA y publica **cuatro
representaciones**: `CF_HDROP` (rutas), `PNG`, `CF_DIBV5` y `CF_DIB`. Cada
`Memory::new` copia los bytes a un `HGLOBAL` (memcpy completo). Para 4K:

| Buffer | Tamaño aprox. |
|---|---|
| RGBA decodificado (temporal) | 33.2 MB |
| CF_DIB (40 + 4wh) | 33.2 MB |
| CF_DIBV5 (124 + 4wh) | 33.2 MB |
| Copias HGLOBAL de ambos DIB | 66.4 MB |
| PNG (bytes + HGLOBAL) | 2 × tamaño del PNG (p. ej. 2×10 MB) |

Pico **≈180–200 MB** por publicación de una captura 4K (estimado; 1080p ≈45 MB).
Se ejecuta en un hilo worker (`capturador-*`), no en UI. El formato es eager: no
hay delayed rendering (`WM_RENDERFORMAT`). Hacerlo lazy exigiría una ventana
propietaria con wndproc propio y soporte por formato; coste alto y riesgo de
compatibilidad. Mejora segura propuesta: escribir el DIB directamente en el
`HGLOBAL` bloqueado (evita 2 copias de 33 MB) o publicar solo `CF_DIBV5` +
`CF_DIB` cuando el destino no pida PNG; decisión de compatibilidad.

## 5. Memoria del lote e historial

- `Batch` guarda solo `id`, `created`, dimensiones y `PathBuf`: **~0.2 MB por
  1000 capturas** (estimado). Los píxeles viven en PNGs del store en disco.
- Miniaturas del panel: antes se cacheaban todas las capturas del lote; ahora
  **máximo 8** (`PANEL_THUMB_CACHE_LIMIT`), suficiente para 5 visibles + margen.
  Prueba: lote de 40 → 8 entradas.
- Galería: cachea **todas** las miniaturas del lote (HashMap por id). Con 1000
  capturas y miniaturas de ~224 px (~200 KB) serían **~200 MB** (estimado). Es
  el mayor riesgo de memoria al acumular; requiere decisión (LRU/cap o
  decodificar solo lo visible) porque cambia el comportamiento de scroll.
- Historial: lista metadatos (≈100 B/entrada), búsqueda y filtros en memoria
  sobre un único `scan()`; vista previa/borrado y restauración corren en worker.
  Cargar el historial no lee imágenes.
- Limpieza: escanea candidatos y ejecuta en worker; respeta leases y archivos
  ajenos.

## 6. OCR y editor

- OCR: lectura/decodificación y `recognize` ocurren en workers
  (`capturador-ocr-load` y `capturador-ocr`); la UI queda en `busy` y recibe el
  resultado por callback. **No hay cancelación ni timeout** de un trabajo ya
  encolado; un backend colgado mantendría la app ocupada (riesgo bajo, coste M).
- Editor: la carga de PNG **decodificaba en el hilo de UI** dentro de
  `editor.update`; ahora se decodifica en `capturador-editor-load` y se pasa un
  `EditDocument` ya listo.
- Combinar: antes combinaba → codificaba PNG → lo volvía a decodificar en UI;
  ahora combina en worker y crea el `EditDocument` en el mismo worker. Se
  eliminan una codificación y una decodificación completas.
- Las operaciones del editor (recorte, giro, anotaciones) siguen aplicándose en
  el hilo de UI al pulsar; en 4K/8K pueden bloquear decenas de ms. Moverlas a
  worker exige serializar el documento y el undo/redo (coste M, riesgo medio).
- El editor **no tiene tema claro**: la vista fija `Color::WHITE/BLACK`; se
  retiró el campo de tema a medio integrar para no simular soporte.

## 7. Hallazgos priorizados

| # | Hallazgo | Evidencia | Impacto usuario | Coste | Riesgo | ¿Medible auto? | Estado |
|---|---|---|---|---|---|---|---|
| 1 | Pico de memoria del overlay ≈5·w·h·4; sin tope agregado | `capture.rs` 148–160 | Alto en 4K/8K o multi-monitor: cientos de MB y posible fallo de asignación | M | Medio (F1-01) | Parcial (contabilidad pura; GDI real no) | Abierto, requiere decisión |
| 2 | Portapapeles eager: 4 formatos y copia a HGLOBAL; ~180–200 MB a 4K | `clipboard.rs` publish + `Memory::new` | Alto al copiar 4K; pico transitorio y CPU de memcpy | M | Bajo (directo) / Alto (lazy) | Sí (tamaños/fórmulas en test) | Propuesta |
| 3 | Galería cachea todas las miniaturas | `gallery.rs` `thumbnails` | Alto con lotes grandes (~200 MB/1000) | M | Medio (scroll) | Sí (len/mem estimada) | Requiere decisión |
| 4 | Baseline Rune ~102 MB con 5 ventanas creadas al arrancar | medido | Medio: app de bandeja con 100 MB en reposo | M–H | Medio | Sí (WS) | Requiere decisión (lazy/release GPU) |
| 5 | Editor decodificaba PNG en UI | `open_editor_for_last` | Medio: congelación perceptible con 4K | S | Bajo | Sí (test de hilo/carga) | **Corregido** |
| 6 | Combinar codificaba y decodificaba de más | `combine_batch` | Medio en imágenes grandes | S | Bajo | Sí | **Corregido** |
| 7 | `gallery::poll` reconstruía HashMap/BTreeSet cada frame | `sync_thumbnails` | Bajo-medio con galería abierta | S | Bajo | Sí (test no-op) | **Corregido** |
| 8 | Miniaturas del panel sin tope | `sync_thumbs` | Medio con lotes largos | S | Bajo | Sí (test 40→8) | **Corregido** |
| 9 | OCR sin cancelación/timeout | `ocr_worker` | Bajo (backend colgado) | M | Bajo | Difícil | Abierto |
| 10 | Operaciones de editor en UI | `editor.rs` | Medio en 8K | M | Medio | Parcial | Abierto |
| 11 | Latencia hotkey→overlay sin medir | diag `CAPTURADOR_DIAG` | Percepción de lentitud | S (benchmark) | Bajo | Sí con modo bench | Pendiente de instrumentar |
| 12 | F1-01 parpadeo / R-01b recuadro | plan + informes | Alto | M | Medio | No (visual) | Abiertos |
| 13 | Editor sin tema claro | `editor.rs` colores fijos | Medio visual/coherencia | S–M | Bajo | Sí (render) | Abierto |
| 14 | Panel `no_activate` deja Ctrl+S/Esc sin efecto | `ui.rs` on_key + opciones | Bajo (los botones funcionan) | S | Bajo | Sí | Documentado |
| 15 | DPI mixto y bandeja tras Explorer sin validar físicamente | Rune PMv2 / `TaskbarCreated` | Bajo–medio | S | Bajo | No | Manual |

## 8. Cambios aplicados (bajo riesgo)

1. **Carga del editor fuera del hilo de UI**: `EditDocument::from_png` en
   `capturador-editor-load`; `apply_loaded_document` en UI.
2. **Combinar sin round-trip PNG**: `EditDocument::from_rgba_image` en el worker.
3. **Tope de miniaturas del panel**: solo las 8 primeras del lote.
4. **`gallery::poll` no-op** cuando ítems y escala no cambiaron (generación +
   escala), sin reasignar mapas cada frame.

Pruebas nuevas: `repeated_sync_with_unchanged_items_is_a_noop`,
`panel_thumbnail_cache_is_bounded_even_with_a_long_batch` y las existentes de
editor/combinar. Resultado: **401/401** (1 ignorada) y **426/426** con OCR.
Release compilado.

## 9. Decisiones pendientes del usuario

- ¿Merece la pena reducir el pico del overlay (tope agregado o reutilizar el DIB
  atenuado como back buffer) aceptando riesgo en el flujo de recuadro?
- ¿Portapapeles lazy o solo evitar copias de HGLOBAL?
- ¿Cap/LRU de miniaturas de galería (cambia el scroll) y cuántas?
- ¿Crear ajustes/editor/galería bajo demanda o liberar GPU al ocultar, a cambio
  de más latencia al abrirlos?
- ¿Priorizar editor en tema claro antes que más optimización?

## 10. Segunda iteración (decisión del usuario, 2026-12-08)

El usuario descartó la mejora 1 (tope agregado del overlay) y pidió aplicar 2, 3
y 4.

### 2. Portapapeles: menos copias (aplicado)

- Memory::with_len reserva el HGLOBAL y escribe dentro; rom_dib y
  rom_file ya no materializan un Vec intermedio. El PNG se lee del archivo
  directamente al bloque y los dos DIB se serializan en su bloque.
- publish decodifica los píxeles con ImageReader (sin conservar los bytes
  PNG) y libera el RGBA antes de transferir.
- **Medido** con la sonda clipboard::tests::memory_probe_4k_dib (release,
  4K, un DIBV5, 40 iteraciones): pico WS **104.3 MB** con el camino antiguo
  (Vec + copia) frente a **72.9 MB** con el directo. Ahorro medido ≈**31 MB**
  por DIB; en una publicación real (dos DIB + PNG) el ahorro estimado es
  ≈**63 MB + copia del PNG**.
- Pruebas: direct_dib_memory_matches_the_vec_builder y
  ile_memory_matches_the_file_bytes_without_an_intermediate_vec.

### 3. Galería: caché LRU con recarga al hacer scroll (aplicado)

- Gallery mantiene como máximo MAX_CACHED_THUMBS = 48; on_visible marca
  las tarjetas del viewport, ensure_thumbnail decodifica al entrar y
  evict_lru descarta las no visibles/no seleccionadas menos usadas. Al hacer
  scroll se vuelven a pedir.
- **Medido** con la galería nativa y PNGs sintéticos (CAPTURADOR_GALLERY_DEMO):
  4 ítems → **102.5 MB** WS; 200 ítems → **105.2 MB** (+2.7 MB). Antes se
  cacheaban los 200; con ~61 KB por miniatura medidos, el ahorro estimado es
  ≈**12 MB** para 200 y crece linealmente con el lote.
- Pruebas: 	humbnail_cache_is_bounded_and_reloads_a_scrolled_card y
  epeated_sync_with_unchanged_items_is_a_noop; el render headless ya solo
  decodifica las visibles.

### 4. Ventanas/GPU al arrancar: revertido con evidencia

Se probó windowless() + elease_gpu_when_closed() para ajustes/editor/
galería/HUD y cerrar (en vez de ocultar) el panel al esconderlo:

| Estado | WS medido |
|---|---|
| Arranque con panel visible (release) | 98.8 MB (vs 102.2 MB de base; −3.4 MB) |
| Tras ocultar/cerrar el panel | 97.6 MB (sin liberación apreciable) |
| Tras reabrir el panel | **128.5 MB** (+30.9 MB) |
| Tras abrir ajustes/galería | 135.3 MB |

La reapertura no solo no ahorraba: aumentaba el WS muy por encima del baseline
y añadía complejidad de ciclo de vida. Se **revirtió** todo el punto 4 (vuelven
keep_running/hide), conservando el comportamiento anterior. Evidencia en la
campaña CAPTURADOR_BENCH_LIFECYCLE usada para la prueba (código retirado).

### Medición final tras 2+3 (release)

- Arranque: ventana nativa **61 ms**; WS 101.8 MB; privada 105.0 MB.
- Reposo oculto 30 s: **0.000 s CPU**, WS 101.9 MB, 20 hilos, 519 handles.
- cargo test --locked: **404/404** (1 ignorada); --features ocr:
  **429/429** (2 ignoradas); release compilado.