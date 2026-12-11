#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![deny(unsafe_code)]

#[cfg(any(windows, test))]
mod batch;
#[cfg(windows)]
#[allow(unsafe_code)]
mod clipboard;
#[cfg(windows)]
mod combine;
#[cfg(test)]
#[allow(unsafe_code)]
mod folder_picker;
#[cfg(windows)]
mod gallery;
#[cfg(windows)]
mod history;
#[cfg(windows)]
mod history_runtime;
#[cfg(windows)]
#[allow(unsafe_code)]
mod hotkey_host;
#[cfg(any(windows, test))]
mod hotkeys;
#[cfg(windows)]
mod i18n;
#[cfg(windows)]
mod icons;
#[cfg(windows)]
mod naming;
#[cfg(windows)]
mod panel_activation;
#[cfg(windows)]
#[allow(unsafe_code)]
mod panel_click_diag;
#[cfg(windows)]
#[allow(unsafe_code)]
mod panel_frame;
#[cfg(windows)]
mod panel_state;
#[cfg(windows)]
mod panel_theme;
#[cfg(windows)]
mod panel_thumbs;
#[cfg(windows)]
mod panel_view;
#[cfg(windows)]
mod pin;
#[cfg(windows)]
mod pin_runtime;
#[cfg(windows)]
#[allow(unsafe_code)]
mod platform;
// Alias temporal para que `crate::capture::…` siga resolviendo durante la
// migración a `platform::capture` (se elimina en el paso final).
#[cfg(windows)]
pub(crate) use platform::capture;
#[cfg(windows)]
mod preferences;
#[cfg(windows)]
#[allow(unsafe_code)]
mod printscreen;
#[cfg(windows)]
mod printscreen_setup;
#[cfg(test)]
mod save_flow;
#[cfg(windows)]
mod screenshots;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod settings_texts;
#[cfg(windows)]
mod settings_view;
#[cfg(windows)]
#[allow(unsafe_code)]
mod sound;
#[cfg(windows)]
#[allow(unsafe_code)]
mod startup;
#[cfg(windows)]
#[allow(unsafe_code)]
mod toast;
#[cfg(windows)]
mod tray_runtime;
#[cfg(windows)]
mod ui;

#[cfg(windows)]
fn main() {
    if std::env::args_os().any(|arg| arg == "--setup-printscreen") {
        printscreen_setup::run();
        return;
    }
    if let Ok(shot) = std::env::var("CAPTURADOR_SHOT") {
        match shot.as_str() {
            "panel" => rune::run(ui::spec()),
            "settings" => rune::run(settings::spec()),
            "hud" => rune::run(ui::hud_spec()),
            "gallery" => rune::run(gallery::spec()),
            "pin" => rune::run(pin::spec()),
            "toast" => rune::run(toast::spec()),
            "printscreen" => printscreen_setup::run(),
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

#[cfg(not(windows))]
fn main() {
    eprintln!("Fase 1 solo admite Windows.");
}
