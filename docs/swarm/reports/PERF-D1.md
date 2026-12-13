# PERF-D1 · Documentación de la ronda de rendimiento 3c1/3c2

- **Fecha:** 2026-12-12
- **Ámbito:** solo documentación. Se actualizaron `docs/swarm-status.md`,
  `docs/plan.md`, `docs/pruebas.md` y `docs/lecciones-ecosistema.md`; este
  informe es nuevo. No se tocó código, README, Cargo.toml ni el historial: sin
  commits ni push.
- **Fuentes leídas (no inventadas):** `PERF-BASE-1.md`, `PERF-BASE-2.md`,
  `PERF-AFTER-2.md`, `PERF-AFTER-3.md`, `PERF-I1.md`, `PERF-I2.md` y los
  `PERF-W-*.md` (B1, C1, F1, G1, H1, M1, O1, P1, S1, T1, W1, X1).
- **Regla de honestidad:** se distingue A/B medido de humo o estimación (H). Las
  cifras de humo de los `PERF-W-*` (una pasada, con carga ajena) **no** se
  usaron como resultado; solo el A/B centralizado de PERF-AFTER-2/3.

## 1. Qué cambió en cada documento

### `docs/swarm-status.md`

- `Verificación vigente`: la suite pasa de **1032/0/6** a **1093/0/13**
  (1106 ejecutadas). Se desglosan las 13 ignoradas (3 sondas opt-in + 10
  benchmarks: los 3 anteriores y los 7 nuevos de PERF-W-M1) y se añade 1032 a
  la lista de cifras históricas.
- Tabla de propiedad de archivos: la fila de los documentos pasa a 1093/0/13 y
  cita `PERF-AFTER-2/3` e `PERF-I1/I2` (antes `AFTER-perf`).
- Sección nueva **«Ronda de rendimiento 3c1/3c2 (2026-12-12)»** con: objetivo,
  tabla de los 11 commits de código (de PERF-I1/I2), mejoras por área, tabla
  A/B (mediana old → new y Δ), tabla de «sin cambio atribuible», aclaraciones
  de honestidad, pendientes/limitaciones y suite final.
- No se tocó la sección de la ronda del 2026-12-11: queda como historia.

### `docs/plan.md`

- Bloque «Cifra vigente de la suite»: 1032/0/6 → **1093/0/13** (1106
  ejecutadas). La cifra Linux (907/0/0) se conserva fechada: no se repitió en
  esta ronda.
- El párrafo de rendimiento vigente se sustituye por el de la ronda 3c1/3c2 con
  las cifras A/B nuevas y enlaces a PERF-AFTER-2/3 y PERF-I1/I2. Las cifras del
  2026-12-11 (320,2 ms, 7,1 ms, 223,9 → 165,1, ~47 ms) se conservan explícitas
  como **histórico**, con la nota de que el escaneo no es comparable.
- La tabla fechada «Estado de la última ejecución (2026-12-11…)» con 971 se
  deja intacta: es historia con fecha, no la cifra vigente.

### `docs/pruebas.md`

- Cabecera «Evidencia en este entorno»: suite vigente a **1093/0/13**
  (verificada en PERF-I2) y bloque de rendimiento reescrito con las cifras de
  PERF-AFTER-2/3, incluida la aclaración de la sonda de memoria.
- Se conservan como historia las suites anteriores (1032 del 2026-12-11 y 771
  del 2026-12-09) y el bloque histórico de rendimiento del 2026-12-11.
- La nota fechada del 2026-12-09 (FINAL-VERIFY-01) no se toca: es un corte
  histórico del documento.

### `docs/lecciones-ecosistema.md`

- Introducción: ahora cubre las rondas del 2026-12-11 y 2026-12-12 y enlaza
  PERF-BASE-1/2, PERF-AFTER-2/3 y PERF-I1/I2.
- Sección nueva **7. Lecciones de la ronda 2026-12-12**: presupuesto en bytes
  con contabilidad real, admisión de decodes, lease de previews en uso,
  validación estructural PNG sin decodificar, coalescing de finalizaciones +
  drenaje al salir, marcas de arranque honestas, A/B con worktrees y arnés
  idéntico, medir ≠ atribuir, streaming por filas con presupuesto agregado, una
  lectura y derivación, top-k sin ordenar, memo por revisión, tickets «última
  gana» + guard RAII, liberar antes de materializar y números diminutos.
  Cada lección va marcada C (código/prueba), M (medida) o H (estimación).
- Sección nueva **8. Propuestas reutilizables para las hermanas** (Cacharrito,
  Cajonera, Chivato, Papelillo, Insta Scouting): 11 propuestas priorizadas, cada
  una con la evidencia de Capturador y la advertencia de remedir constantes.

## 2. Cifras usadas y su fuente

| Cifra | Fuente |
|---|---|
| Suite 1093 passed / 0 failed / 13 ignored; check 0 avisos | PERF-I2 §3 |
| Commits `b6c2b6e`, `2802637`, `02c8a3d`, `f0bade5`, `43f25c1`, `a499644` | PERF-I1 §6 |
| Commits `7fe791c`, `26a7b08`, `c277e08`, `fcdfe44`, `cb9695a` | PERF-I2 §5 |
| combinar total 341,7 → 260,2 ms (−23,9 %); import_png 65,3 → 4,6 ms | PERF-AFTER-2 §3 |
| importación «antes» 225,1 → 169,2 ms; «después» 163,3 → 163,9 ms | PERF-AFTER-2 §3/§4 |
| historial import 4K 48,8 → 17,6 ms; scan warm 6,4 → 6,2; scan cold 141 → 142,9 | PERF-AFTER-2 §3/§4 |
| galería frame 5000 todos 7,18 → 0,681 ms/frame; set_items visible 5000 1,4 → 1,3 | PERF-AFTER-2 §3 |
| pin preview 4K 60,8 → 61,8 ms; portapapeles decode 4K 42,3 → 41,6; DwmFlush 6,665 → 6,461 | PERF-AFTER-2 §3 |
| overlay crop 4K 9,8 → 6,8 ms; encode PNG 160,4 → 160,3 | PERF-AFTER-2 §3 |
| arranque ventana 17 → 8 ms; on_created 8 → 7; on_ready 27 → 18 | PERF-AFTER-3 §4.1 |
| idle CPU 0,297 → 0,25 s (rangos solapados) | PERF-AFTER-3 §5.1 |
| headless pared 237,6/237,9/250,1 → 236,2/234,0/252,4 ms | PERF-AFTER-3 §3.1 |
| `memory_probe_4k_dib` 104,5 → 72,8 MB | PERF-AFTER-3 §6.1 (comparación de modos dentro del mismo binario) |

## 3. Lo que se declara explícitamente para no engañar

- **`memory_probe_4k_dib` (104,5 → 72,8 MB) no es una mejora de la ronda:**
  compara dos implementaciones (`CAPTURADOR_MEM_PROBE=old|new`) dentro del
  mismo binario; el modo `old` da 104,5 MB también en el binario new.
- **Pin, escaneo del historial en frío y decode del portapapeles:** sin cambio
  atribuible. `DwmFlush` (−3,1 %) y portapapeles (−1,7 %) son ruido.
- **El scan cold de PERF-AFTER-2 (141 ms) no es comparable con el 7,2 ms de
  PERF-BASE-1:** distinto estado del arnés.
- **Los picos de memoria de overlay, pin, miniaturas y combinar siguen siendo
  teóricos** (cálculo de búferes), sin sonda de working set.
- Las cifras de humo de los informes de worker no se presentan como medida.
- Headless no prueba GPU real, DPI, foco ni interacción; el A/B es solo Windows,
  con datos sintéticos y carga ajena no controlada.
