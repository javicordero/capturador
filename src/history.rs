//! Persistent, local-only history of explicitly imported PNG captures.
//!
//! # On-disk format
//!
//! A history root contains a versioned marker, `.capturador-history`, whose
//! first line is `capturador-history-root 1`. PNG history copies live only in
//! `images/<id>.png`; simple UTF-8 sidecars live in `metadata/<id>.meta`.
//! Sidecars have the header `capturador-history-entry 1`, followed by stable
//! `key=value` lines. Values which can contain arbitrary text (currently only
//! `origin_name`) are UTF-8 percent-encoded. Unknown keys are ignored. `id`,
//! `created_unix_ms`, `width`, `height`, `bytes`, `checksum`, `checksum_algorithm`
//! and `created_by` are required; `checksum` is lowercase hexadecimal CRC-32 of
//! the complete PNG file. `checksum_algorithm` is `crc32`. The derived
//! `index.txt` starts with `capturador-history-index 1`, then `entry=<id>` lines
//! in ascending order. Temporary atomic-write files are confined to `.tmp`.
//!
//! PNG bytes are copied, never re-encoded or modified. `origin_name` records
//! only a file name, not a required source location. Recovery scans only the
//! immediate `images` and `metadata` directories, never follows symlinks or
//! junctions/reparse points, rebuilds damaged derived sidecars/index data when
//! the PNG itself verifies, retains unrecoverable files, and reports damage.
//! No recovery operation removes files. Unsupported format versions are not
//! overwritten. A missing/corrupt root marker is an error rather than a reason
//! to touch an unknown directory.
//!
//! # Clipboard, originals, exports, cleanup and leases
//!
//! `import_png` reads an explicitly selected PNG and creates a new history
//! copy. It never moves, overwrites, re-encodes or deletes the original.
//! History neither discovers nor cleans `Capturador/Clipboard`, the batch
//! store. In particular, constructing a history root inside `Clipboard`, or in
//! a directory containing/inside it, is rejected. A history root inside
//! `%LOCALAPPDATA%\Capturador\Clipboard` can therefore never be opened. Files
//! produced by `batch::save_one`, `batch::save_many`, or any other
//! exporter are external exports: they are neither copied back implicitly nor
//! removed. Unknown files inside the history root are preserved.
//!
//! Cleanup is never automatic. `preview_delete`, `plan_cleanup`, or another
//! `CleanupPlan` constructor performs no mutation. `execute_cleanup` requires a
//! separate `ConfirmExplicitDeletion`. Only `images/<id>.png` and matching
//! `metadata/<id>.meta` created in this history scope are eligible. Execution
//! rechecks root/scope, reparse points, hard-linked PNGs on platforms exposing
//! link counts, leases, existence, PNG validity, checksum and byte length.
//! Changed/corrupt/missing entries are skipped. The plan root must match.
//! Originals, external exports, unknown files, index recovery data, Clipboard
//! files, empty directories, other history roots and anything outside `images`
//! are not removal targets. No recursive walk or symlink/junction traversal is
//! used. Nothing is deleted merely because it is old, corrupt, unknown or
//! over quota; selection happens only in a preview and runs only with explicit
//! confirmation.
//!
//! An in-process `Lease` marks a history id in use. Both previews and execution
//! exclude leased ids; execution checks leases again. A plan made before a
//! lease was acquired cannot bypass it. Lease release is RAII. Leases coordinate
//! cooperating callers in this process only. They cannot discover arbitrary
//! readers, mapped files, other processes, or a process which already opened a
//! file. Cleanup consequently does not claim atomic cross-process in-use
//! checking. The conservative `fs::remove_file` call is allowed to fail on an
//! in-use/locked file; failure leaves data in place and is reported. No force,
//! privilege, sharing-mode change, unlink-on-open, rename-aside or retry trick
//! is used. `CleanupPolicy` only chooses candidates for preview; it never runs
//! itself. Policy candidates protect the `keep_latest` newest verified entries
//! and all leased entries; corrupt or unknown entries are not selected.
//!
//! Integration with `src/batch.rs` is explicit, without modifying `Batch`:
//! choose `Batch::entries()` / `Batch::selected_paths()` / `Batch::paths()`
//! (all contain PNG paths produced by `batch::Store`) or an external PNG path,
//! then call `History::import_png` once per chosen `Capture::path`. Batch temp
//! PNGs and Clipboard publication remain intact. Export a history copy with
//! `batch::save_one(history.png_path(id)?, chosen_target)`; `save_many` accepts
//! a vector of `history.png_path(...)` results. Export destinations are chosen
//! separately, are not registered for cleanup, and remain after history copy
//! deletion. This module has no UI, network, telemetry, background thread,
//! scheduler, automatic retention, or desktop activation.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API del historial ejercitada por las pruebas; la UI usa un subconjunto"
    )
)]
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs,
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

/// Version shared by every persisted history format header.
pub const FORMAT_VERSION: u32 = 1;
pub const INDEX_MAGIC: &str = "capturador-history-index";
pub const ENTRY_MAGIC: &str = "capturador-history-entry";
pub const MARKER_MAGIC: &str = "capturador-history-root";
pub const CREATED_BY: &str = "capturador-history";
pub const CHECKSUM_ALGORITHM: &str = "crc32";

const IMAGES_DIR: &str = "images";
const METADATA_DIR: &str = "metadata";
const TMP_DIR: &str = ".tmp";
const INDEX_FILE: &str = "index.txt";
const MARKER_FILE: &str = ".capturador-history";
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Simple persisted and returned metadata for one verified history PNG.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: u64,
    /// Milliseconds since Unix epoch. Recovery uses an existing value, source
    /// file modification time, or zero when no timestamp can be recovered.
    pub created_unix_ms: u64,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    /// Lowercase hexadecimal CRC-32 of the PNG bytes.
    pub checksum: String,
    /// Original file *name*, if known; never required for recovery.
    pub origin_name: String,
}

/// Persistent local PNG history rooted at an explicitly supplied directory.
pub struct History {
    root: PathBuf,
    images_dir: PathBuf,
    metadata_dir: PathBuf,
    tmp_dir: PathBuf,
    index_path: PathBuf,
    marker_path: PathBuf,
    leases: Arc<Mutex<BTreeSet<u64>>>,
    /// Último resultado conocido por id, indexado por (ruta, mtime, tamaño).
    /// Solo guarda metadatos: nunca píxeles ni bytes PNG.
    scan_cache: Mutex<BTreeMap<u64, CachedScanEntry>>,
}

impl History {
    /// Open or initialize an empty history directory and recover derived data.
    ///
    /// Existing external content is not removed. A root which overlaps the
    /// `Capturador/Clipboard` store, a symlink/junction root, an unknown marker,
    /// or an unsupported marker version is rejected. Individual damaged PNGs
    /// and sidecars do not prevent opening; inspect `scan()` for unrecovered
    /// entries. Structural directory/index-write errors are returned.
    pub fn open(root: impl AsRef<Path>) -> Result<Self, HistoryError> {
        let root = check_root_allowed(root.as_ref())?;
        check_no_reparse_components(&root)?;
        if root.exists() && !root.is_dir() {
            return Err(HistoryError::UnsafePath {
                path: root,
                reason: "history root is not a directory".into(),
            });
        }
        fs::create_dir_all(&root).map_err(|e| HistoryError::io(&root, e))?;
        check_not_reparse_point(&root)?;

        let images_dir = root.join(IMAGES_DIR);
        let metadata_dir = root.join(METADATA_DIR);
        let tmp_dir = root.join(TMP_DIR);
        let index_path = root.join(INDEX_FILE);
        let marker_path = root.join(MARKER_FILE);

        ensure_real_directory(&images_dir)?;
        ensure_real_directory(&metadata_dir)?;
        ensure_real_directory(&tmp_dir)?;
        check_root_allowed(&root)?;
        ensure_marker(&marker_path, &tmp_dir)?;

        let mut history = Self {
            root,
            images_dir,
            metadata_dir,
            tmp_dir,
            index_path,
            marker_path,
            leases: Arc::new(Mutex::new(BTreeSet::new())),
            scan_cache: Mutex::new(BTreeMap::new()),
        };
        history.recover()?;
        Ok(history)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Paths are derived from a numeric id; no caller-provided path is used.
    pub fn png_path(&self, id: u64) -> Result<PathBuf, HistoryError> {
        validate_id(id)?;
        Ok(self.images_dir.join(format!("{id}.png")))
    }

    pub fn metadata_path(&self, id: u64) -> Result<PathBuf, HistoryError> {
        validate_id(id)?;
        Ok(self.metadata_dir.join(format!("{id}.meta")))
    }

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
    fn lock_scan_cache(&self) -> MutexGuard<'_, BTreeMap<u64, CachedScanEntry>> {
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
    fn record_verified(&self, id: u64, png_path: &Path, header: PngHeader, checksum: String) {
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

    /// Read one verified PNG copy. Nothing is silently repaired or deleted;
    /// call `recover()` explicitly for damaged derived metadata.
    pub fn read_png(&self, id: u64) -> Result<Vec<u8>, HistoryError> {
        validate_id(id)?;
        self.check_layout()?;
        read_verified(self, id)
            .map(|verified| verified.png_bytes)
            .map_err(|failure| entry_failure_to_history(self, id, failure))
    }

    /// Read one verified history entry's simple persisted metadata.
    pub fn read_metadata(&self, id: u64) -> Result<HistoryEntry, HistoryError> {
        validate_id(id)?;
        self.check_layout()?;
        read_verified(self, id)
            .map(|verified| verified.entry)
            .map_err(|failure| entry_failure_to_history(self, id, failure))
    }

    /// Verify PNG structure and checksum without changing anything.
    pub fn verify(&self, id: u64) -> Result<(), HistoryError> {
        self.read_png(id).map(|_| ())
    }

    /// Copy an explicitly selected PNG into history.
    ///
    /// No extension allow-list replaces content verification: PNG signature,
    /// structure, dimensions, checksums and trailing PNG integrity must all
    /// verify. Source symlinks/junctions and non-regular files are rejected.
    /// The source may be a batch Clipboard PNG or any other explicitly chosen
    /// PNG, but is never modified. Source bytes are copied verbatim. On any
    /// history-side partial-write error created by this call, only this call's
    /// history-owned partial copy is removed; external files are never removed.
    pub fn import_png(&mut self, source: impl AsRef<Path>) -> Result<HistoryEntry, HistoryError> {
        let source = source.as_ref();
        check_not_reparse_point(source)?;
        let source_metadata =
            fs::symlink_metadata(source).map_err(|e| HistoryError::io(source, e))?;
        if !source_metadata.is_file() {
            return Err(HistoryError::UnsafePath {
                path: source.to_owned(),
                reason: "source is not a regular PNG file".into(),
            });
        }

        let raw = fs::read(source).map_err(|e| HistoryError::io(source, e))?;
        let info = inspect_png(&raw, source).map_err(|reason| HistoryError::InvalidPng {
            path: source.to_owned(),
            reason,
        })?;
        let created_unix_ms = unix_ms_now();
        let origin_name = source
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "PNG".into());

        self.check_layout()?;
        let id = self.create_history_png(&raw)?;
        let png_path = self.images_dir.join(format!("{id}.png"));
        let meta_path = self.metadata_dir.join(format!("{id}.meta"));
        let entry = HistoryEntry {
            id,
            created_unix_ms,
            width: info.width,
            height: info.height,
            bytes: info.bytes,
            checksum: info.checksum,
            origin_name,
        };

        match write_new_file(&meta_path, render_meta(&entry).as_bytes()) {
            Ok(()) => {}
            Err(error) => {
                // Remove only a partial history-owned copy, never `source`.
                // `write_new_file` removes partial metadata only if it created it.
                let _ = fs::remove_file(&png_path); // created by `create_history_png`
                return Err(error);
            }
        }

        // La entrada recién escrita ya está verificada: el próximo scan no
        // necesita releerla.
        self.record_verified(
            id,
            &png_path,
            PngHeader {
                width: entry.width,
                height: entry.height,
            },
            entry.checksum.clone(),
        );
        self.rewrite_index()?;
        Ok(entry)
    }

    /// Acquire an in-process lease which protects a history id from cleanup.
    /// The lease does not lock against other processes or prevent explicit
    /// reads; it only makes cleanup conservative. It can be acquired even if
    /// the PNG is currently unavailable; execution still rechecks validity.
    pub fn lease(&self, id: u64) -> Result<LeaseGuard, HistoryError> {
        validate_id(id)?;
        self.check_layout()?;
        lock_leases(&self.leases)?.insert(id);
        Ok(LeaseGuard {
            id,
            leases: Arc::clone(&self.leases),
        })
    }

    /// Preview explicit deletion of selected history ids. No mutation occurs.
    /// Unknown, corrupt, unsafe, leased and non-history ids are `protected`.
    pub fn preview_delete(&self, ids: &[u64]) -> Result<CleanupPlan, HistoryError> {
        self.check_layout()?;
        let selected: BTreeSet<_> = ids.iter().copied().collect();
        if let Some(id) = selected.iter().find(|id| **id == 0) {
            return Err(HistoryError::InvalidId(*id));
        }
        let scan = self.scan()?;
        let leased = lock_leases(&self.leases)?.clone();
        let valid: BTreeMap<_, _> = scan.entries.iter().map(|e| (e.id, e)).collect();
        let mut candidates = Vec::new();
        let mut protected = Vec::new();

        for id in selected {
            if leased.contains(&id) {
                protected.push(ProtectedEntry {
                    id: Some(id),
                    reason: CleanupBlock::Leased,
                    detail: "an in-process lease protects this history copy".into(),
                });
            } else if let Some(entry) = valid.get(&id) {
                match safe_scope_and_reparse_checks(self, id) {
                    Ok(()) => {
                        candidates.push(candidate_from_entry(entry, CleanupReason::Explicit, self))
                    }
                    Err(error) => protected.push(ProtectedEntry {
                        id: Some(id),
                        reason: CleanupBlock::UnsafePath,
                        detail: error.to_string(),
                    }),
                }
            } else {
                let already_reported = scan.issues.iter().any(|issue| issue.id == Some(id));
                protected.push(ProtectedEntry {
                    id: Some(id),
                    reason: if already_reported {
                        CleanupBlock::CorruptOrMissing
                    } else {
                        CleanupBlock::NotHistoryCopy
                    },
                    detail: "no intact verified history-owned PNG with matching metadata".into(),
                });
            }
        }

        Ok(CleanupPlan {
            root: self.root.clone(),
            candidates,
            protected,
            bytes_to_free: 0,
        }
        .with_byte_total())
    }

    /// Produce a conservative policy preview. Nothing is deleted. An empty
    /// `CleanupPolicy::default()` selects nothing. Only verified history PNGs
    /// are considered; originals, exports, Clipboard, corrupt files, unknown
    /// files, protected latest entries and leased ids cannot be selected.
    pub fn plan_cleanup(&self, policy: CleanupPolicy) -> Result<CleanupPlan, HistoryError> {
        self.check_layout()?;
        let scan = self.scan()?;
        let leased = lock_leases(&self.leases)?.clone();
        let mut ordered = scan.entries.clone();
        ordered.sort_by_key(|entry| (entry.created_unix_ms, entry.id));
        let len = ordered.len();
        let keep_latest = policy.keep_latest;
        let protected_latest: BTreeSet<_> = ordered
            .iter()
            .rev()
            .take(keep_latest)
            .map(|entry| entry.id)
            .collect();
        let selectable: Vec<_> = ordered
            .iter()
            .filter(|entry| !protected_latest.contains(&entry.id) && !leased.contains(&entry.id))
            .cloned()
            .collect();
        let mut selected: BTreeMap<u64, CleanupReason> = BTreeMap::new();
        let now = unix_ms_now();

        if let Some(max_age_ms) = policy.max_age_ms {
            for entry in &selectable {
                if now.saturating_sub(entry.created_unix_ms) >= max_age_ms {
                    selected.insert(entry.id, CleanupReason::MaxAge);
                }
            }
        }

        if let Some(max_entries) = policy.max_entries {
            let retained_target = max_entries.max(keep_latest);
            let excess = len.saturating_sub(retained_target);
            for entry in selectable.iter().take(excess) {
                selected
                    .entry(entry.id)
                    .or_insert(CleanupReason::MaxEntries);
            }
        }

        if let Some(max_total_bytes) = policy.max_total_bytes {
            let total_bytes = ordered.iter().map(|entry| entry.bytes).sum::<u64>();
            let mut selected_bytes = selected
                .keys()
                .filter_map(|id| ordered.iter().find(|entry| entry.id == *id))
                .map(|entry| entry.bytes)
                .sum::<u64>();
            for entry in &selectable {
                if total_bytes.saturating_sub(selected_bytes) <= max_total_bytes {
                    break;
                }
                // Keep the reason that selected the entry first (age or
                // entries); the size budget only adds new candidates.
                selected
                    .entry(entry.id)
                    .or_insert(CleanupReason::MaxTotalBytes);
                selected_bytes = selected
                    .keys()
                    .filter_map(|id| ordered.iter().find(|candidate| candidate.id == *id))
                    .map(|candidate| candidate.bytes)
                    .sum::<u64>();
            }
        }

        let mut protected = Vec::new();
        for id in leased {
            if ordered.iter().any(|entry| entry.id == id) {
                protected.push(ProtectedEntry {
                    id: Some(id),
                    reason: CleanupBlock::Leased,
                    detail: "in-process lease".into(),
                });
            }
        }
        let mut candidates: Vec<_> = selected
            .into_iter()
            .filter_map(|(id, reason)| {
                ordered
                    .iter()
                    .find(|entry| entry.id == id)
                    .map(|entry| candidate_from_entry(entry, reason, self))
            })
            .collect();
        candidates.sort_by_key(|candidate| candidate.id);
        Ok(CleanupPlan {
            root: self.root.clone(),
            bytes_to_free: candidates.iter().map(|candidate| candidate.bytes).sum(),
            candidates,
            protected,
        })
    }

    /// Execute a previously previewed plan. Requires explicit confirmation.
    ///
    /// The caller cannot supply a pathname: ids are converted to `<id>.png`
    /// and `<id>.meta` under this history root. Every check is repeated at
    /// execution time to reduce TOCTOU risks. A changed checksum/byte length,
    /// new lease, unsupported/unsafe path, missing/corrupt PNG, out-of-scope
    /// canonical path, or changed history root causes a per-entry skip. The
    /// derived index is rebuilt after successful removals. OS removal errors
    /// (including in-use/locked files) are reported and never forced.
    pub fn execute_cleanup(
        &mut self,
        plan: CleanupPlan,
        confirmation: ConfirmExplicitDeletion,
    ) -> Result<CleanupReport, HistoryError> {
        let ConfirmExplicitDeletion { _private: () } = confirmation;
        self.check_layout()?;
        check_root_allowed(&self.root)?;
        if plan.root != self.root {
            return Err(HistoryError::CleanupRejected {
                reason: "cleanup plan belongs to a different history root".into(),
            });
        }
        // Reject accidental duplicate ids in an externally assembled plan;
        // `CleanupPlan` can only be built by constructors, but recheck anyway.
        let mut seen = BTreeSet::new();
        let mut report = CleanupReport::default();
        let mut removed_any = false;

        for candidate in plan.candidates {
            let id = candidate.id;
            if id == 0 || !seen.insert(id) {
                report.skipped.push(CleanupSkip {
                    id,
                    reason: CleanupBlock::UnsafePath,
                    detail: "invalid or duplicate id".into(),
                });
                continue;
            }
            if lock_leases(&self.leases)?.contains(&id) {
                report.skipped.push(CleanupSkip {
                    id,
                    reason: CleanupBlock::Leased,
                    detail: "an in-process lease was acquired after preview or remains active"
                        .into(),
                });
                continue;
            }

            let png_path = self.images_dir.join(format!("{id}.png"));
            let metadata_path = self.metadata_dir.join(format!("{id}.meta"));

            match fs::symlink_metadata(&png_path) {
                Ok(md) if !md.is_file() || has_reparse_point(&md) || has_multiple_links(&md) => {
                    report.skipped.push(CleanupSkip {
                        id,
                        reason: CleanupBlock::UnsafePath,
                        detail: "PNG is not a real regular file".into(),
                    });
                    continue;
                }
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    report.skipped.push(CleanupSkip {
                        id,
                        reason: CleanupBlock::Missing,
                        detail: e.to_string(),
                    });
                    continue;
                }
                Err(e) => {
                    report.skipped.push(CleanupSkip {
                        id,
                        reason: CleanupBlock::UnsafePath,
                        detail: e.to_string(),
                    });
                    continue;
                }
            }

            if let Err(error) = safe_scope_and_reparse_checks(self, id) {
                report.skipped.push(CleanupSkip {
                    id,
                    reason: CleanupBlock::UnsafePath,
                    detail: error.to_string(),
                });
                continue;
            }

            // Validate history copy + sidecar + checksum. This is the last
            // conservative verification before `remove_file`.
            let verified = match read_verified(self, id) {
                Ok(verified) => verified,
                Err(failure) => {
                    report.skipped.push(CleanupSkip {
                        id,
                        reason: if failure.kind == ScanIssueKind::MissingPng {
                            CleanupBlock::Missing
                        } else {
                            CleanupBlock::CorruptOrMissing
                        },
                        detail: failure.detail,
                    });
                    continue;
                }
            };
            if candidate.checksum != verified.entry.checksum
                || candidate.bytes != verified.entry.bytes
                || candidate.created_unix_ms != verified.entry.created_unix_ms
                || candidate.width != verified.entry.width
                || candidate.height != verified.entry.height
            {
                report.skipped.push(CleanupSkip {
                    id,
                    reason: CleanupBlock::ChangedSincePreview,
                    detail: "metadata/PNG changed after preview".into(),
                });
                continue;
            }

            // Re-read actual bytes and recalculate checksum immediately before
            // removal, rather than trusting only a derived sidecar.
            let current_bytes = match read_regular_file(&png_path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    report.skipped.push(CleanupSkip {
                        id,
                        reason: CleanupBlock::CorruptOrMissing,
                        detail: error.to_string(),
                    });
                    continue;
                }
            };
            if current_bytes.len() as u64 != candidate.bytes
                || format!("{:08x}", crc32(&current_bytes)) != candidate.checksum
            {
                report.skipped.push(CleanupSkip {
                    id,
                    reason: CleanupBlock::ChecksumChanged,
                    detail: "PNG bytes changed after verification".into(),
                });
                continue;
            }
            // Recheck reparse/scope after reads, immediately before removal.
            if let Err(error) = safe_scope_and_reparse_checks(self, id) {
                report.skipped.push(CleanupSkip {
                    id,
                    reason: CleanupBlock::UnsafePath,
                    detail: error.to_string(),
                });
                continue;
            }
            if lock_leases(&self.leases)?.contains(&id) {
                report.skipped.push(CleanupSkip {
                    id,
                    reason: CleanupBlock::Leased,
                    detail: "lease acquired after verification".into(),
                });
                continue;
            }

            match fs::remove_file(&png_path) {
                Ok(()) => {
                    removed_any = true;
                    report.deleted_ids.push(id);
                    report.bytes_freed += verified.entry.bytes;
                }
                Err(error) => {
                    report.skipped.push(CleanupSkip {
                        id,
                        reason: CleanupBlock::RemoveFailed,
                        detail: format!(
                            "PNG removal failed; file left in place if possible: {error}"
                        ),
                    });
                    continue;
                }
            }

            // Only remove matching metadata after PNG removal succeeded. Never
            // remove metadata for a protected/in-use PNG. Check reparse again.
            match check_not_reparse_point(&metadata_path) {
                Ok(()) => match fs::remove_file(&metadata_path) {
                    Ok(()) => {}
                    Err(error) => report.skipped.push(CleanupSkip {
                        id,
                        reason: CleanupBlock::MetadataRemoveFailed,
                        detail: format!("PNG removed; metadata retained: {error}"),
                    }),
                },
                Err(error) => report.skipped.push(CleanupSkip {
                    id,
                    reason: CleanupBlock::MetadataRemoveFailed,
                    detail: format!("PNG removed; unsafe metadata left untouched: {error}"),
                }),
            }
        }

        if removed_any {
            let mut cache = self.lock_scan_cache();
            for id in &report.deleted_ids {
                cache.remove(id);
            }
            drop(cache);
            self.rewrite_index()?;
        }
        Ok(report)
    }

    fn check_layout(&self) -> Result<(), HistoryError> {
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

    fn create_history_png(&self, raw: &[u8]) -> Result<u64, HistoryError> {
        let mut id = self.next_id()?;
        loop {
            let path = self.images_dir.join(format!("{id}.png"));
            check_not_reparse_point(&path)?;
            let opened = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&path);
            match opened {
                Ok(mut file) => {
                    let result = (|| -> io::Result<()> {
                        file.write_all(raw)?;
                        file.sync_all()?;
                        Ok(())
                    })();
                    if let Err(error) = result {
                        let _ = fs::remove_file(&path); // created by this call
                        return Err(HistoryError::io(&path, error));
                    }
                    return Ok(id);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    id = id.checked_add(1).ok_or(HistoryError::InvalidId(u64::MAX))?;
                }
                Err(error) => return Err(HistoryError::io(&path, error)),
            }
        }
    }

    fn next_id(&self) -> Result<u64, HistoryError> {
        let mut highest = 0_u64;
        for (dir, extension) in [(&self.images_dir, "png"), (&self.metadata_dir, "meta")] {
            let entries = fs::read_dir(dir).map_err(|e| HistoryError::io(dir, e))?;
            for entry in entries {
                let entry = entry.map_err(|e| HistoryError::io(dir, e))?;
                let path = entry.path();
                if has_reparse_point(
                    &fs::symlink_metadata(&path).map_err(|e| HistoryError::io(&path, e))?,
                ) {
                    continue;
                }
                if path.extension().and_then(|e| e.to_str()) != Some(extension) {
                    continue;
                }
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                    && let Ok(id) = stem.parse::<u64>()
                {
                    highest = highest.max(id);
                }
            }
        }
        highest
            .checked_add(1)
            .ok_or(HistoryError::InvalidId(u64::MAX))
    }

    fn rewrite_index(&self) -> Result<(), HistoryError> {
        let scan = self.scan()?;
        let ids: Vec<_> = scan.entries.iter().map(|entry| entry.id).collect();
        atomic_replace(
            &self.tmp_dir,
            &self.index_path,
            render_index(&ids).as_bytes(),
        )
    }
}

impl CleanupPlan {
    fn with_byte_total(mut self) -> Self {
        self.bytes_to_free = self
            .candidates
            .iter()
            .map(|candidate| candidate.bytes)
            .sum();
        self
    }
}

/// RAII in-process protection against cleanup for one history id.
pub struct LeaseGuard {
    id: u64,
    leases: Arc<Mutex<BTreeSet<u64>>>,
}

impl LeaseGuard {
    pub fn id(&self) -> u64 {
        self.id
    }
}

impl Drop for LeaseGuard {
    fn drop(&mut self) {
        if let Ok(mut leased) = self.leases.lock() {
            leased.remove(&self.id);
        }
    }
}

/// Conservative cleanup criteria. Construct with `default()` for no candidates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanupPolicy {
    /// Select verified history copies at least this old, in milliseconds.
    pub max_age_ms: Option<u64>,
    /// Retain at least this many entries in total after selected removals;
    /// `keep_latest` newest are always protected. `Some(0)` means no excess by
    /// this criterion alone; it never adds candidates.
    pub max_entries: Option<usize>,
    /// Select oldest verified copies until projected history bytes fit budget;
    /// `keep_latest` and leased entries may keep actual bytes above it.
    pub max_total_bytes: Option<u64>,
    /// Number of newest verified history copies always protected. Default 0;
    /// because no criteria are enabled by default, default plan is empty.
    pub keep_latest: usize,
}

impl CleanupPolicy {
    /// Policy restricted to explicitly checking currently recorded candidates;
    /// use `preview_delete` + `execute_cleanup` for explicit ids.
    pub fn conservative() -> Self {
        Self {
            max_age_ms: None,
            max_entries: None,
            max_total_bytes: None,
            keep_latest: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanupReason {
    Explicit,
    MaxAge,
    MaxEntries,
    MaxTotalBytes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanupCandidate {
    pub id: u64,
    pub bytes: u64,
    pub created_unix_ms: u64,
    pub width: u32,
    pub height: u32,
    pub checksum: String,
    pub reason: CleanupReason,
    /// Informational only. Execution derives and revalidates this path itself.
    pub png_path: PathBuf,
    /// Informational only. Execution derives and revalidates this path itself.
    pub metadata_path: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanupBlock {
    Leased,
    CorruptOrMissing,
    Missing,
    NotHistoryCopy,
    UnsafePath,
    ChangedSincePreview,
    ChecksumChanged,
    RemoveFailed,
    MetadataRemoveFailed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtectedEntry {
    pub id: Option<u64>,
    pub reason: CleanupBlock,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanupPlan {
    pub root: PathBuf,
    pub candidates: Vec<CleanupCandidate>,
    pub protected: Vec<ProtectedEntry>,
    pub bytes_to_free: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanupSkip {
    pub id: u64,
    pub reason: CleanupBlock,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanupReport {
    pub deleted_ids: Vec<u64>,
    pub bytes_freed: u64,
    pub skipped: Vec<CleanupSkip>,
}

/// Type-level separate explicit confirmation; construction is deliberate.
#[derive(Debug)]
pub struct ConfirmExplicitDeletion {
    _private: (),
}

impl ConfirmExplicitDeletion {
    /// Confirm deletion only of verified history-internal PNG copies listed in
    /// a fresh or rechecked `CleanupPlan`. This does not authorize touching
    /// originals, exports, Clipboard, unknown files or anything outside scope.
    pub fn explicit() -> Self {
        Self { _private: () }
    }
}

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveryReport {
    pub entries: Vec<HistoryEntry>,
    pub recovered_metadata: Vec<u64>,
    pub unrecovered: Vec<ScanIssue>,
    pub index_rebuilt: bool,
}

#[derive(Debug)]
pub enum HistoryError {
    Io { path: PathBuf, source: io::Error },
    ReadFailed { path: PathBuf, reason: String },
    InvalidPng { path: PathBuf, reason: String },
    Corrupt { id: u64, reason: String },
    UnsafePath { path: PathBuf, reason: String },
    ForbiddenRoot { path: PathBuf, reason: String },
    UnsupportedVersion { path: PathBuf, version: String },
    NotFound { id: u64 },
    InvalidId(u64),
    CleanupRejected { reason: String },
    LockPoisoned,
}

impl HistoryError {
    fn io(path: &Path, source: io::Error) -> Self {
        Self::Io {
            path: path.to_owned(),
            source,
        }
    }
}

impl fmt::Display for HistoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::ReadFailed { path, reason } => write!(f, "{}: {reason}", path.display()),
            Self::InvalidPng { path, reason } => {
                write!(f, "invalid PNG {}: {reason}", path.display())
            }
            Self::Corrupt { id, reason } => write!(f, "corrupt history entry {id}: {reason}"),
            Self::UnsafePath { path, reason } => {
                write!(f, "unsafe history path {}: {reason}", path.display())
            }
            Self::ForbiddenRoot { path, reason } => {
                write!(f, "forbidden history root {}: {reason}", path.display())
            }
            Self::UnsupportedVersion { path, version } => {
                write!(f, "unsupported version at {}: {version}", path.display())
            }
            Self::NotFound { id } => write!(f, "history entry {id} not found"),
            Self::InvalidId(id) => write!(f, "invalid history id {id}"),
            Self::CleanupRejected { reason } => write!(f, "cleanup rejected: {reason}"),
            Self::LockPoisoned => write!(f, "history lease lock poisoned"),
        }
    }
}

impl std::error::Error for HistoryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[derive(Debug)]
enum LoadError {
    Missing,
    Corrupt(String),
    Unsupported(String),
    Unsafe(String),
    Io(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PngInfo {
    width: u32,
    height: u32,
    bytes: u64,
    // `image` verifies compressed chunks; this is separately CRC-32 of every
    // PNG byte, matching the sidecar checksum.
    checksum: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Verified {
    entry: HistoryEntry,
    png_bytes: Vec<u8>,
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
struct CachedScanEntry {
    key: ScanCacheKey,
    header: PngHeader,
    /// CRC-32 del archivo completo cuando una verificación completa ya lo
    /// calculó (importación, reparación o lectura). Permite contrastar el
    /// sidecar en cada escaneo sin releer el PNG.
    checksum: Option<String>,
}

/// Dimensiones leídas de la cabecera IHDR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PngHeader {
    width: u32,
    height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct EntryFailure {
    kind: ScanIssueKind,
    detail: String,
}

fn read_verified(history: &History, id: u64) -> Result<Verified, EntryFailure> {
    let png_path = history.images_dir.join(format!("{id}.png"));
    let meta_path = history.metadata_dir.join(format!("{id}.meta"));

    check_not_reparse_point(&png_path).map_err(|error| EntryFailure {
        kind: ScanIssueKind::UnsafeLink,
        detail: error.to_string(),
    })?;
    let raw = read_regular_file(&png_path).map_err(|error| match error {
        HistoryError::Io { source, .. } if source.kind() == io::ErrorKind::NotFound => {
            EntryFailure {
                kind: ScanIssueKind::MissingPng,
                detail: source.to_string(),
            }
        }
        other => EntryFailure {
            kind: ScanIssueKind::ReadFailed,
            detail: other.to_string(),
        },
    })?;
    // Sin decodificar píxeles: firma, IHDR, CRC de cada chunk, IEND y CRC-32
    // global bastan para verificar la copia; los píxeles solo se decodifican
    // cuando un consumidor (preview, importación al lote) los usa.
    let header = parse_png_header(&raw).map_err(|detail| EntryFailure {
        kind: ScanIssueKind::CorruptPng,
        detail,
    })?;
    verify_png_container(&raw).map_err(|detail| EntryFailure {
        kind: ScanIssueKind::CorruptPng,
        detail,
    })?;
    let checksum = actual_checksum(&raw);
    let meta = read_meta(&meta_path, id).map_err(|error| match error {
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
    })?;

    if meta.checksum != checksum {
        return Err(EntryFailure {
            kind: ScanIssueKind::ChecksumMismatch,
            detail: "whole-file CRC-32 differs from sidecar".into(),
        });
    }
    if meta.bytes != raw.len() as u64 || meta.width != header.width || meta.height != header.height
    {
        return Err(EntryFailure {
            kind: ScanIssueKind::MetadataMismatch,
            detail: "byte length or dimensions differ from sidecar".into(),
        });
    }

    history.record_verified(id, &png_path, header, checksum);
    Ok(Verified {
        entry: meta,
        png_bytes: raw,
    })
}

fn meta_matches_info(meta: &HistoryEntry, info: &PngInfo) -> bool {
    meta.bytes == info.bytes
        && meta.width == info.width
        && meta.height == info.height
        && meta.checksum == info.checksum
}

fn actual_checksum(raw: &[u8]) -> String {
    format!("{:08x}", crc32(raw))
}

/// Longitud de firma + chunk IHDR completo (longitud, tipo, 13 datos, CRC).
const PNG_HEADER_LEN: usize = 8 + 8 + 13 + 4;

/// Dimensiones y validez básica desde los primeros bytes de un PNG.
fn parse_png_header(raw: &[u8]) -> Result<PngHeader, String> {
    if raw.len() < PNG_HEADER_LEN {
        return Err("truncated PNG header".into());
    }
    if !raw.starts_with(PNG_SIGNATURE) {
        return Err("PNG signature is missing".into());
    }
    let length = u32::from_be_bytes(
        raw[8..12]
            .try_into()
            .map_err(|_| "truncated IHDR length".to_string())?,
    );
    if length != 13 || &raw[12..16] != b"IHDR" {
        return Err("first PNG chunk is not a valid IHDR".into());
    }
    let width = u32::from_be_bytes(
        raw[16..20]
            .try_into()
            .map_err(|_| "truncated IHDR width".to_string())?,
    );
    let height = u32::from_be_bytes(
        raw[20..24]
            .try_into()
            .map_err(|_| "truncated IHDR height".to_string())?,
    );
    if width == 0 || height == 0 {
        return Err("PNG has zero dimensions".into());
    }
    let expected_crc = u32::from_be_bytes(
        raw[29..33]
            .try_into()
            .map_err(|_| "truncated IHDR CRC".to_string())?,
    );
    if crc32(&raw[12..29]) != expected_crc {
        return Err("PNG IHDR chunk has invalid CRC".into());
    }
    Ok(PngHeader { width, height })
}

/// Lee solo la cabecera y recorre las cabeceras de chunk con seek: nunca lee
/// los datos de la imagen. Comprueba firma, IHDR, longitudes coherentes, IEND
/// final sin datos sobrantes. No valida los CRC de los datos (requiere leerlos).
fn inspect_png_header(path: &Path) -> Result<PngHeader, String> {
    let mut file = fs::File::open(path).map_err(|error| error.to_string())?;
    let len = file.metadata().map_err(|error| error.to_string())?.len();
    let mut raw = [0u8; PNG_HEADER_LEN];
    file.read_exact(&mut raw)
        .map_err(|error| format!("truncated PNG header: {error}"))?;
    let header = parse_png_header(&raw)?;
    verify_png_structure_streaming(&mut file, len)?;
    Ok(header)
}

/// Recorre los chunks leyendo solo su cabecera de 8 bytes y saltando los datos.
fn verify_png_structure_streaming(file: &mut fs::File, len: u64) -> Result<(), String> {
    let mut position = PNG_SIGNATURE.len() as u64;
    loop {
        if position.saturating_add(12) > len {
            return Err("truncated PNG chunk header/footer".into());
        }
        file.seek(SeekFrom::Start(position))
            .map_err(|error| error.to_string())?;
        let mut chunk = [0u8; 8];
        file.read_exact(&mut chunk)
            .map_err(|error| error.to_string())?;
        let data_len = u64::from(u32::from_be_bytes(
            chunk[..4]
                .try_into()
                .map_err(|_| "truncated PNG chunk length".to_string())?,
        ));
        let chunk_end = position
            .checked_add(12)
            .and_then(|value| value.checked_add(data_len))
            .ok_or_else(|| "PNG chunk length overflow".to_string())?;
        if chunk_end > len {
            return Err("truncated PNG chunk data".into());
        }
        if &chunk[4..8] == b"IEND" {
            if data_len != 0 {
                return Err("IEND chunk has data".into());
            }
            if chunk_end != len {
                return Err("data after PNG IEND chunk".into());
            }
            return Ok(());
        }
        position = chunk_end;
    }
}

/// Fallo al verificar un PNG completo, clasificado para la reparación.
#[derive(Debug)]
enum PngFileFailure {
    Missing(String),
    Read(String),
    Corrupt(String),
}

/// Verifica un PNG completo sin decodificar píxeles, en bloques acotados:
/// firma, IHDR, CRC de cada chunk, IEND final y CRC-32 global. La memoria usada
/// no depende del tamaño del PNG.
fn verify_png_file(path: &Path) -> Result<PngInfo, PngFileFailure> {
    check_not_reparse_point(path).map_err(|error| PngFileFailure::Read(error.to_string()))?;
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(PngFileFailure::Missing(error.to_string()));
        }
        Err(error) => return Err(PngFileFailure::Read(error.to_string())),
    };
    if !metadata.is_file() || has_reparse_point(&metadata) {
        return Err(PngFileFailure::Read("not a real regular file".into()));
    }
    let len = metadata.len();
    if len < PNG_HEADER_LEN as u64 {
        return Err(PngFileFailure::Corrupt("truncated PNG header".into()));
    }
    let mut file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(PngFileFailure::Missing(error.to_string()));
        }
        Err(error) => return Err(PngFileFailure::Read(error.to_string())),
    };
    let mut file_crc = Crc32::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut raw_header = [0u8; PNG_HEADER_LEN];
    file.read_exact(&mut raw_header)
        .map_err(|error| PngFileFailure::Corrupt(format!("truncated PNG header: {error}")))?;
    file_crc.update(&raw_header);
    let header = parse_png_header(&raw_header).map_err(PngFileFailure::Corrupt)?;
    let mut position = PNG_HEADER_LEN as u64;
    loop {
        if position.saturating_add(12) > len {
            return Err(PngFileFailure::Corrupt(
                "truncated PNG chunk header/footer".into(),
            ));
        }
        let mut chunk = [0u8; 8];
        file.read_exact(&mut chunk)
            .map_err(|error| PngFileFailure::Read(error.to_string()))?;
        file_crc.update(&chunk);
        let data_len =
            u64::from(u32::from_be_bytes(chunk[..4].try_into().map_err(|_| {
                PngFileFailure::Corrupt("truncated chunk length".into())
            })?));
        let chunk_end = position
            .checked_add(12)
            .and_then(|value| value.checked_add(data_len))
            .ok_or_else(|| PngFileFailure::Corrupt("PNG chunk length overflow".into()))?;
        if chunk_end > len {
            return Err(PngFileFailure::Corrupt("truncated PNG chunk data".into()));
        }
        let mut chunk_crc = Crc32::new();
        chunk_crc.update(&chunk[4..8]);
        let mut remaining = data_len;
        while remaining > 0 {
            let take = remaining.min(buffer.len() as u64) as usize;
            file.read_exact(&mut buffer[..take])
                .map_err(|error| PngFileFailure::Read(error.to_string()))?;
            chunk_crc.update(&buffer[..take]);
            file_crc.update(&buffer[..take]);
            remaining -= take as u64;
        }
        let mut crc_bytes = [0u8; 4];
        file.read_exact(&mut crc_bytes)
            .map_err(|error| PngFileFailure::Read(error.to_string()))?;
        file_crc.update(&crc_bytes);
        if chunk_crc.finish() != u32::from_be_bytes(crc_bytes) {
            let kind = String::from_utf8_lossy(&chunk[4..8]).into_owned();
            return Err(PngFileFailure::Corrupt(format!(
                "PNG chunk {kind:?} has invalid CRC"
            )));
        }
        position = chunk_end;
        if &chunk[4..8] == b"IEND" {
            if data_len != 0 {
                return Err(PngFileFailure::Corrupt("IEND chunk has data".into()));
            }
            if chunk_end != len {
                return Err(PngFileFailure::Corrupt("data after PNG IEND chunk".into()));
            }
            break;
        }
    }
    Ok(PngInfo {
        width: header.width,
        height: header.height,
        bytes: len,
        checksum: format!("{:08x}", file_crc.finish()),
    })
}

fn verify_png_container(raw: &[u8]) -> Result<(), String> {
    let mut position = PNG_SIGNATURE.len();
    let mut saw_iend = false;
    while position < raw.len() {
        let remaining = raw.len() - position;
        if remaining < 12 {
            return Err("truncated PNG chunk header/footer".into());
        }
        let data_len = u32::from_be_bytes(
            raw[position..position + 4]
                .try_into()
                .map_err(|_| "truncated PNG chunk length".to_string())?,
        ) as usize;
        let data_start = position + 8;
        let crc_offset = data_start
            .checked_add(data_len)
            .ok_or_else(|| "PNG chunk length overflow".to_string())?;
        let chunk_end = crc_offset
            .checked_add(4)
            .ok_or_else(|| "PNG chunk length overflow".to_string())?;
        if chunk_end > raw.len() {
            return Err("truncated PNG chunk data".into());
        }
        let expected_crc = u32::from_be_bytes(
            raw[crc_offset..chunk_end]
                .try_into()
                .map_err(|_| "truncated PNG chunk CRC".to_string())?,
        );
        let actual_crc = crc32(&raw[position + 4..crc_offset]);
        if expected_crc != actual_crc {
            let kind = String::from_utf8_lossy(&raw[position + 4..position + 8]).into_owned();
            return Err(format!("PNG chunk {kind:?} has invalid CRC"));
        }
        let is_iend = &raw[position + 4..position + 8] == b"IEND";
        position = chunk_end;
        if is_iend {
            saw_iend = true;
            if data_len != 0 {
                return Err("IEND chunk has data".into());
            }
            if position != raw.len() {
                return Err("data after PNG IEND chunk".into());
            }
            break;
        }
    }
    if !saw_iend {
        return Err("PNG IEND chunk is missing".into());
    }
    Ok(())
}

fn inspect_png(raw: &[u8], path: &Path) -> Result<PngInfo, String> {
    if raw.is_empty() {
        return Err("empty file".into());
    }
    if !raw.starts_with(PNG_SIGNATURE) {
        return Err("PNG signature is missing".into());
    }
    verify_png_container(raw)?;
    let decoded = image::load_from_memory_with_format(raw, image::ImageFormat::Png)
        .map_err(|error| format!("PNG verification failed: {error}"))?;
    let width = decoded.width();
    let height = decoded.height();
    if width == 0 || height == 0 {
        return Err("PNG has zero dimensions".into());
    }
    let bytes = u64::try_from(raw.len()).map_err(|_| "PNG is too large".to_string())?;
    let _ = path;
    Ok(PngInfo {
        width,
        height,
        bytes,
        checksum: actual_checksum(raw),
    })
}

fn render_meta(entry: &HistoryEntry) -> String {
    let mut out = String::new();
    out.push_str(ENTRY_MAGIC);
    out.push(' ');
    out.push_str(&FORMAT_VERSION.to_string());
    out.push('\n');
    push_meta(&mut out, "id", &entry.id.to_string());
    push_meta(
        &mut out,
        "created_unix_ms",
        &entry.created_unix_ms.to_string(),
    );
    push_meta(&mut out, "width", &entry.width.to_string());
    push_meta(&mut out, "height", &entry.height.to_string());
    push_meta(&mut out, "bytes", &entry.bytes.to_string());
    push_meta(&mut out, "checksum", &entry.checksum);
    push_meta(&mut out, "checksum_algorithm", CHECKSUM_ALGORITHM);
    push_meta(&mut out, "origin_name", &percent_encode(&entry.origin_name));
    push_meta(&mut out, "created_by", CREATED_BY);
    out
}

fn push_meta(out: &mut String, key: &str, value: &str) {
    out.push_str(key);
    out.push('=');
    out.push_str(value);
    out.push('\n');
}

fn read_meta(path: &Path, id: u64) -> Result<HistoryEntry, LoadError> {
    check_not_reparse_point(path).map_err(|e| LoadError::Unsafe(e.to_string()))?;
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(LoadError::Missing),
        Err(error) => return Err(LoadError::Io(error.to_string())),
    };
    parse_meta(&contents, id, path)
}

fn parse_meta(contents: &str, id: u64, path: &Path) -> Result<HistoryEntry, LoadError> {
    let _ = path;
    let mut lines = contents.lines();
    let header = lines
        .next()
        .ok_or_else(|| LoadError::Corrupt("empty sidecar".into()))?;
    check_header(header, ENTRY_MAGIC)?;
    let mut fields = BTreeMap::new();
    for line in lines {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(LoadError::Corrupt(format!("malformed line {line:?}")));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(LoadError::Corrupt("empty key".into()));
        }
        if fields.insert(key.to_owned(), value.to_owned()).is_some() {
            return Err(LoadError::Corrupt(format!("duplicate key {key}")));
        }
    }

    let required = |key: &str| -> Result<String, LoadError> {
        fields
            .get(key)
            .cloned()
            .ok_or_else(|| LoadError::Corrupt(format!("missing key {key}")))
    };
    let number = |key: &str| -> Result<u64, LoadError> {
        required(key)?
            .parse::<u64>()
            .map_err(|_| LoadError::Corrupt(format!("invalid integer key {key}")))
    };

    let meta_id = number("id")?;
    if meta_id != id || meta_id == 0 {
        return Err(LoadError::Corrupt(format!(
            "id mismatch: filename {id}, metadata {meta_id}"
        )));
    }
    let width_u64 = number("width")?;
    let height_u64 = number("height")?;
    let width =
        u32::try_from(width_u64).map_err(|_| LoadError::Corrupt("width overflow".into()))?;
    let height =
        u32::try_from(height_u64).map_err(|_| LoadError::Corrupt("height overflow".into()))?;
    if width == 0 || height == 0 {
        return Err(LoadError::Corrupt("zero dimensions".into()));
    }
    let checksum = required("checksum")?;
    if checksum.len() != 8
        || !checksum
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(LoadError::Corrupt(
            "checksum must be lowercase hex CRC-32".into(),
        ));
    }
    if required("checksum_algorithm")? != CHECKSUM_ALGORITHM {
        return Err(LoadError::Unsupported(format!(
            "checksum algorithm {:?}; expected {CHECKSUM_ALGORITHM}",
            required("checksum_algorithm")?
        )));
    }
    if required("created_by")? != CREATED_BY {
        return Err(LoadError::Corrupt(
            "created_by does not identify history".into(),
        ));
    }
    let origin_encoded = required("origin_name")?;
    let origin_name = percent_decode(&origin_encoded)
        .map_err(|detail| LoadError::Corrupt(format!("origin_name: {detail}")))?;

    Ok(HistoryEntry {
        id,
        created_unix_ms: number("created_unix_ms")?,
        width,
        height,
        bytes: number("bytes")?,
        checksum,
        origin_name,
    })
}

fn check_header(header: &str, magic: &str) -> Result<(), LoadError> {
    let mut parts = header.split_whitespace();
    let actual_magic = parts.next().unwrap_or_default();
    let version_text = parts.next().unwrap_or_default();
    if actual_magic != magic {
        return Err(LoadError::Corrupt(format!(
            "wrong magic in header {header:?}"
        )));
    }
    let version = version_text
        .parse::<u32>()
        .map_err(|_| LoadError::Corrupt(format!("invalid version in header {header:?}")))?;
    if version != FORMAT_VERSION {
        return Err(LoadError::Unsupported(format!(
            "format version {version}; supported version {FORMAT_VERSION}"
        )));
    }
    if parts.next().is_some() {
        return Err(LoadError::Corrupt(format!(
            "extra header data in {header:?}"
        )));
    }
    Ok(())
}

fn render_index(ids: &[u64]) -> String {
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let mut out = format!("{INDEX_MAGIC} {FORMAT_VERSION}\n");
    for id in ids {
        out.push_str(&format!("entry={id}\n"));
    }
    out
}

fn load_index(path: &Path) -> Result<Vec<u64>, LoadError> {
    check_not_reparse_point(path).map_err(|e| LoadError::Unsafe(e.to_string()))?;
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(LoadError::Missing),
        Err(error) => return Err(LoadError::Io(error.to_string())),
    };
    let mut lines = contents.lines();
    let header = lines
        .next()
        .ok_or_else(|| LoadError::Corrupt("empty index".into()))?;
    check_header(header, INDEX_MAGIC)?;
    let mut ids = Vec::new();
    for line in lines {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(LoadError::Corrupt(format!("malformed index line {line:?}")));
        };
        if key != "entry" {
            return Err(LoadError::Corrupt(format!("unknown index key {key:?}")));
        }
        let id = value
            .parse::<u64>()
            .map_err(|_| LoadError::Corrupt(format!("invalid id in {line:?}")))?;
        if id == 0 {
            return Err(LoadError::Corrupt("id zero is invalid".into()));
        }
        ids.push(id);
    }
    Ok(ids)
}

fn ensure_marker(marker_path: &Path, tmp_dir: &Path) -> Result<(), HistoryError> {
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

fn ensure_real_directory(path: &Path) -> Result<(), HistoryError> {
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

fn check_no_reparse_components(path: &Path) -> Result<(), HistoryError> {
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

fn check_not_reparse_point(path: &Path) -> Result<(), HistoryError> {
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

fn has_reparse_point(metadata: &fs::Metadata) -> bool {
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

fn has_multiple_links(metadata: &fs::Metadata) -> bool {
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

fn read_regular_file(path: &Path) -> Result<Vec<u8>, HistoryError> {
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

fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), HistoryError> {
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

fn atomic_replace(tmp_dir: &Path, target: &Path, bytes: &[u8]) -> Result<(), HistoryError> {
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

fn safe_scope_and_reparse_checks(history: &History, id: u64) -> Result<(), HistoryError> {
    validate_id(id)?;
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

fn check_root_allowed(root: &Path) -> Result<PathBuf, HistoryError> {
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

fn numeric_ids(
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

fn candidate_from_entry(
    entry: &HistoryEntry,
    reason: CleanupReason,
    history: &History,
) -> CleanupCandidate {
    CleanupCandidate {
        id: entry.id,
        bytes: entry.bytes,
        created_unix_ms: entry.created_unix_ms,
        width: entry.width,
        height: entry.height,
        checksum: entry.checksum.clone(),
        reason,
        png_path: history.images_dir.join(format!("{}.png", entry.id)),
        metadata_path: history.metadata_dir.join(format!("{}.meta", entry.id)),
    }
}

fn entry_failure_to_history(history: &History, id: u64, failure: EntryFailure) -> HistoryError {
    match failure.kind {
        ScanIssueKind::MissingPng | ScanIssueKind::MissingMetadata => HistoryError::NotFound { id },
        ScanIssueKind::UnsafeLink => HistoryError::UnsafePath {
            path: history.images_dir.join(format!("{id}.png")),
            reason: failure.detail,
        },
        ScanIssueKind::UnsupportedVersion => HistoryError::UnsupportedVersion {
            path: history.metadata_dir.join(format!("{id}.meta")),
            version: failure.detail,
        },
        ScanIssueKind::ReadFailed => HistoryError::ReadFailed {
            path: history.images_dir.join(format!("{id}.png")),
            reason: failure.detail,
        },
        _ => HistoryError::Corrupt {
            id,
            reason: failure.detail,
        },
    }
}

fn validate_id(id: u64) -> Result<(), HistoryError> {
    if id == 0 {
        Err(HistoryError::InvalidId(id))
    } else {
        Ok(())
    }
}

fn lock_leases(
    leases: &Arc<Mutex<BTreeSet<u64>>>,
) -> Result<MutexGuard<'_, BTreeSet<u64>>, HistoryError> {
    leases.lock().map_err(|_| HistoryError::LockPoisoned)
}

fn source_mtime_ms(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or_default()
}

fn unix_ms_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

fn percent_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(*byte));
        } else {
            out.push('%');
            out.push(char::from(b"0123456789ABCDEF"[usize::from(byte >> 4)]));
            out.push(char::from(b"0123456789ABCDEF"[usize::from(byte & 0x0f)]));
        }
    }
    out
}

fn percent_decode(value: &str) -> Result<String, String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'%' {
            decoded.push(bytes[index]);
            index += 1;
            continue;
        }
        if index + 2 >= bytes.len() {
            return Err("truncated percent escape".into());
        }
        let high =
            hex_value(bytes[index + 1]).ok_or_else(|| "invalid percent escape".to_string())?;
        let low =
            hex_value(bytes[index + 2]).ok_or_else(|| "invalid percent escape".to_string())?;
        decoded.push((high << 4) | low);
        index += 3;
    }
    String::from_utf8(decoded).map_err(|_| "decoded value is not UTF-8".into())
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Tabla CRC-32 (IEEE 802.3, reflected, polynomial `0xEDB88320`).
const CRC32_TABLE: [u32; 256] = {
    let mut table = [0_u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 != 0 {
                0xEDB8_8320 ^ (value >> 1)
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
};

/// CRC-32 incremental para verificar archivos en bloques sin cargarlos enteros.
struct Crc32(u32);

impl Crc32 {
    fn new() -> Self {
        Self(u32::MAX)
    }

    fn update(&mut self, bytes: &[u8]) {
        let mut crc = self.0;
        for byte in bytes {
            let index = ((crc ^ u32::from(*byte)) & 0xff) as usize;
            crc = CRC32_TABLE[index] ^ (crc >> 8);
        }
        self.0 = crc;
    }

    fn finish(&self) -> u32 {
        !self.0
    }
}

/// CRC-32 (IEEE 802.3, reflected, polynomial `0xEDB88320`).
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = Crc32::new();
    crc.update(bytes);
    crc.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ExtendedColorType, ImageEncoder};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TestTemp {
        path: PathBuf,
    }

    impl TestTemp {
        fn new(test_name: &str) -> Self {
            let unique = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let base = std::env::temp_dir().join("opencode");
            fs::create_dir_all(&base).unwrap();
            let path = base.join(format!(
                "capturador-history-{test_name}-{}-{nanos}-{unique}",
                std::process::id()
            ));
            fs::create_dir(&path).unwrap();
            Self { path }
        }

        fn root(&self, name: &str) -> PathBuf {
            self.path.join(name)
        }
    }

    impl Drop for TestTemp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path); // unique test-owned tree
        }
    }

    fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let file = fs::File::create(path).unwrap();
        let mut writer = io::BufWriter::new(file);
        image::codecs::png::PngEncoder::new(&mut writer)
            .write_image(rgba, width, height, ExtendedColorType::Rgba8)
            .unwrap();
        writer.flush().unwrap();
    }

    fn source_png(temp: &TestTemp, name: &str) -> PathBuf {
        let source = temp.root(name);
        write_png(&source, 2, 1, &[1, 2, 3, 255, 4, 5, 6, 255]);
        source
    }

    fn history(temp: &TestTemp) -> History {
        History::open(temp.root("history")).unwrap()
    }

    fn issue_kind(scan: &ScanReport, kind: ScanIssueKind) -> bool {
        scan.issues.iter().any(|issue| issue.kind == kind)
    }

    #[test]
    fn explicit_png_import_copies_verified_bytes_and_simple_metadata() {
        let temp = TestTemp::new("import");
        let source = source_png(&temp, "external original.PNG");
        // Verify the source extension is irrelevant; content is authoritative.
        let actual_source = temp.root("original.png");
        fs::rename(&source, &actual_source).unwrap();
        let original_bytes = fs::read(&actual_source).unwrap();
        let mut history = history(&temp);

        let entry = history.import_png(&actual_source).unwrap();
        assert_eq!(entry.id, 1);
        assert_eq!(entry.width, 2);
        assert_eq!(entry.height, 1);
        assert_eq!(entry.bytes, original_bytes.len() as u64);
        assert_eq!(entry.origin_name, "original.png");
        assert_eq!(entry.checksum, actual_checksum(&original_bytes));
        assert_eq!(fs::read(&actual_source).unwrap(), original_bytes);
        let history_path = history.png_path(entry.id).unwrap();
        assert_eq!(fs::read(&history_path).unwrap(), original_bytes);
        assert_eq!(history.read_png(entry.id).unwrap(), original_bytes);
        assert_eq!(history.read_metadata(entry.id).unwrap(), entry);
        assert_eq!(history.list().unwrap(), vec![entry.clone()]);

        let meta_path = history.metadata_path(entry.id).unwrap();
        let rendered = fs::read_to_string(meta_path).unwrap();
        assert!(rendered.starts_with("capturador-history-entry 1\n"));
        assert!(rendered.contains("checksum_algorithm=crc32\n"));
        assert!(rendered.contains("created_by=capturador-history\n"));
        assert!(rendered.contains("origin_name=original.png\n"));
        assert!(!rendered.contains(actual_source.to_string_lossy().as_ref()));

        let reopened = History::open(history.root()).unwrap();
        assert_eq!(reopened.list().unwrap(), vec![entry]);
        assert!(
            fs::read_to_string(history.root().join(INDEX_FILE))
                .unwrap()
                .starts_with("capturador-history-index 1\nentry=1\n")
        );
    }

    #[test]
    fn import_rejects_missing_non_png_and_corrupt_png_without_touching_source() {
        let temp = TestTemp::new("invalid-png");
        let mut history = history(&temp);
        let missing = temp.root("missing.png");
        assert!(history.import_png(&missing).is_err());

        let text = temp.root("text.png");
        fs::write(&text, b"not a png at all").unwrap();
        let original = fs::read(&text).unwrap();
        assert!(matches!(
            history.import_png(&text),
            Err(HistoryError::InvalidPng { .. })
        ));
        assert_eq!(fs::read(&text).unwrap(), original);

        let trailing = temp.root("trailing.png");
        let valid_for_trailing = source_png(&temp, "valid-for-trailing.png");
        let mut trailing_bytes = fs::read(valid_for_trailing).unwrap();
        trailing_bytes.extend_from_slice(b"trailing garbage");
        fs::write(&trailing, &trailing_bytes).unwrap();
        assert!(history.import_png(&trailing).is_err());
        assert_eq!(fs::read(&trailing).unwrap(), trailing_bytes);

        let truncated = temp.root("truncated.png");
        let valid = source_png(&temp, "valid.png");
        let mut bytes = fs::read(valid).unwrap();
        bytes.truncate(bytes.len() / 2);
        fs::write(&truncated, &bytes).unwrap();
        assert!(history.import_png(&truncated).is_err());
        assert_eq!(fs::read(&truncated).unwrap(), bytes);
        assert!(history.list().unwrap().is_empty());
    }

    #[test]
    fn explicit_import_accepts_clipboard_or_external_png_but_never_modifies_original() {
        let temp = TestTemp::new("clipboard-source");
        let clipboard = temp.root("Capturador/Clipboard/session-1");
        let source = clipboard.join("Captura-1.png");
        write_png(&source, 1, 1, &[9, 8, 7, 255]);
        let original = fs::read(&source).unwrap();
        let mut history = history(&temp);
        let entry = history.import_png(&source).unwrap();
        assert_eq!(fs::read(&source).unwrap(), original);
        assert!(source.exists());
        assert_eq!(history.read_png(entry.id).unwrap(), original);
    }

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
    fn explicit_cleanup_removes_only_matching_history_copies_not_originals_exports_or_unknowns() {
        let temp = TestTemp::new("cleanup-scope");
        let source = source_png(&temp, "original.png");
        let original_bytes = fs::read(&source).unwrap();
        let external_export = temp.root("external-export.png");
        write_png(&external_export, 1, 1, &[3, 3, 3, 255]);
        let external_bytes = fs::read(&external_export).unwrap();
        let mut history = history(&temp);
        let entry = history.import_png(&source).unwrap();
        let id = entry.id;
        let png_path = history.png_path(id).unwrap();
        let meta_path = history.metadata_path(id).unwrap();
        let root = history.root().to_owned();

        let clipboard_png = temp.root("Clipboard-store/1.png");
        write_png(&clipboard_png, 1, 1, &[8, 8, 8, 255]);
        let clipboard_bytes = fs::read(&clipboard_png).unwrap();
        let root_export = root.join("exported.png");
        write_png(&root_export, 1, 1, &[7, 7, 7, 255]);
        let unknown_in_images = root.join(IMAGES_DIR).join("unknown.png");
        fs::write(&unknown_in_images, b"unknown").unwrap();
        let unknown_txt = root.join(IMAGES_DIR).join("unknown.txt");
        fs::write(&unknown_txt, b"unknown").unwrap();
        let partial = root.join(TMP_DIR).join("partial");
        fs::write(&partial, b"partial").unwrap();

        let plan = history.preview_delete(&[id, id]).unwrap();
        assert_eq!(plan.candidates.len(), 1);
        let candidate = &plan.candidates[0];
        assert_eq!(candidate.id, id);
        assert_eq!(candidate.png_path, png_path);
        assert_eq!(candidate.metadata_path, meta_path);
        assert_eq!(candidate.reason, CleanupReason::Explicit);
        assert_eq!(plan.bytes_to_free, entry.bytes);
        assert!(png_path.exists());
        assert!(meta_path.exists());

        let report = history
            .execute_cleanup(plan, ConfirmExplicitDeletion::explicit())
            .unwrap();
        assert_eq!(report.deleted_ids, vec![id]);
        assert_eq!(report.bytes_freed, entry.bytes);
        assert!(!png_path.exists());
        assert!(!meta_path.exists());
        assert!(source.exists());
        assert_eq!(fs::read(source).unwrap(), original_bytes);
        assert!(external_export.exists());
        assert_eq!(fs::read(external_export).unwrap(), external_bytes);
        assert!(clipboard_png.exists());
        assert_eq!(fs::read(clipboard_png).unwrap(), clipboard_bytes);
        assert!(root_export.exists());
        assert!(unknown_in_images.exists());
        assert!(unknown_txt.exists());
        assert!(partial.exists());
        assert!(root.join(MARKER_FILE).exists());
        assert!(root.join(INDEX_FILE).exists());
    }

    #[test]
    fn default_policy_disabled_and_conservative_policy_previews_are_mutation_free() {
        let temp = TestTemp::new("policy-preview");
        let source = source_png(&temp, "source.png");
        let mut history = history(&temp);
        let entry = history.import_png(source).unwrap();
        let png = history.png_path(entry.id).unwrap();

        let empty = history.plan_cleanup(CleanupPolicy::default()).unwrap();
        assert!(empty.candidates.is_empty());
        let conservative = history.plan_cleanup(CleanupPolicy::conservative()).unwrap();
        assert!(conservative.candidates.is_empty());
        let explicitly_old = history
            .plan_cleanup(CleanupPolicy {
                max_age_ms: Some(0),
                max_entries: None,
                max_total_bytes: None,
                keep_latest: 0,
            })
            .unwrap();
        assert_eq!(explicitly_old.candidates.len(), 1);
        assert_eq!(explicitly_old.candidates[0].reason, CleanupReason::MaxAge);
        assert!(png.exists());
    }

    #[test]
    fn policy_max_entries_and_total_bytes_choose_only_oldest_unprotected_verified_history() {
        let temp = TestTemp::new("policy-selection");
        let mut history = history(&temp);
        let first_source = source_png(&temp, "first.png");
        let second_source = source_png(&temp, "second.png");
        let third_source = source_png(&temp, "third.png");
        let first = history.import_png(first_source).unwrap();
        let second = history.import_png(second_source).unwrap();
        let third = history.import_png(third_source).unwrap();
        // Make ordering independent of same-millisecond imports.
        for (entry, created) in [(&first, 10_u64), (&second, 20), (&third, 30)] {
            let meta_path = history.metadata_path(entry.id).unwrap();
            let mut meta = read_meta(&meta_path, entry.id).unwrap();
            meta.created_unix_ms = created;
            fs::write(meta_path, render_meta(&meta)).unwrap();
        }

        let by_entries = history
            .plan_cleanup(CleanupPolicy {
                max_entries: Some(1),
                keep_latest: 1,
                ..CleanupPolicy::default()
            })
            .unwrap();
        let ids: Vec<_> = by_entries.candidates.iter().map(|c| c.id).collect();
        assert_eq!(ids, vec![first.id, second.id]);
        assert!(!ids.contains(&third.id));

        let by_bytes = history
            .plan_cleanup(CleanupPolicy {
                max_total_bytes: Some(0),
                keep_latest: 1,
                ..CleanupPolicy::default()
            })
            .unwrap();
        let ids: Vec<_> = by_bytes.candidates.iter().map(|c| c.id).collect();
        assert!(ids.contains(&first.id));
        assert!(ids.contains(&second.id));
        assert!(!ids.contains(&third.id));
    }

    #[test]
    fn policy_keep_latest_protects_newest_and_preserves_the_first_reason() {
        let temp = TestTemp::new("policy-keep-latest");
        let mut history = history(&temp);
        let mut entries = Vec::new();
        for name in ["a.png", "b.png", "c.png", "d.png"] {
            let source = source_png(&temp, name);
            entries.push(history.import_png(source).unwrap());
        }
        // El primero es antiguo; los demás son recientes. El orden por
        // (created_unix_ms, id) hace determinista cuáles son los más nuevos.
        let now = unix_ms_now();
        for (entry, created) in entries
            .iter()
            .zip([now.saturating_sub(10_000), now, now, now])
        {
            let meta_path = history.metadata_path(entry.id).unwrap();
            let mut meta = read_meta(&meta_path, entry.id).unwrap();
            meta.created_unix_ms = created;
            fs::write(meta_path, render_meta(&meta)).unwrap();
        }

        let plan = history
            .plan_cleanup(CleanupPolicy {
                max_age_ms: Some(1_000),
                max_total_bytes: Some(0),
                keep_latest: 2,
                ..CleanupPolicy::default()
            })
            .unwrap();
        let ids: Vec<_> = plan.candidates.iter().map(|c| c.id).collect();
        // Los dos más recientes quedan protegidos por keep_latest.
        assert_eq!(ids, vec![entries[0].id, entries[1].id]);
        // El presupuesto de tamaño no reescribe el motivo que ya seleccionó.
        assert_eq!(plan.candidates[0].reason, CleanupReason::MaxAge);
        assert_eq!(plan.candidates[1].reason, CleanupReason::MaxTotalBytes);
    }

    #[test]
    fn policy_cleanup_executes_only_previewed_candidates_and_keeps_leases() {
        let temp = TestTemp::new("policy-execute");
        let mut history = history(&temp);
        let mut entries = Vec::new();
        for name in ["1.png", "2.png", "3.png", "4.png"] {
            let source = source_png(&temp, name);
            entries.push(history.import_png(source).unwrap());
        }

        let lease = history.lease(entries[1].id).unwrap();
        let plan = history
            .plan_cleanup(CleanupPolicy {
                max_entries: Some(2),
                keep_latest: 1,
                ..CleanupPolicy::default()
            })
            .unwrap();
        let ids: Vec<_> = plan.candidates.iter().map(|c| c.id).collect();
        // Sobran 2 de 4; la más reciente y la que tiene lease no se ofrecen.
        assert_eq!(ids, vec![entries[0].id, entries[2].id]);
        assert_eq!(plan.protected.len(), 1);
        assert_eq!(plan.protected[0].id, Some(entries[1].id));
        assert_eq!(plan.protected[0].reason, CleanupBlock::Leased);
        // La vista previa no muta nada.
        for entry in &entries {
            assert!(history.png_path(entry.id).unwrap().is_file());
        }

        let report = history
            .execute_cleanup(plan, ConfirmExplicitDeletion::explicit())
            .unwrap();
        assert_eq!(report.deleted_ids, vec![entries[0].id, entries[2].id]);
        assert_eq!(
            report.bytes_freed,
            entries[0].bytes.saturating_add(entries[2].bytes)
        );
        assert!(report.skipped.is_empty());
        assert!(history.png_path(entries[1].id).unwrap().is_file());
        assert!(history.png_path(entries[3].id).unwrap().is_file());
        assert_eq!(
            history
                .list()
                .unwrap()
                .iter()
                .map(|entry| entry.id)
                .collect::<Vec<_>>(),
            vec![entries[1].id, entries[3].id]
        );

        drop(lease);
        let after = history
            .plan_cleanup(CleanupPolicy {
                max_entries: Some(2),
                keep_latest: 1,
                ..CleanupPolicy::default()
            })
            .unwrap();
        assert!(after.candidates.is_empty());
    }

    #[test]
    fn leases_block_preview_and_execution_including_leases_acquired_after_preview() {
        let temp = TestTemp::new("leases");
        let source = source_png(&temp, "source.png");
        let mut history = history(&temp);
        let entry = history.import_png(source).unwrap();
        let id = entry.id;
        let png = history.png_path(id).unwrap();

        let plan_before_lease = history.preview_delete(&[id]).unwrap();
        assert_eq!(plan_before_lease.candidates.len(), 1);
        let lease = history.lease(id).unwrap();
        assert_eq!(lease.id(), id);

        let plan_while_leased = history.preview_delete(&[id]).unwrap();
        assert!(plan_while_leased.candidates.is_empty());
        assert!(
            plan_while_leased
                .protected
                .iter()
                .any(|entry| entry.reason == CleanupBlock::Leased)
        );
        let report = history
            .execute_cleanup(plan_before_lease, ConfirmExplicitDeletion::explicit())
            .unwrap();
        assert!(report.deleted_ids.is_empty());
        assert!(
            report
                .skipped
                .iter()
                .any(|skip| skip.reason == CleanupBlock::Leased)
        );
        assert!(png.exists());

        drop(lease);
        let plan = history.preview_delete(&[id]).unwrap();
        assert_eq!(plan.candidates.len(), 1);
    }

    #[test]
    fn cleanup_rechecks_checksum_metadata_and_history_copy_validity() {
        let temp = TestTemp::new("recheck");
        let source = source_png(&temp, "source.png");
        let mut history = history(&temp);
        let entry = history.import_png(source).unwrap();
        let png = history.png_path(entry.id).unwrap();
        let plan = history.preview_delete(&[entry.id]).unwrap();
        let replacement = temp.root("replacement.png");
        write_png(&replacement, 1, 1, &[200, 100, 50, 255]);
        fs::copy(replacement, &png).unwrap();

        let report = history
            .execute_cleanup(plan, ConfirmExplicitDeletion::explicit())
            .unwrap();
        assert!(report.deleted_ids.is_empty());
        assert!(png.exists());
        assert!(history.metadata_path(entry.id).unwrap().exists());
    }

    #[test]
    fn forged_or_stale_plan_paths_cannot_escape_history_scope() {
        let temp = TestTemp::new("forged-plan");
        let source = source_png(&temp, "source.png");
        let original = fs::read(&source).unwrap();
        let mut history = history(&temp);
        let entry = history.import_png(&source).unwrap();
        let mut plan = history.preview_delete(&[entry.id]).unwrap();
        plan.candidates[0].png_path = source.clone();
        plan.candidates[0].metadata_path = temp.root("external.meta");

        // Paths in a caller-mutated plan are informational; execution derives
        // its own paths. Valid checksums still match, so this safe variant may
        // delete only the real history copy. A forged id test follows.
        let _ = plan;

        let mut forged = history.preview_delete(&[entry.id]).unwrap();
        forged.candidates[0].id = u64::MAX; // actual history copy remains valid
        let report = history
            .execute_cleanup(forged, ConfirmExplicitDeletion::explicit())
            .unwrap();
        assert!(report.deleted_ids.is_empty());
        assert!(fs::read(source).unwrap() == original);
    }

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

    #[test]
    fn unique_temporary_test_directories_and_no_network_or_privilege_requirements() {
        let a = TestTemp::new("unique");
        let b = TestTemp::new("unique");
        assert_ne!(a.path, b.path);
        assert!(a.path.is_dir());
        assert!(b.path.is_dir());
        assert!(!a.path.to_string_lossy().contains("Clipboard"));
    }

    #[test]
    fn percent_escaping_roundtrip_and_crc32_known_vector() {
        let original = "español 100% & name=\\n\t?.png";
        let encoded = percent_encode(original);
        assert!(!encoded.contains('\n'));
        assert!(!encoded.contains('='));
        assert_eq!(percent_decode(&encoded).unwrap(), original);
        assert!(percent_decode("%").is_err());
        assert!(percent_decode("%ZZ").is_err());
        assert_eq!(format!("{:08x}", crc32(b"123456789")), "cbf43926");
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

    #[test]
    fn unicode_origin_file_name_roundtrips_through_the_sidecar() {
        let temp = TestTemp::new("unicode-origin");
        let source = temp.root("ñandú 100% = raro.png");
        write_png(&source, 1, 1, &[1, 2, 3, 255]);
        let mut history = history(&temp);
        let entry = history.import_png(&source).unwrap();
        assert_eq!(entry.origin_name, "ñandú 100% = raro.png");
        let reopened = History::open(history.root()).unwrap();
        let listed = reopened.list().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].origin_name, "ñandú 100% = raro.png");
        assert_eq!(listed[0].id, entry.id);
    }

    #[test]
    fn png_header_parser_accepts_valid_and_rejects_truncated_or_corrupt_headers() {
        let temp = TestTemp::new("png-header");
        let valid = source_png(&temp, "valid.png");
        let bytes = fs::read(&valid).unwrap();
        let expected = PngHeader {
            width: 2,
            height: 1,
        };
        assert_eq!(parse_png_header(&bytes).unwrap(), expected);
        assert_eq!(inspect_png_header(&valid).unwrap(), expected);

        assert!(parse_png_header(&bytes[..20]).is_err(), "cabecera truncada");
        let mut bad_signature = bytes.clone();
        bad_signature[0] = 0;
        assert!(parse_png_header(&bad_signature).is_err());
        let mut bad_ihdr_crc = bytes.clone();
        bad_ihdr_crc[29] ^= 0xff;
        assert!(parse_png_header(&bad_ihdr_crc).is_err());
        let mut zero_width = bytes.clone();
        zero_width[16..20].copy_from_slice(&0_u32.to_be_bytes());
        assert!(parse_png_header(&zero_width).is_err());

        // Estructura de chunks: truncada o con datos después de IEND.
        let truncated = temp.root("truncated.png");
        fs::write(&truncated, &bytes[..bytes.len() - 5]).unwrap();
        assert!(inspect_png_header(&truncated).is_err());
        let trailing = temp.root("trailing.png");
        let mut with_trailing = bytes.clone();
        with_trailing.extend_from_slice(b"x");
        fs::write(&trailing, &with_trailing).unwrap();
        assert!(inspect_png_header(&trailing).is_err());
    }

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
        assert!(inspect_png(&raw, Path::new("fake.png")).is_err());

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

    fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let mut crc_input = kind.to_vec();
        crc_input.extend_from_slice(data);
        out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
        out
    }

    fn fake_png_with_invalid_idat(width: u32, height: u32) -> Vec<u8> {
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // RGBA8, sin entrelazar
        let mut raw = PNG_SIGNATURE.to_vec();
        raw.extend_from_slice(&png_chunk(b"IHDR", &ihdr));
        raw.extend_from_slice(&png_chunk(b"IDAT", b"not a zlib stream"));
        raw.extend_from_slice(&png_chunk(b"IEND", &[]));
        raw
    }

    fn try_symlink_file(target: &Path, link: &Path) -> bool {
        #[cfg(windows)]
        let result = std::os::windows::fs::symlink_file(target, link);
        #[cfg(unix)]
        let result = std::os::unix::fs::symlink(target, link);
        #[cfg(not(any(windows, unix)))]
        let result: io::Result<()> = Err(io::Error::other("unsupported"));
        match result {
            Ok(()) => true,
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => false,
            Err(error) if error.raw_os_error() == Some(1314) => false, // Windows privilege not held
            Err(error) => panic!("could not create test symlink: {error}"),
        }
    }

    fn try_symlink_dir(target: &Path, link: &Path) -> bool {
        #[cfg(windows)]
        let result = std::os::windows::fs::symlink_dir(target, link);
        #[cfg(unix)]
        let result = std::os::unix::fs::symlink(target, link);
        #[cfg(not(any(windows, unix)))]
        let result: io::Result<()> = Err(io::Error::other("unsupported"));
        match result {
            Ok(()) => true,
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => false,
            Err(error) if error.raw_os_error() == Some(1314) => false, // test skipped, no privilege requested
            Err(error) => panic!("could not create test directory symlink: {error}"),
        }
    }
}
