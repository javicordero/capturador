# W2 — Ajustes por secciones: preferencias y modelo/vista

## Alcance y archivos

- Escritos: `src/preferences.rs`, `src/settings.rs` y este informe.
- **No** se tocaron `ui.rs`, `view.rs`, `main.rs`, `Cargo.toml` ni otros
  módulos. Sin dependencias nuevas, sin red y sin abrir GUI.
- Las pruebas usan directorios temporales; no se leyeron ni escribieron las
  preferencias reales del perfil.

## `preferences.rs`

### Campos nuevos y defaults

| Campo | Tipo | Default |
|---|---|---|
| `autosave_template` | `String` | `crate::naming::DEFAULT_TEMPLATE` (`"Captura-{fecha}-{id}-{ancho}x{alto}"`) |
| `history_retention` | `HistoryRetention` | todos los límites `None`, `keep_latest = 0` |
| `history_retention.max_age_days` | `Option<u32>` | `None` (sin límite) |
| `history_retention.max_entries` | `Option<u32>` | `None` (sin límite) |
| `history_retention.max_total_mb` | `Option<u32>` | `None` (sin límite) |
| `history_retention.keep_latest` | `u32` | `0` (no forzar conservación) |
| `auto_hide_panel` | `bool` | `false` |

`Preferences` ya no deriva `Default`; se implementa a mano para que
`autosave_template` use la constante de `naming` y no una cadena vacía.

`HistoryRetention` es `Copy`, tiene `Default` derivado y el ayudante
`is_disabled()` (todos los límites desactivados). No borra nada por sí mismo:
solo describe la política que una limpieza explícita podría usar.

Los campos opcionales `pin_default_opacity` / `pin_default_zoom` del encargo
eran opcionales y **no** se añadieron para no ampliar el esquema sin una
necesidad de integración concreta.

### JSON en disco

Ejemplo de un archivo nuevo:

```json
{
  "version": 1,
  "language": "es",
  "theme": "dark",
  "start_on_login": false,
  "hotkeys": { "capture": "Impr Pant", "capture_append": "Ctrl+Impr Pant", "session_toggle": "Ctrl+Mayús+Impr Pant" },
  "autosave_template": "Captura-{fecha}-{id}-{ancho}x{alto}",
  "history_retention": {
    "max_age_days": null,
    "max_entries": null,
    "max_total_mb": null,
    "keep_latest": 0
  },
  "auto_hide_panel": false
}
```

### Compatibilidad y migración

- `CURRENT_VERSION` sigue siendo **1**: es una evolución compatible, no un
  cambio de esquema. Un archivo existente sin los campos nuevos carga con los
  defaults y no se considera corrupto.
- Al guardar se añaden los campos conocidos que falten y se **conservan**:
  claves desconocidas de la raíz, de `hotkeys` y del propio objeto
  `history_retention` (valor JSON, orden y nombres Unicode).
- Los topes opcionales aceptan ausencia o `null` como «sin límite»; un número
  entero positivo se lee como `u32`. Tipo incorrecto, signo, fracción,
  exponente o desbordamiento son `PreferencesError::Corrupt` y dejan el
  original intacto. `keep_latest` exige entero; `null` es corrupción.
- El BOM UTF-8 inicial se sigue consumiendo al leer y se omite al reescribir.
  Un archivo antiguo con BOM y sin los campos nuevos carga con defaults y
  conserva sus claves desconocidas.
- La escritura atómica, la recuperación explícita de corruptos y la limpieza
  de temporales no cambian.

### Pruebas nuevas

- `defaults_are_documented_es_dark_impr_pant_and_login_off` (ampliada).
- `serialize_shape_versioned_and_roundtrip` (ampliada con las claves nuevas).
- `new_fields_roundtrip_and_serialize_with_stable_keys`.
- `old_file_without_new_fields_gets_defaults_and_preserves_unknown_on_save`.
- `unknown_fields_inside_history_retention_survive_repeated_saves`.
- `retention_null_limits_are_accepted_and_values_are_not_clamped`.
- Casos corruptos añadidos a `corrupt_documents()`: plantilla no string,
  `history_retention` no objeto, edad con string/negativo/fracción,
  `max_entries` fuera de `u32`, `keep_latest: null` y `auto_hide_panel` no bool.
- La prueba de BOM comprueba también los defaults nuevos.

Resultado aislado: **36 pruebas de `preferences::` pasan**.

## `settings.rs`

### Acciones nuevas

```rust
SetAutoHidePanel(bool),
SetAutosaveTemplate(String),
SetHistoryRetention(HistoryRetention),
```

Son acciones de **preferencias**, no `is_runtime()`: se aplican de forma
optimista a la copia de trabajo, quedan como `pending` y el anfitrión confirma
con `sync` o revierte con `reject`. No escriben archivos ni hablan con el SO.

Reglas añadidas en `dispatch`:

- `SetAutosaveTemplate`: se ignora si el valor es igual al guardado (no se
  emite dos veces); se rechaza con aviso y sin emitir si está vacío o no pasa
  la validación de `naming`. Si es válido, actualiza la copia de trabajo y
  emite una sola acción.
- `SetHistoryRetention`: se ignora si coincide exactamente con la retención
  actual; si cambia, actualiza la copia y emite una sola acción.

La validación/vista previa de plantilla es pura:

```rust
pub fn template_preview(template: &str) -> Result<String, String> {
    crate::naming::filename(template, PREVIEW_CAPTURE)
}
```

`PREVIEW_CAPTURE` es fija (`id: 7`, `unix_seconds: 1_700_000_000`,
`width: 1920`, `height: 1080`), así que la vista previa no depende del reloj ni
escribe nada. Se usa `naming::filename` (ya existente) según la aclaración del
coordinador; aunque `naming::preview` apareció durante el trabajo, no se
depende de su forma final.

### `RuntimeStatus`

Nuevo campo de solo lectura:

```rust
pub hotkey_status: String,
```

Vacío significa «aún no informado»; la vista muestra `hotkey_status` y cae a
`"Pendiente de la app"` solo cuando está vacío. `settings.rs` nunca calcula el
estado ni registra atajos.

### Filas y apartados

- **General**
  - `auto-ocultar`: interruptor `SetAutoHidePanel(true/false)`.
  - `atajos-estado`: estado real de registro informado por la app.
- **Atajos**
  - La fila `registro` usa `status.hotkey_status`; conserva el fallback
    «Pendiente de la app». Los tres atajos editables no cambian.
- **Archivos**
  - `plantilla`: campo de texto real (`rune::text_input`, `TextEdit` en el
    estado). Enter o perder el foco confirman el borrador; también hay un
    botón `aplicar-plantilla`.
  - `vista-previa-plantilla`: nombre ficticio calculado con `template_preview`;
    si no es válida muestra el motivo.
  - Se mantienen carpeta de datos, autoguardado, elegir/desactivar y aviso.
- **Historial**
  - `retencion-dias`: `Nunca / 30 / 90 / 365 días`.
  - `retencion-entradas`: `Sin límite / 100 / 500 / 1000`.
  - `retencion-tamano`: `Sin límite / 500 MB / 2000 MB / 10000 MB`
    (`max_total_mb`).
  - `retencion-conservar`: `No forzar / 5 / 20 / 50` más recientes.
  - Se mantienen `limpieza`, `servicio`, `problemas`, `actualizar`,
    `vista-previa` y `confirmar`. Guardar retención **no borra nada**; la
    limpieza sigue siendo vista previa + confirmación explícita y solo sobre
    copias gestionadas, nunca archivos ajenos o activos.
  - Si un valor guardado no está entre los preajustes, se añade como opción al
    final para no ocultarlo.

Navegación por teclado, DPI (`Metrics`), tema oscuro por defecto y el resto de
la API existente se mantienen.

### Pruebas nuevas

- `auto_hide_panel_is_a_single_preference_action_reverted_on_reject`.
- `template_preview_uses_the_shared_naming_rules_without_writing`.
- `valid_template_is_emitted_once_and_invalid_template_is_rejected`.
- `retention_rows_are_editable_and_dispatch_one_action_per_change`.
- `hotkey_status_is_read_only_and_replaces_the_pending_label`.
- `new_template_and_retention_rows_render_headless_with_stable_keys`
  (Archivos e Historial a escala 1,0/1,25).
- Se conservan las pruebas de render de todas las secciones y escalas.

Resultado aislado: **23 pruebas de `settings::` pasan**.

## Notas de integración para `ui.rs` (no editado)

1. **Campo obligatorio en el literal de estado.** `State::runtime_status()`
   construye `settings::RuntimeStatus { ... }`; hay que añadir
   `hotkey_status`. Mientras no haya un estado real, `String::new()` es válido
   y la vista muestra el fallback. Cuando el registro de atajos termine (o
   falle), rellenarlo, p. ej. `"Registrados: 3 de 3"` o el error de registro.
2. **Persistir las acciones nuevas.** `apply_settings_action` cae hoy en
   `_ => {}`; sin mapearlas, `settings_callback` guardará preferencias sin
   cambios y `sync` revertirá el cambio optimista. Añadir, como mínimo:

   ```rust
   Action::SetAutoHidePanel(on) => prefs.auto_hide_panel = *on,
   Action::SetAutosaveTemplate(template) => prefs.autosave_template = template.clone(),
   Action::SetHistoryRetention(retention) => prefs.history_retention = *retention,
   ```

3. **Uso opcional en runtime.** La plantilla puede pasarse al autoguardado
   (validada con `naming::Template::parse`/`filename`) y la retención a la
   política de una vista previa de limpieza. Ninguna debe provocar borrado
   automático ni tocar archivos ajenos/activos.
4. **No son `is_runtime()`.** Si se prefiere tratarlas en
   `handle_runtime_settings_action`, habría que cambiar también la semántica
   de `dispatch`; el diseño actual las trata como preferencias confirmables y
   reversibles, que es lo que exige la prueba de `reject`.

## Verificación

- `cargo check --locked` (proyecto): **no puede terminar** por errores
  externos a este encargo. En la última ejecución:
  - `src/ui.rs`: falta `hotkey_status` en el literal de `RuntimeStatus`
    (consecuencia directa del campo pedido; requiere la línea indicada
    arriba).
  - `src/editor.rs` / `src/edit_engine.rs`: patrones no exhaustivos,
    `FONT_LINE_HEIGHT`, tipos `u32`/`i32` y un *borrow* de valor parcialmente
    movido, de trabajo en curso de otros workers.
- Para no tocar `ui.rs` ni los demás módulos, se compiló y probó
  `settings.rs + preferences.rs + naming.rs` en un crate temporal fuera del
  repositorio, con la misma revisión de `rune`:
  - `cargo test settings::` → **23 pasan, 0 fallan**.
  - `cargo test preferences::` → **36 pasan, 0 fallan**.
- No se ejecutó la suite completa, ni build, ni GUI. No se escribieron
  preferencias reales.

## Bloqueos y decisiones pendientes

- **Bloqueo de compilación del crate completo:** `ui.rs` debe añadir el campo
  `hotkey_status` y mapear las tres acciones nuevas. No se editó por la
  restricción del encargo.
- Los errores de `editor.rs`/`edit_engine.rs` no son de este módulo y estaban
  presentes/evolucionando durante la verificación; no se tocaron.
- `pin_default_opacity`/`pin_default_zoom` quedaron fuera por ser opcionales.
