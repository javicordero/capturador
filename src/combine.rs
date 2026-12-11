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
//! Memory note: [`combine_from_paths`] decodes one input at a time and drops
//! it as soon as its rows are blitted, so the peak is the output plus the
//! inputs a layout keeps alive: one for vertical and horizontal, one grid row
//! for grid.  That peak is checked against [`MemoryLimits::max_total_bytes`]
//! before any pixel is decoded, and each decoder is constrained with
//! [`image::Limits`] derived from `max_rgba_bytes`.  Vertical and grid append
//! complete rows to the final RGBA buffer, so the output is never zero-filled
//! first; horizontal writes columns out of order and keeps that one zero-fill.
//! Opaque RGB8 inputs are converted to RGBA during the blit instead of being
//! copied to a second buffer.

use image::{DynamicImage, ImageFormat, ImageReader, RgbImage, RgbaImage};
use std::{
    io::{BufReader, Read},
    path::{Path, PathBuf},
};

// ---------------------------------------------------------------------------
// Shared raster limits and errors
// ---------------------------------------------------------------------------

/// Limits checked before output allocation.  A rendered pixel counts as four
/// RGBA bytes.  `max_rgba_bytes` limits each raster buffer, not PNG
/// compression; `max_total_bytes` limits the peak of a path-based combination
/// (output plus the inputs alive at once).  Width, height, pixel and byte
/// calculations are checked for overflow.  Allocation failure is returned
/// rather than silently truncating.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MemoryLimits {
    pub max_width: u32,
    pub max_height: u32,
    pub max_pixels: u64,
    pub max_rgba_bytes: u64,
    /// Maximum peak bytes of a path-based combination: the output raster plus
    /// the decoded inputs a layout keeps alive at once (one input, or one grid
    /// row).  In-memory [`combine`] only charges the output, because the
    /// caller already owns the inputs.
    pub max_total_bytes: u64,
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
        // Output plus the largest decoded input: covers combining 8K captures
        // with room to spare while still refusing two full-size buffers.
        const MAX_TOTAL_BYTES: u64 = 384_000_000;
        Self {
            max_width: MAX_WIDTH,
            max_height: MAX_HEIGHT,
            max_pixels: MAX_PIXELS,
            max_rgba_bytes: MAX_RGBA_BYTES,
            max_total_bytes: MAX_TOTAL_BYTES,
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
    #[cfg_attr(not(test), allow(dead_code))] // solo lo llama `combine`, referencia en memoria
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
/// Inputs are borrowed in the given order and are never modified.  Every
/// layout writes rows straight into the output, so the buffer is never
/// zero-filled before the copies.  The caller already owns the inputs, so only
/// the output is charged against the limits; the operation peak is checked by
/// [`combine_from_paths`], which decodes them. Kept as the in-memory reference
/// implementation: the path-based entry point streams instead, so production
/// only exercises this through the tests.
#[cfg_attr(not(test), allow(dead_code))]
pub fn combine(
    images: &[RgbaImage],
    layout: CombineLayout,
    limits: &MemoryLimits,
) -> CombineResult<RgbaImage> {
    layout.validate()?;
    ensure_input_count(images.len(), limits)?;
    for image in images {
        if image.width() == 0 || image.height() == 0 {
            return Err(CombineError::InvalidDimensions);
        }
    }

    let dimensions: Vec<(u32, u32)> = images.iter().map(|image| image.dimensions()).collect();
    let (width, height) = output_shape(&dimensions, layout)
        .and_then(|(width, height)| check_raster(width, height, limits))?;

    // Rows are appended in output order, so every byte is written exactly once
    // and the buffer is never zero-filled before the copies.
    let mut raw = begin_output(width, height)?;
    match layout {
        CombineLayout::Vertical => {
            for image in images {
                for y in 0..image.height() {
                    append_row(&mut raw, image, y, image.width());
                    append_zeros(&mut raw, width - image.width());
                }
            }
        }
        CombineLayout::Horizontal => {
            for y in 0..height {
                for image in images {
                    if y < image.height() {
                        append_row(&mut raw, image, y, image.width());
                    } else {
                        append_zeros(&mut raw, image.width());
                    }
                }
            }
        }
        CombineLayout::Grid { columns } => {
            let cell_width = dimensions
                .iter()
                .map(|&(width, _)| width)
                .max()
                .unwrap_or(0);
            let cell_height = dimensions
                .iter()
                .map(|&(_, height)| height)
                .max()
                .unwrap_or(0);
            let rows = images.len().div_ceil(columns);
            for row in 0..rows {
                for y in 0..cell_height {
                    for column in 0..columns {
                        match images.get(row * columns + column) {
                            Some(image) if y < image.height() => {
                                append_row(&mut raw, image, y, image.width());
                                append_zeros(&mut raw, cell_width - image.width());
                            }
                            _ => append_zeros(&mut raw, cell_width),
                        }
                    }
                }
            }
        }
    }
    finish_output(width, height, raw)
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
/// sizes of all files are read from their headers, every input is validated
/// individually, the combined shape is validated against `limits`, and the
/// operation peak (output plus the largest input decoded at once) is checked
/// against [`MemoryLimits::max_total_bytes`]; the decoders additionally run
/// with [`image::Limits`] derived from the same per-buffer budget.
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

    // Validate the combined shape and the peak budget before decoding.
    let (width, height) = output_shape(&dimensions, layout)
        .and_then(|(width, height)| check_raster(width, height, limits))
        .map_err(|error| {
            format!(
                "El resultado combinado excede los límites: {}",
                describe(&error)
            )
        })?;
    check_operation_budget(&dimensions, layout, width, height, limits)?;

    // Second pass: decode in order, blit and drop, guarding against files
    // changed meanwhile.  Only the output plus the inputs the layout needs
    // stay alive at any moment.
    match layout {
        CombineLayout::Vertical => stream_vertical(paths, &dimensions, limits, width, height),
        CombineLayout::Horizontal => stream_horizontal(paths, &dimensions, limits, width, height),
        CombineLayout::Grid { columns } => {
            stream_grid(paths, &dimensions, columns, limits, width, height)
        }
    }
}

// ---------------------------------------------------------------------------
// Streaming construction from files
// ---------------------------------------------------------------------------

fn combine_message(error: CombineError) -> String {
    format!("No se pudo combinar: {}", describe(&error))
}

fn changed_size(path: &Path) -> String {
    format!(
        "La captura «{}» cambió de tamaño durante la operación",
        path.display()
    )
}

/// Check the worst-case peak of a path-based combination: the output raster
/// plus the decoded inputs the layout keeps alive at once.  Vertical and
/// horizontal hold a single input; the grid holds one grid row (at most
/// `columns` inputs).  This is the real bound, not a sum over every input.
fn check_operation_budget(
    dimensions: &[(u32, u32)],
    layout: CombineLayout,
    width: u32,
    height: u32,
    limits: &MemoryLimits,
) -> Result<(), String> {
    let output = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "El cálculo del presupuesto de memoria se desbordó".to_string())?;
    let bytes = |&(width, height): &(u32, u32)| u64::from(width) * u64::from(height) * 4;
    let retained = match layout {
        CombineLayout::Vertical | CombineLayout::Horizontal => {
            dimensions.iter().map(bytes).max().unwrap_or(0)
        }
        CombineLayout::Grid { columns } => dimensions
            .chunks(columns)
            .map(|row| row.iter().map(bytes).fold(0u64, u64::saturating_add))
            .max()
            .unwrap_or(0),
    };
    let peak = output
        .checked_add(retained)
        .ok_or_else(|| "El cálculo del presupuesto de memoria se desbordó".to_string())?;
    if peak > limits.max_total_bytes {
        return Err(format!(
            "La operación de combinar necesita hasta {peak} bytes (resultado más entradas retenidas) y supera el presupuesto «max_total_bytes» de {} bytes",
            limits.max_total_bytes
        ));
    }
    Ok(())
}

/// Vertical stack, fully streamed: each input is decoded, its rows appended to
/// the output and the input dropped before the next file is opened.
fn stream_vertical(
    paths: &[PathBuf],
    dimensions: &[(u32, u32)],
    limits: &MemoryLimits,
    width: u32,
    height: u32,
) -> Result<RgbaImage, String> {
    let mut raw = begin_output(width, height).map_err(combine_message)?;
    for (path, expected) in paths.iter().zip(dimensions) {
        let source = decode_source(path, limits)?;
        if source.dimensions() != *expected {
            return Err(changed_size(path));
        }
        for y in 0..source.height() {
            append_row(&mut raw, &source, y, source.width());
            append_zeros(&mut raw, width - source.width());
        }
    }
    finish_output(width, height, raw).map_err(combine_message)
}

/// Horizontal row, streamed by columns.  Writing each source's column needs an
/// initialized buffer (there is no safe way to fill a `Vec` out of order), so
/// this layout keeps one zero-fill; the decoded inputs are still dropped right
/// after their column is written.
fn stream_horizontal(
    paths: &[PathBuf],
    dimensions: &[(u32, u32)],
    limits: &MemoryLimits,
    width: u32,
    height: u32,
) -> Result<RgbaImage, String> {
    let mut raw = zeroed_output(width, height).map_err(combine_message)?;
    let stride = width as usize * 4;
    let mut offset_x = 0_usize;
    for (path, expected) in paths.iter().zip(dimensions) {
        let source = decode_source(path, limits)?;
        if source.dimensions() != *expected {
            return Err(changed_size(path));
        }
        let source_width = source.width() as usize;
        for y in 0..source.height() {
            let start = y as usize * stride + offset_x * 4;
            let row = &mut raw[start..start + source_width * 4];
            write_row(row, &source, y);
        }
        offset_x += source_width;
    }
    finish_output(width, height, raw).map_err(combine_message)
}

/// Grid, streamed one grid row at a time: only the inputs of the current row
/// stay decoded (at most `columns`), and the next row drops them before
/// decoding anything else.  Every output row is appended complete, so there is
/// no zero-fill of the output.
fn stream_grid(
    paths: &[PathBuf],
    dimensions: &[(u32, u32)],
    columns: usize,
    limits: &MemoryLimits,
    width: u32,
    height: u32,
) -> Result<RgbaImage, String> {
    let cell_width = dimensions
        .iter()
        .map(|&(width, _)| width)
        .max()
        .unwrap_or(0);
    let cell_height = dimensions
        .iter()
        .map(|&(_, height)| height)
        .max()
        .unwrap_or(0);
    let rows = paths.len().div_ceil(columns);
    let mut raw = begin_output(width, height).map_err(combine_message)?;
    for row in 0..rows {
        let first = row * columns;
        let count = (paths.len() - first).min(columns);
        let mut sources = Vec::with_capacity(count);
        for index in first..first + count {
            let source = decode_source(&paths[index], limits)?;
            if source.dimensions() != dimensions[index] {
                return Err(changed_size(&paths[index]));
            }
            sources.push(source);
        }
        for y in 0..cell_height {
            for source in &sources {
                if y < source.height() {
                    append_row(&mut raw, source, y, source.width());
                    append_zeros(&mut raw, cell_width - source.width());
                } else {
                    append_zeros(&mut raw, cell_width);
                }
            }
            for _ in count..columns {
                append_zeros(&mut raw, cell_width);
            }
        }
    }
    finish_output(width, height, raw).map_err(combine_message)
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

fn rgba_length(width: u32, height: u32) -> CombineResult<usize> {
    let pixels = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or(CombineError::Overflow)?;
    let rgba_bytes = pixels.checked_mul(4).ok_or(CombineError::Overflow)?;
    usize::try_from(rgba_bytes).map_err(|_| CombineError::Overflow)
}

/// Empty buffer with exact capacity.  Callers append complete rows, so the
/// final raster is built without a zero-fill pass.
fn begin_output(width: u32, height: u32) -> CombineResult<Vec<u8>> {
    let length = rgba_length(width, height)?;
    let mut raw = Vec::new();
    raw.try_reserve_exact(length)
        .map_err(|_| CombineError::AllocationFailed)?;
    Ok(raw)
}

/// Zeroed buffer, only for layouts that write pixels out of order.
fn zeroed_output(width: u32, height: u32) -> CombineResult<Vec<u8>> {
    let length = rgba_length(width, height)?;
    let mut raw = begin_output(width, height)?;
    raw.resize(length, 0);
    Ok(raw)
}

fn finish_output(width: u32, height: u32, raw: Vec<u8>) -> CombineResult<RgbaImage> {
    RgbaImage::from_raw(width, height, raw).ok_or(CombineError::AllocationFailed)
}

/// Read-only row access over a raster in its native channel count (3 = RGB8,
/// 4 = RGBA8).
trait Rows {
    fn width(&self) -> u32;
    fn height(&self) -> u32;
    fn channels(&self) -> usize;
    fn row(&self, y: u32) -> &[u8];
}

impl Rows for RgbaImage {
    fn width(&self) -> u32 {
        RgbaImage::width(self)
    }
    fn height(&self) -> u32 {
        RgbaImage::height(self)
    }
    fn channels(&self) -> usize {
        4
    }
    fn row(&self, y: u32) -> &[u8] {
        let stride = self.width() as usize * 4;
        &self.as_raw()[y as usize * stride..][..stride]
    }
}

/// A decoded PNG kept in the narrowest channel layout the decoder produced.
/// Opaque captures decode as RGB8 and are converted to RGBA during the blit,
/// never through a second full-image buffer.
enum SourceImage {
    Rgb(RgbImage),
    Rgba(RgbaImage),
}

impl SourceImage {
    fn dimensions(&self) -> (u32, u32) {
        match self {
            Self::Rgb(image) => image.dimensions(),
            Self::Rgba(image) => image.dimensions(),
        }
    }
}

impl Rows for SourceImage {
    fn width(&self) -> u32 {
        self.dimensions().0
    }
    fn height(&self) -> u32 {
        self.dimensions().1
    }
    fn channels(&self) -> usize {
        match self {
            Self::Rgb(_) => 3,
            Self::Rgba(_) => 4,
        }
    }
    fn row(&self, y: u32) -> &[u8] {
        let width = self.width() as usize;
        match self {
            Self::Rgb(image) => {
                let stride = width * 3;
                &image.as_raw()[y as usize * stride..][..stride]
            }
            Self::Rgba(image) => {
                let stride = width * 4;
                &image.as_raw()[y as usize * stride..][..stride]
            }
        }
    }
}

/// Append `pixels` pixels of row `y` of `source` as RGBA8, converting RGB8
/// in place, and no more.
fn append_row(raw: &mut Vec<u8>, source: &impl Rows, y: u32, pixels: u32) {
    let row = source.row(y);
    match source.channels() {
        4 => raw.extend_from_slice(&row[..pixels as usize * 4]),
        3 => {
            let start = raw.len();
            raw.resize(start + pixels as usize * 4, 255);
            for (destination, source) in raw[start..].chunks_exact_mut(4).zip(row.chunks_exact(3)) {
                destination[..3].copy_from_slice(source);
            }
        }
        _ => unreachable!("decoded rows are RGB8 or RGBA8"),
    }
}

fn append_zeros(raw: &mut Vec<u8>, pixels: u32) {
    raw.resize(raw.len() + pixels as usize * 4, 0);
}

/// Write row `y` of `source` into an already sized RGBA slice.
fn write_row(destination: &mut [u8], source: &impl Rows, y: u32) {
    let row = source.row(y);
    match source.channels() {
        4 => destination.copy_from_slice(&row[..destination.len()]),
        3 => {
            for (destination, source) in destination.chunks_exact_mut(4).zip(row.chunks_exact(3)) {
                destination[..3].copy_from_slice(source);
                destination[3] = 255;
            }
        }
        _ => unreachable!("decoded rows are RGB8 or RGBA8"),
    }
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

/// Read only the PNG header of `path` to learn its dimensions. Uses the same
/// structural parser as the batch and the history so there is a single
/// definition of "valid PNG header" in the tree.
fn read_png_dimensions(path: &Path) -> Result<(u32, u32), String> {
    let mut file = std::fs::File::open(path)
        .map_err(|error| format!("No se pudo abrir «{}»: {error}", path.display()))?;
    let mut raw = [0u8; crate::png::PNG_HEADER_LEN];
    file.read_exact(&mut raw)
        .map_err(|error| format!("PNG ilegible en «{}»: {error}", path.display()))?;
    let header = crate::png::parse_png_header(&raw)
        .map_err(|error| format!("PNG ilegible en «{}»: {error}", path.display()))?;
    Ok((header.width, header.height))
}

fn decode_source(path: &Path, limits: &MemoryLimits) -> Result<SourceImage, String> {
    let file = std::fs::File::open(path)
        .map_err(|error| format!("No se pudo abrir «{}»: {error}", path.display()))?;
    let mut reader = ImageReader::with_format(BufReader::new(file), ImageFormat::Png);
    reader.limits(png_limits(limits));
    let decoded = reader
        .decode()
        .map_err(|error| format!("No se pudo decodificar «{}»: {error}", path.display()))?;
    Ok(match decoded {
        DynamicImage::ImageRgb8(image) => SourceImage::Rgb(image),
        // Any other native layout (RGBA, gray, 16-bit) is converted once.
        other => SourceImage::Rgba(other.into_rgba8()),
    })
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
            max_total_bytes: 800_000_000,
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

    /// PNG opaco en RGB8, el formato que produce la captura real.
    fn write_rgb_png(path: &Path, width: u32, height: u32, rgb: &[u8]) {
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(rgb, width, height, ExtendedColorType::Rgb8)
            .expect("codificar PNG RGB de prueba");
        std::fs::write(path, png).expect("escribir PNG RGB de prueba");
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
            max_total_bytes: u64::MAX,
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

    #[test]
    fn path_and_in_memory_combine_agree_pixel_by_pixel_for_every_layout() {
        let dir = TempDir::new();
        let images = vec![
            solid(3, 2, RED),
            solid(1, 4, GREEN),
            solid(5, 1, BLUE),
            solid(2, 2, TRANSPARENT),
            solid(4, 3, YELLOW),
        ];
        let mut paths = Vec::new();
        for (index, image) in images.iter().enumerate() {
            let path = dir.join(&format!("entrada-{index}.png"));
            write_png(&path, image);
            paths.push(path);
        }
        let limits = large_limits();
        for layout in [
            CombineLayout::Vertical,
            CombineLayout::Horizontal,
            CombineLayout::Grid { columns: 1 },
            CombineLayout::Grid { columns: 2 },
            CombineLayout::Grid { columns: 3 },
            CombineLayout::Grid { columns: 7 },
        ] {
            let expected = combine(&images, layout, &limits).unwrap();
            let actual = combine_from_paths(&paths, layout, &limits).unwrap();
            assert_eq!(actual.dimensions(), expected.dimensions(), "{layout:?}");
            assert_eq!(
                actual.as_raw(),
                expected.as_raw(),
                "píxel a píxel: {layout:?}"
            );
        }
    }

    #[test]
    fn path_combine_converts_opaque_rgb8_inputs_without_losing_rows() {
        let dir = TempDir::new();
        let first = dir.join("rgb-a.png");
        let second = dir.join("rgb-b.png");
        write_rgb_png(
            &first,
            2,
            2,
            &[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0],
        );
        write_rgb_png(&second, 1, 2, &[1, 2, 3, 4, 5, 6]);

        let combined =
            combine_from_paths(&[first, second], CombineLayout::Vertical, &large_limits())
                .expect("combinar RGB opaco");
        assert_eq!(combined.dimensions(), (2, 4));
        assert_eq!(combined.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(combined.get_pixel(1, 0).0, [0, 255, 0, 255]);
        assert_eq!(combined.get_pixel(0, 1).0, [0, 0, 255, 255]);
        assert_eq!(combined.get_pixel(1, 1).0, [255, 255, 0, 255]);
        assert_eq!(combined.get_pixel(0, 2).0, [1, 2, 3, 255]);
        assert_eq!(combined.get_pixel(1, 2).0, TRANSPARENT, "relleno");
        assert_eq!(combined.get_pixel(0, 3).0, [4, 5, 6, 255]);
    }

    #[test]
    fn path_combine_rejects_a_peak_over_the_total_budget_before_decoding() {
        let dir = TempDir::new();
        let first = dir.join("a.png");
        let second = dir.join("b.png");
        write_png(&first, &solid(2, 2, RED));
        write_png(&second, &solid(2, 2, BLUE));
        // Salida 2x4 RGBA = 32 B + mayor entrada 16 B = 48 B de pico.
        let mut limits = large_limits();
        limits.max_total_bytes = 47;
        let error = combine_from_paths(
            &[first.clone(), second.clone()],
            CombineLayout::Vertical,
            &limits,
        )
        .unwrap_err();
        assert!(error.contains("max_total_bytes"), "{error}");
        assert!(error.contains("presupuesto"), "{error}");
        assert!(
            error.contains("48"),
            "el pico real aparece en el error: {error}"
        );

        limits.max_total_bytes = 48;
        assert!(
            combine_from_paths(&[first, second], CombineLayout::Vertical, &limits).is_ok(),
            "el pico exacto cabe"
        );
    }

    #[test]
    fn grid_peak_budget_counts_the_whole_grid_row() {
        let dir = TempDir::new();
        let first = dir.join("a.png");
        let second = dir.join("b.png");
        write_png(&first, &solid(2, 2, RED));
        write_png(&second, &solid(2, 2, BLUE));
        // Cuadrícula de 2 columnas: salida 4x2 = 32 B y una fila de dos
        // entradas decodificadas = 32 B, así que el pico es 64 B.
        let mut limits = large_limits();
        limits.max_total_bytes = 63;
        let error = combine_from_paths(
            &[first.clone(), second.clone()],
            CombineLayout::Grid { columns: 2 },
            &limits,
        )
        .unwrap_err();
        assert!(error.contains("max_total_bytes"), "{error}");
        assert!(
            error.contains("64"),
            "el pico real aparece en el error: {error}"
        );

        limits.max_total_bytes = 64;
        assert!(
            combine_from_paths(
                &[first, second],
                CombineLayout::Grid { columns: 2 },
                &limits
            )
            .is_ok(),
            "el pico exacto cabe"
        );
    }

    #[test]
    fn in_memory_combine_does_not_charge_the_peak_budget() {
        // Las entradas ya son del llamador: el presupuesto de pico solo aplica
        // a la ruta que las decodifica.
        let images = [solid(2, 2, RED), solid(2, 2, RED)];
        let limits = MemoryLimits {
            max_total_bytes: 1,
            ..large_limits()
        };
        assert!(combine(&images, CombineLayout::Vertical, &limits).is_ok());
    }

    #[test]
    fn append_row_writes_rgba_and_pads_transparent() {
        let source =
            SourceImage::Rgb(image::RgbImage::from_raw(2, 1, vec![1, 2, 3, 4, 5, 6]).unwrap());
        let mut raw = Vec::new();
        append_row(&mut raw, &source, 0, 2);
        append_zeros(&mut raw, 1);
        assert_eq!(raw, [1, 2, 3, 255, 4, 5, 6, 255, 0, 0, 0, 0]);
    }
}
