# FULL-04 · DPI mixto y escalas 100-200 %

- **Proyecto:** Capturador (Rust 2024, Windows, GUI Rune).
- **Fecha:** 2026-12-09.
- **Alcance:** `src/platform.rs` (DPI awareness, `client_pixels`, `fit_client_size`), tamaños de
  panel/HUD/galería/aviso/pin (`src/ui.rs`, `src/panel_view.rs`, `src/view.rs`, `src/gallery.rs`,
  `src/toast.rs`, `src/pin_runtime.rs`, `src/settings.rs`, `src/settings_view.rs`,
  `src/panel_thumbs.rs`) y los documentos que afirman tamaños (`docs/plan.md`,
  `docs/capturas/README.md`, `docs/swarm-status.md`, `docs/pruebas.md` e informes
  `SIZE-01`, `PNL-05`, `REV-09`, `FULL-13` y `FULL-14`).
- **Método:** revisión de **solo lectura**. No se ejecutó `cargo`, ni build, ni pruebas, ni la
  aplicación; no se leyó ni escribió el registro real ni preferencias reales. Para distinguir lo
  supuesto de lo comprobado se consultó, también en solo lectura, el checkout de Rune fijado por
  `Cargo.toml` (`a32440d`), como hacen los informes del propio repositorio.
- **Definiciones:** **Comprobado** = verificado por lectura de código, pruebas o documentos, no
  por ejecución en pantalla. **Sospecha** = plausible con la evidencia disponible, sin medición
  que lo confirme.

---

## Resumen

| # | Severidad | Tipo | Tema |
|---|---|---|---|
| F04-01 | Media | Comprobado | `thumb_scale` del panel nunca se asigna: miniaturas siempre decodificadas a escala 1.0 |
| F04-02 | Baja | Comprobado | El anclaje del panel no acota al área de trabajo: puede salir por la izquierda a 175-200 % en pantallas estrechas |
| F04-03 | Baja | Comprobado | `place_panel` documenta «puntero» pero `active_display` usa la ventana en primer plano |
| F04-04 | Baja | Comprobado | El DPI de arranque es best-effort con resultado ignorado; la UI no verifica PMv2 |
| F04-05 | Baja | Comprobado | `--setup-printscreen` corre antes de fijar DPI awareness: diálogos virtualizados a 150-200 % |
| F04-06 | Baja | Sospecha | El aviso mezcla la escala de la ventana (tamaño) con la del monitor de destino (posición/presupuesto) |
| F04-07 | Baja | Comprobado | Hooks de geometría incompletos: la galería no re-ajusta (aunque el comentario lo afirma) y el HUD no tiene hook |
| F04-08 | Baja | Comprobado | `dpi_scale(0)` no usa el mismo fallback que Rune (96 fijo frente a `scale*96`) |
| F04-09 | Baja | Comprobado | La vista de respaldo de Ajustes escala las métricas por `env().scale`: doble escalado si se reactiva |
| F04-10 | Baja | Comprobado | Docs de capturas afirman que las constantes actuales son 660×230/280 y el HUD 350×84 |
| F04-11 | Baja | Comprobado | «Sin medir» en `plan.md`/`swarm-status` contradice las capturas reales CAP-04 (200 %) y CAP-05 (175 %) |
| F04-12 | Baja | Comprobado | `TOAST_WIDTH_PT` no existe; el ancho del aviso es derivado (372 máx., 364 típico) |
| F04-13 | Info | Comprobado | Cobertura: no hay prueba automática de ventanas a 125 % ni a 200 %; los vectores de `client_pixels` son 96/144/168 |

---

## Medido frente a supuesto

**Medido y documentado en el árbol (no re-ejecutado en esta revisión):**

- Panel real a **175 %**: 1099×422 px = 628×241,14 pt con banda de Impr Pant
  (`docs/capturas/README.md:19,112-115`; `docs/swarm/reports/CAP-05-capturas-despues.md`).
  Coincide exactamente con `client_pixels(628, 241, 168) = (1099, 422)`.
- Panel real a **200 %**: 1256×482 px = 628×241 pt (`docs/capturas/README.md:21,59-62`).
  Coincide con `client_pixels(628, 241, 192) = (1256, 482)`.
- Ajustes (ventana con marco) a 175 %: 1424×1184 px = cliente 1400×1120 = 800×640 pt + marco real
  24×64 (`docs/capturas/README.md:20,116-117`). A 200 %: 1626×1351 px = 1600×1280 + 26×71
  (`docs/capturas/README.md:21`).
- Galería capturada por la ruta de demo a 175 %: 1004×764 px = cliente 560×400 pt + marco 24×64;
  a 200 %: 1146×871 = 1120×800 + 26×71 (`docs/capturas/README.md:20-21,88-90`). La galería real de
  `ui::run` mide 560×266 pt (`src/gallery.rs:56-71`): la captura de demo no representa su tamaño.
- Pruebas aritméticas de `client_pixels` a 96, 144 y 168 dpi (`src/platform.rs:749-807`), y renders
  headless a escala 1.0/1.5/1.75 en panel, HUD, galería y aviso (`src/panel_view.rs:1110`,
  `src/view.rs:701`, `src/gallery.rs:1665`, `src/toast.rs:1674`). Los renders headless comparan
  **puntos lógicos**; no demuestran el rasterizado físico.

**No medido:**

- HUD y pin reales (`docs/plan.md:67-69`; `docs/swarm-status.md:205-207`), aviso real
  (`docs/capturas/README.md:79-83` lo da por no capturable) y cualquier movimiento real entre
  monitores de escala distinta. `docs/plan.md:104-107` y `docs/swarm-status.md:221-224` lo admiten.
- 100 %, 125 % y 150 % en ventana real: solo hay aritmética/pruebas headless. A 200 % sí hay
  capturas reales del panel y Ajustes (CAP-04), aunque `plan.md` diga lo contrario (F04-11).
- Comportamiento tras un cambio de DPI con la ventana ya abierta (`WM_DPICHANGED`), en pantalla.

**Supuesto (con la evidencia que lo sostiene):**

- winit conserva el tamaño lógico en `WM_DPICHANGED` (calcula el tamaño nuevo desde el viejo
  físico y la escala): `vendor/winit/src/platform_impl/windows/event_loop.rs:2314-2321` del
  checkout fijado. Por eso el error residual de no re-ajustar tras un cambio de DPI es de
  redondeo (≤1 px), no el marco entero.
- Rune redondea puntos a píxeles con `.round()` en `outer_size_for_content`
  (`crates/rune/src/platform/win32/placement.rs:38-42`): el comentario de `client_pixels`
  (`src/platform.rs:396-397`) es correcto.
- El efecto visual del desenfoque de miniaturas (F04-01) y el fuera de pantalla (F04-02) se
  deducen de la aritmética; no hay captura que los muestre.

---

## Hallazgos

### F04-01 · Media · Comprobado · La escala de las miniaturas del panel nunca llega a la caché

- **Ubicación:** `src/ui.rs:164` (campo `thumb_scale`), `src/ui.rs:2481-2487` (`sync_thumbs`),
  `src/ui.rs:3560-3563` (`panel_geometry`), `src/ui.rs:3747` (enganche del hook);
  `src/panel_thumbs.rs:29-31,42`.
- **Evidencia:** `thumb_scale` solo aparece en su declaración y en la lectura de `sync_thumbs`:
  no hay ninguna escritura en `src/` (grep). `panel_geometry` recibe `WindowGeometry` pero lo
  descarta (`_geometry`). Por tanto `sync_thumbs` pasa siempre `1.0` y `Thumbs::sync` pide
  `file_scaled(ruta, 112, 1.0)`: 112 px de lado máximo. A 175 % cada tarjeta dibuja 104×64 pt =
  182×112 px, así que la miniatura se amplía ~1,6× y se ve borrosa; a 200 %, ~1,86×. La galería sí
  conecta su escala desde `on_window_geometry` (`src/ui.rs:3776`). Ya está reportado como
  PNL14-01 (`docs/swarm/reports/FULL-14-panel.md:17,36-55`) y sigue abierto; además
  `docs/swarm/reports/PNL-05-real-gap.md:13` afirma que la escala coincide con `thumb_scale` de
  `on_window_geometry`, lo que ya no es cierto.
- **Propuesta:** en `panel_geometry` (o en `on_created` con `window.scale()`), asignar
  `s.thumb_scale = geometry.scale_factor as f32` y llamar a `sync_thumbs()` solo si cambia; añadir
  una prueba a escala 2.0 que compruebe que el raster pedido es `112 * 2`.

### F04-02 · Baja · Comprobado · El anclaje del panel no acota al área de trabajo

- **Ubicación:** `src/ui.rs:4025-4042` (`bottom_right_position`), usado en `src/ui.rs:1892`.
- **Evidencia:** `x = work.x + work.width - size_px.0 - inset`, sin `max(work.x)`. Con las
  constantes actuales: a 200 % (ancho 1256 px, inset 56) sobre un área de trabajo de 1280 px →
  `x = -32`; a 175 % (1099, inset 49) sobre 1024 → `x = -124`. A 1080p no ocurre
  (1920−1099−49 = 772). Rune usa la misma fórmula para `Edge` sin acotar
  (`crates/rune/src/overlay/placement.rs:127-150` del checkout fijado), así que no es una regresión
  frente a Rune, pero el aviso sí acota (`src/toast.rs:1052-1055`: `.max(x)`/`.max(y)`). No medido en
  pantalla: no hay monitor de ese tamaño en esta máquina.
- **Propuesta:** acotar `x`/`y` al origen del área de trabajo como hace el aviso, y añadir una
  prueba pura con 1024/1280 px a 175/200 %; alternativa, reducir el margen cuando no quepa.

### F04-03 · Baja · Comprobado · `place_panel` documenta «puntero» pero elige el monitor del primer plano

- **Ubicación:** `src/ui.rs:1843-1844` (documentación), `src/platform.rs:508-523`
  (`active_display`); lo usan el panel (`src/ui.rs:1845-1855`) y el aviso
  (`src/toast.rs:1100-1108`).
- **Evidencia:** `active_display` hace `GetForegroundWindow` + `MonitorFromWindow`, y solo cae a
  `DisplayTarget::UnderPointer` si el foreground es nulo. En DPI mixto el monitor y la escala
  elegidos son los de la ventana en primer plano, no los del puntero. REV-09 H3 ya lo señaló
  (`docs/swarm/reports/REV-09-ventanas.md:51-63`) y el código sigue igual.
- **Propuesta:** decidir la intención: usar `DisplayTarget::UnderPointer` si de verdad se quiere el
  puntero, o corregir la documentación y mantener el primer plano. Probar con monitores a la
  izquierda/arriba y escalas distintas.

### F04-04 · Baja · Comprobado · El DPI de arranque es best-effort y su resultado se ignora

- **Ubicación:** `src/platform.rs:33-36`; contraste con `src/capture.rs:1328-1365`.
- **Evidencia:** `SetProcessDpiAwarenessContext(PMv2)` se llama como sentencia, sin comprobar el
  retorno ni el contexto resultante. `fit_client_size` (`GetDpiForWindow`), `client_pixels` y todo
  el layout asumen PMv2. La captura sí lo verifica con `AreDpiAwarenessContextsEqual` y falla
  cerrado; la UI no. No hay manifiesto DPI en el repo (grep de `dpiAware`/`dpiAwareness`: solo
  documentación).
- **Propuesta:** comprobar el contexto tras fijarlo (como `capture.rs`) y devolver `Err` o avisar
  si no es PMv2. FULL-03 F-06 ya lo reporta para el arranque; aquí se subraya que las ventanas de
  UI no tienen verificación propia.

### F04-05 · Baja · Comprobado · `--setup-printscreen` corre antes de fijar DPI awareness

- **Ubicación:** `src/main.rs:94-97` (flag antes de `platform::initialize()` en `:117`) y
  `src/main.rs:106` (`CAPTURADOR_SHOT=printscreen`).
- **Evidencia:** esos caminos muestran `MessageDialog` (`src/printscreen_setup.rs:21-67`) sin
  llamar a `initialize()`: el proceso queda DPI-unaware y Windows virtualiza/escala los diálogos a
  150-200 %. El efecto visual es el comportamiento estándar de Windows, no medido aquí.
- **Propuesta:** extraer `ensure_dpi_awareness()` de `initialize` y llamarlo al principio de
  `main` (sin el mutex de instancia única, que no debe impedir el modo instalación), antes de
  cualquier diálogo.

### F04-06 · Baja · Sospecha · El aviso mezcla dos fuentes de escala

- **Ubicación:** `src/toast.rs:857-865` (`place`), `src/toast.rs:932-943` (`refresh_budget`),
  `src/toast.rs:950-966` (`refresh_size`), `src/toast.rs:916-928` (`on_geometry`);
  `src/ui.rs:3793`.
- **Evidencia:** el tamaño se aplica con `fit_client_size` (DPI de la **ventana**,
  `GetDpiForWindow`), mientras la posición y el presupuesto de miniaturas se calculan con
  `display.scale` del monitor de **destino**. Si al mostrarse la ventana aún está en otro monitor
  (caso normal en DPI mixto), el primer frame puede medirse con una escala y colocarse con otra;
  `on_geometry` lo corrige solo cuando llega el `ScaleFactorChanged` y la escala cambió. No se ha
  observado en vivo. `logical_to_px` (`src/toast.rs:1027-1030`) y `client_pixels` redondean igual,
  así que la discrepancia es solo de escala, no de fórmula.
- **Propuesta:** usar una sola escala por operación (colocar primero y ajustar tamaño+posición en
  `on_geometry`, o pasar la escala de la ventana a `place`/`refresh_budget`) y probar con escalas
  distintas en una prueba pura.

### F04-07 · Baja · Comprobado · Hooks de geometría incompletos: galería sin re-ajuste y HUD sin hook

- **Ubicación:** `src/ui.rs:1413-1414` (comentario «re-fitted … on every geometry report»),
  `src/ui.rs:3776` (handler de la galería), `src/ui.rs:3947-3953` (fit en creación);
  `src/ui.rs:3928-3941` (HUD, sin `on_window_geometry`); hooks en `src/ui.rs:3747,3776,3793`.
- **Evidencia:** el handler de la galería solo llama a `set_thumbnail_scale`; el HUD solo ajusta
  en `on_created`. Ante un cambio de DPI, winit conserva el tamaño lógico y, en las ventanas que
  tienen una colocación guardada (panel, HUD y galería usan `place`), Rune vuelve a aplicarla en
  `ScaleFactorChanged` (`crates/rune/src/window/host/events/window/mod.rs:74` →
  `window/host/stepping.rs:473-498`), así que el tamaño y el anclaje se corrigen solos; el error
  residual es de redondeo (≤1 px). El aviso, que se mueve con `set_position` y no con `place`, no
  tiene esa re-aplicación. En cualquier caso el comentario afirma un re-ajuste que no existe. El
  panel sí re-ajusta el alto en su handler (`src/ui.rs:3560-3563`).
- **Propuesta:** llamar también a `fit_client_size` en el handler de la galería (es idempotente) y
  decidir/documentar el del HUD; o corregir el comentario si se decide no hacerlo.

### F04-08 · Baja · Comprobado · `dpi_scale(0)` no usa el mismo fallback que Rune

- **Ubicación:** `src/platform.rs:390-394`, usada en `src/platform.rs:398-404` y `:485`.
- **Evidencia:** el comentario dice que 0 cae a 96 dpi, «el mismo suelo que usa el placement de
  Rune». El checkout fijado usa `(scale * 96.0).round().max(96.0)` cuando `GetDpiForWindow`
  devuelve 0 (`crates/rune/src/platform/win32/placement.rs:100-103`), es decir la escala de la
  ventana, no 96 fijo. Solo se alcanza con un HWND inválido, pero si ocurriera a 175 % el fit
  pediría el tamaño de 100 %.
- **Propuesta:** pasar la escala de la ventana como fallback o tratar 0 como error en lugar de
  asumir 96 dpi.

### F04-09 · Baja · Comprobado · La vista de respaldo de Ajustes escala dos veces

- **Ubicación:** `src/settings.rs:1866-1872` (`Metrics::new(cx.env().scale)`), frente a
  `src/settings_view.rs:907-927` (`in_points`: `Metrics::new(1.0)` + `hairline`).
- **Evidencia:** Rune ya maqueta en puntos y aplica la escala del monitor; multiplicar cada medida
  por `env().scale` en `Metrics::px` duplica el escalado si esa vista vuelve a ser la del `spec`
  (hoy está marcada `dead_code`). La vista viva lo hace correctamente.
- **Propuesta:** usar `Metrics::new(1.0)` y corregir solo el hilo, como `settings_view`; o retirar
  la vista muerta.

### F04-10 · Baja · Comprobado · Docs de capturas afirman constantes actuales que no lo son

- **Ubicación:** `docs/capturas/README.md:307-308` («constantes actuales» 660×230/280),
  `:291-298` y `:316-317` (comandos con 660), `:299` y `:324` (HUD 350×84), frente a
  `src/ui.rs:41-42` (628×198/248), `src/ui.rs:51` (HUD 334×68) y el mismo documento en `:366`
  (628×198).
- **Evidencia:** 660×230 es el panel anterior; 350×84 es el HUD anterior (`docs/plan.md:83-84` ya
  dice que hay que regenerar el HUD a 334×68). El documento se contradice entre `:307` y `:366`.
- **Propuesta:** marcar la tabla y los comandos como históricos y actualizar la línea de
  constantes actuales.

### F04-11 · Baja · Comprobado · «Sin medir» contradice las capturas reales registradas

- **Ubicación:** `docs/plan.md:62-65`, `:78-80`, `:104-107`; `docs/swarm-status.md:181-183`,
  frente a `docs/capturas/README.md:12-24,110-119`.
- **Evidencia:** CAP-05 registra el panel real 1099×422 px a 175 % (628×241,14 pt) y CAP-04
  1256×482 a 200 % (628×241 pt), con `fit_client_size`; `plan.md` afirma que las capturas reales
  son del build anterior 660×230 (1155×478) y que 628×198/241 no se ha medido. Ambas cosas no
  pueden ser ciertas a la vez. El caso sin banda (198) sí sigue sin medición específica, y
  HUD/pin/aviso siguen sin medir.
- **Propuesta:** actualizar `plan.md`/`swarm-status.md` con las mediciones de CAP-04/05 y dejar
  «sin medir» solo para lo que lo esté.

### F04-12 · Baja · Comprobado · `TOAST_WIDTH_PT` no existe; 364 no es el ancho máximo

- **Ubicación:** `docs/plan.md:127` (y `:106`, `:139`), `docs/swarm-status.md:79,223`, frente a
  `src/toast.rs:91,95-98,402-407`.
- **Evidencia:** el ancho del aviso es derivado: `MAX_CARD_WIDTH_PT = THUMB_MAX_WIDTH_PT(360) +
  2×CARD_PADDING_PT(6) = 372`; `window_width_pt` es el máximo de las tarjetas, y 364 es el caso
  típico 16:10 (352 + 12). No hay ninguna constante `TOAST_WIDTH_PT` en `src/` (grep).
- **Propuesta:** documentar «hasta 372 pt (364 típico)» y retirar el nombre de la constante muerta.

### F04-13 · Info · Comprobado · Cobertura de escalas: faltan 125 % y 200 % en la ruta de ventanas

- **Ubicación:** `src/platform.rs:749-807` (96/144/168); `src/ui.rs:4565-4603` (solo 175 %);
  renders headless a 1.0/1.5/1.75 (`src/panel_view.rs:1110`, `src/view.rs:701`,
  `src/gallery.rs:1665`, `src/toast.rs:1674`).
- **Evidencia:** no aparece 120 (125 %) ni 192 (200 %) en las pruebas de `client_pixels`; 192 no
  aparece en `platform.rs` (grep). Las capturas reales de 200 % existen (CAP-04), pero no se
  re-ejecutan aquí.
- **Propuesta:** añadir 120 y 192 a los vectores de `client_pixels` y una prueba del panel con
  banda a 120: es el caso de redondeo más justo (241×1,25 = 301,25 → 301 px = 240,8 pt; quedan
  0,8 pt de la holgura declarada de 1 pt).

---

## Verificado correcto (sin hallazgo)

- **Fit en creación de todas las ventanas borderless:** panel (`src/ui.rs:3918`), HUD
  (`src/ui.rs:3932`), galería (`src/ui.rs:3947-3953`), aviso (`src/ui.rs:3961-3979` →
  `src/toast.rs:811-824`, que llama a `refresh_size`) y pin (`src/pin_runtime.rs:245`). Ajustes no
  lo necesita: es una ventana con marco y Rune ya suma el marco real.
- **`fit_client_size` es idempotente y mide el delta real** exterior−cliente de esa ventana
  (`src/platform.rs:409-427,455-506`), con `SWP_NOMOVE|SWP_NOZORDER|SWP_NOACTIVATE|SWP_NOOWNERZORDER`:
  no mueve ni activa. Es no-op si la ventana está minimizada o maximizada.
- **Redondeo de `client_pixels`:** coincide con `outer_size_for_content` de Rune (`.round()`,
  `crates/rune/src/platform/win32/placement.rs:38-42`), comprobado en el checkout fijado.
- **Unidades:** `Display::work_area` es en píxeles físicos (`crates/rune/src/platform/win32.rs:721-733`)
  y todo el código del repo que lo usa lo trata como físico (`src/ui.rs:4025-4042`,
  `src/toast.rs:1041-1056`, `src/pin.rs:235-258`). `WindowHandle::set_position` también es físico
  (`crates/rune/src/window/handle.rs:491-496`).
- **Hilo de 1 px físico:** galería (`src/gallery.rs:188-194`) y Ajustes
  (`src/settings_view.rs:929-936`) calculan `1/scale` acotado; a 100/125/150/175/200 % mide
  exactamente 1 px físico.
- **Sin doble escalado en las vistas vivas:** panel (`src/panel_view.rs:599`), galería
  (`src/gallery.rs:179-185`), aviso (`src/toast.rs:1329,1380`) y HUD (`src/view.rs:493-572`) usan
  medidas en puntos con `Metrics::new(1.0)` o constantes directas; Rune aplica la escala una vez.
- **Rectángulos físicos del aviso:** `card_pixel_rect` redondea cada borde por separado
  (`src/toast.rs:469-475`), evitando el 1 px de más que daría `client_pixels` para un
  desplazamiento de 0.
- **El panel a 1080p:** la prueba a 175 % mantiene el panel dentro del área de trabajo al crecer
  (`src/ui.rs:4345-4383`) y la aritmética de `bottom_right_position` coincide con la de Rune para
  `Edge` (`crates/rune/src/overlay/placement.rs:127-150`).

---

## Referencias cruzadas ya reportadas (siguen abiertas)

- **PNL14-01** = F04-01 (`docs/swarm/reports/FULL-14-panel.md:17,36-55`).
- **PNL14-02**: la tira de 5 miniaturas + «+N» mide 601 pt y solo hay 600 (`panel_view.rs:494,782,799-801`;
  `FULL-14-panel.md:57-70`). No es un fallo de redondeo DPI, pero a 200 % el desborde es de 2 px.
- **FULL-13-02**: la raíz del aviso es zona de arrastre y no se re-ancla al soltar
  (`src/toast.rs:1444`; `docs/swarm/reports/FULL-13-aviso-flotante.md:67-88`). El re-anclaje al cambiar
  de DPI sí existe (`src/toast.rs:916-928`).
- **REV-09 H3** = F04-03.
- **FULL-03 F-02/F-06**: DPI de la captura/monitor; no se repiten aquí. F04-04 toca solo el arranque
  de la UI.

---

## Límites de este informe

- No se ejecutó nada: no hay medición nueva. Las cifras de 175 %/200 % vienen de
  `docs/capturas/README.md` y sus informes.
- Esta máquina tiene un solo monitor 1920×1080 (`docs/swarm/reports/REV-09-ventanas.md:6-8`), así
  que DPI mixto y multi-monitor no se han observado en vivo.
- Los efectos visuales (miniaturas ampliadas, panel fuera de pantalla, diálogos virtualizados) son
  cálculos o consecuencias documentadas de Windows, no capturas.
- No se editó ningún archivo fuera de este informe.
