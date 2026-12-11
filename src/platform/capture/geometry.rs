//! Geometría pura de la captura: puntos, rectángulos, selección, huecos de
//! monitores e invalidación incremental.
//!
//! No importa `windows_sys` ni conoce tipos Win32: es la misma matemática que
//! antes vivía en la fachada, movida junto con sus pruebas.

// ---------------------------------------------------------------------------
// Pure geometry (unit tested; no Win32)
// ---------------------------------------------------------------------------

/// Integer point in physical pixels (signed; monitors may be negative).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PointI {
    pub(crate) x: i32,
    pub(crate) y: i32,
}

impl PointI {
    pub(crate) fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// Half-open rectangle `[left, right) × [top, bottom)`, `left <= right`, `top <= bottom`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RectI {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

impl RectI {
    pub(crate) fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub(crate) fn width(self) -> i32 {
        (i64::from(self.right) - i64::from(self.left)).clamp(0, i32::MAX as i64) as i32
    }

    pub(crate) fn height(self) -> i32 {
        (i64::from(self.bottom) - i64::from(self.top)).clamp(0, i32::MAX as i64) as i32
    }

    pub(crate) fn is_empty(self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    pub(crate) fn width_u32(self) -> u32 {
        u32::try_from(self.width()).unwrap_or(0)
    }

    pub(crate) fn height_u32(self) -> u32 {
        u32::try_from(self.height()).unwrap_or(0)
    }
}

/// Normalize two drag corners into a half-open rectangle. No clamping.
pub(crate) fn normalize_rect(a: PointI, b: PointI) -> RectI {
    let left = a.x.min(b.x);
    let right = a.x.max(b.x);
    let top = a.y.min(b.y);
    let bottom = a.y.max(b.y);
    RectI::new(left, top, right, bottom)
}

/// Clamp a half-open rectangle into `[0, max_w] × [0, max_h]`. Normalizes first.
pub(crate) fn clamp_rect(r: RectI, max_w: i32, max_h: i32) -> RectI {
    let max_w = max_w.max(0);
    let max_h = max_h.max(0);
    let n = normalize_rect(PointI::new(r.left, r.top), PointI::new(r.right, r.bottom));
    let left = n.left.clamp(0, max_w);
    let top = n.top.clamp(0, max_h);
    let right = n.right.clamp(left, max_w);
    let bottom = n.bottom.clamp(top, max_h);
    RectI::new(left, top, right, bottom)
}

/// Smallest rectangle containing both; an empty operand is ignored.
pub(crate) fn union_rects(a: RectI, b: RectI) -> RectI {
    if a.is_empty() {
        return b;
    }
    if b.is_empty() {
        return a;
    }
    RectI::new(
        a.left.min(b.left),
        a.top.min(b.top),
        a.right.max(b.right),
        a.bottom.max(b.bottom),
    )
}

/// Rows above a selection top that the `WxH px` label can occupy.
///
/// The label font is a fixed `-16` physical-px `Segoe UI` (DPI-independent in
/// PMv2; it is not DPI-scaled), so `label_h_total = max(label_h + 2*4, 18)` is
/// ~18–32 px; `48` covers the 2-px gap plus the box with margin.
const LABEL_BAND_ABOVE: i32 = 48;

/// Rows below a selection top that the label can occupy: when there is no room
/// above, the label is drawn inside at `top + 4`, plus its own height.
const LABEL_BAND_BELOW: i32 = 48;

/// Rectangle band that may hold the dimension label for a selection.
fn label_band(selection: RectI, max_w: i32) -> RectI {
    RectI::new(
        0,
        sub_sat(selection.top, LABEL_BAND_ABOVE),
        max_w.max(0),
        selection.top.saturating_add(LABEL_BAND_BELOW),
    )
}

/// Rectangles to repaint when the drag selection changes from `old` to `new`.
///
/// The union of both selection rectangles (inside copy + border) plus the
/// full-width label band of each non-empty selection, clipped to
/// `[0, max_w] × [0, max_h]`. Never the whole client. Up to three rectangles;
/// `InvalidateRect` unions them into the window's update region, so pending
/// paints of intermediate frames stay covered.
///
/// Both inputs are clamped before use, and an **empty result means nothing on
/// screen changes**: if the clamped rectangles are equal (e.g. the pointer
/// moved further beyond the desktop edge while the clamped selection stayed
/// put) there is nothing to repaint. Re-blitting the same band on every such
/// move was pure redundancy; the earlier invalidation already covers it.
fn move_invalidation_rects(old: RectI, new: RectI, max_w: i32, max_h: i32) -> Vec<RectI> {
    let max_w = max_w.max(0);
    let max_h = max_h.max(0);
    let old = clamp_rect(old, max_w, max_h);
    let new = clamp_rect(new, max_w, max_h);
    let mut out: Vec<RectI> = Vec::with_capacity(3);
    if old == new {
        return out;
    }

    let union = union_rects(old, new);
    if !union.is_empty() {
        out.push(union);
    }
    for selection in [old, new] {
        if selection.is_empty() || max_w == 0 || max_h == 0 {
            continue;
        }
        let band = clamp_rect(label_band(selection, max_w), max_w, max_h);
        if !band.is_empty() {
            out.push(band);
        }
    }
    out
}

/// Invalidation produced by one `WM_MOUSEMOVE` while dragging.
///
/// Pure extraction of the window procedure's decision, so the "repaint only
/// what changed" hypothesis is testable without a window: no drag in progress
/// or no pointer movement invalidates nothing, and a real movement invalidates
/// only [`move_invalidation_rects`] (previous ∪ new selection + label bands),
/// never the whole surface.
pub(crate) fn mousemove_invalidation(
    selecting: bool,
    anchor: PointI,
    previous: PointI,
    current: PointI,
    origin: PointI,
    width: u32,
    height: u32,
) -> Vec<RectI> {
    if !selecting || current == previous {
        return Vec::new();
    }
    let old = selection_rect_client(anchor, previous, origin, width, height);
    let new = selection_rect_client(anchor, current, origin, width, height);
    let max_w = i32::try_from(width).unwrap_or(i32::MAX);
    let max_h = i32::try_from(height).unwrap_or(i32::MAX);
    move_invalidation_rects(old, new, max_w, max_h)
}

/// Saturating `a - b`, never wrapping; `i32` in / `i32` out (no `i16` truncation).
fn sub_sat(a: i32, b: i32) -> i32 {
    (i64::from(a) - i64::from(b)).clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

/// Selection rectangle in *client* (overlay-relative) physical pixels, clamped
/// to `[0, max_w] × [0, max_h]`. `anchor_screen` / `current_screen` are physical
/// screen coordinates (may be negative; multi-monitor; reverse drags); `origin`
/// is the virtual-screen origin. Never reads `i16`.
pub(crate) fn selection_rect_client(
    anchor_screen: PointI,
    current_screen: PointI,
    origin: PointI,
    max_w: u32,
    max_h: u32,
) -> RectI {
    let a = PointI::new(
        sub_sat(anchor_screen.x, origin.x),
        sub_sat(anchor_screen.y, origin.y),
    );
    let b = PointI::new(
        sub_sat(current_screen.x, origin.x),
        sub_sat(current_screen.y, origin.y),
    );
    let max_w_i32 = i32::try_from(max_w).unwrap_or(i32::MAX);
    let max_h_i32 = i32::try_from(max_h).unwrap_or(i32::MAX);
    clamp_rect(normalize_rect(a, b), max_w_i32, max_h_i32)
}

/// Pixel coverage test used for monitor-hole blacking, in `i64` screen space.
pub(crate) fn rect_contains_i64(r: RectI, x: i64, y: i64) -> bool {
    x >= i64::from(r.left)
        && x < i64::from(r.right)
        && y >= i64::from(r.top)
        && y < i64::from(r.bottom)
}

/// Whether `[origin, origin+size)` contains any pixels not covered by `monitors`.
///
/// Scans monitor spans per row, not per pixel per monitor. Conservative `false`
/// when no monitor rectangles are available (holes unknown); caller then leaves
/// BitBlt output untouched. Screen coords; monitor `right`/`bottom` exclusive.
pub(crate) fn virtual_screen_has_holes(
    origin: PointI,
    width: u32,
    height: u32,
    monitors: &[RectI],
) -> bool {
    if monitors.is_empty() || width == 0 || height == 0 {
        return false;
    }

    let x0 = i64::from(origin.x);
    let y0 = i64::from(origin.y);
    let x1 = x0 + i64::from(width);
    let y1 = y0 + i64::from(height);
    let mut spans: Vec<(i64, i64)> = Vec::with_capacity(monitors.len());

    for sy in y0..y1 {
        spans.clear();
        for m in monitors {
            let mt = i64::from(m.top);
            let mb = i64::from(m.bottom);
            if mt > sy || mb <= sy {
                continue;
            }
            let a = i64::from(m.left).max(x0);
            let b = i64::from(m.right).min(x1);
            if a < b {
                spans.push((a, b));
            }
        }
        if spans.is_empty() {
            return true;
        }
        spans.sort_unstable();

        let mut covered = x0;
        for &(a, b) in &spans {
            if a > covered {
                return true;
            }
            if b > covered {
                covered = b;
            }
            if covered >= x1 {
                break;
            }
        }
        if covered < x1 {
            return true;
        }
    }
    false
}

/// Set pixels not covered by any monitor rect (screen coords) to opaque black.
///
/// `pixels` is a GDI BGRX/BGRA or RGBA buffer (black + opaque output is byte
/// order independent); `width × height`; client `(0,0)` maps to `origin`.
/// No-op when `monitors` is empty (holes unknown). Production calls this on
/// in-place DIB bits; nothing is copied.
pub(crate) fn mask_monitor_holes(
    pixels: &mut [u8],
    width: u32,
    height: u32,
    origin: PointI,
    monitors: &[RectI],
) {
    if monitors.is_empty() || width == 0 || height == 0 {
        return;
    }
    let w = width as usize;
    let h = height as usize;
    let Some(needed_len) = w.checked_mul(h).and_then(|n| n.checked_mul(4)) else {
        return;
    };
    if pixels.len() < needed_len {
        return;
    }
    let width_i64 = i64::from(width);
    let _ = width_i64;
    for y in 0..height as i64 {
        let sy = i64::from(origin.y) + y;
        for x in 0..width as i64 {
            let sx = i64::from(origin.x) + x;
            if monitors.iter().any(|m| rect_contains_i64(*m, sx, sy)) {
                continue;
            }
            let i = ((y as usize) * w + (x as usize)) * 4;
            pixels[i] = 0;
            pixels[i + 1] = 0;
            pixels[i + 2] = 0;
            pixels[i + 3] = 255;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Pending,
    Selected(RectI),
    Cancelled,
}

impl Outcome {
    pub(crate) fn cancel(&mut self) {
        *self = Outcome::Cancelled;
    }
}

/// Decision of `WM_LBUTTONUP`, as a pure value.
///
/// `None` means the release must be ignored (no drag in progress, or the
/// selection was already completed). Otherwise the final outcome is the
/// normalized, clamped client rectangle between the press anchor and the
/// release position: an empty rectangle (a click without drag) cancels, and a
/// non-empty one is the region that will be cropped from the frozen snapshot.
/// Extracted from the window procedure so the release path is unit tested
/// without creating a window or touching the screen.
pub(crate) fn drag_outcome(
    selecting: bool,
    already_done: bool,
    anchor: PointI,
    release: PointI,
    origin: PointI,
    width: u32,
    height: u32,
) -> Option<Outcome> {
    if !selecting || already_done {
        return None;
    }
    let rect = selection_rect_client(anchor, release, origin, width, height);
    Some(if rect.is_empty() {
        Outcome::Cancelled
    } else {
        Outcome::Selected(rect)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i32, y: i32) -> PointI {
        PointI::new(x, y)
    }

    fn r(l: i32, t: i32, r_: i32, b: i32) -> RectI {
        RectI::new(l, t, r_, b)
    }

    fn pixel(v: &[u8], stride_px: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * stride_px + x) * 4) as usize;
        [v[i], v[i + 1], v[i + 2], v[i + 3]]
    }

    // --- normalize ---------------------------------------------------------

    #[test]
    fn normalize_forward_drag() {
        assert_eq!(normalize_rect(p(10, 20), p(30, 50)), r(10, 20, 30, 50));
    }

    #[test]
    fn normalize_reverse_drag_all_directions() {
        assert_eq!(normalize_rect(p(30, 50), p(10, 20)), r(10, 20, 30, 50));
        assert_eq!(normalize_rect(p(30, 20), p(10, 50)), r(10, 20, 30, 50));
        assert_eq!(normalize_rect(p(10, 50), p(30, 20)), r(10, 20, 30, 50));
    }

    #[test]
    fn normalize_negative_coordinates() {
        assert_eq!(
            normalize_rect(p(-50, -30), p(-10, -80)),
            r(-50, -80, -10, -30)
        );
    }

    #[test]
    fn normalize_empty_drag_is_empty() {
        let rect = normalize_rect(p(5, 5), p(5, 5));
        assert!(rect.is_empty());
        assert_eq!(rect.width(), 0);
        assert_eq!(rect.height(), 0);
    }

    // --- clamp -------------------------------------------------------------

    #[test]
    fn clamp_rect_inside_unchanged() {
        assert_eq!(clamp_rect(r(1, 1, 5, 5), 10, 10), r(1, 1, 5, 5));
    }

    #[test]
    fn clamp_rect_negative_origin_screen_localized() {
        // Screen pixels were already translated to client; clamp to [0,w],[0,h].
        assert_eq!(clamp_rect(r(-50, -50, 5, 5), 100, 100), r(0, 0, 5, 5));
    }

    #[test]
    fn clamp_rect_beyond_far_edge() {
        assert_eq!(clamp_rect(r(5, 5, 500, 500), 100, 200), r(5, 5, 100, 200));
    }

    #[test]
    fn clamp_rect_fully_outside_left_top_becomes_empty_at_edge() {
        assert_eq!(clamp_rect(r(-500, -500, -1, -1), 100, 100), r(0, 0, 0, 0));
    }

    #[test]
    fn clamp_rect_fully_outside_right_bottom_becomes_empty_at_edge() {
        assert_eq!(
            clamp_rect(r(500, 500, 600, 600), 100, 100),
            r(100, 100, 100, 100)
        );
    }

    #[test]
    fn clamp_rect_reverse_then_clamp() {
        assert_eq!(clamp_rect(r(50, 50, -50, -50), 100, 100), r(0, 0, 50, 50));
    }

    #[test]
    fn clamp_rect_zero_max() {
        assert_eq!(clamp_rect(r(-5, -5, 5, 5), 0, 0), r(0, 0, 0, 0));
    }

    // --- selection_rect_client --------------------------------------------

    #[test]
    fn selection_with_negative_virtual_origin() {
        // Two 1920x1080 monitors; left monitor at -1920. Overlay origin -1920.
        let origin = p(-1920, 0);
        let rect = selection_rect_client(p(-1900, 100), p(-1000, 500), origin, 3840, 1080);
        assert_eq!(rect, r(20, 100, 920, 500)); // 900x400 inside left monitor
    }

    #[test]
    fn selection_drag_across_monitor_boundary_negative_to_positive() {
        // Origin -1920; drag from left monitor into right monitor across x=0.
        let origin = p(-1920, 0);
        let rect = selection_rect_client(p(-100, 50), p(200, 300), origin, 3840, 1080);
        assert_eq!(rect, r(1820, 50, 2120, 300)); // spans both; 300x250
    }

    #[test]
    fn selection_drag_across_vertical_monitors() {
        let origin = p(0, -1080); // monitor above primary
        let rect = selection_rect_client(p(100, -500), p(300, 500), origin, 1920, 2160);
        assert_eq!(rect, r(100, 580, 300, 1580)); // 200x1000 across y=0
    }

    #[test]
    fn selection_reverse_drag_across_monitors_normalized() {
        let origin = p(-1920, 0);
        let rect = selection_rect_client(p(200, 300), p(-100, 50), origin, 3840, 1080);
        assert_eq!(rect, r(1820, 50, 2120, 300));
    }

    #[test]
    fn selection_clamps_outside_virtual_screen_on_all_sides() {
        let origin = p(-1920, 0);
        let rect = selection_rect_client(p(-5000, -5000), p(5000, 5000), origin, 3840, 1080);
        assert_eq!(rect, r(0, 0, 3840, 1080));
    }

    #[test]
    fn selection_drag_starting_outside_clamps_anchor() {
        let origin = p(0, 0);
        let rect = selection_rect_client(p(-50, -50), p(10, 10), origin, 100, 100);
        assert_eq!(rect, r(0, 0, 10, 10));
    }

    #[test]
    fn selection_accounts_for_positive_origin() {
        let origin = p(1920, 0);
        let rect = selection_rect_client(p(1930, 10), p(2000, 100), origin, 1920, 1080);
        assert_eq!(rect, r(10, 10, 80, 100));
    }

    #[test]
    fn selection_i32_extremes_do_not_overflow() {
        let origin = p(0, 0);
        let rect = selection_rect_client(
            p(i32::MIN, i32::MIN),
            p(i32::MAX, i32::MAX),
            origin,
            100,
            100,
        );
        assert_eq!(rect, r(0, 0, 100, 100));
        let rect = selection_rect_client(
            p(i32::MAX, i32::MAX),
            p(i32::MIN, i32::MIN),
            origin,
            100,
            100,
        );
        assert_eq!(rect, r(0, 0, 100, 100));
    }

    #[test]
    fn selection_monitor_holes_are_geometrically_selectable_area() {
        // Holes are black in the snapshot; geometry doesn't know monitors.
        let origin = p(0, 0);
        let rect = selection_rect_client(p(1920, 0), p(2880, 1080), origin, 3840, 1080);
        assert_eq!(rect, r(1920, 0, 2880, 1080));
    }

    #[test]
    fn no_i16_truncation_for_large_physical_coordinates() {
        // Coordinates far beyond i16 range (±32767) must work.
        let origin = p(-40000, -30000);
        let rect =
            selection_rect_client(p(-39900, -29900), p(-39000, -29000), origin, 50000, 40000);
        assert_eq!(rect, r(100, 100, 1000, 1000));
    }

    // --- mask_monitor_holes --------------------------------------------------

    #[test]
    fn virtual_screen_has_holes_false_when_monitors_cover_bounding_rect() {
        let two = [r(0, 0, 4, 4), r(4, 0, 8, 4)];
        assert!(!virtual_screen_has_holes(p(0, 0), 8, 4, &two));
        let quadrants = [r(0, 0, 4, 4), r(4, 0, 8, 4), r(0, 4, 4, 8), r(4, 4, 8, 8)];
        assert!(!virtual_screen_has_holes(p(0, 0), 8, 8, &quadrants));
        let overlap = [r(0, 0, 5, 4), r(4, 0, 8, 4)];
        assert!(!virtual_screen_has_holes(p(0, 0), 8, 4, &overlap));
    }

    #[test]
    fn virtual_screen_has_holes_false_when_no_monitor_rects() {
        assert!(!virtual_screen_has_holes(p(0, 0), 8, 8, &[]));
    }

    #[test]
    fn virtual_screen_has_holes_detects_vertical_and_horizontal_gaps() {
        let horizontal_gap = [r(0, 0, 4, 4), r(8, 0, 12, 4)];
        assert!(virtual_screen_has_holes(p(0, 0), 12, 4, &horizontal_gap));
        let shorter_right = [r(0, 0, 4, 4), r(4, 0, 8, 3)];
        assert!(virtual_screen_has_holes(p(0, 0), 8, 4, &shorter_right));
        let shorter_bottom = [r(0, 0, 4, 4), r(0, 4, 4, 8), r(4, 0, 8, 4), r(4, 4, 8, 8)];
        // Right-bottom hole at screen (4,4)-(8,8)? Actually right monitors
        // cover it; this checks construction sanity for complete coverage.
        assert!(!virtual_screen_has_holes(p(0, 0), 8, 8, &shorter_bottom));
    }

    #[test]
    fn virtual_screen_has_holes_detects_one_row_gap_only() {
        // Real mixed-height layout: right monitor shorter; bottom-right hole.
        let monitors = [r(0, 0, 4, 4), r(4, 0, 8, 3)];
        assert!(virtual_screen_has_holes(p(0, 0), 8, 4, &monitors));
    }

    #[test]
    fn virtual_screen_has_holes_negative_origin_and_irrelevant_outside_rects() {
        let monitors = [r(-4, 0, 0, 4), r(0, 0, 4, 4), r(100, 100, 200, 200)];
        assert!(!virtual_screen_has_holes(p(-4, 0), 8, 4, &monitors));
        assert!(virtual_screen_has_holes(p(-4, 0), 8, 4, &monitors[..1]));
    }

    #[test]
    fn mask_monitor_holes_blacks_uncovered_pixels_only() {
        // Two monitors 0..4 and 8..12; hole 4..8 in middle; virtual w=12.
        let w = 12u32;
        let h = 1u32;
        let mut px = vec![200u8; (w * h * 4) as usize];
        for p in px.as_chunks_mut::<4>().0.iter_mut() {
            p[3] = 255;
        }
        let monitors = [r(0, 0, 4, 1), r(8, 0, 12, 1)];
        mask_monitor_holes(&mut px, w, h, p(0, 0), &monitors);
        let at = |x: u32| pixel(&px, w, x, 0);
        assert_eq!(at(0), [200, 200, 200, 255]);
        assert_eq!(at(3), [200, 200, 200, 255]);
        assert_eq!(at(4), [0, 0, 0, 255]);
        assert_eq!(at(7), [0, 0, 0, 255]);
        assert_eq!(at(8), [200, 200, 200, 255]);
        assert_eq!(at(11), [200, 200, 200, 255]);
    }

    #[test]
    fn mask_monitor_holes_uses_screen_space_with_negative_origin() {
        // One monitor at screen -4..0; virtual origin -4; hole 0..4 localized.
        let w = 8u32;
        let h = 1u32;
        let mut px = vec![255u8; (w * h * 4) as usize];
        let monitors = [r(-4, 0, 0, 1)]; // screen rect left monitor only
        mask_monitor_holes(&mut px, w, h, p(-4, 0), &monitors);
        let at = |x: u32| pixel(&px, w, x, 0);
        assert_eq!(at(0), [255, 255, 255, 255]); // screen -4 covered
        assert_eq!(at(3), [255, 255, 255, 255]); // screen -1 covered
        assert_eq!(at(4), [0, 0, 0, 255]); // screen 0 hole
        assert_eq!(at(7), [0, 0, 0, 255]); // screen 3 hole
    }

    #[test]
    fn mask_monitor_holes_noop_without_monitors() {
        let mut px = vec![7u8; 16];
        let copy = px.clone();
        mask_monitor_holes(&mut px, 2, 2, p(0, 0), &[]);
        assert_eq!(px, copy);
    }

    #[test]
    fn mask_monitor_holes_vertical_hole_pixels() {
        let w = 1u32;
        let h = 3u32;
        let mut px = vec![123u8; (w * h * 4) as usize];
        let monitors = [r(0, 0, 1, 1), r(0, 2, 1, 3)];
        mask_monitor_holes(&mut px, w, h, p(0, 0), &monitors);
        assert_eq!(&px[0..4], &[123, 123, 123, 123]); // y=0 covered
        assert_eq!(&px[4..8], &[0, 0, 0, 255]); // y=1 hole
        assert_eq!(&px[8..12], &[123, 123, 123, 123]); // y=2 covered
    }

    fn covers(rects: &[RectI], x: i32, y: i32) -> bool {
        rects
            .iter()
            .any(|rc| rect_contains_i64(*rc, i64::from(x), i64::from(y)))
    }

    #[test]
    fn move_invalidation_covers_old_new_frames_and_label_bands() {
        let old = r(10, 100, 50, 150);
        let new = r(10, 100, 300, 400);
        let rects = move_invalidation_rects(old, new, 1920, 1080);
        assert!(rects.len() <= 3, "at most union + 2 bands: {rects:?}");
        for (x, y) in [
            (old.left, old.top),
            (old.right - 1, old.bottom - 1),
            (old.left, (old.top + old.bottom) / 2),
            (new.left, new.top),
            (new.right - 1, new.bottom - 1),
            (new.left, 250),
        ] {
            assert!(covers(&rects, x, y), "({x},{y}) not invalidated");
        }
        // Label sits 2 px above the top: old label must be erased, new painted.
        assert!(covers(&rects, old.left, old.top - 3));
        assert!(covers(&rects, old.left, old.top - 20));
        assert!(covers(&rects, new.right - 1, new.top - 20));
        // Nothing far from either frame is repainted (no whole-client invalidate).
        assert!(!covers(&rects, 1000, 800));

        // Narrow selection at the right edge: the label is clamped leftwards,
        // so its band spans the client width.
        let right_edge = r(1900, 600, 1910, 700);
        let rects = move_invalidation_rects(r(0, 0, 0, 0), right_edge, 1920, 1080);
        assert!(covers(&rects, 1919 - 60, right_edge.top - 20));
        assert!(covers(&rects, 0, right_edge.top - 20));
        assert!(!covers(&rects, 100, 900));
    }

    #[test]
    fn move_invalidation_rects_clip_to_client_and_skip_empty() {
        assert!(move_invalidation_rects(r(0, 0, 0, 0), r(0, 0, 0, 0), 1920, 1080).is_empty());

        let rects = move_invalidation_rects(r(0, 0, 0, 0), r(5, 0, 25, 30), 100, 40);
        assert!(!rects.is_empty());
        for rc in &rects {
            assert!(rc.left >= 0 && rc.top >= 0 && rc.right <= 100 && rc.bottom <= 40);
        }
        assert!(covers(&rects, 5, 0));

        let rects = move_invalidation_rects(r(0, 0, 0, 0), r(5, 30, 25, 40), 100, 40);
        for rc in &rects {
            assert!(rc.bottom <= 40 && rc.right <= 100);
        }
        assert!(covers(&rects, 5, 39));
    }

    // --- WM_MOUSEMOVE repaint hypothesis (pure) ------------------------------

    #[test]
    fn mousemove_inside_selection_invalidates_only_the_union_not_the_surface() {
        // 4K-class surface; drag from (1000,500) to (1400,900), then grow it
        // to (1600,900) -- a move "inside"/over the dragged area.
        let (w, h) = (3840u32, 2160u32);
        let origin = p(0, 0);
        let anchor = p(1000, 500);
        let previous = p(1400, 900);
        let current = p(1600, 900);

        let rects = mousemove_invalidation(true, anchor, previous, current, origin, w, h);
        assert!(!rects.is_empty(), "a real drag change must repaint");

        let old = selection_rect_client(anchor, previous, origin, w, h);
        let new = selection_rect_client(anchor, current, origin, w, h);
        let union = union_rects(old, new);
        for (x, y) in [
            (old.left, old.top),
            (old.right - 1, old.bottom - 1),
            (new.right - 1, new.bottom - 1),
            (new.left, new.bottom - 1),
        ] {
            assert!(covers(&rects, x, y), "({x},{y}) debe repintarse");
        }
        // The label lives above the selection top; both bands are covered.
        assert!(covers(&rects, old.left, old.top - 20));
        assert!(covers(&rects, new.right - 1, new.top - 20));

        // Far from the selection nothing is invalidated: never the whole
        // surface (this is the hypothesis under measurement).
        for (x, y) in [(10, 10), (w as i32 - 1, h as i32 - 1), (3000, 1800)] {
            assert!(!covers(&rects, x, y), "({x},{y}) no debe invalidarse");
        }

        // Upper bound of the dirty area: union + two full-width label bands,
        // well under a quarter of the surface.
        let dirty = i64::from(union.width()) * i64::from(union.height())
            + 2 * i64::from(w) * i64::from(LABEL_BAND_ABOVE + LABEL_BAND_BELOW);
        let total = i64::from(w) * i64::from(h);
        assert!(
            dirty * 4 < total,
            "la región sucia ({dirty} px) debería ser mucho menor que {total}"
        );
    }

    #[test]
    fn mousemove_with_unchanged_clamped_selection_does_not_repaint() {
        let (w, h) = (100u32, 100u32);
        let anchor = p(90, 90);
        // Both release points are beyond the far edge: the clamped selection
        // is identical, so the old code re-blitted the same band per move for
        // nothing. Nothing on screen changes => no invalidation.
        assert!(
            mousemove_invalidation(true, anchor, p(500, 500), p(600, 600), p(0, 0), w, h)
                .is_empty()
        );
        assert!(
            move_invalidation_rects(r(90, 90, 100, 100), r(90, 90, 100, 100), 100, 100).is_empty()
        );
        // Two different out-of-bounds rectangles that clamp to the same rect.
        assert!(
            move_invalidation_rects(r(150, 0, 300, 50), r(200, 0, 400, 80), 100, 100).is_empty()
        );

        // A real change still repaints.
        assert!(
            !mousemove_invalidation(true, anchor, p(500, 500), p(40, 40), p(0, 0), w, h).is_empty()
        );
        // Hover with no drag in progress: nothing is invalidated.
        assert!(
            mousemove_invalidation(false, anchor, p(10, 10), p(20, 20), p(0, 0), w, h).is_empty()
        );
        // No pointer movement: nothing.
        assert!(
            mousemove_invalidation(true, anchor, p(10, 10), p(10, 10), p(0, 0), w, h).is_empty()
        );
    }

    #[test]
    fn drag_outcome_ignores_stale_releases_and_normalizes_real_drags() {
        let origin = p(-5, -3);
        // No drag in progress, or a selection already completed: ignore.
        assert_eq!(
            drag_outcome(false, false, p(0, 0), p(1, 1), origin, 8, 6),
            None
        );
        assert_eq!(
            drag_outcome(true, true, p(0, 0), p(1, 1), origin, 8, 6),
            None
        );
        // Click without drag: empty rectangle cancels.
        assert_eq!(
            drag_outcome(true, false, p(0, 0), p(0, 0), origin, 8, 6),
            Some(Outcome::Cancelled)
        );
        // Reverse drag across the negative origin is normalized and clamped.
        assert_eq!(
            drag_outcome(true, false, p(1, 2), p(-4, -2), origin, 8, 6),
            Some(Outcome::Selected(r(1, 1, 6, 5)))
        );
        assert_eq!(
            drag_outcome(true, false, p(-3, -1), p(9_000, 9_000), origin, 8, 6),
            Some(Outcome::Selected(r(2, 2, 8, 6)))
        );
    }
}
