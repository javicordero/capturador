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
//!
//! # Estructura
//!
//! - `model`: [`Item`], [`Action`], [`Direction`], el callback [`OnAction`],
//!   las peticiones `request_*` y los helpers de orden y rutas.
//! - `selection`: selección, ancla, arrastre y movimiento por ID estable.
//! - `thumbnails`: caché LRU de miniaturas, presupuesto en frío y los hooks
//!   [`setup`] y [`poll`].
//! - `virtualization`: geometría de la tarjeta y columnas de la rejilla.
//! - `view`: pintado puro de cabecera, toolbar, rejilla y tarjetas.
//! - `window`: tamaño derivado del contenido y opciones de ventana.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API de la galería ejercitada por las pruebas; la ventana usa un subconjunto"
    )
)]

use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};

use rune::{AppSpec, ImageCache, Tx};

use crate::preferences::{Language, Theme};

mod model;
mod selection;
mod thumbnails;
mod virtualization;
mod view;
mod window;

#[cfg(test)]
mod test_support;

#[allow(unused_imports)] // fachada: la API pública se usa desde ui.rs y las pruebas
pub use model::{Action, Direction, Item, OnAction, apply_move, copy_paths_text, paths_for_ids};
#[allow(unused_imports)] // fachada: la API pública se usa desde ui.rs y las pruebas
pub use thumbnails::{
    MAX_CACHED_THUMBS, MAX_COLD_THUMBS, THUMB_EDGE_PT, THUMB_MAX_PX, poll, setup,
};
#[allow(unused_imports)] // fachada: la API pública se usa desde ui.rs y las pruebas
pub use virtualization::{CARD_HEIGHT, CARD_WIDTH};
pub use view::view;
#[allow(unused_imports)] // fachada: la API pública se usa desde ui.rs y las pruebas
pub use window::{WINDOW_MIN_SIZE, WINDOW_SIZE, window_options, windows_options};

use thumbnails::CachedThumbnail;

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
    /// Textos y claves derivados por tarjeta, memoizados por id y revisión.
    card_memo: view::CardMemo,
    /// La reconciliación de selección/visibilidad/ancla quedó aplazada porque
    /// la galería estaba oculta (tope 0); se hace al mostrarse.
    prune_pending: bool,
    theme: Theme,
    language: Language,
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
            card_memo: view::CardMemo::default(),
            prune_pending: false,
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

    pub(crate) fn apply_appearance(&mut self, theme: Theme, language: Language) -> bool {
        if self.theme == theme && self.language == language {
            return false;
        }
        self.set_theme(theme);
        self.set_language(language);
        true
    }

    /// Tema de la galería; oscuro por defecto.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// Idioma de los textos de la galería; español por defecto.
    pub fn set_language(&mut self, language: Language) {
        if self.language == language {
            return;
        }
        self.language = language;
        self.card_memo.clear();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gallery::test_support::items;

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
