//! Caché de miniaturas: decodificación escalada, LRU acotada y presupuesto en
//! frío mientras la galería está oculta.
//!
//! Incluye los hooks de Rune que la mantienen al día ([`setup`] conecta el
//! decodificador y [`poll`] reconcilia visibilidad y escala).

use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
};

use rune::{ImageCache, Tx, Waker};

use super::{Gallery, Item};

/// Máximo borde rasterizado que se pide a Rune por miniatura, en píxeles.
pub const THUMB_MAX_PX: u32 = 224;
/// Miniaturas decodificadas a la vez; el resto se descarta por LRU.
pub const MAX_CACHED_THUMBS: usize = 48;
/// Miniaturas retenidas mientras la galería está oculta: ninguna textura en
/// frío; al mostrarse se vuelven a pedir las visibles bajo demanda.
pub const MAX_COLD_THUMBS: usize = 0;
/// Lado lógico de referencia para decodificar una miniatura.
pub const THUMB_EDGE_PT: f32 = 112.0;

const MAX_THUMB_RENDER_SCALE: f32 = THUMB_MAX_PX as f32 / THUMB_EDGE_PT;
const MIN_THUMB_RENDER_SCALE: f32 = 0.25;

pub(super) struct CachedThumbnail {
    pub(super) path: PathBuf,
    pub(super) render_scale: f32,
    pub(super) image: rune::Image,
}

impl Gallery {
    /// Conecta el waker de Rune; reconstruye la caché de miniaturas.
    pub fn connect_waker(&mut self, waker: Waker) {
        let scale = self.thumbnail_scale;
        self.cache = ImageCache::new(waker);
        self.thumbnails.clear();
        self.used.clear();
        self.synced = None;
        self.sync_thumbnails(scale);
    }

    /// Reemplaza los ítems conservando selección, metadatos y miniaturas de los
    /// IDs que siguen presentes.
    ///
    /// Si la lista es idéntica no se incrementa la generación ni se reconcilia
    /// nada: `sync_gallery` puede reenviar el mismo lote sin coste.
    pub fn set_items(&mut self, items: Vec<Item>) -> bool {
        if self.items == items {
            return false;
        }
        self.items = items;
        self.items_generation = self.items_generation.wrapping_add(1);
        self.card_memo.clear();
        let scale = self.thumbnail_scale;
        self.sync_thumbnails(scale);
        true
    }

    /// Reconcilia la caché con `items`. Sin cambios de escala, rutas ni IDs no
    /// programa trabajo nuevo. Solo las tarjetas visibles/seleccionadas (o la
    /// primera pantalla) se decodifican.
    pub fn sync_thumbnails(&mut self, scale: f32) -> bool {
        let scale = sanitize_scale(scale);
        let render_scale = thumbnail_render_scale(scale);
        self.thumbnail_scale = scale;
        let key = (self.items_generation, render_scale.to_bits());
        if self.synced == Some(key) {
            return false;
        }
        self.synced = Some(key);

        // Ocultas no se retiene ninguna miniatura (tope 0): no hace falta el
        // BTreeSet de ids, el clon de la selección ni los `retain`. La
        // reconciliación se aplaza a la próxima sincronización visible.
        if self.cache_limit() == 0 {
            let changed = !self.thumbnails.is_empty();
            self.thumbnails.clear();
            self.used.clear();
            self.prune_pending =
                !self.selected.is_empty() || !self.visible.is_empty() || self.anchor.is_some();
            return changed;
        }

        self.prune_pending = false;
        let retained_ids = self
            .items
            .iter()
            .map(|item| item.id)
            .collect::<BTreeSet<_>>();
        let before_selection = self.selected.len();
        self.selected.retain(|id| retained_ids.contains(id));
        self.visible.retain(|id| retained_ids.contains(id));
        if self.anchor.is_some_and(|id| !retained_ids.contains(&id)) {
            self.anchor = None;
        }

        let wanted = self.wanted_ids();
        let mut old = std::mem::take(&mut self.thumbnails);
        let mut next = HashMap::with_capacity(wanted.len().max(1));
        let mut changed = old.len() != wanted.len();
        for item in &self.items {
            if !wanted.contains(&item.id) {
                continue;
            }
            let reused = match old.remove(&item.id) {
                Some(entry)
                    if entry.path == item.path
                        && entry.render_scale.to_bits() == render_scale.to_bits() =>
                {
                    Some(entry)
                }
                _ => None,
            };
            let entry = if let Some(entry) = reused {
                entry
            } else {
                changed = true;
                CachedThumbnail {
                    path: item.path.clone(),
                    render_scale,
                    image: self
                        .cache
                        .file_scaled(&item.path, THUMB_EDGE_PT, render_scale),
                }
            };
            next.insert(item.id, entry);
        }

        changed |= !old.is_empty();
        changed |= before_selection != self.selected.len();
        self.thumbnails = next;
        self.used.retain(|id, _| self.thumbnails.contains_key(id));
        self.evict_lru();
        changed
    }

    /// Tope efectivo de la caché: el normal mientras la galería se ve y el
    /// presupuesto en frío mientras está oculta.
    fn cache_limit(&self) -> usize {
        if self.shown {
            MAX_CACHED_THUMBS
        } else {
            MAX_COLD_THUMBS
        }
    }

    /// IDs que la caché debe retener: visibles primero, después los
    /// seleccionados más recientes y, si sobra espacio, el resto de la LRU.
    /// Nunca devuelve más IDs que el tope efectivo.
    fn wanted_ids(&self) -> BTreeSet<u64> {
        let limit = self.cache_limit();
        if limit == 0 {
            return BTreeSet::new();
        }
        if self.visible.is_empty() && self.selected.is_empty() {
            return self.items.iter().take(limit).map(|item| item.id).collect();
        }

        // (prioridad, recencia, id): mayor prioridad y mayor recencia primero.
        let mut ranked = self
            .items
            .iter()
            .filter_map(|item| {
                let priority = self.cache_priority(item.id);
                (priority > 0 || self.thumbnails.contains_key(&item.id)).then_some((
                    priority,
                    self.used.get(&item.id).copied().unwrap_or(0),
                    item.id,
                ))
            })
            .collect::<Vec<_>>();
        let rank = |(priority, used, id): &(u8, u64, u64)| {
            (std::cmp::Reverse(*priority), std::cmp::Reverse(*used), *id)
        };
        if ranked.len() > limit {
            // Solo interesa el top `limit`: partición lineal en vez de ordenar
            // los n ítems (con todo seleccionado, n = 5000).
            ranked.select_nth_unstable_by(limit, |a, b| rank(a).cmp(&rank(b)));
            ranked.truncate(limit);
        }
        ranked.into_iter().map(|(_, _, id)| id).collect()
    }

    /// Prioridad de desalojo: visible > seleccionado > LRU.
    fn cache_priority(&self, id: u64) -> u8 {
        if self.visible.contains(&id) {
            2
        } else if self.selected.contains(&id) {
            1
        } else {
            0
        }
    }

    fn touch(&mut self, id: u64) {
        self.tick = self.tick.wrapping_add(1);
        self.used.insert(id, self.tick);
    }

    /// Decodifica `id` si aún no está en la caché. Oculta no decodifica:
    /// el siguiente poll al mostrarse vuelve a pedir lo visible.
    pub fn ensure_thumbnail(&mut self, id: u64) -> bool {
        if self.thumbnails.contains_key(&id) {
            self.touch(id);
            return false;
        }
        if !self.shown {
            return false;
        }
        let Some(item) = self.items.iter().find(|item| item.id == id) else {
            return false;
        };
        let render_scale = thumbnail_render_scale(self.thumbnail_scale);
        let image = self
            .cache
            .file_scaled(&item.path, THUMB_EDGE_PT, render_scale);
        self.thumbnails.insert(
            id,
            CachedThumbnail {
                path: item.path.clone(),
                render_scale,
                image,
            },
        );
        self.touch(id);
        self.evict_lru();
        true
    }

    /// Marca una tarjeta como visible/no visible; al aparecer se decodifica.
    pub fn set_thumbnail_visible(&mut self, id: u64, visible: bool) -> bool {
        let changed = if visible {
            self.visible.insert(id)
        } else {
            self.visible.remove(&id)
        };
        let scheduled = if visible {
            self.ensure_thumbnail(id)
        } else {
            self.evict_lru();
            false
        };
        changed || scheduled
    }

    /// Desaloja hasta caber en el tope efectivo: primero la LRU ajena,
    /// después los seleccionados más antiguos y, solo si aún sobra, los
    /// visibles menos recientes. Nunca toca ítems, selección ni ancla.
    fn evict_lru(&mut self) {
        let limit = self.cache_limit();
        while self.thumbnails.len() > limit {
            let victim = self
                .thumbnails
                .keys()
                .min_by_key(|id| {
                    (
                        self.cache_priority(**id),
                        self.used.get(*id).copied().unwrap_or(0),
                    )
                })
                .copied();
            let Some(victim) = victim else { break };
            self.thumbnails.remove(&victim);
            self.used.remove(&victim);
        }
    }

    /// Marca la galería como mostrada u oculta. Al ocultarla recorta la caché
    /// al presupuesto en frío sin tocar ítems, selección, ancla ni scroll; al
    /// mostrarla invalida la sincronización para que el siguiente poll vuelva
    /// a decodificar lo visible (y lo seleccionado) bajo demanda.
    pub fn set_window_visible(&mut self, visible: bool) -> bool {
        if self.shown == visible {
            return false;
        }
        self.shown = visible;
        self.synced = None;
        if !visible {
            self.evict_lru();
        }
        true
    }

    /// Número de miniaturas retenidas en la caché escalada.
    pub fn thumbnail_count(&self) -> usize {
        self.thumbnails.len()
    }

    /// Ajusta la escala de decodificación de miniaturas.
    pub fn set_thumbnail_scale(&mut self, scale: f32) -> bool {
        let scale = sanitize_scale(scale);
        if scale == self.thumbnail_scale {
            return false;
        }
        self.sync_thumbnails(scale)
    }
}

/// Setup de Rune: conecta el decodificador de imágenes. No lee archivos.
pub fn setup(s: &mut Gallery, waker: Waker) {
    s.connect_waker(waker);
}

/// Hook de polling: sigue la visibilidad de la ventana (Rune despierta el
/// poll al ocultarse o mostrarse, aunque no se dibuje ningún fotograma) y
/// reconcilia miniaturas con la escala actual.
pub fn poll(s: &mut Gallery, _seconds: f64, tx: &mut Tx) -> bool {
    let mut changed = s.set_window_visible(tx.window_visible());
    let scale = s.thumbnail_scale;
    changed |= s.sync_thumbnails(scale);
    changed
}

fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

fn thumbnail_render_scale(scale: f32) -> f32 {
    sanitize_scale(scale).clamp(MIN_THUMB_RENDER_SCALE, MAX_THUMB_RENDER_SCALE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    use crate::gallery::{
        Direction, WINDOW_SIZE, apply_move,
        test_support::{item, items},
        view,
    };

    #[test]
    fn thumbnail_cache_is_bounded_and_reloads_a_scrolled_card() {
        let items = (1..=200u64)
            .map(|id| Item::new(id, format!("captura-{id}.png")))
            .collect::<Vec<_>>();
        let mut gallery = Gallery::with_items(|_, _| {}, items);
        gallery.sync_thumbnails(1.0);
        assert!(gallery.thumbnail_count() <= MAX_CACHED_THUMBS);
        assert!(!gallery.thumbnails.contains_key(&200));
        assert!(gallery.ensure_thumbnail(200));
        assert!(gallery.thumbnails.contains_key(&200));
        assert!(gallery.thumbnail_count() <= MAX_CACHED_THUMBS);
        gallery.set_thumbnail_visible(200, true);
        gallery.set_thumbnail_visible(200, false);
        assert!(gallery.thumbnail_count() <= MAX_CACHED_THUMBS);
    }

    #[test]
    fn repeated_sync_with_unchanged_items_is_a_noop() {
        let mut gallery = Gallery::with_items(|_, _| {}, items());
        gallery.sync_thumbnails(1.0);
        assert!(!gallery.sync_thumbnails(1.0));
    }

    fn many_items(count: u64) -> Vec<Item> {
        (1..=count)
            .map(|id| item(id, &format!("captura-{id}.png")))
            .collect()
    }

    /// Inserta una miniatura real (decodificación diferida) con su recencia.
    fn fill_cache(gallery: &mut Gallery, count: u64) {
        for id in 1..=count {
            let path = PathBuf::from(format!("captura-{id}.png"));
            let image = gallery.cache.file_scaled(&path, THUMB_EDGE_PT, 1.0);
            gallery.thumbnails.insert(
                id,
                CachedThumbnail {
                    path,
                    render_scale: 1.0,
                    image,
                },
            );
            gallery.used.insert(id, id);
        }
    }

    #[test]
    fn select_all_never_grows_the_thumbnail_cache_past_the_cap() {
        let mut gallery = Gallery::with_items(|_, _| {}, many_items(200));
        gallery.sync_thumbnails(1.0);
        assert_eq!(gallery.thumbnail_count(), MAX_CACHED_THUMBS);

        gallery.select_all();
        assert_eq!(gallery.selected_ids().len(), 200);
        let items = gallery.items.clone();
        gallery.set_items(items);
        assert!(gallery.thumbnail_count() <= MAX_CACHED_THUMBS);
        assert_eq!(
            gallery.selected_ids().len(),
            200,
            "el tope de caché no cambia la selección"
        );

        for id in 1..=200 {
            gallery.ensure_thumbnail(id);
            assert!(
                gallery.thumbnail_count() <= MAX_CACHED_THUMBS,
                "la caché creció con {id}"
            );
        }
    }

    #[test]
    fn eviction_keeps_visible_before_selected_and_selected_before_lru() {
        let mut gallery = Gallery::with_items(|_, _| {}, many_items(200));
        fill_cache(&mut gallery, 50);
        gallery.visible.insert(1);
        gallery.selected.insert(2);
        gallery.selected.insert(3);

        gallery.evict_lru();

        assert_eq!(gallery.thumbnail_count(), MAX_CACHED_THUMBS);
        assert!(
            gallery.thumbnails.contains_key(&1),
            "la visible más antigua se conserva"
        );
        assert!(
            gallery.thumbnails.contains_key(&2),
            "la seleccionada más antigua gana a la LRU"
        );
        assert!(gallery.thumbnails.contains_key(&3));
        assert!(
            !gallery.thumbnails.contains_key(&4),
            "la LRU más antigua cae primero"
        );
        assert!(!gallery.thumbnails.contains_key(&5));
        assert!(
            gallery.thumbnails.contains_key(&50),
            "la LRU reciente se conserva"
        );
    }

    #[test]
    fn visible_priority_wins_even_when_visible_exceeds_the_cap() {
        let mut gallery = Gallery::with_items(|_, _| {}, many_items(200));
        fill_cache(&mut gallery, 50);
        for id in 1..=49 {
            gallery.visible.insert(id);
        }
        gallery.selected.insert(50);

        gallery.evict_lru();

        assert_eq!(gallery.thumbnail_count(), MAX_CACHED_THUMBS);
        assert!(
            !gallery.thumbnails.contains_key(&50),
            "lo seleccionado cede ante lo visible"
        );
        assert!(
            !gallery.thumbnails.contains_key(&1),
            "dentro de los visibles cae el menos reciente"
        );
        assert!(gallery.thumbnails.contains_key(&2));
        assert!(gallery.thumbnails.contains_key(&49));
    }

    #[test]
    fn hiding_empties_the_cache_and_showing_rebuilds_on_demand() {
        let mut gallery = Gallery::with_items(|_, _| {}, many_items(10));
        gallery.sync_thumbnails(1.0);
        gallery.set_thumbnail_visible(1, true);
        gallery.set_thumbnail_visible(2, true);
        gallery.toggle_item(5);
        assert_eq!(gallery.thumbnail_count(), 10);

        assert!(gallery.set_window_visible(false));
        assert_eq!(gallery.thumbnail_count(), MAX_COLD_THUMBS);
        assert!(gallery.thumbnails.is_empty());
        assert_eq!(
            gallery.selected_ids(),
            [5],
            "la selección sobrevive al recorte en frío"
        );
        assert_eq!(gallery.target_id(), Some(5));
        assert!(
            !gallery.set_window_visible(false),
            "ocultar dos veces es no-op"
        );

        assert!(gallery.set_window_visible(true));
        assert!(
            gallery.sync_thumbnails(1.0),
            "mostrarse vuelve a pedir miniaturas"
        );
        assert_eq!(
            gallery.thumbnail_count(),
            3,
            "solo visibles (1, 2) y la seleccionada (5)"
        );
        for id in [1, 2, 5] {
            assert!(gallery.thumbnails.contains_key(&id), "falta {id}");
        }
        assert_eq!(gallery.selected_ids(), [5]);
    }

    #[test]
    fn visibility_and_sync_are_noops_when_nothing_changed() {
        let mut gallery = Gallery::with_items(|_, _| {}, items());
        assert!(!gallery.set_window_visible(true), "ya está visible");
        gallery.sync_thumbnails(1.0);
        assert!(!gallery.sync_thumbnails(1.0));
        assert!(gallery.set_window_visible(false));
        assert!(!gallery.set_window_visible(false));
        assert!(!gallery.sync_thumbnails(1.0), "oculta y ya recortada");
        assert!(gallery.set_window_visible(true));
        assert!(!gallery.set_window_visible(true));
    }

    #[test]
    fn poll_trims_the_cache_when_the_window_hides_and_rebuilds_it_when_shown() {
        let mut gallery = Gallery::with_items(|_, _| {}, many_items(20));
        gallery.sync_thumbnails(1.0);
        gallery.set_thumbnail_visible(3, true);
        let mut runtime = Runtime::new(gallery, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.poll = Some(poll);
        runtime.frame(0.0);
        assert!(runtime.state.thumbnail_count() > 0);

        runtime.set_live_visible(false);
        runtime.frame(1.0 / 60.0);
        assert_eq!(runtime.state.thumbnail_count(), MAX_COLD_THUMBS);

        runtime.set_live_visible(true);
        runtime.frame(2.0 / 60.0);
        assert!(runtime.state.thumbnail_count() > 0);
    }

    #[test]
    fn reordering_keeps_thumbnail_identity_and_paths() {
        let mut gallery = Gallery::with_items(|_, _| {}, items());
        let original = gallery.items.clone();
        gallery.sync_thumbnails(1.0);
        let before = gallery
            .thumbnails
            .iter()
            .map(|(id, thumbnail)| (*id, thumbnail.image.id()))
            .collect::<Vec<_>>();
        let mut reordered = original.clone();
        apply_move(&mut reordered, &[2], Direction::After);
        gallery.set_items(reordered);
        let after = gallery
            .thumbnails
            .iter()
            .map(|(id, thumbnail)| (*id, thumbnail.image.id()))
            .collect::<Vec<_>>();
        let mut before_sorted = before;
        let mut after_sorted = after;
        before_sorted.sort_by_key(|(id, _)| *id);
        after_sorted.sort_by_key(|(id, _)| *id);
        assert_eq!(before_sorted, after_sorted);
        let by_id = |items: &[Item]| {
            let mut pairs = items
                .iter()
                .map(|item| (item.id, item.path.clone()))
                .collect::<Vec<_>>();
            pairs.sort_by_key(|(id, _)| *id);
            pairs
        };
        assert_eq!(by_id(&original), by_id(&gallery.items));
    }

    /// La versión anterior de `wanted_ids`: puntuar todo, ordenar y cortar.
    fn wanted_ids_reference(gallery: &Gallery) -> BTreeSet<u64> {
        let limit = gallery.cache_limit();
        if limit == 0 {
            return BTreeSet::new();
        }
        if gallery.visible.is_empty() && gallery.selected.is_empty() {
            return gallery
                .items
                .iter()
                .take(limit)
                .map(|item| item.id)
                .collect();
        }
        let mut ranked = gallery
            .items
            .iter()
            .filter_map(|item| {
                let priority = gallery.cache_priority(item.id);
                (priority > 0 || gallery.thumbnails.contains_key(&item.id)).then_some((
                    priority,
                    gallery.used.get(&item.id).copied().unwrap_or(0),
                    item.id,
                ))
            })
            .collect::<Vec<_>>();
        ranked.sort_by_key(|(priority, used, id)| {
            (std::cmp::Reverse(*priority), std::cmp::Reverse(*used), *id)
        });
        ranked
            .into_iter()
            .take(limit)
            .map(|(_, _, id)| id)
            .collect()
    }

    #[test]
    fn wanted_ids_selects_the_same_top_as_a_full_sort() {
        let mut gallery = Gallery::with_items(|_, _| {}, many_items(500));
        fill_cache(&mut gallery, 80);
        gallery.select_all();
        for id in (1..=500).step_by(3) {
            gallery.visible.insert(id);
        }
        // Recencias repetidas a propósito para ejercitar los desempates.
        for id in 1..=80 {
            gallery.used.insert(id, (id * 7) % 13);
        }
        assert_eq!(gallery.wanted_ids(), wanted_ids_reference(&gallery));
        assert_eq!(gallery.wanted_ids().len(), MAX_CACHED_THUMBS);

        // Menos candidatos que hueco: no se descarta ninguno.
        gallery.visible.clear();
        gallery.selected.clear();
        gallery.selected.insert(499);
        assert_eq!(gallery.wanted_ids(), wanted_ids_reference(&gallery));
    }

    #[test]
    fn hidden_set_items_skips_reconciliation_until_shown_again() {
        let mut gallery = Gallery::with_items(|_, _| {}, many_items(200));
        gallery.select_all();
        gallery.set_window_visible(false);
        gallery.set_items(many_items(100));
        assert_eq!(gallery.selected.len(), 200, "se aplaza, no se pierde");
        assert!(gallery.prune_pending);
        assert!(gallery.is_selected(50));
        assert!(
            !gallery.is_selected(150),
            "un id fuera del lote no se pinta seleccionado"
        );
        gallery.set_window_visible(true);
        gallery.sync_thumbnails(1.0);
        assert_eq!(gallery.selected.len(), 100);
        assert!(!gallery.prune_pending);
        assert_eq!(
            gallery.thumbnail_count(),
            MAX_CACHED_THUMBS,
            "al mostrarse se repuebla la caché"
        );
    }

    #[test]
    fn identical_set_items_keeps_the_generation_and_thumbnails() {
        let mut gallery = Gallery::with_items(|_, _| {}, items());
        gallery.sync_thumbnails(1.0);
        let generation = gallery.items_generation;
        let synced = gallery.synced;
        let image = gallery
            .thumbnails
            .get(&1)
            .map(|thumbnail| thumbnail.image.id());
        assert!(!gallery.set_items(gallery.items.clone()));
        assert_eq!(gallery.items_generation, generation);
        assert_eq!(gallery.synced, synced);
        assert_eq!(
            gallery
                .thumbnails
                .get(&1)
                .map(|thumbnail| thumbnail.image.id()),
            image
        );
    }
}
