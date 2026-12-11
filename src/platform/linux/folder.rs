//! Unidades lógicas del sistema en Linux.
//!
//! Stub honesto de L1: L3 listará /, el hogar y los montajes comunes
//! (/mnt, /media, /run/media) que existan. La raíz siempre existe en POSIX y es
//! la única respuesta que hoy no se inventa.
//!
//! Pendiente de compilar en un Linux real.

use std::path::PathBuf;

/// Raíz del sistema de archivos.
pub fn logical_drives() -> Vec<PathBuf> {
    vec![PathBuf::from("/")]
}
