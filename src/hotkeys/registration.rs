//! Registro y estado del panel: especificación, salud, entrega y titulares.

use super::model::{DEFAULT_DISPLAY, DEFAULT_SHORTCUT, ShortcutSpecError};
use super::parse::validate_global;

/// Campo de `preferences::Hotkeys` del que sale el atajo configurable.
pub const SAVE_HOTKEY_FIELD: &str = "save_batch";
/// Etiqueta de la acción para el panel de configuración.
pub const REGISTRATION_LABEL: &str = "Guardar capturas";

/// Lo que `ui.rs` necesita para registrar el atajo global con `Rune::Shortcut`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistrationSpec {
    /// Cadena canónica lista para `Shortcut::from_str`.
    pub chord: String,
    /// Cadena legible para el panel de configuración.
    pub display: String,
    /// Etiqueta de la acción.
    pub label: &'static str,
    /// Campo de preferencias de origen.
    pub field: &'static str,
}

/// Especificación por defecto (`Ctrl+Mayús+S`), infalible.
pub fn registration_spec() -> RegistrationSpec {
    match registration_spec_for(DEFAULT_SHORTCUT) {
        Ok(spec) => spec,
        Err(_) => RegistrationSpec {
            chord: DEFAULT_SHORTCUT.into(),
            display: DEFAULT_DISPLAY.into(),
            label: REGISTRATION_LABEL,
            field: SAVE_HOTKEY_FIELD,
        },
    }
}

/// Especificación a partir del valor guardado en preferencias.
///
/// Rechaza atajos inválidos y también `Ctrl+S`, que es local y no debe
/// interceptarse globalmente.
pub fn registration_spec_for(stored: &str) -> Result<RegistrationSpec, ShortcutSpecError> {
    let parsed = validate_global(stored)?;
    let chord = parsed.canonical();
    Ok(RegistrationSpec {
        display: parsed.display(),
        chord,
        label: REGISTRATION_LABEL,
        field: SAVE_HOTKEY_FIELD,
    })
}

// ---------------------------------------------------------------------------
// Estado de registro por atajo (datos estructurados del panel)
// ---------------------------------------------------------------------------

/// Estado real de registro de un atajo con Windows.
///
/// Lo publica `ui.rs` a partir de su propio `Registration`; este módulo solo lo
/// describe para que la vista y los textos no tengan que interpretar cadenas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutState {
    /// Todavía no se intentó registrar.
    Pending,
    /// Windows lo aceptó.
    Accepted,
    /// Windows (o la validación previa) lo rechazó; el motivo va en
    /// [`ShortcutHealth::reason`].
    Refused,
}

impl ShortcutState {
    /// Etiqueta corta para el usuario, sin jerga.
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "sin comprobar",
            Self::Accepted => "registrado",
            Self::Refused => "no registrado",
        }
    }

    /// `true` solo para un rechazo real.
    pub fn is_failure(self) -> bool {
        matches!(self, Self::Refused)
    }
}

/// Un atajo configurable con su estado real de registro.
///
/// `ui.rs` lo construye desde `hotkey_specs()` + `shortcuts`; no consulta el
/// sistema ni vuelve a registrar nada. `reason` solo existe cuando el estado es
/// [`ShortcutState::Refused`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutHealth {
    /// Acción del atajo («Capturar», «Guardar capturas»...).
    pub label: &'static str,
    /// Combinación tal y como se guarda («Impr Pant», «Ctrl+Mayús+S»).
    pub chord: String,
    pub state: ShortcutState,
    /// Motivo del rechazo, ya redactado para el usuario.
    pub reason: Option<String>,
}

impl ShortcutHealth {
    /// `true` si Windows no aceptó este atajo.
    pub fn is_failure(&self) -> bool {
        self.state.is_failure()
    }

    /// Línea que responde a las tres preguntas: cuál, en qué estado y por qué.
    pub fn summary(&self) -> String {
        match (self.state, &self.reason) {
            (ShortcutState::Refused, Some(reason)) => format!(
                "{} ({}): {}; {reason}",
                self.label,
                self.chord,
                self.state.label()
            ),
            (ShortcutState::Refused, None) => format!(
                "{} ({}): {}; {} no lo aceptó.",
                self.label,
                self.chord,
                self.state.label(),
                registration_actor_lower()
            ),
            (state, _) => format!("{} ({}): {}.", self.label, self.chord, state.label()),
        }
    }
}

// ---------------------------------------------------------------------------
// Entrega: registro no es lo mismo que entrega
// ---------------------------------------------------------------------------

/// Entrega de la tecla al handler, separada del registro.
///
/// `RegisterHotKey` puede devolver éxito y Windows entregar la tecla a otra
/// aplicación (Recortes con Impr Pant): [`ShortcutState::Accepted`] no prueba
/// que el atajo funcione. Este tipo nombra esa incertidumbre en lugar de
/// esconderla.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeliveryState {
    /// Windows aceptó el registro; que la tecla llegue no se comprobó.
    Unverified,
    /// Se observó una entrega real al handler.
    Verified,
    /// Otra aplicación consume la tecla; `by` dice cuál.
    Blocked { by: String },
}

impl DeliveryState {
    /// Etiqueta corta para el usuario.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Unverified => "entrega sin verificar",
            Self::Verified => "entrega observada",
            Self::Blocked { .. } => "la recibe otra aplicación",
        }
    }

    /// `true` si se sabe que la tecla no llegará a Capturador.
    pub fn is_blocked(&self) -> bool {
        matches!(self, Self::Blocked { .. })
    }
}

/// Nota mínima que debe acompañar a un recuento de solo registro.
pub const DELIVERY_UNVERIFIED_NOTE: &str = "La entrega de las teclas no está verificada.";

/// Entrega conocida de Impr Pant según el ajuste de Windows.
///
/// Mientras otra aplicación la intercepte (`needs_fix` del panel), el registro
/// no puede leerse como éxito; sin ese problema, la entrega sigue sin
/// verificarse hasta observarla.
pub fn printscreen_delivery(needs_fix: bool) -> DeliveryState {
    if needs_fix {
        DeliveryState::Blocked {
            by: "Recortes de Windows".to_string(),
        }
    } else {
        DeliveryState::Unverified
    }
}

/// Un atajo con su registro y su entrega, que son cosas distintas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutReport {
    pub health: ShortcutHealth,
    pub delivery: DeliveryState,
}

impl ShortcutReport {
    pub fn new(health: ShortcutHealth, delivery: DeliveryState) -> Self {
        Self { health, delivery }
    }

    /// Línea de la fila: registro y entrega, cada uno con su estado.
    pub fn summary(&self) -> String {
        if self.health.is_failure() {
            return self.health.summary();
        }
        match &self.delivery {
            DeliveryState::Blocked { by } => format!(
                "{} ({}): {}; la recibe {by}.",
                self.health.label,
                self.health.chord,
                self.health.state.label()
            ),
            delivery => format!(
                "{} ({}): {}; {}.",
                self.health.label,
                self.health.chord,
                self.health.state.label(),
                delivery.label()
            ),
        }
    }
}

/// Cabecera del bloque de atajos: el recuento de registro va siempre
/// cualificado con la entrega. Nunca devuelve un «N/N» que pueda leerse como
/// «todo funciona».
///
/// El actor del registro es Windows en Windows y el escritorio/portal en el
/// resto de plataformas: Linux no debe anunciar «Windows aceptó».
pub fn registration_actor() -> &'static str {
    if cfg!(windows) {
        "Windows"
    } else {
        "El escritorio"
    }
}

fn registration_actor_lower() -> &'static str {
    if cfg!(windows) {
        "Windows"
    } else {
        "el escritorio"
    }
}

pub fn registration_headline(reports: &[ShortcutReport]) -> String {
    if reports.is_empty() {
        return "No hay atajos configurados.".to_string();
    }
    if reports
        .iter()
        .all(|report| report.health.state == ShortcutState::Pending)
    {
        return "Registro de atajos: sin comprobar.".to_string();
    }

    let total = reports.len();
    let accepted = reports
        .iter()
        .filter(|report| report.health.state == ShortcutState::Accepted)
        .count();
    let refused = reports
        .iter()
        .filter(|report| report.health.is_failure())
        .count();
    let verified = reports
        .iter()
        .filter(|report| report.delivery == DeliveryState::Verified)
        .count();

    let actor = registration_actor();
    let mut text = if refused == 0 {
        format!("{actor} aceptó {accepted} de {total} registros.")
    } else {
        format!("{actor} rechazó {refused} de {total} registros.")
    };

    let mut blocking = Vec::new();
    for report in reports {
        if let DeliveryState::Blocked { by } = &report.delivery {
            blocking.push(format!(
                "{} ({}) la recibe {by}",
                report.health.label, report.health.chord
            ));
        }
    }
    if !blocking.is_empty() {
        text.push_str(&format!(
            " Ojo: {}; Capturador no la verá.",
            blocking.join(", ")
        ));
    } else if verified > 0 {
        text.push_str(&format!(
            " Entrega comprobada en {verified} de {total}; el resto sin verificar."
        ));
    } else if accepted > 0 {
        text.push(' ');
        text.push_str(DELIVERY_UNVERIFIED_NOTE);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotkeys::{DEFAULT_SHORTCUT, DEFAULT_STORED_SHORTCUT, canonical_chord, is_valid};

    fn health(label: &'static str, chord: &str, state: ShortcutState) -> ShortcutHealth {
        ShortcutHealth {
            label,
            chord: chord.to_string(),
            state,
            reason: None,
        }
    }

    // 1
    #[test]
    fn default_spec_matches_stored_preferences_default() {
        assert_eq!(
            canonical_chord(DEFAULT_STORED_SHORTCUT).unwrap(),
            DEFAULT_SHORTCUT
        );
        assert!(is_valid(DEFAULT_SHORTCUT));
        let spec = registration_spec();
        assert_eq!(spec.chord, "ctrl+shift+s");
        assert_eq!(spec.display, "Ctrl+Mayús+S");
        assert_eq!(spec.field, "save_batch");
        assert_eq!(spec.label, REGISTRATION_LABEL);
    }

    // 31
    #[test]
    fn headline_qualifies_registration_without_claiming_delivery() {
        let accepted = [
            ("Capturar", "Impr Pant"),
            ("Capturar y acumular", "Ctrl+Mayús+A"),
            ("Sesión", "Ctrl+Mayús+E"),
            ("Guardar capturas", "Ctrl+Mayús+S"),
        ]
        .map(|(label, chord)| {
            ShortcutReport::new(
                health(label, chord, ShortcutState::Accepted),
                DeliveryState::Unverified,
            )
        });
        let headline = registration_headline(&accepted);
        assert!(!headline.contains("4/4"), "{headline}");
        assert!(headline.contains("aceptó 4 de 4"), "{headline}");
        assert!(headline.contains("entrega"), "{headline}");
        assert!(headline.contains("no está verificada"), "{headline}");

        let mut blocked = accepted.clone();
        blocked[0].delivery = printscreen_delivery(true);
        let headline = registration_headline(&blocked);
        assert!(headline.contains("Recortes"), "{headline}");
        assert!(headline.contains("Impr Pant"), "{headline}");

        let mut verified = accepted.clone();
        verified[2].delivery = DeliveryState::Verified;
        let headline = registration_headline(&verified);
        assert!(headline.contains("Entrega comprobada en 1"), "{headline}");

        let refused = ShortcutReport::new(
            ShortcutHealth {
                reason: Some("atajo ocupado".into()),
                ..health("Capturar", "Impr Pant", ShortcutState::Refused)
            },
            DeliveryState::Unverified,
        );
        let headline = registration_headline(&[refused]);
        assert!(headline.contains("rechazó 1 de 1"), "{headline}");
    }

    // 32
    #[test]
    fn printscreen_delivery_follows_windows_interception() {
        assert_eq!(
            printscreen_delivery(true),
            DeliveryState::Blocked {
                by: "Recortes de Windows".into()
            }
        );
        assert_eq!(printscreen_delivery(false), DeliveryState::Unverified);
        assert!(printscreen_delivery(true).is_blocked());
        assert!(!printscreen_delivery(false).is_blocked());
        assert_eq!(DeliveryState::Verified.label(), "entrega observada");
        assert_eq!(DeliveryState::Unverified.label(), "entrega sin verificar");
    }
}
