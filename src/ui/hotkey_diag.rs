//! Diagnóstico opcional de entrega de Impr Pant (`CAPTURADOR_DIAG_HOTKEY`).
//!
//! Se movió desde `ui.rs` sin cambios de lógica.

use super::*;
const HOTKEY_DIAG_WAIT_SECS: u64 = 20;

/// Which configurable shortcut owns `chord`, in `hotkey_specs` order.
///
/// Pure: compares the stored chords (translated by `Chord::parse`, the same
/// table the host registers with) against the delivered chord. `None` means no
/// field would react to that press.
pub(super) fn shortcut_action_for(
    hotkeys: &preferences::Hotkeys,
    chord: hotkey_host::Chord,
) -> Option<ShortcutAction> {
    [
        (ShortcutAction::Replace, &hotkeys.capture),
        (ShortcutAction::Session, &hotkeys.session_toggle),
        (ShortcutAction::Finish, &hotkeys.session_finish),
        (ShortcutAction::Save, &hotkeys.save_batch),
    ]
    .into_iter()
    .find(|(_, stored)| hotkey_host::Chord::parse(stored).ok() == Some(chord))
    .map(|(action, _)| action)
}

/// What `shortcut_handler(action)` does, for diagnostics.
pub(super) fn describe_shortcut_action(action: ShortcutAction) -> &'static str {
    match action {
        ShortcutAction::Replace => "capturar región y reemplazar el lote",
        ShortcutAction::Session => "iniciar la sesión o capturar si ya está activa",
        ShortcutAction::Finish => "finalizar la sesión de capturas",
        ShortcutAction::Save => "guardar el lote",
    }
}

/// Opt-in diagnostic (`CAPTURADOR_DIAG_HOTKEY=1`) for Print Screen delivery.
///
/// Registers bare Print Screen in the thread host exactly like the app does,
/// prints the raw Windows setting (read-only), what `hotkey_route` decides,
/// which action the default preferences would dispatch for that chord, why
/// `start_capture` could discard it, whether `RegisterHotKey` accepted it
/// (with the error code when it fails) and every `WM_HOTKEY` received while it
/// waits. It creates no windows, reads no preferences file and writes nothing.
/// Run it from a terminal, press Print Screen while it waits and read the
/// verdict.
pub(super) fn run_hotkey_diagnostic() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let value = printscreen::read_user_raw();
    eprintln!("[diag Impr Pant] PrintScreenKeyForSnippingEnabled (crudo): {value:?}");
    let state = printscreen::state();
    eprintln!("  clasificación: {state:?}");
    eprintln!("  needs_fix: {}", state.needs_fix());
    eprintln!("  política: {:?}", printscreen::policy());
    eprintln!(
        "  entrega esperada: {:?}",
        crate::hotkeys::printscreen_delivery(state.needs_fix())
    );
    match hotkey_route("Impr Pant") {
        Ok(HotkeyRoute::Thread(chord)) => eprintln!("  hotkey_route = Thread ({chord:?})"),
        Ok(HotkeyRoute::Window) => eprintln!("  hotkey_route = Window"),
        Err(error) => {
            eprintln!("  hotkey_route = error: {error}");
            return;
        }
    }
    let Ok(chord) = hotkey_host::Chord::parse("Impr Pant") else {
        return;
    };
    // Preferencias por defecto, sin tocar el archivo del usuario: es lo que la
    // app despacharía con una configuración recién instalada.
    let defaults = preferences::Hotkeys::default();
    let action = shortcut_action_for(&defaults, chord);
    match action {
        Some(action) => eprintln!(
            "  acción por preferencias por defecto: {action:?} → {}",
            describe_shortcut_action(action)
        ),
        None => eprintln!(
            "  acción por preferencias por defecto: ninguna (Impr Pant no está en ningún campo)"
        ),
    }
    // Las guardas reales de start_capture, evaluadas con lo que hay aquí: en
    // este diagnóstico no existe panel, así que una captura no podría arrancar.
    eprintln!(
        "  guardas de start_capture: busy → se descarta con «{}»; sin panel/ventana → no arranca.",
        crate::i18n::tr(preferences::Language::Es, "message.capture_in_progress")
    );
    eprintln!(
        "  en este diagnóstico (sin panel): capture_refusal = {:?}",
        capture_refusal(false, false, false)
    );
    let presses = Arc::new(AtomicUsize::new(0));
    let counter = presses.clone();
    let started = std::time::Instant::now();
    match hotkey_host::ThreadHotkey::spawn(
        chord,
        Box::new(move || {
            let count = counter.fetch_add(1, Ordering::SeqCst) + 1;
            let dispatched = match action {
                Some(action) => format!("{action:?} → {}", describe_shortcut_action(action)),
                None => "ninguna acción".to_string(),
            };
            eprintln!(
                "  WM_HOTKEY recibido ({count}) a los {:?} → despacharía {dispatched}",
                started.elapsed()
            );
        }),
    ) {
        Ok(mut host) => {
            eprintln!("  RegisterHotKey(NULL) = OK (sin código de error útil en éxito)");
            eprintln!("  Pulsa Impr Pant ahora; espero {HOTKEY_DIAG_WAIT_SECS} s…");
            std::thread::sleep(std::time::Duration::from_secs(HOTKEY_DIAG_WAIT_SECS));
            host.stop();
            if presses.load(Ordering::SeqCst) == 0 {
                eprintln!(
                    "  VEREDICTO: no llegó ningún WM_HOTKEY. Si pulsaste Impr Pant, \
                     Windows se la quedó (Recortes)."
                );
            } else {
                eprintln!(
                    "  VEREDICTO: {} WM_HOTKEY; la tecla llega a Capturador.",
                    presses.load(Ordering::SeqCst)
                );
            }
        }
        Err(error) => eprintln!("  RegisterHotKey(NULL) = ERROR: {error}"),
    }
}
