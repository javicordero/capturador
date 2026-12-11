//! Galería: sincronización del estado y acciones desde el panel.
//!
//! Movido desde `ui.rs` sin cambios de lógica.

use super::*;

impl State {
    pub(super) fn sync_gallery(&mut self) {
        let ids = self
            .batch
            .entries()
            .map(|capture| capture.id)
            .collect::<BTreeSet<_>>();
        self.panel_selected.retain(|id| ids.contains(id));
        self.sync_thumbs();
        let Some(gallery) = &self.gallery else { return };
        let items: Vec<_> = self
            .batch
            .entries()
            .map(|capture| {
                gallery::Item::with_metadata(
                    capture.id,
                    capture.path.clone(),
                    capture.created,
                    capture.dimensions,
                )
            })
            .collect();
        if items.is_empty() {
            gallery.hide();
        }
        gallery.update(move |state, _| state.set_items(items));
    }
    pub(super) fn capture_path(&self, id: u64) -> Option<PathBuf> {
        self.batch
            .entries()
            .find(|capture| capture.id == id)
            .map(|capture| capture.path.clone())
    }
    pub(super) fn apply_gallery_action(&mut self, action: gallery::Action, tx: &mut Tx) {
        if self.busy {
            return;
        }
        match action {
            gallery::Action::Copy(ids) => {
                let paths = self.batch.selected_paths(&ids);
                let Some(last) = paths.last().cloned() else {
                    return;
                };
                self.publish_paths(paths, last, crate::clipboard::sequence());
            }
            gallery::Action::CopyPaths(ids) => {
                self.copy_paths(self.batch.selected_paths(&ids));
            }
            gallery::Action::Save(ids) => {
                let paths = self.batch.selected_paths(&ids);
                if paths.is_empty() {
                    return;
                }
                let suggested_name = self
                    .batch
                    .entries()
                    .filter(|capture| ids.contains(&capture.id))
                    .last()
                    .and_then(|capture| self.suggested_name(capture));
                self.save_paths(paths, suggested_name, tx);
            }
            gallery::Action::Pin(id) => {
                if let Some(path) = self.capture_path(id) {
                    self.pin_path(path);
                }
            }
            gallery::Action::Remove(ids) => {
                let removed = self.batch.remove_ids(&ids);
                if removed == 0 {
                    return;
                }
                self.sync_hud();
                // sync_gallery hides the window when the batch is empty; the
                // PNG files are never deleted and the clipboard is untouched.
                self.sync_gallery();
                self.message = crate::i18n::trf(
                    self.preferences.language,
                    "message.batch_removed",
                    &[("removed", &removed.to_string())],
                );
            }
            gallery::Action::Move(ids, direction) => {
                if self
                    .batch
                    .move_selection(&ids, matches!(direction, gallery::Direction::Before))
                {
                    self.sync_gallery();
                    self.message =
                        crate::i18n::tr(self.preferences.language, "message.batch_reordered")
                            .into();
                }
            }
            gallery::Action::Close => {
                if let Some(gallery) = &self.gallery {
                    gallery.hide();
                }
            }
            // Acciones de otros módulos en retirada: sin efecto en la UI.
            #[allow(unreachable_patterns)]
            _ => {}
        }
    }
}
