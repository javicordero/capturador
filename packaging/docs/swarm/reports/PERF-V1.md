# PERF-V1 · Verificación final de la ronda de rendimiento

- **Fecha:** 2026-12-12 · **Rama:** `main` (Windows 11) · **Base:** `7b63569` · **HEAD:** `47af9e8`.
- **Ámbito:** verificación independiente de la ronda de rendimiento y de los
  informes `PERF-I1.md`, `PERF-I2.md`, `PERF-AFTER-2.md` y `PERF-AFTER-3.md`.
  Sin cambios de código, sin commits y sin push. Este informe es el único
  archivo escrito en el repositorio.

## Veredicto

**APROBADO.** La ronda compila sin avisos, la suite completa pasa
(1093 pasadas, 0 fallidas, 13 ignoradas), las 13 ignoradas son exactamente las
esperadas (3 sondas opt-in + 10 benchmarks), no se silenció ninguna prueba
antes activa, el binario con tooling renderiza las tres escenas con exit 0 y
árboles sin warnings, y no hay dependencias nuevas, cambios de revisión de Rune
ni `unsafe` nuevo fuera de la envoltura Win32.

## 1. Estado del árbol y commits

```powershell
git status --porcelain=v1 --branch
git log --oneline 7b63569..HEAD
```

- `## main...origin/main [ahead 40]`: árbol de trabajo limpio salvo
  documentación en curso sin rastrear (17 informes `PERF-*` y 2 borradores
  `docs/*.yaml`). Ningún archivo de código modificado.
- 13 commits en `7b63569..HEAD`, todos de la ronda: 10 de código/benchmarks
  (`b6c2b6e`, `2802637`, `02c8a3d`, `f0bade5`, `43f25c1`, `a499644`,
  `7fe791c`, `26a7b08`, `c277e08`, `fcdfe44`, `cb9695a`), 2 documentales
  (`586b844`, `47af9e8`) y el propio `a499644` del arnés. Ninguno ajeno.

## 2. Compilación y suite

```powershell
cargo check --locked --all-targets   # exit 0, sin avisos
cargo test --locked                 # exit 0
```

- `cargo check --locked --all-targets`: **exit 0**, 0 errores, **0 avisos**
  (perfil dev ya cacheado, 1,61 s).
- `cargo test --locked`: **exit 0** · `test result: ok. 1093 passed;
  0 failed; 13 ignored; 0 measured; 0 filtered out` (2,51 s de ejecución).

## 3. Pruebas ignoradas: 13, todas esperadas

`cargo test --locked -- --ignored --list` devuelve exactamente:

| Tipo | Pruebas |
|---|---|
| Sonda opt-in (3) | `clipboard::windows::tests::memory_probe_4k_dib`, `platform::capture::windows::modes::tests::reg01_t7_real_virtual_rect_matches_monitor_union_probe`, `startup::tests::manual_registry_roundtrip` |
| Benchmarks (10) | `batch::tests::perf_bench_import_paths_3840x4320` + 9 de `perf_bench::` (`clipboard_publish_decode_4k`, `combine_pipeline_8x1080p`, `compositor_flush`, `gallery_frame_items`, `gallery_set_items_hidden_visible`, `history_import_4k`, `history_scan_50x1080p`, `overlay_pixels_1080p_4k`, `pin_preview_decode_1080p_4k`) |

Comparación con la base (`git grep '#\\[ignore' 7b63569 -- src/`): en
`7b63569` había **6** ignoradas (las 3 sondas + el benchmark de `batch` + 2 de
`perf_bench`). `git diff 7b63569..HEAD -- src` solo **añade 7 líneas**
`#[ignore]`, todas benchmarks nuevos de `perf_bench`; **no se elimina ni se
añade ningún ignore fuera de esos benchmarks**. Ninguna prueba antes activa se
silenciado.

## 4. Headless con tooling

```powershell
cargo build --release --locked --features rune/tooling   # exit 0
$env:CAPTURADOR_SHOT = 'panel|hud|settings'
capturador.exe --snap <png> --tree <json> --settle --scale 2 --scene <lote|sesion|general> [--size 572x176]
```

Build **exit 0**, sin avisos (20,72 s incremental). `LOCALAPPDATA` aislado en
un directorio temporal; cada caso esperado con `System.Diagnostics.Process`:

| Escena | Exit | Pared | PNG (B) | Árbol (B) | Warnings del árbol |
|---|---:|---:|---:|---:|---:|
| panel (`lote`, 572x176) | 0 | 279 ms | 38419 | 33360 | 0 |
| hud (`sesion`) | 0 | 237 ms | 13866 | 7780 | 0 |
| settings (`general`) | 0 | 254 ms | 87475 | 51785 | 0 |

Los tres PNG empiezan por la firma `89 50 4E 47 0D 0A 1A 0A`; la clave
`warnings` del árbol JSON está vacía en las tres escenas y stderr no contiene
ninguna línea de warning/error. Tamaños idénticos a los publicados en
`PERF-AFTER-3.md`. GPU NVIDIA RTX 4080 SUPER; `gpu init` 211,4 / 186,0 /
178,5 ms y `first frame` 6,96 / 5,67 / 8,43 ms.

## 5. Unsafe, dependencias y revisión de Rune

- `unsafe` añadido (diff `-U0`): solo en `src/platform/capture/windows/gdi.rs`,
  `src/platform/capture/windows/overlay.rs` y `src/platform/windows/clipboard.rs`.
  Los módulos `platform` y `clipboard` llevan `#[allow(unsafe_code)]` en
  `src/main.rs` (envoltura Win32 existente). **Ningún `unsafe` nuevo fuera de
  ella.**
- `git diff 7b63569..HEAD -- Cargo.toml Cargo.lock`: **vacío** (0 archivos).
  Revisión de Rune intacta: `a32440d3cf787e90bb9eafcf6618ea1b67eadfac`.

## 6. Artefactos y procesos

- `git status --ignored --porcelain`: solo los directorios ignorados estándar
  `.opencode/`, `packaging/out/` y `target/`; además de la documentación en
  curso sin rastrear ya citada. No quedan worktrees, perfiles de rendimiento ni
  PNG/árboles de diagnóstico dentro del repositorio (los de esta verificación
  están en `%TEMP%\\opencode\\perf-v1`).
- `Get-Process capturador`: **0 procesos** al terminar la verificación.

## 7. Desviaciones e incidencias

| Desviación | Gravedad | Detalle |
|---|---|---|
| Primer intento de render fallido | Ninguna (del verificador) | PowerShell 5.1 no soporta `ProcessStartInfo.ArgumentList`; el script lanzó una instancia sin argumentos que quedó abierta. Se cerró **solo ese PID** (no había ninguna instancia antes) y se repitió con `StartInfo.Arguments` + lectura asíncrona: 3/3 escenas OK. Sin efecto en el repositorio ni en código. |

No hay desviaciones del producto: todos los puntos exigidos pasan.
