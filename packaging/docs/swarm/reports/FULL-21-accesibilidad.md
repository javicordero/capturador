# FULL-21 · Accesibilidad: Ajustes, panel, galería y aviso

- **Tarea:** FULL-21, subagente *read-only* de revisión.
- **Alcance:** `src/settings_view.rs`, `src/panel_view.rs`, `src/gallery.rs`,
  `src/toast.rs` y sus módulos de pruebas, más los textos de accesibilidad y las
  claves de i18n que usan.
- **Reglas cumplidas:** solo lectura de `src/`, `docs/` y `packaging/`; no se
  ejecutó `cargo`, ni la app, ni pruebas; no se tocó registro ni preferencias
  reales. Este informe es el único archivo escrito.
- **Aviso:** «Comprobado» significa leído en el código (o en la documentación de
  la API de Rune del checkout fijado), **no ejecutado en vivo**. «Sospecha» es
  lo que depende del lector de pantalla, de Win32 o de una prueba real.

## Resumen

La base es mejor de lo que sugiere el historial: los interruptores de Ajustes ya
llevan `checked`, los botones deshabilitados conservan rol/etiqueta y quedan
fuera del orden de tabulación, la navegación lateral marca el apartado activo,
la línea de estado del panel es `role("status")` y la galería retira del foco sus
acciones deshabilitadas.

Los huecos se concentran en tres patrones:

1. **Estados que cambian sin cambiar el árbol accesible.** El popup de elección
   mueve un resaltado que no se expone (`checked` marca el valor persistido, no
   el resaltado), los chips de modo del panel no dicen cuál está activo y las
   miniaturas seleccionadas no exponen su estado.
2. **Foco que se escapa o no llega.** Con el popup de Ajustes abierto, `Tab` sale
   a filas tapadas por el scrim mientras `Enter` sigue actuando sobre el popup; en
   el panel y en la galería, ventanas `WS_EX_NOACTIVATE`, no hay ruta para que un
   usuario solo-teclado reciba el teclado (en el panel está documentado; en la
   galería no consta).
3. **Etiquetas que mienten o no identifican.** Dos botones de la galería prometen
   `Esc` para acciones incompatibles; los checkboxes de cada tarjeta repiten la
   misma etiqueta sin el nombre de la captura; el aviso anuncia toda captura como
   «Captura de pantalla», en español fijo.

## Tabla de hallazgos

| # | Área | Severidad | Tipo | Hallazgo |
|---|---|---|---|---|
| H1 | Ajustes | Alta | Comprobado | `Tab` sale detrás del popup; `Enter` sigue actuando sobre el popup |
| H2 | Ajustes | Media | Comprobado | El resaltado del popup no se anuncia; `checked` marca el valor persistido |
| H3 | Ajustes | Media | Comprobado | La fila que abre la elección no anuncia `haspopup`/`expanded` |
| H4 | Ajustes | Baja | Comprobado | `focused_row` no se alimenta en producción; solo existe en pruebas |
| H5 | Ajustes | Baja | Comprobado | Descripción genérica «Fila de Ajustes» repetida en cada fila |
| H6 | Ajustes | Baja | Sospecha | Filas deshabilitadas que no son interruptor/botón perderían rol y etiqueta |
| H7 | Panel | Alta | Comprobado | Un usuario solo-teclado no puede armar el panel (clic obligatorio) |
| H8 | Panel | Media | Comprobado | Los chips de modo/combinación no anuncian el modo activo |
| H9 | Panel | Baja | Sospecha | Las miniaturas seleccionadas no exponen `checked` |
| H10 | Galería | Alta | Sospecha | Ventana `no_activate` sin ruta de activación: el teclado podría no entrar |
| H11 | Galería | Media | Comprobado | `listbox` sin etiqueta accesible |
| H12 | Galería | Media | Comprobado | Tres paradas de Tab anidadas por tarjeta y atajos del padre sobre los hijos |
| H13 | Galería | Media | Comprobado | Etiquetas de checkbox idénticas, sin el nombre de la captura |
| H14 | Galería | Media | Comprobado | `Esc` se anuncia para dos acciones incompatibles |
| H15 | Galería | Baja | Sospecha | Etiqueta de la miniatura sin rol de imagen |
| H16 | Aviso | Media | Comprobado | Sin pausa, cierre ni ajuste de duración por teclado (5,5 s / 2,8 s) |
| H17 | Aviso | Media | Comprobado | Toda captura se anuncia «Captura de pantalla», en español fijo |
| H18 | Aviso | Baja | Sospecha | `status` con etiqueta y texto duplicados; anuncio no verificado |

---

## Ajustes (`src/settings_view.rs`)

### H1 · Alta · Comprobado · El popup de elección no atrapa el foco: `Tab` sale detrás y `Enter` sigue actuando sobre él

- **Evidencia:** el scrim se monta solo con `on_press_tx` para cerrar
  (`src/settings_view.rs:1938-1945`) y la superficie con `on_escape` + `key_layer`
  (`:1993-2035`). No hay ninguna llamada `modal`/`modal_tx`/`inert` en `src/`
  (grep: solo un comentario en `:2078`, que además está pegado a `sidebar`).
  Rune documenta que `key_layer` consume las teclas cuando el foco está fuera de
  la capa, antes del enrutado normal, y que `Tab` (si el manejador devuelve
  `false`) sigue la navegación de foco normal.
- **Qué pasa:** tras abrir una elección, `Tab` mueve el foco a otra fila tapada
  por el scrim, pero `↑`/`↓`/`Enter`/`Esc` siguen yendo al popup. `Enter` sobre la
  fila enfocada confirma la opción resaltada del popup, no la fila.
- **Propuesta:** montar el popup como modal (`modal_tx(true, |s, _| s.close_choice())`
  en la superficie o el scrim) o cerrar la elección al perder el foco; añadir una
  prueba headless que pulse `Tab` con el popup abierto y compruebe dónde queda el
  foco y qué hace `Enter`.

### H2 · Media · Comprobado · El resaltado del popup no se anuncia: `checked` marca el valor persistido

- **Evidencia:** `let chosen = index == *selected;` y `.checked(chosen)`
  (`src/settings_view.rs:1949,1962`); el resaltado solo cambia `fill`
  (`:1963-1967`). `move_choice` mueve `open.highlight` y `Enter` despacha
  `actions[open.highlight]` (`:2007-2026`). No hay `active_descendant` en el
  popup (grep en `src/`: ninguna llamada).
- **Qué pasa:** al pulsar `↓`/`↑`, el lector sigue anunciando como seleccionada
  la opción persistida, no la resaltada; `Enter` elige una opción distinta de la
  anunciada.
- **Propuesta:** en la superficie `listbox`, `.active_descendant(choice_item_key(&anchor, highlight))`;
  opcionalmente marcar el resaltado con `checked(is_highlight)` y dejar la marca
  del valor persistido como icono aparte. Añadir prueba de que al mover el
  resaltado cambia el descendiente activo.

### H3 · Media · Comprobado · La fila que abre una elección no anuncia que despliega un listbox ni si está abierto

- **Evidencia:** `choice_open` se calcula (`src/settings_view.rs:2398-2400`) pero
  la fila solo recibe `role`, `label` y `checked` (`:2428-2454`); no hay
  `.has_popup(...)` ni `.expanded(...)` en `src/` (grep).
- **Qué pasa:** el botón «Tema: Oscuro» no dice que abre una lista ni si está
  desplegada; el lector no puede anticipar que `Enter` abre un listbox.
- **Propuesta:** en las filas `Control::Choice`, `.has_popup(HasPopup::Listbox)`
  y `.expanded(choice_open)`.

### H4 · Baja · Comprobado · `focused_row` no se alimenta en producción: el relleno de «fila enfocada» solo existe en pruebas

- **Evidencia:** `view()` crea el estado con `SettingsViewState::new(...)`,
  `.with_language(...)` y `.with_open_choice(...)` (`src/settings_view.rs:1874-1876`);
  nunca fija `focused_row`. El relleno se pinta solo si
  `state.focused_row == Some(index)` (`:2397,2416-2418`). Varias pruebas lo fijan
  a mano (`:4309-4320`, `:4611-4621`).
- **Qué pasa:** el «foco» del modelo es código muerto en la app; las pruebas de
  foco validan un camino que el runtime no usa. El foco real lo pinta Rune con
  `focus_fill` (que sí funciona).
- **Propuesta:** retirar `focused_row` y sus helpers, o conectarlo a la posición
  real del foco; renombrar las pruebas para no atribuir al runtime lo que solo
  prueban del modelo.

### H5 · Baja · Comprobado · Descripción genérica «Fila de Ajustes» en cada fila interactiva

- **Evidencia:** `.description_static("Fila de Ajustes" / "Settings row")` en
  `src/settings_view.rs:2432-2435`, aplicado a todas las filas interactivas.
- **Qué pasa:** el lector repite una descripción que no aporta nada y tapa el
  detalle específico (tooltip). Es ruido, no información.
- **Propuesta:** quitar la descripción o usar la pista/detalle real de la fila.

### H6 · Baja · Sospecha · Una fila deshabilitada que no sea interruptor o botón perdería rol y etiqueta

- **Evidencia:** la condición es
  `if interactive || (!spec.enabled && (switch || button))`
  (`src/settings_view.rs:2428`), y solo esa rama recibe rol/etiqueta
  (`:2429-2459`). Hoy no hay filas `Choice`/`Hotkey` deshabilitadas, pero nada lo
  impide (la prueba `:4780-4813` exige control, no que esté habilitado).
- **Propuesta:** separar «tiene rol/etiqueta» de «es enfocable»: toda fila con
  control no estático recibe rol, etiqueta y `aria_disabled(!enabled)`;
  `focusable(true)` solo si está habilitada.

---

## Panel (`src/panel_view.rs`)

### H7 · Alta · Comprobado · Un usuario solo-teclado no puede armar el panel

- **Evidencia:** el panel se crea con `no_activate(true)` (`src/ui.rs:77-83`);
  el teclado solo se arma en `on_any_press` (`src/panel_view.rs:957-970` →
  `arm_panel_keyboard`, `src/ui.rs:1697-1702`), y `activate_for_keyboard` solo
  se llama desde esa ruta (grep en `src/ui.rs`). Está documentado como B-2
  (`docs/pruebas.md:198`) y ya se reportó en `REV-12` (#6).
- **Qué pasa:** aunque los controles sean enfocables en el árbol, la ventana no
  recibe teclado hasta un clic de ratón. Los atajos globales cubren
  capturar/sesión/guardar, no limpiar lote, fijar, combinar, abrir galería o
  historial.
- **Propuesta:** al mostrar el panel por atajo o bandeja, armarlo para teclado
  por la misma puerta de `panel_activation` (o abrirlo como ventana activable
  normal), y probar el flujo completo solo-teclado.

### H8 · Media · Comprobado · Los chips de modo/combinación no anuncian cuál está activo

- **Evidencia:** `chip()` recibe `active` pero solo cambia relleno y colores
  (`src/panel_view.rs:129-164`); no hay `.checked(active)` ni rol `radio`. Se usa
  con «Región» activo y el resto inactivos en la fila de modos
  (`:705-744`), y todas inactivas en la de combinar (`:752-776`).
- **Qué pasa:** un lector oye «Región, botón», «Ventana, botón»… sin saber cuál
  es el modo actual.
- **Propuesta:** `.checked(active)` (en `button` equivale a `aria-pressed`) o
  roles `radio`/`menuitemradio` con `checked` y un `role("group")` + etiqueta que
  agrupe la fila.

### H9 · Baja · Sospecha · Las miniaturas seleccionadas no exponen `checked`

- **Evidencia:** `thumbnail()` usa `role("button")` y una etiqueta condicional
  («Seleccionar {name}» / «Quitar {name} de la selección») pero nunca
  `.checked(selected)` (`src/panel_view.rs:496-528`).
- **Qué pasa:** el estado viaja en el texto de la etiqueta; al cambiar, el lector
  puede no anunciarlo. No hay estado pulsado formal.
- **Propuesta:** `.checked(selected)` (estado pulsado) manteniendo la etiqueta de
  acción, y comprobarlo en el árbol AccessKit.

---

## Galería (`src/gallery.rs`)

### H10 · Alta · Sospecha · Ventana `no_activate` sin ruta de activación: el teclado podría no entrar nunca

- **Evidencia:** `windows_options()` pide
  `.tool_window(true).skip_taskbar(true).no_activate(true)`
  (`src/gallery.rs:673-679`); `show_gallery()` (`src/ui.rs:1398-1425`) la
  muestra sin tocar el estilo extendido. Solo el panel tiene
  `set_panel_no_activate`/`activate_for_keyboard` (`src/ui.rs:1680-1702`).
- **Qué pasa:** si la ventana nunca se activa, todos sus controles enfocables
  (flechas, `Tab`, `Supr`, `Ctrl+A`…) no reciben teclado en uso real. Las pruebas
  headless con `Runtime` no lo detectan porque no pasan por Win32.
- **Propuesta:** armar la galería para teclado al mostrarla (misma puerta que el
  panel) o convertirla en ventana activable normal; verificar con teclado real.
  Mientras no se pruebe, no dar por buena la navegación por teclado de la
  galería.

### H11 · Media · Comprobado · `listbox` sin etiqueta accesible

- **Evidencia:** `role("listbox").multiselectable(true)` en
  `src/gallery.rs:1010-1022`, sin `.label(...)`; las opciones sí están
  etiquetadas (`:1047`).
- **Qué pasa:** el lector anuncia una lista sin nombre; con varias regiones en
  la ventana no se sabe qué lista es.
- **Propuesta:** `.label("Capturas del lote")` (o «Galería de capturas») y,
  opcionalmente, `position_in_set` en cada opción.

### H12 · Media · Comprobado · Tres paradas de Tab anidadas por tarjeta y atajos del padre sobre los hijos

- **Evidencia:** la opción es `focusable(true)` (`src/gallery.rs:1070`), el
  checkbox interno también (`:1152`) y el asa de arrastre también (`:1180`). La
  opción tiene `on_key` (`:1072,1191-1262`). Rune documenta que `on_key` corre
  también cuando un descendiente tiene el foco, antes de la activación por
  `Space`/`Return`.
- **Qué pasa:** cada tarjeta son tres paradas de tabulación. Con el foco en el
  checkbox, `Space` lo consume el `on_key` del padre (una vez, por suerte). Con
  el foco en «Exportar X como copia», `Space` o `Supr` también actúan sobre la
  selección de la tarjeta, no sobre la acción enfocada.
- **Propuesta:** una sola parada por tarjeta (la opción) con selección en
  `Space` y acciones en la barra; hacer `focusable(false)` el checkbox y el asa
  de arrastre (el arrastre es de puntero), o sacarlos del subárbol de la opción.
  Si se conservan, `on_card_key` debe ignorar el evento cuando el foco esté en un
  hijo.

### H13 · Media · Comprobado · Etiquetas de checkbox idénticas, sin el nombre de la captura

- **Evidencia:** `"Quitar esta captura de la selección"` /
  `"Seleccionar esta captura"` (`src/gallery.rs:1147-1151`), repetidas en cada
  tarjeta del lote.
- **Qué pasa:** al tabular por los checkboxes, el lector oye la misma etiqueta N
  veces; no se puede saber qué captura se selecciona.
- **Propuesta:** incluir `name` en la etiqueta (`Seleccionar {name}`) o eliminar
  el checkbox y anunciar el estado en la opción.

### H14 · Media · Comprobado · `Esc` se anuncia para dos acciones incompatibles

- **Evidencia:** la raíz limpia la selección si la hay y solo cierra la ventana
  si está vacía (`src/gallery.rs:749-755`). La barra rotula «Limpiar selección
  (Esc)» (`:913`) y «Cerrar galería (Esc)» (`:921`), y el botón de cabecera
  «Cerrar galería» (`:814`).
- **Qué pasa:** con selección, `Esc` no cierra la galería; sin selección, no
  limpia. Una de las dos etiquetas es falsa según el estado.
- **Propuesta:** una sola semántica y una sola etiqueta para `Esc` (por ejemplo
  `Esc` cierra siempre y `Retroceso` limpia), o etiquetas que digan el estado y
  botones de cierre que no prometan `Esc`.

### H15 · Baja · Sospecha · Etiqueta de la miniatura sin rol de imagen

- **Evidencia:** `art.label(format!("Miniatura PNG de {name}"))` sobre un `el()`
  sin rol (`src/gallery.rs:1112-1119,1138`).
- **Qué pasa:** sin rol `img`, el nombre puede no exponerse o duplicar el de la
  opción que ya contiene la miniatura.
- **Propuesta:** `.role("img")` si debe anunciarse, o quitar la etiqueta si es
  decorativa (la opción ya nombra la captura).

---

## Aviso (`src/toast.rs`)

### H16 · Media · Comprobado · Sin pausa, cierre ni ajuste de duración por teclado

- **Evidencia:** `AUTO_DISMISS_MS = 5_500` y `MESSAGE_DISMISS_MS = 2_800`
  (`src/toast.rs:108,126`). La vista no tiene `on_key`, controles enfocables ni
  botón (`:1426-1446`); la única pausa es el hover del puntero
  (`tick(delta, pointer_inside)`, `:661-686`). La ventana es `no_activate`
  (`:1161-1167`) y la prueba `:2484-2489` exige que no haya botones.
- **Qué pasa:** el aviso desaparece en 5,5 s (2,8 s el de texto) sin pausa,
  cierre ni ajuste por teclado (WCAG 2.2.1/2.2.2). Un usuario de lector o de
  teclado no puede leerlo a su ritmo.
- **Propuesta:** preferencia de duración o de desactivar avisos; pausa con
  hover **y** con foco; cierre alcanzable (aunque sea desde el panel/bandeja) o
  tarjeta persistente en sesión hasta descartarla; mínimo más largo para los
  mensajes de texto.

### H17 · Media · Comprobado · Toda captura se anuncia «Captura de pantalla», en español fijo

- **Evidencia:** `role("img").label("Captura de pantalla")` fijo para cualquier
  captura (`src/toast.rs:1356-1368`); no usa el nombre de archivo (la pila lo
  tiene en `Card::path`, `:205-210`) ni el idioma (el módulo no recibe
  `Language`).
- **Qué pasa:** para un lector todas las capturas son la misma «Captura de
  pantalla», incluso con la app en inglés; no se distingue la primera de la
  cuarta.
- **Propuesta:** recibir `Language` y etiquetar con nombre de archivo y
  dimensiones (`Captura 640×400: muestra-3.png`) con claves i18n; o marcar la
  tarjeta como decorativa y exponer un resumen de la pila.

### H18 · Baja · Sospecha · `status` con etiqueta y texto duplicados; anuncio no verificado

- **Evidencia:** `message_card_view` aplica `.role("status").label(message)` y
  además pinta un hijo `text(message)` (`src/toast.rs:1394-1402`); la ventana
  nunca se activa (`:1161-1167`).
- **Qué pasa:** el lector puede leer el mensaje dos veces (nombre y contenido)
  o ninguna, si una región viva en una ventana no activable no se anuncia.
- **Propuesta:** dejar solo el texto hijo (la región `status` toma su nombre del
  contenido) o solo la etiqueta; verificar con Narrator/NVDA.

---

## Lo que sí está bien (para no volver a tocarlo)

- **Ajustes:** navegación lateral con `checked(active)` (`settings_view.rs:2182`),
  interruptores con `checked(*on)` (`:2437`), botón deshabilitado con rol,
  etiqueta «no disponible» y `aria_disabled` sin foco (`:2428-2459`), popup
  `listbox` etiquetado (`:1996`) con opciones nombradas (`:1961`) y teclado
  `↑/↓/Enter/Esc` (`:2007-2034`).
- **Panel:** botones de icono, primario, chips y miniaturas con `role` + `label`
  (`panel_view.rs:45-164,348-433,485-555`); los deshabilitados conservan etiqueta
  y salen del orden de tabulación (`:72-73,111-112,371-372`); línea de estado
  `role("status")` (`:908-932`) con prueba (`:1689-1706`); indicador `+N` con
  etiqueta que cuenta las ocultas (`:807-814`).
- **Galería:** barra de acciones etiquetada y deshabilitados fuera del foco
  (`gallery.rs:934-968`); opciones con nombre, metadatos y estado
  (`:1034-1047`) y `checked(selected)` (`:1046`).
- **Aviso:** tarjetas con rol (`img`, `status`) y sin botones falsos
  (`toast.rs:1366,1394`).

## Cobertura de pruebas y huecos

- **Ajustes:** `switches_announce_checked_and_disabled_buttons_keep_role_and_label`
  (`settings_view.rs:4676-4742`) cubre interruptor y botón deshabilitado;
  `keyboard_moves_the_highlight_with_wrap_and_confirms` (`:4094-4147`) cubre las
  teclas del popup. Falta: `Tab` con el popup abierto, `active_descendant`,
  `has_popup`/`expanded`. `the_focused_row_is_the_one_that_activates`
  (`:4309-4320`) y `render_is_pure_and_covers_both_themes_languages_and_focus`
  (`:4611-4621`) fijan `focused_row` a mano: prueban el modelo, no el foco real.
- **Panel:** la línea de estado tiene prueba de rol (`panel_view.rs:1689-1706`) y
  las etiquetas de miniatura se prueban en ambos idiomas (`:1735-1780`). Falta el
  estado pulsado de chips y miniaturas.
- **Galería:** la prueba de render (`gallery.rs:1690-1756`) busca la tarjeta, el
  checkbox y el asa, pero no comprueba el nombre del `listbox`, el orden de
  tabulación ni la semántica de `Esc`; la de galería vacía (`:1914-1947`) sí
  comprueba que los botones sin uso no son enfocables.
- **Aviso:** `one_three_and_many_cards_render_only_the_preview_without_controls`
  (`toast.rs:2434-2492`) fija la etiqueta española (`:2464-2469`) y exige que no
  haya botones (`:2484-2489`): consagra las limitaciones H16/H17 en vez de
  vigilarlas. No hay prueba de duración, pausa o anuncio.

## Verificación propuesta (no ejecutada)

Con `LOCALAPPDATA` aislado para no tocar preferencias reales:

```powershell
$env:LOCALAPPDATA = Join-Path $env:TEMP "opencode\capturador-a11y"
cargo test --locked settings_view
cargo test --locked gallery
cargo test --locked panel_view
cargo test --locked toast
cargo run --locked
```

Manual con Narrator (`Win+Ctrl+Enter`) o NVDA, sin tocar el registro:

1. Ajustes → Apariencia → Tema: abrir con `Enter`, mover `↑/↓` y comprobar si el
   lector anuncia la opción **resaltada** (hoy, según el código, anuncia la
   persistida).
2. Con el popup abierto, pulsar `Tab` y luego `Enter`: comprobar si el foco está
   en una fila de detrás y si `Enter` confirma el popup (H1).
3. Panel: abrirlo con el atajo y comprobar si `Tab` llega sin clic de ratón (H7).
4. Galería: abrirla y comprobar si `Tab`/el lector llegan sin clic (H10).
5. Aviso: capturar, comprobar qué se anuncia y esperar 5,5 s (H16/H17).

## Límites

- Sin ejecución: nada de esto se probó en vivo; no se lanzó la app, ni `cargo`,
  ni un lector de pantalla, y no se midió contraste.
- Las conclusiones sobre `WS_EX_NOACTIVATE`, recepción real de teclado y anuncios
  del lector son **sospechas** hasta la prueba manual; las de estructura y
  atributos ausentes son **comprobadas** por lectura.
- Las propuestas usan solo la API pública de Rune (`active_descendant`,
  `has_popup`, `expanded`, `modal_tx`, `checked`, `focus_group`); no se propone
  parchear la dependencia.
- No se tocaron registro, preferencias reales ni archivos fuera de este informe.
