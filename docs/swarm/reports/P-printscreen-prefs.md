# P-printscreen-prefs — Persistir el valor previo de Impr Pant

Estado: **completado dentro del alcance** (`src/preferences.rs` + este informe).
Verificación del módulo: **aislada y verde** (39/40; el único fallo es una prueba
preexistente ajena a estos campos, ver §5). `cargo test --locked preferences::`
en el árbol completo **no compila por `src/ui.rs`**, que pertenece al hub.

## 1. Alcance

- Archivo editado: `src/preferences.rs` (único archivo de código).
- No se tocó `main.rs`, `ui.rs`, `settings.rs`, `printscreen.rs`, `Cargo.toml`,
  ni el registro de Windows. Sin dependencias nuevas, sin red, sin GUI.
- `CURRENT_VERSION` sigue en `1`: es una evolución **compatible** (campos nuevos
  con defecto); los archivos antiguos sin ellos cargan sin error.

## 2. API pública añadida a `Preferences`

```rust
/// DWORD previo de HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled.
///
/// Defecto `None`. Solo se persiste: este motor no lee ni escribe el
/// registro; sirve para que la integración pueda revertir su propio cambio.
pub printscreen_previous: Option<u32>,
/// `true` si el valor existía antes del cambio; `false` si no existía
/// (revertir = borrar). Defecto `false`.
pub printscreen_was_present: bool,
```

`Default` de `Preferences`: `printscreen_previous: None`, `printscreen_was_present: false`.

Semántica de la que responde este motor: **solo almacenar**. No lee ni escribe
`HKCU`, no decide si hay que revertir y no valida la coherencia entre ambos
campos (p. ej. `None` + `true` se acepta y se reemite tal cual). Los valores por
defecto no distinguen «sin cambio registrado» de «no existía»: la integración
debe usar su propia señal (aplicar el cambio solo cuando ella lo hizo) antes de
revertir. Esto queda documentado en la cabecera del módulo.

## 3. Formato en disco

Claves en la **raíz** del JSON:

```json
"printscreen_previous": 1,       // número u32, o null si Option::None
"printscreen_was_present": true  // bool
```

- `merge_known` escribe ambas siempre (número/`null` y bool), conservando el
  orden previo si las claves ya existían y añadiéndolas al final si no.
- `KNOWN_ROOT_KEYS` pasa de 8 a 10 entradas, de modo que
  `has_unknown_fields` ya no las trata como desconocidas al recuperar un
  corrupto (no aparecen en `preserved_unknown_fields`).
- Claves desconocidas de la raíz, de `hotkeys` y de `history_retention` se
  siguen conservando en `save`/`save_recovering_corrupt`, y el BOM UTF-8 se
  sigue consumiendo al leer y omitiendo al reescribir.

### Deserialización estricta (`extract_known`)

| Valor en disco                                  | Resultado |
|-------------------------------------------------|-----------|
| `printscreen_previous` ausente o `null`          | `None` |
| `printscreen_previous` entero `0..=4294967295`   | `Some(n)` |
| `printscreen_previous` negativo, decimal, exponente, string, bool, array, objeto u overflow | `Corrupt` |
| `printscreen_was_present` ausente                | `false` |
| `printscreen_was_present` bool                   | tal cual |
| `printscreen_was_present` número, string, `null`, array u objeto | `Corrupt` |

`load`, `load_strict`, `deserialize`, `save` y `save_recovering_corrupt`
comparten ese camino: un tipo inválido no sobrescribe el original.

## 4. Pruebas añadidas (en `src/preferences.rs`, `mod tests`)

1. `printscreen_previous_defaults_to_none_and_was_present_false` — defectos,
   forma serializada (`null` / `false`), roundtrip y equivalencia
   ausencia ↔ `null`.
2. `printscreen_previous_roundtrips_some_one_some_zero_and_none` — `save` +
   `load` + `serialize`/`deserialize` para `Some(1)/true`, `Some(0)/true` y
   `None/false`, comprobando el JSON raíz en cada caso.
3. `printscreen_previous_accepts_u32_bounds_and_preserves_unknown_keys_over_bom`
   — límites `0` y `u32::MAX` aceptados; archivo con BOM que ya tenía
   `printscreen_previous: 1` carga bien, dos guardados consecutivos conservan
   `future.keep` y el BOM desaparece del archivo reescrito.
4. `printscreen_fields_with_invalid_types_are_corrupt_on_deserialize` — 11
   variantes inválidas → `PreferencesError::Corrupt`; un archivo `{"version":1}`
   sin los campos sigue siendo válido; `CURRENT_VERSION == 1`.
5. Ampliaciones en pruebas existentes para que los literales completos de
   `Preferences` sigan compilando y cubran las claves nuevas:
   `serialize_shape_versioned_and_roundtrip` (`Some(1)/true`) y
   `new_fields_roundtrip_and_serialize_with_stable_keys` (`Some(0)/true`).
6. Nuevas entradas en `corrupt_documents()` (usadas por
   `corrupt_files_load_report_and_leave_original_untouched` y
   `save_refuses_to_overwrite_any_corrupt_original_byte_for_byte`): 8 documentos
   con tipos inválidos en ambos campos; verifican que `load` informa `Corrupt` y
   que `save` no toca ni un byte.

No hay pruebas que lean o escriban el registro real; todo usa directorios
temporales en `%TEMP%\opencode`.

## 5. Verificación

### 5.1 `cargo test --locked preferences::` — bloqueado por otros archivos

El árbol **no compila** por `src/ui.rs` (no es mío y no lo he tocado). Errores
actuales, con formato corto:

```
src\ui.rs:389:9: error[E0063]: missing fields `printscreen_can_revert`,
  `printscreen_needs_fix`, `printscreen_notice` and 1 other field in initializer
  of `settings::RuntimeStatus`
src\ui.rs:1434:22: error[E0425]: cannot find function `save_dialog_is_file` in this scope
src\ui.rs:1531:11: error[E0004]: non-exhaustive patterns:
  `SettingsAction::UseCapturadorForPrintScreen`, `RevertPrintScreen`,
  `AlternateCaptureShortcut` not covered
```

`ui.rs` es archivo de integración del hub; los dos primeros parecen contratos
recién añadidos en `settings.rs` (`RuntimeStatus`, `SettingsAction`) que `ui.rs`
todavía no consume. **Ningún error apunta a `preferences.rs`.**

### 5.2 Aislamiento (lo que sí he ejecutado)

Como el binario de pruebas no se puede construir, compilé el módulo solo, con un
`naming` mínimo, en `%TEMP%\opencode\ps-prefs-harness` (fuera del repo):

```rust
mod naming { pub const DEFAULT_TEMPLATE: &str = "Captura-{fecha}-{id}-{ancho}x{alto}"; }
#[path = r"C:\Users\Usuario\Desktop\capturador\src\preferences.rs"]
mod preferences;
```

`rustc --edition 2024 --test harness.rs` → compila sin errores.
`./harness.exe preferences::` → **40 pruebas, 39 ok, 1 fallo**:

```
test preferences::tests::find_conflicts_reports_internal_duplicates_without_rejecting_save ... FAILED
```

Todas las pruebas nuevas y las de serialización/corrupción/BOM pasan. El módulo
también compila sin warnings propios con `#![deny(unsafe_code)]` del crate
(no usa `unsafe`).

### 5.3 Fallo preexistente, ajeno a este cambio

`find_conflicts_reports_internal_duplicates_without_rejecting_save`
(`src/preferences.rs:2903`) espera un conflicto entre
`save_batch = "ctrl+shift+impr pant"` y `session_toggle` por defecto
`"Ctrl+Mayús+Impr Pant"`. `normalize_hotkey` solo recorta y pasa a minúsculas; no
traduce `Mayús ↔ shift`, así que la normalización es
`"ctrl+mayús+impr pant"` vs `"ctrl+shift+impr pant"` y **no hay conflicto**.
Comprobado aparte replicando la función: `equal -> false`.

No he tocado esa prueba porque el arreglo correcto es una decisión de producto
(¿el defecto es `Mayús` o `Shift`?) y queda fuera del encargo. Parche mínimo si
se quiere verde sin cambiar comportamiento:

```rust
hotkeys.save_batch = " ctrl + mayús + impr pant ".into(); // y comparar con "ctrl+mayús+impr pant"
```

Alternativa: unificar la normalización de alias `Mayús`/`Shift`, que **sí** sería
cambio de comportamiento y merece su propio encargo.

## 6. Pendientes / decisiones para el coordinador

1. **`src/ui.rs` rojo** (3 errores E0063/E0425/E0004): asignar a quien lleve
   `ui.rs`; hasta entonces `cargo test --locked preferences::` no se puede
   ejecutar en el árbol completo.
2. **Prueba `find_conflicts…` preexistente en rojo**: decidir entre corregir el
   literal de la prueba (`Mayús`) o implementar alias `Mayús`/`Shift`.
3. **Integración**: `printscreen.rs` no está declarado en `main.rs`; quien
   integre debe leer el valor previo **antes** de cambiar
   `PrintScreenKeyForSnippingEnabled`, guardarlo aquí con `save`, y revertir con
   `printscreen_previous` si `printscreen_was_present`, o borrando el valor si
   no lo estaba. Este motor no hace nada de eso ni promete atomicidad frente a
   otros procesos (lost update documentado).