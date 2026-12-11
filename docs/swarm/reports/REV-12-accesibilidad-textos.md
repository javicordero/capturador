# REV-12 · Accesibilidad y textos

Revisión estática amplia de `i18n.rs`, `icons.rs`, `settings_texts.rs`, `view.rs`, `panel_view.rs`,
`settings_view.rs`, `settings.rs`, `panel_theme.rs` y `panel_activation.rs`.
Sin ejecutar `cargo test` en el turno de revisión (no se relanzó la línea base 731/0/3).
Contrastes calculados sobre el código, no medidos en pantalla. Se separan **comprobado** y **sospecha**.

## Fallos comprobados (código o cálculo)

**1. Importante · Interruptores sin estado accesible.** `settings_view.rs:3032` usa `role("switch")` pero
nunca llama a `.checked(on)`. Rune documenta (`el/a11y.rs`, `El::checked`) que `switch` comunica el
estado por `aria-checked`; sin él el lector anuncia el rótulo sin «activado/desactivado». La navegación
sí lo hace (`:2795`) y las opciones del popup también (`:2272`).
Arreglo: en la fila `Control::Toggle(on)`, añadir `.checked(*on)`.

**2. Importante · Botones deshabilitados sin rol ni etiqueta.** En `row_element`,
`interactive = spec.enabled && !Static`; `Row::button` pone `enabled=false`, así que la fila no recibe
`role`, `label` ni `focusable`. `a11y_label()` ya sabe decir «no disponible» (`settings.a11y.unavailable`)
pero nunca se conecta: un lector no distingue «Confirmar borrado: Borrar» de un texto.
Arreglo: conservar `role("button")` + `.aria_disabled(true)` + etiqueta «no disponible», sin enfocar.

**3. Importante · El panel no está traducido al inglés de verdad.** `settings.general.language` promete
«Cambia el idioma del panel» / «Changes the panel language», pero los mensajes salen de `ui.rs` en español
fijo: `ui.rs:593, 742, 782, 1206, 1686, 1700, 1715, 2401, 2421, 2435` («Sesión iniciada», «Lote vacío…»,
«No se pudo copiar…»). `panel_view.rs` pinta `s.message` sin traducir. Avisos de Ajustes igual:
`settings.rs:759, 768, 905, 918, 929, 957, 998, 1944`. La prueba de paridad ES/EN
(`every_visible_text_is_translated_in_both_languages`) usa el estado por defecto sin avisos y no los cubre.

**4. Importante · Banda Impr Pant y OCR en español con idioma EN.** En `panel_view.rs`, `tr_or` y las
constantes `KEY_FIX`, `KEY_FIX_HELP`, `KEY_WHY`, `KEY_POLICY` más los tooltips `action.ocr`,
`action.ocr_busy` y `action.copy_ocr` no existen en `i18n.rs`; el propio comentario admite que se usa el
texto español de respaldo. Inventario confirmado: esas 7 claves faltan del catálogo de 84.
Arreglo: añadirlas a `LABELS` en ES/EN con prueba.

**5. Importante · Contraste WCAG insuficiente (calculado sobre `panel_theme.rs`).**
Fórmula reproducible: canales sRGB lineales, `L=0.2126R+0.7152G+0.0722B`, `ratio=(Lmax+0.05)/(Lmin+0.05)`.
- Blanco sobre acento oscuro `#367EEE` = **3.91:1**; sobre acento hover = **3.39:1**. Los textos de botón
  (10,5–12,5 pt) no son «texto grande»: incumplen 4.5. La prueba `accent_is_readable_over_on_accent`
  solo exige ≥3.0.
- Título de tarjeta `text_tertiary` sobre `card_fill` = **2.29:1** (oscuro) y **3.48:1** (claro).
  `card_fill = mix(surface, on_accent, 0.05)` interpola en espacio lineal: un 5 % de blanco dispara la
  luminancia. Pie de la barra lateral: 2.89 / 3.36.
- Texto acento sobre tinte acento: 2.73 (badge sesión, 0.16), 2.85 (botón, 0.14), 3.28 (contador HUD, 0.12) en oscuro.
- `danger` sobre `danger.alpha(0.12)`: 3.42 oscuro / 4.41 claro.
- Anillo de foco claro sobre ventana/tarjeta = **2.41 / 2.37** (<3 del indicador de foco); oscuro 6.83 / 3.44.
- `success` como texto en claro: 3.61–3.77 (`toast.rs:996`).
- Track apagado del interruptor frente a la tarjeta: 1.17 / 1.34 (el estado apagado apenas se distingue).
Las pruebas de `panel_theme` solo miden `text`/`text_secondary` sobre `window_opaque` y `surface`: pasan
mientras todo lo anterior falla.

**6. Importante · Llaves de teclado solo tras clic de ratón.** `panel_activation.rs` regla 2: «Only a
deliberate primary click inside the panel arms the keyboard»; la ventana se crea con `no_activate(true)`
(`ui.rs:74`). Un usuario solo-teclado no puede enfocar los controles del panel; los atajos globales cubren
capturar/sesión/guardar, no limpiar lote, fijar, combinar, galería ni historial.
Comprobado en código, no en suite.

**7. Menor · Textos que prometen lo que la vista no hace.**
- `settings.files.template` («Enter o salir del campo aplica la plantilla») y `settings.files.apply_template`
  («Guarda la plantilla del campo de texto»): en la vista actual «plantilla» es `Control::Static`; el
  `text_input` solo existe en la vista antigua (`settings.rs:2635-2642`), que ya no se monta en `spec()`.
- `settings.notice.capture_cancelled` promete que «perder el foco» cancela la captura; `settings_view` no
  tiene `on_focus_change` (el de `settings.rs:2458` es de la vista antigua). Solo Esc cancela.

**8. Menor · Etiqueta accesible de miniatura sin traducir.** `panel_view.rs`:
`format!("Quitar {name} de la selección")` / `format!("Seleccionar {name}")` se emiten igual en EN.

## Sospechas (sin confirmar)

- **Popup de elección:** `role("listbox")` con opciones `role("option")` no enfocables y sin
  `aria-activedescendant`; el resaltado quizá no se anuncie. Las teclas sí funcionan porque `key_layer`
  enruta antes que el foco (documentado en Rune). Tab puede mover el foco detrás del scrim mientras sigue
  abierto; Enter/Esc siguen consumidos por la capa.
- `settings.appearance.contrast` («el anillo de foco sigue al sistema») frente a
  `cx.focus_ring(... palette.focus)` (`settings_view.rs:2684`): el anillo es del tema, no del sistema.
- **175 %:** Rune maqueta en puntos y `Look::in_points` usa `Metrics::new(1.0)`, así que el layout lógico no
  cambia; las pruebas con `for_theme(..., 1.75)` escalan métricas pero no tamaños de fuente y no reproducen
  el DPI real. La ventana de Ajustes (800×640 pt; mínimo 640×480) mide 1400×1120 px a 175 %: puede no caber
  en 1080p. Solo comprobable en pantalla.
- Borde `border` frente a superficie = 1.68 / 1.29: si es la única frontera de chips/campos incumpliría
  1.4.11; con texto visible es decorativo.
- Línea de estado del panel sin `role("status")`/región viva: el cambio no se anunciaría.
- `description_static("Fila de Ajustes")` en cada fila: ruido redundante para el lector.

## Lo que sí está bien

`icons.rs` cubre 28 iconos con prueba de tinta real a 16/20/22 px; no hay trampas de tabulación
detectadas (filas informativas no enfocables, selector de carpeta con `modal_tx`, popup con Enter/Esc
documentados); `settings_texts` tiene paridad ES/EN y ninguna etiqueta/pista técnica; la navegación usa
`checked`; las opciones del popup marcan la elegida.

## Comprobable en suite vs solo pantalla

- **Suite:** roles/etiquetas vía `ElementInfo` (role, label, help, description, focusable), orden de foco,
  recorte del popup a escalas, paridad de textos del modelo. **No** puede verse `checked` (ElementInfo no
  lo expone), ni el árbol AccessKit real, ni contraste (salvo cálculo en prueba), ni DPI real.
- **Solo pantalla:** contraste percibido, anillo de foco a 175 %, anuncios del lector, truncados reales.

## Arreglos propuestos

1. `settings_view`: `.checked(on)` en `switch`; `role("button")` + `aria_disabled` en botones apagados.
2. `panel_theme`: subir contraste del acento (o texto oscuro sobre acento), corregir `card_fill` (mezcla en
   sRGB o cantidad ~0.005), oscurecer el foco claro y el `danger` sobre tinte.
3. i18n: añadir las 7 claves de panel/OCR y traducir `ui.rs`/avisos de `settings.rs`; mientras no se haga,
   cambiar la pista de idioma para no prometer el panel completo.
4. `panel_view`: traducir la etiqueta de miniatura; `role("status")`; etiqueta del indicador `+N`.
5. `settings_texts`: corregir plantilla y captura cancelada, o restaurar el campo de texto.
6. Decidir el acceso por teclado al panel (atajo que lo abra armado o entrada desde bandeja).

## No realizado

No se escribió el informe en el turno de revisión (límite de pasos), no se ejecutaron pruebas focalizadas
ni validación en pantalla/lector. Recomendación: `cargo test --locked settings_view::` y `panel_theme::`
para confirmar la línea base, y aplicar los arreglos tras consolidar.
