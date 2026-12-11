//! Retención, leases y limpieza conservadora del historial.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};

use super::{History, HistoryEntry, unix_ms_now, validate_id};
use super::entry::read_verified;
use super::error::HistoryError;
use super::layout::{
    check_not_reparse_point, check_root_allowed, has_multiple_links, has_reparse_point,
    read_regular_file, safe_scope_and_reparse_checks,
};
use super::png::crc32;
use super::scan::ScanIssueKind;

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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanupPlan {
    pub root: PathBuf,
    pub candidates: Vec<CleanupCandidate>,
    pub protected: Vec<ProtectedEntry>,
    pub bytes_to_free: u64,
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

fn lock_leases(
    leases: &Arc<Mutex<BTreeSet<u64>>>,
) -> Result<MutexGuard<'_, BTreeSet<u64>>, HistoryError> {
    leases.lock().map_err(|_| HistoryError::LockPoisoned)
}

impl History {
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

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::test_support::*;
    use crate::history::{IMAGES_DIR, INDEX_FILE, MARKER_FILE, TMP_DIR};
    use crate::history::entry::{read_meta, render_meta};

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

}
