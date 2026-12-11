//! Adaptador Linux de la superficie de portapapeles que usa la UI.
//!
//! `src/clipboard.rs` serializa capturas a formatos Win32 y es solo de Windows
//! hasta que L2 lo parta en `src/clipboard/{mod,windows,linux}.rs` (lo posee
//! otro worker). Este módulo conserva en Linux los tres puntos de entrada que
//! llama la UI y delega en el backend de portapapeles de la fachada, que sigue
//! siendo un stub honesto: publicar devuelve un error explícito, nunca un
//! éxito fingido. Se elimina cuando aterrice L2.
//!
//! No duplica serialización: en cuanto el backend Linux implemente
//! `ClipboardOwner::publish`, la publicación real llegará por aquí igual.

use std::path::{Path, PathBuf};

use crate::platform::{ClipboardOwner, clipboard_sequence};

/// Secuencia del portapapeles del escritorio (0 = desconocida en X11/Wayland).
pub fn sequence() -> u32 {
    clipboard_sequence()
}

/// Publica la captura `last` como imagen y `paths` como lista de archivos.
///
/// La serialización multi-formato es de `src/clipboard.rs` (Windows); aquí se
/// delega en el backend Linux con una lista vacía de formatos, que hoy
/// responde con el error de stub documentado.
pub fn publish(
    owner: &ClipboardOwner,
    paths: &[PathBuf],
    last: &Path,
    expected_sequence: u32,
) -> Result<(), String> {
    let _ = (paths, last);
    owner.publish(expected_sequence, &mut [])
}

/// Publica exactamente `paths` como lista de archivos.
pub fn publish_paths(
    owner: &ClipboardOwner,
    paths: &[PathBuf],
    expected_sequence: u32,
) -> Result<(), String> {
    let _ = paths;
    owner.publish(expected_sequence, &mut [])
}
