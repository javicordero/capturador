# PERF-I4 · Cierre documental de la ronda de rendimiento

- **Fecha:** 2026-12-12 · **Rama:** `main` (Windows 11) · **Sin push.**
- **Ámbito:** cerrar la documentación pendiente de la ronda 3c1/3c2 y de
  PERF-W-FIX1, resolver los dos borradores YAML y dejar el árbol limpio.

## Inventario antes

`git status --short` al empezar (HEAD `7a7681e`):

- **Modificados:** `docs/plan.md`, `docs/pruebas.md`,
  `docs/lecciones-ecosistema.md`.
- **Sin seguimiento:** 21 informes `docs/swarm/reports/PERF-*.md`
  (A1, A2, A3, A4, A5, AFTER-2, AFTER-3, BASE-1, BASE-2, D1, I3, INV,
  R1-furiten, R1-graft, R1-hex, R1-opencode-rune, R1-review, R1-rune-ui,
  R1-rune, R1-strobe y V1) y los borradores
  `docs/github-actions-release.draft.yml` y
  `docs/winget-manifest.draft.yaml`.
- `docs/swarm-status.md` ya estaba commiteado en `7a7681e`.

## Decisión sobre los borradores YAML

- **Evidencia:** el commit `99554fe` (del usuario) dice que los borradores de
  GitHub Actions y winget «stay uncommitted on purpose: they are not needed to
  publish the release from the web UI».
  `XPLAT-00-baseline.md` (líneas 12-14) los lista en la línea base sin
  seguimiento y `XPLAT-04-linux-impl-plan.md` (línea 100) los menciona como
  cambios relevantes sin commitear. No aparecen como artefacto de ningún
  worker PERF.
- **No son restos temporales:** son borradores de release/CI con contenido
  revisado y sus propias advertencias (workflow inactivo, plantilla winget para
  una versión estable futura).
- **Decisión:** no borrarlos. Se quedan en `docs/` (no se mueven a
  `docs/swarm/reports/` porque no son informes de enjambre y los informes
  XPLAT referencian esas rutas) y se commitean como borradores inactivos.

## Correcciones de coherencia

- **Suite:** `docs/plan.md`, `docs/pruebas.md` y `docs/swarm-status.md`
  citaban **1093 passed, 0 failed, 13 ignored** (1106 ejecutadas), cifra de
  `PERF-I2.md` previa a PERF-W-FIX1. La suite final del commit `7a7681e` es
  **1098 passed, 0 failed, 13 ignored** (1111 ejecutadas), según
  `PERF-W-FIX1.md` y `PERF-I3.md`. Corregido en `plan.md:22`,
  `pruebas.md:7-8` y `swarm-status.md:110,193-194,509`; la cita de la suite
  pasa de `PERF-I2.md` a `PERF-I3.md`.
- **A/B:** las cifras de plan, pruebas y lecciones (combinar 341,7 → 260,2 ms;
  almacén 225,1 → 169,2; historial 48,8 → 17,6; galería 7,18 → 0,681;
  overlay 9,8 → 6,8; arranque `ventana` 17 → 8 y `on_ready` 27 → 18)
  coinciden con `PERF-AFTER-2.md`, `PERF-AFTER-3.md`, `PERF-D1.md` y la
  revisión `PERF-R1-review.md` («todas coinciden»). Sin cambios.
- **Histórico intacto:** los 971/3 de la sección del 2026-12-11 en `plan.md`
  y las «suite anterior» de `pruebas.md` se dejan como historia; la cifra
  vigente es la corregida arriba.

## Commits

1. `c4f900b` · **`docs(release): track the CI and winget draft manifests`**
   · 2 archivos: `docs/github-actions-release.draft.yml`,
   `docs/winget-manifest.draft.yaml`.
2. **`docs(swarm): record the performance round results and close it`**
   · `docs/plan.md`, `docs/pruebas.md`, `docs/lecciones-ecosistema.md`,
   `docs/swarm-status.md`, los 21 informes `PERF-*` y este `PERF-I4.md`.
   Este commit contiene este informe, así que su hash no puede citarse dentro
   de sí mismo; se anota en la sesión.

## Árbol final

Tras el commit de cierre, `git status --short` queda limpio (solo
`.opencode/`, ignorado). No se ejecutó la suite: no cambió código y la última
verificación en `HEAD` es 1098/0/13 (`PERF-I3.md`). Sin push.
