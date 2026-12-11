# P-printscreen-settings — Estado y acciones de Impr Pant en Ajustes

Estado: **completado dentro del alcance** (`src/settings.rs` + este informe).
Lógica y pruebas del módulo: **25/25 en verde**, verificadas en una copia aislada
del árbol (el árbol completo no compila por `src/ui.rs`, ajeno a este encargo).

## 1. Alcance

- Archivo de código editado: **solo** `src/settings.rs`.
- No se tocaron `ui.rs`, `preferences.rs`, `printscreen.rs`, `main.rs`,
  `Cargo.toml`, ni el registro de Windows. Sin dependencias nuevas, sin red,
  sin GUI y sin escrituras en disco más allá de este informe.
- El panel sigue sin leer ni escribir el registro: solo modela estado, filas y
  acciones; el hub resuelve los efectos.

## 2. Contrato añadido en `src/settings.rs`

### `RuntimeStatus` (líneas ~410–427)

```rust
pub printscreen_status: String,   // vacío = sin consultar
pub printscreen_needs_fix: bool,  // conviene ofrecer el cambio
pub printscreen_can_revert: bool, // hay un cambio previo que deshacer
pub printscreen_notice: String,   // vacío = sin aviso
```

Defectos por `Default` (vacío/false). Informativos: la vista no los calcula.

### `SettingsAction` (líneas ~349–361)

```rust
UseCapturadorForPrintScreen,
RevertPrintScreen,
UseAlternateCaptureShortcut,
```

Las tres devuelven `true` en `is_runtime()` (líneas ~378–380): el panel las
entrega al callback sin tocar `prefs`, sin `pending` y sin esperar
`sync`/`reject`. Se añadieron al brazo de no-op del `match` de `dispatch`
(líneas ~742–744) para mantenerlo exhaustivo.

### Filas nuevas en `Section::Capturas` (líneas ~1005–1075)

Se añaden **al final**, tras la fila existente `impr-pant` (que se deja
intacta), con claves estables:

| Clave (`row_key`) | Tipo | Acción / valor | `enabled` |
|---|---|---|---|
| `impr-pant-estado` | Info | `printscreen_status` o «Sin consultar» | — |
| `impr-pant-usar` | Button «Usar Capturador para Impr Pant» | `UseCapturadorForPrintScreen` | `needs_fix && !busy` |
| `impr-pant-revertir` | Button «Revertir ajuste de Impr Pant» (danger) | `RevertPrintScreen` | `can_revert && !busy` |
| `impr-pant-alternativa` | Button «Usar Ctrl+Alt+X para capturar» | `UseAlternateCaptureShortcut` | `!busy` |
| `impr-pant-aviso` | Info | `printscreen_notice` (solo si no está vacío) | — |

Claves finales: `ajustes-capturas-impr-pant-{estado,usar,revertir,alternativa,aviso}`.

Decisiones de presentación:

- `label` de cada botón es la frase del encargo; `chip` (texto visible del
  botón, como en el resto de filas) es corto: «Usar», «Revertir», «Ctrl+Alt+X».
  Si el hub prefiere la frase completa en el botón, basta cambiar `chip`.
- Descripciones: la de «usar» dice que escribe el ajuste del usuario actual y
  que puede requerir cerrar sesión y revertirse; la de «alternativa» la plantea
  como fallback sin prometer que el panel lo aplique solo.

### Cambio de renderizado necesario para las claves (línea 2170)

Antes, `row_element` asignaba `.key(...)` **solo** a filas activables; las filas
`Info` no tenían clave de elemento (el `card` ya calculaba `keys` para todas,
pero no se usaban). Para que la prueba headless pueda localizar
`impr-pant-estado`/`impr-pant-aviso`, la clave se asigna ahora a **todas** las
filas; `role`, `label`, `focusable`, hover y teclado siguen solo en las
activables. Efecto observable: las filas informativas pasan a ser
identificables por clave (tests y árbol de accesibilidad); no cambian foco ni
pintado. La suite completa en la copia aislada (incluidos los tests de `ui.rs`)
pasa con este cambio.

## 3. Pruebas añadidas (`mod tests`)

1. `printscreen_rows_track_runtime_status_without_touching_preferences`
   - Las cuatro claves existen en `Capturas`; sin estado, «Sin consultar»,
     «usar»/«revertir» deshabilitados y «alternativa» habilitada; sin aviso.
   - Con `needs_fix`/`can_revert`/`notice`: botones activos, estado y aviso
     reflejados.
   - Independencia de condiciones: `can_revert` sin `needs_fix` deja «revertir»
     activo y «usar» deshabilitado.
   - `busy = true`: las tres acciones deshabilitadas.
   - Las tres acciones son `is_runtime()`, no tocan preferencias, no dejan
     `pending` y se emiten **una vez** cada una, en orden.
2. `printscreen_rows_render_headless_with_stable_keys`
   - Render headless a escala 1,25 con estado completo: encuentran las cinco
     claves, incluida `impr-pant-aviso`.

No se modificaron pruebas ajenas.

## 4. Verificación

### 4.1 En el árbol completo: bloqueado por `src/ui.rs` (no es mío)

`cargo test --locked settings::` → **falla al compilar**, con estos errores y
ninguno en `settings.rs`:

```
src\ui.rs:389:9:  error[E0063]: missing fields `printscreen_can_revert`,
  `printscreen_needs_fix`, `printscreen_notice` and 1 other field in initializer
  of `settings::RuntimeStatus`
src\ui.rs:1434:22: error[E0425]: cannot find function `save_dialog_is_file` in this scope
src\ui.rs:1531:11: error[E0004]: non-exhaustive patterns:
  UseCapturadorForPrintScreen, RevertPrintScreen, UseAlternateCaptureShortcut not covered
```

- E0063 y E0004 son **consecuencia del contrato de este encargo**: `ui.rs`
  debe añadir los cuatro campos al literal de `runtime_status()` y las tres
  variantes al `match` de `apply_settings_action`. Los resuelve el hub.
- E0425 es **preexistente y ajeno**: `save_dialog_is_file` está definida como
  función asociada (`ui.rs:1421`) y se llama sin `Self::` en `ui.rs:1434`.
  Coincide con lo reportado en `P-printscreen-prefs.md` §5.1.

### 4.2 Aislamiento (lo que sí se ejecutó)

Copia del árbol en `%TEMP%\capturador-verify` (fuera del repo), con **solo**
estos parches en la copia de `ui.rs` para poder construir el binario de pruebas:

1. `let single = Self::save_dialog_is_file(paths.len());`
2. Cuatro campos `printscreen_*` con defecto en el literal de `runtime_status()`.
3. Las tres variantes nuevas en el brazo no-op de `apply_settings_action`.

Comandos y resultados (target compartido con el repo para reutilizar
dependencias; se forzó el *rebuild* tocando `src/main.rs`, porque con el mismo
target dir Cargo reutilizó un artefacto previo y dio un falso «verde» la primera
vez):

```
cargo test --locked --offline settings::      -> 25 pasadas, 0 fallidas
cargo test --locked --offline                -> 413 pasadas, 1 fallida, 2 ignoradas
```

La única fallida es
`preferences::tests::find_conflicts_reports_internal_duplicates_without_rejecting_save`
(`preferences.rs:2903`): el mismo fallo preexistente documentado en
`P-printscreen-prefs.md` §5.3 (`Mayús`/`Shift` no se normalizan). No toca
`settings.rs` ni este contrato.

`settings.rs` solo conserva el warning preexistente `clear_notice` nunca usado;
no se introdujeron warnings nuevos.

## 5. Pendientes / decisiones para el hub

1. **`ui.rs` (integración, no delegable a este worker)**:
   - `runtime_status()`: rellenar
     `printscreen_status/needs_fix/can_revert/notice` desde `printscreen.rs` y
     el valor previo ya persistido en `Preferences`.
   - `apply_settings_action`: añadir las tres variantes al brazo `=> {}` (nunca
     escriben preferencias directamente).
   - `handle_runtime_settings_action`: implementar las tres acciones con el
     módulo de registro (escribir/verificar/revertir y avisar de cierre de
     sesión). `UseAlternateCaptureShortcut` implica decidir si se re-registra
     el atajo de captura como `Ctrl+Alt+X` y con qué confirmación.
2. **Fila antigua `impr-pant`** (Info, «Instalador»): se dejó intacta por
   alcance. Su texto quedó desactualizado respecto a los botones nuevos;
   conviene revisarlo o retirarlo en una tarea de `ui.rs`/contenido.
3. **Etiquetas**: `chip` corto vs. frase completa. Si se quiere la frase
   completa en el botón, es un cambio de una línea por fila.
4. **Semántica**: `needs_fix` y `can_revert` son señales del anfitrión; el panel
   no las deduce. Recomendado: `needs_fix` solo cuando la lectura confirme que
   Impr Pant abre Recortes, y `can_revert` solo si hay valor previo utilizable
   (`printscreen_previous` / `printscreen_was_present`).
5. **Claves en filas `Info`**: si el hub prefiere no keyear filas informativas,
   se puede revertir el cambio de `row_element` y limitar la prueba headless a
   los tres botones; en ese caso `impr-pant-estado`/`impr-pant-aviso` seguirían
   cubiertos por la prueba de modelo.

## 6. Hechos, incertidumbres y pruebas no realizadas

- **Hechos comprobados**: contrato, filas, claves, condiciones de `enabled`,
  `is_runtime`, emisión única e independencia de preferencias (25 pruebas);
  render headless de las cinco claves; la suite ajena en la copia no se rompe
  con el keyado de filas `Info`.
- **Incertidumbres**: nombres/`chip` definitivos de los botones (decisión de
  producto) y la redacción de la fila antigua `impr-pant`.
- **No probado** (fuera de alcance y del entorno): registro de Windows real,
  lectura/escritura de `HKCU`, cierre de sesión, pulsación física de Impr Pant,
  diálogos nativos, GUI real y red. Ninguna prueba escribe en el registro ni en
  preferencias del usuario.