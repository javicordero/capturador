//! Escenas headless y hooks de demo del panel y del HUD.
//!
//! Movido desde `ui.rs` sin cambios de lógica.

use super::*;

fn panel_scene_start(_: &mut State) {}

fn panel_scene_one(s: &mut State) {
    if let Some(capture) = crate::screenshots::sample_batch(1).into_iter().next() {
        s.batch.complete(capture, true);
        s.sync_thumbs();
    }
    s.message = "1 captura lista. Impr Pant sustituye el lote.".into();
}

fn panel_scene_batch(s: &mut State) {
    for capture in crate::screenshots::sample_batch(3) {
        s.batch.complete(capture, true);
    }
    s.sync_thumbs();
    s.message = "3 capturas en el lote. Ctrl+Impr Pant añade; Impr Pant reemplaza.".into();
}

fn panel_scene_selection(s: &mut State) {
    panel_scene_batch(s);
    for capture in s.batch.entries().take(2) {
        s.panel_selected.insert(capture.id);
    }
    s.message = "Dos capturas seleccionadas; las acciones usan la selección.".into();
}

fn panel_scene_session(s: &mut State) {
    if !s.batch.in_session() {
        s.batch.toggle_session();
    }
    panel_scene_batch(s);
    s.message = "Sesión de capturas activa: las nuevas capturas se añaden al lote.".into();
}

fn panel_scene_light(s: &mut State) {
    panel_scene_batch(s);
    s.preferences.theme = Theme::Light;
}

fn panel_scene_modes(s: &mut State) {
    panel_scene_batch(s);
    s.panel_secondary = Some(PanelSecondary::Modes);
}

fn panel_scene_combine(s: &mut State) {
    panel_scene_batch(s);
    s.panel_secondary = Some(PanelSecondary::Combine);
}

const PANEL_SCENES: &[(&str, fn(&mut State))] = &[
    ("vacio", panel_scene_start),
    ("uno", panel_scene_one),
    ("lote", panel_scene_batch),
    ("seleccion", panel_scene_selection),
    ("sesion", panel_scene_session),
    ("claro", panel_scene_light),
    ("modos", panel_scene_modes),
    ("combinar", panel_scene_combine),
];

/// What a screenshot run asks the rest of the app to do. Pure and inert
/// without `CAPTURADOR_DEMO`, so normal use never reaches any of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct DemoHook {
    /// Show the settings window so `PrintWindow` can capture it.
    pub(super) open_settings: bool,
    /// Derive the demo preferences with the light palette.
    pub(super) light_theme: bool,
    /// Seed `auto_hide_panel` so the toggle rows show a known state.
    pub(super) toggles: Option<bool>,
    /// Leave this dropdown open in the settings window.
    pub(super) choice: Option<DemoChoice>,
}

/// Dropdown rows the screenshot run can leave open. Only rows the settings
/// window already renders as a choice; anything else stays inert.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum DemoChoice {
    Tema,
    Idioma,
    RetencionDias,
}

impl DemoChoice {
    /// Unknown names are ignored instead of failing the run.
    pub(super) fn parse(value: &str) -> Option<Self> {
        match value {
            "tema" => Some(Self::Tema),
            "idioma" => Some(Self::Idioma),
            "retencion-dias" => Some(Self::RetencionDias),
            _ => None,
        }
    }

    /// Shows the row's section and opens its popup with the value that `prefs`
    /// holds highlighted, so the capture marks the current option.
    pub(super) fn apply(self, settings: &mut settings::Settings, prefs: &Preferences) {
        let (section, row, selected) = match self {
            Self::Tema => (
                settings::Section::Apariencia,
                "tema",
                match prefs.theme {
                    Theme::Dark => 0,
                    Theme::Light => 1,
                    Theme::System => 2,
                },
            ),
            Self::Idioma => (
                settings::Section::General,
                "idioma",
                match prefs.language {
                    crate::preferences::Language::Es => 0,
                    crate::preferences::Language::En => 1,
                },
            ),
            Self::RetencionDias => {
                const AGES: [Option<u32>; 4] = [None, Some(30), Some(90), Some(365)];
                let age = prefs.history_retention.max_age_days;
                (
                    settings::Section::Archivos,
                    "retencion-dias",
                    AGES.iter().position(|value| *value == age).unwrap_or(0),
                )
            }
        };
        settings.show_section(section);
        settings.open_choice_at(section, row, selected);
    }
}

/// Decides the screenshot hook from the two base environment values alone.
#[cfg(test)]
pub(super) fn demo_hook(demo: Option<&str>, demo_theme: Option<&str>) -> DemoHook {
    demo_hook_with_env(demo, demo_theme, None, None)
}

/// `demo_hook` plus the screenshot-only knobs: `CAPTURADOR_DEMO_TOGGLES`
/// (`on`/`off`) and `CAPTURADOR_DEMO_CHOICE` (`tema`, `idioma`,
/// `retencion-dias`). Unknown values stay inert.
pub(super) fn demo_hook_with_env(
    demo: Option<&str>,
    demo_theme: Option<&str>,
    toggles_env: Option<&str>,
    choice_env: Option<&str>,
) -> DemoHook {
    DemoHook {
        open_settings: demo.is_some(),
        light_theme: matches!(demo_theme, Some("claro" | "light")),
        toggles: match toggles_env {
            Some("on" | "1") => Some(true),
            Some("off" | "0") => Some(false),
            _ => None,
        },
        choice: choice_env.and_then(DemoChoice::parse),
    }
}

/// Reproduce altas separadas y deja que cada tarjeta caduque con el reloj real.
pub(super) fn demo_toast_sequence(panel: AppHandle<State>) {
    if std::env::var("CAPTURADOR_DEMO_TOAST").as_deref() != Ok("stack") {
        return;
    }
    thread::spawn(move || {
        let directory = crate::screenshots::fixture_directory().join("aviso");
        for index in 1..=toast::MAX_VISIBLE as u32 {
            thread::sleep(Duration::from_millis(850));
            if let Ok(path) = crate::screenshots::sample_png(&directory, index) {
                panel.update(move |s, _| {
                    s.show_toast(index.into(), path, SystemTime::now(), (640, 400), true);
                });
            }
        }
    });
}

/// `CAPTURADOR_DEMO_TOAST=1|3` inside a demo run: how many cards the floating
/// toast is seeded with. Without `CAPTURADOR_DEMO` this is always `None`, so
/// normal use never shows a synthetic aviso.
pub(super) fn demo_toast_count() -> Option<u32> {
    std::env::var_os("CAPTURADOR_DEMO")?;
    std::env::var("CAPTURADOR_DEMO_TOAST")
        .ok()?
        .parse::<u32>()
        .ok()
        .filter(|count| (1..=3).contains(count))
}

/// The preferences both the panel and the settings window show during a
/// screenshot run: the loaded copy, with only the demo theme and the demo
/// toggle overridden. Nothing is written: the host keeps `shared_preferences`
/// at the loaded copy until a real action arrives.
pub(super) fn demo_preferences(base: Preferences, hook: DemoHook) -> Preferences {
    let mut prefs = base;
    if hook.light_theme {
        prefs.theme = Theme::Light;
    }
    if let Some(on) = hook.toggles {
        prefs.auto_hide_panel = on;
    }
    prefs
}

/// Applies `CAPTURADOR_DEMO`/`CAPTURADOR_DEMO_THEME`/`CAPTURADOR_DEMO_TOGGLES`
/// (screenshots only). The hook never dispatches `SetStartup`, so a demo run
/// reads the real HKCU startup state and never writes it.
pub(super) fn apply_demo(state: &mut State) {
    let demo = std::env::var("CAPTURADOR_DEMO").ok();
    let demo_theme = std::env::var("CAPTURADOR_DEMO_THEME").ok();
    let toggles_env = std::env::var("CAPTURADOR_DEMO_TOGGLES").ok();
    let hook = demo_hook_with_env(
        demo.as_deref(),
        demo_theme.as_deref(),
        toggles_env.as_deref(),
        None,
    );
    match demo.as_deref() {
        Some("uno") => panel_scene_one(state),
        Some("lote") => panel_scene_batch(state),
        Some("seleccion") => panel_scene_selection(state),
        Some("sesion") => panel_scene_session(state),
        Some("modos") => panel_scene_modes(state),
        Some("combinar") => panel_scene_combine(state),
        _ => {}
    }
    state.preferences = demo_preferences(state.preferences.clone(), hook);
}

/// Initial state used by the app and by the real-capture demo mode.
pub(super) fn panel_state() -> State {
    let mut state = State::default();
    apply_demo(&mut state);
    state
}

fn panel_setup(s: &mut State, waker: rune::Waker) {
    s.thumbs.get_mut().connect(waker);
    s.sync_thumbs();
}

pub fn spec() -> AppSpec<State> {
    AppSpec {
        min_size: Some(PANEL_MIN_SIZE),
        scenes: PANEL_SCENES,
        setup: Some(panel_setup),
        on_key: Some(|s, event, tx| {
            if "ctrl+s"
                .parse::<Chord>()
                .is_ok_and(|key| key.matches_tx(event, tx))
            {
                s.save(tx);
                true
            } else if event.key == rune::Key::Escape && !s.busy {
                s.hide_panel_because(crate::panel_state::Reason::Escape);
                true
            } else {
                false
            }
        }),
        ..AppSpec::new(
            "Capturador",
            PANEL_SIZE,
            panel_state,
            crate::panel_view::view,
        )
    }
}

pub fn hud_spec() -> AppSpec<Hud> {
    fn session(hud: &mut Hud) {
        hud.count = 3;
        hud.shortcut = crate::preferences::DEFAULT_HOTKEY_SESSION_FINISH.into();
        hud.language = crate::preferences::Language::Es;
    }
    fn light(hud: &mut Hud) {
        session(hud);
        hud.theme = crate::preferences::Theme::Light;
    }
    AppSpec {
        min_size: Some(HUD_SIZE),
        scenes: &[("sesion", session), ("claro", light)],
        ..AppSpec::new("Sesión de capturas activa", HUD_SIZE, Hud::default, hud)
    }
}
