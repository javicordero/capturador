# REV-09 · Ventanas, DPI y multi-monitor

- Fecha: 2026-12-09. Revisión de solo lectura sobre `a32440d`.
- Método: lectura estática del repo y del checkout de Rune
  (`C:\Users\Usuario\.cargo\git\checkouts\rune-c9b805e9ed8a3730\a32440d`).
  Sin GUI en esta pasada. Entorno: Windows 11 Pro, un solo monitor
  1920×1080 (work area 1920×1032), por lo que multi-monitor no se pudo
  observar en vivo.
- Línea base de suites no re-ejecutada aquí (dada por el hub: 731/0/3 y
  768/0/4 con OCR).

## Hallazgos

### H1 · editor_runtime.rs:93-98 · `.no_activate(true)` en el editor · MENOR · sospecha REFUTADA en producción
- La factoría `editor_runtime::windows_options()` pide `WS_EX_NOACTIVATE`, que
  impediría activar la ventana al pulsar y, por tanto, que el
  `text_input` del editor (`src/editor.rs:1252-1258`) recibiera teclado.
- Refutado por código para la ruta real: `src/ui.rs:3475-3490` crea la
  ventana con `configured_options(...WindowsWindowOptions::default()
  .exclude_from_capture(true))`, y `WindowSpec::configured_options`
  **sustituye** las opciones nativas de la App (`rune/src/window/spec.rs:602-610`).
  La ventana de producción NO lleva `WS_EX_NOACTIVATE`.
- Riesgo latente: cualquier host que use `editor_runtime::app()`/
  `window_options()` sin sobreescribirlas obtendría un editor no activable.
- Arreglo propuesto: quitar `no_activate(true)` del editor (la exclusión de
  capturas ya es independiente) y añadir una prueba de que el spec de
  producción no lleva el bit.

### H2 · src/ui.rs:1862-1878 + 2138-2149 · el panel crece fuera del área de trabajo · IMPORTANTE
- (c1) **Fallo comprobado por código.** `place_panel` coloca con
  `ScreenEdge::Bottom`, `margin: 28`, `inset: 28`. `toggle_panel_secondary`
  solo llama a `sync_panel_height()` (`src/ui.rs:2147`), que redimensiona con
  `SetWindowPos(... SWP_NOMOVE ...)` (`src/platform.rs:479-501`): el borde
  superior no se mueve. Con 198 pt de alto el borde inferior queda a 28 pt del
  área de trabajo; al abrir la fila secundaria (+50 pt) queda **22 pt por
  debajo**; con banda de Impr Pant y fila expandida (291 pt) **65 pt por
  debajo** (a 175 %, 38,5 / 113,75 px). El panel es topmost, así que tapa la
  barra de tareas.
- (c2) **Sospecha.** `place_panel` coloca y luego re-ajusta el alto
  (`ui.rs:1873-1877`), pero Rune coloca usando el viewport cacheado
  (`rune/src/window/host/stepping.rs:489-498`: `window_viewport()` para
  `local_rect...` y para `request_inner_size`). El re-ajuste posterior corrige
  el tamaño pero no la posición, así que el anclaje abajo-derecha podría quedar
  desplazado por el delta de alto. Depende del momento en que Rune actualiza el
  viewport; no observado en vivo.
- Arreglo propuesto: recolocar tras asentar el tamaño (en `panel_geometry`,
  solo si cambió el alto, para evitar bucles) o anclar la redimensión al borde
  inferior; alternativa: calcular la posición con el alto final en vez de con
  el viewport cacheado.

### H3 · src/platform.rs:508-521 · `active_display()` usa el monitor de la ventana en primer plano · MENOR · fallo comprobado por código
- Usa `GetForegroundWindow` + `MonitorFromWindow`; la documentación de
  `place_panel` dice «display under the pointer» (`src/ui.rs:1860-1861`):
  comportamiento y documentación no coinciden.
- Consecuencia: tras un clic en la bandeja (o cualquier cambio de primer
  plano) el panel puede aparecer en el monitor de la ventana en primer plano,
  no donde está el usuario. En huecos, solo se usa `UnderPointer` si el
  foreground es nulo, y Rune cae al primario si el puntero está en un hueco
  (`rune/src/overlay/options.rs:476-479`), no al más cercano.
- Arreglo propuesto: usar `DisplayTarget::UnderPointer` si la intención real es
  el puntero, o corregir la documentación y mantener foreground (decisión
  explícita). En cualquier caso, probar con monitores a la izquierda/arriba
  (coordenadas negativas) y con huecos.

## Verificado correctamente
- **Opaco y sin halo** (raíz a sangre, mismo relleno que la tarjeta): panel
  (`panel_view.rs:659,951`), HUD (`view.rs:570-580`), aviso
  (`toast.rs:1069`), galería (`gallery.rs:740,756`), editor
  (`editor.rs:854`). El pin es transparente a propósito para la opacidad por
  capa (`pin_runtime.rs:184-194`); no es un halo, pero su fondo no es opaco.
- **Sombra nativa**: ninguna ventana pide `undecorated_shadow`; con
  `borderless` Rune deja `decoration_shadow = false` por defecto
  (`rune/src/window/spec_tests.rs:562-578`). `panel_frame::apply` es un no-op
  documentado que ya no toca DWM.
- **Exclusión de capturas**: panel (salvo `CAPTURADOR_DEMO`), HUD, galería,
  aviso, editor y pin usan `WDA_EXCLUDEFROMCAPTURE`. Ajustes **no** está
  excluida ni se oculta en `CaptureVisibility` (`ui.rs:2221-2223`): si está
  abierta, sale en la captura. Confirmar si es intencional.
- **WS_EX_NOACTIVATE**: panel, HUD, galería y aviso lo llevan; el pin no
  (correcto: necesita foco). El panel lo arma solo tras un clic fuera de la
  cabecera (`panel_view.rs:944-960`) y lo restaura al ocultarse/perder foco
  (`panel_activation.rs`).
- **Siempre visible**: `always_on_top` en panel, HUD, galería, aviso, editor y
  pin; Ajustes es una ventana normal, no topmost.
- **fit_client_size**: idempotente (`plan_client_fit` devuelve `None` si el
  cliente ya es exacto) y no-op si Rune se corrige, porque mide el marco real
  (0 en borderless); cubierto por `platform.rs` (`an_exact_client_is_a_no_op`,
  `borderless_window_removes_the_frame_rune_added`). 150/175 % tienen prueba;
  100/200 % solo aritmética exacta (628×2=1256, 198×2=396).

## Pendiente / sin verificar
- Multi-monitor real (huecos, coordenadas negativas, DPI mixto) y las posiciones
  de H2/H3 en vivo con `LOCALAPPDATA` aislado: no ejecutado.
- Redondeo DWM: nadie pide `DWMWA_WINDOW_CORNER_PREFERENCE` (ni redondeo ni
  `DONOTROUND`). En Win11 las esquinas por defecto de estas ventanas
  borderless/tool no están verificadas; si DWM las redondeara, dejarían ver el
  escritorio en las esquinas (sospecha, no observada).
