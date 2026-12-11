//! Errores e informes de carga, guardado y recuperación de preferencias.
//!
//! Los tipos son datos puros: describen el fallo o el resultado sin reparar ni
//! escribir nada. El original nunca se altera por construir uno de estos.

use std::{
    io,
    path::{Path, PathBuf},
};

use crate::preferences::json::Problem;
use crate::preferences::model::Preferences;

/// Fallo del motor. Ningún error implica que se haya alterado el original.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreferencesError {
    /// No hay directorio de datos del usuario (solo [`default_path`](crate::preferences::default_path)):
    /// falta `LOCALAPPDATA` en Windows o `HOME`/`XDG_DATA_HOME` en Linux.
    PathUnavailable,
    /// No se pudo leer, crear o escribir. El destino original no se borra.
    Io { path: PathBuf, message: String },
    /// Contenido o esquema **conocido** inválido. Original preservado.
    Corrupt { reason: String },
    /// `version` numérica entera más nueva. Original preservado.
    UnsupportedVersion { found: String, supported: u32 },
}

impl PreferencesError {
    pub(super) fn io(path: &Path, error: io::Error) -> Self {
        Self::Io {
            path: path.to_owned(),
            message: error.to_string(),
        }
    }
}

impl std::fmt::Display for PreferencesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PathUnavailable => {
                write!(f, "no hay un directorio de datos del usuario disponible")
            }
            Self::Io { path, message } => write!(f, "{}: {message}", path.display()),
            Self::Corrupt { reason } => write!(f, "preferencias corruptas: {reason}"),
            Self::UnsupportedVersion { found, supported } => write!(
                f,
                "version {found} no soportada; este motor soporta hasta {supported}; original conservado"
            ),
        }
    }
}

impl std::error::Error for PreferencesError {}

/// Estado de [`load`](crate::preferences::load); `preferences` son defectos salvo [`LoadStatus::Loaded`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadReport {
    /// Preferencias válidas, o defectos si no pudieron leerse.
    pub preferences: Preferences,
    /// Por qué se devolvieron esas preferencias; nunca se reparó el disco.
    pub status: LoadStatus,
}

/// Resultado no destructivo de leer un archivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadStatus {
    /// No existe; se devuelven defectos; no se crea nada.
    Missing,
    /// Archivo válido; claves desconocidas permanecen en disco, no en memoria.
    Loaded,
    /// Existe pero es incorrecto; original intacto; [`save`](crate::preferences::save) rechazará pisar.
    Corrupt { reason: String },
    /// `version` numérica entera superior; original intacto; [`save`](crate::preferences::save) rechaza.
    UnsupportedVersion { found: String, supported: u32 },
    /// No se pudo leer; original no se modifica. No es necesariamente corrupto.
    IoError { message: String },
}

/// Resultado explícito de recuperación; `backup` apunta a los bytes originales.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveredCorrupt {
    /// Copia exclusiva `.bak` creada antes de sustituir el original corrupto.
    pub backup: PathBuf,
    /// `true` si claves desconocidas pudieron salvarse del JSON recuperable.
    pub preserved_unknown_fields: bool,
}

/// Qué hizo [`save_recovering_corrupt`](crate::preferences::save_recovering_corrupt).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveRecovery {
    /// No hizo falta recuperación; equivale a [`save`](crate::preferences::save).
    Saved,
    /// El original corrupto fue respaldado y sustituido explícitamente.
    RecoveredCorrupt(RecoveredCorrupt),
}

pub(super) fn problem_to_error(problem: Problem) -> PreferencesError {
    match problem {
        Problem::Corrupt(reason) => PreferencesError::Corrupt { reason },
        Problem::UnsupportedVersion { found, supported } => {
            PreferencesError::UnsupportedVersion { found, supported }
        }
    }
}
