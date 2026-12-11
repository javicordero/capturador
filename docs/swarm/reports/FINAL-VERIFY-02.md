# FINAL-VERIFY-02 - Verificación final del lote de Impr Pant y aviso flotante

**Estado:** completado. **Fecha:** 2026-12-09.
**Alcance:** verificación del lote que tocó `src/ui.rs`, `src/toast.rs` y
`src/hotkey_host.rs` (despacho de Impr Pant con `busy` atascado y aviso
flotante que no creaba su ventana). Sin release, instalador, registro real ni
preferencias reales del usuario. No se tocó `AGENTS.md` ni `orchestrator.md`.

## 1. Check: un error real y su corrección

`cargo check --locked --tests` falló con 4 × `E0425: cannot find function
toast_capture in this scope` en `src/ui.rs` (líneas 1419, 4559, 4573, 4586).

Causa: `toast_capture` (composición pura de estado, sin `self`) estaba definida
como función asociada dentro de `impl State`, pero se llamaba sin cualificar
desde el cierre de `show_toast` y desde `mod tests` (que no la trae al ámbito
como método). El sub-lote del aviso nunca se compiló, así que el error llegó
hasta aquí.

Corrección mínima: se movió la función tal cual a ámbito de módulo (junto a
`impl State`), donde la resuelven los cuatro usos sin cambiar ninguna firma ni
comportamiento. `cargo check --locked --tests` volvió a pasarse: **OK**, 0
errores, 40 avisos `dead_code` preexistentes (ninguno nuevo).

## 2. Suite completa

`cargo test --locked`: **776 passed, 0 failed, 3 ignored** (779 ejecutadas;
3 ignoradas son sondas manuales/opt-in: `reg01_t7_real_virtual_rect...`,
`memory_probe_4k_dib` y `manual_registry_roundtrip`). Código de salida real del
proceso: 0. Ningún fallo que anotar.

## 3. Build debug y binario

`cargo build --locked` (debug): **OK**, un intento, sin «Acceso denegado».
`target\debug\capturador.exe`:

- **LastWriteTime:** 2026-12-09 18:25:38
- **Tamaño:** 81 298 432 bytes

El usuario tenía abierta una instancia (`capturador.exe`, PID 37616) y
autorizó cerrarla con cuidado si bloqueaba el binario. Al comprobarlo,
`Win32_Process` ya no devolvía ningún proceso con ese PID: **no se cerró
nada** (ni con `Stop-Process` ni con ninguna otra vía). `Get-Process
capturador` tampoco encontró instancias vivas. La pasada de build posterior
fue no-op (todo fresco) y el binario conservó las cifras de arriba.

## 4. Resultado

| Paso | Resultado |
|---|---|
| `cargo check --locked --tests` | OK, 0 errores (40 avisos preexistentes) |
| `cargo test --locked` | 776 passed, 0 failed, 3 ignored |
| `cargo build --locked` (debug) | OK |
| `capturador.exe` | 81 298 432 bytes, 2026-12-09 18:25:38 |

`docs/swarm-status.md` actualizado: estas son las únicas cifras vigentes; 771
(THEME-SYS-01) y anteriores quedan como historia.
