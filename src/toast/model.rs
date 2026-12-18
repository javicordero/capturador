//! Modelo y estado del aviso: acciones que emite, contenido de cada tarjeta
//! (captura o texto), miniatura retenida y estado de tema e idioma de la pila.
//!
//! [`ToastStack`] vive en la raíz del módulo: es la fachada pública y el estado
//! que el resto de submódulos consulta y muta.
use std::path::{Path, PathBuf};

use rune::Image;

use super::*;
/// Acción que emite el aviso.
///
/// `ui.rs` (su dueño) aplica la acción. El módulo no ejecuta nada: solo
/// entrega al callback lo que reciba de `act`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Save,
    Copy,
    CopyPaths,
    Pin,
    ShowInFolder,
    Open,
    Remove,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub command: Command,
    pub ids: Vec<u64>,
}

/// Por qué no se pudo abrir una captura desde el aviso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// No hay PNG: ni la ruta de la tarjeta ni una miniatura que materializar.
    Missing,
    /// El visor del sistema rechazó la ruta.
    Failed(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => f.write_str("la captura ya no está en disco"),
            Self::Failed(detail) => write!(f, "{detail}"),
        }
    }
}

/// Callback de acciones. `Send + Sync` porque puede guardarse en estado
/// compartido, aunque se invoque en el hilo de UI.
pub type OnToastAction = Arc<dyn Fn(Action) + Send + Sync + 'static>;

/// Contenido de una tarjeta del aviso.
pub(super) enum CardContent {
    /// Miniatura de una captura.
    Capture {
        path: PathBuf,
        dimensions: (u32, u32),
    },
    /// Texto breve de estado (sesión iniciada/finalizada…).
    Message { text: String },
}

/// Acuse visual breve tras copiar desde la barra del aviso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CopyFeedback {
    pub(super) command: Command,
    /// `Some(id)` para la barra de una tarjeta; `None` para la barra común.
    pub(super) target: Option<u64>,
    /// Capturas incluidas en la acción, para el texto de la confirmación.
    pub(super) count: usize,
    /// Tiempo restante en milisegundos; se descuenta también bajo el puntero.
    pub(super) remaining_ms: u64,
}

pub(super) struct Card {
    pub(super) id: u64,
    pub(super) content: CardContent,
    pub(super) selected: bool,
    /// Plazo absoluto del reloj simulado para empezar el desvanecido. Las
    /// capturas de sesión no tienen plazo (`None`): se quedan hasta ser
    /// desalojadas por el tope o retiradas. Las sueltas y las de texto sí.
    pub(super) deadline_ms: Option<u64>,
    /// El intervalo anterior al primer poll de la tarjeta no cuenta como visible.
    pub(super) pending_poll: bool,
    /// Instante absoluto en el que empezó el desvanecido.
    pub(super) fade_started_ms: Option<u64>,
}

impl Card {
    pub(super) fn is_capture(&self) -> bool {
        matches!(&self.content, CardContent::Capture { .. })
    }

    pub(super) fn path(&self) -> Option<&Path> {
        match &self.content {
            CardContent::Capture { path, .. } => Some(path),
            CardContent::Message { .. } => None,
        }
    }

    pub(super) fn dimensions(&self) -> Option<(u32, u32)> {
        match &self.content {
            CardContent::Capture { dimensions, .. } => Some(*dimensions),
            CardContent::Message { .. } => None,
        }
    }

    pub(super) fn message(&self) -> Option<&str> {
        match &self.content {
            CardContent::Message { text } => Some(text),
            CardContent::Capture { .. } => None,
        }
    }
}

pub(super) struct Thumb {
    pub(super) path: PathBuf,
    /// Lado máximo pedido al decodificador, en puntos (el de la miniatura).
    pub(super) edge: f32,
    pub(super) scale: f32,
    pub(super) image: Image,
}

impl ToastStack {
    /// Crea la pila con su callback de acciones.
    pub fn new(on_action: OnToastAction) -> Self {
        Self {
            cards: Vec::new(),
            session: false,
            theme: Theme::Dark,
            on_action,
            images: ImageCache::new(Arc::new(|| {})),
            thumbs: HashMap::new(),
            scale: 1.0,
            window: None,
            overlay: None,
            now_ms: 0,
            last_poll_ms: None,
            applied_size_pt: (0.0, 0.0),
            max_thumb_pt: (THUMB_MAX_WIDTH_PT, THUMB_MAX_HEIGHT_PT),
            window_visible: false,
            show_wanted: false,
            message_seq: 0,
            dragging: false,
            capture_paused: false,
            hovered: false,
            hovered_card: None,
            copy_feedback: None,
            language: Language::default(),
        }
    }

    /// Marca que el puntero entra o sale de la tarjeta `id`.
    pub(super) fn set_card_hovered(&mut self, id: u64, inside: bool) {
        if inside {
            self.hovered_card = Some(id);
        } else if self.hovered_card == Some(id) {
            self.hovered_card = None;
        }
    }

    /// `true` si el puntero está sobre la tarjeta visible `id`; solo entonces
    /// se pinta su barra de acciones.
    pub(super) fn card_hovered(&self, id: u64) -> bool {
        self.hovered_card == Some(id) && self.contains(id)
    }

    /// Tema explícito del aviso.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// Tema actual.
    pub fn theme(&self) -> Theme {
        self.theme
    }

    /// Idioma de las etiquetas accesibles y ayudas de las tarjetas.
    pub fn set_language(&mut self, language: Language) {
        self.language = language;
    }

    /// Mapea el esquema de color nativo de `ui.rs` al tema del aviso.
    pub fn set_color_scheme(&mut self, scheme: rune::ColorScheme) {
        self.theme = match scheme {
            rune::ColorScheme::Dark => Theme::Dark,
            rune::ColorScheme::Light => Theme::Light,
            rune::ColorScheme::System => Theme::System,
        };
    }

    /// `true` para la paleta oscura, resolviendo `Theme::System` con
    /// `system_dark` a través de la decisión única compartida con el marco.
    pub fn is_dark(&self, system_dark: bool) -> bool {
        crate::settings::resolve_theme_for(self.theme, system_dark).dark()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toast::test_support::*;

    #[test]
    fn themes_and_session_flag_are_public_state() {
        let mut s = stack();
        assert!(s.is_dark(false));
        s.set_theme(Theme::Light);
        assert!(!s.is_dark(true));
        s.set_color_scheme(rune::ColorScheme::System);
        assert_eq!(s.theme(), Theme::System);
        assert!(s.is_dark(true));
        assert!(!s.in_session());
        s.set_session(true);
        assert!(s.in_session());
        // El aviso comparte la decisión única con el marco y el resto de vistas.
        for theme in Theme::ALL {
            s.set_theme(theme);
            for system_dark in [false, true] {
                assert_eq!(
                    s.is_dark(system_dark),
                    crate::settings::resolve_theme(theme, system_dark).dark(),
                    "aviso: {theme:?}, sistema oscuro={system_dark}"
                );
            }
        }
    }
}
