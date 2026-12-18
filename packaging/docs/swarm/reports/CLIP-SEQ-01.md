# CLIP-SEQ-01 · Secuencia 0 del portapapeles (REV-02 [2])

Fecha 2026-12-09. Único escritor de `src/clipboard.rs` en esta tarea; no se tocó
ningún otro archivo de código.

## Decisión

**`0` no es un fallo por sí mismo: se permite la primera copia de una sesión y
se mantiene el guard por igualdad.**

- La documentación de Microsoft de `GetClipboardSequenceNumber` solo dice que
  devuelve 0 **si no hay `WINSTA_ACCESSCLIPBOARD`**; no declara 0 como error
  general. El contador es por estación de ventanas y arranca en 0 (Wine
  `clipboard->seqno = 0`, ReactOS `iClipSequenceNumber`), así que una sesión
  recién arrancada sin escrituras previas devuelve 0 legítimamente.
- Antes, `transfer` rechazaba `expected_sequence == 0` y `current_sequence()`
  convertía 0 en error: en esa sesión toda copia fallaba para siempre
  (reintentar no cambia el contador). Era el bloqueo que sospechaba REV-02 [2].
- Protección de carrera intacta: se compara la lectura previa con la posterior
  a `OpenClipboard` por igualdad. Cualquier escritor ajeno incrementa el
  contador y los valores difieren → rechazo. Dos ceros solo se aceptan juntos
  (nada ha cambiado aún); un 0 actual con esperado ≠ 0 también se rechaza.
  `OpenClipboard` exige el mismo acceso que la lectura, de modo que un 0
  leído con el portapapeles ya abierto no puede ser el fallo documentado de
  acceso.

## Cambios (`src/clipboard.rs`)

- `src/clipboard.rs:265-274`: comentario de `sequence()` corregido (0 inicial
  válido, no «siempre fallo»).
- `src/clipboard.rs:289-295`: nueva función pura
  `sequence_unchanged(expected, current) -> Result<(), String>`; único punto
  de decisión del guard.
- `src/clipboard.rs:432-434`: documentación de `transfer` actualizada.
- `src/clipboard.rs:455`: se elimina el rechazo incondicional de 0 y
  `current_sequence`; queda `sequence_unchanged(expected_sequence, sequence())`.
- `src/clipboard.rs:556` y `src/clipboard.rs:565`: dos pruebas nuevas.

## Pruebas

- `cargo test --locked clipboard` → **18 passed, 0 failed, 1 ignored** (filtro
  amplio; `clipboard::tests` = 14 passed + 1 ignored: las 12 previas + 2 nuevas).
- `cargo test --locked` → **733 passed, 0 failed, 3 ignored** (línea base
  731/0/3; +2 por las pruebas nuevas).

Escenarios puros cubiertos: `(0,0)` permite (primera copia de sesión),
`(7,7)` permite, `(7,8)` y `(0,1)` rechazan (otro escritor), `(7,0)` rechaza
(lectura fallida). Formatos CF_UNICODETEXT, DIB, DIBV5 y DROPFILES sin cambios.

## Pendiente

- Verificación en una estación de ventanas recién arrancada: no ejecutada
  (crear una estación nueva deniega el acceso; no se toca el portapapeles real).
  La decisión queda cubierta por prueba pura y por la evidencia documental.
- REV-02 [1], [3] y [4] quedan fuera de este encargo.
