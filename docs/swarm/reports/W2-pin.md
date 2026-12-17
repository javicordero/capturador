# W2 — Pin completo: opacidad, zoom y reposición por teclado

Estado: **implementado y verificado con `cargo check` + pruebas de `pin`/`pin_runtime`**.
La validación en escritorio real (transparencia/opacidad visible, exclusion de captura,
arrastre, multimonitor) queda como **prueba manual pendiente**; no se ha ejecutado GUI ni build.

Archivos tocados (sólo estos dos):

- `src/pin.rs` — estado de vista (opacidad/zoom), teclas, controles, enlace con la ventana.
- `src/pin_runtime.rs` — opciones de ventana (transparente) y enlace `WindowHandle` ↔ estado.

Sin dependencias nuevas, sin red, sin cambios en `main.rs`, `Cargo.toml`, `ui.rs`, `view.rs`.

---

## 1. API real de Rune investigada (checkout `%USERPROFILE%\.cargo\git\checkouts\rune-*\a32440d`)

Hechos comprobados en el código del checkout, no supuestos:

| Necesidad | API real | Ubicación |
|---|---|---|
| Ventana sin marco, topmost, tamaño mínimo | `WindowOptions { borderless, always_on_top, min_size, resizable, visible }` | `crates/rune/src/window/spec/options.rs:8` |
| Superficie transparente | `WindowOptions::transparent` (composición de píxeles translúcidos; en Windows usa DirectComposition cuando el swap chain es `DxgiFromVisual`) | `.../spec/options.rs:20`, `needs_no_redirection_bitmap` en `.../spec/options.rs` |
| Fuera de Alt+Tab / barra de tareas | `WindowsWindowOptions::tool_window(true)` (`WS_EX_TOOLWINDOW`) | `.../spec/options.rs` |
| Fuera de capturas | `WindowsWindowOptions::exclude_from_capture(true)` → `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` | `.../spec/options.rs` |
| Transparencia en caliente | `Tx::set_window_transparent` **recrea** la ventana en Windows (`WS_EX_NOREDIRECTIONBITMAP`), disparando `on_window_released` + `on_window` | `crates/rune/src/el/tx/window.rs:251` |
| **Opacidad de ventana** | **No existe.** `WindowHandle` no tiene `set_opacity`; `Tx` sólo tiene `set_window_transparent` y `set_window_backdrop` | `crates/rune/src/window/handle.rs` (lista `pub fn`), `crates/rune/src/el/tx/window.rs` |
| Opacidad visual del contenido | `El::opacity` / `El::set_opacity` / **`El::layer_opacity`** (subárbol como una capa compuesta, tipo CSS `opacity`; se lee en `ElementInfo::layer_opacity`) | `crates/rune/src/el/visuals/paint.rs:404,489` |
| Imagen con proporción | `El::pixels_fit(&Pixels, SurfaceFit::Fit)` (`contain`), `SurfaceFit::Fill` recorta (`cover`) | `crates/rune/src/el/visuals/image.rs:27`, `crates/rune-image/src/place.rs` |
| Píxel por píxel (100 %) | `El::surface_unscaled(true)`: un texel por píxel **físico**, ignora `SurfaceFit` | `crates/rune/src/el/visuals/image.rs:173` |
| Zoom uniforme | `El::scale(k)` escala dibujo/subárbol, conserva layout y `origin` (centro por defecto) | `crates/rune/src/el/visuals/motion.rs:18` |
| Recorte del zoom | `El::clip_soft(0.0)` en el contenedor sin escalar | `crates/rune/src/el/visuals/paint.rs:546` |
| Mover la ventana | `WindowHandle::set_position((i32,i32))` en **píxeles físicos** | `crates/rune/src/window/handle.rs:494` |
| Leer posición/escala | `WindowHandle::placement() -> Option<WindowPlacement>` (`position`, `scale` = px físicos por punto; hilo de UI) | `crates/rune/src/window/handle.rs:291`, `.../window/spec/display.rs:296` |
| Enlazar handle y estado | `WindowSpec::on_created(FnOnce(WindowHandle))` + `WindowSpec::state(S)` | `crates/rune/src/window/spec.rs:613,612` |
| Handler de teclas | `AppSpec.on_key: Option<fn(&mut S, &KeyEvent, &mut Tx) -> bool>` (puntero a función) | `crates/rune/src/app/options.rs` / `tooling.rs:50` |
| Teclas | `rune_edit::Key::{Escape, Left, Right, Up, Down, Text(String)}`; `KeyEvent { key, mods }`, `Mods::shift` | `crates/rune-edit/src/keys.rs:252,413`, reexport `rune::Key/KeyEvent/Mods` |
| Arrastre existente | `El::window_drag()` | `crates/rune/src/el/layout/pointer.rs:43` |

No hay `tx.move_window` (sólo existe `drag_resize_window` y `frame_request`); mover por teclado
pasa obligatoriamente por `WindowHandle::set_position`.

---

## 2. API nueva

### `src/pin.rs`

```rust
pub const NUDGE_POINTS: f32 = 8.0;       // paso lógico normal
pub const NUDGE_POINTS_FAST: f32 = 32.0; // paso lógico con Shift

pub struct Opacity { /* percent: u8 */ }
impl Opacity {
    pub const STEPS: [u8; 4] = [100, 75, 50, 25];
    pub const FULL / P75 / P50 / P25: Self;
    pub const fn percent(self) -> u8;
    pub fn alpha(self) -> f32;             // percent/100
    pub fn from_percent(percent: u8) -> Self; // clamp 25..=100 + paso más cercano
    pub fn next(self) / prev(self) -> Self;   // ciclos con wrap
    pub fn label(self) -> String;          // "75 %"
}

pub enum Zoom { Fit, Actual, Double }      // Ajustar / 100 % / 200 %
impl Zoom {
    pub const ALL: [Self; 3];
    pub const fn label/key/scale/unscaled;
    pub fn next(self) / prev(self) -> Self;
}

pub enum Nudge { Left, Right, Up, Down }
pub fn nudge_physical_delta(Nudge, step_points: f32, scale: f64) -> (i32, i32);
pub fn nudge_position((i32,i32), Nudge, step_points: f32, scale: f64) -> (i32,i32);

pub struct PinWindow { /* Arc<Mutex<Option<WindowHandle>>> */ }
impl PinWindow {
    pub fn handle(&self) -> Option<WindowHandle>;
    pub fn attach(&self, handle: WindowHandle);
    pub fn is_attached(&self) -> bool;
    pub fn nudge(&self, Nudge, step_points: f32) -> bool;
}

pub struct Pin {
    pub content: Option<PinContent>,
    pub opacity: Opacity,
    pub zoom: Zoom,
    pub window: PinWindow,
}
impl Pin { pub fn with_window(PinContent, PinWindow) -> Self; pub fn nudge(...) -> bool; }
```

`Pin` sigue siendo `Default` y `Send` (la prueba existente
`pin_content_is_send_so_workers_can_hand_it_to_the_ui_thread` lo compila).

### `src/pin_runtime.rs`

```rust
pub fn pinned_window_options() -> WindowOptions;           // + transparent: true
pub fn pinned_windows_options() -> WindowsWindowOptions;  // tool_window + exclude_from_capture
pub fn pinned_options() -> ConfiguredWindowOptions;       // une ambas
```

`pinned_window(id, content)` mantiene su firma: crea un `PinWindow` por ventana, lo mete en el
estado y lo enlaza con el `WindowHandle` real en `on_created` (sin variables globales). El
registro de `PinHost` compone ese `on_created` con `PinEvent::Opened` mediante un helper privado
`pinned_window_with`.

---

## 3. Teclas y controles

| Entrada | Acción |
|---|---|
| `Escape` | Cierra el pin (`tx.close_window`), como antes |
| Botón **Desfijar** | Cierra el pin, como antes |
| `← → ↑ ↓` | Mueve la ventana 8 puntos lógicos (Shift: 32) |
| `O` / `o` | Cicla opacidad 100 → 75 → 50 → 25 → 100 % |
| Botón de opacidad | Muestra el % actual y cicla igual que `O` |
| `F` / `f` | **Ajustar** (imagen completa, `SurfaceFit::Fit`) |
| `1` | **100 %** (un texel por píxel físico) |
| `2` | **200 %** (dos píxeles físicos por texel) |
| `+` / `=` / `-` | Ciclan Ajustar → 100 % → 200 % → Ajustar (y al revés) |
| Botones **Ajustar / 100 % / 200 %** | Selección directa; el activo se resalta (fondo de texto, texto de fondo) |

Claves Rune de los controles (usadas por las pruebas headless): `pin-root`, `pin-opacity`,
`unpin`, `pin-zoom-fit`, `pin-zoom-100`, `pin-zoom-200`, `pin-viewport`, `pin-image`.
Cada ventana tiene su propio árbol retenido, así que estas claves no chocan entre pins; las
claves de **ventana** (`captura-fijada-<id>`) no cambian.

Nota de UX: las flechas se consumen en el pin (el pin no tiene contenido enfocable que navegar)
y mueven la ventana. `Shift` multiplica el paso.

---

## 4. Opacidad: implementación y limitación real

Rune **no** permite opacidad de ventana (no existe `WindowHandle::set_opacity`). La única vía
real es:

1. `WindowOptions::transparent: true` al crear la ventana (`pinned_window_options`).
2. `El::layer_opacity(alpha)` sobre el panel raíz del pin, que compone todo el subárbol
   (fondo, imagen y controles) como una capa con alfa, tipo CSS `opacity`.

Se pide transparencia **en la creación**, no con `Tx::set_window_transparent`: en Windows esa
llamada recrea la ventana nativa, lo que dispara `on_window_released` y el registro de
`PinHost` lo interpretaría como un cierre (perdería el ID abierto).

Limitaciones honestas (no inventadas):

- Si el backend no compone una superficie transparente (p. ej. swap chain HWND opaco en vez de
  DirectComposition DX12), el 75/50/25 % **atenúa** el contenido pero el fondo de la ventana no
  deja ver el escritorio. En ese caso `transparent` se comporta como opaco.
- La opacidad también afecta a los controles (Desfijar incluido): a 25 % quedan tenues aunque
  siguen siendo clicables. Es el comportamiento de una opacidad de ventana real; desfijar con
  Escape sigue siendo inequívoco.
- No se usa `WS_EX_LAYERED`/`SetLayeredWindowAttributes` de Win32: no está expuesto por Rune y
  este módulo no puede tocar `platform.rs`.
- La exclusión de captura (`WDA_EXCLUDEFROMCAPTURE`) es best effort del sistema, como ya
  documentaba el módulo; no es una frontera de seguridad.

---

## 5. Zoom: modelo y por qué no deforma

- **Ajustar**: `pixels_fit(..., SurfaceFit::Fit)` (equivalente a `object-fit: contain`),
  letterbox/pillarbox centrado.
- **100 %**: `surface_unscaled(true)` → un texel de la imagen por píxel físico de pantalla,
  centrado en el viewport; si la imagen es mayor que la ventana se recorta desde el centro.
- **200 %**: `surface_unscaled(true)` + `El::scale(2.0)` (escala uniforme sobre el centro del
  viewport) → dos píxeles físicos por texel.
- El viewport (`pin-viewport`) es un contenedor **sin escalar** con `clip_soft(0.0)`, porque
  `El::scale` no recorta al padre; así el 200 % no pinta encima de la barra ni de los controles.
- Nunca se usa `SurfaceFit::Fill` ni escalas por eje: la proporción se conserva en los tres
  modos.

Matiz: `El::scale` cambia con la primavera de layout (animación corta); en un cambio de zoom es
un efecto deseado, no un defecto. El filtrado del 200 % es el lineal por defecto de Rune
(imagen suavizada); si se quisiera «píxel nítido» habría que añadir
`image_filter(ImageFilter::Nearest)` (no incluido para no alterar la lectura por defecto).

---

## 6. Reposición: paso lógico vs físico

- `nudge_physical_delta(dir, step_points, scale)` devuelve el delta en **píxeles físicos**:
  `px = round(step_points * scale)`, mínimo 1, `scale` inválido (≤0, NaN) se trata como 1.0.
- `nudge_position(from, dir, step_points, scale)` suma con saturación (`saturating_add`), válido
  también para coordenadas negativas (monitores a la izquierda/arriba del principal).
- En el handler: `handle.placement()` da la posición física actual (`position`) y el `scale` del
  monitor; se calcula la nueva posición y se aplica con `handle.set_position`. Todo en el hilo
  de UI (los handlers corren allí), que es lo que exige `placement()`.
- Paso normal 8 puntos; con Shift 32 puntos. Ejemplos verificados: scale 1.0 → 8 px; 1.5 → 12 px;
  2.0 → 16 px; Shift a 1.25 → 40 px.
- El arrastre existente sigue intacto: la barra de título y la imagen conservan
  `window_drag()`, y no se interceptan pulsaciones.
- Si la ventana aún no está enlazada (headless, o antes de `on_created`), mover es un no-op
  seguro que devuelve `false`; la tecla se consume igualmente.
- No se limita la posición al área de trabajo: el usuario puede mover el pin fuera de pantalla
  con las flechas (documentado; el arrastre tampoco lo impedía).

---

## 7. Estado, IDs y apertura múltiple

- Cada ventana recibe su propio `PinWindow` (un `Arc` con un `Option<WindowHandle>`), guardado en
  su propio `Pin`. No hay estado global ni mapa por clave.
- `PinHost` sigue asignando `PinId` monótonos y claves `captura-fijada-<id>` exactamente igual;
  ni el registro ni el ciclo `Opened`/`Failed`/`Closed` cambian.
- La opacidad y el zoom viven en el `Pin` de cada ventana: dos pins no se contagian (probado).
- `tracked_window` sigue emitiendo `Opened` en `on_created`, ahora después de enlazar el handle
  (mismo cierre de turno; el handle queda disponible para las flechas desde el primer frame).

---

## 8. Pruebas

Ejecutado (Windows, `$env:PATH="$env:USERPROFILE\.cargo\bin;$env:PATH"`):

| Comando | Resultado |
|---|---|
| `cargo check --locked` | OK (exit 0; sólo warnings preexistentes de la app) |
| `cargo test --locked pin::` | **13 passed, 0 failed** |
| `cargo test --locked pin_runtime::` | **9 passed, 0 failed** |

Cobertura automática añadida:

`pin::tests`

1. `opacity_clamps_and_snaps_to_steps` — clamp 0→25, 255→100 y barrido 0..=255 siempre en un paso.
2. `opacity_cycles_through_all_steps_and_wraps` — 100/75/50/25 con wrap en ambos sentidos.
3. `opacity_alpha_matches_percent` — `alpha()` exacto y etiqueta.
4. `zoom_cycles_and_never_uses_a_distorting_fit` — orden de modos, wrap, `scale`/`unscaled`,
   etiquetas y claves; asegura que no hay recorte deformante.
5. `nudge_moves_in_whole_physical_pixels` — 4 direcciones, scale 1/1.5/2/1.25, paso 0, scale 0/NaN.
6. `nudge_positions_are_coherent_and_saturating` — sumas, negativos y saturación en `i32`.
7. `view_renders_opacity_and_zoom_controls_in_headless` — existen los 8 controles/claves.
8. `opacity_is_applied_to_the_root_layer` — `ElementInfo.layer_opacity == 0.5` con `P50` (la
   opacidad llega al render, no sólo al estado).
9. `keyboard_shortcuts_update_state_without_a_desktop` — `O`, `+`, `-`, `F`, `1`, `2`, flechas
   (con y sin Shift), `Escape` y una tecla no mapeada, con `Tx::default()` y sin ventana.
10. `pin_window_slots_start_empty_and_are_shared_on_clone` — el hueco empieza vacío y `nudge` es
    no-op sin ventana.
11. `pins_keep_independent_view_state` — dos pins no comparten opacidad/zoom.
12. `synthetic_pin_has_accessible_close_control` (existente, adaptada a los campos nuevos).
13. `refuses_missing_pin_source_without_starting_a_window` (existente).

`pin_runtime::tests`

1. `pinned_window_options_keep_the_minimum_and_are_transparent` — transparente, sin marco,
   topmost, redimensionable, visible, `min_size == (250,155)`, sin posición/tamaño forzados.
2. `pinned_windows_options_stay_tool_window_and_capture_excluded` — igualdad con
   `WindowsWindowOptions::default().tool_window(true).exclude_from_capture(true)`.
3. `two_pins_get_distinct_keys_and_independent_window_slots` — IDs 1/2 → claves distintas con el
   prefijo correcto.
4. `pin_window_is_borderless_always_on_top_and_keeps_the_pin_key` (existente, + `transparent`).
5. Resto de pruebas existentes (claves, IDs, `Send`, PNG mínimo, fallos de origen).

### Pruebas manuales pendientes (requieren escritorio real; NO automatizadas)

- Ver que 75/50/25 % deja ver el escritorio detrás del pin (si no, comprobar que el backend usa
  DirectComposition DX12; registrar el resultado como limitación si falla).
- Flechas con DPI 100/125/150/200 % y monitor secundario a la izquierda/arriba (coherencia del
  paso físico y de la posición).
- Arrastre con ratón sobre barra e imagen tras cambiar opacidad/zoom; foco y `Escape`.
- Que el pin no aparece en capturas propias ni en una herramienta externa (`WDA_EXCLUDEFROMCAPTURE`).
- Aspecto del 200 % (suavizado lineal) y del 100 % en imagen mayor que la ventana.
- Abrir 3–4 pins, mover/redimensionar cada uno y desfijar de uno en uno.

---

## 9. Notas de integración (para el hub)

- No hace falta tocar `ui.rs`: `PinHost::new(...)` y `pins.open(path)` funcionan igual. La
  opacidad, el zoom, las flechas y el enlace del handle son internos de `pin.rs`/`pin_runtime.rs`.
- Si el hub usa el `factory` de `run_windows_with` con `pinned_window(id, content).boxed()`, el
  enlace del `WindowHandle` ya va incluido; no hay que pasar handles por `State`.
- `open_pin_now(id, content)` sigue disponible para abrir desde un handler ya en el hilo de UI.
- La ventana se crea **transparente**: si en el futuro se quisiera volver a opaca en caliente,
  `Tx::set_window_transparent(false)` recrea la ventana y dispararía `on_window_released`; habría
  que distinguir esa recreación de un cierre real en `PinHost` antes de usarlo.
- `pinned_window` figura como «never used» en los warnings del binario porque hoy el hub sólo usa
  `PinHost`; es la factoría pública documentada para el `factory` y las pruebas la cubren.
  No es un error.

---

## 10. Riesgos/incertidumbres

- **No verificado en pantalla**: la transparencia efectiva depende del backend gráfico de la
  máquina; las pruebas headless sólo confirman que `layer_opacity` llega al render.
- `El::scale` anima el cambio de zoom; no se ha medido el coste del repintado a 200 %.
- Mover la ventana no se limita al área de trabajo (puede quedar parcialmente fuera de pantalla).
- Los píxeles del 100 % son físicos: en un monitor al 200 % de escalado, «100 %» mide la mitad en
  puntos lógicos que en un monitor al 100 %. Es la semántica «tamaño real» y está documentada en
  la UI/report, pero puede sorprender; no se ha añadido un modo «100 % lógico».

---

## Actualización 2026-12-17: overlay always-on-top y barra de captura

La ventana fijada dejó de ser una `WindowSpec` normal y ahora la hospeda un
`AppHandle::overlay` de Rune (`src/pin_runtime.rs`):

- **Siempre encima de verdad**: en Wayland usa `zwlr_layer_shell_v1` en
  `WaylandLayer::Overlay` con `ExclusiveZone::Ignore`; en Windows/X11 usa el
  overlay topmost de Rune. Antes `WindowOptions::always_on_top` se ignoraba en
  Wayland y el toplevel quedaba ordenado como una ventana normal.
- **Arrastrable**: la raíz y la barra llaman a `El::on_drag` y actualizan la
  posición lógica con `OverlayPlacement::Rect` (`PinWindow::move_to`). Los
  botones conservan su pulsación y no arrastran. Las flechas siguen moviendo la
  ficha en puntos lógicos.
- **Mismo aspecto y opciones que la captura**: la barra superior reutiliza los
  iconos (`icons`), la paleta (`panel_theme`) y los textos i18n de la barra de
  captura del aviso, con guardar, copiar, copiar ruta, fijar (activo), abrir,
  quitar del lote y «Desfijar». Las acciones se reenvían al hub con
  `PinEvent::Action` y los flujos existentes (`State::apply_pin_action`); el
  pin no duplica guardado, portapapeles ni lote. Se conservan opacidad y zoom en
  una fila compacta.
- **Límites**: el overlay no tiene redimensionado interactivo nativo; el zoom
  Ajustar/100 %/200 % y la opacidad siguen disponibles. En Wayland el arrastre
  usa el puntero local de la superficie (no hay posición global en el
  protocolo); la validación manual en escritorio KDE Wayland queda pendiente.

---

## Actualización 2026-12-17 (correcciones de uso): tarjeta ceñida, sin fila de zoom, aviso retirado y HUD arriba

- **Capturas estrechas sin bandas**: `pin_card_layout` calcula el ancho lógico a partir de
  los píxeles reales del PNG y la escala del monitor (sin ampliar capturas pequeñas; las
  grandes se ajustan a 440×280 máx. conservando proporción). La tarjeta mide exactamente el
  ancho de la imagen, sin padding lateral ni borde de viewport; la imagen ocupa todo el ancho.
  La barra adapta el tamaño de botón (`action_button_sized`, 22–28 pt), oculta título/asa si
  no cabe y reparte los 7 botones en filas si hace falta, siempre dentro del ancho de la
  tarjeta.
- **Sin fila de opacidad/zoom**: se retiraron la fila, los estados `Opacity`/`Zoom`, el
  atajo `O`/`+`/`-`/`F`/`1`/`2`, las claves `pin-opacity`/`pin-zoom-*` y sus pruebas. Quedan
  la barra de captura, el arrastre, el always-on-top, las flechas y Escape para desfijar.
- **Al fijar desaparece la previsualización**: `State::pin_path` quita del aviso la tarjeta
  de captura cuyo PNG coincide (`notices::dismiss_capture_toast_path`), también cuando el
  pin se pulsa desde la propia barra del aviso; las demás tarjetas y acciones (guardar,
  copiar, copiar ruta, abrir, quitar) conservan su flujo.
- **HUD de sesión arriba a la derecha**: en Wayland la tarjeta «Sesión de capturas activa»
  usa ahora un overlay (`session::attach_hud_overlay`) anclado `Top` / `End` con el mismo
  `RIGHT_MARGIN_PT` que el aviso de capturas (que sigue abajo a la derecha). En X11/Windows
  conserva la ventana normal colocada en el mismo borde. `hud_should_show` la oculta en
  cuanto empieza una captura (`start_capture` antes de lanzar el worker) y la vuelve a
  mostrar al terminar si la sesión sigue activa; si se finaliza la sesión o se cancela sin
  sesión, permanece oculta.
