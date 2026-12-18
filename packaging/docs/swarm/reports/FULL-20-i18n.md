# FULL-20 · i18n ES/EN

- **Proyecto:** Capturador (Rust 2024, Windows, GUI Rune).
- **Alcance:** `src/i18n.rs`, `src/settings_texts.rs` y sus consumidores
  (`src/settings_view.rs`, `src/settings.rs`, `src/panel_view.rs`, `src/view.rs`,
  `src/ui.rs`, `src/gallery.rs`, `src/pin.rs`, `src/tray_runtime.rs`,
  `src/printscreen.rs`, `src/hotkeys.rs`) más `docs/` y `packaging/`.
- **Método:** revisión de solo lectura. No se ejecutó `cargo`, ni pruebas, ni la
  app. Los recuentos de claves y longitudes se hicieron con búsquedas de texto
  sobre el árbol. Ningún archivo fuera de este informe se modificó.
- **Foco:** claves faltantes en un idioma, marcadores desalineados, texto en
  español cableado en la UI, claves huérfanas y guardas de cadenas retiradas.

## Resumen

| ID | Severidad | Tipo | Tema |
|---|---|---|---|
| I18N20-01 | Media | Comprobado | Mensajes del anfitrión en español con la UI en inglés (panel y Ajustes) |
| I18N20-02 | Media | Comprobado | La galería entera (ventana activa) está en español y no tiene idioma |
| I18N20-03 | Media | Comprobado | Banda de Impr Pant: estado y aviso dinámicos en español con idioma EN |
| I18N20-04 | Media | Comprobado | La ventana fijada (pin) está en español y no tiene idioma |
| I18N20-05 | Baja | Comprobado | Menú y tooltip de la bandeja solo en español |
| I18N20-06 | Baja | Comprobado | Títulos de ventana (`AppSpec`) en español con idioma EN |
| I18N20-07 | Baja | Comprobado | 22 claves de `i18n` huérfanas; 7 más solo por helpers sin llamadores |
| I18N20-08 | Baja | Comprobado | 12 claves huérfanas en `settings_texts` (el inventario las fija) |
| I18N20-09 | Baja | Comprobado | Catálogos duplicados y denominaciones divergentes |
| I18N20-10 | Baja | Comprobado | Sin plurales fuera del contador de sesión («1 capturas») |
| I18N20-11 | Baja | Comprobado | Diálogos nativos y filtros de archivo en español |
| I18N20-12 | Baja | Comprobado | Errores de dominio en español dentro de plantillas EN |
| I18N20-13 | Baja | Comprobado | `panel.selected` huérfana: la selección del panel no se anuncia |
| I18N20-14 | Baja | Sospecha | Traducción inversa frágil de cadenas del anfitrión en Ajustes |
| I18N20-15 | Info | Comprobado | La vista legacy del panel cablea español pese a recibir `lang` |
| I18N20-16 | Info | Comprobado | Huecos de pruebas y de guardas de retirados |
| I18N20-17 | Info | Comprobado | Pendiente declarado vs no declarado; docs desfasados |

No hay hallazgos de severidad Alta: no se encontró ninguna clave usada que falte
en el catálogo ni ningún marcador desalineado en los catálogos.

## Hallazgos

### I18N20-01 · Media · Comprobado · Mensajes del anfitrión en español con la UI en inglés

- **Ubicación:** `src/ui.rs:1999, 2014, 2175-2178, 2288, 2296-2297, 2306, 2312,
  2532-2534, 3226-3227`; se muestran en `src/panel_view.rs:906` y
  `src/settings_view.rs:2272, 2848`. Avisos de `src/settings.rs:728-731, 737,
  870-872, 901-903, 1738-1747`.
- **Evidencia:** el chrome está traducido, pero el estado que lo alimenta no:
  `panel_view` pinta `s.message.clone()` sin pasar por `i18n`, y
  `settings_view` pinta `model.notice` (texto del anfitrión) tal cual. Las
  cadenas se componen en español fijo aunque `preferences.language` sea `En`:
  `"Se liberó la captura {generation} que no terminó; reintentando."`,
  `"Atajo cambiado, pero no se guardó: {error}"`,
  `"¿Usar Capturador para Impr Pant?"`, `"No se pudo guardar: {error}"`,
  `"Atajo repetido: «{}» está en «{}» y en «{}»…"`.
- **Estado:** señalado como fallo (importante) en `REV-12` #3; para la banda,
  también en `docs/swarm/reports/I18N-01-panel-keys.md:46`. No está cerrado.
- **Propuesta:** llevar los avisos como dato estructurado (variante + valores) y
  traducirlos en la vista con `Lang`, o darles claves `i18n` y usar `trf`. Las
  claves `settings.notice.*`/`settings.status.*` ya existen pero no se usan
  (ver I18N20-08).

### I18N20-02 · Media · Comprobado · La galería entera está en español y no tiene idioma

- **Ubicación:** `src/gallery.rs:706` (título), `803` («Galería»),
  `814-815` (`Cerrar galería`), `845-927` (tooltips de la barra: copiar, rutas,
  guardar, fijar, quitar, mover, seleccionar todo, limpiar, cerrar),
  `981-993` (vacío), `1034-1040` (`Seleccionada`/`No seleccionada`),
  `1130` (`No disponible`), `1138` (`Miniatura PNG de …`), `1147-1151`
  (`Quitar esta captura de la selección`/`Seleccionar esta captura`),
  `1178-1179` (exportar), `1296-1309` (`ahora`/`hace N min|h|d`).
- **Evidencia:** `Gallery` no guarda idioma ni recibe uno: `sync_gallery`
  (`src/ui.rs:1368-1379`) solo sincroniza ítems; ni `Gallery::new` ni
  `set_theme` tienen equivalente de idioma. La ventana se abre de verdad
  (`src/ui.rs:3764-3771`).
- **Estado:** no declarado como pendiente en `docs/plan.md` ni en
  `docs/ajustes.md`, que solo avisan de «secciones» sin traducir.
- **Propuesta:** añadir `Lang` a `Gallery` (sincronizado junto al tema), mover
  estos literales a `i18n` y añadir prueba de paridad ES/EN como la de la
  galería de Ajustes.

### I18N20-03 · Media · Comprobado · Banda de Impr Pant: estado y aviso dinámicos en español

- **Ubicación:** `src/printscreen.rs:94-105` (`SnippingState::label`),
  `:286-292` (bloqueo por directiva); consumidos en
  `src/panel_view.rs:299-300` (`status`), `:336` (línea visible), `:340` y
  `:345` (tooltip). También `src/ui.rs:2156-2178` (avisos del intento).
- **Evidencia:** las etiquetas fijas de la banda sí están traducidas
  (`panel.printscreen.fix/fix_help/why/policy`, `src/i18n.rs:618-637`), pero el
  texto principal de estado llega de `printscreen.rs` en español:
  `"Impr Pant está asignado a Recortes."`, `"No se pudo leer el ajuste de Impr
  Pant: {error}"`, `"La directiva de equipo bloquea Impr Pant: no es
  interceptable."`. Con idioma EN la banda muestra español.
- **Estado:** declarado pendiente en `I18N-01:46` y `REV-12` #4. Sigue abierto.
- **Propuesta:** traducir por la variante estructurada que ya existe
  (`SnippingState::summary()`/`Summary`, `src/printscreen.rs:115-137`) con claves
  ES/EN; el error crudo puede quedar como detalle.

### I18N20-04 · Media · Comprobado · La ventana fijada (pin) está en español

- **Ubicación:** `src/pin.rs:369` (`AppSpec::new("Captura fijada", …)`),
  `:438-440` (`Fijada · N × M`/`Captura fijada`), `:454-456` (etiqueta de
  opacidad), `:469, 475` («Desfijar»), `:176-178` (`Ajustar`/`100 %`/`200 %`).
- **Evidencia:** `Pin` no tiene campo de idioma y `view` no recibe ninguno; los
  textos son literales. La ventana se abre desde el botón «Fijar última» del
  panel y desde la galería (`src/ui.rs:3868+`).
- **Propuesta:** añadir `Lang` al estado del pin (lo crea `PinHost` en
  `pin_runtime.rs`) y usar el catálogo, incluida la etiqueta accesible de
  opacidad.

### I18N20-05 · Baja · Comprobado · Menú y tooltip de la bandeja solo en español

- **Ubicación:** `src/tray_runtime.rs:87-108` (`TOOLTIP`, «Abrir panel»,
  «Iniciar sesión», «Finalizar sesión», «Capturar región», «Abrir ajustes»,
  «Abrir historial», «Salir»), `:216-245` (`session_label`,
  `tooltip_for`, `captures_label`).
- **Evidencia:** `TrayStatus` (`src/tray_runtime.rs:188-213`) solo lleva
  `session_active` y `captures`; `ui.rs:1345-1350` lo alimenta sin idioma y
  `set_status` recompone el menú con etiquetas constantes. El menú completo sí
  se usa en producción (`src/ui.rs:3837`).
- **Propuesta:** añadir el idioma a `TrayStatus` (o a `TrayHost`) y recomponer
  menú/tooltip al cambiarlo.

### I18N20-06 · Baja · Comprobado · Títulos de ventana en español con idioma EN

- **Ubicación:** `src/settings.rs:1945` («Ajustes de Capturador»),
  `src/gallery.rs:706` («Capturador · Galería»),
  `src/pin.rs:369` («Captura fijada»), `src/toast.rs:1534` («Capturador ·
  Aviso»), `src/ui.rs:3593, 3751` («Sesión de capturas activa») y
  `src/ui.rs:3768` («Capturador · Galería»).
- **Evidencia:** el nombre del `AppSpec` es fijo; el título de Ajustes no sigue
  `preferences.language`. `REV-08` #6 ya lo señaló para Ajustes
  (`docs/swarm/reports/REV-08-ajustes.md:58-60`); el resto no está declarado.
- **Propuesta:** derivar el nombre del `AppSpec` del idioma activo al crear la
  ventana; como mínimo, Ajustes y Galería, que tienen título visible.

### I18N20-07 · Baja · Comprobado · Claves de `i18n` sin uso

- **Ubicación y evidencia:** búsqueda literal fuera de `i18n.rs` con 0
  referencias en producción para:
  `action.cancel` (`:84`), `action.close` (`:94`), `action.ok` (`:134`),
  `action.open_keyboard_settings` (`:139`), `action.retry_registration`
  (`:169`), `action.stop` (`:189`),
  `error.capture_failed` (`:199`), `error.clipboard` (`:204`),
  `error.clipboard_paths` (`:209`), `error.dialog_unavailable` (`:214`),
  `error.hotkey_conflict` (`:219`), `error.hotkey_register` (`:224`),
  `error.preferences_corrupt` (`:229`), `error.preferences_load` (`:234`),
  `error.preferences_save` (`:239`), `error.preferences_version` (`:244`),
  `error.save` (`:249`), `error.title` (`:254`), `error.unknown` (`:259`),
  `panel.selected` (`:639`), `settings.hotkeys.append` (`:689`) y
  `settings.title` (`:724`).
- Además, `theme.dark/light/system` (`:729-747`) y `language.es/en` (`:294-302`)
  solo se referencian desde `theme_label`/`language_label`
  (`src/i18n.rs:844-864`), que no tienen ningún llamador de producción;
  `theme.label` (`:734`) y `language.label` (`:304`) no se usan en absoluto.
- **Causas visibles:** `view.rs` escribe a mano «Abrir Configuración de
  teclado» (`:261`) y «Reintentar registro» (`:271`) aunque existan sus claves;
  los errores del anfitrión se redactan con `format!` en español (I18N20-01);
  `panel.selected` se omite a propósito en `panel_view.rs:934-938` (I18N20-13).
- **Relacionado:** `error.preferences_*` no se usa porque
  `src/ui.rs:3802-3805` descarta el `LoadStatus` de `preferences::load`
  (solo toma `.preferences`), aunque `docs/ajustes.md:20` promete que la app
  avisa de un archivo ilegible o de versión futura.
- **Propuesta:** o se cablean, o se retiran con la misma guarda que
  `SET-REMOVE-01` aplicó a las claves OCR/autoguardado.

### I18N20-08 · Baja · Comprobado · Claves huérfanas en `settings_texts`

- **Ubicación:** `settings.general.hotkeys_state` (`:178`),
  `settings.general.reset_confirm` (`:205`), `settings.notice.app_rejected`
  (`:331`), `settings.notice.capture_cancelled` (`:340`),
  `settings.notice.capture_prompt` (`:349`), `settings.notice.hotkey_empty`
  (`:358`), `settings.notice.reset_armed` (`:376`),
  `settings.notice.reset_cancelled` (`:385`), `settings.notice.reset_done`
  (`:394`), `settings.status.hotkey_conflict` (`:466`),
  `settings.status.hotkey_rejected` (`:484`) y `settings.status.off` (`:502`).
- **Evidencia:** 0 referencias fuera de `settings_texts.rs` (la palabra
  `reset_armed` aparece como campo de `Settings`, no como clave). El inventario
  de la prueba (`src/settings_texts.rs:604-652`) las fija y
  `every_inventoried_key_is_covered` (`:782-802`) exige que catálogo e
  inventario tengan el mismo tamaño, así que hoy no pueden retirarse sin
  actualizar la prueba, pero nada comprueba que la producción las use.
- **Relación:** `settings.notice.*` y `settings.status.*` son exactamente los
  textos que I18N20-01 necesita para dejar de inyectar español desde el
  anfitrión.
- **Propuesta:** cablearlas (preferible para avisos) o retirarlas y ajustar el
  inventario.

### I18N20-09 · Baja · Comprobado · Catálogos duplicados y denominaciones divergentes

- **Ubicación:** seis claves existen en ambos catálogos
  (`settings.hotkeys.capture`, `settings.hotkeys.session_toggle`,
  `settings.section.appearance/captures/files/general`); hoy sus ES/EN
  coinciden. Pero `i18n.rs:724` titula «Configuración» y
  `settings_texts.rs:520` titula «Ajustes» (lo visible es «Ajustes»); `i18n`
  tiene `settings.hotkeys.append` (`:689`) mientras `settings_texts` usa
  `settings.hotkeys.capture_append` (`:295`); y el selector de idioma usa
  endónimos `«Español»/«English»` (`src/settings_view.rs:1290-1306`) frente a
  los exónimos de `i18n::language_label` («Inglés»/«Spanish»).
- **Estado:** riesgos de divergencia ya descritos en `REV-08` #13.
- **Propuesta:** una única fuente por concepto y una prueba que compare las
  claves comunes de ambos catálogos; decidir endónimo o exónimo y usarlo en un
  solo sitio.

### I18N20-10 · Baja · Comprobado · Sin plurales fuera del contador de sesión

- **Ubicación:** `src/i18n.rs:325` (`{removed} capturas quitadas`),
  `:380` (`{count} capturas combinadas`), `:390` (`{adopted} copias
  recuperadas`), `:400`, `:420`, `:430`, `:465` (`{count} capturas guardadas`),
  `:485`, `:495` (`{count} rutas copiadas`), `:616` (`{n} capturas más`).
- **Evidencia:** solo `capture_count` (`src/i18n.rs:833-841`) usa
  `session.count.singular/plural`. Con `count = 1` se genera «1 capturas
  guardadas»/«1 captures saved» en EN. Son alcanzables con 1: guardar un lote de
  una captura (`src/ui.rs:834`), quitar una del lote (`:1596`), copiar una ruta
  (`:2723`) y el indicador `+N` con 6 capturas (`src/panel_view.rs:797-814`).
  `message.combined` no es alcanzable con 1 porque combinar exige ≥2.
- **Propuesta:** helper de plural por idioma o claves `.one`/`.other` para los
  mensajes con recuento.

### I18N20-11 · Baja · Comprobado · Diálogos nativos y filtros en español

- **Ubicación:** `src/ui.rs:2831-2839` (título «Guardar captura PNG»/«Elegir
  destino del lote», filtro «Imagen PNG»), `src/ui.rs:2175-2178` (confirmación
  de Impr Pant), `src/printscreen_setup.rs:22-96` (diálogos del instalador).
- **Evidencia:** el título y el filtro del diálogo nativo no dependen del
  idioma. `printscreen_setup` se ejecuta desde el instalador, que se declara
  solo en español (`packaging/README.md:52-53`), así que ese caso es coherente;
  los de la app no.
- **Propuesta:** pasar el idioma a `FileDialogOptions` y a los `MessageDialog`
  de `ui.rs`; para `printscreen_setup`, decidir si sigue el idioma del sistema.

### I18N20-12 · Baja · Comprobado · Errores de dominio en español dentro de plantillas EN

- **Ubicación:** `src/save_flow.rs:75, 347, 466`; `src/naming.rs:315, 319,
  337, 366, 469`; `src/clipboard.rs:48, 293, 454, 475`; `src/batch.rs:145-147,
  173, 234`; `src/history_runtime.rs:1007-1030`.
- **Evidencia:** la plantilla se traduce pero el `{error}`/`{detail}` que se
  inserta es español. Ejemplo: `message.batch_kept` EN =
  «The batch is still available. {error}» (`src/i18n.rs:320-321`) con
  `error = "Portapapeles ocupado; vuelve a pulsar la acción de copia"`
  (`src/clipboard.rs:454`) o «El history está bloqueado» equivalente.
  El límite documentado en `src/i18n.rs:46-52` solo excluye mensajes de
  Windows, no los errores propios.
- **Propuesta:** errores como enum con clave ES/EN (o `code + detail`), y
  traducir en el borde de la UI.

### I18N20-13 · Baja · Comprobado · `panel.selected` huérfana y selección no anunciada

- **Ubicación:** `src/panel_view.rs:934-938` (`if selected > 0 { … let _ =
  selected; }`), clave `panel.selected` en `src/i18n.rs:639`.
- **Evidencia:** la propia vista decide no mostrar el recuento («Selection is
  already visible on the cards; the status line keeps the panel height
  compact»). Un lector de pantalla no recibe «N capturas seleccionadas»; las
  tarjetas solo dicen si cada una está seleccionada.
- **Propuesta:** usar la clave en la línea de estado o como `label` del
  contador, sin cambiar la altura; o retirarla si la decisión es definitiva.

### I18N20-14 · Baja · Sospecha · Traducción inversa frágil del estado de atajos

- **Ubicación:** `src/settings_view.rs:1124-1281` (`hotkey_status_text`,
  `hotkey_headline_text`, `failure_summaries_text`, `hotkey_rejections`).
- **Evidencia:** para EN, la vista parsea las frases en español que compone el
  anfitrión: compara literalmente `"Registro de atajos: sin comprobar."`
  (`:1129`) y `"No hay atajos configurados."` (`:1135`) con
  `src/hotkeys.rs:647, 653`; `HOTKEY_FAILURE_ADVICE` (`:1238-1239`) duplica el
  consejo literal de `src/ui.rs:676`; y `hotkey_headline_text` reconoce
  formatos de `registration_headline` (`src/hotkeys.rs:645-699`). Si cambia una
  palabra del anfitrión, el EN cae en silencio al español (la función termina
  con `raw.to_string()`, `:1169`). No hay prueba que ate ambos lados.

### I18N20-15 · Info · Comprobado · La vista legacy del panel cablea español pese a recibir `lang`

- **Ubicación:** `src/view.rs:65-74` («Sesión activa»/«Lote normal», ayuda de
  teclas), `:248-251` («Última: …», etiqueta accesible «Captura …, fecha Unix»),
  `:261, 271` (botones con claves existentes), `:280-295` (textos de Impr Pant),
  `:338` (placeholder), `:404-442` (botones de historial).
- **Evidencia:** `view(s, cx)` recibe `s` y calcula `lang` (`:45`), y traduce
  otras partes con `i18n`, pero estos literales son fijos. La función no está
  montada en producción: `src/ui.rs:3531` usa `panel_view::view`; `view::view`
  solo aparece en pruebas de `view.rs`. `view::hud` sí está en producción y sí
  está traducido.
- **Propuesta:** retirar la vista legacy (si ya no se usa) o pasarla al
  catálogo; mientras siga compilada, es deuda de i18n y de mantenimiento.

### I18N20-16 · Info · Comprobado · Huecos de pruebas y de guardas

- **`i18n`:** no hay prueba de que EN ≠ ES salvo nombres propios: la prueba
  existente solo compara marcadores (`src/i18n.rs:912-922`) y no vacíos
  (`:886-910`). Un `en:` copiado del español («Guardar») pasaría la suite.
  Hoy solo coinciden `app.title`, `error.title`, `mode.monitor` y
  `settings.section.general`, todas legítimas.
- **`settings_texts`:** no hay prueba de paridad de marcadores `{nombre}`
  (la de `i18n` sí existe). Hoy hay 2 plantillas (`settings.a11y.section`,
  `settings.a11y.section_active`) y 0 desalineaciones comprobadas a mano.
- **`panel_view`:** solo hay una prueba EN (etiquetas de miniatura,
  `src/panel_view.rs:1734-1779`); no hay paridad del resto del panel ni del HUD.
- **Guardas de retirados:** existen en `src/i18n.rs:1221-1239`,
  `src/settings_texts.rs:961-987`, `src/settings.rs:3781-3803` y
  `src/settings_view.rs:3666-3673, 3050-3075`, pero ninguna cubre los mensajes
  del anfitrión (`ui.rs`); «Empezar en sesión» solo se guarda en
  `settings_view.rs:3666`, no en los catálogos.
- **Docs:** `docs/ajustes.md:213-218` sigue documentando OCR como función
  disponible aunque el código lo retiró (las guardas de `i18n`/
  `settings_texts` prohíben sus cadenas).
- **Propuesta:** añadir esas pruebas y extender la guarda de retirados a
  `ui.rs`/`view.rs`.

### I18N20-17 · Info · Comprobado · Pendiente declarado vs no declarado

- **Declarado:**
  - `docs/plan.md:156`: pendiente «ES/EN completo de las descripciones de
    Ajustes». Hoy las 47 entradas de `settings_texts` tienen detalle ES/EN; lo
    que sigue en español son los avisos/estados del anfitrión, no el catálogo.
  - `docs/ajustes.md:33-36`: «las secciones que aún no estén traducidas
    conservan el texto en español».
  - Instalador solo en español: `packaging/README.md:52-53`,
    `docs/instalador.md:90-91`.
  - Banda de Impr Pant dinámica: `I18N-01:46`, `REV-12` #3-#4.
- **No declarado:** galería, pin, bandeja, títulos de ventana, diálogos nativos y
  avisos del anfitrión (I18N20-01/02/04/05/06/11). Ninguna de esas superficies
  aparece en la lista de pendientes de `plan.md` ni en `ajustes.md`.
- **Propuesta:** actualizar el estado documentado con esta distinción y no dar
  por completo el ES/EN mientras esas ventanas activas sigan en español.

## Lo que sí está bien (comprobado por lectura)

- `i18n::LABELS`: 135 entradas, todas con `es` y `en` no vacíos, claves únicas y
  ordenadas por bytes, convención de clave válida. Sin duplicados.
- Paridad de marcadores en `i18n`: 0 desalineaciones en las 135 entradas
  (además de la prueba `every_label_has_identical_placeholders_in_both_languages`).
- Ningún valor `en` contiene caracteres españoles (`áéíóúüñ¿¡`) y solo cuatro
  ES/EN coinciden, todas legítimas (`Capturador`, `Error`, `Monitor`,
  `General`).
- `settings_texts::TEXTS`: 47 entradas, ordenadas y únicas; etiquetas ≤ 28 y
  pistas ≤ 64 caracteres (medido), pistas vacías en ambos idiomas, detalles no
  vacíos en ambos; paridad de marcadores 0.
- El panel (`panel_view.rs`) y el HUD (`view::hud`) usan el catálogo para todo su
  chrome; las claves de la banda y miniaturas existen.
- El modelo de Ajustes se prueba en ES/EN (`settings_view.rs:3300-3439`) con
  lista blanca para textos neutros, y cambia de idioma sin reabrir la ventana.
- Existen guardas de cadenas retiradas (OCR/autoguardado/editor) en cuatro
  módulos, y de claves de Ajustes retiradas (`printscreen`, contraste).

## Pendiente de validación (no marcado como hecho)

- No se ejecutó la suite, así que las afirmaciones de «la prueba pasa» son
  lecturas del código, no ejecuciones.
- No se validó en pantalla ningún truncado, contraste ni anuncio del lector.

## Verificación propuesta (no ejecutada)

Para quien retome los arreglos:

```text
cargo test --locked i18n::
cargo test --locked settings_texts::
cargo test --locked settings_view::
cargo test --locked panel_view::
```

Son pruebas puras: no abren ventanas ni tocan el registro; no necesitan
`LOCALAPPDATA` aislado. Para una captura headless EN del panel haría falta el
hook de demo con `LOCALAPPDATA` aislado, que este informe no ejecuta.
