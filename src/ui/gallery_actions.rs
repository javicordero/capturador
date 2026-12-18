//! Galería: sincronización del estado y acciones desde el panel.

use super::*;

impl State {
    pub fn open_gallery(&mut self) {
        if self.busy || self.batch.count() == 0 || self.gallery.is_none() {
            return;
        }
        self.gallery_open = true;
        self.publish_gallery();
        if let Some(gallery) = &self.gallery {
            gallery.show();
        }
    }

    fn close_gallery(&mut self) {
        self.gallery_open = false;
        if let Some(gallery) = &self.gallery {
            gallery.hide();
            gallery.update_if(|state, _| state.set_items(Vec::new()));
        }
    }

    /// Solo una galería abierta consume la proyección. La ocultación temporal
    /// de ventanas durante la captura no cambia la intención del usuario.
    fn publish_gallery(&self) {
        let Some(gallery) = &self.gallery else { return };
        let items = self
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
        let theme = self.preferences.theme;
        let language = self.preferences.language;
        gallery.update_if(move |state, _| {
            let appearance = state.apply_appearance(theme, language);
            state.set_items(items) || appearance
        });
    }

    pub(super) fn sync_gallery(&mut self) {
        if !self.panel_selected.is_empty() {
            self.panel_selected = self.panel_selected_ids().into_iter().collect();
        }
        self.sync_thumbs();
        if self.gallery_open {
            if self.batch.count() == 0 {
                self.close_gallery();
            } else {
                self.publish_gallery();
            }
        }
    }
    pub(super) fn capture_path(&self, id: u64) -> Option<PathBuf> {
        self.batch
            .entries()
            .find(|capture| capture.id == id)
            .map(|capture| capture.path.clone())
    }

    /// Abre una captura del lote en el visor predeterminado. La usan la tira
    /// de miniaturas del panel y la galería.
    pub fn open_capture_by_id(&mut self, id: u64) {
        let language = self.preferences.language;
        if let Some(path) = self.capture_path(id) {
            self.open_capture(&path, toast::open_in_default_app);
        } else {
            self.message = crate::i18n::tr(language, "message.open_missing").into();
        }
    }

    /// Muestra una captura del lote seleccionada en su carpeta.
    pub fn show_capture_in_folder_by_id(&mut self, id: u64) {
        let language = self.preferences.language;
        if let Some(path) = self.capture_path(id) {
            self.show_capture_in_folder(&path, toast::show_in_folder);
        } else {
            self.message = crate::i18n::tr(language, "message.show_in_folder_missing").into();
        }
    }
    pub(super) fn apply_gallery_action(&mut self, action: gallery::Action, tx: &mut Tx) {
        if self.busy && !matches!(action, gallery::Action::Close) {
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
                let mut paths = Vec::new();
                let mut last = None;
                for capture in self.batch.selected_entries(&ids) {
                    paths.push(capture.path.clone());
                    last = Some(capture);
                }
                let Some(last) = last else { return };
                let suggested_name = self.suggested_name(last);
                self.save_paths(paths, suggested_name, tx);
            }
            gallery::Action::Pin(id) => {
                if let Some(path) = self.capture_path(id) {
                    self.pin_path(path);
                }
            }
            gallery::Action::Open(id) => self.open_capture_by_id(id),
            gallery::Action::ShowInFolder(id) => self.show_capture_in_folder_by_id(id),
            gallery::Action::Remove(ids) => {
                let removed = self.batch.remove_ids(&ids);
                if removed == 0 {
                    return;
                }
                if let Some(toast) = &self.toast {
                    toast.update_if(move |stack, _| {
                        let mut changed = false;
                        for id in ids {
                            changed |= stack.dismiss(id);
                        }
                        if changed {
                            stack.sync_window();
                        }
                        changed
                    });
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
            gallery::Action::Close => self.close_gallery(),
        }
    }
}
