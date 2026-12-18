# PERF-I3 · Integración final de PERF-W-FIX1

- **Fecha:** 2026-12-12 · **Rama:** `main` (Windows 11) · **Sin push.**
- **Ámbito:** integrar la tanda PERF-W-FIX1 (ver
  `PERF-W-FIX1.md`), que corrigió los hallazgos menores de
  `PERF-R1-review.md` sin commitear.

## Suite exacta

| Comando | Resultado |
|---|---|
| `cargo check --locked --all-targets` | exit 0, sin avisos |
| `cargo test --locked` | **1098 passed, 0 failed, 13 ignored** (1111 ejecutadas) |
| `rustfmt --edition 2024 --check` de los 5 Rust tocados | exit 0 |

Las 13 ignoradas son las 3 sondas opt-in y los 10 benchmarks de rendimiento.
No se repitió la suite en Linux.

## Commit

- **Hash:** `7a7681e8207417eb9919e15cd2873f9a2be0552e`
- **Mensaje:** `fix(thumbs,history): true LRU eviction, pending refresh retry and panic-safe clipboard lock`
- **7 archivos, 512 inserciones, 45 borrados:**
  - `src/image_budget.rs`, `src/panel_thumbs.rs`, `src/toast/thumbs.rs`,
    `src/ui/history_panel.rs`, `src/platform/windows/clipboard.rs`
  - `docs/swarm-status.md`
  - `docs/swarm/reports/PERF-W-FIX1.md` (nuevo)

## Estado del árbol

- El commit incluye `docs/swarm-status.md` entero. Ese archivo ya acumulaba
  cambios documentales sin commitear de la ronda de rendimiento 3c1/3c2
  (cifras 1093/13 y sección de la ronda) además del wording de zlib de FIX1;
  separarlos por hunk no era posible porque el arreglo vive dentro de la
  sección nueva.
- Quedan sin commitear, sin tocar: `docs/plan.md`, `docs/pruebas.md` y
  `docs/lecciones-ecosistema.md` (documentación de la misma ronda),
  los borradores `docs/github-actions-release.draft.yml` y
  `docs/winget-manifest.draft.yaml`, y los informes `PERF-*` sin seguimiento
  previos a esta integración.

## Riesgos restantes

- **LRU del aviso:** sigue sin ser LRU real; desaloja por bytes entre las
  miniaturas no dibujadas. Implementarlo exigiría marca de uso en
  `src/toast/model.rs`/`src/toast.rs`, fuera del alcance de FIX1.
- **Refresco pendiente del historial:** vive en un `thread_local` y solo se
  reintenta al terminar operaciones del historial; si se pide durante una
  captura o un guardado, espera a la siguiente operación o a un nuevo refresco.
- **`inspect_png`:** acepta un IDAT con CRC correcto y zlib dañado al importar
  (lote e historial); es el contrato estructural deliberado de la ronda.
- **Documentación sin commitear:** `docs/plan.md`, `docs/pruebas.md` y
  `docs/lecciones-ecosistema.md` pueden quedar desincronizados respecto a
  `docs/swarm-status.md` hasta que se commiteen aparte.
- **`rustfmt --check` global:** sigue fallando por archivos ajenos a la ronda;
  los cinco tocados pasan.
- Sin push: el commit queda solo en local.
