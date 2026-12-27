#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![deny(unsafe_code)]

#[cfg(any(windows, target_os = "linux", test))]
mod batch;
#[cfg(any(windows, target_os = "linux", test))]
mod selection_order;
// Serialización del portapapeles por SO: Win32 en `windows` y MIME en `linux`.
#[cfg(any(windows, target_os = "linux"))]
mod capture_toolbar;
#[cfg(any(windows, target_os = "linux"))]
#[allow(unsafe_code)]
mod clipboard;
#[cfg(any(windows, target_os = "linux"))]
mod combine;
#[cfg(test)]
#[allow(unsafe_code)]
mod folder_picker;
#[cfg(any(windows, target_os = "linux"))]
mod gallery;
#[cfg(any(windows, target_os = "linux"))]
mod history;
#[cfg(any(windows, target_os = "linux"))]
mod history_runtime;
#[cfg(any(windows, target_os = "linux"))]
#[allow(unsafe_code)]
mod hotkey_host;
#[cfg(any(windows, target_os = "linux", test))]
mod hotkeys;
#[cfg(any(windows, target_os = "linux"))]
mod i18n;
#[cfg(any(windows, target_os = "linux"))]
mod icons;
#[cfg(any(windows, target_os = "linux"))]
mod image_budget;
#[cfg(any(windows, target_os = "linux"))]
mod naming;
#[cfg(any(windows, target_os = "linux"))]
mod panel_activation;
// Hoja Windows-only: diagnóstico Win32 de clics y visibilidad. La UI la llama
// solo bajo `cfg(windows)`; Linux no tiene equivalente y no se finge.
#[cfg(windows)]
#[allow(unsafe_code)]
mod panel_click_diag;
#[cfg(windows)]
#[allow(unsafe_code)]
mod panel_frame;
#[cfg(any(windows, target_os = "linux"))]
mod panel_state;
#[cfg(any(windows, target_os = "linux"))]
mod panel_theme;
#[cfg(any(windows, target_os = "linux"))]
mod panel_thumbs;
#[cfg(any(windows, target_os = "linux"))]
mod panel_view;
// Benchmarks headless ignorados por defecto; no entran en el binario.
#[cfg(all(test, any(windows, target_os = "linux")))]
mod perf_bench;
#[cfg(any(windows, target_os = "linux"))]
mod pin;
#[cfg(any(windows, target_os = "linux"))]
mod pin_runtime;
// Verificación estructural de PNG compartida por el lote y el historial.
#[cfg(any(windows, target_os = "linux", test))]
mod png;
// La fachada se compila en todos los SO (etapa 0 de F2). En Linux el binario
// ya consume el backend real.
#[allow(dead_code)]
#[allow(unsafe_code)]
mod platform;
#[cfg(any(windows, target_os = "linux"))]
mod preferences;
#[cfg(any(windows, target_os = "linux"))]
#[allow(unsafe_code)]
mod printscreen;
// Hoja Windows-only: registro, política y entrega de Impr Pant. En Linux
// `--setup-printscreen` solo avisa de que lo gestiona el escritorio.
#[cfg(windows)]
mod printscreen_setup;
#[cfg(test)]
mod save_flow;
#[cfg(any(windows, target_os = "linux"))]
mod screenshots;
#[cfg(any(windows, target_os = "linux"))]
mod settings;
#[cfg(any(windows, target_os = "linux"))]
mod settings_texts;
#[cfg(any(windows, target_os = "linux"))]
mod settings_view;
#[cfg(any(windows, target_os = "linux"))]
#[allow(unsafe_code)]
mod sound;
#[cfg(any(windows, target_os = "linux"))]
#[allow(unsafe_code)]
mod startup;
#[cfg(any(windows, target_os = "linux"))]
#[allow(unsafe_code)]
mod toast;
#[cfg(any(windows, target_os = "linux"))]
mod tray_runtime;
#[cfg(any(windows, target_os = "linux"))]
mod ui;

/// Configuración de Impr Pant: es una hoja Win32 (registro, política y
/// redistribución de la tecla). En Linux solo se avisa; no se finge soporte.
#[cfg(windows)]
fn run_printscreen_setup() {
    printscreen_setup::run();
}

/// En Linux no hay equivalente a `--setup-printscreen`: la tecla la gestiona el
/// escritorio y el atajo se registra con Rune.
#[cfg(target_os = "linux")]
fn run_printscreen_setup() {
    eprintln!(
        "--setup-printscreen solo está disponible en Windows: en Linux Impr Pant lo gestiona el escritorio."
    );
}

/// Captura con scroll en vivo (`--scroll-capture`).
///
/// En Linux, selecciona una región y confirma el desplazamiento manual.
/// `Esc` en el control cancela sin escribir nada. En éxito entrega un
/// PNG temporal e imprime su ruta (decisión del MVP: no toca el portapapeles).
fn run_scroll_capture() {
    #[cfg(windows)]
    eprintln!(
        "Captura con scroll: mantén pulsado el botón izquierdo sobre la ventana, usa la rueda y suelta para terminar (Esc cancela)."
    );
    match platform::capture::live_capture() {
        Ok(region) => {
            match platform::capture::save_scroll_result_to(region, &std::env::temp_dir()) {
                Ok(Some(path)) => println!("Captura con scroll: {}", path.display()),
                Ok(None) => eprintln!("Captura con scroll cancelada; no se guardó nada."),
                Err(error) => eprintln!("{error}"),
            }
        }
        Err(error) => eprintln!("{error}"),
    }
}

#[cfg(any(windows, target_os = "linux"))]
fn main() {
    #[cfg(target_os = "linux")]
    rune::set_app_id(platform::APP_ID);
    #[cfg(target_os = "linux")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--desktop-capabilities"))
    {
        println!("{}", desktop_capture::diagnostics(&[]));
        return;
    }
    if rune_updater::entry("capturador", env!("CARGO_PKG_VERSION")) {
        return;
    }
    if std::env::args_os().any(|arg| arg == "--setup-printscreen") {
        run_printscreen_setup();
        return;
    }
    if std::env::args_os().any(|arg| arg == "--scroll-capture") {
        run_scroll_capture();
        return;
    }
    if let Ok(shot) = std::env::var("CAPTURADOR_SHOT") {
        match shot.as_str() {
            "panel" => rune::App::new(ui::spec())
                .window_options(ui::panel_window_options(false))
                .run(),
            "settings" => rune::App::new(settings::spec())
                .titlebar(rune_settings::integrated_titlebar(
                    rune_settings::TITLEBAR_HEIGHT,
                ))
                .run(),
            "hud" => rune::run(ui::hud_spec()),
            "gallery" => rune::run(gallery::spec()),
            "pin" => rune::run(pin::spec()),
            "toast" => rune::run(toast::spec()),
            "printscreen" => run_printscreen_setup(),
            other => eprintln!(
                "CAPTURADOR_SHOT desconocido: {other}. Usa panel, settings, hud, gallery, pin, toast o printscreen."
            ),
        }
        return;
    }
    if std::env::args_os().any(|arg| arg == "--snap" || arg == "--tree") {
        rune::run(ui::spec());
        return;
    }
    let _instance = match platform::initialize() {
        Ok(instance) => instance,
        Err(e) => {
            platform::report(&e);
            return;
        }
    };
    ui::run();
}

#[cfg(not(any(windows, target_os = "linux")))]
fn main() {
    if std::env::args_os().any(|arg| arg == "--scroll-capture") {
        // El backend mock responde `Err` explícito, nunca `Ok(None)`.
        run_scroll_capture();
        return;
    }
    eprintln!("Fase 1 solo admite Windows.");
}
