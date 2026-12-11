# REV-02 · Portapapeles (imagen, archivo y texto Unicode)

Fecha 2026-12-09. READ-ONLY: no se modificó código, configuración ni documentación.
Alcance: `src/clipboard.rs` completo, sus llamadores (`src/ui.rs`, `src/platform.rs`),
el contrato de `docs/fase-1.md` y las pruebas existentes.

## Qué se ejecutó

- `cargo test --locked clipboard::tests` -> **12 passed, 0 failed, 1 ignored**
  (721 filtradas; 734 totales, coherente con la línea base 731/0/3).
- Sonda 4K `memory_probe_4k_dib` (ignorada por defecto), ejecutando el binario de
  pruebas con `CAPTURADOR_MEM_PROBE=new|old` y muestreando `WorkingSet64` cada ~10 ms
  durante sus 40 iteraciones (1597/1845 muestras; 27,5 s y 31,2 s en debug):
  - `new` (asignación directa en HGLOBAL): pico **73,3 MiB**.
  - `old` (Vec + copia): pico **105,0 MiB**.
  - Diferencia de pico ~**31,7 MiB** (un búfer 4K). La base muestreada difiere
    (19 vs 5,6 MiB) por el momento del primer muestreo; el pico es el dato sólido.
  - El pico se mantiene plano en las 40 iteraciones: una fuga por iteración habría
    llegado a ~1,3 GB. Es evidencia de que el HGLOBAL del DIB se libera.
- `GetClipboardSequenceNumber` de esta sesión (P/Invoke de solo lectura): **1233**.

## Fallos comprobados

- Ningún fallo de contenido/pérdida de datos en la revisión estática ni en la suite.
- **menor · [1] La copia OCR hace trabajo de portapapeles en el hilo de Rune.**
  `copy_ocr_text` (`ui.rs:1267-1305`) llama a `publish_text` en el hilo de la UI
  (`ui.rs:1289`); `transfer` reintenta `OpenClipboard` durmiendo hasta
  9 x 15 ms = 135 ms (`clipboard.rs:434-441`). `docs/fase-1.md:25` exige que el
  trabajo de portapapeles no se ejecute en el hilo de Rune; las demás copias usan
  worker (`ui.rs:2393-2420`). Arreglo: publicar desde un hilo con
  `platform::with_clipboard_owner` y refrescar el mensaje con `handle.update`,
  como `copy_paths` (`ui.rs:2350-2373`).

## Sospechas (no reproducidas)

- **importante · [2] `sequence() == 0` bloquea la primera copia de una sesión.**
  `clipboard.rs:274-280` y `clipboard.rs:427-433` tratan 0 como fallo de lectura y
  abortan. Microsoft solo documenta que 0 se devuelve si falla la llamada o no hay
  `WINSTA_ACCESSCLIPBOARD`; no garantiza que 0 no sea un valor válido. El contador
  es por estación de ventanas y arranca en 0: ReactOS lo guarda en
  `pWinStaObj->iClipSequenceNumber` y lo incrementa al cambiar el contenido
  (reactos/win32ss/user/ntuser/clipboard.c:708, 1058, 1164-1176) y Wine inicializa
  `clipboard->seqno = 0` (wine/server/clipboard.c:157). En una sesión recién
  arrancada sin ninguna copia previa, `sequence()` debe devolver 0 y tanto
  `publish` como `publish_text` se negarían siempre (reintentar no cambia el
  contador). No reproducido aquí: la sesión ya valía 1233; crear una estación
  nueva para comprobarlo devuelve acceso denegado (5) con máscaras 0x37F, 0x4 y
  0x2, igual que registra `docs/pruebas.md:16`. Arreglo: si
  `expected_sequence == 0`, no aplicar el guard (o tomar la secuencia después de
  abrir el portapapeles) y corregir el comentario de `clipboard.rs:268-273`.
- **menor · [3] Pico de memoria de `publish` con 4K.** La sonda mide solo el bloque
  DIBV5 (73,3 MiB de pico). En `publish` (`clipboard.rs:282-332`) conviven RGBA
  (31,6 MiB) + CF_DIBV5 (31,6) + CF_DIB (23,7) + copia del PNG: ~87 MiB + el PNG
  antes de `drop(pixels)` (`clipboard.rs:331`). No es fuga (todo se libera), pero
  es un pico evitable. Arreglo: construir primero los dos DIB, soltar `pixels` y
  después materializar HDROP/PNG/formatos pequeños; ahorra ~31,6 MiB.
- **menor · [4] Formatos legacy ausentes.** `publish` no ofrece `CF_TEXT` ni
  `CF_BITMAP`, y las copias de texto no ofrecen `CF_TEXT`; una app antigua que
  solo lea esos formatos no pegaría nada. Notepad, Word, Paint, Explorer y los
  navegadores usan los formatos publicados (ver tabla). Es una decisión, no un
  fallo; añadirlos sería cobertura extra.

## Qué formatos espera cada destino y qué publica el código

| Destino | Formato que usa | Publicado |
|---|---|---|
| Notepad | CF_UNICODETEXT | sí en `publish_text` y `publish_paths`; no en `publish` (imagen), esperado |
| Word | CF_UNICODETEXT; CF_DIB/CF_DIBV5 (y PNG moderno) para imagen | sí |
| Explorer | CF_HDROP + Preferred DropEffect | sí (DropEffect = DROPEFFECT_COPY) |
| Paint | CF_DIB (y DIBV5) | sí |
| Chrome/navegadores | formato registrado "PNG" | sí |

No verificado en esta revisión: que Word/Teams prefieran la imagen al archivo cuando
el portapapeles trae CF_HDROP primero. Es validación manual, no un defecto.

## Correcto, con evidencia

- **CF_UNICODETEXT**: UTF-16LE sin BOM, un único NUL final; vacío y NUL embebido
  rechazados (`clipboard.rs:364-381`; pruebas `text_bytes_are_utf16_le...`,
  `text_bytes_keep_surrogate_pairs...`, `text_bytes_reject_empty_and_embedded_nul`).
- **CF_DIB/CF_DIBV5**: BITMAPINFOHEADER 24 bpp y BITMAPV5HEADER 32 bpp con
  máscaras/LCS_sRGB/intent, filas de abajo arriba, relleno a 4 bytes, BGR y alfa 255
  (pruebas `dib_header...`, `dib_rows...`, `dib_v5_header...`).
- **CF_HDROP**: DROPFILES de 20 bytes, `fWide=1`, rutas UTF-16 en orden y doble NUL
  final (`file_list_keeps_order_and_utf16`).
- **Propiedad del HGLOBAL**: se transfiere solo tras `SetClipboardData` correcto
  (`mem.0 = NULL`, `clipboard.rs:463-467`); si falla, `Memory::drop` lo libera
  (`clipboard.rs:104-113`). El pico plano de la sonda lo respalda.
- **Transacción**: un único `EmptyClipboard` + `SetClipboardData` eager por formato,
  sin renderizado diferido (correcto: el owner no tiene bomba de mensajes,
  `platform.rs:660-685`). El guard de secuencia se comprueba antes de vaciar, así que
  no pisa contenido cambiado; un fallo parcial nombra los formatos rechazados y no
  borra el lote.

## Cobertura y huecos

- Las 12 pruebas cubren serialización pura. **No** cubren `transfer`
  (Open/Empty/Set), el guard de secuencia, reintentos, fallo parcial, `owner` nulo ni
  `expected_sequence == 0`; los dos últimos son testeables sin tocar el portapapeles
  real.
- **Entrega real al portapapeles: no demostrada.** El pegado en Notepad/Word/
  Explorer/Paint sigue siendo manual (M-05, `docs/pruebas.md:517-550`; M-07 paso 6,
  `docs/pruebas.md:738-741`). No se ejecutó: el portapapeles de la sesión no está aislado y las reglas
  prohíben tocar datos reales.
- La publicación en una estación separada ya se intentó y falló con acceso denegado
  (`docs/pruebas.md:16`). Existe `target\debug\clipboard_isolated.exe` de una
  sesión anterior (2026-12-07) que referencia el ya retirado `platform::publish`;
  reconstruirlo exigiría editar código temporal, fuera de esta revisión READ-ONLY.

## Resumen por severidad

- **bloqueante:** ninguno comprobado.
- **importante (sospecha):** [2] secuencia 0 impide copiar en una sesión recién arrancada.
- **menor (comprobado):** [1] copia OCR síncrona en el hilo de la UI (hasta 135 ms).
- **menor (medido):** [3] pico 4K de `publish` ~87 MiB + PNG; la asignación directa ya
  ahorra 31,7 MiB frente a la ruta antigua.
- **menor (decisión):** [4] sin formatos legacy (`CF_TEXT`/`CF_BITMAP`).
- **pendiente manual:** pegado real en Notepad, Word, Explorer y Paint.
