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

/// DPI equivalente a la escala de Rune (píxeles físicos por punto): 1.0 -> 96.
///
/// Una escala ilegible o no positiva cae a 96, igual que dpi_scale con un DPI
/// cero. Lo usa el backend X11, que mide en píxeles y recibe la escala de Rune.
pub(crate) fn dpi_from_scale(scale: f64) -> u32 {
    if !scale.is_finite() || scale <= 0.0 {
        return 96;
    }
    (scale * 96.0).round().clamp(1.0, f64::from(u32::MAX)) as u32
}

/// true si point cae dentro del rectángulo origin + size.
///
/// Semántica semiabierta como X11 y Win32: el borde derecho e inferior no
/// pertenecen a la ventana. La aritmética es en i64 para que un origen
/// negativo o un punto extremo no desborden.
pub(crate) fn point_in_rect(point: (i32, i32), origin: (i32, i32), size: (u32, u32)) -> bool {
    let (x, y) = (i64::from(point.0), i64::from(point.1));
    let (left, top) = (i64::from(origin.0), i64::from(origin.1));
    let (width, height) = (i64::from(size.0), i64::from(size.1));
    x >= left && x < left + width && y >= top && y < top + height
}

/// Filas de un rectángulo redondeado como rectángulos X11 (x, y, ancho, alto).
///
/// Aproxima la curva con una fila por línea de píxeles y agrupa filas
/// consecutivas con el mismo recorte: el resultado es una lista ordenada de
/// arriba abajo que cubre exactamente el interior redondeado. El radio se
/// limita a la mitad del lado menor; un tamaño cero no produce rectángulos.
/// X11 usa coordenadas i16/u16: los tamaños mayores se recortan a ese rango.
pub(crate) fn rounded_rect_rows(size: (u32, u32), radius: u32) -> Vec<(i16, i16, u16, u16)> {
    let width = size.0.min(i16::MAX as u32) as i32;
    let height = size.1.min(i16::MAX as u32) as i32;
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let radius = (radius.min(i32::MAX as u32) as i32)
        .min(width / 2)
        .min(height / 2);
    let mut rows = Vec::new();
    let mut run: Option<(i32, i32, i32)> = None; // (recorte, y inicial, alto)
    for y in 0..height {
        let inset = row_inset(y, height, radius);
        run = match run {
            Some((run_inset, start, length)) if run_inset == inset => {
                Some((run_inset, start, length + 1))
            }
            Some((run_inset, start, length)) => {
                rows.push(rect(run_inset, start, width, length));
                Some((inset, y, 1))
            }
            None => Some((inset, y, 1)),
        };
    }
    if let Some((inset, start, length)) = run {
        rows.push(rect(inset, start, width, length));
    }
    rows
}

/// Recorte horizontal de la fila y con el centro del píxel en y + 0.5.
fn row_inset(y: i32, height: i32, radius: i32) -> i32 {
    if radius <= 0 {
        return 0;
    }
    let distance = y.min(height - 1 - y);
    if distance >= radius {
        return 0;
    }
    let dy = f64::from(radius - distance) - 0.5;
    let half = f64::from(radius * radius) - dy * dy;
    if half <= 0.0 {
        return radius;
    }
    (f64::from(radius) - half.sqrt()).ceil() as i32
}

fn rect(inset: i32, y: i32, width: i32, height: i32) -> (i16, i16, u16, u16) {
    (
        inset.clamp(0, i32::from(i16::MAX)) as i16,
        y.clamp(0, i32::from(i16::MAX)) as i16,
        (width - 2 * inset).max(1).min(i32::from(u16::MAX)) as u16,
        height.clamp(0, i32::from(u16::MAX)) as u16,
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

    #[test]
    fn dpi_from_scale_rounds_and_never_returns_zero() {
        assert_eq!(dpi_from_scale(1.0), 96);
        assert_eq!(dpi_from_scale(1.5), 144);
        assert_eq!(dpi_from_scale(1.75), 168);
        assert_eq!(dpi_from_scale(f64::NAN), 96); // una escala ilegible cae a 96
        assert_eq!(dpi_from_scale(0.0), 96);
        assert_eq!(dpi_from_scale(-2.0), 96);
    }

    #[test]
    fn point_in_rect_is_half_open() {
        let origin = (-10, -20);
        let size = (30, 40);
        assert!(point_in_rect((-10, -20), origin, size));
        assert!(point_in_rect((19, 19), origin, size));
        assert!(
            !point_in_rect((20, 0), origin, size),
            "el borde derecho no pertenece"
        );
        assert!(
            !point_in_rect((0, 20), origin, size),
            "el borde inferior no pertenece"
        );
        assert!(!point_in_rect((i32::MAX, i32::MAX), origin, size));
        assert!(
            !point_in_rect((0, 0), origin, (0, 0)),
            "un tamaño cero no contiene nada"
        );
    }

    #[test]
    fn rounded_rows_cover_the_inside_and_leave_the_corners_empty() {
        let (width, height, radius) = (100u32, 60u32, 12u32);
        let rows = rounded_rect_rows((width, height), radius);
        assert!(!rows.is_empty());
        let mut next_y = 0;
        let mut area = 0u64;
        for (x, y, w, h) in &rows {
            let (x, y, w, h) = (*x as i32, *y as i32, *w as i32, *h as i32);
            assert_eq!(y, next_y, "las filas son contiguas y están ordenadas");
            next_y += h;
            assert!(x >= 0 && y >= 0);
            assert!(
                x + w <= width as i32 && y + h <= height as i32,
                "cada rectángulo cabe en el tamaño pedido"
            );
            assert!(w > 0 && h > 0);
            area += u64::from(w as u32) * u64::from(h as u32);
        }
        assert_eq!(next_y, height as i32, "cubren todas las filas");
        let full = u64::from(width) * u64::from(height);
        assert!(area < full, "las esquinas se recortan");
        assert!(area > full / 2, "solo se recortan las esquinas");
        assert_eq!(
            rows.first().unwrap().2,
            rows.last().unwrap().2,
            "simétrico arriba y abajo"
        );
    }

    #[test]
    fn rounded_rows_degenerates_to_one_rect_without_radius() {
        assert_eq!(rounded_rect_rows((10, 20), 0), vec![(0, 0, 10, 20)]);
        assert_eq!(rounded_rect_rows((0, 20), 10), Vec::new());
        assert_eq!(rounded_rect_rows((10, 0), 10), Vec::new());
    }

    #[test]
    fn rounded_rows_clamps_a_huge_radius() {
        let rows = rounded_rect_rows((10, 10), u32::MAX);
        assert!(!rows.is_empty());
        for (x, y, w, h) in &rows {
            assert!(i32::from(*x) + i32::from(*w) <= 10);
            assert!(i32::from(*y) + i32::from(*h) <= 10);
        }
    }
}
