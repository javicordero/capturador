//! Navegación y selección del panel de Ajustes.
//!
//! Apartados ([`Section`]), cambio de apartado y estado del popup de
//! elección. No emite acciones: solo mueve el estado transitorio de la vista.

use super::model::conflict_notice;
use super::state::{OpenChoice, Section, Settings};

impl Section {
    /// Apartados visibles en la barra lateral, en orden.
    ///
    /// `Apariencia` ya no es una sección propia: se canoniza a `General`, donde
    /// vive la fila de tema. La variante se conserva porque `ui.rs` la usa.
    pub const ALL: [Self; 3] = [Self::General, Self::Capturas, Self::Archivos];

    /// Apartado real de un alias de compatibilidad.
    pub fn canonical(self) -> Self {
        match self {
            Self::Atajos => Self::Capturas,
            Self::Historial => Self::Archivos,
            Self::Privacidad | Self::Apariencia => Self::General,
            other => other,
        }
    }

    /// Identificador estable (claves de elemento y depuración).
    ///
    /// Los alias devuelven el id de su apartado real para que las claves de
    /// fila y barra lateral coincidan con lo que se pinta.
    pub fn id(self) -> &'static str {
        match self.canonical() {
            Self::General => "general",
            Self::Capturas => "capturas",
            Self::Archivos => "archivos",
            Self::Apariencia | Self::Atajos | Self::Historial | Self::Privacidad => unreachable!(),
        }
    }

    /// Título visible (español; la i18n llega aparte).
    pub fn title(self) -> &'static str {
        match self.canonical() {
            Self::General => "General",
            Self::Capturas => "Atajos de teclado",
            Self::Archivos => "Archivos e historial",
            Self::Apariencia | Self::Atajos | Self::Historial | Self::Privacidad => unreachable!(),
        }
    }

    /// Apartado anterior o siguiente, con vuelta en los extremos.
    ///
    /// Los alias se canonizan antes de desplazarse: `Privacidad` se mueve
    /// desde `General`, no desde una sección que no se pinta.
    pub fn offset(self, delta: isize) -> Self {
        let current = self.canonical();
        let index = Self::ALL
            .iter()
            .position(|section| *section == current)
            .unwrap_or(0) as isize;
        let len = Self::ALL.len() as isize;
        Self::ALL[(index + delta).rem_euclid(len) as usize]
    }
}

impl Settings {
    /// Changes the visible section without emitting an action. The host uses it
    /// when the tray asks for a specific page (for example History).
    pub fn show_section(&mut self, section: Section) {
        let section = section.canonical();
        if self.section != section {
            self.section = section;
            self.notice = None;
            self.capture = None;
            self.open_choice = None;
            self.printscreen_confirm = None;
        }
    }

    /// Cambia de apartado y limpia estados transitorios.
    pub fn select(&mut self, section: Section) {
        if self.section == section {
            return;
        }
        self.section = section;
        self.capture = None;
        self.reset_armed = false;
        self.open_choice = None;
        self.printscreen_confirm = None;
        self.altgr_armed = None;
        self.notice = conflict_notice(&self.prefs);
    }

    /// Elección desplegable abierta, si la hay.
    pub fn open_choice(&self) -> Option<OpenChoice> {
        self.open_choice
    }

    /// Abre la elección de la fila `row` con `selected` resaltada o, si esa
    /// misma fila ya está abierta, la cierra (toggle). Solo hay un popup a la
    /// vez: abrir otro cierra el anterior.
    pub fn toggle_choice(&mut self, section: Section, row: &'static str, selected: usize) {
        let section = section.canonical();
        self.open_choice = match self.open_choice {
            Some(open) if open.section == section && open.row == row => None,
            _ => Some(OpenChoice {
                section,
                row,
                highlight: selected,
            }),
        };
    }

    /// Abre (o recoloca el resaltado de) la elección indicada.
    ///
    /// El apartado se canoniza igual que en [`Settings::toggle_choice`]: un
    /// alias (por ejemplo `Apariencia`) abre la fila de su apartado real.
    pub fn open_choice_at(&mut self, section: Section, row: &'static str, selected: usize) {
        self.open_choice = Some(OpenChoice {
            section: section.canonical(),
            row,
            highlight: selected,
        });
    }

    /// Cierra el popup sin emitir ninguna acción.
    pub fn close_choice(&mut self) {
        self.open_choice = None;
    }

    /// Mueve el resaltado del popup `delta` posiciones con vuelta (envolvente).
    ///
    /// No emite nada: el valor solo cambia al confirmar. `len` es el número de
    /// opciones de la fila abierta.
    pub fn move_choice(&mut self, delta: isize, len: usize) {
        let Some(mut open) = self.open_choice else {
            return;
        };
        if len == 0 {
            return;
        }
        let len = len as isize;
        open.highlight = (open.highlight as isize + delta).rem_euclid(len) as usize;
        self.open_choice = Some(open);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::{Preferences, Theme};
    use crate::settings::test_support::recorder;

    // -- desplegables de elección (DROP-01) --------------------------------

    #[test]

    fn sections_wrap_around() {
        assert_eq!(Section::General.offset(-1), Section::Archivos);
        assert_eq!(Section::Archivos.offset(1), Section::General);
        assert_eq!(Section::Apariencia.offset(2), Section::Archivos);
        // Los alias se resuelven antes de desplazarse.
        assert_eq!(Section::Privacidad.offset(1), Section::Capturas);
    }

    #[test]
    fn open_choice_survives_sync_and_reject_but_not_a_section_change() {
        let (on_action, _log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        settings.open_choice_at(Section::General, "idioma", 1);
        assert_eq!(
            settings.open_choice(),
            Some(OpenChoice {
                section: Section::General,
                row: "idioma",
                highlight: 1,
            })
        );

        // Confirmar o rechazar no cierra el popup: no es un estado del control.
        settings.sync(Preferences::default());
        assert_eq!(settings.open_choice().map(|open| open.row), Some("idioma"));
        settings.reject("No se pudo guardar");
        assert_eq!(settings.open_choice().map(|open| open.row), Some("idioma"));

        // Cambiar de apartado invalida la fila y cierra el popup.
        settings.select(Section::Apariencia);
        assert_eq!(settings.open_choice(), None);
        settings.open_choice_at(Section::Apariencia, "tema", 0);
        settings.show_section(Section::General);
        assert_eq!(settings.open_choice(), None);
    }

    #[test]
    fn toggle_choice_opens_closes_and_keeps_a_single_popup() {
        let mut settings = Settings::default();
        settings.toggle_choice(Section::General, "idioma", 0);
        assert_eq!(
            settings.open_choice(),
            Some(OpenChoice {
                section: Section::General,
                row: "idioma",
                highlight: 0,
            })
        );

        // Abrir otra fila cierra la anterior: solo hay un popup.
        settings.toggle_choice(Section::Apariencia, "tema", 2);
        assert_eq!(
            settings
                .open_choice()
                .map(|open| (open.row, open.highlight)),
            Some(("tema", 2))
        );

        // La misma fila otra vez lo cierra (toggle).
        settings.toggle_choice(Section::Apariencia, "tema", 2);
        assert_eq!(settings.open_choice(), None);

        settings.close_choice();
        assert_eq!(settings.open_choice(), None, "cerrar es idempotente");
    }

    #[test]
    fn move_choice_wraps_and_never_emits_an_action() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        settings.open_choice_at(Section::Apariencia, "tema", 0);
        settings.move_choice(-1, 3);
        assert_eq!(settings.open_choice().map(|open| open.highlight), Some(2));
        settings.move_choice(1, 3);
        assert_eq!(settings.open_choice().map(|open| open.highlight), Some(0));
        settings.move_choice(5, 3);
        assert_eq!(settings.open_choice().map(|open| open.highlight), Some(2));
        settings.move_choice(0, 0);
        assert_eq!(
            settings.open_choice().map(|open| open.highlight),
            Some(2),
            "sin opciones el resaltado no se mueve"
        );
        assert_eq!(settings.preferences().theme, Theme::System);
        assert!(
            log.lock().unwrap().is_empty(),
            "mover el resaltado no emite"
        );
    }
}
