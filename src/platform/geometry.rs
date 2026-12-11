//! Matemática pura de DPI, tamaño de cliente y región redondeada.
//!
//! No depende de `rune` ni de `windows_sys`, así que puede probarse en
//! cualquier host. Estas funciones vivían en `platform.rs` y conservan sus
//! mismos tests.

/// Physical pixels per logical point for `dpi`. 0 (a window that cannot be queried) falls back
/// to 96 dpi, the same floor Rune's placement uses.
pub(crate) fn dpi_scale(dpi: u32) -> f64 {
    f64::from(if dpi == 0 { 96 } else { dpi }) / 96.0
}

/// Physical pixels of a client size in points at `dpi`, rounded the way Rune rounds
/// (`outer_size_for_content`) and never zero: Windows refuses a zero-sized window.
pub(crate) fn client_pixels(width_pt: f32, height_pt: f32, dpi: u32) -> (i32, i32) {
    let scale = dpi_scale(dpi);
    (
        (f64::from(width_pt.max(0.0)) * scale).round().max(1.0) as i32,
        (f64::from(height_pt.max(0.0)) * scale).round().max(1.0) as i32,
    )
}

/// What this window's own frame adds around its client area (`outer - client`), measured
/// instead of assumed: 0 for a borderless window, 24 x 64 px at 175 % for a captioned one.
/// Clamped at zero so an odd measurement never makes the fit shrink the client.
pub(crate) fn non_client_size(outer: (i32, i32), client: (i32, i32)) -> (i32, i32) {
    ((outer.0 - client.0).max(0), (outer.1 - client.1).max(0))
}

/// Outer size to ask Windows for so the client measures exactly `width_pt x height_pt` at
/// `dpi` with this window's frame, or `None` when it already does: the idempotent case, which
/// is also the one a framed window (Ajustes) and a fixed Rune take.
pub(crate) fn plan_client_fit(
    width_pt: f32,
    height_pt: f32,
    dpi: u32,
    outer: (i32, i32),
    client: (i32, i32),
) -> Option<(i32, i32)> {
    let frame = non_client_size(outer, client);
    let wanted = client_pixels(width_pt, height_pt, dpi);
    let target = (wanted.0 + frame.0, wanted.1 + frame.1);
    (target != outer).then_some(target)
}

/// Radio físico, en píxeles, de la región redondeada: `radius_pt` escalado por
/// el DPI de la ventana, redondeado y nunca menor que 1 (radio 0 sería un
/// rectángulo).
pub(crate) fn region_radius_px(radius_pt: f32, dpi: u32) -> i32 {
    let radius = if radius_pt.is_finite() {
        radius_pt.max(0.0)
    } else {
        0.0
    };
    (f64::from(radius) * dpi_scale(dpi)).round().max(1.0) as i32
}

/// Geometría `(ancho, alto, diámetro)` de la región para una ventana de
/// `size` px con radio `radius_px`.
///
/// `CreateRoundRectRgn` trata el rectángulo como semiabierto (x2/y2 exclusivos),
/// de ahí el +1 de la documentación de Win32; el diámetro es el doble del radio.
pub(crate) fn round_region(size: (i32, i32), radius_px: i32) -> (i32, i32, i32) {
    let radius = radius_px.max(1);
    (
        size.0.max(1) + 1,
        size.1.max(1) + 1,
        radius.saturating_mul(2),
    )
}

// Pruebas puras: no tocan `ui` ni Win32, así que corren en cualquier host.
// Las aserciones que fijan las constantes del panel viven en `ui::tests`,
// donde `ui` sí existe.
#[cfg(test)]
mod tests {
    use super::*;

    /// 175 %, la escala a la que se midió el panel (PNL-05).
    const DPI_175: u32 = 168;

    #[test]
    fn dpi_scale_never_divides_by_zero() {
        assert_eq!(dpi_scale(0), 1.0, "un dpi ilegible cae a 96");
        assert_eq!(dpi_scale(96), 1.0);
        assert_eq!(dpi_scale(DPI_175), 1.75);
    }

    #[test]
    fn a_zero_client_is_never_zero_sized() {
        assert_eq!(client_pixels(0.0, 0.0, 96), (1, 1), "Windows no admite 0");
    }

    #[test]
    fn a_framed_window_keeps_its_own_borders_and_is_left_alone() {
        // 24 x 64 px es el marco medido con `AdjustWindowRectExForDpi` a 168 dpi: con él, un
        // cliente de 800 x 640 pt ya es el correcto y el ajuste no toca la ventana.
        let outer = (1424, 1184);
        let client = (1400, 1120);
        assert_eq!(non_client_size(outer, client), (24, 64));
        assert_eq!(plan_client_fit(800.0, 640.0, DPI_175, outer, client), None);
    }

    #[test]
    fn negative_measurements_never_shrink_the_client() {
        assert_eq!(non_client_size((100, 100), (120, 130)), (0, 0));
    }

    #[test]
    fn rounded_region_radius_scales_with_the_window_dpi() {
        assert_eq!(region_radius_px(12.0, 96), 12);
        assert_eq!(
            region_radius_px(12.0, DPI_175),
            21,
            "12 pt a 175 % son 21 px"
        );
        assert_eq!(
            region_radius_px(14.0, DPI_175),
            25,
            "14 * 1,75 = 24,5 -> 25"
        );
        assert_eq!(region_radius_px(0.0, 96), 1, "radio 0 sería un rectángulo");
        assert_eq!(
            region_radius_px(f32::NAN, 96),
            1,
            "un radio ilegible no entra en pánico"
        );
        assert_eq!(region_radius_px(-5.0, 96), 1);
    }

    #[test]
    fn rounded_region_covers_the_whole_window_half_open() {
        // 572 x 176 pt a 175 % con radio 21 px: rectángulo semiabierto +1 y diámetro 42.
        assert_eq!(round_region((1001, 308), 21), (1002, 309, 42));
        assert_eq!(round_region((0, 0), 0), (2, 2, 2), "nunca una región vacía");
        assert_eq!(
            round_region((10, 10), i32::MAX),
            (11, 11, i32::MAX),
            "el diámetro satura en vez de desbordar"
        );
    }
}
