# OCR-CANCEL-01 · Cancelación cooperativa y timeout del OCR

Fecha: 2026-12-09 · Alcance: `src/ocr.rs` y `src/ocr_worker.rs` (escritor
único). No se editó ningún otro archivo de código. Sin release ni instalador; sin
registro ni preferencias reales.

## Resultado

Cancelación cooperativa por trabajo, timeout siempre activo y contrato explícito
para `ui.rs`. No se crean hilos ni handles nuevos: el bucle sigue en el hilo
worker MTA y el guardián `capturador-ocr-mta` no se toca.

## Cambios

### `src/ocr.rs`

- `ocr.rs:245-250`: constantes `DEFAULT_TIMEOUT_BASE` (10 s),
  `DEFAULT_TIMEOUT_PER_MEGAPIXEL` (2 s), `DEFAULT_TIMEOUT_MAX` (120 s) y
  `CANCEL_GRACE` (5 s).
- `ocr.rs:270-279`: `default_timeout(width, height)` proporcional al área
  (redondeo a megapíxeles) y acotado. 4K ≈ 26,6 s; 5K ≈ 39,4 s; tope 120 s.
- `ocr.rs:285-354`: `OcrCancel` (testigo `Arc<AtomicBool>`, clonable, cancelar
  idempotente) y `OcrControl` (testigo + plazo propio opcional). `with_timeout`
  permite pruebas deterministas.
- `ocr.rs:260-263, 362-409`: operaciones `RecognizeAsync.cancel` y
  `RecognizeAsync.timeout` y constructor del `OcrError::Engine` correspondiente
  (con variante «Windows no confirmó la cancelación»).
- `ocr.rs:1200-1385`: `WaitPolicy`/`WaitStep` (decisión pura) y
  `wait_for_ocr`. Al cancelar o vencer el plazo se llama una vez a
  `IAsyncOperation::Cancel()`; se espera el estado terminal como máximo
  `CANCEL_GRACE`. Si la operación completa después de pedir cancelación, el
  texto se descarta. Estados desconocidos y errores async conservan su
  clasificación (`StandaloneUnsupported` incluida).
- `ocr.rs:1799`: `recognize_with_bitmap` usa el bucle común; el tipo
  `windows_future::IAsyncOperation` no se nombra (no es dependencia directa) y
  se pasa por cierres.
- `ocr.rs:1865`: `recognize_in_apartment` comprueba la cancelación antes de
  crear motor/bitmap y sólo cierra el bitmap a mano si la operación async quedó
  terminal; si no, suelta la referencia local y la operación conserva la suya.
  También se cierra en el camino de error terminal (antes se filtraba el
  `Close`).
- `ocr.rs:973-1044`: `recognize_rgba_with_control` /
  `recognize_rgba_bytes_with_control`. Una cancelación previa se informa sin
  tocar WinRT (después de validar), lo que hace la prueba determinista.
- `ocr.rs:223-231, 504, 707-748`: el mensaje de idioma ausente ya no pide
  reiniciar para reconocer (M-11); dice que Capturador no instala, no cambia de
  idioma ni puede confirmar la instalación. El aviso de caché («reinicia para
  repetir el diagnóstico») queda sólo en `OcrAvailability::message`/`message_for`.

### `src/ocr_worker.rs`

- `ocr_worker.rs:106-145`: `Recognize` recibe `&OcrControl`; `Job` guarda su
  control y `OcrJobHandle` (`Clone + Send + Sync`) expone `cancel` e
  `is_cancelled`.
- `ocr_worker.rs:153-192`: `run_ocr` conserva su firma actual (la que usa
  `ui.rs`) y `run_ocr_cancellable` devuelve el handle. Ambos aplican el timeout.
- `ocr_worker.rs:294-335`: un trabajo cancelado **en cola** no llama al backend y
  entrega `Err` una sola vez; un trabajo en ejecución propaga el testigo. `done`
  sigue invocándose exactamente una vez y el worker sobrevive.
- `ocr_worker.rs:401-419`: `ui_message` explica cancelación y timeout sin el
  «Vuelve a intentarlo» genérico.

## Contrato para `ui.rs` (no editado)

1. En `run_ocr`, sustituir `run_ocr(...)` por `run_ocr_cancellable(...)` y
   guardar el `OcrJobHandle` en el estado (por ejemplo `ocr_job: Option<OcrJobHandle>`).
2. Para cancelar (Escape, botón, nueva captura): `state.ocr_job.take()` y
   `job.cancel()` desde el hilo de la app. Es no bloqueante e idempotente.
3. `done` se invoca igualmente una vez en cancelación y timeout: ahí hay que
   limpiar `busy` y el handle. El error llega como `OcrError::Engine` con
   `operation == "RecognizeAsync.cancel"` o `"RecognizeAsync.timeout"`
   (`ui_message` ya los redacta).
4. Estado que queda: no se escribe `ocr_text` nuevo; lo que `ui.rs` haya
   conservado o borrado antes de lanzar el OCR no lo toca el worker. No hay un
   segundo callback si se cancela después de terminar. Los demás trabajos de la
   cola siguen ejecutándose.
5. Si se quiere cancelar sin handle (código actual), el timeout sigue liberando
   `busy`, pero no hay cancelación manual.

## Pruebas ejecutadas

- `cargo test --locked --features ocr ocr` → **59 ok, 0 fallos, 1 ignorada**
  (incluye `ocr::tests` y las pruebas OCR de `panel_view`/`ui`).
- `cargo test --locked --features ocr ocr_worker` → **13 ok, 0 fallos**
  (serialización, cancelación en cola, cancelación en ejecución, cancelación
  tardía sin doble callback, mensajes).
- `cargo test --locked --features ocr` → **829 ok, 0 fallos, 4 ignoradas**.
- `cargo check --locked` (sin feature) → OK, para cubrir la rama no-OCR.

Nota: durante la sesión hubo una compilación ajena en curso (bloqueo de archivo) y
un fallo transitorio de `settings_view`/`history_runtime` mientras otro worker
los editaba; la última ejecución completa es la limpia de arriba.

## Límites y no verificado

- La cancelación real contra `RecognizeAsync` no se ha ejercitado en vivo: el
  bucle se prueba con una operación doble determinista y el backend real sólo
  con las pruebas OCR existentes (es-ES). Cancelar una imagen grande en vivo
  queda pendiente.
- Imagen 4K real (cabe: 33.177.600 B ≤ 32 MiB) y 5K (se rechaza por memoria):
  la validación pura está cubierta; el motor no se ejercitó con ellas.
- El truncado visual del mensaje largo (I-1) es de `panel_view.rs`: sigue
  pendiente y no se tocó. `summary_es`/tooltip no se añadieron.
- M-10 (caché del fallo del guardián MTA) no se cambió: fuera del alcance.
