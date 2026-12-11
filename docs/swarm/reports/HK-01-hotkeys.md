# HK-01 — Módulo `hotkeys` (atajo global de guardado)

- **Worker:** HK-01
- **Archivo creado:** `src/hotkeys.rs` (nuevo, 1211 líneas, 22 pruebas)
- **Archivos NO tocados:** `main.rs`, `ui.rs`, `view.rs`, `preferences.rs`, `Cargo.toml`, cualquier otro `.rs`.
- **Informe:** este archivo.
- **Estado:** completo y verificado de forma aislada; la integración (registro del módulo y handler) queda para el hub.

## Resumen (10 líneas)

1. Se creó `src/hotkeys.rs` puro (solo `std`, sin IO, sin hilos, sin dependencias nuevas).
2. Define el atajo canónico por defecto `ctrl+shift+s` a partir del valor ya guardado `Ctrl+Mayús+S`.
3. Valida: una sola tecla, Ctrl o Alt obligatorio, sin modificadores duplicados ni partes vacías.
4. Traduce tokens ES/EN con el criterio de `ui.rs` y sinónimos (`control`, `supr`, `intro`, flechas, etc.).
5. Expone `registration_spec()` / `registration_spec_for()`; no registra nada (lo hace `ui.rs` con Rune).
6. `on_trigger(count)` decide: 0 → aviso, 1 → «Guardar como», ≥2 → carpeta y guardar todas.
7. `plan_batch`/`unique_png_path` calculan nombres libres con existencia inyectable, sin sobrescribir.
8. `SaveOutcome` registra cancelación, fallos por archivo y renombrados, con resumen en español.
9. `Ctrl+S` queda explícitamente excluido del registro global (`ReservedForLocalEditing`).
10. Verificado con `rustc --test` sobre copia: 22/22 pruebas OK; registro real y diálogos quedan pendientes de la integración del hub.

## 1. Alcance y límites

El módulo es **puro** (solo `std`): no usa `rune`, `windows`, hilos ni IO. Implementa:

1. Especificación canónica del atajo (`ctrl+shift+s`) y su validación.
2. Traducción de tokens ES/EN con el mismo criterio que `ui::translate_hotkey_part`, ampliado.
3. Acción a ejecutar según el número de capturas (`on_trigger`).
4. Cálculo de nombres libres sin sobrescribir con existencia inyectable (`Fn(&Path) -> bool`).
5. Resultado de guardado (`SaveOutcome`) con cancelación, fallos por archivo y renombrados.

Lo que **no** hace (documentado en la cabecera del módulo):

- No registra el atajo en Windows: lo hace `ui.rs` con `rune::Shortcut` y `AppHandle::register_shortcut`.
- No escribe preferencias: solo consume el valor de `preferences::hotkeys.save_batch`.
- No abre diálogos de archivo/carpeta ni toca disco.
- No intercepta `Ctrl+S`: ese atajo es local de la ventana y permanece en `ui.rs`. `registration_spec_for("Ctrl+S")` devuelve `ReservedForLocalEditing` para que no se registre por error.

## 2. API pública

### Constantes

| Constante | Valor | Uso |
|---|---|---|
| `DEFAULT_SHORTCUT` | `ctrl+shift+s` | forma canónica para Rune |
| `DEFAULT_STORED_SHORTCUT` | `Ctrl+Mayús+S` | valor por defecto ya guardado por `preferences.rs` |
| `DEFAULT_DISPLAY` | `Ctrl+Mayús+S` | texto para la interfaz |
| `LOCAL_SAVE_SHORTCUT` | `ctrl+s` | atajo local excluido del registro global |
| `SAVE_HOTKEY_FIELD` | `save_batch` | campo de `Hotkeys` |
| `REGISTRATION_LABEL` | `Guardar capturas` | etiqueta del panel |
| `NO_CAPTURES_NOTICE` | `No hay capturas para guardar.` | aviso con 0 capturas |
| `MAX_NAME_ATTEMPTS` | `10_000` | tope de sufijos `(n)` |

### Atajo

```rust
pub enum Modifier { Control, Alt, Shift, Super }
impl Modifier {
    pub fn as_str(self) -> &'static str;   // "ctrl" | "alt" | "shift" | "super"
    pub fn display(self) -> &'static str;  // "Ctrl" | "Alt" | "Mayús" | "Windows"
}

pub struct ParsedShortcut {
    pub control: bool, pub alt: bool, pub shift: bool,
    pub super_key: bool, pub key: String,
}
impl ParsedShortcut {
    pub fn modifiers(&self) -> Vec<Modifier>;
    pub fn has_required_modifier(&self) -> bool; // Ctrl || Alt
    pub fn canonical(&self) -> String;           // para rune::Shortcut
    pub fn display(&self) -> String;             // para la UI
}

pub enum ShortcutSpecError {
    Empty, EmptyPart, DuplicateModifier(Modifier), MissingModifier,
    MissingKey, MultipleKeys { first: String, second: String },
    UnknownKey(String), ReservedForLocalEditing,
}

pub fn translate_part(part: &str) -> String;
pub fn translate_chord(chord: &str) -> String;
pub fn parse(chord: &str) -> Result<ParsedShortcut, ShortcutSpecError>;
pub fn is_valid(chord: &str) -> bool;
pub fn canonical_chord(chord: &str) -> Result<String, ShortcutSpecError>;
pub fn is_local_save(chord: &str) -> bool; // true solo para Ctrl+S
```

### Registro (especificación; no ejecuta el registro)

```rust
pub struct RegistrationSpec {
    pub chord: String,   // canónico, listo para Shortcut::from_str
    pub display: String, // legible
    pub label: &'static str,
    pub field: &'static str,
}
pub fn registration_spec() -> RegistrationSpec; // default, infalible
pub fn registration_spec_for(stored: &str) -> Result<RegistrationSpec, ShortcutSpecError>;
```

### Acción

```rust
pub enum SaveShortcutAction { SaveAsSingle, SaveAllToFolder, Nothing }
impl SaveShortcutAction {
    pub fn for_count(count: usize) -> Self;
    pub fn needs_dialog(self) -> bool;
    pub fn notice(self) -> Option<&'static str>;
}
pub fn on_trigger(count: usize) -> SaveShortcutAction;
```

### Nombres y resultado

```rust
pub enum SaveError { InvalidName { name: String, reason: &'static str }, NoFreeName { path: PathBuf, attempts: u32 } }

pub fn validate_file_name(name: &str) -> Result<(), SaveError>;
pub fn expected_png_name(name: &str) -> Option<String>;
pub fn unique_png_path<F: Fn(&Path) -> bool>(
    directory: &Path, file_name: &str, exists: F,
) -> Result<PathBuf, SaveError>;
pub fn is_renamed(source: &Path, destination: &Path) -> bool;

pub struct FileFailure { pub source: PathBuf, pub message: String }
pub struct PlannedSave { pub source: PathBuf, pub destination: PathBuf, pub renamed: bool }
pub struct SavePlan { pub items: Vec<PlannedSave>, pub failures: Vec<FileFailure> }
impl SavePlan { pub fn attempted(&self) -> usize; }

pub fn plan_batch<F: Fn(&Path) -> bool>(
    directory: &Path, sources: &[PathBuf], exists: F,
) -> SavePlan;

pub struct SavedFile { pub source: PathBuf, pub destination: PathBuf, pub renamed: bool }
pub struct SaveOutcome { pub saved: Vec<SavedFile>, pub failures: Vec<FileFailure>, pub cancelled: bool }
impl SaveOutcome {
    pub fn new() -> Self;
    pub fn cancelled() -> Self;
    pub fn record_saved(&mut self, source: impl Into<PathBuf>, destination: impl Into<PathBuf>);
    pub fn record_failure(&mut self, source: impl Into<PathBuf>, message: impl Into<String>);
    pub fn attempted(&self) -> usize;
    pub fn is_complete(&self) -> bool;
    pub fn renamed(&self) -> usize;
    pub fn summary(&self) -> String; // texto ES para la interfaz
}
```

## 3. Reglas implementadas

### Validación del atajo (`parse`)

- Exactamente **una** tecla final; `ctrl+s+a` → `MultipleKeys`.
- Debe haber **Ctrl o Alt**; `shift+s`, `super+s` y `s` → `MissingModifier`.
- Solo modificadores sin tecla (`ctrl+shift`) → `MissingKey`.
- Modificadores duplicados contando sinónimos ES/EN (`ctrl+ctrl+s`, `control+ctrl+s`, `shift+mayús+s`) → `DuplicateModifier`.
- Cadena vacía → `Empty`; separador sin contenido (`ctrl++s`, `ctrl+`) → `EmptyPart`.
- Tecla desconocida → `UnknownKey`. Se aceptan letras/dígitos ASCII, símbolos `, . / ; ' [ ] \ - =`, `F1`–`F24` y teclas nombradas (`printscreen`, `escape`, `enter`, `tab`, `space`, `backspace`, `delete`, `insert`, `home`, `end`, `pageup`, `pagedown`, flechas, `capslock`, `numlock`, `scrolllock`, `pause`, `menu`).
- Normaliza orden y mayúsculas: `Shift+Ctrl+S` → `ctrl+shift+s`; `ALT+CTRL+F11` → `ctrl+alt+f11`.
- La forma persistida no cambia; solo se transforma en memoria.

### Traducción ES/EN

`translate_part` reutiliza el criterio de `ui.rs` (`impr pant`/`imprimir pantalla` → `printscreen`, `mayús`/`mayus` → `shift`, `win`/`windows`/`tecla windows` → `super`) y añade sinónimos: `ctrl`/`control`/`ctl` → `ctrl`, `supr`/`del`/`suprimir` → `delete`, `intro` → `enter`, `repág`/`pgup` → `pageup`, `avpág`/`pgdn` → `pagedown`, flechas ES, etc. Los tokens desconocidos se devuelven en minúsculas sin inventar significado; `parse` los rechaza.

### Acción (`on_trigger`)

| Capturas | Acción | Efecto esperado |
|---|---|---|
| 0 | `Nothing` | mostrar `NO_CAPTURES_NOTICE`, sin diálogo |
| 1 | `SaveAsSingle` | «Guardar como» para esa captura |
| ≥2 | `SaveAllToFolder` | elegir carpeta y guardar todas |

### Nombres sin sobrescribir (`unique_png_path` / `plan_batch`)

- Añade `.png` solo si falta; no reemplaza una extensión ajena (`foto.jpg` → `foto.jpg.png`), igual que `batch::save_one`.
- Si el nombre está ocupado usa `nombre (2).png`, `nombre (3).png`, … (el primer intento es el nombre original) conservando puntos intermedios (`foto.jpg (2).png`).
- `plan_batch` **reserva** los destinos ya calculados, así que dos capturas con el mismo nombre en el mismo lote no colisionan entre sí aunque el disco esté vacío.
- Rechaza nombres inválidos de Windows: vacío, `.`/`..`, rutas (`/`, `\`), caracteres de control, `<>:"|?*`, final en espacio/punto, nombres reservados (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`, `CONIN$`, `CONOUT$`, `CLOCK$`), `.png` sin nombre y >255 unidades UTF-16.
- `NoFreeName` tras `MAX_NAME_ATTEMPTS`; no hay sobrescritura en ningún caso.
- La existencia es un `Fn(&Path) -> bool` inyectable: las pruebas simulan el disco con un `HashSet`.

### `SaveOutcome`

- `cancelled()` representa usuario que cierra el diálogo.
- `record_saved` marca `renamed` comparando el nombre esperado con el real (sin distinguir mayúsculas).
- `record_failure` conserva el lote y permite continuar.
- `is_complete()` exige no cancelado y cero fallos.
- `summary()` produce texto en español: cancelado, completo (con renombrados) o parcial con el primer error.

## 4. Contrato para `ui.rs` (integración del hub)

`main.rs` debe registrar el módulo; el hub es el escritor de `main.rs` y `ui.rs`. Sugerencia: `#[cfg(windows)] mod hotkeys;` (el módulo también compila en tests sin Windows porque solo usa `std`).

Registro del atajo (una sola vez para `save_batch`; no añadir una segunda entrada con el mismo chord o Windows devolverá conflicto):

```rust
let spec = hotkeys::registration_spec_for(&self.preferences.hotkeys.save_batch)
    .unwrap_or_else(|error| {
        self.keyboard_notice = error.to_string();
        hotkeys::registration_spec()
    });
let shortcut: rune::Shortcut = spec.chord.parse()?; // spec.chord ya es canónico
handle.register_shortcut(shortcut, save_shortcut_handler())?;
// spec.display para la etiqueta del panel; spec.field == "save_batch"
```

Handler:

```rust
fn save_shortcut_handler() -> impl Fn(&mut State, &mut Tx) + Send + Sync + 'static {
    |state, tx| match hotkeys::on_trigger(state.batch.count()) {
        hotkeys::SaveShortcutAction::Nothing => {
            state.message = hotkeys::NO_CAPTURES_NOTICE.into();
        }
        hotkeys::SaveShortcutAction::SaveAsSingle => {
            // Diálogo «Guardar como» del sistema; si se cancela:
            //   let outcome = hotkeys::SaveOutcome::cancelled();
            // Destino calculado con hotkeys::unique_png_path(dir, nombre, |p| p.exists()).
        }
        hotkeys::SaveShortcutAction::SaveAllToFolder => {
            // Diálogo de carpeta; si se cancela, SaveOutcome::cancelled().
            // Antes de copiar: hotkeys::plan_batch(&dir, &sources, |p| p.exists()).
            // Copiar cada item; registrar con outcome.record_saved/record_failure.
            // El motor de copia real es save_flow::run (SaveFs inyectable); su
            // reporte se vuelca al SaveOutcome. save_flow ya usa el sufijo (2).
            // Legado alternativo: batch::save_many_report (sufijo (1)): no mezclar.
        }
    }
}
```

Notas de integración:

- `ui.rs` ya tiene un `ShortcutAction::Save` que llama a `s.save(tx)` para `save_batch`. Para obtener el comportamiento nuevo, ese handler debe pasar a usar `hotkeys::on_trigger`; el hub decide si sustituye el flujo o lo envuelve. **No** registrar `save_batch` dos veces.
- `ui.rs` puede sustituir su `translate_hotkey_part`/`parse_hotkey` privados por `hotkeys::translate_part` / `hotkeys::canonical_chord` (la traducción es superconjunto compatible: mismo resultado para los tokens existentes y `ctrl` canónico que Rune ya acepta).
- Fallback si `registration_spec_for` falla (config inválida o `Ctrl+S`): usar `registration_spec()` y avisar; nunca registrar `Ctrl+S` globalmente.
- `Ctrl+S` sigue siendo local de la ventana; no entra en `hotkey_specs` ni en la lista global. `is_local_save` está disponible para aserciones/telemetría interna.
- El módulo no abre diálogos: el hub conecta `SaveAsSingle` con el diálogo de archivo y `SaveAllToFolder` con el de carpeta; cancelar debe producir `SaveOutcome::cancelled()` y no tocar disco.

## 5. Pruebas

22 pruebas unitarias en `src/hotkeys.rs` (`#[cfg(test)] mod tests`), sin IO real, sin red, sin Windows API:

1. `default_spec_matches_stored_preferences_default`
2. `spanish_and_english_tokens_translate`
3. `modifier_order_and_case_are_normalized`
4. `key_only_is_rejected`
5. `shift_or_super_alone_is_not_enough`
6. `duplicate_modifiers_are_rejected`
7. `modifiers_without_key_are_rejected`
8. `empty_and_dangling_parts_are_rejected`
9. `unknown_keys_are_rejected`
10. `multiple_keys_are_rejected`
11. `ctrl_or_alt_combinations_are_accepted`
12. `local_ctrl_s_is_reserved_for_the_window`
13. `trigger_count_maps_to_action`
14. `unique_path_keeps_name_when_free`
15. `unique_path_suffixes_until_free`
16. `unique_path_keeps_intermediate_dots_and_adds_png`
17. `invalid_file_names_are_rejected`
18. `occupied_everywhere_reports_attempt_limit`
19. `plan_batch_reserves_names_without_disk`
20. `plan_batch_reports_bad_sources_without_aborting`
21. `large_batch_produces_unique_names` (1 000 capturas con el mismo nombre → 1 000 destinos únicos)
22. `save_outcome_tracks_failures_renames_and_cancellation`

Cobertura pedida: colisiones, nombres inválidos, lotes grandes, cancelación, errores por archivo, conflictos resueltos sin sobrescribir, `Ctrl+S` excluido.

## 6. Verificación ejecutada (comando real)

Como el módulo aún no está registrado en `main.rs`, no se puede usar `cargo test --lib hotkeys` todavía. Validación sobre copia en el directorio temporal aprobado:

```powershell
$tmp = "C:\Users\Usuario\AppData\Local\Temp\opencode"
Copy-Item -Force "C:\Users\Usuario\Desktop\capturador\src\hotkeys.rs" "$tmp\hotkeys_standalone.rs"
& "C:\Users\Usuario\.cargo\bin\rustc.exe" --edition 2024 --test -o "$tmp\hotkeys_tests.exe" "$tmp\hotkeys_standalone.rs"
& "$tmp\hotkeys_tests.exe"
```

Resultado:

```
test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.36s
```

También se aplicó `rustfmt --edition 2024` al archivo y se repitió la compilación/prueba con el mismo resultado (22/22).

## 7. Decisiones e incertidumbres

- **Hecho:** la forma canónica usa `ctrl` (no `control`) porque `ui.rs` ya registra atajos traducidos con `ctrl` y Rune los acepta.
- **Hecho:** el primer sufijo es `(2)`, alineado con el encargo y con `src/save_flow.rs` (`with_suffix`), que es el flujo real de escritura. `batch::save_one` (heredado) empieza en `(1)`; no se usa para este flujo. Si el hub reutiliza `save_one`, habrá que unificar la convención o el preview de nombres no coincidirá.
- **Hecho:** `plan_batch` reserva nombres en memoria con comparación sin distinguir mayúsculas (Windows); para nombres no UTF-8, `source.file_name().to_str()` falla y se reporta como fallo por archivo (el flujo de capturas propias siempre genera UTF-8).
- **No probado:** registro real del atajo con Windows/Rune y los diálogos de guardado (requieren GUI y no se tocaron `ui.rs`/`main.rs`). Queda como verificación manual del hub.
- **Pendiente de decisión del hub:** si el handler existente `ShortcutAction::Save` se sustituye por `on_trigger` o se conserva y se expone el nuevo comportamiento solo cuando el hub migre el flujo de guardado.
- **Limitación conocida:** `canonical_key` solo reconoce teclas ASCII/nombradas; una tecla como `Ñ` se rechaza con `UnknownKey`. Si Rune la soporta y se necesita, basta ampliar `canonical_key`/`translate_part` sin cambiar el resto de la API.

## 8. Coordinación

- Worker HK-01: creó `src/hotkeys.rs` y este informe. No editó `main.rs`, `ui.rs`, `view.rs`, `preferences.rs`, `Cargo.toml` ni `save_flow.rs`.
- **Solape detectado (solo lectura):** en el árbol de trabajo existe `src/save_flow.rs` (untracked, de otro worker) que implementa el guardado real con `SaveFs` inyectable y la misma regla de sufijo `(2)`; también `src/panel_state.rs`. Este módulo no lo toca ni lo importa. Decisión para el hub: `save_flow` debe ser el motor de copia y `hotkeys::plan_batch` sirve para el preview/validación previa; ambos ya coinciden en `(2)`.
- Hub: registrar `mod hotkeys;` en `main.rs` y cablear el handler/registro en `ui.rs` (archivos de escritor único del hub).
- Ningún worker adicional involucrado en esta tarea.