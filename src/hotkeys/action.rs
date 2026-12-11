//! Acción al pulsar el atajo según el número de capturas.

/// Aviso cuando se pulsa el atajo sin capturas en el lote.
pub const NO_CAPTURES_NOTICE: &str = "No hay capturas para guardar.";

/// Efecto de pulsar el atajo global.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveShortcutAction {
    /// Una captura: diálogo «Guardar como».
    SaveAsSingle,
    /// Varias capturas: elegir carpeta y guardar todas.
    SaveAllToFolder,
    /// Sin capturas: solo avisar ([`NO_CAPTURES_NOTICE`]).
    Nothing,
}

impl SaveShortcutAction {
    /// Clasifica por número de capturas.
    pub fn for_count(count: usize) -> Self {
        match count {
            0 => Self::Nothing,
            1 => Self::SaveAsSingle,
            _ => Self::SaveAllToFolder,
        }
    }

    /// `true` si la acción abre un diálogo del sistema.
    pub fn needs_dialog(self) -> bool {
        !matches!(self, Self::Nothing)
    }

    /// Aviso asociado, si la acción no hace nada.
    pub fn notice(self) -> Option<&'static str> {
        matches!(self, Self::Nothing).then_some(NO_CAPTURES_NOTICE)
    }
}

/// Punto de entrada del handler de `ui.rs`: decide el efecto del atajo.
pub fn on_trigger(count: usize) -> SaveShortcutAction {
    SaveShortcutAction::for_count(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    // 13
    #[test]
    fn trigger_count_maps_to_action() {
        assert_eq!(on_trigger(0), SaveShortcutAction::Nothing);
        assert_eq!(on_trigger(1), SaveShortcutAction::SaveAsSingle);
        assert_eq!(on_trigger(2), SaveShortcutAction::SaveAllToFolder);
        assert_eq!(on_trigger(9), SaveShortcutAction::SaveAllToFolder);
        assert_eq!(on_trigger(0).notice(), Some(NO_CAPTURES_NOTICE));
        assert_eq!(on_trigger(1).notice(), None);
        assert!(!on_trigger(0).needs_dialog());
        assert!(on_trigger(1).needs_dialog());
    }
}
