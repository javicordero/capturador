# PS-05 — Honestidad de estado en printscreen.rs

## Alcance y resultado
Solo `src/printscreen.rs`. Sin cambios en escritura (`disable`/`restore`/`delete`),
política, nombre de clave ni tipo REG_DWORD.

## Diff conceptual
1. **Lectura separa «no existe» de «no se pudo leer»**
   - `open_key` se divide: `open_key_checked(root, subkey, access) -> Result<Key, u32>`
     (código Win32 crudo) y `open_key` (mensaje de texto idéntico al anterior, usado
     por `write_user_value`/`delete_user_value`; escritura intacta).
   - Nueva función pura `read_outcome(status: u32, value: Option<u32>) -> Result<Option<u32>, String>`:
     - `ERROR_SUCCESS` + `Some(v)` → `Ok(Some(v))`
     - `ERROR_FILE_NOT_FOUND` | `ERROR_PATH_NOT_FOUND` → `Ok(None)` (ausencia real)
     - `ERROR_SUCCESS` + `None` → `Err("el valor de Impr Pant no es un DWORD")`
     - cualquier otro código → `Err("no se pudo leer el ajuste de Impr Pant (código N): puede
       ser un problema de acceso o de integridad de la clave")`
   - `read_dword` ya no convierte todo fallo en `Ok(None)`: apertura fallida pasa su código a
     `read_outcome`, y la consulta pasa `(status, valor-solo-si-es-DWORD-de-4-bytes)`.
   - Firma pública intacta (`read_user_raw`, `state`, `previous`, `verify_*`).
   - Import añadido: `ERROR_FILE_NOT_FOUND`, `ERROR_PATH_NOT_FOUND` (Foundation, ya en features).
   - Limpieza: `Ok(Some(other))` → `Ok(Some(_))` en `classify` (avisaba de variable sin usar; sin
     cambio semántico).
2. **Texto de `Missing`** (sustituye «Impr Pant está asignado a Recortes (valor de Windows sin
   definir)»):
   «El ajuste de Impr Pant no está definido en Windows: se usará su valor por defecto
   (Recortes). Puedes fijarlo explícitamente en 0 para dejarlo disponible para Capturador.»
   No hay variantes EN en este archivo (todo el módulo es ES), así que solo se tocó una.
3. **Doc comment de `SnippingState`** a nivel de enum: qué se mide en cada variante y qué no se
   puede afirmar; nota en `needs_fix` de que `Missing` se apoya en el valor por defecto, no en
   una asignación leída.

## Semántica final por variante
- `Disabled`: se leyó 0. Único caso que afirma que HKCU no entrega la tecla a Recortes.
- `Enabled`: se leyó ≠0 (1 u otro). HKCU sí la entrega.
- `Missing`: comprobado que el valor no existe; **nada medido sobre la asignación**, solo que
  regirá el valor por defecto (Recortes en Win11). Fijar 0 es recomendación, no corrección.
- `Unavailable(msg)`: la consulta falló (acceso denegado, tipo inesperado, otro código). Nada
  se puede afirmar; el mensaje describe el fallo. `needs_fix() == false`.

## Pruebas añadidas (mod tests existente, sin registro real)
- `classify_names_every_measured_value_and_keeps_read_errors_apart`: 0→Disabled, 1→Enabled,
  7→Enabled, None→Missing, Err("acceso denegado")→Unavailable (no Missing) y sin `needs_fix`.
- `read_outcome_only_maps_real_absence_to_none`: SUCCESS+Some, FILE/PATH_NOT_FOUND→Ok(None),
  ACCESS_DENIED→Err y `classify`→Unavailable, código 87→Err, SUCCESS+None→Err.
- `missing_label_says_undefined_and_does_not_claim_a_measured_assignment`: contiene
  «no está definido» y «valor por defecto», no contiene «asignado», ofrece el 0 y difiere del
  texto de `Enabled`.

## Verificación real
- `cargo test --locked printscreen` → **35 passed; 0 failed** (587 filtrados), incluidos los 3
  nuevos y los 14 previos de `printscreen` (17 en total en el módulo). También pasan
  `settings::tests::printscreen_*` y `panel_view::tests::printscreen_*` que consumen `label()`.
- `cargo check --locked` → Finished, **sin avisos en printscreen.rs**.
  (Un primer intento falló por `knob_is_last` en `src/settings_view.rs`, de otro worker; se
  reintentó después y compiló sin tocar ese archivo.)
- No se ejecutó el binario; no se compiló release ni instalador.

## Consecuencias para otros workers
- `Missing` **ya no implica una asignación medida**; sigue teniendo `needs_fix() == true`, así que
  `Detection::actionable()` y la oferta de arreglo no cambian. Si `settings_view.rs`/textos
  imprimen el porqué, deben decir «no está definido» y no «Windows lo tiene en Recortes».
- Caso nuevo alcanzable: acceso denegado real → `Unavailable` con mensaje con código. La UI debe
  mostrarlo como error de lectura (sin botón de arreglo), no como valor ausente.
- `Policy::Unavailable` puede aparecer ahora si HKLM falla por acceso (antes se degradaba a
  `Yieldable` silenciosamente). `Detection.blocked` sigue siendo `false` en ese caso y
  `Detection::label()` ignora la política no bloqueante, así que no hay cambio visual salvo que
  otro worker muestre el motivo de la política.
- Nada que hacer en `ui.rs` por la firma: todo público se mantuvo.
