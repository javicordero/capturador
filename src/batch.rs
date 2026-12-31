#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API del lote ejercitada por las pruebas; el panel usa un subconjunto"
    )
)]
use std::{
    ffi::{OsStr, OsString},
    fs::{self, OpenOptions},
    io::{self, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

// Una sola política de rutas: la fachada reexporta el servicio de
// `platform::paths` y el lote lo consume por el alias histórico.
use crate::platform as platform_paths;

#[derive(Clone)]
pub struct Capture {
    pub id: u64,
    pub created: SystemTime,
    pub dimensions: (u32, u32),
    pub path: PathBuf,
}

/// Testigo de una operación de combinar en vuelo: la generación que la
/// identifica y la revisión del lote al arrancar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CombineTicket {
    generation: u64,
    revision: u64,
}

#[derive(Default)]
pub struct Batch {
    items: Vec<Capture>,
    session: bool,
    /// Cambia con cada modificación del contenido del lote: un resultado de
    /// combinar calculado con otra revisión ya no representa el lote actual.
    revision: u64,
    /// Generación de la última operación de combinar: una actualización de
    /// una operación anterior no puede limpiar el `busy` de la nueva.
    combine_generation: u64,
}

impl Batch {
    pub fn count(&self) -> usize {
        self.items.len()
    }
    /// Alias de [`Self::count`] usado por el panel.
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn in_session(&self) -> bool {
        self.session
    }
    pub fn last(&self) -> Option<&Capture> {
        self.items.iter().max_by_key(|item| item.id)
    }
    pub fn paths(&self) -> Vec<PathBuf> {
        self.items.iter().map(|item| item.path.clone()).collect()
    }

    pub fn entries(&self) -> impl Iterator<Item = &Capture> {
        self.items.iter()
    }

    /// Marca el inicio de una operación de combinar y devuelve su testigo.
    pub fn begin_combine(&mut self) -> CombineTicket {
        self.combine_generation = self.combine_generation.wrapping_add(1);
        CombineTicket {
            generation: self.combine_generation,
            revision: self.revision,
        }
    }

    /// `true` si `ticket` sigue siendo la operación de combinar vigente,
    /// aunque el lote haya cambiado después de arrancar.
    pub fn combine_owns(&self, ticket: CombineTicket) -> bool {
        self.combine_generation == ticket.generation
    }

    /// `true` si `ticket` sigue vigente y el lote no cambió desde su inicio.
    pub fn combine_is_current(&self, ticket: CombineTicket) -> bool {
        self.combine_owns(ticket) && self.revision == ticket.revision
    }

    fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn selected_entries(&self, selected: &[u64]) -> impl Iterator<Item = &Capture> {
        let selected: std::collections::HashSet<_> = selected.iter().copied().collect();
        self.items
            .iter()
            .filter(move |item| selected.contains(&item.id))
    }

    pub fn selected_paths(&self, selected: &[u64]) -> Vec<PathBuf> {
        self.selected_entries(selected)
            .map(|item| item.path.clone())
            .collect()
    }

    /// Move each selected block by one position, without changing selected or
    /// unselected relative order. No capture is copied, removed or re-encoded.
    pub fn move_selection(&mut self, selected: &[u64], earlier: bool) -> bool {
        let moved =
            crate::selection_order::move_blocks(&mut self.items, selected, earlier, |item| item.id);
        if moved {
            self.touch();
        }
        moved
    }
    pub fn clear(&mut self) {
        if !self.items.is_empty() {
            self.items.clear();
            self.touch();
        }
    }
    pub fn finish_session(&mut self) {
        if self.session {
            self.session = false;
            self.touch();
        }
    }
    pub fn toggle_session(&mut self) {
        if self.session {
            self.finish_session();
        } else {
            self.clear();
            self.session = true;
            self.touch();
        }
    }
    pub fn complete(&mut self, capture: Capture, append: bool) {
        if !append && !self.session {
            self.clear();
        }
        self.items.push(capture);
        self.touch();
    }

    /// Incorpora al lote una captura ya existente (por ejemplo, una copia de
    /// historial restaurada con [`Store::import_png`]) **sin** renombrarla,
    /// moverla, recodificarla ni cambiar su id, fecha, dimensiones o ruta.
    ///
    /// `append` sigue exactamente la semántica de [`Self::complete`]:
    /// `append == false` fuera de una sesión vacía primero el lote; dentro de
    /// una sesión el lote se conserva. La captura se coloca al final, que es el
    /// orden visible que gobierna [`Self::paths`] y
    /// [`Self::selected_paths`]; la captura de adquisición más reciente sigue
    /// siendo la de id mayor ([`Self::last`]), no la adoptada.
    ///
    /// Devuelve `false` sin tocar el lote si ya existe una entrada con el mismo
    /// id (no se duplican ids estables), y `true` si se incorporó.
    pub fn adopt(&mut self, capture: Capture, append: bool) -> bool {
        if self.items.iter().any(|item| item.id == capture.id) {
            return false;
        }
        if !append && !self.session {
            self.clear();
        }
        self.items.push(capture);
        self.touch();
        true
    }

    /// Retira del lote solo las capturas con esos IDs. Conserva el orden
    /// relativo de las demás, la sesión y todos los metadatos; los IDs
    /// desconocidos se ignoran y una lista vacía no hace nada.
    ///
    /// No borra ni toca ningún PNG: la galería deja de listarlo, pero el
    /// archivo sigue donde estaba. Devuelve cuántas entradas se retiraron.
    pub fn remove_ids(&mut self, ids: &[u64]) -> usize {
        if ids.is_empty() {
            return 0;
        }
        let ids: std::collections::HashSet<_> = ids.iter().copied().collect();
        let before = self.items.len();
        self.items.retain(|item| !ids.contains(&item.id));
        let removed = before - self.items.len();
        if removed > 0 {
            self.touch();
        }
        removed
    }
}

pub struct Store {
    dir: PathBuf,
    serial: u64,
}

/// Carpeta del lote activo dentro de los datos del usuario: en Windows
/// `%LOCALAPPDATA%\Capturador\Clipboard` (idéntico a antes) y en Linux
/// `$XDG_DATA_HOME/Capturador/Clipboard` o
/// `~/.local/share/Capturador/Clipboard`.
fn clipboard_root(dirs: &platform_paths::XdgDirs) -> Result<PathBuf, String> {
    let data = dirs
        .data
        .as_ref()
        .ok_or("No hay un directorio de datos del usuario")?;
    Ok(data.join("Capturador").join("Clipboard"))
}

impl Store {
    pub fn new() -> Result<Self, String> {
        let root = clipboard_root(&platform_paths::XdgDirs::from_env())?;
        Self::under(&root).map_err(|e| format!("No se pudo crear el almacén: {e}"))
    }

    /// Almacén en una raíz explícita, solo para pruebas de otros módulos.
    #[cfg(test)]
    pub(crate) fn at(root: &Path) -> io::Result<Self> {
        Self::under(root)
    }

    fn under(root: &Path) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        let start = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let pid = std::process::id();
        for n in 0..1000 {
            let dir = root.join(format!("{start}-{pid}-{n}"));
            match fs::create_dir(&dir) {
                Ok(()) => return Ok(Self { dir, serial: 0 }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other("no se pudo reservar un directorio único"))
    }

    pub fn record<'a>(
        &mut self,
        width: u32,
        height: u32,
        rgba: impl Into<std::borrow::Cow<'a, [u8]>>,
    ) -> Result<Capture, String> {
        let rgba = rgba.into();
        let length = usize::try_from(u64::from(width) * u64::from(height))
            .ok()
            .and_then(|n| n.checked_mul(4));
        if width == 0 || height == 0 || length != Some(rgba.len()) {
            return Err("Dimensiones inválidas".into());
        }
        self.store_png((width, height), |writer| {
            crate::platform::capture::encode_pixels(writer, rgba, width, height)
        })
    }

    /// Copia **verbatim** un PNG ya existente al almacén del lote y devuelve
    /// una [`Capture`] nueva.
    ///
    /// Pensado para incorporar una copia del historial (o cualquier PNG
    /// explícitamente elegido) sin reescribir el original: los bytes se
    /// escriben tal cual, sin decodificar y re-codificar, en un archivo nuevo
    /// `Captura-<grupo>-<id:04>.png` del almacén creado con `create_new`
    /// (nunca sobrescribe; si el nombre estuviera ocupado —incluso por un
    /// directorio o un archivo bloqueado— se prueba el siguiente id). El
    /// archivo de origen, si existe, no se mueve, renombra, modifica ni borra:
    /// el destino de historial permanece intacto y este método solo **copia**.
    ///
    /// El id devuelto pertenece a esta copia del lote, no al id de historial.
    /// Se valida la firma, la cabecera IHDR, el CRC de cada chunk y el IEND
    /// final antes de escribir nada, con el mismo verificador estructural que
    /// usa el historial. Los píxeles **no** se decodifican: los bytes se copian
    /// verbatim y el raster solo haría falta para leer ancho/alto, que ya está
    /// en la cabecera. Un PNG con el contenedor íntegro pero el flujo zlib
    /// dañado se acepta aquí y fallará al consumirlo.
    pub fn import_png(&mut self, bytes: &[u8]) -> Result<Capture, String> {
        let header = crate::png::parse_png_header(bytes)
            .map_err(|error| format!("PNG inválido: {error}"))?;
        crate::png::verify_png_container(bytes)
            .map_err(|error| format!("PNG inválido: {error}"))?;
        let (width, height) = (header.width, header.height);
        self.store_png((width, height), |writer| {
            writer.write_all(bytes).map_err(|error| error.to_string())
        })
    }

    /// Incorpora al almacén una imagen **ya decodificada** en memoria, sin
    /// volver a decodificar sus píxeles.
    ///
    /// Codifica el PNG una sola vez con el codificador compartido de capturas
    /// y reutiliza la reserva de nombre y la escritura sincronizada de
    /// [`Self::import_png`]. Se valida que las dimensiones sean no nulas y que
    /// el búfer RGBA mida exactamente `ancho * alto * 4`: una imagen inválida
    /// se rechaza antes de escribir nada.
    pub fn import_image(&mut self, image: &image::RgbaImage) -> Result<Capture, String> {
        self.record(image.width(), image.height(), image.as_raw())
    }

    /// Elimina del almacén el PNG de una captura que nunca llegó al lote
    /// (por ejemplo, un resultado de combinar descartado por obsoleto).
    ///
    /// Solo borra rutas **dentro de este almacén**: un archivo del usuario,
    /// de otra sesión o ya adoptado por el lote no se toca desde aquí (el
    /// llamador comprueba además que el lote no lo referencie). Un archivo
    /// que ya no existe cuenta como descartado. Devuelve `true` si el PNG ya
    /// no está.
    pub fn discard(&self, capture: &Capture) -> bool {
        if !capture.path.starts_with(&self.dir) {
            return false;
        }
        match fs::remove_file(&capture.path) {
            Ok(()) => true,
            Err(error) if error.kind() == io::ErrorKind::NotFound => true,
            Err(_) => false,
        }
    }

    /// Reserva el siguiente nombre libre del almacén y escribe en él el PNG
    /// que produce `write`, con `create_new` (nunca sobrescribe) y `sync_all`
    /// antes de publicar la ruta. Si la escritura falla se borra solo la copia
    /// parcial creada aquí.
    fn store_png(
        &mut self,
        dimensions: (u32, u32),
        write: impl FnOnce(&mut BufWriter<fs::File>) -> Result<(), String>,
    ) -> Result<Capture, String> {
        let created = SystemTime::now();
        let group = self.dir.file_name().unwrap_or_default().to_string_lossy();
        let mut id = self
            .serial
            .checked_add(1)
            .ok_or("Se agotaron los IDs de captura")?;
        let path = loop {
            let candidate = self.dir.join(format!("Captura-{group}-{id:04}.png"));
            match OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&candidate)
            {
                Ok(file) => {
                    let mut writer = BufWriter::new(file);
                    let saved = write(&mut writer)
                        .and_then(|()| writer.flush().map_err(|error| error.to_string()))
                        // Los bytes deben estar en disco,
                        // no solo en la caché del sistema, antes de publicar
                        // la ruta.
                        .and_then(|()| {
                            writer
                                .get_ref()
                                .sync_all()
                                .map_err(|error| error.to_string())
                        });
                    drop(writer);
                    if let Err(error) = saved {
                        // Solo se borra la copia parcial creada por esta llamada.
                        let _ = fs::remove_file(&candidate);
                        return Err(format!("No se pudo escribir el PNG: {error}"));
                    }
                    break candidate;
                }
                Err(error) if error_is_occupied(&error, &candidate) => {
                    id = id.checked_add(1).ok_or("Se agotaron los IDs de captura")?;
                }
                Err(error) => return Err(error.to_string()),
            }
        };
        self.serial = id;
        Ok(Capture {
            id,
            created,
            dimensions,
            path,
        })
    }
}

/// Only *adds* a `.png` extension when the chosen name does not already end in
/// one (case-insensitively, so `Captura.PNG` is kept verbatim). The previous
/// behaviour called `set_extension("png")`, which silently replaced whatever
/// extension the caller had chosen (`foto.jpg` became `foto.png`).
fn add_png_extension(target: &Path) -> Result<PathBuf, String> {
    let has_png = target
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
    if has_png {
        return Ok(target.to_owned());
    }
    let mut name = target
        .file_name()
        .ok_or("Nombre de archivo inválido")?
        .to_os_string();
    name.push(".png");
    Ok(target.with_file_name(name))
}

/// `true` when *anything* already answers to this name: a regular file, a
/// directory, a device name, a junction, or a dangling link. `create_new`
/// alone only reports `AlreadyExists` for the regular-file case.
fn is_occupied(path: &Path) -> bool {
    // `symlink_metadata` also reports dangling reparse points, which
    // `Path::exists` hides.
    fs::symlink_metadata(path).is_ok() || path.exists()
}

/// `true` when a failed `create_new` means the name is taken (so the next
/// ` (n)` candidate should be tried) rather than a genuine write failure.
fn error_is_occupied(error: &io::Error, path: &Path) -> bool {
    match error.kind() {
        io::ErrorKind::AlreadyExists => true,
        // Opening a directory or a device with `create_new` fails with access
        // denied; an exclusively locked file may fail before we can even stat
        // it (`ERROR_SHARING_VIOLATION` / `ERROR_LOCK_VIOLATION`).
        io::ErrorKind::PermissionDenied => path.exists(),
        _ => matches!(error.raw_os_error(), Some(32 | 33)) || path.exists(),
    }
}

/// Name of the `attempt`-th candidate when the plain name is already taken.
///
/// `attempt == 0` returns `name` unchanged; later attempts return
/// `stem (n).png` with the counter inserted before the final extension
/// (`foto.jpg` → `foto.jpg (1).png`), so the first suffix is always ` (1)`.
/// This is the single collision-numbering rule of the app: `save_flow`
/// reuses it instead of keeping its own.
pub(crate) fn collision_name(name: &OsStr, attempt: u32) -> OsString {
    if attempt == 0 {
        return name.to_os_string();
    }
    let stem = Path::new(name).file_stem().unwrap_or(name);
    let mut candidate = stem.to_os_string();
    candidate.push(format!(" ({attempt}).png"));
    candidate
}

/// Copies the HDR original of a capture that was just saved. Never overwrites;
/// a failed copy leaves no partial file.
fn copy_hdr_original(source: &Path, target: &Path) -> io::Result<()> {
    let mut input = fs::File::open(source)?;
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)?;
    let result = io::copy(&mut input, &mut output).and_then(|_| output.sync_all());
    drop(output);
    if result.is_err() {
        let _ = fs::remove_file(target);
    }
    result
}

/// Copy `source` next to `target` without ever overwriting an existing entry.
///
/// Only a `.png` extension is *added* (case-insensitively) when the chosen name
/// lacks one; an existing extension is never replaced. If the name is already
/// taken — by a file, a directory, a device name or a busy/locked entry — the
/// copy is written as `name (1).png`, `name (2).png`, ... The copy is flushed
/// and `sync_all`-ed before the destination path is returned, so a returned
/// path never names a file whose bytes are still only in the OS cache.
///
/// A capture with an HDR original (`.jxr` next to `source`) is saved as a pair
/// under the same name.
pub fn save_one(source: &Path, target: &Path) -> Result<PathBuf, String> {
    let target = add_png_extension(target)?;
    let name = target.file_name().ok_or("Nombre de archivo inválido")?;
    let mut input =
        BufReader::new(fs::File::open(source).map_err(|e| format!("{}: {e}", source.display()))?);
    let hdr = Some(crate::platform::capture::hdr_original_path(source)).filter(|p| p.is_file());
    for n in 0..10_000 {
        let path = target.with_file_name(collision_name(name, n));
        let hdr_path = crate::platform::capture::hdr_original_path(&path);
        // The pair keeps one name, so both must be free.
        if is_occupied(&path) || (hdr.is_some() && is_occupied(&hdr_path)) {
            continue;
        }
        let mut output = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(e) if error_is_occupied(&e, &path) => continue,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let result = io::copy(&mut input, &mut output)
            .and_then(|_| output.flush())
            // `flush` only pushes bytes to the OS cache. Persist them before
            // reporting success so an interrupted write cannot leave a
            // definitively named, truncated PNG that looks successful.
            .and_then(|()| output.sync_all());
        drop(output);
        if let Err(e) = result {
            let cleanup = fs::remove_file(&path).err();
            return Err(format!(
                "{}: {e}{}",
                path.display(),
                cleanup
                    .map(|e| format!(" (no se pudo borrar el archivo parcial: {e})"))
                    .unwrap_or_default()
            ));
        }
        if let Some(hdr) = &hdr {
            copy_hdr_original(hdr, &hdr_path).map_err(|e| {
                format!(
                    "{}: {e} (el PNG sí se guardó en {})",
                    hdr_path.display(),
                    path.display()
                )
            })?;
        }
        return Ok(path);
    }
    Err(format!("No hay nombre libre para {}", target.display()))
}

/// Exact outcome of a multi-file save: which copies exist and how many failed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveManyReport {
    /// Destination paths actually written and synced, in source order.
    pub saved: Vec<PathBuf>,
    /// Number of sources that could not be copied.
    pub failed: usize,
    /// First failure message (it includes the failing destination path).
    pub error: Option<String>,
}

impl SaveManyReport {
    /// Total number of sources handled, saved plus failed.
    pub fn attempted(&self) -> usize {
        self.saved.len() + self.failed
    }
    /// `true` only when every source was copied.
    pub fn is_complete(&self) -> bool {
        self.failed == 0
    }
}

/// Copy every source into `directory`, continuing after failures, and report
/// exactly what exists on disk afterwards. Nothing is overwritten: collisions
/// (including names occupied by a directory or a busy file) are suffixed.
pub fn save_many_report(sources: &[PathBuf], directory: &Path) -> SaveManyReport {
    let mut report = SaveManyReport::default();
    for source in sources {
        let Some(name) = source.file_name() else {
            report.failed += 1;
            report.error.get_or_insert_with(|| {
                format!("{}: captura sin nombre de archivo", source.display())
            });
            continue;
        };
        match save_one(source, &directory.join(name)) {
            Ok(saved) => report.saved.push(saved),
            Err(e) => {
                report.failed += 1;
                report.error.get_or_insert(e);
            }
        }
    }
    report
}

/// Backwards-compatible wrapper over [`save_many_report`]. On failure the error
/// message states how many copies were actually written, and never calls a
/// zero-copy failure a "partial" save.
pub fn save_many(sources: &[PathBuf], directory: &Path) -> Result<Vec<PathBuf>, String> {
    let SaveManyReport {
        saved,
        failed,
        error,
    } = save_many_report(sources, directory);
    let Some(error) = error else {
        return Ok(saved);
    };
    let attempted = saved.len() + failed;
    let message = if saved.is_empty() {
        format!(
            "No se guardó ningún PNG de {attempted} en {}. {error}",
            directory.display()
        )
    } else {
        format!(
            "Guardado parcial: {}/{} PNG en {}. {error}",
            saved.len(),
            attempted,
            directory.display()
        )
    };
    Err(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64) -> Capture {
        Capture {
            id,
            created: UNIX_EPOCH,
            dimensions: (1, 1),
            path: format!("{id}.png").into(),
        }
    }

    /// PNG RGBA codificado en memoria, para no depender de archivos externos.
    fn png_bytes(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
        use image::{ExtendedColorType, ImageEncoder};
        let mut out = Vec::new();
        image::codecs::png::PngEncoder::new(&mut out)
            .write_image(rgba, width, height, ExtendedColorType::Rgba8)
            .unwrap();
        out
    }

    /// Unique scratch directory under `%TEMP%\opencode` (or `%TEMP%`).
    fn scratch(tag: &str) -> PathBuf {
        let temp = std::env::temp_dir();
        let preferred = temp.join("opencode");
        let base = if preferred.is_dir() { preferred } else { temp };
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = base.join(format!(
            "capturador-batch-test-{}-{unique}-{tag}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn saving_keeps_the_hdr_original_paired_with_its_png() {
        let root = scratch("hdr-pair");
        let source = root.join("Captura-0001.png");
        fs::write(&source, b"png").unwrap();
        let destination = root.join("destino");
        fs::create_dir(&destination).unwrap();

        // Sin original solo se copia el PNG.
        let saved = save_one(&source, &destination.join("a")).unwrap();
        assert!(!saved.with_extension("jxr").exists());

        // Con original se copian los dos con el mismo nombre.
        fs::write(source.with_extension("jxr"), b"hdr").unwrap();
        let saved = save_one(&source, &destination.join("b.png")).unwrap();
        assert_eq!(fs::read(saved.with_extension("jxr")).unwrap(), b"hdr");

        // Un `.jxr` ajeno con ese nombre no se pisa: la pareja toma otro.
        fs::write(destination.join("c.jxr"), b"ajeno").unwrap();
        let saved = save_one(&source, &destination.join("c.png")).unwrap();
        assert_eq!(saved, destination.join("c (1).png"));
        assert_eq!(fs::read(destination.join("c (1).jxr")).unwrap(), b"hdr");
        assert_eq!(fs::read(destination.join("c.jxr")).unwrap(), b"ajeno");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn clipboard_root_pins_windows_and_linux_data_dirs() {
        let windows = platform_paths::XdgDirs::from_host_lookup(
            platform_paths::HostFlavor::Windows,
            |name| match name {
                "LOCALAPPDATA" => Some(r"C:\Users\Ana\AppData\Local".into()),
                _ => None,
            },
        );
        assert_eq!(
            clipboard_root(&windows).unwrap(),
            Path::new(r"C:\Users\Ana\AppData\Local")
                .join("Capturador")
                .join("Clipboard")
        );

        let linux =
            platform_paths::XdgDirs::from_host_lookup(platform_paths::HostFlavor::Xdg, |name| {
                match name {
                    "HOME" => Some("/home/ana".into()),
                    _ => None,
                }
            });
        assert_eq!(
            clipboard_root(&linux).unwrap(),
            Path::new("/home/ana/.local/share")
                .join("Capturador")
                .join("Clipboard")
        );

        assert!(clipboard_root(&platform_paths::XdgDirs::default()).is_err());
    }

    #[test]
    fn selection_is_ordered_and_reordering_preserves_both_relative_orders() {
        let mut batch = Batch::default();
        for id in 1..=6 {
            batch.complete(item(id), true);
        }
        let selection = [5, 2, 3, 5, 900];
        assert_eq!(
            batch.selected_paths(&selection),
            [2, 3, 5].map(|id| item(id).path)
        );
        assert!(batch.move_selection(&selection, true));
        assert_eq!(
            batch.entries().map(|item| item.id).collect::<Vec<_>>(),
            [2, 3, 1, 5, 4, 6]
        );
        assert!(batch.move_selection(&selection, false));
        assert_eq!(
            batch.entries().map(|item| item.id).collect::<Vec<_>>(),
            [1, 2, 3, 4, 5, 6]
        );
        assert!(!batch.move_selection(&[1, 2], true));
        assert!(!batch.move_selection(&[6], false));
        assert!(batch.move_selection(&[6], true));
        assert_eq!(batch.last().unwrap().id, 6);
    }

    #[test]
    fn replacement_append_and_session_are_explicit() {
        let mut batch = Batch::default();
        batch.complete(item(1), true);
        batch.complete(item(2), true);
        assert_eq!(
            batch.paths(),
            [PathBuf::from("1.png"), PathBuf::from("2.png")]
        );
        batch.complete(item(3), false);
        assert_eq!(batch.count(), 1);
        batch.toggle_session();
        assert!(batch.in_session());
        assert_eq!(batch.count(), 0);
        for id in 4..7 {
            batch.complete(item(id), false);
        }
        batch.finish_session();
        assert_eq!(
            batch.paths(),
            [
                PathBuf::from("4.png"),
                PathBuf::from("5.png"),
                PathBuf::from("6.png")
            ]
        );
        assert_eq!(batch.last().unwrap().id, 6);
        assert!(!batch.in_session());
    }

    #[test]
    fn png_roundtrip_and_no_overwrite() {
        let temp = std::env::temp_dir();
        let preferred = temp.join("opencode");
        let mut store = Store::under(if preferred.is_dir() {
            &preferred
        } else {
            &temp
        })
        .unwrap();
        let capture = store.record(2, 1, &[7, 0, 0, 255, 0, 7, 0, 255]).unwrap();
        assert_eq!(
            image::open(&capture.path).unwrap().to_rgba8().as_raw(),
            &[7, 0, 0, 255, 0, 7, 0, 255]
        );
        let target = store.dir.join("destino.png");
        fs::write(&target, b"previo").unwrap();
        let actual = save_one(&capture.path, &target).unwrap();
        assert_ne!(target, actual);
        assert_eq!(fs::read(&target).unwrap(), b"previo");
        assert_eq!(fs::read(&actual).unwrap(), fs::read(&capture.path).unwrap());
        fs::remove_dir_all(&store.dir).unwrap();
    }

    /// El PNG de `record` (codificador compartido con la captura) decodifica
    /// idéntico píxel a píxel, alfa incluido.
    #[test]
    fn record_png_decodes_pixel_identical() {
        let root = scratch("record-identical");
        let mut store = Store::under(&root).unwrap();
        let rgba = [
            10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 255,
        ];
        let capture = store.record(2, 2, &rgba).unwrap();
        assert_eq!(
            image::open(&capture.path).unwrap().to_rgba8().as_raw(),
            &rgba
        );
        fs::remove_dir_all(&root).unwrap();
    }

    /// La transparencia real conserva RGBA8 y sus valores exactos (0 y 128);
    /// con todos los píxeles opacos se escribe RGB8, sin un alfa 255 inútil.
    #[test]
    fn record_keeps_rgba_when_translucent_and_drops_the_opaque_alpha() {
        let root = scratch("record-alpha");
        let mut store = Store::under(&root).unwrap();

        let translucent = [1, 2, 3, 0, 4, 5, 6, 128];
        let capture = store.record(2, 1, &translucent).unwrap();
        let decoded = image::open(&capture.path).unwrap();
        assert_eq!(decoded.color(), image::ColorType::Rgba8);
        assert_eq!(decoded.to_rgba8().as_raw(), &translucent);

        let opaque = [7, 8, 9, 255, 10, 11, 12, 255];
        let capture = store.record(2, 1, &opaque).unwrap();
        let decoded = image::open(&capture.path).unwrap();
        assert_eq!(decoded.color(), image::ColorType::Rgb8);
        assert_eq!(decoded.to_rgba8().as_raw(), &opaque);

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn save_batch_preserves_existing_file_and_reports_partial_result() {
        let temp = std::env::temp_dir();
        let preferred = temp.join("opencode");
        let mut store = Store::under(if preferred.is_dir() {
            &preferred
        } else {
            &temp
        })
        .unwrap();
        let a = store.record(1, 1, &[1, 2, 3, 255]).unwrap();
        let b = store.record(1, 1, &[4, 5, 6, 255]).unwrap();
        let destination = store.dir.join("destino");
        fs::create_dir(&destination).unwrap();
        let conflict = destination.join(a.path.file_name().unwrap());
        fs::write(&conflict, b"previo").unwrap();

        let saved = save_many(&[a.path.clone(), b.path.clone()], &destination).unwrap();
        assert_eq!(saved.len(), 2);
        assert_ne!(saved[0], conflict);
        assert_eq!(fs::read(conflict).unwrap(), b"previo");
        assert_eq!(fs::read(&saved[0]).unwrap(), fs::read(&a.path).unwrap());

        let missing = store.dir.join("inexistente.png");
        assert!(
            save_many(&[b.path, missing], &destination)
                .unwrap_err()
                .contains("1/2")
        );
        fs::remove_dir_all(&store.dir).unwrap();
    }

    #[test]
    fn save_one_adds_the_png_extension_instead_of_replacing_it() {
        let root = scratch("extension");
        let source = root.join("origen.png");
        fs::write(&source, b"datos").unwrap();

        // No extension: `.png` is appended.
        assert_eq!(
            save_one(&source, &root.join("foto")).unwrap(),
            root.join("foto.png")
        );
        // Existing `.png` in any case is kept verbatim, not rewritten.
        assert_eq!(
            save_one(&source, &root.join("Captura.PNG")).unwrap(),
            root.join("Captura.PNG")
        );
        assert!(root.join("Captura.PNG").is_file());
        // A different chosen extension is preserved and `.png` is appended.
        assert_eq!(
            save_one(&source, &root.join("foto.jpg")).unwrap(),
            root.join("foto.jpg.png")
        );
        assert!(root.join("foto.jpg.png").is_file());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn occupied_names_are_suffixed_even_when_no_regular_file_exists() {
        let root = scratch("occupied");
        let source = root.join("origen.png");
        fs::write(&source, b"datos").unwrap();
        let destination = root.join("destino");
        fs::create_dir(&destination).unwrap();
        // The plain name is taken by a directory: `create_new` reports access
        // denied, not `AlreadyExists`.
        fs::create_dir(destination.join("Captura.PNG")).unwrap();
        // The first suffix is taken by a regular file.
        fs::write(destination.join("Captura (1).png"), b"previo").unwrap();

        let saved = save_one(&source, &destination.join("Captura.PNG")).unwrap();
        assert_eq!(saved.file_name().unwrap(), "Captura (2).png");
        assert!(destination.join("Captura.PNG").is_dir());
        assert_eq!(
            fs::read(destination.join("Captura (1).png")).unwrap(),
            b"previo"
        );
        assert_eq!(fs::read(&saved).unwrap(), b"datos");
        fs::remove_dir_all(&root).unwrap();
    }

    /// La numeración de colisiones es única en toda la app y empieza en
    /// ` (1)`: repetir el guardado nunca pisa el archivo anterior.
    #[test]
    fn first_collision_suffix_is_one_and_the_original_is_never_overwritten() {
        let root = scratch("first-suffix");
        let source = root.join("origen.png");
        fs::write(&source, b"nuevo").unwrap();
        let target = root.join("Captura.png");
        fs::write(&target, b"previo").unwrap();

        let first = save_one(&source, &target).unwrap();
        assert_eq!(first.file_name().unwrap(), "Captura (1).png");
        assert_eq!(fs::read(&target).unwrap(), b"previo");
        assert_eq!(fs::read(&first).unwrap(), b"nuevo");

        let second = save_one(&source, &target).unwrap();
        assert_eq!(second.file_name().unwrap(), "Captura (2).png");
        assert_eq!(fs::read(&target).unwrap(), b"previo");
        assert_eq!(fs::read(first).unwrap(), b"nuevo");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn save_many_report_reports_exact_progress_and_keeps_saved_paths() {
        let root = scratch("report");
        let source = root.join("uno.png");
        fs::write(&source, b"uno").unwrap();
        let destination = root.join("destino");
        fs::create_dir(&destination).unwrap();
        let missing = root.join("no-existe.png");

        // A failure must not discard the copy that did succeed, and the report
        // must keep it even when the failure comes first.
        let report = save_many_report(&[missing.clone(), source.clone()], &destination);
        assert_eq!(report.saved, vec![destination.join("uno.png")]);
        assert_eq!(report.failed, 1);
        assert_eq!(report.attempted(), 2);
        assert!(!report.is_complete());
        assert!(report.error.unwrap().contains("no-existe.png"));
        assert!(!destination.join("no-existe.png").exists());

        // Zero copies written: the wrapper must not claim a partial save.
        let error = save_many(std::slice::from_ref(&missing), &destination).unwrap_err();
        assert!(!error.contains("Guardado parcial"), "{error}");
        assert!(error.contains("ningún PNG de 1"), "{error}");

        // Exact counts when something did get written.
        let error = save_many(&[missing, source], &destination).unwrap_err();
        assert!(error.contains("Guardado parcial: 1/2"), "{error}");
        fs::remove_dir_all(&root).unwrap();
    }

    /// `Store::import_png` copia bytes ya verificados (p. ej. una copia del
    /// historial) sin reescribir el original, sin re-codificar y sin compartir
    /// ruta ni id con la fuente.
    #[test]
    fn import_png_copies_bytes_verbatim_and_keeps_the_source_intact() {
        let root = scratch("import");
        let mut store = Store::under(&root).unwrap();
        let source = store.record(2, 1, &[1, 2, 3, 255, 4, 5, 6, 255]).unwrap();
        let source_bytes = fs::read(&source.path).unwrap();

        let imported = store.import_png(&source_bytes).unwrap();
        assert_ne!(imported.path, source.path);
        assert_eq!(imported.id, source.id + 1);
        assert_eq!(imported.dimensions, (2, 1));
        assert_eq!(fs::read(&imported.path).unwrap(), source_bytes);
        // El original del lote (o la copia de historial) no se toca.
        assert_eq!(fs::read(&source.path).unwrap(), source_bytes);

        // Un segundo import crea otra copia con otro id y otro archivo.
        let second = store.import_png(&source_bytes).unwrap();
        assert_eq!(second.id, imported.id + 1);
        assert_ne!(second.path, imported.path);
        assert_eq!(fs::read(&second.path).unwrap(), source_bytes);

        // Bytes que no son un PNG se rechazan antes de escribir nada.
        assert!(store.import_png(b"no soy un png").is_err());
        assert!(store.import_png(b"\x89PNG\r\n\x1a\n").is_err());
        let files = fs::read_dir(&store.dir).unwrap().count();
        assert_eq!(files, 3); // source + dos importados, sin residuos
        fs::remove_dir_all(&root).unwrap();
    }

    /// La importación valida el contenedor sin decodificar píxeles: un IDAT
    /// con el CRC roto se rechaza, y un IDAT con CRC correcto pero zlib dañado
    /// se acepta (el fallo se difiere al consumidor), igual que en el historial.
    #[test]
    fn import_png_validates_the_container_without_decoding_pixels() {
        let root = scratch("import-header");
        let mut store = Store::under(&root).unwrap();
        let mut bytes = png_bytes(2, 3, &[9; 24]);
        let idat = bytes
            .windows(4)
            .position(|window| window == b"IDAT")
            .expect("chunk IDAT");
        bytes[idat + 4] ^= 0xFF; // cabecera zlib inválida, CRC del chunk obsoleto
        assert!(store.import_png(&bytes).is_err(), "CRC de IDAT inválido");

        // Recalcula el CRC del chunk: contenedor íntegro, flujo zlib dañado.
        let data_len = u32::from_be_bytes(bytes[idat - 4..idat].try_into().unwrap()) as usize;
        let crc_offset = idat + 4 + data_len;
        let crc = crate::png::crc32(&bytes[idat..crc_offset]);
        bytes[crc_offset..crc_offset + 4].copy_from_slice(&crc.to_be_bytes());
        assert!(
            image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).is_err(),
            "el PNG corrupto no decodifica entero"
        );

        let imported = store.import_png(&bytes).unwrap();
        assert_eq!(imported.dimensions, (2, 3));
        assert_eq!(fs::read(&imported.path).unwrap(), bytes);
        fs::remove_dir_all(&root).unwrap();
    }

    /// El nombre que tocaría por serial está ocupado: `create_new` obliga a
    /// saltar de id y el archivo preexistente queda intacto.
    #[test]
    fn import_png_never_overwrites_an_occupied_store_name() {
        let root = scratch("import-occupied");
        let mut store = Store::under(&root).unwrap();
        store.record(1, 1, &[9, 0, 0, 255]).unwrap();
        let group = store
            .dir
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let occupied = store.dir.join(format!("Captura-{group}-0002.png"));
        fs::write(&occupied, b"ajeno").unwrap();

        let imported = store.import_png(&png_bytes(1, 1, &[7, 7, 7, 255])).unwrap();
        assert_eq!(imported.id, 3);
        assert_eq!(
            imported.path.file_name().unwrap().to_string_lossy(),
            format!("Captura-{group}-0003.png")
        );
        assert_eq!(fs::read(&occupied).unwrap(), b"ajeno");
        assert_eq!(
            image::open(&imported.path).unwrap().to_rgba8().as_raw(),
            &[7, 7, 7, 255]
        );

        // Un directorio con el nombre esperado tampoco se toca ni se usa.
        let directory_name = store.dir.join(format!("Captura-{group}-0004.png"));
        fs::create_dir(&directory_name).unwrap();
        let next = store.import_png(&png_bytes(1, 1, &[8, 8, 8, 255])).unwrap();
        assert_eq!(next.id, 5);
        assert!(directory_name.is_dir());
        fs::remove_dir_all(&root).unwrap();
    }

    /// `adopt` conserva id, fecha, dimensiones y ruta, coloca al final (orden
    /// visible) y respeta la semántica de append/sesión sin duplicar ids.
    #[test]
    fn adopt_preserves_capture_metadata_and_visible_order() {
        let root = scratch("adopt");
        let mut store = Store::under(&root).unwrap();
        let a = store.import_png(&png_bytes(1, 1, &[1, 0, 0, 255])).unwrap();
        let b = store.import_png(&png_bytes(1, 1, &[2, 0, 0, 255])).unwrap();
        let c = store.import_png(&png_bytes(1, 1, &[3, 0, 0, 255])).unwrap();

        let mut batch = Batch::default();
        assert!(batch.adopt(a.clone(), true));
        assert!(batch.adopt(b.clone(), true));
        assert_eq!(batch.paths(), vec![a.path.clone(), b.path.clone()]);
        // El id del lote se conserva tal cual; no se renumera ni duplica.
        assert!(!batch.adopt(a.clone(), true));
        assert_eq!(batch.count(), 2);
        let adopted = batch.entries().next().unwrap();
        assert_eq!(
            (
                adopted.id,
                adopted.created,
                adopted.dimensions,
                &adopted.path
            ),
            (a.id, a.created, a.dimensions, &a.path)
        );
        // Sin sesión, append=false reemplaza; con sesión, acumula.
        assert!(batch.adopt(c.clone(), false));
        assert_eq!(batch.paths(), vec![c.path.clone()]);
        batch.toggle_session(); // inicia sesión y vacía el lote
        assert!(batch.adopt(a.clone(), false));
        assert!(batch.adopt(b.clone(), false));
        assert_eq!(batch.paths(), vec![a.path.clone(), b.path.clone()]);
        // `last` sigue siendo la captura de id mayor, no la última adoptada.
        assert_eq!(batch.last().map(|item| item.id), Some(b.id));
        batch.finish_session();
        fs::remove_dir_all(&root).unwrap();
    }

    fn batch_with_ids(ids: &[u64]) -> Batch {
        let mut batch = Batch::default();
        batch.toggle_session();
        for &id in ids {
            batch.complete(
                Capture {
                    id,
                    created: std::time::UNIX_EPOCH + std::time::Duration::from_secs(id),
                    dimensions: (id as u32, id as u32 + 1),
                    path: PathBuf::from(format!("Captura-{id}.png")),
                },
                true,
            );
        }
        batch
    }

    #[test]
    fn remove_ids_takes_only_requested_entries_and_keeps_visible_order() {
        let mut batch = batch_with_ids(&[10, 20, 30, 40, 50]);
        assert_eq!(batch.remove_ids(&[20, 40]), 2);
        assert_eq!(
            batch
                .entries()
                .map(|capture| capture.id)
                .collect::<Vec<_>>(),
            [10, 30, 50]
        );
        assert_eq!(batch.count(), 3);
        // Los metadatos de las entradas conservadas no cambian.
        let kept = batch.entries().next().unwrap();
        assert_eq!(kept.path, PathBuf::from("Captura-10.png"));
        assert_eq!(kept.dimensions, (10, 11));
    }

    #[test]
    fn remove_ids_ignores_unknowns_without_duplicating_or_removing_others() {
        let mut batch = batch_with_ids(&[1, 2, 3]);
        assert_eq!(batch.remove_ids(&[99, 2, 99]), 1);
        assert_eq!(
            batch
                .entries()
                .map(|capture| capture.id)
                .collect::<Vec<_>>(),
            [1, 3]
        );
        assert_eq!(batch.remove_ids(&[99]), 0);
        assert_eq!(batch.count(), 2);
        // Un ID retirado no puede retirar dos veces ni resucitar duplicados.
        assert_eq!(batch.remove_ids(&[2]), 0);
        assert_eq!(batch.count(), 2);
    }

    #[test]
    fn remove_ids_empty_is_a_noop_and_keeps_session_and_last() {
        let mut batch = batch_with_ids(&[7, 8]);
        batch.complete(
            Capture {
                id: 9,
                created: std::time::UNIX_EPOCH,
                dimensions: (1, 1),
                path: PathBuf::from("Captura-9.png"),
            },
            true,
        );
        assert_eq!(batch.remove_ids(&[]), 0);
        assert!(batch.in_session());
        assert_eq!(batch.count(), 3);
        assert_eq!(batch.last().map(|capture| capture.id), Some(9));
    }

    #[test]
    fn remove_ids_can_empty_the_batch_without_ending_the_session() {
        let mut batch = batch_with_ids(&[4, 5]);
        assert_eq!(batch.remove_ids(&[5, 4]), 2);
        assert!(batch.count() == 0);
        assert!(batch.last().is_none());
        assert!(batch.in_session());
        // El lote sigue usable dentro de la misma sesión.
        batch.complete(
            Capture {
                id: 6,
                created: std::time::UNIX_EPOCH,
                dimensions: (2, 2),
                path: PathBuf::from("Captura-6.png"),
            },
            true,
        );
        assert_eq!(batch.count(), 1);
    }

    /// Un testigo de combinar caduca cuando el lote cambia o cuando arranca
    /// otra operación más nueva.
    #[test]
    fn combine_tickets_expire_on_batch_changes_and_newer_operations() {
        let mut batch = Batch::default();
        let first = batch.begin_combine();
        assert!(batch.combine_owns(first));
        assert!(batch.combine_is_current(first));

        batch.complete(item(1), true);
        assert!(batch.combine_owns(first), "la generación no cambió");
        assert!(!batch.combine_is_current(first), "el lote cambió");

        let second = batch.begin_combine();
        assert!(!batch.combine_owns(first), "otra operación tomó el relevo");
        assert!(batch.combine_owns(second));
        assert!(batch.combine_is_current(second));
    }

    /// `import_image` escribe la imagen ya decodificada sin volver a decodificar
    /// el PNG resultante y conserva los píxeles exactos.
    #[test]
    fn import_image_writes_the_decoded_pixels_once() {
        let root = scratch("import-image");
        let mut store = Store::under(&root).unwrap();
        let rgba = [10, 20, 30, 255, 40, 50, 60, 128];
        let image = image::RgbaImage::from_raw(2, 1, rgba.to_vec()).unwrap();

        let capture = store.import_image(&image).unwrap();
        assert_eq!(capture.id, 1);
        assert_eq!(capture.dimensions, (2, 1));
        let decoded = image::open(&capture.path).unwrap().to_rgba8();
        assert_eq!(decoded.as_raw(), &rgba);

        // El siguiente id sigue el serial del almacén, sin duplicados.
        let second = store.import_image(&image).unwrap();
        assert_eq!(second.id, 2);
        assert_ne!(second.path, capture.path);
        fs::remove_dir_all(&root).unwrap();
    }

    /// Una imagen inválida (dimensiones nulas) no escribe nada en el almacén.
    #[test]
    fn import_image_rejects_empty_images_without_writing() {
        let root = scratch("import-image-empty");
        let mut store = Store::under(&root).unwrap();
        let empty = image::RgbaImage::new(0, 0);
        assert!(store.import_image(&empty).is_err());
        assert_eq!(fs::read_dir(&store.dir).unwrap().count(), 0);
        fs::remove_dir_all(&root).unwrap();
    }

    /// `discard` solo borra PNG de este almacén: un archivo ajeno se conserva
    /// y un archivo ya ausente cuenta como descartado.
    #[test]
    fn discard_removes_only_this_stores_pngs() {
        let root = scratch("discard");
        let mut store = Store::under(&root).unwrap();
        let capture = store.record(1, 1, &[1, 2, 3, 255]).unwrap();
        assert!(capture.path.is_file());
        assert!(store.discard(&capture));
        assert!(!capture.path.exists());
        assert!(store.discard(&capture), "borrar dos veces no falla");

        let foreign = root.join("del-usuario.png");
        fs::write(&foreign, b"del usuario").unwrap();
        let outside = Capture {
            path: foreign.clone(),
            ..capture
        };
        assert!(
            !store.discard(&outside),
            "nunca toca archivos fuera del almacén"
        );
        assert_eq!(fs::read(&foreign).unwrap(), b"del usuario");
        fs::remove_dir_all(&root).unwrap();
    }

    /// Compara en el mismo entorno el camino anterior (codificar en memoria +
    /// `import_png`, que vuelve a decodificar) con el nuevo (`import_image`,
    /// que codifica una sola vez). Ejecutar con `--ignored --nocapture`.
    #[test]
    #[ignore = "benchmark de rendimiento; ejecutar con --ignored --nocapture"]
    fn perf_bench_import_paths_3840x4320() {
        let root = scratch("perf-import");
        let mut store = Store::under(&root).unwrap();
        let mut image = image::RgbaImage::new(3840, 4320);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            *pixel = image::Rgba([
                ((x * 7 + y * 3) % 251) as u8,
                ((x * 3 + y * 11) % 241) as u8,
                ((x * 13 + y * 5) % 239) as u8,
                255,
            ]);
        }

        let started = std::time::Instant::now();
        let mut bytes = Vec::new();
        crate::platform::capture::encode_capture_png(
            &mut bytes,
            image.as_raw(),
            image.width(),
            image.height(),
        )
        .unwrap();
        let old_capture = store.import_png(&bytes).unwrap();
        let old = started.elapsed();

        let started = std::time::Instant::now();
        let new_capture = store.import_image(&image).unwrap();
        let new = started.elapsed();

        println!(
            "[perf_bench] import store/antes (encode memoria + import_png): {:.1} ms",
            old.as_secs_f64() * 1000.0
        );
        println!(
            "[perf_bench] import store/después (import_image): {:.1} ms",
            new.as_secs_f64() * 1000.0
        );
        assert_eq!(old_capture.dimensions, (3840, 4320));
        assert_eq!(new_capture.dimensions, (3840, 4320));
        fs::remove_dir_all(&root).unwrap();
    }
}
