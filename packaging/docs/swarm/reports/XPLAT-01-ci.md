# XPLAT-01 · CI y toolchain fijada

- **Fecha:** 2026-12-11
- **Alcance:** `rust-toolchain.toml` y `.github/workflows/ci.yml`. Sin cambios en
  `src/`, `Cargo.toml` ni `Cargo.lock`.

## Toolchain

En el equipo hay dos toolchains: `stable` (activa, rustc 1.100.1) y
`1.99.1-x86_64-pc-windows-msvc`. La versión exacta activa (1.100.1) no existe
como toolchain propia, así que fijarla por número haría que rustup intentara
descargarla con otro nombre. Se usa `channel = "stable"` con el componente
`rustfmt`; tras crearlo, `rustc --version` y `cargo --version` siguen en
1.100.1 sin descargas.

## Workflow

- `windows` (`windows-latest`): checkout, `rustup toolchain install`
  (lee `rust-toolchain.toml`), caché de `Swatinem/rust-cache@v2`,
  `cargo test --locked`, `cargo check --locked --tests` y
  `cargo check --locked`.
- `cross-check` (`ubuntu-latest`, `macos-latest`): checkout, dependencias
  de sistema en Ubuntu (`pkg-config`, `libxkbcommon-dev`,
  `libwayland-dev`), Rust, caché y `cargo check --locked`.
- `permissions: contents: read` y `concurrency` que cancela ejecuciones
  duplicadas de la misma rama/PR.
- El stub de `main.rs` en otros SO se mantiene a propósito; el workflow lo
  documenta y no lo retira en esta fase.

## Validación

- `ci.yml` parseado con Python 3.13 + PyYAML 6.0.3 (sintaxis correcta).
- `cargo check --locked` local con la nueva toolchain: OK (solo dos warnings
  preexistentes de `src/platform/windows`).
