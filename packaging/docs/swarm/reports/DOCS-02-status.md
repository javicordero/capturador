# DOCS-02 — Estado honesto y al día (plan, tablero y pruebas)

Worker: DOCS-02 · 2026-12-08 · Archivos escritos: `docs/plan.md`,
`docs/pruebas.md`, `docs/swarm-status.md` y este informe. No se tocó `src/`,
`Cargo.toml`, capturas, informes ajenos ni `AGENTS.md`.

## Qué cambió

| Documento | Cambio |
|---|---|
| `plan.md` | Nueva sección «Estado verificado» al principio (tabla de suite 607/3 y 644/4, check y build debug; release e instalador **no** compilados), más Ajustes (SET-01…04), panel (660×230/280, +43, 31→1 pt), SIZE-01 (causa upstream, `fit_client_size`, 1155×478 = 660×273,14 pt, 15,1 pt, HUD/pin sin verificar en vivo, `pin.rs:374`), OCR-02 (guardián MTA, coste sin medir) y capturas reales/headless. Lista de 7 pendientes manuales. La sección del enjambre W2 queda marcada como histórica y la fila Fase 5 lleva una nota de actualización. F1-01/R-01b siguen abiertos. |
| `swarm-status.md` | Reescrito en UTF-8 limpio (se corrigieron `Ã³`, `â€”`, `Â«` y un `\u000b` suelto). Conserva reglas de delegación, modelos y 5 decisiones (se añaden SIZE-01 y el bloqueo de release). Tabla de propiedad actualizada; registro con las 17 tareas cerradas hoy y su informe; verificación vigente; «workers activos: ninguno»; 9 pendientes con F1-01 abierto. |
| `pruebas.md` | «Evidencia en este entorno» pasa a 607/3 y 644/4 con check/build debug y sin release/instalador. «Estado en este árbol» (Impr Pant): B-1 **corregido** (`refresh_printscreen` en `show_panel` y `open_settings`), nota del `detail_es` obsoleto de `settings_texts.rs:255`. Tabla B-1…B-5 reescrita: B-2 con ACT-01, B-3 resuelto (`CAPTURADOR_CLICK_DIAG`, `panel-cap-close`), B-4 superado en código (ED-01), B-5 con acción `panel-ocr` pero sin pintar `ocr_text`. M-01 desbloqueado; M-02 con el flag real; M-03 con el orden clic→teclado; M-04 espera tema claro y contraste; M-05 sin bloqueo pero con B-5 abierto si no hay texto; M-07 cita RG-02. Bloque de aviso fechado al inicio de la guía. |

## Comprobaciones hechas

- Rutas citadas: existen los 19 informes referenciados en `docs/swarm/reports/`.
- Cifras coherentes entre los tres documentos: 607/3, 644/4, 1155×478, 15,1 pt.
- Sin `Ã`/`â€`/`Â«`/`U+FFFD` en los tres archivos (comprobado en bytes).
- Leído el código para no afirmar de más: `ui.rs:1542`, `ui.rs:384`,
  `ui.rs:1042`, `settings_texts.rs:255`, `panel_click_diag.rs:88`,
  `panel_view.rs` (`panel-ocr`), `platform.rs:451`, `ocr.rs:951`.

## Sin evidencia (no se afirma)

- Ninguna prueba manual M-01…M-07 se ha ejecutado en este turno ni antes.
- Banda de Impr Pant visible, re-registro sin reiniciar y entrega física: solo
  código leído, no ejecución.
- Tamaño real de HUD y pin con `fit_client_size`: sin verificar.
- Coste en release del hilo guardián de OCR: no medido.
- Release e instalador: no compilados (bloqueo del usuario).
