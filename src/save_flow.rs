//! Flujo de guardado puro y testeable de «Guardar como» (una captura) y
//! «guardar todas en carpeta» (lote).
//!
//! El módulo no conoce la GUI, el portapapeles, el historial ni el lote en
//! memoria: recibe una petición, una lista inmutable de capturas y un destino,
//! y devuelve un informe. Toda la E/S (leer/codificar la captura, comprobar
//! nombres ocupados, crear archivos, validar la carpeta) pasa por el trait
//! [`SaveFs`], de modo que las pruebas usan un sistema de archivos en memoria y
//! nunca tocan disco ni el portapapeles real.
//!
//! # Invariantes
//!
//! 1. **Nunca se sobrescribe.** Si el nombre está ocupado —por un archivo, un
//!    directorio, un dispositivo o un nombre ya reservado en esta misma
//!    ejecución— se prueba `nombre (1).ext`, `nombre (2).ext`, ... con el
//!    sufijo **antes** de la extensión. La comprobación es insensible a
//!    mayúsculas (semántica de Windows); la numeración es la misma que usa el
//!    guardado real ([`crate::batch::collision_name`]): el primer sufijo es
//!    ` (1)`.
//! 2. **Cancelar no deshace ni altera nada.** El token de cancelación solo
//!    detiene los elementos restantes. No se borra ningún archivo escrito, no
//!    se modifica la lista de capturas (es inmutable: `&[SaveItem]`), no se
//!    toca el portapapeles (el trait no tiene acceso a él) y el lote en memoria
//!    no cambia porque el módulo nunca lo recibe. El informe sigue listando lo
//!    que sí se guardó.
//! 3. **Un error por archivo no aborta el resto.** Las capturas se intentan en
//!    orden; un fallo se anota en [`SaveReport::failed`] y se continúa.
//! 4. **Orden determinista.** Los índices se deduplican y se procesan de menor
//!    a mayor (el orden visible del lote). El mismo estado produce el mismo
//!    informe y los mismos nombres.
//! 5. **Rutas inválidas se reportan.** Una carpeta que no existe, una ruta
//!    relativa o una ruta sin nombre de archivo falla con un motivo visible,
//!    sin escribir nada. Un error de permiso al crear un archivo se reporta
//!    para esa captura y el resto continúa.
//!
//! # Integración con `batch` y `naming`
//!
//! - Los nombres se generan con [`crate::naming`] cuando se aporta una
//!   [`naming::Template`] ya validada; si no, se copia el nombre del archivo
//!   de origen. `naming` añade `.png` y rechaza plantillas inválidas.
//! - La numeración de colisiones no es propia: [`with_suffix`] delega en
//!   [`crate::batch::collision_name`], la regla única que también usa el
//!   guardado del panel.
//! - [`SaveItem`] se construye desde `batch::Capture` en `ui.rs` (3 líneas, ver
//!   el ejemplo de [`SaveItem`]).
//!
//! # Por qué se conserva mientras no esté integrado
//!
//! El panel sigue guardando con `batch::save_one`/`batch::save_many`
//! (`ui.rs`); conectar [`run`] allí exige editar `ui.rs` (diálogo, worker y
//! aviso), que pertenece a otro encargo. Hasta entonces este motor se mantiene
//! probado en la suite como la ruta preparada para guardar con informe por
//! archivo, cancelación y reserva de nombres dentro del lote. No hay ninguna
//! llamada de producción: `main.rs` lo declara con `#[cfg(test)]`.

use crate::naming::{self, CaptureName, Template};
use std::{
    cell::Cell,
    collections::HashSet,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

/// Intentos máximos de sufijo antes de declarar que no hay nombre libre. El
/// mismo tope que usa `batch::save_one`; evita un bucle sin fin con un
/// directorio hostil lleno de nombres ocupados.
pub const MAX_SUFFIX_ATTEMPTS: u32 = 10_000;

/// Motivo de omisión cuando la cancelación llega antes de intentar la captura.
pub const SKIP_CANCELED: &str = "Cancelado por el usuario";

/// Motivo cuando se pide «guardar todas» con un destino que no es carpeta.
pub const FILE_TARGET_FOR_ALL: &str =
    "«Guardar todas» necesita una carpeta de destino, no un único archivo";

/// Qué se quiere guardar. Los `index` son posiciones en la lista de capturas
/// (`items[index]`), no identificadores.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveRequest {
    /// «Guardar como» de una captura.
    Single { index: usize },
    /// «Guardar todas» (o una selección) en una carpeta. Los índices repetidos
    /// se colapsan y el orden de proceso es ascendente.
    All { indexes: Vec<usize> },
}

/// Destino elegido por el usuario.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveTarget {
    /// Ruta completa elegida en el diálogo. Solo válida para
    /// [`SaveRequest::Single`].
    File(PathBuf),
    /// Carpeta existente; los nombres se generan por captura.
    Folder(PathBuf),
}

/// Una captura a guardar, independiente de `batch::Capture`.
///
/// ```text
/// let item = save_flow::SaveItem {
///     id: capture.id,
///     source: capture.path.clone(),
///     created_unix: capture.created
///         .duration_since(std::time::UNIX_EPOCH)
///         .unwrap_or_default()
///         .as_secs(),
///     dimensions: capture.dimensions,
/// };
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveItem {
    /// Id estable de la captura en el lote; se devuelve tal cual en el informe.
    pub id: u64,
    /// PNG de origen ya existente (nunca se mueve, renombra ni borra).
    pub source: PathBuf,
    /// Segundos Unix de creación, para `{fecha}`, `{hora}` y compañía.
    pub created_unix: u64,
    /// `(ancho, alto)` para `{ancho}` y `{alto}`.
    pub dimensions: (u32, u32),
}

/// Opciones de una ejecución.
#[derive(Clone, Copy, Debug, Default)]
pub struct SaveOptions<'a> {
    /// Plantilla ya validada por `naming::Template::parse`. Sin plantilla se
    /// conserva el nombre del archivo de origen.
    pub template: Option<&'a Template>,
    /// Token consultado antes de cada captura. `None` equivale a «no cancelar».
    pub cancel: Option<&'a CancelToken>,
}

/// Cancelación cooperativa sin hilos ni E/S: un indicador que la UI (o una
/// prueba) activa, y que [`run`] consulta entre capturas.
#[derive(Debug, Default)]
pub struct CancelToken {
    flag: Cell<bool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    /// Marca la operación como cancelada. Idempotente.
    pub fn cancel(&self) {
        self.flag.set(true);
    }

    pub fn is_canceled(&self) -> bool {
        self.flag.get()
    }
}

/// Fallo de creación de un archivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteError {
    /// El nombre ya está tomado; se debe probar el siguiente sufijo. No es un
    /// error definitivo y no se reporta al usuario.
    Occupied,
    /// Fallo real (permisos, disco lleno, ruta no válida...). Falla esa captura.
    Failed(String),
}

/// Toda la E/S del guardado, inyectable para que las pruebas no toquen disco.
pub trait SaveFs {
    /// Lee (o codifica) la captura de origen y devuelve sus bytes exactos. La
    /// implementación real copia el PNG tal cual, sin recodificar.
    fn encode(&mut self, source: &Path) -> Result<Vec<u8>, String>;

    /// `true` si algo responde a esa ruta: archivo, carpeta, dispositivo o
    /// enlace colgante. Se usa para saltar nombres ocupados antes de escribir.
    fn exists(&self, path: &Path) -> bool;

    /// Crea el archivo **sin sobrescribir**. Debe devolver
    /// [`WriteError::Occupied`] si el nombre ya existe.
    fn write_new(&mut self, path: &Path, bytes: &[u8]) -> Result<(), WriteError>;

    /// Valida que `dir` es una carpeta absoluta y existente donde se pueda
    /// intentar escribir. Los permisos reales solo se descubren al escribir y
    /// se reportan por captura.
    fn check_dir(&self, dir: &Path) -> Result<(), String>;
}

/// Una captura que no se intentó guardar (índice inválido o cancelación).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkipNote {
    /// Posición en la lista de capturas que se omitió.
    pub index: usize,
    /// Motivo visible para la UI.
    pub reason: String,
}

/// Resultado exacto de una ejecución.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveReport {
    /// `(id, ruta)` de cada archivo escrito, en el orden de proceso.
    pub saved: Vec<(u64, PathBuf)>,
    /// `(id, motivo)` de cada captura que no se pudo guardar.
    pub failed: Vec<(u64, String)>,
    /// Capturas que no se intentaron (índice fuera de rango, cancelación).
    pub skipped: Vec<SkipNote>,
    /// `true` si el token de cancelación detuvo la ejecución.
    pub canceled: bool,
}

impl SaveReport {
    /// Capturas intentadas (guardadas más fallidas).
    pub fn attempted(&self) -> usize {
        self.saved.len() + self.failed.len()
    }

    /// `true` solo si no hubo fallos, ni omisiones, ni cancelación.
    pub fn is_complete(&self) -> bool {
        self.failed.is_empty() && self.skipped.is_empty() && !self.canceled
    }

    /// Resumen breve y determinista para la UI. No está pensado para
    /// analizarse; los detalles están en `saved` y `failed`.
    pub fn summary(&self) -> String {
        let mut text = format!(
            "{} guardadas, {} con error, {} sin guardar",
            self.saved.len(),
            self.failed.len(),
            self.skipped.len()
        );
        if self.canceled {
            text = format!("Guardado cancelado: {text}.");
        } else {
            text.push('.');
        }
        text
    }
}

/// Destino ya validado: carpeta más nombre base (fijo o generado).
enum Destination {
    /// Nombre exacto elegido por el usuario (con `.png` asegurado).
    File(PathBuf, String),
    /// Carpeta donde se genera un nombre por captura.
    Folder(PathBuf),
}

/// Ejecuta una petición de guardado y devuelve el informe.
///
/// No modifica `items`, no toca el portapapeles ni el lote en memoria, y no
/// borra capturas en ningún caso, incluida la cancelación.
pub fn run(
    request: &SaveRequest,
    items: &[SaveItem],
    target: &SaveTarget,
    options: &SaveOptions<'_>,
    fs: &mut dyn SaveFs,
) -> SaveReport {
    let mut report = SaveReport::default();
    let indexes = requested_indexes(request, items.len(), &mut report);
    if indexes.is_empty() {
        return report;
    }

    // Cancelar antes de empezar no valida el destino ni toca la E/S.
    if options.cancel.is_some_and(CancelToken::is_canceled) {
        report.canceled = true;
        report.skipped.extend(indexes.iter().map(|index| SkipNote {
            index: *index,
            reason: SKIP_CANCELED.into(),
        }));
        return report;
    }

    let destination = match prepare(target, request, &*fs) {
        Ok(destination) => destination,
        Err(reason) => {
            // Un destino inválido no es un fallo de una captura concreta pero
            // debe ser visible: se reporta una entrada por cada captura pedida.
            for index in indexes {
                report.failed.push((items[index].id, reason.clone()));
            }
            return report;
        }
    };

    let mut reserved: HashSet<String> = HashSet::new();
    for (position, index) in indexes.iter().copied().enumerate() {
        if options.cancel.is_some_and(CancelToken::is_canceled) {
            report.canceled = true;
            for remaining in &indexes[position..] {
                report.skipped.push(SkipNote {
                    index: *remaining,
                    reason: SKIP_CANCELED.into(),
                });
            }
            break;
        }
        let item = &items[index];
        match save_item(item, &destination, options, fs, &mut reserved) {
            Ok(path) => report.saved.push((item.id, path)),
            Err(reason) => report.failed.push((item.id, reason)),
        }
    }
    report
}

/// Índices a procesar: fuera de rango se omiten (con motivo), duplicados se
/// colapsan y el resultado queda ascendente.
fn requested_indexes(request: &SaveRequest, len: usize, report: &mut SaveReport) -> Vec<usize> {
    let raw: Vec<usize> = match request {
        SaveRequest::Single { index } => vec![*index],
        SaveRequest::All { indexes } => indexes.clone(),
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for index in raw {
        if index >= len {
            report.skipped.push(SkipNote {
                index,
                reason: format!("Índice fuera del lote (hay {len} capturas)"),
            });
            continue;
        }
        if seen.insert(index) {
            out.push(index);
        }
    }
    out.sort_unstable();
    out
}

/// Valida el destino antes de escribir nada.
fn prepare(
    target: &SaveTarget,
    request: &SaveRequest,
    fs: &dyn SaveFs,
) -> Result<Destination, String> {
    match target {
        SaveTarget::Folder(dir) => {
            fs.check_dir(dir)?;
            Ok(Destination::Folder(dir.clone()))
        }
        SaveTarget::File(path) => {
            if matches!(request, SaveRequest::All { .. }) {
                return Err(FILE_TARGET_FOR_ALL.into());
            }
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("La ruta de destino no tiene un nombre de archivo válido")?;
            if name.is_empty() {
                return Err("La ruta de destino no tiene nombre de archivo".into());
            }
            let parent = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .ok_or("La ruta de destino no incluye una carpeta")?;
            fs.check_dir(parent)?;
            Ok(Destination::File(parent.to_path_buf(), ensure_png(name)))
        }
    }
}

/// Nombre generado para una captura cuando el destino es una carpeta.
fn generated_name(item: &SaveItem, options: &SaveOptions<'_>) -> Result<String, String> {
    match options.template {
        Some(template) => {
            let base = item.source.file_stem().and_then(|stem| stem.to_str());
            naming::filename_with_name(
                template.as_str(),
                CaptureName {
                    id: item.id,
                    unix_seconds: item.created_unix,
                    width: item.dimensions.0,
                    height: item.dimensions.1,
                },
                base,
            )
        }
        None => item
            .source
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
            .ok_or_else(|| {
                format!(
                    "{}: la captura no tiene un nombre de archivo Unicode válido",
                    item.source.display()
                )
            }),
    }
}

/// Guarda una sola captura, con sufijos ante colisión.
fn save_item(
    item: &SaveItem,
    destination: &Destination,
    options: &SaveOptions<'_>,
    fs: &mut dyn SaveFs,
    reserved: &mut HashSet<String>,
) -> Result<PathBuf, String> {
    let (directory, base) = match destination {
        Destination::File(directory, name) => (directory.clone(), name.clone()),
        Destination::Folder(directory) => (
            directory.clone(),
            ensure_png(&generated_name(item, options)?),
        ),
    };
    validate_name(&base)?;
    let bytes = fs.encode(&item.source)?;

    for attempt in 0..MAX_SUFFIX_ATTEMPTS {
        let name = with_suffix(&base, attempt);
        validate_name(&name)?;
        let key = name.to_lowercase();
        // Dos capturas del mismo lote pueden producir el mismo nombre antes de
        // que ninguna exista en disco: la reserva evita pisarse entre ellas.
        if reserved.contains(&key) {
            continue;
        }
        let path = directory.join(&name);
        if fs.exists(&path) {
            continue;
        }
        match fs.write_new(&path, &bytes) {
            Ok(()) => {
                reserved.insert(key);
                return Ok(path);
            }
            // El nombre se ocupó entre la comprobación y la creación.
            Err(WriteError::Occupied) => continue,
            Err(WriteError::Failed(error)) => {
                return Err(format!("{}: {error}", path.display()));
            }
        }
    }
    Err(format!(
        "No hay un nombre libre para {base} en {} ({} intentos)",
        directory.display(),
        MAX_SUFFIX_ATTEMPTS
    ))
}

/// Añade `.png` solo si el nombre no termina ya en esa extensión
/// (insensible a mayúsculas), sin reemplazar extensiones existentes.
fn ensure_png(name: &str) -> String {
    if name.to_lowercase().ends_with(".png") {
        name.to_owned()
    } else {
        format!("{name}.png")
    }
}

/// `nombre.png` para `attempt == 0`; luego `nombre (1).png`,
/// `nombre (2).png`, ... con el sufijo antes de la extensión. La numeración
/// la define [`crate::batch::collision_name`], compartida con el guardado real.
fn with_suffix(name: &str, attempt: u32) -> String {
    crate::batch::collision_name(std::ffi::OsStr::new(name), attempt)
        .to_string_lossy()
        .into_owned()
}

/// Un solo componente de nombre de archivo válido en Windows. Rechaza
/// separadores, caracteres reservados, nombres de dispositivo, puntos o
/// espacios finales y nombres de más de 255 unidades UTF-16 (extensión
/// incluida), que es el límite real del sistema de archivos.
fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("El nombre de archivo está vacío".into());
    }
    if name.starts_with([' ', '.']) || name.ends_with([' ', '.']) {
        return Err(format!(
            "El nombre {name:?} no puede empezar ni terminar con espacio o punto"
        ));
    }
    if let Some(character) = name.chars().find(|character| {
        character.is_control()
            || matches!(
                character,
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
            )
    }) {
        return Err(format!(
            "El nombre {name:?} contiene el carácter no permitido {character:?}"
        ));
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CLOCK$" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].into_iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    if reserved {
        return Err(format!(
            "El nombre {name:?} usa un nombre reservado por Windows"
        ));
    }
    if name.encode_utf16().count() > naming::MAX_NAME_UTF16 {
        return Err(format!(
            "El nombre {name:?} supera el límite de {} unidades UTF-16",
            naming::MAX_NAME_UTF16
        ));
    }
    Ok(())
}

/// Implementación real sobre el sistema de archivos. Las pruebas no la usan
/// salvo la que comprueba el camino real en `%TEMP%`.
#[derive(Debug, Default)]
pub struct DiskFs;

impl SaveFs for DiskFs {
    fn encode(&mut self, source: &Path) -> Result<Vec<u8>, String> {
        // Copia verbatim del PNG: no se decodifica ni recodifica.
        fs::read(source).map_err(|error| format!("{}: {error}", source.display()))
    }

    fn exists(&self, path: &Path) -> bool {
        // `symlink_metadata` también ve enlaces colgantes, que `exists` oculta.
        fs::symlink_metadata(path).is_ok() || path.exists()
    }

    fn write_new(&mut self, path: &Path, bytes: &[u8]) -> Result<(), WriteError> {
        let mut file = match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(file) => file,
            Err(error) if error_is_occupied(&error, path) => {
                return Err(WriteError::Occupied);
            }
            Err(error) => return Err(WriteError::Failed(error.to_string())),
        };
        // `flush` solo vacía el búfer del proceso; `sync_all` publica los bytes
        // antes de informar de una ruta que parece definitiva.
        let written = file
            .write_all(bytes)
            .and_then(|()| file.flush())
            .and_then(|()| file.sync_all());
        drop(file);
        match written {
            Ok(()) => Ok(()),
            Err(error) => {
                // Solo se borra el archivo parcial de esta llamada, nunca una
                // captura ni un archivo previo.
                let _ = fs::remove_file(path);
                Err(WriteError::Failed(error.to_string()))
            }
        }
    }

    fn check_dir(&self, dir: &Path) -> Result<(), String> {
        if !dir.is_absolute() {
            return Err(format!(
                "La carpeta de destino no es una ruta absoluta: {}",
                dir.display()
            ));
        }
        if !dir.is_dir() {
            return Err(format!(
                "La carpeta de destino no existe o no es una carpeta: {}",
                dir.display()
            ));
        }
        Ok(())
    }
}

/// `true` cuando un `create_new` fallido significa «nombre ocupado».
fn error_is_occupied(error: &std::io::Error, path: &Path) -> bool {
    match error.kind() {
        std::io::ErrorKind::AlreadyExists => true,
        // Abrir una carpeta o un dispositivo con `create_new` da acceso
        // denegado; un archivo bloqueado puede fallar antes de poder mirarlo.
        std::io::ErrorKind::PermissionDenied => path.exists(),
        _ => matches!(error.raw_os_error(), Some(32 | 33)) || path.exists(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        cell::RefCell,
        collections::HashMap,
        rc::Rc,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn key(path: &Path) -> String {
        // Separadores normalizados: las pruebas usan rutas de estilo Windows
        // («C:\destino») y en Linux «\» no separa componentes.
        path.to_string_lossy().replace('\\', "/").to_lowercase()
    }

    /// Sistema de archivos en memoria: ninguna prueba de este módulo (salvo las
    /// de `DiskFs`) toca disco.
    #[derive(Default)]
    struct MockFs {
        dirs: HashSet<String>,
        files: HashMap<String, Vec<u8>>,
        write_errors: HashMap<String, WriteError>,
        check_error: Option<String>,
        cancel_after: Option<(usize, Rc<CancelToken>)>,
        writes: RefCell<Vec<(String, Vec<u8>)>>,
    }

    impl MockFs {
        fn with_dir(dir: &str) -> Self {
            let mut mock = Self::default();
            mock.dir(dir);
            mock
        }

        fn dir(&mut self, dir: &str) {
            self.dirs.insert(key(Path::new(dir)));
        }

        fn file(&mut self, path: &str, bytes: &[u8]) {
            self.files.insert(key(Path::new(path)), bytes.to_vec());
        }

        fn bytes(&self, path: &str) -> Option<&Vec<u8>> {
            self.files.get(&key(Path::new(path)))
        }

        fn written(&self) -> Vec<String> {
            self.writes
                .borrow()
                .iter()
                .map(|(path, _)| path.clone())
                .collect()
        }
    }

    impl SaveFs for MockFs {
        fn encode(&mut self, source: &Path) -> Result<Vec<u8>, String> {
            self.files
                .get(&key(source))
                .cloned()
                .ok_or_else(|| format!("{}: no se pudo leer la captura", source.display()))
        }

        fn exists(&self, path: &Path) -> bool {
            let absolute = key(path);
            self.files.contains_key(&absolute) || self.dirs.contains(&absolute)
        }

        fn write_new(&mut self, path: &Path, bytes: &[u8]) -> Result<(), WriteError> {
            let absolute = key(path);
            if let Some(error) = self.write_errors.get(&absolute) {
                return Err(error.clone());
            }
            if self.files.contains_key(&absolute) || self.dirs.contains(&absolute) {
                return Err(WriteError::Occupied);
            }
            self.files.insert(absolute.clone(), bytes.to_vec());
            self.writes.borrow_mut().push((absolute, bytes.to_vec()));
            if let Some((after, token)) = &self.cancel_after {
                if self.writes.borrow().len() >= *after {
                    token.cancel();
                }
            }
            Ok(())
        }

        fn check_dir(&self, dir: &Path) -> Result<(), String> {
            if let Some(error) = &self.check_error {
                return Err(error.clone());
            }
            if self.dirs.contains(&key(dir)) {
                Ok(())
            } else {
                Err(format!(
                    "La carpeta de destino no existe: {}",
                    dir.display()
                ))
            }
        }
    }

    fn path(value: &str) -> PathBuf {
        // En Linux «\» no es separador: se traduce al separador real para que
        // file_name/parent/join se comporten como en Windows.
        PathBuf::from(value.replace('\\', std::path::MAIN_SEPARATOR_STR))
    }

    fn item(id: u64, source: &str) -> SaveItem {
        SaveItem {
            id,
            source: path(source),
            created_unix: 1_700_000_000,
            dimensions: (2, 1),
        }
    }

    /// `count` capturas `Captura-0001...` con bytes distinguibles.
    fn sources(mock: &mut MockFs, count: u64) -> Vec<SaveItem> {
        (1..=count)
            .map(|id| {
                let source = format!(r"C:\origenes\Captura-{id:04}.png");
                mock.file(&source, format!("bytes-{id}").as_bytes());
                item(id, &source)
            })
            .collect()
    }

    fn folder(value: &str) -> SaveTarget {
        SaveTarget::Folder(path(value))
    }

    #[test]
    fn single_file_writes_the_exact_bytes_and_reports_the_path() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        mock.file(r"C:\origenes\Captura-0007.png", b"\x89PNG-original");
        let items = [item(7, r"C:\origenes\Captura-0007.png")];

        let report = run(
            &SaveRequest::Single { index: 0 },
            &items,
            &SaveTarget::File(path(r"C:\destino\captura.png")),
            &SaveOptions::default(),
            &mut mock,
        );

        assert_eq!(report.saved, vec![(7, path(r"C:\destino\captura.png"))]);
        assert_eq!(
            mock.bytes(r"C:\destino\captura.png").unwrap(),
            b"\x89PNG-original"
        );
        assert_eq!(mock.written(), vec!["c:/destino/captura.png".to_string()]);
        assert!(report.failed.is_empty());
        assert!(report.skipped.is_empty());
        assert!(!report.canceled);
        assert!(report.is_complete());
        assert_eq!(report.attempted(), 1);
        assert_eq!(report.summary(), "1 guardadas, 0 con error, 0 sin guardar.");
    }

    #[test]
    fn single_file_adds_png_without_replacing_the_extension() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        let items = sources(&mut mock, 1);

        let without_extension = run(
            &SaveRequest::Single { index: 0 },
            &items,
            &SaveTarget::File(path(r"C:\destino\captura")),
            &SaveOptions::default(),
            &mut mock,
        );
        assert_eq!(
            without_extension.saved,
            vec![(1, path(r"C:\destino\captura.png"))]
        );

        let other_extension = run(
            &SaveRequest::Single { index: 0 },
            &items,
            &SaveTarget::File(path(r"C:\destino\captura.jpg")),
            &SaveOptions::default(),
            &mut mock,
        );
        assert_eq!(
            other_extension.saved,
            vec![(1, path(r"C:\destino\captura.jpg.png"))]
        );
    }

    #[test]
    fn single_into_folder_uses_the_validated_template() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        mock.file(r"C:\origenes\Captura-0007.png", b"origen");
        let template = Template::parse("Captura-{id}-{ancho}x{alto}").unwrap();
        let items = [SaveItem {
            id: 7,
            source: path(r"C:\origenes\Captura-0007.png"),
            created_unix: 1_700_000_000,
            dimensions: (640, 480),
        }];
        let options = SaveOptions {
            template: Some(&template),
            cancel: None,
        };

        let report = run(
            &SaveRequest::Single { index: 0 },
            &items,
            &folder(r"C:\destino"),
            &options,
            &mut mock,
        );

        assert_eq!(
            report.saved,
            vec![(7, path(r"C:\destino\Captura-0007-640x480.png"))]
        );
        assert_eq!(
            mock.bytes(r"C:\destino\Captura-0007-640x480.png").unwrap(),
            b"origen"
        );
    }

    #[test]
    fn template_can_use_the_source_base_name() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        let items = sources(&mut mock, 3);
        let template = Template::parse("Exportado-{nombre}-{id}").unwrap();
        let options = SaveOptions {
            template: Some(&template),
            cancel: None,
        };

        let report = run(
            &SaveRequest::All { indexes: vec![2] },
            &items,
            &folder(r"C:\destino"),
            &options,
            &mut mock,
        );

        assert_eq!(
            report.saved,
            vec![(3, path(r"C:\destino\Exportado-Captura-0003-0003.png"))]
        );
    }

    #[test]
    fn single_into_folder_without_template_keeps_the_source_name() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        let items = sources(&mut mock, 1);

        let report = run(
            &SaveRequest::Single { index: 0 },
            &items,
            &folder(r"C:\destino"),
            &SaveOptions::default(),
            &mut mock,
        );

        assert_eq!(
            report.saved,
            vec![(1, path(r"C:\destino\Captura-0001.png"))]
        );
        assert_eq!(
            mock.bytes(r"C:\destino\Captura-0001.png").unwrap(),
            b"bytes-1"
        );
    }

    #[test]
    fn all_saves_in_batch_order_and_collapses_repeated_indexes() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        let items = sources(&mut mock, 4);

        let report = run(
            &SaveRequest::All {
                indexes: vec![3, 1, 2, 1, 3],
            },
            &items,
            &folder(r"C:\destino"),
            &SaveOptions::default(),
            &mut mock,
        );

        assert_eq!(
            report.saved,
            vec![
                (2, path(r"C:\destino\Captura-0002.png")),
                (3, path(r"C:\destino\Captura-0003.png")),
                (4, path(r"C:\destino\Captura-0004.png")),
            ]
        );
        assert!(report.skipped.is_empty());
        assert!(report.is_complete());
    }

    #[test]
    fn a_simple_collision_uses_the_parenthesis_one_suffix() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        mock.file(r"C:\destino\Captura-0001.png", b"previo");
        let items = sources(&mut mock, 1);

        let report = run(
            &SaveRequest::Single { index: 0 },
            &items,
            &folder(r"C:\destino"),
            &SaveOptions::default(),
            &mut mock,
        );

        assert_eq!(
            report.saved,
            vec![(1, path(r"C:\destino\Captura-0001 (1).png"))]
        );
        // El archivo previo no se toca.
        assert_eq!(
            mock.bytes(r"C:\destino\Captura-0001.png").unwrap(),
            b"previo"
        );
        assert_eq!(
            mock.bytes(r"C:\destino\Captura-0001 (1).png").unwrap(),
            b"bytes-1"
        );
    }

    /// La numeración empieza en ` (1)` y conserva la extensión final; es la
    /// misma regla que aplica el guardado real.
    #[test]
    fn suffix_numbering_starts_at_one_and_keeps_the_final_extension() {
        assert_eq!(with_suffix("Captura.png", 0), "Captura.png");
        assert_eq!(with_suffix("Captura.png", 1), "Captura (1).png");
        assert_eq!(with_suffix("Captura.png", 2), "Captura (2).png");
        assert_eq!(with_suffix("foto.jpg.png", 1), "foto.jpg (1).png");
        assert_eq!(with_suffix("sin-extension", 1), "sin-extension (1).png");
    }

    #[test]
    fn multiple_collisions_skip_every_used_suffix() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        mock.file(r"C:\destino\Captura-0001.png", b"uno");
        mock.file(r"C:\destino\Captura-0001 (1).png", b"dos");
        mock.file(r"C:\destino\Captura-0001 (2).png", b"tres");
        let items = sources(&mut mock, 1);

        let report = run(
            &SaveRequest::Single { index: 0 },
            &items,
            &folder(r"C:\destino"),
            &SaveOptions::default(),
            &mut mock,
        );

        assert_eq!(
            report.saved,
            vec![(1, path(r"C:\destino\Captura-0001 (3).png"))]
        );
        assert_eq!(mock.bytes(r"C:\destino\Captura-0001.png").unwrap(), b"uno");
        assert_eq!(
            mock.bytes(r"C:\destino\Captura-0001 (2).png").unwrap(),
            b"tres"
        );
    }

    #[test]
    fn collisions_inside_one_batch_are_reserved_without_touching_disk() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        mock.file(r"C:\a\Captura.png", b"primera");
        mock.file(r"C:\b\Captura.png", b"segunda");
        let items = [item(1, r"C:\a\Captura.png"), item(2, r"C:\b\Captura.png")];

        let report = run(
            &SaveRequest::All {
                indexes: vec![0, 1],
            },
            &items,
            &folder(r"C:\destino"),
            &SaveOptions::default(),
            &mut mock,
        );

        assert_eq!(
            report.saved,
            vec![
                (1, path(r"C:\destino\Captura.png")),
                (2, path(r"C:\destino\Captura (1).png")),
            ]
        );
        assert_eq!(mock.bytes(r"C:\destino\Captura.png").unwrap(), b"primera");
        assert_eq!(
            mock.bytes(r"C:\destino\Captura (1).png").unwrap(),
            b"segunda"
        );
    }

    #[test]
    fn collisions_are_case_insensitive_like_windows() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        mock.file(r"C:\destino\CAPTURA.PNG", b"previo");
        mock.file(r"C:\origenes\captura.png", b"nueva");
        let items = [item(1, r"C:\origenes\captura.png")];

        let report = run(
            &SaveRequest::Single { index: 0 },
            &items,
            &folder(r"C:\destino"),
            &SaveOptions::default(),
            &mut mock,
        );

        assert_eq!(report.saved, vec![(1, path(r"C:\destino\captura (1).png"))]);
        assert_eq!(mock.bytes(r"C:\destino\CAPTURA.PNG").unwrap(), b"previo");
    }

    #[test]
    fn the_suffix_goes_before_the_final_extension() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        mock.file(r"C:\destino\foto.jpg.png", b"previo");
        mock.file(r"C:\origenes\Captura-0001.png", b"nueva");
        let items = [item(1, r"C:\origenes\Captura-0001.png")];

        let report = run(
            &SaveRequest::Single { index: 0 },
            &items,
            &SaveTarget::File(path(r"C:\destino\foto.jpg")),
            &SaveOptions::default(),
            &mut mock,
        );

        assert_eq!(
            report.saved,
            vec![(1, path(r"C:\destino\foto.jpg (1).png"))]
        );
        assert_eq!(mock.bytes(r"C:\destino\foto.jpg.png").unwrap(), b"previo");
    }

    #[test]
    fn a_missing_source_fails_only_that_capture() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        mock.file(r"C:\origenes\uno.png", b"uno");
        mock.file(r"C:\origenes\tres.png", b"tres");
        let items = [
            item(1, r"C:\origenes\uno.png"),
            item(2, r"C:\origenes\dos.png"),
            item(3, r"C:\origenes\tres.png"),
        ];

        let report = run(
            &SaveRequest::All {
                indexes: vec![0, 1, 2],
            },
            &items,
            &folder(r"C:\destino"),
            &SaveOptions::default(),
            &mut mock,
        );

        assert_eq!(
            report.saved,
            vec![
                (1, path(r"C:\destino\uno.png")),
                (3, path(r"C:\destino\tres.png")),
            ]
        );
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].0, 2);
        assert!(
            report.failed[0].1.contains("dos.png"),
            "{}",
            report.failed[0].1
        );
        assert!(mock.bytes(r"C:\destino\dos.png").is_none());
        assert!(!report.is_complete());
        assert_eq!(report.attempted(), 3);
    }

    #[test]
    fn a_write_error_is_reported_and_the_rest_continues() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        let items = sources(&mut mock, 3);
        mock.write_errors.insert(
            key(Path::new(r"C:\destino\Captura-0002.png")),
            WriteError::Failed("Acceso denegado".into()),
        );

        let report = run(
            &SaveRequest::All {
                indexes: vec![0, 1, 2],
            },
            &items,
            &folder(r"C:\destino"),
            &SaveOptions::default(),
            &mut mock,
        );

        assert_eq!(
            report.saved,
            vec![
                (1, path(r"C:\destino\Captura-0001.png")),
                (3, path(r"C:\destino\Captura-0003.png")),
            ]
        );
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].0, 2);
        assert!(
            report.failed[0].1.contains("Acceso denegado"),
            "{}",
            report.failed[0].1
        );
        assert!(mock.bytes(r"C:\destino\Captura-0002.png").is_none());
        assert_eq!(mock.written().len(), 2);
    }

    #[test]
    fn cancel_before_start_writes_nothing_and_validates_nothing() {
        let mut mock = MockFs::default(); // sin carpeta válida a propósito
        let items = sources(&mut mock, 2);
        let token = CancelToken::new();
        token.cancel();
        let options = SaveOptions {
            template: None,
            cancel: Some(&token),
        };

        let report = run(
            &SaveRequest::All {
                indexes: vec![0, 1],
            },
            &items,
            &folder(r"C:\destino"),
            &options,
            &mut mock,
        );

        assert!(report.saved.is_empty());
        assert!(report.failed.is_empty());
        assert_eq!(report.skipped.len(), 2);
        assert_eq!(report.skipped[0].index, 0);
        assert_eq!(report.skipped[1].reason, SKIP_CANCELED);
        assert!(report.canceled);
        assert!(!report.is_complete());
        assert!(mock.writes.borrow().is_empty());
    }

    #[test]
    fn cancel_mid_batch_leaves_state_intact_and_keeps_saved_files() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        let items = sources(&mut mock, 4);
        let before = items.clone();
        let token = Rc::new(CancelToken::new());
        mock.cancel_after = Some((2, Rc::clone(&token)));
        let options = SaveOptions {
            template: None,
            cancel: Some(token.as_ref()),
        };

        let report = run(
            &SaveRequest::All {
                indexes: vec![0, 1, 2, 3],
            },
            &items,
            &folder(r"C:\destino"),
            &options,
            &mut mock,
        );

        // Se guardan las dos primeras y el resto ni se intenta.
        assert_eq!(
            report.saved,
            vec![
                (1, path(r"C:\destino\Captura-0001.png")),
                (2, path(r"C:\destino\Captura-0002.png")),
            ]
        );
        assert!(report.failed.is_empty());
        assert!(report.canceled);
        assert_eq!(report.skipped.len(), 2);
        assert_eq!(
            report
                .skipped
                .iter()
                .map(|skip| skip.index)
                .collect::<Vec<_>>(),
            vec![2, 3]
        );
        assert!(report.summary().contains("cancelado"));
        // Nada se borra: los archivos ya escritos siguen ahí.
        assert_eq!(
            mock.bytes(r"C:\destino\Captura-0001.png").unwrap(),
            b"bytes-1"
        );
        assert_eq!(
            mock.bytes(r"C:\destino\Captura-0002.png").unwrap(),
            b"bytes-2"
        );
        assert!(mock.bytes(r"C:\destino\Captura-0003.png").is_none());
        // La lista de capturas (y por tanto el lote) no cambia.
        assert_eq!(items, before);
        assert_eq!(mock.written().len(), 2);
    }

    #[test]
    fn an_empty_request_does_nothing_and_is_complete() {
        let mut mock = MockFs::default();
        let items = sources(&mut mock, 2);

        let report = run(
            &SaveRequest::All {
                indexes: Vec::new(),
            },
            &items,
            &folder(r"C:\destino"),
            &SaveOptions::default(),
            &mut mock,
        );

        assert_eq!(report, SaveReport::default());
        assert!(report.is_complete());
        assert_eq!(report.summary(), "0 guardadas, 0 con error, 0 sin guardar.");
        assert!(mock.writes.borrow().is_empty());
    }

    #[test]
    fn an_invalid_name_fails_only_that_capture() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        mock.file(r"C:\origenes\a:b.png", b"invalida");
        mock.file(r"C:\origenes\ok.png", b"valida");
        let items = [
            item(1, r"C:\origenes\a:b.png"),
            item(2, r"C:\origenes\ok.png"),
        ];

        let report = run(
            &SaveRequest::All {
                indexes: vec![0, 1],
            },
            &items,
            &folder(r"C:\destino"),
            &SaveOptions::default(),
            &mut mock,
        );

        assert_eq!(report.saved, vec![(2, path(r"C:\destino\ok.png"))]);
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].0, 1);
        assert!(
            report.failed[0].1.contains("no permitido"),
            "{}",
            report.failed[0].1
        );
        assert_eq!(mock.written().len(), 1);
    }

    #[test]
    fn a_missing_folder_is_reported_for_every_requested_capture() {
        let mut mock = MockFs::default();
        let items = sources(&mut mock, 2);

        let report = run(
            &SaveRequest::All {
                indexes: vec![0, 1],
            },
            &items,
            &folder(r"C:\no-existe"),
            &SaveOptions::default(),
            &mut mock,
        );

        assert_eq!(report.failed.len(), 2);
        assert!(
            report
                .failed
                .iter()
                .all(|(_, reason)| reason.contains("no existe"))
        );
        assert!(mock.writes.borrow().is_empty());
    }

    #[test]
    fn a_folder_without_permission_is_reported() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        mock.check_error = Some("Acceso denegado a la carpeta de destino".into());
        let items = sources(&mut mock, 1);

        let report = run(
            &SaveRequest::Single { index: 0 },
            &items,
            &folder(r"C:\destino"),
            &SaveOptions::default(),
            &mut mock,
        );

        assert_eq!(report.failed.len(), 1);
        assert!(report.failed[0].1.contains("Acceso denegado"));
        assert!(mock.writes.borrow().is_empty());
    }

    #[test]
    fn all_with_a_file_target_is_rejected_without_writing() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        let items = sources(&mut mock, 2);

        let report = run(
            &SaveRequest::All {
                indexes: vec![0, 1],
            },
            &items,
            &SaveTarget::File(path(r"C:\destino\unico.png")),
            &SaveOptions::default(),
            &mut mock,
        );

        assert_eq!(report.failed.len(), 2);
        assert!(
            report
                .failed
                .iter()
                .all(|(_, reason)| reason == FILE_TARGET_FOR_ALL),
            "{:?}",
            report.failed
        );
        assert!(mock.writes.borrow().is_empty());
    }

    #[test]
    fn indexes_outside_the_batch_are_skipped_with_a_reason() {
        let mut mock = MockFs::with_dir(r"C:\destino");
        let items = sources(&mut mock, 1);

        let single = run(
            &SaveRequest::Single { index: 5 },
            &items,
            &folder(r"C:\destino"),
            &SaveOptions::default(),
            &mut mock,
        );
        assert!(single.saved.is_empty());
        assert_eq!(single.skipped.len(), 1);
        assert!(single.skipped[0].reason.contains("fuera del lote"));
        assert!(mock.writes.borrow().is_empty());

        let mixed = run(
            &SaveRequest::All {
                indexes: vec![0, 9],
            },
            &items,
            &folder(r"C:\destino"),
            &SaveOptions::default(),
            &mut mock,
        );
        assert_eq!(mixed.saved.len(), 1);
        assert_eq!(mixed.skipped.len(), 1);
        assert_eq!(mock.written().len(), 1);
    }

    #[test]
    fn the_report_summary_is_deterministic_for_partial_and_canceled_runs() {
        let mut report = SaveReport::default();
        report.saved.push((1, path(r"C:\d\a.png")));
        report.failed.push((2, "boom".into()));
        report.skipped.push(SkipNote {
            index: 2,
            reason: SKIP_CANCELED.into(),
        });
        assert_eq!(report.summary(), "1 guardadas, 1 con error, 1 sin guardar.");
        report.canceled = true;
        assert_eq!(
            report.summary(),
            "Guardado cancelado: 1 guardadas, 1 con error, 1 sin guardar."
        );
    }

    /// Directorio único bajo `%TEMP%\opencode` (o `%TEMP%`).
    fn scratch(tag: &str) -> PathBuf {
        let temp = std::env::temp_dir();
        let preferred = temp.join("opencode");
        let base = if preferred.is_dir() { preferred } else { temp };
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = base.join(format!(
            "capturador-save-flow-{}-{unique}-{tag}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn disk_fs_writes_real_bytes_and_never_overwrites() {
        let root = scratch("disk");
        let source = root.join("origen.png");
        fs::write(&source, b"real-bytes").unwrap();
        let items = [SaveItem {
            id: 9,
            source: source.clone(),
            created_unix: 1_700_000_000,
            dimensions: (2, 1),
        }];
        let mut disk = DiskFs;
        let target = SaveTarget::File(root.join("salida.png"));

        let first = run(
            &SaveRequest::Single { index: 0 },
            &items,
            &target,
            &SaveOptions::default(),
            &mut disk,
        );
        assert_eq!(first.saved, vec![(9, root.join("salida.png"))]);
        assert_eq!(fs::read(root.join("salida.png")).unwrap(), b"real-bytes");

        // Repetir el guardado no sobrescribe: usa ` (1)`.
        let second = run(
            &SaveRequest::Single { index: 0 },
            &items,
            &target,
            &SaveOptions::default(),
            &mut disk,
        );
        assert_eq!(second.saved, vec![(9, root.join("salida (1).png"))]);
        assert_eq!(fs::read(root.join("salida.png")).unwrap(), b"real-bytes");
        assert_eq!(
            fs::read(root.join("salida (1).png")).unwrap(),
            b"real-bytes"
        );

        // Carpeta inexistente y ruta relativa se reportan sin escribir.
        let missing = run(
            &SaveRequest::Single { index: 0 },
            &items,
            &SaveTarget::Folder(root.join("no-existe")),
            &SaveOptions::default(),
            &mut disk,
        );
        assert_eq!(missing.failed.len(), 1);
        assert!(missing.failed[0].1.contains("no existe"));

        let relative = run(
            &SaveRequest::Single { index: 0 },
            &items,
            &SaveTarget::Folder(PathBuf::from("relativa")),
            &SaveOptions::default(),
            &mut disk,
        );
        assert_eq!(relative.failed.len(), 1);
        assert!(relative.failed[0].1.contains("no es una ruta absoluta"));

        fs::remove_dir_all(&root).unwrap();
    }
}
