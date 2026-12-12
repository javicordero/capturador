//! Miniaturas: caché acotada de imágenes decodificadas, escala de
//! decodificación y caja máxima según el espacio disponible.
use std::path::PathBuf;

use rune::{Image, Waker};

use crate::{image_budget::unique_bytes, toast::layout::sanitized_side};

use super::*;

/// Presupuesto de bytes del raster RGBA8 retenido por la caché de miniaturas.
///
/// Es un tope duro **además** del número de entradas ([MAX_CACHED_THUMBS]).
/// Con las 4 tarjetas máximas a escala 3 cada miniatura ronda 1,7–2,8 MB
/// (`w*h*4`), así que 12 MiB cubre el uso normal sin desalojar nada visible;
/// el recorte por bytes acota el peor caso (8 handles, cajas grandes).
pub const MAX_CACHED_BYTES: usize = 12 * 1024 * 1024;

impl ToastStack {
    /// Caja máxima actual de las miniaturas.
    pub fn max_thumb_pt(&self) -> (f32, f32) {
        self.max_thumb_pt
    }

    /// Fija la caja máxima de las miniaturas (pruebas y escenas sin ventana) y
    /// vuelve a pedir las miniaturas si cambió. Devuelve si cambió.
    pub fn set_max_thumb_pt(&mut self, max: (f32, f32)) -> bool {
        let max = (
            sanitized_side(max.0, THUMB_MAX_WIDTH_PT),
            sanitized_side(max.1, THUMB_MAX_HEIGHT_PT),
        );
        if (max.0 - self.max_thumb_pt.0).abs() > f32::EPSILON
            || (max.1 - self.max_thumb_pt.1).abs() > f32::EPSILON
        {
            self.max_thumb_pt = max;
            self.sync_thumbs();
            true
        } else {
            false
        }
    }

    /// Reconstruye la caché con el waker de la app y vuelve a pedir las
    /// miniaturas retenidas.
    pub fn connect_waker(&mut self, waker: Waker) {
        self.images = ImageCache::new(waker);
        let scale = self.effective_scale();
        let cache = &self.images;
        for entry in self.thumbs.values_mut() {
            entry.scale = scale;
            entry.image = cache.file_scaled(&entry.path, entry.edge, scale);
        }
        self.evict_thumbs();
    }

    /// Escala de decodificación de miniaturas (la de la ventana). Se sanea a
    /// `1.0..=3.0`; un cambio vuelve a pedir las miniaturas. Devuelve `true` si
    /// la escala cambió (estado que la vista dibuja), igual que
    /// `Gallery::set_thumbnail_scale`; lo usa `on_window_geometry`.
    pub fn set_scale(&mut self, scale: f32) -> bool {
        let scale = sanitize_scale(scale);
        if (self.scale - scale).abs() > f32::EPSILON {
            self.scale = scale;
            self.sync_thumbs();
            true
        } else {
            false
        }
    }

    /// Escala efectiva actual.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Miniatura ya pedida de `id` (clonar el handle es barato).
    pub fn thumbnail(&self, id: u64) -> Option<Image> {
        self.thumbs.get(&id).map(|entry| entry.image.clone())
    }

    /// Número de miniaturas retenidas (incluye las que aún decodifican).
    pub fn cached_thumbs(&self) -> usize {
        self.thumbs.len()
    }

    fn effective_scale(&self) -> f32 {
        sanitize_scale(self.scale)
    }

    /// Bytes del raster RGBA8 retenidos (cada decodificación compartida una
    /// sola vez). Las miniaturas pendientes o fallidas cuentan 0.
    pub fn cached_thumb_bytes(&self) -> usize {
        unique_bytes(self.thumbs.values().map(|thumb| &thumb.image))
    }

    /// Reconstruye la caché de miniaturas de las tarjetas vivas aplicando el
    /// presupuesto en bytes.
    ///
    /// Una sola petición por clave (ruta, borde y escala): dos tarjetas del
    /// mismo PNG comparten handle en vez de duplicar el trabajo. Rune además
    /// deduplica por contenido dentro de esta ventana.
    pub(super) fn sync_thumbs(&mut self) {
        let scale = self.effective_scale();
        let max_thumb = self.max_thumb_pt;
        let wanted: Vec<(u64, PathBuf, f32)> = self
            .cards
            .iter()
            .filter_map(|card| {
                let (width, height) = Self::thumb_size_pt(card.dimensions()?, max_thumb);
                Some((card.id, card.path()?.to_path_buf(), width.max(height)))
            })
            .take(MAX_CACHED_THUMBS)
            .collect();
        let mut old = std::mem::take(&mut self.thumbs);
        let mut next = HashMap::with_capacity(wanted.len());
        let mut requested: HashMap<(PathBuf, u32, u32), Image> = HashMap::new();
        for (id, path, edge) in wanted {
            let key = (path.clone(), edge.to_bits(), scale.to_bits());
            if let Some(image) = requested.get(&key) {
                next.insert(
                    id,
                    Thumb {
                        path,
                        edge,
                        scale,
                        image: image.clone(),
                    },
                );
                continue;
            }
            if let Some(entry) = old.remove(&id) {
                if entry.path == path
                    && entry.scale.to_bits() == scale.to_bits()
                    && entry.edge.to_bits() == edge.to_bits()
                {
                    requested.insert(key, entry.image.clone());
                    next.insert(id, entry);
                    continue;
                }
            }
            let image = self.images.file_scaled(&path, edge, scale);
            requested.insert(key, image.clone());
            next.insert(
                id,
                Thumb {
                    path,
                    edge,
                    scale,
                    image,
                },
            );
        }
        self.thumbs = next;
        self.evict_thumbs();
        if self.thumbs.is_empty() {
            // Nada retenido (p. ej. tras `hide_window`): no conservar la
            // capacidad del mapa vacío.
            self.thumbs.shrink_to_fit();
        }
    }

    /// Desaloja por bytes lo que ninguna tarjeta dibuja ya. Sin orden de
    /// recencia: `thumbs` es un `HashMap` sin marcas de uso, así que cualquier
    /// entrada no dibujada es candidata. Nunca suelta una miniatura visible:
    /// dejar una tarjeta en blanco cambiaría la UI; si las visibles solas pasan
    /// del presupuesto, se mantienen a propósito (como los leases del pin).
    fn evict_thumbs(&mut self) -> usize {
        let mut removed = 0;
        while self.cached_thumb_bytes() > MAX_CACHED_BYTES {
            let victim = self
                .thumbs
                .keys()
                .copied()
                .find(|id| !self.cards.iter().any(|card| card.id == *id));
            let Some(victim) = victim else { break };
            self.thumbs.remove(&victim);
            removed += 1;
        }
        removed
    }
}

fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(MIN_SCALE, MAX_SCALE)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toast::test_support::*;

    #[test]
    fn thumbnails_are_scaled_and_the_cache_is_bounded() {
        let mut s = stack();
        for id in 1..=3 {
            push(&mut s, id, true);
        }
        s.set_scale(2.0);
        assert!(s.cached_thumbs() <= MAX_CACHED_THUMBS);
        let (thumb_w, thumb_h) = ToastStack::thumb_size_pt(LANDSCAPE, s.max_thumb_pt());
        let edge = thumb_w.max(thumb_h);
        for id in 1..=3 {
            let image = s.thumbnail(id).expect("handle");
            let [width, height] = image.wait().expect("PNG sintético válido");
            assert!(
                width <= (edge * 2.0) as u32 + 1 && height <= (edge * 2.0) as u32 + 1,
                "miniatura {id}: {width}x{height}"
            );
            assert!(width <= 640 && height <= 400, "nunca más que el original");
        }
        // Con una caja pequeña se decodifica reducido, no el PNG entero.
        s.set_max_thumb_pt((64.0, 64.0));
        let image = s.thumbnail(2).expect("handle");
        let [width, height] = image.wait().expect("PNG sintético válido");
        assert!(width <= 129 && height <= 129, "reducida: {width}x{height}");
        assert!(width < 640 && height < 400);
        s.dismiss(1);
        assert!(s.thumbnail(1).is_none(), "al cerrar se suelta la miniatura");
    }

    /// Ocultar el aviso suelta sus miniaturas (no retiene RGBA fuera de
    /// pantalla) y volver a mostrarlo las decodifica otra vez bajo demanda,
    /// conservando el tope visible.
    #[test]
    fn hiding_releases_thumbs_and_showing_decodes_them_again() {
        let mut s = stack();
        for id in 1..=3 {
            push(&mut s, id, true);
        }
        assert_eq!(s.cached_thumbs(), 3);
        s.thumbnail(1)
            .expect("handle")
            .wait()
            .expect("PNG sintético válido");
        s.hide_window();
        assert_eq!(s.cached_thumbs(), 0, "oculto no retiene miniaturas");
        assert!(s.thumbnail(1).is_none(), "el handle decodificado se suelta");
        s.show();
        assert_eq!(
            s.cached_thumbs(),
            3,
            "al mostrarse se piden otra vez bajo demanda"
        );
        assert!(s.cached_thumbs() <= MAX_CACHED_THUMBS);
        assert!(s.thumbnail(1).is_some());
    }

    #[test]
    fn set_scale_reports_whether_the_scale_changed() {
        let mut s = stack();
        assert!(s.set_scale(2.0), "1.0 → 2.0 cambia la escala");
        assert_eq!(s.scale(), 2.0);
        assert!(!s.set_scale(2.0), "la misma escala no re-sincroniza");
        assert!(s.set_scale(5.0), "5.0 se sanea a 3.0 y cambia");
        assert_eq!(s.scale(), 3.0);
        assert!(!s.set_scale(5.0), "la misma escala saneada no cambia");
        assert!(s.set_scale(f32::NAN), "NaN se sanea a 1.0 y cambia");
        assert_eq!(s.scale(), 1.0);
    }

    #[test]
    fn set_max_thumb_reports_whether_the_box_changed() {
        let mut s = stack();
        assert!(s.set_max_thumb_pt((300.0, 200.0)));
        assert!(!s.set_max_thumb_pt((300.0, 200.0)));
        assert!(s.set_max_thumb_pt((f32::NAN, 0.0)), "se sanea y cambia");
        assert_eq!(s.max_thumb_pt(), (THUMB_MAX_WIDTH_PT, THUMB_MAX_HEIGHT_PT));
    }

    /// La cuenta es el raster real ya decodificado (`w*h*4`) y una
    /// decodificación compartida por dos handles se cuenta una sola vez.
    #[test]
    fn byte_accounting_is_the_decoded_raster_of_each_image() {
        let mut s = stack();
        push(&mut s, 1, true);
        push(&mut s, 2, true);
        let first = s.thumbnail(1).expect("handle");
        let second = s.thumbnail(2).expect("handle");
        first.wait().expect("PNG sintético válido");
        second.wait().expect("PNG sintético válido");
        let bytes = |image: &rune::Image| {
            let [width, height] = image.size().expect("ya decodificada");
            width as usize * height as usize * 4
        };
        assert_eq!(
            s.cached_thumb_bytes(),
            bytes(&first) + bytes(&second),
            "suma w*h*4 de cada miniatura distinta"
        );
        assert!(s.cached_thumb_bytes() > 0);

        // Dos handles del mismo contenido comparten decodificación.
        let again = s.images.file_scaled(&PathBuf::from("x.png"), 10.0, 1.0);
        let same = s.images.file_scaled(&PathBuf::from("x.png"), 10.0, 1.0);
        assert_eq!(again.id(), same.id());
        s.thumbs.clear();
        s.thumbs.insert(
            10,
            Thumb {
                path: PathBuf::from("x.png"),
                edge: 10.0,
                scale: 1.0,
                image: again,
            },
        );
        s.thumbs.insert(
            11,
            Thumb {
                path: PathBuf::from("x.png"),
                edge: 10.0,
                scale: 1.0,
                image: same,
            },
        );
        assert_eq!(
            s.cached_thumb_bytes(),
            0,
            "el fallo de un PNG inexistente no inventa bytes"
        );
    }

    /// El presupuesto en bytes desaloja primero lo que ninguna tarjeta dibuja.
    #[test]
    fn byte_budget_evicts_undrawn_thumbs_first() {
        let mut s = stack();
        for id in 1..=4 {
            let image = s.images.rgba(1024, 1024, vec![id as u8; 1024 * 1024 * 4]);
            image.wait().expect("RGBA sintético");
            s.thumbs.insert(
                id,
                Thumb {
                    path: PathBuf::from(format!("extra-{id}.png")),
                    edge: 100.0,
                    scale: 1.0,
                    image,
                },
            );
        }
        assert!(
            s.cached_thumb_bytes() > MAX_CACHED_BYTES,
            "4 MiB por entrada: 16 MiB superan el presupuesto"
        );
        assert_eq!(s.evict_thumbs(), 1, "solo sobra una");
        assert!(s.cached_thumb_bytes() <= MAX_CACHED_BYTES);
    }

    /// Una miniatura que una tarjeta sigue dibujando no se desaloja aunque el
    /// presupuesto se supere: dejarla en blanco cambiaría la UI.
    #[test]
    fn byte_budget_never_evicts_a_thumb_a_card_draws() {
        let mut s = stack();
        push(&mut s, 1, false);
        let huge = s.images.rgba(4096, 1024, vec![0_u8; 4096 * 1024 * 4]);
        huge.wait().expect("RGBA sintético");
        s.thumbs.get_mut(&1).expect("handle de la tarjeta").image = huge;
        assert!(s.cached_thumb_bytes() > MAX_CACHED_BYTES);
        assert_eq!(s.evict_thumbs(), 0, "no hay nada ajeno que soltar");
        assert!(s.thumbnail(1).is_some(), "la tarjeta conserva su miniatura");
    }
}
