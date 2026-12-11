//! Estado mínimo e inyectable de la vista de Ajustes y resolución de
//! textos de una fila.
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use super::*;
use crate::preferences::Language;
use crate::settings::{OpenChoice, Section};
use crate::settings_texts::{self, Lang};
use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Estado de la vista (mínimo, inyectable)
// ---------------------------------------------------------------------------

/// Proveedor de texto por clave para **sobrescribir** una etiqueta. Devuelve
/// `None` si no conoce la clave; entonces manda el catálogo
/// [`crate::settings_texts`] o, en último término, el texto español de la vista.
///
/// Por defecto no hay proveedor: la vista usa `settings_texts` con [`Lang`]
/// (español si no se indica). Es el punto de inyección para un catálogo
/// alternativo, sin acoplar este módulo a `i18n`.
pub type TextProvider = Arc<dyn Fn(&str) -> Option<String> + Send + Sync + 'static>;

/// Texto resuelto de una fila: etiqueta, pista de una línea y detalle técnico.
///
/// La pista (`hint`) nunca supera [`MAX_DESCRIPTION_CHARS`]: si el catálogo
/// trae una más larga se descarta para no pintar párrafos. El detalle
/// (`detail`) es el único texto que puede ser largo y va al tooltip, nunca a la
/// fila.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowText {
    /// Etiqueta visible.
    pub label: Cow<'static, str>,
    /// Pista de una línea, si la hay.
    pub hint: Option<Cow<'static, str>>,
    /// Detalle técnico para el tooltip.
    pub detail: Option<Cow<'static, str>>,
}

/// Convierte el idioma de las preferencias en el del catálogo de textos.
pub fn lang_from(language: Language) -> Lang {
    match language {
        Language::Es => Lang::Es,
        Language::En => Lang::En,
    }
}

/// Estado mínimo de la vista: apartado, búsqueda y fila enfocada.
#[derive(Clone, Default)]
pub struct SettingsViewState {
    /// Apartado visible.
    pub section: Section,
    /// Filtro opcional (vacío = sin filtro).
    pub query: Option<String>,
    /// Fila enfocada por teclado, por índice del modelo visible.
    pub focused_row: Option<usize>,
    /// Idioma de las etiquetas y pistas (español por defecto).
    pub lang: Lang,
    /// Copia por fotograma de la elección abierta. La fuente de verdad es
    /// [`Settings::open_choice`]; [`view`] la copia aquí para que
    /// [`SettingsView::render_model`] conserve su firma.
    pub open_choice: Option<OpenChoice>,
    text: Option<TextProvider>,
}

impl fmt::Debug for SettingsViewState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SettingsViewState")
            .field("section", &self.section)
            .field("query", &self.query)
            .field("focused_row", &self.focused_row)
            .field("lang", &self.lang)
            .field("open_choice", &self.open_choice)
            .field("text", &self.text.is_some())
            .finish()
    }
}

impl SettingsViewState {
    /// Estado del apartado dado, sin filtro ni foco.
    pub fn new(section: Section) -> Self {
        Self {
            section,
            ..Self::default()
        }
    }

    /// Añade o sustituye el filtro de búsqueda.
    pub fn with_query(mut self, query: impl Into<String>) -> Self {
        self.query = Some(query.into());
        self
    }

    /// Fija el idioma de los textos (por defecto, español).
    pub fn with_language(mut self, lang: Lang) -> Self {
        self.lang = lang;
        self
    }

    /// Copia la elección abierta del estado del panel para este fotograma.
    pub fn with_open_choice(mut self, open: Option<OpenChoice>) -> Self {
        self.open_choice = open;
        self
    }

    /// Inyecta un proveedor de textos que sobrescribe etiquetas del catálogo.
    pub fn with_text(mut self, provider: TextProvider) -> Self {
        self.text = Some(provider);
        self
    }

    /// Texto de una fila con clave: etiqueta, pista y detalle.
    ///
    /// Orden de resolución: proveedor inyectado → catálogo
    /// [`crate::settings_texts`] con [`Self::lang`] → `fallback_es`. La pista y
    /// el detalle solo salen del catálogo; nunca se inventan.
    pub fn text_of(&self, key: &'static str, fallback_es: &'static str) -> RowText {
        let entry = settings_texts::get(key);
        let override_label = self
            .text
            .as_ref()
            .and_then(|provider| provider(key))
            .filter(|text| !text.is_empty())
            .map(Cow::Owned);
        let label = match (override_label, entry) {
            (Some(label), _) => label,
            (None, Some(entry)) => Cow::Borrowed(entry.label(self.lang)),
            (None, None) => Cow::Borrowed(fallback_es),
        };
        let hint = entry
            .and_then(|entry| entry.hint(self.lang))
            .filter(|hint| hint.chars().count() <= MAX_DESCRIPTION_CHARS)
            .map(Cow::Borrowed);
        let detail = entry.map(|entry| Cow::Borrowed(entry.detail(self.lang)));
        RowText {
            label,
            hint,
            detail,
        }
    }

    /// Mueve el foco a la fila siguiente dentro de `len` filas.
    pub fn focus_next(&mut self, len: usize) {
        if len == 0 {
            self.focused_row = None;
            return;
        }
        self.focused_row = Some(match self.focused_row {
            Some(index) => (index + 1).min(len - 1),
            None => 0,
        });
    }

    /// Mueve el foco a la fila anterior dentro de `len` filas.
    pub fn focus_prev(&mut self) {
        self.focused_row = Some(match self.focused_row {
            Some(index) => index.saturating_sub(1),
            None => 0,
        });
    }

    /// Foco en la primera fila.
    pub fn focus_first(&mut self) {
        self.focused_row = Some(0);
    }

    /// Foco en la última fila de `len`.
    pub fn focus_last(&mut self, len: usize) {
        self.focused_row = len.checked_sub(1);
    }

    /// Quita el foco.
    pub fn clear_focus(&mut self) {
        self.focused_row = None;
    }
}

#[cfg(test)]
mod tests {
    use crate::settings_view::test_support::*;
    use super::*;
    use crate::settings::Section;
    use crate::settings_texts::Lang;
    use std::sync::Arc;

    #[test]
    fn keyboard_focus_walks_the_visible_rows() {
        let mut state = SettingsViewState::new(Section::General);
        assert_eq!(state.focused_row, None);
        state.focus_next(4);
        assert_eq!(state.focused_row, Some(0));
        state.focus_next(4);
        state.focus_next(4);
        state.focus_next(4);
        assert_eq!(state.focused_row, Some(3), "no se sale de la lista");
        state.focus_prev();
        assert_eq!(state.focused_row, Some(2));
        state.focus_prev();
        state.focus_prev();
        state.focus_prev();
        assert_eq!(state.focused_row, Some(0), "no baja de cero");
        state.focus_last(4);
        assert_eq!(state.focused_row, Some(3));
        state.focus_first();
        assert_eq!(state.focused_row, Some(0));
        state.clear_focus();
        assert_eq!(state.focused_row, None);
        state.focus_next(0);
        assert_eq!(state.focused_row, None);
    }

    #[test]
    fn text_provider_overrides_labels_and_keeps_details() {
        let provider: TextProvider = Arc::new(|key: &str| match key {
            "settings.section.general" => Some("General (catálogo propio)".to_string()),
            "settings.general.language" => Some("Lengua".to_string()),
            _ => None,
        });
        let state = SettingsViewState::new(Section::General).with_text(provider);
        let model = SettingsView::model(&Settings::default(), &state);
        assert_eq!(model.title, "General (catálogo propio)");
        let idioma = find(&model, "idioma");
        assert_eq!(idioma.label.as_ref(), "Lengua");
        assert!(
            idioma.description.is_none(),
            "solo quedan tres pistas visibles"
        );
        assert_eq!(
            idioma.tooltip.as_deref(),
            settings_texts::detail("settings.general.language", Lang::Es)
        );
        // Sin entrada en el proveedor manda el catálogo.
        assert_eq!(
            find(&model, "restablecer").label.as_ref(),
            "Restablecer valores"
        );
    }
}
