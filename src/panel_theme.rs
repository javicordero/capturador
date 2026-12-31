//! Tokens visuales del panel principal (rediseño sobrio estilo CleanShot X).
//!
//! Este módulo es **puro**: no abre ventanas, no usa el runtime de Rune, no toca
//! disco, red ni entorno. Solo expone dos paletas (oscura/clara) y una escala de
//! métricas para que la vista del panel construya superficies translúcidas,
//! esquinas redondeadas, bordes y jerarquía tipográfica con valores coherentes.
//!
//! # Ventanas opacas y translucidez retirada
//!
//! Desde WIN-01 la ventana del panel (y la tarjeta que la cubre) usan
//! [`Palette::window_opaque`]: el mismo relleno **recto y opaco**, sin halo ni
//! sombra exterior, para que el cliente y la superficie coincidan al píxel. Es
//! `window_tint` compuesto sobre el `bg` del tema.
//!
//! Los alfa de [`Palette::window_tint`], [`Palette::border`],
//! [`Palette::shadow`], [`Palette::focus`] y [`Palette::scrim`] siguen siendo
//! **intenciones de diseño** de los controles y de las capas internas (por
//! ejemplo, la atenuación por tarjeta del aviso), pero ya no definen el fondo de
//! la ventana. La opacidad de [`Palette::window_tint`] se mantiene por encima
//! de 200/255 por si una capa lo compone sobre un fondo claro.
//!
//! # Espacio de color
//!
//! En esta revisión de Rune (rev `a32440d`, `crates/rune-core/src/color.rs`)
//! [`rune::Color`] almacena **sRGB lineal** en `f32` (`r`, `g`, `b`, `a` en
//! `0..=1`), no bytes 0..255. Los colores de estas paletas se declaran como
//! sRGB de 8 bits (más fácil de revisar y de comparar con un diseño) y se
//! convierten con [`rgb8`]: normaliza dividiendo entre 255 y aplica la curva
//! sRGB→lineal, el mismo criterio que `rune::color::hex`.
//!
//! # API
//!
//! ```ignore
//! let p = panel_theme::palette(true);
//! let m = panel_theme::Metrics::new(2.0);
//! let hover = panel_theme::mix(p.surface, p.surface_hover, 0.5);
//! let dim = panel_theme::alpha(p.text, 128);
//! ```
//!
//! [`Palette::surface`] y sus variantes son opacas; el panel rellena la ventana
//! y la tarjeta con [`Palette::window_opaque`] y eleva controles con las
//! superficies. Los tests de contraste usan la luminancia relativa WCAG sobre
//! los canales lineales (equivalente a `Color::luminance` de Rune).

use rune::Color;

// ---------------------------------------------------------------------------
// Conversión sRGB 8 bits -> Color lineal de Rune
// ---------------------------------------------------------------------------

/// Decodifica un canal sRGB de 8 bits (0..=255) a sRGB lineal (0.0..=1.0).
///
/// Divide entre 255 y aplica la curva de transferencia sRGB, igual que
/// `rune::color::hex`, porque [`rune::Color`] espera canales lineales.
fn srgb_channel(v: u8) -> f32 {
    let c = v as f32 / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Construye un [`Color`] opaco a partir de componentes sRGB de 8 bits.
fn rgb8(r: u8, g: u8, b: u8) -> Color {
    Color {
        r: srgb_channel(r),
        g: srgb_channel(g),
        b: srgb_channel(b),
        a: 1.0,
    }
}

/// Alfa de 8 bits (0..=255) a `f32` recto en `0.0..=1.0` (sin curva: el alfa
/// no es un canal de color).
fn alpha8(a: u8) -> f32 {
    a as f32 / 255.0
}

/// Construye un [`Color`] translúcido a partir de sRGB y alfa de 8 bits.
fn rgba8(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color {
        a: alpha8(a),
        ..rgb8(r, g, b)
    }
}

// ---------------------------------------------------------------------------
// Paleta
// ---------------------------------------------------------------------------

/// Tokens de color de una paleta del panel.
///
/// Los campos con alfa menor que 1 son intenciones de translucidez; ver la
/// nota de cabecera sobre el compositor y el relleno opaco de respaldo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// `true` para la paleta oscura, `false` para la clara.
    pub dark: bool,
    /// Fondo translúcido de la tarjeta principal (intención de diseño).
    ///
    /// Ya no rellena la ventana: se conserva para las capas que atenúan su
    /// contenido y para documentar el tinte original.
    pub window_tint: Color,
    /// Fondo de ventana **recto y opaco**, igual a la superficie de la tarjeta:
    /// `window_tint` compuesto sobre el `bg` del tema (oscuro ≈ #111318, claro
    /// ≈ #FCFBF8). Raíz y tarjeta comparten este token para no dejar costura.
    pub window_opaque: Color,
    /// Superficie elevada opaca (tarjetas internas, campos, barras).
    pub surface: Color,
    /// Superficie opaca de tarjeta dentro de la ventana: un punto por encima
    /// de `surface` en oscuro y casi blanco en claro. Es el fondo sobre el que
    /// se pintan títulos de tarjeta y botones con tinte.
    pub card_fill: Color,
    /// Superficie bajo el puntero.
    pub surface_hover: Color,
    /// Superficie presionada o seleccionada.
    pub surface_active: Color,
    /// Borde sutil por defecto.
    pub border: Color,
    /// Borde de énfasis (separadores, foco de contenedor).
    pub border_strong: Color,
    /// Texto principal.
    pub text: Color,
    /// Texto secundario (descripciones, metadatos).
    pub text_secondary: Color,
    /// Texto terciario (pistas, texto deshabilitado).
    pub text_tertiary: Color,
    /// Acento de marca/acción principal.
    pub accent: Color,
    /// Acento bajo el puntero.
    pub accent_hover: Color,
    /// Texto/icono sobre el acento.
    pub on_accent: Color,
    /// Peligro (borrar, descartar), para texto e iconos.
    pub danger: Color,
    /// Relleno del botón que confirma algo irreversible: admite tinta blanca.
    /// Es ámbar, como `danger`, para no confundirse con el acento rojo.
    pub danger_solid: Color,
    /// Éxito (guardado, copiado).
    pub success: Color,
    /// Sombra proyectada por la tarjeta.
    pub shadow: Color,
    /// Anillo de foco de teclado (contorno). Lo conserva la galería; la vista
    /// de Ajustes usa [`Palette::focus_fill`] para no dibujar contorno.
    pub focus: Color,
    /// Relleno opaco de la píldora compartida por el foco de teclado y la fila
    /// seleccionada: un tinte suave de acento sobre `surface`. No hay un
    /// segundo estilo de foco ([`Palette::focus`] es solo el anillo que usa la
    /// galería).
    pub focus_fill: Color,
    /// Tinta de texto sobre [`Palette::focus_fill`]: igual a [`Palette::text`],
    /// como en la fila seleccionada. Los iconos enfocados usan el acento.
    pub focus_text: Color,
    /// Velo que oscurece el fondo tras un diálogo modal.
    pub scrim: Color,
}

impl Palette {
    /// Los colores con los que pintan los componentes compartidos de
    /// `rune-settings`, incluidos los tonos de los botones de texto.
    pub fn look(&self) -> rune_settings::Look {
        rune_settings::Look {
            family: rune::Family::Sans,
            background: self.window_opaque,
            surface: self.card_fill,
            text: self.text,
            muted: self.text_secondary,
            border: self.border,
            accent: self.accent,
            on_accent: self.on_accent,
            danger: self.danger_solid,
        }
    }
}

/// Compone `src` (posiblemente translúcido) sobre `dst` y devuelve el
/// resultado opaco, interpolando en sRGB lineal (el espacio de [`Color`]).
fn over(src: Color, dst: Color) -> Color {
    let a = src.a;
    Color {
        r: src.r * a + dst.r * (1.0 - a),
        g: src.g * a + dst.g * (1.0 - a),
        b: src.b * a + dst.b * (1.0 - a),
        a: 1.0,
    }
}

/// Devuelve la paleta oscura (`dark == true`) o clara (`dark == false`).
pub fn palette(dark: bool) -> Palette {
    if dark {
        dark_palette()
    } else {
        light_palette()
    }
}

/// Paleta oscura por defecto: casi negro azulado translúcido, superficies
/// elevadas, acento rojo y colores semánticos suaves.
fn dark_palette() -> Palette {
    let window_tint = rgba8(17, 19, 26, 236); // ≈ 0.925 de alfa
    let surface = rgb8(30, 34, 44);
    let text = rgb8(236, 238, 244);
    let accent = rgb8(255, 104, 104);
    Palette {
        dark: true,
        window_tint,
        // `bg` del tema oscuro (#111318); el tinte es casi el mismo color.
        window_opaque: over(window_tint, rgb8(17, 19, 24)),
        surface,
        card_fill: rgb8(36, 40, 50),
        surface_hover: rgb8(39, 44, 56),
        surface_active: rgb8(50, 56, 71),
        border: rgba8(78, 86, 104, 150),
        border_strong: rgba8(104, 114, 136, 210),
        text,
        text_secondary: rgb8(170, 178, 192),
        text_tertiary: rgb8(147, 155, 172),
        accent,
        accent_hover: rgb8(255, 132, 128),
        on_accent: rgb8(36, 12, 16),
        danger: rgb8(255, 177, 82),
        danger_solid: rgb8(180, 92, 0),
        success: rgb8(86, 202, 126),
        shadow: rgba8(0, 0, 0, 130),
        focus: rgba8(255, 132, 128, 210),
        // La misma píldora que la selección: acento suave sobre la superficie.
        focus_fill: mix(surface, accent, 0.16),
        // Texto normal del tema sobre la píldora; el icono va en acento.
        focus_text: text,
        scrim: rgba8(6, 8, 12, 150),
    }
}

/// Paleta clara: blanco cálido translúcido, grises muy claros y acento rojo
/// algo más oscuro para mantener contraste sobre fondos claros.
fn light_palette() -> Palette {
    let window_tint = rgba8(252, 251, 248, 244); // ≈ 0.957 de alfa
    let surface = rgb8(247, 246, 242);
    let text = rgb8(26, 27, 32);
    let accent = rgb8(190, 32, 53);
    Palette {
        dark: false,
        window_tint,
        // `bg` del tema claro (#FCFBF8), idéntico al RGB del tinte.
        window_opaque: over(window_tint, rgb8(252, 251, 248)),
        surface,
        card_fill: rgb8(250, 249, 245),
        surface_hover: rgb8(239, 238, 234),
        surface_active: rgb8(229, 228, 224),
        border: rgba8(205, 203, 197, 170),
        border_strong: rgb8(176, 173, 166),
        text,
        text_secondary: rgb8(84, 88, 99),
        text_tertiary: rgb8(104, 108, 118),
        accent,
        accent_hover: rgb8(164, 20, 41),
        on_accent: rgb8(255, 255, 255),
        danger: rgb8(147, 69, 0),
        danger_solid: rgb8(147, 69, 0),
        success: rgb8(21, 122, 62),
        shadow: rgba8(20, 22, 28, 40),
        focus: rgba8(190, 32, 53, 235),
        // La misma píldora que la selección: acento suave sobre la superficie.
        focus_fill: mix(surface, accent, 0.16),
        // Texto normal del tema sobre la píldora; el icono va en acento.
        focus_text: text,
        scrim: rgba8(20, 22, 28, 120),
    }
}

// ---------------------------------------------------------------------------
// Métricas
// ---------------------------------------------------------------------------

/// Escala de espaciado y radios del panel, dependiente del DPI.
///
/// `scale` es el factor de DPI (1.0 = 100 %, 2.0 = 200 %, 3.0 = 300 %). Se
/// sanea a `[1.0, 3.0]` en [`Metrics::new`]; valores no finitos tampoco
/// provocan pánico.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    scale: f32,
}

impl Metrics {
    /// Crea la escala saneando `scale` a `[1.0, 3.0]`.
    ///
    /// `NaN` cae a `1.0`; `+∞` a `3.0` y `-∞` a `1.0`. No entra en pánico.
    pub fn new(scale: f32) -> Self {
        let scale = if scale.is_nan() {
            1.0
        } else {
            scale.clamp(1.0, 3.0)
        };
        Self { scale }
    }

    /// Escala un valor en píxeles lógicos. Un `value` no finito devuelve `0.0`.
    pub fn px(&self, value: f32) -> f32 {
        if value.is_finite() {
            value * self.scale
        } else {
            0.0
        }
    }

    /// Radio de esquina grande (tarjeta principal).
    pub fn radius_lg(&self) -> f32 {
        self.px(12.0)
    }

    /// Radio de esquina medio (controles, campos).
    pub fn radius_md(&self) -> f32 {
        self.px(8.0)
    }

    /// Radio de esquina pequeño (chips, insignias).
    pub fn radius_sm(&self) -> f32 {
        self.px(5.0)
    }
}

// ---------------------------------------------------------------------------
// Ayudantes puros
// ---------------------------------------------------------------------------

/// Devuelve `color` con el alfa indicado en 8 bits (0..=255), conservando RGB.
///
/// El alfa se guarda como `a / 255` en `f32`, el rango de [`rune::Color`].
pub fn alpha(color: Color, a: u8) -> Color {
    Color {
        a: alpha8(a),
        ..color
    }
}

/// Interpola linealmente entre `a` (t = 0) y `b` (t = 1).
///
/// `t` se sanea a `0.0..=1.0`: `NaN` se trata como `0.0`, `+∞` como `1.0` y
/// `-∞` como `0.0`. `t == 0` devuelve `a` y `t == 1` devuelve `b` exactos, sin
/// error de redondeo. Nunca entra en pánico. Interpola también el alfa.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    Color {
        r: lerp(a.r, b.r),
        g: lerp(a.g, b.g),
        b: lerp(a.b, b.b),
        a: lerp(a.a, b.a),
    }
}

// ---------------------------------------------------------------------------
// Tests (sin runtime de Rune)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Luminancia relativa WCAG. `rune::Color` ya está en sRGB lineal, así que
    /// la suma ponderada sobre los canales es la luminancia real.
    fn relative_luminance(c: Color) -> f32 {
        0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
    }

    fn contrast(a: Color, b: Color) -> f32 {
        let (la, lb) = (relative_luminance(a), relative_luminance(b));
        let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    fn alpha_u8(c: Color) -> u8 {
        (c.a * 255.0).round().clamp(0.0, 255.0) as u8
    }

    #[test]
    fn both_palettes_meet_wcag_text_contrast() {
        for dark in [true, false] {
            let p = palette(dark);
            // La tarjeta real es opaca: el contraste se mide sobre el fondo que
            // se pinta, no sobre el tinte translúcido.
            let on_card = contrast(p.text, p.window_opaque);
            let secondary_on_card = contrast(p.text_secondary, p.window_opaque);
            assert!(
                on_card >= 4.5,
                "text/window_opaque dark={dark}: {on_card:.3}"
            );
            assert!(
                secondary_on_card >= 4.5,
                "text_secondary/window_opaque dark={dark}: {secondary_on_card:.3}"
            );
            // El tinte sigue siendo legible si alguna capa lo usa.
            assert!(
                contrast(p.text, p.window_tint) >= 4.5,
                "text/window_tint dark={dark}: {:.3}",
                contrast(p.text, p.window_tint)
            );

            // También sobre la superficie elevada, donde viven los controles.
            assert!(
                contrast(p.text, p.surface) >= 4.5,
                "text/surface dark={dark}: {:.3}",
                contrast(p.text, p.surface)
            );
            assert!(
                contrast(p.text_secondary, p.surface) >= 4.5,
                "text_secondary/surface dark={dark}: {:.3}",
                contrast(p.text_secondary, p.surface)
            );
        }
    }

    #[test]
    fn accent_is_readable_over_on_accent() {
        for dark in [true, false] {
            let p = palette(dark);
            let base = contrast(p.accent, p.on_accent);
            let hover = contrast(p.accent_hover, p.on_accent);
            assert!(base >= 4.5, "accent/on_accent dark={dark}: {base:.3}");
            assert!(
                hover >= 4.5,
                "accent_hover/on_accent dark={dark}: {hover:.3}"
            );
        }
    }

    /// `src` sobre `dst` como lo mezcla la ventana: Rune compone por defecto en
    /// sRGB codificado, donde un velo claro aclara menos que en lineal.
    fn painted(src: Color, dst: Color) -> Color {
        let encode = |c: f32| {
            if c <= 0.003_130_8 {
                12.92 * c
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            }
        };
        let decode = |c: f32| {
            if c <= 0.040_45 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let channel = |s: f32, d: f32| decode(encode(s) * src.a + encode(d) * (1.0 - src.a));
        Color {
            r: channel(src.r, dst.r),
            g: channel(src.g, dst.g),
            b: channel(src.b, dst.b),
            a: 1.0,
        }
    }

    /// Cada tono de botón se lee en reposo, bajo el puntero y pulsado, sobre
    /// todos los fondos donde se usa. Los rellenos sólidos se distinguen además
    /// del fondo y entre sí: confirmar un borrado no parece la acción principal.
    #[test]
    fn every_button_tone_keeps_its_label_legible() {
        use rune_settings::Tone;
        for dark in [true, false] {
            let p = palette(dark);
            let band = mix(p.surface, p.accent, 0.10);
            for tone in [Tone::Primary, Tone::Soft, Tone::Quiet, Tone::Destroy] {
                let colors = p.look().tone(tone);
                for (where_, bg) in [
                    ("window_opaque", p.window_opaque),
                    ("card_fill", p.card_fill),
                    ("focus_fill", p.focus_fill),
                    ("aviso", band),
                ] {
                    // Sobre un fondo teñido (la fila con foco y el aviso del
                    // panel) `Quiet` se pinta con la tinta normal.
                    let tinted = matches!(where_, "focus_fill" | "aviso");
                    let ink = if tinted && tone == Tone::Quiet {
                        p.text
                    } else {
                        colors.ink
                    };
                    for (state, fill) in [
                        ("reposo", colors.fill),
                        ("puntero", colors.hover),
                        ("pulsado", colors.press),
                    ] {
                        let ratio = contrast(ink, painted(fill, bg));
                        assert!(
                            ratio >= 4.5,
                            "{tone:?} {state} sobre {where_} dark={dark}: {ratio:.3}"
                        );
                    }
                    // Sobre un fondo teñido basta con que se lea la etiqueta.
                    if !tinted && matches!(tone, Tone::Primary | Tone::Destroy) {
                        let ratio = contrast(colors.fill, bg);
                        assert!(
                            ratio >= 3.0,
                            "relleno {tone:?} sobre {where_} dark={dark}: {ratio:.3}"
                        );
                    }
                }
            }
            let hue = |c: Color| c.g / c.r;
            assert!(
                hue(p.danger_solid) > hue(p.accent),
                "el peligro debe tirar a ámbar, no al rojo del acento dark={dark}"
            );
        }
    }

    /// La tarjeta es más clara que la superficie: los títulos de tarjeta
    /// (11 px) y el texto secundario deben seguir leyéndose sobre ella
    /// (REV-08/REV-12). `card_fill` es un token de la paleta; la vista de
    /// Ajustes lo consume por contrato (SET-TEMPLATE-01).
    #[test]
    fn card_titles_meet_wcag_text_contrast() {
        for dark in [true, false] {
            let p = palette(dark);
            assert_eq!(p.card_fill.a, 1.0, "card_fill debe ser opaco dark={dark}");
            assert_ne!(p.card_fill, p.surface, "card_fill == surface dark={dark}");
            for (name, fg, bg) in [
                ("text_tertiary/card_fill", p.text_tertiary, p.card_fill),
                ("text_secondary/card_fill", p.text_secondary, p.card_fill),
                ("text_tertiary/surface", p.text_tertiary, p.surface),
                (
                    "text_tertiary/window_opaque",
                    p.text_tertiary,
                    p.window_opaque,
                ),
            ] {
                let ratio = contrast(fg, bg);
                assert!(ratio >= 4.5, "{name} dark={dark}: {ratio:.3}");
            }
        }
    }

    /// El anillo de foco de teclado es un indicador no textual: WCAG 1.4.11
    /// pide 3:1 frente a lo que lo rodea (ventana y tarjeta). REV-12 midió
    /// 2.41/2.37 en el tema claro. Lo usa la galería; Ajustes prefiere
    /// [`Palette::focus_fill`] (ver la prueba siguiente).
    #[test]
    fn focus_ring_is_visible_over_window_and_card() {
        for dark in [true, false] {
            let p = palette(dark);
            for (name, bg) in [
                ("window_opaque", p.window_opaque),
                ("card_fill", p.card_fill),
            ] {
                let ring = over(p.focus, bg);
                let ratio = contrast(ring, bg);
                assert!(ratio >= 3.0, "focus/{name} dark={dark}: {ratio:.3}");
            }
        }
    }

    /// El foco y la selección comparten la misma píldora suave de acento y la
    /// misma tinta de texto; el icono enfocado conserva el acento.
    #[test]
    fn focus_fill_is_the_same_accent_pill_as_the_selection() {
        for dark in [true, false] {
            let p = palette(dark);
            assert_eq!(p.focus_fill.a, 1.0, "focus_fill debe ser opaco dark={dark}");
            assert_eq!(
                p.focus_fill,
                mix(p.surface, p.accent, 0.16),
                "la píldora de foco debe ser la de selección dark={dark}"
            );
            assert_eq!(
                p.focus_text, p.text,
                "el texto del foco es el normal dark={dark}"
            );

            // Sigue distinguiéndose de las superficies base aunque sea suave.
            for (name, bg) in [
                ("window_opaque", p.window_opaque),
                ("surface", p.surface),
                ("card_fill", p.card_fill),
            ] {
                let delta = (p.focus_fill.r - bg.r)
                    .abs()
                    .max((p.focus_fill.g - bg.g).abs())
                    .max((p.focus_fill.b - bg.b).abs());
                assert!(delta > 0.01, "focus_fill/{name} dark={dark}: {delta}");
            }
        }
    }

    /// La píldora de foco es opaca y tapa el fondo de la fila: el texto y los
    /// iconos que quedan encima se miden contra ella, no contra el fondo
    /// (FULL-19-01).
    #[test]
    fn focus_text_meets_wcag_on_the_focus_fill() {
        for dark in [true, false] {
            let p = palette(dark);
            let ratio = contrast(p.focus_text, p.focus_fill);
            assert!(
                ratio >= 4.5,
                "focus_text/focus_fill dark={dark}: {ratio:.3}"
            );
            // El mismo token pinta iconos: 3:1 es el mínimo no textual.
            assert!(ratio >= 3.0, "icono sobre foco dark={dark}: {ratio:.3}");
        }
    }

    /// La píldora de foco ya no es un neutro aparte: es exactamente el tinte
    /// de acento de la selección, en los dos temas.
    #[test]
    fn focus_fill_keeps_the_accent_chroma_of_the_selection() {
        for dark in [true, false] {
            let p = palette(dark);
            let selected = mix(p.surface, p.accent, 0.16);
            assert_eq!(p.focus_fill, selected, "dark={dark}");
            let chroma = |c: Color| c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b);
            assert!(chroma(p.focus_fill) > 0.0, "dark={dark}");
        }
    }

    /// `danger` y `success` se usan como texto (avisos, errores, pie del
    /// toast): deben leerse sobre la ventana y la tarjeta en ambos temas.
    #[test]
    fn semantic_text_is_readable_on_surfaces() {
        for dark in [true, false] {
            let p = palette(dark);
            for (name, fg) in [("danger", p.danger), ("success", p.success)] {
                for (where_, bg) in [("surface", p.surface), ("card_fill", p.card_fill)] {
                    let ratio = contrast(fg, bg);
                    assert!(ratio >= 4.5, "{name}/{where_} dark={dark}: {ratio:.3}");
                }
            }
        }
    }

    /// REV-08 midió 1.97 en la etiqueta del botón: usaba la misma tinta que su
    /// tinte al 14 %. Con un tinte del propio color el par no puede llegar a
    /// 4.5 sin volver el color casi blanco (el tinte aporta el 14 % de la
    /// propia luminancia), así que el contrato SET-TEMPLATE-01 pinta la
    /// etiqueta con `text` sobre ese fondo. Esta prueba fija esa combinación.
    #[test]
    fn contract_tinted_labels_use_neutral_text() {
        for dark in [true, false] {
            let p = palette(dark);
            for (name, hue) in [("accent", p.accent), ("danger", p.danger)] {
                // 36/255 ≈ 0.14, el tinte que mide REV-08.
                let tint = over(alpha(hue, 36), p.card_fill);
                let ratio = contrast(p.text, tint);
                assert!(ratio >= 4.5, "text/{name} 14 % dark={dark}: {ratio:.3}");
            }
        }
    }

    #[test]
    fn window_tint_is_translucent_but_legible() {
        for dark in [true, false] {
            let a = alpha_u8(palette(dark).window_tint);
            assert!(
                a > 200,
                "window_tint demasiado transparente dark={dark}: {a}"
            );
            assert!(a < 255, "window_tint debe ser translúcido dark={dark}: {a}");
        }
    }

    /// El fondo que pintan la raíz y la tarjeta es el tinte compuesto sobre el
    /// `bg` del tema: 100 % opaco y distinguible de `surface`/`border`, para que
    /// la ventana recta no muestre el escritorio ni una costura.
    #[test]
    fn window_opaque_is_the_opaque_card_surface() {
        for dark in [true, false] {
            let p = palette(dark);
            assert_eq!(p.window_opaque.a, 1.0, "alpha dark={dark}");
            assert_ne!(p.window_opaque, p.surface, "opaque == surface dark={dark}");
            assert_ne!(p.window_opaque, p.border, "opaque == border dark={dark}");

            let bg = if dark {
                rgb8(17, 19, 24) // #111318
            } else {
                rgb8(252, 251, 248) // #FCFBF8
            };
            assert_eq!(
                p.window_opaque,
                over(p.window_tint, bg),
                "window_opaque no es window_tint sobre el bg dark={dark}"
            );

            // Distancia perceptible (lineal) frente a la superficie elevada.
            let delta = (p.window_opaque.r - p.surface.r)
                .abs()
                .max((p.window_opaque.g - p.surface.g).abs())
                .max((p.window_opaque.b - p.surface.b).abs());
            assert!(
                delta > 0.005,
                "opaque y surface casi iguales dark={dark}: {delta}"
            );

            assert!(
                contrast(p.text, p.window_opaque) >= 4.5,
                "text/window_opaque dark={dark}: {:.3}",
                contrast(p.text, p.window_opaque)
            );
            assert!(
                contrast(p.text_secondary, p.window_opaque) >= 4.5,
                "text_secondary/window_opaque dark={dark}: {:.3}",
                contrast(p.text_secondary, p.window_opaque)
            );
        }
    }

    #[test]
    fn interaction_surfaces_are_distinct() {
        for dark in [true, false] {
            let p = palette(dark);
            assert_ne!(p.surface_hover, p.surface, "hover == base dark={dark}");
            assert_ne!(
                p.surface_active, p.surface_hover,
                "active == hover dark={dark}"
            );
            assert_ne!(p.border, p.border_strong, "bordes iguales dark={dark}");
        }
    }

    #[test]
    fn metrics_scale_is_sanitized() {
        let cases = [
            (0.5_f32, 1.0_f32),
            (1.0, 1.0),
            (2.0, 2.0),
            (3.0, 3.0),
            (9.0, 3.0),
            (f32::NAN, 1.0),
            (f32::INFINITY, 3.0),
            (f32::NEG_INFINITY, 1.0),
        ];
        for (input, expected) in cases {
            let m = Metrics::new(input);
            let got = m.px(1.0);
            assert!(
                (got - expected).abs() < 1e-6,
                "scale {input} -> {got}, esperado {expected}"
            );
        }

        // px no debe entrar en pánico con valores no finitos.
        let m = Metrics::new(2.0);
        assert_eq!(m.px(f32::NAN), 0.0);
        assert_eq!(m.px(f32::INFINITY), 0.0);
    }

    #[test]
    fn alpha_and_mix_are_total() {
        let p = palette(true);
        assert_eq!(alpha(p.accent, 0).a, 0.0);
        assert_eq!(alpha(p.accent, 255).a, 1.0);
        let mid = alpha(p.accent, 128);
        assert!((mid.a - 128.0 / 255.0).abs() < 1e-6);

        let a = p.text;
        let b = p.surface;
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, f32::NAN), a);

        let half = mix(a, b, 0.5);
        assert!(half.r.is_finite() && half.g.is_finite());
        assert!(half.b.is_finite() && half.a.is_finite());
        assert_eq!(mix(a, b, f32::INFINITY), b);
        assert_eq!(mix(a, b, f32::NEG_INFINITY), a);
    }

    #[test]
    fn palettes_differ_in_intent() {
        let dark = palette(true);
        let light = palette(false);
        assert!(dark.dark && !light.dark);
        assert_ne!(dark.window_tint, light.window_tint);
        assert_ne!(dark.window_opaque, light.window_opaque);
        assert_ne!(dark.text, light.text);
    }
}
