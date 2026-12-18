# PS-07 — Verificación de la reversión de Impr Pant (ui.rs)

## Qué comprueba ahora `revert_printscreen_setting` (solo `src/ui.rs`)
Tras `printscreen::restore(previous)` ya no se anuncia nada sin releer:
`let verification = verify_restore(previous, printscreen::read_user_raw());`.

- `fn verify_restore(previous: printscreen::Previous, read_back: Result<Option<u32>, String>) -> printscreen::Verification`
  (privada, pura): compara el valor leído con el esperado.
  - `Previous::Value(v)` → `Applied` solo si se releyó `Some(v)`;
  - `Previous::Missing` → `Applied` solo si se releyó `Ok(None)` (ausente, no `Disabled`);
  - `Err(e)` → `Unreadable(e)`; cualquier otro valor → `NotApplied(classify(Ok(valor)))`.
- API real usada: `Previous::{Value,Missing}`, `read_user_raw()`, `classify()` (para el label del estado),
  `Verification::{Applied,NotApplied,Unreadable}` y `Verification::message()`. No se inventó API:
  `verify_disabled` no sirve aquí porque `Missing` no es «0».

## Aviso (función pura extendida)
`printscreen_change_notice(change: PrintScreenChange, &Verification, &Result<(), String>)`, con
`PrintScreenChange::{UseCapturador, Revert}`; la ruta de escritura conserva sus textos PS-06.
- `Revert` + `Applied`: «Ajuste de Impr Pant revertido: la relectura confirma que el valor quedó como
  estaba antes del cambio. Windows puede necesitar cerrar sesión y volver a entrar…».
- `Revert` + `NotApplied(state)`: «No se aplicó la reversión: la relectura encontró {state.label()}.
  El respaldo del valor anterior se conserva, así que puedes reintentar la reversión desde Ajustes.».
- `Revert` + `Unreadable(e)`: «Se intentó revertir, pero la comprobación falló: No se pudo releer… {e}
  … el respaldo se conserva, puedes reintentar la reversión…».
- Un fallo de re-registro se añade como frase final; `self.message` sigue copiándose igual.

## Cuándo se conserva el respaldo
Solo se limpia `printscreen_backup_active/previous/was_present` y se guarda preferencias cuando
`verification.is_applied()`. En `NotApplied`/`Unreadable` no se toca el respaldo ni se guarda nada:
el botón de revertir sigue disponible para reintentar. La rama `Err` de `restore` no cambia.

## Pruebas (puras, sin registro)
- `restore_verification_accepts_only_the_previous_value_or_its_absence`: 7 casos (`Value`/`Missing`/error),
  incluido 0 frente a ausencia.
- `restored_relaectura_is_the_only_revert_branch_that_reports_success` y
  `a_failed_revert_shows_the_read_state_and_keeps_the_backup`: textos por rama, sin «asignado a Capturador»,
  sin «Se escribió 0» y con el respaldo visible.
- Las 4 pruebas PS-06 y las del módulo `ui` siguen intactas (solo cambia la aridad de la función pura).

## Verificación real
- `cargo check --locked`: exit 0.
- `cargo test --locked ui::`: **29 passed, 0 failed** (26 + 3 nuevas).
- `cargo test --locked`: **632 passed, 2 failed, 3 ignored**. Los 2 fallos son externos y previos a este
  encargo, en el archivo del otro worker: `settings_view::tests::activate_resolves_toggle_choice_chevron_button_and_hotkey`
  (`settings_view.rs:3488`) y `settings_view::tests::step_moves_choices_in_both_directions`
  (`settings_view.rs:3516`, `step("tema", +1)` devuelve `None` en vez de `SetTheme(Light)`). No los toqué.

## Riesgos
- Restaurar a ausente deja la tecla en el valor por defecto de Windows (Recortes); la relectura solo
  confirma el valor, no el dueño efectivo de la tecla (puede requerir sesión nueva).
- Si la relectura confirma pero falla el guardado de preferencias, el aviso lo dice y el respaldo puede
  reaparecer al reiniciar; se mantiene el comportamiento previo de la escritura.
- No se ejecutó el binario ni escrituras reales de HKCU; release/instalador no tocados.
