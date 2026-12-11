//! Galería flotante del lote: tarjeta redondeada, rejilla 2D y acciones
//! accesibles.
//!
//! La vista no hace E/S. [`Gallery::sync_thumbnails`] reconcilia la caché de
//! miniaturas (LRU acotada a [`MAX_CACHED_THUMBS`]); la rejilla solo monta las
//! filas visibles y pide la decodificación de cada tarjeta cuando aparece
//! ([`Gallery::set_thumbnail_visible`]). Nunca se decodifica el PNG original ni
//! se lee un archivo desde `view`.
//!
//! Todo el color sale de [`crate::panel_theme`] (paletas oscura/clara,
//! [`Metrics`]) y todos los iconos de [`crate::icons`]. No se usa el tema
//! genérico de Rune. La selección y el reordenamiento usan siempre
//! [`Item::id`], nunca posiciones del vector.
//!
//! Fase B: `Action` cubre copiar imagen, copiar rutas, guardar, fijar,
//! quitar del lote, mover, cerrar y seleccionar; `ui.rs` aplica cada
//! petición sobre el lote sin que la galería haga E/S ni toque el portapapeles.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API de la galería ejercitada por las pruebas; la ventana usa un subconjunto"
    )
)]
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use rune::{
    AppSpec, Cursor, Cx, DragItem, DragOperation, El, Icon, ImageCache, Key, KeyEvent, Mods,
    ScrollSpec, SurfaceFit, TextStyle, Tx, Waker, WindowOptions, WindowsWindowOptions, col, el,
    icon, row, text,
};

use crate::{
    i18n, icons,
    panel_theme::{self, Metrics, Palette, alpha, mix},
    preferences::{Language, Theme},
};

/// Máximo borde rasterizado que se pide a Rune por miniatura, en píxeles.
pub const THUMB_MAX_PX: u32 = 224;
/// Miniaturas decodificadas a la vez; el resto se descarta por LRU.
pub const MAX_CACHED_THUMBS: usize = 48;
/// Miniaturas retenidas mientras la galería está oculta: ninguna textura en
/// frío; al mostrarse se vuelven a pedir las visibles bajo demanda.
pub const MAX_COLD_THUMBS: usize = 0;
/// Lado lógico de referencia para decodificar una miniatura.
pub const THUMB_EDGE_PT: f32 = 112.0;
/// Ancho de celda de la rejilla, en puntos.
pub const CARD_WIDTH: f32 = 168.0;
/// Alto de celda de la rejilla, en puntos.
pub const CARD_HEIGHT: f32 = 164.0;
/// Tamaño inicial de la ventana flotante, en puntos (WIN-01: cliente exacto).
///
/// Se deriva del contenido real, no se elige a ojo (REV-05): el ancho suma el
/// padding exterior, las tarjetas de la fila con sus huecos y la barra de
/// desplazamiento; el alto suma padding, cabecera, toolbar, sus huecos, la
/// tarjeta completa y el margen de la rejilla. A 610×230 el cuerpo visible
/// medía 134 pt frente a los 164 de la tarjeta, y el pie (metadatos y
/// drag-out) quedaba recortado.
pub const WINDOW_SIZE: (f32, f32) = (
    CARD_PAD * 2.0
        + CARD_WIDTH * WINDOW_COLUMNS as f32
        + GRID_GAP * (WINDOW_COLUMNS as f32 - 1.0)
        + GRID_SCROLLBAR_WIDTH,
    CARD_PAD * 2.0 + HEADER_HEIGHT + TOOLBAR_HEIGHT + SECTION_GAP * 2.0 + CARD_HEIGHT + GRID_MARGIN,
);
/// Tamaño mínimo de la ventana flotante, en puntos. La ventana no es
/// redimensionable, así que el mínimo es el tamaño derivado: cualquier medida
/// menor volvería a recortar la tarjeta.
pub const WINDOW_MIN_SIZE: (f32, f32) = WINDOW_SIZE;

const MAX_THUMB_RENDER_SCALE: f32 = THUMB_MAX_PX as f32 / THUMB_EDGE_PT;
const MIN_THUMB_RENDER_SCALE: f32 = 0.25;

const CARD_PAD: f32 = 10.0;
const HEADER_HEIGHT: f32 = 30.0;
const TOOLBAR_HEIGHT: f32 = 30.0;
const THUMB_HEIGHT: f32 = 96.0;
const GRID_GAP: f32 = 12.0;
/// Columnas de tarjeta que muestra el tamaño inicial; el ancho se deriva de ellas.
const WINDOW_COLUMNS: usize = 3;
/// Aire entre la tarjeta completa y el borde visible de la rejilla (anillo de
/// foco y margen de desplazamiento incluidos).
const GRID_MARGIN: f32 = 6.0;
/// Ancho reservado para la barra de desplazamiento vertical de la rejilla.
const GRID_SCROLLBAR_WIDTH: f32 = 12.0;
/// Hueco entre la cabecera, la toolbar y el cuerpo dentro de la tarjeta exterior.
const SECTION_GAP: f32 = 8.0;

const TYPE_TITLE: f32 = 15.0;
const TYPE_NAME: f32 = 12.5;
const TYPE_META: f32 = 10.5;
const TYPE_HINT: f32 = 10.5;

/// Un PNG local. `id` es estable mientras viva el lote; `path` no se modifica.
///
/// `created` y `dimensions` llegan del `batch::Capture` en `ui.rs` y se
/// pintan en el pie de la tarjeta. `Item::new` deja ambos desconocidos
/// (`UNIX_EPOCH` y `(0, 0)`), que el pie representa como «PNG».
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Item {
    pub id: u64,
    pub path: PathBuf,
    pub created: SystemTime,
    pub dimensions: (u32, u32),
}

impl Item {
    /// Ítem sin metadatos: solo id y ruta.
    pub fn new(id: u64, path: impl Into<PathBuf>) -> Self {
        Self {
            id,
            path: path.into(),
            created: std::time::UNIX_EPOCH,
            dimensions: (0, 0),
        }
    }

    /// Ítem con la fecha y el tamaño que ya conoce el lote.
    pub fn with_metadata(
        id: u64,
        path: impl Into<PathBuf>,
        created: SystemTime,
        dimensions: (u32, u32),
    ) -> Self {
        Self {
            id,
            path: path.into(),
            created,
            dimensions,
        }
    }
}

/// Antes / después en el orden visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    Before,
    After,
}

/// Petición explícita emitida por una acción del usuario. Los IDs van en el
/// orden visible actual; las acciones de una sola captura llevan su ID estable.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// Copiar estas capturas al portapapeles (archivos y la última como imagen).
    Copy(Vec<u64>),
    /// Copiar las rutas de estos IDs como texto Unicode, una por línea.
    CopyPaths(Vec<u64>),
    /// Guardar estas capturas: una usa diálogo de archivo, varias de carpeta.
    Save(Vec<u64>),
    /// Fijar esta captura en pantalla.
    Pin(u64),
    /// Quitar estos IDs del lote; nunca borra el PNG ni toca el portapapeles.
    Remove(Vec<u64>),
    /// Mover los IDs seleccionados una posición contigua antes/después.
    Move(Vec<u64>, Direction),
    /// Cerrar (ocultar) la galería.
    Close,
}

/// Callback `Send + Sync`; la galería nunca toca el lote ni el portapapeles.
/// Recibe el `Tx` del manejador que originó la acción, como cualquier handler
/// de Rune; `ui.rs` reencola la acción en el panel con su propio `Tx`.
pub type OnAction = Arc<dyn Fn(Action, &mut Tx) + Send + Sync + 'static>;

/// Paleta, métricas y grosor de hilo resueltos para un fotograma.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    palette: Palette,
    metrics: Metrics,
    hairline: f32,
}

impl Look {
    /// Rune ya escala puntos: las medidas no se multiplican; solo el hilo se
    /// corrige para medir un píxel físico.
    fn in_points(dark: bool, scale: f32) -> Self {
        Self {
            palette: panel_theme::palette(dark),
            metrics: Metrics::new(1.0),
            hairline: hairline_points(scale),
        }
    }
}

fn hairline_points(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        (1.0 / scale).clamp(0.25, 2.0)
    } else {
        1.0
    }
}

fn font(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

/// Estado autónomo de la galería. `items` está en orden visible.
pub struct Gallery {
    pub items: Vec<Item>,
    selected: BTreeSet<u64>,
    anchor: Option<u64>,
    thumbnails: HashMap<u64, CachedThumbnail>,
    cache: ImageCache,
    on_action: OnAction,
    thumbnail_scale: f32,
    items_generation: u64,
    synced: Option<(u64, u32)>,
    visible: BTreeSet<u64>,
    used: HashMap<u64, u64>,
    tick: u64,
    shown: bool,
    theme: Theme,
    language: Language,
}

struct CachedThumbnail {
    path: PathBuf,
    render_scale: f32,
    image: rune::Image,
}

impl Gallery {
    /// Galería vacía; el callback solo recibe [`Action`]s explícitas.
    pub fn new(on_action: impl Fn(Action, &mut Tx) + Send + Sync + 'static) -> Self {
        Self::new_shared(Arc::new(on_action))
    }

    /// Construye con un callback ya compartido.
    pub fn new_shared(on_action: OnAction) -> Self {
        Self {
            items: Vec::new(),
            selected: BTreeSet::new(),
            anchor: None,
            thumbnails: HashMap::new(),
            cache: ImageCache::new(Arc::new(|| {})),
            on_action,
            thumbnail_scale: 1.0,
            items_generation: 0,
            synced: None,
            visible: BTreeSet::new(),
            used: HashMap::new(),
            tick: 0,
            shown: true,
            theme: Theme::Dark,
            language: Language::Es,
        }
    }

    /// Construye con ítems ya en orden visible.
    pub fn with_items(
        on_action: impl Fn(Action, &mut Tx) + Send + Sync + 'static,
        items: Vec<Item>,
    ) -> Self {
        let mut gallery = Self::new(on_action);
        gallery.items = items;
        gallery.items_generation = 1;
        gallery
    }

    /// Tema de la galería; oscuro por defecto.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// Idioma de los textos de la galería; español por defecto.
    ///
    /// `ui.rs` aún no lo cablea (solo pasa el tema), así que la galería real
    /// sigue en español hasta que el anfitrión llame a este método.
    pub fn set_language(&mut self, language: Language) {
        self.language = language;
    }

    /// Idioma actual de los textos de la galería.
    pub fn language(&self) -> Language {
        self.language
    }

    /// `true` si la paleta resuelta es oscura. Misma decisión única que el
    /// resto de superficies (contenido y marco): `settings::resolve_theme_for`.
    pub fn is_dark(&self, system_dark: bool) -> bool {
        crate::settings::resolve_theme_for(self.theme, system_dark).dark()
    }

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
    pub fn set_items(&mut self, items: Vec<Item>) {
        self.items = items;
        self.items_generation = self.items_generation.wrapping_add(1);
        let ids = self
            .items
            .iter()
            .map(|item| item.id)
            .collect::<BTreeSet<_>>();
        self.visible.retain(|id| ids.contains(id));
        let scale = self.thumbnail_scale;
        self.sync_thumbnails(scale);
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

        let retained_ids = self
            .items
            .iter()
            .map(|item| item.id)
            .collect::<BTreeSet<_>>();
        let before_selection = self.selected.clone();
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
        changed |= before_selection != self.selected;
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
        ranked.sort_by_key(|(priority, used, id)| {
            (std::cmp::Reverse(*priority), std::cmp::Reverse(*used), *id)
        });
        ranked
            .into_iter()
            .take(limit)
            .map(|(_, _, id)| id)
            .collect()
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

    /// IDs seleccionados en orden visible, sin duplicados.
    pub fn selected_ids(&self) -> Vec<u64> {
        self.items
            .iter()
            .filter(|item| self.selected.contains(&item.id))
            .map(|item| item.id)
            .collect()
    }

    pub fn is_selected(&self, id: u64) -> bool {
        self.selected.contains(&id)
    }

    /// Número de miniaturas retenidas en la caché escalada.
    pub fn thumbnail_count(&self) -> usize {
        self.thumbnails.len()
    }

    pub fn select_all(&mut self) {
        self.selected = self.items.iter().map(|item| item.id).collect();
        self.anchor = self.items.first().map(|item| item.id);
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    /// Alterna un ID sin modificadores; la selección no contigua se conserva.
    pub fn toggle_item(&mut self, id: u64) {
        if !self.items.iter().any(|item| item.id == id) {
            return;
        }
        if !self.selected.remove(&id) {
            self.selected.insert(id);
        }
        self.anchor = Some(id);
    }

    /// Ctrl/Cmd alterna, Shift amplía desde el ancla y Shift+Ctrl añade el
    /// rango; una pulsación simple selecciona solo `id`.
    pub fn click_item(&mut self, id: u64, mods: Mods) {
        let Some(index) = self.items.iter().position(|item| item.id == id) else {
            return;
        };
        let toggle = mods.ctrl || mods.cmd;
        let extend = mods.shift;

        if extend {
            let anchor_id = self.anchor.unwrap_or(id);
            let anchor = self
                .items
                .iter()
                .position(|item| item.id == anchor_id)
                .unwrap_or(index);
            let lo = anchor.min(index);
            let hi = anchor.max(index);
            let range = self.items[lo..=hi].iter().map(|item| item.id);
            if toggle {
                self.selected.extend(range);
            } else {
                self.selected = range.collect();
            }
            if self.anchor.is_none() {
                self.anchor = Some(id);
            }
        } else if toggle {
            if !self.selected.remove(&id) {
                self.selected.insert(id);
            }
            self.anchor = Some(id);
        } else {
            self.selected.clear();
            self.selected.insert(id);
            self.anchor = Some(id);
        }
    }

    /// IDs que se exportarían desde `id`: la selección si lo contiene, o solo
    /// ese ítem.
    pub fn drag_ids(&self, id: u64) -> Vec<u64> {
        if !self.items.iter().any(|item| item.id == id) {
            return Vec::new();
        }
        let selected = self.selected_ids();
        if selected.contains(&id) {
            selected
        } else {
            vec![id]
        }
    }

    /// Arrastre externo de archivos reales, solo copia.
    pub fn drag_item(&self, id: u64) -> Option<DragItem> {
        let ids = self.drag_ids(id);
        if ids.is_empty() {
            return None;
        }
        let mut drag = DragItem::new().operation(DragOperation::Copy);
        for path in paths_for_ids(&self.items, &ids) {
            drag = drag.file(path);
        }
        Some(drag)
    }

    /// `true` si el movimiento cambia realmente el orden visible.
    pub fn can_move(&self, direction: Direction) -> bool {
        let ids = self.selected_ids();
        if ids.is_empty() {
            return false;
        }
        let mut reordered = self.items.clone();
        apply_move(&mut reordered, &ids, direction);
        item_ids(&reordered) != item_ids(&self.items)
    }

    /// ID de la captura enfocada o, si no hay ancla, la última seleccionada;
    /// es el objetivo de fijar desde la toolbar.
    pub fn target_id(&self) -> Option<u64> {
        if let Some(anchor) = self.anchor {
            if self.items.iter().any(|item| item.id == anchor) {
                return Some(anchor);
            }
        }
        self.selected_ids()
            .last()
            .copied()
            .or_else(|| self.items.last().map(|item| item.id))
    }

    fn contains(&self, id: u64) -> bool {
        self.items.iter().any(|item| item.id == id)
    }

    /// Emite `Copy` con la selección en orden visible; vacío no emite.
    pub fn request_copy(&self, tx: &mut Tx) {
        let ids = self.selected_ids();
        if !ids.is_empty() {
            self.emit(Action::Copy(ids), tx);
        }
    }

    /// Emite `CopyPaths` con la selección en orden visible; vacío no emite.
    pub fn request_copy_paths(&self, tx: &mut Tx) {
        let ids = self.selected_ids();
        if !ids.is_empty() {
            self.emit(Action::CopyPaths(ids), tx);
        }
    }

    /// Emite `Save` con la selección en orden visible; vacío no emite.
    pub fn request_save(&self, tx: &mut Tx) {
        let ids = self.selected_ids();
        if !ids.is_empty() {
            self.emit(Action::Save(ids), tx);
        }
    }

    /// Emite `Pin` para una captura presente en el lote.
    pub fn request_pin(&self, id: u64, tx: &mut Tx) {
        if self.contains(id) {
            self.emit(Action::Pin(id), tx);
        }
    }

    /// Emite `Remove` con la selección en orden visible; vacío no emite.
    pub fn request_remove(&self, tx: &mut Tx) {
        let ids = self.selected_ids();
        if !ids.is_empty() {
            self.emit(Action::Remove(ids), tx);
        }
    }

    /// Emite `Move` si el movimiento es posible.
    pub fn request_move(&self, direction: Direction, tx: &mut Tx) {
        if !self.can_move(direction) {
            return;
        }
        self.emit(Action::Move(self.selected_ids(), direction), tx);
    }

    /// Emite `Close`; `ui.rs` oculta la ventana sin vaciar el lote.
    pub fn request_close(&self, tx: &mut Tx) {
        self.emit(Action::Close, tx);
    }

    fn emit(&self, action: Action, tx: &mut Tx) {
        let callback = Arc::clone(&self.on_action);
        callback(action, tx);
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

impl Gallery {
    /// Ajusta la escala de decodificación de miniaturas.
    pub fn set_thumbnail_scale(&mut self, scale: f32) -> bool {
        let scale = sanitize_scale(scale);
        if scale == self.thumbnail_scale {
            return false;
        }
        self.sync_thumbnails(scale)
    }
}

/// Opciones portables de la ventana de la galería (WIN-01): opaca, sin marco,
/// siempre encima y oculta al nacer. `ui.rs` la crea con estas opciones, fija
/// el cliente exacto a [`WINDOW_SIZE`] y recorta su silueta a la curva de la
/// tarjeta (`platform::round_window`).
pub fn window_options() -> WindowOptions {
    WindowOptions {
        borderless: true,
        transparent: false,
        always_on_top: true,
        resizable: false,
        visible: false,
        min_size: Some(WINDOW_MIN_SIZE),
        ..WindowOptions::default()
    }
}

/// Opciones Win32: ventana de herramienta fuera de la barra de tareas y de
/// Alt+Tab, sin activación al pulsar, excluida de las capturas y **sin sombra
/// nativa** (`undecorated_shadow` se deja en su valor por defecto).
pub fn windows_options() -> WindowsWindowOptions {
    WindowsWindowOptions::default()
        .tool_window(true)
        .skip_taskbar(true)
        .no_activate(true)
        .exclude_from_capture(true)
}

fn demo_items(count: u32) -> Vec<Item> {
    crate::screenshots::sample_batch(count)
        .into_iter()
        .map(|capture| {
            Item::with_metadata(
                capture.id,
                capture.path,
                capture.created,
                capture.dimensions,
            )
        })
        .collect()
}

/// Spec headless para capturas y listados de escena.
pub fn spec() -> AppSpec<Gallery> {
    fn scene_batch(gallery: &mut Gallery) {
        gallery.set_items(demo_items(4));
        gallery.sync_thumbnails(1.0);
    }
    AppSpec {
        scenes: &[("lote", scene_batch)],
        setup: Some(setup),
        poll: Some(poll),
        ..AppSpec::new(
            "Capturador · Galería",
            WINDOW_SIZE,
            || {
                let mut gallery = Gallery::new(|_, _| {});
                if let Some(count) = std::env::var("CAPTURADOR_GALLERY_DEMO")
                    .ok()
                    .and_then(|value| value.parse::<u32>().ok())
                {
                    gallery.set_items(demo_items(count));
                }
                gallery
            },
            view,
        )
    }
}

/// Vista pura: no abre rutas, no prepara miniaturas ni emite acciones.
pub fn view(s: &Gallery, cx: &mut Cx<Gallery>) -> El {
    let dark = s.is_dark(cx.system_dark());
    let look = Look::in_points(dark, cx.env().scale);
    let p = look.palette;
    let m = look.metrics;
    let viewport = cx.window_size();
    let cols = grid_columns(viewport.0);
    let now = SystemTime::now();

    cx.foreground(p.text);
    cx.press_cursor(Cursor::Pointer);
    cx.focus_ring(2.0, 2.0, p.focus);
    cx.tab_into_view();

    let body = if s.items.is_empty() {
        render_empty(look)
    } else {
        render_grid(s, look, cols, now)
    };

    col()
        .key("capturador-gallery")
        .w_full()
        .h_full()
        .fill(p.window_opaque)
        .on_escape(|s: &mut Gallery, tx| {
            if s.selected_ids().is_empty() {
                tx.close_window();
            } else {
                s.clear_selection();
            }
        })
        .child(
            col()
                .key("gallery-card")
                .w_full()
                .h_full()
                .padding(m.px(CARD_PAD))
                .gap(m.px(SECTION_GAP))
                .radius(m.radius_lg())
                .fill(p.window_opaque)
                .border(look.hairline, p.border)
                .child(render_header(s, look))
                .child(render_toolbar(s, look))
                .child(body),
        )
}

fn grid_columns(viewport_width: f32) -> usize {
    let available = (viewport_width - 2.0 * CARD_PAD).max(CARD_WIDTH);
    (((available + GRID_GAP) / (CARD_WIDTH + GRID_GAP)).floor() as usize).max(1)
}

fn render_header(s: &Gallery, look: Look) -> El {
    let p = look.palette;
    let m = look.metrics;
    let total = s.items.len();
    let selected = s.selected_ids().len();
    let captures = if total == 1 {
        "1 captura".to_string()
    } else {
        format!("{total} capturas")
    };
    let counter = if selected == 1 {
        format!("{captures} · 1 seleccionada")
    } else if selected > 1 {
        format!("{captures} · {selected} seleccionadas")
    } else {
        captures
    };

    row()
        .key("gallery-header")
        .w_full()
        .h(m.px(HEADER_HEIGHT))
        .center_y()
        .gap(m.px(8.0))
        .window_drag()
        .child(icon(&icons::GRID, m.px(16.0)).color(p.text_secondary))
        .child(text("Galería").font(font(TYPE_TITLE, 600.0)).color(p.text))
        .child(
            text(counter)
                .font(font(11.5, 500.0))
                .color(p.text_secondary)
                .truncate(),
        )
        .child(rune::spacer())
        .child(
            el().key("gallery-close")
                .role("button")
                .label(i18n::tr(s.language, "gallery.close"))
                .help(i18n::tr(s.language, "gallery.close_help"))
                .size(m.px(26.0), m.px(26.0))
                .center()
                .radius(m.radius_sm())
                .fill(alpha(p.surface, 0))
                .hover_fill(p.surface_hover)
                .focusable(true)
                .on_press_tx(|_s: &mut Gallery, tx| tx.close_window())
                .child(icon(&icons::CLOSE, m.px(14.0)).color(p.text_secondary)),
        )
}

fn render_toolbar(s: &Gallery, look: Look) -> El {
    let has_selection = !s.selected_ids().is_empty();
    let target = s.target_id();
    let can_before = s.can_move(Direction::Before);
    let can_after = s.can_move(Direction::After);
    let p = look.palette;
    let m = look.metrics;
    let lang = s.language;

    row()
        .key("gallery-toolbar")
        .w_full()
        .h(m.px(TOOLBAR_HEIGHT))
        .center_y()
        .gap(m.px(4.0))
        .child(icon_button(
            look,
            "gallery-copy",
            &icons::COPY,
            i18n::tr(lang, "gallery.toolbar.copy"),
            has_selection,
            |s: &mut Gallery, tx| s.request_copy(tx),
        ))
        .child(icon_button(
            look,
            "gallery-copy-paths",
            &icons::FOLDER,
            i18n::tr(lang, "gallery.toolbar.copy_paths"),
            has_selection,
            |s: &mut Gallery, tx| s.request_copy_paths(tx),
        ))
        .child(icon_button(
            look,
            "gallery-save",
            &icons::SAVE,
            i18n::tr(lang, "gallery.toolbar.save"),
            has_selection,
            |s: &mut Gallery, tx| s.request_save(tx),
        ))
        .child(icon_button(
            look,
            "gallery-pin",
            &icons::PIN,
            i18n::tr(lang, "gallery.toolbar.pin"),
            target.is_some(),
            move |s: &mut Gallery, tx| {
                if let Some(id) = target {
                    s.request_pin(id, tx);
                }
            },
        ))
        .child(icon_button(
            look,
            "gallery-remove",
            &icons::TRASH,
            i18n::tr(lang, "gallery.toolbar.remove"),
            has_selection,
            |s: &mut Gallery, tx| s.request_remove(tx),
        ))
        .child(icon_button(
            look,
            "gallery-move-before",
            &icons::HISTORY,
            i18n::tr(lang, "gallery.toolbar.move_before"),
            can_before,
            |s: &mut Gallery, tx| s.request_move(Direction::Before, tx),
        ))
        .child(icon_button(
            look,
            "gallery-move-after",
            &icons::CHEVRON_DOWN,
            i18n::tr(lang, "gallery.toolbar.move_after"),
            can_after,
            |s: &mut Gallery, tx| s.request_move(Direction::After, tx),
        ))
        .child(icon_button(
            look,
            "gallery-select-all",
            &icons::CHECK,
            i18n::tr(lang, "gallery.toolbar.select_all"),
            !s.items.is_empty(),
            |s: &mut Gallery, _tx| s.select_all(),
        ))
        .child(icon_button(
            look,
            "gallery-clear-selection",
            &icons::STOP,
            i18n::tr(lang, "gallery.toolbar.clear_selection"),
            has_selection,
            |s: &mut Gallery, _tx| s.clear_selection(),
        ))
        .child(icon_button(
            look,
            "gallery-toolbar-close",
            &icons::CLOSE,
            i18n::tr(lang, "gallery.toolbar.close"),
            true,
            |s: &mut Gallery, tx| s.request_close(tx),
        ))
        .child(rune::spacer())
        .child(
            text(i18n::tr(lang, "gallery.hint"))
                .font(font(TYPE_HINT, 400.0))
                .color(p.text_tertiary)
                .truncate(),
        )
}

fn icon_button(
    look: Look,
    key: &'static str,
    glyph: &'static Icon,
    tooltip: &'static str,
    enabled: bool,
    action: impl Fn(&mut Gallery, &mut Tx) + 'static,
) -> El {
    let p = look.palette;
    let m = look.metrics;
    let mut button = el()
        .key(key)
        .role("button")
        .label(tooltip)
        .help(tooltip)
        .size(m.px(28.0), m.px(28.0))
        .center()
        .radius(m.radius_sm())
        .fill(if enabled {
            p.surface
        } else {
            mix(p.surface, p.window_tint, 0.6)
        })
        .border(look.hairline, p.border)
        .disabled(!enabled)
        .focusable(enabled);
    if enabled {
        button = button.hover_fill(p.surface_hover).on_press_tx(action);
    }
    button.child(icon(glyph, m.px(15.0)).color(if enabled {
        p.text_secondary
    } else {
        alpha(p.text_tertiary, 120)
    }))
}

fn render_empty(look: Look) -> El {
    let p = look.palette;
    let m = look.metrics;
    el().key("gallery-empty")
        .w_full()
        .grow(1.0)
        .center()
        .radius(m.radius_md())
        .fill(p.surface)
        .border(look.hairline, p.border)
        .role("status")
        .label("Sin capturas en el lote")
        .child(
            col()
                .center()
                .gap(m.px(6.0))
                .child(icon(&icons::CAMERA, m.px(26.0)).color(p.text_tertiary))
                .child(
                    text("Sin capturas en el lote")
                        .font(font(13.0, 600.0))
                        .color(p.text),
                )
                .child(
                    text("Haz una captura y aparecerá aquí, lista para copiar o guardar.")
                        .font(font(11.5, 400.0))
                        .color(p.text_secondary),
                ),
        )
}

fn render_grid(s: &Gallery, look: Look, cols: usize, now: SystemTime) -> El {
    let m = look.metrics;
    el().key("gallery-scroll")
        .w_full()
        .grow(1.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_margin(m.px(GRID_MARGIN))
        .child(
            col()
                .key("gallery-grid")
                .w_full()
                .gap(m.px(GRID_GAP))
                .role("listbox")
                .multiselectable(true)
                .virtual_grid(
                    s.items.len(),
                    (CARD_WIDTH, CARD_HEIGHT),
                    |s: &Gallery, index| item_key(s.items[index].id).into(),
                    move |s: &Gallery, index| render_card(s, index, look, cols, now),
                )
                .virtual_grid_cols(cols),
        )
}

fn render_card(s: &Gallery, index: usize, look: Look, cols: usize, now: SystemTime) -> El {
    let item = &s.items[index];
    let id = item.id;
    let selected = s.is_selected(id);
    let name = item_name(&item.path);
    let meta = meta_text(item, now);
    let p = look.palette;
    let m = look.metrics;
    let label = format!(
        "{name}. {meta}. {}",
        if selected {
            "Seleccionada"
        } else {
            "No seleccionada"
        }
    );

    col()
        .key(item_key(id))
        .role("option")
        .checked(selected)
        .label(label)
        .size(CARD_WIDTH, CARD_HEIGHT)
        .padding(m.px(CARD_PAD))
        .gap(m.px(6.0))
        .radius(m.radius_md())
        .fill(if selected {
            mix(p.surface, p.accent, 0.14)
        } else {
            p.surface
        })
        .hover_fill(if selected {
            mix(p.surface_hover, p.accent, 0.18)
        } else {
            p.surface_hover
        })
        .border(
            if selected {
                (look.hairline * 2.0).max(1.0)
            } else {
                look.hairline
            },
            if selected { p.accent } else { p.border },
        )
        .focusable(true)
        .on_press_tx(move |s: &mut Gallery, tx| s.click_item(id, tx.mods()))
        .on_key(move |s: &mut Gallery, event: &KeyEvent, tx| on_card_key(s, id, event, tx, cols))
        .on_visible(move |s: &mut Gallery, visible, tx| {
            if s.set_thumbnail_visible(id, visible) {
                tx.request_poll();
            }
        })
        .child(render_thumb(s, id, &name, look))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(m.px(6.0))
                .child(
                    text(name.clone())
                        .font(font(TYPE_NAME, 500.0))
                        .color(p.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(render_check(id, selected, look, s.language)),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .gap(m.px(4.0))
                .child(
                    text(meta)
                        .font(font(TYPE_META, 400.0))
                        .color(p.text_tertiary)
                        .truncate(),
                )
                .child(rune::spacer())
                .child(render_drag(id, &name, look, s.language)),
        )
}

fn render_thumb(s: &Gallery, id: u64, name: &str, look: Look) -> El {
    let p = look.palette;
    let m = look.metrics;
    let mut art = el()
        .key(format!("gallery-thumb-{id}"))
        .w_full()
        .h(m.px(THUMB_HEIGHT))
        .radius(m.radius_sm())
        .fill(mix(p.surface, p.text, 0.05))
        .border(look.hairline, p.border)
        .center();
    if let Some(thumbnail) = s.thumbnails.get(&id) {
        art = art.child(
            el().key(format!("gallery-thumb-{id}-image"))
                .w_full()
                .h_full()
                .radius(m.radius_sm())
                .pixels_fit(thumbnail.image.pixels(), SurfaceFit::Fit),
        );
        if thumbnail.image.error().is_some() {
            art = art.child(
                text("No disponible")
                    .font(font(TYPE_META, 400.0))
                    .color(p.text_tertiary),
            );
        }
    } else {
        art = art.child(icon(&icons::CAMERA, m.px(18.0)).color(alpha(p.text_tertiary, 120)));
    }
    art.label(i18n::trf(
        s.language,
        "gallery.thumb.label",
        &[("name", name)],
    ))
}

fn render_check(id: u64, selected: bool, look: Look, lang: Language) -> El {
    let p = look.palette;
    let m = look.metrics;
    el().key(toggle_key(id))
        .role("checkbox")
        .checked(selected)
        .label(i18n::tr(
            lang,
            if selected {
                "gallery.check.deselect"
            } else {
                "gallery.check.select"
            },
        ))
        .focusable(true)
        .size(m.px(16.0), m.px(16.0))
        .center()
        .radius(m.radius_sm())
        .fill(if selected {
            p.accent
        } else {
            mix(p.surface, p.text, 0.06)
        })
        .border(
            look.hairline,
            if selected { p.accent } else { p.border_strong },
        )
        .on_press_tx(move |s: &mut Gallery, _tx| s.toggle_item(id))
        .child(if selected {
            icon(&icons::CHECK, m.px(11.0)).color(p.on_accent)
        } else {
            icon(&icons::CHECK, m.px(11.0)).color(alpha(p.on_accent, 0))
        })
}

fn render_drag(id: u64, name: &str, look: Look, lang: Language) -> El {
    let p = look.palette;
    let m = look.metrics;
    el().key(drag_key(id))
        .role("button")
        .label(i18n::trf(lang, "gallery.drag.label", &[("name", name)]))
        .help(i18n::tr(lang, "gallery.drag.help"))
        .focusable(true)
        .size(m.px(18.0), m.px(18.0))
        .center()
        .radius(m.px(4.0))
        .fill(alpha(p.surface, 0))
        .hover_fill(p.surface_hover)
        .cursor(Cursor::Grab)
        .drag_out(move |s: &Gallery| s.drag_item(id))
        .child(icon(&icons::DRAG, m.px(13.0)).color(p.text_tertiary))
}

fn on_card_key(s: &mut Gallery, id: u64, event: &KeyEvent, tx: &mut Tx, cols: usize) -> bool {
    if event.is_command('a') {
        s.select_all();
        return true;
    }
    if event.is_command('c') {
        s.request_copy_paths(tx);
        return true;
    }
    if matches!(&event.key, Key::Text(t) if t.as_str() == " ") {
        s.toggle_item(id);
        return true;
    }
    if event.key == Key::Delete {
        let ids = if s.is_selected(id) {
            s.selected_ids()
        } else {
            vec![id]
        };
        s.emit(Action::Remove(ids), tx);
        return true;
    }

    let Some(index) = s.items.iter().position(|item| item.id == id) else {
        return false;
    };
    if s.items.is_empty() {
        return false;
    }
    let last = s.items.len() - 1;
    let cols = cols.max(1);
    let target = match &event.key {
        Key::Left => index.checked_sub(1),
        Key::Right => (index + 1 <= last).then_some(index + 1),
        Key::Up => index.checked_sub(cols),
        Key::Down => {
            let next = index + cols;
            (next <= last).then_some(next)
        }
        Key::Home => Some(0),
        Key::End => Some(last),
        _ => None,
    };
    let Some(target) = target else {
        return false;
    };
    let target_id = s.items[target].id;

    if event.mods.shift {
        let anchor_id = s.anchor.unwrap_or(id);
        let anchor = s
            .items
            .iter()
            .position(|item| item.id == anchor_id)
            .unwrap_or(index);
        let lo = anchor.min(target);
        let hi = anchor.max(target);
        let range = s.items[lo..=hi].iter().map(|item| item.id);
        if event.mods.ctrl || event.mods.cmd {
            s.selected.extend(range);
        } else {
            s.selected = range.collect();
        }
        if s.anchor.is_none() {
            s.anchor = Some(id);
        }
    }

    tx.focus(item_key(target_id), true);
    tx.scroll_into_view(item_key(target_id));
    true
}

fn item_key(id: u64) -> String {
    format!("gallery-item-{id}")
}
fn toggle_key(id: u64) -> String {
    format!("gallery-item-{id}-toggle")
}
fn drag_key(id: u64) -> String {
    format!("gallery-item-{id}-drag")
}

fn item_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn meta_text(item: &Item, now: SystemTime) -> String {
    let mut parts = Vec::new();
    if item.created != std::time::UNIX_EPOCH {
        parts.push(relative_label(item.created, now));
    }
    if item.dimensions.0 > 0 && item.dimensions.1 > 0 {
        parts.push(format!("{}×{}", item.dimensions.0, item.dimensions.1));
    }
    if parts.is_empty() {
        "PNG".into()
    } else {
        parts.join(" · ")
    }
}

fn relative_label(created: SystemTime, now: SystemTime) -> String {
    let seconds = now
        .duration_since(created)
        .map(|delta| delta.as_secs())
        .unwrap_or(0);
    if seconds < 60 {
        "ahora".into()
    } else if seconds < 3_600 {
        format!("hace {} min", seconds / 60)
    } else if seconds < 86_400 {
        format!("hace {} h", seconds / 3_600)
    } else {
        format!("hace {} d", seconds / 86_400)
    }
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

fn item_ids(items: &[Item]) -> Vec<u64> {
    items.iter().map(|item| item.id).collect()
}

fn selected_marker(selected: &[u64], id: u64) -> bool {
    selected.contains(&id)
}

/// Reordena por ID estable; los desconocidos se ignoran y no se duplica nada.
pub fn apply_move(items: &mut Vec<Item>, ids: &[u64], direction: Direction) {
    let selected: Vec<u64> = ids.to_vec();
    let mut output = std::mem::take(items);
    match direction {
        Direction::Before => shift_before(&mut output, &selected),
        Direction::After => {
            output.reverse();
            shift_before(&mut output, &selected);
            output.reverse();
        }
    }
    *items = output;
}

fn shift_before(items: &mut [Item], selected: &[u64]) {
    let mut index = 0;
    while index < items.len() {
        if selected_marker(selected, items[index].id) {
            if index > 0 && !selected_marker(selected, items[index - 1].id) {
                items.swap(index - 1, index);
            }
            index += 1;
        } else {
            index += 1;
        }
    }
}

/// Resuelve IDs a rutas reales en orden visible; los desconocidos se ignoran.
pub fn paths_for_ids(items: &[Item], ids: &[u64]) -> Vec<PathBuf> {
    items
        .iter()
        .filter(|item| ids.contains(&item.id))
        .map(|item| item.path.clone())
        .collect()
}

/// Rutas Unicode, una por línea, en orden visible.
pub fn copy_paths_text(items: &[Item], ids: &[u64]) -> String {
    let mut output = String::new();
    for (n, path) in paths_for_ids(items, ids).into_iter().enumerate() {
        if n > 0 {
            output.push('\n');
        }
        output.push_str(&path.to_string_lossy());
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};
    use std::time::{Duration, UNIX_EPOCH};

    fn item(id: u64, name: &str) -> Item {
        Item::new(id, PathBuf::from(name))
    }

    fn items() -> Vec<Item> {
        (1..=5)
            .map(|id| item(id, &format!("Captura-{id}.png")))
            .collect()
    }

    fn mods(ctrl: bool, shift: bool) -> Mods {
        Mods {
            ctrl,
            shift,
            cmd: false,
            ..Mods::default()
        }
    }

    fn with_details() -> Gallery {
        let mut gallery = Gallery::with_items(
            |_, _| {},
            (1..=6)
                .map(|id| {
                    Item::with_metadata(
                        id,
                        format!("Captura-{id}.png"),
                        UNIX_EPOCH + Duration::from_secs(172_800),
                        (1920, 1080),
                    )
                })
                .collect(),
        );
        gallery.sync_thumbnails(1.0);
        gallery
    }

    #[test]
    fn plain_ctrl_shift_and_accessible_selection_are_stable_and_non_contiguous() {
        let mut gallery = Gallery::with_items(|_, _| {}, items());
        gallery.click_item(2, mods(false, false));
        assert_eq!(gallery.selected_ids(), [2]);
        gallery.click_item(4, mods(true, false));
        gallery.click_item(5, mods(true, false));
        assert_eq!(gallery.selected_ids(), [2, 4, 5]);
        gallery.click_item(4, mods(true, false));
        assert_eq!(gallery.selected_ids(), [2, 5]);

        gallery.click_item(1, mods(false, false));
        gallery.click_item(4, mods(false, true));
        assert_eq!(gallery.selected_ids(), [1, 2, 3, 4]);
        gallery.clear_selection();
        gallery.click_item(1, mods(false, false));
        gallery.click_item(3, mods(true, false));
        gallery.click_item(5, mods(true, true));
        assert_eq!(gallery.selected_ids(), [1, 3, 4, 5]);
        gallery.toggle_item(3);
        assert_eq!(gallery.selected_ids(), [1, 4, 5]);
        gallery.toggle_item(99);
        assert_eq!(gallery.selected_ids(), [1, 4, 5]);
    }

    #[test]
    fn actions_use_stable_ids_in_visible_order_and_empty_selection_emits_nothing() {
        let actions = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&actions);
        let mut gallery = Gallery::with_items(
            move |action, _tx| sink.lock().unwrap().push(action),
            vec![
                item(30, r"C:\Capturas\ñandú.png"),
                item(10, r"C:\Capturas\图片.png"),
                item(20, r"C:\Capturas\café.png"),
            ],
        );
        let mut tx = Tx::default();
        gallery.request_copy_paths(&mut tx);
        assert!(actions.lock().unwrap().is_empty());
        gallery.toggle_item(20);
        gallery.toggle_item(30);
        gallery.toggle_item(10);
        gallery.items.swap(0, 2);
        gallery.request_copy_paths(&mut tx);
        assert_eq!(
            actions.lock().unwrap().pop().unwrap(),
            Action::CopyPaths(vec![20, 10, 30])
        );

        gallery.clear_selection();
        gallery.toggle_item(10);
        gallery.request_copy_paths(&mut tx);
        assert_eq!(
            actions.lock().unwrap().pop().unwrap(),
            Action::CopyPaths(vec![10])
        );
    }

    #[test]
    fn paths_for_ids_ignores_unknown_and_uses_visible_order() {
        let source = [
            Item::new(9, r"C:\ñ\图片.png"),
            Item::new(4, r"C:\café\a.png"),
            Item::new(4, r"C:\duplicate-id-not-a-new-file.png"),
        ];
        assert_eq!(
            paths_for_ids(&source[..2], &[4, 999, 9, 4]),
            [
                PathBuf::from(r"C:\ñ\图片.png"),
                PathBuf::from(r"C:\café\a.png")
            ]
        );
        let text = copy_paths_text(&source[..2], &[4, 9]);
        assert!(text.contains("图片") && text.contains("café"));
        assert!(!text.contains('\r') && text.lines().count() == 2);
    }

    #[test]
    fn move_before_after_preserves_all_entries_and_relative_order() {
        let original: Vec<Item> = (1..=5)
            .map(|id| item(id, &format!(r"C:\Capturas\{id}.png")))
            .collect();
        let mut before = original.clone();
        apply_move(&mut before, &[1, 3], Direction::Before);
        assert_eq!(item_ids(&before), [1, 3, 2, 4, 5]);
        let mut after = original.clone();
        apply_move(&mut after, &[1, 3], Direction::After);
        assert_eq!(item_ids(&after), [2, 1, 4, 3, 5]);
        let mut unknown = original.clone();
        apply_move(&mut unknown, &[999], Direction::Before);
        assert_eq!(item_ids(&unknown), item_ids(&original));
        let mut empty = original.clone();
        apply_move(&mut empty, &[], Direction::After);
        assert_eq!(item_ids(&empty), item_ids(&original));
        let mut all = original.clone();
        apply_move(&mut all, &[1, 2, 3, 4, 5], Direction::Before);
        assert_eq!(item_ids(&all), item_ids(&original));
    }

    #[test]
    fn can_move_and_request_move_emit_selected_ids_once() {
        let actions = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&actions);
        let mut gallery = Gallery::with_items(
            move |action, _tx| sink.lock().unwrap().push(action),
            items(),
        );
        let mut tx = Tx::default();
        assert!(!gallery.can_move(Direction::Before));
        gallery.request_move(Direction::Before, &mut tx);
        assert!(actions.lock().unwrap().is_empty());
        gallery.toggle_item(3);
        assert!(gallery.can_move(Direction::Before));
        gallery.request_move(Direction::Before, &mut tx);
        assert_eq!(
            actions.lock().unwrap().as_slice(),
            [Action::Move(vec![3], Direction::Before)]
        );
    }

    #[test]
    fn drag_out_is_copy_only_real_paths_from_selection_in_visible_order() {
        let mut gallery = Gallery::with_items(
            |_, _| {},
            vec![
                Item::new(1, r"C:\Capturas\ñandú-图片.png"),
                Item::new(2, r"C:\Capturas\café.png"),
                Item::new(3, r"C:\Capturas\tercera.png"),
            ],
        );
        gallery.toggle_item(3);
        gallery.toggle_item(1);
        let drag = gallery.drag_item(3).expect("payload");
        assert_eq!(
            drag.paths(),
            &[
                PathBuf::from(r"C:\Capturas\ñandú-图片.png"),
                PathBuf::from(r"C:\Capturas\tercera.png"),
            ]
        );
        assert!(drag.offers(DragOperation::Copy));
        assert!(!drag.offers(DragOperation::Move));
        assert!(drag.png_data().is_none());
        assert!(!drag.drops_within_app());
        let single = gallery.drag_item(2).expect("unselected item drags alone");
        assert_eq!(single.paths(), &[PathBuf::from(r"C:\Capturas\café.png")]);
        assert!(gallery.drag_item(99).is_none());
    }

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
        assert!(!gallery.set_window_visible(false), "ocultar dos veces es no-op");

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
    fn relative_meta_text_uses_fresh_dates_and_dimensions() {
        let now = UNIX_EPOCH + Duration::from_secs(100_000);
        let item = Item::with_metadata(1, "a.png", now - Duration::from_secs(30), (800, 600));
        assert_eq!(meta_text(&item, now), "ahora · 800×600");
        let item = Item::with_metadata(2, "b.png", now - Duration::from_secs(120), (0, 0));
        assert_eq!(meta_text(&item, now), "hace 2 min");
        assert_eq!(
            meta_text(&Item::new(3, "c.png"), now),
            "PNG",
            "sin metadatos el pie no queda vacío"
        );
    }

    #[test]
    fn every_action_carries_visible_ids_and_the_target_capture() {
        let actions = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&actions);
        let mut gallery = Gallery::with_items(
            move |action, _tx| sink.lock().unwrap().push(action),
            vec![item(30, "c.png"), item(10, "a.png"), item(20, "b.png")],
        );
        let mut tx = Tx::default();
        gallery.toggle_item(20);
        gallery.toggle_item(10);
        assert_eq!(gallery.target_id(), Some(10), "el ancla manda");

        gallery.request_copy(&mut tx);
        gallery.request_copy_paths(&mut tx);
        gallery.request_save(&mut tx);
        gallery.request_pin(20, &mut tx);
        gallery.request_remove(&mut tx);
        gallery.request_move(Direction::Before, &mut tx);
        gallery.request_close(&mut tx);
        assert_eq!(
            actions.lock().unwrap().as_slice(),
            [
                Action::Copy(vec![10, 20]),
                Action::CopyPaths(vec![10, 20]),
                Action::Save(vec![10, 20]),
                Action::Pin(20),
                Action::Remove(vec![10, 20]),
                Action::Move(vec![10, 20], Direction::Before),
                Action::Close,
            ]
        );

        gallery.clear_selection();
        actions.lock().unwrap().clear();
        gallery.request_pin(999, &mut tx);
        gallery.request_copy(&mut tx);
        gallery.request_copy_paths(&mut tx);
        gallery.request_save(&mut tx);
        gallery.request_remove(&mut tx);
        assert!(
            actions.lock().unwrap().is_empty(),
            "ids desconocidos y selección vacía no emiten"
        );
        assert_eq!(
            gallery.target_id(),
            Some(20),
            "sin ancla, la última captura"
        );
    }

    #[test]
    fn rendered_structure_and_geometry_hold_in_both_themes_and_all_scales() {
        for dark in [true, false] {
            for scale in [1.0_f32, 1.5, 1.75] {
                let mut runtime = Runtime::new(
                    with_details(),
                    view,
                    WINDOW_SIZE,
                    Env {
                        system_dark: dark,
                        scale,
                    },
                );
                runtime.frame(0.0);
                let elements = runtime.elements();
                let find = |key: &str| {
                    elements
                        .iter()
                        .find(|element| element.key.as_deref() == Some(key))
                        .unwrap_or_else(|| panic!("falta {key} (dark={dark}, scale={scale})"))
                };

                for key in [
                    "capturador-gallery",
                    "gallery-card",
                    "gallery-header",
                    "gallery-toolbar",
                    "gallery-grid",
                    "gallery-copy",
                    "gallery-copy-paths",
                    "gallery-save",
                    "gallery-pin",
                    "gallery-remove",
                    "gallery-move-before",
                    "gallery-move-after",
                    "gallery-select-all",
                    "gallery-clear-selection",
                    "gallery-toolbar-close",
                    "gallery-close",
                ] {
                    find(key);
                }
                assert!(
                    !find("gallery-copy").focusable,
                    "copiar sin selección no debe ser enfocable"
                );
                assert!(
                    !find("gallery-remove").focusable,
                    "quitar sin selección no debe ser enfocable"
                );
                find(&item_key(1));
                find(&toggle_key(1));
                find(&drag_key(1));

                let card = find(&item_key(1)).rect;
                assert!(
                    (card[2] - CARD_WIDTH).abs() < 1.0,
                    "ancho de tarjeta {} en escala {scale}",
                    card[2]
                );
                assert!(
                    (card[3] - CARD_HEIGHT).abs() < 1.0,
                    "alto de tarjeta {} en escala {scale}",
                    card[3]
                );

                let thumb = find("gallery-thumb-1").rect;
                let expected_ratio = THUMB_HEIGHT / (CARD_WIDTH - 2.0 * CARD_PAD);
                let ratio = thumb[3] / thumb[2];
                assert!(
                    (ratio - expected_ratio).abs() < 0.02,
                    "miniatura deformada: {ratio} vs {expected_ratio} (scale={scale})"
                );
                let image = find("gallery-thumb-1-image").rect;
                assert!((image[2] - thumb[2]).abs() < 1.0);
                assert!((image[3] - thumb[3]).abs() < 1.0);

                for element in &elements {
                    for value in [element.text.as_deref(), element.label.as_deref()]
                        .into_iter()
                        .flatten()
                    {
                        assert!(!value.contains("Sele…"), "texto legacy: {value}");
                        assert!(!value.contains("Arrastrar"), "texto legacy: {value}");
                        assert!(
                            !value.trim_start().starts_with("id "),
                            "texto legacy: {value}"
                        );
                    }
                }
            }
        }
    }

    /// REV-05: el tamaño de la ventana sale del contenido, y a 100/150/175 %
    /// la tarjeta completa (miniatura, nombre, metadatos y drag-out) cabe en el
    /// cuerpo visible de la rejilla sin recortes.
    #[test]
    fn derived_window_fits_a_full_card_with_metadata_and_drag_at_every_scale() {
        let body_height =
            WINDOW_SIZE.1 - 2.0 * CARD_PAD - 2.0 * SECTION_GAP - HEADER_HEIGHT - TOOLBAR_HEIGHT;
        assert!(
            body_height >= CARD_HEIGHT + GRID_MARGIN,
            "el alto derivado deja {body_height} pt de cuerpo para una tarjeta de {CARD_HEIGHT}: se recortaría el pie"
        );
        assert_eq!(
            grid_columns(WINDOW_SIZE.0),
            WINDOW_COLUMNS,
            "el ancho derivado debe mostrar las columnas previstas"
        );

        for scale in [1.0_f32, 1.5, 1.75] {
            let mut gallery = Gallery::with_items(
                |_, _| {},
                (1..=3)
                    .map(|id| {
                        Item::with_metadata(
                            id,
                            format!("Captura-{id}.png"),
                            SystemTime::now() - Duration::from_secs(2 * 86_400),
                            (1920, 1080),
                        )
                    })
                    .collect(),
            );
            gallery.sync_thumbnails(1.0);
            let mut runtime = Runtime::new(
                gallery,
                view,
                WINDOW_SIZE,
                Env {
                    system_dark: true,
                    scale,
                },
            );
            runtime.frame(0.0);
            let elements = runtime.elements();
            let find = |key: &str| {
                elements
                    .iter()
                    .find(|element| element.key.as_deref() == Some(key))
                    .unwrap_or_else(|| panic!("falta {key} (scale={scale})"))
            };

            let header = find("gallery-header").rect;
            let toolbar = find("gallery-toolbar").rect;
            let scroll = find("gallery-scroll").rect;
            assert!(
                header[1] + header[3] <= toolbar[1] + 0.5,
                "cabecera y toolbar se solapan (scale={scale})"
            );
            assert!(
                toolbar[1] + toolbar[3] <= scroll[1] + 0.5,
                "la toolbar invade el cuerpo (scale={scale})"
            );
            let last_toolbar = find("gallery-toolbar-close").rect;
            assert!(
                last_toolbar[0] + last_toolbar[2] <= WINDOW_SIZE.0 - CARD_PAD + 0.5,
                "la toolbar no cabe en el ancho derivado (scale={scale})"
            );

            let card = find(&item_key(1));
            let drag = find(&drag_key(1));
            let meta = elements
                .iter()
                .find(|element| {
                    element
                        .text
                        .as_deref()
                        .is_some_and(|text| text.contains("hace"))
                        && element.rect[1] >= card.rect[1]
                        && element.rect[1] < card.rect[1] + card.rect[3]
                })
                .unwrap_or_else(|| panic!("falta el pie con fecha y dimensiones (scale={scale})"));

            // La tarjeta entera cabe en el cuerpo visible, no solo en su rect teórico.
            assert!(
                card.rect[1] >= scroll[1] - 0.5,
                "la tarjeta empieza fuera del cuerpo: {:?} vs {:?} (scale={scale})",
                card.rect,
                scroll
            );
            assert!(
                card.rect[1] + card.rect[3] <= scroll[1] + scroll[3] + 0.5,
                "la tarjeta termina fuera del cuerpo: {:?} vs {:?} (scale={scale})",
                card.rect,
                scroll
            );
            for (name, element) in [("tarjeta", card), ("drag-out", drag), ("metadatos", meta)] {
                assert!(
                    (element.visible[3] - element.rect[3]).abs() < 0.5,
                    "{name} recortado: visible {:?} de {:?} (scale={scale})",
                    element.visible,
                    element.rect
                );
            }
            assert!(
                !meta.text_cut,
                "el pie con fecha y dimensiones se trunca: {:?} {:?} en {:?} (scale={scale})",
                meta.text, meta.text_size, meta.rect
            );
            assert!(
                drag.rect[1] + drag.rect[3] <= card.rect[1] + card.rect[3] + 0.5,
                "el drag-out sale de la tarjeta (scale={scale})"
            );
            assert!(
                meta.rect[1] + meta.rect[3] <= card.rect[1] + card.rect[3] + 0.5,
                "los metadatos salen de la tarjeta (scale={scale})"
            );
        }
    }

    #[test]
    fn empty_gallery_shows_a_centered_card_with_icon_title_and_explanation() {
        let mut runtime = Runtime::new(
            Gallery::new(|_, _| {}),
            view,
            WINDOW_SIZE,
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        runtime.frame(0.0);
        assert!(runtime.find("gallery-empty").is_some());
        assert!(runtime.find("gallery-grid").is_none());
        let elements = runtime.elements();
        let focusable = |key: &str| {
            elements
                .iter()
                .find(|element| element.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("falta {key}"))
                .focusable
        };
        for key in ["gallery-copy", "gallery-remove", "gallery-pin"] {
            assert!(!focusable(key), "{key} no debe ser enfocable sin capturas");
        }
        assert!(
            focusable("gallery-toolbar-close"),
            "cerrar siempre está disponible"
        );
        let elements = runtime.elements();
        let texts: Vec<_> = elements.iter().filter_map(|e| e.text.as_deref()).collect();
        assert!(texts.contains(&"Sin capturas en el lote"));
        assert!(texts.iter().any(|text| text.contains("aparecerá aquí")));
    }

    #[test]
    fn rendered_drag_affordance_starts_copy_only_drag_from_stable_id() {
        let mut runtime = Runtime::new(
            Gallery::with_items(|_, _| {}, items()),
            view,
            (940.0, 540.0),
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        runtime.frame(0.0);
        let key = drag_key(3);
        let (x, y) = runtime.find(&key).expect("icono de exportación");
        runtime.pointer_move(x, y);
        runtime.pointer_down(x, y);
        runtime.pointer_move(x + 20.0, y);
        runtime.frame(1.0 / 60.0);
        runtime.pointer_up(x + 20.0, y);
        runtime.frame(1.0 / 60.0);
        assert!(
            runtime
                .events
                .iter()
                .any(|event| event.starts_with("drag-out ") && event.ends_with(&key)),
            "{:?}",
            runtime.events
        );
    }

    #[test]
    fn control_tooltips_are_translated_and_accessible_in_both_languages() {
        use crate::preferences::Language;

        for lang in Language::ALL {
            let mut gallery = with_details();
            gallery.set_language(lang);
            assert_eq!(gallery.language(), lang);
            let mut runtime = Runtime::new(gallery, view, WINDOW_SIZE, Env::new(true, 1.0));
            runtime.frame(0.0);
            let elements = runtime.elements();
            let by_key = |key: &str| {
                elements
                    .iter()
                    .find(|element| element.key.as_deref() == Some(key))
                    .unwrap_or_else(|| panic!("falta {key} en {lang:?}"))
            };

            // La X de la cabecera separa etiqueta corta y ayuda con el atajo.
            let close = by_key("gallery-close");
            assert_eq!(
                close.label.as_deref(),
                Some(i18n::tr(lang, "gallery.close"))
            );
            assert_eq!(
                close.help.as_deref(),
                Some(i18n::tr(lang, "gallery.close_help"))
            );

            for (key, text_key) in [
                ("gallery-copy", "gallery.toolbar.copy"),
                ("gallery-copy-paths", "gallery.toolbar.copy_paths"),
                ("gallery-save", "gallery.toolbar.save"),
                ("gallery-pin", "gallery.toolbar.pin"),
                ("gallery-remove", "gallery.toolbar.remove"),
                ("gallery-move-before", "gallery.toolbar.move_before"),
                ("gallery-move-after", "gallery.toolbar.move_after"),
                ("gallery-select-all", "gallery.toolbar.select_all"),
                ("gallery-clear-selection", "gallery.toolbar.clear_selection"),
                ("gallery-toolbar-close", "gallery.toolbar.close"),
            ] {
                let control = by_key(key);
                let expected = i18n::tr(lang, text_key);
                assert_eq!(
                    control.label.as_deref(),
                    Some(expected),
                    "{key}: etiqueta en {lang:?}"
                );
                assert_eq!(
                    control.help.as_deref(),
                    Some(expected),
                    "{key}: tooltip en {lang:?}"
                );
            }

            // Arrastrar: la etiqueta lleva el nombre y la ayuda se traduce; no
            // depende solo del hover.
            let drag = by_key(&drag_key(1));
            let drag_label = i18n::trf(lang, "gallery.drag.label", &[("name", "Captura-1.png")]);
            assert_eq!(drag.label.as_deref(), Some(drag_label.as_str()), "{lang:?}");
            assert_eq!(
                drag.help.as_deref(),
                Some(i18n::tr(lang, "gallery.drag.help")),
                "{lang:?}"
            );
            assert!(
                drag.focusable,
                "el arrastre debe seguir en el recorrido de teclado"
            );

            // Casilla de selección: etiqueta traducida y enfocable.
            let check = by_key(&toggle_key(1));
            assert_eq!(
                check.label.as_deref(),
                Some(i18n::tr(lang, "gallery.check.select"))
            );
            assert!(check.focusable);
        }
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

    #[test]
    fn theme_defaults_to_dark_and_system_follows_the_os() {
        let mut gallery = Gallery::with_items(|_, _| {}, items());
        assert!(gallery.is_dark(false));
        gallery.set_theme(Theme::System);
        assert!(!gallery.is_dark(false));
        assert!(gallery.is_dark(true));
        gallery.set_theme(Theme::Light);
        assert!(!gallery.is_dark(true));
        // La galería comparte la decisión única con el marco y el resto de vistas.
        for theme in Theme::ALL {
            gallery.set_theme(theme);
            for system_dark in [false, true] {
                assert_eq!(
                    gallery.is_dark(system_dark),
                    crate::settings::resolve_theme(theme, system_dark).dark(),
                    "galería: {theme:?}, sistema oscuro={system_dark}"
                );
            }
        }
    }
}
