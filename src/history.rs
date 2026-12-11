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

//!
//! # Estructura del módulo
//!
//! El código se organiza por responsabilidad en `src/history/`:
//!
//! - `entry`: modelo de entradas (`HistoryEntry`), sidecar `metadata/<id>.meta`,
//!   índice derivado `index.txt` y lectura verificada de una entrada.
//! - `scan`: escaneo incremental con caché en memoria (clave ruta/mtime/tamaño)
//!   y diagnóstico de problemas mediante `ScanReport`.
//! - `png`: verificación estructural de PNG (firma, IHDR, chunks, IEND) y
//!   CRC-32, sin decodificar píxeles.
//! - `import`: importación de un PNG explícito como copia nueva del historial.
//! - `recovery`: recuperación/reparación de datos derivados a partir de PNG
//!   intactos; nunca borra ni repara PNG dañados.
//! - `retention`: leases en proceso, vistas previas de limpieza y ejecución
//!   conservadora con confirmación explícita.
//! - `layout`: comprobaciones de rutas y reparse points, marcador de raíz y
//!   escritura atómica.
//! - `error`: `HistoryError`.
//! - `test_support`: utilidades compartidas solo por las pruebas.
//!
//! La API pública se re-exporta desde este módulo, así que `crate::history::X`
//! sigue resolviendo como antes de la división.
#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API del historial ejercitada por las pruebas; la UI usa un subconjunto"
    )
)]

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use layout::{
    check_no_reparse_components, check_not_reparse_point, check_root_allowed, ensure_marker,
    ensure_real_directory,
};
use scan::CachedScanEntry;

mod entry;
mod error;
mod import;
mod layout;
mod png;
mod recovery;
mod retention;
mod scan;
#[cfg(test)]
mod test_support;

pub use entry::HistoryEntry;
pub use error::HistoryError;
#[allow(unused_imports)] // re-export de la API histórica del módulo
pub(crate) use crate::png::crc32;
pub use recovery::RecoveryReport;
#[allow(unused_imports)] // re-export de la API histórica del módulo
pub use retention::{
    CleanupBlock, CleanupCandidate, CleanupPlan, CleanupPolicy, CleanupReason, CleanupReport,
    CleanupSkip, ConfirmExplicitDeletion, LeaseGuard, ProtectedEntry,
};
#[allow(unused_imports)] // re-export de la API histórica del módulo
pub use scan::{ScanIssue, ScanIssueKind, ScanReport};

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

}

fn validate_id(id: u64) -> Result<(), HistoryError> {
    if id == 0 {
        Err(HistoryError::InvalidId(id))
    } else {
        Ok(())
    }
}

fn unix_ms_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}
