# XPLAT-00 · Línea base de verificación

- Fecha: 2026-12-11
- Repo: `C:\Users\Usuario\Desktop\capturador` (rama `main`)
- Tarea: verificación base, sin cambios en código fuente.

## Estado de partida

- Árbol de trabajo: **sucio solo por archivos no rastreados**; ningún archivo
  rastreado modificado ni en stage.
  - `?? .opencode/`
  - `?? docs/github-actions-release.draft.yml`
  - `?? docs/swarm/reports/.rt03-probe.tmp`
  - `?? docs/winget-manifest.draft.yaml`
- HEAD: `791e951 docs(readme): clarify the features section`
- Últimos commits: `791e951`, `6084f33`, `030f2ae`, `aa2d29f`, `f1457dc`,
  `45ee17d`, `a82845d`, `e1279d9`, `f2f89a8`, `99554fe`, `c1b7474`,
  `12dfe66`, `234ceac`, `cde10cd`, `919c0d5`.

## Toolchain

- `cargo 1.100.1 (3acc79c0c 2026-11-05)`
- `rustc 1.100.1 (20ddd0171 2026-11-25)`
- Host por defecto: `x86_64-pc-windows-msvc` (stable, activo); también
  instalada `1.99.1-x86_64-pc-windows-msvc`.
- Targets instalados: `x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`,
  `aarch64-apple-darwin`.

## Resultados

| Comprobación | Resultado |
|---|---|
| `git status --porcelain=v1` | Sin cambios rastreados; 4 entradas no rastreadas |
| `cargo test --locked` | **OK** · 887 passed, 0 failed, 3 ignored, 0 measured, 0 filtered out (2.11 s, un solo binario de unittests). Exit real 0 |
| `cargo check --locked --tests` | **OK** · 0 errores, 0 avisos (artefactos en caché) |
| `cargo check --locked` | **OK** · 0 errores, 0 avisos (artefactos en caché) |
| `cargo check --locked --target x86_64-unknown-linux-gnu` | **FALLO** · build script de `psm v0.1.32`: no encuentra `x86_64-linux-gnu-gcc` |
| `cargo check --locked --target aarch64-apple-darwin` | **FALLO** · build script de `blake3 v1.8.9`: no encuentra `cc` |

Tests ignorados (opt-in / manuales):

- `capture::capture_modes::tests::reg01_t7_real_virtual_rect_matches_monitor_union_probe`
- `clipboard::tests::memory_probe_4k_dib`
- `startup::tests::manual_registry_roundtrip`

## Notas

- El primer `cargo test --locked` lanzado con redirección `2>&1` en PowerShell
  devolvió exit 1 por artefacto de PowerShell (NativeCommandError), no por los
  tests. La repetición sin redirección confirma `LASTEXITCODE=0` y el resumen
  `test result: ok. 887 passed; 0 failed; 3 ignored`.
- Los dos targets cruzados están instalados a nivel de std de Rust, pero no hay
  toolchain C de cross-compilación: el `check` falla en dependencias con código
  C antes de llegar al crate. Solo se ejecutó `cargo check` (sin enlazar), según
  lo pedido.
