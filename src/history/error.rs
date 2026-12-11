//! Error público del historial y su presentación.

use std::{
    fmt, io,
    path::{Path, PathBuf},
};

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
    pub(super) fn io(path: &Path, source: io::Error) -> Self {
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
