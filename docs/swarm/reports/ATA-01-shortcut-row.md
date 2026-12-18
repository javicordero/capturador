# ATA-01 — Fila de atajos solo cuando falla alguno

## Cambios

- `src/hotkeys.rs:465-540`: datos estructurados puros del estado de registro:
  `ShortcutState { Pending, Accepted, Refused }` con `label()` (`sin comprobar`,
  `activo`, `no registrado`) e `is_failure()`; `ShortcutHealth { label, chord,
  state, reason: Option<String> }` con `is_failure()` y `summary()` (cuál,
  estado y motivo en una línea).
- `src/ui.rs:216`: `display_hotkey` muestra la combinación en forma legible sin
  cambiar lo guardado; si no se puede analizar, la deja tal cual.
- `src/ui.rs:310`: `State::shortcut_health()` construye los cuatro
  `ShortcutHealth` desde `hotkey_specs()` + `shortcuts` (sin consultar Windows).
- `src/ui.rs:333`: `State::shortcut_failures()` filtra solo `Refused`.
- `src/ui.rs:340-378`: `shortcut_status()` reescrito sobre los datos
  estructurados:
  - sin comprobar: `Registro de atajos: sin comprobar.` (sin cambios);
  - sin fallos: `Registro aceptado por Windows: N/4 atajos.` (sin cambios);
  - con fallos: `No se pudo registrar M de 4 atajos.` + `summary()` de cada
    fallo + qué puede hacer el usuario (`Ajustes → Atajos` u cerrar la
    aplicación que use el atajo). No contiene «Registro aceptado por Windows».
- `src/view.rs:323-358`: el botón «Reintentar registro» (`retry-shortcuts`) y el
  texto de estado (`shortcut-status`) solo se añaden si
  `shortcut_failures()` no está vacío. Con 4 OK no aparece ninguno de los dos;
  «Abrir Configuración de teclado» (`keyboard-settings`) sigue visible.
- `src/ui.rs:4284-4297`: helper `#[cfg(test)]` (`seed_shortcut_registrations`)
  para que las pruebas de `view.rs` siembren estados sin tocar Windows. Vive
  después del módulo de pruebas para no alterar el recorte de código de
  producción que hace `a_capture_shows_the_toast_instead_of_the_gallery`.

## Contrato estructurado

```rust
pub enum ShortcutState { Pending, Accepted, Refused }
pub struct ShortcutHealth {
    pub label: &'static str,
    pub chord: String,
    pub state: ShortcutState,
    pub reason: Option<String>,
}
impl State {
    pub fn shortcut_health(&self) -> Vec<ShortcutHealth>;
    pub fn shortcut_failures(&self) -> Vec<ShortcutHealth>;
}
```

`reason` es el error ya redactado que guarda `Registration::Refused`
(conflicto de Windows, atajo inválido, Ctrl+S local...). `summary()` no interpreta
jerga: solo antepone `Campo (Combinación): no registrado; `.

## Compatibilidad

- `settings::RuntimeStatus.hotkey_status` sigue siendo `String`; no se tocó
  `settings.rs`, `settings_view.rs` ni `settings_texts.rs`.
- `hotkey_registration_failed` (settings.rs) sigue acertando: el texto de fallo
  lleva `No se pudo...` (una de sus palabras) y con 4 OK se mantiene `4/4`,
  que la función no marca como fallo. El estado pendiente conserva el texto
  exacto que ya ignoraba.

## Pruebas

- `cargo test --locked ui::tests`: **38 passed, 0 failed**.
  - Nuevo `shortcut_health_reports_field_state_and_reason`: 4 Pending → sin
    fallos; 1 Refused → campo `Capturar`, combinación `Impr Pant`, estado
    `Refused` y motivo; el texto incluye el campo, el estado, el motivo y la
    salida; 4 OK → texto aceptado y sin fallos.
  - `retries_only_failed_registrations_with_no_os_calls` ajustado al nuevo
    contrato (ya no busca `3/4` sino `No se pudo registrar 1 de 4` y la línea
    estructurada).
- `cargo test --locked view`: **96 pruebas, 0 fallos** (exit 0).
  - `shortcut_row_hides_retry_and_status_when_all_registered`: 4 Accepted →
    existe `keyboard-settings`, no existe `retry-shortcuts` ni
    `shortcut-status`.
  - `shortcut_row_shows_field_state_and_reason_when_one_fails`: 1 Refused →
    existe `retry-shortcuts` y el texto de estado contiene `No se pudo
    registrar 1 de 4`, `Capturar`, `Impr Pant`, `no registrado` y el motivo.
- `cargo test --locked`: **723 passed, 0 failed, 3 ignored** (726 ejecutadas).

## Nota de integración

`settings_view::hotkey_status_text` solo traduce el prefijo «Registro aceptado
por Windows: » y el texto pendiente exacto. El nuevo texto de fallo se muestra
tal cual (español) en la interfaz inglesa. Es un archivo de otro worker: no se
editó; queda como handoff para quien lo posea.

## Incidencia de proceso

Una escritura de recuperación truncó `src/ui.rs`. Se restauró el blob completo
del snapshot de OpenCode previo a esa escritura y se reaplicaron los cambios
previstos; la suite completa pasa sobre el archivo restaurado.
