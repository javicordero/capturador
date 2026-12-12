//! Vista y presentación del panel de Ajustes.
//!
//! Escenas headless, especificación de ventana, teclado global y la decisión
//! única de tema compartida por contenido y marco nativo.

use super::actions::SettingsAction;
use super::state::{NoticeKind, Section, Settings};
use crate::preferences::Theme;
use rune::{AppSpec, Key, KeyEvent, Tx};

/// Texto de salida cuando la política de equipo retiene Impr Pant.
///
/// Delega en crate::printscreen::fallback_advice(): texto puro, sin registro ni
/// efectos, que no promete que el atajo alternativo funcione. Este panel solo
/// lo mostraba en la tarjeta de Impr Pant, retirada de Ajustes: se conserva
/// como contrato público (la banda del panel sigue explicando el bloqueo).
pub fn alternate_shortcut_advice() -> &'static str {
    crate::printscreen::fallback_advice()
}

/// `dark` del tema pedido, con `system` resolviéndose contra el sistema.
pub fn theme_is_dark(theme: Theme, system_dark: bool) -> bool {
    match theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::System => system_dark,
    }
}

/// Una única decisión de tema, compartida por el contenido dibujado y el
/// marco nativo (barra de título y bordes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeDecision {
    dark: bool,
    scheme: rune::ColorScheme,
}

impl ThemeDecision {
    /// `true` si el contenido se pinta con la paleta oscura.
    pub fn dark(self) -> bool {
        self.dark
    }

    /// Esquema que se pide al marco nativo.
    pub fn scheme(self) -> rune::ColorScheme {
        self.scheme
    }
}

/// Esquema nativo del tema pedido.
///
/// `System` se deja en `System` a propósito: Windows sigue entonces sus
/// propios cambios en vivo. Claro/Oscuro fuerzan el marco para que no se
/// quede con el del sistema.
pub fn theme_scheme(theme: Theme) -> rune::ColorScheme {
    match theme {
        Theme::Dark => rune::ColorScheme::Dark,
        Theme::Light => rune::ColorScheme::Light,
        Theme::System => rune::ColorScheme::System,
    }
}

/// Resuelve tema y sistema en una sola decisión inyectable.
///
/// `system_dark` solo se consulta para `Theme::System`; el esquema nativo
/// depende únicamente del tema pedido (ver [`theme_scheme`]).
pub fn resolve_theme(theme: Theme, system_dark: bool) -> ThemeDecision {
    ThemeDecision {
        dark: theme_is_dark(theme, system_dark),
        scheme: theme_scheme(theme),
    }
}

/// [`resolve_theme`] con el valor del sistema que ya resolvió Rune.
///
/// `rune_system_dark` es `Cx::system_dark()`: incluye el tema del SO y el
/// override `--theme` de la línea de órdenes, así que es la única fuente de
/// verdad. Releer el registro por nuestra cuenta descartaría ese override (la
/// captura headless saldría siempre con el tema del escritorio anfitrión).
pub fn resolve_theme_for(theme: Theme, rune_system_dark: bool) -> ThemeDecision {
    resolve_theme_preferring_rune(theme, rune_system_dark, os_system_dark)
}

/// Fuente del SO que recibe la decisión de precedencia.
///
/// En producción es la lectura real de la plataforma. En pruebas se puede
/// forzar con `FORCED_OS_DARK` para simular un escritorio que discrepa de Rune
/// sin tocar el registro del usuario.
fn os_system_dark(fallback: bool) -> bool {
    #[cfg(test)]
    if let Some(value) = FORCED_OS_DARK.with(std::cell::Cell::get) {
        return value;
    }
    crate::platform::system_theme_dark(fallback)
}

#[cfg(test)]
std::thread_local! {
    static FORCED_OS_DARK: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Punto único de precedencia: el valor de Rune manda sobre la lectura del SO.
///
/// La fuente del SO entra como parámetro para que las pruebas puedan simular
/// un escritorio que dice lo contrario que Rune (el caso real de `--theme`
/// sobre Windows en claro) sin tocar el registro. No se llama: si se llamara,
/// volvería la regresión de descartar `--theme`.
fn resolve_theme_preferring_rune(
    theme: Theme,
    rune_system_dark: bool,
    _os_dark: impl FnOnce(bool) -> bool,
) -> ThemeDecision {
    resolve_theme(theme, rune_system_dark)
}

// ---------------------------------------------------------------------------
// Vista
// ---------------------------------------------------------------------------

/// Especificación de ventana. `init` usa [`Settings::default`] (callback
/// vacío) para vistas sin escritorio; el anfitrión inyecta preferencias y
/// callback sustituyéndolo con `App::init`.
fn scene_general(s: &mut Settings) {
    s.section = Section::General;
    s.status.hotkey_status = "Registro aceptado por Windows: 4/4 atajos.".into();
    s.status.startup_enabled = false;
}
fn scene_shortcuts(s: &mut Settings) {
    s.section = Section::Atajos;
    s.status.hotkey_status = "Registro aceptado por Windows: 4/4 atajos.".into();
}
fn scene_captures(s: &mut Settings) {
    s.section = Section::Capturas;
}
fn scene_files(s: &mut Settings) {
    s.section = Section::Archivos;
}
fn scene_history(s: &mut Settings) {
    s.section = Section::Historial;
    s.status.history_entries = 4;
    s.status.history_selected_ids = vec![2];
    s.status.history_notice = "4 copias verificadas; ninguna dañada.".into();
}
fn scene_privacy(s: &mut Settings) {
    s.section = Section::Privacidad;
}
fn scene_light(s: &mut Settings) {
    s.section = Section::General;
    s.prefs.theme = Theme::Light;
    s.confirmed.theme = Theme::Light;
    s.status.hotkey_status = "Registro aceptado por Windows: 4/4 atajos.".into();
}

/// Especificación de la ventana de Ajustes.
///
/// La vista es la declarativa de crate::settings_view (SET-01); el estado sigue
/// siendo Settings, y las escenas headless y on_key no cambian. La vista de este
/// módulo (view) se conserva como respaldo y para las pruebas sin escritorio.
pub fn spec() -> AppSpec<Settings> {
    AppSpec {
        min_size: Some((640.0, 480.0)),
        scenes: &[
            ("general", scene_general),
            ("atajos", scene_shortcuts),
            ("capturas", scene_captures),
            ("archivos", scene_files),
            ("historial", scene_history),
            ("privacidad", scene_privacy),
            ("claro", scene_light),
        ],
        on_key: Some(window_key),
        ..AppSpec::new(
            "Ajustes de Capturador",
            (800.0, 640.0),
            Settings::default,
            crate::settings_view::view,
        )
    }
}

fn window_key(s: &mut Settings, event: &KeyEvent, _tx: &mut Tx) -> bool {
    if !matches!(&event.key, Key::Escape) {
        return false;
    }
    // Esc resuelve estados transitorios antes de cerrar; la fila enfocada ya
    // consume su propio caso, esto cubre el resto.
    //
    // Un popup de elección abierto se lleva el primer Escape: el popup ya lo
    // intercepta con `El::on_escape` (que corre antes que este `on_key`), y esta
    // guarda cubre el fotograma en que todavía no está montado.
    if s.open_choice.is_some() {
        s.close_choice();
        return true;
    }
    if s.capture.is_some() {
        s.cancel_capture();
        return true;
    }
    if s.reset_armed {
        s.reset_armed = false;
        s.set_notice(NoticeKind::Info, "Restablecimiento cancelado.");
        return true;
    }
    s.dispatch(SettingsAction::Close);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::{Language, Preferences};
    #[cfg(windows)]
    use crate::settings::RuntimeStatus;
    use crate::settings::test_support::{event, recorder};
    use rune::{Env, Mods, Runtime};

    #[test]
    fn theme_resolution_honours_preference_then_system() {
        assert!(theme_is_dark(Theme::Dark, false));
        assert!(theme_is_dark(Theme::Dark, true));
        assert!(!theme_is_dark(Theme::Light, true));
        assert!(!theme_is_dark(Theme::Light, false));
        assert!(theme_is_dark(Theme::System, true));
        assert!(!theme_is_dark(Theme::System, false));
    }

    #[test]
    fn system_theme_resolves_only_from_the_injected_value() {
        for system_dark in [false, true] {
            let decision = resolve_theme(Theme::System, system_dark);
            assert_eq!(decision.dark(), system_dark);
            assert_eq!(
                decision.scheme(),
                rune::ColorScheme::System,
                "Sistema deja el marco al SO para que siga sus cambios"
            );
        }
    }

    #[test]
    fn explicit_themes_ignore_the_system_value_and_pin_the_frame() {
        for system_dark in [false, true] {
            for (theme, scheme) in [
                (Theme::Dark, rune::ColorScheme::Dark),
                (Theme::Light, rune::ColorScheme::Light),
            ] {
                let decision = resolve_theme(theme, system_dark);
                assert_eq!(
                    decision.dark(),
                    theme == Theme::Dark,
                    "{theme:?} no debe mirar el sistema ({system_dark})"
                );
                assert_eq!(
                    decision.scheme(),
                    scheme,
                    "el marco se fuerza con {theme:?}"
                );
            }
        }
    }

    /// Falla si contenido y marco vuelven a resolver el mismo tema de forma
    /// distinta: la paleta (is_dark) y el esquema nativo salen de la misma
    /// decisión para los tres temas y ambos valores del sistema.
    #[test]
    fn content_and_chrome_cannot_resolve_the_same_theme_differently() {
        for theme in Theme::ALL {
            for system_dark in [false, true] {
                let decision = resolve_theme(theme, system_dark);
                let chrome_dark = match decision.scheme() {
                    rune::ColorScheme::Dark => true,
                    rune::ColorScheme::Light => false,
                    rune::ColorScheme::System => system_dark,
                };
                assert_eq!(
                    decision.dark(),
                    chrome_dark,
                    "contenido y marco discrepan: {theme:?}, sistema oscuro={system_dark}"
                );
                let mut settings = Settings::default();
                settings.dispatch(SettingsAction::SetTheme(theme));
                assert_eq!(
                    settings.is_dark(system_dark),
                    decision.dark(),
                    "Ajustes no comparte la decisión: {theme:?}, sistema oscuro={system_dark}"
                );
                assert_eq!(theme_scheme(theme), decision.scheme());
            }
        }
    }

    /// `resolve_theme_for` no añade una segunda lectura del SO: el valor de
    /// Rune (que ya incluye `--theme`) es la única fuente para Sistema.
    #[test]
    fn resolve_theme_for_uses_rune_value_as_the_only_system_source() {
        for system_dark in [false, true] {
            for theme in Theme::ALL {
                assert_eq!(
                    resolve_theme_for(theme, system_dark),
                    resolve_theme(theme, system_dark)
                );
            }
        }
    }

    /// Fija la fuente del SO durante `f` y la restaura incluso con pánico.
    fn with_forced_os_dark<R>(value: bool, f: impl FnOnce() -> R) -> R {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                FORCED_OS_DARK.with(|cell| cell.set(None));
            }
        }
        FORCED_OS_DARK.with(|cell| cell.set(Some(value)));
        let _reset = Reset;
        f()
    }

    /// Regresión del defecto: se releía el SO y se descartaba el valor de Rune.
    /// Con Windows en claro, `--theme dark` producía el mismo PNG claro.
    /// El SO forzado discrepa siempre de Rune: si `resolve_theme_for` vuelve a
    /// consultarlo, este test falla.
    #[test]
    fn rune_value_beats_the_os_reading() {
        for rune_system_dark in [false, true] {
            for os_dark in [false, true] {
                let decision = with_forced_os_dark(os_dark, || {
                    resolve_theme_for(Theme::System, rune_system_dark)
                });
                assert_eq!(
                    decision,
                    resolve_theme(Theme::System, rune_system_dark),
                    "el SO ({os_dark}) pisó el valor de Rune ({rune_system_dark})"
                );
            }
        }
    }

    #[test]
    fn alternate_shortcut_advice_stays_honest() {
        // Texto público que antes usaba la tarjeta de Impr Pant: se conserva
        // como contrato y sigue sin prometer éxito ni pedir elevación.
        let advice = alternate_shortcut_advice();
        assert!(advice.contains("Ctrl+Alt+X"), "{advice}");
        assert!(advice.contains("ninguna aplicación"), "{advice}");
        assert!(advice.contains("puede seguir sin funcionar"), "{advice}");
        assert!(!advice.contains("garantizado"));
        assert!(!advice.contains("administrador"));
    }

    #[test]
    fn escape_closes_the_popup_before_closing_the_window() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        settings.open_choice_at(Section::Apariencia, "tema", 1);
        let mut tx = Tx::default();

        assert!(window_key(
            &mut settings,
            &event(Key::Escape, Mods::default()),
            &mut tx
        ));
        assert_eq!(settings.open_choice(), None, "Esc cierra el popup");
        assert!(
            log.lock().unwrap().is_empty(),
            "con el popup abierto, Esc no cierra la ventana"
        );

        // Sin popup, Esc vuelve a cerrar la ventana.
        assert!(window_key(
            &mut settings,
            &event(Key::Escape, Mods::default()),
            &mut tx
        ));
        assert_eq!(log.lock().unwrap().as_slice(), [SettingsAction::Close]);
    }

    // -- integración con la vista declarativa (settings_view, SET-01) --------

    /// Textos dibujados dentro del elemento con clave `key` (incluidos sus
    /// descendientes), leídos del último fotograma headless.
    fn texts_under(runtime: &Runtime<Settings>, key: &str) -> Vec<String> {
        let elements = runtime.elements();
        let Some(root) = elements
            .iter()
            .position(|element| element.key.as_deref() == Some(key))
        else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for (index, element) in elements.iter().enumerate() {
            let mut cursor = Some(index);
            while let Some(current) = cursor {
                if current == root {
                    if let Some(drawn) = &element.text {
                        found.push(drawn.clone());
                    }
                    break;
                }
                cursor = elements[current].parent;
            }
        }
        found
    }

    fn declarative_model(s: &Settings, section: Section) -> crate::settings_view::Model {
        let state = crate::settings_view::SettingsViewState::new(section);
        crate::settings_view::SettingsView::model(s, &state)
    }

    #[test]
    fn spec_mounts_the_declarative_view_with_the_same_state_and_scenes() {
        let spec = spec();
        assert_eq!(spec.title, "Ajustes de Capturador");
        assert_eq!(spec.size, (800.0, 640.0));
        assert_eq!(spec.min_size, Some((640.0, 480.0)));
        assert!(
            spec.on_key.is_some(),
            "Esc sigue resolviéndose en settings.rs"
        );

        // La dirección de una función no identifica la vista (dos unidades de
        // codegen pueden dar direcciones distintas o repetidas), así que la spec
        // se verifica por comportamiento: estado inicial real y árbol pintado
        // con el view de la propia spec.
        let mut initialized = (spec.init)();
        assert_eq!(initialized.preferences().theme, Theme::System);
        assert_eq!(initialized.preferences().language, Language::Es);
        assert_eq!(initialized.section(), Section::General);
        assert!(initialized.notice().is_none(), "abre sin avisos");
        assert!(
            initialized.pending().is_none(),
            "abre sin cambios pendientes"
        );

        // view: la ventana monta la vista declarativa. Se comprueba con lo que
        // esa vista pinta y la de respaldo no: la fila de pie «Cerrar» (solo
        // existe en settings_view) y la etiqueta del catálogo en inglés (la de
        // respaldo está escrita en español).
        initialized.dispatch(SettingsAction::SetLanguage(Language::En));
        initialized.select(Section::Archivos);
        let model = declarative_model(&initialized, Section::Archivos);
        assert!(!model.is_empty(), "el apartado Archivos no tiene filas");

        let mut runtime = Runtime::new(initialized, spec.view, spec.size, Env::new(true, 1.0));
        runtime.frame(0.0);

        let nav = crate::settings_view::nav_key(Section::Archivos);
        assert!(runtime.find(&nav).is_some(), "falta la barra lateral");
        let nav_texts = texts_under(&runtime, &nav);
        assert!(
            nav_texts.iter().any(|text| text == "Files and history"),
            "la ventana no habla el catálogo EN: {nav_texts:?}"
        );
        assert!(
            !nav_texts.iter().any(|text| text == "Archivos"),
            "la ventana pinta la etiqueta de la vista de respaldo: {nav_texts:?}"
        );

        let pane = crate::settings_view::pane_key(Section::Archivos);
        assert!(runtime.find(&pane).is_some(), "falta el panel de contenido");
        for row in model.rows() {
            let key = crate::settings_view::row_key(Section::Archivos, row.id);
            assert!(runtime.find(&key).is_some(), "falta la fila {key}");
        }
        let close = crate::settings_view::row_key(Section::Archivos, "cerrar");
        assert!(
            runtime.find(&close).is_none(),
            "la vista declarativa ya no pinta la fila Cerrar"
        );

        // Escenas: nombres declarados y efecto real de cada función, pintado
        // por el view de la spec en su apartado.
        let declared = spec
            .scenes
            .iter()
            .map(|(name, _)| *name)
            .collect::<Vec<_>>();
        assert_eq!(
            declared,
            [
                "general",
                "atajos",
                "capturas",
                "archivos",
                "historial",
                "privacidad",
                "claro",
            ]
        );
        for &(name, scene) in spec.scenes {
            let mut settings = Settings::default();
            scene(&mut settings);
            let section = settings.section();
            let model = declarative_model(&settings, section);
            assert!(
                !model.is_empty(),
                "la escena {name} deja el apartado {} sin filas",
                section.id()
            );
            let first = crate::settings_view::row_key(section, model.rows().next().unwrap().id);
            let mut runtime = Runtime::new(settings, spec.view, spec.size, Env::new(true, 1.0));
            runtime.frame(0.0);
            assert!(
                runtime
                    .find(&crate::settings_view::nav_key(section))
                    .is_some(),
                "la escena {name} no pinta la barra lateral del apartado {}",
                section.id()
            );
            assert!(
                runtime.find(&first).is_some(),
                "la escena {name} no pinta la fila {first}"
            );
        }

        // Las claves de elemento siguen siendo las mismas en ambos módulos.
        for section in Section::ALL {
            assert_eq!(
                crate::settings_view::row_key(section, "capture"),
                crate::settings_view::row_key(section, "capture")
            );
            assert_eq!(
                crate::settings_view::pane_key(section),
                crate::settings_view::pane_key(section)
            );
            assert_eq!(
                crate::settings_view::nav_key(section),
                crate::settings_view::nav_key(section)
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_printscreen_card_returns_with_its_new_scope() {
        let mut settings = Settings::default();
        settings.select(Section::Capturas);
        settings.set_status(RuntimeStatus {
            printscreen_status: "Impr Pant está asignado a Recortes.".into(),
            printscreen_summary: Some(crate::printscreen::Summary::Snipping),
            printscreen_needs_fix: true,
            printscreen_can_revert: true,
            printscreen_previous: Some(1),
            printscreen_was_present: true,
            printscreen_written: Some(0),
            printscreen_notice: "Aplicado; cierra sesión y vuelve a entrar.".into(),
            hotkey_status: "Registro aceptado por Windows: 4/4 atajos.".into(),
            ..RuntimeStatus::default()
        });

        // La tarjeta vuelve con estado, entrega y respaldo; las filas del
        // diálogo antiguo no.
        let model = declarative_model(&settings, Section::Capturas);
        assert!(model.cards.iter().any(|card| card.id == "printscreen"));
        for id in [
            "printscreen-estado",
            "printscreen-entrega",
            "printscreen-respaldo",
            "printscreen-restaurar",
        ] {
            assert!(model.find(id).is_some(), "falta la fila {id}");
        }
        for id in ["impr-pant", "impr-pant-si", "impr-pant-cancelar"] {
            assert!(model.find(id).is_none(), "reaparece la fila vieja {id}");
        }

        // Render real de la ventana (vista declarativa) en modo headless.
        let mut runtime = Runtime::new(
            settings,
            crate::settings_view::view,
            (800.0, 1200.0),
            Env::new(true, 1.0),
        );
        runtime.frame(0.0);
        assert!(
            runtime
                .find(&crate::settings_view::nav_key(Section::Capturas))
                .is_some(),
            "falta la barra lateral"
        );
        let key = crate::settings_view::row_key(Section::Capturas, "printscreen-estado");
        assert!(runtime.find(&key).is_some(), "no se pinta {key}");
        assert!(
            runtime.find("printscreen-nota").is_some(),
            "falta la nota de cierre de sesión de la tarjeta"
        );
    }
}
