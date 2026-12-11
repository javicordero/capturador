# HUD-FINISH-BUTTON-01 — Control claro de «Finalizar sesión» en el HUD

Fecha: 2026-12-10
Alcance: `src/view.rs`, `src/ui.rs`, `src/i18n.rs` (lote de un solo escritor para
esos tres archivos). Sin release, instalador, registro real ni preferencias
reales.

## Queja atendida

El HUD de sesión mostraba «Sesión de capturas activa · 2 capturas» y debajo
«Atajo: Ctrl+Mayús+Impr Pant». El atajo no aporta nada como texto principal y
no había un control evidente para terminar la sesión.

## Cambios

### `src/view.rs` — `hud`

- Fila superior conservada: punto de estado, `session.active`
  (`session-active`) y la insignia del contador (`session-count`).
- Se eliminó la línea de texto `session.shortcut` y el botón solo-icono
  `session-stop` de 26×26. Queda **un único** control de fin.
- Nuevo botón `session-finish`, a ancho completo y **24 pt de alto**, con icono
  de stop + texto «Finalizar sesión»:
  - `role("button")`, `label("Finalizar sesión")`, `focusable(true)`,
    `press_on_return()` (Espacio y Return con foco, patrón WAI-ARIA de botón).
  - `help("Finalizar sesión (Ctrl+Mayús+Impr Pant)")`: el atajo pasa al tooltip
    accesible, no a una línea principal.
  - `on_press_tx(|s, _| s.finish())`: la misma acción que la ranura
    `session_finish`, la bandeja y `Hud::finish`/`State::finish`.
- La altura sigue cuadrando con `HUD_SIZE` (334×68): 20 pt de relleno de
  tarjeta + 20 de fila de estado + 3 de hueco + 24 del botón = 67 pt.

### `src/ui.rs`

- `Hud::shortcut` por defecto pasa a `DEFAULT_HOTKEY_SESSION_FINISH`: el HUD solo
  se muestra en sesión y su botón finaliza. `sync_hud` sigue inyectando el atajo
  vigente con `session_shortcut_label()`.
- Costura de prueba `#[cfg(test)] Hud::finish_presses`: `Hud::finish` cuenta la
  solicitud antes de delegar en `panel.update(|s, _| s.finish())`, para poder
  demostrar en headless que una pulsación finaliza una vez (el `AppHandle` real
  no es inspeccionable).
- Las pruebas que aislaban el código de producción con el primer
  `#[cfg(test)]` ahora usan el helper `production_source`, que corta en el
  módulo de pruebas (`\n#[cfg(test)]\nmod tests`). Sin ese ajuste, la costura
  anterior hacía que seis pruebas vieran medio archivo.
- `hud_spec` usa el atajo de fin por defecto.

### `src/i18n.rs`

- Nueva fila `session.finish_help`: «Finalizar sesión ({shortcut})» /
  «End session ({shortcut})».
- Retiradas `session.shortcut` y `session.stop`, que ya no tenían ningún uso.
- La etiqueta visible reutiliza `action.finish_session` («Finalizar sesión» /
  «End session»), sin duplicar texto.

## Pruebas

- Nueva `view::tests::hud_finish_button_is_the_only_finish_control_and_presses_once`:
  - no existen `session-shortcut` ni `session-stop`;
  - `session-finish` es `button`, con etiqueta, enfocable, ayuda con el atajo y
    alto ≥24 pt;
  - una pulsación de ratón solicita el fin exactamente una vez;
  - con foco, Espacio y Return solicitan el fin una vez cada uno.
- Ajustadas las pruebas que buscaban `session-shortcut`/`session-stop` y la
  que comparaba el atajo por defecto del HUD.

## Verificación

| Comprobación | Resultado |
|---|---|
| `cargo check --locked --tests` | OK, salida 0; 38 avisos `dead_code` preexistentes, ninguno nuevo |
| `cargo test --locked` | **855 passed, 0 failed, 3 ignored** (858 ejecutadas, 2.19 s) |
| `cargo build --locked` (debug) | OK, salida 0 |
| `target\debug\capturador.exe` | **81 432 064 bytes**, 2026-12-10 13:30:01 |

El .exe estaba en uso por una instancia `capturador` (PID 36760) desde la ruta
exacta `C:\Users\Usuario\Desktop\capturador\target\debug\capturador.exe`; se
cerró solo con `Stop-Process -Id 36760`, se compiló una vez y no se reinició.

## Pendiente (manual, no marcado como hecho)

- Validación visual del HUD real: sigue oculto salvo en sesión y no hay captura
  real de esta ventana.
- El HUD es `WS_EX_NOACTIVATE`; la navegación con teclado (`focusable`,
  Espacio/Return) está probada headless, pero que Windows entregue el foco de
  teclado a esa ventana pasiva solo lo puede confirmar el usuario.
