# PERF-R1-rune

Estudio de patrones de rendimiento en el código de Rune (sin parchearlo) y qué puede
aprovechar Capturador en su propio código.

- **Fecha:** 2026-12-11
- **Estado:** entregado; solo lectura sobre Rune y Capturador, sin builds ni tests.
- **Alcance:** arquitectura, reactividad/memoización, virtualización, cachés y presupuestos,
  trabajo fuera del hilo de UI, reutilización de pintura y reutilización de texto.

## 1. Fuentes

Copia local de la fuente usada (no hizo falta red ni clonar):

```
C:\Users\Usuario\.cargo\git\checkouts\rune-c9b805e9ed8a3730\a32440d
```

Documentos leídos de esa copia:

| Documento | Líneas | Uso |
|---|---:|---|
| `ARCHITECTURE.md` | 150 | crates, modelo de frame, propiedad de estado, render |
| `PLAN.md` | 229 | dirección, capacidades, objetivos de rendimiento |
| `crates/rune/README.md` | 434 | modelo de vista/estado, regiones, layout, texto, tooling |
| `research/06-reactivity-animation.md` | 848 | reactividad y animación (sustituto de REACT.md) |

**Nota honesta:** en la revisión fijada `a32440d` **no existe `REACT.md`** (ni en la raíz ni en
otro directorio). El documento de reactividad disponible es
`research/06-reactivity-animation.md`; además, la sección «Derived data and reactive regions»
de `crates/rune/README.md` (línea 122) recoge la API. Este informe usa ambos.

Las referencias `archivo:línea` son de la copia anterior; las de Capturador, del repo
`C:\Users\Usuario\Desktop\capturador`.

## 2. Patrones concretos

### 2.1 Virtualización por ventana, con overscan y fast path de remount

Rune no construye filas fuera de la ventana montada:

- `crates/rune/src/el/virtual_rows.rs:105` `virtual_rows`: el número de filas, la clave por
  índice y el constructor por índice; layout solo llama `build` para las filas montadas.
- `crates/rune/src/el/virtual_rows.rs:142` `virtual_cols` y `:180` `virtual_grid`:
  equivalentes horizontal y de rejilla (columnas derivadas del ancho, con reflujo sin
  re-key de tiles). `:274` `virtual_overscan` ajusta cuánto se monta fuera del viewport.
- `crates/rune/src/runtime/virtual_list/window.rs:9` `note_drawn_rows`: conserva montadas las
  filas que el último frame dibujó dentro del viewport.
- `crates/rune/src/runtime/commit/relayout.rs:101` `CommitKind::{Rebuild, Relayout, Remount}`:
  un scroll puro de una lista elegible toma `Remount` (`:128`), que no vuelve a correr `view`.
- `crates/rune/src/runtime/commit/remount/eligibility.rs:51` `RemountCheck`: eligibilidad por
  lista, con motivos de bloqueo explícitos en vez de fallar en silencio.
- `crates/rune/src/el/virtual_rows.rs:210` `virtual_rows_version` y `:229`
  `virtual_rows_append_only`: evitan recorrer todas las claves cuando la lista no cambió
  (o solo creció al final). `:321` `virtual_row_heights` mide alturas por fila.
- `crates/rune/src/el/virtual_rows.rs:439` `on_visible_rows`: avisa de la franja visible
  cambiada, para disparar trabajo solo de esas filas.

**Aplicabilidad a Capturador**

- La galería ya usa `virtual_grid` en `src/gallery/view.rs:362`. Lo que falta es que cada
  tarjeta no se reconstruya en cada commit (ver 2.2) y aprovechar `on_visible_rows` para pedir
  miniaturas solo de lo visible.
- Una lista de historial larga es el caso natural de `virtual_rows` +
  `virtual_rows_version`/`append_only` (el historial crece al final).
- El panel (628×198), HUD (334×68) y pin (440×310) son demasiado pequeños: virtualizar ahí
  añade complejidad sin ganancia. Ajustes es una lista corta de filas; tampoco lo necesita.

### 2.2 Memo por subárbol y regiones reactivas por lecturas rastreadas

- `crates/rune/src/memo.rs:430` `memo(id, version, build)`: si `version` no cambió, no se
  llama al closure y se reutiliza el subárbol anterior con los mismos nodos y estado.
- `crates/rune/src/memo/region.rs:29` `region(id, build)` y `:38` `region_with`: el
  «version» de la región son las lecturas `Tracked` que hizo, más sus lecturas de layout y
  caret; en debug se reconstruye lo reutilizado y se avisa si diferiría.
- `crates/rune-core/src/tracked.rs:55` `Tracked<T>`: lectura registra celda+versión; escritura
  sube la versión. `crates/rune-core/src/derived.rs:36` `Derived<T>`: cache de un valor
  derivado; un hit comprueba sus entradas, clona un `Rc` y no ejecuta el closure.
- `crates/rune/src/runtime/commit/memo_reuse.rs:1` reutiliza el slice de nodos ya aplanado y
  el subárbol Taffy del memo; `:89` decide si un nodo es «clean» para saltarse el diff por
  nodo, `:128` agrupa spans contiguos limpios. `memo_reuse/same.rs:103` compara visuales y
  `:460` decide si el `El` raíz memoizado es reutilizable.
- `crates/rune/README.md:118`: `rune::memo` comparte subárboles, nodos aplanados y layout
  Taffy entre commits.

**Aplicabilidad a Capturador**

- **Galería:** cada tarjeta (`render_card`, `src/gallery/view.rs` tras `:362`) se reconstruye
  al cambiar selección, hora o cualquier campo del estado. `memo(item_key(id), (revision,
  selected))` (o `region` con el estado de la tarjeta en `Tracked`) reduciría el coste a las
  tarjetas afectadas.
- **Ajustes:** envolver cada apartado (`src/settings_view/render.rs:22` sidebar, `:202`
  content) en `memo`/`region` con la revisión del modelo evita reconstruir las 4 secciones
  cuando cambia una fila.
- **Panel:** el cuerpo entero se construye en `src/panel_view.rs:134`; memoizar cabecera y
  tarjeta por partes estables ayuda cuando solo llega una miniatura nueva.
- **Pin:** el cromo (`src/pin.rs:924`) es estable; el preview ya es asíncrono. Un `memo` para
  el cromo y el estado del zoom deja el coste en la capa de imagen.

### 2.3 Presupuestos de memoria y liberación en reposo

- `crates/rune-text/src/lib.rs:6-11`: layouts de texto cacheados por hash de
  (texto, spans, estilo, escala, ancho), retenidos dos commits sin uso y luego con presupuesto
  LRU (`STALE_BYTES`); un ancho no cacheado re-corta un layout existente en vez de re-shapear.
- `crates/rune-text/src/atlas.rs:88-89`: presupuesto de 8 MiB para glifos de color antes de
  desalojar en el límite de frame.
- `crates/rune/src/runtime/rest.rs:1` y `:66`: liberación de memoria al reposar (layouts,
  imágenes, máscaras, tablas), con `shrink_*` acotados (`:37`, `:44`, `:51`, `:58`).
- `crates/rune/src/runtime/commit/parked_virtuals.rs:1-10`: LRU acotada de tablas de listas
  virtuales desmontadas (claves, alturas, sumas) para que un cambio de pestaña caliente no
  recorra `0..rows.count`; `:40` `park` y `:64` `take`. Se vacía en `rest()`.
- `crates/rune/README.md:315-317`: ventanas en reposo sueltan layouts, imágenes y destinos GPU
  tras 10 s de inactividad; `malloc_trim` fuera del hilo en Linux/glibc.

**Aplicabilidad a Capturador**

- La galería ya tiene tope de miniaturas (48) y presupuesto en frío; el pin ya tiene
  presupuesto de previews decodificadas. El patrón que falta es **conservar tablas caras de
  listas entre ocultar/mostrar** (equivalente a `parked_virtuals`) en vez de tirarlas siempre,
  y medir el intercambio memoria/latencia antes de cambiarlo.
- Mantener textos estables cuando no cambian (ver 2.5) es la forma más barata de no gastar el
  presupuesto de layouts.

### 2.4 Trabajo fuera del hilo de UI: latest-wins, tareas y prewarm

- `crates/rune-core/src/latest.rs:105` `Latest<T>`: petición en un pool acotado (máximo 4
  hilos, que mueren tras 10 s de inactividad), `request` (`:310`), `request_opt` (`:319`),
  `request_if_changed` (`:347`); una respuesta vieja nunca pisa a una nueva, y el debounce
  agrupa ráfagas (cabecera del archivo, líneas 16-31).
- `ARCHITECTURE.md:68-72`: `task::spawn`/`serve` para trabajo puntual o servicios, decodificación
  de imágenes fuera del hilo, y `prewarm_gpu` creando dispositivo y pipelines en un hilo
  mientras arranca el bucle de ventana.
- `crates/rune/src/render/prewarm.rs:43`: el hilo `rune-gpu-prewarm`; un prewarm superado se
  descarta al terminar.

**Aplicabilidad a Capturador**

- Capturador ya usa worker + generación para combinar y previews del pin, y escritura
  coalescida. `Latest` sería la versión nativa de ese patrón: candidato para el filtro/escaneo
  del historial y la decodificación de previews. Migrar solo si se mide: la maquinaria actual
  ya está probada.
- `prewarm_gpu` es un candidato de arranque medible (en headless la init de GPU dominó con
  193 ms), pero no se ejecutó ninguna compilación en esta tarea.

### 2.5 Reutilización de pintura y frames inactivos

- `crates/rune/src/runtime/paint/keep.rs:1-10`: cada paint registra por nodo lo que emitió su
  subárbol y de qué dependió (epoch de commit, filas leídas, hash del estado heredado); el
  siguiente paint copia el subárbol si nada de eso cambió.
- `crates/rune/src/el/visuals/paint.rs:512` `El::cache` (capa offscreen para un subárbol
  estable) y `:518` `cache_key`.
- `crates/rune/src/runtime/frame/idle_paint.rs:1-8`: si un frame solo despierta por un timer de
  fondo y todos los insumos de pintura son idénticos (`IdlePaintStamp`), se salta `build()`
  entero sin asignar memoria.
- `crates/rune/src/runtime/frame.rs:55` `needs_commit` y `:202` `frame_step`: el frame solo
  hace trabajo cuando hay algo pendiente.

**Aplicabilidad a Capturador**

- Mantener `.key(..)` estables en panel/galería permite que el keep de pintura acierte; cambiar
  la identidad de nodos por índices inestables lo rompe.
- El panel en reposo y el HUD se benefician de no pedir commits si nada visible cambió
  (`poll` solo cuando cambió estado visible).
- `El::cache` para el preview del pin (capa estática bajo el zoom) es medible; en el HUD o el
  panel sería sobreingeniería.

### 2.6 Texto: dos niveles (shape y rewrap) y costo de re-shapear

- `crates/rune-text/src/lib.rs:6-11`: un ancho nuevo re-corta el layout cacheado del mismo
  texto/estilo antes que volver a shapear; los glyph keys incluyen coordenadas de variación.
- `crates/rune/README.md:207`: Parley + caché de dos niveles para que redimensionar re-corte
  sin re-shapear.

**Aplicabilidad a Capturador**

- En galería, `meta_text(item, now)` cambia con el reloj y genera un texto nuevo (y por tanto
  layout nuevo) aunque el contenido visible solo cambie por minuto. Agrupar `now` en un
  intervalo (o cachear con `Derived`) ahorra re-shape en cada commit.
- El contador del HUD cambia por segundo: es corto y barato, pero solo debe cambiar cuando el
  valor cambie.

### 2.7 Datos compactos, asignaciones por fase y medición

- `crates/rune/src/render/instance.rs:279` `Instance` y `:299` `assert!(size_of == 128)`:
  una instancia POD de 128 bytes por primitiva.
- `crates/rune-staging/src/buffer.rs:8` `GrowBuffer` y `:34` `ensure`: buffers GPU que
  crecen y se reutilizan en vez de reasignarse cada frame.
- `crates/rune/src/frame/profile.rs:8` fases por frame, `:88` asignaciones del hilo por fase
  (contador de `procwatch`), `:91` `take_allocations`; `PLAN.md:70-71` exige cero
  asignaciones en estado estacionario y lo verifica con tests de contador.

**Aplicabilidad a Capturador**

- El arnés `perf_bench` de Capturador puede añadir una fase que cuente asignaciones por paso
  (no hace falta copiar el asignador de Rune; basta instrumentar lo que se mide).
- No copiar `Instance` ni el staging GPU: son detalles del renderer de Rune.

### 2.8 Arranque: on_ready, CPU-first y prewarm

- `crates/rune/README.md:303` prewarm de GPU/shaders; `:308` `CpuFirst` (pinta el primer frame
  en CPU y entrega la GPU en segundo plano); `:312-314` diferir a `on_ready` todo lo no visual.
- `crates/rune/README.md:330` marcas de lo que controla la app frente a lo que controla el
  framework.

**Aplicabilidad a Capturador**

- Capturador ya difiere trabajo a `on_ready`; el prewarm de GPU es el siguiente candidato de
  arranque si se mide primero un baseline (no ejecutado en esta tarea).

## 3. Candidatos priorizados

Escala: impacto en Capturador (alto/medio/bajo), riesgo de regresión (alto/medio/bajo) y
esfuerzo (alto/medio/bajo). Ningún candidato se implementó ni se midió aquí.

| # | Candidato | Dónde | Impacto | Riesgo | Esfuerzo |
|---|---|---|---|---|---|
| P1 | `memo` por tarjeta de galería con clave `(id, revisión)` | `src/gallery/view.rs` (tras `:362`) | Alto | Bajo | Bajo |
| P2 | `region`/`Derived` para textos derivados y secciones de Ajustes | `src/settings_view/render.rs`, `src/gallery/view.rs` | Medio | Bajo | Bajo |
| P3 | `on_visible_rows` + decodificación solo de miniaturas visibles | galería / historial | Medio-alto | Bajo | Medio |
| P4 | `virtual_rows_version`/`append_only` en la lista del historial | historial | Medio | Bajo | Medio |
| P5 | `Latest` para filtro/escaneo del historial y previews | `src/ui/history_panel.rs`, pin | Medio | Medio | Medio |
| P6 | Retención acotada de tablas de lista al ocultar/mostrar | galería / historial | Medio | Medio | Medio |
| P7 | Texto con `now` agrupado (menos re-shape) | `meta_text` de galería | Bajo-medio | Bajo | Bajo |
| P8 | `El::cache` del preview del pin | `src/pin.rs:924` | Bajo-medio | Medio | Medio |
| P9 | `prewarm_gpu` en arranque | `src/main.rs` / arranque | Medio | Bajo | Bajo |

Orden sugerido: P1 y P2 primero (baratos, medibles con el arnés existente); después P3/P4/P7;
P5/P6/P8/P9 solo con una medición previa.

## 4. Qué no copiar

- **La maquinaria interna del frame** (`frame_step`, `memo_reuse`, `keep`, `parked_virtuals`
  tal cual): es responsabilidad de Rune, no de la app. Se copia el *patrón* (reusar por
  identidad, medir asignaciones), no el código.
- **`Instance` de 128 bytes, uber-quad, staging GPU y el pipeline de shaders**: detalles del
  renderer; Capturador no los controla.
- **`virtualize` con muchas filas**: reconstruye cada fila entregada en cada commit; para
  listas largas, usar `virtual_rows`/el builder por índice.
- **La arquitectura de dos hilos (render thread) de `PLAN.md` §3**: es **Target**, no está
  construida; no citarla como patrón disponible.
- **Constantes de Rune** (overscan 2.0, suelo de 32 filas, 8 MiB de glifos de color, 48
  miniaturas): son valores de esa app/entorno; cada valor debe remedirse en Capturador.
- **Retener cachés sin tope** por el ejemplo de `parked_virtuals`: Capturador recorta a
  propósito al ocultar; cualquier retención nueva necesita tope y presupuesto en frío.
- **La verificación de regiones en debug** no cuesta en release, pero tampoco es una
  optimización: no venderla como tal.

## 5. Límites de este informe

- No se ejecutó `cargo`, tests ni builds en Capturador ni en Rune (regla del encargo).
- No hay medición de los candidatos: los impactos son cualitativos, basados en el código
  leído.
- No existe `REACT.md` en la revisión fijada; la reactividad se cubrió con
  `research/06-reactivity-animation.md` y `crates/rune/README.md`.
- La copia local es de Cargo; si se actualiza la revisión fijada, las líneas citadas pueden
  moverse.
