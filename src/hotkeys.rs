//! Atajo global configurable de guardado («Guardar como» / «Guardar todas»).
//!
//! Este módulo es **puro**: define la especificación canónica del atajo, su
//! validación, la traducción de tokens ES/EN, la acción que corresponde según
//! el número de capturas y el cálculo de nombres libres sin sobrescribir.
//!
//! Qué **no** hace:
//!
//! - No registra el atajo con Windows. Eso lo hace `ui.rs` con
//!   `rune::Shortcut` / `AppHandle::register_shortcut`.
//! - No escribe preferencias. `registration_spec_for` solo toma el valor
//!   guardado en `preferences::hotkeys.save_batch` y devuelve la cadena
//!   canónica que `ui.rs` debe registrar.
//! - No abre diálogos de archivo/carpeta ni toca el disco. Las funciones de
//!   nombres reciben un `Fn(&Path) -> bool` de existencia inyectable, de modo
//!   que las pruebas no necesitan IO.
//! - No intercepta `Ctrl+S`: ese atajo es local de la ventana y sigue viviendo
//!   en `ui.rs`. [`LOCAL_SAVE_SHORTCUT`] documenta la exclusión y
//!   [`validate_global`] la aplica a **cualquier** campo antes de registrarlo,
//!   con [`ShortcutSpecError::ReservedForLocalEditing`].
//!
//! Contrato con `ui.rs`:
//!
//! 1. `let spec = hotkeys::registration_spec_for(&prefs.hotkeys.save_batch)?;`
//! 2. `let shortcut: rune::Shortcut = spec.chord.parse()?;`
//! 3. `handle.register_shortcut(shortcut, handler)` donde `handler` llama a
//!    [`on_trigger`] con el número de capturas del lote.
//! 4. `SaveAsSingle` → diálogo «Guardar como»; cancelar produce
//!    [`SaveOutcome::cancelled`]. `SaveAllToFolder` → diálogo de carpeta y
//!    [`plan_batch`] antes de copiar. `Nothing` → mostrar
//!    [`NO_CAPTURES_NOTICE`].

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API de atajos y planificación de guardado ejercitada por las pruebas; el panel usa un subconjunto"
    )
)]
use std::{
    collections::BTreeSet,
    fmt,
    path::{Path, PathBuf},
};

/// Atajo por defecto en forma canónica lista para `rune::Shortcut::from_str`.
pub const DEFAULT_SHORTCUT: &str = "ctrl+shift+s";
/// Atajo por defecto tal y como se guarda en preferencias (etiquetas Windows).
pub const DEFAULT_STORED_SHORTCUT: &str = "Ctrl+Mayús+S";
/// Atajo por defecto para mostrar al usuario.
pub const DEFAULT_DISPLAY: &str = "Ctrl+Mayús+S";
/// `Ctrl+S` pertenece a la ventana (guardado local); nunca se registra global.
pub const LOCAL_SAVE_SHORTCUT: &str = "ctrl+s";
/// Campo de `preferences::Hotkeys` del que sale el atajo configurable.
pub const SAVE_HOTKEY_FIELD: &str = "save_batch";
/// Etiqueta de la acción para el panel de configuración.
pub const REGISTRATION_LABEL: &str = "Guardar capturas";
/// Aviso cuando se pulsa el atajo sin capturas en el lote.
pub const NO_CAPTURES_NOTICE: &str = "No hay capturas para guardar.";
/// Intentos de sufijo antes de rendirse con `nombre (n).png`.
pub const MAX_NAME_ATTEMPTS: u32 = 10_000;
/// Límite de Windows para un nombre de archivo, en unidades UTF-16.
const MAX_NAME_UNITS: usize = 255;

// ---------------------------------------------------------------------------
// Modificadores, atajo analizado y errores
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Traducción ES/EN y análisis
// ---------------------------------------------------------------------------

/// Traduce un token aislado al nombre canónico (el mismo criterio que
/// `ui::translate_hotkey_part`, ampliado con sinónimos ES/EN).
///
/// Los tokens desconocidos se devuelven en minúsculas y sin espacios
/// exteriores, sin inventar significado: [`parse`] los rechazará como
/// [`ShortcutSpecError::UnknownKey`] si no son teclas válidas. Una cadena vacía
/// devuelve vacío para que el llamante la trate como
/// [`ShortcutSpecError::EmptyPart`].
pub fn translate_part(part: &str) -> String {
    let normalized = part.trim().to_lowercase();
    match normalized.as_str() {
        "" => String::new(),
        "ctrl" | "control" | "ctl" => "ctrl".into(),
        "alt" | "alternativa" => "alt".into(),
        "shift" | "mayús" | "mayus" | "mays" => "shift".into(),
        "super" | "meta" | "win" | "windows" | "tecla windows" => "super".into(),
        "impr pant" | "imprimir pantalla" | "impr pantalla" | "print pant" | "printscreen"
        | "print" | "prt sc" | "prtsc" => "printscreen".into(),
        "escape" | "esc" => "escape".into(),
        "enter" | "return" | "intro" => "enter".into(),
        "space" | "espacio" | "espaciadora" => "space".into(),
        "backspace" | "retroceso" => "backspace".into(),
        "delete" | "del" | "supr" | "suprimir" => "delete".into(),
        "insert" | "ins" | "insertar" => "insert".into(),
        "home" | "inicio" => "home".into(),
        "end" | "fin" => "end".into(),
        "pageup" | "pgup" | "repág" | "repag" | "re pág" | "re pag" => "pageup".into(),
        "pagedown" | "pgdn" | "avpág" | "avpag" | "av pág" | "av pag" => "pagedown".into(),
        "up" | "arriba" | "flecha arriba" => "up".into(),
        "down" | "abajo" | "flecha abajo" => "down".into(),
        "left" | "izquierda" | "flecha izquierda" => "left".into(),
        "right" | "derecha" | "flecha derecha" => "right".into(),
        "capslock" | "bloq mayus" | "bloq mayús" => "capslock".into(),
        "numlock" | "bloq num" => "numlock".into(),
        "scrolllock" | "bloq despl" => "scrolllock".into(),
        "pause" | "pausa" => "pause".into(),
        "menu" | "menú" => "menu".into(),
        other => other.to_string(),
    }
}

/// Traduce una cadena completa conservando el separador `+`.
pub fn translate_chord(chord: &str) -> String {
    chord
        .split('+')
        .map(translate_part)
        .collect::<Vec<_>>()
        .join("+")
}

fn modifier_token(token: &str) -> Option<Modifier> {
    match token {
        "ctrl" => Some(Modifier::Control),
        "alt" => Some(Modifier::Alt),
        "shift" => Some(Modifier::Shift),
        "super" => Some(Modifier::Super),
        _ => None,
    }
}

const NAMED_KEYS: [&str; 21] = [
    "printscreen",
    "escape",
    "enter",
    "tab",
    "space",
    "backspace",
    "delete",
    "insert",
    "home",
    "end",
    "pageup",
    "pagedown",
    "up",
    "down",
    "left",
    "right",
    "capslock",
    "numlock",
    "scrolllock",
    "pause",
    "menu",
];

fn canonical_key(token: &str) -> Option<String> {
    let chars: Vec<char> = token.chars().collect();
    if chars.len() == 1 {
        let key = chars[0];
        let is_symbol = ",./;'[]\\-=".contains(key);
        return (key.is_ascii_alphanumeric() || is_symbol).then(|| key.to_lowercase().to_string());
    }
    if NAMED_KEYS.contains(&token) {
        return Some(token.to_string());
    }
    if let Some(rest) = token.strip_prefix('f') {
        if let Ok(number) = rest.parse::<u8>() {
            if (1..=24).contains(&number) {
                return Some(format!("f{number}"));
            }
        }
    }
    None
}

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

/// Analiza y valida un atajo configurable.
///
/// Reglas: exactamente una tecla final; al menos `Ctrl` o `Alt`; ningún
/// modificador repetido (contando sinónimos ES/EN); sin partes vacías.
pub fn parse(chord: &str) -> Result<ParsedShortcut, ShortcutSpecError> {
    let trimmed = chord.trim();
    if trimmed.is_empty() {
        return Err(ShortcutSpecError::Empty);
    }

    let mut control = false;
    let mut alt = false;
    let mut shift = false;
    let mut super_key = false;
    let mut key: Option<String> = None;

    for raw in trimmed.split('+') {
        let part = translate_part(raw);
        if part.is_empty() {
            return Err(ShortcutSpecError::EmptyPart);
        }
        if let Some(modifier) = modifier_token(&part) {
            let slot = match modifier {
                Modifier::Control => &mut control,
                Modifier::Alt => &mut alt,
                Modifier::Shift => &mut shift,
                Modifier::Super => &mut super_key,
            };
            if *slot {
                return Err(ShortcutSpecError::DuplicateModifier(modifier));
            }
            *slot = true;
            continue;
        }
        let Some(canonical) = canonical_key(&part) else {
            return Err(ShortcutSpecError::UnknownKey(part));
        };
        if let Some(first) = key.replace(canonical.clone()) {
            return Err(ShortcutSpecError::MultipleKeys {
                first,
                second: canonical,
            });
        }
    }

    let key = key.ok_or(ShortcutSpecError::MissingKey)?;
    let parsed = ParsedShortcut {
        control,
        alt,
        shift,
        super_key,
        key,
    };
    if !parsed.has_required_modifier() {
        return Err(ShortcutSpecError::MissingModifier);
    }
    Ok(parsed)
}

/// `true` si el atajo cumple las reglas de [`parse`].
pub fn is_valid(chord: &str) -> bool {
    parse(chord).is_ok()
}

/// Valida y devuelve la forma canónica que entiende `rune::Shortcut`.
pub fn canonical_chord(chord: &str) -> Result<String, ShortcutSpecError> {
    parse(chord).map(|parsed| parsed.canonical())
}

/// `true` si el atajo es exactamente `Ctrl+S` (local de `ui.rs`).
pub fn is_local_save(chord: &str) -> bool {
    canonical_chord(chord).is_ok_and(|canonical| canonical == LOCAL_SAVE_SHORTCUT)
}

/// Valida un atajo antes de registrarlo como atajo **global**, sea del campo
/// que sea.
///
/// Es [`parse`] más la reserva de [`LOCAL_SAVE_SHORTCUT`]: `Ctrl+S` pertenece a
/// la ventana (guardado local) y ningún campo puede registrarlo globalmente,
/// porque el registro global consume la tecla antes de que llegue al handler
/// local. `parse` sigue aceptándolo para poder mostrarlo y compararlo.
pub fn validate_global(chord: &str) -> Result<ParsedShortcut, ShortcutSpecError> {
    let parsed = parse(chord)?;
    if parsed.canonical() == LOCAL_SAVE_SHORTCUT {
        return Err(ShortcutSpecError::ReservedForLocalEditing);
    }
    Ok(parsed)
}

// ---------------------------------------------------------------------------
// Registro (especificación; el registro real es de ui.rs)
// ---------------------------------------------------------------------------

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
                "{} ({}): {}; Windows no lo aceptó.",
                self.label,
                self.chord,
                self.state.label()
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

    let mut text = if refused == 0 {
        format!("Windows aceptó {accepted} de {total} registros.")
    } else {
        format!("Windows rechazó {refused} de {total} registros.")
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

// ---------------------------------------------------------------------------
// Plan atómico de re-registro
// ---------------------------------------------------------------------------

/// Paso del plan de re-registro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReregistrationStep {
    /// Suelta lo que la ranura tenga vivo (idempotente).
    Release { index: usize },
    /// Registra `chord` en `index`, que debe estar libre.
    Register { index: usize, chord: String },
}

impl ReregistrationStep {
    /// Ranura a la que afecta.
    pub fn index(&self) -> usize {
        match self {
            Self::Release { index } | Self::Register { index, .. } => *index,
        }
    }
}

/// Error al planificar. Todos son deterministas y no tocan el sistema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanError {
    /// Índice fuera de la tabla de ranuras.
    SlotOutOfRange { index: usize, slots: usize },
    /// El mismo índice aparece dos veces en el destino.
    DuplicateIndex { index: usize },
    /// Dos ranuras acabarían con el mismo atajo (comparado ya normalizado).
    DuplicateTarget {
        chord: String,
        first: usize,
        second: usize,
    },
    /// El atajo destino es `Ctrl+S`, reservado para la ventana.
    ReservedChord { index: usize },
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SlotOutOfRange { index, slots } => {
                write!(f, "La ranura {index} no existe (hay {slots}).")
            }
            Self::DuplicateIndex { index } => {
                write!(f, "La ranura {index} aparece dos veces en el destino.")
            }
            Self::DuplicateTarget {
                chord,
                first,
                second,
            } => write!(
                f,
                "Las ranuras {first} y {second} acabarían con el mismo atajo «{chord}»."
            ),
            Self::ReservedChord { index } => write!(
                f,
                "La ranura {index} no puede usar «{LOCAL_SAVE_SHORTCUT}»: es el atajo local de la ventana."
            ),
        }
    }
}

impl std::error::Error for PlanError {}

/// Clave de comparación: la misma traducción ES/EN del registro, en
/// minúsculas. Iguala «Impr Pant» con «printscreen» sin validar.
fn chord_key(chord: &str) -> String {
    translate_chord(chord)
}

/// Plan de re-registro atómico: primero suelta todo lo que estorba y solo
/// después registra, de modo que una permutación (A↔B) no falle por el doble
/// registro temporal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReregistrationPlan {
    steps: Vec<ReregistrationStep>,
    rollback: Vec<ReregistrationStep>,
}

impl ReregistrationPlan {
    /// Pasos en orden de ejecución.
    pub fn steps(&self) -> &[ReregistrationStep] {
        &self.steps
    }

    /// Pasos para restaurar el estado anterior si algo falla.
    pub fn rollback_steps(&self) -> &[ReregistrationStep] {
        &self.rollback
    }

    /// `true` si no hay nada que hacer.
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Índices que el plan suelta antes de registrar nada.
    pub fn released(&self) -> Vec<usize> {
        self.steps
            .iter()
            .filter_map(|step| match step {
                ReregistrationStep::Release { index } => Some(*index),
                ReregistrationStep::Register { .. } => None,
            })
            .collect()
    }

    /// Posición del primer `Register`; todo lo anterior son liberaciones.
    pub fn first_register(&self) -> Option<usize> {
        self.steps
            .iter()
            .position(|step| matches!(step, ReregistrationStep::Register { .. }))
    }
}

/// Planifica el re-registro de `desired` (ranura, atajo final) sobre `current`
/// (atajo vivo por ranura, `None` si está libre).
///
/// - Rechaza `Ctrl+S` en cualquier ranura (reserva de la ventana), aunque el
///   llamante no lo haya validado antes.
/// - No revalida la sintaxis de cada atajo: `hotkey_route` ya lo hace antes de
///   planificar. Rechaza índices repetidos o fuera de rango y destinos
///   duplicados.
/// - Suelta toda ranura cuyo atajo cambia antes de registrar la primera, así
///   una permutación no choca consigo misma.
/// - Si un registro falla al aplicar, [`apply_reregistration`] suelta lo nuevo
///   y restaura lo anterior.
pub fn plan_reregistration(
    current: &[Option<String>],
    desired: &[(usize, String)],
) -> Result<ReregistrationPlan, PlanError> {
    let slots = current.len();
    let mut final_state = current.to_vec();
    let mut seen = BTreeSet::new();
    for (index, chord) in desired {
        if *index >= slots {
            return Err(PlanError::SlotOutOfRange {
                index: *index,
                slots,
            });
        }
        if !seen.insert(*index) {
            return Err(PlanError::DuplicateIndex { index: *index });
        }
        if is_local_save(chord) {
            return Err(PlanError::ReservedChord { index: *index });
        }
        final_state[*index] = Some(chord.clone());
    }
    for first in 0..slots {
        for second in (first + 1)..slots {
            if let (Some(a), Some(b)) = (&final_state[first], &final_state[second])
                && chord_key(a) == chord_key(b)
            {
                return Err(PlanError::DuplicateTarget {
                    chord: a.clone(),
                    first,
                    second,
                });
            }
        }
    }

    let mut steps = Vec::new();
    let mut rollback = Vec::new();
    for (index, current_chord) in current.iter().enumerate() {
        let Some(current_chord) = current_chord else {
            continue;
        };
        let final_chord = final_state[index].as_deref().unwrap_or_default();
        if chord_key(current_chord) != chord_key(final_chord) {
            steps.push(ReregistrationStep::Release { index });
            rollback.push(ReregistrationStep::Register {
                index,
                chord: current_chord.clone(),
            });
        }
    }
    for (index, chord) in desired {
        let already = current[*index]
            .as_deref()
            .is_some_and(|held| chord_key(held) == chord_key(chord));
        if !already {
            steps.push(ReregistrationStep::Register {
                index: *index,
                chord: chord.clone(),
            });
        }
    }
    Ok(ReregistrationPlan { steps, rollback })
}

/// Fallo al aplicar un plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReregistrationFailure {
    /// Error del registro que falló.
    pub message: String,
    /// `true` si se pudo volver a registrar todo lo anterior.
    pub restored: bool,
}

impl fmt::Display for ReregistrationFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.restored {
            write!(f, "{} Se restauraron los atajos anteriores.", self.message)
        } else {
            write!(
                f,
                "{} Además no se pudieron restaurar todos los atajos anteriores.",
                self.message
            )
        }
    }
}

/// Aplica un [`ReregistrationPlan`] con las operaciones reales inyectadas.
///
/// `release` debe ser idempotente (soltar una ranura libre no hace nada) y
/// `register` debe dejar la ranura vacía si falla, como `install_hotkey`. Ante
/// un fallo: suelta todo lo nuevo, intenta restaurar lo anterior y devuelve el
/// motivo junto con si la restauración fue completa.
pub fn apply_reregistration<R, G>(
    plan: &ReregistrationPlan,
    mut release: R,
    mut register: G,
) -> Result<(), ReregistrationFailure>
where
    R: FnMut(usize),
    G: FnMut(usize, &str) -> Result<(), String>,
{
    let mut installed = Vec::new();
    for step in plan.steps() {
        match step {
            ReregistrationStep::Release { index } => release(*index),
            ReregistrationStep::Register { index, chord } => {
                if let Err(message) = register(*index, chord) {
                    release(*index);
                    for done in installed.iter().rev() {
                        release(*done);
                    }
                    let mut restored = true;
                    for step in plan.rollback_steps() {
                        if let ReregistrationStep::Register { index, chord } = step
                            && register(*index, chord).is_err()
                        {
                            restored = false;
                        }
                    }
                    return Err(ReregistrationFailure { message, restored });
                }
                installed.push(*index);
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Acción según el número de capturas
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Guardado: nombres sin sobrescribir y resultado
// ---------------------------------------------------------------------------

/// Error de nombre o de planificación. No implica IO: la existencia se inyecta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    /// El nombre no es un nombre de archivo válido en Windows.
    InvalidName { name: String, reason: &'static str },
    /// Se agotaron los sufijos `(n)` sin encontrar un nombre libre.
    NoFreeName { path: PathBuf, attempts: u32 },
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName { name, reason } => {
                write!(f, "«{name}» no es un nombre de archivo válido: {reason}.")
            }
            Self::NoFreeName { path, attempts } => write!(
                f,
                "No hay nombre libre para {} tras {attempts} intentos.",
                path.display()
            ),
        }
    }
}

impl std::error::Error for SaveError {}

fn invalid_name(name: &str, reason: &'static str) -> SaveError {
    SaveError::InvalidName {
        name: name.to_string(),
        reason,
    }
}

fn is_reserved_stem(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    let is_com =
        upper.len() == 4 && upper.starts_with("COM") && upper.as_bytes()[3].is_ascii_digit();
    let is_lpt =
        upper.len() == 4 && upper.starts_with("LPT") && upper.as_bytes()[3].is_ascii_digit();
    is_com
        || is_lpt
        || matches!(
            upper.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
        )
}

/// Valida un nombre de archivo simple (sin ruta) con las reglas de Windows.
pub fn validate_file_name(name: &str) -> Result<(), SaveError> {
    if name.is_empty() {
        return Err(invalid_name(name, "está vacío"));
    }
    if name == "." || name == ".." {
        return Err(invalid_name(name, "es una referencia de directorio"));
    }
    if name.contains(['/', '\\']) {
        return Err(invalid_name(name, "contiene una ruta, no un nombre"));
    }
    if name.chars().any(char::is_control) {
        return Err(invalid_name(name, "contiene caracteres de control"));
    }
    if name
        .chars()
        .any(|c| matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return Err(invalid_name(
            name,
            "contiene caracteres prohibidos por Windows",
        ));
    }
    if name.ends_with(' ') || name.ends_with('.') {
        return Err(invalid_name(
            name,
            "no puede terminar en espacio ni en punto",
        ));
    }
    if name.encode_utf16().count() > MAX_NAME_UNITS {
        return Err(invalid_name(name, "supera los 255 caracteres UTF-16"));
    }
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    if is_reserved_stem(stem) {
        return Err(invalid_name(name, "es un nombre reservado de Windows"));
    }
    Ok(())
}

/// Devuelve `name` con extensión `.png` solo si no la tiene ya
/// (comparación sin distinguir mayúsculas). No reemplaza una extensión ajena:
/// `foto.jpg` se convierte en `foto.jpg.png`, igual que `save_flow::ensure_png`.
pub fn expected_png_name(name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    Some(match png_stem(name) {
        Some(_) => name.to_string(),
        None => format!("{name}.png"),
    })
}

fn png_stem(name: &str) -> Option<&str> {
    let bytes = name.as_bytes();
    if bytes.len() >= 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".png") {
        Some(&name[..name.len() - 4])
    } else {
        None
    }
}

fn path_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// Calcula un destino libre dentro de `directory` sin tocar el disco.
///
/// - Añade `.png` si el nombre no lo lleva.
/// - Si ya existe (según `exists`), prueba `nombre (2).png`, `nombre (3).png`…
///   hasta [`MAX_NAME_ATTEMPTS`]. El primer sufijo es `(2)`, como en
///   `save_flow::with_suffix`: `nombre.png` ya es el primer intento. El sufijo
///   se inserta antes de la extensión final, conservando puntos intermedios:
///   `foto.jpg (2).png`.
/// - Rechaza nombres inválidos de Windows antes de probar.
pub fn unique_png_path<F>(
    directory: &Path,
    file_name: &str,
    exists: F,
) -> Result<PathBuf, SaveError>
where
    F: Fn(&Path) -> bool,
{
    validate_file_name(file_name)?;
    let full = expected_png_name(file_name).ok_or_else(|| invalid_name(file_name, "está vacío"))?;
    validate_file_name(&full)?;
    let stem = png_stem(&full).unwrap_or(full.as_str());
    if stem.is_empty() {
        return Err(invalid_name(file_name, "falta el nombre antes de «.png»"));
    }

    let first = directory.join(&full);
    if !exists(&first) {
        return Ok(first);
    }

    for attempt in 2..=MAX_NAME_ATTEMPTS {
        let candidate_name = format!("{stem} ({attempt}).png");
        if candidate_name.encode_utf16().count() > MAX_NAME_UNITS {
            continue;
        }
        let candidate = directory.join(candidate_name);
        if !exists(&candidate) {
            return Ok(candidate);
        }
    }
    Err(SaveError::NoFreeName {
        path: first,
        attempts: MAX_NAME_ATTEMPTS,
    })
}

/// `true` si el destino no conserva el nombre esperado de la fuente (colisión
/// resuelta con sufijo o nombre distinto).
pub fn is_renamed(source: &Path, destination: &Path) -> bool {
    let expected = source
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(expected_png_name);
    let actual = destination.file_name().and_then(|name| name.to_str());
    match (expected, actual) {
        (Some(expected), Some(actual)) => !actual.eq_ignore_ascii_case(&expected),
        _ => true,
    }
}

/// Una captura que no se pudo planificar o guardar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileFailure {
    pub source: PathBuf,
    pub message: String,
}

/// Destino calculado para una captura.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedSave {
    pub source: PathBuf,
    pub destination: PathBuf,
    /// El destino no es el nombre original (colisión resuelta).
    pub renamed: bool,
}

/// Resultado de planificar un lote: destinos únicos y fallos por archivo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavePlan {
    pub items: Vec<PlannedSave>,
    pub failures: Vec<FileFailure>,
}

impl SavePlan {
    /// Archivos considerados, planificados o fallidos.
    pub fn attempted(&self) -> usize {
        self.items.len() + self.failures.len()
    }
}

/// Planifica `sources` en `directory` sin IO: reserva cada destino calculado
/// para que dos capturas con el mismo nombre no colisionen entre sí, además de
/// respetar lo que diga `exists`.
pub fn plan_batch<F>(directory: &Path, sources: &[PathBuf], exists: F) -> SavePlan
where
    F: Fn(&Path) -> bool,
{
    fn resolve<F>(
        directory: &Path,
        name: &str,
        reserved: &BTreeSet<String>,
        exists: &F,
    ) -> Result<PathBuf, SaveError>
    where
        F: Fn(&Path) -> bool,
    {
        unique_png_path(directory, name, |candidate: &Path| {
            reserved.contains(&path_key(candidate)) || exists(candidate)
        })
    }

    let mut reserved = BTreeSet::new();
    let mut plan = SavePlan::default();
    for source in sources {
        let Some(name) = source.file_name().and_then(|name| name.to_str()) else {
            plan.failures.push(FileFailure {
                source: source.clone(),
                message: "la captura no tiene un nombre de archivo utilizable".into(),
            });
            continue;
        };
        match resolve(directory, name, &reserved, &exists) {
            Ok(destination) => {
                reserved.insert(path_key(&destination));
                plan.items.push(PlannedSave {
                    source: source.clone(),
                    renamed: is_renamed(source, &destination),
                    destination,
                });
            }
            Err(error) => plan.failures.push(FileFailure {
                source: source.clone(),
                message: error.to_string(),
            }),
        }
    }
    plan
}

/// Archivo guardado con éxito.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedFile {
    pub source: PathBuf,
    pub destination: PathBuf,
    /// Se resolvió una colisión: el destino no es el nombre original.
    pub renamed: bool,
}

/// Resultado de un guardado real, ensamblado por `ui.rs` tras copiar. Este
/// módulo no escribe: solo ofrece el registro y el resumen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveOutcome {
    pub saved: Vec<SavedFile>,
    pub failures: Vec<FileFailure>,
    /// El usuario cerró el diálogo: no se escribió nada.
    pub cancelled: bool,
}

impl SaveOutcome {
    pub fn new() -> Self {
        Self::default()
    }

    /// Resultado de un diálogo cancelado.
    pub fn cancelled() -> Self {
        Self {
            cancelled: true,
            ..Self::default()
        }
    }

    /// Registra una copia escrita y detecta si el nombre cambió.
    pub fn record_saved(&mut self, source: impl Into<PathBuf>, destination: impl Into<PathBuf>) {
        let source = source.into();
        let destination = destination.into();
        self.saved.push(SavedFile {
            renamed: is_renamed(&source, &destination),
            source,
            destination,
        });
    }

    /// Registra un fallo por archivo; el lote continúa.
    pub fn record_failure(&mut self, source: impl Into<PathBuf>, message: impl Into<String>) {
        self.failures.push(FileFailure {
            source: source.into(),
            message: message.into(),
        });
    }

    /// Archivos considerados, guardados o fallidos.
    pub fn attempted(&self) -> usize {
        self.saved.len() + self.failures.len()
    }

    /// `true` solo si no se canceló y no falló ningún archivo.
    pub fn is_complete(&self) -> bool {
        !self.cancelled && self.failures.is_empty()
    }

    /// Número de archivos que se guardaron con otro nombre.
    pub fn renamed(&self) -> usize {
        self.saved.iter().filter(|file| file.renamed).count()
    }

    /// Resumen breve para la interfaz.
    pub fn summary(&self) -> String {
        if self.cancelled {
            return "Guardado cancelado; no se escribió nada.".into();
        }
        if self.attempted() == 0 {
            return "No se guardó ninguna captura.".into();
        }
        if self.is_complete() {
            let renamed = self.renamed();
            return if renamed == 0 {
                format!("Guardadas {} capturas.", self.saved.len())
            } else {
                format!(
                    "Guardadas {} capturas ({} con nombre nuevo).",
                    self.saved.len(),
                    renamed
                )
            };
        }
        let first_error = self
            .failures
            .first()
            .map(|failure| format!(" {}", failure.message))
            .unwrap_or_default();
        format!(
            "Guardado parcial: {}/{} capturas; {} con error.{}",
            self.saved.len(),
            self.attempted(),
            self.failures.len(),
            first_error
        )
    }
}

// ---------------------------------------------------------------------------
// Pruebas
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashSet;

    fn occupied(names: &[&str]) -> HashSet<String> {
        names
            .iter()
            .map(|name| name.to_lowercase())
            .collect::<HashSet<_>>()
    }

    fn exists_in(set: &HashSet<String>) -> impl Fn(&Path) -> bool + '_ {
        move |path: &Path| {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::to_lowercase)
                .unwrap_or_default();
            set.contains(&name)
        }
    }

    fn dir() -> PathBuf {
        PathBuf::from("C:\\capturas")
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

    // 2
    #[test]
    fn spanish_and_english_tokens_translate() {
        assert_eq!(translate_part("Impr Pant"), "printscreen");
        assert_eq!(translate_part("Mayús"), "shift");
        assert_eq!(translate_part("Win"), "super");
        assert_eq!(translate_part("Control"), "ctrl");
        assert_eq!(translate_part("SUPR"), "delete");
        assert_eq!(translate_part("espacio"), "space");
        assert_eq!(
            translate_chord("Ctrl+Mayús+Impr Pant"),
            "ctrl+shift+printscreen"
        );
    }

    // 3
    #[test]
    fn modifier_order_and_case_are_normalized() {
        assert_eq!(canonical_chord("Shift+Ctrl+S").unwrap(), "ctrl+shift+s");
        assert_eq!(canonical_chord("ALT+CTRL+F11").unwrap(), "ctrl+alt+f11");
        assert_eq!(
            canonical_chord("mayus+control+alt+tecla windows+s").unwrap(),
            "ctrl+alt+shift+super+s"
        );
    }

    // 4
    #[test]
    fn key_only_is_rejected() {
        assert_eq!(parse("s"), Err(ShortcutSpecError::MissingModifier));
        assert_eq!(parse("f11"), Err(ShortcutSpecError::MissingModifier));
        assert_eq!(
            parse("printscreen"),
            Err(ShortcutSpecError::MissingModifier)
        );
    }

    // 5
    #[test]
    fn shift_or_super_alone_is_not_enough() {
        assert_eq!(parse("shift+s"), Err(ShortcutSpecError::MissingModifier));
        assert_eq!(parse("super+s"), Err(ShortcutSpecError::MissingModifier));
    }

    // 6
    #[test]
    fn duplicate_modifiers_are_rejected() {
        assert_eq!(
            parse("ctrl+ctrl+s"),
            Err(ShortcutSpecError::DuplicateModifier(Modifier::Control))
        );
        assert_eq!(
            parse("control+ctrl+s"),
            Err(ShortcutSpecError::DuplicateModifier(Modifier::Control))
        );
        assert_eq!(
            parse("shift+mayús+s"),
            Err(ShortcutSpecError::DuplicateModifier(Modifier::Shift))
        );
    }

    // 7
    #[test]
    fn modifiers_without_key_are_rejected() {
        assert_eq!(parse("ctrl+shift"), Err(ShortcutSpecError::MissingKey));
        assert_eq!(parse("ctrl"), Err(ShortcutSpecError::MissingKey));
        assert_eq!(parse("alt+mayus"), Err(ShortcutSpecError::MissingKey));
    }

    // 8
    #[test]
    fn empty_and_dangling_parts_are_rejected() {
        assert_eq!(parse(""), Err(ShortcutSpecError::Empty));
        assert_eq!(parse("   "), Err(ShortcutSpecError::Empty));
        assert_eq!(parse("ctrl++s"), Err(ShortcutSpecError::EmptyPart));
        assert_eq!(parse("ctrl+"), Err(ShortcutSpecError::EmptyPart));
        assert_eq!(parse("+s"), Err(ShortcutSpecError::EmptyPart));
    }

    // 9
    #[test]
    fn unknown_keys_are_rejected() {
        assert_eq!(
            parse("ctrl+banana"),
            Err(ShortcutSpecError::UnknownKey("banana".into()))
        );
        assert_eq!(
            parse("ctrl+f25"),
            Err(ShortcutSpecError::UnknownKey("f25".into()))
        );
        assert_eq!(
            parse("ctrl+alt+tecla"),
            Err(ShortcutSpecError::UnknownKey("tecla".into()))
        );
    }

    // 10
    #[test]
    fn multiple_keys_are_rejected() {
        assert_eq!(
            parse("ctrl+s+a"),
            Err(ShortcutSpecError::MultipleKeys {
                first: "s".into(),
                second: "a".into()
            })
        );
    }

    // 11
    #[test]
    fn ctrl_or_alt_combinations_are_accepted() {
        assert!(is_valid("alt+s"));
        assert!(is_valid("ctrl+alt+shift+f12"));
        assert!(is_valid("super+ctrl+s"));
        assert!(is_valid("ctrl+printscreen"));
        assert!(is_valid("Ctrl+Mayús+S"));
    }

    // 12
    #[test]
    fn local_ctrl_s_is_reserved_for_the_window() {
        assert!(is_local_save("Ctrl+S"));
        assert!(is_local_save("ctrl + s"));
        assert!(!is_local_save("ctrl+shift+s"));
        assert_eq!(
            registration_spec_for("Ctrl+S"),
            Err(ShortcutSpecError::ReservedForLocalEditing)
        );
        assert!(registration_spec_for("Ctrl+Mayús+S").is_ok());
    }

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

    // 14
    #[test]
    fn unique_path_keeps_name_when_free() {
        let set = occupied(&[]);
        let path = unique_png_path(&dir(), "captura.png", exists_in(&set)).unwrap();
        assert_eq!(path, dir().join("captura.png"));
        let path = unique_png_path(&dir(), "foto", exists_in(&set)).unwrap();
        assert_eq!(path, dir().join("foto.png"));
    }

    // 15
    #[test]
    fn unique_path_suffixes_until_free() {
        let set = occupied(&["captura.png", "captura (2).png"]);
        let path = unique_png_path(&dir(), "captura.png", exists_in(&set)).unwrap();
        assert_eq!(path, dir().join("captura (3).png"));

        let set = occupied(&[
            "captura.png",
            "captura (2).png",
            "captura (3).png",
            "captura (4).png",
        ]);
        let path = unique_png_path(&dir(), "captura.png", exists_in(&set)).unwrap();
        assert_eq!(path, dir().join("captura (5).png"));
    }

    // 16
    #[test]
    fn unique_path_keeps_intermediate_dots_and_adds_png() {
        let set = occupied(&["foto.jpg.png"]);
        let path = unique_png_path(&dir(), "foto.jpg", exists_in(&set)).unwrap();
        assert_eq!(path, dir().join("foto.jpg (2).png"));

        let set = occupied(&["Captura.PNG"]);
        let path = unique_png_path(&dir(), "Captura.PNG", exists_in(&set)).unwrap();
        assert_eq!(path, dir().join("Captura (2).png"));
    }

    // 17
    #[test]
    fn invalid_file_names_are_rejected() {
        let set = occupied(&[]);
        for name in [
            "", ".", "..", "a/b.png", "a\\b.png", "con.png", "COM1.png", "nombre.", "nombre ",
            "a:b.png", ".png",
        ] {
            assert!(
                unique_png_path(&dir(), name, exists_in(&set)).is_err(),
                "«{name}» debería rechazarse"
            );
        }
        let too_long = "a".repeat(MAX_NAME_UNITS + 1);
        assert!(matches!(
            unique_png_path(&dir(), &too_long, exists_in(&set)),
            Err(SaveError::InvalidName { .. })
        ));
        assert!(validate_file_name("Captura 2026-12-08.png").is_ok());
        assert!(validate_file_name("ñandú.png").is_ok());
        assert!(validate_file_name(".oculta.png").is_ok());
    }

    // 18
    #[test]
    fn occupied_everywhere_reports_attempt_limit() {
        let result = unique_png_path(&dir(), "captura.png", |_| true);
        match result {
            Err(SaveError::NoFreeName { attempts, .. }) => {
                assert_eq!(attempts, MAX_NAME_ATTEMPTS)
            }
            other => panic!("se esperaba NoFreeName, llegó {other:?}"),
        }
    }

    // 19
    #[test]
    fn plan_batch_reserves_names_without_disk() {
        let set = occupied(&["y.png"]);
        let sources = vec![
            PathBuf::from("in\\x.png"),
            PathBuf::from("in\\x.png"),
            PathBuf::from("in\\y.png"),
        ];
        let plan = plan_batch(&dir(), &sources, exists_in(&set));
        assert!(plan.failures.is_empty());
        let destinations = plan
            .items
            .iter()
            .map(|item| item.destination.clone())
            .collect::<Vec<_>>();
        assert_eq!(
            destinations,
            vec![
                dir().join("x.png"),
                dir().join("x (2).png"),
                dir().join("y (2).png"),
            ]
        );
        assert!(!plan.items[0].renamed);
        assert!(plan.items[1].renamed);
        assert!(plan.items[2].renamed);
        assert_eq!(plan.attempted(), 3);
    }

    // 20
    #[test]
    fn plan_batch_reports_bad_sources_without_aborting() {
        let sources = vec![PathBuf::from("in\\ok.png"), PathBuf::from("")];
        let set = occupied(&[]);
        let plan = plan_batch(&dir(), &sources, exists_in(&set));
        assert_eq!(plan.items.len(), 1);
        assert_eq!(plan.failures.len(), 1);
        assert_eq!(plan.failures[0].source, PathBuf::from(""));
        assert!(plan.failures[0].message.contains("nombre"));
        assert_eq!(plan.attempted(), 2);
    }

    // 21
    #[test]
    fn large_batch_produces_unique_names() {
        let sources = vec![PathBuf::from("in\\captura.png"); 1_000];
        let set = occupied(&[]);
        let plan = plan_batch(&dir(), &sources, exists_in(&set));
        assert!(plan.failures.is_empty());
        assert_eq!(plan.items.len(), 1_000);
        let unique = plan
            .items
            .iter()
            .map(|item| item.destination.to_string_lossy().to_lowercase())
            .collect::<HashSet<_>>();
        assert_eq!(unique.len(), 1_000);
        assert_eq!(
            plan.items.last().unwrap().destination,
            dir().join("captura (1000).png")
        );
    }

    // 22
    #[test]
    fn save_outcome_tracks_failures_renames_and_cancellation() {
        let mut outcome = SaveOutcome::new();
        outcome.record_saved("in\\a.png", "out\\a.png");
        outcome.record_saved("in\\b.png", "out\\b (1).png");
        outcome.record_failure("in\\c.png", "bloqueado");
        assert_eq!(outcome.attempted(), 3);
        assert_eq!(outcome.saved.len(), 2);
        assert_eq!(outcome.failures.len(), 1);
        assert_eq!(outcome.renamed(), 1);
        assert!(!outcome.is_complete());
        assert!(outcome.summary().contains("Guardado parcial"));
        assert!(outcome.summary().contains("2/3"));

        let cancelled = SaveOutcome::cancelled();
        assert!(cancelled.cancelled);
        assert!(!cancelled.is_complete());
        assert!(cancelled.summary().contains("cancelado"));

        let mut complete = SaveOutcome::new();
        complete.record_saved("in\\d.png", "out\\d.png");
        assert!(complete.is_complete());
        assert!(complete.summary().contains("Guardadas 1 capturas"));
    }

    // 23
    #[test]
    fn global_validation_reserves_ctrl_s_for_every_field() {
        // La reserva no depende del campo: el mismo atajo se rechaza para
        // captura, sesión y guardado.
        for field in ["capture", "session_toggle", "session_finish", "save_batch"] {
            for local in ["Ctrl+S", "ctrl + s", "S+Ctrl"] {
                assert_eq!(
                    validate_global(local),
                    Err(ShortcutSpecError::ReservedForLocalEditing),
                    "{field}: «{local}»"
                );
            }
            assert!(validate_global("Ctrl+Mayús+S").is_ok(), "{field}");
        }
        // `parse` lo sigue aceptando: hace falta para mostrarlo y compararlo.
        assert!(parse("Ctrl+S").is_ok());
        assert!(is_local_save("Ctrl+S"));
    }

    // 24
    #[test]
    fn print_and_prtsc_aliases_mean_printscreen() {
        assert_eq!(translate_part("print"), "printscreen");
        assert_eq!(translate_part("PRTSC"), "printscreen");
        assert_eq!(translate_chord("Ctrl+print"), "ctrl+printscreen");
        assert_eq!(
            canonical_chord("Ctrl+print"),
            canonical_chord("Ctrl+Impr Pant")
        );
        assert_eq!(
            canonical_chord("prtsc"),
            Err(ShortcutSpecError::MissingModifier)
        );
    }

    #[derive(Default)]
    struct FakeRegistry {
        slots: Vec<Option<String>>,
        fail_on: Vec<(usize, String)>,
    }

    impl FakeRegistry {
        fn new(chords: &[Option<&str>]) -> Self {
            Self {
                slots: chords
                    .iter()
                    .map(|chord| chord.map(str::to_string))
                    .collect(),
                ..Self::default()
            }
        }

        fn release(&mut self, index: usize) {
            if let Some(slot) = self.slots.get_mut(index) {
                *slot = None;
            }
        }

        fn register(&mut self, index: usize, chord: &str) -> Result<(), String> {
            if self.fail_on.iter().any(|(fail_index, fail_chord)| {
                *fail_index == index && fail_chord.eq_ignore_ascii_case(chord)
            }) {
                return Err(format!("«{chord}» rechazado para la ranura {index}"));
            }
            for (other, slot) in self.slots.iter().enumerate() {
                if other != index && slot.as_deref() == Some(chord) {
                    return Err(format!("«{chord}» ya está registrado en la ranura {other}"));
                }
            }
            self.slots[index] = Some(chord.to_string());
            Ok(())
        }
    }

    // 25
    #[test]
    fn plan_releases_holders_before_registering() {
        let current = [
            Some("Impr Pant".to_string()),
            Some("Ctrl+Mayús+S".to_string()),
        ];
        let desired = vec![
            (0, "Ctrl+Mayús+S".to_string()),
            (1, "Impr Pant".to_string()),
        ];
        let plan = plan_reregistration(&current, &desired).unwrap();
        assert_eq!(
            plan.steps(),
            [
                ReregistrationStep::Release { index: 0 },
                ReregistrationStep::Release { index: 1 },
                ReregistrationStep::Register {
                    index: 0,
                    chord: "Ctrl+Mayús+S".into()
                },
                ReregistrationStep::Register {
                    index: 1,
                    chord: "Impr Pant".into()
                },
            ]
            .as_slice()
        );
        assert_eq!(plan.released(), vec![0, 1]);
        assert_eq!(
            plan.rollback_steps(),
            [
                ReregistrationStep::Register {
                    index: 0,
                    chord: "Impr Pant".into()
                },
                ReregistrationStep::Register {
                    index: 1,
                    chord: "Ctrl+Mayús+S".into()
                },
            ]
            .as_slice()
        );
    }

    // 26
    #[test]
    fn atomic_plan_permutes_shortcuts_that_slot_by_slot_cannot() {
        let old = ["Impr Pant", "Ctrl+Mayús+S", "Alt+F10", "Ctrl+Alt+X"];
        let current = old.map(|chord| Some(chord.to_string()));
        let desired = vec![(0, old[1].to_string()), (1, old[0].to_string())];
        // La secuencia ingenua (registrar la ranura 0 sin soltar la 1) falla:
        // Windows no admite el doble registro de la misma combinación.
        let mut naive = FakeRegistry::new(&old.map(Some));
        assert!(naive.register(0, old[1]).is_err());

        let plan = plan_reregistration(&current, &desired).unwrap();
        let registry = RefCell::new(FakeRegistry::new(&old.map(Some)));
        let result = apply_reregistration(
            &plan,
            |index| registry.borrow_mut().release(index),
            |index, chord| registry.borrow_mut().register(index, chord),
        );
        assert_eq!(result, Ok(()));
        assert_eq!(
            registry.into_inner().slots,
            [
                Some(old[1].to_string()),
                Some(old[0].to_string()),
                Some(old[2].to_string()),
                Some(old[3].to_string()),
            ]
            .to_vec()
        );
    }

    // 27
    #[test]
    fn plan_rejects_ctrl_s_duplicates_and_bad_slots() {
        let current = [None, None];
        assert_eq!(
            plan_reregistration(&current, &[(0, "Ctrl+S".into())]),
            Err(PlanError::ReservedChord { index: 0 })
        );
        assert_eq!(
            plan_reregistration(
                &current,
                &[(0, "Ctrl+Alt+X".into()), (1, "ctrl+alt+x".into())]
            ),
            Err(PlanError::DuplicateTarget {
                chord: "Ctrl+Alt+X".into(),
                first: 0,
                second: 1
            })
        );
        assert_eq!(
            plan_reregistration(&current, &[(2, "Ctrl+Alt+X".into())]),
            Err(PlanError::SlotOutOfRange { index: 2, slots: 2 })
        );
        assert_eq!(
            plan_reregistration(&current, &[(0, "Ctrl+Alt+X".into()), (0, "Alt+F10".into())]),
            Err(PlanError::DuplicateIndex { index: 0 })
        );
    }

    // 28
    #[test]
    fn plan_skips_slots_that_already_hold_the_same_chord() {
        let current = [Some("Impr Pant".to_string())];
        let plan = plan_reregistration(&current, &[(0, "printscreen".into())]).unwrap();
        assert!(plan.is_empty());
        assert!(plan.released().is_empty());
        assert_eq!(plan.first_register(), None);
    }

    // 29
    #[test]
    fn failed_registration_restores_every_previous_shortcut() {
        let old = ["Impr Pant", "Ctrl+Mayús+S", "Alt+F10"];
        let current = old.map(|chord| Some(chord.to_string()));
        let desired = vec![(0, "Ctrl+Alt+X".to_string()), (1, "Alt+F9".to_string())];
        let plan = plan_reregistration(&current, &desired).unwrap();
        let registry = RefCell::new(FakeRegistry::new(&old.map(Some)));
        registry
            .borrow_mut()
            .fail_on
            .push((0, "Ctrl+Alt+X".to_string()));
        let failure = apply_reregistration(
            &plan,
            |index| registry.borrow_mut().release(index),
            |index, chord| registry.borrow_mut().register(index, chord),
        )
        .unwrap_err();
        assert!(failure.restored, "{failure}");
        assert!(failure.message.contains("Ctrl+Alt+X"));
        assert_eq!(
            registry.into_inner().slots,
            old.map(|chord| Some(chord.to_string())).to_vec()
        );
    }

    // 30
    #[test]
    fn failed_restore_is_reported_not_hidden() {
        let old = ["Impr Pant", "Ctrl+Mayús+S"];
        let current = old.map(|chord| Some(chord.to_string()));
        let plan = plan_reregistration(&current, &[(0, "Ctrl+Alt+X".into()), (1, "Alt+F9".into())])
            .unwrap();
        let registry = RefCell::new(FakeRegistry::new(&old.map(Some)));
        {
            let mut fake = registry.borrow_mut();
            fake.fail_on.push((0, "Ctrl+Alt+X".to_string()));
            fake.fail_on.push((1, "Ctrl+Mayús+S".to_string()));
        }
        let failure = apply_reregistration(
            &plan,
            |index| registry.borrow_mut().release(index),
            |index, chord| registry.borrow_mut().register(index, chord),
        )
        .unwrap_err();
        assert!(!failure.restored);
        assert!(failure.to_string().contains("no se pudieron restaurar"));
    }

    fn health(label: &'static str, chord: &str, state: ShortcutState) -> ShortcutHealth {
        ShortcutHealth {
            label,
            chord: chord.to_string(),
            state,
            reason: None,
        }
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
