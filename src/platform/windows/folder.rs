//! Unidades lógicas del sistema.

use std::path::{Path, PathBuf};

use windows_sys::Win32::Storage::FileSystem::GetLogicalDrives;

/// Raíces del sistema: una por letra de unidad presente en la máscara de
/// `GetLogicalDrives` (sin sondear cada letra ni mostrar avisos de unidades
/// vacías).
///
/// Si la máscara no devuelve ninguna unidad útil, se usa la raíz de la carpeta
/// actual en vez de inventar una letra.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "hoy solo lo usa folder_picker, que main.rs compila en pruebas"
    )
)]
pub fn logical_drives() -> Vec<PathBuf> {
    // SAFETY: GetLogicalDrives no recibe punteros ni retiene estado.
    let mask = unsafe { GetLogicalDrives() };
    let mut roots = Vec::new();
    for index in 0..26u32 {
        if mask & (1 << index) != 0 {
            let letter = (b'A' + index as u8) as char;
            roots.push(PathBuf::from(format!("{letter}:\\")));
        }
    }
    if !roots.is_empty() {
        return roots;
    }
    std::env::current_dir()
        .ok()
        .and_then(|path| path.ancestors().last().map(Path::to_path_buf))
        .into_iter()
        .collect()
}
