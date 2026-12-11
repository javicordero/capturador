//! Modelo del atajo: modificadores, atajo analizado, errores y constantes base.

use std::fmt;

/// Atajo por defecto en forma canónica lista para `rune::Shortcut::from_str`.
pub const DEFAULT_SHORTCUT: &str = "ctrl+shift+s";
/// Atajo por defecto tal y como se guarda en preferencias (etiquetas Windows).
pub const DEFAULT_STORED_SHORTCUT: &str = "Ctrl+Mayús+S";
/// Atajo por defecto para mostrar al usuario.
pub const DEFAULT_DISPLAY: &str = "Ctrl+Mayús+S";
/// `Ctrl+S` pertenece a la ventana (guardado local); nunca se registra global.
pub const LOCAL_SAVE_SHORTCUT: &str = "ctrl+s";

/// Modificador reconocido, en el orden en que se muestra/canonicaliza.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modifier {
    Control,
    Alt,
    Shift,
    Super,
}

impl Modifier {
    /// Token canónico que se pasa a `rune::Shortcut`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Control => "ctrl",
            Self::Alt => "alt",
            Self::Shift => "shift",
            Self::Super => "super",
        }
    }

    /// Nombre para mostrar al usuario, como lo hace Windows en español.
    pub fn display(self) -> &'static str {
        match self {
            Self::Control => "Ctrl",
            Self::Alt => "Alt",
            Self::Shift => "Mayús",
            Self::Super => "Windows",
        }
    }
}

impl fmt::Display for Modifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display())
    }
}

/// Atajo validado y normalizado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedShortcut {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    /// Tecla final en forma canónica (`s`, `f11`, `printscreen`, ...).
    pub key: String,
}

impl ParsedShortcut {
    /// Modificadores presentes, en orden canónico.
    pub fn modifiers(&self) -> Vec<Modifier> {
        let mut modifiers = Vec::with_capacity(4);
        if self.control {
            modifiers.push(Modifier::Control);
        }
        if self.alt {
            modifiers.push(Modifier::Alt);
        }
        if self.shift {
            modifiers.push(Modifier::Shift);
        }
        if self.super_key {
            modifiers.push(Modifier::Super);
        }
        modifiers
    }

    /// La regla del producto: el atajo global debe llevar `Ctrl` o `Alt`.
    pub fn has_required_modifier(&self) -> bool {
        self.control || self.alt
    }

    /// Cadena canónica para `rune::Shortcut::from_str`.
    pub fn canonical(&self) -> String {
        let mut parts = Vec::with_capacity(5);
        for modifier in self.modifiers() {
            parts.push(modifier.as_str());
        }
        parts.push(self.key.as_str());
        parts.join("+")
    }

    /// Cadena para mostrar al usuario (`Ctrl+Mayús+S`).
    pub fn display(&self) -> String {
        let mut parts = Vec::with_capacity(5);
        for modifier in self.modifiers() {
            parts.push(modifier.display());
        }
        let key = display_key(&self.key);
        parts.push(key.as_str());
        parts.join("+")
    }
}

impl fmt::Display for ParsedShortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical())
    }
}

/// Error de especificación de atajo. Todos son deterministas y no dependen del
/// sistema: un atajo válido aquí puede seguir chocando con otra aplicación al
/// registrarlo, y eso lo reporta `ui.rs` con `ShortcutError::Conflict`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShortcutSpecError {
    /// Cadena vacía o solo espacios.
    Empty,
    /// Separador `+` sin contenido (`ctrl++s`, `ctrl+`).
    EmptyPart,
    /// El mismo modificador aparece dos veces (tras traducir sinónimos).
    DuplicateModifier(Modifier),
    /// No hay ni `Ctrl` ni `Alt`.
    MissingModifier,
    /// Solo modificadores, sin tecla final.
    MissingKey,
    /// Más de una tecla final.
    MultipleKeys { first: String, second: String },
    /// La tecla no está en el conjunto reconocido.
    UnknownKey(String),
    /// `Ctrl+S` es local de la ventana y no se registra globalmente.
    ReservedForLocalEditing,
}

impl fmt::Display for ShortcutSpecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("El atajo está vacío."),
            Self::EmptyPart => {
                f.write_str("El atajo tiene un separador «+» sin tecla o modificador.")
            }
            Self::DuplicateModifier(modifier) => {
                write!(f, "El modificador «{modifier}» está repetido.")
            }
            Self::MissingModifier => {
                f.write_str("El atajo debe incluir Ctrl o Alt además de la tecla.")
            }
            Self::MissingKey => f.write_str("Falta la tecla final del atajo."),
            Self::MultipleKeys { first, second } => write!(
                f,
                "Solo se admite una tecla final; se encontraron «{first}» y «{second}»."
            ),
            Self::UnknownKey(key) => write!(f, "«{key}» no es una tecla reconocida."),
            Self::ReservedForLocalEditing => {
                f.write_str("«Ctrl+S» es el atajo local de la ventana; no se registra globalmente.")
            }
        }
    }
}

impl std::error::Error for ShortcutSpecError {}

fn display_key(key: &str) -> String {
    match key {
        "printscreen" => "Impr Pant".into(),
        "escape" => "Esc".into(),
        "enter" => "Intro".into(),
        "backspace" => "Retroceso".into(),
        "delete" => "Supr".into(),
        "insert" => "Insert".into(),
        "home" => "Inicio".into(),
        "end" => "Fin".into(),
        "pageup" => "Re Pág".into(),
        "pagedown" => "Av Pág".into(),
        "up" => "Arriba".into(),
        "down" => "Abajo".into(),
        "left" => "Izquierda".into(),
        "right" => "Derecha".into(),
        "space" => "Espacio".into(),
        other => other.to_uppercase(),
    }
}
