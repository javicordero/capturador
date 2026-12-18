//! Paridad del contrato entre los backends de la fachada.
//!
//! Cada símbolo del Anexo A del diseño se referencia con su firma exacta en
//! `windows` (solo Windows) y en `mock` (siempre en prueba). Si un backend
//! cambia un tipo, un parámetro o un valor de retorno, esta prueba deja de
//! compilar; añadir un símbolo al contrato obliga a añadirlo aquí.

#[cfg(target_os = "linux")]
use super::linux;
use super::mock;
#[cfg(windows)]
use super::windows;
use super::{
    CivilTime, ClipboardFormat, PlatformCapabilities, RegistryError, RegistryHive, SystemLanguage,
};

/// Referencia cada símbolo del contrato con la firma que el llamador espera.
///
/// Se expande dos veces, una por backend, con la misma lista: no hay ramas por
/// plataforma dentro del macro, así que los dos deben coincidir exactamente.
macro_rules! assert_contract {
    ($backend:ident) => {{
        use std::mem::size_of;
        use std::path::Path;

        // Tipos opacos.
        let _ = size_of::<$backend::Instance>();
        let _ = size_of::<$backend::ClipboardOwner>();
        let _ = size_of::<$backend::ClipboardBlock>();
        let _ = size_of::<$backend::ThreadHotkey>();
        let _ = size_of::<$backend::RegistryKey>();
        let _ = size_of::<$backend::CaptureVisibility>();

        // Ciclo de vida.
        let _: fn() -> Result<$backend::Instance, String> = $backend::initialize;
        let _: fn(&str) = $backend::report;

        // Ventana, foco, DPI y silueta.
        let _: fn() -> rune::DisplayTarget = $backend::active_display;
        let _: fn(
            std::iter::Empty<&'static rune::WindowHandle>,
        ) -> Result<$backend::CaptureVisibility, String> =
            $backend::CaptureVisibility::hide_windows;
        let _: fn($backend::CaptureVisibility) -> bool = $backend::CaptureVisibility::restore;
        let _: fn($backend::CaptureVisibility, fn(&rune::WindowHandle) -> bool) -> bool =
            $backend::CaptureVisibility::restore_if;
        let _: fn(&rune::WindowHandle, f32, f32) -> Result<(), String> = $backend::fit_client_size;
        let _: fn(&rune::WindowHandle, f32) -> Result<(), String> = $backend::round_window;
        let _: fn(&rune::WindowHandle) -> Result<(), String> = $backend::request_rounded_corners;
        let _: fn() -> Result<(), String> = $backend::sync_compositor;
        let _: fn(&rune::WindowHandle, bool) -> Result<(), String> =
            $backend::set_panel_no_activate;
        let _: fn(&rune::WindowHandle) -> Result<(), String> = $backend::activate_for_keyboard;
        let _: fn(&rune::WindowHandle) -> bool = $backend::pointer_over_window;
        let _: fn() -> Option<(i32, i32)> = $backend::cursor_position;

        // Portapapeles.
        let _: fn(
            usize,
            fn(&mut [u8]) -> Result<(), String>,
        ) -> Result<$backend::ClipboardBlock, String> = $backend::ClipboardBlock::with_len;
        let _: fn(
            &$backend::ClipboardOwner,
            u32,
            &mut [(ClipboardFormat, $backend::ClipboardBlock)],
        ) -> Result<(), String> = $backend::ClipboardOwner::publish;
        let _: fn(fn(&$backend::ClipboardOwner) -> Result<(), String>) -> Result<(), String> =
            $backend::with_clipboard_owner::<()>;
        let _: fn() -> u32 = $backend::clipboard_sequence;

        // Atajos globales.
        let _: fn(std::io::Error) -> $backend::HotkeyError = $backend::HotkeyError::ThreadSpawn;
        let _: fn(u32) -> $backend::HotkeyError = $backend::HotkeyError::Register;
        let _ = $backend::HotkeyError::EndedEarly;
        let _ = $backend::HotkeyError::Unsupported;
        let _: fn(
            u32,
            u16,
            Box<dyn Fn() + Send + 'static>,
        ) -> Result<$backend::ThreadHotkey, $backend::HotkeyError> = $backend::ThreadHotkey::spawn;
        let _: fn(&mut $backend::ThreadHotkey) = $backend::ThreadHotkey::stop;

        // Registro.
        let _: fn(RegistryHive, &str) -> Result<$backend::RegistryKey, RegistryError> =
            $backend::RegistryKey::open_query;
        let _: fn(RegistryHive, &str) -> Result<$backend::RegistryKey, RegistryError> =
            $backend::RegistryKey::open_write;
        let _: fn(RegistryHive, &str) -> Result<$backend::RegistryKey, RegistryError> =
            $backend::RegistryKey::open_read_write;
        let _: fn(RegistryHive, &str) -> Result<$backend::RegistryKey, RegistryError> =
            $backend::RegistryKey::create;
        let _: fn(&$backend::RegistryKey, &str) -> Result<Option<u32>, RegistryError> =
            $backend::RegistryKey::read_dword;
        let _: fn(&$backend::RegistryKey, &str, u32) -> Result<(), RegistryError> =
            $backend::RegistryKey::write_dword;
        let _: fn(&$backend::RegistryKey, &str) -> Result<Option<String>, RegistryError> =
            $backend::RegistryKey::read_string;
        let _: fn(&$backend::RegistryKey, &str) -> Result<Option<String>, RegistryError> =
            $backend::RegistryKey::read_text;
        let _: fn(&$backend::RegistryKey, &str, &str) -> Result<(), RegistryError> =
            $backend::RegistryKey::write_string;
        let _: fn(&$backend::RegistryKey, &str) -> Result<(), RegistryError> =
            $backend::RegistryKey::delete_value;
        let _: fn(RegistryHive, &str) -> Result<(), RegistryError> = $backend::delete_key;
        let _: fn(RegistryHive, &str) -> Result<(), RegistryError> = $backend::delete_tree;
        let _: fn(&str, &str) -> Option<String> = $backend::read_hkcu_string;

        // Servicios del sistema.
        let _: fn(bool) -> bool = $backend::system_theme_dark;
        let _: fn() -> Result<(), String> = $backend::open_keyboard_settings_without_window;
        let _: fn(&Path) -> Result<(), String> = $backend::open_in_default_app;
        let _: fn(&Path) -> Result<(), String> = $backend::show_in_folder;
        let _: fn(&'static [u8]) = $backend::play_sound;
        let _: fn(u16) -> Option<char> = $backend::active_layout_char;
        let _: fn(CivilTime) -> Result<CivilTime, String> = $backend::local_time;
        let _: fn() -> Vec<std::path::PathBuf> = $backend::logical_drives;
        let _: fn() -> SystemLanguage = $backend::system_ui_language;

        // Capacidades declaradas.
        let _: fn() -> PlatformCapabilities = $backend::capabilities;
    }};
}

/// Contrato de captura de la sub-fachada: tipos, modos y firmas portables.
fn assert_capture_contract() {
    use std::mem::size_of;

    let _ = size_of::<super::capture::Region>();
    let _ = super::capture::Region {
        width: 0,
        height: 0,
        rgba: Vec::new(),
    };
    for mode in [
        super::capture::CaptureMode::Region,
        super::capture::CaptureMode::Window,
        #[cfg(windows)]
        super::capture::CaptureMode::Scroll,
        super::capture::CaptureMode::Monitor,
        super::capture::CaptureMode::Primary,
        super::capture::CaptureMode::Desktop,
    ] {
        let _ = mode;
    }
    let _: fn(super::capture::CaptureMode) -> Result<Option<super::capture::Region>, String> =
        super::capture::capture;
    let _: fn() -> Result<Option<super::capture::Region>, String> = super::capture::select_region;
    let _: fn() -> Result<Option<super::capture::Region>, String> = super::capture::live_capture;
    let _: fn(&'static str) = super::capture::diag_mark_external;
    let _: fn(Vec<u8>, &[u8], u32, u32) -> Result<(), String> =
        super::capture::encode_capture_png::<Vec<u8>>;
}

#[cfg(windows)]
#[test]
fn windows_backend_matches_the_contract() {
    assert_contract!(windows);
}

#[cfg(target_os = "linux")]
#[test]
fn linux_backend_matches_the_contract() {
    assert_contract!(linux);
}

#[test]
fn mock_backend_matches_the_contract() {
    assert_contract!(mock);
}

#[test]
fn capture_contract_is_shared_by_every_backend() {
    assert_capture_contract();
}
