# SET-02 — Textos de Ajustes (ES/EN) con el detalle técnico aparte

## Resumen (10 líneas)

1. Se inventariaron **46 filas** de `src/settings.rs` (7 apartados) más títulos, opciones, estados y avisos: **86 textos** en total.
2. Nuevo `src/settings_texts.rs`: catálogo constante `TEXTS` con `key`, `label_es/en`, `hint_es/en` y `detail_es/en`; sin estado global, sin asignación y sin dependencias.
3. Etiquetas ≤ 28 caracteres y pistas ≤ 64 en **una línea**; los estados y errores visibles son líneas cortas y accionables.
4. Lo técnico (registro, `preferences.json`, formatos internos, valores DWORD) pasó a `detail_*` y a `docs/ajustes.md`; ninguna etiqueta o pista lo menciona.
5. API: `get`, `all`, `label` (fallback a la clave, nunca pánico), `label_or_key`, `hint`, `detail`, `has_key`, `keys`; `Lang` local para no depender de `i18n`.
6. `docs/ajustes.md`: guía de cada opción con qué hace, dónde se guarda, cómo revertir y sin administrador.
7. Verificado con `rustc --edition 2024 --test` sobre una copia en temp: **8/8 pruebas OK**; como lib con `-D warnings`, limpio.
8. No se tocó `settings.rs`, `i18n.rs`, `ui.rs`, `view.rs`, `main.rs`, `Cargo.toml` ni `docs/plan.md`.
9. Pendiente del hub: registrar `mod settings_texts;` en `main.rs` y ejecutar `cargo test --locked settings_texts` (`cargo check` aún no ve el módulo).
10. Contrato para SET-01/ui.rs al final: mapeo fila → clave, uso de `hint`/tooltip y retirada de los pies técnicos.

## Archivos entregados

- `src/settings_texts.rs` (nuevo, 1310 líneas, sin imports `crate::`).
- `docs/ajustes.md` (nuevo, guía de usuario).
- Este informe.

## Inventario antes → después

| Apartado | Fila (`id`) | Antes (etiqueta — descripción técnica en la UI) | Después (clave → etiqueta ES · pista ES) |
|---|---|---|---|
| General | `idioma` | Idioma — “El panel y el indicador usan español o English; el detalle de cada sección se traduce por partes…” | `settings.general.language` → **Idioma** · Cambia el idioma del panel. |
| General | `inicio-sesion` | Iniciar con Windows — “Escribe solo HKCU\...\Run\Capturador… no pide administrador…” | `settings.general.startup` → **Iniciar con Windows** · Abre Capturador al entrar en Windows. |
| General | `inicio-estado` | Estado del inicio | `settings.general.startup_state` → **Estado del inicio** · — |
| General | `auto-ocultar` | Ocultar el panel automáticamente — “Oculta el panel al perder el foco; no lo hace mientras…” | `settings.general.autohide` → **Ocultar al perder foco** · Cierra el panel al cambiar de ventana. |
| General | `atajos-estado` | Registro de atajos — “Estado que informa la app; este panel no habla con Windows.” | `settings.general.hotkeys_state` → **Estado de los atajos** · Lo informa la app, no este panel. |
| General | `restablecer` | Restablecer valores (confirma) — “Vuelve a tema oscuro, español y atajos originales…” | `settings.general.reset + .reset_confirm` → **Restablecer valores** · Vuelve a los valores originales. |
| General | `alcance` | Alcance — “Local, sin telemetría ni red…” | `settings.general.scope` → **Alcance** · — |
| Apariencia | `tema` | Tema — “Oscuro por defecto; claro y sistema son alternativas. Se guarda el código estable.” | `settings.appearance.theme` → **Tema** · Oscuro, claro o el de Windows. |
| Apariencia | `contraste` | Texto y foco — “El texto toma el color del tema; el anillo de foco sigue al sistema.” | `settings.appearance.contrast` → **Texto y foco** · Contraste y anillo de foco automáticos. |
| Apariencia | `predeterminado` | Valor predeterminado — “Se respeta el valor guardado al reiniciar…” | `settings.appearance.default_value` → **Valor por defecto** · Se respeta el tema guardado. |
| Atajos | `capture` | Capturar — “Sustituye el lote actual por la captura nueva.” | `settings.hotkeys.capture` → **Capturar** · Sustituye el lote por la captura nueva. |
| Atajos | `capture_append` | Capturar y añadir — “Añade la captura al lote existente.” | `settings.hotkeys.capture_append` → **Capturar y añadir** · Añade la captura al lote actual. |
| Atajos | `session_toggle` | Iniciar o finalizar sesión — “Empieza una sesión de capturas o la termina.” | `settings.hotkeys.session_toggle` → **Iniciar o finalizar sesión** · Abre o cierra una sesión de capturas. |
| Atajos | `save_batch` | Guardar captura o lote — “Abre el diálogo de guardado desde cualquier aplicación.” | `settings.hotkeys.save_batch` → **Guardar captura o lote** · Guarda desde cualquier aplicación. |
| Atajos | `registro` | Registro con Windows — “El panel guarda texto; registrar, informar del conflicto y revertir es de la app.” | `settings.hotkeys.registration` → **Atajos en Windows** · Pulsa un atajo para cambiarlo. |
| Capturas | `modos` | Modos — “Región · Ventana · Monitor · Principal · Escritorio” | `settings.captures.modes` → **Modos** · — |
| Capturas | `formato` | Formato — “PNG sin pérdida; el original de la captura no se altera.” | `settings.captures.format` → **Formato** · PNG sin pérdida; el original no se altera. |
| Capturas | `exclusion` | Exclusión — “El panel, el indicador y la galería no aparecen…” | `settings.captures.exclusion` → **Exclusión** · La interfaz propia no sale en las capturas. |
| Capturas | `impr-pant` | Impr Pant — “La casilla … se ofrece solo en el instalador…” | `settings.captures.printscreen` → **Impr Pant** · Se configura solo en el instalador. |
| Capturas | `impr-pant-estado` | Estado de Impr Pant — “Estado que informa la app; este panel no consulta ni escribe el registro.” | `settings.captures.printscreen_state` → **Estado de Impr Pant** · — |
| Capturas | `impr-pant-usar` | Usar Capturador para Impr Pant — “Escribe el ajuste del usuario actual… puede requerir cerrar sesión…” | `settings.captures.printscreen_use` → **Usar con Impr Pant** · Impr Pant abrirá Capturador. |
| Capturas | `impr-pant-revertir` | Revertir ajuste de Impr Pant — “Devuelve el valor anterior del ajuste de usuario…” | `settings.captures.printscreen_revert` → **Revertir Impr Pant** · Devuelve el valor anterior. |
| Capturas | `impr-pant-alternativa` | Usar Ctrl+Alt+X para capturar — “Alternativa si no quieres cambiar Impr Pant…” | `settings.captures.printscreen_alt` → **Usar Ctrl+Alt+X** · Captura sin cambiar Impr Pant. |
| Capturas | `impr-pant-aviso` | Último aviso de Impr Pant | `settings.captures.printscreen_notice` → **Último aviso** · — |
| Archivos | `carpeta` | Carpeta de datos — valor “%LOCALAPPDATA%\Capturador” | `settings.files.data_folder` → **Carpeta de datos** · — |
| Archivos | `autoguardado` | Autoguardado — “Se activa solo al elegir destino y nombre…” | `settings.files.autosave` → **Autoguardado** · Apagado hasta elegir carpeta. |
| Archivos | `elegir-destino` | Carpeta de autoguardado — “Abre el selector del sistema; cancelar no cambia nada.” | `settings.files.choose_folder` → **Carpeta de autoguardado** · Abre el selector de carpetas. |
| Archivos | `desactivar-autoguardado` | Desactivar autoguardado — “Deja de copiar capturas nuevas; no borra archivos ya guardados.” | `settings.files.autosave_off` → **Desactivar autoguardado** · No borra lo ya guardado. |
| Archivos | `plantilla` | Plantilla de nombre — “Componentes acotados: sin rutas ascendentes, nombres reservados ni separadores…” | `settings.files.template` → **Plantilla de nombre** · Nombre de archivo de cada captura. |
| Archivos | `aplicar-plantilla` | Aplicar plantilla — “Guarda el texto actual; si no es válido, se conserva el anterior.” | `settings.files.apply_template` → **Aplicar plantilla** · Si no es válida, se conserva la anterior. |
| Archivos | `vista-previa-plantilla` | Vista previa — “Nombre ficticio con una captura de ejemplo; no escribe ningún archivo.” | `settings.files.template_preview` → **Vista previa** · Nombre de ejemplo; no escribe nada. |
| Archivos | `aviso-autoguardado` | Último aviso | `settings.files.last_notice` → **Último aviso** · — |
| Historial | `retencion-dias` | Edad máxima — “Límite para futuras limpiezas; guardar la retención no borra nada.” | `settings.history.max_age` → **Edad máxima** · Solo afecta a futuras limpiezas. |
| Historial | `retencion-entradas` | Máximo de entradas — “Solo copias gestionadas; nunca archivos ajenos ni activos.” | `settings.history.max_entries` → **Máximo de entradas** · Cuenta solo copias gestionadas. |
| Historial | `retencion-tamano` | Tamaño máximo — “Se evalúa en la vista previa de limpieza, no en segundo plano.” | `settings.history.max_size` → **Tamaño máximo** · Se comprueba al limpiar, no siempre. |
| Historial | `retencion-conservar` | Conservar recientes — “Nunca se borran las N más recientes…” | `settings.history.keep_latest` → **Conservar recientes** · Las N más nuevas no se borran. |
| Historial | `limpieza` | Limpieza — “Solo copias gestionadas; nunca archivos ajenos, activos ni enlaces…” | `settings.history.cleanup` → **Limpieza** · Conservadora y solo con confirmación. |
| Historial | `servicio` | Servicio — “Conectado a la app en ejecución; la selección se hace en el panel.” | `settings.history.service` → **Servicio** · — |
| Historial | `problemas` | Último estado | `settings.history.last_status` → **Último estado** · — |
| Historial | `actualizar` | Actualizar historial — “Vuelve a leer las copias gestionadas.” | `settings.history.refresh` → **Actualizar historial** · Vuelve a leer las copias. |
| Historial | `vista-previa` | Vista previa de borrado — “No borra nada: calcula qué copias seleccionadas se liberarían.” | `settings.history.preview` → **Previsualizar borrado** · No borra: calcula qué saldría. |
| Historial | `confirmar` | Confirmar borrado — “Borra solo las candidatas de la vista previa pendiente.” | `settings.history.confirm` → **Confirmar borrado** · Borra solo lo previsualizado. |
| Historial | `hint-seleccion` | Selección — valor “Marca copias en el panel principal…” | `settings.history.selection` → **Selección** · — |
| Privacidad | `red` | Red — “Sin telemetría, cuentas ni envío de imágenes o texto.” | `settings.privacy.network` → **Red** · Sin conexiones salientes. |
| Privacidad | `ocr` | OCR — “Local y opcional; solo idiomas instalados…” | `settings.privacy.ocr` → **OCR** · Local y opcional. |
| Privacidad | `permisos` | Permisos — “El uso normal no requiere administrador.” | `settings.privacy.permissions` → **Permisos** · El uso normal no pide administrador. |

El pie de cada apartado (`Section::footnote()`), que citaba `preferences.json`, «versionado»
o «registro», se sustituye por el `detail` de `settings.section.*` y por `docs/ajustes.md`.

## Claves publicadas (86, ordenadas)

```text
settings.a11y.disabled
settings.a11y.enabled
settings.a11y.section
settings.a11y.section_active
settings.a11y.unavailable
settings.appearance.contrast
settings.appearance.default_value
settings.appearance.theme
settings.captures.exclusion
settings.captures.format
settings.captures.modes
settings.captures.printscreen
settings.captures.printscreen_alt
settings.captures.printscreen_notice
settings.captures.printscreen_revert
settings.captures.printscreen_state
settings.captures.printscreen_use
settings.files.apply_template
settings.files.autosave
settings.files.autosave_off
settings.files.choose_folder
settings.files.data_folder
settings.files.last_notice
settings.files.template
settings.files.template_preview
settings.general.autohide
settings.general.hotkeys_state
settings.general.language
settings.general.reset
settings.general.reset_confirm
settings.general.scope
settings.general.startup
settings.general.startup_state
settings.history.cleanup
settings.history.confirm
settings.history.keep_latest
settings.history.last_status
settings.history.max_age
settings.history.max_entries
settings.history.max_size
settings.history.preview
settings.history.refresh
settings.history.selection
settings.history.service
settings.hotkeys.capture
settings.hotkeys.capture_append
settings.hotkeys.capturing
settings.hotkeys.registration
settings.hotkeys.save_batch
settings.hotkeys.session_toggle
settings.notice.app_rejected
settings.notice.capture_cancelled
settings.notice.capture_prompt
settings.notice.hotkey_empty
settings.notice.key_unusable
settings.notice.reset_armed
settings.notice.reset_cancelled
settings.notice.reset_done
settings.notice.template_invalid
settings.privacy.network
settings.privacy.ocr
settings.privacy.ocr_missing_language
settings.privacy.permissions
settings.retention.never
settings.retention.no_limit
settings.retention.not_forced
settings.section.appearance
settings.section.captures
settings.section.files
settings.section.general
settings.section.history
settings.section.privacy
settings.section.shortcuts
settings.status.hotkey_conflict
settings.status.hotkey_pending
settings.status.hotkey_rejected
settings.status.hotkey_unassigned
settings.status.no_issues
settings.status.not_checked
settings.status.off
settings.status.on
settings.status.printscreen_blocked
settings.status.printscreen_needs_fix
settings.window.local
settings.window.title
settings.window.version
```

Familias: `a11y` 5, `appearance` 3, `captures` 9, `files` 8, `general` 8, `history` 11,
`hotkeys` 6, `notice` 9, `privacy` 4, `retention` 3, `section` 7, `status` 10, `window` 3.

## Ejemplos de label / hint

| Clave | label ES / EN | hint ES / EN |
|---|---|---|
| `settings.general.startup` | Iniciar con Windows / Start with Windows | Abre Capturador al entrar en Windows. / Opens Capturador when you sign in. |
| `settings.captures.printscreen_use` | Usar con Impr Pant / Use with Print Screen | Impr Pant abrirá Capturador. / Print Screen will open Capturador. |
| `settings.files.template` | Plantilla de nombre / Name template | Nombre de archivo de cada captura. / File name for each capture. |
| `settings.history.preview` | Previsualizar borrado / Preview deletion | No borra: calcula qué saldría. / No deletion: shows what would go. |
| `settings.status.hotkey_rejected` | Atajo no aplicado / Shortcut not applied | Se conserva el anterior. / The previous one is kept. |
| `settings.status.printscreen_blocked` | Impr Pant bloqueado / Print Screen blocked | Usa Ctrl+Alt+X para capturar. / Use Ctrl+Alt+X to capture. |
| `settings.privacy.ocr_missing_language` | Falta el idioma de OCR / OCR language missing | Instálalo en Windows y reintenta. / Install it in Windows and retry. |

Detalle que ya **no** aparece en la etiqueta (solo tooltip/guía):

- `settings.general.startup.detail_es`: «Escribe solo la entrada de inicio de tu cuenta
  (HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Capturador), sin administrador,
  y comprueba que quedó legible…».
- `settings.captures.printscreen_use.detail_es`: «Escribe 0 en el valor DWORD
  PrintScreenKeyForSnippingEnabled de HKCU\Control Panel\Keyboard…».

## API exacta

```rust
pub enum Lang { Es, En }            // Lang::ALL; Default = Es
pub struct SettingText {
    pub key: &'static str,
    pub label_es: &'static str,
    pub label_en: &'static str,
    pub hint_es: &'static str,      // "" = sin pista
    pub hint_en: &'static str,
    pub detail_es: &'static str,
    pub detail_en: &'static str,
}
pub const TEXTS: &[SettingText];                              // ordenado por key (búsqueda binaria)
pub fn get(key: &str) -> Option<&'static SettingText>;
pub fn all() -> &'static [SettingText];                       // alias de TEXTS
pub fn label(key: &'static str, lang: Lang) -> &'static str;  // fallback = key
pub fn label_or_key<'a>(key: &'a str, lang: Lang) -> &'a str;  // misma semántica, cualquier vida
pub fn hint(key: &str, lang: Lang) -> Option<&'static str>;
pub fn detail(key: &str, lang: Lang) -> Option<&'static str>;
pub fn has_key(key: &str) -> bool;
pub fn keys() -> impl Iterator<Item = &'static str>;
// Métodos: SettingText::label/hint/detail(lang)
```

Nota de firma: `label` recibe `&'static str` (como `i18n::tr`) porque devolver la propia
clave como `&'static str` sin asignar memoria exige que viva todo el programa. Para claves
construidas en tiempo de ejecución está `label_or_key`.

## Contrato para SET-01 / ui.rs (sin editar esos archivos)

1. **Registro** (hub): `mod settings_texts;` en `main.rs`.
2. **Idioma**: mapear `preferences::Language` a `Lang` en la capa de vista
   (`Es => Lang::Es`, `En => Lang::En`); el módulo no importa `preferences`.
3. **Fila → clave**: `settings.<apartado>.<id de fila con '-' → '_'>`
   (`impr-pant-usar` → `settings.captures.printscreen_use`). Los apartados usan
   `settings.section.<id de Section>`; la fila doble de General usa
   `settings.general.reset` + `settings.general.reset_confirm`.
4. **Pintado recomendado**: `label` como etiqueta; si `hint` es `Some`, una línea gris;
   `detail` solo en tooltip o enlace a `docs/ajustes.md` (nunca como texto de fila: desborda).
5. **Pies de apartado**: retirar los `footnote()` actuales (con `HKCU`/`preferences.json`) o
   moverlos al tooltip del título usando `settings.section.*` → `detail`.
6. **Textos dinámicos**: «activado en <ruta>», «N días», contadores, etc. siguen formateándose
   en la vista; el catálogo cubre las partes estáticas (`settings.retention.*`,
   `settings.status.*`, `settings.a11y.*`).
7. **i18n**: no se modifica. Hay solape de claves (`settings.section.*`, `settings.hotkeys.*`)
   con textos equivalentes; para la ventana de Ajustes manda `settings_texts`. Unificar en una
   tarea posterior si procede.

## Pruebas y verificación real (comando ejecutado)

```powershell
Copy-Item src\settings_texts.rs "$env:LOCALAPPDATA\Temp\opencode\settings_texts_check.rs" -Force
Set-Location "$env:LOCALAPPDATA\Temp\opencode"
& "$env:USERPROFILE\.cargo\bin\rustc.exe" --edition 2024 --test -o check_settings_texts.exe settings_texts_check.rs
& .\check_settings_texts.exe
```

Resultado real: `rustc 1.100.1` y `test result: ok. 8 passed; 0 failed; 0 ignored`.
Además, `rustc --edition 2024 --crate-type lib -D warnings` → `exit=0` sin avisos y
`rustfmt --edition 2024 --check` → `exit=0` (archivo formateado).

| Prueba | Qué cubre |
|---|---|
| `catalog_is_sorted_unique_and_complete` | orden por clave (búsqueda binaria), convención `settings.*`, clave no vacía |
| `labels_and_hints_fit_the_settings_window` | label ≤ 28, hint ≤ 64, sin saltos de línea, label y detail no vacíos |
| `technical_tokens_live_only_in_detail` | sin `HKCU`, `HKLM`, `.json`, `DWORD`, `registro`, `serializ`, `versionad`, `preferences`, `%LOCALAPPDATA%` ni paréntesis en label/hint; el detalle sí conserva la ruta |
| `every_inventoried_key_is_covered` | `INVENTORY` (86 claves) == catálogo, en orden |
| `unknown_keys_fall_back_without_panic` | `label("no.existe")` devuelve la clave; `get/hint/detail` = `None`; clave vacía |
| `spanish_and_english_have_parity` | misma cantidad de entradas y campos, ningún label/detail vacío, pista presente/ausente en ambos idiomas |
| `state_and_error_texts_are_short_actionable_lines` | estados y errores visibles ≤ 28, con pista accionable y detalle largo |
| `catalog_is_send_sync_and_needs_no_global_state` | `Send + Sync` y lectura concurrente del catálogo constante |

No ejecutado: `cargo test --locked settings_texts` (el módulo no está registrado en `main.rs`,
el crate no lo compila todavía) ni ninguna prueba de UI real (no hay ventana en esta tarea).

## Decisiones y desviaciones

- `label` toma `&'static str` (no `&str`) para devolver el fallback estático sin asignar;
  se añade `label_or_key` para claves dinámicas. Semántica idéntica a la pedida.
- `hint_*` usa `""` como «sin pista» (el struct no lleva `Option`); una prueba exige que el
  vacío coincida en ES y EN.
- Nombre real del valor de Impr Pant comprobado en `src/printscreen.rs`:
  `PrintScreenKeyForSnippingEnabled` (1 o ausente = Recortes; 0 = disponible para Capturador).
  La guía documenta además la política `MakePrintScreenKeyYieldable`.
- La raíz del historial la decide el anfitrión (`history::Store` recibe la carpeta); la guía no
  afirma un subdirectorio concreto.
- `docs/ajustes.md` es documentación de usuario: no sustituye a `docs/plan.md`.

## Pendiente / bloqueos

- **Hub**: registrar `mod settings_texts;` y pasar `cargo test --locked settings_texts`.
- **SET-01 (dueño de `settings.rs`/vista)**: consumir el catálogo en las filas y retirar
  descripciones y pies técnicos. Este worker no editó esos archivos.
- **Manual**: comprobar en pantalla que 28/64 caracteres caben con DPI 100–200 % y que los
  tooltips no tapan controles.
