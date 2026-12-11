# XPLAT-05 · Sonda de cross-check Linux desde Windows

## Objetivo
Comprobar si `cargo check --target x86_64-unknown-linux-gnu` puede completarse
desde Windows sin toolchain C, usando shims de `cc`/`ar`, para validar el port
Linux sin una máquina Linux.

## Entorno
- Windows, Rust 1.100.1 (cargo 1.100.1), target `x86_64-unknown-linux-gnu` instalado.
- Sin gcc/clang/zig en la máquina.
- Repo: `C:\Users\Usuario\Desktop\capturador` (commit e1ba42d + cambios locales).
- Artefactos: `C:\Users\Usuario\AppData\Local\Temp\opencode\linux-check\`.

## Método
Todo el trabajo vive en el directorio temporal:
- `01-base.log`: error base.
- `shims\fake-cc.exe`, `shims\fake-ar.exe`, `shims\fake-ranlib.exe`: programas
  Rust compilados para el host con `rustc -O`.
- `check-linux.ps1`: script reproducible.
- `check-20261211-173035.log`: verificación final desde un target limpio.

### Shims
- `fake-cc`: responde a `--version`, `-dumpmachine`, `-dumpversion`,
  `-print-search-dirs`, `-print-file-name=` y `-E`/`-dM` (macros GCC/Linux
  plausibles). En cualquier otra invocación, si hay `-o <ruta>`, crea un archivo
  vacío en esa ruta (creando directorios). Ignora el resto y devuelve 0.
- `fake-ar`: con `crs <archivo> <objetos...>` o `-crs ...` crea el archivo
  indicado con una cabecera `!<arch>` mínima. Devuelve 0.

## Intentos
1. **Base**:
   `cargo check --locked --target x86_64-unknown-linux-gnu`
   → falla `psm v0.1.32` en su build script (cc-rs):
   `failed to find tool "x86_64-linux-gnu-gcc": program not found`.
2. **CC/AR globales + target-specific**:
   `$env:CC`, `$env:AR`, `$env:CC_x86_64_unknown_linux_gnu`, `$env:AR_x86_64_unknown_linux_gnu`
   → falla `blake3 v1.8.9` en su build **host** windows-msvc:
   `error occurred in cc-rs: Could not copy or create a hard-link to the generated lib file.`
   Causa: el `AR` global también se aplica al host MSVC, donde cc-rs invoca el
   archivador estilo `lib.exe` (`/OUT:...`), que el shim no entiende.
   Lección: **no exportar `CC`/`AR` globales**.
3. **Solo target-specific** (el método que funciona):
   ```powershell
   $env:CC_x86_64_unknown_linux_gnu = "...\fake-cc.exe"
   $env:AR_x86_64_unknown_linux_gnu = "...\fake-ar.exe"
   $env:RANLIB_x86_64_unknown_linux_gnu = "...\fake-ar.exe"
   cargo check --locked --target x86_64-unknown-linux-gnu
   ```
   → toda la gráfica de dependencias Linux compila y se llega a `capturador v0.1.0`.
   No fueron necesarios `CFLAGS_*` ni `CC_FORCE_DISABLE`.
4. **pkg-config**: no apareció ningún error de pkg-config (0 menciones en el log).
   No hizo falta shim de `pkg-config` ni `.pc` falsos: los crates de X11/Wayland
   de esta gráfica usan dlopen y no se consultó pkg-config.

## Resultado
**Sí funciona el check Linux simulado.** Llega al crate `capturador` y solo falla
por 4 errores de código Rust del propio repo (no de toolchain):
- `src/platform/linux/frame.rs:16`: `use super::{session, x11};` → E0432
  (no existe `platform::linux::session`; el módulo es `crate::platform::session`).
- `src/platform/linux/panel.rs:12`: mismo error.
- `src/platform/linux/window.rs:10`: mismo error.
- `src/platform/linux/capabilities.rs:41`: `session::current()` → E0433, mismo
  módulo mal referenciado.
El paquete no tiene target `lib` (solo bin), así que `--lib` no aplica.

## Uso para otros workers
```powershell
cd C:\Users\Usuario\Desktop\capturador
powershell -ExecutionPolicy Bypass -File C:\Users\Usuario\AppData\Local\Temp\opencode\linux-check\check-linux.ps1
# Forzar la reconstrucción del grafo Linux:
#   ... check-linux.ps1 -Fresh
# Filtrar un paquete:
#   ... check-linux.ps1 -Package capturador
```
Prerrequisito: `rustup target add x86_64-unknown-linux-gnu` (ya instalado aquí).

## Límites
- **No enlaza ni ejecuta nada**: solo es un type-check de Rust contra la gráfica
  de dependencias Linux.
- Los shims generan objetos/archivos **vacíos**: no valida C real ni cabeceras.
- No valida pkg-config, enlazador, símbolos nativos ni comportamiento en runtime.
- **No sustituye** `cargo check`/`cargo test` en un Linux real (Ubuntu) antes de
  dar el port por bueno.

## Recomendación
- Usar el script como primer filtro rápido en cada iteración del port Linux.
- Arreglar los 4 imports (`super::session` → `crate::platform::session`) y repetir
  hasta que `cargo check` complete.
- Después probar `--all-targets` y, por último, validar en Ubuntu real.
