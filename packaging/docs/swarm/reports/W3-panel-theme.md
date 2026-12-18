# W3 — Tokens visuales del panel (`panel_theme`)

## Alcance

- **Escrito:** `src/panel_theme.rs` y este informe.
- **No tocados:** `main.rs`, `Cargo.toml`, `ui.rs`, `view.rs`, `settings.rs`,
  `Cargo.lock` ni ningún otro archivo del proyecto.
- Sin dependencias nuevas, sin red, sin GUI ni runtime de Rune.
- El módulo es puro: solo `std` + `rune::Color`. Los tests no instancian
  `App`, ventanas ni el compositor.

## API pública exacta

```rust
pub struct Palette {
    pub dark: bool,
    pub window_tint: Color,
    pub surface: Color,
    pub surface_hover: Color,
    pub surface_active: Color,
    pub border: Color,
    pub border_strong: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub text_tertiary: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub on_accent: Color,
    pub danger: Color,
    pub success: Color,
    pub shadow: Color,
    pub focus: Color,
    pub scrim: Color,
}

pub fn palette(dark: bool) -> Palette;

pub struct Metrics { /* scale: f32 privado */ }

impl Metrics {
    pub fn new(scale: f32) -> Self;
    pub fn px(&self, value: f32) -> f32;
    pub fn radius_lg(&self) -> f32;
    pub fn radius_md(&self) -> f32;
    pub fn radius_sm(&self) -> f32;
    pub fn gap(&self) -> f32;
    pub fn pad(&self) -> f32;
    pub fn icon(&self) -> f32;
}

pub fn alpha(color: Color, a: u8) -> Color;
pub fn mix(a: Color, b: Color, t: f32) -> Color;
```

`Palette` y `Metrics` derivan `Clone, Copy, Debug, PartialEq`.
Ayudantes internos (privados): `srgb_channel`, `rgb8`, `alpha8`, `rgba8`.

## Espacio de color y decisión `rgb8`

En esta revisión de Rune (`a32440d`, `crates/rune-core/src/color.rs`)
`rune::Color` es **sRGB lineal** con `r/g/b/a: f32` en `0..=1`. No existe
`with_alpha` ni constructor de bytes 0..255.

Los tokens se declaran como sRGB de 8 bits (legibles y comparables con el
diseño) y se convierten así:

- `alpha8(a) = a as f32 / 255.0` (el alfa no lleva curva).
- `rgb8(r, g, b)`: divide cada canal entre 255 y **aplica la curva
  sRGB→lineal**, el mismo criterio que `rune::color::hex`.

**Decisión a confirmar:** la corrección del coordinador pedía que `rgb8`
dividiera entre 255. Se hace, pero además se decodifica a lineal porque
`rune::Color` almacena luz lineal. Sin esa decodificación los tonos oscuros se
verían más claros al renderizar y el acento oscuro no llegaría a 3:1 frente a
blanco con los valores elegidos. Si se prefiere el mapeo crudo `u8/255` sin
curva, es un cambio de una línea, pero habría que reajustar la paleta y los
umbrales de acento.

Como los canales guardados ya son lineales, la luminancia relativa WCAG es la
suma ponderada directa (equivale a `Color::luminance` de Rune):

```text
L = 0.2126*r + 0.7152*g + 0.0722*b
contraste = (L_claro + 0.05) / (L_oscuro + 0.05)
```

## Paletas (sRGB 8 bits; α en 0..255)

### Oscura (`palette(true)`, por defecto)

| Token | RGB | α | Nota |
|---|---|---:|---|
| `window_tint` | 17, 19, 26 | 236 | ≈ 0.925; casi negro azulado |
| `surface` | 30, 34, 44 | 255 | elevada opaca |
| `surface_hover` | 39, 44, 56 | 255 | |
| `surface_active` | 50, 56, 71 | 255 | |
| `border` | 78, 86, 104 | 150 | borde sutil |
| `border_strong` | 104, 114, 136 | 210 | |
| `text` | 236, 238, 244 | 255 | |
| `text_secondary` | 170, 178, 192 | 255 | |
| `text_tertiary` | 120, 128, 142 | 255 | |
| `accent` | 54, 126, 238 | 255 | azul |
| `accent_hover` | 66, 138, 246 | 255 | |
| `on_accent` | 255, 255, 255 | 255 | |
| `danger` | 236, 104, 104 | 255 | rojo suave |
| `success` | 86, 202, 126 | 255 | verde |
| `shadow` | 0, 0, 0 | 130 | sombra negra |
| `focus` | 120, 172, 255 | 210 | anillo de foco |
| `scrim` | 6, 8, 12 | 150 | velo modal |

### Clara (`palette(false)`)

| Token | RGB | α | Nota |
|---|---|---:|---|
| `window_tint` | 252, 251, 248 | 244 | ≈ 0.957; blanco cálido |
| `surface` | 247, 246, 242 | 255 | gris muy claro |
| `surface_hover` | 239, 238, 234 | 255 | |
| `surface_active` | 229, 228, 224 | 255 | |
| `border` | 205, 203, 197 | 170 | borde gris |
| `border_strong` | 176, 173, 166 | 255 | |
| `text` | 26, 27, 32 | 255 | casi negro |
| `text_secondary` | 84, 88, 99 | 255 | |
| `text_tertiary` | 128, 132, 142 | 255 | |
| `accent` | 28, 100, 210 | 255 | azul más oscuro |
| `accent_hover` | 20, 86, 190 | 255 | |
| `on_accent` | 255, 255, 255 | 255 | |
| `danger` | 198, 54, 54 | 255 | |
| `success` | 26, 148, 76 | 255 | |
| `shadow` | 20, 22, 28 | 40 | sombra suave |
| `focus` | 40, 110, 220 | 190 | |
| `scrim` | 20, 22, 28 | 120 | |

Las dos paletas son diseños independientes, no un invertido: cambian croma,
temperatura y el azul de acento (más oscuro en claro para contraste).

## Contraste medido

Calculado sobre los `f32` lineales guardados (probe temporal, ver verificación):

| Relación | Oscura | Clara | Mínimo |
|---|---:|---:|---:|
| `text` / `window_tint` | 15.993 | 16.613 | 4.5 |
| `text_secondary` / `window_tint` | 8.692 | 6.872 | 4.5 |
| `text` / `surface` | 13.710 | 15.897 | 4.5 |
| `text_secondary` / `surface` | 7.451 | 6.576 | 4.5 |
| `accent` / `on_accent` | 3.906 | 5.522 | 3.0 |
| `accent_hover` / `on_accent` | 3.388 | 6.765 | 3.0 |

Alfa de `window_tint`: oscura 236, clara 244 → ambas en `(200, 255)`.

## Métricas

- `Metrics::new` sanea a `[1.0, 3.0]` (DPI 100–300 %). `NaN → 1.0`,
  `+∞ → 3.0`, `-∞ → 1.0`. Sin pánico.
- `px(value)` devuelve `0.0` si `value` no es finito; si no, `value * scale`.
- Bases a escala 1.0: `radius_lg 12`, `radius_md 8`, `radius_sm 5`,
  `gap 8`, `pad 14`, `icon 16`. Ejemplo: `Metrics::new(2.0).radius_lg() == 24`.

## Ayudantes

- `alpha(color, a: u8)`: conserva RGB y fija `a/255`. `alpha(c, 0).a == 0.0`,
  `alpha(c, 255).a == 1.0`.
- `mix(a, b, t)`: interpola RGB y alfa. Sanea `t` (`NaN → 0.0`, `+∞ → 1.0`,
  `-∞ → 0.0`), devuelve extremos exactos en `t == 0`/`t == 1` y nunca entra en
  pánico.

## Translucidez y respaldo opaco

Documentado en la cabecera del módulo: la translucidez real **depende del
compositor** (y de sesiones remotas o sin composición). Los tokens expresan la
intención (alfa > 200 para no perder legibilidad) pero no detectan la
capacidad del sistema. El panel debe dibujar además un **relleno opaco de
respaldo** bajo la tarjeta cuando no haya composición. Ese respaldo y la
detección quedan fuera de este módulo puro.

## Verificación realizada

Entorno: `rustc 1.100.1`, `cargo 1.100.1`, Windows, `PATH` con
`%USERPROFILE%\.cargo\bin`.

1. **Arnés temporal** (el módulo no está declarado en `main.rs`, así que el
   crate real no lo compila):
   - Ruta: `%TEMP%\opencode\panel_theme_check\`.
   - `rune` simulado con un stub `Color { r,g,b,a: f32 }` (misma forma que el
     real) y `#[path = "C:/Users/Usuario/Desktop/capturador/src/panel_theme.rs"]`,
     de modo que se compila **el archivo real**, no una copia.
   - `cargo test --offline panel_theme::` → **7 passed, 0 failed**, EXIT 0.
   - Tests: contraste texto/fondo en ambas paletas, acento/`on_accent`,
     alfa de `window_tint`, superficies de interacción distintas, saneo de
     escala, `alpha`/`mix` totales, y paletas distintas.
2. **`rustfmt --edition 2024 --check src\panel_theme.rs`** → EXIT 0 tras
   formatear solo este archivo.
3. **`cargo check --locked`** en el proyecto real → **EXIT 0**. Solo warnings
   preexistentes de código muerto (106 en total); ningún error. Nótese que este
   check **no compila `panel_theme.rs`** porque aún no hay `mod panel_theme;`.
4. **`cargo test --locked panel_theme::`** en el proyecto real → EXIT 0, pero
   **0 tests ejecutados** (369 filtrados), por la misma razón: el módulo no
   está enlazado. La verificación real de los tests es la del arnés temporal.

No se ejecutó la suite completa de tests ni ninguna prueba con GUI/compositor
(no permitido por el encargo).

## Pendiente para el coordinador

1. **Integración:** añadir `mod panel_theme;` en `main.rs` (fuera de mi
   alcance) y consumirlo desde `view.rs`/`ui.rs`. Hasta entonces el módulo no
   entra en `cargo check`/`cargo test` del proyecto.
2. **Confirmar `rgb8`:** se divide entre 255 y se decodifica sRGB→lineal. Si se
   quiere división cruda sin curva, hay que reajustar acentos y contrastes.
3. **Colisión de nombres:** `settings.rs` ya tiene un `Metrics` privado con
   `scale()`; usar `panel_theme::Metrics` cualificado. `view.rs`/`ui.rs` ya usan
   `tok::theme`; `panel_theme` es aditivo, no reemplaza esos tokens.
4. **Respaldo opaco:** implementar en la vista la capa opaca de respaldo para
   sistemas sin composición; el módulo solo aporta los colores.
