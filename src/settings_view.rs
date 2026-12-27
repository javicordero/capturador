//! Ventana de Ajustes — rediseño visual compacto, al estilo de la app «Hex».
//!
//! Barra lateral de apartados (icono + etiqueta + estado activo sutil) y
//! contenido en tarjetas con título, separadores de un píxel y aire. Cada fila
//! ocupa **una línea**: icono y etiqueta a la izquierda, estado o control a la
//! derecha, y una descripción opcional de una sola línea en gris (64 caracteres
//! como máximo, sin vocabulario técnico). Menos texto, jerarquía tipográfica y
//! un control por fila.
//!
//! # Qué es y qué no es
//!
//! Este módulo es **vista + modelo declarativo**. No persiste preferencias, no
//! abre ventanas, no registra atajos con Windows, no toca el registro y no
//! escribe archivos. Toda acción sale como [`SettingsAction`] por
//! [`crate::settings::Settings::dispatch`] (o como [`RowAction::Select`] /
//! [`RowAction::BeginHotkey`], que ya resuelve el estado de
//! [`crate::settings::Settings`]). Quién aplica, valida y revierte es el
//! anfitrión, igual que con la vista anterior de `settings.rs`.
//!
//! # API
//!
//! - [`SettingsView::model`] construye el modelo declarativo puro a partir de
//!   [`Settings`] y [`SettingsViewState`]: apartado, tarjetas, filas y aviso.
//! - [`SettingsView::row_at`] / [`SettingsView::activate`] /
//!   [`SettingsView::step`] resuelven la fila `i` sin duplicar la lógica de
//!   activación: devuelven el [`RowAction`] ya concreto.
//! - [`apply`] ejecuta ese [`RowAction`] sobre [`Settings`] (mismo camino que
//!   los botones de la vista; sirve para el anfitrión y para pruebas).
//! - [`SettingsView::render`] es la función pura que produce el árbol [`El`]
//!   del modelo; [`view`] es la vista Rune que encaja en `AppSpec<Settings>`.
//!
//! # Integración (la hace el hub)
//!
//! 1. `mod settings_view;` en `main.rs` (junto a `settings`).
//! 2. En `settings::spec()`, sustituir la vista por [`view`]:
//!    `AppSpec::new("Ajustes de Capturador", (800.0, 640.0), Settings::default, settings_view::view)`.
//!    El estado sigue siendo [`crate::settings::Settings`]; no se toca `ui.rs`
//!    ni el callback `OnAction`.
//!
//! # Decisiones de presentación
//!
//! - **DPI**: Rune maqueta en puntos y ya escala por monitor; la vista compone
//!   con [`Metrics::new`] a 1.0. La escala del entorno solo se usa para que los
//!   separadores midan **un píxel físico** ([`Look::in_points`]).
//! - **Tokens**: todo el color y el espaciado salen de [`crate::panel_theme`]
//!   (paletas oscura y clara, [`Palette`], [`Metrics`]); no hay literales de
//!   color en la vista salvo `Color::TRANSPARENT`.
//! - **Texto**: [`crate::settings_texts`] es la fuente por defecto (ES/EN según
//!   [`Lang`]): la etiqueta va en la fila, el `hint` (≤ 64) debajo en gris y el
//!   `detail` técnico solo en el tooltip. [`TextProvider`] permite sobrescribir
//!   etiquetas; si nada resuelve, se usa el español de respaldo y nunca se
//!   pinta la clave.
//! - **Teclado**: cada fila enfocable recibe ↑/↓ (fila anterior/siguiente),
//!   Enter/Espacio (activar), Esc (cancelar la captura de atajo). Una elección
//!   no cambia con ←/→: se abre con Enter o un clic y, con el popup abierto,
//!   ↑/↓ mueven el resaltado (con vuelta), Enter lo confirma y Esc lo cierra.
//!   La barra lateral usa ↑/↓/Inicio/Fin. Tab lo resuelve Rune con
//!   `focusable` + `tab_into_view`.
//!
//! # Controles soportados
//!
//! [`Control`] cubre los controles de `settings.rs`: interruptor, elección,
//! chevron, botón, valor estático, atajo y campo de texto. El campo de texto se
//! Enter o perder el foco lo confirman con validación y vista previa. No hay
//! deslizadores.
//!
//! # Estructura del módulo
//!
//! Este archivo es la raíz del módulo: conserva la documentación, la vista Rune
//! ([`view`]) y la API pública re-exportada. La implementación vive en
//! submódulos cohesivos de `settings_view/`:
//!
//! - `model`: modelo declarativo (iconos, filas, tarjetas, controles, acciones).
//! - `state`: estado mínimo de la vista y resolución de textos.
//! - `look`: tokens de presentación (tipografía, medidas, paleta y foco).
//! - `keys`: claves estables de los elementos.
//! - `texts`: etiquetas, opciones y traducción de estados del anfitrión.
//! - `general`: tarjetas del apartado General.
//! - `captures`: atajos de captura y combinaciones.
//! - `printscreen`: tarjeta y textos de Impr Pant.
//! - `archive`: retención y limpieza del historial.
//! - `api`: espacio de nombres [`SettingsView`] y despacho de acciones.
//! - `popup`: desplegable de elección.
//! - `render`: barra lateral y contenido en tarjetas.
//! - `rows`: pintado de una fila y su teclado.
//! - `control`: control del extremo derecho y presupuesto de ancho.
//! - `test_support`: ayudas compartidas por las pruebas (solo en pruebas).

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "modelo declarativo de Ajustes ejercitado por las pruebas; la ventana usa un subconjunto"
    )
)]
// La API pública se cablea por partes desde `ui.rs`; igual que en `icons.rs`,
// no se fuerza a la vista a usar cada dato del modelo declarativo.

mod actions;
mod api;
mod archive;
mod captures;
mod control;
mod general;
mod hotkey_status;
mod keys;
mod look;
mod model;
mod popup;
mod printscreen;
mod render;
mod rows;
mod state;
mod texts;

#[cfg(test)]
mod test_support;

// API pública del módulo. La consumen `ui.rs`, `settings.rs` y las pruebas:
// por eso puede quedarse sin uso en una compilación concreta.
#[allow(unused_imports)]
pub use actions::{ActionClass, action_class};
#[allow(unused_imports)]
pub use api::{SettingsView, apply};
#[allow(unused_imports)]
pub use keys::{nav_key, pane_key, row_key};
#[allow(unused_imports)]
pub use look::{
    CONTROL_WIDTH, Look, MAX_DESCRIPTION_CHARS, MIN_LABEL_WIDTH, STATIC_VALUE_WIDTH, WINDOW_SIZE,
};
#[allow(unused_imports)]
pub use model::{Card, ChoiceItem, Control, IconRef, Model, Row, RowAction};
#[allow(unused_imports)]
pub use popup::{choice_check_key, choice_item_key, popup_opens_above};
#[allow(unused_imports)]
pub use state::{RowText, SettingsViewState, TextProvider, lang_from};

use crate::settings::Settings;
use rune::{Cursor, Cx, El};

/// Vista Rune de la ventana de Ajustes.
///
/// Es la vista que monta `settings::spec()`; recibe el mismo `Settings` que el
/// resto del módulo.
pub fn view(s: &Settings, cx: &mut Cx<Settings>) -> El {
    let dark = s.is_dark(cx.system_dark());
    let look = Look::in_points(dark, cx.env().scale);
    let state = SettingsViewState::new(s.section())
        .with_language(lang_from(s.preferences().language))
        .with_open_choice(s.open_choice());

    cx.foreground(look.palette.text);
    cx.caption_color(look.palette.text);
    cx.press_cursor(Cursor::Pointer);
    // El foco de teclado se muestra con relleno (`El::focus_fill`), no con
    // contorno: no se fija un anillo por defecto. Cada control enfocable llama
    // a `El::no_focus_ring` para no heredar el anillo del sistema.
    cx.tab_into_view();

    let chrome = cx.chrome_insets();
    let title = state.text_of("settings.window.title", "Ajustes").label;
    let bar_look = rune_settings::Look {
        family: rune::Family::Sans,
        background: look.palette.window_opaque,
        surface: look.palette.card_fill,
        text: look.palette.text,
        muted: look.palette.text_secondary,
        accent: look.palette.accent,
        border: look.palette.border,
    };
    rune_settings::wrap_titlebar::<Settings>(
        bar_look,
        chrome,
        rune_settings::show_controls(chrome, cx.is_full_screen()).then(|| cx.is_maximized()),
        &title,
        include_bytes!("assets/tray-32.png"),
        SettingsView::render(s, &state, &look),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::Language;
    use crate::settings::{Section, SettingsAction};
    use rune::{Env, Runtime};

    /// Guardián: el bloque de cuatro consejos del final de «Atajos de teclado»
    /// no vuelve, ni sus textos al catálogo. Los tooltips accesibles de las
    /// filas son otra cosa y se mantienen.
    #[test]
    fn the_hotkey_tips_block_never_comes_back() {
        for language in [Language::Es, Language::En] {
            let mut settings = Settings::default();
            settings.dispatch(SettingsAction::SetLanguage(language));
            settings.select(Section::Capturas);
            let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
            runtime.frame(0.0);
            for element in runtime.elements() {
                let key = element.key.as_deref().unwrap_or("");
                assert!(
                    !key.starts_with("ajustes-atajos-consejos"),
                    "reaparece el bloque de consejos en {language:?}: {key}"
                );
            }
        }
        // Tampoco en el código de producción ni en el catálogo de textos.
        let view_source = include_str!("settings_view.rs");
        let view_production = view_source
            .split("#[cfg(test)]")
            .next()
            .expect("sin sección de implementación");
        assert!(
            !view_production.contains("ajustes-atajos-consejos"),
            "reaparece la clave del bloque de consejos"
        );
        assert!(
            !view_production.contains("tips_block"),
            "reaparece el bloque de consejos"
        );
        let texts_source = include_str!("settings_texts.rs");
        let texts_production = texts_source
            .split("#[cfg(test)]")
            .next()
            .expect("sin sección de implementación");
        assert!(!texts_production.contains("TIPS"), "reaparece TIPS");
        assert!(!texts_production.contains("TipText"), "reaparece TipText");
        assert!(
            !texts_production.contains("tips.hotkeys."),
            "reaparece un consejo del apartado de atajos"
        );
        assert!(
            !texts_production.contains("fn tip("),
            "reaparece la consulta de consejos"
        );
    }
}
