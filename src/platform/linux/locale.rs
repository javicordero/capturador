//! Idioma de la interfaz en Linux.
//!
//! Se lee el locale POSIX con la prioridad de la especificación: `LC_ALL`,
//! luego `LANG` y luego `LC_MESSAGES`. El mapeo a SystemLanguage es puro y
//! se prueba en cualquier host (`platform::api::language_from_locale`).
//!
//! Este módulo solo se compila en Linux (y sus tests solo corren allí).

use crate::platform::{SystemLanguage, api::language_from_locale};

/// Primer locale no vacío de las variables dadas, en orden de prioridad.
fn locale_from(lookup: impl Fn(&str) -> Option<String>) -> String {
    ["LC_ALL", "LANG", "LC_MESSAGES"]
        .into_iter()
        .find_map(|name| lookup(name).filter(|value| !value.is_empty()))
        .unwrap_or_default()
}

/// Idioma que anuncia el sistema; sin locale se asume inglés.
pub fn system_ui_language() -> SystemLanguage {
    language_from_locale(&locale_from(|name| std::env::var(name).ok()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn locale(vars: &[(&str, &str)]) -> String {
        let vars: HashMap<&str, &str> = vars.iter().copied().collect();
        locale_from(|name| vars.get(name).map(|value| (*value).to_string()))
    }

    #[test]
    fn lc_all_wins_over_lang_and_messages() {
        assert_eq!(
            locale(&[
                ("LC_ALL", "es_ES.UTF-8"),
                ("LANG", "en_US.UTF-8"),
                ("LC_MESSAGES", "fr_FR.UTF-8"),
            ]),
            "es_ES.UTF-8"
        );
        assert_eq!(
            locale(&[("LANG", "en_US.UTF-8"), ("LC_MESSAGES", "fr_FR.UTF-8")]),
            "en_US.UTF-8"
        );
        assert_eq!(locale(&[("LC_MESSAGES", "fr_FR.UTF-8")]), "fr_FR.UTF-8");
    }

    #[test]
    fn empty_values_fall_through() {
        assert_eq!(
            locale(&[("LC_ALL", ""), ("LANG", "es_ES.UTF-8")]),
            "es_ES.UTF-8"
        );
    }

    #[test]
    fn no_locale_is_the_empty_string() {
        assert_eq!(locale(&[]), "");
        assert_eq!(language_from_locale(""), SystemLanguage::Other);
    }
}
