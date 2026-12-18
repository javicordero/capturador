# PS-04 — Aviso accionable de Impr Pant en el panel

Worker: PS-04. Archivo editable: **solo `src/panel_view.rs`**. No se tocaron
`ui.rs`, `main.rs`, `view.rs`, `settings.rs`, `printscreen.rs`,
`preferences.rs`, `i18n.rs` ni `Cargo.toml`.

## Resumen (10 líneas)

1. La vista del panel gana una banda compacta `panel-printscreen-notice` entre la
   cabecera y la fila secundaria; solo aparece si `State::printscreen_needs_fix()`.
2. Trae «Arreglar Impr Pant» (`panel-printscreen-fix`, un clic) y «Por qué»
   (`panel-printscreen-why`, abre Ajustes), con el estado en
   `panel-printscreen-status` (truncado) y tooltip con `printscreen_notice`.
3. No hay campos nuevos que rellenar: la vista consume cuatro métodos públicos
   que `ui.rs` ya expone (contrato abajo).
4. El botón llama a `State::use_capturador_for_printscreen()`, la confirmación ya
   existente; **la vista no escribe el registro**.
5. Con política de equipo bloqueada, el botón se deshabilita y el texto lo dice.
6. La banda ocupa fila propia: no invade la cabecera (arrastre + X) y su fondo no
   captura clics; solo sus dos botones actúan.
7. El alto se resuelve con `panel_view::panel_height(base, needs)` (+43 puntos
   medidos); a 260 aún se ve, a 230 se saldría de la tarjeta.
8. Sin aviso (`printscreen: None` por defecto) el panel es idéntico al actual:
   las capturas headless existentes no cambian.
9. Pruebas: 5 nuevas en `panel_view` (sin registro real); 8/8 del módulo en verde,
   tema claro y oscuro.
10. Pendiente del hub: adoptar `panel_height` al redimensionar y añadir 4 claves
    i18n opcionales.

## Campos y acciones nuevos

Estado nuevo: **ninguno**. `PrintScreenNotice` es un *snapshot* privado del
módulo (`struct PrintScreenNotice { status, notice, blocked, fix_enabled }`) que
`view()` construye desde el estado existente y pasa a `panel()` para que las
pruebas puedan renderizar con y sin aviso sin tocar Windows.

API pública añadida (solo dos símbolos, ambos para `ui.rs`):

| símbolo | tipo | significado |
|---|---|---|
| `panel_view::NOTICE_EXTRA_HEIGHT` | `f32 = 43.0` | puntos que la banda añade a la tarjeta (34 de fila + 9 de hueco) |
| `panel_view::panel_height(base, needs_notice)` | `fn(f32, bool) -> f32` | `base` o `base + NOTICE_EXTRA_HEIGHT` |

Claves de elemento estables (para pruebas y automatización):

| key | qué es |
|---|---|
| `panel-printscreen-notice` | la banda (fila completa) |
| `panel-printscreen-status` | texto del estado (truncado, `grow(1.0)`) |
| `panel-printscreen-fix` | botón «Arreglar Impr Pant» |
| `panel-printscreen-why` | enlace «Por qué» |
| `panel-header`, `panel-status`, `panel-root` | filas ya existentes, ahora con clave para asertar geometría |

Acciones (llamadas existentes de `State`, sin cableado nuevo):
`panel-printscreen-fix` → `s.use_capturador_for_printscreen()`;
`panel-printscreen-why` → `s.open_settings()`.

## Contrato exacto para `ui.rs`

1. **Nada que rellenar.** La vista lee, en cada frame:
   `State::printscreen_needs_fix()` (decide si hay banda),
   `State::printscreen_status_label()` (texto),
   `State::printscreen_notice()` (tooltip),
   `State::printscreen_policy_blocked()` (deshabilita el arreglo).
   Las cuatro son públicas hoy en `ui.rs`. Si alguna desaparece o cambia de
   firma, `panel_view` deja de compilar (a propósito: no hay fallback silencioso).
2. **Alto de ventana.** Mientras `s.printscreen_needs_fix()` sea verdadero:

   ```rust
   let base = if s.panel_secondary().is_some() {
       PANEL_SIZE_EXPANDED.1
   } else {
       PANEL_SIZE.1
   };
   tx.resize_window((
       PANEL_SIZE.0,
       crate::panel_view::panel_height(base, s.printscreen_needs_fix()),
   ));
   ```

   Debe aplicarse en `toggle_panel_secondary`, al mostrar/colocar el panel y
   después de `refresh_printscreen()`, `use_capturador_for_printscreen()` y
   `revert_printscreen_setting()` (el aviso puede aparecer o desaparecer).
   Medidas en headless (ancho 660): `230 → 273`, `260 → 303`, `310 → 353`; en los
   tres casos el margen inferior de la tarjeta queda como hoy (15 / 45 / 58).
3. **Consulta inicial.** `refresh_printscreen()` debe ejecutarse al arrancar; con
   `printscreen: None` (`State::default()`) no hay aviso y el panel queda igual
   que hoy. Esto es lo que mantiene intactas las capturas headless existentes.
4. **i18n (opcional).** La banda pide cuatro claves con
   `i18n::try_tr(...).unwrap_or(texto_es)`, así que nunca pinta la clave cruda:
   `panel.printscreen.fix` («Arreglar Impr Pant»),
   `panel.printscreen.fix_help`, `panel.printscreen.why` («Por qué»),
   `panel.printscreen.policy`. Mientras no existan, en inglés se ven los textos
   ES de respaldo (igual que `printscreen_status_label()`, que también es ES).

## Diseño y geometría

- Tarjeta translúcida sin cambios (`window_tint`, borde, sombra, radios de
  `Metrics`), banda con `mix(surface, accent, 0.10)` de relleno y borde
  `mix(border, accent, 0.35)`; icono `icons::WARNING` en `palette.accent`;
  botón de arreglo relleno `accent` con texto `on_accent`; «Por qué» en
  `text_secondary` con `hover_fill(surface_hover)`. Todo por `Metrics::px`, sin
  colores literales.
- Texto del estado: `11.5/500`; botón: `10.5/600`; altura de fila 34, botones 22.
- Cuando la política de equipo bloquea la tecla, el texto visible pasa a ser la
  explicación de la política (lo único accionable ahí) y el estado del ajuste va
  al tooltip; el botón queda deshabilitado y «Por qué» sigue abriendo Ajustes.
- Rects medidos (ventana 660×303, puntos, escala de vista 1.0):

  | elemento | y |
  |---|---|
  | raíz (`panel-root`) | 0 – 303 |
  | tarjeta | 16 – 287 |
  | cabecera (`panel-header`) | 30 – 58 |
  | **banda** | **67 – 101** |
  | tira de miniaturas | 110 – 174 |
  | barra de acciones | 183 – 217 |
  | línea de estado (`panel-status`) | 226 – 242 |

- **Hit-testing.** La banda empieza 9 puntos debajo de la cabecera, que es donde
  vive `.window_drag()` (título) y donde están los cuatro iconos de ventana
  incluida la X: no hay solape. El fondo de la banda no tiene `on_press` ni
  `window_drag`, así que un clic en su relleno no dispara nada; solo
  `panel-printscreen-fix` y `panel-printscreen-why` son objetivos. La X nunca
  queda debajo de la banda (asertado con `presented()`).

## Pruebas (headless, sin registro real)

Nuevas en `src/panel_view.rs` (módulo `tests`), todas con `Runtime` de Rune:

1. `default_state_asks_for_no_printscreen_notice` — `from_state(default)` es
   `None`; `panel_height(260, false) == 260`; `NOTICE_EXTRA_HEIGHT == 34 + 9`.
2. `panel_without_notice_has_no_printscreen_band` — tema claro y oscuro: no
   existe ninguna de las tres claves de la banda y sigue existiendo
   `panel-capture`.
3. `printscreen_notice_shows_status_and_one_click_actions_in_both_themes` — con
   aviso, en claro y oscuro: existen banda, texto, botón y enlace; el texto
   contiene «Recortes»; `label` del botón es «Arreglar Impr Pant» y es
   `focusable`; `label` del enlace es «Por qué»; la X y el engranaje siguen
   presentes.
4. `blocked_policy_disables_the_fix_and_keeps_the_settings_link` — con política
   bloqueada el botón deja de ser `focusable`, el texto incluye «política del
   equipo» y el enlace a Ajustes sigue.
5. `notice_band_sits_between_header_and_actions_without_overlapping_controls` —
   la banda no solapa la cabecera ni la X, mide entre 1× y 1.6× la cabecera, sus
   dos botones caen dentro de su rect, el texto no invade el botón (>150 puntos
   de ancho útil) y con `panel_height` el panel cabe; además, a 260 sin
   redimensionar tampoco se recorta el estado.

No se pulsa ningún botón en las pruebas: pulsar el de arreglo abriría el diálogo
de confirmación y escribiría el registro. Se verifica su existencia,
etiqueta/foco y encaje, no el efecto.

## Resultados

- `cargo check --locked`: **OK**, sin avisos ni errores de `panel_view.rs`
  (los 128 avisos restantes son `dead_code` previo de otros módulos).
- `cargo test --locked panel_view`: **8/8** (3 previas + 5 nuevas).
- `cargo test --locked` completo: **524 pasaron, 0 fallaron, 2 ignoradas**
  (526 en total; 8 de ellas de `panel_view`). El total ya no es el de la línea
  base 404/429 porque otros workers añadieron pruebas durante la sesión.
- `cargo test --locked panel_view --lib` **no es ejecutable**: el paquete no tiene
  target de librería (`error: no library targets found`). El equivalente real es
  `cargo test --locked panel_view` (bin único).
- Aviso de entorno: durante la sesión, `ui.rs` estuvo temporalmente roto por
  ediciones de otros workers (`E0502` en `ui.rs:1507`, luego `E0373` en
  `ui.rs:1009`). Ninguno provino de `panel_view.rs` y la última pasada (arriba)
  ya es limpia; conviene repetirla cuando el hub cierre `ui.rs`.
- Prueba intermitente ajena: `editor::tests::editor_look_meets_wcag_and_differs_between_themes`
  falló una vez en la suite completa y pasa en aislamiento y en la repetición.
  No toca `panel_view` ni `panel_theme`; queda para el dueño de `editor.rs`.

## Riesgos de layout y decisiones pendientes

1. **Alto (decisión del hub).** Si no se adopta `panel_height`, a 230 (escena
   headless) el contenido acaba en 242 dentro de una tarjeta que acaba en 214:
   la banda se sale por abajo. A 260 se ve entera pero el texto queda a 2 puntos
   del borde. A 303/273 el margen es el de siempre.
2. **DPI.** `panel_view.rs` compone con `Metrics::new(1.0)` (deuda previa: no usa
   el DPI real). La banda hereda esa limitación; si el hub pasa el DPI de
   verdad, `NOTICE_EXTRA_HEIGHT` debe escalarse o calcularse con `Metrics`.
3. **Diálogo modal.** El arreglo reutiliza `use_capturador_for_printscreen`, que
   muestra confirmación: con captura en curso (`busy`) el botón se deshabilita
   para no abrir un modal encima del overlay. Sigue siendo una escritura en
   `HKCU` tras confirmar; la reversión vive en Ajustes.
4. **Idioma.** Sin las claves de i18n, en inglés la banda muestra ES. Añadirlas
   es una edición de `i18n.rs` (fuera de mi alcance).
5. **Sin descartar.** La banda no se puede cerrar a mano: desaparece cuando el
   estado deja de pedir aviso. Si se quiere «ocultar por esta sesión» hace falta
   un campo en `State` (hoy no existe y no lo he añadido).

## Estado del enjambre al cerrar

- Worker: **PS-04**: sesión `ses_da88d1ebaffeujxOcYfZCLRMpM` (este informe).
- Evidencia de trabajo concurrente durante la sesión: apareció
  `src/panel_state.rs` con su informe `docs/swarm/reports/X-02-panel-state.md`
  (y `ui.rs` pasó por errores de compilación transitorios de esa integración),
  además de pruebas nuevas en `editor.rs`/`history_runtime.rs`. El hub debe
  reejecutar `cargo check --locked` y `cargo test --locked` tras cerrar `ui.rs`.
- Pendiente de otros: la prueba intermitente
  `editor::tests::editor_look_meets_wcag_and_differs_between_themes`.

## Integración `on_any_press` (hub)

Cambio pedido por el hub tras ACT-01 (`arm_panel_keyboard` ya público en
`ui.rs`): conectar el clic con la activación del teclado desde la vista.

**Qué se añadió (solo `src/panel_view.rs`)**

- `src/panel_view.rs:874-878` — el `col()` raíz que devuelve `panel()`
  (`panel-root`, línea 866) gana un observador pasivo antes de `.child(card)`:

  ```rust
  .on_any_press(|s: &mut State, button: PointerButton, _event: rune::PointerEvent, _tx| {
      if button == PointerButton::Primary {
          s.arm_panel_keyboard();
      }
  })
  ```

  Solo botón primario; cualquier otro botón se ignora. `on_any_press` de Rune es
  un observador de fase de captura: corre antes de las acciones del objetivo, no
  consume el clic, no toma hit y no cambia foco ni hover, así que la X, el
  arrastre del título, las miniaturas y los iconos siguen igual.
- `src/panel_view.rs:33` — `PointerButton` añadido al `use rune::{...}` (estilo
  de una línea del archivo). `PointerEvent` y `Tx` se referencian cualificados,
  como ya hace el resto del módulo.
- Sin cambios de geometría, textos, claves ni acciones: la banda y los rects
  medidos siguen idénticos (la suite de geometría no se tocó).

**Pruebas nuevas (3, headless, sin ventana nativa)**

| test | línea | qué fija |
|---|---|---|
| `root_primary_press_arms_without_swallowing_child_actions` | 1107 | un press primario real sobre una miniatura sigue seleccionándola mientras el observador corre: no se come el clic |
| `root_primary_press_in_the_outer_margin_changes_nothing_visible` | 1140 | clic primario en el margen exterior (8,8) sobre el panel con aviso: lote, selección y mensaje intactos; la vista sigue entera |
| `root_observer_keeps_the_close_button_and_hover_working` | 1167 | hover sobre la X y clic en la X no rompen la vista con el observador puesto |

**Límite honesto de la prueba.** Que el estado quede «armado» no es observable
desde `panel_view`: `State::panel_activation` es privado de `ui.rs`, no hay
getter público, y en headless `self.panel` es `None`, así que
`run_panel_activation_effect` retorna sin llamar a Win32. Las transiciones de la
política las cubren las pruebas de ACT-01; aquí se fija el cableado (compila,
corre en el press primario) y que el observador no altera el comportamiento
existente.

**Resultados** (tras el cambio)

- `cargo check --locked`: **OK**, sin avisos ni errores de `panel_view.rs`.
- `cargo test --locked panel_view`: **11/11** (8 previas + 3 nuevas).
- `cargo test --locked` completo: **571 pasaron, 0 fallaron, 3 ignoradas**
  (574 en total).

## Acción OCR

Acceso visible al OCR local desde la fila de acciones del panel, sin mover nada
de sitio.

**Decisión de colocación.** La fila de acciones ya admite un icono más a 660 px
lógicos: el botón primario (102 pt) más ocho iconos de 30 pt y sus huecos de 6
suman ≈390 de los 600 pt útiles de la tarjeta, así que **no** hizo falta moverlo
a la fila secundaria ni a la línea de estado. Medido en headless con las
miniaturas llenas y con/sin banda: `panel-capture` 30–132, `panel-ocr` 492–522,
`panel-cap-trash` 600–630, borde de la tarjeta en 630.

**Cambio (solo `src/panel_view.rs`)**

- `src/panel_view.rs:838-860` — octavo `icon_button` entre «fijar» y
  «historial», con el glifo `icons::SEARCH` (el catálogo no tiene icono de OCR y
  no es editable aquí) y **clave propia `panel-ocr`** (el helper pone
  `panel-cap-search`; se sobrescribe con `.key("panel-ocr")`, que Rune permite).
- `on_press` → `s.ocr_selected()`, la entrada pública de `ui.rs` que existe con y
  sin feature `ocr` (sin feature deja el mensaje accionable; con feature ejecuta
  el OCR real de la captura seleccionada/última).
- Tooltip «Reconocer texto (OCR)» (`action.ocr`, respaldo ES vía `tr_or`). Con
  `s.busy` el botón se **deshabilita** y el tooltip pasa a «Reconociendo texto…»
  (`action.ocr_busy`), para no lanzar dos ejecuciones.
- Habilitado con `count > 0 && idle`, igual que copiar/guardar/editar/fijar.
- No se tocaron claves ni acciones existentes; geometría y textos del resto
  intactos.

**Pruebas nuevas (3)**

| test | línea | qué fija |
|---|---|---|
| `ocr_action_exists_in_both_themes_and_dispatches_ocr_selected` | 1277 | en claro y oscuro: existe `panel-ocr`, conserva las 7 acciones previas, etiqueta/foco correctos, y un clic despacha `ocr_selected` (sin feature, el mensaje resultante contiene «OCR») |
| `ocr_action_is_disabled_while_busy` | 1330 | con `busy`: no `focusable` y tooltip «Reconociendo texto…» |
| `ocr_action_keeps_the_actions_row_inside_the_card_with_and_without_band` | 1353 | con y sin banda: el OCR cabe en la tarjeta, va en la misma fila que la papelera, no pisa el botón primario ni la papelera y no solapa la cabecera |

Nota: con `--features ocr` la prueba 1 solo comprueba estructura (no pulsa), para
no arrancar OCR real ni hilos en un test.

## X en down y armado fuera de cabecera

Dos cambios mínimos para los riesgos H3 y H5 de `docs/swarm/reports/X-01-click-diagnosis.md`.

**H3 — la X actúa en el `down`.**
`src/panel_view.rs:648-654`: solo el botón de cerrar lleva `.press_on_down()`
(Rune: un press primario ejecuta `on_press` al bajar y el soltar no hace nada).
Los demás iconos siguen disparando al soltar. Así, si la ventana se mueve o el
puntero sale entre down y up, el cierre ya ocurrió.

**H5 — el armado del teclado no se come el clic de la cabecera.**
- `src/panel_view.rs:244-246`: la geometría vertical deja de estar dispersa en
  tres `metrics.px(...)`: `OUTER_PAD` (16), `CARD_PAD` (14) y `HEADER_HEIGHT`
  (28) se usan tanto en la raíz, la tarjeta y la cabecera como en el filtro.
- `src/panel_view.rs:435-437`: `click_in_header(x, y, width, header_bottom,
  edge)` decide si el punto cae en la franja de la cabecera (entre los márgenes
  de la tarjeta y hasta `16 + 14 + 28 = 58` puntos).
- `src/panel_view.rs:944-957`: el observador de `panel-root` filtra:
  solo `PointerButton::Primary`, y **no** arma si el clic es en la cabecera.
  Miniaturas, banda, acciones y línea de estado sí arman. Sigue sin consumir el
  clic ni cambiar hover/foco.
- `src/panel_view.rs:438-459`: sonda `#[cfg(test)]` (`arming_probe`, contador por
  hilo) porque `State::panel_activation` es privado de `ui.rs` y sin ventana
  nativa el efecto Win32 es un no-op: sin ella el filtro no sería observable.

**Pruebas nuevas (4)**

| test | línea | qué fija |
|---|---|---|
| `press_on_down_runs_the_action_on_the_down_not_on_the_release` | 1431 | con `press_on_down` el down ejecuta y el up no repite; sin él el down no actúa y hace falta el up |
| `close_button_runs_on_down_and_survives_a_moved_pointer` | 1458 | down en la X + up en (0,0): no rompe la vista y no toca selección ni mensaje |
| `click_in_header_is_the_only_zone_that_skips_arming` | 1484 | título, X y margen superior son cabecera; banda, acciones y estado no |
| `primary_press_arms_only_outside_the_header` | 1498 | con eventos reales: press en cabecera y en la X no arma (0), en miniatura arma (1) y además selecciona, en la línea de estado arma (1) |

**Límite honesto.** El efecto de la X (cerrar) no es observable desde
`panel_view`: `hide_panel()` no deja rastro público en `State` y en headless no
hay `WindowHandle`. Por eso la prueba de la X comprueba que el down no rompe
nada y que la semántica `press_on_down` de Rune es la esperada (con un botón
instrumentado), no que la ventana se oculte.