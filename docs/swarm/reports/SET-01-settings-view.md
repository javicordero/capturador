# SET-01 — `src/settings_view.rs` (rediseño visual de Ajustes, estilo Hex)

Worker: SET-01. Fecha: 2026-12-08. Estado: **entregado**, verificado en crisol
temporal; pendiente el registro/cableado por el hub.

## 1. Resumen (10 líneas)

1. Nuevo `src/settings_view.rs` (3097 líneas, autocontenido): modelo declarativo
   de filas + vista Rune de la ventana de Ajustes.
2. Barra lateral con icono, etiqueta y estado activo sutil; contenido en
   tarjetas con título, separadores de 1 px físico y aire.
3. Filas de una línea: icono + etiqueta a la izquierda, control/valor a la
   derecha; descripción opcional de una línea (≤ 64 caracteres, sin vocabulario
   técnico), truncada con tooltip solo cuando aporta.
4. Controles: interruptor, elección, chevron, botón, valor estático y atajo
   (los mismos que ya usaba `settings.rs`).
5. Modelo puro `SettingsView::model` + `row_at` / `activate` / `step`, y
   despacho único `apply(s, RowAction)` sobre `Settings::dispatch`.
6. Estado mínimo `SettingsViewState { section, query, focused_row }`, con
   proveedor de textos inyectable (`TextProvider`) y español de respaldo.
7. Tokens de `panel_theme` (paleta oscura/clara + `Metrics`) y hilo calculado
   para medir 1 px físico; Rune ya escala en puntos.
8. Prueba de cobertura: las 19 variantes de `SettingsAction` tienen fila; no se
   elimina ninguna fila existente (ids conservados).
9. Verificado en un crisol temporal: `cargo check` sin avisos propios y
   **15/15 pruebas** de `settings_view` OK, incluido render headless oscuro y
   claro en los 7 apartados.
10. No se tocó ningún archivo del repo salvo el nuevo módulo y este informe;
    no se añadieron dependencias, hilos, registro ni persistencia.

## 3. API pública exacta

```rust
// Modelo
pub struct ChoiceItem { pub label: String, pub action: SettingsAction }
pub enum Control {
    Toggle(bool),
    Choice(Vec<ChoiceItem>, usize),
    Chevron,
    Button { label: Cow<'static, str>, enabled: bool, danger: bool },
    Static,
    Hotkey { value: String, capturing: bool },
}
pub enum RowAction {
    None,
    Dispatch(SettingsAction),
    Toggle { on: bool, on_action: SettingsAction, off_action: SettingsAction },
    Select(Section),            // chevron / navegación a otro apartado
    BeginHotkey(HotkeyField),   // activa o cancela la captura del atajo
}
pub struct Row {
    pub id: &'static str,
    pub icon: IconRef,
    pub label: Cow<'static, str>,
    pub label_key: &'static str,
    pub description: Option<Cow<'static, str>>,
    pub value: Option<String>,
    pub control: Control,
    pub action: RowAction,
    pub enabled: bool,
    pub tooltip: Option<String>,
}
pub struct Card { pub id: &'static str, pub title: Cow<'static, str>,
                  pub title_key: &'static str, pub rows: Vec<Row> }
pub struct Model {
    pub section: Section,
    pub title: Cow<'static, str>,
    pub cards: Vec<Card>,
    pub footer: Vec<Row>,
    pub notice: Option<(NoticeKind, String)>,
    pub query: Option<String>,
}
impl Model {
    pub fn rows(&self) -> impl Iterator<Item = &Row>;
    pub fn flat(&self) -> Vec<&Row>;
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
    pub fn find(&self, id: &str) -> Option<&Row>;
    pub fn filter(&mut self, query: Option<&str>);
    pub fn covered_actions(&self) -> Vec<ActionClass>;   // cobertura de SettingsAction
}
pub fn action_class(action: &SettingsAction) -> ActionClass;
pub enum ActionClass { /* una por variante; ActionClass::ALL: [Self; 19] */ }

// Estado y tokens
pub type TextProvider = Arc<dyn Fn(&str) -> Option<String> + Send + Sync + 'static>;
pub struct SettingsViewState { pub section: Section, pub query: Option<String>,
                               pub focused_row: Option<usize> /* + provider privado */ }
impl SettingsViewState {
    pub fn new(section: Section) -> Self;
    pub fn with_query(self, query: impl Into<String>) -> Self;
    pub fn with_text(self, provider: TextProvider) -> Self;
    pub fn t(&self, key: &str, fallback: &'static str) -> Cow<'static, str>;
    pub fn focus_next(&mut self, len: usize);
    pub fn focus_prev(&mut self);
    pub fn focus_first(&mut self);
    pub fn focus_last(&mut self, len: usize);
    pub fn clear_focus(&mut self);
}
pub struct Look { pub palette: Palette, pub metrics: Metrics, pub hairline: f32 }
impl Look {
    pub fn in_points(dark: bool, scale: f32) -> Self;  // vista Rune (métricas ×1)
    pub fn for_theme(dark: bool, scale: f32) -> Self; // render fuera de Rune
}

// Vistas y resolución
pub struct SettingsView;
impl SettingsView {
    pub fn model(s: &Settings, state: &SettingsViewState) -> Model;
    pub fn row_at(model: &Model, index: usize) -> Option<&Row>;
    pub fn activate(model: &Model, index: usize) -> Option<RowAction>;
    pub fn step(model: &Model, index: usize, delta: isize) -> Option<RowAction>;
    pub fn render(s: &Settings, state: &SettingsViewState, look: &Look) -> El;
    pub fn render_model(model: &Model, state: &SettingsViewState, look: &Look) -> El;
}
pub fn apply(s: &mut Settings, action: &RowAction);
pub fn view(s: &Settings, cx: &mut Cx<Settings>) -> El;   // misma firma que settings::view
pub fn nav_key(section: Section) -> String;   // "ajustes-nav-<id>"
pub fn row_key(section: Section, id: &str) -> String; // "ajustes-<id-apartado>-<fila>"
pub fn pane_key(section: Section) -> String;  // "ajustes-pane-<id>"
pub const MAX_DESCRIPTION_CHARS: usize = 64;
```

Dependencias (`crate::…`): `settings`, `preferences`, `panel_theme`, `icons`.
Ninguna dependencia nueva de `Cargo.toml`; solo `rune` y `std`.

## 4. Árbol de apartados, tarjetas y filas (ids = id de fila)

- **General** (`settings`)
  - *Aplicación*: `idioma` (elección) · `inicio-sesion` (interruptor) ·
    `inicio-estado` (estático) · `abrir-en-sesion` (interruptor) ·
    `auto-ocultar` (interruptor).
  - *Datos y estado*: `atajos-estado` (estático) · `alcance` (estático) ·
    `restablecer` (botón, peligro) · `historial` (chevron → Historial).
- **Apariencia** (`monitor`): *Tema*: `tema` (elección) · `contraste`
  (estático) · `predeterminado` (estático).
- **Atajos** (`grid`): *Combinaciones*: `capture`, `capture_append`,
  `session_toggle`, `save_batch` (atajo) · `registro` (estático, «Estado de
  atajos»).
- **Capturas** (`camera`): *Captura*: `modos` · `formato` · `exclusion` ·
  *Impr Pant*: `impr-pant` · `impr-pant-estado` · `impr-pant-usar` (botón) ·
  `impr-pant-revertir` (botón, peligro) · `impr-pant-alternativa` (botón) ·
  `impr-pant-aviso` (solo si el anfitrión informa un aviso).
- **Archivos** (`folder`): *Ubicación*: `carpeta` · `elegir-destino` (botón con
  el nombre de la carpeta activa) · `quitar-destino` (botón, peligro) ·
  *Autoguardado*: `autoguardado` (interruptor) · `plantilla` (estático) ·
  `aplicar-plantilla` (botón) · `vista-previa-plantilla` (estático) ·
  `aviso-autoguardado` (solo con aviso).
- **Historial** (`history`): *Retención*: `retencion-dias`,
  `retencion-entradas`, `retencion-tamano`, `retencion-conservar` (elecciones) ·
  `limpieza` · *Copias*: `servicio` · `problemas` · `actualizar` (botón) ·
  `vista-previa` (botón) · `confirmar` (botón, peligro) · `hint-seleccion`.
- **Privacidad** (`hide`, ojo tachado): *Datos*: `red` · `ocr` · `permisos`.
- **Pie** (fuera de tarjetas, tras ellas): `cerrar` (botón → `Close`).

Todos los ids de `settings.rs` se conservan; además se añaden tres filas que
solo existían como acción sin control visible en la vista anterior:
`abrir-en-sesion` (`SetStartOnLogin`), `quitar-destino`
(`SetAutosaveDestination(None)`) y el pie `cerrar` (`Close`). `autoguardado`
pasa de dos acciones sueltas a un interruptor que emite `SetAutosaveEnabled`.

## 5. Controles y mapeo fila → `SettingsAction`

| Fila | Control | Acción al activar |
|---|---|---|
| `idioma` | Choice | siguiente `SetLanguage(Es/En)` |
| `inicio-sesion` | Toggle | `SetStartup(true/false)` |
| `abrir-en-sesion` | Toggle | `SetStartOnLogin(true/false)` |
| `auto-ocultar` | Toggle | `SetAutoHidePanel(true/false)` |
| `restablecer` | Button (peligro) | `ResetDefaults` (el anfitrión/Settings exige 2 pulsaciones) |
| `historial` | Chevron | `Select(Historial)` |
| `tema` | Choice | `SetTheme(Dark/Light/System)` |
| `capture`, `capture_append`, `session_toggle`, `save_batch` | Hotkey | `BeginHotkey(field)`; al pulsar una tecla con captura activa, `SetHotkey { field, value }` (canónico vía `settings::chord_spec_from_event`), Esc cancela |
| `impr-pant-usar` | Button | `UseCapturadorForPrintScreen` |
| `impr-pant-revertir` | Button (peligro) | `RevertPrintScreen` |
| `impr-pant-alternativa` | Button | `UseAlternateCaptureShortcut` |
| `elegir-destino` | Button | `ChooseAutosaveFolder` |
| `quitar-destino` | Button (peligro) | `SetAutosaveDestination(None)` |
| `autoguardado` | Toggle | `SetAutosaveEnabled(true/false)` |
| `aplicar-plantilla` | Button | `SetAutosaveTemplate(borrador guardado)` |
| `retencion-*` | Choice | `SetHistoryRetention(…con ese límite…)` |
| `actualizar` | Button | `RefreshHistory` |
| `vista-previa` | Button | `PreviewHistoryDelete(ids seleccionados)` |
| `confirmar` | Button (peligro) | `ConfirmHistoryCleanup` |
| `cerrar` | Button | `Close` |
| resto | Static | — (solo lectura) |

`activate` devuelve siempre un `RowAction` ya concreto (`Dispatch`, `Select` o
`BeginHotkey`); `apply` es el único que llama a `Settings::dispatch`,
`Settings::select`, `Settings::begin_capture` o `Settings::cancel_capture`.
`step(model, i, ±1)` resuelve ←/→ de elecciones e interruptores.

## 6. Contrato de integración (para el hub)

1. `main.rs`, junto a `settings`:
   `#[cfg(windows)] mod settings_view;`
2. En `settings::spec()` (propiedad del hub/otro worker), sustituir la función
   de vista por `settings_view::view`; el estado sigue siendo
   `settings::Settings` y el `on_key`/escenas actuales no cambian:
   ```rust
   AppSpec::new("Ajustes de Capturador", (800.0, 640.0), Settings::default,
                settings_view::view)
   ```
   `ui.rs` no necesita cambios: crea la ventana con `settings::spec()`.
   Alternativa sin tocar `settings.rs`: construir el `AppSpec` equivalente en
   `view.rs`/`ui.rs` (duplica escenas y `on_key`); no recomendada.
3. Las claves de elemento son las mismas que usaba la vista anterior
   (`ajustes-nav-<apartado>`, `ajustes-<apartado>-<fila>`,
   `ajustes-pane-<apartado>`), así que las pruebas headless de `settings.rs` que
   usan `view` siguen funcionando con su propia vista y la nueva vista conserva
   los mismos ganchos si el hub cambia el `AppSpec`.
4. Si el catálogo EN quiere traducir: `SettingsViewState::new(section)
   .with_text(Arc::new(|key| settings_texts::try_text(key)))`. Claves usadas:
   `settings.window.title`, `settings.window.local`, `settings.section.*`,
   `settings.card.*`, `settings.row.*`, `settings.button.*`,
   `settings.value.no_folder`. Sin proveedor, todo sale en español y nunca se
   pinta una clave.

### Pendiente de otro dueño (bloqueo conocido)

- **Plantilla de nombre editable**: `settings.rs` no expone su `TextEdit`, así
  que esta vista muestra el borrador como valor (una línea) y lo aplica con el
  botón. Para paridad total, el dueño de `settings.rs` puede añadir
  `pub fn template_edit_mut(&mut self) -> &mut TextEdit` (o
  `pub fn set_template_draft(&mut self, text: String)`); entonces la fila puede
  pasar a campo editable sin cambiar el modelo (`Control` ganaría un `Text`).
- Si `settings.rs` añade una variante de `Section` o de `SettingsAction`, los
  `match` de `section_key`/`section_icon`/`action_class` piden un brazo nuevo
  (error de compilación deliberado) y la prueba de cobertura exige fila.

## 7. Presentación

- **Tokens**: `panel_theme::palette(dark)` para todo el color (sin literales
  salvo `Color::TRANSPARENT`), `panel_theme::Metrics` para espaciado/radios y
  `panel_theme::mix/alpha` para superficies, hover, foco y énfasis. Oscuro es
  el tema por defecto (lo decide `Settings::is_dark(system_dark)`).
- **DPI**: Rune maqueta en puntos y ya escala; la vista usa `Metrics::new(1.0)`
  y calcula `hairline = 1/scale` en puntos para que bordes y separadores midan
  exactamente 1 píxel físico (`Look::in_points`).
- **Tipografía**: título de apartado 15/600, título de tarjeta 11/600 en gris
  terciario, fila 13/400, valor 12/500, descripción 11/400.
- **Interacción**: hover de fila y de entrada lateral; anillo de foco por
  elemento (`focus_ring`) y fondo de fila enfocada cuando el anfitrión informa
  `focused_row`; movimiento discreto (`motion::SNAP`) y fundido corto al cambiar
  de apartado. Todo el contenido va en un área con scroll.
- **Teclado**: ↑/↓ mueven el foco entre filas, ←/→ cambian el valor, Enter y
  Espacio activan, Esc cancela la captura de atajo; Tab lo resuelve Rune
  (`focusable` + `tab_into_view`). En la barra lateral: ↑/↓ circulares,
  Inicio/Fin, Enter.
- **Texto**: 35 descripciones de una línea, máximo 48 caracteres, sin rutas de
  registro, `preferences.json`, `DWORD`, `LOCALAPPDATA` ni la palabra
  «registro» (lo comprueba una prueba).

## 8. Pruebas y resultados

Crisol temporal (no toca el repo; incluye los módulos reales por `#[path]`):

```
C:\Users\Usuario\AppData\Local\Temp\opencode\set01-check\
  src\lib.rs  -> naming, preferences, icons, panel_theme, printscreen,
                 settings, settings_view (todos #[path] al repo)
```

Comandos reales ejecutados (PowerShell, cargo en `C:\Users\Usuario\.cargo\bin`):

```
cargo check --offline --lib          # Finished, sin avisos del módulo nuevo
cargo test  --offline --lib settings_view
# running 15 tests ... test result: ok. 15 passed; 0 failed
```

Pruebas incluidas (todas OK):

1. `every_existing_settings_action_has_a_row` — las 19 clases de
   `SettingsAction` están cubiertas por alguna fila.
2. `every_section_keeps_the_rows_it_had` — ids por apartado y pie `cerrar`.
3. `rows_are_one_line_and_descriptions_are_short_and_plain` — sin saltos de
   línea, ≤ 64 caracteres, sin tokens técnicos prohibidos.
4. `some_rows_omit_the_description` — la descripción es opcional.
5. `activate_resolves_toggle_choice_chevron_button_and_hotkey`.
6. `step_moves_choices_in_both_directions`.
7. `keyboard_focus_walks_the_visible_rows` — foco por teclado acotado.
8. `the_focused_row_is_the_one_that_activates`.
9. `model_reflects_preferences_and_runtime_status` — interruptores, carpeta,
   historial y estados del anfitrión.
10. `query_filters_rows_without_touching_the_rest`.
11. `text_provider_replaces_labels_without_touching_the_spanish_fallback`.
12. `row_and_nav_keys_are_unique_and_stable`.
13. `render_is_pure_and_covers_both_themes_and_focus` — render puro oscuro y
    claro con y sin foco, y hilo de 1 px a 1.0/1.25/1.5/2.0.
14. `panel_renders_headless_in_every_section_and_theme` — `Runtime::new` +
    `frame(0.0)` en los 7 apartados × 2 temas, encontrando barra lateral y todas
    las filas.
15. `rows_keep_every_control_kind_available` — los seis controles existen y los
    cuatro atajos están presentes.

En el repo: `cargo check --locked` sigue en verde (mi módulo aún no está
registrado, así que ese comando **no** compila `settings_view.rs` todavía).
No se generaron capturas: la vista no está cableada y no se validaron píxeles
reales (solo árbol de elementos headless).

## 9. Decisiones e incertidumbres

- **Hecho**: compila y pasa 15/15 en el crisol, contra el `settings.rs`
  concurrente (3845 líneas, con `crate::printscreen`) del momento de la prueba.
- **Hecho**: no se editó `settings.rs`, `ui.rs`, `main.rs`, `view.rs`,
  `i18n.rs` ni `Cargo.toml`; solo se creó `settings_view.rs` y este informe.
- **Incertidumbre**: el aspecto final (contraste, alturas reales, truncados con
  tipografías de Windows) no está verificado visualmente. Requiere cablear y
  capturar (`CAPTURADOR_SHOT=settings`).
- **Incertidumbre**: `settings.rs` está siendo reescrito por otro worker; si
  cambia ids o API pública, la integración debe recompilar y revisar el mapeo
  (las pruebas lo detectan).
- **Riesgo aceptado**: el chevron `historial` en General es una adición de
  navegación (no quita nada) para cubrir el requisito de chevron que abre otro
  apartado; si el hub prefiere solo navegación por barra lateral, se elimina esa
  fila y el control `Chevron` queda sin uso visible (el modelo lo conserva).

---

# Seguimiento — catálogo `settings_texts` como proveedor por defecto (2026-12-08)

El hub registró `settings_view` y `settings_texts` en `main.rs`. Esta segunda
pasada conecta el catálogo de SET-02: la vista ya no lleva textos propios salvo
las claves que el catálogo no publica (ver §12).

## 10. Resolución de texto (API nueva)

```rust
pub struct RowText { pub label: Cow<'static, str>,
                     pub hint: Option<Cow<'static, str>>,
                     pub detail: Option<Cow<'static, str>> }
pub fn lang_from(language: Language) -> Lang;      // Es/En
impl SettingsViewState {
    pub fn with_language(self, lang: Lang) -> Self; // por defecto Es
    pub fn text_of(&self, key: &'static str, fallback_es: &'static str) -> RowText;
    pub fn inline_text(&self, es: &'static str, en: &'static str,
                       hint_es: &'static str, hint_en: &'static str) -> RowText;
}
impl Row { pub fn a11y_label(&self, lang: Lang) -> String; }
```

Orden de resolución de `text_of`:

1. `TextProvider` inyectado con `with_text` (solo sobrescribe la **etiqueta**).
2. `settings_texts::{get, hint, detail}` con `SettingsViewState::lang`
   (ES por defecto; `view` lo toma de `Preferences::language`).
3. Español de respaldo del modelo, solo si la clave no existe.

La pista se descarta si supera `MAX_DESCRIPTION_CHARS` (64) para no pintar
párrafos nunca; `detail` va **solo** a `Row::tooltip` (`.help(...)`).
Los estados (`settings.status.*`), la retención (`settings.retention.*`) y las
opciones numéricas («30 días» / «30 days») se resuelven con el mismo idioma.
Los botones, los valores estáticos y los títulos de tarjeta no tienen clave en
el catálogo: van bilingües en el modelo (`button_label`, `value`, `card`).

## 11. Mapeo fila → clave (ids sin cambios)

| Apartado | Fila | Clave |
|---|---|---|
| General | `idioma` | `settings.general.language` |
| General | `inicio-sesion` | `settings.general.startup` |
| General | `inicio-estado` | `settings.general.startup_state` |
| General | `abrir-en-sesion` | **sin clave** (inline bilingüe) |
| General | `auto-ocultar` | `settings.general.autohide` |
| General | `atajos-estado` | `settings.general.hotkeys_state` |
| General | `alcance` | `settings.general.scope` |
| General | `restablecer` | `settings.general.reset` |
| General | `historial` (chevron) | `settings.section.history` (reutilizada) |
| Apariencia | `tema` | `settings.appearance.theme` |
| Apariencia | `contraste` | `settings.appearance.contrast` |
| Apariencia | `predeterminado` | `settings.appearance.default_value` |
| Atajos | `capture` | `settings.hotkeys.capture` |
| Atajos | `capture_append` | `settings.hotkeys.capture_append` |
| Atajos | `session_toggle` | `settings.hotkeys.session_toggle` |
| Atajos | `save_batch` | `settings.hotkeys.save_batch` |
| Atajos | `registro` | `settings.hotkeys.registration` |
| Capturas | `modos` | `settings.captures.modes` |
| Capturas | `formato` | `settings.captures.format` |
| Capturas | `exclusion` | `settings.captures.exclusion` |
| Capturas | `impr-pant` | `settings.captures.printscreen` |
| Capturas | `impr-pant-estado` | `settings.captures.printscreen_state` |
| Capturas | `impr-pant-usar` | `settings.captures.printscreen_use` |
| Capturas | `impr-pant-revertir` | `settings.captures.printscreen_revert` |
| Capturas | `impr-pant-alternativa` | `settings.captures.printscreen_alt` |
| Capturas | `impr-pant-aviso` | `settings.captures.printscreen_notice` |
| Archivos | `carpeta` | `settings.files.data_folder` |
| Archivos | `elegir-destino` | `settings.files.choose_folder` |
| Archivos | `quitar-destino` | **sin clave** (inline bilingüe) |
| Archivos | `autoguardado` | `settings.files.autosave` |
| Archivos | `plantilla` | `settings.files.template` |
| Archivos | `aplicar-plantilla` | `settings.files.apply_template` |
| Archivos | `vista-previa-plantilla` | `settings.files.template_preview` |
| Archivos | `aviso-autoguardado` | `settings.files.last_notice` |
| Historial | `retencion-dias` | `settings.history.max_age` |
| Historial | `retencion-entradas` | `settings.history.max_entries` |
| Historial | `retencion-tamano` | `settings.history.max_size` |
| Historial | `retencion-conservar` | `settings.history.keep_latest` |
| Historial | `limpieza` | `settings.history.cleanup` |
| Historial | `servicio` | `settings.history.service` |
| Historial | `problemas` | `settings.history.last_status` |
| Historial | `actualizar` | `settings.history.refresh` |
| Historial | `vista-previa` | `settings.history.preview` |
| Historial | `confirmar` | `settings.history.confirm` |
| Historial | `hint-seleccion` | `settings.history.selection` |
| Privacidad | `red` | `settings.privacy.network` |
| Privacidad | `ocr` | `settings.privacy.ocr` |
| Privacidad | `permisos` | `settings.privacy.permissions` |
| Pie | `cerrar` | **sin clave** (inline bilingüe) |

Claves de la vista fuera de las filas: `settings.window.{title,local,version}`,
`settings.section.*` (barra lateral y título), `settings.a11y.section` /
`settings.a11y.section_active` (nombre del apartado sustituido en `{name}`),
`settings.a11y.{enabled,disabled,unavailable}` y `settings.hotkeys.capturing`
(accesibilidad), `settings.status.{on,not_checked,hotkey_pending,no_issues}` y
`settings.retention.{never,no_limit,not_forced}` (estados y opciones).

Claves de SET-02 que esta vista **no** usa: `settings.files.autosave_off` (el
apartado se resuelve con el interruptor `autoguardado`), `settings.general.reset_confirm`
(`Settings` no expone el estado armado), `settings.notice.*` (los avisos del
anfitrión llegan como texto ya formateado) y los `settings.status.*` que solo
aparecen en avisos. Quedan disponibles para ui.rs.

## 12. Textos retirados y añadidos

- Se retiraron las **35 descripciones** propias (ES) de la primera pasada: ahora
  el `hint` viene de `settings_texts` (≤ 48 caracteres reales) y el detalle
  técnico (rutas `HKCU`, `PrintScreenKeyForSnippingEnabled`, rutas de datos,
  nombres de valores) solo se muestra en el **tooltip**, nunca en la fila.
- Los valores que citaban rutas o detalles se sustituyeron antes; ahora son
  bilingües: «Carpeta del usuario» / «User folder», «Región, ventana, monitor» /
  «Region, window, monitor», «Conservadora» / «Conservative», «Sin elevación» /
  «No elevation», «Panel principal» / «Main panel», etc.
- Se mantienen tres filas sin clave porque SET-02 no las inventarió:
  `abrir-en-sesion` («Empezar en sesión» / «Start in a session»),
  `quitar-destino` («Quitar carpeta» / «Remove folder») y `cerrar` («Cerrar
  ajustes» / «Close settings»). Su texto vive en el modelo, en los dos idiomas;
  una prueba comprueba que son las únicas.
- Los títulos de tarjeta y los textos de botón tampoco tienen clave en el
  catálogo: también bilingües en el modelo (prueba `card_titles_are_bilingual...`).

## 13. Pruebas nuevas y resultados

21 pruebas en el módulo (antes 15). Nuevas o reescritas:

| Prueba | Qué garantiza |
|---|---|
| `every_used_key_exists_in_settings_texts` | toda clave usada (filas, ventana, secciones, a11y, estados, retención) existe en `settings_texts` |
| `labels_hints_and_details_come_from_the_catalog_in_both_languages` | ES/EN exactos del catálogo; pista y detalle por idioma; inline solo en las 3 filas conocidas |
| `labels_and_hints_are_short_and_plain_in_both_languages` | etiqueta ≤ 28, pista ≤ 64, sin saltos y sin tokens prohibidos en ambos idiomas |
| `details_are_longer_than_hints_and_never_row_text` | el detalle va al tooltip y no coincide con la pista |
| `hints_are_optional_and_can_disappear_when_the_state_makes_them_false` | pista opcional; con destino, el autoguardado no muestra «Apagado hasta elegir carpeta» |
| `inline_rows_are_the_only_ones_without_a_catalog_key` | exactamente `abrir-en-sesion`, `quitar-destino`, `cerrar` |
| `card_titles_are_bilingual_and_have_no_catalog_key` | títulos de tarjeta y de apartado en EN |
| `text_provider_overrides_labels_but_keeps_catalog_hints_and_details` | el proveedor solo cambia etiquetas |
| `panel_renders_headless_in_every_section_language_and_theme` | 7 apartados × 2 idiomas × 2 temas, con barra lateral y todas las filas |
| `a11y_labels_use_the_catalog_and_the_section_name` | `settings.a11y.*` y `{name}` resueltos |

Comandos y resultados reales:

```
cargo check --locked                      # Finished (avisos previos de view.rs, ninguno del módulo)
cargo test --locked settings_view          # 21/21 OK
cargo test --locked                        # suite completa (ver cierre del hub)
```

## 14. Pendiente / notas

- El **estado armado** de «Restablecer valores» no lo expone `settings.rs`;
  por eso la fila usa `settings.general.reset` y no `reset_confirm`. Si se
  expone, basta cambiar la etiqueta cuando esté armado.
- Los **avisos** del anfitrión (`Settings::notice`) siguen llegando como texto
  ya formateado en español; el catálogo tiene `settings.notice.*` para cuando
  el anfitrión los emita por clave.
- No verificado visualmente: los tooltips con `detail` son largos por diseño
  (SET-02 los destina al tooltip); conviene comprobar en pantalla que no tapan
  controles con DPI alto.
