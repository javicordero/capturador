# FULL-18 · Ventanas: opacidad, tamaños, foco y colocación

- **Fecha:** 2026-12-09.
- **Alcance:** `src/platform.rs` y las opciones/gestión de ventana de `src/ui.rs`,
  `src/gallery.rs`, `src/toast.rs`, `src/settings.rs`, `src/pin_runtime.rs`/`src/pin.rs`;
  contraste con `docs/` y `packaging/`.
- **Método:** revisión de solo lectura del árbol y del checkout de Rune de la revisión fijada
  (`Cargo.toml`: `a32440d`), usado **solo** para comprobar la semántica de las APIs
  (`set_position`, `place`, `no_activate`, `request_inner_size`, `work_area`,
  `NativeDisplayId`). Sin `cargo`, sin build, sin tests, sin lanzar la app, sin registro ni
  preferencias reales.
- **Tipos:** «Comprobado» = verificado leyendo código/aritmética (sin runtime); «Sospecha» =
  depende de comportamiento en vivo o de una suposición no medida.

## Resumen

13 hallazgos, ninguno de severidad Alta: 2 Media y 11 Baja. Los dos Media son el
auto-ocultado del panel que queda desactivado tras abrir Ajustes (latch de estado,
comprobado) y la colocación del HUD que no se re-corrige tras `place` de Rune (sospecha
con mecanismo comprobado). No hay defectos de opacidad ni de tamaño puro: las cuentas de
`platform.rs` coinciden con el redondeo de Rune. Las ventanas de la app, en conjunto, están
bien tratadas; lo que falta son **re-aplicaciones después de que Rune vuelve a colocar y
redimensionar** y pruebas que midan ventanas reales en vez de repetir nuestras propias
constantes.

## Hallazgos

### F1 · Media · Comprobado · `SettingsClosed` nunca se emite: el auto-ocultado del panel queda desactivado para siempre tras abrir Ajustes desde el panel

- **Archivo:línea:** `src/ui.rs:720-727` (aplica `SettingsOpened`), `src/ui.rs:3195-3198`
  (cerrar Ajustes solo hace `settings_handle.hide()`), `src/panel_state.rs:130` y
  `src/panel_state.rs:336-343` (existe el evento y su efecto), `src/panel_state.rs:618`
  (solo la prueba lo usa).
- **Evidencia:** `open_settings` hace `self.apply_panel(Event::SettingsOpened)` antes de
  `settings.open()`, lo que pone `PanelState.dialog_open = true`. La única transición que lo
  devuelve a `false` es `Event::SettingsClosed`, y un grep de todo `src/` no encuentra
  ninguna llamada de producción (solo definición y prueba). Al cerrar Ajustes por su acción
  `Close`, por Escape o por la X del sistema, el panel no se entera.
- **Consecuencia:** `Event::FocusLost` (auto-ocultado) se ignora mientras
  `dialog_open` sea verdadero (`panel_state.rs:329-335`). Tras abrir Ajustes una vez desde
  el panel, el auto-ocultado deja de funcionar hasta reiniciar la app, aunque el usuario lo
  tenga activado.
- **Propuesta:** cablear el cierre real de la ventana de Ajustes (`on_close`/
  `on_window_released` del `WindowSpec` de `settings`, o un método público
  `State::settings_closed()` llamado desde `settings_callback` y desde el cierre nativo) a
  `apply_panel(Event::SettingsClosed)`; añadir una prueba de integración que abra y cierre
  Ajustes y exija que `FocusLost` vuelva a ocultar el panel.

### F2 · Media · Sospecha · El HUD no re-aplica su tamaño exacto ni su anclaje después de `place` de Rune

- **Archivo:línea:** `src/ui.rs:1636-1647` (`hud.place(...)` + `hud.open()`),
  `src/ui.rs:3928-3942` (único `fit_client_size` del HUD, en `on_created`), sin
  `on_window_geometry` para el HUD (`src/ui.rs:3747,3776,3793` solo lo registran panel,
  galería y aviso).
- **Evidencia:** en Rune, `WindowHandle::place` es una petición encolada; al aplicarse,
  `Host::apply_placement` (`crates/rune/src/window/host/stepping.rs:463-499`) usa
  `PlaceRequest::at(self.app.rt().window_viewport())`, es decir, el **viewport cacheado**, y
  llama a `chrome::request_inner_size` (`stepping.rs:495`). En Windows esa función hace
  `SetWindowPos` con `outer_size(w, h, borders(hwnd, dpi))`
  (`crates/rune/src/window/chrome.rs:418-421` →
  `crates/rune/src/platform/win32/frame.rs:248-258`), el mismo mecanismo que SIZE-01
  documenta como inflador de ventanas borderless (`docs/plan.md:55-70`). La primera
  apertura del HUD queda bien porque la creación aplica el `place` **antes** de `on_created`
  (`crates/rune/src/window/host/create/mod.rs:537-540`) y el fit posterior lo corrige; a
  partir de la segunda sesión la ventana ya existe y el `place` ocurre después del fit. El
  panel ya se protege de esto re-emitiendo fit y ancla en un `update` encolado
  (`src/ui.rs:1845-1867`), el HUD no.
- **Propuesta:** tras `hud.place`, encolar en el mismo `update` del panel
  `fit_client_size(hud_native, HUD_SIZE)` y una colocación propia por área de trabajo (como
  `anchor_panel`), o añadir un `on_window_geometry` para el HUD que re-aplique el fit cuando
  cambie `physical_size`. Validar en vivo a 175 % en la segunda sesión.

### F3 · Baja · Sospecha · La galería se re-ajusta *antes* del `place` encolado en las aperturas posteriores; el comentario promete un re-ajuste que no existe

- **Archivo:línea:** `src/ui.rs:1398-1425` (`gallery.place(...)` → `gallery.show()` →
  `fit_client_size` inmediato), comentario en `src/ui.rs:1413-1414`, hook de geometría en
  `src/ui.rs:3776` (solo `set_thumbnail_scale`).
- **Evidencia:** `place` y `show` son peticiones encoladas (`crates/rune/src/app/requests.rs:200-203`,
  `crates/rune/src/window/handle.rs:503-506`), mientras que `fit_client_size` es una llamada
  Win32 inmediata. En la primera apertura la creación aplica el `place` antes de `on_created`
  (que sí fija el cliente a `WINDOW_SIZE`, `src/ui.rs:3944-3953`); en las siguientes el
  `place` llega después y puede redimensionar con el viewport cacheado (mismo mecanismo que
  F2), sin que nadie lo corrija: el hook de geometría solo actualiza la escala de miniaturas.
  El comentario afirma que se re-ajusta «aquí y en cada informe de geometría», y lo segundo
  no es cierto.
- **Atenuante:** `show_gallery` está marcada `dead_code` y una prueba estructural exige que
  no se llame en producción (`src/ui.rs:4648-4657`), así que hoy es latente.
- **Propuesta:** si la galería va a seguir existiendo, mover el fit a un `gallery.update(...)`
  encolado (o al hook de geometría) y corregir el comentario; si está retirada, borrar la
  ruta muerta y sus pruebas de ventana.

### F4 · Baja-Media · Comprobado (mecanismo) · `panel_geometry` ignora el cambio de escala y no vuelve a anclar el panel

- **Archivo:línea:** `src/ui.rs:3560-3563` (`panel_geometry` solo llama a
  `sync_panel_height`), `src/ui.rs:1878-1893` (`anchor_panel`), llamadas al ancla en
  `src/ui.rs:1864,1902,2345` (show, refresco de Impr Pant, fila secundaria), no en geometría.
- **Evidencia:** `on_window_geometry` entrega `scale_factor` y tamaño aplicado
  (`crates/rune/src/window/geometry.rs:25-41,309-322`), y `fit_client_size` redimensiona con
  `SWP_NOMOVE` (`src/platform.rs:491-499`): conserva la esquina superior izquierda. Si cambia
  el DPI (cambio de escala del monitor, hotplug o `WM_DPICHANGED`), el cliente se re-ajusta al
  DPI nuevo pero el borde inferior-derecha deja de estar a `PANEL_EDGE_MARGIN` del área de
  trabajo; con DPI creciente, el panel crece hacia abajo/derecha y puede tapar la barra de
  tareas. Es exactamente el caso que REV-09 H2 arregló para los cambios de alto, pero no para
  los de escala.
- **Propuesta:** recordar la última escala vista y, si cambia en `panel_geometry`, llamar
  también a `anchor_panel()` después de `sync_panel_height()` (no hay bucle: la geometría no
  informa de la posición). Añadir prueba pura del par de tamaños a 150→175 %.

### F5 · Baja · Comprobado · `bottom_right_position` no recorta al área de trabajo cuando el panel es mayor que ella

- **Archivo:línea:** `src/ui.rs:4025-4042` (aritmética), `src/ui.rs:4345-4383` (la prueba solo
  usa 1920×1032).
- **Evidencia:** `x = work.x + work.width − size.x − inset` e
  `y = work.y + work.height − size.y − margin`, sin `max(work.x)`/`max(work.y)`. Con el panel a
  175 % mide 1099 px de ancho; en un área de trabajo de 1024×600 (VM o portátil pequeño) x e y
  salen negativos respecto del origen del área: parte del panel queda fuera de pantalla y no
  se puede recuperar. El aviso ya resuelve este caso con recorte al origen y prueba propia
  (`src/toast.rs:1041-1056,2252-2259`); el panel no.
- **Propuesta:** recortar `(x, y)` a `(work.x, work.y)` como `anchor_position` del aviso, y
  añadir el caso «ventana mayor que el área» a la prueba pura.

### F6 · Baja · Comprobado · `active_display()` usa el monitor de la ventana en primer plano, pero la documentación del panel dice «bajo el puntero»

- **Archivo:línea:** `src/platform.rs:508-523` (`GetForegroundWindow` +
  `MonitorFromWindow`), `src/ui.rs:1843-1844` y `src/ui.rs:2319-2320` («display under the
  pointer»); también consume el puntero `src/toast.rs:1098-1108` y este solo se usa si el
  foreground es nulo.
- **Evidencia:** comportamiento y comentario no coinciden; ya lo señaló REV-09 H3
  (`docs/swarm/reports/REV-09-ventanas.md:51-63`) y sigue igual. Tras un clic en la bandeja
  (o cualquier cambio de primer plano) el panel/HUD/aviso pueden aparecer en el monitor de la
  app en primer plano, no donde está el usuario. Para el HUD la intención documentada sí es
  «monitor de la ventana activa» (`docs/pruebas.md:59`); para el panel es el puntero.
- **Propuesta:** decidir explícitamente: si el panel debe seguir al puntero, usar
  `DisplayTarget::UnderPointer`; si no, corregir los dos comentarios. En cualquier caso,
  extraer la decisión HWND→DisplayTarget a una función pura con prueba (hoy no tiene ninguna).

### F7 · Baja · Comprobado (política; efecto en vivo según docs) · La galería lleva `no_activate(true)` y a la vez controles enfocables con `on_key`

- **Archivo:línea:** `src/gallery.rs:673-679` (`.no_activate(true)`),
  `src/gallery.rs:821,959,1070-1072,1152,1180` (`.focusable(true)`, `.on_key(on_card_key...)`),
  `src/gallery.rs:1200-1231` (manejo de Espacio, Supr, flechas, Home/End).
- **Evidencia:** Rune documenta `no_activate` como `WS_EX_NOACTIVATE` y «clicking or showing
  the window does not take focus from another app»
  (`crates/rune/src/window/spec/options.rs:667-669`;
  `crates/rune/src/platform/win32/window_options.rs:31-40`). Sin activación, los eventos de
  teclado van a la app en primer plano, así que las flechas/Supr/Espacio de la galería no
  pueden llegar. Las pruebas de foco de la galería son headless y no modelan el estilo
  nativo, por eso pasan.
- **Atenuante:** la galería no es alcanzable en producción hoy (`src/ui.rs:1398` `dead_code`
  y prueba estructural en `4648-4657`).
- **Propuesta:** decidir si la galería es pasiva (entonces retirar `focusable`/`on_key` o
  documentarlo) o interactiva (quitar `no_activate` o darle un camino de activación
  explícito como el panel); dejar la decisión en una prueba que compare las opciones Win32
  con la presencia de `on_key`.

### F8 · Baja · Comprobado · La lógica de foco de `CaptureVisibility` no tiene pruebas y, con los llamadores actuales, nunca se ejercita con foco real

- **Archivo:línea:** `src/platform.rs:525-603` (`fallback_focus`, `settled_foreground`,
  `restore_if`), único llamador `src/ui.rs:2571-2573`, sin pruebas en
  `src/platform.rs:744-891`.
- **Evidencia:** en `start_capture` el panel visible se oculta **antes** de `hide_windows`
  (`src/ui.rs:2556-2561`), así que `hide()` lo ve ya invisible y no lo registra. HUD y
  galería son `WS_EX_NOACTIVATE` (`src/ui.rs:104`, `src/gallery.rs:677`), por lo que
  `GetForegroundWindow() == hwnd` nunca es cierto para ellos. Conclusión: `focused` siempre
  es `false` y `restore_focus`/`fallback_focus`/`settled_foreground` no cambian nada hoy.
  Además el caso residual ya documentado en F-06 (el usuario cambia justo a la ventana que
  quedó en foreground tras ocultar → se restaura el foco igual) no tiene prueba.
- **Propuesta:** extraer `should_restore_focus(now, fallback, settled) -> bool` y probarla
  (incluido el caso residual), o simplificar la maquinaria si no se va a usar; así la
  decisión deja de ser un supuesto sin cobertura.

### F9 · Baja · Comprobado · La prueba de `PIN_SIZE` no contrasta con el `AppSpec` que dice espejar

- **Archivo:línea:** `src/pin_runtime.rs:491-498`.
- **Evidencia:** `pin_size_mirrors_the_spec_that_creates_the_window` afirma
  `PIN_SIZE == (440.0, 310.0)` y cita `src/pin.rs:374`, pero no lee `pin::spec().size`: si el
  spec cambia, la prueba sigue pasando. Es justo el punto que SIZE-01 dejó abierto
  (`docs/swarm/reports/SIZE-01-client-size.md:40-42`).
- **Propuesta:** `assert_eq!(PIN_SIZE, crate::pin::spec().size);` (y el `min_size` si
  aplica), que es la propiedad que el nombre promete.

### F10 · Baja · Sospecha · El rollback de `hide_windows` no vuelve a mostrar la ventana que falló

- **Archivo:línea:** `src/platform.rs:554-563` (bucle), `src/platform.rs:570-574`
  (`roll_back`).
- **Evidencia:** si `ShowWindow(SW_HIDE)` ocultó la ventana pero la comprobación
  `IsWindowVisible != 0` devuelve error por una carrera con DWM/estado del OS, esa ventana no
  se añadió a `hidden` y el rollback no la muestra: quedaría oculta hasta el siguiente show.
  Es un caso de borde; la ruta normal (visible tras el intento) no oculta nada.
- **Propuesta:** ante error de una ventana, intentar `show(window, focused)` también para ella
  antes de revertir el resto, o re-verificar con `IsWindowVisible` antes de decidir.

### F11 · Baja · Comprobado (latencia estimada) · `DwmFlush` por ventana en el hilo de UI antes de capturar

- **Archivo:línea:** `src/platform.rs:97-128` (`hide`, `DwmFlush` en `:113`),
  `src/platform.rs:547-566` (bucle), `src/ui.rs:1746` (`panel.hide_now()` de Rune, que también
  hace flush).
- **Evidencia:** ocultar panel + HUD + galería puede encadenar hasta 3 esperas de un refresco
  (más la del `hide_now` del panel): ~50-67 ms a 60 Hz en el hilo de UI al iniciar cada
  captura. F-06 ya lo anotó (`docs/swarm/reports/F-06.md:43-44`).
- **Propuesta:** ocultar todas y hacer un único `DwmFlush` (o dejar solo el de
  `sync_compositor`, que ya corre en el worker) si la medición en vivo confirma que no se
  cuela contenido a medio desvanecer.

### F12 · Baja · Comprobado (resultado ignorado; consecuencia Sospecha) · `SetProcessDpiAwarenessContext` no comprueba su resultado

- **Archivo:línea:** `src/platform.rs:33-51` (`:36`).
- **Evidencia:** si el proceso ya tiene otra consciencia DPI (manifest, host o winit anterior),
  la llamada falla y se sigue igual. Toda la aritmética de ventanas asume PMv2 (píxeles
  físicos de `set_position`, `work_area`, `client_pixels`); con virtualización DPI las
  medidas de `GetWindowRect`/`GetClientRect` y las posiciones no serían las mismas. Hoy winit
  también pide PMv2, así que es improbable, pero el fallo es silencioso.
- **Propuesta:** comprobar el retorno y, o bien documentar que winit lo garantiza, o bien
  registrar el error y degradar con aviso; añadir al informe de arranque el valor efectivo.

### F13 · Baja · Sospecha · El aviso calcula su tamaño con el DPI de origen antes de mover la ventana al monitor destino

- **Archivo:línea:** `src/toast.rs:950-966` (`refresh_size` → `apply_size` →
  `place`), `src/toast.rs:857-865` (`place`), `src/toast.rs:916-928` (`on_geometry`).
- **Evidencia:** `apply_size` usa el DPI de la ventana actual; `place` mueve después a
  `target_display` (monitor del foreground). Si el DPI del destino difiere, el primer tamaño
  se calcula con la escala equivocada y solo se corrige cuando llega el evento de geometría
  por el cambio de escala (que sí existe para el aviso, `src/ui.rs:3793`). Es un parpadeo de
  un frame, no un estado permanente.
- **Propuesta:** colocar primero y ajustar tamaño después (o calcular el DPI del destino con
  `display.scale`), como hace el panel con `anchor_panel`.

### F14 · Baja · Comprobado · Deriva de documentación: `TOAST_WIDTH_PT`/«364 de ancho» y el README de capturas describen estados antiguos

- **Archivo:línea:** `docs/plan.md:127,139`, `docs/swarm-status.md:79,223`; el README
  `docs/capturas/README.md:366-374,376`.
- **Evidencia:** `TOAST_WIDTH_PT` ya no existe en `src/toast.rs` (grep sin resultados). El
  ancho del aviso es dinámico: mínimo 60, máximo 372 (`THUMB_MAX_WIDTH_PT` + padding,
  `src/toast.rs:82-98,402-407`) y vale 364 solo para miniaturas 16:10 (`src/toast.rs:2116-2136`).
  El README describe el panel con «esquinas redondeadas, sombra y fondo translúcido» y menciona
  el editor, cuando WIN-01 lo dejó recto y opaco sin sombra (`src/panel_frame.rs:1-29`) y el
  editor fue retirado (`docs/swarm/reports/UI-FIX-01.md:272-278`).
- **Propuesta:** quitar la referencia a `TOAST_WIDTH_PT` y decir «hasta 372 pt (364 típico
  16:10)»; marcar el README de capturas como histórico o actualizar la descripción.

### F15 · Informativa · Pruebas puras que no miden lo que su nombre sugiere

- **Archivo:línea:** `src/ui.rs:4565-4603`
  (`own_windows_measure_the_expected_client_at_175_percent`) y
  `src/platform.rs:809-825` (`borderless_window_removes_the_frame_rune_added`).
- **Evidencia:** la primera compara `client_pixels` contra constantes calculadas por nosotros
  mismos: no mide ninguna ventana. La segunda parte de una medición histórica fijada
  (1179×542 exterior == cliente) y no la vuelve a tomar; PNL-05/SIZE-01 ya la dieron por
  histórica (`docs/plan.md:62-65`). Ambas son útiles como regresión de aritmética, pero no
  como evidencia de la ventana real.
- **Propuesta:** renombrarlas («…arithmetic…») o añadir un arnés opt-in que mida la ventana
  real (ver «Verificación propuesta»).

## Verificado correcto

- **Unidades de posición:** `WindowHandle::set_position` usa píxeles físicos de escritorio
  (`crates/rune/src/window/host/lifecycle.rs:140-168`, `PhysicalPosition`), y
  `Display::work_area()` también es física (`crates/rune/src/window/spec/display.rs:182-248`).
  `bottom_right_position` (`src/ui.rs:4025-4042`), `anchor_position`
  (`src/toast.rs:1041-1056`) y `nudge_position` (`src/pin.rs:235-267`) son coherentes con eso.
- **Identidad de monitor:** `NativeDisplayId::Windows(HMONITOR as isize)`
  (`src/platform.rs:508-523`) coincide con lo que Rune compara en
  `crates/rune/src/overlay/options.rs:10-40` y `crates/rune/src/overlay/placement.rs:230-234`.
- **Redondeo:** `client_pixels` (`src/platform.rs:396-404`) usa `f64::round`, igual que
  `outer_size_for_content` de Rune (`crates/rune/src/platform/win32/placement.rs:36-42`).
  No hay caso de `.5` que diverja entre ambos.
- **`fit_client_size`:** idempotente, con `SWP_NOMOVE|SWP_NOZORDER|SWP_NOACTIVATE|
  SWP_NOOWNERZORDER` (`src/platform.rs:455-506`), no-op con ventana minimizada/maximizada y
  con marco real ya exacto; no toca la posición ni el foco.
- **`no_activate`:** la matriz es coherente: panel/HUD/galería/aviso lo llevan, pin no
  (necesita teclado), Ajustes solo en demo (`src/ui.rs:77-117`; `src/pin_runtime.rs:202-206`).
  El panel tiene una política explícita y probada para armarlo/restaurarlo
  (`src/panel_activation.rs`).
- **Transparencia vs opacidad:** solo el aviso (y el pin, a propósito) son transparentes;
  panel, HUD, galería y Ajustes son opacos (`src/ui.rs:4251-4292`, `src/toast.rs:1140-1167`,
  `src/pin_runtime.rs:184-206`). El panel no pide redondeo nativo ni sombra.
- **Exclusión de capturas:** panel (salvo demo), HUD, galería, aviso y pin piden
  `WDA_EXCLUDEFROMCAPTURE`; Ajustes queda capturable por decisión del usuario
  (`src/ui.rs:4294-4340`). El aviso y el pin no se ocultan en `hide_windows` porque se apoyan
  en esa exclusión: límite conocido y documentado, no un fallo.
- **Anclaje del panel tras crecer:** `anchor_panel` usa el alto final y el área de trabajo
  real, y la prueba cubre compacto/fila/banda a 175 % con borde inferior fijo
  (`src/ui.rs:1878-1893,4345-4383`): el H2 de REV-09 está cerrado en código.

## Pruebas puras vs supuestos

- Cubierto por pruebas puras: aritmética de tamaños y anclas, opciones de ventana, política
  de activación, presupuesto del aviso, pila de tarjetas.
- Solo supuesto (sin medición real): que el marco real de cada ventana es 0 y que Rune no
  vuelve a inflarla tras `place`; que `SetPosition` en píxeles físicos aterriza donde dice en
  DPI mixto; que `WS_EX_NOACTIVATE` no impide el teclado de la galería; que el auto-ocultado
  recibe el blur con el panel no activable (`docs/plan.md:102-103`); que la colocación Edge de
  Rune es el área de trabajo (el código de este Rune usa el monitor completo,
  `stepping.rs:484-492`, aunque su doc diga lo contrario, `overlay/options.rs:62-69`).

## Verificación propuesta (no ejecutada)

Solo si el hub decide validarlo en vivo, con datos aislados y sin tocar registro ni
preferencias reales (no pulsar el botón de configuración de Impr Pant):

```powershell
$env:LOCALAPPDATA = "$env:TEMP\opencode\capturador-full18"
New-Item -ItemType Directory -Force $env:LOCALAPPDATA | Out-Null
$env:CAPTURADOR_CLICK_DIAG = "1"
.\target\debug\capturador.exe
```

Pasos manuales: (1) con el panel abierto, abrir y cerrar Ajustes desde el panel con
auto-ocultado activo y comprobar que al desenfocar el panel se oculta (F1); (2) iniciar una
sesión, terminarla y volver a iniciarla a 175 % midiendo el HUD con `CAPTURADOR_CLICK_DIAG`
o una captura de pantalla (F2); (3) mover/cambiar la escala del monitor con el panel visible y
comprobar que el borde inferior-derecha sigue a 28 pt del área de trabajo (F4); (4) con el
puntero y la app en primer plano en monitores distintos, abrir el panel y anotar en qué
monitor aparece (F6). Para F7 haría falta decidir antes si la galería debe ser interactiva.

## Límites

No se ejecutó la app ni ninguna compilación o test. La revisión es estática, en un solo equipo,
sin multi-monitor ni DPI mixto observables en vivo: todo lo que depende del runtime queda como
«Sospecha». No se tocaron registro, preferencias ni datos del usuario; el único archivo escrito
es este informe.
