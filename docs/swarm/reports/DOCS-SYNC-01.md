# DOCS-SYNC-01 — Sincronizar cifras y estado reales en la documentación

Fecha: 2026-12-09 · Proyecto: capturador · Tipo: solo documentación.

## Alcance

Único escritor de `docs/swarm-status.md`, `docs/plan.md` y `docs/pruebas.md`.
No se editó código, `AGENTS.md` ni `README.md` (se comprobó con búsqueda que
`README.md` no contenía la cifra vieja de la suite). Sin release, instalador,
registro ni preferencias.

## Cifras usadas (verificadas por workers)

- `cargo test --locked`: **754 passed, 0 failed, 3 ignored**.
- `cargo check --locked --tests`: OK, 0 errores; ~40 avisos `dead_code`
  preexistentes, ninguno nuevo.
- `cargo build --locked` (debug): **NO verificado**. `target\debug\capturador.exe`
  en uso por el proceso `capturador` (PID 5208, iniciado hoy 11:15) →
  `Acceso denegado (os error 5)` tras esperar 45 s y reintentar una vez; no se
  mató el proceso.
- Capturas posteriores (`-despues-` en `docs/capturas/real/`): no regeneradas
  en esta sesión.

## Cambios por documento

### `docs/swarm-status.md`

- Cabecera: la ronda incluye ahora DOCS-SYNC-01.
- **Verificación vigente**: 789 → **754/0/3**; check OK; build marcado como
  **NO verificado** por el proceso en uso; capturas posteriores no regeneradas;
  las cifras anteriores quedan marcadas como historia.
- **Propiedad de archivos**: `ui.rs` → COMBINE-UI-01; `panel_view.rs` y
  `tray_runtime.rs` → TRAY-CLEAN-01; `settings.rs`, `settings_view.rs` y
  `toast.rs` → TEST-FIX-01; los tres documentos → DOCS-SYNC-01.
- **Registro de tareas**: tres filas nuevas (COMBINE-UI-01, TRAY-CLEAN-01,
  TEST-FIX-01) con resultado e informe.
- **Pendiente**: el punto de Impr Pant queda como validación en vivo; se
  registra que el botón de Ajustes ya existe con confirmación y reversión
  (verificado por pruebas).

### `docs/plan.md`

- Fila de la suite: 789 → **754 passed, 0 failed, 3 ignored** (sin «pendiente»).
- `cargo check --locked --tests`: OK. `cargo build --locked` (debug): **NO
  verificado** por el binario en uso (no se presenta como verde).
- Cabecera de la sección actualizada a la ronda actual.

### `docs/pruebas.md`

- Suite vigente: 789 → **754/0/3**; build debug no verificado por el proceso en
  uso; release e instalador sin recompilar.
- La nota de puesta al día ahora cita DOCS-SYNC-01 y las cifras vigentes.
- La línea del build antiguo se marca explícitamente como compilación anterior.

## Verificación final

Búsqueda de `789`, `750`, `4 failed` y «pendiente de la verificación final»
en los tres documentos: sin cifras vigentes obsoletas. Única aparición de
`789`: la nota histórica explícita («Las anteriores (789 de DOCS-FINAL-01,
648/685 de DOCS-02/03 y 731/768 de REV) quedan como historia»). No aparecen
`750` ni `4 failed`.

## Pendiente

- `cargo build --locked` (debug) cuando el usuario cierre la instancia de
  Capturador en ejecución (PID 5208).
- Regenerar capturas «después» con el binario libre o en una ejecución visual.
- Validación en vivo de Impr Pant (la del botón en Ajustes ya está cubierta por
  pruebas).
