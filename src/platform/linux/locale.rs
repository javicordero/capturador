//! Idioma de la interfaz en Linux.
//!
//! Se lee el locale POSIX: LC_ALL, luego LANG y luego LC_MESSAGES. El mapeo a
//! SystemLanguage es puro y se prueba en cualquier host
//! (platform::api::language_from_locale).
//!
//! Pendiente de compilar en un Linux real.

use crate::platform::{SystemLanguage, api::language_from_locale};

/// Idioma que anuncia el sistema; sin locale se asume inglés.
pub fn system_ui_language() -> SystemLanguage {
    let locale = ["LC_ALL", "LANG", "LC_MESSAGES"]
        .into_iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .unwrap_or_default();
    language_from_locale(&locale)
}
