# VIEW-FIX-01 — Aserción obsoleta del estado de atajos en `view::tests`

**Diagnóstico.** `view.rs:353` ya pinta `s.shortcut_status()` (helper compartido de
`ui.rs`), así que la vista legacy muestra el contrato nuevo tal cual. Solo fallaba
la aserción del test, que esperaba el texto antiguo «No se pudo registrar 1 de 4»;
la cabecera nueva es «Windows rechazó 1 de 4 registros.» más la nota de entrega.

**Cambio.** `src/view.rs:827` (test `shortcut_row_shows_field_state_and_reason_when_one_fails`):
se sustituye la aserción del texto antiguo por `Windows rechazó 1 de 4 registros` y
se añade la comprobación de `crate::hotkeys::DELIVERY_UNVERIFIED_NOTE` (registro y
entrega son cosas distintas). No se tocaron `ui.rs` ni `hotkeys.rs`; el resto de
aserciones (etiqueta, combinación, estado y motivo) se conservan.

**Pruebas.**
- `cargo test --locked view`: 109 passed, 0 failed (exit 0).
- `cargo test --locked`: 787 passed, 0 failed, 3 ignored (exit 0).

**Riesgo.** Ninguno funcional: solo cambia una prueba. Queda pendiente que la
interacción real de los atajos se valide manualmente (fuera de alcance).
