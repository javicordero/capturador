# FULL-15 · Ajustes (revisión de solo lectura)

Fecha: 2026-12-09 · Proyecto: Capturador (Rust 2024, Windows, GUI Rune)

**Alcance:** `src/settings.rs`, `src/settings_view.rs` y `src/settings_texts.rs`; contexto de `docs/`, `packaging/` e informes SETTINGS-SLIM-01, FOCUS-STYLE-01 y SET-PRINTSCREEN-OUT-01.

**Método:** lectura estática. **No** se ejecutó `cargo`, ni pruebas, ni la app; no se tocó el registro real ni preferencias reales. Cuando se cita una prueba es la escrita en el código, no una ejecución: no hay línea base nueva en este turno.

---

## Resumen

| ID | Tipo | Sev. | Hallazgo |
|---|---|---|---|
| A1 | Comprobado | Media | «Restablecer valores» reinicia más de lo anunciado y borra el respaldo de Impr Pant |
| A2 | Comprobado | Baja | `Settings::select` no canonicaliza alias; `show_section` sí, con contenido y avisos distintos |
| A3 | Comprobado | Baja | El modelo de respaldo de `settings.rs` conserva filas solo informativas y apartados alias con contenido propio |
| A4 | Comprobado | Media | Un rechazo de atajo sin conflicto local no se muestra en Ajustes |
| B1 | Comprobado | Media | Los avisos de `settings.rs` se pintan en español aunque la UI esté en inglés |
| B2 | Comprobado | Baja | En inglés sobreviven frases de la app («atajo ocupado») y la prueba lo fija |
| B3 | Comprobado | Baja | Los chips de atajo no parsean el código canónico ni localizan las etiquetas heredadas |
| B4 | Comprobado | Baja | `i18n.rs` y `settings_texts.rs` duplican claves `settings.*` con valores divergentes |
| C1 | Sospecha | Baja | Tab/perder foco deja el desplegable de elección abierto |
| C2 | Sospecha | Baja | El texto de captura de atajo no limita a una línea: puede envolver o desbordar |
| C3 | Sospecha | Baja | La barra de aviso recorta a 2 líneas sin tooltip |
| C4 | Comprobado (aritmética) | Baja | A 640 pt el presupuesto de etiqueta baja de `MIN_LABEL_WIDTH`; la prueba solo mide 800 |
| C5 | Sospecha | Baja | El listbox del popup no anuncia la opción resaltada; el aviso no es live region |
| P1 | Comprobado | Baja | La cobertura de acciones es agregada, no por fila, y cuenta filas deshabilitadas |
| P2 | Comprobado | Baja | `ActionClass::ALL` es manual; una variante nueva podría quedar fuera de la cobertura |
| P3 | Comprobado | Baja | No hay prueba de teclado de filas en runtime (`row_key_event` no se prueba) |
| P4 | Comprobado | Baja | La prueba de paridad solo usa el estado por defecto (sin avisos): no detecta B1 |
| P5 | Comprobado | Baja | La prueba del scrim no demuestra que el scrim cierre: no comprueba que el apartado no cambie |
| P6 | Comprobado | Baja | La prueba de restablecer no fija auto-ocultar, retención ni respaldo de Impr Pant |
| D1 | Comprobado | Media | `docs/ajustes.md` describe siete apartados y filas ya retiradas |
| D2 | Comprobado | Baja | `docs/pruebas.md` remite a controles de Impr Pant retirados de Ajustes |
| D3 | Comprobado | Baja | `packaging/capturador.iss:153` promete revertir Impr Pant desde Ajustes |
| D4 | Comprobado | Baja | Deriva menor en comentarios y documentación de contrato |

---

## 1. Verificado correcto (por lectura)

- **Cuatro apartados y alias.** `Section::ALL` tiene exactamente General, Apariencia, Capturas y Archivos (`settings.rs:118-123`); los alias se resuelven con `canonical()` (`settings.rs:126-133`) y el modelo declarativo canonicaliza antes de decidir (`settings_view.rs:1727-1734`). La prueba de igualdad entre alias y apartado real está escrita en `settings_view.rs:3020-3032`.
- **Solo filas con control interactivo en la vista real.** Las 16 filas fijas del modelo declarativo (4 de General, 1 de Apariencia, 4 de Capturas, 7 de Archivos) tienen `Choice`, `Toggle`, `Button` o `Hotkey`; ninguna queda en `Control::Static`. El pie está vacío (`settings_view.rs:1739`) y la prueba `no_section_or_row_without_an_interactive_control_comes_back` (`settings_view.rs:4780-4813`) lo comprueba en los dos idiomas. Las notas de tarjeta no son filas (`Card::note`, `settings_view.rs:496-499`).
- **Acciones por fila (revisión manual).** Cada fila mapea a una acción coherente: idioma/tema/retención → `Choice` con `SetLanguage`/`SetTheme`/`SetHistoryRetention`; inicio con Windows y auto-ocultar → `Toggle` con `SetStartup`/`SetAutoHidePanel`; restablecer/actualizar/vista previa/confirmar → `Button`; los cuatro atajos → `BeginHotkey` → `SetHotkey`. La prueba de cobertura (`settings_view.rs:2940-2984`) exige las 10 clases con fila y declara las 4 del anfitrión (`Close`, `UseCapturadorForPrintScreen`, `RevertPrintScreen`, `UseAlternateCaptureShortcut`) como `HOST_ONLY`.
- **Navegación y teclado.** Barra lateral con ↑/↓ envolventes, Inicio/Fin y Enter (`settings_view.rs:2192-2225`); filas con ↑/↓ a la fila interactiva más cercana, Enter/Espacio para activar, ←/→ solo para interruptores, Esc para captura/restablecer (`settings_view.rs:2357-2373`, `2522-2600`); elecciones que se abren con Enter/clic y nunca ciclan, con ↑/↓ envolventes, Enter para confirmar y Esc para cerrar en el popup (`settings_view.rs:2007-2034`); capas de Esc: popup → captura → restablecer → cerrar (`settings_view.rs:1953-1978` y `2337-2345`). Un botón deshabilitado conserva rol y etiqueta «no disponible» pero no es enfocable (`settings_view.rs:2428-2459`, prueba `4677-4742`).
- **Paridad ES/EN del catálogo.** 47 claves con etiqueta y detalle en ambos idiomas, pista vacía en ambos o en ninguno, orden y unicidad (`settings_texts.rs:676-703`, `782-850`); etiquetas ≤ 28 y pistas ≤ 64 (`705-747`). La vista usa el catálogo en las dos lenguas y traduce opciones de tema, idioma y retención; las pruebas de paridad y retraducción en caliente están en `settings_view.rs:3301-3354` y `3377-3446`.
- **Foco por relleno, sin contorno.** La vista no fija `cx.focus_ring` (`settings_view.rs:1880-1882`); la barra lateral y las filas usan `focus_fill(...)` + `no_focus_ring()` (`2184-2187`, `2444-2446`), con `Palette::focus_fill` opaco (`panel_theme.rs:148`, `202`, `236`). La prueba headless comprueba relleno redondeado de 7 pt, sin borde y sin instancia de anillo (`settings_view.rs:4499-4575`) y el contraste ≥ 3:1 en ambos temas (`4580-4608`).
- **Retirada de Impr Pant de Ajustes.** Ninguna fila emite ya las acciones de Impr Pant; no hay tarjeta `printscreen` ni claves de catálogo; el contrato del anfitrión se conserva con `#[allow(dead_code)]` (`settings.rs:324-340`, `409-448`; `settings_view.rs:3051-3084`). Es coherente con SET-PRINTSCREEN-OUT-01.

---

## 2. Hallazgos

### A1 · «Restablecer valores» reinicia más de lo anunciado y borra el respaldo de Impr Pant

- **Dónde:** `src/settings.rs:889` (`self.prefs = Preferences::default()`), `src/ui.rs:3037` (`Action::ResetDefaults => *prefs = Preferences::default()`), `src/preferences.rs:458-472`.
- **Evidencia:** la acción se documenta como «Volver a tema oscuro, español y atajos predeterminados» (`settings.rs:310-312`), la fila dice «Vuelve a tema oscuro, español y atajos originales. No toca capturas ni archivos.» (`settings.rs:1003-1005`) y el catálogo «No borra capturas, archivos, historial ni preferencias de Windows» (`settings_texts.rs:201-202`). Pero `Preferences::default()` también pone `auto_hide_panel: false`, `history_retention: HistoryRetention::default()` y limpia `printscreen_previous`, `printscreen_was_present`, `printscreen_backup_active`, `printscreen_changed_at` y `printscreen_last_change` (`preferences.rs:466-470`). El anfitrión guarda ese `updated` en disco (`ui.rs:3225`) y el respaldo es lo que usa la reversión del ajuste de Impr Pant (`ui.rs:2234-2259`, `preferences.rs:482-506`). Tras restablecer, la app pierde el valor anterior de `PrintScreenKeyForSnippingEnabled` aunque el registro siga cambiado.
- **Tipo:** Comprobado (por código; no ejecutado).
- **Severidad:** Media.
- **Propuesta:** decidir el alcance y hacerlo explícito. Si el reinicio es total, actualizar la acción, la fila, el catálogo y la guía para decir que también reinicia auto-ocultar y retención; en cualquier caso, **preservar los campos `printscreen_*`** al restablecer (o bloquear el reinicio mientras `printscreen_backup_active` sea `true`), en `settings.rs` y en `ui.rs`. Añadir una prueba con auto-ocultar activo, retención distinta y respaldo de Impr Pant activo.

### A2 · `Settings::select` no canonicaliza alias; `show_section` sí

- **Dónde:** `src/settings.rs:707-717` (`select`) frente a `603-612` (`show_section`).
- **Evidencia:** `show_section` hace `let section = section.canonical()` (`604`), pero `select` guarda el valor tal cual (`711`). Así, `select(Section::Historial)` deja `self.section = Historial` y `rows()` entra en la rama propia de Historial (`1140-1295`); `show_section(Section::Historial)` resuelve a Archivos y `rows()` pinta `carpeta` (`1129-1139`). Con `select(Historial)` la barra lateral compara `s.section == section` y no marca ninguna entrada de `Section::ALL` (`settings_view.rs:2153`, `2182`). Además `select` recompone `conflict_notice` (`716`) y `show_section` limpia el aviso (`607`), y `show_section` no desarma `reset_armed` (`603-612`) mientras `select` sí (`713`).
- **Tipo:** Comprobado.
- **Severidad:** Baja (hoy el anfitrión usa `show_section`, `ui.rs:3413`; las pruebas usan `select` con alias).
- **Propuesta:** canonicalizar al inicio de `select` (y de cualquier API pública que acepte `Section`), unificar el reinicio de estado transitorio entre `select` y `show_section`, y eliminar las ramas de alias de `rows()` o documentar que solo se llega a ellas por asignación directa del campo.

### A3 · El modelo de respaldo de `settings.rs` conserva filas solo informativas y alias con contenido propio

- **Dónde:** `src/settings.rs:935-1316`. Casos concretos: General con `atajos-estado` y `alcance` (`985-1028`); Apariencia con `contraste` y `predeterminado` (`1051-1071`); Capturas solo con `modos`, `formato` y `exclusion` (`1100-1128`); Archivos solo con `carpeta` (`1129-1139`); Historial (`1140-1295`) y Privacidad (`1296-1315`) con filas propias.
- **Evidencia:** `Section` documenta que los alias «nunca se pintan por separado» (`settings.rs:90-96`), pero `rows()` les da contenido distinto del canónico. Capturas y Archivos quedan sin ninguna fila interactiva, en contradicción con el invariante que SETTINGS-SLIM-01 fijó para la vista real. `spec()` monta `settings_view` (`settings.rs:1930-1951`), así que hoy es una vista de respaldo usada solo por pruebas (`view`, `settings.rs:1861-1886`), pero sigue siendo pública y `Settings::rows()` sigue siendo el modelo de referencia de muchas pruebas.
- **Tipo:** Comprobado.
- **Severidad:** Baja (camino muerto en producción; ya anotado como pendiente en SETTINGS-SLIM-01 §8).
- **Propuesta:** retirar el modelo/vista de respaldo o alinearlo al contrato de 4 apartados (canonicalizar `rows()` y dejar solo filas con control). Mientras exista, aplicar también a él la prueba de «ninguna fila estática / ningún apartado vacío» para que no vuelva a divergir.

### A4 · Un rechazo de atajo sin conflicto local no se muestra en Ajustes

- **Dónde:** `src/settings_view.rs:1553-1559` (`shortcut_needs_attention`), `1585-1595` (nota), `src/settings.rs:369-407` (`RuntimeStatus`).
- **Evidencia:** la nota de estado solo se pinta si algún atajo está vacío o `find_conflicts` detecta un duplicado local. Si Windows rechaza un atajo porque lo usa otra aplicación y las preferencias no tienen duplicados ni vacíos, `hotkey_status` contiene el rechazo pero la vista no pinta nada. `RuntimeStatus` no tiene un booleano de fallo de registro que la vista pueda consultar sin interpretar el texto. Es el mismo límite que dejó anotado REV-08 (#5) y sigue vigente.
- **Tipo:** Comprobado.
- **Severidad:** Media (el usuario no ve por qué su atajo no funciona).
- **Propuesta:** añadir a `RuntimeStatus` un campo calculado por `ui.rs` desde `Registration::Refused` (por ejemplo `hotkey_registration_failed: bool`) y usarlo en `shortcut_needs_attention`; prueba con preferencias sin conflicto y estado rechazado → debe aparecer la nota.

### B1 · Avisos en español con la UI en inglés

- **Dónde:** `src/settings.rs:728-731`, `737`, `843-846`, `870-872`, `900-903`, `1738-1747`, `2340-2341`; se pintan en `src/settings_view.rs:2722-2724` y `2824-2855`.
- **Evidencia:** `Notice` guarda un `String` ya escrito en español, independiente de `prefs.language`. Con la app en inglés se ven, por ejemplo, «Pulsa la combinación para «Capturar». Esc cancela.», «Cambio de atajo cancelado.», «El atajo no puede quedar vacío; se conserva el anterior.», «Restablecer valores: confirma con otra pulsación o Enter.», «Valores predeterminados restablecidos: tema oscuro, español y atajos originales.» y «Atajo repetido: «…» está en «…» y en «…»…». El catálogo ya tiene `settings.notice.*` y `settings.status.*` ES/EN (`settings_texts.rs:331-401`, `466-509`) pero el código solo los usa en pruebas.
- **Tipo:** Comprobado (el literal no depende del idioma; el efecto en pantalla es directo).
- **Severidad:** Media.
- **Propuesta:** llevar `Notice` a una forma estructurada (clave + argumentos) y resolverla en la vista con `Lang`, o construirla en `settings.rs` pasando por `settings_texts` con el idioma activo. Mientras no se haga, la prueba de paridad de la vista no cubre avisos (ver P4).

### B2 · En inglés sobreviven frases de la app («atajo ocupado») y la prueba lo fija

- **Dónde:** `src/settings_view.rs:1218-1235` (`failure_summaries_text`), `3501-3538` (prueba), `src/ui.rs:4799`, `4855`, `src/hotkeys.rs:1999`.
- **Evidencia:** la traducción del estado de atajos sustituye «no registrado» y la salida fija, pero deja «atajo ocupado» tal cual; la prueba espera literalmente `"… Capture (Impr Pant): not registered; atajo ocupado Save capture or batch …"` (`settings_view.rs:3535-3538`). «atajo ocupado» no es un mensaje de Windows: lo compone la propia app (`ui.rs:4799`/`4855`, `hotkeys.rs:1999`), así que es texto traducible, no dato.
- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Propuesta:** traducir también los estados conocidos de la app (`atajo ocupado`, `no registrado`, etc.) dejando como datos la combinación y el texto de Windows, o exponer estados estructurados desde `ui.rs`/`hotkeys.rs`. Actualizar la prueba para que no codifique la mezcla de idiomas.

### B3 · Los chips de atajo no parsean el código canónico ni localizan las etiquetas heredadas

- **Dónde:** `src/settings_view.rs:2858-2869`; comparar con `src/settings.rs:1818-1832`; valores por defecto en `src/preferences.rs:199-205`.
- **Evidencia:** la vista real parte el valor por `+` y muestra los trozos tal cual. Tras capturar, el valor canónico `ctrl+printscreen` se pinta como «ctrl»/«printscreen» en minúsculas; la vista de respaldo intenta `Chord::parse` + `keycaps_on(KeyPlatform::current())`, que produce teclas capitalizadas y localizadas. Los valores por defecto guardados son etiquetas en español (`Impr Pant`, `Ctrl+Mayús+Impr Pant`): en inglés se siguen viendo en español (la única traducción es la del valor vacío, `settings_view.rs:2859-2861`).
- **Tipo:** Comprobado.
- **Severidad:** Baja (cosmético/paridad).
- **Propuesta:** reutilizar el parseo de `settings.rs` para los códigos canónicos y mapear las etiquetas heredadas en español a su equivalente del idioma activo (o guardar valores canónicos y mostrar siempre desde `Chord`). Añadir una prueba ES/EN de los chips.

### B4 · `i18n.rs` y `settings_texts.rs` duplican claves `settings.*` con valores divergentes

- **Dónde:** `src/i18n.rs:688-727` frente a `src/settings_texts.rs:286-329`, `430-464`, `519-527`.
- **Evidencia:** ambas tablas definen `settings.hotkeys.capture`, `append`, `session_toggle`, `settings.section.*` y `settings.title`; ya discrepan: `settings.title` es «Configuración» en `i18n` y «Ajustes» en `settings_texts`; `settings.hotkeys.append` es «Capturar y añadir al lote» frente a «Capturar y añadir». No falla hoy porque cada ventana usa una fuente distinta, pero es una divergencia silenciosa.
- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Propuesta:** dejar una sola fuente para esas claves (que `i18n` delegue en `settings_texts` o al revés) y añadir una prueba que compare las claves compartidas.

### C1 · Tab/perder foco deja el desplegable de elección abierto

- **Dónde:** `src/settings_view.rs:2007-2034` (`key_layer` del popup), `1920-2038` (sin `on_focus_change`), `src/settings.rs:825-910` (`dispatch` no cierra `open_choice`).
- **Evidencia:** el popup consume ↑/↓, Enter y Esc, pero Tab cae en `_ => false` (`2032`), mueve el foco y no hay ningún manejador que cierre `open_choice` al perder el foco; `open_choice` solo se limpia al cambiar de apartado (`settings.rs:603-612`, `707-717`) o al elegir. Queda un popup flotante (con su scrim) sobre otra fila enfocada. Es una sospecha de interacción: habría que confirmar el orden real de Tab y `key_layer` en Rune.
- **Tipo:** Sospecha.
- **Severidad:** Baja.
- **Propuesta:** cerrar `open_choice` con `on_focus_change` del popup/fila, o tratar Tab como cierre en `key_layer`. Añadir una prueba de runtime: abrir, Tab, comprobar `open_choice() == None` y que el foco avanzó.

### C2 · El texto de captura de atajo no se limita a una línea

- **Dónde:** `src/settings_view.rs:2789-2796`, dentro del presupuesto `max_w(CONTROL_WIDTH)` de `2515-2519`.
- **Evidencia:** mientras se captura se pinta `"{label}. {hint}"` sin `max_lines(1)` ni `truncate()`; en español «Pulsa una combinación. Esc cancela el cambio.» supera holgadamente los 240 pt a la tipografía de valor. El módulo promete «cada fila ocupa una línea» (`settings_view.rs:4-8`). O el texto se recorta, o la fila crece, según el layout de texto de Rune.
- **Tipo:** Sospecha (depende de la métrica de fuente y del ajuste por defecto de `text`).
- **Severidad:** Baja.
- **Propuesta:** usar solo la etiqueta del catálogo (la pista ya está en el detalle) o añadir `.max_lines(1).truncate()`; prueba de que la fila conserva `ROW_HEIGHT_DESC` durante la captura en ambos idiomas.

### C3 · La barra de aviso recorta a 2 líneas sin tooltip

- **Dónde:** `src/settings_view.rs:2824-2855`, especialmente `2848-2854`.
- **Evidencia:** `text(notice).max_lines(2).truncate()` sin `.help(notice)`. Un aviso de conflicto de atajos o un error del anfitrión puede superar dos líneas a 800 pt; el resto es ilegible. La nota de tarjeta sí lleva `.help(note)` (`2333-2349`), así que el patrón existe.
- **Tipo:** Sospecha (depende del ancho y del texto).
- **Severidad:** Baja.
- **Propuesta:** añadir `.help(notice)` (y valorar `max_lines` mayor) y una prueba con el aviso de conflicto más largo.

### C4 · A 640 pt el presupuesto de etiqueta baja de `MIN_LABEL_WIDTH`; la prueba solo mide 800

- **Dónde:** `src/settings_view.rs:2630-2639` (`row_inner_width`), `4824-4870` (prueba), `src/settings.rs:1932` (`min_size: Some((640.0, 480.0))`).
- **Evidencia (aritmética con las constantes):** `row_inner_width(640) = 640 − 190 (barra) − 1 (hilo) − 40 (padding) − 28 (padding de fila) − 16 (icono) − 20 (dos gaps) = 345`. Con el tope `CONTROL_WIDTH = 240`, quedan 105 pt para la etiqueta, por debajo de `MIN_LABEL_WIDTH = 140`. La prueba solo comprueba `WINDOW_SIZE.0 = 800` (`4843-4851`) y que `inner − value_width ≥ 140`. No es un recorte demostrado (los controles reales suelen medir menos de 240), pero la invariante que la prueba dice garantizar no se sostiene en la ventana mínima.
- **Tipo:** Comprobado (aritmética); el recorte visual sería Sospecha.
- **Severidad:** Baja.
- **Propuesta:** garantizar el mínimo en el layout (que el control ceda ancho) o redefinir el invariante y probar a 640 con el control más ancho real (chips de atajo largos). Si la etiqueta puede truncarse, añadir `.help(label)` con el texto completo.

### C5 · El listbox del popup no anuncia la opción resaltada; el aviso no es live region

- **Dónde:** `src/settings_view.rs:1993-2035` (superficie `listbox`, opciones `option`), `2824-2855` (aviso).
- **Evidencia:** el foco de teclado sigue en la fila ancla; el resaltado del popup avanza solo con un relleno de acento (`1963-1967`). Las opciones no son enfocables y el listbox no expone la opción activa (ni `active descendant` ni un `label` que se actualice con el resaltado). El aviso es una fila de texto sin rol `status`/`alert`, así que un lector de pantalla puede no anunciarlo.
- **Tipo:** Sospecha (depende de lo que AccessKit/Rune expongan).
- **Severidad:** Baja.
- **Propuesta:** marcar la opción resaltada como activa/seleccionada en el árbol accesible (si Rune lo permite) y dar al aviso un rol anunciable. Verificar con la herramienta de accesibilidad headless que ya usan las pruebas (`accessibility_tree`).

---

## 3. Huecos de prueba

### P1 · La cobertura de acciones es agregada, no por fila

- **Dónde:** `src/settings_view.rs:566-594` (`Model::covered_actions`), `2940-2984` (prueba).
- **Evidencia:** la prueba suma las clases de todos los apartados e idiomas y comprueba que cada clase de `ActionClass::ALL` aparece en algún sitio (salvo `HOST_ONLY`). No comprueba que cada fila interactiva concreta produzca una acción al activarse, ni que el control de la fila corresponda a su acción. Además `covered_actions` cuenta las acciones de un `Button` deshabilitado (por ejemplo `confirmar` con `history_has_preview = false`) y las opciones de un `Choice` aunque la fila estuviera deshabilitada: la cobertura no implica que el usuario pueda dispararla.
- **Tipo:** Comprobado (ausencia de prueba).
- **Severidad:** Baja.
- **Propuesta:** añadir una prueba por fila: para cada `Row` con `enabled && control != Static`, `SettingsView::activate` devuelve `Some` o `step` devuelve `Some` en algún sentido; para `Choice`, opciones no vacías. Y afirmar que toda clase producida pertenece a `ActionClass::ALL`.

### P2 · `ActionClass::ALL` es manual

- **Dónde:** `src/settings_view.rs:647-662`.
- **Evidencia:** `action_class` es exhaustivo por compilador, pero `ALL` es una lista escrita a mano. Si se añade una variante de `SettingsAction` y se olvida en `ALL`, la prueba P1 no la exigirá y la cobertura pasará sin ella.
- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Propuesta:** derivar las clases de los modelos y comparar contra `ALL` (o una prueba que recorra todas las acciones conocidas y afirme que su clase está en `ALL`).

### P3 · No hay prueba de teclado de filas en runtime

- **Dónde:** `src/settings_view.rs:2522-2600` (`row_key_event`), pruebas `4095-4169` (solo popup con `runtime.key`).
- **Evidencia:** no hay ninguna prueba que enfoque una fila real y envíe Enter, Espacio, ←/→, ↑/↓ o una captura con Esc; `row_key_event` no se llama nunca desde una prueba. Lo que se prueba es la resolución pura (`activate`, `step`, `nearest_interactive_row`) y el teclado del popup.
- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Propuesta:** prueba de runtime por tipo de fila: foco en interruptor → Enter emite una acción; ←/→ emiten solo cuando cambian; ↑/↓ saltan botones deshabilitados; en fila de atajo, Enter inicia captura y Esc la cancela.

### P4 · La prueba de paridad solo usa el estado por defecto (sin avisos)

- **Dónde:** `src/settings_view.rs:3301-3354`, con `model_in` sobre `Settings::default()` (`2914-2919`).
- **Evidencia:** en el estado por defecto `notice` es `None`, así que la lista de textos visibles nunca incluye un aviso. Por eso B1 pasa la prueba: los avisos en español no se comparan. Tampoco se cubren el estado de restablecer armado ni la captura en curso.
- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Propuesta:** repetir la paridad con preferencias que generen conflicto, con `reset_armed` y con captura iniciada; si el aviso es legítimamente un dato del anfitrión, declararlo explícitamente en la prueba.

### P5 · La prueba del scrim no demuestra que el scrim cierre

- **Dónde:** `src/settings_view.rs:4173-4185`.
- **Evidencia:** hace `runtime.click(&nav_key(Section::General))` y comprueba que el popup se cerró y que no se emitió nada. Pero un clic en la entrada de navegación también cerraría el popup vía `Settings::select` (`settings.rs:707-717`), que además cambiaría el apartado. La prueba no comprueba que el apartado siga siendo Apariencia, así que pasaría igual sin scrim.
- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Propuesta:** tras el clic, afirmar `runtime.state.section() == Section::Apariencia` (o pulsar una coordenada neutra fuera del popup) para demostrar que el scrim consumió la pulsación.

### P6 · La prueba de restablecer no fija auto-ocultar, retención ni respaldo de Impr Pant

- **Dónde:** `src/settings.rs:2793-2828`.
- **Evidencia:** solo construye `Preferences { theme: Light, language: En, ..default() }`; como auto-ocultar y retención ya están en su valor por defecto, no puede detectar el reinicio extra de A1. No hay ninguna prueba que active un respaldo de Impr Pant y restablezca.
- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Propuesta:** ampliar la prueba con `auto_hide_panel: true`, retención no nula y `printscreen_backup_active: true`/`printscreen_previous: Some(1)`; fijar el comportamiento decidido en A1.

---

## 4. Documentación y empaquetado

### D1 · `docs/ajustes.md` describe siete apartados y filas ya retiradas

- **Dónde:** `docs/ajustes.md:73-79` («Texto y foco», «Valor por defecto»), `81-96` («Atajos»), `100-114` («Modos», «Formato», «Exclusión»), `154-183` («Carpeta de datos», «Autoguardado», «Carpeta de autoguardado», «Plantilla de nombre»), `207-222` («Privacidad», «OCR»), `232-233` (avisos de plantilla y OCR). También `docs/plan.md:156` y `290` listan las siete secciones antiguas.
- **Evidencia:** la vista real solo tiene cuatro apartados; SETTINGS-SLIM-01 y SET-PRINTSCREEN-OUT-01 retiraron esas filas y el catálogo ya no contiene sus textos (la prueba `retired_editor_ocr_and_autosave_texts_do_not_come_back`, `settings_texts.rs:962-987`, lo impide). La guía sigue hablando de autoguardado, plantilla, OCR y privacidad como si existieran.
- **Tipo:** Comprobado.
- **Severidad:** Media (documentación de usuario desactualizada).
- **Propuesta:** reescribir la guía con los cuatro apartados reales (General, Apariencia, Capturas, Archivos e historial), y marcar `plan.md` como histórico si no se va a actualizar.

### D2 · `docs/pruebas.md` remite a controles de Impr Pant retirados de Ajustes

- **Dónde:** `docs/pruebas.md:138`, `142`, `243`, `285-287`, `297-340`, `350-355`, `360`, `555`.
- **Evidencia:** pasos como «Ajustes → General → Usar/Revertir ajuste de Impr Pant», «En Ajustes, la fila de Impr Pant muestra el bloqueo por política» o «Ajustes → General: la cabecera de registro cualificada» ya no son ejecutables: la tarjeta y la fila de General se retiraron (SET-PRINTSCREEN-OUT-01). La reversión ahora se hace por Configuración de Windows (`docs/ajustes.md:24`).
- **Tipo:** Comprobado.
- **Severidad:** Baja (checklist manual).
- **Propuesta:** actualizar los pasos a la UI actual (banda del panel / Configuración de Windows) o marcarlos como históricos.

### D3 · `packaging/capturador.iss:153` promete revertir Impr Pant desde Ajustes

- **Dónde:** `packaging/capturador.iss:153`; además `packaging/impr-pant-guia.txt:8` frente a `packaging/capturador.iss:131-142`.
- **Evidencia:** el instalador dice «…o revierte el ajuste desde Ajustes de Capturador», pero ese control ya no existe. La guía de Impr Pant dice que «el instalador no cambia preferencias de Windows», mientras el `.iss` escribe `PrintScreenKeyForSnippingEnabled = 0` en `HKCU` cuando se elige la tarea.
- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Propuesta:** sustituir la promesa por «desde Configuración de Windows» y alinear la guía con lo que hace realmente el instalador (o aclarar que la guía describe el caso sin la tarea de Impr Pant).

### D4 · Deriva menor en comentarios y documentación de contrato

- **Dónde:** `src/settings.rs:221` («Los tres atajos» para un `ALL` de cuatro); `src/settings_view.rs:1056-1058` (`VISIBLE_HINTS` tiene una entrada y el comentario dice «las tres documentadas»); `src/settings_texts.rs:23` cita `settings.section.history`, clave retirada; `src/settings.rs:55-56` dice que la i18n «se inyectará después» aunque la vista real ya usa `settings_texts`.
- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Propuesta:** corregir los comentarios al estado actual para que no induzcan a reañadir filas o claves retiradas.

---

## 5. Límites de esta revisión

- Sin ejecución: no se corrieron `cargo check`, `cargo test` ni la app; los hallazgos son estáticos y las pruebas citadas son las escritas, no resultados.
- No se validó visualmente en escritorio, ni a DPI alto, ni con lector de pantalla real. Las sospechas C1-C5 y las de recorte necesitan una prueba de runtime o confirmación manual.
- No se tocó el registro de Windows ni preferencias reales: todo lo relativo a Impr Pant se deriva de la lectura de `ui.rs`/`preferences.rs`/`printscreen.rs`.
- La línea base de pruebas de los informes de contexto no se puede confirmar en este turno.
