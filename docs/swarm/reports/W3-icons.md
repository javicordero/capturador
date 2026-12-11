# W3 — Catálogo de iconos SVG (`src/icons.rs`)

Estado: **completo y verificado** (`cargo check --locked` = 0; `cargo test --locked icons::` = 9/9;
rasterizado real medido a 16/20/22 px). Sin dependencias nuevas, sin red, sin GUI.

Archivo nuevo: `src/icons.rs` (28 iconos). No se editó `main.rs`, `Cargo.toml`, `ui.rs`, `view.rs`
ni ningún otro archivo del proyecto. (`main.rs` ya registraba `mod icons;` y `panel_view.rs` ya
consumía `icons::*` cuando terminé; eso lo hizo la integración del hub, no yo.)

---

## 1. Hechos investigados en el checkout de Rune (`a32440d`, `%USERPROFILE%\.cargo\git\checkouts\rune-*\a32440d`)

Comprobado en el código, no supuesto:

| Necesidad | Hecho | Ubicación |
|---|---|---|
| Tipo del catálogo | `pub struct Icon { pub name: &'static str, pub view: f32, pub body: &'static str }`; construible en `static` | `crates/rune-text/src/icon.rs:32`; reexport `rune::Icon` en `crates/rune/src/lib.rs:651` |
| `view` | ViewBox cuadrado implícito `0 0 view view`; si `body` trae `<svg viewBox>`, ese manda. `view: 0.0` solo para `Icon::svg` | `icon.rs:41-51`, `icon::view_box::resolve` |
| Atributos soportados | `path`, `rect`, `circle`, `ellipse`, `line`, `polyline`, `polygon`; `<g>` hereda `fill`, `stroke`, `stroke-width`, `stroke-linecap`, `stroke-linejoin`, `fill-rule`, opacidades y dash; `transform` y `opacity`/`clip-path` en grupos; `defs`/`clipPath`/`mask`/… no pintan; **no hay CSS ni `<style>`** | `icon.rs:143-207`, `253-255`, `410-519`, `528-531` |
| `currentColor` | **No se resuelve como CSS**: el rasterizador solo mira si `stroke`/`fill` es `none`. Cualquier otro valor cuenta como tinta y el color lo pone el elemento | `icon.rs:463-464` |
| Tinte | `rune::icon(i, size)` crea el `El` con `(i, Color::WHITE)` y el doc dice “tinted with `.color()`”; el color final es el del elemento | `crates/rune/src/el.rs:542-550` |
| Caché de máscara | Clave `IconKey { icon: dirección del `static`, size, stroke_scale }`; máscara grey en el atlas de glifos (`ATLAS_SIZE = 2048`, `put_bordered`) | `crates/rune-text/src/atlas.rs:17`, `56-62`, `698` |
| Límites de seguridad | cuerpo ≤ 256 KiB, 1024 elementos, 64 scopes, canvas ≤ 8192 px | `icon.rs:259`, `366`, `402` |
| Tamaño | El mask se rasteriza al tamaño de píxel pedido; un `static` sirve para todos los colores y DPIs | `icon.rs:222-240` |

Conclusión de diseño: cuerpos sin colores literales, `view: 24.0`, `currentColor` como marcador, y
trazo 1.75–2.0 (Lucide usa 2 en 24; 1.75 para el resto) con extremos y uniones redondeados.

## 2. API pública

```rust
use rune::Icon;

pub const COUNT: usize = 28;                       // nº de entradas de CATALOG
pub static CAMERA: Icon = Icon { name: "cap-camera", view: 24.0, body: r#"..."# };
// … 27 más …

pub static CATALOG: [&Icon; COUNT];                // orden del catálogo
pub fn all() -> &'static [&'static Icon];          // == &CATALOG
pub fn named(name: &str) -> Option<&'static Icon>; // búsqueda lineal, None si no existe
```

Uso en la UI (el color lo pone el elemento, no el SVG):

```rust
rune::icon(&icons::SAVE, 16.0).color(palette.text_secondary)
```

Los `static` son **valores** `Icon` (requisito de la tarea), así que los call sites pasan `&icons::X`.
`icons::X` sin `&` no compila en `icon(&'static Icon, f32)`. `panel_view.rs` ya lo hace así.

## 3. Tabla de iconos

`view = 24.0` en todos. “Tinta” = píxeles con cobertura ≥ 32/255 en el rasterizador real de
`rune-text`, a 16/20/22 px (una celda vacía habría sido un fallo del cuerpo).

| Constante | `name` | Uso previsto | Trazo | Tinta 16/20/22 px |
|---|---|---|---|---|
| `CAMERA` | `cap-camera` | capturar recuadro/región | 1.75 | 106 / 148 / 186 |
| `WINDOW` | `cap-window` | capturar una ventana | 1.75 | 110 / 160 / 171 |
| `MONITOR` | `cap-monitor` | capturar un monitor | 1.75 | 94 / 122 / 136 |
| `DISPLAY` | `cap-display` | pantalla principal (monitor + check) | 1.75 | 103 / 141 / 158 |
| `DESKTOP` | `cap-desktop` | escritorio completo (monitor sobre línea de mesa) | 1.75 | 112 / 172 / 158 |
| `GRID` | `cap-grid` | cuadrícula 2x2 | 1.75 | 136 / 200 / 192 |
| `COPY` | `cap-copy` | copiar | 1.75 | 101 / 166 / 147 |
| `SAVE` | `cap-save` | guardar (disquete) | 1.75 | 131 / 208 / 211 |
| `HISTORY` | `cap-history` | historial (reloj con flecha) | 1.75 | 94 / 136 / 154 |
| `EDIT` | `cap-edit` | editar (lápiz) | 1.75 | 69 / 100 / 124 |
| `PIN` | `cap-pin` | fijar (chincheta) | 1.75 | 84 / 118 / 138 |
| `COMBINE` | `cap-combine` | combinar (capas) | 1.75 | 116 / 160 / 196 |
| `TRASH` | `cap-trash` | descartar | 1.75 | 116 / 148 / 208 |
| `STOP` | `cap-stop` | detener (cuadrado lleno) | fill | 64 / 100 / 140 |
| `SETTINGS` | `cap-settings` | ajustes (engranaje + eje) | 1.75 | 117 / 160 / 202 |
| `CLOSE` | `cap-close` | cerrar (X) | 2.0 | 52 / 64 / 72 |
| `HIDE` | `cap-hide` | ocultar (ojo tachado) | 1.75 | 101 / 140 / 168 |
| `CHEVRON_DOWN` | `cap-chevron-down` | desplegar | 2.0 | 28 / 46 / 49 |
| `CHEVRON_RIGHT` | `cap-chevron-right` | abrir submenú/sección | 2.0 | 28 / 40 / 50 |
| `FOLDER` | `cap-folder` | elegir carpeta | 1.75 | 86 / 122 / 153 |
| `CHECK` | `cap-check` | confirmar/éxito | 2.0 | 34 / 49 / 58 |
| `PLUS` | `cap-plus` | añadir | 2.0 | 42 / 52 / 58 |
| `SEARCH` | `cap-search` | buscar | 1.75 | 67 / 93 / 109 |
| `SPINNER` | `cap-spinner` | arco de progreso (girar desde la UI) | 2.0 | 64 / 93 / 108 |
| `WARNING` | `cap-warning` | aviso (triángulo + !) | 1.75 | 92 / 136 / 144 |
| `INFO` | `cap-info` | información (círculo + i) | 1.75 | 80 / 124 / 138 |
| `DRAG` | `cap-drag` | asa de arrastre (6 puntos) | fill | 24 / 48 / 60 |
| `SESSION` | `cap-session` | sesión activa (punto + ondas) | 1.75 + punto | 71 / 110 / 129 |

Rellenos puntuales, siempre `fill="currentColor"`: `STOP` (cuadrado), `DRAG` (seis puntos r=1.5),
`SESSION` (punto central r=2.5). Ningún otro usa `fill`.

## 4. Convenciones que fijan los tests

1. `names_are_unique_and_non_empty` — no vacíos, kebab-case `[a-z0-9-]`, sin duplicados.
2. `view_is_positive` — `view` finito y > 0.
3. `body_is_an_svg_fragment_in_current_color` — contiene `<` y `>`, contiene `currentColor`, es
   ASCII (sin Unicode raro/emoji) y no usa `url(` (sin `defs`, clips ni paint servers).
4. `bodies_name_no_fixed_color` — sin `#`, `rgb(`, `rgba(`, `hsl(`, `hsla(`.
5. `strokes_are_balanced_and_capped` — todo `stroke-width` parsea y cae en `1.75..=2.0`; si hay
   `stroke=` exige `stroke-width` y `stroke-linecap`.
6. `named_finds_every_icon` — `named` devuelve exactamente el mismo `&Icon` (identidad, no solo nombre).
7. `named_is_none_for_unknown` — `""`, sin prefijo, inexistente y otra caja devuelven `None`.
8. `all_lists_each_static_once` — `all().len() == CATALOG.len() == COUNT`, y ninguna dirección de
   `static` repetida.
9. `icons_draw_ink_at_ui_sizes` — llama al rasterizador real (`rune::text::icon_coverage`) a 16, 20 y
   22 px: exige > 6 px de tinta y una caja de al menos 4x4 px. Un SVG no soportado, una comilla
   suelta o un path vacío fallan aquí.

## 5. Verificación ejecutada

```
$env:PATH="$env:USERPROFILE\.cargo\bin;$env:PATH"

cargo check --locked
  -> Finished dev profile; EXIT=0; 0 avisos que mencionen src/icons.rs
     (avisos restantes del árbol son de otros módulos, en su mayoría dead_code ya existente)

cargo test --locked icons::
  -> running 9 tests … test result: ok. 9 passed; 0 failed; 0 ignored
     (388 tests filtrados; el resto de la suite no se toca)
```

Aislamiento y rasterizado real (crates temporales en `%TEMP%\opencode`, ninguno en el repo):

- `icons-stub`: `rustc` + un `rune` mínimo (`Icon` + `text::icon_coverage` falso) sobre el
  **archivo exacto** `src/icons.rs` → compila sin avisos y 9/9 tests. Sirvió como chequeo de
  sintaxis/tipos antes de que el árbol tuviera artefactos.
- `icons-raster`: crate con `rune-text` real (`git`, mismo rev, `default-features = false`, patch de
  `parley_engine`) y una copia de `icons.rs` cambiando solo `use rune::Icon;` →
  `use rune_text::Icon;`. `cargo test`: 9/9; el binario imprime la tabla de tinta de la sección 3 y
  confirma “all icons draw ink at 16/20/22 px”. Ningún icono toca el borde del canvas por recorte:
  la tinta en el píxel 0 de algunos es antialias de un trazo cuyo centro cae dentro del viewBox.

Incidencia de concurrencia (no de este módulo): dos ejecuciones de `cargo check` fallaron de forma
transitoria con `E0308` (`icons::STOP` sin `&`) y `E0433` (`panel_view`/`panel_frame` sin `mod`) en
`panel_view.rs`/`ui.rs`, mientras otro worker editaba la integración. La siguiente ejecución, con el
árbol estabilizado, volvió a `EXIT=0` y los tests pasaron. No toqué esos archivos.

## 6. Integración, decisiones y pendientes

- **Contrato de llamada**: `icon(&icons::X, px)` (referencia). No se puede pasar el `static` por valor;
  el compilador lo señala. Es el único punto que la integración debe respetar.
- **`COUNT`/`CATALOG`**: al añadir un icono hay que declararlo, añadirlo a `CATALOG` y subir `COUNT`;
  el test 8 y el 6 lo detectan.
- **`SPINNER` estático**: el cuerpo no trae `<animate>`; Rune soporta iconos animados, pero eso cambia
  la ruta de rasterizado (coverage del frame de reposo) y complica la caché. Decisión: arco fijo y
  que la UI lo gire con `El::icon_rotation`/su propio ciclo. Pendiente si el hub quiere animación
  nativa.
- **`HIDE` = ojo tachado** (más claro que un chevron para “ocultar panel”); `CHEVRON_DOWN` existe
  aparte para disclosures.
- **`DISPLAY` vs `MONITOR` vs `DESKTOP`**: mismo cuerpo de monitor; `DISPLAY` añade un check
  (principal), `DESKTOP` una línea de mesa y patas más cortas (escritorio completo).
- **Color semántico** (aviso ámbar, destructivo rojo) es responsabilidad del call site vía
  `.color(...)`; los SVG son monocromos a propósito.
- **No verificado visualmente**: no lancé GUI ni capturas. La evidencia es cobertura de píxeles a
  16/20/22 px; la legibilidad fina (p. ej. el engranaje a 16 px) queda para revisión visual humana.
- Observación de integración: `panel_view.rs` dibuja `CHECK` a 10 px y `CAMERA` a 11 px, por debajo
  del rango 16–22 para el que se diseñaron; la máscara existe, pero el detalle puede quedar suave.
  No es un cambio de este módulo.

## 7. Cuota

Sin coste de red (git y registro ya estaban en caché; todo `--offline`). Los builds fueron locales y
acotados (`cargo check`/`test` incrementales). No hizo falta detenerse por cuota.
