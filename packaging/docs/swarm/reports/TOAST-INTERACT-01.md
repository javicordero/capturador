# TOAST-INTERACT-01 — Miniatura del aviso interactiva: doble clic abre, arrastrar exporta

Fecha: 2026-12-10 · Lote único · Sin release ni instalador · Sin registro ni preferencias reales.
Escritor único de `src/toast.rs`, `src/ui.rs` y `src/i18n.rs`.

## Objetivo

Hacer interactiva la miniatura del aviso sin botones visibles, por prioridad:
(a) doble clic abre el PNG con el visor por defecto de Windows; (b) arrastrar la
tarjeta la exporta como archivo. Ambas interacciones pausan la expiración de
4,5 s mientras el puntero está encima o hay un arrastre en curso.

## Decisiones

### Doble clic: API de Rune, sin umbral propio

Rune **sí** ofrece doble pulsación de primer nivel en `El`:
`on_double_press` / `on_double_press_tx` (`crates/rune/src/el/handlers.rs:107-118`
del checkout de `rune` en la revisión fijada). Su contrato: la segunda pulsación
cae dentro del **intervalo de doble clic del sistema** (en Windows,
`GetDoubleClickTime`) y a menos de **4 pt** de la primera, y se suelta dentro.

Por eso **no** se implementó el umbral manual de ~400 ms con un campo de último
clic: sería duplicar una decisión que Rune ya toma con el valor real del sistema.
La tarjeta usa `.on_double_press_tx(...)`; una pulsación simple no tiene
`on_press` y no hace nada.

### Arrastrar: `drag_out` de Rune, viable en la ventana del aviso

Se reutiliza la API de Rune que ya usa la galería (`El::drag_out`, la misma que
`gallery.rs:1213`), no código de la galería: la tarjeta devuelve un `DragItem`
con el PNG real y `DragOperation::Copy`.

Evidencia de viabilidad en esta ventana (no una suposición):

- En Windows el arrastre de Rune es OLE `DoDragDrop` con un data object del
  shell, implementado y documentado en
  `crates/rune/src/drag_out/windows.rs:1-16` (inicia la sesión desde el bucle de
  mensajes, no bloquea el hilo de UI) y `drag_out/mod.rs:58-67`. El comentario
  «macOS only for now» de `handlers.rs:156` está desfasado respecto al módulo y
  a la implementación real de Windows.
- La ventana es `WS_EX_NOACTIVATE`, pero eso impide **activar**, no recibir
  ratón: la propia documentación de `windows_options` en `toast.rs` lo explica
  y el panel usa el mismo estilo con controles que responden.
- El arrastre exige archivo real: `ToastStack::drag_item` devuelve `None` si el
  PNG no existe; nunca se ofrece una ruta fantasma.

### Pausa de la expiración

`poll` pausa el reloj con `pointer_inside() || dragging`:

- El hover ya pausaba (se mantiene).
- Durante el arrastre el puntero sale de la ventana; `on_drag_start` marca
  `dragging = true` y `on_drag_end` lo revierte al soltar (también si se
  cancela con Esc).
- La base del reloj (`last_poll_ms`) se actualiza en cada poll aunque el delta
  no se aplique, así que al reanudar no se vuelca el hueco de la pausa: solo
  corre el delta desde el último poll (probado).

## Cambios

### `src/toast.rs`

- `Action::Open(u64)` (y su brazo en `id()`); `OpenError { Missing, Failed }`.
- `materialized_path(id)` → `%TEMP%\capturador-aviso\captura-<id>.png`, ruta
  estable por id para que `ui.rs` la compruebe sin consultar el aviso.
- `prepare_open(id)`: usa el PNG de la tarjeta si existe; si no, escribe la
  miniatura ya decodificada (RGBA → PNG con `image`) en la ruta estable. Sin
  miniatura decodificada no hay nada que materializar y no se entra en pánico.
- `drag_item(id)`: `DragItem` de copia con el archivo, solo si existe.
- `open_capture_with(path, open)`: costura probada; comprueba `is_file` antes de
  llamar al abridor y propaga el error. `open_in_default_app` es el abridor real:
  en Windows `ShellExecuteW(NULL, L"open", ruta, …, SW_SHOWNORMAL)`.
- `tick(delta, paused)`: el parámetro deja de ser solo hover; `poll` combina
  hover y arrastre.
- `dragging` y `language` como estado; `set_language`.
- La tarjeta de captura gana `on_double_press_tx`, `drag_out`, `on_drag_start`,
  `on_drag_end`, cursor de mano y etiqueta/ayuda i18n. No se añaden botones ni
  controles visibles; no se toca el vidrio, la geometría, el anclaje ni los 4,5 s
  por tarjeta.

### `src/ui.rs`

- `apply_toast_action`: brazo `toast::Action::Open(id)`.
- `resolve_open_path(id)`: PNG del lote si existe; si no, el materializado.
- `open_capture(path, open)`: abre con la costura y deja el fallo como mensaje
  breve del panel (`message.open_missing` / `message.open_failed`).
- `sync_hud`: sincroniza también el idioma del aviso.

### `src/i18n.rs`

Nuevas claves ES/EN, ordenadas:

- `toast.capture.label` = «Captura {name}: doble clic para abrir, arrastrar para
  exportar» / «Capture {name}: double-click to open, drag to export». Lleva el
  **nombre del archivo** (dato real), no solo la pista.
- `toast.capture.help` = «Doble clic abre · Arrastrar exporta el PNG» /
  «Double-click opens · Drag exports the PNG».
- `message.open_missing` y `message.open_failed` con `{error}`.

Esto también corrige la deuda H17 de `FULL-21` (la tarjeta se anunciaba
«Captura de pantalla» en español fijo).

## Pruebas

Añadidas en `toast.rs`:

- `double_press_opens_once_and_a_single_press_does_not`: una pulsación no emite;
  dos dentro del intervalo emiten `Open(1)` **una sola vez** (runtime headless
  con `pointer_down/up` reales).
- `dragging_the_card_asks_for_the_real_png_as_a_file`: el arrastre pide la
  sesión del sistema (`drag-out` en la traza) con el PNG real y no emite `Open`;
  sin archivo `drag_item` es `None`.
- `a_drag_pauses_the_clock_and_resumes_without_a_catch_up`: con `dragging`, el
  reloj no avanza; al soltar corre solo el delta del último poll (100 ms), no
  los 4 s de la pausa.
- `prepare_open_materializes_the_thumbnail_when_the_original_png_is_gone`:
  borrado el original, materializa un PNG válido en la ruta estable; sin
  miniatura devuelve `None`.
- `open_capture_with_checks_the_file_before_calling_the_opener`: no llama al
  abridor si falta el archivo y propaga el error del abridor. **Ninguna prueba
  lanza un visor real.**
- `card_labels_are_translated_and_carry_the_capture_name`: ES/EN, etiqueta con
  el nombre del archivo y ayuda traducida.

Añadidas en `ui.rs`:

- `toast_open_resolves_the_png_or_the_materialized_fallback`.
- `toast_open_reports_failures_without_launching_a_viewer` (abridor falso).

Actualizadas: la prueba de render de tarjetas comprueba la etiqueta/ayuda i18n
en vez del texto fijo «Captura de pantalla».

## Verificación (cifras reales)

| Comando | Resultado |
|---|---|
| `cargo check --locked --tests` | OK, sin errores (warnings preexistentes de código muerto) |
| `cargo test --locked` | **865 pasan**, 0 fallan, 3 ignoradas (`finished in 2.12s`) |
| `cargo build --locked` | OK (`Finished dev profile in 5.89s`) |

Ejecutable: `C:\Users\Usuario\Desktop\capturador\target\debug\capturador.exe`
- Fecha: 2026-12-10 15:09:58
- Tamaño: 81.448.960 bytes (77,68 MiB)

### Incidencia del .exe en uso

El primer `cargo build` falló con «Acceso denegado» al retirar el .exe: lo tenía
abierto la instancia PID 36556, con la misma ruta. Se cerró con
`Stop-Process -Id 36556`, pero explorer relanzó otra instancia (PID 39660, misma
ruta, 15:09:14). Se cerró también con `Stop-Process -Id 39660` y se reintentó la
compilación **una vez**: OK. No hubo dos fallos iguales.

## Límites honestos

- El doble clic y el arrastre se verifican en el runtime headless de Rune (el
  mismo que usa la galería para su drag) y con pruebas unitarias; no se abrió un
  visor real ni se soltó un arrastre OLE sobre el escritorio de forma
  interactiva en este lote.
- La materialización escribe la **miniatura decodificada** (no el PNG
  original) solo cuando el archivo de la captura ya desapareció; en producción
  la ruta del lote existe y se abre tal cual.
- El mensaje de fallo se deja en `State::message` (canal habitual del panel),
  sin añadir una tarjeta de error al aviso que sustituiría la pila.
