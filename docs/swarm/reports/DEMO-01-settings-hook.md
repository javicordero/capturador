# DEMO-01 — gancho de modo demostración para capturar Ajustes

## Qué cambió (solo `src/ui.rs`)

- `DemoHook { open_settings, light_theme }` + `fn demo_hook(demo, demo_theme)`:
  decisión pura desde `CAPTURADOR_DEMO`/`CAPTURADOR_DEMO_THEME`; sin demo es
  `default()` (inerte).
- `fn demo_preferences(base, hook)`: única regla de tema de demo; la comparten
  `apply_demo` y `run()` (no se duplica `Theme::Light`).
- `run()`: calcula el hook al entrar y `demo_prefs` (las mismas preferencias
  que el panel); la ventana `settings` usa
  `no_activate(demo.open_settings)` (false = comportamiento actual); tras
  construir `windows`, si está activo hace `settings.update(|s,_| s.sync(demo_prefs))`
  y `settings_handle.open()` (se aplica cuando arranca el host de la ventana).
  Comentario en el punto de llamada: exclusivo de capturas.
- `settings.rs`, `settings_view.rs`, `main.rs`, `panel_view.rs`, `Cargo.toml`
  intactos.

## Cómo se invoca para capturar (sin inyectar entrada)

```powershell
$env:CAPTURADOR_DEMO="lote"          # cualquier valor abre también Ajustes
$env:CAPTURADOR_DEMO_THEME="claro"   # opcional: Ajustes en tema claro
Start-Process .\target\debug\capturador.exe
Start-Sleep 2
powershell -File docs\capturas\capture-panel.ps1 -Title "Ajustes de Capturador" -Out docs\capturas\real\ajustes.png
```

`PrintWindow` por título, sin foco ni teclado. En uso normal la ventana sigue
oculta y el gancho no se ejecuta.

## Verificación

- 4 pruebas nuevas en `src/ui.rs` (no abren ventanas): sin demo Ajustes no se
  abre; con demo sí; `claro`/`light` piden tema claro; `demo_preferences` solo
  cambia el tema. Todas OK.
- `cargo test --locked`: 597 pasadas, 0 fallos, 3 ignoradas (incluye las nuevas).
- `cargo check --locked` y `cargo check --locked --features ocr`: OK.
- Nota: una pasada intermedia falló en un test de `settings.rs` mientras otro
  worker reescribía ese archivo (22:50:28); tras su cambio la suite volvió a
  verde. No era de `ui.rs`.

## Riesgos / pendientes

- `PrintWindow` real sobre Ajustes no ejecutado (prohibido ejecutar la app);
  queda al hub con el comando de arriba.
- `open()` no reporta errores; si no abriera, la app seguiría normal.
- La ventana de Ajustes no lleva `exclude_from_capture` (por defecto), por eso
  es capturable; el panel no cambió.
