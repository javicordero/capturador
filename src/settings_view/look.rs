//! Tokens de presentación: tipografía, medidas, paleta y foco.
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use crate::panel_theme::{self, Metrics, Palette};
use rune::{Anim, Color, El, TextStyle, tok::type_};

// ---------------------------------------------------------------------------
// Tipografía y medidas (jerarquía: título > tarjeta > fila > valor > detalle)
// ---------------------------------------------------------------------------

/// Título del apartado.
pub(super) const TYPE_TITLE: TextStyle = TextStyle::new(15.0, 600.0);
/// Título de tarjeta (versalita pequeña, gris).
pub(super) const TYPE_CARD: TextStyle = TextStyle::new(11.0, 600.0);
/// Etiqueta de fila.
pub(super) const TYPE_ROW: TextStyle = type_::BODY;
/// Valor o control a la derecha.
pub(super) const TYPE_VALUE: TextStyle = type_::LABEL;
/// Descripción de una línea.
pub(super) const TYPE_DESC: TextStyle = TextStyle::new(11.0, 400.0);

/// Ancho de la barra lateral, en puntos.
pub(super) const SIDEBAR_WIDTH: f32 = rune_settings::SIDEBAR;
/// Alto mínimo de una fila sin descripción.
pub(super) const ROW_HEIGHT: f32 = rune_settings::ROW_HEIGHT;
/// Alto mínimo de una fila con descripción (sigue siendo una sola línea).
pub(super) const ROW_HEIGHT_DESC: f32 = 46.0;
/// Límite duro de la descripción de fila; la prueba lo comprueba.
pub const MAX_DESCRIPTION_CHARS: usize = 64;

/// Ventana lógica por defecto de la vista (la de `AppSpec`), en puntos.
pub const WINDOW_SIZE: (f32, f32) = (800.0, 640.0);
/// Margen interior del panel de contenido, en puntos.
pub(super) const CONTENT_PADDING: f32 = rune_settings::PADDING;
/// Margen interior horizontal de una fila, en puntos.
pub(super) const ROW_PADDING_X: f32 = 14.0;
/// Separación entre icono, etiqueta y extremo de una fila, en puntos.
pub(super) const ROW_GAP: f32 = 10.0;
/// Lado del icono de una fila, en puntos.
pub(super) const ROW_ICON: f32 = 16.0;
/// Ancho máximo reservado al extremo derecho de una fila interactiva (chip,
/// botón, interruptor, atajo), en puntos.
pub const CONTROL_WIDTH: f32 = 240.0;
/// Ancho máximo reservado a un valor estático (estado, aviso, plantilla), en
/// puntos: los textos de estado necesitan más sitio que un control, que ya
/// tiene sus propias medidas.
pub const STATIC_VALUE_WIDTH: f32 = 340.0;
/// Ancho mínimo que se conserva para la etiqueta de la fila aunque el valor sea
/// largo, en puntos. La etiqueta trunca con su tooltip si no cabe.
pub const MIN_LABEL_WIDTH: f32 = 140.0;

// ---------------------------------------------------------------------------
// Tokens resueltos para pintar
// ---------------------------------------------------------------------------

/// Paleta, métricas y grosor de hilo ya resueltos para un fotograma.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Paleta oscura o clara de [`crate::panel_theme`].
    pub palette: Palette,
    /// Espaciado y radios dependientes del DPI.
    pub metrics: Metrics,
    /// Grosor de un píxel físico, en puntos.
    pub hairline: f32,
}

impl Look {
    /// Vista Rune: Rune ya escala en puntos, así que las medidas no se
    /// multiplican; solo el hilo se corrige para medir 1 px físico.
    pub fn in_points(dark: bool, scale: f32) -> Self {
        Self {
            palette: panel_theme::palette(dark),
            metrics: Metrics::new(1.0),
            hairline: hairline_points(scale),
        }
    }

    /// Render fuera de Rune (pruebas o capturas headless): las medidas se
    /// escalan con `scale` como haría un monitor de ese DPI.
    pub fn for_theme(dark: bool, scale: f32) -> Self {
        Self {
            palette: panel_theme::palette(dark),
            metrics: Metrics::new(scale),
            hairline: hairline_points(scale),
        }
    }
}

/// Grosor en puntos que mide un píxel físico a la escala dada.
pub(super) fn hairline_points(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        (1.0 / scale).clamp(0.25, 2.0)
    } else {
        1.0
    }
}

/// Superficie de tarjeta: el token opaco de la paleta (contraste medido en
/// `panel_theme`); no se mezcla blanco en espacio lineal.
pub(super) fn card_fill(palette: Palette) -> Color {
    palette.card_fill
}

/// Superficie de la barra lateral.
///
/// Usa la misma superficie que el contenido y se separa con el hilo vertical:
/// un lateral más claro que `surface` en tema oscuro dejaría la píldora de
/// foco sin margen para llegar a 3:1 y a la vez mantener el texto a 4.5:1.
pub(super) fn sidebar_fill(palette: Palette) -> Color {
    palette.surface
}

/// Fondo de la fila enfocada: la misma píldora suave de acento que la fila
/// seleccionada, para que foco y selección no usen dos estilos distintos.
pub(super) fn focused_fill(palette: Palette) -> Color {
    palette.focus_fill
}

/// Tiñe `el` con la tinta del foco solo mientras la fila `row` tiene foco de
/// teclado.
///
/// La píldora de foco es la misma que la de la fila seleccionada, así que el
/// texto usa el color normal del tema ([`Palette::focus_text`], igual a
/// `text`). `group_focus_within` ata el tinte a la fila enfocada (no al
/// puntero) y `group_motion` hace que el color siga esa pista de foco en lugar
/// del hover del ratón.
pub(super) fn focus_tint(el: El, row: &str, palette: Palette) -> El {
    el.group_color(palette.focus_text)
        .group_focus_within(row.to_string())
        .group_motion(Anim::INSTANT, Anim::INSTANT)
}

/// Igual que [`focus_tint`], pero para iconos: el foco comparte el acento de
/// la fila seleccionada.
pub(super) fn focus_icon_tint(el: El, row: &str, palette: Palette) -> El {
    el.group_color(palette.accent)
        .group_focus_within(row.to_string())
        .group_motion(Anim::INSTANT, Anim::INSTANT)
}

/// Relleno del apartado activo en la barra lateral: la misma píldora suave que
/// el foco de teclado.
pub(super) fn active_nav_fill(palette: Palette) -> Color {
    palette.focus_fill
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::{Preferences, Theme};
    use crate::settings::Settings;
    use crate::settings::{RuntimeStatus, Section, SettingsAction};
    use crate::settings_view::test_support::*;
    use crate::settings_view::*;
    use rune::{Env, Runtime};
    use std::sync::Arc;

    /// Dos rects coinciden salvo el ajuste a píxel del motor: la maqueta puede
    /// quedar en fracciones y la pintura se cuantiza (≤ 1/64 pt, más el redondeo
    /// de la fila).
    fn same_rect(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 0.5)
    }

    /// Color presentado en `Instance::fill` para `color` a `a` = 1: el motor
    /// premultiplica y, con `srgb_blend`, codifica sRGB.
    fn presented(color: Color, srgb: bool) -> [f32; 3] {
        let channel = |c: f32| {
            if srgb {
                if c <= 0.003_130_8 {
                    12.92 * c
                } else {
                    1.055 * c.powf(1.0 / 2.4) - 0.055
                }
            } else {
                c
            }
        };
        [channel(color.r), channel(color.g), channel(color.b)]
    }

    /// El foco de teclado de la barra lateral y de las filas es un relleno
    /// redondeado (radio de la fila) sin contorno: no añade instancias de anillo
    /// y pinta `focus_fill` en la propia fila.
    #[test]
    fn keyboard_focus_paints_a_rounded_fill_and_no_ring() {
        let focus_fill = panel_theme::palette(true).focus_fill;
        for key in [
            nav_key(Section::General),
            row_key(Section::General, "idioma"),
        ] {
            let mut runtime =
                Runtime::new(Settings::default(), view, WINDOW_SIZE, Env::new(true, 1.0));
            runtime.frame(0.0);
            runtime.frame(0.0);
            let instances_before = runtime.instances.len();

            let target = key.clone();
            runtime.update(move |_, tx| tx.focus(target.clone(), true));
            runtime.frame(0.0);

            let (rect, radius) = {
                let elements = runtime.elements();
                let item = element(&elements, &key);
                assert!(item.focused, "{key} no recibió el foco");
                assert!(item.focus_visible, "{key} no es foco de teclado");
                // Rune marca la visibilidad de `focus_fill` en `hover` (igual
                // que `focus_highlight`); no es un hover real del puntero.
                assert_eq!(item.hover, 1.0, "{key} no pinta el relleno de foco");
                assert_eq!(item.border_color, None, "{key} tiene borde con el foco");
                (item.rect, item.radius)
            };
            assert!(
                (radius - 7.0).abs() < 1e-4,
                "{key}: el relleno debe ser redondeado a 7 pt, mide {radius}"
            );

            // Un anillo de foco sería una instancia de borde pegada a la fila.
            // (El relleno puede añadir una instancia si la fila no tenía fondo.)
            assert!(
                runtime.instances.len() <= instances_before + 1,
                "{key}: el foco añadió más de un relleno"
            );
            let ring_like = |i: &rune::render::Instance| {
                i.params[0] > 0.0
                    && i.border[3] > 0.0
                    && i.rect[0] <= rect[0] + 0.5
                    && i.rect[1] <= rect[1] + 0.5
                    && i.rect[0] + i.rect[2] >= rect[0] + rect[2] - 0.5
                    && i.rect[1] + i.rect[3] >= rect[1] + rect[3] - 0.5
                    && i.rect[2] <= rect[2] + 8.0
                    && i.rect[3] <= rect[3] + 8.0
            };
            assert!(
                !runtime.instances.iter().any(ring_like),
                "{key}: hay un contorno pintado alrededor de la fila"
            );

            let painted = runtime
                .instances
                .iter()
                .find(|i| same_rect(i.rect, rect) && i.fill[3] > 0.5)
                .unwrap_or_else(|| panic!("{key}: la fila enfocada no pinta relleno"));
            assert_eq!(
                (painted.params[0], painted.border[3]),
                (0.0, 0.0),
                "{key}: el relleno de foco no debe llevar borde"
            );
            let expected = presented(focus_fill, runtime.srgb_blend());
            for (channel, got) in painted.fill[..3].iter().enumerate() {
                let want = expected[channel];
                assert!(
                    (got - want).abs() < 1e-3,
                    "{key}: canal {channel} del relleno = {got}, esperado {want}"
                );
            }
        }
    }

    /// Decisión del usuario: el foco de teclado se ve exactamente igual que la
    /// fila seleccionada. Comparten la misma píldora suave y los mismos colores
    /// en ambos temas; ya no hay un segundo estilo de foco más oscuro.
    #[test]
    fn focus_and_selection_share_the_same_pill_in_both_themes() {
        for dark in [true, false] {
            let palette = Look::for_theme(dark, 1.0).palette;
            assert_eq!(
                focused_fill(palette),
                palette.focus_fill,
                "el relleno del foco debe ser la píldora compartida dark={dark}"
            );
            assert_eq!(
                active_nav_fill(palette),
                palette.focus_fill,
                "la selección debe usar la misma píldora que el foco dark={dark}"
            );
            assert_eq!(
                palette.focus_text, palette.text,
                "el texto del foco debe ser el de la fila seleccionada dark={dark}"
            );
        }
    }

    /// La píldora de foco es opaca y tapa el fondo de la fila: el texto y los
    /// iconos que quedan encima deben cumplir contra ella (FULL-19-01), no solo
    /// el relleno contra las superficies.
    #[test]
    fn focused_row_text_contrasts_on_the_focus_fill_in_both_themes() {
        fn luminance(c: Color) -> f32 {
            0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
        }
        fn contrast(a: Color, b: Color) -> f32 {
            let (la, lb) = (luminance(a), luminance(b));
            let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
            (hi + 0.05) / (lo + 0.05)
        }

        /// Enfoca `id` en `section` y mide todo texto e icono pintado dentro de
        /// la fila contra la píldora de foco.
        fn measure(dark: bool, section: Section, status: RuntimeStatus, id: &str) {
            // La paleta sale del tema guardado, no del tema del SO inyectado.
            let prefs = Preferences {
                theme: if dark { Theme::Dark } else { Theme::Light },
                ..Preferences::default()
            };
            let mut settings = Settings::with_preferences(prefs, Arc::new(|_: SettingsAction| {}));
            settings.select(section);
            settings.set_status(status);
            let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(dark, 1.0));
            runtime.frame(0.0);
            runtime.frame(0.0);
            let key = row_key(section, id);
            let target = key.clone();
            runtime.update(move |_, tx| tx.focus(target, true));
            runtime.frame(0.0);

            let elements = runtime.elements();
            let row = element(&elements, &key);
            assert!(row.focused, "{id}: la fila no recibió el foco dark={dark}");
            assert_eq!(
                row.hover, 1.0,
                "{id}: la píldora de foco no se pintó dark={dark}"
            );
            let fill = Look::for_theme(dark, 1.0).palette.focus_fill;
            let prefix = format!("{}/", row.path);

            let mut texts = 0;
            let mut icons = 0;
            for child in elements
                .iter()
                .filter(|child| child.path.starts_with(&prefix))
            {
                let Some(color) = child.text_color else {
                    continue;
                };
                // Un botón de tono sólido lleva su propio relleno opaco, que tapa
                // la píldora: su etiqueta se mide contra él.
                let own = elements
                    .iter()
                    .filter(|parent| {
                        parent.path.starts_with(&prefix)
                            && child.path.starts_with(&format!("{}/", parent.path))
                            && parent.fill.a >= 1.0
                    })
                    .max_by_key(|parent| parent.path.len());
                let ratio = contrast(color, own.map_or(fill, |parent| parent.fill));
                if child.text.is_some() {
                    assert!(
                        ratio >= 4.5,
                        "{id}: texto sobre la píldora dark={dark}: {ratio:.3} ({:?})",
                        child.text
                    );
                    texts += 1;
                } else {
                    // Los iconos enfocados van en acento (misma píldora que la
                    // selección); el mínimo no textual se mide en panel_theme.
                    icons += 1;
                }
            }
            assert!(texts > 0, "{id}: sin texto medido dark={dark}");
            assert!(icons > 0, "{id}: sin iconos medidos dark={dark}");
        }

        for dark in [true, false] {
            // Etiqueta, icono y valor de una fila normal...
            measure(dark, Section::General, RuntimeStatus::default(), "idioma");
            // ...y la pista secundaria de una fila con descripción visible.
            measure(
                dark,
                Section::Historial,
                RuntimeStatus {
                    history_entries: 3,
                    history_has_preview: true,
                    ..RuntimeStatus::default()
                },
                "confirmar",
            );
        }
    }

    /// Firma visual del árbol: ruta y relleno de cada elemento, en orden.
    fn fills_of(settings: Settings, system_dark: bool) -> Vec<(String, Color)> {
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(system_dark, 1.0));
        runtime.frame(0.0);
        runtime
            .elements()
            .into_iter()
            .map(|element| (element.path, element.fill))
            .collect()
    }

    #[test]
    fn system_theme_paints_from_the_injected_os_value() {
        for system_dark in [false, true] {
            let explicit = fills_of(
                settings_with(
                    true,
                    if system_dark {
                        Theme::Dark
                    } else {
                        Theme::Light
                    },
                ),
                system_dark,
            );
            let system = fills_of(settings_with(true, Theme::System), system_dark);
            assert_eq!(
                system, explicit,
                "Sistema con system_dark={system_dark} no usa la paleta del tema correspondiente"
            );
            let opposite = fills_of(
                settings_with(
                    true,
                    if system_dark {
                        Theme::Light
                    } else {
                        Theme::Dark
                    },
                ),
                !system_dark,
            );
            assert_ne!(
                system, opposite,
                "las dos paletas deben distinguirse con system_dark={system_dark}"
            );
        }
    }

    /// Cambiar el tema desde Ajustes repinta el mismo runtime, sin recrearlo.
    #[test]
    fn changing_the_theme_repaints_the_same_runtime() {
        let mut runtime = Runtime::new(
            settings_with(true, Theme::Dark),
            view,
            WINDOW_SIZE,
            Env::new(true, 1.0),
        );
        runtime.frame(0.0);
        let dark: Vec<(String, Color)> = runtime
            .elements()
            .into_iter()
            .map(|element| (element.path, element.fill))
            .collect();

        runtime.update(|s, _| s.dispatch(SettingsAction::SetTheme(Theme::Light)));
        // Las transiciones (motion::SNAP) se asientan antes de comparar.
        runtime.settle_all();
        runtime.frame(0.0);
        runtime.frame(0.0);
        let light: Vec<(String, Color)> = runtime
            .elements()
            .into_iter()
            .map(|element| (element.path, element.fill))
            .collect();

        assert_ne!(dark, light, "el cambio de tema no repintó el árbol");
        assert_eq!(
            light,
            fills_of(settings_with(true, Theme::Light), true),
            "sin reiniciar, el árbol debe ser el del tema claro"
        );
    }
}
