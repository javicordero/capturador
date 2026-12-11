//! Claves estables de los elementos de la vista (barra lateral, filas y
//! página de contenido).
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use crate::settings::Section;

// ---------------------------------------------------------------------------
// Claves de elemento
// ---------------------------------------------------------------------------

/// Clave de la entrada de la barra lateral.
pub fn nav_key(section: Section) -> String {
    format!("ajustes-nav-{}", section.id())
}

/// Clave de una fila.
pub fn row_key(section: Section, id: &str) -> String {
    format!("ajustes-{}-{id}", section.id())
}

/// Clave de la página de contenido.
pub fn pane_key(section: Section) -> String {
    format!("ajustes-pane-{}", section.id())
}

#[cfg(test)]
mod tests {
    use crate::settings_view::test_support::*;
    use super::*;
    use crate::settings::Section;
    use crate::settings_texts::Lang;
    use std::collections::HashSet;

    #[test]
    fn row_and_nav_keys_are_unique_and_stable() {
        for section in Section::ALL {
            for lang in Lang::ALL {
                let model = model_in(section, lang);
                let keys: Vec<String> = model.rows().map(|row| row_key(section, row.id)).collect();
                let unique: HashSet<&String> = keys.iter().collect();
                assert_eq!(keys.len(), unique.len(), "claves repetidas en {section:?}");
                assert!(keys.iter().all(|key| key.starts_with("ajustes-")));
            }
            assert_eq!(nav_key(section), format!("ajustes-nav-{}", section.id()));

            let ids: Vec<&str> = model_of(section).flat().iter().map(|row| row.id).collect();
            let unique: HashSet<&&str> = ids.iter().collect();
            assert_eq!(ids.len(), unique.len(), "ids repetidos en {section:?}");
        }
    }
}
