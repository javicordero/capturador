//! Recuperación y reparación de datos derivados (sidecars e índice).

use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    time::UNIX_EPOCH,
};

use super::{History, HistoryEntry};
use super::entry::{LoadError, load_index, read_meta, render_meta};
use super::error::HistoryError;
use super::layout::atomic_replace;
use super::png::{PngFileFailure, PngHeader, PngInfo, verify_png_file};
use super::scan::{ScanIssue, ScanIssueKind, numeric_ids};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveryReport {
    pub entries: Vec<HistoryEntry>,
    pub recovered_metadata: Vec<u64>,
    pub unrecovered: Vec<ScanIssue>,
    pub index_rebuilt: bool,
}

fn meta_matches_info(meta: &HistoryEntry, info: &PngInfo) -> bool {
    meta.bytes == info.bytes
        && meta.width == info.width
        && meta.height == info.height
        && meta.checksum == info.checksum
}

fn source_mtime_ms(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or_default()
}

impl History {
    /// Rebuild only history-owned derived data from intact verified PNGs.
    ///
    /// A missing/corrupt sidecar for a verified PNG can be reconstructed.
    /// Checksum, dimension, size, PNG or read errors are reported. Original
    /// source paths are unknown after sidecar loss; `origin_name` becomes
    /// `recovered`, or is retained when readable. Corrupt PNGs and orphan
    /// metadata remain untouched and are reported. No file is quarantined or
    /// removed. Unsupported versions are preserved and returned as errors or
    /// issues rather than silently downgraded.
    pub fn recover(&mut self) -> Result<RecoveryReport, HistoryError> {
        self.check_layout()?;

        // Never overwrite an unsupported derived index. A merely missing or
        // malformed version-1 index can be rebuilt after checking entries.
        match load_index(&self.index_path) {
            Ok(_) | Err(LoadError::Missing | LoadError::Corrupt(_)) => {}
            Err(LoadError::Unsupported(detail)) => {
                return Err(HistoryError::UnsupportedVersion {
                    path: self.index_path.clone(),
                    version: detail,
                });
            }
            Err(LoadError::Unsafe(detail)) => {
                return Err(HistoryError::UnsafePath {
                    path: self.index_path.clone(),
                    reason: detail,
                });
            }
            Err(LoadError::Io(detail)) => {
                return Err(HistoryError::ReadFailed {
                    path: self.index_path.clone(),
                    reason: detail,
                });
            }
        }

        let mut recovered_metadata = Vec::new();
        let mut unrecovered = Vec::new();
        let (png_ids, mut link_issues) = numeric_ids(&self.images_dir, "png")?;
        let (metadata_ids, mut metadata_link_issues) = numeric_ids(&self.metadata_dir, "meta")?;
        unrecovered.append(&mut link_issues);
        unrecovered.append(&mut metadata_link_issues);
        let png_id_set: BTreeSet<_> = png_ids.iter().copied().collect();
        let metadata_id_set: BTreeSet<_> = metadata_ids.iter().copied().collect();

        for id in &png_ids {
            let png_path = self.images_dir.join(format!("{id}.png"));
            let meta_path = self.metadata_dir.join(format!("{id}.meta"));
            // Verificación completa sin decodificar píxeles y con memoria
            // acotada; el resultado se cachea para el scan posterior.
            let info = match verify_png_file(&png_path) {
                Ok(info) => info,
                Err(PngFileFailure::Missing(detail)) => {
                    unrecovered.push(ScanIssue {
                        id: Some(*id),
                        path: png_path,
                        kind: ScanIssueKind::MissingPng,
                        detail,
                    });
                    continue;
                }
                Err(PngFileFailure::Read(detail)) => {
                    unrecovered.push(ScanIssue {
                        id: Some(*id),
                        path: png_path,
                        kind: ScanIssueKind::ReadFailed,
                        detail,
                    });
                    continue;
                }
                Err(PngFileFailure::Corrupt(detail)) => {
                    unrecovered.push(ScanIssue {
                        id: Some(*id),
                        path: png_path,
                        kind: ScanIssueKind::CorruptPng,
                        detail,
                    });
                    continue;
                }
            };
            self.record_verified(
                *id,
                &png_path,
                PngHeader {
                    width: info.width,
                    height: info.height,
                },
                info.checksum.clone(),
            );

            let existing = read_meta(&meta_path, *id);
            let mut should_write = false;
            let mut preserve_created = None;
            let mut preserve_origin = None;

            match existing {
                Ok(existing_meta) => {
                    preserve_created = Some(existing_meta.created_unix_ms);
                    preserve_origin = Some(existing_meta.origin_name.clone());
                    if !meta_matches_info(&existing_meta, &info) {
                        should_write = true;
                    }
                }
                Err(LoadError::Missing | LoadError::Corrupt(_)) => should_write = true,
                Err(LoadError::Unsupported(detail)) => {
                    unrecovered.push(ScanIssue {
                        id: Some(*id),
                        path: meta_path.clone(),
                        kind: ScanIssueKind::UnsupportedVersion,
                        detail,
                    });
                    continue;
                }
                Err(LoadError::Unsafe(detail)) => {
                    unrecovered.push(ScanIssue {
                        id: Some(*id),
                        path: meta_path.clone(),
                        kind: ScanIssueKind::UnsafeLink,
                        detail,
                    });
                    continue;
                }
                Err(LoadError::Io(detail)) => {
                    unrecovered.push(ScanIssue {
                        id: Some(*id),
                        path: meta_path.clone(),
                        kind: ScanIssueKind::ReadFailed,
                        detail,
                    });
                    continue;
                }
            }

            if should_write {
                let replacement = HistoryEntry {
                    id: *id,
                    created_unix_ms: preserve_created.unwrap_or_else(|| source_mtime_ms(&png_path)),
                    width: info.width,
                    height: info.height,
                    bytes: info.bytes,
                    checksum: info.checksum.clone(),
                    origin_name: preserve_origin
                        .filter(|name| !name.is_empty())
                        .unwrap_or_else(|| "recovered".into()),
                };
                atomic_replace(
                    &self.tmp_dir,
                    &meta_path,
                    render_meta(&replacement).as_bytes(),
                )?;
                recovered_metadata.push(*id);
            }
        }

        for id in metadata_id_set.difference(&png_id_set) {
            unrecovered.push(ScanIssue {
                id: Some(*id),
                path: self.metadata_dir.join(format!("{id}.meta")),
                kind: ScanIssueKind::MissingPng,
                detail: "metadata has no matching history PNG; retained untouched".into(),
            });
        }

        self.rewrite_index()?;
        let scan = self.scan()?;
        let unrecovered = scan
            .issues
            .into_iter()
            .filter(|issue| {
                issue.kind != ScanIssueKind::CorruptIndex
                    && issue.kind != ScanIssueKind::IndexMismatch
            })
            .collect();
        Ok(RecoveryReport {
            entries: scan.entries,
            recovered_metadata,
            unrecovered,
            // Recovery always rewrites the derived index atomically; this is
            // harmless when it was already correct.
            index_rebuilt: true,
        })
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::test_support::*;
    use crate::history::{IMAGES_DIR, INDEX_FILE, METADATA_DIR, TMP_DIR};
    use crate::history::png::actual_checksum;

    #[test]
    fn damaged_index_sidecar_checksum_and_metadata_recover_without_data_loss() {
        let temp = TestTemp::new("recover");
        let source = source_png(&temp, "source.png");
        let mut history = history(&temp);
        let first = history.import_png(&source).unwrap();
        let second_source = temp.root("second.png");
        write_png(&second_source, 1, 1, &[255, 0, 0, 255]);
        let second = history.import_png(&second_source).unwrap();
        let history_png = history.png_path(first.id).unwrap();
        let history_bytes = fs::read(&history_png).unwrap();
        let meta_path = history.metadata_path(first.id).unwrap();

        fs::write(history.root().join(INDEX_FILE), b"broken index").unwrap();
        let report = history.recover().unwrap();
        assert!(report.entries.iter().any(|entry| entry.id == first.id));
        assert!(report.entries.iter().any(|entry| entry.id == second.id));
        assert_eq!(fs::read(&history_png).unwrap(), history_bytes);

        fs::write(&meta_path, b"corrupt sidecar").unwrap();
        history.recover().unwrap();
        let recovered_meta = read_meta(&meta_path, first.id).unwrap();
        assert_eq!(recovered_meta.checksum, actual_checksum(&history_bytes));
        assert_eq!(recovered_meta.origin_name, "recovered");
        assert_eq!(fs::read(&history_png).unwrap(), history_bytes);
        assert!(source.exists());

        fs::write(&meta_path, b"not this format").unwrap();
        history.recover().unwrap();
        assert_eq!(fs::read(&history_png).unwrap(), history_bytes);
    }

    #[test]
    fn checksum_mismatch_is_repaired_only_from_verified_history_png() {
        let temp = TestTemp::new("checksum-recover");
        let source = source_png(&temp, "source.png");
        let mut history = history(&temp);
        let entry = history.import_png(source).unwrap();
        let meta_path = history.metadata_path(entry.id).unwrap();
        let mut meta = read_meta(&meta_path, entry.id).unwrap();
        meta.checksum = "00000000".into();
        fs::write(&meta_path, render_meta(&meta)).unwrap();

        let scan = history.scan().unwrap();
        assert!(issue_kind(&scan, ScanIssueKind::ChecksumMismatch));
        let recovery = history.recover().unwrap();
        assert!(recovery.recovered_metadata.contains(&entry.id));
        assert!(history.verify(entry.id).is_ok());
    }

    #[test]
    fn corrupt_history_png_is_reported_and_retained_never_repaired_by_deleting() {
        let temp = TestTemp::new("corrupt-png");
        let source = source_png(&temp, "source.png");
        let original = fs::read(&source).unwrap();
        let mut history = history(&temp);
        let entry = history.import_png(&source).unwrap();
        let history_png = history.png_path(entry.id).unwrap();
        fs::write(&history_png, b"damaged history PNG").unwrap();

        assert!(matches!(
            history.read_png(entry.id),
            Err(HistoryError::Corrupt { .. })
        ));
        let scan = history.scan().unwrap();
        assert!(issue_kind(&scan, ScanIssueKind::CorruptPng));
        let recovery = history.recover().unwrap();
        assert!(
            recovery
                .unrecovered
                .iter()
                .any(|issue| issue.kind == ScanIssueKind::CorruptPng)
        );
        assert_eq!(fs::read(&history_png).unwrap(), b"damaged history PNG");
        assert_eq!(fs::read(source).unwrap(), original);
        assert!(!history.list().unwrap().iter().any(|e| e.id == entry.id));
    }

    #[test]
    fn orphan_metadata_unknown_files_and_partial_temporaries_are_preserved() {
        let temp = TestTemp::new("orphans");
        let mut history = history(&temp);
        let root = history.root().to_owned();
        let orphan = root.join(METADATA_DIR).join("999.meta");
        fs::write(&orphan, b"orphan").unwrap();
        let unknown_image = root.join(IMAGES_DIR).join("notes.txt");
        fs::write(&unknown_image, b"unknown").unwrap();
        let root_export = root.join("export.png");
        write_png(&root_export, 1, 1, &[1, 1, 1, 255]);
        let temporary = root.join(TMP_DIR).join(".atomic-partial");
        fs::write(&temporary, b"partial").unwrap();
        let nested = root.join(IMAGES_DIR).join("nested");
        fs::create_dir(&nested).unwrap();
        fs::write(nested.join("1.png"), b"nested external").unwrap();

        let report = history.recover().unwrap();
        assert!(
            report
                .unrecovered
                .iter()
                .any(|issue| issue.kind == ScanIssueKind::MissingPng)
        );
        assert!(orphan.exists());
        assert_eq!(fs::read(orphan).unwrap(), b"orphan");
        assert!(unknown_image.exists());
        assert!(root_export.exists());
        assert!(temporary.exists());
        assert_eq!(fs::read(nested.join("1.png")).unwrap(), b"nested external");
    }

    #[test]
    fn unsupported_versions_are_not_silently_downgraded_or_overwritten() {
        let temp = TestTemp::new("versions");
        let source = source_png(&temp, "source.png");
        let mut history = history(&temp);
        history.import_png(source).unwrap();
        let index_path = history.root().join(INDEX_FILE);
        fs::write(&index_path, b"capturador-history-index 999\n").unwrap();
        assert!(matches!(
            history.recover(),
            Err(HistoryError::UnsupportedVersion { .. })
        ));
        assert_eq!(
            fs::read_to_string(&index_path).unwrap(),
            "capturador-history-index 999\n"
        );
    }

    #[test]
    fn partial_corruption_reports_only_the_damaged_entry_and_keeps_the_rest_listed() {
        let temp = TestTemp::new("partial-corruption");
        let mut history = history(&temp);
        let first = history.import_png(source_png(&temp, "first.png")).unwrap();
        let second = history.import_png(source_png(&temp, "second.png")).unwrap();
        let third = history.import_png(source_png(&temp, "third.png")).unwrap();
        let damaged = history.png_path(second.id).unwrap();
        fs::write(&damaged, b"damaged history PNG").unwrap();

        let scan = history.scan().unwrap();
        let ids: Vec<_> = scan.entries.iter().map(|entry| entry.id).collect();
        assert!(ids.contains(&first.id));
        assert!(ids.contains(&third.id));
        assert!(!ids.contains(&second.id));
        assert!(issue_kind(&scan, ScanIssueKind::CorruptPng));
        assert_eq!(history.list().unwrap().len(), 2);
        assert!(history.read_png(first.id).is_ok());
        assert!(history.read_png(third.id).is_ok());
        assert!(history.read_png(second.id).is_err());

        // Reparar no borra ni repara el PNG dañado: solo datos derivados.
        let recovery = history.recover().unwrap();
        assert!(
            recovery
                .unrecovered
                .iter()
                .any(|issue| issue.id == Some(second.id))
        );
        assert_eq!(fs::read(&damaged).unwrap(), b"damaged history PNG");
        assert_eq!(history.list().unwrap().len(), 2);
    }

}
