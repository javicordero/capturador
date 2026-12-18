# SHORTCUT-SESSION-01 — Ctrl+Impr Pant como único interruptor de sesión

Fecha: 2026-12-10. Proyecto: Capturador (Rust 2024, Windows, GUI Rune).

## Decisión aplicada

- **Ctrl+Impr Pant** pasa a ser el **único interruptor de sesión**: inicia la
  sesión si no la hay y la termina si está activa (misma acción
  `ShortcutAction::Session` → `toggle_session`).
- **Se retira Ctrl+Mayús+Impr Pant** como atajo de sesión.
- Se retira la acción **«Capturar y añadir»** (`ShortcutAction::Append`): su
  único punto de entrada era el atajo y no tenía control en el panel. Añadir a
  la sesión sigue siendo automático al capturar con una sesión activa
  (`start_capture` fuerza `append` con `batch.in_session()`).

## Cambios por archivo

- `src/preferences.rs`: `Hotkeys` queda con `capture`, `session_toggle` y
  `save_batch`; `session_toggle` por defecto `Ctrl+Impr Pant`. `capture_append`
  se tolera al cargar con cualquier tipo JSON y se borra al guardar
  (`RETIRED_HOTKEY_KEYS`). Migración al cargar: `Ctrl+Mayús+Impr Pant` →
  `Ctrl+Impr Pant`; si choca con `capture` (u otra ranura) se conserva el atajo
  del usuario y la sesión toma `Ctrl+Alt+Impr Pant` o, si también está ocupada,
  `Ctrl+Alt+Mayús+Impr Pant`. Valores personalizados de sesión se respetan. La
  migración ocurre al leer, no al guardar. Documentación del módulo y tabla de
  claves actualizadas.
- `src/hotkeys.rs`: campos de validación a 3 (captura, sesión, guardado); la
  reserva de Ctrl+S se mantiene en todos.
- `src/ui.rs`: `ACTION_COUNT = 3`; `ShortcutAction::ALL = [Replace, Session,
  Save]`; retirados el brazo `Append` del handler, la entrada de `hotkey_specs`,
  los mapeos de `hotkey_field_index`/`hotkey_values`/`shortcut_action_for` y la
  descripción de diagnóstico. Índices: sesión pasa de 2 a 1 y guardado de 3 a 2.
- `src/settings.rs`, `src/settings_view.rs`, `src/settings_texts.rs`: fuera
  `HotkeyField::CaptureAppend`, su fila, textos ES/EN, icono y clave de
  inventario; `HotkeyField::ALL` con 3.
- `src/i18n.rs`: retirada `settings.hotkeys.append`; la pista del panel ya no
  anuncia «Ctrl+Impr Pant añade», sino que inicia o cierra sesión; guardián de
  cadenas retiradas ampliado con `append` y `añade`.
- Docs: `docs/plan.md` (modos de captura, estado de la última ejecución y nota
  de atajos), `docs/ajustes.md` (tres acciones, valores de fábrica y migración)
  y `docs/pruebas.md` (prueba manual de Ctrl+Impr Pant, M-03 y recuentos).

## Migración: ejemplos cubiertos por pruebas

| Archivo guardado | Resultado al cargar |
|---|---|
| `capture_append: "Ctrl+F9"` (o null, número, objeto, array) | Se ignora; al guardar desaparece |
| `session_toggle: "Ctrl+Mayús+Impr Pant"` | `session_toggle: "Ctrl+Impr Pant"` |
| `capture: "Ctrl+Impr Pant"` + sesión antigua | `capture` intacto; sesión `Ctrl+Alt+Impr Pant` |
| `capture: "Ctrl+Impr Pant"`, `save_batch: "Ctrl+Alt+Impr Pant"` + sesión antigua | sesión `Ctrl+Alt+Mayús+Impr Pant` |
| `session_toggle: "Alt+F10"` | Se respeta |

## Verificación (una sola pasada al final)

- `cargo check --locked --tests`: **OK**, 0 errores, 38 avisos (dead_code
  preexistentes).
- `cargo test --locked`: **839 passed, 0 failed, 3 ignored**.
  - Cierre: se corrigió en `src/view.rs` (propiedad ampliada solo para esto) la
    expectativa desfasada «1 de 4» → «1 de 3» de
    `view::tests::shortcut_row_shows_field_state_and_reason_when_one_fails`,
    y se recortaron a 3 los estados sembrados de sus dos paneles headless. No
    había otro texto derivado de 4 ranuras en `view.rs`.
- `cargo build --locked` (debug): **OK**,
  `target\debug\capturador.exe` de **81 418 752 bytes** (2026-12-10 01:22:42).

No se probó nada sobre el registro real, preferencias reales, release ni
instalador. Las pruebas manuales de `docs/pruebas.md` (pulsar la tecla física,
sesión real, migración en un perfil real) quedan pendientes del usuario.
