#[derive(Clone, Copy, Default, Debug)]
pub struct Crop {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub frame: (i32, i32),
}
impl Crop {
    pub fn from_drag(frame: (i32, i32), start: (f32, f32), end: (f32, f32)) -> Self {
        Self::exact(frame, start, end).even()
    }
    fn even(mut self) -> Self {
        self.width &= !1;
        self.height &= !1;
        self
    }
    fn exact(frame: (i32, i32), start: (f32, f32), end: (f32, f32)) -> Self {
        let span = |a: f32, b: f32, n: i32| {
            let coord = |f: f32| (f.clamp(0., 1.) * n as f32).round() as i32;
            (coord(a.min(b)), (coord(a) - coord(b)).abs())
        };
        let (left, width) = span(start.0, end.0, frame.0);
        let (top, height) = span(start.1, end.1, frame.1);
        Self {
            left,
            top,
            width,
            height,
            frame,
        }
    }
}
/// Render a region in physical pixels independently of the preview scale.
pub fn selector<S: 'static>(
    pixels: &rune::Pixels,
    crop: Crop,
    bounds: (f32, f32),
    accent: rune::Color,
    update: impl Fn(&mut S, Crop) + 'static,
) -> rune::El {
    select_pixels(pixels, crop, bounds, accent, move |s, next, _, _| {
        update(s, next.even())
    })
}

/// Exact pixel selection for still images. A cancelled gesture never commits.
pub fn select_pixels<S: 'static>(
    pixels: &rune::Pixels,
    crop: Crop,
    bounds: (f32, f32),
    accent: rune::Color,
    update: impl Fn(&mut S, Crop, bool, &mut rune::Tx) + 'static,
) -> rune::El {
    use rune::el;
    let (fw, fh) = (crop.frame.0 as f32, crop.frame.1 as f32);
    if fw <= 0. || fh <= 0. {
        return el().key("preview");
    }
    let scale = (bounds.0 / fw).min(bounds.1 / fh).max(0.);
    el().key("preview")
        .size(fw * scale, fh * scale)
        .pixels(pixels)
        .on_drag(move |s: &mut S, d, tx| {
            let frame = crop.frame;
            let next = if d.cancelled() || d.w <= 0. || d.h <= 0. {
                Crop {
                    frame,
                    ..Default::default()
                }
            } else {
                Crop::exact(
                    frame,
                    (d.start_x / d.w, d.start_y / d.h),
                    (d.x / d.w, d.y / d.h),
                )
            };
            update(s, next, d.phase == rune::Phase::Up && !d.cancelled(), tx);
        })
        .child(
            el().absolute(crop.left as f32 * scale, crop.top as f32 * scale)
                .size(crop.width as f32 * scale, crop.height as f32 * scale)
                .border(2., accent)
                .child(
                    el().absolute(2., 2.)
                        .size(
                            (crop.width as f32 * scale - 4.).max(0.),
                            (crop.height as f32 * scale - 4.).max(0.),
                        )
                        .border(
                            1.,
                            if accent.luminance() > 0.179 {
                                rune::Color::BLACK
                            } else {
                                rune::Color::WHITE
                            },
                        ),
                )
                .fill(accent.alpha(0.18)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reverse_drag_clips_to_source_and_preserves_odd_pixels_for_stills() {
        let frame = (101, 75);
        let start = (1.2, 1.);
        let end = (-0.1, 0.);
        let still = Crop::exact(frame, start, end);
        let video = Crop::from_drag(frame, start, end);
        assert_eq!(
            (still.left, still.top, still.width, still.height),
            (0, 0, 101, 75)
        );
        assert_eq!((video.width, video.height), (100, 74));
    }
}
