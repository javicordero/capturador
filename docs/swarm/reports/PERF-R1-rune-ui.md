# PERF-R1 · Patrones de rendimiento de anomaly-rune-ui

- **Encargo:** estudiar `https://github.com/anomalyco/anomaly-rune-ui` y extraer
  patrones concretos aplicables a Capturador (panel, galería, ajustes, HUD, pin).
- **Fecha:** 2026-12-11.
- **Estado:** completado con red. Solo lectura: clon temporal en
  `C:\Users\Usuario\AppData\Local\Temp\opencode\research\rune-ui`; no se tocó
  código de Capturador, no hubo commits ni push, y no se ejecutó cargo/test/build
  en el repo de Capturador.
- **Único archivo escrito:** este informe.

## 1. Fuentes

| Qué | Dónde |
|---|---|
| Repo | `anomalyco/anomaly-rune-ui` (GitHub) |
| Revisión leída | `9c7545e2b9ba022e3a5f953c57c44b420cc65ab7` (`9c7545e`, 2026-12-11, «bump rune to 70a8c6622») |
| Rune que fija el kit | `70a8c662286cc929b531cfde0514b4a1c1649c43` (`Cargo.toml` del repo) |
| Rune que fija Capturador | `a32440d3cf787e90bb9eafcf6618ea1b67eadfac` (`Cargo.toml` de Capturador) |
| Contexto Capturador | `AGENTS.md`, `docs/lecciones-ecosistema.md`, «Ronda de rendimiento» de `docs/swarm-status.md` |

Las APIs de Rune que usan los patrones de abajo **existen en el pin de
Capturador** `a32440d` (comprobado en el checkout local de cargo):
`rune::memo::layout_with` / `layout_size`
(`crates/rune/src/memo/reads.rs:158,170`), `Cx::layout_with` / `layout_size`
(`crates/rune/src/runtime/layout_read.rs:342,351`), `Tx::live_only` /
`local_only` / `instant` (`crates/rune/src/el/tx.rs:426,446,479`) y
`on_scroll_offset` (`crates/rune/src/el/layout_watch.rs:339`). El comportamiento
exacto puede variar entre revisiones de Rune: al implementar, verificar en el pin
de Capturador.

## 2. Qué es (y qué no es) esta fuente

Es un **kit de componentes** Rune para apps de Anomaly (ajustes, modales, picker,
menú, paleta ⌘K, toasts, keycaps, permisos, About), no un motor de render ni una
app de captura. Por eso:

- **No hay listas virtualizadas ni perezosas.** El patrón más cercano es altura
  máxima + scroll + fades condicionales (§3.D).
- **No hay imágenes ni decodificación.** Los iconos son glifos vectoriales
  (`rune_kit::glyphs`); no hay caché de píxeles ni presupuesto de memoria de
  imagen. Para miniaturas/previews de Capturador vale lo ya aprendido en
  `docs/lecciones-ecosistema.md` (tope de caché, presupuesto en frío, escaneo por
  cabeceras), no este repo.
- **No hay benchmarks ni perfiles.** Es un repo de tests de comportamiento; sus
  decisiones de rendimiento son de diseño, no medidas. No se citan cifras.
- Lo que sí aporta: **invalidación selectiva de Rune**, **scroll sin reconstruir
  la vista**, **medición memoizada**, **techos de lista**, **contrato de poll**,
  **presupuesto de movimiento** e **identidad estable de nodos**, todos con
  código real y con línea exacta.

## 3. Patrones concretos

### A. Invalidación selectiva: `local_only`, `live_only`, `instant`

El patrón más valioso y el más repetido. En un handler de puntero sobre una fila:

- `crates/anomaly-rune-ui/src/picker.rs:397-405`
- `crates/anomaly-rune-ui/src/palette.rs:379-389`
- `crates/anomaly-rune-ui/src/menu.rs:300-305`

```rust
.on_pointer_move_local(move |s, ev, tx| {
    if row_under_pointer_changed(s, ev) {
        tx.local_only(); // esta ventana se rehace; las demás no se despiertan
        tx.instant();     // sin animar el cambio de resaltado
    } else {
        tx.live_only();   // no hay cambio visible: ni siquiera se reconstruye
    }
})
```

Semántica en el pin de Capturador (`crates/rune/src/el/tx.rs:412-449`):
`live_only` no reconstruye la vista (solo valores `Live`); `local_only`
reconstruye esta ventana pero no incrementa la revisión compartida ni despierta
ventanas hermanas; `instant` aplica el cambio sin animación.

También se usa `instant` para cambios que no ganan nada animándose:

- `palette.rs:260-263` (mover el resaltado y `scroll_into_view`),
  `palette.rs:272-277` (cerrar/paso atrás), `palette.rs:443` (abrir).
- `menu.rs:216-217`, `segmented.rs:96`, `settings/sidebar.rs:156`.
- `apps/showcase/src/main.rs:33` (⌘K), `apps/showcase/src/commands.rs:186`
  (cambio de shell), `apps/showcase/src/chrome.rs:77,162`.

**Aplicabilidad a Capturador**

- Es una app **multi-ventana** (panel, galería, ajustes, HUD, pin, toasts; el pin
  usa `App::shared_window` / `open_shared_window`: `src/pin_runtime.rs:12-14`).
  `local_only` evita despertar las demás ventanas en hover/selección.
- Hoy Capturador usa `tx.instant()` una sola vez (`src/ui/printscreen_setting.rs:143`)
  y no usa `local_only` ni `live_only` (búsqueda en `src`).
- Superficies candidatas: hover de miniaturas y chips (`src/gallery/view.rs`,
  `src/panel_view/widgets.rs`), filas de ajustes (`src/settings_view/rows.rs`),
  botones del pin (`src/pin.rs`), cambio de apartado
  (`src/settings_view/render.rs:211`).

### B. Scroll sin reconstruir la vista: `Live` + `on_scroll_offset`

- `crates/anomaly-rune-ui/src/settings/shell.rs:394-421`: el viewport lleva
  `.scroll(ScrollSpec { stick_bottom: false })`, `.scroll_fade(...)`,
  `.scroll_margin(...)` y `.on_scroll_offset(move |at| rule.set(opacity(at.offset[1])))`.
  El comentario de `shell.rs:413` lo dice: «Sets a live value only: a scroll
  frame moves the hairline without a view rebuild».
- `Live<f32>` se crea en `shell.rs:229` y `shell.rs:296`; el mapeo puro está en
  `surface.rs:141-146` (`scroll_rule_opacity`).
- Fades solo cuando hay contenido oculto: `palette.rs:202-208` y
  `palette.rs:211`; `picker.rs:289-298` (altura máxima y margen de scroll).

**Aplicabilidad:** regla/cabecera y fades de scroll en ajustes
(`src/settings_view/render.rs:236` ya usa `ScrollSpec`), galería
(`src/gallery/view.rs:348-355`) e historial. Solo para propiedades visuales:
un valor `Live` no recalcula layout.

### C. Medición memoizada y caché de datos derivados

- `crates/anomaly-rune-ui/src/picker.rs:328-336`: el listbox de un campo reutiliza
  el ancho medido del trigger en el frame anterior con
  `rune::memo::layout_with(&self.trigger_key(), |r| r[2].to_bits())`, con fallback
  a `min_w/max_w` si aún no hay medida. La clave es el `key` estable del trigger.
- `toast.rs:24-25` y `toast.rs:305-310`: `cx.layout_size(&toast_key(id))` para la
  altura real de cada tarjeta, con `FALLBACK_HEIGHT` solo en el frame 0.
- `permissions.rs:275-283` y `permissions.rs:380-382`: **una** medición del botón
  más ancho para toda la tarjeta, reutilizada por todas las filas.
- `segmented.rs:295-298`: anchos de etiqueta medidos una vez por control y
  reutilizados en `labels_fit` / `tracks`.
- `decision.rs:274-277,341`: ancho de la columna de etiquetas medido una vez y
  usado al pintar las filas.
- Caché estática de datos inmutables: `theme.rs:269-273` cachea el `Kit` en
  `OnceLock` con índice finito `[tema][perfil][sRGB]` (2×3×2); `apps/showcase/src/panes/shortcuts.rs:84`
  cachea los acordes reservados en un `OnceLock`.

**Aplicabilidad:** el rail de controles/valor de ajustes, columnas de la
galería a partir del ancho disponible, barra del pin y chips del panel. En
Capturador ya hay `OnceLock` para datos inmutables (`src/sound.rs:98`,
`src/panel_click_diag.rs:116`, `src/ui/settings_bridge.rs:252`) pero no
`memo::layout_with` ni `memo::layout_size` (búsqueda en `src`).

### D. Techos de lista y presupuestos

- `palette.rs:45` `ROWS_MAX_H = 410.0` + `palette.rs:204`: la lista se corta a una
  altura máxima y hace scroll; los fades solo se activan si
  `list_height(...) > ROWS_MAX_H` (`palette.rs:202`).
- `settings_search.rs:20` `MAX_HITS = 7` y `settings_search.rs:91`
  `ranked.truncate(MAX_HITS)`.
- `palette/state.rs:333-335`: recientes acotados (`retain` + `truncate(RECENT_LIMIT)`).
- `toast.rs:314`: `Vec::with_capacity(entries.len())` y pila de toasts con solo 3
  tarjetas asomando (doc del módulo `toast.rs:1-6`).

**Aplicabilidad:** galería e historial (la ventana de la galería ya es fija,
560×266, y la caché de miniaturas está topada en 48), resultados de búsqueda de
ajustes y pila de toasts. Ojo: es un **techo**, no windowing; todas las filas
bajo el techo se siguen construyendo.

### E. Presupuesto de frames: `poll` que devuelve «cambió» + `wake_at`

- `confirm_button.rs:11,69-70`: `tick` devuelve `true` solo cuando el estado
  cambia; «an idle window draws nothing». El temporizador se agenda con
  `tx.wake_at(until)` (`confirm_button.rs:53-57`).
- `decision/settle.rs:98-99`: el `tick` pide un solo frame cuando el guard pasa a
  listo.
- `toast.rs:212-228`: `tick` expira toasts y propaga `WakeAt`; `toast.rs:156-172`
  coalesce por `key`.
- `settings_search.rs:148-152`: el flash de llegada agenda `tx.wake_at(until)`.
- `apps/showcase/src/state.rs:518-534` agrega los `tick` de todos los temporizadores
  y `apps/showcase/src/main.rs:75-77` lo expone como `poll`.

**Aplicabilidad:** HUD y pin (cuenta atrás, estados «listo»), toasts, chequeo de
actualizaciones, operaciones `busy`. Capturador ya tiene `gallery::poll`
(`src/gallery/thumbnails.rs:294`) y `toast::poll` (`src/toast/clock.rs:111`):
extender el mismo contrato «devuelve si cambió» y usar `wake_at` en vez de
esperar o sondear.

### F. Presupuesto de movimiento y Reduce Motion

- `motion.rs:28-35`: menús abren «in the frame asked for» (`Spring::NONE`) y
  salen con un fade corto; `motion.rs:146-160` (menú) y `motion.rs:162-164`
  (paleta ⌘K, sin movimiento).
- `palette.rs:224-228`: `Transition::none()` para que ⌘K no parpadee.
- `permissions.rs:245,261` y `settings/nav.rs:14`: `frame_motion(Anim::INSTANT)` /
  `instant_entrances` donde un cross-fade no aporta.
- `theme.rs:539-545`: `looping(PULSE)` solo para un punto vivo; `permissions.rs:301`
  documenta que una checklist en reposo no dibuja frames; bajo Reduce Motion no
  se pulsa (`permissions.rs:306`).

**Aplicabilidad:** aparición del panel/HUD, cambio de apartado, selección de la
galería, indicador de captura en curso. Copiar la intención (instantáneo donde
no aporta), no las constantes.

### G. Identidad estable de nodos

- Claves por elemento en todo el kit: `picker.rs:427` (`option_key`),
  `toast.rs:250` (`toast_key`), `palette.rs:77` (`row_key`), y `.key(...)` en
  cada fila/control.
- La clave es la identidad que Rune usa para conservar estado, foco y motion
  entre frames. Cambiarla por contenido que muta fuerza remount; repetirla entre
  hermanos mezcla estado.

**Aplicabilidad:** Capturador ya clavea casi todo (`gallery/view.rs:390`
`item_key(id)`, `panel_view/widgets.rs:26,110`, `toast/view.rs:120,162`). La
regla que falta documentar es: clave = id estable y único, nunca índice ni
texto mutable.

## 4. Aplicabilidad por superficie (resumen)

| Superficie | Patrones | Archivos de Capturador |
|---|---|---|
| Panel | A (hover de chips/botones), C (medir chips una vez), F (sin loop oculto), G | `src/panel_view.rs`, `src/panel_view/widgets.rs`, `src/panel_view/thumbs.rs` |
| Galería | A (hover/selección), B (fade de scroll), D (techo de filas), C (ancho de celda), G | `src/gallery/view.rs`, `src/gallery/thumbnails.rs` |
| Ajustes | A (filas/popup), B (regla de scroll), C (rail de valor), D (búsqueda), F (cambio de apartado) | `src/settings_view/render.rs`, `rows.rs`, `popup.rs` |
| HUD | E (poll/wake), F (aparición sin motion), G, Reduce Motion | `src/ui/session.rs` |
| Pin | A (`local_only` entre ventanas), C (medidas de barra), E, F | `src/pin.rs`, `src/pin_runtime.rs` |

## 5. Candidatos priorizados

Impacto estimado por el patrón (evitar reconstrucciones/despertares), **no
medido** en Capturador. Riesgo = probabilidad de romper comportamiento o dejar
estado obsoleto; esfuerzo = cambio + verificación.

| # | Candidato | Superficie | Impacto | Riesgo | Esfuerzo |
|---|---|---|---|---|---|
| 1 | `local_only`/`live_only`/`instant` en handlers de puntero y teclado | Galería, panel, ajustes, pin | Alto | Bajo | Bajo |
| 2 | `Live` + `on_scroll_offset` para fades y regla de scroll | Ajustes, galería, historial | Medio-alto | Bajo | Bajo |
| 3 | Techos de lista + fades condicionales (`ROWS_MAX_H`, `MAX_HITS`) | Galería/historial, búsqueda de ajustes | Medio | Bajo | Bajo |
| 4 | Medición memoizada (`memo::layout_with` / `layout_size`) | Panel, pin, ajustes | Medio | Medio (clave única) | Medio |
| 5 | Contrato de `poll` («¿cambió?») + `wake_at` | HUD, pin, toasts | Medio | Bajo | Bajo |
| 6 | Presupuesto de movimiento (instantáneo donde no aporta, Reduce Motion, sin loops ocultos) | Panel, HUD, ajustes | Bajo-medio | Bajo | Bajo |
| 7 | Una sola medición por tarjeta/control | Galería, panel, ajustes | Bajo-medio | Bajo | Medio |

Orden sugerido: 1 → 2 → 5 → 3 → 4 → 7 → 6, midiendo commits/tiempo antes y
después con el estilo de arnés ignorado de `docs/lecciones-ecosistema.md` §2.

## 6. Qué no copiar

1. **La idea de que este kit virtualiza.** No lo hace: todas las filas se
   construyen; solo hay techo + scroll. Para la galería, el windowing sigue
   siendo trabajo propio de Capturador.
2. **Imágenes/decodificación/presupuesto de píxeles.** No existe en la fuente.
   Aplicar lo ya aprendido en `docs/lecciones-ecosistema.md` (caché 48, 0 en
   frío, previews del pin con presupuesto).
3. **Constantes de springs, duraciones, densidades (48 pt de fila, 3 perfiles)
   y tamaños de superficie.** Capturador deriva sus tamaños del contenido
   (decisión 11 de `docs/swarm-status.md`) y tiene su propio lenguaje de
   movimiento. Copiar la intención, no los números.
4. **`heights.iter().find(...)` por entrada en `toast.rs:310`.** Es O(n²);
   aceptable con 3 toasts, malo en listas grandes.
5. **El ranker difuso sin prefiltro.** `palette/rank.rs:170-205` tiene un DP con
   bucle interno O(m·n²) y `rank.rs:70-78` asigna `Vec<char>` por item:
   prefiltrar y acotar antes de rankear; no ejecutarlo por tecla sobre miles de
   capturas.
6. **`format!` por frame para claves** (`trigger_key`, `toast_key`, `row_key`):
   asigna Strings; irrelevante con decenas de nodos, evitable en bucles de miles.
7. **Cachés estáticas sin cota.** `theme.rs:269-273` es finita (12 entradas);
   una caché indexada por datos arbitrarios del usuario crecería sin límite.
8. **`memo::layout_with` con closure que captura o clave no única.** La firma
   exige `'static` y `PartialEq`; con clave duplicada se lee la medida de otro
   elemento.
9. **`Live` para geometría o layout.** Un commit `live_only` no reconstruye la
   vista; usarlo para algo que cambia tamaño deja la UI obsoleta (Rune lo avisa
   en debug: `tx.rs:412-425`).
10. **`Paint::from_cx` repetido por helper.** Mide breakpoints en cada llamada
    (`layout.rs:19-21`); pasar `Paint` una vez por vista.
11. **Añadir el kit como dependencia.** Es alpha, git-pinned, trae su propio tema
    y fija otra revisión de Rune (`70a8c6622` frente a `a32440d`). Es una
    fuente de patrones, no una integración.

## 7. Verificación propuesta (sin ejecutar en esta ronda)

- Contar commits/rebuilds por interacción con `FrameStats` (Rune) y el
  auto-check de `live_only` en debug (`tx.rs:412-425`).
- Arnés ignorado reproducible estilo `perf_bench` de Capturador: baseline,
  cambio, after, con la misma metodología.
- Capturas headless antes/después para confirmar que el cambio es solo de
  coste y no de píxeles; dimensiones y `warnings: []`.
- Para `memo::layout_with`/`layout_size`: prueba de clave duplicada y de
  primer frame (fallback), además de la prueba de medida correcta.

## 8. Límites del informe

- No se midió nada: el repo fuente no trae benchmarks y las reglas de esta
  ronda prohíben ejecutar cargo/test/build en Capturador.
- La aplicabilidad por superficie es una propuesta de lectura de código, no
  una verificación en vivo; varias superficies de Capturador solo están
  validadas headless (HUD, pin, panel).
- La revisión de Rune fijada por Capturador puede diferir en detalles de
  comportamiento de las APIs citadas; se comprobó su existencia, no su
  semántica completa.
