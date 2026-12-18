# REV-08 — Revisión a fondo de Ajustes (solo lectura)

**Estado:** revisión estática de `settings.rs`, `settings_view.rs`, `settings_texts.rs`,
`i18n.rs`, `folder_picker.rs` y su integración en `ui.rs`. **Sin `cargo` en este turno**: la línea
base (731/0/3 y 768/0/4) se da por verificada; los hallazgos se demuestran por código, constantes y
semántica de Rune (rev `a32440d`, leída en el checkout de Cargo). No se tocó producción.

## Fallos comprobados

### Importantes

1. **La plantilla de nombre ya no se puede editar en Ajustes.** «fallo comprobado»
   `settings_view.rs:1814-1831`: la fila «plantilla» es `Control::Static` con `template_draft()`
   y «Aplicar plantilla» despacha ese mismo borrador; `Control` no tiene variante de texto
   (`:288-313`) y no hay `text_input` en la vista viva (`rg text_input src` → solo
   `settings.rs:2635`, vista muerta, y otras ventanas). `dispatch` descarta
   `SetAutosaveTemplate` si el valor no cambió (`settings.rs:923-934`): el botón no hace nada y el
   detalle promete «Enter o salir del campo aplica la plantilla» sin campo. Arreglo: fila de
   edición enlazada a `Settings::template_edit` (estado y `commit_template_edit` ya existen) o
   retirar botón y texto.
2. **Se ignora la política de equipo que bloquea Impr Pant.** «fallo comprobado»
   `ui.rs:683-686` publica la política (`set_printscreen_policy_blocked`); `settings.rs:666-671`
   (`printscreen_phase`) la convierte en `Blocked`; pero `settings_view.rs:1609-1710`
   (`capture_cards`) solo usa `status.printscreen_summary`. En un equipo bloqueado se ve p. ej.
   «Windows usa Recortes» con «Usar con Impr Pant» habilitado; pulsarlo solo deja un aviso
   (`ui.rs:1962-1966`). La vista vieja tenía fila de política (`settings.rs:1245`) y el panel
   deshabilita el arreglo (`panel_view.rs:252-290`). Arreglo: usar `s.printscreen_phase()` para
   estado y botón (en `Blocked`: texto de política, botón deshabilitado y, si se quiere, atajo
   alternativo), con una sola fila.
3. **Avisos y estados del anfitrión siguen en español con la UI en inglés.** «fallo comprobado»
   `settings.rs:759,768,905,918,929,957,998,1944,2184,2551` construye `Notice` en español y
   `settings_view.rs:3403` lo pinta tal cual; el catálogo ya tiene `settings.notice.*` ES/EN sin
   usar. También quedan en español los errores del selector (`folder_picker.rs`, mostrados en
   `settings_view.rs:2517,2640`), `autosave_notice`, `history_notice` y
   `printscreen_notice/status` del anfitrión, y fragmentos del estado de atajos (la propia prueba
   fija «atajo ocupado» en EN). CAP-5 lo documentó como pendiente. Arreglo: `Notice` con clave +
   argumentos (o traducir en la vista con `Lang`), estados del host estructurados o traducidos allí,
   y mensajes del selector en su modelo.
4. **Contraste insuficiente en el tema oscuro.** «fallo comprobado» (cálculo WCAG sobre las
   constantes, mismo método que las pruebas de `panel_theme`): `card_fill` mezcla 5 % de blanco
   en espacio lineal (`settings_view.rs:966`, aplicado en `:2918`) y deja la tarjeta ≈`#47484d`
   sobre superficie `#1e222c`. `text_tertiary` (títulos de tarjeta 11 px `:2929-2930`, pie de
   versión `:2744,2753`) da **2,29:1** en tarjeta y **2,89:1** en barra lateral; `text_secondary`
   **4,27:1** (las 3 pistas); etiqueta de botón activo (acento sobre acento al 14 %, `:3304-3318`)
   **1,97:1** (peligro **2,31:1**). `text_tertiary` ya da 4,00:1 sobre superficie oscura
   (`panel_theme.rs:180`) y 3,46:1 en clara (`:208`); la prueba de paleta no lo cubre. Arreglo:
   `surface_hover` o token elevado en vez de mezclar blanco lineal; `text_tertiary` solo
   decorativo, títulos/metas en `text_secondary` y botones con fondo sólido de acento + `on_accent`.
5. **La fila de estado de atajos no aparece si Windows rechaza sin conflicto local.** «fallo
   comprobado (límite del contrato)» `settings_view.rs:1564-1571` decide solo con campos vacíos o
   `find_conflicts`; `RuntimeStatus` no lleva el fallo del registro real y un rechazo por otra
   aplicación no se ve en General ni en Atajos. TXT-02 lo dejó documentado. Arreglo: booleano
   `hotkey_registration_failed` en `RuntimeStatus` calculado en `ui.rs` desde
   `Registration::Refused` y usado por `shortcut_needs_attention`.

### Menores

6. **Título de ventana sin traducir.** «fallo comprobado» `settings.rs:2152` fija «Ajustes de
   Capturador» (la prueba en `:4019`); con EN el interior dice «Settings» y la barra sigue en
   español. Arreglo: título desde el idioma activo.
7. **La nota promete Ctrl+Alt+X aunque no esté registrado.** «fallo comprobado»
   `settings_view.rs:1691-1692`, mientras `printscreen.rs:212-220` es explícito: es una
   alternativa a asignar y no hay garantía. Solo `use_alternate_capture_shortcut` lo asigna
   (`ui.rs:2088`) y ninguna fila emite ya esa acción (`settings_view.rs:3557-3565`). Arreglo:
   condicionar la nota a que `prefs.hotkeys.capture` sea Ctrl+Alt+X o redactarla como sugerencia.
8. **Los chips de atajo no parsean el código canónico.** «fallo comprobado»
   `settings_view.rs:3437-3445` parte solo por `+`; tras capturar, `ctrl+printscreen` se pinta
   «ctrl»/«printscreen» en minúsculas, mientras la vista vieja intentaba `Chord::parse` +
   `keycaps_on` (`settings.rs`, `keycaps`). Arreglo: reutilizar el parseo de la vista vieja.
9. **Tab puede dejar el desplegable abierto flotando.** «sospecha razonada»
   `settings_view.rs:2323-2347`: `key_layer` consume ↑/↓/Enter/Esc pero devuelve `false` para
   Tab, que mueve el foco, y `open_choice` no se cierra al perder foco (no hay
   `on_focus_change`). Arreglo: cerrar al cambiar el foco o consumir Tab.
10. **El interruptor de autoguardado puede no responder.** «fallo comprobado en el camino»
    `settings_view.rs:1806-1811` lo pinta según `status.autosave_destination`, pero
    `settings.rs:901-913` decide con `prefs.autosave_folder`: si la carpeta guardada es inválida
    (autosave `None`, preferencia `Some`, `ui.rs:550-562`), pulsar «on» no emite ni avisa.
    Arreglo: misma fuente en ambos lados y avisar o reabrir el selector.
11. **Etiquetas truncadas en la anchura mínima.** «sospecha» a 640 pt (`min_size`,
    `settings.rs:2139`): `row_inner_width` da 345 pt; con un valor estático largo (plantilla por
    defecto) la columna de etiqueta baja de `MIN_LABEL_WIDTH` 140 y se corta sin tooltip del texto
    completo (`settings_view.rs:3076-3087`); el mínimo solo se comprueba a 800 en prueba.
    Arreglo: garantizar el mínimo en el layout o añadir `help(label)`.
12. **El aviso visible se recorta a 2 líneas sin tooltip.** «sospecha»
    `settings_view.rs:3403-3440` (`max_lines(2).truncate()`): un conflicto o error largo pierde
    texto sin forma de leerlo entero.
13. **Catálogos ES/EN duplicados y convenciones distintas.** «menor» `i18n.rs` y
    `settings_texts.rs` comparten `settings.section.*` y `settings.title` con valores distintos
    («Configuración» frente a «Ajustes») y nombran idiomas con exonimia («Inglés»/«Spanish») frente
    a los endónimos de Ajustes («Español»/«English»). No falla hoy; es riesgo de divergencia.

## Sospechas pendientes de medir
- La captura de atajo no se cancela al perder el foco en la vista nueva (la vieja usaba
  `on_focus_change`, `settings.rs:2458`), aunque no encontré un camino reproducible para perder
  foco sin que otra acción cancele: Tab se consume como combinación («tab») en `row_key_event`.
- Apertura del popup hacia arriba en ventana pequeña y orden real de Tab: solo validación manual
  (ya anotado en DROP-01).

## Verificado correcto
- Hover: cero `hover_fill` en producción (`rg hover` solo en prueba); filas y navegación
  conservan relleno con puntero (prueba headless).
- Pistas: exactamente las 3 de `VISIBLE_HINTS` (`settings_view.rs:1085`), cada una con un dato
  que el valor no muestra; el resto solo en tooltip.
- Filas informativas sin foco/Tab (prueba por sección) y ↑/↓ a la interactiva más cercana saltando
  estáticas/deshabilitadas (`nearest_interactive_row`).
- Elecciones: activar abre el desplegable (nunca cicla), ←/→ no cambian valor, ↑/↓ con vuelta,
  Enter confirma, Esc cierra sin emitir. `key_layer` consume antes que la fila y `on_escape`
  antes que la ventana (Rune `focus.rs:828-836` y `859-868`); `window_key` guarda el orden
  selector → popup → captura → restablecer (`settings.rs:2160-2195`).
- Impr Pant: una sola fila más nota de una línea; cuatro estados cortos bilingües; prioridad de la
  nota probada.
- Selector de carpeta: `modal_tx(true)` cierra con Esc y clic fuera (Rune `focus.rs:817-820`);
  elegir valida y cancelar no cambia nada.
- Paridad del catálogo: pruebas de paridad de `settings_texts` y de la vista (salvo los puntos 3 y
  6); interruptor con knob a la derecha cuando está activo en ambos temas y escalas.
- Sin `unwrap`/`expect`/`panic!` en el código de producción de `settings_view.rs`.

## Pendiente
- Validación manual del usuario: política real de Impr Pant, popup arriba, interacción real y DPI 175 %.
- No se ejecutó `cargo` en este turno (revisión estática); la línea base sigue siendo la del encargo.
