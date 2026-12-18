# FULL-27 · Documentación coherente

**Estado:** completado. **Fecha:** 2026-12-09.
**Alcance:** revisión de solo lectura de `README.md`, `docs/*.md`,
`docs/capturas/README.md`, `packaging/README.md`, `AGENTS.md` y contraste con
`src/` y `packaging/capturador.iss`.
**Sin ejecutar:** no se usó `cargo`, no se compiló, no se lanzó la app y no se
tocó el registro real, las preferencias reales ni ningún archivo fuera de este
informe.

## Método

1. Lectura completa de: `README.md`, `docs/plan.md`, `docs/fase-1.md`,
   `docs/pruebas.md`, `docs/ajustes.md`, `docs/instalador.md`,
   `docs/investigacion.md`, `docs/swarm-status.md`,
   `docs/capturas/README.md`, `packaging/README.md` y `AGENTS.md`.
2. Contraste de cada cifra/afirmación con constantes, modelos, textos y pruebas
   de `src/` (búsquedas con `grep`/lectura), y del instalador con
   `packaging/capturador.iss`.
3. Las cifras de suite no se pueden reproducir aquí por regla (nada de
   `cargo`); cuando hay discrepancia se contrasta además con los informes del
   enjambre (`docs/swarm/reports/FINAL-VERIFY-02.md`).

## Resumen

| id | Hallazgo | Severidad | Tipo |
|---|---|---|---|
| H-01 | El instalador escribe y borra el ajuste de Impr Pant del usuario | Alta | Comprobado |
| H-02 | Controles manuales de Impr Pant en Ajustes: documentados, retirados del código | Alta | Comprobado |
| H-03 | README/fase-1/investigación dicen que Impr Pant no se escribe sin confirmación; el arranque lo escribe solo | Alta | Comprobado |
| H-04 | Cifras vigentes de suite y binario contradictorias (771 vs 776) | Media | Comprobado |
| H-05 | `docs/ajustes.md` describe autoguardado, plantilla y OCR retirados; 7 apartados frente a 4 | Media | Comprobado |
| H-06 | `docs/fase-1.md` sigue presentando Fases 2–5 como no iniciadas | Media | Comprobado |
| H-07 | `docs/pruebas.md` M-06 describe un instalador distinto del real | Media | Comprobado |
| H-08 | `docs/capturas/README.md` afirma que el panel actual mide 660×230/280 | Baja | Comprobado |
| H-09 | Licencias citan `windows 0.62.2 (feature ocr)` y `ocr.rs`, que ya no existen | Baja | Comprobado |
| H-10 | `docs/ajustes.md` dice que el instalador puede ofrecer «Iniciar con Windows» | Baja | Comprobado |
| H-11 | README omite el atajo global `Ctrl+Mayús+S` de guardado | Baja | Comprobado |
| H-12 | Se recomienda «Reintentar registro», que no existe en el panel actual | Baja | Comprobado |

---

## H-01 · El instalador escribe y borra el ajuste de Impr Pant del usuario

- **Severidad:** Alta · **Tipo:** Comprobado (código leído)
- **Evidencia:**
  - `packaging/capturador.iss:11-15` y `:21-22` dicen que el script escribe
    `PrintScreenKeyForSnippingEnabled=0` y lo elimina al desinstalar.
  - `packaging/capturador.iss:125-131` contiene una sección `[Registry]` real:
    `Root: HKCU; Subkey: "Control Panel\Keyboard"; ValueName:
    "PrintScreenKeyForSnippingEnabled"; ValueData: "0"; Flags: uninsdeletevalue`.
    La entrada **no** lleva `Tasks: printscreen`, así que se aplica aunque el
    usuario desmarque la casilla.
  - `docs/instalador.md:27-29`, `:139-143`, `:151`, `:157`, `:164-165`,
    `:210-212` y `:307` afirman que **no** hay `[Registry]` y que el instalador
    nunca lee ni escribe ese interruptor.
  - `packaging/README.md:146-151` y `:153-163` repiten lo mismo («No hay sección
    `[Registry]`», «No modifica el interruptor… no lo lee»).
  - `docs/investigacion.md:41` recomienda **no** escribirlo desde el instalador.
  - `docs/instalador.md:245` y la propia guía del `.iss`
    (`packaging/capturador.iss:155`) prometen que desmarcar la casilla deja la
    configuración de Windows intacta; no es cierto con la entrada actual.
- **Impacto:** el instalador cambia una preferencia del usuario sin consentimiento
  efectivo, sin guardar el valor previo, y al desinstalar borra el valor (puede
  perder el valor que el usuario tuviera antes). Contradice la decisión aprobada
  de `docs/fase-1.md:37-39` y toda la guía de instalación.
- **Propuesta:** eliminar la entrada `[Registry]` (opción alineada con la decisión
  registrada). Si el comportamiento se quiere conservar: condicionarla a
  `Tasks: printscreen`, respaldar el valor previo y restaurarlo al desinstalar,
  y actualizar en bloque `docs/instalador.md`, `packaging/README.md`,
  `docs/fase-1.md`, `docs/investigacion.md` y la guía del `.iss`.

## H-02 · Controles manuales de Impr Pant en Ajustes: documentados pero retirados

- **Severidad:** Alta · **Tipo:** Comprobado
- **Evidencia:**
  - `README.md:35`: «También está en Ajustes → General: Usar, Revertir y el atajo
    alternativo Ctrl+Alt+X».
  - `README.md:37`: «Para volver al comportamiento de Recortes usa Revertir en
    Ajustes → General».
  - `docs/pruebas.md:65`, `:107-110`, `:138`, `:285-287`, `:297-303`, `:310`,
    `:339`, `:350` y `:359` describen `impr-pant-estado`, `impr-pant-usar`,
    `impr-pant-revertir` e `impr-pant-alternativa` como filas de Ajustes →
    General y pasos ejecutables.
  - El código ya no las tiene: `src/settings_view.rs:3051-3075` prueba que la
    tarjeta de Impr Pant desapareció y no vuelve; `src/settings.rs:3247-3267`
    prueba que las filas `impr-pant*` están retiradas.
  - `docs/ajustes.md:137-140` ya documenta lo correcto: «El control manual ya no
    está en Ajustes».
  - Además, textos en ejecución siguen remitiendo a Ajustes:
    `src/ui.rs:2178` (diálogo de «Arreglar Impr Pant») y `src/ui.rs:2907-2924`
    (mensajes de fallo), y `packaging/capturador.iss:153`.
- **Impacto:** el usuario busca controles inexistentes y el respaldo guardado por
  «Arreglar Impr Pant» no se puede revertir desde la interfaz de la app.
- **Propuesta:** o restaurar una acción «Revertir» visible en la UI actual, o
  corregir `README.md`, `docs/pruebas.md` y los textos de `src/ui.rs`/`.iss` para
  remitir a Configuración de Windows. `docs/ajustes.md` es la referencia
  correcta.

## H-03 · Se documenta que Impr Pant no se escribe sin confirmación; el arranque lo escribe solo

- **Severidad:** Alta · **Tipo:** Comprobado
- **Evidencia:**
  - `README.md:37`: «solo lo escribe si lo confirmas».
  - `docs/fase-1.md:11`: «no lee ni modifica la preferencia»; `:37-39`: no se
    vuelve a aplicar en arranques posteriores.
  - `docs/investigacion.md:43`: «no hay escritura ni lectura de esa preferencia».
  - El código hace lo contrario: `src/printscreen.rs:13` y `:492-561`
    (`StartupGate` + `apply_startup`) desactivan Recortes una vez por ejecución
    al arrancar; `src/ui.rs:2027-2061` y `:3923` lo encolan al abrir la ventana.
  - `docs/ajustes.md:122-144` y `docs/pruebas.md:84`, `:98`, `:240-247`
    documentan ese cambio automático y su reversión.
- **Impacto:** expectativa de privacidad/consentimiento equivocada en los
  documentos de entrada; README y especificación contradicen el producto.
- **Propuesta:** actualizar `README.md`, `docs/fase-1.md` y
  `docs/investigacion.md` al comportamiento actual (escritura automática una vez
  por ejecución, respaldo previo, reversión por Configuración de Windows), o
  retirar la escritura automática si prevalece la decisión escrita.

## H-04 · Cifras vigentes de suite y binario contradictorias

- **Severidad:** Media · **Tipo:** Comprobado (contradicción documental; no se
  ejecutó la suite)
- **Evidencia:**
  - `docs/plan.md:15-17` y `docs/pruebas.md:6-9`, `:172-174`: **771 passed,
    0 failed, 3 ignored**, `capturador.exe` de **81 316 864 bytes**
    (2026-12-09 16:02:31), tras `FINAL-VERIFY-01`.
  - `docs/swarm-status.md:168-179`: **776 passed, 0 failed, 3 ignored**,
    **81 298 432 bytes** (2026-12-09 18:25:38), tras `FINAL-VERIFY-02`.
  - Dentro de `docs/swarm-status.md` hay contradicción propia:
    `:3` dice `FINAL-VERIFY-01`, `:104` dice «771/0/3 … sincronizados» y
    `:157`/`:160` tratan 771 como historia, mientras `:168` da 776 como vigente.
  - `docs/swarm/reports/FINAL-VERIFY-02.md:27`, `:52` y `:56` confirma 776 y
    dice que 771 queda como historia.
- **Impacto:** dos «estados verificados» incompatibles; un lector no sabe qué
  cifra creer.
- **Propuesta:** actualizar `docs/plan.md` y `docs/pruebas.md` (cabecera, tabla y
  nota de estado) a 776/0/3 y al binario de 18:25:38, y corregir en
  `docs/swarm-status.md` la cabecera y la fila `:104` a `FINAL-VERIFY-02`.

## H-05 · `docs/ajustes.md` describe funciones retiradas y 7 apartados frente a 4

- **Severidad:** Media · **Tipo:** Comprobado
- **Evidencia:**
  - `docs/ajustes.md:22` presenta la carpeta de autoguardado como actual;
    `:160-183` documenta Autoguardado, Carpeta de autoguardado y Plantilla de
    nombre; `:213-218` documenta OCR como función disponible.
  - El código los retiró: `src/preferences.rs:82-89`, `:177` y `:229`
    (campos `autosave_template`/`autosave_folder` retirados);
    `src/view.rs:579-615`, `src/settings.rs:3782` y
    `src/settings_texts.rs:962-963` son pruebas de que autoguardado/OCR/editor no
    pueden reaparecer; `Cargo.toml:13-21` ya no declara el crate `windows` ni la
    feature `ocr`, y no existe `src/ocr.rs`.
  - La ventana de Ajustes tiene **4** apartados (`src/settings.rs:90-123`:
    General, Apariencia, Capturas, Archivos e historial); `docs/ajustes.md`
    mantiene encabezados separados de Atajos, Historial y Privacidad, que hoy son
    alias (`src/settings.rs:125-133`). `docs/plan.md:156` aún enumera 7.
- **Impacto:** el documento de usuario más detallado de Ajustes enseña opciones
  que no existen y una estructura distinta de la real.
- **Propuesta:** retirar o marcar como histórico lo de autoguardado/plantilla/OCR
  (o enlazar al flujo actual de guardado), y alinear los encabezados con los 4
  apartados reales (p. ej., «Atajos» dentro de Capturas, «Historial» dentro de
  Archivos, «Privacidad» dentro de General).

## H-06 · `docs/fase-1.md` sigue presentando Fases 2–5 como no iniciadas

- **Severidad:** Media · **Tipo:** Comprobado
- **Evidencia:**
  - `docs/fase-1.md:29-33`: «2 — No iniciada», «3 — No iniciada»,
    «4 — No iniciada», «5 — No iniciada».
  - `docs/plan.md:3` dice que el usuario autorizó Fases 2–5 y que una fase se
    marca integrada cuando hay binario y pruebas; `docs/plan.md:137-139` y
    `docs/swarm-status.md:168` describen las Fases 2–5 integradas.
  - `docs/fase-1.md:10` conserva «no hay bandeja en Fase 1» sin marca de
    histórico; `:17-21` reduce la arquitectura a 5 módulos, mientras `src/`
    tiene 39 archivos `.rs`.
- **Impacto:** una especificación que `AGENTS.md` señala como fuente de estado
  da por no hecha la mayor parte del producto.
- **Propuesta:** marcar `docs/fase-1.md` como especificación histórica de Fase 1
  (con enlace a `plan.md` para el estado) o actualizar los cortes de fase y la
  tabla de módulos.

## H-07 · `docs/pruebas.md` M-06 describe un instalador distinto del real

- **Severidad:** Media · **Tipo:** Comprobado
- **Evidencia:**
  - `docs/pruebas.md:528-529`, `:539` y `:582` usan `packaging\dist`, pero
    `packaging/capturador.iss:68-69` define `OutputDir=out` y
    `packaging/README.md:100-119` documenta `packaging\out`
    (el informe `INS-01-installer.md:160-162` ya lo avisó).
  - `docs/pruebas.md:547-550` espera que el instalador abra `ms-settings` y no
    escriba el ajuste de Impr Pant; `packaging/capturador.iss:120` lanza
    `--setup-printscreen` y `:125-131` escribe el registro.
  - `docs/pruebas.md:590-596` dice que `UseSetupPrintScreenFlag` sigue comentado
    y que la instalación solo abre `ms-settings`; el `.iss:120` cablea el flag
    directamente, sin `#define`.
- **Impacto:** el caso de aceptación del instalador valida un artefacto que no
  es el que se compila.
- **Propuesta:** reescribir M-06 a partir del `.iss` actual, en bloque con la
  decisión de H-01, y corregir las rutas a `packaging\out`.

## H-08 · `docs/capturas/README.md` afirma que el panel actual mide 660×230/280

- **Severidad:** Baja · **Tipo:** Comprobado
- **Evidencia:**
  - `docs/capturas/README.md:307-308`: «los constantes actuales: `PANEL_SIZE`
    660×230 y `PANEL_SIZE_EXPANDED` 660×280»; `:5-6` repite 660×230/280.
  - El código vigente es `628×198` / `628×248`
    (`src/ui.rs:41-42`), y `docs/plan.md:48` y `docs/swarm-status.md:78` lo
    confirman. El mismo documento, en `:19`, ya dice que CAP-05 midió
    628×241 pt con banda, así que se contradice a sí mismo.
  - `:341` menciona el icono de OCR entre las acciones actuales del panel; el
    OCR está retirado (ver H-05).
- **Impacto:** documentación de capturas que declara actual un tamaño de dos
  rediseños atrás.
- **Propuesta:** actualizar las constantes a 628×198/248 (+43 → 241/291), marcar
  las capturas de 660 pt como históricas y retirar la mención de OCR.

## H-09 · Licencias citan `windows 0.62.2 (feature ocr)` y `ocr.rs` inexistentes

- **Severidad:** Baja · **Tipo:** Comprobado
- **Evidencia:**
  - `docs/instalador.md:108` cita `ocr.rs` entre los archivos fuente posteriores
    al binario release; ese archivo no está en `src/`.
  - `docs/instalador.md:342` y `packaging/README.md:264` listan
    `windows 0.62.2 (feature ocr)` como dependencia; `Cargo.toml:13-21` ya no
    declara el crate `windows` ni la feature `ocr`.
- **Impacto:** la tabla de licencias del instalador no corresponde al árbol.
- **Propuesta:** regenerar la lista desde `Cargo.lock` actual y quitar las
  referencias a OCR/`ocr.rs`.

## H-10 · `docs/ajustes.md` dice que el instalador puede ofrecer «Iniciar con Windows»

- **Severidad:** Baja · **Tipo:** Comprobado
- **Evidencia:** `docs/ajustes.md:42-44` («el instalador puede ofrecerla, pero
  solo con consentimiento explícito»). `packaging/capturador.iss` no tiene
  tarea ni escritura de inicio de sesión: su único valor `Run` se consulta al
  desinstalar (`:183-186`). El inicio con Windows se activa desde Ajustes
  (`src/settings.rs:958-969`, `src/startup.rs`).
- **Propuesta:** corregir la frase a «se activa desde Ajustes».

## H-11 · README omite el atajo global `Ctrl+Mayús+S`

- **Severidad:** Baja · **Tipo:** Comprobado
- **Evidencia:** la tabla de `README.md:5-11` solo lista `Ctrl+S` local. El atajo
  global de guardado existe por defecto:
  `src/preferences.rs:205` y `:340` (`DEFAULT_HOTKEY_SAVE_BATCH =
  "Ctrl+Mayús+S"`), y lo documentan `docs/ajustes.md:83-90` y
  `docs/pruebas.md:494-497`.
- **Propuesta:** añadir la fila «Guardar captura o lote desde cualquier
  aplicación — `Ctrl+Mayús+S`» o una nota que distinga el guardado local del
  global.

## H-12 · Se recomienda «Reintentar registro», que no existe en el panel actual

- **Severidad:** Baja · **Tipo:** Comprobado (solo la existencia del botón; la
  alcanzabilidad de la vista legacy no se probó)
- **Evidencia:** `README.md:35`, `docs/investigacion.md:43` y
  `packaging/capturador.iss:151` piden pulsar «Reintentar registro». La cadena
  solo aparece en la vista legacy `src/view.rs:271` (y en `src/i18n.rs:169`);
  el panel actual `src/panel_view.rs` no tiene esa acción, y Ajustes solo
  muestra el estado como información (`src/settings.rs:986-995`).
- **Propuesta:** retirar la instrucción de README/investigación/guía del
  instalador o añadir un botón de reintento en el panel o en Ajustes.

---

## Comprobado sin hallazgo

- `AGENTS.md` es mínimo y coherente: remite a `docs/plan.md`, `docs/fase-1.md`,
  `docs/pruebas.md` y `docs/swarm-status.md`, sin duplicar cifras. (Su remisión a
  `fase-1.md` hereda el problema H-06, pero el archivo en sí no contradice nada.)
- Atajos por defecto: `Impr Pant`, `Ctrl+Impr Pant`, `Ctrl+Mayús+Impr Pant`,
  `Ctrl+S` local y `Ctrl+Mayús+S` global coinciden con `README.md` (salvo la
  omisión H-11) y con `src/preferences.rs:199-205`; `Ctrl+S` está reservado
  (`src/hotkeys.rs:46-48`).
- Tamaños vigentes: panel 628×198/248 y banda +43 → 241/291
  (`src/ui.rs:41-42`, `src/panel_view.rs:220`), HUD 334×68 y pin 440×310
  (`src/ui.rs:51`, `src/pin_runtime.rs:132`), galería 560×266
  (`src/gallery.rs:45-67`), aviso 364 (`src/toast.rs:2119`).
- Revisión de Rune: `README.md:17` coincide con `Cargo.toml:10` y `:25-33`
  (`a32440d3cf787e90bb9eafcf6618ea1b67eadfac`).
- Mutex de instancia: `Local\Capturador.Phase1.9d018c` coincide entre
  `src/platform.rs:40`, `packaging/capturador.iss:60` y
  `docs/instalador.md:173`.

## Límites

- No se ejecutó `cargo`, no se compiló el instalador y no se abrió la app; los
  recuentos de suite y los tamaños de binario se contrastan entre documentos e
  informes, no se miden aquí.
- No se probó en vivo la banda de Impr Pant, el foco, la bandeja ni el
  instalador: eso sigue en la validación manual pendiente del usuario.
- No se leyó `Cargo.lock` para resolver si `windows 0.62.2` sigue como
  dependencia transitiva; H-09 se limita a lo declarado en `Cargo.toml` y a la
  feature `ocr` que ya no existe.
