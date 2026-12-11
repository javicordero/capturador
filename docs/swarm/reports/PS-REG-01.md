# PS-REG-01 — Escritura con valor previo exacto y reversión

Fecha: 2026-12-09. Escritor único de `src/printscreen.rs`; no se editó ningún otro archivo de código. No se escribió el registro real ni preferencias del usuario.

## API exacta (pública)

- Tipos existentes: `Previous { Missing, Value(u32) }`, `SnippingState { Disabled, Enabled, Missing, Unavailable(String) }`, `Summary { Snipping, Capturador, Undefined, Unreadable }`.
- Lectura cruda: `read_user_raw() -> Result<Option<u32>, String>` (`None` = ausente, `Some(0)`, `Some(1)` u otro DWORD) y `classify(...) -> SnippingState`.
- Escritura/reversión: `previous() -> Result<Previous, String>`, `disable() -> Result<(), String>`, `restore(Previous) -> Result<(), String>` y la nueva `disable_keeping_previous() -> Result<Previous, String>` (captura y escribe 0 en una llamada; prefiere esta para no perder el previo).
- Doc en `disable`/`disable_keeping_previous`: **solo se llaman tras confirmación explícita de la UI**; esta capa no confirma nada por sí misma.

## Semántica de reversión

- `Previous::Missing` → `RegDeleteValueW`; es idempotente (valor o clave ya ausentes = éxito).
- `Previous::Value(v)` → `RegSetValueExW` DWORD con **v tal cual** (0, 1 u otro; nunca se inventa 1 ni 0).
- Si la lectura previa falla o el valor no es un DWORD legible, se devuelve error y **no se escribe nada** (no se pisa un tipo desconocido).

## Cambios (archivo:línea)

- `src/printscreen.rs:218-220`: `disable_keeping_previous`.
- `src/printscreen.rs:556-618`: helpers parametrizables por subclave (`capture_previous_at`, `write_dword`, `delete_dword`, `restore_at`, `disable_keeping_previous_at`); los públicos delegan con `HKCU\Control Panel\Keyboard`.
- `src/printscreen.rs:938-1116`: arnés de claves temporales y 6 pruebas nuevas.

## Pruebas

- Claves temporales bajo `HKCU\Software\Capturador-Test\<pid>-<nanos>-<contador>`, creadas por prueba y borradas con un guard `Drop` (también si falla); un mutex serializa el borrado de la clave padre. Nunca se usa la clave real salvo lectura.
- Casos: presente 1, presente 0, ausente, valor inesperado `0x8000_0001` (reversión exacta en cada uno), distinción ausente/0/1/7 y borrado idempotente, y instantánea (solo lectura) del ajuste real antes/después para probar que la clave temporal no lo toca.
- Resultado: **23 passed, 0 failed** en el módulo (arnés aislado con `windows-sys 0.61.2`).

## Verificación en el repo

- `cargo check --locked --tests`: **bloqueado por errores ajenos en curso** (`ui.rs` importa `crate::autosave`, `crate::editor`, `crate::editor_runtime`; además hay errores en `settings`/`gallery` por otros cambios en vuelo). Ningún error ni aviso atribuido a `printscreen.rs`.
- `cargo test --locked` y `cargo build --locked`: no ejecutables mientras el árbol no compile; no se modificó ningún archivo ajeno (cada uno tiene su worker).

## Límites y dudas

- ¿Surte efecto sin reiniciar sesión? Es una **duda documentada, no verificada**: `RESTART_NOTE` ya avisa de que Windows puede pedir cerrar sesión y volver a entrar, y `RegisterHotKey` puede aceptar la tecla sin entregarla (PS-LIVE-01). No se inventa un resultado.
- Las pruebas de registro necesitan permiso de escritura normal del usuario en HKCU (sin administrador).
