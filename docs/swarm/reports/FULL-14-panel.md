# FULL-14 · Panel

- **Proyecto:** Capturador (Rust 2024, Windows, GUI Rune).
- **Alcance:** `src/panel_view.rs`, `src/panel_frame.rs`, `src/panel_thumbs.rs`,
  `src/panel_activation.rs`, `src/panel_click_diag.rs` y su uso en `src/ui.rs`
  (más `src/panel_theme.rs` e `src/icons.rs` como dependencias de layout).
- **Método:** revisión de solo lectura. No se ejecutó `cargo`, ni pruebas, ni la
  app. Las pruebas citadas se han leído, no ejecutado. Ningún archivo fuera de
  este informe se modificó.
- **Foco:** layout, tamaños, bandas, miniaturas, activación por teclado, clics y
  pruebas.

## Resumen

| ID | Severidad | Tipo | Tema |
|---|---|---|---|
| PNL14-01 | Media | Comprobado | `thumb_scale` nunca se asigna: miniaturas siempre a escala 1.0 |
| PNL14-02 | Baja | Comprobado | La tira de 5 miniaturas + «+N» mide 601 pt y solo hay 600 |
| PNL14-03 | Baja | Comprobado | `panel_thumbs` promete «No disponible»; la vista no lo pinta |
| PNL14-04 | Baja | Comprobado | Pruebas de `panel_view` con el tamaño obsoleto 660×230/280 |
| PNL14-05 | Baja | Comprobado | `docs/plan.md` cita 31 pt de aire y 12 pt de recorte; el código da 1 y 28 |
| PNL14-06 | Baja | Comprobado | «Combinar» habilitado con 1 seleccionada: la acción falla |
| PNL14-07 | Baja | Comprobado | El escenario dice que las acciones usan la selección; copiar/guardar no |
| PNL14-08 | Baja | Sospecha | El chip «Región» está siempre activo; no hay estado de modo |
| PNL14-09 | Baja | Sospecha | La X (30 pt) sobresale de la cabecera (28 pt); el borde arma teclado |
| PNL14-10 | Baja | Sospecha | La exclusión de armado se justifica por el arrastre, pero la raíz entera arrastra |
| PNL14-11 | Baja | Comprobado | El diagnóstico congela `size_pt`: región «client» mal clasificada tras crecer |
| PNL14-12 | Info | Comprobado | `panel_click_diag::refresh` no se cablea; `chain` solo ve a winit |
| PNL14-13 | Info | Comprobado | `PANEL_SIZE_EXPANDED` deja 14 pt de holgura frente a 1 pt del compacto |
| PNL14-14 | Info | Comprobado | `PANEL_MIN_SIZE` (178) es menor que el contenido (183) |
| PNL14-15 | Info | Comprobado | `panel_frame::apply` no tiene llamador en producción |
| PNL14-16 | Info | Comprobado | Predicado `visible && !minimized` duplicado en `platform` |

## Hallazgos

### PNL14-01 · Media · Comprobado · La escala de las miniaturas nunca se actualiza

- **Ubicación:** `src/ui.rs:164` (campo), `src/ui.rs:2481-2485` (único uso),
  `src/ui.rs:3560-3563` (`panel_geometry` ignora `geometry`),
  `src/panel_thumbs.rs:29-31,42`.
- **Evidencia:** `thumb_scale` solo aparece en su declaración y en la lectura de
  `sync_thumbs`; no hay ninguna escritura en todo `src/` (grep). `State` se
  construye con `..Default::default()`, así que vale `0.0` y `sync_thumbs` pasa
  siempre `1.0` a `Thumbs::sync`. El panel usa `Metrics::new(1.0)` y layout en
  puntos lógicos, pero el raster de la miniatura sí debe seguir el DPI: a 175 %
  se piden 112 px de lado y se dibujan sobre 104 pt (182 px físicos), borroso.
  La galería sí lo cablea: `src/ui.rs:3776` llama a `set_thumbnail_scale` desde
  `on_window_geometry`; el panel registra `panel_geometry` (`src/ui.rs:3747`),
  que descarta el `scale_factor`. El doc de `panel_thumbs` dice explícitamente
  que hay que llamar a `sync` al cambiar `window.scale_factor()`
  (`src/panel_thumbs.rs:29`).
- **Propuesta:** en `panel_geometry` (o `on_created` con `window.scale()`),
  actualizar `thumb_scale` con `geometry.scale_factor` y llamar a `sync_thumbs`
  solo si cambia; prueba con escala 2.0 que compruebe que el raster pedido es
  `112 * 2`.

### PNL14-02 · Baja · Comprobado · La tira de miniaturas no cabe a 628 con más de 5 capturas

- **Ubicación:** `src/panel_view.rs:494` (miniatura 104×64), `:782` (tira con
  `gap` 7), `:799-801` («+N» de 46), `:685-686` (tarjeta con relleno 14 y gap 9).
- **Evidencia:** ancho útil = 628 − 2×14 = 600. Con más de 5 capturas la fila
  tiene 6 hijos: 5×104 + 46 + 5 huecos×7 = 601 pt. Sobra 1 pt (2 px a 200 %).
  Las pruebas no lo ven porque casi todas montan a 660×230
  (`src/panel_view.rs:1718`, escena de 7 capturas): ahí el ancho útil es 632 y
  cabe. La medida de producción solo se usa en `client_equals_surface_at_every_scale`
  (`:1116`) y `root_window_drag_keeps_header_buttons_clickable` (`:1361`), que no
  tienen tira llena.
- **Propuesta:** bajar la miniatura a 103 pt, el hueco a 6 o el «+N» a 45, y
  añadir una prueba a `PANEL_SIZE` con 6 capturas que compruebe que el borde
  derecho de `panel-more` no pasa de 614.

### PNL14-03 · Baja · Comprobado · «No disponible» documentado pero no dibujado

- **Ubicación:** `src/panel_thumbs.rs:17-23,350-355`; `src/panel_view.rs:529-543`.
- **Evidencia:** `panel_thumbs` afirma que «La vista muestra “No disponible” para
  esa tarjeta» cuando la decodificación falla. `panel_view` no consulta
  `image.error()` ni `image.wait()`: si hay handle (que lo hay incluso en fallo,
  por contrato de `sync`) dibuja `pixels_fit(image.pixels(), Fit)`; el icono
  `EDIT` solo aparece cuando no hay handle. Un PNG corrupto deja una tarjeta
  vacía sin texto ni etiqueta que lo explique. La galería sí tiene el texto
  (`src/gallery.rs:1130`).
- **Propuesta:** comprobar `image.error()` (o píxeles vacíos) y pintar un
  placeholder con texto «No disponible» en el idioma del panel y etiqueta
  accesible; prueba con ruta inexistente.

### PNL14-04 · Baja · Comprobado · Pruebas de layout con el tamaño obsoleto 660×230/280

- **Ubicación:** `src/panel_view.rs:995,1027,1049,1183,1306,1386,1518,1693,1718,1755,1789`
  frente a `src/ui.rs:41-42` (`PANEL_SIZE` 628×198, expandido 628×248).
- **Evidencia:** solo `client_equals_surface_at_every_scale` (`:1116`) y
  `root_window_drag_keeps_header_buttons_clickable` (`:1361`) usan el tamaño
  real; el resto usa 660×230 o 660×280, que es el tamaño de un build anterior
  (el propio `docs/plan.md:78-79` lo reconoce para las capturas). Al ser más
  grande, oculta desbordes como PNL14-02 y recortes de la banda.
- **Propuesta:** usar `PANEL_SIZE` y `PANEL_SIZE_EXPANDED` (o
  `panel_height(..., true)`) en todas las pruebas de la vista; dejar 660 solo
  donde se pruebe explícitamente el caso holgado.

### PNL14-05 · Baja · Comprobado · `docs/plan.md` desactualizado en holgura y recorte

- **Ubicación:** `docs/plan.md:50-53`.
- **Evidencia:** el texto dice que el aire muerto era de 31 pt y que sin
  `panel_height` la banda recortaría 12 pt. En el código, con base 198 el
  contenido acaba en 183: tras el relleno inferior de 14 quedan 1 pt de holgura
  (`src/panel_view.rs:1102-1103`: 43 = 34 + 9), y el recorte sin `panel_height`
  es 28 pt, no 12 (aserción en `src/panel_view.rs:1662-1665`:
  `(clipped - 28.0).abs() < 0.5`). El «12» correspondería a la base inflada
  antigua (31 pt de aire), ya retirada.
- **Propuesta:** reescribir la frase: holgura actual 1 pt (14 pt con la fila
  secundaria), y recorte demostrado de 28 pt sin `panel_height`.

### PNL14-06 · Baja · Comprobado · «Combinar» se habilita con una sola captura seleccionada

- **Ubicación:** `src/panel_view.rs:649-656`; `src/ui.rs:2385-2397`.
- **Evidencia:** el botón se habilita con `count >= 2 && idle`, sin mirar la
  selección. `combine_batch` usa la selección si existe: con una sola
  seleccionada, `paths.len() < 2` y responde con «hacen falta al menos 2
  capturas» en vez de combinar. La UI ofrece una acción que su propio guard
  rechaza.
- **Propuesta:** habilitar si (hay ≥2 seleccionadas) o (no hay selección y
  `count >= 2`), o limpiar la selección cuando quede una sola.

### PNL14-07 · Baja · Comprobado · El mensaje de selección promete más de lo que hace

- **Ubicación:** `src/ui.rs:3306-3312` (escenario), `:2697-2703` (copiar),
  `:2785-2799` (guardar), `:770-779` (`panel_target`, solo pin).
- **Evidencia:** el escenario dice «Dos capturas seleccionadas; las acciones
  usan la selección». Copiar y guardar usan `batch.paths()` completo; solo
  combinar (`:2385`) y fijar (`:787`) miran la selección. La Barra del panel
  muestra `action.recopy`/`action.save` sobre todo el lote.
- **Propuesta:** o corregir el texto («combinar y fijar usan la selección»), o
  hacer que copiar/guardar respeten la selección de forma coherente.

### PNL14-08 · Baja · Sospecha · El chip de modo activo está fijado a «Región»

- **Ubicación:** `src/panel_view.rs:699-745`; `src/ui.rs:120-182` (no hay campo
  de modo de captura en `State`).
- **Evidencia:** `active` es literal: `true` para Región y `false` para
  Ventana/Monitor/Primaria/Escritorio. Pulsar cualquier chip lanza la captura y
  oculta el panel (`capture_mode`), así que al reabrir la fila siempre vuelve a
  marcar Región aunque la última captura fuera de ventana. El estado «activo» no
  representa nada real.
- **Propuesta:** guardar el último modo elegido en `State` y pintarlo, o quitar
  el estado activo de los chips (son acciones, no una selección persistente).

### PNL14-09 · Baja · Sospecha · La X sobresale 1 pt de la cabecera y ese borde arma el teclado

- **Ubicación:** `src/panel_view.rs:229` (`HEADER_HEIGHT` 28), `:58` (`icon_button`
  30), `:445-447` (`click_in_header`), `:958` (`header_bottom = 14 + 28 = 42`);
  `src/panel_click_diag.rs:293-296` (la predicción asume la X en y = 13..43).
- **Evidencia:** un icono de 30 pt centrado en una fila de 28 pt ocupa 1 pt por
  encima y por debajo de la cabecera. La prueba
  `predicted_x_rect_matches_the_rendered_panel` (`panel_click_diag.rs:914-925`)
  da por buena la geometría 13..43, así que el tramo y = 42..43 de la X queda
  fuera de la zona de no armado: un clic en ese borde ejecuta `hide_panel` (down)
  y además `arm_panel_keyboard`, justo el caso H5 que la exclusión de cabecera
  quiere evitar. No hay prueba del borde inferior.
- **Propuesta:** hacer el botón de 28 pt (o el icono de cabecera 28) o excluir
  del armado el rectángulo real de la X; prueba con `pointer_down` en el borde
  inferior de la X.

### PNL14-10 · Baja · Sospecha · La zona de no armado no coincide con la zona de arrastre real

- **Ubicación:** `src/panel_view.rs:435-447` (justificación H5: «zona de arrastre
  + iconos de ventana»), `:944-949` (`window_drag` sobre toda la raíz).
- **Evidencia:** el comentario dice que no se arma en la cabecera porque armar
  durante `WM_LBUTTONDOWN` puede comerse el clic «de la X o del arrastre». Pero
  el arrastre está declarado en la raíz entera: cualquier punto libre arrastra.
  Fuera de la cabecera se arma en cada pulsación primaria, así que si el riesgo
  es real para el arrastre, el resto de la ventana sigue expuesto; si no lo es,
  la exclusión de la cabecera no necesita el argumento del arrastre.
- **Propuesta:** medir con `CAPTURADOR_CLICK_DIAG` un arrastre desde la tira o
  el hueco, o limitar `window_drag` a la cabecera para que el comentario y el
  comportamiento coincidan.

### PNL14-11 · Baja · Comprobado · `size_pt` congelado en el diagnóstico de clics

- **Ubicación:** `src/panel_click_diag.rs:169` (campo), `:227-231` (región),
  `:365` (captura al arrancar), `:533-568` (`client_size_pt`), `:855`
  (`WM_DPICHANGED`, sin actualizar tamaño).
- **Evidencia:** `size_pt` se toma una vez en `start`. Cuando la banda de Impr
  Pant o la fila secundaria cambian el cliente (198 → 241/248/291), los puntos
  por debajo del alto inicial se etiquetan `region=outside` aunque estén dentro
  de la ventana; el log que sirve para diagnosticar clics miente en la mitad
  inferior. No hay manejo de `WM_SIZE`.
- **Propuesta:** refrescar `size_pt` en `WM_SIZE`/`WM_DPICHANGED` (o leer
  `GetClientRect` al clasificar la región).

### PNL14-12 · Info · Comprobado · `panel_click_diag::refresh` no se cablea

- **Ubicación:** `src/panel_click_diag.rs:58-68,430-447`; `src/ui.rs:3911`
  (solo `start`), `:1736,1754` (`log_visibility`), `:1751` (`note`).
- **Evidencia:** el doc avisa de que, si la subclase se instala antes que la de
  Rune (`DragRegions`, perezosa en el primer frame), `chain` solo ve la
  respuesta de winit; `refresh(window)` existe para recolocarla tras el primer
  frame y ningún llamador lo usa. `set_targets`, `log_hit_test` y `log_click`
  tampoco se cablean. El módulo está bajo `allow(dead_code)` (`:74`), así que no
  falla nada, pero su evidencia queda incompleta justo en el caso que motiva el
  módulo (la X).
- **Propuesta:** llamar a `refresh` desde `panel_geometry` (una vez, cuando la
  geometría ya es estable) o dejar escrito que la integración es parcial.

## Observaciones menores (Info)

- **PNL14-13 · `PANEL_SIZE_EXPANDED` sobra altura.** `src/ui.rs:41-42`. Con la
  fila secundaria el contenido acaba en 220 y con el relleno de 14 en 234; la
  ventana mide 248, así que sobran 14 pt, frente a 1 pt del compacto
  (`src/panel_view.rs:183`). Si 248 es una decisión de diseño, conviene
  documentarla; si no, 234 la ajusta.
- **PNL14-14 · `PANEL_MIN_SIZE` menor que el contenido.** `src/ui.rs:48`
  (alto 178) frente a 183 pt de contenido (sin el relleno inferior). Hoy es
  inalcanzable (`resizable: false` y `fit_client_size` fija 198/248/291), pero
  si alguna vez se aplicara el mínimo, la línea de estado se recortaría.
- **PNL14-15 · `panel_frame::apply` sin llamador.** `src/panel_frame.rs:52`,
  `src/main.rs:43`. El módulo se conserva «mientras otro worker retira la
  llamada», pero la llamada ya no existe en `src/`; solo lo usan sus pruebas.
- **PNL14-16 · Predicado duplicado.** `src/panel_activation.rs:74-76`
  (`windows_can_focus`) y `src/platform.rs:332-334` (comprobación local con el
  comentario «kept local so this module compiles whether or not the hub has
  registered the policy module yet»). El módulo ya está registrado
  (`src/main.rs:37`); ambas copias pueden divergir.

## Verificado sin hallazgo

- `Metrics::new(1.0)` en `panel_view.rs:599` es correcto: Rune maqueta en puntos
  lógicos y las pruebas a escala 1.5/1.75 confirman que el radio de 12 pt no
  cambia (`client_equals_surface_at_every_scale`). No debe pasarse el DPI aquí.
- `THUMB_EDGE_PT = 112` cubre la tarjeta de 104×64 a cualquier relación de
  aspecto y a escalas 1–3 (`panel_thumbs.rs:37-47,273-312`).
- `NOTICE_EXTRA_HEIGHT = 43 = 34 + 9` y `panel_height` coinciden con la banda y
  con la prueba de recorte (`panel_view.rs:1102-1103,1662-1665`).
- La banda se coloca entre cabecera y fila secundaria sin solapar controles
  (`panel_view.rs:1572-1638`), y su alto (34) es mayor que el de la cabecera (28)
  pero menor que 1.6× (44.8), como afirma la prueba.
- `empty_strip` mide 64, igual que la tira (`panel_view.rs:559,782`).
- La caché de miniaturas guarda 8 para 5 visibles (`ui.rs:55`, `sync_thumbs`), y
  `Thumbs::sync` es idempotente al reordenar (`panel_thumbs.rs:222-248`).
- La ruta demo «modos»/«combinar» no se recorta: `on_created` llama a
  `place_panel`/`sync_panel_height`, que ya leen `panel_secondary` y ajustan el
  cliente al alto expandido (`ui.rs:1716,1771-1796,3912-3918`).
- `panel_activation` está realmente cableado: `Clicked` en el press de la raíz
  (`panel_view.rs:957-970` → `ui.rs:1697-1702`), `Shown/Hidden/Visible/FocusLost`
  en `ui.rs:1706-1768,3543-3576`, y `on_visibility` del panel (`ui.rs:3926`).

## Límites

No se compiló ni se ejecutó nada: los cálculos de layout son aritmética sobre las
constantes leídas y las pruebas se citan por su aserción, no por su resultado.
Los puntos marcados «Sospecha» dependen del comportamiento de flex de Rune
(desbordamiento o encogimiento) o de la semántica del bucle de arrastre, que solo
una ejecución con `CAPTURADOR_CLICK_DIAG` y `LOCALAPPDATA` aislado podría cerrar.
