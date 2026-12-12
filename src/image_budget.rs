//! Contabilidad en bytes de las miniaturas decodificadas.
//!
//! Las cachés de miniaturas del panel (`panel_thumbs`) y del aviso
//! (`toast::thumbs`) retienen `rune::Image` ya decodificadas. Este módulo
//! centraliza la cuenta para que ambas apliquen la misma regla: el raster base
//! RGBA8 ocupa `w * h * 4` bytes y solo se contabiliza cuando Rune ya conoce su
//! tamaño (`Image::size`), nunca mientras decodifica ni tras un fallo.
//!
//! Es un módulo de la raíz del crate (`main.rs`); lo consumen `panel_thumbs`
//! y `toast::thumbs`. No conoce la GUI ni el lote: solo handles de imagen.

use std::{cell::Cell, collections::HashSet};

use rune::Image;

/// Bytes del raster base RGBA8 de una imagen de `width × height` píxeles.
///
/// Multiplica con `checked_mul`: en 32 bits `w * h` puede desbordar y en 64
/// bits el producto por 4 puede hacerlo con dimensiones absurdas. Si no cabe,
/// satura a `usize::MAX` (el presupuesto lo trata como «no cabe») en vez de
/// envolver a un valor pequeño que lo burlaría. Las dimensiones reales de Rune
/// están muy por debajo de ese límite.
pub fn raster_bytes([width, height]: [u32; 2]) -> usize {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .unwrap_or(usize::MAX)
}

/// Reloj monótono de uso para desalojar por LRU.
///
/// Cada entrada de una caché guarda su [`UseMark`]; al tocarla se le asigna el
/// tick siguiente. El desalojo compara marcas en vez de depender del orden
/// arbitrario de un `HashMap`.
#[derive(Debug, Default)]
pub struct Usage {
    tick: Cell<u64>,
}

impl Usage {
    /// Marca un uso y devuelve su tick.
    pub fn touch(&self) -> u64 {
        let next = self.tick.get().wrapping_add(1);
        self.tick.set(next);
        next
    }
}

/// Última marca de uso de una entrada de caché.
#[derive(Debug, Default)]
pub struct UseMark(Cell<u64>);

impl UseMark {
    /// Guarda el tick de un uso.
    pub fn set(&self, tick: u64) {
        self.0.set(tick);
    }
    /// Tick del último uso (0 = nunca tocada).
    pub fn get(&self) -> u64 {
        self.0.get()
    }
}

/// Bytes del raster base de `image`, o `None` mientras decodifica o si falló.
///
/// Es el tamaño de mip 0 (`Image::size`), no la cadena de mips completa: el
/// presupuesto se define en `w*h*4`. Rune retiene además ~1/3 más para mips
/// (`Image::decoded_bytes`), que aquí no se cuenta.
pub fn decoded_bytes(image: &Image) -> Option<usize> {
    image.size().map(raster_bytes)
}

/// Suma el raster base de un conjunto de handles contando cada
/// [`Image::id`] una sola vez: Rune deduplica por contenido y dos handles de
/// la misma decodificación comparten los píxeles.
pub fn unique_bytes<'a>(images: impl IntoIterator<Item = &'a Image>) -> usize {
    let mut seen = HashSet::new();
    images
        .into_iter()
        .filter(|image| seen.insert(image.id()))
        .filter_map(decoded_bytes)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn cache() -> rune::ImageCache {
        rune::ImageCache::new(Arc::new(|| {}))
    }

    #[test]
    fn raster_bytes_is_the_rgba8_size() {
        assert_eq!(raster_bytes([1, 1]), 4);
        assert_eq!(raster_bytes([336, 189]), 336 * 189 * 4);
        assert_eq!(raster_bytes([0, 5]), 0);
    }

    /// Dimensiones que no caben en `usize` saturan en vez de envolver: un
    /// valor pequeño haría que el presupuesto contase de menos.
    #[test]
    fn raster_bytes_saturates_instead_of_overflowing() {
        assert_eq!(raster_bytes([u32::MAX, u32::MAX]), usize::MAX);
        let expected = if usize::BITS == 32 {
            // En 32 bits el producto de píxeles ya desborda.
            usize::MAX
        } else {
            (u32::MAX as usize) * 2 * 4
        };
        assert_eq!(raster_bytes([u32::MAX, 2]), expected);
    }

    /// El reloj de uso es monótono y cada marca conserva el último tick.
    #[test]
    fn usage_marks_grow_and_are_kept_per_entry() {
        let usage = Usage::default();
        let mark = UseMark::default();
        assert_eq!(mark.get(), 0, "sin uso");
        mark.set(usage.touch());
        let first = mark.get();
        mark.set(usage.touch());
        assert!(mark.get() > first, "cada uso avanza el reloj");
    }

    #[test]
    fn decoded_bytes_is_none_until_ready_and_then_counts_w_h_4() {
        let cache = cache();
        let image = cache.rgba(4, 3, vec![0_u8; 4 * 3 * 4]);
        assert_eq!(image.wait(), Ok([4, 3]));
        assert_eq!(decoded_bytes(&image), Some(4 * 3 * 4));
    }

    #[test]
    fn unique_bytes_counts_a_shared_decode_once() {
        let cache = cache();
        let rgba = vec![7_u8; 8 * 8 * 4];
        let first = cache.rgba(8, 8, rgba.clone());
        let same = cache.rgba(8, 8, rgba);
        assert_eq!(
            first.id(),
            same.id(),
            "mismo contenido, misma decodificación"
        );
        assert_eq!(unique_bytes([&first, &same]), 8 * 8 * 4);

        let other = cache.rgba(8, 8, vec![9_u8; 8 * 8 * 4]);
        assert_ne!(other.id(), first.id());
        assert_eq!(unique_bytes([&first, &same, &other]), 2 * 8 * 8 * 4);
    }
}
