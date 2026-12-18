//! Escaneo incremental con caché en memoria y diagnóstico de entradas.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    sync::MutexGuard,
    time::SystemTime,
};

use super::entry::{LoadError, load_index, read_meta};
use super::error::HistoryError;
use super::layout::{check_not_reparse_point, has_reparse_point};
use super::png::{PngHeader, inspect_png_header};
use super::{History, HistoryEntry};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanIssueKind {
    CorruptIndex,
    IndexMismatch,
    CorruptPng,
    CorruptMetadata,
    ChecksumMismatch,
    MetadataMismatch,
    MissingPng,
    MissingMetadata,
    UnsupportedVersion,
    UnsafeLink,
    ReadFailed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanIssue {
    pub id: Option<u64>,
    pub path: PathBuf,
    pub kind: ScanIssueKind,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub entries: Vec<HistoryEntry>,
    pub issues: Vec<ScanIssue>,
}

/// Clave efectiva de la caché de escaneo: una entrada solo se reutiliza si
/// coinciden ruta, mtime y tamaño.
///
/// Limitación conocida: un cambio de contenido que conserve mtime y tamaño no
/// se detecta hasta una verificación completa (lectura, restauración,
/// reparación o limpieza); los CRC de los chunks y el CRC-32 global siguen
/// comprobándose en esas operaciones.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ScanCacheKey {
    path: PathBuf,
    modified: Option<SystemTime>,
    len: u64,
}

/// Metadatos mínimos por entrada; nunca retiene bytes PNG ni píxeles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CachedScanEntry {
    key: ScanCacheKey,
    header: PngHeader,
    /// CRC-32 del archivo completo cuando una verificación completa ya lo
    /// calculó (importación, reparación o lectura). Permite contrastar el
    /// sidecar en cada escaneo sin releer el PNG.
    checksum: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct EntryFailure {
    pub(super) kind: ScanIssueKind,
    pub(super) detail: String,
}

pub(super) fn numeric_ids(
    directory: &Path,
    extension: &str,
) -> Result<(Vec<u64>, Vec<ScanIssue>), HistoryError> {
    check_not_reparse_point(directory)?;
    let mut ids = BTreeSet::new();
    let mut issues = Vec::new();
    let read_dir = fs::read_dir(directory).map_err(|e| HistoryError::io(directory, e))?;
    for item in read_dir {
        let item = item.map_err(|e| HistoryError::io(directory, e))?;
        let path = item.path();
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) => {
                issues.push(ScanIssue {
                    id: None,
                    path,
                    kind: ScanIssueKind::ReadFailed,
                    detail: error.to_string(),
                });
                continue;
            }
        };
        if has_reparse_point(&metadata) {
            let numeric_id = if path.extension().and_then(|e| e.to_str()) == Some(extension) {
                path.file_stem()
                    .and_then(|s| s.to_str())
                    .and_then(|s| s.parse::<u64>().ok())
                    .filter(|id| *id > 0)
            } else {
                None
            };
            issues.push(ScanIssue {
                id: numeric_id,
                path,
                kind: ScanIssueKind::UnsafeLink,
                detail: "symlink/junction/reparse point skipped; never followed".into(),
            });
            continue;
        }
        if !metadata.is_file() || path.extension().and_then(|e| e.to_str()) != Some(extension) {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(id) = stem.parse::<u64>() else {
            continue;
        };
        if id > 0 {
            ids.insert(id);
        }
    }
    Ok((ids.into_iter().collect(), issues))
}

impl History {
    /// Verified entries currently represented in `index.txt`/on disk.
    /// Damaged and unknown entries are omitted; call `scan()` for diagnostics.
    pub fn list(&self) -> Result<Vec<HistoryEntry>, HistoryError> {
        Ok(self.scan()?.entries)
    }

    /// Read-only verification of index, sidecars and PNG structure.
    ///
    /// Never decodes pixels: dimensions come from the IHDR header and chunks
    /// are walked by seeking over image data. Name, date and size come from
    /// filesystem metadata. Results are cached in memory per entry keyed by
    /// (path, mtime, size): unchanged entries are reused, changed ones are
    /// reread and deleted ones are dropped. A checksum is contrasted only
    /// when a full verification already computed it (import, recovery or
    /// read); `read_png`, `read_metadata`, recovery and cleanup still verify
    /// the complete CRC-32 on demand.
    ///
    /// Known limitation: content changed while keeping the same mtime and
    /// size is not noticed until a full verification runs.
    pub fn scan(&self) -> Result<ScanReport, HistoryError> {
        self.check_layout()?;
        let mut issues = Vec::new();
        let (png_ids, mut png_link_issues) = numeric_ids(&self.images_dir, "png")?;
        let (metadata_ids, mut metadata_link_issues) = numeric_ids(&self.metadata_dir, "meta")?;
        issues.append(&mut png_link_issues);
        issues.append(&mut metadata_link_issues);

        let png_id_set: BTreeSet<_> = png_ids.iter().copied().collect();
        let metadata_id_set: BTreeSet<_> = metadata_ids.iter().copied().collect();
        let mut entries = Vec::new();
        {
            let mut cache = self.lock_scan_cache();
            // Las entradas borradas desaparecen también de la caché.
            cache.retain(|id, _| png_id_set.contains(id));
            for id in &png_ids {
                let png_path = self.images_dir.join(format!("{id}.png"));
                match self.scan_entry(*id, &png_path, &mut cache) {
                    Ok(entry) => entries.push(entry),
                    Err(failure) => issues.push(ScanIssue {
                        id: Some(*id),
                        path: png_path,
                        kind: failure.kind,
                        detail: failure.detail,
                    }),
                }
            }
        }

        for id in metadata_id_set.difference(&png_id_set) {
            issues.push(ScanIssue {
                id: Some(*id),
                path: self.metadata_dir.join(format!("{id}.meta")),
                kind: ScanIssueKind::MissingPng,
                detail: "metadata has no matching history PNG".into(),
            });
        }

        match load_index(&self.index_path) {
            Ok(indexed_ids) => {
                let actual_ids: Vec<_> = entries.iter().map(|e| e.id).collect();
                let mut sorted_indexed = indexed_ids.clone();
                sorted_indexed.sort_unstable();
                let mut sorted_actual = actual_ids.clone();
                sorted_actual.sort_unstable();
                if sorted_indexed != sorted_actual {
                    issues.push(ScanIssue {
                        id: None,
                        path: self.index_path.clone(),
                        kind: ScanIssueKind::IndexMismatch,
                        detail: "derived index does not match intact entries".into(),
                    });
                }
                if sorted_indexed.windows(2).any(|pair| pair[0] == pair[1]) {
                    issues.push(ScanIssue {
                        id: None,
                        path: self.index_path.clone(),
                        kind: ScanIssueKind::CorruptIndex,
                        detail: "duplicate id in index".into(),
                    });
                }
            }
            Err(LoadError::Missing) => issues.push(ScanIssue {
                id: None,
                path: self.index_path.clone(),
                kind: ScanIssueKind::CorruptIndex,
                detail: "index is missing".into(),
            }),
            Err(LoadError::Corrupt(detail)) => issues.push(ScanIssue {
                id: None,
                path: self.index_path.clone(),
                kind: ScanIssueKind::CorruptIndex,
                detail,
            }),
            Err(LoadError::Unsupported(detail)) => issues.push(ScanIssue {
                id: None,
                path: self.index_path.clone(),
                kind: ScanIssueKind::UnsupportedVersion,
                detail,
            }),
            Err(LoadError::Unsafe(detail)) => issues.push(ScanIssue {
                id: None,
                path: self.index_path.clone(),
                kind: ScanIssueKind::UnsafeLink,
                detail,
            }),
            Err(LoadError::Io(detail)) => issues.push(ScanIssue {
                id: None,
                path: self.index_path.clone(),
                kind: ScanIssueKind::ReadFailed,
                detail,
            }),
        }

        entries.sort_by_key(|entry| entry.id);
        Ok(ScanReport { entries, issues })
    }

    /// Solo pruebas: vacía la caché para medir un escaneo en frío.
    #[cfg(test)]
    pub fn clear_scan_cache(&self) {
        self.lock_scan_cache().clear();
    }

    /// Caché de escaneo compartida. Un mutex envenenado solo pierde metadatos
    /// derivados, así que se recupera en lugar de propagar el pánico.
    pub(super) fn lock_scan_cache(&self) -> MutexGuard<'_, BTreeMap<u64, CachedScanEntry>> {
        self.scan_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Metadatos de una entrada sin decodificar píxeles: tamaño/mtime del
    /// sistema de archivos, dimensiones de IHDR, estructura de chunks y
    /// contraste con el sidecar. Reutiliza la caché si (ruta, mtime, tamaño) no
    /// cambiaron.
    fn scan_entry(
        &self,
        id: u64,
        png_path: &Path,
        cache: &mut BTreeMap<u64, CachedScanEntry>,
    ) -> Result<HistoryEntry, EntryFailure> {
        let metadata = fs::symlink_metadata(png_path).map_err(|error| EntryFailure {
            kind: if error.kind() == io::ErrorKind::NotFound {
                ScanIssueKind::MissingPng
            } else {
                ScanIssueKind::ReadFailed
            },
            detail: error.to_string(),
        })?;
        if !metadata.is_file() || has_reparse_point(&metadata) {
            return Err(EntryFailure {
                kind: ScanIssueKind::UnsafeLink,
                detail: "PNG is not a real regular file".into(),
            });
        }
        let key = ScanCacheKey {
            path: png_path.to_owned(),
            modified: metadata.modified().ok(),
            len: metadata.len(),
        };
        let meta =
            read_meta(&self.metadata_dir.join(format!("{id}.meta")), id).map_err(|error| {
                match error {
                    LoadError::Missing => EntryFailure {
                        kind: ScanIssueKind::MissingMetadata,
                        detail: "metadata is missing".into(),
                    },
                    LoadError::Corrupt(detail) => EntryFailure {
                        kind: ScanIssueKind::CorruptMetadata,
                        detail,
                    },
                    LoadError::Unsupported(detail) => EntryFailure {
                        kind: ScanIssueKind::UnsupportedVersion,
                        detail,
                    },
                    LoadError::Unsafe(detail) => EntryFailure {
                        kind: ScanIssueKind::UnsafeLink,
                        detail,
                    },
                    LoadError::Io(detail) => EntryFailure {
                        kind: ScanIssueKind::ReadFailed,
                        detail,
                    },
                }
            })?;

        let file_len = key.len;
        let cached = cache.get(&id).filter(|entry| entry.key == key).cloned();
        let (header, checksum) = match cached {
            Some(entry) => (entry.header, entry.checksum),
            None => match inspect_png_header(png_path) {
                Ok(header) => {
                    cache.insert(
                        id,
                        CachedScanEntry {
                            key,
                            header,
                            checksum: None,
                        },
                    );
                    (header, None)
                }
                Err(detail) => {
                    cache.remove(&id);
                    return Err(EntryFailure {
                        kind: ScanIssueKind::CorruptPng,
                        detail,
                    });
                }
            },
        };

        if meta.bytes != file_len || meta.width != header.width || meta.height != header.height {
            return Err(EntryFailure {
                kind: ScanIssueKind::MetadataMismatch,
                detail: "byte length or dimensions differ from sidecar".into(),
            });
        }
        // El checksum solo puede contrastarse si una verificación completa ya
        // lo calculó; en frío, el escaneo valida cabecera y estructura.
        if let Some(checksum) = checksum
            && meta.checksum != checksum
        {
            return Err(EntryFailure {
                kind: ScanIssueKind::ChecksumMismatch,
                detail: "whole-file CRC-32 differs from sidecar".into(),
            });
        }
        Ok(meta)
    }

    /// Guarda el resultado de una verificación completa para que los
    /// escaneos posteriores no relean el PNG mientras (ruta, mtime, tamaño)
    /// no cambien.
    pub(super) fn record_verified(
        &self,
        id: u64,
        png_path: &Path,
        header: PngHeader,
        checksum: String,
    ) {
        let Ok(metadata) = fs::symlink_metadata(png_path) else {
            return;
        };
        if !metadata.is_file() || has_reparse_point(&metadata) {
            return;
        }
        let mut cache = self.lock_scan_cache();
        cache.insert(
            id,
            CachedScanEntry {
                key: ScanCacheKey {
                    path: png_path.to_owned(),
                    modified: metadata.modified().ok(),
                    len: metadata.len(),
                },
                header,
                checksum: Some(checksum),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::entry::render_meta;
    use crate::history::png::{actual_checksum, inspect_png};
    use crate::history::test_support::*;

    #[test]
    fn scan_cache_reuses_unchanged_entries_and_invalidates_changed_or_deleted_ones() {
        let temp = TestTemp::new("scan-cache");
        let source = source_png(&temp, "source.png");
        let mut history = history(&temp);
        let first = history.import_png(&source).unwrap();
        let second = history.import_png(&source).unwrap();

        let report = history.scan().unwrap();
        assert_eq!(report.entries.len(), 2);
        assert_eq!(history.lock_scan_cache().len(), 2);

        // El PNG cambia de tamaño: se relee y el sidecar deja de cuadrar.
        let png = history.png_path(first.id).unwrap();
        write_png(
            &png,
            3,
            2,
            &[
                0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255,
            ],
        );
        let report = history.scan().unwrap();
        assert!(report.entries.iter().all(|entry| entry.id != first.id));
        assert!(issue_kind(&report, ScanIssueKind::MetadataMismatch));

        // El PNG borrado desaparece del scan y de la caché.
        fs::remove_file(history.png_path(second.id).unwrap()).unwrap();
        let report = history.scan().unwrap();
        assert!(report.entries.is_empty());
        assert!(!history.lock_scan_cache().contains_key(&second.id));
    }

    #[test]
    fn scan_cache_rechecks_when_mtime_changes_even_with_the_same_size() {
        let temp = TestTemp::new("scan-cache-mtime");
        let source = source_png(&temp, "source.png");
        let mut history = history(&temp);
        let entry = history.import_png(&source).unwrap();
        let png = history.png_path(entry.id).unwrap();
        let mut corrupted = fs::read(&png).unwrap();
        corrupted[29] ^= 0xff; // CRC de IHDR inválido, mismo tamaño
        fs::write(&png, &corrupted).unwrap();
        let past = SystemTime::now() - std::time::Duration::from_secs(60);
        fs::File::options()
            .write(true)
            .open(&png)
            .unwrap()
            .set_modified(past)
            .unwrap();

        let report = history.scan().unwrap();
        assert!(report.entries.is_empty());
        assert!(issue_kind(&report, ScanIssueKind::CorruptPng));
    }

    #[test]
    fn scan_reads_only_the_header_and_never_decodes_pixels() {
        let temp = TestTemp::new("scan-no-decode");
        let history = history(&temp);
        // Contenedor PNG válido (CRC de chunks correctos) con IDAT que no es
        // un flujo zlib: decodificar píxeles fallaría, leer la cabecera no.
        let raw = fake_png_with_invalid_idat(2, 1);
        // El decodificador de píxeles falla con ese IDAT; la verificación
        // estructural (la que usa el escaneo) no lo necesita.
        assert!(image::load_from_memory_with_format(&raw, image::ImageFormat::Png).is_err());
        assert!(inspect_png(&raw, Path::new("fake.png")).is_ok());

        let id = 1;
        fs::write(history.png_path(id).unwrap(), &raw).unwrap();
        let entry = HistoryEntry {
            id,
            created_unix_ms: 1,
            width: 2,
            height: 1,
            bytes: raw.len() as u64,
            checksum: actual_checksum(&raw),
            origin_name: "fake.png".into(),
        };
        fs::write(history.metadata_path(id).unwrap(), render_meta(&entry)).unwrap();

        let report = history.scan().unwrap();
        assert_eq!(report.entries, vec![entry]);
        // El índice derivado no conoce la entrada creada a mano; lo que importa
        // es que el PNG no se marca como dañado ni se decodifica.
        assert!(!issue_kind(&report, ScanIssueKind::CorruptPng));
        assert!(
            report
                .issues
                .iter()
                .all(|issue| issue.kind == ScanIssueKind::IndexMismatch)
        );
    }
}
