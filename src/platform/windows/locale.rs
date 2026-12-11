//! Idioma de interfaz del usuario.

use crate::platform::SystemLanguage;
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

/// Idioma de la interfaz de Windows según su LANGID.
///
/// Solo mira los 10 bits del idioma primario: `0x0A` es español y cualquier
/// otro es [`SystemLanguage::Other`], la misma regla que aplica
/// `preferences::Language::from_langid`.
pub fn system_ui_language() -> SystemLanguage {
    // SAFETY: GetUserDefaultUILanguage no recibe punteros ni requiere limpieza.
    let langid = unsafe { GetUserDefaultUILanguage() };
    if langid & 0x03ff == 0x0a {
        SystemLanguage::Spanish
    } else {
        SystemLanguage::Other
    }
}
