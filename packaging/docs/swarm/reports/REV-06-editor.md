# REV-06 · Revisión a fondo del editor

Fecha: 2026-12-09. Alcance: editor (`src/editor.rs`, `src/editor_runtime.rs`,
`src/edit_engine.rs`, `src/combine.rs` y su integración en `ui.rs`/`main.rs`).
Modo read-only: el único archivo escrito es este informe.
Línea base del hub (no repetida aquí): `cargo test --locked` 731/0/3 y
`--features ocr` 768/0/4.
Método: lectura completa del código, contraste con la API real de Rune (checkout `a32440d`) y ejecución headless con volcado de árbol:

```
cargo build --locked                  → Finished dev in 19.91 s
$env:CAPTURADOR_SHOT='editor'; .\target\debug\capturador.exe --tree <tmp>\tree-min.json --size 692x492 --scale 1
$env:CAPTURADOR_SHOT='editor'; .\target\debug\capturador.exe --tree <tmp>\tree-default.json --size 952x622 --scale 1
```

## Fallos comprobados

### 1. [importante] La barra de estado queda fuera de la ventana, en todos los tamaños
- Evidencia (`tree-default.json`): `editor-root` [0,0,952,622] pero
  `editor-status` [0,862.75,952,16.25]. En `tree-min.json`: raíz [0,0,692,492] y
  `editor-status` [0,732.75,692,16.25]. 7 elementos fuera de la ventana en ambos
  casos (`editor-tool-status` y=837.5/707.5, `editor-canvas*`, `editor-side`).
- Causa: `src/editor.rs:1300` — la fila final usa `.h_full()` dentro de una
  columna que ya tiene hijos fijos; al 100 % del alto del cliente desplaza el
  estado (`editor.rs:1313`) por debajo del borde visible.
- Consecuencia: ningún mensaje del editor se ve (confirmaciones y errores como
  «No se pudo exportar…», «Recorte aplicado», límites). La edición en sí funciona.
- Arreglo: cambiar el `.h_full()` de la fila por `.grow(1.0)` (el lienzo ya
  crece dentro) y añadir prueba headless que afirme
  `status.rect.y + status.rect.h <= EDITOR_SIZE.1`.

### 2. [importante, latente] `no_activate(true)` + `tool_window(true)` en la ventana por defecto del editor
- Evidencia: `src/editor_runtime.rs:95-96`. Rune documenta
  (`crates/rune/src/window/spec/options.rs:667`) que `no_activate` pone
  `WS_EX_NOACTIVATE` y omite la activación al crear/mostrar/abrir; `tool_window`
  lo saca de la barra de tareas y de Alt+Tab. El pin evita ese estilo justamente
  para poder pulsar y arrastrar (`src/pin_runtime.rs:50`).
- Hoy no se manifiesta porque `ui.rs:3481-3490` sustituye las opciones de la
  ventana real (sin `no_activate`); pero la factoría documentada
  `editor_runtime::app()` daría un editor que no puede recibir teclado (campo de
  texto) ni activarse.
- Arreglo: quitar `no_activate(true)` de `windows_options()` y revisar si
  `tool_window` es deseable (la ventana real sí aparece en la barra de tareas).

### 3. [menor] `text_pixel_extent` subestima el ancho del texto
- Evidencia: `src/edit_engine.rs:1162-1189` calcula
  `widest * (FONT_ADVANCE - 1) * scale` (5·n), mientras `draw_text`
  (`edit_engine.rs:1116`) avanza `FONT_ADVANCE = 6` por glifo de 5 px: la
  extensión real es 6n−1. Para «A» acierta (5), para «AA» da 10 frente a 11.
- Consecuencia: quien recorte/posicione con esa extensión pierde el último píxel
  de cada glifo salvo el primero. Hoy no hay consumidores en el repo.
- Arreglo: `(widest * FONT_ADVANCE - 1) * scale` y prueba `("AA",1) == (11,7)`.

### 4. [menor] `open_editor_path` se salta el tope de tamaño del PNG
- Evidencia: `src/ui.rs:721-724` hace `std::fs::read(&path)` +
  `EditDocument::from_png` directamente; `editor_runtime::load_from_path`
  (`editor_runtime.rs:145`, `MAX_INPUT_PNG_BYTES` = 256 MB) existe con tope y
  comprobación de archivo regular. Las capturas son propias, pero un archivo
  corrupto o enorme se lee entero en memoria.
- Arreglo: usar `editor_runtime::load_from_path` en el hilo trabajador (o
  replicar el tope).

### 5. [menor] El arrastre no se recorta al borde de la imagen
- Evidencia: `src/editor.rs:542-548` y llamadas en 650/665 usan
  `source_point_scaled`, que devuelve `None` fuera del área dibujada; Rune indica usar `source_point_clamped_scaled` para arrastres que salen de la imagen (`crates/rune-image/src/place.rs:170-180`). Al arrastrar un recorte fuera del lienzo, el extremo se queda en el último punto interior.
- Arreglo: `source_point_scaled` en `Phase::Down` (rechazar inicio fuera) y el
  clampado en `Move`/`Up`.

### 6. [menor] Sin copia de la imagen renderizada ni atajos de teclado
- Evidencia: `Select-String -Path src/editor.rs -Pattern 'on_key'` → sin
  resultados; `... -Pattern 'clipboard'` → sin resultados. La vista (`editor.rs:958`) solo exporta a archivo; `clipboard::publish` (DIB) no se usa desde el editor. Los botones son enfocables por Tab: no es un bloqueo de accesibilidad.
- Arreglo (producto): acción «Copiar imagen» con `clipboard::publish` y atajos
  para deshacer/rehacer/exportar.

## Sospechas (sin confirmar)

- `editor-operations` (`editor.rs:1202`) no tiene scroll ni altura máxima:
  crece ~17 pt por operación. A 692×492 ya hay desbordamiento general; con ~20
  operaciones la tarjeta lateral se saldría también por abajo a 952×622.
  Arreglo: `max_h` + scroll (o recorte) y prueba con 30 operaciones.
- `editor-canvas-mat` tiene radio 10 pero no recorta la imagen: esquinas
  cuadradas sobre el matte redondeado (cosmético).
- `docs/pruebas.md` M-04 paso 6 dice que el editor «hoy no» sigue al sistema;
  el código actual sí lo hace (`editor.rs:215-219` + `ui.rs:1388`). Doc
  desactualizada; la validación visual sigue pendiente.

## Verificado correcto (evidencia)

- Tamaño: `EDITOR_SIZE` 952×622 y `EDITOR_MIN_SIZE` 692×492; a 175 %
  1666×1089 / 1211×861 px de cliente (pruebas de `editor_runtime`,
  `ui.rs:3671`). Árbol headless: raíz exacta [0,0,692,492] y [0,0,952,622].
- WIN-01: ventana opaca, sin sombra nativa; raíz recta y sin padding
  (prueba de `editor.rs`; el árbol muestra la raíz cubriendo el cliente).
- Las 8 herramientas caben a lo ancho a 692 (el último botón termina en
  x = 553.3); filas de transformaciones/opciones/historial ocupan 692.
- Motor: elipse (contorno + relleno translúcido), resaltador nunca opaco,
  texto bitmap (escala, alfa, ES/EN, fallback), redacción sólida negra y no
  recuperable del PNG exportado, deshacer/rehacer exacto por vistas, export
  `create_new` que nunca sobrescribe, límites de memoria y combinación
  vertical/horizontal/cuadrícula con padding transparente y validación previa
  a leer archivos.
- Integración: combinar desde el panel abre el editor con el resultado
  (`ui.rs:763-800`); editar la última captura carga el documento
  (`ui.rs:712-742`); el tema se propaga (`ui.rs:1385-1388`); `fit_window` en
  `on_created` (`ui.rs:3493-3497`); `keep_running` evita que cerrar el editor
  termine la app.

## No probado / pendiente

- Ventana real, foco de teclado, tema claro visual, pegado de imagen/texto y
  redimensión en vivo: validación manual del usuario.
- No se repitió la suite completa (línea base del hub); sin registro real ni
  preferencias reales durante las pruebas.
