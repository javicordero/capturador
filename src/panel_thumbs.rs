//! Caché de miniaturas de la tira del panel principal.
//!
//! Este módulo no conoce la GUI ni el lote: solo mantiene, por `id` estable, un
//! [`rune::Image`] ya solicitado a [`rune::ImageCache::file_scaled`]. La vista
//! pide el handle con [`Thumbs::get`] y lo dibuja con `El::pixels_fit`; clonar un
//! `Image` es barato (handle compartido con los píxeles y la entrada de caché),
//! así que el panel puede clonarlo en cada frame sin volver a decodificar.
//!
//! # Sin E/S ni decodificación en el hilo de UI
//!
//! [`Thumbs::sync`] solo compara claves `(id, ruta, escala efectiva)`; el
//! trabajo real lo hacen los workers de Rune. `file_scaled` lee el archivo y
//! reduce la resolución **antes** de generar mipmaps, en un hilo de decodificación;
//! ni `sync` ni la vista abren el PNG. Esto es el mismo contrato que usa
//! `src/gallery.rs`: `sync` nunca bloquea en disco ni en el decodificador.
//!
//! # Fallos de decodificación
//!
//! Un PNG corrupto, ausente o ilegible no rompe el lote: `sync` devuelve igualmente
//! un handle y el error queda disponible con `Image::error()` / `Image::wait()`.
//! La vista muestra **“No disponible”** para esa tarjeta y sigue dibujando el
//! resto; un `sync` posterior con las mismas claves no reintenta la decodificación
//! (hay que cambiar la ruta, quitar el `id` o reconstruir con [`Thumbs::connect`]).
//!
//! # Integración
//!
//! Registrar `mod panel_thumbs;`, crear `Thumbs::new()` con el estado del panel,
//! llamar `Thumbs::connect` desde el `setup` de Rune con el `Waker` de la app y
//! llamar `sync` cuando cambie el orden/rutas del lote o `window.scale_factor()`.
//! Reordenar la tira no recrea ningún handle: las entradas se indexan por `id`,
//! no por posición.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "caché de miniaturas ejercitada por las pruebas; el panel usa un subconjunto"
    )
)]
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
};

use rune::{Image, ImageCache, Waker};

use crate::image_budget::{Usage, UseMark, unique_bytes};

/// Lado lógico disponible para cada miniatura, en puntos.
///
/// El panel pide `file_scaled(path, THUMB_EDGE_PT, scale)`, así que el raster
/// máximo es `THUMB_EDGE_PT * scale` píxeles. Con la escala saneada (1–3) nunca
/// supera los 336 px de lado, muy por debajo del límite de Rune.
pub const THUMB_EDGE_PT: f32 = 112.0;

/// Presupuesto de miniaturas con el panel **oculto**: en frío no se retiene
/// ninguna. Al volver a mostrarse, `sync_thumbs` las pide otra vez.
pub const COLD_BUDGET: usize = 0;

/// Presupuesto de bytes del raster RGBA8 retenido con el panel visible.
///
/// Es un tope duro **además** del número de entradas: a escala 3 una miniatura
/// cuadrada ocupa 336² × 4 = 451 584 B y las 8 entradas que el panel pide como
/// mucho suman 3,4 MiB. Un presupuesto de 8 MiB (el propuesto en PERF-A1)
/// jamás se alcanzaría con ese tope; 3 MiB sí recorta el peor caso y sigue
/// dejando sitio de sobra para las 5 miniaturas que la tira dibuja.
pub const MAX_CACHED_BYTES: usize = 3 * 1024 * 1024;

/// Entradas mínimas que el recorte por bytes respeta: las que la tira puede
/// dibujar a la vez (`panel_view` toma las 5 primeras). Si el presupuesto no
/// alcanzara para ellas se supera a propósito antes que dejar huecos visibles.
const MIN_WARM_ENTRIES: usize = 5;

/// Escala mínima aceptada: nunca se piden miniaturas por debajo de 1 px/pt.
const MIN_SCALE: f32 = 1.0;
/// Escala máxima aceptada: acota el raster pedido a `THUMB_EDGE_PT * 3` px.
const MAX_SCALE: f32 = 3.0;

/// Caché de miniaturas del panel, indexada por `id` estable del lote.
///
/// No guarda el orden visible ni la selección: eso es estado del panel. Solo
/// conserva la ruta y la escala efectiva con las que se pidió cada `Image`,
/// para poder reutilizarlo o descartarlo en el siguiente `sync`.
pub struct Thumbs {
    cache: ImageCache,
    entries: HashMap<u64, Thumbnail>,
    /// Ids en orden de la última reconciliación (los primeros son los que la
    /// tira enseña primero). Lo usa [`Self::trim`] para recortar en frío sin
    /// quedarse con una entrada arbitraria.
    order: VecDeque<u64>,
    /// Panel oculto: no se retiene ni se pide nada hasta [`Self::warm`]. Evita
    /// que un `sync` disparado por un evento del lote repueble la caché
    /// mientras no hay nada que dibujar.
    cold: bool,
    scale: f32,
    /// Tope de bytes retenidos. Es `MAX_CACHED_BYTES` en producción; las
    /// pruebas lo bajan con [`Self::set_limit_bytes`] para ejercitar el
    /// desalojo sin decodificar imágenes enormes.
    limit_bytes: usize,
    /// Reloj de uso compartido por las entradas: el desalojo por bytes elige
    /// la menos recientemente usada.
    usage: Usage,
}

struct Thumbnail {
    path: PathBuf,
    scale: f32,
    image: Image,
    /// Última vez que se usó esta entrada (vista o reconciliación).
    last_used: UseMark,
}

impl Default for Thumbs {
    fn default() -> Self {
        Self::new()
    }
}

impl Thumbs {
    /// Caché vacía con un waker nulo. Llamar [`Self::connect`] en el `setup` de
    /// Rune para que las decodificaciones despierten la app; sin él, las
    /// miniaturas se decodifican igual pero la ventana no se repinta sola.
    pub fn new() -> Self {
        Self {
            cache: ImageCache::new(std::sync::Arc::new(|| {})),
            entries: HashMap::new(),
            order: VecDeque::new(),
            cold: false,
            scale: 1.0,
            limit_bytes: MAX_CACHED_BYTES,
            usage: Usage::default(),
        }
    }

    /// Reconstruye la caché con el `Waker` de la app, igual que
    /// `Gallery::connect_waker`.
    ///
    /// Los handles de la caché anterior dejan de estar rastreados: las entradas
    /// retenidas reciben un `Image` nuevo (misma ruta y escala) y las copias que
    /// la vista aún tenga son handles válidos pero ya no se actualizan desde
    /// aquí. No se pierde ningún archivo ni se toca el lote.
    pub fn connect(&mut self, waker: Waker) {
        self.cache = ImageCache::new(waker);
        let cache = &self.cache;
        for entry in self.entries.values_mut() {
            entry.image = cache.file_scaled(&entry.path, THUMB_EDGE_PT, entry.scale);
        }
        self.evict_bytes();
    }

    /// Reconcilia la caché con los pares `(id, ruta)` recibidos.
    ///
    /// Conserva sin volver a pedir nada las entradas cuyo `id`, ruta y escala
    /// efectiva no cambian (la identidad de `Image` se reutiliza, también tras
    /// reordenar), descarta los `id` ausentes y solicita una decodificación
    /// escalada solo para las entradas nuevas o modificadas. Los `id`
    /// repetidos se colapsan; gana la última ruta.
    ///
    /// `scale` se sanea: no finita (incluido `NaN`) → `1.0`, y se acota a
    /// `1.0..=3.0`. Devuelve `true` si cambió alguna entrada de la caché, es
    /// decir, si hay algo que repintar; un `sync` idempotente devuelve `false`.
    pub fn sync(&mut self, items: impl IntoIterator<Item = (u64, PathBuf)>, scale: f32) -> bool {
        let scale = sanitize_scale(scale);
        self.scale = scale;
        if self.cold {
            // En frío no hay nada que dibujar: soltar lo que quedara y no
            // programar decodificaciones. `warm` reactiva al mostrarse.
            let changed = !self.entries.is_empty();
            if changed {
                self.entries.clear();
                self.order.clear();
            }
            return changed;
        }

        let mut wanted = HashMap::new();
        let mut order = VecDeque::new();
        for (id, path) in items {
            // Un id repetido es un error del llamador: no dupliques trabajo,
            // quédate con la última ruta y deja que la reconciliación decida.
            if wanted.insert(id, path).is_none() {
                order.push_back(id);
            }
        }

        // Nada cambió (mismos ids, rutas, escala y orden): no se vuelve a
        // tocar la caché de Rune; solo se reaplica el presupuesto por si una
        // decodificación terminó desde el último sync.
        if order == self.order
            && order.iter().enumerate().all(|(index, id)| {
                match self.entries.get(id) {
                    Some(entry) => {
                        let path = &wanted[id];
                        entry.path == *path && entry.scale.to_bits() == scale.to_bits()
                    }
                    // Las de la cola pueden faltar porque el presupuesto ya
                    // las desalojó: volver a pedirlas sería decodificar dos
                    // veces lo mismo en la misma ventana.
                    None => index >= MIN_WARM_ENTRIES,
                }
            })
        {
            self.evict_bytes();
            return false;
        }

        let mut old = std::mem::take(&mut self.entries);
        let mut next = HashMap::with_capacity(wanted.len().max(old.len()));
        let mut changed = wanted.len() != old.len();
        // Una sola petición por clave de decodificación (ruta + escala): Rune
        // deduplica por contenido, y así el mapa no guarda dos handles de lo
        // mismo ni lo cuenta dos veces.
        let mut requested: HashMap<(PathBuf, u32), Image> = HashMap::new();

        for id in order.iter().copied() {
            let path = wanted
                .remove(&id)
                .expect("order y wanted salen del mismo recorrido");
            let tick = self.usage.touch();
            let key = (path.clone(), scale.to_bits());
            if let Some(image) = requested.get(&key) {
                let entry = Thumbnail {
                    path,
                    scale,
                    image: image.clone(),
                    last_used: UseMark::default(),
                };
                entry.last_used.set(tick);
                next.insert(id, entry);
                continue;
            }
            let reused = match old.remove(&id) {
                Some(entry) if entry.path == path && entry.scale.to_bits() == scale.to_bits() => {
                    Some(entry)
                }
                _ => None,
            };
            let entry = match reused {
                Some(entry) => entry,
                None => {
                    changed = true;
                    // Solo se programa la decodificación; Rune lee y reduce
                    // en sus workers. Aquí no hay E/S.
                    let image = self.cache.file_scaled(&path, THUMB_EDGE_PT, scale);
                    Thumbnail {
                        path,
                        scale,
                        image,
                        last_used: UseMark::default(),
                    }
                }
            };
            entry.last_used.set(tick);
            requested.insert(key, entry.image.clone());
            next.insert(id, entry);
        }

        // Lo que quedó en `old` son ids que ya no están en la tira.
        changed |= !old.is_empty();
        self.entries = next;
        self.order = order;
        self.evict_bytes();
        changed
    }

    /// Bytes del raster base RGBA8 retenidos, contando una vez cada
    /// decodificación compartida. Las pendientes o fallidas cuentan 0.
    pub fn bytes(&self) -> usize {
        unique_bytes(self.entries.values().map(|entry| &entry.image))
    }

    /// Tope de bytes vigente.
    pub fn budget_bytes(&self) -> usize {
        self.limit_bytes
    }

    /// Solo pruebas: baja el tope para ejercitar el desalojo por bytes sin
    /// decodificar imágenes enormes.
    #[cfg(test)]
    fn set_limit_bytes(&mut self, limit: usize) {
        self.limit_bytes = limit;
    }

    /// Desaloja de la tira mientras se pase del presupuesto de bytes, de la
    /// menos recientemente usada a la más reciente. Nunca baja de
    /// `MIN_WARM_ENTRIES`: las primeras de la tira son las que la vista dibuja,
    /// y dejarlas sin miniatura cambiaría la UI. Devuelve cuántas entradas se
    /// soltaron.
    fn evict_bytes(&mut self) -> usize {
        // Posición de cada id en la tira: las primeras `MIN_WARM_ENTRIES` están
        // protegidas y, a igualdad de marca de uso, se desaloja la más lejana.
        let positions = self
            .order
            .iter()
            .enumerate()
            .map(|(index, id)| (*id, index))
            .collect::<HashMap<_, _>>();
        let mut removed = 0;
        while self.bytes() > self.limit_bytes && self.entries.len() > MIN_WARM_ENTRIES {
            let victim = self
                .entries
                .iter()
                .filter(|(id, _)| {
                    positions
                        .get(id)
                        .is_none_or(|index| *index >= MIN_WARM_ENTRIES)
                })
                .min_by_key(|(id, entry)| {
                    (
                        entry.last_used.get(),
                        std::cmp::Reverse(positions.get(id).copied().unwrap_or(usize::MAX)),
                    )
                })
                .map(|(id, _)| *id);
            let Some(id) = victim else { break };
            self.entries.remove(&id);
            removed += 1;
        }
        removed
    }

    /// Recorta la caché a `budget` entradas (0 = vaciarla), conservando las
    /// primeras de la tira. Devuelve cuántas entradas se soltaron.
    ///
    /// Es el presupuesto **en frío**: con el panel oculto no hay nada que
    /// dibujar, así que retener RGBA decodificado solo desperdicia memoria. La
    /// próxima reconciliación visible vuelve a pedirlas bajo demanda.
    pub fn trim(&mut self, budget: usize) -> usize {
        self.cold = true;
        let mut removed = 0;
        while self.entries.len() > budget {
            let Some(id) = self.order.pop_back() else {
                // Sin orden conocido (no debería pasar tras `sync`): suelta
                // cualquier entrada para que el presupuesto se cumpla igual.
                let Some(id) = self.entries.keys().copied().next() else {
                    break;
                };
                self.entries.remove(&id);
                removed += 1;
                continue;
            };
            if self.entries.remove(&id).is_some() {
                removed += 1;
            }
        }
        if removed > 0 {
            // Devolver también la capacidad de los mapas: en frío no se
            // retiene nada. La caché interna de Rune suelta sus entradas
            // muertas en la siguiente inserción; no se puede forzar desde aquí.
            self.entries.shrink_to_fit();
            self.order.retain(|id| self.entries.contains_key(id));
            self.order.shrink_to_fit();
        }
        removed
    }

    /// Vuelve a modo visible: el siguiente `sync` pide las miniaturas otra vez
    /// tras el recorte en frío.
    pub fn warm(&mut self) {
        self.cold = false;
    }

    /// `true` si la caché está en frío (panel oculto).
    pub fn is_cold(&self) -> bool {
        self.cold
    }

    /// Handle compartido de la miniatura de `id`, o `None` si no está en la
    /// última reconciliación. Clonarlo para la vista es barato.
    pub fn get(&self, id: u64) -> Option<&Image> {
        let entry = self.entries.get(&id)?;
        entry.last_used.set(self.usage.touch());
        Some(&entry.image)
    }

    /// Número de miniaturas retenidas (incluidas las que aún se están
    /// decodificando o fallaron).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// `true` si no hay ninguna miniatura retenida.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Escala efectiva de la última reconciliación, ya saneada.
    pub fn scale(&self) -> f32 {
        self.scale
    }
}

/// `NaN`, infinitos y valores no positivos se tratan como `1.0` (escala de
/// referencia); el resto se acota a `1.0..=3.0` para no pedir rasters enormes.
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
    use image::{ExtendedColorType, ImageEncoder};
    use std::path::Path;

    /// PNG sintético RGBA de color plano; devuelve su ruta.
    fn write_png(name: &str, width: u32, height: u32, rgba: [u8; 4]) -> PathBuf {
        let directory = std::env::temp_dir().join("opencode");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join(format!("panel-thumbs-{}-{name}.png", std::process::id()));
        let mut pixels = vec![0_u8; (width * height * 4) as usize];
        for px in pixels.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&rgba);
        }
        let file = std::fs::File::create(&path).unwrap();
        image::codecs::png::PngEncoder::new(file)
            .write_image(&pixels, width, height, ExtendedColorType::Rgba8)
            .unwrap();
        path
    }

    fn cleanup(path: &Path) {
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn empty_cache_reports_nothing_and_sync_without_items_is_a_noop() {
        let mut thumbs = Thumbs::new();
        assert!(thumbs.is_empty());
        assert_eq!(thumbs.len(), 0);
        assert!(thumbs.get(7).is_none());
        assert!(!thumbs.sync(Vec::new(), 1.0));
        assert!(thumbs.is_empty());
        assert!(thumbs.get(7).is_none());
    }

    #[test]
    fn order_only_changes_reuse_image_identity_and_report_no_change() {
        let first = write_png("order-a", 8, 8, [10, 20, 30, 255]);
        let second = write_png("order-b", 8, 8, [40, 50, 60, 255]);

        let mut thumbs = Thumbs::new();
        assert!(thumbs.sync(vec![(1, first.clone()), (2, second.clone())], 1.0));
        assert_eq!(thumbs.len(), 2);
        let before = [
            (1, thumbs.get(1).unwrap().id()),
            (2, thumbs.get(2).unwrap().id()),
        ];

        // Misma tira en otro orden: no se recrea nada ni se vuelve a decodificar.
        assert!(!thumbs.sync(vec![(2, second.clone()), (1, first.clone())], 1.0));
        assert_eq!(
            [
                (1, thumbs.get(1).unwrap().id()),
                (2, thumbs.get(2).unwrap().id()),
            ],
            before,
            "la identidad de Image se conserva al reordenar"
        );
        assert_eq!(thumbs.len(), 2);

        cleanup(&first);
        cleanup(&second);
    }

    #[test]
    fn changed_path_recreates_handle_and_missing_ids_are_dropped() {
        let first = write_png("path-a", 8, 8, [1, 2, 3, 255]);
        let second = write_png("path-b", 8, 8, [4, 5, 6, 255]);

        let mut thumbs = Thumbs::new();
        assert!(thumbs.sync(vec![(5, first.clone())], 1.0));
        let original = thumbs.get(5).unwrap().id();

        // Mismo id, ruta distinta: entrada nueva, handle nuevo.
        assert!(thumbs.sync(vec![(5, second.clone())], 1.0));
        assert_ne!(thumbs.get(5).unwrap().id(), original);
        assert_eq!(thumbs.get(5).unwrap().wait().unwrap(), [8, 8]);

        // Quitar el id limpia la entrada; `get` deja de devolver handle.
        assert!(thumbs.sync(Vec::new(), 1.0));
        assert!(thumbs.get(5).is_none());
        assert!(thumbs.is_empty());

        cleanup(&first);
        cleanup(&second);
    }

    #[test]
    fn scale_is_sanitized_bounded_and_only_rebuilds_when_effective_value_changes() {
        assert!((96.0..=112.0).contains(&THUMB_EDGE_PT));
        assert_eq!(sanitize_scale(f32::NAN), 1.0);
        assert_eq!(sanitize_scale(f32::INFINITY), 1.0);
        assert_eq!(sanitize_scale(f32::NEG_INFINITY), 1.0);
        assert_eq!(sanitize_scale(0.0), 1.0);
        assert_eq!(sanitize_scale(-2.0), 1.0);
        assert_eq!(sanitize_scale(0.5), 1.0);
        assert_eq!(sanitize_scale(99.0), 3.0);
        assert_eq!(sanitize_scale(2.0), 2.0);

        let path = write_png("scale", 512, 256, [200, 120, 40, 255]);
        let mut thumbs = Thumbs::new();
        assert!(thumbs.sync(vec![(1, path.clone())], f32::NAN));
        assert_eq!(thumbs.scale(), 1.0, "NaN se sanea a 1");
        let at_one = thumbs.get(1).unwrap().id();
        assert_eq!(
            thumbs.get(1).unwrap().wait().unwrap(),
            [112, 56],
            "512x256 se reduce a 112 pt de lado mayor"
        );

        // NaN y 1.0 son la misma escala efectiva: no se vuelve a pedir.
        assert!(!thumbs.sync(vec![(1, path.clone())], 1.0));
        assert_eq!(thumbs.get(1).unwrap().id(), at_one);

        // 99.0 se acota a 3.0: nuevo raster, handle nuevo.
        assert!(thumbs.sync(vec![(1, path.clone())], 99.0));
        assert_eq!(thumbs.get(1).unwrap().wait().unwrap(), [336, 168]);
        assert_eq!(thumbs.scale(), 3.0);

        // Valores inválidos vuelven a 1.0 y otra vez provocan un único cambio.
        assert!(thumbs.sync(vec![(1, path.clone())], 0.0));
        assert_eq!(thumbs.scale(), 1.0);
        assert_eq!(thumbs.get(1).unwrap().wait().unwrap(), [112, 56]);
        assert!(!thumbs.sync(vec![(1, path.clone())], 1.0));

        cleanup(&path);
    }

    #[test]
    fn large_png_is_decoded_downscaled_not_full_size() {
        let path = write_png("large", 1024, 512, [90, 90, 90, 255]);
        let mut thumbs = Thumbs::new();
        // Sin esperar: el handle existe ya y el trabajo está en un worker.
        assert!(thumbs.sync(vec![(3, path.clone())], 2.0));
        let image = thumbs.get(3).expect("handle disponible al instante");
        let [width, height] = image.wait().unwrap();
        assert_eq!([width, height], [224, 112]);
        assert!(
            width < 1024 && height < 512,
            "no se decodifica a tamaño completo"
        );
        assert!(image.error().is_none());

        // Repetir el mismo sync no crea trabajo nuevo.
        let id = image.id();
        assert!(!thumbs.sync(vec![(3, path.clone())], 2.0));
        assert_eq!(thumbs.get(3).unwrap().id(), id);

        cleanup(&path);
    }

    #[test]
    fn decode_failure_is_reported_per_id_and_does_not_break_the_batch() {
        let good = write_png("good", 16, 16, [0, 200, 0, 255]);
        let missing = std::env::temp_dir()
            .join("opencode")
            .join("panel-thumbs-definitely-missing-ñ-图片.png");
        cleanup(&missing);

        let mut thumbs = Thumbs::new();
        assert!(thumbs.sync(vec![(1, good.clone()), (2, missing.clone())], 1.0));
        assert_eq!(thumbs.len(), 2, "el lote conserva sus ids");
        assert_eq!(thumbs.get(1).unwrap().wait().unwrap(), [16, 16]);

        // El fallo se expone en su propio handle; la vista lo pinta como
        // “No disponible” sin deshacer el resto del lote.
        let broken = thumbs.get(2).expect("el id fallido sigue teniendo handle");
        let error = broken.wait().unwrap_err();
        assert!(!error.to_string().is_empty());
        assert!(broken.error().is_some());
        assert_eq!(thumbs.get(1).unwrap().error(), None);

        // Un sync idéntico no reintenta la decodificación rota.
        let broken_id = broken.id();
        assert!(!thumbs.sync(vec![(1, good.clone()), (2, missing.clone())], 1.0));
        assert_eq!(thumbs.get(2).unwrap().id(), broken_id);

        cleanup(&good);
    }

    /// El presupuesto en frío recorta por el orden de la tira: conserva las
    /// primeras y suelta el resto, y un `sync` posterior las vuelve a pedir.
    #[test]
    fn trim_keeps_the_first_ids_and_releases_the_rest() {
        let first = write_png("trim-first", 8, 8, [1, 2, 3, 255]);
        let second = write_png("trim-second", 8, 8, [4, 5, 6, 255]);
        let third = write_png("trim-third", 8, 8, [7, 8, 9, 255]);
        let mut thumbs = Thumbs::new();
        assert!(thumbs.sync(
            vec![(1, first.clone()), (2, second.clone()), (3, third.clone())],
            1.0
        ));

        assert_eq!(thumbs.trim(2), 1, "solo sobraba la tercera");
        assert_eq!(thumbs.len(), 2);
        assert!(thumbs.get(1).is_some(), "conserva las primeras de la tira");
        assert!(thumbs.get(2).is_some());
        assert!(thumbs.get(3).is_none(), "suelta la última");

        assert_eq!(thumbs.trim(0), 2, "el presupuesto en frío es vaciarla");
        assert!(thumbs.is_empty());
        assert_eq!(thumbs.trim(0), 0, "recortar de nuevo no hace nada");

        // En frío, un sync disparado por un evento del lote no repuebla.
        assert!(!thumbs.sync(vec![(2, second.clone()), (1, first.clone())], 1.0));
        assert!(thumbs.is_empty(), "oculto no vuelve a pedir miniaturas");
        assert!(thumbs.is_cold());

        // Mostrar el panel otra vez re-sincroniza y vuelve a decodificar.
        thumbs.warm();
        assert!(!thumbs.is_cold());
        assert!(thumbs.sync(vec![(2, second.clone()), (1, first.clone())], 1.0));
        assert_eq!(thumbs.len(), 2);
        assert_eq!(thumbs.get(1).unwrap().wait().unwrap(), [8, 8]);

        for path in [&first, &second, &third] {
            cleanup(path);
        }
    }

    #[test]
    fn connect_rebuilds_the_cache_and_requeues_retained_entries() {
        let path = write_png("connect", 8, 8, [9, 9, 9, 255]);
        let mut thumbs = Thumbs::new();
        assert!(thumbs.sync(vec![(4, path.clone())], 1.5));
        assert_eq!(thumbs.get(4).unwrap().wait().unwrap(), [8, 8]);
        // `Image::id()` es la clave de contenido de Rune (ruta + tamaño pedido),
        // no la identidad del handle: se conserva al reconstruir la caché.
        let key = thumbs.get(4).unwrap().id();

        // Reemplaza el archivo manteniendo ruta y tamaño pedido, para que la
        // única forma de ver las dimensiones nuevas sea una decodificación
        // nueva en la caché reconstruida.
        let replaced = write_png("connect", 16, 8, [9, 9, 9, 255]);
        assert_eq!(replaced, path);

        thumbs.connect(std::sync::Arc::new(|| {}));

        assert_eq!(thumbs.len(), 1);
        assert_eq!(thumbs.get(4).unwrap().id(), key);
        assert_eq!(
            thumbs.get(4).unwrap().wait().unwrap(),
            [16, 8],
            "connect vuelve a pedir las entradas retenidas a la caché nueva"
        );
        // La reconciliación posterior con las mismas claves ya es idempotente.
        assert!(!thumbs.sync(vec![(4, path.clone())], 1.5));

        cleanup(&path);
    }

    /// La contabilidad usa el raster real ya decodificado (`w*h*4`) y no
    /// cuenta dos veces un handle compartido por la misma ruta.
    #[test]
    fn byte_accounting_counts_each_decoded_raster_once() {
        let path = write_png("bytes", 100, 50, [10, 10, 10, 255]);
        let mut thumbs = Thumbs::new();
        assert_eq!(thumbs.bytes(), 0);
        assert!(thumbs.sync(vec![(1, path.clone()), (2, path.clone())], 1.0));
        // El trabajador puede haber terminado incluso antes de volver de sync.
        let raster_bytes = 100 * 50 * 4;
        let bytes = thumbs.bytes();
        assert!(bytes == 0 || bytes == raster_bytes, "bytes: {bytes}");
        thumbs.get(1).unwrap().wait().unwrap();
        thumbs.get(2).unwrap().wait().unwrap();
        assert_eq!(
            thumbs.get(1).unwrap().id(),
            thumbs.get(2).unwrap().id(),
            "la misma ruta y escala comparte una sola decodificación"
        );
        // Un sync idéntico solo reaplica la contabilidad.
        assert!(!thumbs.sync(vec![(1, path.clone()), (2, path.clone())], 1.0));
        assert_eq!(thumbs.bytes(), raster_bytes, "w*h*4 una sola vez");

        cleanup(&path);
    }

    /// El presupuesto en bytes desaloja la cola de la tira (nunca las que la
    /// vista dibuja) y no vuelve a pedir lo desalojado con los mismos ítems.
    #[test]
    fn byte_budget_evicts_the_tail_but_keeps_the_visible_strip() {
        let paths = (0..8)
            .map(|index| write_png(&format!("budget-{index}"), 100, 100, [index as u8; 4]))
            .collect::<Vec<_>>();
        let items = paths
            .iter()
            .enumerate()
            .map(|(index, path)| (index as u64 + 1, path.clone()))
            .collect::<Vec<_>>();

        let mut thumbs = Thumbs::new();
        assert!(thumbs.sync(items.clone(), 1.0));
        for id in 1..=8 {
            thumbs.get(id).unwrap().wait().unwrap();
        }
        // 8 × 100×100×4 = 320 000 B; el tope deja sitio a 5 y medio.
        let per_entry = 100 * 100 * 4;
        thumbs.set_limit_bytes(per_entry * 5 + per_entry / 2);
        assert_eq!(thumbs.budget_bytes(), per_entry * 5 + per_entry / 2);
        assert!(!thumbs.sync(items.clone(), 1.0), "nada visible cambió");
        assert_eq!(thumbs.len(), 5, "se recorta hasta el mínimo visible");
        assert_eq!(thumbs.bytes(), per_entry * 5);
        for id in 1..=5 {
            assert!(thumbs.get(id).is_some(), "la tira dibuja {id}");
        }
        for id in 6..=8 {
            assert!(thumbs.get(id).is_none(), "la cola {id} se desaloja");
        }

        // Con el tope por debajo de lo visible se supera a propósito antes
        // que dejar huecos en la tira, y no se re-decodifica lo desalojado.
        thumbs.set_limit_bytes(0);
        assert!(!thumbs.sync(items.clone(), 1.0));
        assert_eq!(thumbs.len(), 5, "nunca se deja la tira con huecos");
        for id in 6..=8 {
            assert!(
                thumbs.get(id).is_none(),
                "el id {id} desalojado no se vuelve a pedir"
            );
        }

        for path in &paths {
            cleanup(path);
        }
    }

    /// El desalojo por bytes es LRU entre las entradas que la tira no dibuja:
    /// la usada más recientemente sobrevive a las que llevan más tiempo sin
    /// tocarse, sin depender del orden del `HashMap`.
    #[test]
    fn byte_budget_evicts_the_least_recently_used_tail_entry() {
        let paths = (0..8)
            .map(|index| write_png(&format!("lru-{index}"), 100, 100, [index as u8; 4]))
            .collect::<Vec<_>>();
        let items = paths
            .iter()
            .enumerate()
            .map(|(index, path)| (index as u64 + 1, path.clone()))
            .collect::<Vec<_>>();

        let mut thumbs = Thumbs::new();
        assert!(thumbs.sync(items.clone(), 1.0));
        for id in 1..=8 {
            thumbs.get(id).unwrap().wait().unwrap();
        }
        // Uso explícito de la 6 después del resto: su marca pasa por delante.
        thumbs.get(6).unwrap();
        let per_entry = 100 * 100 * 4;
        thumbs.set_limit_bytes(per_entry * 6);
        assert!(!thumbs.sync(items.clone(), 1.0), "nada visible cambió");
        assert_eq!(thumbs.len(), 6);
        assert!(thumbs.get(6).is_some(), "la última usada no se desaloja");
        assert!(thumbs.get(7).is_none(), "la menos reciente cae primero");
        assert!(thumbs.get(8).is_none());

        for path in &paths {
            cleanup(path);
        }
    }

    /// Ocultar devuelve todos los bytes y el sync en frío no repuebla.
    #[test]
    fn trim_releases_every_byte_and_cold_sync_does_not_refill() {
        let path = write_png("trim-bytes", 64, 32, [3, 4, 5, 255]);
        let mut thumbs = Thumbs::new();
        assert!(thumbs.sync(vec![(1, path.clone())], 1.0));
        thumbs.get(1).unwrap().wait().unwrap();
        assert_eq!(thumbs.bytes(), 64 * 32 * 4);
        assert_eq!(thumbs.trim(COLD_BUDGET), 1);
        assert_eq!(thumbs.bytes(), 0);
        assert!(thumbs.is_cold());
        assert!(!thumbs.sync(vec![(1, path.clone())], 1.0));
        assert_eq!(thumbs.bytes(), 0);

        cleanup(&path);
    }
}
