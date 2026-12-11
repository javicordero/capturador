//! Guardado: nombres válidos de Windows, destinos libres y resultado del lote.

use std::{
    collections::BTreeSet,
    fmt,
    path::{Path, PathBuf},
};

/// Intentos de sufijo antes de rendirse con `nombre (n).png`.
pub const MAX_NAME_ATTEMPTS: u32 = 10_000;
/// Límite de Windows para un nombre de archivo, en unidades UTF-16.
const MAX_NAME_UNITS: usize = 255;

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};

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
            PathBuf::from("in/x.png"),
            PathBuf::from("in/x.png"),
            PathBuf::from("in/y.png"),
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
        let sources = vec![PathBuf::from("in/ok.png"), PathBuf::from("")];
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
        let sources = vec![PathBuf::from("in/captura.png"); 1_000];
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
        outcome.record_saved("in/a.png", "out/a.png");
        outcome.record_saved("in/b.png", "out/b (1).png");
        outcome.record_failure("in/c.png", "bloqueado");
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
}
