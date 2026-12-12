//! Píxeles y PNG de la captura: recorte, canales, oscurecido y codificación.
//!
//! Módulo puro: no importa `windows_sys` ni conoce tipos Win32. El `Dib` y el
//! puntero de bits se quedan en la fachada Windows.

use std::io::Write;

use super::RectI;

#[cfg(test)]
pub(crate) fn crop_rgba(
    src: &[u8],
    src_width: u32,
    src_height: u32,
    rect: RectI,
) -> Result<Vec<u8>, String> {
    // RGBA→BGRX (the DIB memory order), then the real crop+conversion, whose
    // output is already opaque RGBA.
    let bgra = rgba_to_bgra(src)?;
    crop_bgra_to_rgba(&bgra, src_width, src_height, rect)
}

/// Pure crop + BGRX→opaque-RGBA conversion of a top-down 32-bpp buffer.
///
/// `src` is `src_width * src_height * 4` bytes of B,G,R,X pixels, row-major and
/// top-down (GDI `BI_RGB` memory order). `rect` is the half-open client-space
/// selection and must lie inside the source. This is the single
/// implementation of the production conversion: `crop_dib_bgra_to_rgba` only
/// turns the DIB bits into a slice, so the tests exercise the real path
/// (including negative virtual origins and reversed drags) byte by byte.
pub(crate) fn crop_bgra_to_rgba(
    src: &[u8],
    src_width: u32,
    src_height: u32,
    rect: RectI,
) -> Result<Vec<u8>, String> {
    let src_w = src_width as usize;
    let src_h = src_height as usize;
    let expected_len = src_w
        .checked_mul(src_h)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "crop: source size overflows usize".to_string())?;
    if src.len() != expected_len {
        return Err(format!(
            "crop: source buffer len {} != width*height*4 = {}",
            src.len(),
            expected_len
        ));
    }
    if rect.is_empty() {
        return Err("crop: empty rectangle".to_string());
    }
    if rect.left < 0
        || rect.top < 0
        || rect.left > rect.right
        || rect.top > rect.bottom
        || rect.right > i32::try_from(src_width).unwrap_or(i32::MAX)
        || rect.bottom > i32::try_from(src_height).unwrap_or(i32::MAX)
    {
        return Err(format!(
            "crop: rect {rect:?} outside source {src_width}x{src_height}"
        ));
    }

    let out_w = rect.width() as usize;
    let out_h = rect.height() as usize;
    let src_stride = src_w * 4;
    let dst_stride = out_w * 4;
    let out_len = out_w
        .checked_mul(out_h)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "crop: output size overflows usize".to_string())?;
    let mut out = vec![0u8; out_len];

    // Row by row: the slice bounds are checked once per row (the rectangle is
    // already validated above), and inside the row both sides are split into
    // exact 4-byte pixels so the compiler indexes fixed-size arrays with no
    // further bounds checks. Same bytes as the older per-column version.
    let left_bytes = rect.left as usize * 4;
    let top_rows = rect.top as usize;
    for row in 0..out_h {
        let src_start = (top_rows + row) * src_stride + left_bytes;
        let src_row = &src[src_start..src_start + dst_stride];
        let dst_row = &mut out[row * dst_stride..(row + 1) * dst_stride];
        let (src_px, _) = src_row.as_chunks::<4>();
        let (dst_px, _) = dst_row.as_chunks_mut::<4>();
        for (s, d) in src_px.iter().zip(dst_px) {
            let [b, g, r, _] = *s;
            *d = [r, g, b, 255]; // BGRX -> opaque RGBA
        }
    }
    Ok(out)
}

/// Dimmed (darkened) copy multiplier, in percent. `45%` brightness = 55% darkening.
const DIM_PERCENT: u32 = 45;

pub(crate) const fn dim_channel(v: u8) -> u8 {
    ((v as u32 * DIM_PERCENT) / 100) as u8
}

/// `dim_channel` precomputed for every byte value: the table is 256 B and
/// stays in L1, which measured ~1.8x faster than the multiply/divide per
/// channel and leaves the loop free of arithmetic dependencies.
const DIM_TABLE: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut value = 0;
    while value < 256 {
        table[value] = dim_channel(value as u8);
        value += 1;
    }
    table
};

/// Darken B,G,R in place and force X/alpha opaque on a top-down BGRX buffer.
///
/// Núcleo puro de `darken_dib_bits`: el wrapper de Windows solo convierte el
/// puntero del DIB en una slice antes de llamar aquí.
pub(crate) fn darken_pixels(pixels: &mut [u8]) {
    // Two pixels per iteration so the load of the next pixel is not blocked
    // by the stores of the previous one. Trailing pixels (the buffer is a
    // multiple of 4 bytes in production, but not necessarily of 8) go through
    // the same table; any 1-3 byte remainder is ignored exactly as before.
    let (pairs, tail) = pixels.as_chunks_mut::<8>();
    for px in pairs {
        px[0] = DIM_TABLE[px[0] as usize]; // B
        px[1] = DIM_TABLE[px[1] as usize]; // G
        px[2] = DIM_TABLE[px[2] as usize]; // R
        px[3] = 255; // X / opaque
        px[4] = DIM_TABLE[px[4] as usize]; // B
        px[5] = DIM_TABLE[px[5] as usize]; // G
        px[6] = DIM_TABLE[px[6] as usize]; // R
        px[7] = 255; // X / opaque
    }
    if let Some(px) = tail.first_chunk_mut::<4>() {
        px[0] = DIM_TABLE[px[0] as usize];
        px[1] = DIM_TABLE[px[1] as usize];
        px[2] = DIM_TABLE[px[2] as usize];
        px[3] = 255;
    }
}

/// Convert opaque top-down RGBA → opaque BGRX (GDI 32-bpp `BI_RGB` byte order).
#[cfg(test)]
pub(crate) fn rgba_to_bgra(src: &[u8]) -> Result<Vec<u8>, String> {
    if !src.len().is_multiple_of(4) {
        return Err(format!("rgba_to_bgra: len {} not multiple of 4", src.len()));
    }
    let mut out = vec![0u8; src.len()];
    for (i, px) in src.as_chunks::<4>().0.iter().enumerate() {
        let o = i * 4;
        out[o] = px[2]; // B
        out[o + 1] = px[1]; // G
        out[o + 2] = px[0]; // R
        out[o + 3] = 255; // X
    }
    Ok(out)
}

/// Convert a GDI BGRX/BGRA byte slice (top-down, 32-bpp) → opaque top-down RGBA.
#[cfg(test)]
pub(crate) fn bgra_to_rgba(src: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; src.len()];
    for (i, px) in src.as_chunks::<4>().0.iter().enumerate() {
        let o = i * 4;
        out[o] = px[2]; // R from BGRX[2]
        out[o + 1] = px[1]; // G
        out[o + 2] = px[0]; // B from BGRX[0]
        out[o + 3] = 255; // A opaque
    }
    out
}

/// Whether a top-down RGBA buffer is fully opaque (every alpha byte is 255).
///
/// The capture path always produces opaque RGBA (`crop_bgra_to_rgba` forces
/// alpha 255), so this is normally `true`. Empty buffers and lengths that are
/// not a whole number of pixels are not considered opaque.
fn rgba_is_opaque(rgba: &[u8]) -> bool {
    !rgba.is_empty()
        && rgba.len().is_multiple_of(4)
        && rgba.as_chunks::<4>().0.iter().all(|px| px[3] == 255)
}

/// Encode captured pixels as PNG with the capture policy: `Level(3)`
/// compression with adaptive filters, **RGB8 when the image is fully opaque**
/// and RGBA8 only when real transparency exists (some pixel with alpha < 255).
///
/// `rgba` is top-down RGBA (`width * height * 4` bytes), exactly what
/// [`Region`] carries. The decoded PNG is pixel-identical to the input: RGB8
/// drops only the alpha channel, which is 255 in every pixel by definition, so
/// decoding back to RGBA restores the same bytes. The alpha plane is a quarter
/// of the raw bytes and hurts compression, so opaque images (all real captures)
/// are encoded without it.
///
pub(crate) fn encode_capture_png<W: Write>(
    writer: W,
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<(), String> {
    encode_pixels(writer, std::borrow::Cow::Borrowed(rgba), width, height)
}

/// Si el productor cede los píxeles, compacta RGBA opaco en su propio búfer.
/// Una entrada prestada conserva sus bytes originales.
pub(crate) fn encode_pixels<W: Write>(
    writer: W,
    rgba: std::borrow::Cow<'_, [u8]>,
    width: u32,
    height: u32,
) -> Result<(), String> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    use image::{ExtendedColorType, ImageEncoder};
    use std::borrow::Cow;

    if width == 0 || height == 0 {
        return Err(format!("PNG: dimensiones inválidas {width}x{height}"));
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4));
    if expected != Some(rgba.len()) {
        return Err(format!(
            "PNG: {} bytes no coinciden con {width}x{height} RGBA",
            rgba.len()
        ));
    }

    let encoder =
        PngEncoder::new_with_quality(writer, CompressionType::Level(3), FilterType::Adaptive);
    if rgba_is_opaque(&rgba) {
        let rgb = match rgba {
            Cow::Borrowed(bytes) => {
                let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
                for px in bytes.chunks_exact(4) {
                    out.extend_from_slice(&px[..3]);
                }
                out
            }
            Cow::Owned(mut bytes) => {
                // Se lee cada píxel antes de sobrescribirlo; 3*i <= 4*i.
                let pixels = bytes.len() / 4;
                for i in 1..pixels {
                    bytes.copy_within(4 * i..4 * i + 3, 3 * i);
                }
                bytes.truncate(pixels * 3);
                bytes
            }
        };
        encoder
            .write_image(&rgb, width, height, ExtendedColorType::Rgb8)
            .map_err(|e| format!("PNG RGB8: {e}"))
    } else {
        encoder
            .write_image(&rgba, width, height, ExtendedColorType::Rgba8)
            .map_err(|e| format!("PNG RGBA8: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{PointI, clamp_rect, normalize_rect, selection_rect_client};
    use super::*;

    fn make_rgba(width: u32, height: u32) -> Vec<u8> {
        // Unique opaque pixel per coordinate: r=x%256, g=y%256, b=(x+y)%256.
        let mut v = vec![0u8; width as usize * height as usize * 4];
        for y in 0..height {
            for x in 0..width {
                let i = ((y as usize * width as usize) + x as usize) * 4;
                v[i] = (x % 256) as u8;
                v[i + 1] = (y % 256) as u8;
                v[i + 2] = ((x + y) % 256) as u8;
                v[i + 3] = 255;
            }
        }
        v
    }

    fn pixel(v: &[u8], stride_px: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * stride_px + x) * 4) as usize;
        [v[i], v[i + 1], v[i + 2], v[i + 3]]
    }

    fn p(x: i32, y: i32) -> PointI {
        PointI::new(x, y)
    }

    fn r(l: i32, t: i32, r_: i32, b: i32) -> RectI {
        RectI::new(l, t, r_, b)
    }

    #[test]
    fn crop_bgra_to_rgba_crops_and_converts_only_selection() {
        let w = 4u32;
        let h = 4u32;
        let mut src = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                src[i] = x as u8; // B
                src[i + 1] = y as u8; // G
                src[i + 2] = (x + y) as u8; // R
                src[i + 3] = 0; // X; output forces opaque
            }
        }

        let rect = r(1, 1, 3, 3); // 2x2 from source (1,1)-(2,2)
        let out = crop_bgra_to_rgba(&src, w, h, rect).unwrap();
        assert_eq!(out.len(), 2 * 2 * 4);
        assert_eq!(&out[0..4], &[2, 1, 1, 255]); // source(1,1): R=2,G=1,B=1
        assert_eq!(&out[4..8], &[3, 1, 2, 255]); // source(2,1): R=3,G=1,B=2
        assert_eq!(&out[8..12], &[3, 2, 1, 255]); // source(1,2): R=3,G=2,B=1
        let last = out.len() - 4;
        assert_eq!(&out[last..], &[4, 2, 2, 255]); // source(2,2)
        assert!(out.as_chunks::<4>().0.iter().all(|px| px[3] == 255));
    }

    #[test]
    fn crop_bgra_to_rgba_rejects_bad_buffers_and_rectangles() {
        let w = 4u32;
        let h = 3u32;
        let src = vec![0u8; (w * h * 4) as usize];
        // Source length must match exactly (top-down, 4 bytes per pixel).
        assert!(crop_bgra_to_rgba(&src[..src.len() - 1], w, h, r(0, 0, 1, 1)).is_err());
        let mut long = src.clone();
        long.push(0);
        assert!(crop_bgra_to_rgba(&long, w, h, r(0, 0, 1, 1)).is_err());
        // Empty / reversed / negative / outside rectangles are errors, never
        // truncated or shifted output.
        for bad in [
            r(1, 1, 1, 2),
            r(1, 1, 2, 1),
            r(2, 1, 1, 2),
            r(-1, 0, 1, 1),
            r(0, -1, 1, 1),
            r(0, 0, 5, 1),
            r(0, 0, 1, 4),
        ] {
            assert!(
                crop_bgra_to_rgba(&src, w, h, bad).is_err(),
                "{bad:?} debe rechazarse"
            );
        }
        // Exact far edge is valid.
        assert!(crop_bgra_to_rgba(&src, w, h, r(3, 2, 4, 3)).is_ok());
    }

    #[test]
    fn crop_full_frame_returns_identical_pixels() {
        let src = make_rgba(8, 4);
        let out = crop_rgba(&src, 8, 4, r(0, 0, 8, 4)).unwrap();
        assert_eq!(out, src);
    }

    #[test]
    fn crop_interior_rect_preserves_rows_and_alpha() {
        let src = make_rgba(16, 16);
        let out = crop_rgba(&src, 16, 16, r(3, 5, 11, 9)).unwrap(); // 8x4
        assert_eq!(out.len(), 8 * 4 * 4);
        for oy in 0..4u32 {
            for ox in 0..8u32 {
                assert_eq!(
                    pixel(&out, 8, ox, oy),
                    pixel(&src, 16, 3 + ox, 5 + oy),
                    "mismatch at {ox},{oy}"
                );
            }
        }
        for a in out.as_chunks::<4>().0.iter().map(|p| p[3]) {
            assert_eq!(a, 255);
        }
    }

    #[test]
    fn crop_single_pixel() {
        let src = make_rgba(4, 4);
        let out = crop_rgba(&src, 4, 4, r(2, 3, 3, 4)).unwrap();
        assert_eq!(out.len(), 4);
        assert_eq!(out, pixel(&src, 4, 2, 3));
    }

    #[test]
    fn crop_last_row_and_column() {
        let src = make_rgba(4, 4);
        let out = crop_rgba(&src, 4, 4, r(3, 3, 4, 4)).unwrap();
        assert_eq!(out, pixel(&src, 4, 3, 3));
    }

    #[test]
    fn crop_rejects_empty_rect() {
        let src = make_rgba(4, 4);
        assert!(crop_rgba(&src, 4, 4, r(1, 1, 1, 1)).is_err());
        assert!(crop_rgba(&src, 4, 4, r(2, 2, 1, 1)).is_err());
        assert!(crop_rgba(&src, 4, 4, r(1, 1, 2, 1)).is_err());
        assert!(crop_rgba(&src, 4, 4, r(1, 1, 1, 2)).is_err());
    }

    #[test]
    fn crop_rejects_out_of_bounds() {
        let src = make_rgba(4, 4);
        assert!(crop_rgba(&src, 4, 4, r(0, 0, 5, 4)).is_err());
        assert!(crop_rgba(&src, 4, 4, r(0, 0, 4, 5)).is_err());
        assert!(crop_rgba(&src, 4, 4, r(-1, 0, 4, 4)).is_err());
        assert!(crop_rgba(&src, 4, 4, r(0, -1, 4, 4)).is_err());
        assert!(crop_rgba(&src, 4, 4, r(1, 1, 3, 3)).is_ok());
    }

    #[test]
    fn crop_rejects_wrong_source_len() {
        let src = vec![0u8; 4 * 4 * 4 - 1];
        assert!(crop_rgba(&src, 4, 4, r(0, 0, 4, 4)).is_err());
        let src = vec![0u8; 4 * 4 * 4 + 1];
        assert!(crop_rgba(&src, 4, 4, r(0, 0, 4, 4)).is_err());
        assert!(crop_rgba(&[], 0, 0, r(0, 0, 1, 1)).is_err());
    }

    #[test]
    fn crop_simulated_multi_monitor_virtual_desktop_with_negative_origin() {
        // Virtual 3840x1080 over two monitors; snapshot localized to origin
        // -1920. Select a rect spanning the boundary; crop from *virtual*
        // snapshot; verify pixels come from correct source offsets.
        let width = 3840u32;
        let height = 1080u32;
        let src = make_rgba(width, height);
        // Screen rect from -100,50 to 200,300 at origin -1920,0 ==
        // client rect 1820,50 - 2120,300 == 300x250.
        let rect = selection_rect_client(p(-100, 50), p(200, 300), p(-1920, 0), width, height);
        assert_eq!(rect, r(1820, 50, 2120, 300));
        let out = crop_rgba(&src, width, height, rect).unwrap();
        let out_w = rect.width() as u32;
        let out_h = rect.height() as u32;
        assert_eq!(out_w, 300);
        assert_eq!(out_h, 250);
        assert_eq!(out.len(), (out_w * out_h * 4) as usize);
        // Check a pixel at output (150,125): source (1820+150,50+125)=(1970,175).
        assert_eq!(pixel(&out, out_w, 150, 125), pixel(&src, width, 1970, 175));
        // Pixel at boundary between monitors: output x=1920-1820=100 maps to
        // source x=1920 which is the first pixel of the right monitor.
        assert_eq!(pixel(&out, out_w, 100, 125), pixel(&src, width, 1920, 175));
    }

    #[test]
    fn crop_region_output_len_matches_contract() {
        let src = make_rgba(100, 50);
        let rect = clamp_rect(normalize_rect(p(10, 10), p(60, 30)), 100, 50);
        let out = crop_rgba(&src, 100, 50, rect).unwrap();
        let w = rect.width_u32();
        let h = rect.height_u32();
        assert_eq!(out.len(), (w * h * 4) as usize);
        assert!(out.as_chunks::<4>().0.iter().all(|px| px[3] == 255));
    }

    // --- channel conversion --------------------------------------------------

    #[test]
    fn rgba_bgra_roundtrip_opaque() {
        let rgba = vec![
            1, 2, 3, 255, 10, 20, 30, 255, 255, 0, 127, 255, 9, 9, 9, 255,
        ];
        let bgra = rgba_to_bgra(&rgba).unwrap();
        assert_eq!(
            bgra,
            vec![
                3, 2, 1, 255, 30, 20, 10, 255, 127, 0, 255, 255, 9, 9, 9, 255
            ]
        );
        let back = bgra_to_rgba(&bgra);
        assert_eq!(back, rgba);
    }

    #[test]
    fn bgra_to_rgba_forces_alpha_and_orders_channels() {
        let bgra = vec![10, 20, 30, 0, 1, 2, 3, 99];
        let rgba = bgra_to_rgba(&bgra);
        assert_eq!(rgba, vec![30, 20, 10, 255, 3, 2, 1, 255]);
    }

    #[test]
    fn rgba_to_bgra_rejects_non_multiple_of_4() {
        assert!(rgba_to_bgra(&[1, 2, 3]).is_err());
    }

    #[test]
    fn darken_pixels_matches_dim_channel_on_pairs_tail_and_remainder() {
        // 255 pixels: an odd count exercises the 8-byte pairs, the 4-byte tail
        // and a 3-byte remainder that must be left untouched (as before).
        let mut pixels: Vec<u8> = (0..=255u8).cycle().take(255 * 4).collect();
        pixels.extend_from_slice(&[10, 20, 30]);
        let original = pixels.clone();
        darken_pixels(&mut pixels);

        let mut expected = original.clone();
        let whole = expected.len() - 3;
        for px in expected[..whole].as_chunks_mut::<4>().0 {
            px[0] = dim_channel(px[0]);
            px[1] = dim_channel(px[1]);
            px[2] = dim_channel(px[2]);
            px[3] = 255;
        }
        assert_eq!(pixels, expected);
        assert_eq!(&pixels[whole..], &[10, 20, 30]);

        // Degenerate lengths are no-ops or single-pixel work, never panics.
        for len in [0usize, 1, 2, 3, 4, 7, 8, 9, 12] {
            let mut buf = vec![255u8; len];
            darken_pixels(&mut buf);
            assert_eq!(buf.len(), len);
            if len >= 4 {
                assert_eq!(buf[3], 255);
                assert_eq!(buf[0], dim_channel(255));
            }
        }
    }

    #[test]
    fn crop_matches_naive_reference_for_every_rect_of_a_small_frame() {
        let (w, h) = (7u32, 5u32);
        // BGRX source with distinct bytes so channel swaps cannot hide.
        let src: Vec<u8> = (0..(w * h * 4)).map(|i| (i % 251) as u8).collect();
        for top in 0..h as i32 {
            for left in 0..w as i32 {
                for bottom in top + 1..=h as i32 {
                    for right in left + 1..=w as i32 {
                        let rect = r(left, top, right, bottom);
                        let out = crop_bgra_to_rgba(&src, w, h, rect).unwrap();
                        let mut expected = Vec::new();
                        for y in top..bottom {
                            for x in left..right {
                                let s = ((y as u32 * w + x as u32) * 4) as usize;
                                expected.extend_from_slice(&[src[s + 2], src[s + 1], src[s], 255]);
                            }
                        }
                        assert_eq!(out, expected, "rect {rect:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn dim_channel_darkens_but_stays_opaque() {
        assert_eq!(dim_channel(0), 0);
        assert_eq!(dim_channel(255), (255 * DIM_PERCENT / 100) as u8);
        assert_eq!(dim_channel(100), 45);
        assert!(dim_channel(255) < 255);
    }

    /// PNG through the real capture encoder, so every roundtrip test below
    /// exercises the shipped policy (Level(3) + Adaptive, RGB8 when opaque)
    /// instead of a second, divergent encoder.
    fn encode_rgba_png(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        encode_capture_png(&mut out, rgba, width, height).expect("PNG encode");
        out
    }

    fn decode_rgba_png(png: &[u8]) -> ((u32, u32), Vec<u8>) {
        let decoded =
            image::load_from_memory_with_format(png, image::ImageFormat::Png).expect("PNG decode");
        let rgba = decoded.to_rgba8();
        (rgba.dimensions(), rgba.into_raw())
    }

    // --- capture PNG policy (Level(3) + RGB8 when fully opaque) --------------

    /// IHDR of a PNG: (bit depth, color type). Color type 2 is RGB (no alpha
    /// channel at all); 6 is RGBA.
    fn png_ihdr(png: &[u8]) -> (u8, u8) {
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "firma PNG");
        assert_eq!(&png[12..16], b"IHDR", "el primer chunk debe ser IHDR");
        (png[24], png[25])
    }

    /// Deterministic opaque-or-transparent RGBA: channels vary per pixel so a
    /// channel swap or a lost alpha cannot hide; `alpha` sets the alpha byte.
    fn rgba_with_alpha(width: u32, height: u32, alpha: impl Fn(usize) -> u8) -> Vec<u8> {
        let mut v = vec![0u8; (width as usize) * (height as usize) * 4];
        for (i, px) in v.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            px[0] = (i % 251) as u8;
            px[1] = ((i * 7) % 253) as u8;
            px[2] = ((i * 13) % 255) as u8;
            px[3] = alpha(i);
        }
        v
    }

    #[test]
    fn owned_and_borrowed_png_match_for_opaque_and_translucent_pixels() {
        for (w, h) in [(1, 1), (2, 1), (17, 31), (513, 7)] {
            let mut pixels = make_rgba(w, h);
            for alpha in [255, 0, 127] {
                *pixels.last_mut().unwrap() = alpha;
                let mut png = Vec::new();
                encode_pixels(&mut png, pixels.clone().into(), w, h).unwrap();
                assert_eq!(png, encode_rgba_png(&pixels, w, h));
                assert_eq!(decode_rgba_png(&png).1, pixels);
            }
        }
    }

    #[test]
    fn opaque_capture_png_is_rgb8_and_decodes_pixel_identical() {
        let (w, h) = (37u32, 23u32);
        let rgba = rgba_with_alpha(w, h, |_| 255);
        assert!(rgba_is_opaque(&rgba));
        let png = encode_rgba_png(&rgba, w, h);
        // Color type 2 + depth 8: no alpha plane is written. If someone goes
        // back to Rgba8 for opaque captures this assertion fails.
        assert_eq!(
            png_ihdr(&png),
            (8, 2),
            "una captura opaca debe codificarse RGB8 (color type 2), sin canal alfa"
        );
        let (dims, raw) = decode_rgba_png(&png);
        assert_eq!(dims, (w, h));
        assert_eq!(
            raw, rgba,
            "RGB8 decodificado debe restaurar alfa 255 exacto"
        );
    }

    #[test]
    fn capture_png_keeps_rgba8_when_any_pixel_has_real_transparency() {
        let (w, h) = (17u32, 9u32);
        let cases = [
            // A single pixel at 254 is already real transparency.
            rgba_with_alpha(w, h, |i| if i == 7 { 254 } else { 255 }),
            rgba_with_alpha(w, h, |i| if i % 5 == 0 { 0 } else { 255 }),
            rgba_with_alpha(w, h, |i| (i % 256) as u8),
            rgba_with_alpha(w, h, |_| 0),
        ];
        for (i, rgba) in cases.iter().enumerate() {
            assert!(!rgba_is_opaque(rgba), "caso {i} no es opaco");
            let png = encode_rgba_png(rgba, w, h);
            assert_eq!(
                png_ihdr(&png),
                (8, 6),
                "caso {i}: transparencia real exige RGBA8 (color type 6)"
            );
            let (dims, raw) = decode_rgba_png(&png);
            assert_eq!(dims, (w, h));
            assert_eq!(&raw, rgba, "caso {i}: RGBA8 conserva el alfa exacto");
        }
    }

    #[test]
    fn portable_png_encoding_works_without_a_windows_backend() {
        let (w, h) = (5u32, 3u32);
        let rgba = rgba_with_alpha(w, h, |_| 255);
        let png = encode_rgba_png(&rgba, w, h);
        let (dims, raw) = decode_rgba_png(&png);
        assert_eq!(dims, (w, h));
        assert_eq!(raw, rgba);
    }

    #[test]
    fn capture_png_rejects_mismatched_dimensions_and_partial_pixels() {
        let rgba = vec![9u8; 3 * 2 * 4]; // 3x2 RGBA válido
        let mut out = Vec::new();
        assert!(encode_capture_png(&mut out, &rgba, 3, 3).is_err());
        assert!(encode_capture_png(&mut out, &rgba[..rgba.len() - 1], 3, 2).is_err());
        assert!(encode_capture_png(&mut out, &[], 0, 0).is_err());
        assert!(encode_capture_png(&mut out, &[], 0, 5).is_err());
        // A partial pixel is never treated as opaque (nor encoded as RGB).
        assert!(!rgba_is_opaque(&[255, 255, 255]));
        assert!(!rgba_is_opaque(&[]));
        assert!(encode_capture_png(&mut out, &rgba, 3, 2).is_ok());
    }
}
