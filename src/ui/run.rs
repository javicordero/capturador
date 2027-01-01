//! Cableado del anfitrión: aplicaciones, bandeja, pines y ventanas del panel.
//!
//! Movido desde `ui.rs` sin cambios de lógica.

use super::*;
use std::io::{BufWriter, Write};
use std::sync::OnceLock;

pub fn run() {
    if std::env::var_os("CAPTURADOR_DIAG_HOTKEY").is_some() {
        run_hotkey_diagnostic();
        return;
    }
    if startup_diag_enabled() {
        // Origen del reloj del arranque: la edad real del proceso si el SO la
        // expone (`rune::process_age`). `main.rs` no está en esta ronda, así
        // que se toma aquí, antes de entrar en Rune: cubre loader, `main` y
        // la inicialización de plataforma ya hecha.
        let trace = startup_trace();
        match trace.process_age {
            Some(age) => startup_diag_write(&format!(
                "[startup] t0_proceso {} ms antes de run()\n",
                age.as_millis()
            )),
            None => startup_diag_write(
                "[startup] t0_proceso no disponible: las marcas se leen desde run()\n",
            ),
        }
        startup_mark("capturador.run");
    }
    // Icono de marca de las ventanas (título, barra de tareas y Alt+Tab). Rune
    // no carga el icono del ejecutable por sí solo: se le pasa el PNG oficial
    // embebido (256×256, lienzo cuadrado y vecino más próximo).
    if let Err(error) = rune::set_app_icon(include_bytes!("../assets/app-icon-256.png").as_slice())
    {
        eprintln!("capturador: no se pudo aplicar el icono de la aplicación: {error}");
    }
    rune::run_windows_with(RunOptions::default(), |_| {
        let startup_started = Instant::now();
        startup_mark("capturador.factory");
        // Screenshot-only hook (see docs/capturas): inert without CAPTURADOR_DEMO.
        let toggles_env = std::env::var("CAPTURADOR_DEMO_TOGGLES").ok();
        let choice_env = std::env::var("CAPTURADOR_DEMO_CHOICE").ok();
        let demo = demo_hook_with_env(
            std::env::var("CAPTURADOR_DEMO").ok().as_deref(),
            std::env::var("CAPTURADOR_DEMO_THEME").ok().as_deref(),
            toggles_env.as_deref(),
            choice_env.as_deref(),
        );
        // El inicio automático (`--background`) deja la app en la bandeja con
        // el panel oculto; abrirla a mano o en una demo lo muestra normal.
        let start_hidden = !demo.open_settings && crate::startup::launched_in_background();
        let migrate_startup = !demo.open_settings;
        let mut panel = App::new(spec())
            .keep_running()
            .window_options(panel_window_options(start_hidden).windows(|_| panel_windows_options()))
            .on_focus(auto_hide_on_blur)
            .on_window_geometry(panel_geometry)
            .on_reopen(reopen_panel);
        let main = panel.handle();
        let init_main = main.clone();
        let connect_hud = main.clone();
        let mut make_hud = Some(move || Hud {
            panel: Some(connect_hud.clone()),
            ..Default::default()
        });
        // En Wayland una ventana normal no admite posición: el compositor la
        // centraba. La tarjeta de sesión usa el mismo tipo de overlay que las
        // tarjetas de captura, anclada arriba a la derecha.
        let hud_overlay = if platform::wayland_session() {
            Some(session::attach_hud_overlay(
                &mut panel,
                (make_hud.take().expect("HUD sin construir"))(),
            ))
        } else {
            None
        };
        let mut indicator = if hud_overlay.is_none() {
            let app = App::new(AppSpec::new(
                "Sesión de capturas activa",
                HUD_SIZE,
                Hud::default,
                hud,
            ))
            .windowless()
            .window_options(hud_window_options().windows(|_| hud_windows_options()));
            let handle = app.handle();
            Some((app, handle))
        } else {
            None
        };
        let init_hud = match &hud_overlay {
            Some(overlay) => session::HudHost::Overlay(overlay.clone()),
            None => session::HudHost::Window(indicator.as_ref().expect("HUD de ventana").1.clone()),
        };
        let report_hud = main.clone();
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
        .on_close(|g, tx| g.request_close(tx))
        .window_options(gallery::window_options().windows(|_| gallery::windows_options()))
        .on_window_geometry(|s, geometry, _| s.set_thumbnail_scale(geometry.scale_factor as f32));
        let gallery_handle = gallery.handle();
        let gallery = gallery.init(move || {
            let main = gallery_action.clone();
            Gallery::new(move |action, _tx| {
                main.update(move |s, tx| s.apply_gallery_action(action, tx))
            })
        });
        // En Wayland el compositor coloca el aviso de Rune. En X11 y
        // Windows el aviso usa una ventana de creación diferida.
        let toast_action = main.clone();
        let toast_created = main.clone();
        let init_toast = move || {
            toast::ToastStack::new(Arc::new(move |action| {
                toast_action.update(move |s, tx| s.apply_toast_action(action, tx));
            }))
        };
        let (toast_handle, toast_app) = if platform::wayland_session() {
            let overlay = toast::ToastStack::attach_overlay(&mut panel, init_toast());
            (notices::ToastHost::Overlay(overlay), None)
        } else {
            let app = App::new(toast::spec())
                .windowless()
                .window_options(toast::window_options().windows(|_| toast::windows_options()))
                .on_window_geometry(|s, geometry, _| s.on_geometry(geometry.scale_factor as f32));
            (
                notices::ToastHost::Window(app.handle()),
                Some(app.init(init_toast)),
            )
        };
        let preferences_path = preferences::default_path().ok();
        let preferences_started = Instant::now();
        // Crítico para el primer frame (tema, idioma y preferencias visibles);
        // el barrido de temporales huérfanos se difiere a `on_ready`.
        let loaded = preferences_path
            .as_ref()
            .map(|path| preferences::load_deferring_cleanup(path).preferences)
            .unwrap_or_default();
        startup_diag_mark("preferences", preferences_started);
        startup_mark("capturador.prefs");
        // The settings window must show what the panel shows; both copies come
        // from the same demo derivation, never from a second theme rule.
        let demo_prefs = demo_preferences(loaded.clone(), demo);
        let shared_preferences = Arc::new(Mutex::new(loaded.clone()));
        let shared_for_state = shared_preferences.clone();
        let live_hotkeys = Arc::new(Mutex::new(LiveHotkeys::default()));
        let settings_app = App::new(settings::spec())
            .titlebar(rune_settings::integrated_titlebar(
                rune_settings::TITLEBAR_HEIGHT,
            ))
            .windowless();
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
        startup_mark("capturador.apps");
        // Kept for the screenshot hook, which opens this window after the run
        // builds it (see the end of this closure).
        let demo_settings = settings_handle.clone();
        let settings_created = main.clone();

        let pins = pin_runtime::PinHost::new(main.clone(), {
            let ui = main.clone();
            Arc::new(move |event: pin_runtime::PinEvent| {
                if let pin_runtime::PinEvent::Action { path, command, .. } = event {
                    ui.update(move |s, tx| s.apply_pin_action(path, command, tx));
                    return;
                }
                let text = match &event {
                    pin_runtime::PinEvent::Failed { error, .. } => {
                        format!("No se pudo fijar la captura: {error}")
                    }
                    pin_runtime::PinEvent::Opened { .. } => "Captura fijada en pantalla.".into(),
                    pin_runtime::PinEvent::Closed { .. } => "Captura desfijada.".into(),
                    pin_runtime::PinEvent::Action { .. } => return,
                };
                ui.update(move |s, _| s.message = text);
            })
        });

        // El trabajo diferido necesita handles que ya existen (Ajustes,
        // bandeja): se registra aquí, no antes. La bandeja también nace en
        // `on_ready`: el icono no hace falta para el primer frame.

        let ready_main = main.clone();
        let tray_panel = main.clone();
        let tray_settings = settings_handle.clone();
        let startup_panel = main.clone();
        let startup_settings = settings_handle.clone();
        let update_panel = main.clone();
        let update_settings = settings_handle.clone();
        let panel = rune_updater::watch_boot!(panel)
            .on_quit(|_, _| rune_updater::on_quit())
            .on_ready(move |_window| {
                let panel = update_panel.clone();
                let settings = update_settings.clone();
                rune_updater::start(move || {
                    panel.update(|_, _| {});
                    settings.update(|_, _| {});
                });
                startup_diag_mark("on_ready", startup_started);
                startup_mark("capturador.on_ready");
                // El frame real ya se presentó antes de `on_ready` en Windows: se
                // publica aquí (y no en el update) para que el arnés externo lo
                // tenga aunque cierre el proceso al ver la marca legada.
                report_first_frame();
                dump_marks("on_ready");
                // Alias legado que el arnés antiguo espera, al final a propósito:
                // NO es el primer frame; ese es `frame.first.presented`.
                startup_diag_mark("primer_frame", startup_started);

                let tray_panel = tray_panel.clone();
                let tray_settings = tray_settings.clone();
                ready_main.update(move |s, _| {
                    finish_startup(s, tray_panel, tray_settings, migrate_startup);
                });
            });
        let panel = panel.init(move || {
            let mut state = State {
                handle: Some(init_main.clone()),
                hud: Some(init_hud.clone()),
                gallery: Some(gallery_handle),
                toast: Some(toast_handle),
                settings: Some(settings_handle),
                pins: Some(pins),
                tray: None,
                preferences: loaded,
                prefs_path: preferences_path,
                live_hotkeys,
                shared_preferences: Some(shared_for_state),
                panel_visibility: crate::panel_state::PanelState::new(!start_hidden),
                ..Default::default()
            };
            apply_demo(&mut state);
            if demo.open_settings {
                demo::demo_toast_sequence(init_main);
            }
            if let Some(count) = demo_toast_count() {
                state.seed_demo_toast(count);
            }

            state
        });
        // En segundo plano no hay primer frame visible que espere `on_ready`
        // (en Wayland el panel `visible: false` ni siquiera crea la ventana
        // nativa hasta el primer `show()`): se encola el arranque de bandeja,
        // atajos y estado para el primer drenaje del bucle, con el guard de
        // `startup_done` para que `on_ready` no lo repita cuando ocurra.
        if start_hidden {
            main.update(move |s, _| {
                finish_startup(s, startup_panel, startup_settings, migrate_startup);
            });
        }
        let indicator = indicator
            .take()
            .map(|(app, _handle)| app.init(make_hud.take().expect("HUD de ventana sin construir")));
        let mut windows = vec![
            WindowSpec::from_app("panel", panel)
                .on_created(move |window| {
                    let created_started = Instant::now();
                    startup_diag_mark("ventana", startup_started);
                    startup_mark("capturador.created.panel");
                    // Explicit baseline: the window is born non-activatable.
                    let _ = platform::set_panel_no_activate(&window, true);
                    #[cfg(windows)]
                    crate::panel_click_diag::start(&window);
                    main.update(move |s, _| {
                        s.panel = Some(window.clone());
                        s.panel_activation = crate::panel_activation::PanelActivationPolicy::new();
                        // `place_panel` ya reajusta el cliente exacto y ancla en
                        // su update encolado; repetir `sync_panel_height` aquí
                        // era un segundo fit + round en el mismo turno.
                        s.place_panel();
                        // El tema del panel sí es primer frame. El resto de
                        // `sync_hud` (HUD, galería, aviso, bandeja) y el
                        // registro de Impr Pant se difieren a `on_ready`.
                        if let Some(panel) = &s.panel {
                            panel.set_color_scheme(settings::theme_scheme(s.preferences.theme));
                        }
                        startup_diag_mark("on_created", created_started);
                    });
                })
                .on_visibility(panel_visibility)
                .boxed(),
        ];
        if let Some(indicator) = indicator {
            windows.push(
                WindowSpec::from_app("session", indicator)
                    .on_created(move |window| {
                        startup_mark("capturador.created.session");
                        // The HUD is borderless too: Rune would keep 24 x 64 px of extra client
                        // (SIZE-01), so its client is fitted to HUD_SIZE exactly.
                        if let Err(error) =
                            platform::fit_client_size(&window, HUD_SIZE.0, HUD_SIZE.1)
                        {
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
            );
        }
        windows.push(
            WindowSpec::from_app("gallery", gallery)
                .on_created(move |window| {
                    startup_mark("capturador.created.gallery");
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
        );
        windows.push(
            WindowSpec::from_app("settings", settings_app)
                .options(
                    {
                        let mut options = WindowOptions::default();
                        options.visible = false;
                        options.min_size = Some((640.0, 480.0));
                        options
                    }
                    // Only the screenshot demo opens this window: it must not
                    // take the foreground from whatever the user is doing.
                    // Normal use keeps the default activation, unchanged.
                    // REV-01: excluded from our own captures like the panel,
                    // so `WDA_EXCLUDEFROMCAPTURE` is really applied; the
                    // screenshot demo is the only exception.
                    .windows(|_| settings_windows_options(demo.open_settings)),
                )
                .on_created(move |window| {
                    startup_mark("capturador.created.settings");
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
        );
        if let Some(toast_app) = toast_app {
            windows.push(
                WindowSpec::from_app("toast", toast_app)
                    .on_created(move |window| {
                        startup_mark("capturador.created.toast");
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
            );
        }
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
        startup_mark("capturador.factory_return");
        startup_diag_mark("factory", startup_started);
        windows
    });
    // Segundo volcado al salir: recoge lo que llegó tarde (workers, atajos,
    // reconciliación) además del volcado de `on_ready`.
    dump_marks("salida");
}

/// Arranque único de los servicios que dependen del bucle: bandeja, migración
/// de la entrada de inicio, estado de Impr Pant, atajos y limpieza diferida.
///
/// En arranque visible lo llama `on_ready` tras el primer frame; en segundo
/// plano lo llama la actualización encolada antes del bucle para no depender
/// de un primer frame que no existe. `startup_done` garantiza una sola
/// ejecución por proceso.
fn finish_startup(
    s: &mut State,
    tray_panel: AppHandle<State>,
    tray_settings: AppHandle<settings::Settings>,
    migrate_startup: bool,
) {
    if s.startup_done {
        return;
    }
    s.startup_done = true;
    if s.tray.is_none() {
        s.tray = start_tray(tray_panel, tray_settings);
    }
    // Actualiza una entrada de inicio anterior (sin `--background`) para que el
    // próximo inicio de sesión ya sea en segundo plano. No la activa ni la
    // desactiva y una demo no escribe nada.
    if migrate_startup {
        if let Err(error) = crate::startup::migrate_legacy() {
            eprintln!("inicio automático: no se pudo actualizar la entrada anterior: {error}");
        }
    }
    // sync_hud se hace aquí y no en on_created: HUD, galería, aviso y estado
    // de bandeja no hacen falta para el primer frame.
    s.sync_hud();
    s.refresh_printscreen();
    s.reconcile_printscreen_startup();
    s.retry_shortcuts();
    s.sync_settings_status();
    if let Some(path) = s.prefs_path.clone() {
        preferences::spawn_orphan_cleanup(path);
    }
    startup_mark("capturador.on_ready.work");
}

/// Volver a lanzar la app mientras corre (Linux, tras `rune::single_instance`)
/// abre el panel: sin icono de bandeja visible es la única forma de recuperarlo.
/// El default de Rune mostraría la última ventana oculta, que puede ser el aviso.
fn reopen_panel(s: &mut State, _has_visible_windows: bool, _tx: &mut Tx) -> bool {
    s.show_panel();
    true
}

/// Crea la bandeja y su menú. Se llama desde [`finish_startup`]: el icono no
/// hace falta para el primer frame y su hilo/menú no deben competir con él.
fn start_tray(
    panel: AppHandle<State>,
    settings: AppHandle<settings::Settings>,
) -> Option<tray_runtime::TrayHost> {
    match tray_runtime::TrayHost::start_full(move |request| match request {
        tray_runtime::TrayRequest::OpenPanel => panel.update(|s, _| s.show_panel()),
        tray_runtime::TrayRequest::ToggleSession => panel.update(|s, _| s.toggle_session()),
        tray_runtime::TrayRequest::CaptureRegion => {
            panel.update(|s, _| s.capture_mode(CaptureMode::Region))
        }
        tray_runtime::TrayRequest::OpenSettings => settings.open(),
        tray_runtime::TrayRequest::OpenHistory => {
            panel.update(|s, _| {
                s.refresh_history();
                s.sync_settings_status();
            });
            settings.update(|s, _| s.show_section(settings::Section::Historial));
            settings.open();
        }
        tray_runtime::TrayRequest::Quit => panel.update(|s, _| s.quit()),
        // Resto de peticiones de bandeja en retirada: sin efecto.
        #[allow(unreachable_patterns)]
        _ => {}
    }) {
        Ok(tray) => Some(tray),
        Err(error) => {
            eprintln!("Bandeja del sistema no disponible: {error}");
            None
        }
    }
}

/// Origen del reloj del arranque: el instante de creación del proceso cuando
/// `rune::process_age()` encaja en el reloj monótono; si no, el instante en
/// que se consultó (las marcas anteriores se recortan a 0, no se inventan).
struct StartupTrace {
    origin: Instant,
    process_age: Option<Duration>,
}

fn startup_trace() -> &'static StartupTrace {
    static TRACE: OnceLock<StartupTrace> = OnceLock::new();
    TRACE.get_or_init(|| {
        let now = Instant::now();
        let process_age = rune::process_age();
        StartupTrace {
            origin: process_origin(now, process_age),
            process_age,
        }
    })
}

/// `now - age` sin desbordar; sin edad, `now`.
fn process_origin(now: Instant, age: Option<Duration>) -> Instant {
    age.and_then(|age| now.checked_sub(age)).unwrap_or(now)
}

/// Milisegundos de `at` desde el origen; una marca anterior al origen da 0.
fn ms_since(origin: Instant, at: Instant) -> u128 {
    at.saturating_duration_since(origin).as_millis()
}

/// Línea de una fase medida desde su propio inicio.
fn phase_line(phase: &str, elapsed: Duration) -> String {
    format!("[startup] {phase} {} ms\n", elapsed.as_millis())
}

/// Volcado legible de las marcas (Rune y Capturador) relativas al origen.
fn marks_dump(marks: &[(&'static str, Instant)], origin: Instant, tag: &str) -> String {
    let mut out = format!("[marks] {tag}: {} marcas desde proceso\n", marks.len());
    for (name, at) in marks {
        out.push_str(&format!("[marks] {name} {} ms\n", ms_since(origin, *at)));
    }
    out
}

/// Marcas que cierran el primer frame, de la más real a la más aproximada:
/// timestamp de pantalla > presentado por GPU > CPU-first > pintado. En
/// Windows el panel opaco puede abrir en CPU-first, que nunca marca
/// `presented`; por eso no se busca un único nombre.
const FIRST_FRAME_MARKS: [&str; 4] = [
    "frame.first.on_display",
    "frame.first.presented",
    "frame.first.cpu",
    "frame.first.painted",
];

/// Primer frame REAL ya ocurrido, con el nombre de la marca que lo cierra y
/// sus milisegundos desde el origen. No confundir con `on_ready`.
fn first_frame_mark(
    marks: &[(&'static str, Instant)],
    origin: Instant,
) -> Option<(&'static str, u128)> {
    FIRST_FRAME_MARKS.iter().find_map(|wanted| {
        marks
            .iter()
            .find(|(name, _)| name == wanted)
            .map(|(name, at)| (*name, ms_since(origin, *at)))
    })
}

/// Marca de Capturador en el mismo libro que Rune, solo con el diagnóstico
/// activo: sin `CAPTURADOR_DIAG=1` no se toca el libro global.
fn startup_mark(name: &'static str) {
    if startup_diag_enabled() {
        rune::marks::mark(name);
    }
}

/// Escribe las marcas de Rune (GPU, bucle, primer frame) y las nuestras
/// relativas al inicio del proceso: es lo que atribuye GPU / Rune / Capturador.
fn dump_marks(tag: &str) {
    if !startup_diag_enabled() {
        return;
    }
    let trace = startup_trace();
    let mut out = marks_dump(&rune::marks::marks(), trace.origin, tag);
    if let Some(age) = rune::process_age() {
        out.push_str(&format!("[marks] edad_proceso {} ms\n", age.as_millis()));
    }
    for (name, total) in rune::marks::metrics() {
        out.push_str(&format!("[marks] métrica {name} {total}\n"));
    }
    for (key, value) in rune::marks::notes() {
        out.push_str(&format!("[marks] nota {key}={value}\n"));
    }
    startup_diag_write(&out);
}

/// Publica la hora del primer frame real leída de las marcas de Rune.
fn report_first_frame() {
    if !startup_diag_enabled() {
        return;
    }
    let trace = startup_trace();
    match first_frame_mark(&rune::marks::marks(), trace.origin) {
        Some((name, ms)) => startup_diag_write(&format!(
            "[startup] primer_frame_real {ms} ms desde proceso ({name})\n"
        )),
        None => startup_diag_write(
            "[startup] primer_frame_real ausente: on_ready corrió antes del primer frame\n",
        ),
    }
}

/// `true` solo con `CAPTURADOR_DIAG=1`: el mismo opt-in que usa el resto
/// del árbol para sus diagnósticos.
fn startup_diag_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| matches!(std::env::var("CAPTURADOR_DIAG").as_deref(), Ok("1")))
}

/// Fichero de diagnóstico abierto una sola vez por proceso.
///
/// Antes cada marca abría y cerraba el fichero; ahora se conserva el handle y
/// se vacía tras cada anotación para que el arnés externo siga viendo las
/// marcas mientras la app corre (no se pierden si se cierra por PID). Sin
/// `CAPTURADOR_DIAG_FILE` se escribe a stderr, como antes.
fn startup_diag_file() -> Option<&'static Mutex<Option<BufWriter<std::fs::File>>>> {
    static FILE: OnceLock<Option<Mutex<Option<BufWriter<std::fs::File>>>>> = OnceLock::new();
    FILE.get_or_init(|| {
        let path = std::env::var_os("CAPTURADOR_DIAG_FILE")?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok()?;
        Some(Mutex::new(Some(BufWriter::new(file))))
    })
    .as_ref()
}

fn startup_diag_write(text: &str) {
    if !startup_diag_enabled() {
        return;
    }
    if let Some(slot) = startup_diag_file() {
        let mut slot = slot.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(file) = slot.as_mut() {
            let _ = file.write_all(text.as_bytes());
            let _ = file.flush();
            return;
        }
    }
    eprint!("{text}");
}

/// Marca de arranque opt-in: una línea por fase con los milisegundos desde
/// el inicio de esa fase. Sin `CAPTURADOR_DIAG=1` no lee el reloj ni escribe.
fn startup_diag_mark(phase: &str, since: Instant) {
    if !startup_diag_enabled() {
        return;
    }
    startup_diag_write(&phase_line(phase, since.elapsed()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn process_origin_subtracts_the_age_when_it_fits() {
        let now = Instant::now();
        let age = Duration::from_millis(40);
        let origin = process_origin(now, Some(age));
        assert_eq!(now.duration_since(origin), age);
    }

    #[test]
    fn process_origin_falls_back_to_now_without_age() {
        let now = Instant::now();
        assert_eq!(process_origin(now, None), now);
    }

    #[test]
    fn marks_before_the_origin_clamp_to_zero() {
        let base = Instant::now();
        let origin = base + Duration::from_millis(5);
        let marks = [
            ("antes", base),
            ("despues", base + Duration::from_millis(12)),
        ];
        let dump = marks_dump(&marks, origin, "prueba");
        assert!(dump.starts_with("[marks] prueba: 2 marcas"), "{dump}");
        assert!(dump.contains("[marks] antes 0 ms"), "{dump}");
        assert!(dump.contains("[marks] despues 7 ms"), "{dump}");
    }

    #[test]
    fn first_frame_prefers_the_most_real_mark() {
        let base = Instant::now();
        let marks = [
            ("frame.first.build", base + Duration::from_millis(3)),
            ("frame.first.painted", base + Duration::from_millis(6)),
            ("frame.first.presented", base + Duration::from_millis(9)),
            ("frame.first.on_display", base + Duration::from_millis(11)),
        ];
        assert_eq!(
            first_frame_mark(&marks, base),
            Some(("frame.first.on_display", 11))
        );
        // Sin timestamp de pantalla manda el presentado por la GPU.
        assert_eq!(
            first_frame_mark(&marks[..3], base),
            Some(("frame.first.presented", 9))
        );
        // CPU-first no marca `presented`: se lee `cpu`, no el pintado.
        let cpu_first = [
            ("frame.first.painted", base + Duration::from_millis(6)),
            ("frame.first.cpu", base + Duration::from_millis(8)),
        ];
        assert_eq!(
            first_frame_mark(&cpu_first, base),
            Some(("frame.first.cpu", 8))
        );
        assert_eq!(first_frame_mark(&marks[..1], base), None);
    }

    #[test]
    fn phase_line_reports_milliseconds() {
        assert_eq!(
            phase_line("preferences", Duration::from_millis(7)),
            "[startup] preferences 7 ms\n"
        );
    }
}
