# FINAL-VERIFY-03 - Verificación única del lote de cinco workers de arreglo

**Estado:** completado. **Fecha:** 2026-12-09.
**Alcance:** verificación única del lote que tocó `src/ui.rs`,
`packaging/docs`, `settings_view`/`panel_theme`/`view`, `src/toast.rs` y
`screenshots`/`startup`. Sin release, instalador, registro real ni preferencias
reales del usuario. No se tocó `AGENTS.md` ni `orchestrator.md`.

## 1. Check

`cargo check --locked --tests`: **OK**, 0 errores (código de salida 0). Solo
avisos `dead_code` preexistentes sobre API pública todavía sin usar desde la
UI; la salida de esta pasada reporta **37 avisos** en el target de pruebas
(`bin "capturador" test`). No hubo nada que corregir. (Ojo: en PowerShell el
primer `2>&1` mostraba «Exit code: 1» por cómo convierte stderr en errores; el
`$LASTEXITCODE` real de cargo es 0.)

## 2. Suite completa

`cargo test --locked`: **813 passed, 0 failed, 3 ignored** (816 ejecutadas;
un único binario de pruebas, `unittests src\main.rs`). Código de salida real del
proceso: 0. Ningún fallo que anotar. Las 3 ignoradas son sondas opt-in:

- `capture::capture_modes::tests::reg01_t7_real_virtual_rect_matches_monitor_union_probe`
  (`sonda opt-in: depende del hardware; ejecutar con --ignored`)
- `clipboard::tests::memory_probe_4k_dib`
  (`sonda de memoria manual: CAPTURADOR_MEM_PROBE=old|new`)
- `startup::tests::manual_registry_roundtrip`
  (`manual: escribe HKCU\...\Run; exige CAPTURADOR_ALLOW_REGISTRY_TEST=1`)

## 3. Build debug y binario

`cargo build --locked` (debug): **OK**, un intento, sin «Acceso denegado» ni
bloqueo de archivo. Antes de compilar, `Get-Process -Name capturador` no
encontró ninguna instancia viva (no hubo nada que cerrar, ni con
`Stop-Process` ni por otra vía). El binario generó 187 avisos `dead_code`, sin
errores.

`target\debug\capturador.exe`:

- **LastWriteTime:** 2026-12-09 23:18:03
- **Tamaño:** 81 345 024 bytes

Sin release ni instalador recompilados (bloqueados por el usuario).

## 4. Resultado

| Paso | Resultado |
|---|---|
| `cargo check --locked --tests` | OK, 0 errores (37 avisos `dead_code` en el target de pruebas) |
| `cargo test --locked` | 813 passed, 0 failed, 3 ignored |
| `cargo build --locked` (debug) | OK, un intento, sin bloqueo |
| `capturador.exe` | 81 345 024 bytes, 2026-12-09 23:18:03 |

`docs/swarm-status.md` actualizado: 813/0/3 son las únicas cifras vigentes;
776 (FINAL-VERIFY-02) y anteriores quedan como historia.
