//! Stitching puro de frames para la captura con scroll en vivo.
//!
//! Módulo puro: no importa `windows_sys` ni conoce tipos Win32, así que
//! compila y se prueba en cualquier SO. Hermano de `geometry`, `limits` y
//! `pixels`.
//!
//! ## Modelo
//!
//! Un [`Frame`] es `width × height` píxeles RGBA opacos, top-down, 4 bytes por
//! píxel (el mismo formato que la salida de captura). [`FrameStitcher`]
//! acumula frames verticales de un mismo ancho y [`FrameStitcher::finish`]
//! devuelve una sola [`StitchedImage`] con las filas únicas, la cabecera una
//! vez arriba, el pie una vez abajo y la lista de [`Gap`] (costuras sin
//! solape verificado).
//!
//! ## Solape por filas
//!
//! Para cada frame nuevo se busca el mayor `k` tal que las últimas `k` filas
//! del contenido acumulado coinciden con las primeras `k` filas del contenido
//! del frame. Se comparan primero hashes CRC-32 por fila (barato)
//! y solo cuando la secuencia de hashes coincide se comparan los bytes
//! exactos: una colisión de hash nunca decide sola. Las filas ya presentes no
//! se anexan. En Linux y en las lecturas HDR de Windows, el modo en vivo
//! también puede recuperar un solape con repintados locales si tres zonas
//! confirman el desplazamiento.
//!
//! ## Filas sticky (cabecera y pie)
//!
//! En una ventana real la cabecera (barra de herramientas) y el pie (barra de
//! estado) se repiten en cada frame aunque el contenido se desplace.
//! [`StitchConfig::sticky_top_rows`] y [`StitchConfig::sticky_bottom_rows`]
//! declaran esas bandas fijas: se excluyen de la detección de solape y del
//! contenido acumulado; la cabecera se conserva solo la del primer frame y el
//! pie solo el del último frame anexado. Así las bandas no se duplican ni
//! pueden simular un solape.
//!
//! Límites de la heurística: las bandas son fijas y las elige el llamador
//! (demasiado grandes pierden contenido real; demasiado pequeñas dejan filas
//! sticky dentro del contenido). Se asume que no cambian entre frames: un pie
//! dinámico (reloj, indicador de scroll) se queda con la copia del último
//! frame anexado. Solo se detecta solape al final del acumulado, esto es,
//! scroll hacia abajo; al subir puede no haber solape y anexarse contenido
//! repetido. Filas de contenido idénticas hacen el solape ambiguo y se elige
//! el mayor `k`; animaciones o contenido perezoso pueden romper la
//! continuidad y producir un [`Gap`].
//!
//! ## Políticas
//!
//! - Solape cero: el frame completo se anexa y se registra un [`Gap`] en la
//!   fila de salida donde empieza el tramo no verificado. Nunca hay truncado
//!   silencioso.
//! - Frame duplicado (todo su contenido ya estaba en el acumulado): no se
//!   anexa nada y `push` devuelve [`PushOutcome::Duplicate`].
//!
//! ## Memoria
//!
//! `limits::MAX_SNAPSHOT_BYTES` limita *un* snapshot/DIB, no este acumulador.
//! [`StitchConfig::max_bytes`] es su tope agregado propio (por defecto
//! [`DEFAULT_MAX_STITCH_BYTES`], 256 MiB) sobre los bytes de píxel retenidos
//! (cabecera + contenido + pie). Al excederlo `push` devuelve
//! [`StitchError::MemoryCapExceeded`] sin mutar el acumulador. Los hashes por
//! fila (4 bytes por fila) y los [`Gap`] (un `u32` por costura) quedan fuera
//! de ese tope.
//!
//! ## Validaciones
//!
//! Frame vacío, dimensiones que desbordan `usize`, ancho distinto entre
//! frames, buffer con longitud incorrecta y bandas sticky que dejan el frame
//! sin contenido devuelven un [`StitchError`] tipado; nunca panic ni truncado
//! silencioso. Toda la aritmética de tamaños es checked.

use std::fmt;

/// Tope agregado por defecto del acumulador de stitching (256 MiB).
///
/// `limits::MAX_SNAPSHOT_BYTES` limita *un* snapshot/DIB; este tope es propio
/// del acumulador, que retiene cabecera + contenido único + pie de todos los
/// frames integrados.
pub(crate) const DEFAULT_MAX_STITCH_BYTES: usize = 256 * 1024 * 1024;

/// Bytes por píxel de los frames (RGBA opaco, top-down).
const BYTES_PER_PIXEL: usize = 4;

/// Configuración del stitcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StitchConfig {
    /// Tope agregado en bytes de píxel retenidos (cabecera + contenido + pie).
    pub(crate) max_bytes: usize,
    /// Filas fijas de cabecera al principio de cada frame.
    pub(crate) sticky_top_rows: u32,
    /// Filas fijas de pie al final de cada frame.
    pub(crate) sticky_bottom_rows: u32,
}

impl Default for StitchConfig {
    fn default() -> Self {
        Self {
            max_bytes: DEFAULT_MAX_STITCH_BYTES,
            sticky_top_rows: 0,
            sticky_bottom_rows: 0,
        }
    }
}

impl StitchConfig {
    /// Configuración con bandas sticky explícitas y el resto por defecto.
    pub(crate) fn with_sticky(top_rows: u32, bottom_rows: u32) -> Self {
        Self {
            sticky_top_rows: top_rows,
            sticky_bottom_rows: bottom_rows,
            ..Self::default()
        }
    }
}

/// Error tipado del stitching; nunca hay panic ni truncado silencioso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StitchError {
    /// Frame con ancho o alto cero.
    EmptyFrame,
    /// `width * height * 4` no cabe en `usize`.
    DimensionOverflow,
    /// El frame nuevo no tiene el ancho del acumulador.
    WidthMismatch { expected: u32, got: u32 },
    /// `rgba.len()` no es `width * height * 4`.
    BufferLen { expected: usize, got: usize },
    /// Las bandas sticky no dejan ninguna fila de contenido.
    EmptyContent { height: u32, top: u32, bottom: u32 },
    /// El acumulador superaría su tope agregado.
    MemoryCapExceeded { cap: usize, needed: usize },
}

impl fmt::Display for StitchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyFrame => write!(f, "frame vacío: ancho y alto deben ser > 0"),
            Self::DimensionOverflow => write!(
                f,
                "las dimensiones del frame desbordan usize (width * height * 4)"
            ),
            Self::WidthMismatch { expected, got } => write!(
                f,
                "ancho distinto: el acumulador tiene {expected} px y el frame {got} px"
            ),
            Self::BufferLen { expected, got } => write!(
                f,
                "buffer RGBA con longitud incorrecta: {got} bytes, se esperaban {expected}"
            ),
            Self::EmptyContent {
                height,
                top,
                bottom,
            } => write!(
                f,
                "las bandas sticky ({top} arriba + {bottom} abajo) dejan sin contenido un frame de {height} filas"
            ),
            Self::MemoryCapExceeded { cap, needed } => write!(
                f,
                "el acumulador de stitching excedería su tope: {needed} bytes > {cap} bytes"
            ),
        }
    }
}

impl std::error::Error for StitchError {}

/// Un frame de captura: RGBA opaco top-down, 4 bytes por píxel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Frame<B = Vec<u8>> {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: B,
}

impl<B: AsRef<[u8]>> Frame<B> {
    /// Construye un frame validando vacío, desbordamiento y longitud.
    pub(crate) fn new(width: u32, height: u32, rgba: B) -> Result<Self, StitchError> {
        let frame = Self {
            width,
            height,
            rgba,
        };
        frame.validate()?;
        Ok(frame)
    }

    /// Valida el frame y devuelve el stride de fila en bytes.
    fn validate(&self) -> Result<usize, StitchError> {
        if self.width == 0 || self.height == 0 {
            return Err(StitchError::EmptyFrame);
        }
        let stride = (self.width as usize)
            .checked_mul(BYTES_PER_PIXEL)
            .ok_or(StitchError::DimensionOverflow)?;
        let expected = stride
            .checked_mul(self.height as usize)
            .ok_or(StitchError::DimensionOverflow)?;
        if self.rgba.as_ref().len() != expected {
            return Err(StitchError::BufferLen {
                expected,
                got: self.rgba.as_ref().len(),
            });
        }
        Ok(stride)
    }
}

/// Costura sin solape verificado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Gap {
    /// Fila de la salida donde empieza el tramo anexado sin continuidad
    /// comprobada con lo anterior.
    pub(crate) row: u32,
}

/// Imagen final del stitching.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StitchedImage {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
    /// Costuras de solape cero, en orden de aparición.
    pub(crate) gaps: Vec<Gap>,
}

/// Resultado de integrar un frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PushOutcome {
    /// Frame integrado; `overlap_rows` filas ya existían y no se anexaron.
    Appended { overlap_rows: u32 },
    /// Todo el contenido del frame ya estaba: no se anexó nada.
    Duplicate,
    /// Cambio visual sin evidencia de desplazamiento vertical.
    Unmatched,
}

/// Acumulador vertical de frames de un mismo ancho.
#[derive(Clone, Debug)]
pub(crate) struct FrameStitcher {
    config: StitchConfig,
    live: bool,
    /// Admite pequeñas diferencias entre filas si el avance es inequívoco.
    tolerant: bool,
    /// Ancho fijado por el primer frame; `None` antes de él.
    width: Option<u32>,
    /// `width * 4`, válido solo con `width` fijado.
    stride: usize,
    /// Disposición final: cabecera, filas únicas y último pie.
    rgba: Vec<u8>,
    content_hashes: Vec<u32>,
    scratch_hashes: Vec<u32>,
    content_rows: u32,
    /// Filas de la salida: cabecera + contenido + pie.
    total_rows: u32,
    gaps: Vec<Gap>,
}

impl FrameStitcher {
    /// Acumulador vacío; el primer `push` fija el ancho.
    pub(crate) fn new(config: StitchConfig) -> Self {
        Self {
            config,
            live: false,
            tolerant: false,
            width: None,
            stride: 0,
            rgba: Vec::new(),
            content_hashes: Vec::new(),
            scratch_hashes: Vec::new(),
            content_rows: 0,
            total_rows: 0,
            gaps: Vec::new(),
        }
    }

    /// El visor real solo integra desplazamientos que pueda verificar. Las
    /// últimas `footer` filas solo se conservan del último frame.
    ///
    /// Solo las lecturas HDR tienen pie. Ahí el navegador dibuja en coma
    /// flotante y algún píxel casi negro cambia de un frame a otro.
    pub(crate) fn live(footer: u32) -> Self {
        Self {
            live: true,
            tolerant: cfg!(target_os = "linux") || footer > 0,
            ..Self::new(StitchConfig::with_sticky(0, footer))
        }
    }

    /// Ancho del acumulado, si ya se integró algún frame.
    pub(crate) fn width(&self) -> Option<u32> {
        self.width
    }

    /// Filas de la salida que produciría `finish` ahora mismo.
    pub(crate) fn height(&self) -> u32 {
        self.total_rows
    }

    /// Costuras sin solape verificado registradas hasta ahora.
    pub(crate) fn gaps(&self) -> &[Gap] {
        &self.gaps
    }

    /// Integra un frame. En error no muta el acumulador.
    pub(crate) fn push(
        &mut self,
        frame: &Frame<impl AsRef<[u8]>>,
    ) -> Result<PushOutcome, StitchError> {
        let stride = frame.validate()?;
        let pixels = frame.rgba.as_ref();
        if let Some(width) = self.width {
            if width != frame.width {
                return Err(StitchError::WidthMismatch {
                    expected: width,
                    got: frame.width,
                });
            }
        }
        let top = self.config.sticky_top_rows;
        let bottom = self.config.sticky_bottom_rows;
        if top.saturating_add(bottom) >= frame.height {
            return Err(StitchError::EmptyContent {
                height: frame.height,
                top,
                bottom,
            });
        }
        // Con `top + bottom < height` demostrado arriba no hay underflow.
        let content_rows = frame.height - top - bottom;
        let content_start = (top as usize)
            .checked_mul(stride)
            .ok_or(StitchError::DimensionOverflow)?;
        let content_end = ((frame.height - bottom) as usize)
            .checked_mul(stride)
            .ok_or(StitchError::DimensionOverflow)?;
        let new_bytes = &pixels[content_start..content_end];
        if self.width.is_none() {
            check_cap_bytes(stride, frame.height, self.config.max_bytes)?;
        }
        let compared = if self.live {
            stride - (frame.width as usize / 8).min(24) * 4
        } else {
            stride
        };
        let new_hashes = &mut self.scratch_hashes;
        new_hashes.clear();
        new_hashes.extend(
            new_bytes
                .chunks_exact(stride)
                .map(|row| crc32fast::hash(&row[..compared])),
        );

        if self.width.is_none() {
            // Primer frame: fija ancho y bandas, sin detección de solape.
            self.width = Some(frame.width);
            self.stride = stride;
            self.rgba.extend_from_slice(pixels);
            std::mem::swap(&mut self.content_hashes, new_hashes);
            self.content_rows = content_rows;
            self.total_rows = frame.height;
            return Ok(PushOutcome::Appended { overlap_rows: 0 });
        }

        // Aprender las bandas una sola vez, antes del primer avance verificado.
        // Una barra de scroll cambia al moverse: ignoramos hasta 24 px a
        // la derecha al comparar, pero conservamos el ancho original al guardar.
        let (skip_top, skip_bottom) = if self.live && self.total_rows == frame.height {
            let pairs = self.content_hashes.iter().zip(new_hashes.iter());
            let above = pairs.clone().take_while(|(a, b)| a == b).count();
            if above == new_hashes.len() {
                return Ok(PushOutcome::Duplicate);
            }
            let below = pairs.rev().take_while(|(a, b)| a == b).count();
            (above, below)
        } else {
            (0, 0)
        };
        let start = content_start + skip_top * stride;
        let end = self.rgba.len() - (bottom as usize + skip_bottom) * stride;
        let current = &new_hashes[skip_top..new_hashes.len() - skip_bottom];
        let previous = &self.content_hashes[skip_top..self.content_hashes.len() - skip_bottom];
        let old_pixels = &self.rgba[start..end];
        let new_pixels = &pixels[start..content_end - skip_bottom * stride];
        let overlap = find_overlap(old_pixels, previous, new_pixels, current, stride, compared);
        let overlap = if self.tolerant && overlap == 0 {
            dynamic_overlap(old_pixels, previous, new_pixels, current, stride, compared)
        } else {
            overlap
        };
        if self.live
            && overlap < current.len()
            && (overlap < 4 || current[..overlap].iter().all(|h| *h == current[0]))
        {
            return Ok(PushOutcome::Unmatched);
        }
        let content_rows = current.len() as u32;
        let overlap_rows = u32::try_from(overlap).map_err(|_| StitchError::DimensionOverflow)?;
        let appended = content_rows - overlap_rows;
        if appended == 0 {
            return Ok(PushOutcome::Duplicate);
        }
        let total_rows = self
            .total_rows
            .checked_add(appended)
            .ok_or(StitchError::DimensionOverflow)?;
        check_cap_bytes(self.stride, total_rows, self.config.max_bytes)?;
        let overlap_bytes = overlap
            .checked_mul(stride)
            .ok_or(StitchError::DimensionOverflow)?;
        let gap_row = if overlap == 0 {
            Some(
                self.config
                    .sticky_top_rows
                    .checked_add(self.content_rows)
                    .ok_or(StitchError::DimensionOverflow)?,
            )
        } else {
            None
        };

        // Sustituye el pie anterior. Si el crecimiento geométrico rebasaría
        // el presupuesto, limita la reserva al tope del raster.
        let needed = total_rows as usize * stride;
        if needed > self.rgba.capacity() && self.rgba.capacity() > self.config.max_bytes / 2 {
            // Cerca del límite, crecer por bloques en vez de realojar por cada avance.
            let target = needed
                .next_multiple_of(4 * 1024 * 1024)
                .min(self.config.max_bytes);
            self.rgba.reserve_exact(target - self.rgba.len());
        }
        self.rgba.truncate(end);
        self.rgba
            .extend_from_slice(&pixels[start + overlap_bytes..]);
        if skip_top + skip_bottom > 0 {
            self.config.sticky_top_rows += skip_top as u32;
            self.config.sticky_bottom_rows += skip_bottom as u32;
            self.content_rows = content_rows;
            self.content_hashes
                .truncate(self.content_hashes.len() - skip_bottom);
            self.content_hashes.drain(..skip_top);
        }
        self.content_hashes.extend_from_slice(&current[overlap..]);
        self.content_rows = self
            .content_rows
            .checked_add(appended)
            .ok_or(StitchError::DimensionOverflow)?;
        self.total_rows = total_rows;
        if let Some(row) = gap_row {
            self.gaps.push(Gap { row });
        }
        Ok(PushOutcome::Appended { overlap_rows })
    }

    /// Compone la imagen final y consume el acumulador.
    pub(crate) fn finish(self) -> StitchedImage {
        let width = self.width.unwrap_or(0);
        StitchedImage {
            width,
            height: self.total_rows,
            rgba: self.rgba,
            gaps: self.gaps,
        }
    }
}

/// Mayor `k` tal que las últimas `k` filas de `acc` coinciden con las
/// primeras `k` filas de `new`, comparando hashes primero y bytes después.
fn find_overlap(
    acc_bytes: &[u8],
    acc_hashes: &[u32],
    new_bytes: &[u8],
    new_hashes: &[u32],
    stride: usize,
    compared: usize,
) -> usize {
    let acc_rows = acc_hashes.len();
    let new_rows = new_hashes.len();
    let max_k = acc_rows.min(new_rows);
    if max_k == 0 {
        return 0;
    }
    let first = new_hashes[0];
    let acc_last = acc_hashes[acc_rows - 1];
    for k in (1..=max_k).rev() {
        // Prefiltro: la primera fila del candidato debe coincidir con la
        // primera del frame y la última con la última del acumulado.
        if acc_hashes[acc_rows - k] != first {
            continue;
        }
        if new_hashes[k - 1] != acc_last {
            continue;
        }
        if acc_hashes[acc_rows - k..]
            .iter()
            .zip(&new_hashes[..k])
            .any(|(a, b)| a != b)
        {
            continue;
        }
        // Refinamiento exacto: una colisión de hash nunca decide sola.
        let start = (acc_rows - k) * stride;
        let len = k * stride;
        let old = &acc_bytes[start..start + len];
        let new = &new_bytes[..len];
        let verified = if compared == stride {
            old == new
        } else {
            old.chunks_exact(stride)
                .zip(new.chunks_exact(stride))
                .all(|(a, b)| a[..compared] == b[..compared])
        };
        if verified {
            return k;
        }
    }
    0
}

/// Recuperar pequeños repintados solo si filas inequívocas de tres zonas
/// independientes prueban el mismo avance. Nunca inferirlo de fondos repetidos.
fn dynamic_overlap(
    old: &[u8],
    previous: &[u32],
    new: &[u8],
    current: &[u32],
    stride: usize,
    compared: usize,
) -> usize {
    let n = current.len();
    if n < 24 || previous.len() < n {
        return 0;
    }
    let previous = &previous[previous.len() - n..];
    let old = &old[old.len() - n * stride..];
    let mut positions = std::collections::HashMap::with_capacity(n);
    for (i, &hash) in previous.iter().enumerate() {
        positions
            .entry(hash)
            .and_modify(|pos| *pos = None)
            .or_insert(Some(i));
    }
    // Dos coincidencias aisladas o una animación estática no justifican una unión.
    let mut votes = vec![0usize; n];
    for (i, hash) in current.iter().enumerate() {
        if let Some(&Some(j)) = positions.get(hash)
            && j >= i
        {
            votes[j - i] += 1;
        }
    }
    let Some((shift, &count)) = votes.iter().enumerate().max_by_key(|&(_, v)| v) else {
        return 0;
    };
    let overlap = n - shift;
    if count < 6
        || overlap < 24.max(n / 3)
        || votes
            .iter()
            .enumerate()
            .any(|(i, v)| i != shift && *v * 2 >= count)
    {
        return 0;
    }
    let mut anchors = [0; 3];
    let mut changed = 0;
    for (i, hash) in current[..overlap].iter().enumerate() {
        let j = i + shift;
        if previous[j] != *hash
            || old[j * stride..j * stride + compared] != new[i * stride..i * stride + compared]
        {
            changed += 1;
            if changed > overlap / 10 {
                return 0;
            }
        } else if positions[hash].is_some() {
            anchors[i * 3 / overlap] += 1;
        }
    }
    if anchors.iter().all(|&count| count >= 2) {
        overlap
    } else {
        0
    }
}

/// Comprueba el tope agregado para `rows` filas de `stride` bytes.
fn check_cap_bytes(stride: usize, rows: u32, cap: usize) -> Result<(), StitchError> {
    let needed = (rows as usize)
        .checked_mul(stride)
        .ok_or(StitchError::DimensionOverflow)?;
    if needed > cap {
        return Err(StitchError::MemoryCapExceeded { cap, needed });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 3;
    const STRIDE: usize = W as usize * 4;

    /// Fila sintética determinista: cada `tag` produce una fila distinta.
    fn row(tag: u8) -> Vec<u8> {
        (0..STRIDE)
            .map(|i| tag.wrapping_mul(37).wrapping_add(i as u8))
            .collect()
    }

    /// Frame de ancho `W` cuyas filas llevan las etiquetas dadas.
    fn frame(tags: &[u8]) -> Frame {
        let mut rgba = Vec::with_capacity(tags.len() * STRIDE);
        for &tag in tags {
            rgba.extend_from_slice(&row(tag));
        }
        Frame::new(W, tags.len() as u32, rgba).expect("frame sintético válido")
    }

    /// Frame de ancho arbitrario con filas etiquetadas.
    fn frame_width(width: u32, tags: &[u8]) -> Frame {
        let stride = width as usize * 4;
        let mut rgba = Vec::with_capacity(tags.len() * stride);
        for &tag in tags {
            for i in 0..stride {
                rgba.push(tag.wrapping_mul(37).wrapping_add(i as u8));
            }
        }
        Frame::new(width, tags.len() as u32, rgba).expect("frame sintético válido")
    }

    fn tags(range: std::ops::Range<u8>) -> Vec<u8> {
        range.collect()
    }

    fn image_row(image: &StitchedImage, y: u32) -> &[u8] {
        let stride = image.width as usize * 4;
        let start = y as usize * stride;
        &image.rgba[start..start + stride]
    }

    fn assert_rows(image: &StitchedImage, expected: &[u8]) {
        assert_eq!(image.width, W);
        assert_eq!(image.height, expected.len() as u32);
        assert_eq!(image.rgba.len(), expected.len() * STRIDE);
        for (y, &tag) in expected.iter().enumerate() {
            assert_eq!(image_row(image, y as u32), &row(tag)[..], "fila {y}");
        }
    }

    // --- acumulación básica y solapes ---------------------------------------

    #[test]
    #[ignore = "benchmark de unión de frames 4K"]
    fn scroll_4k() {
        let frames: Vec<_> = (0..5)
            .map(|step| {
                let rgba: Vec<u8> = (0..2160u32)
                    .flat_map(|y| (y + step * 360).to_le_bytes().repeat(3840))
                    .collect();
                Frame::new(3840, 2160, rgba).unwrap()
            })
            .collect();
        for _ in 0..5 {
            let start = std::time::Instant::now();
            let mut stitcher = FrameStitcher::new(StitchConfig::default());
            for frame in &frames {
                stitcher.push(std::hint::black_box(frame)).unwrap();
            }
            let image = std::hint::black_box(stitcher.finish());
            assert_eq!(image.height, 3600);
            println!("scroll/4K: {:?}", start.elapsed());
        }
    }

    #[test]
    fn live_learns_chrome_ignores_scrollbar_and_skips_unrelated_repaints() {
        let viewport = |offset: u8| {
            let mut rows = vec![200, 201];
            rows.extend(offset..offset + 20);
            rows.push(202);
            let mut frame = frame_width(64, &rows);
            for row in frame.rgba.chunks_exact_mut(64 * 4) {
                row[63 * 4] = offset;
            }
            frame
        };
        let mut stitcher = FrameStitcher::live(0);
        stitcher.push(&viewport(0)).unwrap();
        assert_eq!(stitcher.push(&viewport(100)), Ok(PushOutcome::Unmatched));
        for offset in [5, 10] {
            assert_eq!(
                stitcher.push(&viewport(offset)),
                Ok(PushOutcome::Appended { overlap_rows: 15 })
            );
        }
        let image = stitcher.finish();
        let tags: Vec<_> = image.rgba.chunks_exact(64 * 4).map(|row| row[0]).collect();
        let expected: Vec<_> = [200, 201]
            .into_iter()
            .chain(0..30)
            .chain([202])
            .map(|v: u8| v.wrapping_mul(37))
            .collect();
        assert_eq!(tags, expected);
    }

    /// Ruido real de un navegador en HDR: un píxel casi negro por fotograma.
    #[test]
    fn an_hdr_reading_survives_a_stray_pixel_but_an_exact_one_does_not() {
        let viewport = |first: u8, noise: usize| {
            let mut frame = frame(&tags(first..first + 90));
            frame.rgba[noise * STRIDE + 1] ^= 5;
            frame
        };
        let run = |footer| {
            let mut stitcher = FrameStitcher::live(footer);
            stitcher.push(&viewport(0, 50)).unwrap();
            for (first, noise) in [(9, 20), (30, 44), (45, 7)] {
                stitcher.push(&viewport(first, noise)).unwrap();
            }
            stitcher.height()
        };
        assert_eq!(run(2), 135);
        assert_eq!(run(0), if cfg!(target_os = "linux") { 135 } else { 90 });
    }

    #[test]
    fn live_footer_rows_are_kept_only_from_the_last_frame() {
        // Las dos últimas filas de cada frame llegan alteradas.
        let viewport = |first: u8| {
            let mut rows = tags(first..first + 18);
            rows.extend([200, 201]);
            frame(&rows)
        };
        let mut stitcher = FrameStitcher::live(2);
        stitcher.push(&viewport(0)).unwrap();
        assert_eq!(stitcher.push(&viewport(0)), Ok(PushOutcome::Duplicate));
        for first in [1, 6, 13] {
            assert!(matches!(
                stitcher.push(&viewport(first)),
                Ok(PushOutcome::Appended { .. })
            ));
        }
        let mut expected = tags(0..31);
        expected.extend([200, 201]);
        assert_rows(&stitcher.finish(), &expected);
    }

    #[test]
    fn live_recovers_local_repaint_but_rejects_ambiguous_motion() {
        let mut stitch = FrameStitcher::live(0);
        stitch.tolerant = true;
        stitch.push(&frame(&tags(0..90))).unwrap();
        let mut moved = tags(20..110);
        moved[30..35].fill(200);
        assert_eq!(
            stitch.push(&frame(&moved)),
            Ok(PushOutcome::Appended { overlap_rows: 70 })
        );
        assert_eq!(stitch.push(&frame(&moved)), Ok(PushOutcome::Duplicate));
        let mut damaged = tags(40..130);
        damaged[10..30].fill(201);
        assert_eq!(stitch.push(&frame(&damaged)), Ok(PushOutcome::Unmatched));
        stitch.push(&frame(&tags(40..130))).unwrap();
        assert_rows(&stitch.finish(), &tags(0..130));

        let mut repeated = FrameStitcher::live(0);
        repeated.tolerant = true;
        let pattern: Vec<_> = (0..90).map(|i| i % 3).collect();
        repeated.push(&frame(&pattern)).unwrap();
        let mut shifted = pattern;
        shifted.rotate_left(1);
        shifted[2] = 100;
        assert_eq!(repeated.push(&frame(&shifted)), Ok(PushOutcome::Unmatched));
    }

    #[test]
    fn single_frame_roundtrips() {
        let f = frame(&[1, 2, 3]);
        let mut stitcher = FrameStitcher::new(StitchConfig::default());
        assert_eq!(
            stitcher.push(&f),
            Ok(PushOutcome::Appended { overlap_rows: 0 })
        );
        let image = stitcher.finish();
        assert_eq!((image.width, image.height), (W, 3));
        assert_eq!(image.rgba, f.rgba);
        assert!(image.gaps.is_empty());
    }

    #[test]
    fn exact_overlap_appends_only_the_new_rows() {
        let mut stitcher = FrameStitcher::new(StitchConfig::default());
        stitcher.push(&frame(&tags(0..8))).unwrap();
        let outcome = stitcher.push(&frame(&tags(4..12))).unwrap();
        assert_eq!(outcome, PushOutcome::Appended { overlap_rows: 4 });
        let image = stitcher.finish();
        assert_rows(&image, &tags(0..12));
        assert!(image.gaps.is_empty());
    }

    #[test]
    fn one_row_overlap_is_detected() {
        let mut stitcher = FrameStitcher::new(StitchConfig::default());
        stitcher.push(&frame(&tags(0..5))).unwrap();
        let outcome = stitcher.push(&frame(&[4, 100, 101])).unwrap();
        assert_eq!(outcome, PushOutcome::Appended { overlap_rows: 1 });
        assert_rows(&stitcher.finish(), &[0, 1, 2, 3, 4, 100, 101]);
    }

    #[test]
    fn zero_overlap_appends_the_whole_frame_and_records_a_gap() {
        let mut stitcher = FrameStitcher::new(StitchConfig::default());
        stitcher.push(&frame(&[0, 1, 2])).unwrap();
        let outcome = stitcher.push(&frame(&[10, 11, 12])).unwrap();
        assert_eq!(outcome, PushOutcome::Appended { overlap_rows: 0 });
        // Un tercer frame sí solapa con el final del segundo: el stitching sigue.
        let outcome = stitcher.push(&frame(&[11, 12, 13])).unwrap();
        assert_eq!(outcome, PushOutcome::Appended { overlap_rows: 2 });
        let image = stitcher.finish();
        assert_rows(&image, &[0, 1, 2, 10, 11, 12, 13]);
        assert_eq!(image.gaps, vec![Gap { row: 3 }]);
    }

    #[test]
    fn duplicate_frame_appends_nothing() {
        let mut stitcher = FrameStitcher::new(StitchConfig::default());
        stitcher.push(&frame(&tags(0..5))).unwrap();
        assert_eq!(
            stitcher.push(&frame(&tags(0..5))),
            Ok(PushOutcome::Duplicate)
        );
        // Un frame cuyo contenido ya es sufijo del acumulado también es duplicado.
        assert_eq!(
            stitcher.push(&frame(&tags(3..5))),
            Ok(PushOutcome::Duplicate)
        );
        let image = stitcher.finish();
        assert_rows(&image, &tags(0..5));
        assert!(image.gaps.is_empty());
    }

    #[test]
    fn identical_rows_stay_a_duplicate_after_the_first_frame() {
        // Filas idénticas: el solape es ambiguo y se elige el mayor k, así que
        // el segundo frame es un duplicado y no alarga la imagen.
        let mut stitcher = FrameStitcher::new(StitchConfig::default());
        stitcher.push(&frame(&[7; 4])).unwrap();
        assert_eq!(stitcher.push(&frame(&[7; 4])), Ok(PushOutcome::Duplicate));
        assert_rows(&stitcher.finish(), &[7; 4]);
    }

    #[test]
    fn hash_collision_never_produces_a_false_overlap() {
        let stride = 4;
        // Dos filas por buffer con hashes fabricados que "colisionan".
        let acc = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let acc_hashes = [7u32, 42];
        let colliding = [9u8, 9, 9, 9, 5, 6, 7, 8];
        let colliding_hashes = [7u32, 42];
        assert_eq!(
            find_overlap(
                &acc,
                &acc_hashes,
                &colliding,
                &colliding_hashes,
                stride,
                stride
            ),
            0,
            "la secuencia de hashes coincide pero los bytes no: no hay solape"
        );
        // Con hashes honestos el solape real de una fila sí se encuentra.
        let new = [5u8, 6, 7, 8, 1, 1, 1, 1];
        let new_hashes = [42u32, 99];
        assert_eq!(
            find_overlap(&acc, &acc_hashes, &new, &new_hashes, stride, stride),
            1
        );
    }

    // --- bandas sticky ------------------------------------------------------

    #[test]
    fn sticky_top_band_appears_once_and_does_not_hide_the_overlap() {
        // Cabecera fija de 2 filas + contenido desplazado 3 filas.
        let mut stitcher = FrameStitcher::new(StitchConfig::with_sticky(2, 0));
        stitcher
            .push(&frame(&[90, 91, 0, 1, 2, 3, 4, 5, 6, 7]))
            .unwrap();
        let outcome = stitcher
            .push(&frame(&[90, 91, 3, 4, 5, 6, 7, 8, 9, 10]))
            .unwrap();
        assert_eq!(outcome, PushOutcome::Appended { overlap_rows: 5 });
        assert_rows(
            &stitcher.finish(),
            &[90, 91, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        );
    }

    #[test]
    fn sticky_top_band_cannot_be_mistaken_for_content() {
        // La fila de cabecera coincide con la última fila de contenido: sin
        // excluir la banda, la detección de solape se confundiría (k=1 en vez
        // de k=2) y el resultado tendría filas duplicadas.
        let mut stitcher = FrameStitcher::new(StitchConfig::with_sticky(1, 0));
        stitcher.push(&frame(&[4, 1, 2, 3, 4])).unwrap();
        let outcome = stitcher.push(&frame(&[4, 3, 4, 5])).unwrap();
        assert_eq!(outcome, PushOutcome::Appended { overlap_rows: 2 });
        assert_rows(&stitcher.finish(), &[4, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn sticky_bottom_band_appears_once_and_does_not_hide_the_overlap() {
        // Pie fijo repetido entre frames; sin excluirlo no habría solape.
        let mut stitcher = FrameStitcher::new(StitchConfig::with_sticky(0, 1));
        stitcher.push(&frame(&[1, 2, 3, 50])).unwrap();
        let outcome = stitcher.push(&frame(&[3, 4, 5, 50])).unwrap();
        assert_eq!(outcome, PushOutcome::Appended { overlap_rows: 1 });
        assert_rows(&stitcher.finish(), &[1, 2, 3, 4, 5, 50]);
    }

    #[test]
    fn sticky_header_and_footer_equal_still_stitch_by_content() {
        // Cabecera y pie idénticos (chrome repetido): no deben confundirse
        // entre sí ni duplicarse.
        let chrome = [90u8, 91];
        let mut f1 = chrome.to_vec();
        f1.extend_from_slice(&tags(0..8));
        f1.extend_from_slice(&chrome);
        let mut f2 = chrome.to_vec();
        f2.extend_from_slice(&tags(3..11));
        f2.extend_from_slice(&chrome);
        let mut stitcher = FrameStitcher::new(StitchConfig::with_sticky(2, 2));
        stitcher.push(&frame(&f1)).unwrap();
        let outcome = stitcher.push(&frame(&f2)).unwrap();
        assert_eq!(outcome, PushOutcome::Appended { overlap_rows: 5 });
        let mut expected = chrome.to_vec();
        expected.extend_from_slice(&tags(0..11));
        expected.extend_from_slice(&chrome);
        assert_rows(&stitcher.finish(), &expected);
    }

    #[test]
    fn zero_overlap_gap_row_accounts_for_the_sticky_header() {
        let mut stitcher = FrameStitcher::new(StitchConfig::with_sticky(2, 0));
        stitcher.push(&frame(&[90, 91, 0, 1])).unwrap();
        stitcher.push(&frame(&[90, 91, 10, 11])).unwrap();
        let image = stitcher.finish();
        assert_eq!(image.gaps, vec![Gap { row: 4 }]);
        assert_rows(&image, &[90, 91, 0, 1, 10, 11]);
    }

    #[test]
    fn sticky_bands_that_leave_no_content_are_rejected() {
        let mut stitcher = FrameStitcher::new(StitchConfig::with_sticky(2, 2));
        assert_eq!(
            stitcher.push(&frame(&[1, 2, 3, 4])),
            Err(StitchError::EmptyContent {
                height: 4,
                top: 2,
                bottom: 2,
            })
        );
        let mut stitcher = FrameStitcher::new(StitchConfig::with_sticky(5, 0));
        assert_eq!(
            stitcher.push(&frame(&[1, 2, 3, 4])),
            Err(StitchError::EmptyContent {
                height: 4,
                top: 5,
                bottom: 0,
            })
        );
    }

    // --- tope de memoria ----------------------------------------------------

    #[test]
    fn memory_cap_is_aggregate_and_leaves_the_accumulator_unchanged() {
        let cap = STRIDE * 6; // seis filas en total
        let mut stitcher = FrameStitcher::new(StitchConfig {
            max_bytes: cap,
            ..StitchConfig::default()
        });
        stitcher.push(&frame(&tags(0..4))).unwrap();
        assert_eq!(
            stitcher.push(&frame(&tags(10..14))),
            Err(StitchError::MemoryCapExceeded {
                cap,
                needed: STRIDE * 8,
            })
        );
        // El push fallido no mutó nada: la imagen sigue teniendo 4 filas.
        assert_eq!(stitcher.height(), 4);
        // Un frame que solapa 2 filas cabe justo en el tope (6 filas).
        let outcome = stitcher.push(&frame(&[2, 3, 20, 21])).unwrap();
        assert_eq!(outcome, PushOutcome::Appended { overlap_rows: 2 });
        assert_rows(&stitcher.finish(), &[0, 1, 2, 3, 20, 21]);
    }

    #[test]
    fn first_frame_exceeding_the_cap_is_rejected_without_starting() {
        let cap = STRIDE * 2;
        let mut stitcher = FrameStitcher::new(StitchConfig {
            max_bytes: cap,
            ..StitchConfig::default()
        });
        assert_eq!(
            stitcher.push(&frame(&[1, 2, 3])),
            Err(StitchError::MemoryCapExceeded {
                cap,
                needed: STRIDE * 3,
            })
        );
        assert_eq!(stitcher.width(), None);
        assert_eq!(stitcher.height(), 0);
    }

    #[test]
    fn cap_counts_sticky_bands_too() {
        let cap = STRIDE * 4;
        let mut stitcher = FrameStitcher::new(StitchConfig {
            max_bytes: cap,
            sticky_top_rows: 1,
            sticky_bottom_rows: 1,
        });
        // 1 cabecera + 2 contenido + 1 pie = 4 filas: cabe justo.
        stitcher.push(&frame(&[90, 1, 2, 91])).unwrap();
        assert_eq!(stitcher.height(), 4);
        // Dos filas nuevas de contenido (solape de 1) exceden el tope.
        assert_eq!(
            stitcher.push(&frame(&[90, 2, 3, 4, 91])),
            Err(StitchError::MemoryCapExceeded {
                cap,
                needed: STRIDE * 6,
            })
        );
    }

    // --- validaciones -------------------------------------------------------

    #[test]
    fn empty_frames_are_rejected() {
        assert_eq!(Frame::new(0, 4, vec![]), Err(StitchError::EmptyFrame));
        assert_eq!(Frame::new(W, 0, vec![]), Err(StitchError::EmptyFrame));
        // Defensa aunque el frame se construya saltándose `new` (los campos son
        // visibles dentro del crate): `push` vuelve a validar.
        let mut stitcher = FrameStitcher::new(StitchConfig::default());
        let raw = Frame {
            width: 0,
            height: 1,
            rgba: vec![],
        };
        assert_eq!(stitcher.push(&raw), Err(StitchError::EmptyFrame));
        assert_eq!(stitcher.width(), None);
    }

    #[test]
    fn dimensions_that_overflow_usize_are_rejected() {
        let huge = Frame {
            width: u32::MAX,
            height: u32::MAX,
            rgba: Vec::new(),
        };
        let mut stitcher = FrameStitcher::new(StitchConfig::default());
        assert_eq!(stitcher.push(&huge), Err(StitchError::DimensionOverflow));
    }

    #[test]
    fn width_mismatch_between_frames_is_rejected() {
        let mut stitcher = FrameStitcher::new(StitchConfig::default());
        stitcher.push(&frame(&[1, 2])).unwrap();
        assert_eq!(
            stitcher.push(&frame_width(4, &[3, 4])),
            Err(StitchError::WidthMismatch {
                expected: W,
                got: 4,
            })
        );
    }

    #[test]
    fn wrong_buffer_length_is_rejected() {
        assert_eq!(
            Frame::new(W, 2, vec![0; STRIDE * 2 - 1]),
            Err(StitchError::BufferLen {
                expected: STRIDE * 2,
                got: STRIDE * 2 - 1,
            })
        );
        let mut stitcher = FrameStitcher::new(StitchConfig::default());
        let raw = Frame {
            width: W,
            height: 1,
            rgba: vec![0; 3],
        };
        assert_eq!(
            stitcher.push(&raw),
            Err(StitchError::BufferLen {
                expected: STRIDE,
                got: 3,
            })
        );
    }

    #[test]
    fn empty_stitcher_finishes_as_an_empty_image() {
        let image = FrameStitcher::new(StitchConfig::default()).finish();
        assert_eq!((image.width, image.height), (0, 0));
        assert!(image.rgba.is_empty());
        assert!(image.gaps.is_empty());
    }
}
