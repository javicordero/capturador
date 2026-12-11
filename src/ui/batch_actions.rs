//! Acciones sobre el lote del panel: selección, miniaturas, combinar y fijar.
//!
//! Movido desde `ui.rs` sin cambios de lógica.

use super::*;

impl State {
    /// Selected capture in visible order, else the most recently acquired one.
    fn panel_target(&self) -> Option<&batch::Capture> {
        let mut chosen = None;
        for capture in self.batch.entries() {
            if self.panel_selected.contains(&capture.id) {
                chosen = Some(capture);
            }
        }
        chosen.or_else(|| self.batch.last())
    }
    pub fn pin_last(&mut self) {
        if self.busy {
            return;
        }
        let Some(last) = self.panel_target() else {
            return;
        };
        let path = last.path.clone();
        self.pin_path(path);
    }
    pub(super) fn pin_path(&self, path: PathBuf) {
        if let Some(pins) = &self.pins {
            pins.open(path);
        }
    }
    /// Number of explicitly selected thumbnails in the panel.
    pub fn panel_selected_count(&self) -> usize {
        self.panel_selected.len()
    }
    pub fn panel_is_selected(&self, id: u64) -> bool {
        self.panel_selected.contains(&id)
    }
    /// Toggles one thumbnail without changing the batch, the clipboard or the
    /// acquisition order. Selection is only a view/action aid.
    pub fn toggle_panel_selection(&mut self, id: u64) {
        if !self.panel_selected.remove(&id) {
            self.panel_selected.insert(id);
        }
    }
    /// Selected ids in visible batch order.
    pub fn panel_selected_ids(&self) -> Vec<u64> {
        self.batch
            .entries()
            .filter(|capture| self.panel_selected.contains(&capture.id))
            .map(|capture| capture.id)
            .collect()
    }
    /// Combina las capturas seleccionadas (o el lote entero si no hay
    /// selección) en una sola imagen y la incorpora al lote.
    ///
    /// Es síncrono: no hay hilos ni ventanas intermedias. `MemoryLimits`
    /// acota el trabajo antes de reservar píxeles, y el resultado se codifica
    /// en memoria, se guarda en el almacén del lote y se adopta como una
    /// captura más.
    pub fn combine_batch(&mut self, layout: crate::combine::CombineLayout) {
        if self.busy {
            return;
        }
        let ids = self.panel_selected_ids();
        let paths = if ids.is_empty() {
            self.batch.paths()
        } else {
            self.batch.selected_paths(&ids)
        };
        if paths.len() < 2 {
            self.message = crate::i18n::trf(
                self.preferences.language,
                "message.combine_failed",
                &[("error", "hacen falta al menos 2 capturas")],
            );
            return;
        }
        let image = match crate::combine::combine_from_paths(
            &paths,
            layout,
            &crate::combine::MemoryLimits::default(),
        ) {
            Ok(image) => image,
            Err(error) => {
                self.message = crate::i18n::trf(
                    self.preferences.language,
                    "message.combine_failed",
                    &[("error", &error)],
                );
                return;
            }
        };
        let mut bytes = Vec::new();
        if let Err(error) = crate::platform::capture::encode_capture_png(
            &mut bytes,
            image.as_raw(),
            image.width(),
            image.height(),
        ) {
            self.message = crate::i18n::trf(
                self.preferences.language,
                "message.combine_failed",
                &[("error", &error)],
            );
            return;
        }
        let stored = (|| {
            let mut guard = self
                .store
                .lock()
                .map_err(|_| "El almacén del lote está bloqueado.".to_string())?;
            if guard.is_none() {
                *guard = Some(Store::new()?);
            }
            guard.as_mut().expect("abierto arriba").import_png(&bytes)
        })();
        match stored {
            Ok(capture) => {
                if self.batch.adopt(capture, true) {
                    self.sync_hud();
                    self.sync_gallery();
                    self.message = crate::i18n::trf(
                        self.preferences.language,
                        "message.combined",
                        &[("count", &paths.len().to_string())],
                    );
                }
            }
            Err(error) => {
                self.message = crate::i18n::trf(
                    self.preferences.language,
                    "message.combine_failed",
                    &[("error", &error)],
                );
            }
        }
    }
    /// Decoded thumbnail for `id`, if the cache has one. Cloning the handle is
    /// cheap and the view only borrows it for the frame.
    pub fn thumb_image(&self, id: u64) -> Option<rune::Image> {
        self.thumbs
            .try_borrow()
            .ok()
            .and_then(|thumbs| thumbs.get(id).cloned())
    }
    /// Reconciles the thumbnail cache with the current batch without reading or
    /// decoding on the UI thread (`ImageCache` does that on Rune workers).
    pub fn sync_thumbs(&self) {
        let items = self
            .batch
            .entries()
            .take(PANEL_THUMB_CACHE_LIMIT)
            .map(|capture| (capture.id, capture.path.clone()))
            .collect::<Vec<_>>();
        let scale = if self.thumb_scale > 0.0 {
            self.thumb_scale
        } else {
            1.0
        };
        if let Ok(mut thumbs) = self.thumbs.try_borrow_mut() {
            thumbs.sync(items, scale);
        }
    }
}
