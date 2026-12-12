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

/// Tope agregado de los buffers que el overlay de región posee a la vez
/// (3 × [`MAX_SNAPSHOT_BYTES`], 384 MiB).
///
/// El chequeo por DIB deja pasar 128 MiB a cada uno, así que dos DIBs
/// (`original` + `dimmed`) más la salida RGBA podrían sumar 3× ese tope. Este
/// presupuesto los acota en conjunto y reserva lo que queda para el back buffer
/// de pintado: si no cabe, se pinta directo (mismos píxeles, sin doble búfer).
/// La superficie de redirección de DWM es del compositor y queda fuera.
pub(crate) const MAX_OVERLAY_BYTES: usize = 3 * MAX_SNAPSHOT_BYTES;

/// Bytes que puede ocupar el back buffer de pintado del overlay.
///
/// Con dos DIB de `width × height` ya vivos, el back buffer solo puede usar lo
/// que resta del presupuesto agregado, y nunca más que un frame completo (el
/// `dirty` siempre cabe en el cliente). Con los topes actuales (un DIB ≤ 128
/// MiB) el resultado siempre alcanza un frame completo; el tope se vuelve
/// efectivo si algún día sube el límite por DIB o se añade otro buffer.
pub(crate) fn overlay_paint_budget(width: u32, height: u32) -> usize {
    let frame = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    let two_dibs = frame.saturating_mul(2);
    MAX_OVERLAY_BYTES.saturating_sub(two_dibs).min(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_limit_is_per_buffer_and_accepts_up_to_8k() {
        assert!(check_snapshot_size(7680, 4320).is_ok());
        assert!(check_snapshot_size(8192, 4320).is_err()); // > 128 MiB
        assert!(check_snapshot_size(0, 0).is_ok());
    }

    #[test]
    fn overlay_budget_reserves_the_two_full_frame_dibs() {
        // 1080p / 4K / 8K: two DIBs fit and a full-frame paint buffer still fits.
        for (w, h) in [(1920u32, 1080u32), (3840, 2160), (7680, 4320)] {
            let frame = w as usize * h as usize * 4;
            assert_eq!(overlay_paint_budget(w, h), frame, "{w}x{h}");
            assert!(frame * 2 <= MAX_OVERLAY_BYTES, "{w}x{h}");
        }
    }

    #[test]
    fn overlay_budget_shrinks_as_frames_grow_and_never_overflows() {
        // Hypothetical 16K frame: 2 DIBs alone exceed the aggregate budget, so
        // no room is left for the paint buffer (degrade to direct painting).
        let (w, h) = (15360u32, 8640u32);
        assert_eq!(overlay_paint_budget(w, h), 0);
        // Extreme dimensions saturate instead of wrapping.
        assert_eq!(overlay_paint_budget(u32::MAX, u32::MAX), 0);
        assert_eq!(overlay_paint_budget(0, 0), 0);
    }

    #[test]
    fn overlay_budget_is_three_times_the_per_dib_limit() {
        assert_eq!(MAX_OVERLAY_BYTES, 3 * MAX_SNAPSHOT_BYTES);
        assert_eq!(MAX_OVERLAY_BYTES, 384 * 1024 * 1024);
    }
}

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
