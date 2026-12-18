# F1-PREF · Modelo de preferencias para Impr Pant y alternativa de captura

Fecha: 2026-12-11 · Repo: `C:\Users\Usuario\Desktop\capturador`

## Archivos tocados

- `src/preferences.rs` (campos, migración, saneado, serialización, documentación y pruebas).
- `src/settings.rs` (solo el manejador de `SettingsAction::ResetDefaults` y una prueba).
- `src/ui/settings_bridge.rs` (solo la llamada de `Action::ResetDefaults`).

No se tocó `src/ui.rs` ni el resto del árbol. Sin commits ni cambios de git.

## API pública añadida

- `DEFAULT_HOTKEY_CAPTURE_FALLBACK: &str = "Ctrl+Alt+C"`.
- `Hotkeys::capture_fallback: String` (defecto `Ctrl+Alt+C`).
- `Hotkeys::capture_uses_printscreen(&self) -> bool`, derivado con
  `hotkey_host::Chord::parse(&capture)?.needs_thread_hotkey()`; un atajo
  inválido o vacío devuelve `false`.
- `PrintScreenOrigin { Installer, AppStartup, AppSettings, LegacyInstaller,
  LegacyPreferences }` con `ALL`, `as_str()` y `from_code()`.
- `Preferences::printscreen_written_value: Option<u32>` (defecto `None`).
- `Preferences::printscreen_origin: Option<PrintScreenOrigin>` (defecto `None`).
- `Preferences::reset_user_defaults_preserving_printscreen(&self) -> Preferences`.

`CURRENT_VERSION` sigue en `1`: la evolución es compatible.

## Decisiones de implementación

- **Migración al cargar** (no al guardar): un respaldo activo sin
  `printscreen_written_value` (ausente o `null`) recibe `Some(0)`; si el origen
  falta o es `null`, se marca `legacy-preferences`. Un origen desconocido se
  interpreta como `null` (no corrupción) y no se reescribe como legacy. Un
  respaldo inactivo con `previous` no se reactiva ni se migra.
- **Saneado**: `previous == written_value` con respaldo activo desactiva el
  respaldo y conserva ambos valores (histórico). `written_value` con respaldo
  inactivo se conserva. Se mantienen las reglas anteriores (`was_present` sin
  `previous` descarta el respaldo; `previous` con valor fuerza
  `was_present = true`).
- **Tipos estrictos** para `printscreen_written_value`, `capture_fallback` y
  tipos no-cadena de `printscreen_origin`; un código de origen desconocido es
  tolerante.
- **«Restablecer valores»**: usa `reset_user_defaults_preserving_printscreen()`,
  que conserva los siete campos `printscreen_*` y restablece idioma, tema,
  atajos (captura a `Impr Pant` y alternativa a su defecto), sonido, panel e
  historial. No toca el registro de Windows.

## Verificación

- `cargo fmt --all -- --check`: OK (exit 0).
- `cargo test --locked`: **828 passed, 0 failed, 3 ignored** (baseline 819 + 9
  pruebas nuevas: 8 en `preferences` y 1 en `settings`).
- `cargo check --locked`: OK, 0 errores, 0 avisos.
- `cargo check --locked --tests`: OK, 0 errores, 0 avisos.

Pruebas nuevas: defectos y roundtrip de `capture_fallback`,
`capture_uses_printscreen`, defectos/roundtrip de `written_value` y `origin`,
archivo antiguo inactivo sin migrar, migración activa a `0` +
`legacy-preferences`, origen desconocido ⇒ `null`, `previous == written`
desactiva conservando histórico, y `ResetDefaults` conserva el respaldo y
restablece captura/alternativa.

## Pendientes

- Integración F2/F3: registro unificado, `plan`, rehidratación del espejo y
  consumidores de `printscreen_origin`/`written_value`.
- La alternativa `Ctrl+Alt+C` aún no se registra en producción: este encargo
  solo persiste el campo y su defecto.