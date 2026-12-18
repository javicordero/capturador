# PNL-05 — El vacío real bajo la línea de estado (diagnóstico medido)

Causa raíz identificada y medida. El defecto es real (no solo una captura vieja) y **no
está en `panel_view.rs` ni en el layout**: el cliente que entrega Rune mide 37 pt de más. Sin editar código.

## Medidas (build debug, `CAPTURADOR_DEMO=lote`, LOCALAPPDATA redirigido)

P/Invoke PMv2 (`SetProcessDpiAwarenessContext(-4)`) sobre el PID lanzado y cierre por
`Stop-Process -Id` (0 procesos vivos al terminar; 3 lanzamientos, medida estable):

- `GetWindowRect` = `GetClientRect` = **1179 × 542 px** (sin marco: rect == client).
- `GetDpiForWindow` = **168** (175 %); `GetDpiForMonitor` = 168/168; escala de Rune **1,75**
  (coincide con `thumb_scale` de `on_window_geometry`); un proceso *unaware* ve 674 × 310 y 96/96.
- Cliente lógico **673,71 × 309,71** pt (esperado 660 × 273 = 230 + 43); estilo `0x16CA0000`
  con WS_CAPTION pero no-cliente real **0** (cliente == rect).

## Píxeles (PrintWindow del cliente, 1179 × 542)

Margen OUTER_PAD 16 pt: y 0–28. Tarjeta: y 29–513 (277,7 pt). Franjas internas en px:
cabecera 51–102, banda 117–176, tira 193–304, acciones 320–379, estado 402–419.
**Vacío tras el estado: y 424–513 = 90 px = 51,4 pt = 14 (CARD_PAD) + 37,4**.

Con 273 pt ese vacío sería ≈ **15,3 pt** (14 + 1 de holgura): la aritmética de PNL-02/04 es
correcta. El contenido acaba en **241,7 pt** (predicho 242): sobra ventana, no layout.

## Causa raíz
`ui.rs:1263-1267` pide cliente 660 × 273; Rune lo convierte a rect sumando **el marco
estándar de un estilo con WS_CAPTION** aunque la ventana sea *borderless* y su no-cliente
real sea 0:

- `crates/rune/src/platform/win32/placement.rs:104-106`:
  `borders = frame::restored_borders(hwnd, dpi)` → `outer = outer_size_for_content(size, scale, borders)`
  → `SetWindowPos` (`:125`). Para borderless `installed(hwnd)` es falso y `frame.rs:731-735`
  devuelve el marco estándar, así que `outer_size_for_content` **añade 24 × 64 px**.
- Prueba exacta: 660·1,75 = 1155 y 273·1,75 = 477,75; observado 1179 × 542; delta
  **+24 × +64,25 px**; `AdjustWindowRectExForDpi(estilo real, 168)` medido = L/R 12, T 52,
  B 12 = **24 × 64**. Coincidencia exacta ⇒ `cliente = pedido + marco`.
- Control: **Ajustes** (con marco) mide cliente 800 × 640 exactos (rect 814 × 677): el fallo
  es exclusivo de ventanas sin marco.
- `frame.rs:248-258` (`request_inner_size`) repite la suposición; aquí no se usa
  (`installed()` falso ⇒ `winit`, que aplica el mismo `AdjustWindowRectEx`).

Efecto: 1 pt de holgura + 36,7 de marco = **~38 pt visibles** y 13,7 pt de ancho de más
(tarjeta 641,7 pt en vez de 628). **No depende de la banda**: constante 36,7 pt (273 → 309,7;
230 → 266,7); la banda desplaza 43 y la ventana crece otros 43.

## La captura del repo

`docs/capturas/real/panel-lote.png` (1179 × 594) es anterior al fix PNL-02: 594/1,75 = 339,4
= 303 (base 260 + 43) + 36,4 de marco; mezcla los dos defectos (29 pt del alto viejo y 36,7
del marco). Hoy el panel mide 542 px; sigue sobrando vacío y la imagen está obsoleta.

## Arreglo mínimo propuesto (sin aplicar)
1. **Raíz en Rune**, `platform/win32/placement.rs:104`: usar el **no-cliente real** del hwnd
   (`ClientToScreen` + `GetClientRect`, como `hwnd_placement_rects` en `:157`), en px:
   `nc_l = client_origin.x − rect.x`, `nc_t = client_origin.y − rect.y`,
   `nc_r = (rect.x+w) − (client_origin.x+cw)`, `nc_b = (rect.y+h) − (client_origin.y+ch)`.
   Borderless → 0 ⇒ cliente 660 × 273; con marco → 24 × 64 ⇒ igual que hoy.
   Alternativa de una línea: `frame.rs:731` devolver `RECT{0,0,0,0}` sin `CustomFrame`.
2. Si no se puede subir la rev: en `ui.rs:1263-1267` y `:1542` pedir
   `(PANEL_SIZE.0 − nc_w, panel_window_height() − nc_h)` con esos deltas. Parche temporal.
3. Revisar `frame.rs:248-258` (`custom_borders` deja 14 pt de ancho en borderless).

## Pruebas y capturas a repetir
- Rune: ida y vuelta en `platform/win32/frame_tests.rs` para borderless (bordes 0) y con
  marco (24 × 64 @168 dpi).
- Repo: en vivo `client == (660·scale, 273·scale)` y, en píxeles, vacío bajo el estado ≈ 15 pt.
- Regenerar `panel-lote`, `panel-vacio`, `panel-modos`, `panel-seleccion`, `panel-claro` a
  175 % y corregir `docs/capturas/README.md:108-125,173` (sigue diciendo 660×260/310).

## Límites
- No edité `src/` ni documentos ni apliqué el arreglo: el +24 × +64 px coincide exactamente
  con el marco del estilo real, pero no está verificado aplicándolo.
- No probé el caso sin banda (tocaría el registro): se deduce de la geometría.
- Un monitor y una escala (175 %); sin medir 100 %/200 %.

## PNL-05b — verificación medida de SIZE-01 (`platform::fit_client_size`)

Mismo método PMv2, demo `lote`, LOCALAPPDATA redirigido, cierre por `Stop-Process -Id`;
**dos ejecuciones con valores idénticos** (0 procesos vivos al terminar, 0 parpadeos).

- Panel: `GetWindowRect` = `GetClientRect` = **1155 × 478 px**, dpi 168 (1,75) ⇒ cliente
  **660 × 273,14 pt**. Esperado 660 × 273 = **exacto**; exceso 0 (antes: 1179 × 542, +24 × +64 px).
- Secuencia (muestreo 100 ms): t=0,1 s **1155 × 403** (= 660 × 230,3 pt, sin banda) → t=0,2 s
  **1155 × 478** (banda aplicada) → sin cambios a 0,5 / 1 / 2 / 5 s. Una sola transición de
  43 pt (la del aviso de Impr Pant), sin rebote y sin el inflado de marco en el primer frame.
- Píxeles de `PrintWindow` (1155 × 478): tarjeta y 28–449 = 422 px = **241,1 pt** (273 − 32),
  con **28 px (16 pt)** de margen arriba y abajo; columnas 28–1126 = 1099 px = **628 pt**
  (660 − 32) y márgenes laterales 28/28 ⇒ tarjeta simétrica. Franjas: cabecera 51–102, banda
  117–176, tira 193–304, acciones 320–379, estado 402–419 (idénticas al layout medido).
- Vacío tras la fila de estado: 423 → 449,5 = **26,5 px = 15,1 pt** = CARD_PAD 14 + **1 de
  holgura** (esperado ≈ 26 px). Cerrado.
- Control con marco: **Ajustes** sigue en cliente 1400 × 1120 = 800 × 640 exacto (rect
  1424 × 1184): `fit_client_size` no altera ventanas con marco.
- HUD/pin: **no comprobable sin entrada**. En demo solo aparecen `Capturador`, `Ajustes de
  Capturador` y un helper 24 × 24; el HUD nace `visible: false` y el pin solo se crea por
  acción del usuario (su `fit_client_size` en `pin_runtime.rs:245` queda sin medir aquí).
- Resto: ninguno funcional. Solo el cambio de 43 pt por la banda a los ~200 ms (ya existía);
  el primer frame ya es exacto, así que el tamaño inicial correcto también está cubierto.
  Regresión detectable comparando cliente con `660 × scale` y el vacío con ≈ 26 px.
