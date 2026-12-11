# SESSION-FIRST-CAPTURE-01 — La primera captura arranca al iniciar sesión

Fecha: 2026-12-10. Proyecto: Capturador (Rust 2024, Windows, GUI Rune).
Lote único: este subagente fue el único escritor de `src/ui.rs`.

## Comportamiento aplicado

- **Iniciar sesión arranca de inmediato una captura de región**, el mismo flujo
  que el atajo de captura (`start_capture(CaptureMode::Region, false)`, el que
  despacha `ShortcutAction::Replace`). Aplica a toda entrada que llegue a
  `toggle_session`: Ctrl+Impr Pant, bandeja, botón del panel.
- **Finalizar sesión no captura nada**: `finish` (atajo, bandeja, panel y HUD)
  no contiene ninguna llamada a `start_capture`.
- La captura se añade a la sesión como cualquier otra: `start_capture` fuerza
  `append` con `batch.in_session()` y el lote en sesión ya hace append.
- **Cancelar** deja la sesión iniciada y no relanza otra captura: la
  finalización del worker no llama a `start_capture`; el siguiente
  Ctrl+Impr Pant finaliza la sesión.
- **No hay un «modo activo» guardado que respetar.** Se confirmó con búsqueda
  en `src/` de `active_mode`, `last_mode`, `saved_mode`, `current_mode`,
  `pending_mode`, `capture_mode_active` y «modo activo»: sin coincidencias. El
  atajo de captura usa siempre región/reemplazar.

## Cambio en `src/ui.rs`

Rama de inicio de `toggle_session` (al final, tras el alta completa de la
sesión):

```rust
self.message = crate::i18n::tr(self.preferences.language, "message.session_started").into();
// Iniciar sesión captura de inmediato: el mismo flujo que el atajo de
// captura (región, reemplazar). No hay un modo activo guardado que
// respetar. El aviso de sesión ya se emitió una sola vez; la tarjeta
// de la captura solo lo sustituirá al completarse (AVI-01).
self.start_capture(CaptureMode::Region, false);
```

Orden elegido: primero todo el cambio de sesión (lote, HUD, galería, aviso,
mensaje) y la captura al final.

- El aviso de sesión se emite exactamente una vez (`show_session_notice(true)`);
  la tarjeta de la captura solo lo sustituye al completarse (decisión AVI-01
  ya documentada). No se emite dos veces ni se pierde por no haberse pedido.
- `start_capture` es quien oculta el panel (`HideRequested(AutoHide)` +
  `CaptureStarted`), así que iniciar sesión no trae el panel al frente.
- Si el usuario cancela, la sesión sigue viva y no se relanza nada.

## Pruebas añadidas (en `src/ui.rs`)

- `starting_a_session_starts_one_capture_and_finishing_starts_none`: al
  iniciar, el panel visible queda oculto (la captura se pidió) y, sin runtime,
  termina limpia (`busy` falso, sin `capturing`); al finalizar no se relanza.
- `finishing_without_a_session_requests_no_capture`: `finish` sin sesión no
  oculta el panel (no pide captura) ni cambia el estado.
- `a_cancelled_first_capture_keeps_the_session_and_does_not_relaunch`: tras la
  limpieza de cancelación la sesión sigue iniciada, `busy`/`capturing` quedan
  libres y el siguiente toggle finaliza.
- `toggling_during_the_first_capture_finishes_the_session_without_relaunching`:
  con una captura viva, el toggle finaliza (mensaje de sesión finalizada, no el
  de ocupado), conserva `busy`/`capture_run` y no lanza otra.
- `toggle_session_starts_exactly_one_capture_and_finish_none`: sobre el fuente
  de producción, `toggle_session` contiene exactamente una llamada a
  `start_capture(` y `State::finish` ninguna.

**Límite headless:** sin ventana/AppHandle no hay worker real. No se puede
ejercer la rama `Ok(None)` del hilo de captura ni comprobar en pantalla el
no-robo de foco; la máquina de estados `panel_state` ya garantiza que una
captura oculta el panel y bloquea revelaciones, y las pruebas cubren ese estado,
no el píxel.

## Verificación final

`target\debug\capturador.exe` estaba en uso por una instancia del mismo
ejecutable (PID 34908, `C:\Users\Usuario\Desktop\capturador\target\debug\capturador.exe`);
se cerró con `Stop-Process -Id 34908` antes de compilar.

- `cargo check --locked --tests`: **OK**, 0 errores, 38 avisos (preexistentes).
- `cargo test --locked`: **848 passed, 0 failed, 3 ignored**.
- `cargo build --locked` (debug): **OK**, 0 errores, 190 avisos (dead_code
  preexistente del binario sin `cfg(test)`; ninguno menciona el código nuevo).
- `target\debug\capturador.exe`: **81 425 408 bytes**, 2026-12-10 12:24:31.

Nota de proceso: el primer intento de la suite falló 4 pruebas porque un
contador de pruebas con `#[cfg(test)]` dentro del código de producción rompía
las pruebas que cortan el fuente en el primer `#[cfg(test)]`. Se retiró ese
seam y se sustituyó por aserciones de estado y un conteo estructural; el
reintento (uno, el máximo permitido) quedó verde.

No se tocó el registro real, ni preferencias reales, ni se hizo release o
instalador. La verificación en vivo de Ctrl+Impr Pant (que la primera captura se
abra sin pulsar Impr Pant otra vez) queda pendiente del usuario.
