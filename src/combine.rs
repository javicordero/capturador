//! Combining capture images into vertical, horizontal and grid layouts.
//!
//! Pure output construction: [`combine`] only borrows the RGBA buffers it is
//! given and returns a newly allocated image.  Source images are never mutated.
//! [`combine_from_paths`] is the only entry point that touches the filesystem,
//! and it **only reads** PNG files: nothing is written, renamed or re-encoded,
//! so the original captures stay byte-identical on disk.
//!
//! Layout rules:
//!
//! * [`CombineLayout::Vertical`]: inputs stacked top-to-bottom, left aligned,
//!   shorter rows padded with transparent pixels.  Output width is the widest
//!   input; output height is the sum of input heights.
//! * [`CombineLayout::Horizontal`]: inputs placed left-to-right, top aligned,
//!   shorter columns padded with transparent pixels.  Output height is the
//!   tallest input; output width is the sum of input widths.
//! * [`CombineLayout::Grid`]: row-major placement (left to right, then top to
//!   bottom) in uniform cells as wide and tall as the largest input.  Output is
//!   always `columns * cell_width` by `rows * cell_height`; cells left over in
//!   an incomplete last row stay fully transparent.
//!
//! Output shapes are validated against [`MemoryLimits`] **before** the output
//! buffer is allocated, and every addition, multiplication and `u32`/`usize`
//! conversion involved is checked.  Exceeding a limit returns an explicit
//! [`CombineError::LimitExceeded`] naming the resource; overflow returns
//! [`CombineError::Overflow`]; allocator refusal returns
//! [`CombineError::AllocationFailed`].
//!
//! Memory note: each input pixel lands on a distinct output pixel in every
//! layout, so `sum(input pixels) <= output pixels`.  A passing output check
//! therefore also bounds the aggregate raster bytes of the inputs by the same
//! `max_rgba_bytes` budget.  Decoding itself (see [`combine_from_paths`]) is
//! additionally constrained at the decoder with [`image::Limits`] derived from
//! the same budget.

use image::{ImageFormat, ImageReader, RgbaImage};
use std::{
    io::BufReader,
    path::{Path, PathBuf},
};

// ---------------------------------------------------------------------------
// Shared raster limits and errors
// ---------------------------------------------------------------------------

/// Limits checked before output allocation.  A rendered pixel counts as four
/// RGBA bytes.  `max_rgba_bytes` limits the output raster buffer, not PNG
/// compression.  Width, height, pixel and byte calculations are checked for
/// overflow.  Allocation failure is returned rather than silently truncating.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MemoryLimits {
    pub max_width: u32,
    pub max_height: u32,
    pub max_pixels: u64,
    pub max_rgba_bytes: u64,
    /// Maximum number of input images accepted by a combination.
    pub max_inputs: usize,
}

impl Default for MemoryLimits {
    fn default() -> Self {
        // Conservative per-operation defaults; callers can explicitly choose a
        // larger budget.  No global allocation or process-wide state is used.
        const MAX_WIDTH: u32 = 16_384;
        const MAX_HEIGHT: u32 = 16_384;
        const MAX_PIXELS: u64 = 64_000_000;
        const MAX_RGBA_BYTES: u64 = 256_000_000;
        Self {
            max_width: MAX_WIDTH,
            max_height: MAX_HEIGHT,
            max_pixels: MAX_PIXELS,
            max_rgba_bytes: MAX_RGBA_BYTES,
            max_inputs: 32,
        }
    }
}

/// Error produced while validating or building a combined image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CombineError {
    /// Width/height must be non-zero.
    InvalidDimensions,
    InvalidOperation(String),
    LimitExceeded {
        resource: &'static str,
        requested: u64,
        limit: u64,
    },
    /// Checked arithmetic or conversion to a platform-sized length overflowed.
    Overflow,
    /// The configured checks passed, but the allocator refused the buffer.
    AllocationFailed,
}

pub type CombineResult<T> = Result<T, CombineError>;

// ---------------------------------------------------------------------------
// Public contract
// ---------------------------------------------------------------------------

/// Arrangement requested from [`combine`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CombineLayout {
    /// Top-to-bottom stack.
    #[default]
    Vertical,
    /// Left-to-right row.
    Horizontal,
    /// Row-major grid with exactly `columns` cells per row (`columns >= 1`).
    ///
    /// The last row may be incomplete; missing cells remain transparent.
    Grid { columns: usize },
}

impl CombineLayout {
    fn validate(self) -> CombineResult<()> {
        match self {
            Self::Grid { columns: 0 } => Err(CombineError::InvalidOperation(
                "grid layout needs at least one column".to_string(),
            )),
            _ => Ok(()),
        }
    }
}

/// Combine `images` into a new image using `layout`.
///
/// Inputs are borrowed in the given order and are never modified.  Vertical
/// and horizontal layouts share the checked linear blit; the grid is built
/// with the same checked limits and error variants.
pub fn combine(
    images: &[RgbaImage],
    layout: CombineLayout,
    limits: &MemoryLimits,
) -> CombineResult<RgbaImage> {
    layout.validate()?;
    match layout {
        CombineLayout::Vertical | CombineLayout::Horizontal => {
            combine_linear(images, layout, limits)
        }
        CombineLayout::Grid { columns } => combine_grid(images, columns, limits),
    }
}

/// Stack or join `images` in a single row/column, padding with transparency.
///
/// The output shape is validated before allocation, every offset is checked,
/// and each source is copied with [`image::imageops::replace`], which copies
/// RGBA pixels verbatim (no alpha blending).
fn combine_linear(
    images: &[RgbaImage],
    layout: CombineLayout,
    limits: &MemoryLimits,
) -> CombineResult<RgbaImage> {
    ensure_input_count(images.len(), limits)?;
    for image in images {
        if image.width() == 0 || image.height() == 0 {
            return Err(CombineError::InvalidDimensions);
        }
    }

    let dimensions: Vec<(u32, u32)> = images.iter().map(|image| image.dimensions()).collect();
    let (width, height) = output_shape(&dimensions, layout)
        .and_then(|(width, height)| check_raster(width, height, limits))?;

    let mut output = allocate_rgba(width, height)?;
    let mut offset_x = 0_u32;
    let mut offset_y = 0_u32;
    for source in images {
        image::imageops::replace(
            &mut output,
            source,
            i64::from(offset_x),
            i64::from(offset_y),
        );
        match layout {
            CombineLayout::Vertical => {
                offset_y = offset_y
                    .checked_add(source.height())
                    .ok_or(CombineError::Overflow)?;
            }
            CombineLayout::Horizontal => {
                offset_x = offset_x
                    .checked_add(source.width())
                    .ok_or(CombineError::Overflow)?;
            }
            CombineLayout::Grid { .. } => {
                unreachable!("combine_linear only handles linear layouts")
            }
        }
    }
    Ok(output)
}

/// Decode the PNG files at `paths` **in the given order** and combine them.
///
/// Only reads.  Files are decoded one at a time and never overwritten; writing
/// the returned image (for example to a new file next to the originals) is the
/// caller's decision, not this module's.  Pass
/// [`crate::batch::Batch::paths`] or [`crate::batch::Batch::selected_paths`],
/// whose order is the batch order.
///
/// Errors are `String` values ready to show to a Spanish-speaking user and
/// always name the offending path.  Before any pixel buffer is allocated the
/// sizes of all files are read from their headers, the combined shape is
/// validated against `limits`, and every input is validated individually; the
/// decoders additionally run with [`image::Limits`] derived from the same
/// memory budget.
pub fn combine_from_paths(
    paths: &[PathBuf],
    layout: CombineLayout,
    limits: &MemoryLimits,
) -> Result<RgbaImage, String> {
    if let CombineLayout::Grid { columns: 0 } = layout {
        return Err("La cuadrícula necesita al menos una columna".to_string());
    }
    if paths.is_empty() {
        return Err("No hay capturas para combinar".to_string());
    }
    if let Err(error) = ensure_input_count(paths.len(), limits) {
        return Err(format!(
            "No se pueden combinar {} capturas: {}",
            paths.len(),
            describe(&error)
        ));
    }

    // First pass: header dimensions only, no pixel allocation.
    let mut dimensions = Vec::with_capacity(paths.len());
    for path in paths {
        let size = read_png_dimensions(path)?;
        check_raster(u64::from(size.0), u64::from(size.1), limits).map_err(|error| {
            format!(
                "La captura «{}» excede los límites: {}",
                path.display(),
                describe(&error)
            )
        })?;
        dimensions.push(size);
    }

    // Validate the combined shape before decoding anything.
    output_shape(&dimensions, layout)
        .and_then(|(width, height)| check_raster(width, height, limits))
        .map_err(|error| {
            format!(
                "El resultado combinado excede los límites: {}",
                describe(&error)
            )
        })?;

    // Second pass: decode in order, guarding against files changed meanwhile.
    let mut images = Vec::with_capacity(paths.len());
    for (path, expected) in paths.iter().zip(&dimensions) {
        let image = decode_png(path, limits)?;
        if image.dimensions() != *expected {
            return Err(format!(
                "La captura «{}» cambió de tamaño durante la operación",
                path.display()
            ));
        }
        images.push(image);
    }

    let combined = combine(&images, layout, limits)
        .map_err(|error| format!("No se pudo combinar: {}", describe(&error)))?;
    Ok(combined)
}

// ---------------------------------------------------------------------------
// Grid construction
// ---------------------------------------------------------------------------

fn combine_grid(
    images: &[RgbaImage],
    columns: usize,
    limits: &MemoryLimits,
) -> CombineResult<RgbaImage> {
    ensure_input_count(images.len(), limits)?;
    for image in images {
        if image.width() == 0 || image.height() == 0 {
            return Err(CombineError::InvalidDimensions);
        }
    }

    let dimensions: Vec<(u32, u32)> = images.iter().map(|image| image.dimensions()).collect();
    let (width, height) = output_shape(&dimensions, CombineLayout::Grid { columns })
        .and_then(|(width, height)| check_raster(width, height, limits))?;

    let columns = u64::try_from(columns).map_err(|_| CombineError::Overflow)?;
    let cell_width = dimensions
        .iter()
        .map(|(width, _)| u64::from(*width))
        .max()
        .unwrap_or(0);
    let cell_height = dimensions
        .iter()
        .map(|(_, height)| u64::from(*height))
        .max()
        .unwrap_or(0);

    let mut output = allocate_rgba(width, height)?;
    for (index, source) in images.iter().enumerate() {
        let index = u64::try_from(index).map_err(|_| CombineError::Overflow)?;
        let column = index % columns;
        let row = index / columns;
        let origin_x = to_u32(
            column
                .checked_mul(cell_width)
                .ok_or(CombineError::Overflow)?,
        )?;
        let origin_y = to_u32(row.checked_mul(cell_height).ok_or(CombineError::Overflow)?)?;
        // Geometry above guarantees the source fits: the output is an exact
        // multiple of the cell size and each cell is at least as large as any
        // input.  `replace` copies pixels without alpha blending.
        image::imageops::replace(
            &mut output,
            source,
            i64::from(origin_x),
            i64::from(origin_y),
        );
    }
    Ok(output)
}

// ---------------------------------------------------------------------------
// Checked geometry, allocation, decoding
// ---------------------------------------------------------------------------

fn ensure_input_count(count: usize, limits: &MemoryLimits) -> CombineResult<()> {
    if count == 0 {
        return Err(CombineError::InvalidOperation(
            "at least one image is required".to_string(),
        ));
    }
    if count > limits.max_inputs {
        return Err(CombineError::LimitExceeded {
            resource: "max_inputs",
            requested: u64::try_from(count).unwrap_or(u64::MAX),
            limit: u64::try_from(limits.max_inputs).unwrap_or(u64::MAX),
        });
    }
    Ok(())
}

/// Output size in pixels for `dimensions`, before limit checks.  Linear
/// layouts stack (max width, summed heights) or join (summed widths, max
/// height); the grid uses uniform cells.
fn output_shape(dimensions: &[(u32, u32)], layout: CombineLayout) -> CombineResult<(u64, u64)> {
    match layout {
        CombineLayout::Vertical => {
            let mut width = 0_u64;
            let mut height = 0_u64;
            for &(image_width, image_height) in dimensions {
                width = width.max(u64::from(image_width));
                height = height
                    .checked_add(u64::from(image_height))
                    .ok_or(CombineError::Overflow)?;
            }
            Ok((width, height))
        }
        CombineLayout::Horizontal => {
            let mut width = 0_u64;
            let mut height = 0_u64;
            for &(image_width, image_height) in dimensions {
                width = width
                    .checked_add(u64::from(image_width))
                    .ok_or(CombineError::Overflow)?;
                height = height.max(u64::from(image_height));
            }
            Ok((width, height))
        }
        CombineLayout::Grid { columns } => {
            if columns == 0 {
                return Err(CombineError::InvalidOperation(
                    "grid layout needs at least one column".to_string(),
                ));
            }
            let columns = u64::try_from(columns).map_err(|_| CombineError::Overflow)?;
            let count = u64::try_from(dimensions.len()).map_err(|_| CombineError::Overflow)?;
            let rows = count.div_ceil(columns);
            let cell_width = dimensions
                .iter()
                .map(|(width, _)| u64::from(*width))
                .max()
                .unwrap_or(0);
            let cell_height = dimensions
                .iter()
                .map(|(_, height)| u64::from(*height))
                .max()
                .unwrap_or(0);
            let width = cell_width
                .checked_mul(columns)
                .ok_or(CombineError::Overflow)?;
            let height = cell_height
                .checked_mul(rows)
                .ok_or(CombineError::Overflow)?;
            Ok((width, height))
        }
    }
}

/// Validate a candidate output raster against every configured budget.
fn check_raster(width: u64, height: u64, limits: &MemoryLimits) -> CombineResult<(u32, u32)> {
    if width == 0 || height == 0 {
        return Err(CombineError::InvalidDimensions);
    }
    if width > u64::from(limits.max_width) {
        return Err(CombineError::LimitExceeded {
            resource: "max_width",
            requested: width,
            limit: u64::from(limits.max_width),
        });
    }
    if height > u64::from(limits.max_height) {
        return Err(CombineError::LimitExceeded {
            resource: "max_height",
            requested: height,
            limit: u64::from(limits.max_height),
        });
    }
    let pixels = width.checked_mul(height).ok_or(CombineError::Overflow)?;
    if pixels > limits.max_pixels {
        return Err(CombineError::LimitExceeded {
            resource: "max_pixels",
            requested: pixels,
            limit: limits.max_pixels,
        });
    }
    let rgba_bytes = pixels.checked_mul(4).ok_or(CombineError::Overflow)?;
    if rgba_bytes > limits.max_rgba_bytes {
        return Err(CombineError::LimitExceeded {
            resource: "max_rgba_bytes",
            requested: rgba_bytes,
            limit: limits.max_rgba_bytes,
        });
    }
    Ok((to_u32(width)?, to_u32(height)?))
}

fn to_u32(value: u64) -> CombineResult<u32> {
    u32::try_from(value).map_err(|_| CombineError::Overflow)
}

fn allocate_rgba(width: u32, height: u32) -> CombineResult<RgbaImage> {
    let pixels = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or(CombineError::Overflow)?;
    let rgba_bytes = pixels.checked_mul(4).ok_or(CombineError::Overflow)?;
    let length = usize::try_from(rgba_bytes).map_err(|_| CombineError::Overflow)?;
    let mut raw = Vec::new();
    raw.try_reserve_exact(length)
        .map_err(|_| CombineError::AllocationFailed)?;
    raw.resize(length, 0);
    RgbaImage::from_raw(width, height, raw).ok_or(CombineError::AllocationFailed)
}

/// Decoder limits derived from the caller's budget: strict maximum width and
/// height, plus a best-effort allocation ceiling.
fn png_limits(limits: &MemoryLimits) -> image::Limits {
    // `image::Limits` is `#[non_exhaustive]`: adjust a base value field by field
    // and set every field explicitly.
    let mut decoder_limits = image::Limits::no_limits();
    decoder_limits.max_image_width = Some(limits.max_width);
    decoder_limits.max_image_height = Some(limits.max_height);
    decoder_limits.max_alloc = Some(limits.max_rgba_bytes);
    decoder_limits
}

fn read_png_dimensions(path: &Path) -> Result<(u32, u32), String> {
    let file = std::fs::File::open(path)
        .map_err(|error| format!("No se pudo abrir «{}»: {error}", path.display()))?;
    ImageReader::with_format(BufReader::new(file), ImageFormat::Png)
        .into_dimensions()
        .map_err(|error| format!("PNG ilegible en «{}»: {error}", path.display()))
}

fn decode_png(path: &Path, limits: &MemoryLimits) -> Result<RgbaImage, String> {
    let file = std::fs::File::open(path)
        .map_err(|error| format!("No se pudo abrir «{}»: {error}", path.display()))?;
    let mut reader = ImageReader::with_format(BufReader::new(file), ImageFormat::Png);
    reader.limits(png_limits(limits));
    let decoded = reader
        .decode()
        .map_err(|error| format!("No se pudo decodificar «{}»: {error}", path.display()))?;
    Ok(decoded.into_rgba8())
}

/// Spanish description of a combination error for `combine_from_paths` messages.
fn describe(error: &CombineError) -> String {
    match error {
        CombineError::LimitExceeded {
            resource,
            requested,
            limit,
        } => format!("límite «{resource}» superado: {requested} > {limit}"),
        CombineError::InvalidDimensions => {
            "dimensiones no válidas (ancho y alto deben ser mayores que cero)".to_string()
        }
        CombineError::Overflow => "el cálculo de tamaño se desbordó".to_string(),
        CombineError::AllocationFailed => {
            "no hay memoria suficiente para la imagen combinada".to_string()
        }
        CombineError::InvalidOperation(message) => format!("operación no válida: {message}"),
    }
}

// ---------------------------------------------------------------------------
// Synthetic, headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ExtendedColorType, ImageEncoder, Rgba};
    use std::{
        sync::atomic::{AtomicU64, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };

    const RED: [u8; 4] = [255, 0, 0, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const YELLOW: [u8; 4] = [255, 255, 0, 255];
    const MAGENTA: [u8; 4] = [255, 0, 255, 255];
    const TRANSPARENT: [u8; 4] = [0, 0, 0, 0];

    fn solid(width: u32, height: u32, color: [u8; 4]) -> RgbaImage {
        let mut image = RgbaImage::new(width, height);
        for pixel in image.pixels_mut() {
            *pixel = Rgba(color);
        }
        image
    }

    fn large_limits() -> MemoryLimits {
        MemoryLimits {
            max_width: 10_000,
            max_height: 10_000,
            max_pixels: 100_000_000,
            max_rgba_bytes: 400_000_000,
            max_inputs: 1_000,
        }
    }

    /// Temporary directory removed on drop.  Tests never touch real captures.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new() -> Self {
            static SERIAL: AtomicU64 = AtomicU64::new(0);
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default();
            let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "capturador-combine-{}-{stamp}-{serial}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("directorio temporal");
            Self { path }
        }

        fn join(&self, name: &str) -> PathBuf {
            self.path.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn write_png(path: &Path, image: &RgbaImage) {
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(
                image.as_raw(),
                image.width(),
                image.height(),
                ExtendedColorType::Rgba8,
            )
            .expect("codificar PNG de prueba");
        std::fs::write(path, png).expect("escribir PNG de prueba");
    }

    // -- in-memory layouts ---------------------------------------------------

    #[test]
    fn vertical_stacks_top_to_bottom_and_pads_with_transparency() {
        let top = solid(2, 2, RED);
        let bottom = solid(3, 1, BLUE);
        let before_top = top.as_raw().clone();
        let before_bottom = bottom.as_raw().clone();

        let combined = combine(
            &[top.clone(), bottom.clone()],
            CombineLayout::Vertical,
            &large_limits(),
        )
        .expect("combinar en vertical");

        assert_eq!(combined.dimensions(), (3, 3));
        assert_eq!(combined.get_pixel(0, 0).0, RED);
        assert_eq!(combined.get_pixel(1, 1).0, RED);
        assert_eq!(combined.get_pixel(2, 1).0, TRANSPARENT);
        assert_eq!(combined.get_pixel(0, 2).0, BLUE);
        assert_eq!(combined.get_pixel(2, 2).0, BLUE);
        assert_eq!(top.as_raw(), &before_top, "el original no cambia");
        assert_eq!(bottom.as_raw(), &before_bottom, "el original no cambia");
    }

    #[test]
    fn horizontal_places_left_to_right_and_pads_with_transparency() {
        let left = solid(1, 2, GREEN);
        let right = solid(2, 1, YELLOW);

        let combined = combine(&[left, right], CombineLayout::Horizontal, &large_limits())
            .expect("combinar en horizontal");

        assert_eq!(combined.dimensions(), (3, 2));
        assert_eq!(combined.get_pixel(0, 0).0, GREEN);
        assert_eq!(combined.get_pixel(0, 1).0, GREEN);
        assert_eq!(combined.get_pixel(1, 0).0, YELLOW);
        assert_eq!(combined.get_pixel(2, 0).0, YELLOW);
        assert_eq!(combined.get_pixel(1, 1).0, TRANSPARENT);
        assert_eq!(combined.get_pixel(2, 1).0, TRANSPARENT);
    }

    #[test]
    fn grid_fills_rows_and_leaves_unused_cells_transparent() {
        let images = vec![
            solid(2, 2, RED),
            solid(3, 1, GREEN),
            solid(1, 3, BLUE),
            solid(2, 2, YELLOW),
            solid(4, 1, MAGENTA),
        ];

        let combined = combine(&images, CombineLayout::Grid { columns: 2 }, &large_limits())
            .expect("combinar en cuadrícula");

        // Cell size 4x3, three rows of two cells.
        assert_eq!(combined.dimensions(), (8, 9));
        assert_eq!(combined.get_pixel(0, 0).0, RED);
        assert_eq!(combined.get_pixel(4, 0).0, GREEN);
        assert_eq!(combined.get_pixel(3, 2).0, TRANSPARENT);
        assert_eq!(combined.get_pixel(0, 3).0, BLUE);
        assert_eq!(combined.get_pixel(4, 3).0, YELLOW);
        assert_eq!(combined.get_pixel(6, 5).0, TRANSPARENT);
        assert_eq!(combined.get_pixel(0, 6).0, MAGENTA);
        assert_eq!(combined.get_pixel(4, 6).0, TRANSPARENT);
        assert_eq!(combined.get_pixel(7, 8).0, TRANSPARENT);
    }

    #[test]
    fn grid_with_more_columns_than_images_stays_one_row() {
        let images = vec![solid(2, 2, RED), solid(2, 2, GREEN), solid(2, 2, BLUE)];

        let combined = combine(&images, CombineLayout::Grid { columns: 5 }, &large_limits())
            .expect("cuadrícula ancha");

        assert_eq!(combined.dimensions(), (10, 2));
        assert_eq!(combined.get_pixel(0, 0).0, RED);
        assert_eq!(combined.get_pixel(2, 0).0, GREEN);
        assert_eq!(combined.get_pixel(4, 0).0, BLUE);
        assert_eq!(combined.get_pixel(6, 0).0, TRANSPARENT);
        assert_eq!(combined.get_pixel(9, 1).0, TRANSPARENT);
    }

    #[test]
    fn single_image_keeps_its_size_in_every_layout() {
        let source = solid(5, 3, RED);
        for layout in [
            CombineLayout::Vertical,
            CombineLayout::Horizontal,
            CombineLayout::Grid { columns: 1 },
        ] {
            let combined =
                combine(std::slice::from_ref(&source), layout, &large_limits()).expect("1 imagen");
            assert_eq!(combined.dimensions(), (5, 3), "layout {layout:?}");
            assert_eq!(combined.as_raw(), source.as_raw(), "layout {layout:?}");
        }

        // A grid keeps the declared number of cells, even with one image.
        let combined = combine(
            std::slice::from_ref(&source),
            CombineLayout::Grid { columns: 4 },
            &large_limits(),
        )
        .expect("1 imagen en cuadrícula ancha");
        assert_eq!(combined.dimensions(), (20, 3));
        assert_eq!(combined.get_pixel(4, 2).0, RED);
        assert_eq!(combined.get_pixel(5, 0).0, TRANSPARENT);
        assert_eq!(combined.get_pixel(19, 2).0, TRANSPARENT);
    }

    #[test]
    fn combine_vertical_and_horizontal_preserves_order_and_pads_transparently() {
        let red = solid(1, 1, RED);
        let blue = solid(1, 1, BLUE);
        let green = solid(1, 1, GREEN);

        let vertical = combine(
            &[red.clone(), blue.clone(), green.clone()],
            CombineLayout::Vertical,
            &large_limits(),
        )
        .unwrap();
        assert_eq!(vertical.dimensions(), (1, 3));
        assert_eq!(vertical.get_pixel(0, 0).0, RED);
        assert_eq!(vertical.get_pixel(0, 1).0, BLUE);
        assert_eq!(vertical.get_pixel(0, 2).0, GREEN);

        let horizontal = combine(
            &[red, blue, green],
            CombineLayout::Horizontal,
            &large_limits(),
        )
        .unwrap();
        assert_eq!(horizontal.dimensions(), (3, 1));
        assert_eq!(horizontal.get_pixel(0, 0).0, RED);
        assert_eq!(horizontal.get_pixel(1, 0).0, BLUE);
        assert_eq!(horizontal.get_pixel(2, 0).0, GREEN);

        let ragged = [solid(1, 2, RED), solid(2, 1, BLUE)];
        let vertical = combine(&ragged, CombineLayout::Vertical, &large_limits()).unwrap();
        assert_eq!(vertical.dimensions(), (2, 3));
        assert_eq!(vertical.get_pixel(1, 0).0, TRANSPARENT, "padding");
        assert_eq!(vertical.get_pixel(1, 1).0, TRANSPARENT, "padding");
        assert_eq!(vertical.get_pixel(1, 2).0, BLUE);
        assert_eq!(vertical.get_pixel(0, 2).0, BLUE);

        let horizontal = combine(&ragged, CombineLayout::Horizontal, &large_limits()).unwrap();
        assert_eq!(horizontal.dimensions(), (3, 2));
        assert_eq!(horizontal.get_pixel(1, 1).0, TRANSPARENT, "padding");
        assert_eq!(horizontal.get_pixel(1, 0).0, BLUE);
    }

    #[test]
    fn combine_does_not_mutate_inputs_and_can_emit_png() {
        let first = solid(2, 2, RED);
        let second = solid(3, 1, BLUE);
        let first_before = first.as_raw().clone();
        let second_before = second.as_raw().clone();
        let combined = combine(
            &[first.clone(), second.clone()],
            CombineLayout::Vertical,
            &large_limits(),
        )
        .unwrap();
        assert_eq!(first.as_raw(), &first_before);
        assert_eq!(second.as_raw(), &second_before);
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(
                combined.as_raw(),
                combined.width(),
                combined.height(),
                ExtendedColorType::Rgba8,
            )
            .expect("codificar PNG de prueba");
        let decoded = image::load_from_memory_with_format(&png, ImageFormat::Png)
            .unwrap()
            .to_rgba8();
        assert_eq!(decoded.dimensions(), (3, 3));
    }

    #[test]
    fn combine_rejects_empty_too_many_and_overflow_without_allocating() {
        let image = solid(1, 1, RED);
        let limits = large_limits();
        assert!(matches!(
            combine(&[], CombineLayout::Vertical, &limits),
            Err(CombineError::InvalidOperation(_))
        ));
        assert!(matches!(
            combine(&[RgbaImage::new(0, 1)], CombineLayout::Vertical, &limits),
            Err(CombineError::InvalidDimensions)
        ));

        let mut too_few_inputs = limits;
        too_few_inputs.max_inputs = 1;
        assert!(matches!(
            combine(
                &[image.clone(), image],
                CombineLayout::Vertical,
                &too_few_inputs
            ),
            Err(CombineError::LimitExceeded {
                resource: "max_inputs",
                ..
            })
        ));

        // Exercise checked output arithmetic independently with values that
        // cannot be backed by actual tiny test images.
        let no_limits = MemoryLimits {
            max_width: u32::MAX,
            max_height: u32::MAX,
            max_pixels: u64::MAX,
            max_rgba_bytes: u64::MAX,
            max_inputs: usize::MAX,
        };
        assert!(matches!(
            check_raster(u64::MAX, u64::MAX, &no_limits),
            Err(CombineError::LimitExceeded { .. }) | Err(CombineError::Overflow)
        ));
        assert!(matches!(
            check_raster(u64::from(u32::MAX), u64::from(u32::MAX), &no_limits),
            Err(CombineError::Overflow)
        ));
    }

    #[test]
    fn combine_enforces_width_height_pixels_bytes_and_input_budgets() {
        let images = [solid(2, 2, RED), solid(2, 2, RED)];

        let mut max_width = large_limits();
        max_width.max_width = 3;
        assert!(matches!(
            combine(&images, CombineLayout::Horizontal, &max_width),
            Err(CombineError::LimitExceeded {
                resource: "max_width",
                ..
            })
        ));

        let mut max_height = large_limits();
        max_height.max_height = 3;
        assert!(matches!(
            combine(&images, CombineLayout::Vertical, &max_height),
            Err(CombineError::LimitExceeded {
                resource: "max_height",
                ..
            })
        ));

        let mut max_pixels = large_limits();
        max_pixels.max_pixels = 7;
        assert!(matches!(
            combine(&images, CombineLayout::Vertical, &max_pixels),
            Err(CombineError::LimitExceeded {
                resource: "max_pixels",
                ..
            })
        ));

        let mut max_bytes = large_limits();
        max_bytes.max_rgba_bytes = 31;
        assert!(matches!(
            combine(&images, CombineLayout::Horizontal, &max_bytes),
            Err(CombineError::LimitExceeded {
                resource: "max_rgba_bytes",
                ..
            })
        ));

        let mut max_inputs = large_limits();
        max_inputs.max_inputs = 1;
        assert!(matches!(
            combine(&images, CombineLayout::Vertical, &max_inputs),
            Err(CombineError::LimitExceeded {
                resource: "max_inputs",
                ..
            })
        ));
    }

    #[test]
    fn empty_input_and_zero_columns_are_rejected() {
        let limits = large_limits();
        assert!(matches!(
            combine(&[], CombineLayout::Vertical, &limits),
            Err(CombineError::InvalidOperation(_))
        ));
        let source = solid(2, 2, RED);
        assert!(matches!(
            combine(
                std::slice::from_ref(&source),
                CombineLayout::Grid { columns: 0 },
                &limits
            ),
            Err(CombineError::InvalidOperation(_))
        ));
    }

    #[test]
    fn zero_sized_input_is_rejected_in_grid() {
        let limits = large_limits();
        let images = [RgbaImage::new(0, 3), solid(2, 2, RED)];
        assert!(matches!(
            combine(&images, CombineLayout::Grid { columns: 1 }, &limits),
            Err(CombineError::InvalidDimensions)
        ));
    }

    #[test]
    fn grid_reports_the_exceeded_resource() {
        let images = [solid(100, 100, RED), solid(100, 100, GREEN)];
        let base = large_limits();

        let too_wide = MemoryLimits {
            max_width: 150,
            ..base
        };
        assert!(matches!(
            combine(&images, CombineLayout::Grid { columns: 2 }, &too_wide),
            Err(CombineError::LimitExceeded {
                resource: "max_width",
                ..
            })
        ));

        let too_tall = MemoryLimits {
            max_height: 150,
            ..base
        };
        assert!(matches!(
            combine(&images, CombineLayout::Grid { columns: 1 }, &too_tall),
            Err(CombineError::LimitExceeded {
                resource: "max_height",
                ..
            })
        ));

        let too_many_pixels = MemoryLimits {
            max_pixels: 10_000,
            ..base
        };
        assert!(matches!(
            combine(
                &images,
                CombineLayout::Grid { columns: 2 },
                &too_many_pixels
            ),
            Err(CombineError::LimitExceeded {
                resource: "max_pixels",
                ..
            })
        ));

        let too_few_bytes = MemoryLimits {
            max_rgba_bytes: 50_000,
            ..base
        };
        assert!(matches!(
            combine(&images, CombineLayout::Grid { columns: 2 }, &too_few_bytes),
            Err(CombineError::LimitExceeded {
                resource: "max_rgba_bytes",
                ..
            })
        ));

        let only_one = MemoryLimits {
            max_inputs: 1,
            ..base
        };
        assert!(matches!(
            combine(&images, CombineLayout::Grid { columns: 2 }, &only_one),
            Err(CombineError::LimitExceeded {
                resource: "max_inputs",
                ..
            })
        ));
    }

    #[test]
    fn linear_layouts_report_the_exceeded_resource() {
        let images = [solid(10, 10, RED), solid(10, 10, GREEN)];
        let limits = MemoryLimits {
            max_height: 15,
            ..large_limits()
        };
        assert!(matches!(
            combine(&images, CombineLayout::Vertical, &limits),
            Err(CombineError::LimitExceeded {
                resource: "max_height",
                ..
            })
        ));
    }

    #[test]
    fn vertical_png_wrapper_matches_rgba_result() {
        let images = [solid(2, 2, RED), solid(3, 1, BLUE)];
        let rgba = combine(&images, CombineLayout::Vertical, &large_limits()).unwrap();
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(
                rgba.as_raw(),
                rgba.width(),
                rgba.height(),
                ExtendedColorType::Rgba8,
            )
            .expect("codificar PNG de prueba");
        let decoded = image::load_from_memory_with_format(&png, ImageFormat::Png)
            .unwrap()
            .to_rgba8();
        assert_eq!(decoded.as_raw(), rgba.as_raw());
    }

    // -- path based entry point ---------------------------------------------

    #[test]
    fn combine_from_paths_reads_in_order_and_keeps_sources_intact() {
        let dir = TempDir::new();
        let first = dir.join("a.png");
        let second = dir.join("b.png");
        let third = dir.join("c.png");
        write_png(&first, &solid(2, 2, RED));
        write_png(&second, &solid(4, 1, GREEN));
        write_png(&third, &solid(1, 3, BLUE));
        let before = [
            std::fs::read(&first).unwrap(),
            std::fs::read(&second).unwrap(),
            std::fs::read(&third).unwrap(),
        ];

        let combined = combine_from_paths(
            &[first.clone(), second.clone(), third.clone()],
            CombineLayout::Grid { columns: 2 },
            &large_limits(),
        )
        .expect("combinar desde rutas");

        // Cell 4x3, two rows.
        assert_eq!(combined.dimensions(), (8, 6));
        assert_eq!(combined.get_pixel(0, 0).0, RED);
        assert_eq!(combined.get_pixel(1, 1).0, RED);
        assert_eq!(combined.get_pixel(4, 0).0, GREEN);
        assert_eq!(combined.get_pixel(0, 3).0, BLUE);
        assert_eq!(combined.get_pixel(4, 3).0, TRANSPARENT);
        assert_eq!(combined.get_pixel(7, 5).0, TRANSPARENT);

        for (path, expected) in [&first, &second, &third].iter().zip(before) {
            assert_eq!(
                std::fs::read(path).unwrap(),
                expected,
                "la captura original no se modifica: {}",
                path.display()
            );
        }
        assert_eq!(std::fs::read_dir(&dir.path).unwrap().count(), 3);
    }

    #[test]
    fn combine_from_paths_vertical_preserves_file_order() {
        let dir = TempDir::new();
        let first = dir.join("uno.png");
        let second = dir.join("dos.png");
        write_png(&first, &solid(2, 1, RED));
        write_png(&second, &solid(2, 2, BLUE));

        let combined =
            combine_from_paths(&[first, second], CombineLayout::Vertical, &large_limits())
                .expect("vertical desde rutas");

        assert_eq!(combined.dimensions(), (2, 3));
        assert_eq!(combined.get_pixel(0, 0).0, RED);
        assert_eq!(combined.get_pixel(0, 1).0, BLUE);
        assert_eq!(combined.get_pixel(0, 2).0, BLUE);
    }

    #[test]
    fn combine_from_paths_validates_before_reading_any_file() {
        let dir = TempDir::new();
        let missing = dir.join("no-existe.png");

        assert_eq!(
            combine_from_paths(&[], CombineLayout::Vertical, &large_limits()),
            Err("No hay capturas para combinar".to_string())
        );

        let error = combine_from_paths(
            std::slice::from_ref(&missing),
            CombineLayout::Grid { columns: 0 },
            &large_limits(),
        )
        .unwrap_err();
        assert!(
            error.contains("al menos una columna"),
            "la cuadrícula se valida antes de leer: {error}"
        );

        let error = combine_from_paths(
            std::slice::from_ref(&missing),
            CombineLayout::Vertical,
            &large_limits(),
        )
        .unwrap_err();
        assert!(error.contains("No se pudo abrir"), "{error}");
        assert!(error.contains("no-existe.png"), "{error}");
    }

    #[test]
    fn combine_from_paths_rejects_more_inputs_than_allowed() {
        let dir = TempDir::new();
        let path = dir.join("a.png");
        write_png(&path, &solid(2, 2, RED));
        let limits = MemoryLimits {
            max_inputs: 0,
            ..large_limits()
        };
        let error = combine_from_paths(&[path], CombineLayout::Vertical, &limits).unwrap_err();
        assert!(error.contains("max_inputs"), "{error}");
    }

    #[test]
    fn combine_from_paths_rejects_non_png_and_oversized_inputs() {
        let dir = TempDir::new();
        let broken = dir.join("roto.png");
        std::fs::write(&broken, b"esto no es un PNG").unwrap();
        let error =
            combine_from_paths(&[broken], CombineLayout::Vertical, &large_limits()).unwrap_err();
        assert!(error.contains("PNG ilegible"), "{error}");

        let big = dir.join("grande.png");
        write_png(&big, &solid(20, 20, RED));
        let tiny_width = MemoryLimits {
            max_width: 10,
            ..large_limits()
        };
        let error = combine_from_paths(&[big], CombineLayout::Vertical, &tiny_width).unwrap_err();
        assert!(error.contains("max_width"), "{error}");
    }

    #[test]
    fn combine_from_paths_rejects_output_over_the_pixel_budget() {
        let dir = TempDir::new();
        let first = dir.join("a.png");
        let second = dir.join("b.png");
        write_png(&first, &solid(10, 10, RED));
        write_png(&second, &solid(10, 10, BLUE));
        let limits = MemoryLimits {
            max_pixels: 150,
            ..large_limits()
        };
        let error =
            combine_from_paths(&[first, second], CombineLayout::Vertical, &limits).unwrap_err();
        assert!(error.contains("max_pixels"), "{error}");
        assert!(error.contains("resultado combinado"), "{error}");
    }
}
