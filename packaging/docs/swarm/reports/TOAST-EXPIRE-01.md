# TOAST-EXPIRE-01 — Cada tarjeta del aviso caduca a los 4,5 s, también en sesión

Fecha: 2026-12-10 · Lote único · Sin release ni instalador · Sin registro ni preferencias reales.

## Decisión aplicada (del usuario)

Hasta ahora las tarjetas del aviso de sesión se quedaban fijas. Ahora **toda**
tarjeta (miniatura o texto) recibe su plazo de `AUTO_DISMISS_MS` (4.500 ms) al
llegar y expira de forma **individual**, también en sesión. La pila sigue con
máximo 4 tarjetas y el hueco entre ellas se mantiene.

## Cambios

### `src/toast.rs`
- La distinción «fija en sesión» desaparece del modelo: `Card::deadline_ms`
  pasa de `Option<u64>` a `u64` (toda tarjeta tiene plazo) y `set_session` deja
  de cancelar plazos o desvanecidos; solo guarda el metadato de sesión, que
  sigue decidiendo si las capturas se apilan o sustituyen.
- `push` arma siempre `now + AUTO_DISMISS_MS`; `push_message` usa el mismo
  plazo. Se retira `MESSAGE_DISMISS_MS` (2.800 ms), la única duración que
  quedaba aparte, y `AUTO_DISMISS_MS` es documentada como única constante.
- `restart_timer` ya reinicia en sesión (antes retornaba sin hacer nada).
- `next_deadline` devuelve `None` solo con la pila vacía; se elimina
  `has_auto_timer` (con tarjetas siempre hay alarma) y `poll` simplifica sus
  ramas de espera.
- Documentación del módulo y de la pila actualizada (tiempo, tarjetas de
  texto, plazo por tarjeta).

### `src/ui.rs`
- `sync_toast_session` se conserva (metadato de apilado) con su comentario
  corregido; los comentarios de `toggle_session`/`finish` ya no hablan de
  tarjetas fijas.

### `src/panel_view.rs`
- Tooltip de iniciar sesión: «…los avisos se apilan y **caducan** solos».
- Tooltip de finalizar sesión: «Finalizar sesión: conserva el lote.» (ya no
  promete «avisos abiertos»).

### `src/i18n.rs`
- `panel.session_start_help` ES/EN actualizado («caducan solos» /
  «expire on their own»).
- `panel.session_finish_help` ES/EN actualizado.

### `src/settings_texts.rs`
- Revisado: no había textos ES/EN que describieran el aviso fijo en sesión, así
  que no hizo falta tocarlo.

### `docs/ajustes.md`
- Documenta que cada tarjeta se oculta a los 4,5 s también en sesión, que se
  apilan hasta cuatro y que se mantiene el hueco.

## Pruebas

Retiradas/invertidas:
- `session_cards_never_auto_dismiss` → sustituida.
- `switching_to_session_makes_a_visible_card_fixed` → invertida como
  `switching_to_session_keeps_the_visible_deadline_running`.
- `ui::tests::a_lone_capture_shows_one_card_that_fades_and_a_session_pins_it`
  → `a_lone_capture_shows_one_card_that_fades_in_session_too`.

Añadidas:
- `session_cards_expire_at_4500_and_not_before`: a 4.499 ms ninguna se ha ido;
  a 4.500 empiezan los desvanecidos; a 4.720 se van.
- `session_cards_expire_individually`: la tarjeta que llega después expira
  después y la retirada de la primera no toca el plazo de la segunda.
- `an_action_restarts_the_timer_in_session_too`.

Conservadas y actualizadas: pila máx. 4 (`session_captures_stack_up_to_max_visible`,
`the_stack_keeps_the_newest_cards_and_never_leaves_the_screen`), hueco y
posición (`stacked_cards_keep_a_visible_gap...`, `anchor_position_*`),
carreras de reloj (`a_push_after_a_long_idle_gap...`,
`a_push_after_dismissing_the_last_card...`), tarjeta de texto exclusiva y
captura que la sustituye.

## Verificación (cifras reales)

| Comando | Resultado |
|---|---|
| `cargo check --locked --tests` | OK, sin errores (solo warnings de código muerto preexistentes) |
| `cargo test --locked` | 860 pruebas: **857 pasan**, 0 fallan, 3 ignoradas (`finished in 2.32s`) |
| `cargo build --locked` | OK (`Finished dev profile in 5.29s`) |

El primer `cargo build` falló porque `target\debug\capturador.exe` estaba en
uso por la instancia PID 33176, con esa misma ruta. Se cerró solo con
`Stop-Process -Id 33176` y se compiló una vez más con éxito.

Ejecutable: `C:\Users\Usuario\Desktop\capturador\target\debug\capturador.exe`
- Fecha: 2026-12-10 13:49:21
- Tamaño: 81.430.528 bytes (77,66 MiB)
- SHA-256: `58480079DB5BA50E523FBC01A4D75689580D643B31555BD0ACCD5915ABF15B27`