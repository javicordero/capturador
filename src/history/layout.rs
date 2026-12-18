//! Comprobaciones de rutas y enlaces, marcador y escritura atómica.

use std::{
    fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use super::error::HistoryError;
use super::{FORMAT_VERSION, History, MARKER_MAGIC};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(super) fn ensure_marker(marker_path: &Path, tmp_dir: &Path) -> Result<(), HistoryError> {
    check_not_reparse_point(marker_path)?;
    match fs::symlink_metadata(marker_path) {
        Ok(md) => {
            if !md.is_file() || has_reparse_point(&md) {
                return Err(HistoryError::UnsafePath {
                    path: marker_path.to_owned(),
                    reason: "marker is not a real regular file".into(),
                });
            }
            let contents =
                fs::read_to_string(marker_path).map_err(|e| HistoryError::io(marker_path, e))?;
            if contents.lines().next() != Some(format!("{MARKER_MAGIC} {FORMAT_VERSION}").as_str())
            {
                // Check whether this is a recognized future version before
                // reporting corruption; never overwrite unknown content.
                let first = contents.lines().next().unwrap_or_default();
                let mut parts = first.split_whitespace();
                if parts.next() == Some(MARKER_MAGIC)
                    && let Some(version) = parts.next()
                    && version.parse::<u32>().is_ok_and(|v| v != FORMAT_VERSION)
                {
                    return Err(HistoryError::UnsupportedVersion {
                        path: marker_path.to_owned(),
                        version: version.to_owned(),
                    });
                }
                return Err(HistoryError::Corrupt {
                    id: 0,
                    reason: format!("invalid or corrupt marker at {}", marker_path.display()),
                });
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            atomic_replace(
                tmp_dir,
                marker_path,
                format!("{MARKER_MAGIC} {FORMAT_VERSION}\n").as_bytes(),
            )?;
        }
        Err(error) => return Err(HistoryError::io(marker_path, error)),
    }
    Ok(())
}

pub(super) fn ensure_real_directory(path: &Path) -> Result<(), HistoryError> {
    check_not_reparse_point(path)?;
    if path.exists() && !path.is_dir() {
        return Err(HistoryError::UnsafePath {
            path: path.to_owned(),
            reason: "expected a directory".into(),
        });
    }
    fs::create_dir_all(path).map_err(|e| HistoryError::io(path, e))?;
    check_not_reparse_point(path)?;
    let md = fs::symlink_metadata(path).map_err(|e| HistoryError::io(path, e))?;
    if !md.is_dir() || has_reparse_point(&md) {
        return Err(HistoryError::UnsafePath {
            path: path.to_owned(),
            reason: "symlink, junction/reparse point, or non-directory".into(),
        });
    }
    Ok(())
}

pub(super) fn check_no_reparse_components(path: &Path) -> Result<(), HistoryError> {
    let absolute = normalize_absolute(path).map_err(|e| HistoryError::io(path, e))?;
    let mut current = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir | Component::ParentDir => continue,
            Component::Prefix(prefix) => {
                current.push(prefix.as_os_str());
                // A drive prefix is not a filesystem object until RootDir is
                // pushed. Checking `C:` would inspect CWD on C, not C:\.
                continue;
            }
            Component::RootDir => current.push(component.as_os_str()),
            Component::Normal(value) => current.push(value),
        }
        check_not_reparse_point(&current)?;
    }
    Ok(())
}

pub(super) fn check_not_reparse_point(path: &Path) -> Result<(), HistoryError> {
    match fs::symlink_metadata(path) {
        Ok(md) if has_reparse_point(&md) => Err(HistoryError::UnsafePath {
            path: path.to_owned(),
            reason: "symlink, junction/reparse point, or linked file".into(),
        }),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(HistoryError::io(path, error)),
    }
}

pub(super) fn has_reparse_point(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub(super) fn has_multiple_links(metadata: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        metadata.nlink() > 1
    }
    #[cfg(not(unix))]
    {
        let _ = metadata;
        false
    }
}

pub(super) fn read_regular_file(path: &Path) -> Result<Vec<u8>, HistoryError> {
    check_not_reparse_point(path)?;
    let md = fs::symlink_metadata(path).map_err(|e| HistoryError::io(path, e))?;
    if !md.is_file() || has_reparse_point(&md) {
        return Err(HistoryError::UnsafePath {
            path: path.to_owned(),
            reason: "not a real regular file".into(),
        });
    }
    fs::read(path).map_err(|e| HistoryError::io(path, e))
}

pub(super) fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), HistoryError> {
    check_not_reparse_point(path)?;
    let mut created = false;
    let result = (|| -> Result<(), HistoryError> {
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .map_err(|e| HistoryError::io(path, e))?;
        created = true;
        file.write_all(bytes)
            .map_err(|e| HistoryError::io(path, e))?;
        file.sync_all().map_err(|e| HistoryError::io(path, e))?;
        Ok(())
    })();
    if result.is_err() && created {
        let _ = fs::remove_file(path); // created by this call
    }
    result
}

pub(super) fn atomic_replace(
    tmp_dir: &Path,
    target: &Path,
    bytes: &[u8],
) -> Result<(), HistoryError> {
    check_not_reparse_point(tmp_dir)?;
    check_not_reparse_point(target)?;
    if let Some(parent) = target.parent() {
        check_not_reparse_point(parent)?;
    }
    let unique = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = tmp_dir.join(format!(".atomic-{}-{unique}", std::process::id()));
    check_not_reparse_point(&tmp_path)?;

    let result = (|| -> Result<(), HistoryError> {
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp_path)
            .map_err(|e| HistoryError::io(&tmp_path, e))?;
        file.write_all(bytes)
            .map_err(|e| HistoryError::io(&tmp_path, e))?;
        file.sync_all()
            .map_err(|e| HistoryError::io(&tmp_path, e))?;
        drop(file);
        check_not_reparse_point(target)?;
        fs::rename(&tmp_path, target).map_err(|e| HistoryError::io(target, e))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp_path); // temporary created for this call
    }
    result
}

pub(super) fn safe_scope_and_reparse_checks(
    history: &History,
    id: u64,
) -> Result<(), HistoryError> {
    super::validate_id(id)?;
    check_root_allowed(&history.root)?;
    check_no_reparse_components(&history.root)?;
    check_not_reparse_point(&history.images_dir)?;
    check_not_reparse_point(&history.metadata_dir)?;
    check_not_reparse_point(&history.tmp_dir)?;

    let png_path = history.images_dir.join(format!("{id}.png"));
    let meta_path = history.metadata_dir.join(format!("{id}.meta"));
    check_not_reparse_point(&png_path)?;
    check_not_reparse_point(&meta_path)?;
    if png_path.exists() {
        let png_metadata =
            fs::symlink_metadata(&png_path).map_err(|e| HistoryError::io(&png_path, e))?;
        if has_multiple_links(&png_metadata) {
            return Err(HistoryError::UnsafePath {
                path: png_path,
                reason: "history PNG has additional hard links; cleanup refuses it".into(),
            });
        }
    }

    let canonical_root =
        fs::canonicalize(&history.root).map_err(|e| HistoryError::io(&history.root, e))?;
    check_root_allowed(&canonical_root)?;
    let canonical_images = fs::canonicalize(&history.images_dir)
        .map_err(|e| HistoryError::io(&history.images_dir, e))?;
    let canonical_metadata = fs::canonicalize(&history.metadata_dir)
        .map_err(|e| HistoryError::io(&history.metadata_dir, e))?;
    if !canonical_images.starts_with(&canonical_root)
        || !canonical_metadata.starts_with(&canonical_root)
    {
        return Err(HistoryError::UnsafePath {
            path: history.root.clone(),
            reason: "history directory escapes root".into(),
        });
    }
    if png_path.exists() {
        let canonical_png =
            fs::canonicalize(&png_path).map_err(|e| HistoryError::io(&png_path, e))?;
        if canonical_png.parent() != Some(canonical_images.as_path())
            || canonical_png.file_name().and_then(|n| n.to_str())
                != Some(format!("{id}.png").as_str())
        {
            return Err(HistoryError::UnsafePath {
                path: png_path,
                reason: "PNG canonical path is outside its history scope".into(),
            });
        }
    }
    if meta_path.exists() {
        let canonical_meta =
            fs::canonicalize(&meta_path).map_err(|e| HistoryError::io(&meta_path, e))?;
        if canonical_meta.parent() != Some(canonical_metadata.as_path())
            || canonical_meta.file_name().and_then(|n| n.to_str())
                != Some(format!("{id}.meta").as_str())
        {
            return Err(HistoryError::UnsafePath {
                path: meta_path,
                reason: "metadata canonical path is outside its history scope".into(),
            });
        }
    }
    Ok(())
}

pub(super) fn check_root_allowed(root: &Path) -> Result<PathBuf, HistoryError> {
    let normalized = normalize_absolute(root).map_err(|e| HistoryError::io(root, e))?;
    let lowered_components = component_strings(&normalized);
    let has_capturador_clipboard = lowered_components.windows(2).any(|pair| {
        pair[0] == component_key("Capturador") && pair[1] == component_key("Clipboard")
    });
    if has_capturador_clipboard {
        return Err(HistoryError::ForbiddenRoot {
            path: normalized,
            reason: "Capturador/Clipboard can never be a history root or contain one".into(),
        });
    }

    let mut forbidden = Vec::new();
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        forbidden.push(
            PathBuf::from(local_app_data)
                .join("Capturador")
                .join("Clipboard"),
        );
    }
    // Explicitly protect a sibling Clipboard under a Capturador directory,
    // even when LOCALAPPDATA is unavailable or points elsewhere.
    if let Some(capturador) = normalized.ancestors().find(|path| {
        path.file_name()
            .is_some_and(|n| component_key_os(n) == component_key("Capturador"))
    }) {
        forbidden.push(capturador.join("Clipboard"));
    }
    for clipboard in forbidden {
        if let Ok(clipboard) = normalize_absolute(&clipboard)
            && paths_overlap(&normalized, &clipboard)
        {
            return Err(HistoryError::ForbiddenRoot {
                path: normalized,
                reason: format!("overlaps protected Clipboard store {}", clipboard.display()),
            });
        }
    }
    Ok(normalized)
}

fn component_key(value: &str) -> String {
    #[cfg(windows)]
    {
        value.to_lowercase()
    }
    #[cfg(not(windows))]
    {
        value.to_owned()
    }
}

fn component_key_os(value: &std::ffi::OsStr) -> String {
    component_key(&value.to_string_lossy())
}

fn component_strings(path: &Path) -> Vec<String> {
    path.components()
        .map(|component| match component {
            Component::Prefix(prefix) => component_key_os(prefix.as_os_str()),
            Component::RootDir => component_key_os(component.as_os_str()),
            Component::CurDir => component_key("."),
            Component::ParentDir => component_key(".."),
            Component::Normal(value) => component_key_os(value),
        })
        .collect()
}

fn normalized_components(path: &Path) -> Vec<String> {
    component_strings(path)
}

fn starts_with_components(path: &Path, prefix: &Path) -> bool {
    let path_components = normalized_components(path);
    let prefix_components = normalized_components(prefix);
    path_components.len() >= prefix_components.len()
        && path_components[..prefix_components.len()] == prefix_components[..]
}

fn paths_overlap(left: &Path, right: &Path) -> bool {
    starts_with_components(left, right) || starts_with_components(right, left)
}

fn normalize_absolute(path: &Path) -> io::Result<PathBuf> {
    let mut absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir()?.join(path)
    };
    if absolute.as_os_str().is_empty() {
        absolute = std::env::current_dir()?;
    }
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::Normal(value) => normalized.push(value),
        }
    }
    Ok(normalized)
}

impl History {
    pub(super) fn check_layout(&self) -> Result<(), HistoryError> {
        check_root_allowed(&self.root)?;
        check_no_reparse_components(&self.root)?;
        check_not_reparse_point(&self.images_dir)?;
        check_not_reparse_point(&self.metadata_dir)?;
        check_not_reparse_point(&self.tmp_dir)?;
        check_not_reparse_point(&self.marker_path)?;
        check_not_reparse_point(&self.index_path)?;

        let root_canon =
            fs::canonicalize(&self.root).map_err(|e| HistoryError::io(&self.root, e))?;
        check_root_allowed(&root_canon)?;
        let images_canon = fs::canonicalize(&self.images_dir)
            .map_err(|e| HistoryError::io(&self.images_dir, e))?;
        if !images_canon.starts_with(&root_canon) {
            return Err(HistoryError::UnsafePath {
                path: self.images_dir.clone(),
                reason: "images directory escapes history root".into(),
            });
        }

        let marker = fs::read_to_string(&self.marker_path)
            .map_err(|e| HistoryError::io(&self.marker_path, e))?;
        let mut lines = marker.lines();
        if lines.next() != Some(format!("{MARKER_MAGIC} {FORMAT_VERSION}").as_str()) {
            return Err(HistoryError::Corrupt {
                id: 0,
                reason: format!("invalid history marker at {}", self.marker_path.display()),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::test_support::*;
    use crate::history::{IMAGES_DIR, ScanIssueKind};

    #[test]
    fn clipboard_and_clipboard_overlapping_roots_are_forbidden_without_touching_clipboard() {
        let temp = TestTemp::new("clipboard-roots");
        let clipboard = temp.root("Capturador/Clipboard");
        fs::create_dir_all(&clipboard).unwrap();
        let protected = source_png(&temp, "temp.png");
        let inside = clipboard.join("protected.png");
        fs::copy(protected, &inside).unwrap();
        let protected_bytes = fs::read(&inside).unwrap();

        for forbidden in [
            clipboard.clone(),
            clipboard.join("nested"),
            clipboard.join("History"),
            clipboard.parent().unwrap().to_owned(),
        ] {
            assert!(History::open(forbidden).is_err());
        }
        assert_eq!(fs::read(inside).unwrap(), protected_bytes);
    }

    #[test]
    fn clipboard_component_names_are_protected_even_without_localappdata() {
        let temp = TestTemp::new("clipboard-components");
        let root = temp.root("foo/Capturador/Clipboard");
        assert!(matches!(
            check_root_allowed(&root),
            Err(HistoryError::ForbiddenRoot { .. })
        ));
    }

    #[test]
    fn symlink_and_junction_reparse_points_are_rejected_and_never_followed_in_cleanup() {
        let temp = TestTemp::new("reparse");
        let mut history = history(&temp);
        let source = source_png(&temp, "source.png");
        let entry = history.import_png(&source).unwrap();
        let external_dir = temp.root("external-dir");
        fs::create_dir(&external_dir).unwrap();
        let external_png = external_dir.join("target.png");
        write_png(&external_png, 1, 1, &[5, 5, 5, 255]);
        let external_bytes = fs::read(&external_png).unwrap();

        // `2.png` would otherwise look like an id-based history copy. Never
        // follow its target, and never include it in cleanup.
        let linked_png = history.root().join(IMAGES_DIR).join("2.png");
        if try_symlink_file(&external_png, &linked_png) {
            let scan = history.recover().unwrap();
            assert!(
                scan.unrecovered
                    .iter()
                    .any(|issue| issue.kind == ScanIssueKind::UnsafeLink)
            );
            let plan = history.preview_delete(&[entry.id, 2]).unwrap();
            assert!(!plan.candidates.iter().any(|candidate| candidate.id == 2));
            assert!(!history.list().unwrap().iter().any(|listed| listed.id == 2));
            assert_eq!(fs::read(&external_png).unwrap(), external_bytes);
        }

        let real_root = temp.root("real-root");
        let linked_root = temp.root("linked-root");
        fs::create_dir(&real_root).unwrap();
        if try_symlink_dir(&real_root, &linked_root) {
            assert!(matches!(
                History::open(&linked_root),
                Err(HistoryError::UnsafePath { .. })
            ));
            assert!(fs::read_dir(real_root).unwrap().next().is_none());
        }

        let linked_images_root = temp.root("linked-images-root");
        let external_images = temp.root("external-images");
        fs::create_dir(&linked_images_root).unwrap();
        fs::create_dir(&external_images).unwrap();
        let victim = external_images.join("1.png");
        fs::copy(source, &victim).unwrap();
        let victim_bytes = fs::read(&victim).unwrap();
        if try_symlink_dir(&external_images, &linked_images_root.join(IMAGES_DIR)) {
            assert!(History::open(&linked_images_root).is_err());
            assert_eq!(fs::read(victim).unwrap(), victim_bytes);
        }
    }
}
