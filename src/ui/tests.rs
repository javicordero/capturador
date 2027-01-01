use super::*;

/// Código de producción del archivo: todo antes del módulo de pruebas.
///
/// No basta con el primer `#[cfg(test)]`: puede haber costuras de prueba
/// antes (el contador de pulsaciones del HUD), y cortar ahí escondería
/// medio archivo a las pruebas que inspeccionan el fuente.
fn production_source(source: &str) -> String {
    let source = source_lf(source);
    let end = source
        .find("\n#[cfg(test)]\nmod tests")
        .expect("sin módulo de pruebas");
    source[..end].to_string()
}

/// Texto fuente con finales de línea LF.
///
/// `include_str!` incrusta el archivo tal cual está en disco: un checkout con
/// CRLF (Windows sin `.gitattributes`) haría fallar las búsquedas que comparan
/// con `\n` exacto.
fn source_lf(source: &str) -> String {
    source.replace("\r\n", "\n")
}

/// Código de producción de un módulo de `ui` por nombre corto.
///
/// La raíz se recorta en `mod tests`; los submódulos aún no tienen pruebas
/// propias, así que se leen enteros.
fn ui_source(module: &str) -> String {
    match module {
        "root" => production_source(include_str!("../ui.rs")),
        "session" => source_lf(include_str!("session.rs")),
        "shortcuts" => source_lf(include_str!("shortcuts.rs")),
        "notices" => source_lf(include_str!("notices.rs")),
        "capture_flow" => source_lf(include_str!("capture_flow.rs")),
        "demo" => source_lf(include_str!("demo.rs")),
        "window" => source_lf(include_str!("window.rs")),
        "run" => source_lf(include_str!("run.rs")),
        "history_panel" => source_lf(include_str!("history_panel.rs")),
        "settings_bridge" => source_lf(include_str!("settings_bridge.rs")),
        "printscreen_setting" => source_lf(include_str!("printscreen_setting.rs")),
        "panel" => source_lf(include_str!("panel.rs")),
        "batch_actions" => source_lf(include_str!("batch_actions.rs")),
        "gallery_actions" => source_lf(include_str!("gallery_actions.rs")),
        "clipboard_output" => source_lf(include_str!("clipboard_output.rs")),
        "save" => source_lf(include_str!("save.rs")),
        "hotkey_diag" => source_lf(include_str!("hotkey_diag.rs")),
        other => panic!("módulo ui desconocido: {other}"),
    }
}

/// Todos los módulos de producción de `ui`, para las pruebas que buscan
/// algo que no debe existir en ninguno.
fn all_ui_sources() -> Vec<String> {
    [
        "root",
        "session",
        "shortcuts",
        "notices",
        "capture_flow",
        "demo",
        "window",
        "run",
        "history_panel",
        "settings_bridge",
        "printscreen_setting",
        "panel",
        "batch_actions",
        "gallery_actions",
        "clipboard_output",
        "save",
        "hotkey_diag",
    ]
    .into_iter()
    .map(ui_source)
    .collect()
}

/// Regresión: `include_str!` incrusta el archivo tal cual está en disco.
/// Un checkout con CRLF (Windows sin `.gitattributes`) rompía las búsquedas
/// que comparan con `\n` exacto.
#[test]
fn source_scans_do_not_depend_on_line_endings() {
    let crlf = "fn production() {}\r\n#[cfg(test)]\r\nmod tests {\r\n}\r\n";
    assert_eq!(production_source(crlf), "fn production() {}");
    let crlf = "pub fn one() {\r\n    start_capture();\r\n}\r\n    pub fn two() {}\r\n";
    let one = production_function(crlf, "pub fn one() {\n    start_capture");
    assert!(one.contains("start_capture();"));
    assert!(!one.contains("pub fn two"));
    assert!(!ui_source("session").contains('\r'));
    assert!(!all_ui_sources().iter().any(|source| source.contains('\r')));
}

#[test]
fn stopping_session_leaves_batch_even_while_post_capture_work_is_busy() {
    let mut state = State::default();
    assert!(!state.batch.in_session());
    state.batch.complete(test_item(1), true);
    assert!(
        !state.batch.in_session(),
        "una adición rápida no inicia una sesión"
    );
    state.toggle_session();
    assert!(state.batch.in_session());
    assert_eq!(state.batch.count(), 0);
    state.batch.complete(test_item(2), false);
    state.batch.complete(test_item(3), false);
    let before = state.batch.paths();
    state.busy = true;
    state.toggle_session();
    assert!(!state.batch.in_session());
    assert_eq!(state.batch.paths(), before);
    assert!(state.busy, "detener la sesión no cancela otro trabajo");
}

/// El cambio de sesión (atajo, bandeja o panel) empuja UNA tarjeta de texto
/// en el idioma activo y nunca se apila; el cambio siguiente la sustituye.
#[test]
fn a_session_change_shows_one_text_notice_in_the_active_language() {
    for language in preferences::Language::ALL {
        for started in [true, false] {
            let expected = crate::i18n::tr(language, session_notice_key(started));
            let mut stack = toast::ToastStack::default();
            let id = toast_session_notice(&mut stack, language, started);
            assert_eq!(stack.count(), 1, "una tarjeta por cambio {language:?}");
            assert_eq!(stack.message_text(id), Some(expected));
            let again = toast_session_notice(&mut stack, language, !started);
            assert_eq!(stack.count(), 1, "no se apila {language:?}");
            assert!(!stack.contains(id));
            assert_eq!(
                stack.message_text(again),
                Some(crate::i18n::tr(language, session_notice_key(!started)))
            );
        }
    }
    assert_eq!(
        session_notice_text(preferences::Language::Es, true),
        "Sesión iniciada"
    );
    assert_eq!(
        session_notice_text(preferences::Language::En, true),
        "Session started"
    );
    assert_eq!(
        session_notice_text(preferences::Language::Es, false),
        "Sesión finalizada"
    );
    assert_eq!(
        session_notice_text(preferences::Language::En, false),
        "Session finished"
    );
}

/// Una sola emisión por cambio: el arranque la pide en `toggle_session` y
/// el cierre en `finish` (al que llegan atajo, bandeja, panel y HUD).
#[test]

fn session_notice_is_emitted_exactly_once_per_change() {
    let production = ui_source("session");
    for call in ["show_session_notice(true)", "show_session_notice(false)"] {
        assert_eq!(
            production.matches(call).count(),
            1,
            "{call} debe emitirse una sola vez por cambio"
        );
    }
}

/// El panel (visible) refleja el cambio con su texto de estado existente,
/// en el idioma activo, sin filas nuevas.
#[test]
fn session_toggle_updates_the_panel_message_in_the_active_language() {
    let mut state = State::default();
    state.preferences.language = preferences::Language::Es;
    state.toggle_session();
    assert!(state.batch.in_session());
    assert_eq!(state.message, "Sesión iniciada");
    state.toggle_session();
    assert!(!state.batch.in_session());
    assert_eq!(state.message, "Sesión finalizada. El lote se conserva.");

    let mut state = State::default();
    state.preferences.language = preferences::Language::En;
    state.toggle_session();
    assert_eq!(state.message, "Session started");
}

/// Iniciar sesión encadena una captura (oculta el panel como el atajo) que
/// termina limpia sin runtime; finalizar no encadena otra.
#[test]
fn starting_a_session_starts_one_capture_and_finishing_starts_none() {
    let mut state = State {
        tray_host_shown: Some(true),
        ..Default::default()
    };
    assert!(state.panel_visibility.is_visible());
    state.toggle_session();
    assert!(state.batch.in_session());
    assert!(
        !state.panel_visibility.is_visible(),
        "la primera captura oculta el panel"
    );
    assert!(!state.panel_visibility.is_capturing());
    assert!(!state.busy, "sin runtime la captura termina en el acto");

    state.toggle_session();
    assert!(!state.batch.in_session());
    assert!(!state.panel_visibility.is_visible());
    assert!(!state.panel_visibility.is_capturing());
    assert!(!state.busy);
}

/// `finish` sin sesión no pide ninguna captura (el panel no se ocultaría).
#[test]
fn finishing_without_a_session_requests_no_capture() {
    let mut state = State::default();
    assert!(state.panel_visibility.is_visible());
    state.finish();
    assert!(state.panel_visibility.is_visible());
    assert!(!state.batch.in_session());
    assert!(!state.busy);
}

/// Sin runtime no se confirma ninguna captura: el atajo deja el lote intacto.
#[test]
fn cancelling_the_session_shortcut_preserves_the_previous_batch() {
    let mut state = State::default();
    state.batch.complete(test_item(1), false);
    let before = state.batch.paths();
    state.session_shortcut();
    state.confirm_session_start(true, &Ok(None));
    assert!(!state.batch.in_session());
    assert_eq!(state.batch.paths(), before);
    assert!(!state.busy);
    assert!(!state.panel_visibility.is_capturing());

    state.confirm_session_start(true, &Ok(Some(test_item(2))));
    assert!(state.batch.in_session());
    assert_eq!(state.batch.count(), 0);
}

/// El botón del panel puede finalizar la sesión con la captura en curso.
#[test]
fn toggling_during_the_first_capture_finishes_the_session_without_relaunching() {
    let mut state = State::default();
    state.preferences.language = preferences::Language::Es;
    state.toggle_session();
    state.busy = true;
    state.capture_run = Some(CaptureRun {
        generation: state.capture_generation,
        liveness: CaptureLiveness::new(),
    });

    state.toggle_session();

    assert!(!state.batch.in_session());
    assert!(state.busy, "finalizar no cancela la captura en curso");
    assert!(state.capture_run.is_some());
    assert_eq!(state.message, "Sesión finalizada. El lote se conserva.");
}

/// Una función de producción, desde su firma hasta la siguiente `pub fn`,
/// para contar llamadas sin que la prueba se cuente a sí misma.
fn production_function(source: &str, name: &str) -> String {
    let source = source_lf(source);
    let name = source_lf(name);
    let start = source.find(&name).expect("sin función");
    let rest = &source[start..];
    rest[..rest.find("\n    pub fn ").unwrap_or(rest.len())].to_string()
}

/// Iniciar sesión dispara `start_capture` exactamente una vez y finalizar
/// ninguna: cerrar la sesión nunca captura.
#[test]

fn toggle_session_starts_exactly_one_capture_and_finish_none() {
    let production = ui_source("session");
    assert_eq!(
        production_function(&production, "pub fn toggle_session")
            .matches("start_capture(")
            .count(),
        1,
        "iniciar sesión debe disparar una sola captura"
    );
    // `Hud::finish` comparte firma: se ancla al cuerpo de `State::finish`.
    assert_eq!(
        production_function(
            &production,
            "pub fn finish(&mut self) {\n        if self.batch.in_session()"
        )
        .matches("start_capture(")
        .count(),
        0,
        "finalizar no debe capturar"
    );
}

/// El atajo de sesión inicia (con su primera captura) pero, en sesión, solo
/// captura: nunca finaliza. La finalización tiene su propia ranura.
#[test]
fn the_session_shortcut_captures_in_session_and_never_finishes() {
    let mut state = State {
        tray_host_shown: Some(true),
        ..Default::default()
    };
    assert!(!state.batch.in_session());
    state.session_shortcut();
    assert!(
        !state.batch.in_session(),
        "sin imagen no se confirma la sesión"
    );
    state.confirm_session_start(true, &Ok(Some(test_item(1))));
    assert!(
        !state.panel_visibility.is_visible(),
        "la primera captura oculta el panel"
    );

    state.show_panel();
    assert!(state.panel_visibility.is_visible());
    state.session_shortcut();
    state.confirm_session_start(false, &Ok(None));
    assert_eq!(state.batch.count(), 0);
    state.batch.complete(test_item(2), true);
    let before = state.batch.paths();
    state.session_shortcut();
    state.confirm_session_start(false, &Ok(None));
    assert_eq!(state.batch.paths(), before);
    assert!(
        state.batch.in_session(),
        "Ctrl+Impr Pant en sesión no la finaliza"
    );
    assert!(
        !state.panel_visibility.is_visible(),
        "en sesión pide una captura normal (que oculta el panel)"
    );
    assert_ne!(
        state.message,
        crate::i18n::tr(preferences::Language::Es, "message.session_finished")
    );
}

/// La ranura de finalización termina la sesión y, sin sesión, es un no-op
/// silencioso: ni captura ni cambia el mensaje ni el panel.
#[test]
fn the_finish_shortcut_ends_the_session_and_is_a_no_op_without_one() {
    let mut state = State::default();
    state.finish();
    assert!(!state.batch.in_session());
    assert!(state.message.is_empty(), "fin sin sesión no avisa");
    assert!(
        state.panel_visibility.is_visible(),
        "fin sin sesión no pide ninguna captura"
    );

    state.toggle_session();
    assert!(state.batch.in_session());
    state.finish();
    assert!(!state.batch.in_session());
    assert_eq!(
        state.message,
        crate::i18n::tr(preferences::Language::Es, "message.session_finished")
    );
}

/// Una pulsación del atajo de sesión en sesión pide una sola captura.
#[test]

fn one_session_shortcut_press_captures_exactly_once() {
    let production = ui_source("session");
    assert_eq!(
        production_function(&production, "pub fn session_shortcut(&mut self)")
            .matches("start_capture(")
            .count(),
        1,
        "una pulsación en sesión pide una sola captura"
    );
}

#[test]
fn theme_preference_resolves_dark_light_and_system() {
    let mut state = State::default();
    state.preferences.theme = Theme::Dark;
    assert!(state.is_dark(false));
    state.preferences.theme = Theme::Light;
    assert!(!state.is_dark(true));
    state.preferences.theme = Theme::System;
    assert!(state.is_dark(true));
    assert!(!state.is_dark(false));
}

/// El contenido del panel (is_dark) y el marco que aplica sync_hud
/// (theme_scheme) no pueden volver a decidir el tema por separado.
#[test]
fn panel_content_and_frame_share_the_theme_decision() {
    for theme in Theme::ALL {
        let mut state = State::default();
        state.preferences.theme = theme;
        for system_dark in [false, true] {
            let decision = settings::resolve_theme(theme, system_dark);
            assert_eq!(state.is_dark(system_dark), decision.dark());
            assert_eq!(settings::theme_scheme(theme), decision.scheme());
            let frame_dark = match decision.scheme() {
                rune::ColorScheme::Dark => true,
                rune::ColorScheme::Light => false,
                rune::ColorScheme::System => system_dark,
            };
            assert_eq!(
                state.is_dark(system_dark),
                frame_dark,
                "panel y marco discrepan: {theme:?}, sistema oscuro={system_dark}"
            );
        }
    }
}

#[test]
fn settings_actions_update_the_shared_preferences_copy() {
    let mut prefs = Preferences::default();
    apply_settings_action(
        &mut prefs,
        &settings::SettingsAction::SetTheme(Theme::Light),
    );
    assert_eq!(prefs.theme, Theme::Light);
    apply_settings_action(
        &mut prefs,
        &settings::SettingsAction::SetLanguage(crate::preferences::Language::En),
    );
    assert_eq!(prefs.language, crate::preferences::Language::En);
    apply_settings_action(
        &mut prefs,
        &settings::SettingsAction::SetHotkey {
            field: settings::HotkeyField::Capture,
            value: "ctrl+f9".into(),
        },
    );
    assert_eq!(prefs.hotkeys.capture, "ctrl+f9");
    apply_settings_action(
        &mut prefs,
        &settings::SettingsAction::SetCaptureSound(false),
    );
    assert!(!prefs.capture_sound);
    apply_settings_action(&mut prefs, &settings::SettingsAction::ResetDefaults);
    assert_eq!(prefs.theme, Theme::System);
    assert_eq!(prefs.language, crate::preferences::Language::Es);
    assert!(prefs.capture_sound, "vuelve al valor por defecto");
}

/// El sonido confirma solo el éxito con imagen nueva; la costura `play`
/// evita audio real y el ajuste apagado lo silencia.
#[test]
fn only_a_successful_capture_requests_the_shutter_sound() {
    let mut plays = 0;
    assert!(!State::request_capture_sound(
        &Ok::<Option<()>, String>(None),
        true,
        &mut || plays += 1
    ));
    assert_eq!(plays, 0, "cancelar no suena");
    assert!(!State::request_capture_sound(
        &Err::<Option<()>, _>("fallo".to_string()),
        true,
        &mut || plays += 1
    ));
    assert_eq!(plays, 0, "fallar no suena");
    assert!(!State::request_capture_sound(
        &Ok::<_, String>(Some(())),
        false,
        &mut || plays += 1
    ));
    assert_eq!(plays, 0, "el ajuste desactivado lo silencia");
    assert!(State::request_capture_sound(
        &Ok::<_, String>(Some(())),
        true,
        &mut || plays += 1
    ));
    assert_eq!(plays, 1, "el éxito lo pide exactamente una vez");
}

/// El panel solo puede guardar si `run()` le dio la ruta: la prueba usa un
/// directorio temporal y relee el archivo, nunca la ruta real del usuario.
#[test]
fn a_panel_save_uses_the_configured_path_and_never_the_real_one() {
    let dir = scratch("prefs-save");
    let path = dir.join("preferences.json");
    let mut state = State::default();
    assert!(
        state.save_preferences().is_err(),
        "sin ruta no se inventa una"
    );

    state.prefs_path = Some(path.clone());
    state.preferences.printscreen_backup_active = true;
    state.preferences.printscreen_was_present = true;
    state.preferences.printscreen_previous = Some(1);
    state
        .save_preferences()
        .expect("guardado en la ruta temporal");

    let saved = preferences::load(&path).preferences;
    assert!(saved.printscreen_backup_active);
    assert!(saved.printscreen_was_present);
    assert_eq!(saved.printscreen_previous, Some(1));
    if let Ok(real) = preferences::default_path() {
        assert_ne!(path, real);
        assert!(
            !path.starts_with(real.parent().unwrap_or(&real)),
            "la prueba no escribe bajo el perfil real"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `run()` debe entregar la ruta calculada al `State`: si se olvida,
/// `save_preferences` vuelve a fallar siempre aunque el resto esté
/// cableado (el respaldo de Impr Pant y el atajo alternativo no se
/// persistirían).
#[test]

fn the_panel_state_is_built_with_the_preferences_path() {
    let production = ui_source("run");
    assert!(
        production.contains("prefs_path: preferences_path"),
        "la construcción de State en run() no cablea prefs_path"
    );
}

/// Un guardado de Ajustes parte de la copia compartida: si el panel no la
/// publica al guardar, Ajustes escribe su copia vieja y borra el respaldo de
/// Impr Pant que dejó el arranque.
#[test]
fn a_settings_save_keeps_the_printscreen_backup_saved_by_the_panel() {
    let dir = scratch("prefs-shared");
    let path = dir.join("preferences.json");
    let shared = Arc::new(Mutex::new(Preferences::default()));
    let mut state = State {
        prefs_path: Some(path.clone()),
        shared_preferences: Some(shared.clone()),
        ..Default::default()
    };

    state.preferences.printscreen_backup_active = true;
    state.preferences.printscreen_was_present = true;
    state.preferences.printscreen_previous = Some(1);
    state
        .save_preferences()
        .expect("el panel guarda el respaldo");
    assert!(
        shared.lock().unwrap().printscreen_backup_active,
        "el panel publica en la copia compartida lo que guardó"
    );

    // Lo que hace el callback de Ajustes: aplica la acción sobre la copia
    // compartida y guarda esa copia.
    {
        let mut preferences = shared.lock().unwrap();
        apply_settings_action(
            &mut preferences,
            &settings::SettingsAction::SetTheme(Theme::Light),
        );
        preferences::save(&path, &preferences).expect("Ajustes guarda");
    }

    let saved = preferences::load(&path).preferences;
    assert_eq!(saved.theme, Theme::Light, "el cambio de Ajustes se guarda");
    assert!(
        saved.printscreen_backup_active,
        "Ajustes no borra el respaldo de Impr Pant"
    );
    assert!(saved.printscreen_was_present);
    assert_eq!(saved.printscreen_previous, Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Retirada del autoguardado: módulo, ajuste o texto no pueden volver.
#[test]

fn autosave_does_not_reappear_in_ui() {
    let production = all_ui_sources().join("\n").to_lowercase();
    assert!(
        !production.contains("autosave"),
        "el autoguardado reapareció en ui"
    );
    assert!(
        !production.contains("autoguardado"),
        "texto de autoguardado reapareció en ui"
    );
}

fn test_item(id: u64) -> crate::batch::Capture {
    crate::batch::Capture {
        id,
        created: std::time::UNIX_EPOCH,
        dimensions: (1, 1),
        path: format!("{id}.png").into(),
    }
}

/// WIN-01: el panel, el HUD y la galería siguen opacos y sin sombra nativa.
/// El aviso es la excepción deliberada: es translúcido para que el hueco
/// entre tarjetas enseñe el escritorio en vez de un bloque común. El pin
/// tiene su propia opacidad ajustable y no se prueba aquí.
#[test]
fn only_the_toast_window_is_transparent() {
    let windows = [
        (
            "panel",
            panel_window_options(false),
            panel_windows_options(),
        ),
        ("hud", hud_window_options(), hud_windows_options()),
        (
            "galería",
            gallery::window_options(),
            gallery::windows_options(),
        ),
    ];
    for (name, options, native) in windows {
        assert!(!options.transparent, "{name} no debe ser transparente");
        let debug = format!("{native:?}");
        assert!(
            debug.contains("undecorated_shadow: None"),
            "{name} no debe pedir sombra nativa: {debug}"
        );
    }
    let toast_options = toast::window_options();
    assert!(
        toast_options.transparent,
        "el aviso sí es translúcido: tarjetas sueltas sobre el escritorio"
    );
    assert!(
        format!("{:?}", toast::windows_options()).contains("undecorated_shadow: None"),
        "el aviso no pide sombra nativa"
    );
    assert_eq!(panel_window_options(false).min_size, Some(PANEL_MIN_SIZE));
    assert!(panel_window_options(false).visible);
    assert!(
        !panel_window_options(true).visible,
        "el inicio en segundo plano no debe mostrar el panel"
    );
    assert_eq!(hud_window_options().min_size, Some(HUD_SIZE));
    assert_eq!(
        gallery::window_options().min_size,
        Some(gallery::WINDOW_MIN_SIZE)
    );
    assert_eq!(
        toast_options.min_size,
        Some(toast::MIN_WINDOW_SIZE_PT),
        "el aviso admite la tarjeta más pequeña del presupuesto"
    );
    assert_eq!(toast::MAX_CARD_WIDTH_PT, 366.0);
    assert_eq!(toast::MAX_CARD_HEIGHT_PT, 226.0);
}

/// El arranque con `--background` no muestra ninguna ventana: el panel nace
/// oculto y el estado de visibilidad arranca oculto, sin marcar ocultación
/// manual (la bandeja y el atajo pueden abrirlo después).
#[test]
fn background_start_creates_the_panel_hidden_and_leaves_it_reopenable() {
    assert!(!panel_window_options(true).visible);
    let state = State {
        panel_visibility: crate::panel_state::PanelState::new(false),
        ..Default::default()
    };
    assert!(!state.panel_visibility.is_visible());
    assert!(!state.panel_visibility.was_hidden_by_user());
    let production = ui_source("run");
    for wiring in [
        "let start_hidden = !demo.open_settings && crate::startup::launched_in_background();",
        "panel_window_options(start_hidden)",
        "PanelState::new(!start_hidden)",
        "if start_hidden {",
        "finish_startup(s, startup_panel, startup_settings, migrate_startup)",
    ] {
        assert!(production.contains(wiring), "falta el cableado {wiring}");
    }
}

/// FRAME-ROUND-01: el recorte nativo nunca puede ser menor que la tarjeta
/// redondeada que dibuja la vista; si lo fuera, la región cortaría el borde
/// y si falta del todo reaparece el cuadrado exterior de la raíz.
#[test]
fn opaque_windows_round_at_least_at_the_card_radius() {
    let windows = [
        ("panel", PANEL_WINDOW_RADIUS, 12.0_f32),
        ("hud", HUD_WINDOW_RADIUS, 14.0),
        ("galería", GALLERY_WINDOW_RADIUS, 12.0),
    ];
    for (name, window_radius, card_radius) in windows {
        assert!(
            window_radius >= card_radius,
            "{name}: el recorte de ventana ({window_radius}) es menor que la tarjeta ({card_radius})"
        );
    }
    // El aviso es translúcido y su raíz no pinta fondo: no hay cuadrado que
    // recortar, y una región recortaría la sombra de las tarjetas.
    assert!(toast::window_options().transparent);
}

/// FRAME-ROUND-01: las llamadas nativas existen en el código de creación.
/// Las constantes solas no redondean nada: si alguien retira la llamada, el
/// cuadrado exterior vuelve aunque `opaque_windows_round_at_least_at_the_card_radius`
/// siga pasando.
#[test]

fn window_creation_keeps_the_native_round_calls() {
    let production = all_ui_sources().join("\n");
    for call in [
        "platform::round_window(panel, PANEL_WINDOW_RADIUS)",
        "platform::round_window(&window, HUD_WINDOW_RADIUS)",
        "platform::round_window(&window, GALLERY_WINDOW_RADIUS)",
        "platform::request_rounded_corners(&window)",
    ] {
        assert!(production.contains(call), "falta la llamada nativa {call}");
    }
}

/// Decisión del usuario: Ajustes **sale en la captura**, así que no lleva
/// `WDA_EXCLUDEFROMCAPTURE` ni se oculta al capturar; el resto de ventanas
/// propias sigue excluido.
#[test]

fn settings_is_capturable_while_the_other_own_windows_stay_excluded() {
    assert_eq!(
        settings_windows_options(false),
        WindowsWindowOptions::default().no_activate(false),
        "Ajustes no puede volver a quedar excluida de las capturas"
    );
    assert_eq!(
        settings_windows_options(true),
        WindowsWindowOptions::default().no_activate(true),
        "la demo abre Ajustes sin foco, pero también debe poder fotografiarla"
    );
    let demo = std::env::var_os("CAPTURADOR_DEMO").is_some();
    let others = [
        ("panel", format!("{:?}", panel_windows_options())),
        ("hud", format!("{:?}", hud_windows_options())),
        ("galería", format!("{:?}", gallery::windows_options())),
        ("aviso", format!("{:?}", toast::windows_options())),
        (
            "pin",
            format!("{:?}", pin_runtime::pinned_windows_options()),
        ),
    ];
    for (name, debug) in others {
        // El panel se excluye salvo en la demo de capturas.
        if name != "panel" || !demo {
            assert!(
                debug.contains("exclude_from_capture: Some(true)"),
                "{name} debe seguir excluida: {debug}"
            );
        }
    }

    // Ajustes tampoco se oculta en la captura: no está entre las ventanas
    // que `hide_windows` esconde.
    let production = ui_source("capture_flow");
    let call = production
        .split("platform::CaptureVisibility::hide_windows(")
        .nth(1)
        .expect("sin llamada a hide_windows");
    let arguments = &call[..call.find(");").expect("llamada sin cerrar")];
    assert!(
        !arguments.contains("settings"),
        "Ajustes no debe ocultarse al capturar: {arguments}"
    );
    assert!(
        arguments.contains("toast"),
        "el aviso flotante debe ocultarse al capturar: {arguments}"
    );
}

/// REV-09: al crecer, el panel crece hacia arriba y sigue dentro del área
/// de trabajo; la posición se calcula con el alto final, no con el
/// viewport cacheado.
#[test]
fn the_panel_grows_upwards_inside_the_work_area() {
    // 1080p con barra de tareas de 48 px: área de trabajo 1920x1032.
    let work = ((0, 0), (1920, 1032));
    let scale = 1.75;
    let dpi = 168;
    let margin = (f64::from(PANEL_EDGE_MARGIN) * scale).round() as i32;
    let compact = platform::client_pixels(PANEL_SIZE.0, PANEL_SIZE.1, dpi);
    let expanded = platform::client_pixels(PANEL_SIZE.0, PANEL_SIZE_EXPANDED.1, dpi);
    let with_band = platform::client_pixels(
        PANEL_SIZE.0,
        crate::panel_view::panel_height(PANEL_SIZE_EXPANDED.1, true),
        dpi,
    );
    let cases = [
        ("compacto", compact),
        ("fila secundaria", expanded),
        ("fila y banda", with_band),
    ];
    for (name, size) in cases {
        let (x, y) = bottom_right_position(work, size, scale);
        assert!(
            x >= work.0.0 && y >= work.0.1,
            "{name}: el panel no empieza dentro del área de trabajo ({x}, {y})"
        );
        assert!(
            x + size.0 <= work.0.0 + work.1.0 as i32 - margin,
            "{name}: se sale por la derecha"
        );
        assert!(
            y + size.1 <= work.0.1 + work.1.1 as i32 - margin,
            "{name}: se sale por abajo (taparía la barra de tareas)"
        );
    }
    // El borde inferior no se mueve al crecer: lo que crece es hacia arriba.
    let bottom = |size: (i32, i32)| bottom_right_position(work, size, scale).1 + size.1;
    assert_eq!(bottom(compact), bottom(expanded));
    assert_eq!(bottom(expanded), bottom(with_band));
}

/// Monitores a la izquierda o arriba del principal: el origen es negativo
/// y la aritmética lo conserva.
#[test]
fn bottom_right_position_keeps_negative_desktop_origins() {
    let work = ((-1920, -100), (1920, 1032));
    let size = (PANEL_SIZE.0 as i32, PANEL_SIZE.1 as i32);
    let (x, y) = bottom_right_position(work, size, 1.0);
    assert_eq!(x, -1920 + 1920 - size.0 - 28);
    assert_eq!(y, -100 + 1032 - size.1 - 28);
}

/// REV-01: una captura que no llega a lanzar su hilo no puede dejar el
/// panel en `capturing` (ignoraría toggles/bandeja y el auto-ocultado).
#[test]
fn a_capture_that_cannot_start_finishes_cleanly() {
    let mut state = State::default();
    state.start_capture(CaptureMode::Region, false);
    assert!(!state.busy);
    assert!(
        !state.panel_visibility.is_capturing(),
        "sin handle/panel la captura no empieza y debe terminar en el acto"
    );
}

/// Una captura deja solo el aviso: el panel abierto se oculta y no se
/// restaura al terminar (la queja del usuario: reaparecía toda la UX).
#[test]
fn a_capture_hides_the_panel_instead_of_bringing_it_back() {
    let mut state = State {
        tray_host_shown: Some(true),
        ..Default::default()
    };
    assert!(
        state.panel_visibility.is_visible(),
        "el panel arranca visible"
    );
    state.start_capture(CaptureMode::Region, false);
    assert!(
        !state.panel_visibility.is_visible(),
        "tras capturar solo queda el aviso, no el panel"
    );
    assert!(!state.panel_visibility.is_capturing());
}

/// Issue #16: en GNOME sin extensión de bandeja no hay icono, así que ocultar
/// el panel dejaba la app sin ventana a la que volver.
#[test]
fn without_a_visible_tray_icon_a_capture_keeps_the_panel() {
    for shown in [None, Some(false)] {
        let mut state = State {
            tray_host_shown: shown,
            ..Default::default()
        };
        state.start_capture(CaptureMode::Region, false);
        assert!(
            state.panel_visibility.is_visible(),
            "{shown:?}: el panel debe volver al terminar la captura"
        );
        assert!(!state.panel_visibility.is_capturing());
    }
}

/// El aviso apilado con 1/3/N tarjetas crece de arriba a abajo, sin
/// solapes, y el presupuesto de alto lo mantiene dentro de un área de
/// trabajo normal.
#[test]
fn the_stacked_notice_fits_on_screen_for_one_three_or_many() {
    for work_height in [1040.0_f32, 728.0, 560.0] {
        for count in [1usize, 3, toast::MAX_VISIBLE + 3] {
            let cards = count.min(toast::MAX_VISIBLE);
            let mut stack = toast::ToastStack::default();
            stack.set_max_thumb_pt(toast::ToastStack::budget_max_thumb(
                (1920.0, work_height),
                cards,
            ));
            for id in 1..=count as u64 {
                stack.push(
                    id,
                    PathBuf::from(format!("{id}.png")),
                    SystemTime::now(),
                    (640, 400),
                    true,
                );
            }
            assert_eq!(stack.count(), cards);
            let height = stack.window_height_pt();
            assert!(
                height + toast::BOTTOM_MARGIN_PT <= work_height + 0.01,
                "{count}: {height} pt no cabe en {work_height} pt"
            );
            let positions = stack.card_positions();
            assert_eq!(positions.len(), cards);
            for index in 0..cards {
                let (_, y, _, h) = stack.card_rect(index).expect("tarjeta");
                assert!(y + h <= height, "la tarjeta {index} cabe en el alto");
                if index > 0 {
                    let (_, previous_y, _, previous_h) =
                        stack.card_rect(index - 1).expect("anterior");
                    assert!(previous_y + previous_h <= y, "sin solape entre tarjetas");
                }
            }
        }
    }
}

/// PANEL-I18N-01: abrir el panel desde la bandeja pide el teclado sin clic
/// previo; `Visible` lo arma cuando la ventana ya se ve, y un show que no
/// es del usuario no lo pide.
#[test]
fn a_user_show_requests_the_keyboard_and_visible_arms_it() {
    use crate::panel_activation::{ActivationEffect, ActivationEvent};
    let mut state = State::default();
    state.apply_panel(crate::panel_state::Event::TrayClicked);
    assert!(state.panel_activation.keyboard_pending());
    assert_eq!(
        state.panel_activation.apply(ActivationEvent::Visible),
        ActivationEffect::ArmKeyboard
    );
    assert!(state.panel_activation.is_armed());
    assert!(!state.panel_activation.keyboard_pending());

    let mut state = State::default();
    state.apply_panel(crate::panel_state::Event::ShowRequested(
        crate::panel_state::Reason::CaptureFinished,
    ));
    assert!(!state.panel_activation.keyboard_pending());
    assert!(!state.panel_activation.is_armed());
}

/// La ruta común de las tres salidas sin worker limpia `busy` y
/// `capturing` y conserva el mensaje de la que falla.
#[test]
fn ending_a_capture_without_a_worker_clears_busy_and_capturing() {
    let mut state = State::default();
    state
        .panel_visibility
        .apply(crate::panel_state::Event::CaptureStarted);
    state.busy = true;
    state.end_capture_without_worker(Some("no se pudo ocultar".into()));
    assert!(!state.busy);
    assert!(!state.panel_visibility.is_capturing());
    assert_eq!(state.message, "no se pudo ocultar");
}

/// HIST-RETENTION-01: sin selección la vista previa aplica la retención
/// configurada (nunca un borrado ciego) y no borra nada; con selección
/// explícita sigue previsualizando exactamente esos ids.
#[test]
fn history_preview_without_selection_plans_retention_instead_of_deleting() {
    let root = scratch("history-preview");
    let source = scratch("history-preview-png");
    let mut service = HistoryService::open(&root).unwrap();
    let first = service
        .import_png(crate::screenshots::sample_png(&source, 0).unwrap())
        .unwrap();
    let second = service
        .import_png(crate::screenshots::sample_png(&source, 1).unwrap())
        .unwrap();
    let retention = preferences::HistoryRetention {
        max_entries: Some(1),
        keep_latest: 1,
        ..preferences::HistoryRetention::default()
    };

    let planned = preview_history(&mut service, &BTreeSet::new(), retention).unwrap();
    assert_eq!(
        planned.candidate_ids(),
        vec![first.id],
        "sin selección se planifica la retención, no se borra a ciegas"
    );

    let selected = BTreeSet::from([second.id]);
    let explicit = preview_history(&mut service, &selected, retention).unwrap();
    assert_eq!(explicit.candidate_ids(), vec![second.id]);

    assert_eq!(
        service.list().unwrap().len(),
        2,
        "previsualizar no borra nada"
    );
    drop(service);
    std::fs::remove_dir_all(root).unwrap();
    std::fs::remove_dir_all(source).unwrap();
}

/// La limpieza se niega mientras haya fijadas o lote activo: sin leases
/// no se puede demostrar qué candidatos están libres.
#[test]
fn cleanup_is_guarded_while_pins_or_the_batch_are_alive() {
    assert_eq!(cleanup_guard(0, 0), None);
    assert!(
        cleanup_guard(1, 0)
            .unwrap()
            .contains("1 capturas fijadas abiertas")
    );
    assert!(cleanup_guard(0, 2).unwrap().contains("lote activo"));
    let both = cleanup_guard(3, 1).unwrap();
    assert!(both.contains("3 capturas fijadas"), "{both}");
    assert!(both.contains("1 en el lote activo"), "{both}");
}

/// WIN-01: cliente exacto que `fit_client_size` pide a 175 % para el panel
/// (con y sin banda) y para el HUD y la galería.
#[test]
fn own_windows_measure_the_expected_client_at_175_percent() {
    let mut state = State::default();
    assert_eq!(state.panel_window_height(), PANEL_SIZE.1);
    state.panel_secondary = Some(PanelSecondary::Modes);
    assert_eq!(state.panel_window_height(), PANEL_SIZE_EXPANDED.1);

    let compact = crate::panel_view::panel_height(PANEL_SIZE.1, true);
    let expanded = crate::panel_view::panel_height(PANEL_SIZE_EXPANDED.1, true);
    assert_eq!((PANEL_SIZE.0, compact), (572.0, 213.0));
    assert_eq!((PANEL_SIZE.0, expanded), (572.0, 245.0));
    assert_eq!(
        platform::client_pixels(PANEL_SIZE.0, compact, 168),
        (1001, 373)
    );
    assert_eq!(
        platform::client_pixels(PANEL_SIZE.0, expanded, 168),
        (1001, 429)
    );
    assert_eq!(
        platform::client_pixels(HUD_SIZE.0, HUD_SIZE.1, 168),
        (585, 119)
    );
    assert_eq!(
        platform::client_pixels(gallery::WINDOW_SIZE.0, gallery::WINDOW_SIZE.1, 168),
        (980, 466)
    );
    assert_eq!(
        platform::client_pixels(toast::MAX_CARD_WIDTH_PT, toast::MAX_CARD_HEIGHT_PT, 168),
        (641, 396),
        "366×226 pt a 175 %"
    );
}

/// AVI-01: la decisión que toma `ui.rs` al terminar una captura
/// (`session = batch.in_session()`) deja **una** tarjeta efímera en modo
/// suelto, mientras que en sesión la captura se conserva sin plazo.
#[test]
fn a_lone_capture_fades_and_a_session_capture_stays() {
    let mut lone = State::default();
    lone.batch.complete(test_item(1), false);
    let mut stack = toast::ToastStack::default();
    stack.push(
        1,
        PathBuf::from("uno.png"),
        SystemTime::now(),
        (640, 400),
        lone.batch.in_session(),
    );
    assert_eq!(stack.count(), 1, "una captura suelta muestra una tarjeta");
    assert_eq!(
        stack.next_deadline(),
        Some(toast::AUTO_DISMISS_MS),
        "y se desvanece sola"
    );

    let mut session = State::default();
    session.toggle_session();
    session.batch.complete(test_item(2), true);
    let mut stack = toast::ToastStack::default();
    stack.push(
        2,
        PathBuf::from("dos.png"),
        SystemTime::now(),
        (640, 400),
        session.batch.in_session(),
    );
    assert_eq!(stack.count(), 1);
    assert_eq!(
        stack.next_deadline(),
        None,
        "en sesión la captura no caduca por tiempo"
    );
    assert!(stack.in_session());
}

/// Abrir desde el aviso: se usa el PNG del lote; si ya no está, el que el
/// aviso materializó desde su miniatura en `%TEMP%`.
#[test]
fn toast_open_resolves_the_png_or_the_materialized_fallback() {
    let mut state = State::default();
    let directory = scratch("toast-open");
    let path = directory.join("captura.png");
    std::fs::write(&path, b"png").unwrap();
    state.batch.complete(
        crate::batch::Capture {
            id: 7,
            created: std::time::UNIX_EPOCH,
            dimensions: (2, 1),
            path: path.clone(),
        },
        true,
    );
    assert_eq!(state.resolve_open_path(7), Some(path.clone()));

    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        state.resolve_open_path(7),
        None,
        "sin PNG ni materializado no hay nada que abrir"
    );

    let id = 80_000 + std::process::id() as u64;
    let materialized = toast::materialized_path(id);
    std::fs::create_dir_all(materialized.parent().unwrap()).unwrap();
    std::fs::write(&materialized, b"png").unwrap();
    state.batch.complete(
        crate::batch::Capture {
            id,
            created: std::time::UNIX_EPOCH,
            dimensions: (2, 1),
            path: directory.join("ya-no-esta.png"),
        },
        true,
    );
    assert_eq!(state.resolve_open_path(id), Some(materialized.clone()));
    let _ = std::fs::remove_file(&materialized);
}

/// Un fallo al abrir deja un mensaje breve y nunca lanza el visor en las
/// pruebas (la costura recibe un abridor falso).
#[test]
fn toast_open_reports_failures_without_launching_a_viewer() {
    let mut state = State::default();
    let called = std::cell::Cell::new(false);
    state.open_capture(std::path::Path::new("no-existe.png"), |_| {
        called.set(true);
        Ok(())
    });
    assert!(!called.get(), "sin archivo no se abre nada");
    assert_eq!(
        state.message,
        crate::i18n::tr(crate::preferences::Language::Es, "message.open_missing")
    );

    let directory = scratch("toast-open-fail");
    let path = directory.join("captura.png");
    std::fs::write(&path, b"png").unwrap();
    state.open_capture(&path, |_| Err("visor caído".into()));
    assert!(state.message.contains("visor caído"), "{}", state.message);
}

/// Mostrar en carpeta falla con el mismo patrón: avisa si falta el archivo y
/// deja el mensaje concreto del gestor de archivos cuando responde con error.
#[test]
fn toast_show_in_folder_reports_failures_without_opening_a_file_manager() {
    let mut state = State::default();
    let called = std::cell::Cell::new(false);
    state.show_capture_in_folder(std::path::Path::new("no-existe.png"), |_| {
        called.set(true);
        Ok(())
    });
    assert!(!called.get(), "sin archivo no se abre la carpeta");
    assert_eq!(
        state.message,
        crate::i18n::tr(
            crate::preferences::Language::Es,
            "message.show_in_folder_missing"
        )
    );

    let directory = scratch("toast-show-in-folder-fail");
    let path = directory.join("captura.png");
    std::fs::write(&path, b"png").unwrap();
    state.show_capture_in_folder(&path, |_| Err("sin gestor de archivos".into()));
    assert!(
        state.message.contains("sin gestor de archivos"),
        "{}",
        state.message
    );
}

/// Abrir y mostrar en carpeta desde la galería reutilizan los mismos
/// helpers que el aviso: si el PNG falta, avisan sin lanzar visor ni gestor.
#[test]
fn gallery_open_and_show_in_folder_report_missing_files() {
    let mut state = State::default();
    let item = crate::batch::Capture {
        id: 5,
        created: std::time::UNIX_EPOCH,
        dimensions: (2, 1),
        path: std::path::PathBuf::from("no-existe-galeria.png"),
    };
    state.batch.complete(item, true);

    state.apply_gallery_action(gallery::Action::Open(5), &mut Tx::default());
    assert_eq!(
        state.message,
        crate::i18n::tr(crate::preferences::Language::Es, "message.open_missing")
    );

    state.apply_gallery_action(gallery::Action::ShowInFolder(5), &mut Tx::default());
    assert_eq!(
        state.message,
        crate::i18n::tr(
            crate::preferences::Language::Es,
            "message.show_in_folder_missing"
        )
    );

    state.apply_gallery_action(gallery::Action::Open(999), &mut Tx::default());
    assert_eq!(
        state.message,
        crate::i18n::tr(crate::preferences::Language::Es, "message.open_missing")
    );
    state.apply_gallery_action(gallery::Action::ShowInFolder(999), &mut Tx::default());
    assert_eq!(
        state.message,
        crate::i18n::tr(
            crate::preferences::Language::Es,
            "message.show_in_folder_missing"
        )
    );
}

/// Prueba estructural: terminar una captura ya **no** abre la galería; el
/// aviso la sustituye. El módulo del aviso no abre diálogos ni toca el
/// portapapeles: solo emite `Action`, y `ui.rs` las cablea a los helpers
/// compartidos (copiar/guardar) que ya usa la galería.
#[test]

fn gallery_opens_only_on_request_and_closes_without_mutating_the_batch() {
    let gallery = App::new(gallery::spec()).windowless();
    let mut state = State {
        gallery: Some(gallery.handle()),
        ..State::default()
    };
    state.open_gallery();
    assert!(!state.gallery_open);
    state.batch.complete(test_item(7), true);
    state.panel_selected.extend([7, 42]);
    state.sync_gallery();
    assert!(!state.gallery_open);
    assert_eq!(state.panel_selected_ids(), [7]);
    state.open_gallery();
    assert!(state.gallery_open);
    state.busy = true;
    state.apply_gallery_action(gallery::Action::Close, &mut Tx::default());
    assert!(!state.gallery_open);
    assert_eq!(state.batch.count(), 1);
    state.busy = false;
    state.open_gallery();
    state.batch.clear();
    state.sync_gallery();
    assert!(!state.gallery_open);
    assert!(state.panel_selected.is_empty());
}

/// Guardar desde el aviso o una captura fijada con el panel oculto (lo normal
/// tras capturar) pide mostrar el panel antes del diálogo nativo: con la
/// ventana oculta Rune deja la petición esperando y el botón parece no hacer
/// nada.
#[test]
fn saving_from_a_toast_or_pin_with_the_panel_hidden_reveals_the_panel() {
    let mut toast_state = State::default();
    toast_state.batch.complete(test_item(7), true);
    toast_state.hide_panel();
    assert!(!toast_state.panel_visibility.is_visible());
    toast_state.apply_toast_action(
        toast::Action {
            command: toast::Command::Save,
            ids: vec![7],
        },
        &mut Tx::default(),
    );
    assert!(toast_state.panel_visibility.is_visible());
    assert!(!toast_state.panel_visibility.was_hidden_by_user());
    assert!(toast_state.panel_activation.keyboard_pending());

    let mut pin_state = State::default();
    pin_state.batch.complete(test_item(9), true);
    pin_state.hide_panel();
    pin_state.apply_pin_action(
        pin_state.batch.last().unwrap().path.clone(),
        crate::pin::PinCommand::Save,
        &mut Tx::default(),
    );
    assert!(pin_state.panel_visibility.is_visible());
    assert!(pin_state.panel_activation.keyboard_pending());
}

#[test]
fn a_capture_shows_the_toast_instead_of_the_gallery() {
    let production = ui_source("capture_flow");
    assert!(
        !production.contains("s.show_gallery();"),
        "el alta de una captura no debe abrir la galería"
    );
    assert!(
        production.contains("s.show_toast(id, path, created, dimensions, session);"),
        "la captura debe empujar el aviso"
    );

    // La ventana del aviso se crea bajo demanda (`App::windowless`): sin
    // pedirla con el AppHandle, `ToastStack::show` no tiene WindowHandle y
    // no puede hacer nada. Esa petición es parte del contrato.
    let notices = ui_source("notices");
    let start = notices.find("fn show_toast").expect("sin helper");
    let body = &notices[start..start + notices[start..].find("fn clear_toasts").unwrap()];
    assert!(
        body.contains("toast.show();"),
        "show_toast debe pedir la creación de la ventana diferida: {body}"
    );
    assert!(
        body.contains("self.toast_native.is_none()"),
        "solo se pide mientras la ventana no exista"
    );
    let update_at = body.find("toast.update").expect("sin update del aviso");
    let show_at = body.find("toast.show();").expect("sin petición de ventana");
    assert!(
        update_at < show_at,
        "primero la tarjeta (push + show) y después la ventana: {body}"
    );

    let start = notices.find("fn apply_toast_action").expect("sin helper");
    let body = &notices[start..start + notices[start..].find("fn resolve_open_path").unwrap()];
    assert!(
        body.contains("apply_gallery_action("),
        "el aviso comparte las acciones de la galería"
    );
    assert!(
        !all_ui_sources()
            .join("\n")
            .contains("toast::Action::Dismiss"),
        "la X no debe volver al aviso"
    );

    // El sonido se pide UNA vez y solo desde la rama de éxito del worker:
    // antes del match y lejos de la rama que recupera un pánico.
    let call = production
        .find("Self::request_capture_sound(")
        .expect("la captura exitosa debe pedir el sonido");
    assert_eq!(
        production.matches("Self::request_capture_sound(").count(),
        1,
        "una sola petición de sonido en producción"
    );
    let success_arm = production[..call]
        .rfind("Ok(result) => handle.update")
        .expect("sin rama de resultado del worker");
    let panic_arm = production[call..]
        .find("Err(_) => handle.update")
        .expect("sin rama de pánico")
        + call;
    assert!(
        success_arm < call && call < panic_arm,
        "el sonido vive en la rama Ok, no en la del pánico"
    );

    let toast_source = include_str!("../toast.rs");
    for forbidden in ["FileDialog", "clipboard::", "save_file(", "open_folder("] {
        assert!(
            !toast_source.contains(forbidden),
            "toast.rs no debe usar {forbidden}"
        );
    }
}

/// El disparo de la captura compone el aviso: fuera de sesión N capturas
/// seguidas dejan **una** tarjeta (la última) con su plazo reiniciado; en
/// sesión dejan una pila de hasta `MAX_VISIBLE`.
#[test]
fn a_capture_leaves_one_toast_card_and_n_captures_a_stack() {
    let mut stack = toast::ToastStack::default();
    toast_capture(
        &mut stack,
        1,
        PathBuf::from("uno.png"),
        SystemTime::now(),
        (640, 400),
        false,
    );
    assert_eq!(stack.ids(), vec![1], "una captura, una tarjeta");
    assert!(
        stack.wants_show(),
        "sin ventana nativa la petición de mostrar queda pendiente"
    );
    for id in 2..=5 {
        toast_capture(
            &mut stack,
            id,
            PathBuf::from(format!("{id}.png")),
            SystemTime::now(),
            (640, 400),
            false,
        );
    }
    assert_eq!(
        stack.ids(),
        vec![5],
        "fuera de sesión la nueva reemplaza a la anterior"
    );
    assert_eq!(
        stack.next_deadline(),
        Some(toast::AUTO_DISMISS_MS),
        "el plazo se reinicia desde la última"
    );

    // En sesión se apila hasta el tope y las capturas no caducan por tiempo.
    let mut session = toast::ToastStack::default();
    for id in 1..=5 {
        toast_capture(
            &mut session,
            id,
            PathBuf::from(format!("{id}.png")),
            SystemTime::now(),
            (800, 600),
            true,
        );
    }
    assert!(session.in_session());
    assert_eq!(session.ids(), vec![2, 3, 4, 5]);
    assert_eq!(session.next_deadline(), None);
}

/// Push inmediato tras pedir la creación de la ventana: la intención ya
/// está en la pila antes de que la ventana exista y no se pierde con un
/// segundo aviso inmediato (que fuera de sesión reemplaza la tarjeta).
#[test]
fn a_push_right_after_the_window_request_is_not_lost() {
    let mut stack = toast::ToastStack::default();
    toast_capture(
        &mut stack,
        1,
        PathBuf::from("uno.png"),
        SystemTime::now(),
        (640, 400),
        false,
    );
    assert!(
        stack.wants_show(),
        "la pila ya pide mostrarse antes de la ventana"
    );
    toast_capture(
        &mut stack,
        2,
        PathBuf::from("dos.png"),
        SystemTime::now(),
        (640, 400),
        false,
    );
    assert_eq!(stack.ids(), vec![2], "la segunda sustituye a la primera");
    assert!(
        stack.wants_show(),
        "el segundo aviso no pierde la intención"
    );
}

#[test]
fn retries_only_failed_registrations_with_no_os_calls() {
    let mut state = State::default();
    assert_eq!(
        state.shortcut_status(),
        "Registro de atajos: sin comprobar."
    );
    assert!(!state.can_retry_shortcuts());
    let specs = state.hotkey_specs();
    let mut called = Vec::new();
    state.register_missing(&specs, |action, chord, _live| {
        assert!(parse_hotkey(chord).is_ok(), "{chord}");
        called.push(action);
        if action == ShortcutAction::Replace {
            Err("atajo ocupado".into())
        } else {
            Ok(())
        }
    });
    assert_eq!(
        called,
        [
            ShortcutAction::Replace,
            ShortcutAction::Session,
            ShortcutAction::Finish,
            ShortcutAction::Save
        ]
    );
    assert!(state.can_retry_shortcuts());
    let actor = crate::hotkeys::registration_actor();
    let status = state.shortcut_status();
    assert!(
        status.contains(&format!("{actor} rechazó 1 de 4 registros")),
        "{status}"
    );
    assert!(
        status.contains("Capturar (Impr Pant): no registrado; atajo ocupado"),
        "{status}"
    );
    assert!(!status.contains(&format!("{actor} aceptó")), "{status}");
    called.clear();
    state.register_missing(&specs, |action, _, _live| {
        called.push(action);
        Ok(())
    });
    assert_eq!(called, [ShortcutAction::Replace]);
    assert_eq!(
        state.shortcut_status(),
        format!("{actor} aceptó 4 de 4 registros. La entrega de las teclas no está verificada.")
    );
    assert!(!state.can_retry_shortcuts());
    state.register_missing(&specs, |_, _, _live| {
        panic!("un registro aceptado no debe repetirse")
    });
}

#[test]
fn shortcut_health_reports_field_state_and_reason() {
    let mut state = State::default();
    assert_eq!(state.shortcut_health().len(), ACTION_COUNT);
    assert!(
        state
            .shortcut_health()
            .iter()
            .all(|entry| entry.state == crate::hotkeys::ShortcutState::Pending)
    );
    assert!(state.shortcut_failures().is_empty());

    let specs = state.hotkey_specs();
    state.register_missing(&specs, |action, chord, _live| {
        if action == ShortcutAction::Replace {
            Err(format!("atajo ocupado: {chord}"))
        } else {
            Ok(())
        }
    });
    let failures = state.shortcut_failures();
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].label, "Capturar");
    assert_eq!(failures[0].chord, "Impr Pant");
    assert_eq!(failures[0].state, crate::hotkeys::ShortcutState::Refused);
    assert_eq!(
        failures[0].reason.as_deref(),
        Some("atajo ocupado: Impr Pant")
    );
    let status = state.shortcut_status();
    assert!(status.contains("Capturar"), "{status}");
    assert!(status.contains("no registrado"), "{status}");
    assert!(status.contains("atajo ocupado"), "{status}");
    assert!(status.contains("Ajustes → Atajos"), "{status}");

    state.register_missing(&specs, |_, _, _live| Ok(()));
    assert!(state.shortcut_failures().is_empty());
    assert_eq!(
        state.shortcut_status(),
        format!(
            "{} aceptó 4 de 4 registros. La entrega de las teclas no está verificada.",
            crate::hotkeys::registration_actor()
        )
    );
}

#[test]
fn stored_spanish_defaults_translate_to_canonical_chords() {
    assert_eq!(
        parse_hotkey("Impr Pant").unwrap().to_string(),
        "printscreen"
    );
    assert_eq!(
        parse_hotkey("Ctrl+Impr Pant").unwrap().to_string(),
        "ctrl+printscreen"
    );
    assert_eq!(
        parse_hotkey("Ctrl+Alt+Impr Pant").unwrap().to_string(),
        "ctrl+alt+printscreen"
    );
    assert_eq!(parse_hotkey("ctrl+f9").unwrap().to_string(), "ctrl+f9");
    assert!(parse_hotkey("no es un atajo").is_err());
}

/// HK-ATOMIC-01: Ctrl+S pertenece a la ventana en todos los campos, no
/// solo en el de guardado: ningún registro global puede quedárselo.
#[test]
fn ctrl_s_is_reserved_for_the_window_in_every_field() {
    assert!(hotkey_route("ctrl+s").is_err());
    assert!(hotkey_route("Ctrl+S").is_err());
    // Se sigue pudiendo mostrar y comparar: la reserva es del registro.
    assert_eq!(parse_hotkey("ctrl+s").unwrap().to_string(), "ctrl+s");
    assert!(matches!(hotkey_route("ctrl+f9"), Ok(HotkeyRoute::Window)));
}

/// La alternativa solo se ofrece cuando de verdad hace falta y se registra:
/// nunca se promete si ya es el atajo configurado o si Impr Pant está libre.
#[test]
fn the_alternate_capture_is_only_offered_when_printscreen_is_blocked() {
    assert!(alternate_capture_wanted(
        true,
        false,
        true,
        false,
        "Impr Pant"
    ));
    assert!(alternate_capture_wanted(
        true,
        false,
        true,
        false,
        "printscreen"
    ));
    assert!(
        alternate_capture_wanted(false, false, false, false, "Impr Pant"),
        "si el registro propio de Impr Pant falló también hace falta"
    );
    assert!(!alternate_capture_wanted(
        false,
        false,
        true,
        false,
        "Impr Pant"
    ));
    assert!(!alternate_capture_wanted(
        true,
        false,
        true,
        false,
        RESERVE_CAPTURE
    ));
    assert!(!alternate_capture_wanted(
        true, false, true, false, "ctrl+f9"
    ));
    assert_eq!(
        State::default().alternate_capture(),
        None,
        "sin registro real no se promete la alternativa"
    );
}

/// En Wayland el portal puede aceptar el ID y dejar la tecla vacía: la
/// alternativa se registra igualmente, sin depender del Ok de Rune.
#[test]
fn the_portal_unverified_capture_keeps_the_alternate() {
    assert!(alternate_capture_wanted(
        false,
        false,
        true,
        true,
        "Impr Pant"
    ));
    assert!(alternate_capture_wanted(
        false,
        false,
        true,
        true,
        "printscreen"
    ));
    assert!(!alternate_capture_wanted(
        false, false, true, true, "ctrl+f9"
    ));
    assert!(!alternate_capture_wanted(
        false,
        false,
        true,
        true,
        RESERVE_CAPTURE
    ));
}

/// Con política de equipo bloqueante (`MakePrintScreenKeyYieldable=0`)
/// Windows retiene Impr Pant aunque HKCU valga 0: la alternativa se conserva.
#[test]
fn a_blocking_policy_keeps_the_alternate() {
    assert!(alternate_capture_wanted(
        false,
        true,
        true,
        false,
        "Impr Pant"
    ));
    assert!(alternate_capture_wanted(
        true,
        true,
        true,
        false,
        "Impr Pant"
    ));
    assert!(
        !alternate_capture_wanted(false, true, true, false, RESERVE_CAPTURE),
        "si el atajo ya es la alternativa no se registra dos veces"
    );
    assert!(!alternate_capture_wanted(
        false, true, true, false, "ctrl+f9"
    ));
}

/// Los IDs del portal y de KDE no dependen de la combinación elegida y las
/// peticiones de refuerzo solo incluyen atajos aceptados.
#[cfg(target_os = "linux")]
#[test]
fn portal_ids_are_stable_and_cover_the_accepted_shortcuts() {
    assert_eq!(ShortcutAction::Replace.portal_id(), PORTAL_ID_CAPTURE);
    assert_eq!(ShortcutAction::Session.portal_id(), PORTAL_ID_SESSION);
    assert_eq!(ShortcutAction::Finish.portal_id(), PORTAL_ID_FINISH);
    assert_eq!(ShortcutAction::Save.portal_id(), PORTAL_ID_SAVE);
    assert!(!ShortcutAction::Replace.portal_description().is_empty());

    let mut state = State::default();
    let specs = state.hotkey_specs();
    state.register_missing(&specs, |_, _, _| Ok(()));
    let requests = state.kde_shortcut_requests();
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[0].action_id, PORTAL_ID_CAPTURE);
    assert_eq!(requests[0].chord, "printscreen");
    assert_eq!(requests[1].action_id, PORTAL_ID_SESSION);
    assert_eq!(requests[1].chord, "ctrl+printscreen");
    assert_eq!(requests[2].action_id, PORTAL_ID_FINISH);
    assert_eq!(requests[2].chord, "ctrl+shift+printscreen");
    assert_eq!(requests[3].action_id, PORTAL_ID_SAVE);
    assert_eq!(requests[3].chord, "ctrl+shift+s");
}

/// Un atajo que KDE deja sin tecla activa deja de anunciarse como aceptado y
/// muestra el motivo; un resultado de una generación vieja se ignora.
#[cfg(target_os = "linux")]
#[test]
fn kde_unactivated_shortcuts_become_honestly_refused() {
    use crate::platform::{KdeShortcutOutcome, KdeShortcutState};
    let mut state = State::default();
    let specs = state.hotkey_specs();
    state.register_missing(&specs, |_, _, _| Ok(()));
    state.kde_shortcut_generation = 2;
    state.finish_kde_shortcut_reinforcement(
        1,
        vec![KdeShortcutOutcome {
            slot: 0,
            state: KdeShortcutState::NotActive("sin tecla".into()),
        }],
    );
    assert_eq!(
        state.shortcut_health()[0].state,
        crate::hotkeys::ShortcutState::Accepted
    );
    state.finish_kde_shortcut_reinforcement(
        2,
        vec![KdeShortcutOutcome {
            slot: 0,
            state: KdeShortcutState::NotActive("sin tecla".into()),
        }],
    );
    let health = state.shortcut_health();
    assert_eq!(health[0].state, crate::hotkeys::ShortcutState::Refused);
    assert_eq!(health[0].reason.as_deref(), Some("sin tecla"));
    assert_eq!(health[1].state, crate::hotkeys::ShortcutState::Accepted);
}

/// La alternativa es un atajo de ventana normal (con modificador), no el
/// caso especial de Impr Pant del host de hilo.
#[test]
fn the_alternate_capture_is_a_real_window_hotkey() {
    assert!(matches!(
        hotkey_route(RESERVE_CAPTURE),
        Ok(HotkeyRoute::Window)
    ));
    assert_eq!(
        parse_hotkey(RESERVE_CAPTURE).unwrap().to_string(),
        "ctrl+alt+x"
    );
}

/// La alternativa persistida manda; Ctrl+Alt+X queda como reserva y se
/// descartan la propia captura, las repetidas y las inválidas.
#[test]
fn the_saved_fallback_goes_first_and_ctrl_alt_x_stays_as_reserve() {
    let mut prefs = Preferences::default();
    assert_eq!(prefs.hotkeys.capture_fallback, "Ctrl+Alt+C");
    assert_eq!(
        capture_fallback_candidates(&prefs, "Impr Pant"),
        ["Ctrl+Alt+C", "Ctrl+Alt+X"]
    );
    // Si la alternativa es el atajo de captura, no se registra dos veces.
    assert_eq!(
        capture_fallback_candidates(&prefs, "Ctrl+Alt+C"),
        ["Ctrl+Alt+X"]
    );
    prefs.hotkeys.capture_fallback = "Ctrl+Alt+X".into();
    assert_eq!(
        capture_fallback_candidates(&prefs, "Impr Pant"),
        ["Ctrl+Alt+X"],
        "la reserva repetida se descarta"
    );
    prefs.hotkeys.capture_fallback = "no es un atajo".into();
    assert_eq!(
        capture_fallback_candidates(&prefs, "Impr Pant"),
        ["Ctrl+Alt+X"],
        "una alternativa inválida no oculta la reserva"
    );
}

/// Si Ctrl+Alt+C está ocupada se registra Ctrl+Alt+X, y se informan ambas
/// cuando ninguna se puede registrar.
#[test]
fn the_alternate_falls_back_to_the_reserve_and_reports_failures() {
    let candidates = ["Ctrl+Alt+C".to_string(), "Ctrl+Alt+X".to_string()];
    let (chosen, failures) = first_registrable(&candidates, |candidate| {
        if candidate == "Ctrl+Alt+C" {
            Err("ocupada".into())
        } else {
            Ok(())
        }
    });
    assert_eq!(chosen.as_deref(), Some("Ctrl+Alt+X"));
    assert_eq!(
        failures,
        [("Ctrl+Alt+C".to_string(), "ocupada".to_string())]
    );

    let (chosen, failures) =
        first_registrable(&candidates, |candidate| Err(format!("{candidate} ocupada")));
    assert_eq!(chosen, None);
    assert_eq!(failures.len(), 2, "se informan las dos, no solo la última");
}

/// La sonda usa un id temporal inyectado: un fallo se informa y Impr Pant no
/// se sondea (va al hilo propio). Sin tocar Windows en la prueba.
#[test]
fn the_hotkey_probe_reports_failure_and_skips_print_screen() {
    let mut probed = Vec::new();
    assert_eq!(
        probe_hotkey("Ctrl+Alt+C", |value| {
            probed.push(value.to_string());
            Ok(())
        }),
        Ok(())
    );
    assert_eq!(probed, ["Ctrl+Alt+C"]);

    let error = probe_hotkey("Ctrl+Alt+F9", |_| Err("ocupado (1409)".into()));
    assert_eq!(error, Err("ocupado (1409)".into()));

    // En Windows Impr Pant sin modificadores se prueba con su registro real
    // de hilo; en Linux no hay host de hilo y la sonda lo registra como un
    // atajo de ventana normal.
    #[cfg(windows)]
    assert_eq!(
        probe_hotkey("Impr Pant", |_| panic!("no debe sondear Impr Pant")),
        Ok(())
    );
    #[cfg(not(windows))]
    assert_eq!(
        probe_hotkey("Impr Pant", |value| {
            assert_eq!(value, "Impr Pant");
            Ok(())
        }),
        Ok(())
    );
}

/// Solo la acción por defecto del diálogo autoriza escribir el registro.
#[test]
fn only_the_confirmed_dialog_allows_the_printscreen_write() {
    assert!(printscreen_write_confirmed(Some(0)));
    assert!(!printscreen_write_confirmed(Some(1)), "Cancelar no escribe");
    assert!(
        !printscreen_write_confirmed(None),
        "cerrar el diálogo no escribe"
    );
}

/// La reversión reconstruye el valor exacto guardado, incluidos 0, 1 y 7,
/// y distingue «ausente» de «presente con valor».
#[test]
fn the_revert_restores_the_exact_previous_value() {
    assert_eq!(
        previous_from_backup(true, true, Some(1)),
        Some(printscreen::Previous::Value(1))
    );
    assert_eq!(
        previous_from_backup(true, true, Some(0)),
        Some(printscreen::Previous::Value(0))
    );
    assert_eq!(
        previous_from_backup(true, true, Some(7)),
        Some(printscreen::Previous::Value(7))
    );
    assert_eq!(
        previous_from_backup(true, false, None),
        Some(printscreen::Previous::Missing)
    );
    assert_eq!(previous_from_backup(false, true, Some(1)), None);
    assert_eq!(
        previous_from_backup(true, true, None),
        None,
        "un respaldo incompleto no se revierte a ciegas"
    );
}

/// El registro manda sobre el espejo: rehidratarlo copia todos los campos y
/// un registro inactivo deja el espejo inactivo.
#[test]
fn the_mirror_is_rehydrated_from_the_canonical_record() {
    let mut prefs = Preferences::default();
    let record = printscreen::Record {
        active: true,
        previous: printscreen::Previous::Value(1),
        written: 0,
        origin: Some(printscreen::Origin::Installer),
        changed_at: Some(1_700_000_000),
        last_change: Some(preferences::PrintScreenChange::Applied),
    };
    assert!(mirror_record(&mut prefs, Some(&record)));
    assert!(prefs.printscreen_backup_active);
    assert!(prefs.printscreen_was_present);
    assert_eq!(prefs.printscreen_previous, Some(1));
    assert_eq!(prefs.printscreen_written_value, Some(0));
    assert_eq!(
        prefs.printscreen_origin,
        Some(preferences::PrintScreenOrigin::Installer)
    );
    assert_eq!(
        prefs.printscreen_last_change,
        Some(preferences::PrintScreenChange::Applied)
    );
    assert!(!mirror_record(&mut prefs, Some(&record)), "idempotente");

    let inactive = printscreen::Record {
        active: false,
        ..record
    };
    assert!(mirror_record(&mut prefs, Some(&inactive)));
    assert!(!prefs.printscreen_backup_active);
    assert_eq!(prefs.printscreen_previous, None);
    assert_eq!(prefs.printscreen_written_value, None);
}

/// El estado publicado refleja si hay reversión disponible.
#[test]
fn the_published_state_reflects_revertibility() {
    let mut state = State::default();
    assert!(!state.printscreen_can_revert());
    state.preferences.printscreen_backup_active = true;
    assert!(state.printscreen_can_revert());
}

/// La reconciliación de arranque solo se lanza con ventana real: un estado
/// headless no la marca como hecha ni toca el registro.
#[test]
fn the_startup_reconciliation_is_not_started_headless() {
    let mut state = State::default();
    state.reconcile_printscreen_startup();
    assert!(
        !state.printscreen_reconciled,
        "sin ventana real no se decide ni se escribe"
    );
}

/// El cableado del arranque reconcilia (mantener/liberar) y ya no usa el
/// arreglo automático que escribía 0 por su cuenta.
#[test]
fn the_startup_reconciles_instead_of_taking_print_screen() {
    let production = ui_source("run");
    assert!(production.contains("s.reconcile_printscreen_startup()"));
    assert!(!production.contains("enqueue_printscreen_startup"));
    let setting = ui_source("printscreen_setting");
    assert!(setting.contains("printscreen::reconcile("));
}

/// El aviso de reconciliación solo informa de lo que pasó: mantener o no
/// hacer nada no inventa un aviso; el desajuste y el bloqueo sí.
#[test]
fn the_reconcile_notice_reports_only_what_happened() {
    let record = printscreen::Record {
        active: true,
        previous: printscreen::Previous::Value(1),
        written: 0,
        origin: Some(printscreen::Origin::Installer),
        changed_at: None,
        last_change: None,
    };
    let kept = printscreen::ReconcileReport {
        action: printscreen::ReconcileAction::Kept,
        record: Some(record.clone()),
        migrated: false,
        conflict: false,
    };
    assert_eq!(reconcile_notice(&kept, "Ctrl+Alt+C"), "");

    let mismatch = printscreen::ReconcileReport {
        action: printscreen::ReconcileAction::Mismatch {
            current: Some(1),
            written: 0,
        },
        record: Some(record),
        migrated: false,
        conflict: false,
    };
    let notice = reconcile_notice(&mismatch, "Ctrl+Alt+C");
    assert!(notice.to_lowercase().contains("no se restaura"), "{notice}");

    let blocked = printscreen::ReconcileReport {
        action: printscreen::ReconcileAction::Blocked,
        record: None,
        migrated: false,
        conflict: false,
    };
    let notice = reconcile_notice(&blocked, "Ctrl+Alt+C");
    assert!(notice.contains("Ctrl+Alt+C"), "{notice}");
    assert!(notice.contains("Ctrl+Alt+X"), "{notice}");
}

/// Una toma fallida revierte el atajo; una liberación fallida no.
#[test]
fn only_a_failed_take_reverts_the_capture_hotkey() {
    use printscreen::TakeOutcome;
    assert!(TakeOutcome::Blocked.failed());
    assert!(TakeOutcome::Unreadable("sin acceso".into()).failed());
    assert!(TakeOutcome::RecordFailed("clave".into()).failed());
    assert!(
        TakeOutcome::WriteFailed {
            error: "bloqueada".into(),
            record_cleared: Ok(()),
            record: printscreen::Record {
                active: true,
                previous: printscreen::Previous::Value(1),
                written: 0,
                origin: None,
                changed_at: None,
                last_change: None,
            },
        }
        .failed()
    );
    assert!(!TakeOutcome::NothingToClaim.failed());
    assert!(TakeOutcome::NothingToClaim.available());
}

/// El valor ausente del registro es el defecto de Windows 11 (Recortes):
/// el aviso y la entrega bloqueada salen de ahí, no de un texto fijo.
#[test]
fn a_missing_printscreen_value_keeps_the_honest_notice_and_delivery() {
    let missing = printscreen::classify(Ok(None));
    assert_eq!(missing.summary(), printscreen::Summary::Undefined);
    assert!(missing.needs_fix());
    assert!(crate::hotkeys::printscreen_delivery(missing.needs_fix()).is_blocked());
    let enabled = printscreen::classify(Ok(Some(1)));
    assert!(enabled.needs_fix());
    let disabled = printscreen::classify(Ok(Some(0)));
    assert!(!disabled.needs_fix());
    assert!(!crate::hotkeys::printscreen_delivery(disabled.needs_fix()).is_blocked());
}

/// HK-ATOMIC-01: la cabecera separa registro de entrega; nunca un «4/4»
/// que se lea como «todo funciona».
#[test]
fn shortcut_status_separates_registration_from_delivery() {
    let mut state = State::default();
    let specs = state.hotkey_specs();
    state.register_missing(&specs, |_, _, _| Ok(()));
    assert_eq!(
        state.shortcut_status(),
        format!(
            "{} aceptó 4 de 4 registros. La entrega de las teclas no está verificada.",
            crate::hotkeys::registration_actor()
        )
    );

    state.printscreen = Some(printscreen::SnippingState::Enabled);
    let status = state.shortcut_status();
    assert!(status.contains("la recibe Recortes de Windows"), "{status}");
    assert!(status.contains("no la verá"), "{status}");
    assert!(!status.contains("4/4"), "{status}");
}

/// HK-02: solo Impr Pant sin modificadores va al host de hilo; el resto
/// conserva el registro por ventana (RC-02 midió que con modificador la
/// ventana sí retiene la tecla).
#[test]
fn hotkey_route_sends_only_plain_printscreen_to_the_thread_host() {
    // En Windows Impr Pant desnudo va al host de hilo (RC-02); en Linux no
    // existe ese host y Rune lo registra como atajo de ventana.
    #[cfg(windows)]
    {
        assert!(matches!(
            hotkey_route("Impr Pant"),
            Ok(HotkeyRoute::Thread(chord)) if chord.needs_thread_hotkey()
        ));
        assert!(matches!(
            hotkey_route("printscreen"),
            Ok(HotkeyRoute::Thread(_))
        ));
    }
    #[cfg(not(windows))]
    {
        assert_eq!(hotkey_route("Impr Pant"), Ok(HotkeyRoute::Window));
        assert_eq!(hotkey_route("printscreen"), Ok(HotkeyRoute::Window));
    }
    for value in [
        "Ctrl+Impr Pant",
        "Ctrl+Alt+Impr Pant",
        "ctrl+f9",
        "Ctrl+Alt+X",
    ] {
        assert_eq!(hotkey_route(value), Ok(HotkeyRoute::Window), "{value}");
    }
    assert!(hotkey_route("no es un atajo").is_err());
    assert!(hotkey_route("").is_err());
}

/// HK-02: al re-registrar, la ranura suelta el host anterior y se queda
/// vacía (nunca conserva el hilo viejo junto al nuevo). El host de hilo solo
/// existe en Windows; en Linux el atajo lo registra Rune en el hilo de UI.
#[cfg(windows)]
#[test]
fn releasing_a_slot_stops_its_thread_host() {
    use std::sync::atomic::Ordering;

    let (host, ended) = crate::hotkey_host::test_support::fake_host();
    let mut live = LiveHotkeys::default();
    live.thread[0] = Some(host);
    assert!(live.is_registered(0));
    live.release(None, 0);
    assert!(!live.is_registered(0));
    assert!(
        ended.load(Ordering::SeqCst),
        "release debe esperar a que el hilo termine"
    );
    // Sin host, soltar otra vez no hace nada (idempotente).
    live.release(None, 0);
}

#[test]
fn hotkey_specs_follow_the_loaded_preferences() {
    let mut state = State::default();
    assert_eq!(state.hotkey_specs()[0].1, "Impr Pant");
    state.preferences.hotkeys.session_toggle = "alt+f10".into();
    state.preferences.hotkeys.session_finish = "alt+f11".into();
    let specs = state.hotkey_specs();
    assert_eq!(specs[1].0, ShortcutAction::Session);
    assert_eq!(specs[1].1, "alt+f10");
    assert_eq!(specs[2].0, ShortcutAction::Finish);
    assert_eq!(specs[2].1, "alt+f11");
    assert_eq!(state.session_shortcut_label(), "alt+f10");
    // Con sesión activa se anuncia el atajo que la finaliza.
    state.batch.toggle_session();
    assert_eq!(state.session_shortcut_label(), "alt+f11");
}

/// `hotkey_field_index` y `hotkey_values` no pueden desalinearse: el plan
/// atómico recibe el índice del campo que el usuario cambió.
#[test]
fn hotkey_field_indices_match_their_values() {
    let prefs = Preferences::default();
    let values = hotkey_values(&prefs);
    for field in settings::HotkeyField::ALL {
        let index = hotkey_field_index(field).expect("los cuatro campos de ALL son globales");
        assert_eq!(values[index], field.get(&prefs.hotkeys), "{field:?}");
    }
    assert_eq!(settings::HotkeyField::ALL.len(), ACTION_COUNT);
    assert_eq!(
        hotkey_field_index(settings::HotkeyField::CaptureFallback),
        None,
        "la alternativa no ocupa ranura fija"
    );
}

/// El plan atómico cubre la ranura nueva: cambiar solo la finalización
/// suelta esa ranura y registra la nueva, sin tocar las demás.
#[test]
fn the_atomic_plan_covers_the_finish_slot() {
    use crate::hotkeys::{ReregistrationStep, plan_reregistration};

    let before = Preferences::default();
    let mut after = before.clone();
    after.hotkeys.session_finish = "Ctrl+Alt+F10".into();
    let current = hotkey_values(&before).map(Some);
    let index = hotkey_field_index(settings::HotkeyField::SessionFinish).expect("ranura global");
    let plan = plan_reregistration(&current, &[(index, hotkey_values(&after)[index].clone())])
        .expect("plan válido");
    assert_eq!(plan.released(), vec![index]);
    assert_eq!(
        plan.steps()
            .iter()
            .filter(
                |step| step.index() == index && matches!(step, ReregistrationStep::Register { .. })
            )
            .count(),
        1
    );
    assert!(
        plan.rollback_steps()
            .iter()
            .all(|step| step.index() == index)
    );
}

#[test]
fn hud_keeps_the_dark_default_and_follows_light_preferences() {
    let hud = Hud::default();
    assert_eq!(hud.theme, Theme::Dark);
    assert_eq!(hud.shortcut, preferences::DEFAULT_HOTKEY_SESSION_FINISH);
    assert!(settings::theme_is_dark(hud.theme, false));
    assert!(!settings::theme_is_dark(Theme::Light, true));
}

fn scratch(tag: &str) -> PathBuf {
    let temp = std::env::temp_dir();
    let preferred = temp.join("opencode");
    let base = if preferred.is_dir() { preferred } else { temp };
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = base.join(format!(
        "capturador-ui-test-{}-{unique}-{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn runtime_status_reflects_busy_and_sorted_history_selection() {
    let mut state = State::default();
    let status = state.runtime_status();
    assert!(!status.busy);
    assert!(status.history_selected_ids.is_empty());

    state.busy = true;
    state.history_selected.insert(4);
    state.history_selected.insert(2);
    let status = state.runtime_status();
    assert!(status.busy);
    assert_eq!(status.history_selected_ids, vec![2, 4]);
}

#[test]
fn history_selection_is_explicit_and_toggled_by_id() {
    let mut state = State::default();
    state.history_entries = vec![
        HistoryEntry {
            id: 7,
            created_unix_ms: 0,
            width: 2,
            height: 1,
            bytes: 10,
            checksum: "00".into(),
            origin_name: "a.png".into(),
        },
        HistoryEntry {
            id: 9,
            created_unix_ms: 1,
            width: 1,
            height: 1,
            bytes: 5,
            checksum: "01".into(),
            origin_name: "b.png".into(),
        },
    ];
    assert_eq!(state.history_selected_count(), 0);
    state.toggle_history_entry(9);
    assert!(state.history_entry_selected(9));
    assert!(!state.history_entry_selected(7));
    state.select_all_history();
    assert_eq!(state.history_selected_count(), 2);
    state.toggle_history_entry(9);
    assert_eq!(state.history_selected_count(), 1);
    state.clear_history_selection();
    assert_eq!(state.history_selected_count(), 0);
}

#[test]
fn history_search_and_filters_are_local_and_reversible() {
    let mut state = State::default();
    assert!(!state.history_filter_active());
    state.history_edit.text = "informe".into();
    assert!(state.history_filter_active());
    assert_eq!(state.history_query(), "informe");

    state.history_filter_large();
    // No host handle: the refresh is a no-op, but the filter itself is set.
    assert!(state.history_filter.min_width == Some(1000));
    assert!(state.history_filter.min_height == Some(1000));

    state.history_filter_last_day();
    assert!(state.history_filter.since_unix_ms.is_some());

    state.clear_history_filter();
    assert!(!state.history_filter.is_active());
    // The typed text is kept; only the filters are dropped.
    assert_eq!(state.history_query(), "informe");
}

#[test]
fn restoring_without_selection_only_sets_a_notice() {
    let mut state = State::default();
    state.restore_history_selection();
    assert!(state.history_notice.contains("Selecciona al menos una"));
    assert!(state.history_notice.contains("recuperarla"));
}

#[test]
fn applied_relaectura_is_the_only_branch_that_reports_success() {
    let applied = printscreen_change_notice(
        PrintScreenChange::UseCapturador,
        &printscreen::Verification::Applied,
        &Ok(()),
    );
    assert!(applied.contains("Se escribió 0"), "{applied}");
    assert!(
        applied.contains("cerrar sesión"),
        "el aviso de éxito conserva el requisito de sesión nueva: {applied}"
    );
    assert!(
        applied.contains("relectura lo confirma"),
        "el éxito solo puede apoyarse en la relectura: {applied}"
    );
    assert!(
        !applied.contains("asignado a Capturador"),
        "no puede dar la tecla por asignada: {applied}"
    );
}

#[test]
fn not_applied_says_what_was_read_and_keeps_the_backup_for_reverting() {
    let enabled = printscreen_change_notice(
        PrintScreenChange::UseCapturador,
        &printscreen::Verification::NotApplied(printscreen::SnippingState::Enabled),
        &Ok(()),
    );
    assert!(enabled.contains("No se aplicó"), "{enabled}");
    assert!(
        enabled.contains("Recortes"),
        "debe decir qué se releyó: {enabled}"
    );
    assert!(
        enabled.contains("respaldo") && enabled.contains("revertirlo"),
        "el respaldo sigue disponible: {enabled}"
    );
    assert!(!enabled.contains("asignado a Capturador"), "{enabled}");
    assert!(
        !enabled.contains("Se escribió 0"),
        "un fallo de relectura no puede sonar a éxito: {enabled}"
    );

    let missing = printscreen_change_notice(
        PrintScreenChange::UseCapturador,
        &printscreen::Verification::NotApplied(printscreen::SnippingState::Missing),
        &Ok(()),
    );
    assert!(missing.contains("no está definido"), "{missing}");
    assert!(!missing.contains("asignado a Capturador"), "{missing}");
}

#[test]
fn unreadable_relaectura_names_the_error_and_the_way_out() {
    let notice = printscreen_change_notice(
        PrintScreenChange::UseCapturador,
        &printscreen::Verification::Unreadable("acceso denegado".into()),
        &Ok(()),
    );
    assert!(notice.contains("acceso denegado"), "{notice}");
    assert!(
        notice.to_lowercase().contains("no se pudo releer"),
        "debe nombrar el fallo de relectura: {notice}"
    );
    assert!(
        notice.contains("revertir"),
        "debe ofrecer revertir el respaldo: {notice}"
    );
    assert!(!notice.contains("asignado a Capturador"), "{notice}");
}

#[test]
fn a_failed_reregistration_is_appended_without_inventing_success() {
    let failed: Result<(), String> = Err("conflicto con otro atajo".into());
    let applied = printscreen_change_notice(
        PrintScreenChange::UseCapturador,
        &printscreen::Verification::Applied,
        &failed,
    );
    assert!(applied.contains("Se escribió 0"), "{applied}");
    assert!(applied.contains("conflicto con otro atajo"), "{applied}");
    assert!(applied.contains("cerrar sesión"), "{applied}");

    let pending = printscreen_change_notice(
        PrintScreenChange::UseCapturador,
        &printscreen::Verification::NotApplied(printscreen::SnippingState::Enabled),
        &failed,
    );
    assert!(pending.contains("No se aplicó"), "{pending}");
    assert!(pending.contains("conflicto con otro atajo"), "{pending}");
    assert!(!pending.contains("asignado a Capturador"), "{pending}");
}

#[test]
fn restore_verification_accepts_only_the_previous_value_or_its_absence() {
    use printscreen::Verification;
    assert_eq!(
        verify_restore(printscreen::Previous::Value(1), Ok(Some(1))),
        Verification::Applied
    );
    assert_eq!(
        verify_restore(printscreen::Previous::Value(0), Ok(Some(0))),
        Verification::Applied
    );
    assert_eq!(
        verify_restore(printscreen::Previous::Missing, Ok(None)),
        Verification::Applied
    );
    // Un valor en 0 no confirma una reversión cuyo original no existía.
    assert_eq!(
        verify_restore(printscreen::Previous::Missing, Ok(Some(0))),
        Verification::NotApplied(printscreen::SnippingState::Disabled)
    );
    assert_eq!(
        verify_restore(printscreen::Previous::Value(1), Ok(None)),
        Verification::NotApplied(printscreen::SnippingState::Missing)
    );
    assert_eq!(
        verify_restore(printscreen::Previous::Value(1), Ok(Some(0))),
        Verification::NotApplied(printscreen::SnippingState::Disabled)
    );
    assert_eq!(
        verify_restore(printscreen::Previous::Value(0), Ok(None)),
        Verification::NotApplied(printscreen::SnippingState::Missing)
    );
    assert_eq!(
        verify_restore(printscreen::Previous::Missing, Err("sin acceso".into())),
        Verification::Unreadable("sin acceso".into())
    );
}

#[test]
fn restored_relaectura_is_the_only_revert_branch_that_reports_success() {
    let applied = printscreen_change_notice(
        PrintScreenChange::Revert,
        &printscreen::Verification::Applied,
        &Ok(()),
    );
    assert!(applied.contains("revertido"), "{applied}");
    assert!(
        applied.to_lowercase().contains("relectura"),
        "el éxito se apoya en la relectura: {applied}"
    );
    assert!(
        applied.contains("cerrar sesión"),
        "la reversión también puede necesitar sesión nueva: {applied}"
    );
    assert!(!applied.contains("asignado a Capturador"), "{applied}");
    assert!(
        !applied.contains("Se escribió 0"),
        "revertir no escribe 0: {applied}"
    );
}

#[test]
fn a_failed_revert_shows_the_read_state_and_keeps_the_backup() {
    let pending = printscreen_change_notice(
        PrintScreenChange::Revert,
        &printscreen::Verification::NotApplied(printscreen::SnippingState::Disabled),
        &Ok(()),
    );
    assert!(pending.contains("No se aplicó la reversión"), "{pending}");
    assert!(
        pending.contains("disponible para Capturador"),
        "debe nombrar el estado releído: {pending}"
    );
    assert!(
        pending.contains("respaldo") && pending.contains("reintentar la reversión"),
        "el respaldo debe seguir disponible: {pending}"
    );
    assert!(!pending.contains("asignado a Capturador"), "{pending}");
    assert!(!pending.contains("revertido:"), "{pending}");

    let unreadable = printscreen_change_notice(
        PrintScreenChange::Revert,
        &printscreen::Verification::Unreadable("clave bloqueada".into()),
        &Ok(()),
    );
    assert!(unreadable.contains("clave bloqueada"), "{unreadable}");
    assert!(
        unreadable.contains("respaldo"),
        "sin relectura el respaldo se conserva: {unreadable}"
    );
    assert!(!unreadable.contains("revertido"), "{unreadable}");
}

#[test]
fn auto_hide_needs_the_preference_a_blur_and_an_idle_panel() {
    let mut state = State::default();
    assert!(!should_auto_hide(&state, false));
    state.preferences.auto_hide_panel = true;
    assert!(!should_auto_hide(&state, true));
    assert!(should_auto_hide(&state, false));
    state.busy = true;
    assert!(!should_auto_hide(&state, false));
}

#[test]
fn hiding_the_panel_keeps_the_batch_selection_and_session() {
    let mut state = State::default();
    state.batch.complete(test_item(1), false);
    state.batch.complete(test_item(2), true);
    state.batch.toggle_session();
    state.panel_selected.insert(2);
    let paths = state.batch.paths();
    state.hide_panel();
    assert_eq!(state.batch.paths(), paths);
    assert!(state.batch.in_session());
    assert!(state.panel_is_selected(2));
}

#[test]
fn demo_hook_without_demo_keeps_settings_closed() {
    assert!(!demo_hook(None, None).open_settings);
    assert!(!demo_hook(None, Some("claro")).open_settings);
    assert_eq!(demo_hook(None, None), DemoHook::default());
}

#[test]
fn demo_hook_with_demo_opens_settings() {
    assert!(demo_hook(Some("vacio"), None).open_settings);
    assert!(demo_hook(Some("lote"), Some("claro")).open_settings);
    assert!(!demo_hook(Some("vacio"), None).light_theme);
}

#[test]
fn demo_hook_light_theme_accepts_claro_and_light() {
    for value in ["claro", "light"] {
        let hook = demo_hook(Some("uno"), Some(value));
        assert!(hook.light_theme, "«{value}» debe pedir el tema claro");
    }
    assert!(!demo_hook(Some("uno"), Some("oscuro")).light_theme);
}

#[test]
fn demo_preferences_match_the_panel_theme_only_in_demo() {
    let base = Preferences::default();
    let normal = demo_preferences(base.clone(), demo_hook(None, None));
    assert_eq!(normal, base, "sin demo no se altera nada");
    let light = demo_preferences(base.clone(), demo_hook(Some("uno"), Some("claro")));
    assert_eq!(light.theme, Theme::Light);
    assert_eq!(light.language, base.language);
}

#[test]
fn demo_toggles_seed_auto_hide_panel_only_when_asked() {
    let base = Preferences::default();
    let on = demo_preferences(
        base.clone(),
        demo_hook_with_env(Some("lote"), None, Some("on"), None),
    );
    assert!(on.auto_hide_panel);
    let off = demo_preferences(
        Preferences {
            auto_hide_panel: true,
            ..base.clone()
        },
        demo_hook_with_env(Some("lote"), None, Some("off"), None),
    );
    assert!(!off.auto_hide_panel);
    let untouched = demo_preferences(
        base.clone(),
        demo_hook_with_env(Some("lote"), None, Some("quizá"), None),
    );
    assert_eq!(untouched, base, "un valor desconocido no siembra nada");
    assert!(!demo_hook(None, None).toggles.is_some());
}

#[test]
fn demo_choice_opens_the_row_and_highlights_the_current_value() {
    for (value, expected) in [
        ("tema", DemoChoice::Tema),
        ("idioma", DemoChoice::Idioma),
        ("retencion-dias", DemoChoice::RetencionDias),
    ] {
        let hook = demo_hook_with_env(Some("lote"), None, None, Some(value));
        assert_eq!(hook.choice, Some(expected), "«{value}» abre su fila");
    }
    assert_eq!(
        demo_hook_with_env(Some("lote"), None, None, Some("otra")).choice,
        None,
        "un nombre desconocido no abre nada"
    );

    let mut prefs = Preferences::default();
    prefs.theme = Theme::Light;
    let mut settings = settings::Settings::with_preferences(prefs.clone(), Arc::new(|_| {}));
    DemoChoice::Tema.apply(&mut settings, &prefs);
    assert_eq!(settings.section(), settings::Section::General);
    assert_eq!(
        settings
            .open_choice()
            .map(|open| (open.section, open.row, open.highlight)),
        Some((settings::Section::General, "tema", 1))
    );
}

#[test]
fn panel_thumbnail_cache_is_bounded_even_with_a_long_batch() {
    let mut state = State::default();
    for id in 1..=40 {
        state.batch.complete(test_item(id), true);
    }
    state.sync_thumbs();
    let cached = state.thumbs.borrow().len();
    assert!(
        cached <= PANEL_THUMB_CACHE_LIMIT,
        "se cachearon {cached} miniaturas para un lote de 40"
    );
    assert_eq!(state.thumbs.borrow().len(), PANEL_THUMB_CACHE_LIMIT);
}

/// La escala que llega del evento de geometría es la que usan las
/// miniaturas: 112 pt se rasterizan a 112 * escala px (nítidas a 175/200 %).
#[test]
fn panel_scale_feeds_the_thumbnail_requests() {
    let mut state = State::default();
    state.sync_thumbs();
    assert_eq!(
        state.thumbs.borrow().scale(),
        1.0,
        "sin evento de geometría se usa la escala de referencia"
    );

    apply_panel_scale(&mut state, 1.75);
    assert_eq!(state.thumb_scale, 1.75);
    assert_eq!(
        state.thumbs.borrow().scale(),
        1.75,
        "sync_thumbs pide 112 * 1.75 px"
    );

    apply_panel_scale(&mut state, 2.0);
    assert_eq!(state.thumbs.borrow().scale(), 2.0);

    apply_panel_scale(&mut state, f64::NAN);
    assert_eq!(
        state.thumb_scale, 2.0,
        "una escala inválida no borra la última real"
    );
}

/// Borra el directorio único del almacén de prueba al salir del test,
/// también si una aserción falla.
struct StoreCleanup(PathBuf);

impl Drop for StoreCleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Almacén del lote con dos PNG opacos de `width`x1 en su directorio único.
fn store_with_two(
    width: u32,
) -> (
    Store,
    crate::batch::Capture,
    crate::batch::Capture,
    StoreCleanup,
) {
    let mut store = Store::new().expect("almacén temporal del lote");
    let row = vec![255u8; width as usize * 4];
    let first = store.record(width, 1, &row).expect("primera captura");
    let second = store.record(width, 1, &row).expect("segunda captura");
    let cleanup = StoreCleanup(
        first
            .path
            .parent()
            .expect("directorio del almacén")
            .to_path_buf(),
    );
    (store, first, second, cleanup)
}

#[test]
fn combine_batch_vertical_stacks_the_batch_into_one_capture() {
    let (store, first, second, _cleanup) = store_with_two(2);
    let mut state = State::default();
    state.batch.complete(first, true);
    state.batch.complete(second, true);
    state.store = Arc::new(Mutex::new(Some(store)));

    state.combine_batch(crate::combine::CombineLayout::Vertical);

    assert_eq!(state.batch.count(), 3, "la combinada se añade al lote");
    let combined = state.batch.last().expect("captura combinada");
    assert_eq!(combined.dimensions, (2, 2), "dos filas de 2x1");
    assert!(
        state.message.contains("2 capturas combinadas"),
        "{}",
        state.message
    );
}

#[test]
fn combine_batch_horizontal_joins_the_batch_into_one_capture() {
    let (store, first, second, _cleanup) = store_with_two(2);
    let mut state = State::default();
    state.batch.complete(first, true);
    state.batch.complete(second, true);
    state.store = Arc::new(Mutex::new(Some(store)));

    state.combine_batch(crate::combine::CombineLayout::Horizontal);

    assert_eq!(state.batch.count(), 3, "la combinada se añade al lote");
    let combined = state.batch.last().expect("captura combinada");
    assert_eq!(combined.dimensions, (4, 1), "dos columnas de 2x1");
}

#[test]
fn combine_batch_with_one_capture_leaves_the_batch_unchanged() {
    let mut state = State::default();
    state.batch.complete(test_item(1), true);
    let before = state.batch.paths();

    state.combine_batch(crate::combine::CombineLayout::Vertical);

    assert_eq!(state.batch.paths(), before);
    assert_eq!(state.batch.count(), 1);
    assert!(state.message.contains("2 capturas"), "{}", state.message);
}

/// Las guardas de `start_capture` en orden: `busy` manda y, sin él, la
/// falta de panel/ventana nativa impide arrancar.
#[test]
fn capture_refusals_follow_the_order_of_start_capture() {
    assert_eq!(capture_refusal(false, true, true), None);
    assert_eq!(
        capture_refusal(true, true, true),
        Some(CaptureRefusal::Busy)
    );
    assert_eq!(
        capture_refusal(false, false, true),
        Some(CaptureRefusal::NoRuntime)
    );
    assert_eq!(
        capture_refusal(false, true, false),
        Some(CaptureRefusal::NoRuntime)
    );
    assert_eq!(
        capture_refusal(true, false, false),
        Some(CaptureRefusal::Busy),
        "con busy no se llega a mirar el runtime"
    );
}

/// Una captura cuyo worker terminó sin entregar su actualización de fin no
/// puede bloquear el atajo para siempre: la siguiente pulsación la libera.
#[test]
fn a_wedged_capture_is_released_by_the_next_trigger() {
    let mut state = State::default();
    state.busy = true;
    let liveness = Arc::new(CaptureLiveness {
        running: AtomicBool::new(false),
        ended_at: Mutex::new(Some(
            Instant::now() - CAPTURE_STALE_GRACE - Duration::from_millis(1),
        )),
    });
    state.capture_run = Some(CaptureRun {
        generation: 7,
        liveness,
    });
    state.capture_generation = 7;

    state.start_capture(CaptureMode::Region, false);

    assert!(!state.busy, "la captura colgada no puede seguir bloqueando");
    assert!(state.capture_run.is_none());
    assert!(
        state.capture_generation > 7,
        "la actualización tardía de la captura vieja queda desautorizada"
    );
    assert!(
        !state.panel_visibility.is_capturing(),
        "el estado del panel también se limpia"
    );
    assert!(state.message.contains("no terminó"), "{}", state.message);
}

/// La gracia evita liberar una captura cuyo fin está a punto de drenarse.
#[test]
fn a_capture_that_just_ended_is_not_recovered_yet() {
    let mut state = State::default();
    state.busy = true;
    let liveness = CaptureLiveness::new();
    liveness.mark_ended();
    state.capture_run = Some(CaptureRun {
        generation: 3,
        liveness: liveness.clone(),
    });
    state.capture_generation = 3;
    let ended = Instant::now();

    assert!(
        !state.stale_capture(ended),
        "dentro de la gracia la actualización aún puede llegar"
    );
    assert!(state.stale_capture(ended + CAPTURE_STALE_GRACE));
}

/// Mientras el worker vive, o cuando `busy` es de otra operación (guardado,
/// copia, historial), no se toca nada.
#[test]
fn a_live_capture_or_another_busy_operation_still_blocks() {
    let mut state = State::default();
    state.busy = true;
    let liveness = CaptureLiveness::new();
    state.capture_run = Some(CaptureRun {
        generation: 1,
        liveness,
    });
    state.start_capture(CaptureMode::Region, false);
    assert!(state.busy, "una captura viva sigue ocupando");
    assert!(state.capture_run.is_some());

    let mut state = State::default();
    state.busy = true; // p. ej. guardado o portapapeles: sin CaptureRun
    state.start_capture(CaptureMode::Region, false);
    assert!(state.busy, "otra operación no se pisa desde el atajo");
    assert_eq!(
        state.message,
        crate::i18n::tr(preferences::Language::Es, "message.capture_in_progress")
    );
}

/// Con las preferencias por defecto, Impr Pant pertenece al campo de
/// captura (reemplazar): el diagnóstico despacha la misma acción que el
/// botón del panel.
#[test]
fn default_printscreen_dispatches_the_replace_capture() {
    let defaults = preferences::Hotkeys::default();
    let bare = hotkey_host::Chord::parse("Impr Pant").unwrap();
    assert_eq!(
        shortcut_action_for(&defaults, bare),
        Some(ShortcutAction::Replace)
    );
    let session = hotkey_host::Chord::parse("Ctrl+Impr Pant").unwrap();
    assert_eq!(
        shortcut_action_for(&defaults, session),
        Some(ShortcutAction::Session)
    );
    let finish = hotkey_host::Chord::parse("Ctrl+Mayús+Impr Pant").unwrap();
    assert_eq!(
        shortcut_action_for(&defaults, finish),
        Some(ShortcutAction::Finish),
        "finalizar tiene ranura propia, separada de la sesión"
    );
    let f13 = hotkey_host::Chord::parse("F13").unwrap();
    assert_eq!(shortcut_action_for(&defaults, f13), None);
    // Alias ES/EN: «printscreen» es la forma canónica de «Impr Pant».
    assert_eq!(
        shortcut_action_for(&defaults, hotkey_host::Chord::parse("printscreen").unwrap()),
        Some(ShortcutAction::Replace)
    );
    for action in ShortcutAction::ALL {
        assert!(!describe_shortcut_action(action).is_empty());
    }
}
// ---------------------------------------------------------------------------
// Geometría de la fachada con las constantes reales del panel
//
// Estas aserciones vivían en `platform::geometry` bajo el gate Windows porque
// necesitan `ui`; aquí `ui` existe y se conserva la misma cobertura.
// ---------------------------------------------------------------------------

/// 175 %, la escala a la que se midió el panel (PNL-05).
const DPI_175: u32 = 168;
/// 150 %, la escala intermedia que Windows ofrece en los mismos monitores.
const DPI_150: u32 = 144;

/// Alto de cliente de cada variante del panel con la banda del aviso, derivado
/// de las constantes que lo construyen para que no vuelva a desfasarse si
/// `PANEL_SIZE` se mueve.
fn banded_panel_heights() -> (f32, f32) {
    (
        crate::panel_view::panel_height(PANEL_SIZE.1, true),
        crate::panel_view::panel_height(PANEL_SIZE_EXPANDED.1, true),
    )
}

#[test]
fn panel_points_become_physical_pixels_at_the_window_dpi() {
    assert_eq!(
        platform::client_pixels(PANEL_SIZE.0, PANEL_SIZE.1, 96),
        (572, 176)
    );
    assert_eq!(
        platform::client_pixels(PANEL_SIZE.0, PANEL_SIZE.1, DPI_175),
        (1001, 308),
        "176 pt a 175 % son 308 px exactos"
    );
}

#[test]
fn the_notice_band_is_37_pt_tall_for_both_panels_at_175_percent() {
    let (band, expanded) = banded_panel_heights();
    assert_eq!(band, 213.0, "WIN-01 fija 176 + 37 con banda");
    assert_eq!(expanded, 245.0, "WIN-01 fija 208 + 37 con banda");
    // 213 * 1,75 = 372,75 -> 373; 245 * 1,75 = 428,75 -> 429.
    assert_eq!(
        platform::client_pixels(PANEL_SIZE.0, band, DPI_175),
        (1001, 373)
    );
    assert_eq!(
        platform::client_pixels(PANEL_SIZE_EXPANDED.0, expanded, DPI_175),
        (1001, 429)
    );
}

#[test]
fn panel_and_expanded_client_at_150_percent_come_from_client_pixels() {
    // 572 -> 858; 176 -> 264; 213 -> 319,5 -> 320; 208 -> 312; 245 -> 367,5 -> 368.
    let (band, expanded) = banded_panel_heights();
    assert_eq!(
        platform::client_pixels(PANEL_SIZE.0, PANEL_SIZE.1, DPI_150),
        (858, 264)
    );
    assert_eq!(
        platform::client_pixels(PANEL_SIZE.0, band, DPI_150),
        (858, 320)
    );
    assert_eq!(
        platform::client_pixels(PANEL_SIZE_EXPANDED.0, PANEL_SIZE_EXPANDED.1, DPI_150),
        (858, 312)
    );
    assert_eq!(
        platform::client_pixels(PANEL_SIZE_EXPANDED.0, expanded, DPI_150),
        (858, 368)
    );
}

#[test]
fn borderless_window_removes_the_frame_rune_added() {
    // Medida real de PNL-05: rect == cliente a 168 dpi; el panel nuevo pide 572 x 213 pt.
    let band = banded_panel_heights().0;
    let outer = (1179, 542);
    let client = (1179, 542);
    assert_eq!(
        platform::non_client_size(outer, client),
        (0, 0),
        "borderless: no-cliente real 0"
    );
    assert_eq!(
        platform::plan_client_fit(PANEL_SIZE.0, band, DPI_175, outer, client),
        Some((1001, 373)),
        "el cliente pedido, sin los 24 x 64 px del marco teórico"
    );
}

#[test]
fn an_exact_client_is_a_no_op() {
    let band = banded_panel_heights().0;
    let outer = (1001, 373);
    let client = (1001, 373);
    assert_eq!(
        platform::plan_client_fit(PANEL_SIZE.0, band, DPI_175, outer, client),
        None,
        "idempotente: aplicar el ajuste dos veces no cambia nada"
    );
    assert_eq!(
        platform::plan_client_fit(
            PANEL_SIZE.0,
            PANEL_SIZE.1,
            DPI_175,
            (1001, 308),
            (1001, 308)
        ),
        None
    );
}

#[test]
fn a_missing_measurement_asks_for_the_exact_panel_size() {
    assert_eq!(
        platform::plan_client_fit(
            PANEL_SIZE_EXPANDED.0,
            PANEL_SIZE_EXPANDED.1,
            96,
            (0, 0),
            (0, 0)
        ),
        Some((572, 208)),
        "sin medida todavía: se pide el tamaño exacto"
    );
}
