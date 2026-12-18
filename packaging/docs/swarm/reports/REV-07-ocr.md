# REV-07 · Revisión a fondo de OCR

Fecha: 2026-12-09 · Alcance: `src/ocr.rs`, `src/ocr_worker.rs` y su integración
(`ui.rs`, `panel_view.rs`, `clipboard.rs`, `view.rs`). Solo lectura: no se edita
código. Equipo de referencia: es-ES disponible, en-US ausente; no se descarga ni
instala nada. Sin release ni instalador (fuera de alcance).

## Resultado

- **Bloqueantes: ninguno.**
- Importantes: **3** (I-1, I-2, I-3).
- Menores: **8** (M-4 … M-11).
- Descartado tras comprobarlo: la carrera «Remove mientras el OCR está en vuelo»
  no es alcanzable: `apply_toast_action` (`ui.rs:1528-1531`) y
  `apply_gallery_action` (`ui.rs:1575-1578`) empiezan con `if self.busy { return; }`.

## Hallazgos importantes

### I-1 · El mensaje de `LanguagePackMissing` se trunca y no hay dónde leerlo completo
- **Severidad:** importante · **Fallo comprobado** (por código; no capturado en pantalla).
- **Evidencia:** `panel_view.rs:904-929`: la línea de estado es una fila de 16 pt con
  `text(status)…truncate()`. `truncate()` fija `Elide::End` (rune `el/text/wrap.rs:185-193`).
  El mensaje de `LanguagePackMissing::message_es` (`ocr.rs:306`) supera los 500 caracteres
  (ruta de Configuración incluida) y no tiene tooltip. `State::message` solo se pinta ahí;
  la otra superficie (`view.rs:316`) es un módulo muerto.
- **Arreglo propuesto:** permitir 2-3 líneas con `.wrap()` y altura suficiente, o tooltip
  con el texto completo, o abrir el detalle en una ventana/editor; la línea corta queda
  para estados breves.

### I-2 · Sin cancelación ni timeout del OCR: `busy` puede quedar bloqueado para siempre
- **Severidad:** importante · **Fallo comprobado** (de diseño; ya figuraba como pendiente
  en la auditoría de rendimiento).
- **Evidencia:** `ocr.rs:1358-1385`: bucle sobre `Status()` con `sleep(1 ms)`, sin plazo ni
  `Cancel()`. `ocr_worker.rs:38`: «No hay cancelación». `ui.rs:1193-1245`: `busy = true`
  hasta el callback; con `busy` se bloquean captura, limpiar y acciones del panel.
- **Arreglo propuesto:** conservar el `IAsyncOperation` y llamar `Cancel()` tras un plazo
  proporcional a los píxeles, devolviendo un `Engine` error y liberando `busy`. Alternativa
  mínima: token de generación para poder iniciar otra captura y descartar el resultado viejo.

### I-3 · El texto reconocido no se pinta en ninguna superficie viva
- **Severidad:** importante · **Fallo comprobado** (B-5 ya registrado).
- **Evidencia:** `panel_view.rs` no muestra `ocr_text`; solo añade el botón
  `panel-copy-ocr` si no está vacío (`panel_view.rs:855-866`). `view.rs:316` sí lo pinta,
  pero `mod view` (`main.rs:100`) no se usa en ninguna `AppSpec` (rg `crate::view`: sin usos).
- **Arreglo propuesto:** mostrar el texto en un área de solo lectura con scroll (panel o
  editor) antes de copiar; el usuario no puede comprobar qué se reconoció.

## Hallazgos menores

- **M-4 · `ocr_last` ignora la selección** · menor · **fallo comprobado**.
  `ui.rs:1169-1179` usa `batch.last()`, pero `panel_view.rs:830` dice «captura seleccionada
  (o la última)» y `panel_target()` (`ui.rs:693-705`) es lo que usan pin (`ui.rs:750`) y
  editor (`ui.rs:705`). Arreglo: usar `panel_target()` o corregir comentario y nombre.
- **M-5 · Faltan claves i18n de OCR** · menor · **fallo comprobado**.
  `panel_view.rs:841,843,861` usan `tr_or` con `action.ocr_busy`, `action.ocr` y
  `action.copy_ocr`; no existen en el catálogo de `i18n.rs` (rg sin coincidencias), así que
  con `Language::En` los tooltips siguen en español. Arreglo: añadir las tres entradas ES/EN.
- **M-6 · OCR desde galería/aviso copia al portapapeles sin acción de copiar** · menor ·
  **fallo comprobado**. `ui.rs:1182-1190` (`ocr_capture` → `run_ocr(path, true)`) y
  `ui.rs:1229` (`copy_ocr_text`); los botones dicen solo «Reconocer texto (OCR)»
  (`gallery.rs:885`, `toast.rs:1022`). Sin confirmación visible si el panel está oculto.
  Arreglo: `copy_after = false` o rotular «Reconocer y copiar texto».
- **M-7 · `ocr_text` sobrevive a la captura que lo originó** · menor · **fallo comprobado**.
  `ui.rs:1622-1635`: `Remove` solo limpia si el lote queda vacío; retirar la captura OCR
  dejando otras conserva su texto y el botón de copia lo publica. Arreglo: limpiar cuando
  los ids retirados incluyan la captura de origen (o guardar el id junto al texto).
- **M-8 · La prueba OCR real es casi vacua** · menor · **fallo comprobado** (ejecutada).
  `ocr.rs:2028-2032`: `upper.contains("HOLA") || upper.contains("MUNDO") || !text.is_empty()`;
  la salida real de es-ES fue solo «MUNDO». Arreglo: exigir al menos una palabra esperada y
  documentar que la precisión del motor varía, o renombrar la prueba a «no aborta».
- **M-9 · `availability()` no se usa en producción** · menor · **fallo comprobado** (rg).
  Solo la usan las pruebas; no hay aviso previo de paquete ausente y el usuario lo descubre
  al fallar. Arreglo opcional: consultarla en el worker al abrir el panel o al elegir idioma.
- **M-10 · El guardián MTA cachea un fallo transitorio** · menor · **sospecha defensiva**
  (documentada en OCR-02). `ocr.rs:932-980`: si `spawn` falla o tarda más de 5 s,
  `MTA_KEEPER` guarda `false` y todo OCR del proceso falla. Arreglo: no cachear el fallo;
  reintentar en la llamada siguiente.
- **M-11 · El mensaje pide reiniciar aunque no haga falta** · menor · **fallo comprobado**.
  `ocr.rs:199-201` dice «cierra y vuelve a abrir Capturador», pero `ocr.rs:839-840` explica
  que el reconocimiento no usa la caché y el reintento funciona de inmediato. Arreglo: pedir
  solo repetir el reconocimiento; reservar el reinicio para el diagnóstico de disponibilidad.

## Verificado con evidencia ejecutada

- `cargo test --locked --features ocr ocr::tests::` → **28 ok, 0 fallos, 1 ignorada**.
- `… winrt_survives_a_second_thread_after_the_first_one_exits -- --test-threads=1` → **ok**
  (regresión MTA en solitario; que sin guardián aborta lo documenta `OCR-02-crash.md`, no
  reproducible sin editar código).
- `… real_ocr -- --ignored --nocapture` → es-ES: **«MUNDO»**; en-US:
  **`LanguagePackMissing` con disponibles `["es-ES"]`**; sin fallback ni descarga.
- `cargo test --locked ocr` (sin feature) → **7 ok**; `ocr_worker::tests` → **9 ok**;
  `text_bytes` → **3 ok**.
- `availability()` real: backend **WinRt**, observados **`["es-ES"]`**, `query_error: None`;
  el mensaje para en-US nombra la ruta exacta de Configuración.
- Solo `CF_UNICODETEXT`: `publish_text` declara un único formato (`clipboard.rs:383-389`) y
  `text_bytes` (`clipboard.rs:364-380`) cubre UTF-16LE + NUL, emoji y rechazo de vacío/NUL.
- Botón OCR deshabilitado con `busy` y etiqueta «Reconociendo texto…»
  (`panel_view.rs:834-848`); botón de copia solo con texto y deshabilitado con `busy`
  (`panel_view.rs:853-866`); sin la feature el panel explica la limitación.

## No verificado / pendiente manual

- **M-05:** pegar en Notepad el texto copiado y comprobar acentos/emoji; la suite no toca el
  portapapeles real.
- **Imágenes grandes:** probar OCR real con una captura 4K (cabe justo: 33.177.600 B ≤ 32 MiB)
  y una 5K (debe rechazarse con mensaje). La validación pura está cubierta; el motor no se
  ejercitó con ellas.
- Ver en la app real la aparición/desaparición del botón de copia y el recorte visual de I-1.
- No se compiló release ni el instalador.
