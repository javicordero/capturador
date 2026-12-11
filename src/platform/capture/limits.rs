//! Límites de memoria del subsistema de captura.
//!
//! Módulo puro: no importa `windows_sys` ni conoce tipos Win32.

/// Tope de bytes de *un* snapshot/DIB (128 MiB).
///
/// Cubre el rectángulo envolvente del escritorio virtual, así que disposiciones
/// muy dispersas fallan cerradas en vez de agotar la memoria del sistema.
/// Limita *un* snapshot/DIB: `original`, `dimmed`, la salida RGBA y la
/// superficie de redirección de DWM conviven, así que el pico agregado real es
/// ~4× este valor (docs del módulo).
pub(crate) const MAX_SNAPSHOT_BYTES: usize = 128 * 1024 * 1024;

/// Rechaza dimensiones cuyo buffer RGBA/BGRX no cabe en el presupuesto.
pub(crate) fn check_snapshot_size(width: u32, height: u32) -> Result<(), String> {
    let bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or("Las dimensiones del escritorio exceden el límite de memoria")?;
    if bytes > MAX_SNAPSHOT_BYTES {
        return Err(format!(
            "Escritorio virtual demasiado grande para capturarlo ({width} × {height} px)"
        ));
    }
    Ok(())
}
