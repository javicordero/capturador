# PS-06 — Verificación de la escritura de Impr Pant (ui.rs)

## Qué cambió (solo `src/ui.rs`)
1. `use_capturador_for_printscreen` ya no anuncia éxito tras `printscreen::disable()`:
   relee en crudo y clasifica antes de escribir el aviso.
   - `let verification = printscreen::verify_disabled(printscreen::read_user_raw());`
   - después `refresh_printscreen()` + `reregister_all_shortcuts()` (flujo intacto) y
     `self.printscreen_notice = printscreen_change_notice(&verification, &re_register);`
2. Guarda nueva al principio del handler, tras `refresh_printscreen()`:
   si `self.printscreen == Some(SnippingState::Unavailable(e))` no se escribe nada
   (ni diálogo, ni respaldo, ni HKCU) y el aviso dice que falló la lectura, que no se
   escribió y qué comprobar (`HKCU\Control Panel\Keyboard`). Motivo en comentario PS-05:
   `Unavailable` no es «valor sin definir».
3. Sin cambios: política bloqueada, corto-circuito de `Disabled`, diálogo de confirmación,
   guardado del respaldo, `reregister_all_shortcuts` y la rama `Err` de `disable()`
   (que sigue limpiando el respaldo porque no se escribió nada).
4. Función pura nueva (privada, módulo ui.rs, junto a `history_root`):
   `fn printscreen_change_notice(verification: &printscreen::Verification, re_register: &Result<(), String>) -> String`.

## Textos por rama
- `Applied` + re-registro OK → `printscreen::applied_notice()`:
  «Se escribió 0 y la relectura lo confirma: Impr Pant queda para Capturador.» + `RESTART_NOTE`
  (cerrar sesión/reiniciar y reiniciar Capturador). No dice «asignado a Capturador».
- `Applied` + re-registro Err → igual + «pero no se pudo re-registrar el atajo: {e}. Reintenta desde Ajustes.» + `RESTART_NOTE`.
- `NotApplied(state)` → «No se aplicó: {Verification::message()}» (incluye el `state.label()`
  releído, p. ej. «Impr Pant está asignado a Recortes») + «El respaldo del valor anterior se
  conserva, así que puedes reintentar o revertirlo desde Ajustes.». Nunca «asignado a Capturador»
  ni «Se escribió 0 y … confirma».
- `Unreadable(e)` → «El ajuste se escribió, pero la comprobación falló: No se pudo releer el
  ajuste de Impr Pant: {e} … respaldo se conserva … revertirlo desde Ajustes.» + `RESTART_NOTE`.
- En `NotApplied`/`Unreadable` un fallo de re-registro se añade como frase final.

## API de `printscreen` usada (sin tocar el módulo)
`disable()`, `read_user_raw() -> Result<Option<u32>, String>`,
`verify_disabled(Result<Option<u32>, String>) -> Verification`, `Verification::{Applied,NotApplied(SnippingState),Unreadable(String)}`,
`Verification::message()`, `applied_notice()`, `restart_note()`, `SnippingState::Unavailable(String)`, `previous()`.

## Pruebas añadidas (ui::tests, puras)
- `applied_relaectura_is_the_only_branch_that_reports_success`: éxito cita la relectura y «cerrar sesión»; no «asignado a Capturador».
- `not_applied_says_what_was_read_and_keeps_the_backup_for_reverting`: Enabled y Missing; sin éxito ni «asignado a Capturador»; ofrece respaldo/revertir.
- `unreadable_relaectura_names_the_error_and_the_way_out`: menciona «acceso denegado», el fallo de relectura y revertir.
- `a_failed_reregistration_is_appended_without_inventing_success`: el error de re-registro se añade en Applied y NotApplied sin sonar a éxito.
Las 22 pruebas previas del módulo `ui` (p. ej. `auto_hide_needs_the_preference_a_blur_and_an_idle_panel`) siguen intactas.

## Verificación real
- `cargo check --locked`: exit 0 (sin errores; solo warnings preexistentes de dead_code).
- `cargo test --locked ui::`: 26 passed, 0 failed.
- `cargo test --locked`: **631 passed, 0 failed, 3 ignored** (base 627 + 4 nuevas).
- No se ejecutó el binario, ni la escritura real de HKCU, ni release/instalador; ningún otro módulo fue editado.

## Falsos positivos / riesgos que quedan
- DWORD 0 confirmado ≠ tecla operativa: Recortes puede retener Impr Pant hasta cerrar sesión
  (y la directiva `MakePrintScreenKeyYieldable=0` no se comprueba tras escribir); el aviso solo
  afirma el valor medido y pide sesión nueva + reinicio de Capturador.
- Si `disable()` devuelve Ok pero el valor nunca llegó a HKCU, el respaldo se conserva y el aviso
  invita a reintentar/revertir; no se revierte automáticamente (decisión explícita).
- `revert_printscreen_setting` sigue sin verificar su relectura (fuera del alcance PS-06).
- La guarda `Unavailable` no tiene prueba unitaria: exigiría inyectar la lectura y el handler
  real escribe en HKCU (no se ejecuta). Cubierta por lectura de código.
