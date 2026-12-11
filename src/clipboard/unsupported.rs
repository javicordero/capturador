//! Portapapeles en hosts sin backend propio (macOS hasta F5).
//!
//! La API portable existe para que la UI compile, pero no hay serialización
//! nativa: cada publicación devuelve el error explícito del backend mock en
//! vez de fingir que copió.

use std::path::{Path, PathBuf};

use crate::platform::{ClipboardFormat, ClipboardOwner};

/// Secuencia del portapapeles del host (el mock no tiene contador: 0).
pub fn sequence() -> u32 {
    crate::platform::clipboard_sequence()
}

/// Sin backend de portapapeles no hay nada que serializar.
pub fn publish(
    _owner: &ClipboardOwner,
    _paths: &[PathBuf],
    _last: &Path,
    _expected_sequence: u32,
) -> Result<(), String> {
    Err("el portapapeles de este sistema aún no está implementado".to_string())
}

/// Sin backend de portapapeles no hay nada que serializar.
pub fn publish_paths(
    _owner: &ClipboardOwner,
    _paths: &[PathBuf],
    _expected_sequence: u32,
) -> Result<(), String> {
    Err("el portapapeles de este sistema aún no está implementado".to_string())
}

/// Mantiene el nombre del contrato aunque este host no prepare formatos.
#[allow(dead_code)]
fn formats() -> [ClipboardFormat; 0] {
    []
}
