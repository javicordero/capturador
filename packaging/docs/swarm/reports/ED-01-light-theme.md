# ED-01 · Tema claro en el editor

Worker: ED-01 · Archivo editable: `src/editor.rs` (único tocado) · Fecha: 2026-12-08
Estado: implementado y verificado en headless. Integración de una línea pendiente en `ui.rs` (propiedad del hub).

## 1. Qué se hizo

El editor dejó de usar colores fijos (`rune::Color::WHITE`, `BLACK`, `WHITE.alpha(0.10)`, etc.). Toda la UI
—fondo, herramientas, transformaciones, colores, historial, barra lateral de operaciones, campo de texto,
estado y mate del lienzo— se pinta desde `panel_theme::palette(dark)`. El estado guarda el esquema activo y la
vista lo resuelve con `cx.system_dark()` para `ColorScheme::System`.

No se tocó la imagen: `pixels_fit` sigue dibujando los píxeles cacheados tal cual; solo se añadió un mate
opaco **detrás** del lienzo. Atajos, gestos y exportación (`save_rendered_png`, `request_export`) no cambian.

## 2. API nueva (para el hub)

```rust
impl Editor {
    pub fn set_color_scheme(&mut self, scheme: rune::ColorScheme); // Dark | Light | System
    pub fn color_scheme(&self) -> rune::ColorScheme;
    pub fn set_dark(&mut self, dark: bool);                        // atajo: true = Dark
    pub fn is_dark(&self, system_dark: bool) -> bool;              // System -> system_dark
}
```

Por defecto `Editor::default()` usa `ColorScheme::Dark` (decisión de tema oscuro por defecto de Fase 5).

**Integración pendiente (una línea, en `ui.rs::sync_hud`, propiedad del hub):**

```rust
if let Some(editor) = &self.editor {
    editor.set_color_scheme(scheme);                 // ya existe: apariencia nativa (AppHandle)
    editor.update(|e, _| e.set_color_scheme(scheme)); // NUEVO: paleta del editor
}
```

Sin esa línea el cromo nativo sigue el tema (lo que ya hacía `AppHandle::set_color_scheme`) pero el contenido
del editor queda en oscuro. Nota: `editor.set_color_scheme(scheme)` sobre `AppHandle<Editor>` resuelve al
método de `AppHandle`, no al de `Editor`; por eso hace falta el `update`.

## 3. Tokens usados (sin API nueva en `panel_theme.rs`)

| Rol del editor | Token / derivación |
|---|---|
| Fondo de ventana | `alpha(p.window_tint, 255)` — opaco, mismo RGB (#11131A / #FCFBF8) |
| Tarjetas: barra lateral, operaciones, botones | `p.surface` |
| Hover / presionado / herramienta activa | `p.surface_hover` / `p.surface_active` |
| Campo de texto | `mix(p.surface, p.surface_hover, 0.55)` |
| Texto principal | `p.text` |
| Texto secundario (pistas, estado del lienzo) | `p.text_secondary` |
| Texto atenuado / deshabilitado | `mix(p.text_tertiary, p.text, 0.5)` |
| Bordes | `p.border`; borde de herramienta activa `p.accent` |
| Anillo de foco | `cx.focus_ring(2.0, 2.0, p.focus)` |
| Mate del lienzo (detrás de la imagen) | `mix(p.surface_active, p.surface, 0.45)` |

**Carencias de la paleta (propuestas, no aplicadas):**
1. No hay rol «fondo de ventana opaco»; `window_tint` es translúcido por diseño y se opaca con `alpha(_,255)`.
   Propuesta: `Palette::background` opaco en `panel_theme.rs`.
2. `text_tertiary` no llega a 4.5:1 sobre `surface` (4.00 oscuro / 3.46 claro), así que el texto atenuado se
   deriva con `mix(text_tertiary, text, 0.5)`. Propuesta: oscurecer/aclarar `text_tertiary` ~un 15 % o añadir
   `Palette::text_muted` con AA garantizado.
3. No hay rol «mate de lienzo»; se deriva con `mix`. Propuesta: `Palette::canvas` si más ventanas lo necesitan.

## 4. Contraste medido (WCAG 2.1, luminancia sobre canales lineales de Rune)

| Par | Oscuro | Claro |
|---|---|---|
| texto / fondo | 15.99 | 16.61 |
| texto / superficie | 13.71 | 15.90 |
| texto / hover | 12.04 | 14.81 |
| texto / presionado | 10.10 | 13.51 |
| texto / campo | 12.74 | 15.30 |
| secundario / fondo | 8.69 | 6.87 |
| secundario / superficie | 7.45 | 6.58 |
| atenuado / fondo | 10.33 | 5.94 |
| atenuado / superficie | 8.85 | 5.69 |
| atenuado / hover | 7.77 | 5.30 |
| atenuado / presionado | 6.52 | **4.83** |
| atenuado / campo | 8.23 | 5.47 |

Todo ≥ 4.5:1 (mínimo real: 4.83 claro, texto atenuado sobre presionado). El acento oscuro (`#367EEE`) no se usa
como color de texto sobre superficie (4.07:1): solo bordes/indicadores, que no son texto.

## 5. Pruebas (headless, sin ventana)

Añadidas en `src/editor.rs` (`mod tests`), manteniendo las 18 existentes:

1. `editor_look_meets_wcag_and_differs_between_themes` — recorre la paleta derivada en ambos temas, exige
   ≥4.5:1 para texto, secundario y atenuado sobre fondo/superficie/hover/presionado/campo; comprueba que
   fondo, superficie, texto y mate cambian y que no se usan blanco/negro puros en el cromo.
2. `editor_renders_dark_and_light_from_the_shared_palette` — `Runtime` real en oscuro y claro; con
   `runtime.elements()` verifica `fill` de `editor-root` (= fondo del tema), `editor-side` (= superficie),
   `editor-canvas-mat` (= mate) y `text_color` de `editor-title` / `editor-tool-status`.
3. `editor_scheme_follows_system_when_system_is_selected` — `System` resuelve con `system_dark`; `set_dark`
   mapea a `Dark`/`Light`.
4. `editor_ui_has_no_literal_rune_colors` — escanea el propio `editor.rs` y falla si reaparece un literal
   `rune::Color::…` en la UI (los `EditColor::…` de anotación son contenido de imagen, no cromo).
5. `editor_theme_change_never_tints_the_image_pixels` — con documento cargado, cambiar de tema y renderizar no
   altera ni un byte del RGBA cacheado (la imagen no se tiñe).

## 6. Verificación ejecutada

- `cargo check --locked` → OK (solo el aviso preexistente de métodos sin usar; `set_color_scheme` entra en él
  porque `ui.rs` aún no lo llama desde `update`).
- `cargo test --locked editor` → 23/23 OK (18 previas + 5 nuevas). `cargo test --locked editor --lib` **no
  aplica**: el crate no tiene target de librería (`error: no library targets found`); las pruebas viven en el
  bin. Se usó el filtro equivalente sobre el bin.
- `cargo test --locked` completo → 516 pasan, 2 ignoradas, 0 fallos (el total incluye el trabajo de otros
  workers; la línea base era 404/429).
- `rustfmt --edition 2024 --check src/editor.rs` → limpio.

## 7. Pendiente / decisiones para el hub

1. Cablear `editor.update(|e, _| e.set_color_scheme(scheme))` en `sync_hud` (una línea, `ui.rs`).
2. Si se acepta, añadir `Palette::background` / `text_muted` / `canvas` a `panel_theme.rs` y simplificar las
   derivaciones (hoy no hace falta).
3. Prueba visual real (ventana nativa, DPI 100/150/200 %) no realizada aquí: el headless cubre colores, no
   composición ni DWM. La ventana del editor es `borderless` + `tool_window` (`editor_runtime::window_options`),
   así que todo el cromo visible lo pinta esta vista: no hay titlebar nativo que pueda quedar descoordinado.
4. No se tocaron preferencias, registro, ni archivos de otros workers.