# ED-01-analysis · Restos de editor y OCR, y viabilidad de `combine` sin `edit_engine`

**Fecha:** 2026-12-10 · **Árbol:** `C:\Users\Usuario\Desktop\capturador`
**Tipo:** análisis estático, sin editar código de producción y sin ejecutar Cargo.
**Decisión vigente del usuario:** retirar por completo el editor y el OCR «de todos lados».
Este informe sustituye, para esa decisión, el criterio anterior de «mantenerlos retirados con pruebas que impiden su reaparición».

## Resumen ejecutivo

- `src/edit_engine.rs` (3.384 líneas) es el **único resto grande** del editor. De todo el archivo solo lo usa `combine`: `MemoryLimits`, `CombineDirection`, `EditError`, `EditResult`, `combine_images` y, en pruebas, `combine_images_png`. El resto del motor (documento, anotaciones, texto, rotación, redacción, fuente bitmap) no tiene ningún consumidor fuera de sus propias pruebas.
- **No quedan** ventanas, acciones, ajustes, claves i18n, campos de preferencias ni dependencias de Cargo propias del editor. La UI del editor y su hook `CAPTURADOR_SHOT=editor` ya no existen.
- **El OCR no existe en el árbol actual.** No hay `ocr.rs`, `ocr_worker.rs`, `mod ocr`, feature `ocr`, crate `windows` en `Cargo.lock`, claves i18n ni filas de Ajustes. Quedan restos textuales, un helper de portapapeles para texto (`publish_text`/`text_bytes`, hoy sin llamadores), pruebas de reaparición y avisos de licencias/documentación obsoletos.
- **`combine` sí puede reimplementarse de forma sencilla sin el motor del editor.** `src/combine.rs` ya tiene casi todas las piezas equivalentes (`output_shape`, `check_raster`, `allocate_rgba`, `ensure_input_count` y el blit de la cuadrícula con `imageops::replace`). Falta mover `MemoryLimits`/errores y añadir un blit lineal de ~30 líneas. No se perdería ninguna función visible.
- **Riesgo principal:** `edit_engine.rs` no está versionado en git (`git status` lo muestra como `??`). Hay que mover/adaptar las 4 pruebas de `combine` antes de borrarlo, porque no hay historial del que recuperarlas.
- **Riesgo secundario:** las cifras de la suite y los estados de `docs/plan.md`, `docs/fase-1.md`, `docs/ajustes.md`, `docs/capturas/README.md`, `packaging/` y `docs/instalador.md` quedarán desfasadas si solo se borra código. La suite cambia en unas **−34 pruebas** estimadas por conteo estático (24 del motor + 7 guardas de reaparición + 3 de texto del portapapeles), sin contar las 4 de `combine` que se recolocan. No se afirma un total final hasta ejecutar `cargo test`.

---

## 1. Inventario completo de restos del editor

### 1.1 Motor y registro de módulo

| # | Elemento | Evidencia | Estado |
|---|---|---|---|
| E-01 | `src/edit_engine.rs` (3.384 líneas) | archivo completo; `rg -c '#\[test\]'` = 28 | **Resto principal.** Borrar tras recolocar `combine`. |
| E-02 | Registro del módulo | `src/main.rs:14-15` (`#[cfg(windows)]` + `mod edit_engine;`) | Borrar la línea 15 (y el `cfg` de la 14 si queda huérfano). |
| E-03 | Alias «Rune-friendly» | `src/edit_engine.rs:436` `pub type EditEngine = EditDocument;` | Se va con el archivo. Sin usos fuera. |
| E-04 | Documento del motor | `src/edit_engine.rs:428-684` (`EditDocument`, `from_*`, `apply`, `crop`, `rotate`, `annotate`, `redact`, `undo`/`redo`, `render_*`, `export_*`) | Sin consumidores fuera de sus pruebas. |
| E-05 | Anotaciones, dibujo y fuente bitmap | `src/edit_engine.rs:48-296` (valores), `685-1290` (render/dibujo), `1479-2168` (glifos) | Sin consumidores fuera de sus pruebas. |

### 1.2 Usos vivos (todos son `combine`)

| Elemento | Evidencia | Qué usaría `combine` |
|---|---|---|
| Importación | `src/combine.rs:36` | `CombineDirection, EditError, EditResult, MemoryLimits, combine_images` |
| Delegación de layouts lineales | `src/combine.rs:86-87` | `combine_images(...)` |
| Documentación interna | `src/combine.rs:76`, `src/combine.rs:240` | Enlaces a `crate::edit_engine::combine_images` |
| Prueba de envoltorio PNG | `src/combine.rs:414`, `src/combine.rs:721` | `combine_images_png(...)` solo en `#[cfg(test)]` |
| Límites por defecto en UI | `src/ui.rs:2538` | `crate::edit_engine::MemoryLimits::default()` dentro de `State::combine_batch` |

**No hay ningún otro uso de `edit_engine` en `src/`.** En particular, `EditDocument`, `EditOperation`, `Annotation`, `EditEngine` y las funciones de render no se construyen ni se llaman fuera de `edit_engine.rs` y de su propio módulo de pruebas.

### 1.3 Comentarios, artefactos e índices

| Elemento | Evidencia | Acción |
|---|---|---|
| Comentario del motor que menciona el editor | `src/edit_engine.rs:80` («the editor's highlighter tool») | Desaparece con el archivo. |
| `UsageKind::Editor` (API pública sin llamadores) | `src/history_runtime.rs:718-719`, etiqueta en `:736`, comentario en `:20` | Retirar la variante, el brazo de `as_str` y el comentario si se elimina el editor por completo. No hay pruebas que la usen. |
| Comentario de bandeja sobre «Abrir última captura» | `src/tray_runtime.rs:590` | La entrada ya no existe en `menu_for` (`tray_runtime.rs:260-271`): actualizar el comentario. |
| Captura headless del editor | `docs/capturas/headless/editor-documento.png` | Artefacto binario del editor retirado; borrar y actualizar su referencia en `docs/capturas/README.md:303`. |
| Índice de pruebas obsoleto | `tests_index.txt:86-96` (`editor.rs`), `:97-120` (`edit_engine.rs` con líneas viejas) | Regenerar o borrar; hoy lista archivos que ya no existen y pruebas en líneas incorrectas (las actuales empiezan en 2369). |
| Alias de demo `--scene` en la raíz | archivo `--scene` | No es del editor: es un volcado de accesibilidad del aviso; no se toca.

### 1.4 Pruebas que referencian el editor

| Grupo | Ubicación | Detalle |
|---|---|---|
| Motor | `src/edit_engine.rs:2368-3384` | 28 pruebas: **4** de `combine` (2793, 2837, 2857, 2896) y **24** de documento/anotaciones/límites del editor (2417-2762, 2951-3345). |
| Guardas de reaparición | ver §4.1 | 7 pruebas en `view.rs`, `ui.rs`, `settings_texts.rs`, `settings.rs`, `panel_view.rs`, `gallery.rs`, `i18n.rs`. |
| `combine` | `src/combine.rs` (16), `src/ui.rs:6301/6321/6336` (3), `src/panel_view.rs:2024` (1) | Cubren comportamiento de `combine`, no del editor; se conservan (§4.2). |
| Negativa OCR en el aviso | `src/toast.rs:2817` dentro de `one_three_and_many_cards_render_the_preview_without_controls` (`toast.rs:2766`) | Quitar la entrada `toast-ocr-{id}` del arreglo; el resto de la prueba sigue siendo válido. |

### 1.5 Textos, i18n, ajustes y preferencias

- **i18n:** no hay claves de editor. `src/i18n.rs` solo lo menciona en la guarda `retired_editor_ocr_and_autosave_strings_do_not_come_back` (`:1491`). El catálogo vivo conserva las claves de `combine` (`action.combine_*` en `:99-109`, `message.combine_*` en `:464-471`, `panel.combine`/`panel.combine_help` en `:689-694`), que **no** son restos del editor.
- **Ajustes:** no hay filas de editor; `src/settings.rs:3774` solo lo comprueba como guarda.
- **Preferencias:** ninguna clave de editor en `src/preferences.rs`. Las claves retiradas que se toleran son de autosave/start_on_login (`preferences.rs:235-257`), no del editor.

### 1.6 Dependencias de Cargo

**Ninguna dependencia propia del editor.** `edit_engine.rs` solo usa `std` e `image` (`edit_engine.rs:36-40`); `image` es compartida por captura, lote, `combine`, pin y aviso, así que **no se retira**. No hay crate de fuente, anotación ni editor en `Cargo.toml` ni en `Cargo.lock`.

### 1.7 Documentación que menciona el editor

| Archivo:línea | Qué dice | Acción |
|---|---|---|
| `docs/fase-1.md:31` | Fase 3 «No iniciada: editor, OCR local ES/EN, fijar y combinar» | Reescribir: editor y OCR retirados; fijar/combinar ya existen (`docs/plan.md:173`). |
| `docs/ajustes.md:119-120` | «Editar, fijar o combinar… el editor trabaja sobre un documento temporal» | Eliminar la frase del editor; conservar fijar/combinar. |
| `docs/capturas/README.md:27`, `:286`, `:303`, `:327`, `:342`, `:357`, `:376` | Capturas, escenas y límites del editor | Eliminar editor de las listas; borrar la fila de `editor-documento.png` y el PNG. |
| `docs/swarm-status.md:87` | «`combine_batch` sigue sin editor» | Reformular como «`combine_batch` sin dependencias del editor». |
| `docs/swarm-status.md:155-156` | Entradas históricas COMBINE-UI-01 / TRAY-CLEAN-01 | Son registro histórico; dejar o anotar, no reescribir cifras. |
| `docs/plan.md:175` | La bandeja incluiría «última captura» | Ya se retiró (`docs/swarm-status.md:98`): corregir de paso. |
| `docs/swarm/reports/**` | Informes históricos (ED-REMOVE-01, FULL-29, FULL-30, T-12, T-16, W2-editor, REV-06…) | **No** reescribir: son archivo.

---

## 2. Inventario completo de restos de OCR

### 2.1 Conclusión

**No hay OCR en el árbol actual.** Evidencia de la búsqueda (`rg -i --hidden -g '!target/**' -g '!.git/**' -g '!docs/swarm/reports/**' 'ocr' .`):

- No existen `src/ocr.rs` ni `src/ocr_worker.rs` (confirmado con el listado de `src/`).
- `src/main.rs` no registra ningún módulo OCR.
- `Cargo.toml` no tiene feature `ocr` (solo `hot`); `Cargo.lock` no contiene ningún paquete OCR ni el crate `windows` 0.62.2.
- No hay claves i18n vivas de OCR, ni filas de Ajustes, ni campos de preferencias, ni acciones en panel/galería/aviso (las guardas lo comprueban).

Los restos son textuales, de licencias/documentación, de índice o de código auxiliar de texto:

| Elemento | Evidencia | Clasificación / acción |
|---|---|---|
| Helper de portapapeles para texto reconocido | `src/clipboard.rs:373-392` (`text_bytes`) y `:394-407` (`publish_text`) | Código OCR-only **sin llamadores**. Recomendado borrar ambos y sus pruebas si no se quiere conservar una función genérica de copiar texto (hoy no existe). |
| Comentario del mismo helper | `src/clipboard.rs:395` | Desaparece con `publish_text`. |
| Pruebas del helper de texto | `src/clipboard.rs:575`, `:596`, `:612` (`text_bytes_*`) | Se eliminan con el helper; no cubren captura ni `combine`. |
| Comentario de helpers compartidos | `src/ui.rs:5259` («copiar/guardar/OCR») | Cambiar por «copiar/guardar/fijar» o similar. |
| Identificador OCR en una prueba negativa | `src/toast.rs:2817` (`toast-ocr-{id}`) | Quitar esa entrada del arreglo. |
| Guardas de reaparición | `view.rs:601`, `ui.rs:4717`, `settings_texts.rs:962`, `settings.rs:3774`, `panel_view.rs:1923`, `gallery.rs:1911`, `i18n.rs:1491` | Retirar las aserciones de OCR (§4.1). |
| Índice obsoleto | `tests_index.txt:167-186` (`ocr.rs`) | Regenerar o borrar. |
| Aviso de terceros | `packaging/TERCEROS.txt:34-37`, `packaging/README.md:276-277` | Quitar `windows 0.62.2 (feature ocr)`; ya no está en `Cargo.lock`. |
| Textos de licencia | `packaging/licenses/windows-license-mit.txt`, `windows-license-apache-2.0.txt` | Huérfanos al quitar la entrada anterior; borrar solo tras confirmar que no se empaqueta el crate `windows`. |
| Guía de Ajustes | `docs/ajustes.md:225-233` (sección OCR) y `:245` (fila de aviso) | Eliminar: describen una función que ya no existe. |
| Documentación del instalador | `docs/instalador.md:110` (menciona `ocr.rs`), `:372` (tabla `windows` feature `ocr`) | Actualizar a la realidad actual. |
| Fase 1 | `docs/fase-1.md:31` | Quitar OCR de la lista de fases. |
| Capturas | `docs/capturas/README.md:340` (acción OCR del panel) | Actualizar la descripción; el panel actual ya no la tiene. |
| Informes históricos | `docs/swarm/reports/OCR-*.md`, `REV-07-ocr.md`, etc. | Dejar como archivo histórico.

---

## 3. Análisis exacto de `combine`

### 3.1 Función visible para el usuario

Hoy existe una sola función visible relacionada: **combinar capturas**, en tres variantes (vertical, horizontal y cuadrícula de 2 columnas), ofrecidas por los chips del panel y por la vista legacy:

- Panel actual: `src/panel_view.rs:820-853` (`action.combine_vertical`, `action.combine_horizontal`, `action.combine_grid` → `State::combine_batch`).
- Vista legacy: `src/view.rs:178-205`.
- Escena de demo: `src/ui.rs:3494-3507` (`combinar`).
- Mensajes: `message.combined` / `message.combine_failed` (`src/i18n.rs:464-471`).
- La salida se adopta en el lote (`combine_batch`, `src/ui.rs:2517-2598`), no se escribe a disco por sí sola.

**No existe ninguna función visible del editor** (ni ventana, ni acción de menú, ni hook de captura) y **ninguna del OCR**. Por tanto, retirar el motor del editor no pierde funcionalidad visible salvo que se elimine también `combine`.

### 3.2 Qué hace hoy `combine`

1. `State::combine_batch(layout)` (`src/ui.rs:2517`):
   - respeta `busy`;
   - elige rutas: selección del panel (`panel_selected_ids` → `batch.selected_paths`) o lote entero (`batch.paths`);
   - exige al menos 2 rutas;
   - llama a `combine::combine_from_paths(&paths, layout, &MemoryLimits::default())`;
   - codifica el RGBA con `capture::encode_capture_png`, lo importa en el `Store` del lote, lo adopta con `batch.adopt(capture, true)`, sincroniza HUD/galería y deja un mensaje.
2. `combine::combine_from_paths` (`src/combine.rs:98-165`):
   - rechaza cuadrícula sin columnas y lista vacía;
   - valida `max_inputs`;
   - lee solo las **cabeceras PNG** y valida cada imagen contra los límites;
   - valida la forma agregada **antes** de decodificar;
   - decodifica en orden con `image::Limits` derivados del presupuesto;
   - detecta si un archivo cambió de tamaño entre pasadas;
   - llama a `combine` y traduce errores a mensajes en español con la ruta.
3. `combine::combine` (`src/combine.rs:79-90`):
   - `Vertical`/`Horizontal` delegan en `edit_engine::combine_images`;
   - `Grid { columns }` se construye en `combine_grid` (`src/combine.rs:171-221`) con `imageops::replace`.
4. `edit_engine::combine_images` (`src/edit_engine.rs:2170-2251`):
   - rechaza vacío, exceso de entradas y dimensiones cero;
   - calcula ancho/alto con suma o máximo y aritmética comprobada;
   - valida ancho, alto, píxeles y bytes antes de reservar;
   - reserva con `try_reserve_exact`;
   - copia píxel a píxel con `get_pixel`/`put_pixel` y offsets comprobados; el relleno queda transparente.

Semántica que debe conservarse: el orden de entrada es el orden de salida; vertical apila de arriba abajo y horizontal de izquierda a derecha; las imágenes más cortas se rellenan con transparencia; las entradas nunca se modifican; los límites se comprueban antes de reservar.

### 3.3 API exacta de `edit_engine` usada

| Símbolo | Definición | Usado por |
|---|---|---|
| `CombineDirection::{Vertical, Horizontal}` | `edit_engine.rs:300-312` | `combine.rs:86-87`, pruebas |
| `MemoryLimits` + `Default` | `edit_engine.rs:314-339` (16 384 × 16 384, 64 Mpx, 256 MB, 32 entradas) | `combine.rs` (todo el módulo), `ui.rs:2538` |
| `MemoryLimits::for_max_rgba_bytes` | `edit_engine.rs:341-346` | **Sin usos**; se puede descartar |
| `EditError` | `edit_engine.rs:355-380` | `combine.rs` (validación y `describe`) |
| `EditResult<T>` | `edit_engine.rs:410` | `combine.rs` |
| `combine_images` | `edit_engine.rs:2170-2251` | `combine.rs:86-87` (producción) |
| `combine_images_png` | `edit_engine.rs:2253-2264` | `combine.rs:414/721` (solo prueba) |
| `check_raster_limits_u64` (privada) | `edit_engine.rs:2275-2324` | `combine_images`; prueba directa en `edit_engine.rs:2880-2892` |
| `checked_raster_dimensions` (privada) | `edit_engine.rs:2325-2331` | `combine_images` y prueba |
| `try_allocate_rgba` (privada) | `edit_engine.rs:2332-2340` | `combine_images` |
| `encode_png` (privada) | `edit_engine.rs:2351-2368` | `combine_images_png` |

Todo lo demás del archivo (documento, anotaciones, fuente, redacción, rotación, render, exportación) queda fuera de este conjunto.

### 3.4 Veredicto

**Sí, `combine` se reimplementa sin el motor del editor, y de forma sencilla.** Razones verificables:

- `src/combine.rs` ya duplica las comprobaciones del motor para la cuadrícula: `output_shape` (`:240-297`), `check_raster` (`:300-337`), `allocate_rgba` (`:343-354`), `ensure_input_count` (`:225-238`) y el blit con `imageops::replace` (`:209-214`).
- La geometría lineal de `output_shape` está documentada como espejo exacto de `combine_images` (`combine.rs:239-240`).
- La única pieza que falta es un blit lineal; puede usar el mismo patrón que la cuadrícula.
- No hay dependencias del documento, anotaciones, fuente ni render.

### 3.5 Plan concreto de reimplementación

**Paso 1 · Mover los tipos compartidos a `src/combine.rs`** (o a un módulo nuevo `src/raster_limits.rs` si se prefiere separar; recomiendo `combine.rs` porque ya no hay otro consumidor):

```rust
// src/combine.rs
pub struct MemoryLimits {          // mismos campos y Default que hoy
    pub max_width: u32, pub max_height: u32,
    pub max_pixels: u64, pub max_rgba_bytes: u64, pub max_inputs: usize,
}
pub enum CombineError {            // subconjunto real de EditError
    InvalidDimensions, InvalidOperation(String),
    LimitExceeded { resource: &'static str, requested: u64, limit: u64 },
    Overflow, AllocationFailed,
}
pub type CombineResult<T> = Result<T, CombineError>;
```

Descartar las variantes del editor que no se usan (`DecodePng`, `EncodePng`, `InvalidRegion`, `InvalidPixelBuffer`) y `for_max_rgba_bytes` (sin usos). Mantener `Default` idéntico para no cambiar el comportamiento de `combine_batch`.

**Paso 2 · Añadir el blit lineal en `combine.rs`** (~30 líneas, reutilizando lo existente):

```rust
fn combine_linear(images: &[RgbaImage], layout: CombineLayout, limits: &MemoryLimits)
    -> CombineResult<RgbaImage>
{
    ensure_input_count(images.len(), limits)?;
    for image in images { if image.width() == 0 || image.height() == 0 {
        return Err(CombineError::InvalidDimensions);
    } }
    let dims: Vec<_> = images.iter().map(|i| i.dimensions()).collect();
    let (width, height) = output_shape(&dims, layout)
        .and_then(|(w, h)| check_raster(w, h, limits))?;
    let mut output = allocate_rgba(width, height)?;
    let (mut x, mut y) = (0u32, 0u32);
    for source in images {
        image::imageops::replace(&mut output, source, i64::from(x), i64::from(y));
        match layout {
            CombineLayout::Vertical => y = y.checked_add(source.height()).ok_or(CombineError::Overflow)?,
            CombineLayout::Horizontal => x = x.checked_add(source.width()).ok_or(CombineError::Overflow)?,
            CombineLayout::Grid { .. } => unreachable!(),
        }
    }
    Ok(output)
}
```

`combine()` queda: `Grid` → `combine_grid`; `Vertical | Horizontal` → `combine_linear`. `combine_from_paths` no cambia de flujo, solo de tipo de error. `describe()` se recorta a las variantes reales (se puede quitar `#[allow(unreachable_patterns)]`).

**Paso 3 · Actualizar consumidores:**
- `src/ui.rs:2538`: `crate::combine::MemoryLimits::default()`.
- `src/main.rs:14-15`: borrar el registro de `edit_engine`.
- Borrar `src/edit_engine.rs` **después** de mover las pruebas.
- `src/history_runtime.rs`: retirar `UsageKind::Editor` (sin llamadores).
- `src/tray_runtime.rs:590`: actualizar el comentario.

**Paso 4 · Código existente reutilizable:** `output_shape`, `check_raster`, `allocate_rgba`, `ensure_input_count`, `png_limits`, `read_png_dimensions`, `decode_png`, `describe` y el patrón de `combine_grid`.

### 3.6 Pruebas necesarias tras la reimplementación

Se conservan las 16 de `combine.rs` y las 3 de `ui::tests` sobre `combine_batch`; además:

- **Adaptar** `edit_engine.rs:2896 combine_enforces_width_height_pixels_bytes_and_input_budgets`: es la única que cubre `max_width`, `max_pixels`, `max_rgba_bytes` y `max_inputs` en layouts lineales. Pasarla a `combine.rs` sin cambios salvo el tipo de error.
- **Adaptar** `edit_engine.rs:2857 combine_rejects_empty_too_many_and_overflow_without_allocating`: sustituir las llamadas privadas `check_raster_limits_u64`/`checked_raster_dimensions` por `check_raster(u64::MAX, u64::MAX, ...)` y una comprobación de overflow de `allocate_rgba`; conservar vacío, dimensión cero y `max_inputs`.
- **Conservar o fusionar** `edit_engine.rs:2793 combine_vertical_and_horizontal_preserves_order_and_pads_transparently`: ya está cubierta por `combine.rs:494 vertical_stacks_top_to_bottom_and_pads_with_transparency` y `:518 horizontal_places_left_to_right_and_pads_with_transparency`; si se mueve, que sea como prueba de no regresión del blit lineal.
- **Conservar o fusionar** `edit_engine.rs:2837 combine_does_not_mutate_inputs_and_can_emit_png`: la no mutación ya la comprueba `combine.rs:494`; la parte PNG ya la cubre `combine.rs:717 vertical_png_wrapper_matches_rgba_result`. Si se quiere mantener el envoltorio PNG, hacerlo helper local de pruebas (no API de producción).
- **Añadir** una prueba de equivalencia píxel a píxel entre el nuevo `combine_linear` y una copia de referencia ingenua (doble bucle con `put_pixel`), con imágenes de tamaños distintos y ambos sentidos, para demostrar que `imageops::replace` conserva la semántica.
- **Mantener** `panel_view.rs:2024 combine_layout_chips_explain_the_layout_in_both_languages` y la lista de claves `combine` de `i18n.rs:1308-1354`.

### 3.7 Si se decidiera no reimplementar

No es necesario consultar al usuario porque sí es viable, pero para el registro: lo único visible que se perdería es **combinar capturas** (vertical, horizontal y cuadrícula de 2 columnas), sus mensajes de éxito/error y su adopción en el lote. El motor del editor en sí no aporta ninguna función visible que perder.

---

## 4. Clasificación de las pruebas afectadas

### 4.1 Pruebas que existen solo para impedir la reaparición (retirar para editor/OCR)

| Prueba | Archivo:línea | Qué impide | Decisión |
|---|---|---|---|
| `retired_editor_ocr_and_autosave_actions_do_not_reappear` | `src/view.rs:601` | Acciones `edit-last`, `ocr-text`, autosave y textos ocr/autoguardado/editor | Quitar aserciones de editor/OCR; conservar las de autosave (fuera de esta decisión). |
| `ocr_does_not_reappear_in_ui` | `src/ui.rs:4717` | Escaneo del código de `ui.rs` buscando `ocr`/«reconocer texto» | Eliminar entera. |
| `retired_editor_ocr_and_autosave_texts_do_not_come_back` | `src/settings_texts.rs:962` | Tokens ocr/autosave/autoguardado/editor/«editar última» en `TEXTS` | Quitar editor/OCR; conservar autosave. |
| `retired_editor_ocr_and_autosave_rows_do_not_come_back` | `src/settings.rs:3774` | Tokens ocr/autosave/autoguardado/editor en filas de Ajustes | Quitar editor/OCR; conservar autosave. |
| `editor_and_ocr_do_not_reappear_as_panel_actions` | `src/panel_view.rs:1923` | Claves `panel-ocr`, `panel-copy-ocr`, `panel-ocr-text` y textos ocr/editor | Eliminar entera. |
| `editor_and_ocr_do_not_reappear_as_gallery_actions` | `src/gallery.rs:1911` | Claves `gallery-open`, `gallery-ocr` y textos editor/ocr | Eliminar entera. |
| `retired_editor_ocr_and_autosave_strings_do_not_come_back` | `src/i18n.rs:1491` | Tokens ocr/autosave/autoguardado/editor/edit_last/append/añade en `LABELS` | Quitar editor/OCR; conservar autosave/append si siguen retirados. |
| `autosave_does_not_reappear_in_ui` | `src/ui.rs:4730` | Solo autosave | **No** es de editor/OCR: conservar mientras autosave siga retirado. |
| Aserción `toast-ocr-{id}` | `src/toast.rs:2817` | Control OCR en el aviso | Quitar solo esa entrada del arreglo. |

### 4.2 Pruebas de comportamiento de `combine` (conservar)

| Prueba | Archivo:línea | Cobertura |
|---|---|---|
| `vertical_stacks...`, `horizontal_places...` | `combine.rs:494`, `:518` | Orden, relleno transparente, no mutación |
| `grid_fills...`, `grid_with_more_columns...`, `single_image...` | `combine.rs:535`, `:561`, `:576` | Cuadrícula y caso de 1 imagen |
| `empty_input...`, `zero_sized...` | `combine.rs:603`, `:621` | Errores de entrada |
| `grid_reports...`, `linear_layouts_report...` | `combine.rs:631`, `:701` | Límites por recurso |
| `vertical_png_wrapper...` | `combine.rs:717` | Envoltorio PNG |
| `combine_from_paths_*` (6) | `combine.rs:731-870` | Lectura en orden, fuentes intactas, validación previa, límites y errores |
| `combine_batch_*` (3) | `ui.rs:6301`, `:6321`, `:6336` | Integración en el lote: vertical, horizontal y una sola captura |
| `combine_layout_chips...` | `panel_view.rs:2024` | Etiquetas/ayudas ES/EN de los chips |
| Claves `combine` de `panel_and_gallery_tooltips_are_translated` | `i18n.rs:1308-1354` | Traducción de `panel.combine_help` y variantes |

### 4.3 Pruebas del motor del editor (se eliminan con `edit_engine.rs`)

Las 24 restantes del módulo de pruebas del motor cubren solo `EditDocument`/anotaciones/límites del documento: `2417`, `2448`, `2467`, `2506`, `2518`, `2529`, `2556`, `2584`, `2614`, `2627`, `2651`, `2686`, `2737`, `2750`, `2762`, `2951`, `2983`, `3004`, `3027`, `3100`, `3145`, `3195`, `3236`, `3316`. Ninguna usa `combine` ni código vivo fuera del motor. `2951 render_and_construction_enforce_memory_limits` podría adaptarse si se quiere conservar cobertura de `MemoryLimits`, pero los límites ya quedan cubiertos en `combine.rs`.

### 4.4 Pruebas del helper de texto del portapapeles (decidir)

`clipboard.rs:575`, `:596`, `:612` prueban `text_bytes`, que solo usa `publish_text` (OCR). Si se retira el helper, se retiran; si se conserva una función genérica de copiar texto, se conservan y se actualiza su comentario (hoy habla de OCR).

### 4.5 Efecto estático en la suite

- `edit_engine.rs`: 28 pruebas → se van 28 y se recolocan 4 en `combine.rs`: **−24**.
- Guardas de reaparición de editor/OCR: **−7** (las de editor/OCR; `ui.rs:4730` de autosave se queda).
- `clipboard`: **−3** si se borra `publish_text`.
- Total estimado: **−34 pruebas** (854 pasadas documentadas en `docs/plan.md:15` → ~820). **Cifra estimada por conteo estático**; debe regenerarse con `cargo test` cuando el hub ejecute la suite.

---

## 5. Documentación a actualizar

### 5.1 Documentación viva (en alcance)

| Archivo:línea | Contenido actual | Acción |
|---|---|---|
| `docs/fase-1.md:31` | «editor, OCR local ES/EN, fijar y combinar» como no iniciado | Retirar editor/OCR; reflejar que fijar/combinar están hechos |
| `docs/fase-1.md:32` | «autosave» no iniciado | Adjunto: autosave también retirado |
| `docs/ajustes.md:119-120` | Frase del editor sobre documento temporal | Quitar «Editar»/editor; dejar fijar/combinar |
| `docs/ajustes.md:22` | Fila «Capturas guardadas» del autoguardado | Adjunto: autosave retirado |
| `docs/ajustes.md:172-183` | Secciones Autoguardado y Carpeta de autoguardado | Adjunto: retirar si autosave ya no existe |
| `docs/ajustes.md:225-233` | Sección OCR | Eliminar |
| `docs/ajustes.md:245` | «Falta el idioma de OCR» | Eliminar la fila |
| `docs/instalador.md:110` | Lista de fuentes desfasadas, incluye `ocr.rs` | Quitar `ocr.rs` de la lista |
| `docs/instalador.md:372` | Tabla de licencias: `windows` 0.62.2 (feature `ocr`) | Eliminar la fila |
| `packaging/README.md:276-277` | `windows-sys` y `windows` 0.62.2 (ocr) | Dejar solo `windows-sys` |
| `packaging/TERCEROS.txt:34-37` | Bloque `windows` 0.62.2 (ocr) | Eliminar el bloque |
| `packaging/licenses/windows-license-*.txt` | Textos del crate `windows` | Borrar si se elimina el bloque anterior |
| `docs/capturas/README.md:27,286,327,342,357,376` | Prosa y escenas del editor | Quitar el editor |
| `docs/capturas/README.md:303` + `docs/capturas/headless/editor-documento.png` | Fila y PNG del editor | Borrar ambos |
| `docs/capturas/README.md:340` | Acción OCR del panel | Actualizar: ya no existe |
| `docs/swarm-status.md:87` | «`combine_batch` sigue sin editor» | Reformular sin depender del editor |
| `docs/swarm-status.md:98` | Entrada de bandeja «Abrir última captura» retirada | Correcto; usado por `tray_runtime.rs:590` |
| `docs/plan.md:15-16` | 854 pruebas / 38 avisos | Regenerar cifras tras la suite |
| `docs/plan.md:175` | Bandeja con «última captura» | Corregir: ya se retiró |
| `tests_index.txt` | Índice con editor/ocr/autosave y líneas viejas de `edit_engine` | Regenerar o borrar |

### 5.2 Documentación sin cambios necesarios

- `README.md`: no menciona editor ni OCR.
- `docs/investigacion.md`: las menciones de anotaciones son de herramientas de terceros (Flameshot/Ksnip), no del editor de Capturador.
- `docs/pruebas.md`: las 6 apariciones de «editor» se refieren a Paint/Discord/navegador/editor de imagen externo como destino de pegado, no al editor retirado.
- `docs/plan.md:173` y `:295-298`: describen fijar/combinar, que se conservan.
- `docs/swarm/reports/**`: archivo histórico; no se reescribe.

---

## 6. Riesgos, dependencias ocultas y referencias residuales

1. **`edit_engine.rs` no está versionado** (`git status`: `?? src/edit_engine.rs`). Si se borra antes de mover las pruebas de `combine`, se pierden sin historial. Orden obligatorio: adaptar/mover pruebas → compilar → borrar.
2. **`MemoryLimits` cambia de ruta** (`crate::edit_engine::MemoryLimits` → `crate::combine::MemoryLimits`). Solo hay un consumidor externo (`ui.rs:2538`), pero es un cambio de API que debe compilar en todo el árbol.
3. **`EditError` se recorta.** `combine.rs::describe` tiene brazos para variantes del editor (`DecodePng`, `EncodePng`, `InvalidRegion`, `InvalidPixelBuffer`) y un catch-all con `#[allow(unreachable_patterns)]`; hay que actualizarlos juntos.
4. **`combine_images_png` solo se usa en pruebas.** Si se elimina de producción, la prueba que lo usa necesita un helper local de codificación PNG.
5. **`MemoryLimits` por defecto no debe cambiar** (16 384 × 16 384, 64 Mpx, 256 MB, 32 entradas): `combine_batch` usa `default()` y un cambio alteraría qué capturas se pueden combinar.
6. **Equivalencia del blit.** `imageops::replace` debe producir exactamente los mismos píxeles que el doble bucle con `put_pixel`; añadir la prueba de equivalencia píxel a píxel propuesta en §3.6.
7. **Precedencia de errores.** Mantener el orden actual: vacío → `max_inputs` → dimensiones cero → overflow de geometría → límites de ancho/alto/píxeles/bytes → asignación. Las pruebas que comprueban variantes concretas dependen de ello.
8. **Guardas de reaparición.** Al borrar las guardas de editor/OCR se pierde la red que detectaría una reintroducción accidental desde ramas o parches viejos. Es la consecuencia deliberada de la nueva decisión; las guardas de autosave/append son independientes y conviene conservarlas como pruebas separadas.
9. **Referencias residuales esperadas:** `docs/swarm/reports/**` (cientos de menciones históricas), `target/**` (artefactos de compilación viejos), `tests_index.txt` si no se regenera y `docs/capturas/headless/editor-documento.png` si no se borra. Ninguna afecta al binario, pero contradicen «de todos lados».
10. **Licencias:** el crate `windows` ya no está en `Cargo.lock`; mantener sus textos de licencia sin la dependencia sería documentación falsa. Verificar antes de borrar que no se empaqueta por otra vía.
11. **`UsageKind::Editor` es API pública** de `history_runtime`: no tiene llamadores ni pruebas en el árbol, pero retirarla cambia la superficie pública del módulo. En este repositorio es un binario, así que no hay consumidores externos.
12. **`publish_text` es API pública sin llamadores.** Si se decide que copiar texto al portapapeles es una capacidad general futura, se conserva con un comentario genérico; si no, es resto OCR y se borra.

---

## 7. Evidencia de búsqueda

Comandos principales (ripgrep 16.0.0, PowerShell, sin tocar `target/` ni `.git/`):

```text
rg -n --hidden -g '!target/**' -g '!.git/**' -i 'edit_engine|edit engine|EditEngine' .
rg -n --hidden -g '!target/**' -g '!.git/**' -i '\bocr\b|ocr_|_ocr' src docs README.md Cargo.toml packaging rune.toml AGENTS.md
rg -n --hidden -g '!target/**' -g '!.git/**' -i '\beditor\b|editor_|_editor|Editor::' src docs README.md Cargo.toml packaging rune.toml
rg -n -i 'ocr' Cargo.lock Cargo.toml          # sin resultados
rg -n -A3 'name = "windows"' Cargo.lock       # sin resultados
rg -c '#\[test\]' src -g '*.rs'              # edit_engine.rs: 28; combine.rs: 16; ui.rs: 90
```

Comprobaciones concretas:

- `src/main.rs:14-15`: `#[cfg(windows)] mod edit_engine;`. No hay `mod ocr`, `mod ocr_worker`, `mod editor` ni `mod editor_runtime`.
- `src/` no contiene `ocr.rs`, `ocr_worker.rs`, `editor.rs` ni `editor_runtime.rs`.
- `Cargo.toml` solo declara la feature `hot`; no hay `ocr` ni dependencia `windows`.
- `Cargo.lock` no contiene ningún paquete con `ocr` en el nombre ni `windows` 0.62.2.
- `git status --short`: `src/edit_engine.rs` figura como no rastreado (`??`).

---

## Anexo A · Mapa de `src/edit_engine.rs` (3.384 líneas)

| Líneas | Contenido | ¿Lo usa `combine`? | Destino |
|---|---|---|---|
| 1-41 | Documentación de módulo e imports | Parcial (solo `image`) | Se va; el nuevo módulo importa `image` |
| 48-145 | `Color`, constantes, `Rect`, `Point`, `Rotation` | No | Borrar |
| 156-298 | `Annotation`, `EditOperation`, `Operation` | No | Borrar |
| 300-312 | `CombineDirection` | Sí | Mover a `combine.rs` (o hacerlo privado) |
| 314-346 | `MemoryLimits` (+ `Default`, `for_max_rgba_bytes`) | Sí (salvo `for_max_rgba_bytes`) | Mover; descartar `for_max_rgba_bytes` |
| 355-410 | `EditError`, `Display`, `EditResult` | Sí, subconjunto | Mover recortado como `CombineError`/`CombineResult` |
| 417-2168 | `EditDocument`, render, dibujo y fuente bitmap | No | Borrar |
| 2170-2264 | `combine_images` y `combine_images_png` | Sí | Mover/reescribir; PNG solo en pruebas |
| 2271-2340 | Comprobaciones y asignación de ráster | Sí | Mover a `combine.rs` |
| 2341-2350 | `try_clone_rgba` | No | Borrar |
| 2351-2368 | `encode_png` | Solo `combine_images_png` | Helper de pruebas |
| 2368-3384 | Módulo de pruebas (28) | 4 de `combine` | Mover 4; borrar 24 |

---

### Conclusión

No hace falta consultar al usuario: `combine` sobrevive sin el motor del editor con un cambio acotado en `combine.rs` y una línea en `ui.rs`. El resto del motor (≈1.900 líneas de producción y 24 pruebas) y los restos de OCR (helper de texto sin llamadores, guardas, textos de licencias/documentación) se pueden retirar de forma segura, siempre que se actualicen las cifras de la suite y la documentación viva.
