# OCR-UI — copiar el texto reconocido

Fecha 2026-12-08. Solo se escribieron `src/clipboard.rs`, `src/ui.rs`,
`src/panel_view.rs` y este informe.

## API (clipboard.rs)
- `pub fn publish_text(owner: HWND, text: &str, expected_sequence: u32) -> Result<(), String>`:
  publica **solo `CF_UNICODETEXT`** con la mecánica eager de `publish_paths` (un
  `HGLOBAL`, `EmptyClipboard` + `SetClipboardData`, reintentos de `OpenClipboard`,
  rechazo de secuencia 0 y de cambio de secuencia). Sin `CF_HDROP`, DIB ni PNG.
- `fn text_bytes(&str)` privada y pura: UTF-16LE + un NUL final; rechaza vacío y NUL embebido.
- Decisión: no se añaden `CanUploadToCloudClipboard`/`CanIncludeInClipboardHistory`
  (que sí lleva `publish_paths`) porque el encargo pide solo `CF_UNICODETEXT`;
  excluir el texto del historial es una línea más si el hub lo quiere.

## ui.rs
- `State::copy_ocr_text(&mut self)` (síncrona, hilo de la UI): con `busy` no hace nada;
  `ocr_text` vacío → «Aún no hay texto reconocido. Usa «Reconocer texto (OCR)» en una
  captura.»; sin ventana del panel → mensaje que lo nombra (no toca el portapapeles);
  con ventana → `publish_text(hwnd, &ocr_text, clipboard::sequence())` vía
  `WindowHandle::with_raw_handle` y «Texto reconocido copiado al portapapeles.» o el error.
- `ocr_text` se olvida al iniciar reconocimiento (`ocr_last`), en `clear()` y, por el
  mismo motivo, donde el lote desaparece: captura que reemplaza el lote e inicio de sesión.

## panel_view.rs
- Botón en la fila de acciones tras `panel-ocr`: glifo `icons::COPY` con clave propia
  **`panel-copy-ocr`** (el glifo compartido con «Recopiar» usaría `panel-cap-copy`),
  tooltip `tr_or(lang, "action.copy_ocr", "Copiar texto reconocido")` y `s.copy_ocr_text()`.
- **Solo existe si `!s.ocr_text.is_empty()`** y se deshabilita con `busy`. Sin OCR o sin
  feature el texto nunca se llena: no aparece y `ocr_selected` ya explica la compilación.
- Cabida: primario + 8 iconos ≈390 de 600 pt; con el noveno ≈426, así que **cabe y no hace
  falta sustituir el botón OCR** (230/273 pt, ambos temas). Lo fija la prueba de layout.

## Pruebas (verde)
- `clipboard::tests` (12 OK, 1 ignorada): UTF-16LE + NUL, emoji/surrogados (D83D DE00),
  vacío y NUL embebido rechazados. No se publica nada real.
- `panel_view::tests` (22 OK): sin texto no hay botón y con texto sí, en ambos temas;
  despacha (sin ventana el mensaje lo demuestra) y se deshabilita con `busy`; con texto la
  fila (primario→OCR→copia→papelera→estado) queda dentro de la tarjeta con 1 pt de holgura
  con y sin banda, en ambos temas.
- `ui::tests`: mensajes accionables sin texto y sin ventana; `clear()` y el inicio de sesión olvidan el texto.
- `cargo test --locked`: **616 OK, 3 ignoradas, 0 fallos**; `cargo check --locked` y
  `--features ocr`: OK; `cargo build --locked` debug: OK. También `cargo test --locked
  --features ocr copy_ocr_text` y `panel_view::tests` (22 OK). Sin release ni ejecutar la app.

## Pendiente (manual)
OCR sobre una captura → aparece el botón → clic → pegar en Notepad (texto íntegro con
acentos y emoji); tras capturar de nuevo sin OCR, el botón desaparece. Eso decide M-05:
la suite no prueba el portapapeles real.
