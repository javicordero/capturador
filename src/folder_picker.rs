//! Selector de carpetas propio de la app, sin diálogos nativos ni estado global.
//!
//! El modelo es puro: no abre ventanas, no pinta y no toca preferencias. Lista
//! directorios del sistema cuando se lo pide la vista y guarda la **ubicación de
//! navegación** actual; esa ubicación nunca es por sí sola un destino elegido.
//! El destino solo existe cuando la persona pulsa «Elegir esta carpeta», y el
//! anfitrión lo valida y lo persiste.
//!
//! # Reglas
//!
//! - Abrir parte de la carpeta del destino actual si existe; si no, de una
//!   carpeta de navegación razonable (perfil del usuario o directorio actual).
//!   Una ruta inicial ausente o inválida deja un aviso honesto y **no** inventa
//!   un destino.
//! - Solo se listan subcarpetas, ordenadas por nombre sin distinguir mayúsculas.
//!   Un error de lectura se conserva como texto visible; no se oculta ni se
//!   sustituye por una lista vacía silenciosa.
//! - Subir, cambiar de raíz/unidad, entrar y volver a abrir no escriben nada.
//! - Cancelar cierra y olvida el estado; elegir devuelve la carpeta actual y es
//!   el único punto que puede convertirse en destino.
//!
//! Las pruebas usan directorios temporales reales (solo lectura de nombres) y
//! no necesitan ventana ni escritorio.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Estado del selector de carpetas.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderPicker {
    open: bool,
    current: Option<PathBuf>,
    subfolders: Vec<PathBuf>,
    roots: Vec<PathBuf>,
    error: Option<String>,
    notice: Option<String>,
}

impl FolderPicker {
    /// Abre el selector en `start` si es una carpeta; si no, en una ubicación
    /// de navegación (nunca como destino). `start` ausente no es un error.
    pub fn open(&mut self, start: Option<&Path>) {
        self.open = true;
        self.error = None;
        self.notice = None;
        self.roots = root_paths();

        let mut fallback_notice = None;
        let current = match start {
            Some(path) if path.is_dir() => Some(path.to_path_buf()),
            Some(_) => {
                fallback_notice = Some(
                    "La carpeta guardada ya no está disponible; se abre otra ubicación.".into(),
                );
                navigation_start()
            }
            None => navigation_start(),
        };
        self.notice = fallback_notice;
        match current {
            Some(path) => self.navigate_to(path),
            None => {
                self.current = None;
                self.subfolders.clear();
                self.error = Some("No se encontró una carpeta para empezar a navegar.".into());
            }
        }
    }

    /// Cierra el selector y olvida su estado transitorio.
    pub fn close(&mut self) {
        *self = Self::default();
    }

    /// Si el selector está abierto.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Carpeta que se está mostrando (navegación, no destino).
    pub fn current(&self) -> Option<&Path> {
        self.current.as_deref()
    }

    /// Subcarpetas de [`Self::current`], ya ordenadas.
    pub fn subfolders(&self) -> &[PathBuf] {
        &self.subfolders
    }

    /// Raíces o unidades disponibles.
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// Error de lectura de la carpeta actual, si lo hubo.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Aviso al abrir (por ejemplo, la carpeta guardada ya no existe).
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// Carpeta padre de la actual, si la hay.
    pub fn parent(&self) -> Option<&Path> {
        self.current.as_deref().and_then(Path::parent)
    }

    /// Si se puede subir a la carpeta padre.
    pub fn can_up(&self) -> bool {
        self.parent().is_some()
    }

    /// Si la carpeta actual se puede elegir como destino.
    pub fn can_choose(&self) -> bool {
        self.current.as_deref().is_some_and(Path::is_dir)
    }

    /// Entra en la subcarpeta `index`. Un índice obsoleto no cambia nada.
    pub fn enter(&mut self, index: usize) {
        let Some(path) = self.subfolders.get(index).cloned() else {
            return;
        };
        if path.is_dir() {
            self.navigate_to(path);
        } else {
            self.error = Some("La carpeta dejó de estar disponible.".into());
        }
    }

    /// Sube a la carpeta padre si existe.
    pub fn up(&mut self) -> bool {
        let Some(parent) = self.parent().map(Path::to_path_buf) else {
            return false;
        };
        self.navigate_to(parent);
        true
    }

    /// Cambia a la raíz o unidad `index`. Un índice obsoleto no cambia nada.
    pub fn go_root(&mut self, index: usize) -> bool {
        let Some(root) = self.roots.get(index).cloned() else {
            return false;
        };
        self.navigate_to(root);
        true
    }

    /// Devuelve la carpeta actual para elegirla. No cierra ni persiste.
    pub fn choose(&self) -> Option<PathBuf> {
        if !self.open {
            return None;
        }
        self.current.as_ref().filter(|path| path.is_dir()).cloned()
    }

    fn navigate_to(&mut self, path: PathBuf) {
        self.current = Some(path);
        self.reload();
    }

    fn reload(&mut self) {
        self.error = None;
        self.subfolders.clear();
        let Some(current) = self.current.clone() else {
            return;
        };
        match read_subfolders(&current) {
            Ok(mut entries) => {
                entries.sort_by(|left, right| {
                    folder_name(left)
                        .to_lowercase()
                        .cmp(&folder_name(right).to_lowercase())
                        .then_with(|| folder_name(left).cmp(&folder_name(right)))
                });
                self.subfolders = entries;
            }
            Err(error) => {
                self.error = Some(format!("No se pudo leer la carpeta: {error}"));
            }
        }
    }
}

/// Nombre visible de una carpeta (último componente), o la ruta si no tiene.
pub fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

/// Lista las subcarpetas de `dir` sin ordenar.
pub fn read_subfolders(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            entries.push(entry.path());
        }
    }
    Ok(entries)
}

/// Raíces del sistema. La fachada de plataforma las enumera: unidades en
/// Windows y `/` fuera de él.
///
/// Mientras el backend Linux solo devuelve `/`, se añaden el hogar y los
/// montajes comunes que existan de verdad (nunca rutas inventadas). Cuando
/// `platform/linux/folder.rs` (otro worker) enumere los montajes, esta lista
/// se limita a sus resultados sin duplicados.
fn root_paths() -> Vec<PathBuf> {
    let base = crate::platform::logical_drives();
    let extras = if cfg!(windows) {
        Vec::new()
    } else {
        let mut extras: Vec<PathBuf> = home_dir().into_iter().collect();
        extras.extend(["/mnt", "/media", "/run/media"].map(PathBuf::from));
        extras
    };
    merge_existing_roots(base, extras, Path::is_dir)
}

/// Añade a `base` las `extras` que existan y no estén ya, en orden y sin
/// duplicados.
fn merge_existing_roots(
    base: Vec<PathBuf>,
    extras: impl IntoIterator<Item = PathBuf>,
    exists: impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    let mut roots = base;
    for extra in extras {
        if exists(&extra) && !roots.contains(&extra) {
            roots.push(extra);
        }
    }
    roots
}

/// Hogar del usuario: `USERPROFILE` en Windows y `HOME` en Linux, con el otro
/// como último recurso.
fn home_dir() -> Option<PathBuf> {
    home_dir_from(cfg!(windows), |name| std::env::var_os(name)).filter(|path| path.is_dir())
}

/// Elección pura de la variable del hogar según el host, probable en cualquier
/// sistema inyectando `windows` y el buscador.
fn home_dir_from(
    windows: bool,
    lookup: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    let names: [&str; 2] = if windows {
        ["USERPROFILE", "HOME"]
    } else {
        ["HOME", "USERPROFILE"]
    };
    names
        .iter()
        .find_map(|name| lookup(name))
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

/// Ubicación de navegación cuando no hay destino: hogar del usuario, luego el
/// directorio actual, luego la primera raíz. No se presenta como elegida.
fn navigation_start() -> Option<PathBuf> {
    if let Some(profile) = home_dir() {
        return Some(profile);
    }
    if let Ok(current) = std::env::current_dir()
        && current.is_dir()
    {
        return Some(current);
    }
    root_paths().into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn scratch(tag: &str) -> PathBuf {
        let temp = std::env::temp_dir();
        let preferred = temp.join("opencode");
        let base = if preferred.is_dir() { preferred } else { temp };
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = base.join(format!(
            "capturador-picker-test-{}-{unique}-{tag}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn lists_only_subfolders_in_case_insensitive_name_order() {
        let root = scratch("list");
        fs::create_dir(root.join("zeta")).unwrap();
        fs::create_dir(root.join("Alfa")).unwrap();
        fs::write(root.join("archivo.txt"), b"no es carpeta").unwrap();

        let mut picker = FolderPicker::default();
        picker.open(Some(&root));
        let names: Vec<String> = picker
            .subfolders()
            .iter()
            .map(|path| folder_name(path))
            .collect();
        assert_eq!(names, ["Alfa", "zeta"]);
        assert_eq!(picker.current(), Some(root.as_path()));
        assert!(picker.can_choose());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn enter_and_up_navigate_without_touching_a_destination() {
        let root = scratch("navigate");
        let child = root.join("hija");
        fs::create_dir(&child).unwrap();
        fs::create_dir(child.join("nieta")).unwrap();

        let mut picker = FolderPicker::default();
        picker.open(Some(&root));
        assert_eq!(picker.subfolders().len(), 1);
        assert_eq!(
            picker.choose(),
            Some(root.clone()),
            "la raíz aún no es destino"
        );

        picker.enter(0);
        assert_eq!(picker.current(), Some(child.as_path()));
        assert_eq!(picker.subfolders().len(), 1);
        assert_eq!(picker.choose(), Some(child.clone()));

        assert!(picker.up());
        assert_eq!(picker.current(), Some(root.as_path()));
        assert_eq!(picker.choose(), Some(root.clone()));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn go_root_changes_drive_and_root_has_no_parent() {
        let mut picker = FolderPicker::default();
        picker.open(None);
        assert!(!picker.roots().is_empty(), "sin raíces no se puede navegar");
        let first = picker.roots()[0].clone();
        assert!(picker.go_root(0));
        assert_eq!(picker.current(), Some(first.as_path()));
        assert!(first.is_absolute());
        assert!(!picker.can_up(), "una raíz no tiene padre navegable");
        assert!(
            picker.choose().is_some(),
            "una raíz existente se puede elegir"
        );
        assert!(!picker.go_root(usize::MAX), "un índice obsoleto no navega");
    }

    fn lookup_in<'a>(
        vars: &'a [(&'a str, &'a str)],
    ) -> impl Fn(&str) -> Option<std::ffi::OsString> + 'a {
        move |name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| std::ffi::OsString::from(value))
        }
    }

    #[test]
    fn home_lookup_prefers_userprofile_on_windows_and_home_on_linux() {
        let both = [("USERPROFILE", r"C:\Users\Ana"), ("HOME", "/home/ana")];
        assert_eq!(
            home_dir_from(true, lookup_in(&both)),
            Some(PathBuf::from(r"C:\Users\Ana"))
        );
        assert_eq!(
            home_dir_from(false, lookup_in(&both)),
            Some(PathBuf::from("/home/ana"))
        );
        assert_eq!(
            home_dir_from(true, lookup_in(&[("HOME", "/home/ana")])),
            Some(PathBuf::from("/home/ana")),
            "sin USERPROFILE se usa HOME"
        );
        assert_eq!(home_dir_from(false, lookup_in(&[])), None);
        assert_eq!(
            home_dir_from(true, lookup_in(&[("USERPROFILE", "")])),
            None,
            "una variable vacía no es un hogar"
        );
    }

    #[test]
    fn extra_roots_are_added_only_when_they_exist_and_are_new() {
        let root = scratch("roots");
        let existing = root.join("existing");
        fs::create_dir(&existing).unwrap();
        let missing = root.join("missing");
        let merged = merge_existing_roots(
            vec![root.clone()],
            [existing.clone(), missing, root.clone()],
            Path::is_dir,
        );
        assert_eq!(merged, vec![root.clone(), existing]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancel_clears_everything_and_choose_returns_none() {
        let root = scratch("cancel");
        let mut picker = FolderPicker::default();
        picker.open(Some(&root));
        assert!(picker.is_open());
        picker.close();
        assert!(!picker.is_open());
        assert_eq!(picker.current(), None);
        assert!(picker.subfolders().is_empty());
        assert!(picker.error().is_none());
        assert_eq!(picker.choose(), None);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_missing_start_folder_is_a_notice_not_an_invented_destination() {
        let root = scratch("missing");
        let missing = root.join("no existe");
        let mut picker = FolderPicker::default();
        picker.open(Some(&missing));
        assert!(picker.notice().is_some(), "el fallback debe ser honesto");
        assert_ne!(picker.current(), Some(missing.as_path()));
        assert!(picker.choose().is_some());
        assert!(picker.current().is_some_and(Path::is_dir));

        // Un error de lectura real no se convierte en una lista vacía muda.
        let mut unreadable = FolderPicker::default();
        unreadable.open(Some(&root));
        unreadable.current = Some(missing.clone());
        unreadable.reload();
        assert!(unreadable.error().is_some());
        fs::remove_dir_all(root).unwrap();
    }
}
