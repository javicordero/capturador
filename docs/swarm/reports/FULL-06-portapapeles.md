# FULL-06 · Portapapeles (DIB/PNG, secuencia, propiedad, rutas, memoria, errores y pruebas)

Fecha 2026-12-09. Revisión de **SOLO LECTURA**: no se modificó código, configuración ni
documentación; el único archivo escrito es este informe. **No se ejecutó cargo, build ni
tests, y no se lanzó la app**: todos los hallazgos son lectura estática. No se tocó el
portapapeles real de la sesión.

Alcance revisado:

- `src/clipboard.rs` completo (768 líneas).
- Usos en `src/ui.rs` (publicación, copia de rutas, captura, aviso y galería).
- Ventana propietaria en `src/platform.rs:660-685`.
- Contrato en `docs/fase-1.md:8,23,25` y pruebas manuales en `docs/pruebas.md:17,232,600-708`.
- Contexto previo verificado contra el código actual: `REV-02-portapapeles.md` y
  `CLIP-SEQ-01.md`. No se reutiliza ninguna afirmación sin comprobarla en el código de hoy.

## Resumen

- **Sin defecto bloqueante ni importante comprobado.**
- La sospecha de `REV-02 [2]` (secuencia 0) está resuelta en el código actual:
  `sequence_unchanged` compara por igualdad y acepta `(0, 0)` (`clipboard.rs:289-295`,
  prueba en `clipboard.rs:555-562`).
- `REV-02 [1]` (copia OCR en el hilo de Rune) ya no aplica: el OCR se retiró y no hay
  llamadores de `publish_text` en `src/`.
- `REV-02 [3]` (pico de memoria) sigue vigente y es el hallazgo 1.
- `REV-02 [4]` (sin `CF_TEXT`/`CF_BITMAP`) sigue siendo una decisión, no un defecto: los
  destinos modernos usan los formatos publicados.
- Hallazgos nuevos: doble lectura del archivo PNG, pánico sin RAII, mensajes a medio
  localizar, errores Win32 sin código, código muerto tras retirar OCR y huecos de prueba.

## Hallazgos

### 1 · menor · Comprobado · El RGBA sobrevive a la materialización de DIBV5, DIB y PNG

- **Dónde:** `src/clipboard.rs:306-347` (decodifica en 306-310, construye los formatos en
  311-343 y solo suelta los píxeles en 344-346).
- **Evidencia:** los dos DIB se serializan desde `pixels` y el PNG se copia a otro
  `HGLOBAL` antes de `drop(pixels)`. En el pico conviven RGBA + DIBV5 + DIB + PNG. Para
  3840×2160 la aritmética da 33 177 600 B de RGBA, 33 177 724 B de DIBV5 y 24 883 240 B
  de DIB: ~86,9 MiB más el PNG (cifra calculada, no medida en esta revisión). En 8K el
  pico se cuadruplica. No es una fuga: todo se libera al final, pero es un pico evitable.
- **Propuesta:** materializar primero los dos DIB, `drop(pixels)`, y después HDROP, PNG y
  los formatos pequeños; ensamblar el array final en el orden actual (el orden de
  `SetClipboardData` no cambia). Alternativa: usar `GMEM_ZEROINIT` para evitar el
  recorrido extra de `buffer.fill(0)` (`clipboard.rs:64`).

### 2 · menor · Comprobado · Código muerto tras retirar el OCR

- **Dónde:** `src/clipboard.rs:257-264` (`dib`), `379-392` (`text_bytes`),
  `394-405` (`publish_text`); comentario obsoleto en `src/capture_modes.rs:2514-2515`.
- **Evidencia:** `publish_text` no tiene llamadores en `src/` (solo se usa desde sus
  propias pruebas y desde `text_bytes`); `dib` solo se usa en `clipboard::tests`
  (`clipboard.rs:514,543,657-766`). El comentario de `capture_modes.rs` dice que la mitad
  DIB «needs `clipboard::dib`», pero ese archivo no lo llama. El OCR y sus acciones se
  retiraron (`ED-REMOVE-01`, pruebas anti-regresión en `ui.rs:4211-4215`).
- **Propuesta:** borrar `publish_text` y `text_bytes` (o moverlos a `#[cfg(test)]` si se
  quieren conservar), poner `dib` bajo `#[cfg(test)]` y corregir el comentario de
  `capture_modes.rs`. Evita que una reincorporación futura del OCR use una ruta sin
  probar en producción.

### 3 · menor · Sospecha · El PNG y los DIB se leen de dos aperturas distintas del mismo archivo

- **Dónde:** `src/clipboard.rs:306` (`ImageReader::open(last)`) y `317`
  (`Memory::from_file(last)`), con la segunda apertura en `73-85`.
- **Evidencia:** `last` se decodifica para los DIB y, más tarde, se vuelve a abrir para
  copiar el bloque PNG. `from_file` toma `metadata().len()` y hace `read_exact` (75-84).
  Si el archivo cambia entre ambas operaciones, el PNG puede no corresponder a los DIB;
  si crece, `read_exact` copia solo la longitud antigua y publica un PNG truncado sin
  error; si encoge, falla la publicación entera. Los PNG del lote son temporales de la
  app, así que la ventana es pequeña, pero existe y no está cubierta por prueba.
- **Propuesta:** leer el archivo una sola vez y usar esos mismos bytes para decodificar
  y para el bloque PNG (`image::load_from_memory` + `Memory::new`), o verificar
  longitud/mtime antes de `SetClipboardData`. La lectura única sube el pico en el tamaño
  del PNG; hay que sopesarlo con el hallazgo 1.

### 4 · menor · Sospecha · Un pánico del worker deja `busy` atascado y filtra el HWND propietario

- **Dónde:** `src/platform.rs:681-683` (`write(owner)` seguido de `DestroyWindow`), y
  `src/ui.rs:2755` (`busy = true`), `2763-2772` (solo `handle.update` lo devuelve a
  `false`).
- **Evidencia:** `DestroyWindow` no está en un guard: si `write` entra en pánico se
  pierde el HWND message-only. Si el pánico ocurre en `publish`/`transfer`, el hilo del
  portapapeles muere antes de `handle.update` y `busy` queda `true` para siempre; la app
  rechaza capturas, guardados y copias hasta reiniciar. `recover_stale_capture`
  (`ui.rs:2542-2545`) solo cubre el worker de captura, no el de portapapeles. La
  probabilidad es baja (los caminos actuales no hacen `unwrap` en datos externos), pero
  el coste de un guard es mínimo.
- **Propuesta:** `struct Owner(HWND)` con `Drop` que llame a `DestroyWindow`; envolver el
  cuerpo del worker en `catch_unwind` o usar un guard que reponga `busy = false` y
  publique el mensaje de error al soltarse.

### 5 · menor · Comprobado · Mensajes del portapapeles a medio localizar

- **Dónde:** `src/ui.rs:2769` (éxito de copia única), `2724` y `2770` (detalle de error),
  `src/i18n.rs:203-212` (claves `error.clipboard` y `error.clipboard_paths`).
- **Evidencia:** el éxito de una sola captura es literal en español
  (`"Captura copiada como imagen y como archivo."`) y no tiene clave i18n, mientras el de
  varias usa `message.batch_copied` (`ui.rs:2767`). Los errores se envuelven con claves
  i18n, pero el detalle viene en español de `clipboard.rs` (todos sus `Err`), así que una
  UI inglesa muestra p. ej. «The batch is still available. Portapapeles ocupado…». Las
  claves `error.clipboard*` existen y se prueban para marcadores (`i18n.rs:1187-1206`),
  pero ningún código las usa.
- **Propuesta:** añadir una clave para el éxito único (p. ej. `message.copied`), usar o
  retirar `error.clipboard*`, y decidir si los detalles de `clipboard.rs` se localizan o
  se documentan como español fijo.

### 6 · menor · Comprobado · `transfer` y la entrega real no tienen prueba automatizada

- **Dónde:** `src/clipboard.rs:435-481`; pruebas en `483-768`.
- **Evidencia:** las pruebas cubren serialización pura (DIB, DIBV5, HDROP, texto,
  secuencia) y `Memory::from_file`, pero no `transfer`: `OpenClipboard`, `EmptyClipboard`,
  `SetClipboardData`, reintentos, fallo parcial, `owner` nulo ni el guard de secuencia
  integrado. La entrega real a Notepad/Word/Explorer/Paint sigue siendo manual
  (`docs/pruebas.md:232,600-708`; M-05/M-07) y no se ejecutó aquí. La publicación en una
  estación separada ya falló con acceso denegado (`docs/pruebas.md:17`). CLIP-SEQ-01
  reportó 14 pruebas de `clipboard::tests` (1 ignorada) y 733 totales; no lo re-ejecuté.
- **Propuesta:** añadir al menos una prueba de `owner` nulo (no toca el portapapeles):
  `transfer(std::ptr::null_mut(), 0, [(1, "X", Memory::new(b"x").unwrap())])` debe ser
  `Err`; cubrir `path_lines` con NUL/CR/LF y `dropfiles` con ruta relativa; y mantener
  M-05/M-07 como pendiente manual con consentimiento, porque el portapapeles es de la
  sesión y `LOCALAPPDATA` aislado no lo aísla.

### 7 · menor · Comprobado · Los errores Win32 se descartan

- **Dónde:** `src/clipboard.rs:126-135` (`RegisterClipboardFormatW`),
  `444-454` (10 intentos de `OpenClipboard`) y `467-477` (`SetClipboardData`).
- **Evidencia:** tras 10 intentos el error siempre dice «Portapapeles ocupado», aunque
  `OpenClipboard` también falla por acceso denegado u otras causas (el caso real de
  `docs/pruebas.md:17`). Un `SetClipboardData` rechazado solo se nombra por formato, sin
  `GetLastError`. `Memory::with_len` tampoco incluye el código de `GlobalAlloc`
  (`clipboard.rs:52-55`).
- **Propuesta:** capturar `std::io::Error::last_os_error()` justo tras cada fallo y
  añadirlo al mensaje («ocupado o sin acceso: {error}»), conservando el texto actual como
  prefijo para no romper la i18n existente.

### 8 · menor · Sospecha · Un fallo al preparar la imagen cancela también `CF_HDROP`

- **Dónde:** `src/clipboard.rs:306-310` (decodificación antes de construir cualquier
  formato) y `311-343`.
- **Evidencia:** si el PNG de `last` falta, está corrupto o no se puede decodificar,
  `publish` devuelve `Err` antes de `transfer` y no se publica ni la lista de archivos,
  aunque el resto de PNG del lote exista. Puede ser una decisión deliberada
  (publicación atómica según `docs/fase-1.md:8`), pero no está documentada como tal y el
  usuario no tiene forma de copiar los archivos si la última captura está dañada salvo
  quitarla del lote.
- **Propuesta:** decidir y documentar: mantener atomicidad, o publicar al menos
  `CF_HDROP`/texto cuando la imagen falle e informar del fallo parcial en el mensaje.

## Correcto, con evidencia

- **DIB 24 bpp (`CF_DIB`)**: `BITMAPINFOHEADER` de 40 B, `biWidth/Height` positivos
  (filas de abajo arriba), `biPlanes=1`, `biBitCount=24`, `BI_RGB`, `biSizeImage`, relleno
  a múltiplo de 4 y BGR (`clipboard.rs:185-253`; pruebas `653-719`).
- **DIBV5 32 bpp (`CF_DIBV5`)**: cabecera de 124 B, `BI_BITFIELDS`, máscaras
  R/G/B/A, `LCS_sRGB`, `LCS_GM_IMAGES`, alfa 255 y reservado 0 (`clipboard.rs:228-236`;
  pruebas `721-746`). El valor 0x73524742 es el constante `'sRGB'` documentado, no un
  error de endianness.
- **CF_HDROP**: `DROPFILES` de 20 B, `pFiles=20`, `fWide=1`, rutas UTF-16 absolutas en
  orden y doble NUL final (`clipboard.rs:137-156`; prueba `636-652`).
- **Texto de rutas**: `CF_UNICODETEXT` UTF-16LE, una ruta por línea con CRLF, NUL final;
  rechaza vacío, rutas relativas y NUL/CR/LF (`clipboard.rs:350-371`; prueba `619-635`).
- **Secuencia**: la comparación por igualdad cierra la carrera en todos los casos,
  incluido 0; se comprueba **después** de abrir el portapapeles, así que ningún otro
  escritor puede cambiar el contenido entre la comprobación y `EmptyClipboard`
  (`clipboard.rs:266-295,455`; pruebas `555-572`).
- **Propiedad del HGLOBAL**: solo se anula el handle tras un `SetClipboardData` correcto;
  si falla, `Memory::drop` libera el bloque (`clipboard.rs:105-114,462-472`). En el camino
  normal no hay fuga; la sonda `memory_probe_4k_dib` es manual/ignorada y no se ejecutó.
- **Solo eager**: no hay `SetClipboardData(formato, NULL)` ni renderizado diferido; el
  `debug_assert` de `clipboard.rs:463-466` lo protege en debug. Correcto para un owner sin
  bomba de mensajes.
- **Transacción**: un único `EmptyClipboard`, `Set` una vez por formato, error que nombra
  los rechazados y guard `Open` que cierra en todos los caminos (`clipboard.rs:116-124,
  457-480`).
- **Hilos**: todas las publicaciones actuales se lanzan desde un worker
  (`ui.rs:2714-2727,2757-2773`); el hilo de Rune solo lee `sequence()` y lanza el hilo
  (`ui.rs:1013,1519,1563,2567,2660,2698,2712`). Cumple `docs/fase-1.md:25`.
- **Rutas publicadas**: `copy_paths` publica texto (`ui.rs:2705-2732`) y `publish`
  publica HDROP+PNG+DIB de la última captura (`ui.rs:2734-2743`), coherente con
  `docs/fase-1.md:8`. Los temporales no se borran al limpiar el lote (`docs/fase-1.md:23`).
- **Contrato de secuencia en captura**: se lee antes de capturar (`ui.rs:2567`) y se pasa
  a la publicación posterior (`ui.rs:2660`); si otro programa copió durante la captura,
  se rechaza antes de vaciar y se conserva el contenido ajeno. Es el comportamiento de
  `docs/fase-1.md:8`.

## Afirmaciones sin prueba

- **Entrega real al portapapeles**: no demostrada en esta revisión (ni ejecutada por mí).
  Pegar en Notepad/Word/Explorer/Paint sigue siendo manual (M-05/M-07).
- **Secuencia 0 en una estación recién arrancada**: cubierta por prueba pura
  (`clipboard.rs:555-572`) y por evidencia documental de Wine/ReactOS en CLIP-SEQ-01,
  pero no reproducida en una estación nueva (crearla deniega el acceso).
- **Supervivencia del contenido tras destruir la ventana propietaria**: los HGLOBAL son
  eager y propiedad del sistema, así que se espera que el pegado funcione; `platform.rs:
  681-683` destruye el owner justo después. No hay prueba de runtime.
- **Sonda de memoria 4K**: `#[ignore]` (`clipboard.rs:534-553`); el pico de REV-02 no se
  re-midió aquí.

## Cobertura y pendientes

Pruebas existentes (leídas, no ejecutadas): serialización DIB/DIBV5, HDROP, texto,
secuencia y `from_file`; `memory_probe_4k_dib` ignorada. Huecos: `transfer`, `owner`
nulo, fallo parcial, `path_lines` con NUL/CR/LF, `dropfiles` con relativa/NUL,
`from_file` con archivo vacío o truncado y el guard integrado.

Comando propuesto para una verificación manual futura (no ejecutado aquí; requiere
consentimiento porque el portapapeles es compartido y `LOCALAPPDATA` solo aísla el
almacén y las preferencias):

```powershell
$env:LOCALAPPDATA = "$env:TEMP\capturador-full06"
New-Item -ItemType Directory -Force $env:LOCALAPPDATA | Out-Null
cargo run --locked
```

## Resumen por severidad

- **bloqueante:** ninguno.
- **importante:** ninguno.
- **menor (comprobado):** [1] pico de memoria, [2] código muerto, [5] i18n, [6] huecos de
  prueba, [7] errores Win32 sin código.
- **menor (sospecha):** [3] doble lectura del PNG, [4] pánico sin RAII/`busy` atascado,
  [8] imagen dañada cancela HDROP.
- **pendiente manual:** pegado real en Notepad/Word/Explorer/Paint, secuencia 0 en
  estación nueva y sonda de memoria.
