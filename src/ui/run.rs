//! Cableado del anfitrión: aplicaciones, bandeja, pines y ventanas del panel.
//!
//! Movido desde `ui.rs` sin cambios de lógica.

use super::*;

pub fn run() {
    if std::env::var_os("CAPTURADOR_DIAG_HOTKEY").is_some() {
        run_hotkey_diagnostic();
        return;
    }
    rune::run_windows_with(RunOptions::default(), |_| {
        let startup_started = Instant::now();
        // Screenshot-only hook (see docs/capturas): inert without CAPTURADOR_DEMO.
        let toggles_env = std::env::var("CAPTURADOR_DEMO_TOGGLES").ok();
        let choice_env = std::env::var("CAPTURADOR_DEMO_CHOICE").ok();
        let demo = demo_hook_with_env(
            std::env::var("CAPTURADOR_DEMO").ok().as_deref(),
            std::env::var("CAPTURADOR_DEMO_THEME").ok().as_deref(),
            toggles_env.as_deref(),
            choice_env.as_deref(),
        );
        let panel = App::new(spec())
            .keep_running()
            .configured_options(panel_window_options().windows(panel_windows_options()))
            .on_focus(auto_hide_on_blur)
            .on_window_geometry(panel_geometry);
        let main = panel.handle();
        // El primer frame ya se envió: aquí se difiere lo que no hace falta
        // para pintarlo correcto (registro de Impr Pant, reconciliación,
        // atajos, estado de Ajustes y barrido de temporales huérfanos).
        let ready_main = main.clone();
        let panel = panel.on_ready(move |_window| {
            startup_diag_mark("primer_frame", startup_started);
            ready_main.update(move |s, _| {
                s.refresh_printscreen();
                s.reconcile_printscreen_startup();
                s.retry_shortcuts();
                s.sync_settings_status();
                if let Some(path) = s.prefs_path.clone() {
                    preferences::spawn_orphan_cleanup(path);
                }
            });
        });
        let init_main = main.clone();
        let indicator = App::new(AppSpec::new(
            "Sesión de capturas activa",
            HUD_SIZE,
            Hud::default,
            hud,
        ))
        .windowless()
        .configured_options(hud_window_options().windows(hud_windows_options()));
        let hud = indicator.handle();
        let init_hud = hud.clone();
        let report_hud = main.clone();
        let connect_hud = main.clone();
        let gallery_action = main.clone();
        let gallery_created = main.clone();
        let gallery = App::new(AppSpec {
            setup: Some(gallery::setup),
            poll: Some(gallery::poll),
            ..AppSpec::new(
                "Capturador · Galería",
                gallery::WINDOW_SIZE,
                || Gallery::new(|_, _| {}),
                gallery::view,
            )
        })
        .windowless()
        .configured_options(gallery::window_options().windows(gallery::windows_options()))
        .on_window_geometry(|s, geometry, _| s.set_thumbnail_scale(geometry.scale_factor as f32));
        let gallery_handle = gallery.handle();
        let gallery = gallery.init(move || {
            let main = gallery_action.clone();
            Gallery::new(move |action, _tx| {
                main.update(move |s, tx| s.apply_gallery_action(action, tx))
            })
        });
        // Floating toast (AVI-01): one always-on-top, non-activatable,
        // translucent window that is born hidden, is anchored bottom-right and
        // grows upwards. It is not part of `CaptureVisibility::hide_windows`:
        // it is excluded from capture.
        let toast_action = main.clone();
        let toast_created = main.clone();
        let toast_app = App::new(toast::spec())
            .windowless()
            .configured_options(toast::window_options().windows(toast::windows_options()))
            .on_window_geometry(|s, geometry, _| s.on_geometry(geometry.scale_factor as f32));
        let toast_handle = toast_app.handle();
        let toast_app = toast_app.init(move || {
            let main = toast_action.clone();
            toast::ToastStack::new(Arc::new(move |action| {
                main.update(move |s, tx| s.apply_toast_action(action, tx));
            }))
        });
        let preferences_path = preferences::default_path().ok();
        let preferences_started = Instant::now();
        // Crítico para el primer frame (tema, idioma y preferencias visibles);
        // el barrido de temporales huérfanos se difiere a `on_ready`.
        let loaded = preferences_path
            .as_ref()
            .map(|path| preferences::load_deferring_cleanup(path).preferences)
            .unwrap_or_default();
        startup_diag_mark("preferences", preferences_started);
        // The settings window must show what the panel shows; both copies come
        // from the same demo derivation, never from a second theme rule.
        let demo_prefs = demo_preferences(loaded.clone(), demo);
        let shared_preferences = Arc::new(Mutex::new(loaded.clone()));
        let shared_for_state = shared_preferences.clone();
        let live_hotkeys = Arc::new(Mutex::new(LiveHotkeys::default()));
        let settings_app = App::new(settings::spec()).windowless();
        let settings_handle = settings_app.handle();
        let settings_action = settings_callback(
            settings_handle.clone(),
            main.clone(),
            shared_preferences,
            preferences_path.clone(),
            live_hotkeys.clone(),
        );
        let settings_preferences = loaded.clone();
        let settings_app = settings_app.init(move || {
            settings::Settings::with_preferences(settings_preferences, settings_action)
        });
        // Kept for the screenshot hook, which opens this window after the run
        // builds it (see the end of this closure).
        let demo_settings = settings_handle.clone();
        let settings_created = main.clone();

        let open_panel = main.clone();
        let toggle_panel = main.clone();
        let capture_panel = main.clone();
        let history_panel = main.clone();
        let quit_panel = main.clone();
        let tray_settings = settings_handle.clone();
        let tray_history = settings_handle.clone();
        let tray = match tray_runtime::TrayHost::start_full(move |request| match request {
            tray_runtime::TrayRequest::OpenPanel => open_panel.update(|s, _| s.show_panel()),
            tray_runtime::TrayRequest::ToggleSession => {
                toggle_panel.update(|s, _| s.toggle_session())
            }
            tray_runtime::TrayRequest::CaptureRegion => {
                capture_panel.update(|s, _| s.capture_mode(CaptureMode::Region))
            }
            tray_runtime::TrayRequest::OpenSettings => {
                tray_settings.open();
            }
            tray_runtime::TrayRequest::OpenHistory => {
                history_panel.update(|s, _| {
                    s.refresh_history();
                    s.sync_settings_status();
                });
                tray_history.update(|s, _| s.show_section(settings::Section::Historial));
                tray_history.open();
            }
            tray_runtime::TrayRequest::Quit => quit_panel.update(|s, _| s.quit()),
            // Resto de peticiones de bandeja en retirada: sin efecto.
            #[allow(unreachable_patterns)]
            _ => {}
        }) {
            Ok(tray) => Some(tray),
            Err(error) => {
                eprintln!("Bandeja del sistema no disponible: {error}");
                None
            }
        };

        let pins = pin_runtime::PinHost::new(main.clone(), {
            let ui = main.clone();
            Arc::new(move |event: pin_runtime::PinEvent| {
                let text = match &event {
                    pin_runtime::PinEvent::Failed { error, .. } => {
                        format!("No se pudo fijar la captura: {error}")
                    }
                    pin_runtime::PinEvent::Opened { .. } => "Captura fijada en pantalla.".into(),
                    pin_runtime::PinEvent::Closed { .. } => "Captura desfijada.".into(),
                };
                ui.update(move |s, _| s.message = text);
            })
        });

        let panel = panel.init(move || {
            let mut state = State {
                handle: Some(init_main.clone()),
                hud: Some(init_hud.clone()),
                gallery: Some(gallery_handle),
                toast: Some(toast_handle),
                settings: Some(settings_handle),
                pins: Some(pins),
                tray,
                preferences: loaded,
                prefs_path: preferences_path,
                live_hotkeys,
                shared_preferences: Some(shared_for_state),
                ..Default::default()
            };
            apply_demo(&mut state);
            if let Some(count) = demo_toast_count() {
                state.seed_demo_toast(count);
            }
            state
        });
        let indicator = indicator.init(move || Hud {
            panel: Some(connect_hud.clone()),
            ..Default::default()
        });
        let windows = vec![
            WindowSpec::from_app("panel", panel)
                .on_created(move |window| {
                    let created_started = Instant::now();
                    startup_diag_mark("ventana", startup_started);
                    // Explicit baseline: the window is born non-activatable.
                    let _ = platform::set_panel_no_activate(&window, true);
                    #[cfg(windows)]
                    crate::panel_click_diag::start(&window);
                    main.update(move |s, _| {
                        s.panel = Some(window.clone());
                        s.panel_activation = crate::panel_activation::PanelActivationPolicy::new();
                        s.place_panel();
                        // Rune creates the borderless panel with the frame of a captioned one
                        // (SIZE-01): correct the client before the first frame.
                        s.sync_panel_height();
                        // El tema del panel sí es primer frame; el registro de
                        // Impr Pant, los atajos y la reconciliación se difieren
                        // a `on_ready` (ver arriba).
                        s.sync_hud();
                        startup_diag_mark("on_created", created_started);
                    });
                })
                .on_visibility(panel_visibility)
                .boxed(),
            WindowSpec::from_app("session", indicator)
                .on_created(move |window| {
                    // The HUD is borderless too: Rune would keep 24 x 64 px of extra client
                    // (SIZE-01), so its client is fitted to HUD_SIZE exactly.
                    if let Err(error) = platform::fit_client_size(&window, HUD_SIZE.0, HUD_SIZE.1) {
                        eprintln!("sesión: no se pudo ajustar el área de cliente: {error}");
                    }
                    // Mismo recorte redondeado que el panel, al radio de hud-card.
                    if let Err(error) = platform::round_window(&window, HUD_WINDOW_RADIUS) {
                        eprintln!("sesión: no se pudo redondear la ventana: {error}");
                    }
                    let native = window.clone();
                    report_hud.update(move |s, _| {
                        s.hud_native = Some(window);
                        // Esquema inicial por ventana; `sync_hud` mantiene el resto.
                        native.set_color_scheme(settings::theme_scheme(s.preferences.theme));
                    });
                })
                .boxed(),
            WindowSpec::from_app("gallery", gallery)
                .on_created(move |window| {
                    // Rune may create the borderless window with a captioned
                    // frame (SIZE-01): fix the client before the first frame.
                    if let Err(error) = platform::fit_client_size(
                        &window,
                        gallery::WINDOW_SIZE.0,
                        gallery::WINDOW_SIZE.1,
                    ) {
                        eprintln!("galería: no se pudo ajustar el área de cliente: {error}");
                    }
                    // El cuadrado exterior de la raíz se recorta a la curva de la tarjeta.
                    if let Err(error) = platform::round_window(&window, GALLERY_WINDOW_RADIUS) {
                        eprintln!("galería: no se pudo redondear la ventana: {error}");
                    }
                    let native = window.clone();
                    gallery_created.update(move |s, _| {
                        s.gallery_native = Some(window);
                        native.set_color_scheme(settings::theme_scheme(s.preferences.theme));
                    });
                })
                .boxed(),
            WindowSpec::from_app("toast", toast_app)
                .on_created(move |window| {
                    // WIN-01: el tamaño exacto de la pila (y su anclaje abajo a
                    // la derecha) lo aplica `ToastStack::set_window`, que ya
                    // conoce las tarjetas: Rune daría a la ventana borderless
                    // el marco de una con título.
                    let native = window.clone();
                    toast_created.update(move |s, _| {
                        if let Some(toast) = &s.toast {
                            let for_toast = native.clone();
                            // `set_window` muestra si ya hay tarjetas (p. ej.
                            // una captura llegó antes que la creación diferida).
                            toast.update(move |t, _| t.set_window(for_toast));
                        }
                        native.set_color_scheme(settings::theme_scheme(s.preferences.theme));
                        s.toast_native = Some(window);
                    });
                })
                .boxed(),
            WindowSpec::from_app("settings", settings_app)
                .configured_options(
                    WindowOptions {
                        visible: false,
                        min_size: Some((640.0, 480.0)),
                        ..WindowOptions::default()
                    }
                    // Only the screenshot demo opens this window: it must not
                    // take the foreground from whatever the user is doing.
                    // Normal use keeps the default activation, unchanged.
                    // REV-01: excluded from our own captures like the panel,
                    // so `WDA_EXCLUDEFROMCAPTURE` is really applied; the
                    // screenshot demo is the only exception.
                    .windows(settings_windows_options(demo.open_settings)),
                )
                .on_created(move |window| {
                    // Ajustes conserva el marco nativo: DWM lo redondea (en
                    // Windows 11 ya lo hace por defecto; se pide explícito).
                    if let Err(error) = platform::request_rounded_corners(&window) {
                        eprintln!("ajustes: no se pudo redondear el marco: {error}");
                    }
                    let native = window.clone();
                    settings_created.update(move |s, _| {
                        s.settings_native = Some(window);
                        native.set_color_scheme(settings::theme_scheme(s.preferences.theme));
                    });
                })
                .boxed(),
        ];
        if demo.open_settings {
            // Screenshot-only: show Ajustes so docs/capturas can call PrintWindow
            // on it (queued until its window host starts). Inert in normal use.
            let choice_prefs = demo_prefs.clone();
            demo_settings.update(move |s, _| s.sync(demo_prefs));
            if let Some(choice) = demo.choice {
                // Opens the dropdown after the sync so it isn't cleared, and
                // never dispatches an action (no preference is written).
                demo_settings.update(move |s, _| choice.apply(s, &choice_prefs));
            }
            demo_settings.open();
        }
        windows
    });
}

/// `true` solo con `CAPTURADOR_DIAG=1`: el mismo opt-in que usa el resto
/// del árbol para sus diagnósticos.
fn startup_diag_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| matches!(std::env::var("CAPTURADOR_DIAG").as_deref(), Ok("1")))
}

/// Marca de arranque opt-in: una línea por fase con los milisegundos desde
/// el inicio de esa fase. Sin `CAPTURADOR_DIAG=1` no lee el reloj ni escribe.
///
/// Como el resto de diagnósticos del árbol, va a `CAPTURADOR_DIAG_FILE` si
/// está definido (una app GUI sin consola no tendría dónde imprimir) y a
/// stderr en caso contrario.
fn startup_diag_mark(phase: &str, since: Instant) {
    if !startup_diag_enabled() {
        return;
    }
    let line = format!("[startup] {phase} {} ms\n", since.elapsed().as_millis());
    if let Some(path) = std::env::var_os("CAPTURADOR_DIAG_FILE") {
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = file.write_all(line.as_bytes());
            return;
        }
    }
    eprint!("{line}");
}
