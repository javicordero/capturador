# FULL-30 · Regresiones de las retiradas (editor, OCR y autoguardado)

Fecha: 2026-12-09. Revisión **estática y de solo lectura** de `src/`, `docs/`,
`packaging/`, `Cargo.toml` y `Cargo.lock`. No se ejecutó `cargo`, ni pruebas, ni
la aplicación; no se tocó el registro de Windows ni preferencias reales.

## Veredicto

- **No se encontró cableado roto ni comportamiento perdido distinto de lo
  retirado a propósito**: cero hallazgos de severidad Alta.
- Sí quedan **restos funcionales sin consumidor** (módulo completo, variantes,
  funciones y una buena parte del motor de edición), **comodines que anulan la
  exhaustividad futura** y **documentación que sigue describiendo las funciones
  retiradas**.
- Las retiradas de alto nivel están bien hechas: `main.rs` ya no declara
  `editor`, `editor_runtime`, `ocr`, `ocr_worker` ni `autosave`; no queda ningún
  `cfg(feature = "ocr")` en `src/`; `Cargo.toml` no tiene la feature `ocr` ni la
  dependencia `windows`; los catálogos de textos y de la vista de Ajustes pasan
  sus guardianes.
- **Nota de precisión sobre `Cargo.lock`:** sigue conteniendo `windows` 0.62.2
  (`Cargo.lock:4576-4585`), pero ya no por la feature `ocr` de esta app: `rune`
  lo declara entre sus dependencias (`Cargo.lock:3029`) y `wgpu` también
  (`Cargo.lock:4535`). Por eso "windows solo si se compila ocr" ya no es una
  afirmación sostenible (ver R30-12).

## Resumen de hallazgos

| ID | Ubicación | Tipo | Severidad | Hallazgo |
|---|---|---|---|---|
| R30-01 | `src/main.rs:16-17`, `src/folder_picker.rs` | Comprobado | **Media** | `folder_picker` (376 líneas, `unsafe` Win32, 6 pruebas) quedó huérfano tras retirar el autoguardado |
| R30-02 | `src/settings_view.rs:69,84,1431,2075-2080,3285-3286` | Comprobado | Baja | Restos del selector de carpeta/plantilla: `folder_label` muerta, import `Path`, comentario de doc pegado a `sidebar` y entradas de prueba que ya no existen |
| R30-03 | `src/history_runtime.rs:718-719,736` | Comprobado | Baja | `UsageKind::Editor` sigue en el enum sin ningún constructor |
| R30-04 | `src/clipboard.rs:373-405` (pruebas 575-616) | Comprobado | Baja | `publish_text`/`text_bytes` eran la copia de texto del OCR; sin llamadores |
| R30-05 | `src/edit_engine.rs:156,282,428,1162,2170` | Comprobado | Baja | La mitad «documento/anotaciones» solo la usan sus propias pruebas; `combine` solo usa las funciones de combinación |
| R30-06 | `src/ui.rs:1540-1542,1613-1615,3046-3047,3857-3859` | Comprobado / Sospecha | Baja | Comodines con `#[allow(unreachable_patterns)]` de las retiradas: si mañana se añade una variante, se descarta en silencio |
| R30-07 | `src/naming.rs:1,162-165` | Comprobado | Baja | El doc del módulo habla de «Autosave» y enlaza a `crate::autosave::Destination`, que ya no existe |
| R30-08 | `src/save_flow.rs:43`, `src/history.rs:34`, `src/settings_view.rs:3416`, `src/clipboard.rs:395`, `src/edit_engine.rs:80`, `src/history_runtime.rs:20`, `src/ui.rs:4646` | Comprobado | Baja (inocuo) | Comentarios que mencionan editor/OCR/autoguardado como si existieran |
| R30-09 | `src/panel_view.rs:1786-1789` | Comprobado | Baja | La prueba guardián del OCR renderiza a 660×230, tamaño antiguo del panel (hoy 628×198) |
| R30-10 | `docs/ajustes.md:22,107-109,160-183,213-218,233` | Comprobado | **Media** | Guía de usuario que todavía describe autoguardado, plantilla, OCR y editor como ajustes vivos |
| R30-11 | `docs/capturas/README.md:27,286,303,327,340,342,357,376` + `docs/capturas/headless/editor-documento.png` | Comprobado | Baja | Se documentan escena, comando y captura del editor que ya no se pueden reproducir |
| R30-12 | `packaging/TERCEROS.txt:34`, `packaging/README.md:264`, `docs/instalador.md:108,342` | Comprobado | Baja | Notas de licencias que atribuyen `windows` a la feature `ocr` y citan `ocr.rs` inexistente |
| R30-13 | `docs/fase-1.md:31-32`; `tests_index.txt:1-3,86-96,167-186` | Comprobado | Baja | Restos históricos: cortes de fase y un índice que lista `autosave.rs`, `editor.rs` y `ocr.rs` |

Severidades: **Alta** = cableado roto o comportamiento perdido en producción;
**Media** = código muerto con superficie de riesgo o documentación de usuario
que miente; **Baja** = limpieza cosmética, comentarios o documentación
interna/histórica.

---

## Detalle

### R30-01 · `folder_picker` quedó huérfano (Media)

- **Evidencia.** `src/main.rs:16-17` sigue declarando el módulo:
  `#[allow(unsafe_code)] mod folder_picker;`. Un barrido de referencias
  (`folder_picker`/`FolderPicker`) en `src/` solo lo encuentra en su propio
  archivo y en un comentario de `src/settings_view.rs:2079`; **ningún consumidor
  de producción**. El informe `docs/swarm/reports/PREF-REMOVE-01.md:60-61` ya lo
  dejó dicho: «tras la retirada solo lo usa el selector de destino de
  autoguardado en settings_view; queda candidato a retirar».
- **Riesgo adicional.** El módulo usa `unsafe`
  (`src/folder_picker.rs:216`, `GetLogicalDrives`) y por eso `main.rs` concede
  `allow(unsafe_code)`; sus seis pruebas (`src/folder_picker.rs:285+`) siguen
  pasando y mantienen vivo código muerto. El número exacto de avisos
  `dead_code` que produce no se puede confirmar sin compilar (**Sospecha**).
- **Propuesta.** Retirar `folder_picker.rs`, su `mod` y el `allow(unsafe_code)`
  asociado; llevar o borrar sus pruebas. Si se conserva para un futuro selector
  genérico, documentarlo y añadir `#[allow(dead_code)]` explícito con motivo.

### R30-02 · Restos del selector de carpeta y de la plantilla en `settings_view` (Baja)

- **Evidencia.**
  - `src/settings_view.rs:84` importa `path::Path`, y su **único** uso es
    `folder_label` (`:1431`), función **sin llamadores**.
  - `src/settings_view.rs:2075-2080` es un comentario de doc que describe «Scrim
    y superficie del selector de carpeta propio» y cita `FolderPicker`, pero está
    pegado a `fn sidebar` (`:2081`), que es la barra lateral.
  - `src/settings_view.rs:3285-3286` sigue declarando `value:plantilla` y
    `value:vista-previa-plantilla` como valores «de datos» en `is_data_value`,
    aunque esas filas ya no existen. `SET-REMOVE-01.md:47-48` reconoce que una
    prueba seguía buscando esas filas retiradas.
  - `src/settings_view.rs:69` tiene `#![allow(dead_code)]`, que es lo que oculta
    `folder_label`.
- **Propuesta.** Borrar `folder_label` y el import `Path`; borrar las dos
  entradas de `is_data_value`; eliminar o reescribir el comentario de
  `:2075-2080` para que describa `sidebar`.

### R30-03 · `UsageKind::Editor` sin constructores (Baja)

- **Evidencia.** `src/history_runtime.rs:718-719` conserva la variante `Editor`
  y `:736` su etiqueta `"editor"`. No hay ninguna construcción
  `UsageKind::Editor` en el árbol; el propio `ED-REMOVE-01.md:30` lo anotó como
  «hoy sin llamadores». Los leases que sí se usan son `Batch`, `Pin`, etc.
- **Propuesta.** Retirar la variante y su brazo de `as_str` (crate binario, sin
  contrato externo que romper). Si se quiere conservar el vocabulario del
  historial, documentarla como reservada y con `#[allow(dead_code)]`.

### R30-04 · Copia de texto del OCR sin llamadores (Baja)

- **Evidencia.** `src/clipboard.rs:398` define `pub fn publish_text`, y
  `:379` `text_bytes`; el comentario `:394-397` dice explícitamente que es para
  «the OCR result». Un barrido de `publish_text` solo devuelve la definición.
  `text_bytes` sobrevive por `publish_text` y por sus pruebas (`:575-616`).
- **Propuesta.** Si el OCR es retirada definitiva, borrar `publish_text`,
  `text_bytes` y sus pruebas. Si se prevé una acción futura de copiar texto,
  documentarla como API preparada (como se hace con `save_flow`).

### R30-05 · Mitad editor del motor de edición, solo viva por sus pruebas (Baja)

- **Evidencia.** `src/edit_engine.rs` conserva `Annotation` (`:156`),
  `EditOperation` (`:282`), `EditDocument`/`EditEngine` (`:428`, `:436`),
  `text_pixel_extent` (`:1162`) y toda su pintura; `combine_images` empieza en
  `:2170` y `combine_images_png` en `:2253`. Los consumidores reales son solo:
  `src/combine.rs:36` (importa `CombineDirection, EditError, EditResult,
  MemoryLimits, combine_images`), `src/combine.rs:414`
  (`combine_images_png`) y `src/ui.rs:2402` (`MemoryLimits`). Fuera de
  `edit_engine.rs` no hay ninguna referencia a `EditDocument`, `Annotation` ni
  `EditOperation` más allá de sus propias pruebas (el módulo de test empieza en
  `:1296`; las de documento/anotaciones, en `:2397+`).
- **Propuesta.** Que su dueño decida: separar el motor de combinación de la API
  de documento/anotaciones y retirar o marcar esta última como biblioteca
  reservada. No proponer borrarla sin decisión: `ED-REMOVE-01.md:20` dice
  expresamente que lo decide su dueño.

### R30-06 · Comodines que anulan la exhaustividad (Baja)

- **Evidencia.** Cuatro `match` con `#[allow(unreachable_patterns)] _ => {}`:
  - `src/ui.rs:1540-1542`, comentado «Acciones de otros módulos en retirada».
  - `src/ui.rs:1613-1615`, mismo comentario.
  - `src/ui.rs:3857-3859`, «Resto de peticiones de bandeja en retirada».
  - `src/ui.rs:3046-3047`, sin comentario (**Sospecha** de que venga del mismo
    desmontaje; `ED-REMOVE-01.md:32` documenta acciones `SettingsAction
    *Autosave*` retiradas).
  Hoy todas las variantes actuales de `toast::Action` (`src/toast.rs:154-161`),
  `gallery::Action` (`src/gallery.rs:146-160`), `TrayRequest`
  (`src/tray_runtime.rs:170-183`) y `SettingsAction`
  (`src/settings.rs:290-343`) aparecen tratadas, así que el comodín es
  inalcanzable; el `allow` es lo que lo tapa.
- **Propuesta.** Quitar los comodines y sus `allow` para que el compilador
  vuelva a exigir tratar cada variante futura. Si algún `match` debe tolerar
  variantes nuevas, que lo haga con una acción visible (mensaje/registro) y no
  con `{}`.

### R30-07 · Documentación de `naming` apunta a un módulo borrado (Baja)

- **Evidencia.** `src/naming.rs:1` dice «Autosave filename templates» y
  `:162-165` enlaza `[crate::autosave::Destination]` y menciona
  `Destination::new`. `autosave.rs` se eliminó (`PREF-REMOVE-01.md:11`).
- **Propuesta.** Retitular el módulo como plantillas de nombre de captura y
  quitar la frase/enlaces al autoguardado. Es un enlace intra-doc roto: rustdoc
  lo marcaría.

### R30-08 · Comentarios que describen funciones retiradas (Baja, inocuo)

- `src/save_flow.rs:43` «el guardado del panel y el autoguardado».
- `src/history.rs:34` «…`batch::save_one`, `batch::save_many`, autosave…».
- `src/settings_view.rs:3416` «tras el autoguardado la sección…».
- `src/clipboard.rs:395` «because the OCR result is text…».
- `src/edit_engine.rs:80` «…and the editor's…».
- `src/history_runtime.rs:20` «varios componentes (editor, fijada…)».
- `src/ui.rs:4646` «(copiar/guardar/OCR)».

Ninguno cambia comportamiento; se listan para que no se confundan con
cableado vivo. **Propuesta:** corregirlos al tocar cada archivo.

### R30-09 · Prueba guardián del panel con el tamaño antiguo (Baja)

- **Evidencia.** `src/panel_view.rs:1786-1789` monta la prueba
  `editor_and_ocr_do_not_reappear_as_panel_actions` con `(660.0, 230.0)`. Los
  tamaños vigentes son 628×198/248 (`docs/plan.md:137-139`). La prueba sigue
  siendo útil (busca claves y textos), pero no ejercita la geometría real.
- **Propuesta.** Usar la constante actual del panel (o `PANEL_SIZE`) en vez del
  literal histórico.

### R30-10 · `docs/ajustes.md` describe ajustes retirados (Media)

- **Evidencia.**
  - `:22` «Capturas guardadas | La carpeta que elijas para el autoguardado».
  - `:107-109` «Editar, fijar o combinar… el editor trabaja sobre un documento
    temporal».
  - `:160-171` secciones «Autoguardado» y «Carpeta de autoguardado», incluida
    la clave `autosave_folder` en `preferences.json`.
  - `:173-183` «Plantilla de nombre» (la plantilla del autoguardado; hoy el
    guardado manual usa `DEFAULT_TEMPLATE` fijo en `src/ui.rs:2804-2815`).
  - `:213-218` y `:233` OCR y su aviso de idioma.
  El propio `src/preferences.rs:84-87` dice que `autosave_template` y
  `autosave_folder` ya no existen, y `:934` las elimina al guardar. El módulo
  OCR y el editor no están en `src/`.
- **Propuesta.** Retirar esas secciones o reescribirlas en pasado; corregir la
  fila «Capturas guardadas»; aclarar que el guardado manual usa la plantilla
  fija salvo que se reponga un ajuste. Es documentación de usuario: la
  contradicción es visible sin abrir código.

### R30-11 · Capturas del editor documentadas y PNG huérfano (Baja)

- **Evidencia.** `docs/capturas/README.md` sigue hablando de «Galería, editor y
  pin» (`:27`, `:286`), lista `editor-documento.png` (`:303`), dice que
  `CAPTURADOR_SHOT` acepta `editor` (`:327`), describe la acción OCR del panel
  (`:340`), comenta el editor (`:342`, `:357`, `:376`). `src/main.rs:98-109` ya
  no acepta `editor` (sí `toast`, que la lista tampoco menciona), y el módulo no
  existe. El PNG `docs/capturas/headless/editor-documento.png` sigue en disco y
  ya no se puede regenerar.
- **Propuesta.** Quitar la fila, la escena y las notas del editor; archivar o
  borrar el PNG; actualizar la lista de `CAPTURADOR_SHOT` a la de `main.rs`.

### R30-12 · Licencias y notas de empaquetado atadas a la feature `ocr` (Baja)

- **Evidencia.** `packaging/TERCEROS.txt:34` «windows 0.62.2 (solo si se compila
  la feature opcional "ocr")», `packaging/README.md:264` «windows 0.62.2
  (feature opcional `ocr`)» y `docs/instalador.md:342` «windows | 0.62.2
  (feature `ocr`)». `Cargo.toml:6-7` ya no declara `ocr` (solo `hot`).
  `Cargo.lock:4576-4585` conserva `windows` 0.62.2 y tanto `rune`
  (`Cargo.lock:3029`) como `wgpu` (`Cargo.lock:4535`) lo declaran. Además
  `docs/instalador.md:108` cita `ocr.rs` entre archivos que ya no existen.
- **Propuesta.** Mantener los textos de licencia (el crate sigue en el grafo),
  pero quitar el condicionante `ocr`: describirlo como dependencia transitiva de
  Rune/wgpu. Borrar `ocr.rs` de la lista de `:108`.

### R30-13 · Restos históricos e índice de pruebas (Baja)

- **Evidencia.** `docs/fase-1.md:31-32` conserva los cortes «3 — No iniciada:
  editor, OCR…» y «4 — No iniciada: … autosave…». El índice raíz
  `tests_index.txt` lista `autosave.rs` (`:1-3`), `editor.rs` (`:86-96`) y
  `ocr.rs` (`:167-186`), módulos que ya no existen, con números de línea viejos.
  `tests_index.txt` está fuera de los tres directorios del alcance estricto.
- **Propuesta.** Marcar `fase-1.md` como histórico si se conserva, o
  actualizarlo; regenerar o borrar `tests_index.txt` (no hay ninguna referencia
  a él en el repo).

---

## Lo que NO es regresión (comprobado)

- **Migración de preferencias retiradas:** `start_on_login`, `autosave_template`
  y `autosave_folder` se toleran al cargar y se eliminan al guardar
  (`src/preferences.rs:207-229`, `:934`), con pruebas (`:1966-2013`,
  `:2255-2290`). Es el comportamiento diseñado; no es un resto.
- **Objeto `autosave` ajeno:** se preserva a propósito como clave desconocida
  (`src/preferences.rs:177-179`, pruebas `:2927-2986`); no confundirlo con un
  campo retirado.
- **`save_flow` sin llamadas de producción:** es consciente y está documentado
  (`src/save_flow.rs:47-54`; `src/main.rs:66-68` con `allow(dead_code)`). No lo
  produce esta retirada, pero son 1432 líneas que conviene integrar o retirar
  en una decisión propia.
- **Guardianes que sí guardan:** las pruebas de `view.rs:581-620`,
  `gallery.rs:1884-1912`, `panel_view.rs:1784-1812`,
  `settings.rs:3781-3803`, `settings_texts.rs:961-987` e `i18n.rs:1221-1239`
  recorren elementos o catálogos reales. La aserción negativa
  `toast-ocr-{id}` de `toast.rs:2475` también es válida (comprueba que el
  control no se pinte).
- **Informes históricos del enjambre:** las menciones a `--features ocr` en
  `docs/swarm/reports/` son registro de lo que se probó en su momento, no
  documentación vigente; no se proponen cambios ahí.

## Verificado sin hallazgos

- `src/main.rs:4-90`: no quedan `mod editor`, `editor_runtime`, `ocr`,
  `ocr_worker` ni `autosave`.
- `src/`: cero `cfg(feature = "ocr")`; cero identificadores retirados
  (`ocr_job`, `ocr_last`, `copy_ocr_text`, `SetAutosave*`, `template_edit`,
  `EDITOR_SIZE`, `editor_runtime`, `save_rendered_png`, …).
- `Cargo.toml`: sin feature `ocr`, sin dependencia `windows`; `windows-sys`
  0.61.2 sigue siendo la dependencia Win32 propia.
- Panel, galería, aviso y vista legacy no renderizan controles retirados según
  sus pruebas; los catálogos ES/EN no contienen claves de OCR/editor/autoguardado.

## Método y límites

- Lectura completa de `docs/plan.md`, `docs/swarm-status.md`,
  `docs/ajustes.md`, `Cargo.toml`, `main.rs` y de los módulos afectados;
  búsquedas con `rg` de tokens retirados y recuento de referencias por módulo.
- Sin `cargo`, sin build, sin pruebas y sin lanzar la app: los avisos `dead_code`
  y el grafo exacto de features del lock son inferencias (**Sospecha**), no
  mediciones.
- Sin acceso al registro real ni a preferencias reales.
- Anti-bucle: informe escrito y cerrado en esta misma pasada.
