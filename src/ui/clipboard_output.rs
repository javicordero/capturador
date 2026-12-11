//! Salida al portapapeles: publicar imágenes y rutas del lote.
//!
//! Movido desde `ui.rs` sin cambios de lógica.

use super::*;

impl State {
    pub fn copy(&mut self) {
        self.publish(crate::clipboard::sequence());
    }
    pub(super) fn copy_paths(&mut self, paths: Vec<PathBuf>) {
        if self.busy || paths.is_empty() {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let sequence = crate::clipboard::sequence();
        self.busy = true;
        let worker = thread::Builder::new()
            .name("capturador-paths".into())
            .spawn(move || {
                let result = platform::with_clipboard_owner(|owner| {
                    crate::clipboard::publish_paths(owner, &paths, sequence)
                });
                handle.update(move |s, _| {
                    s.busy = false;
                    s.message = match result {
                        Ok(()) => crate::i18n::trf(
                            s.preferences.language,
                            "message.paths_copied",
                            &[("count", &paths.len().to_string())],
                        ),
                        Err(e) => crate::i18n::trf(
                            s.preferences.language,
                            "message.paths_copy_failed",
                            &[("error", &e.to_string())],
                        ),
                    };
                });
            });
        if let Err(e) = worker {
            self.busy = false;
            self.message = crate::i18n::trf(
                self.preferences.language,
                "message.paths_copy_start_failed",
                &[("error", &e.to_string())],
            );
        }
    }
    pub(super) fn publish(&mut self, expected_sequence: u32) {
        if self.busy || self.batch.count() == 0 {
            return;
        }
        let Some(last) = self.batch.last().map(|capture| capture.path.clone()) else {
            return;
        };
        let paths = self.batch.paths();
        self.publish_paths(paths, last, expected_sequence);
    }
    /// Publica exactamente `paths` (los archivos y `last` como imagen) desde
    /// cualquier superficie. Conserva la guarda `busy` y los mensajes que el
    /// panel ya usaba, para que la galería no duplique el flujo.
    pub(super) fn publish_paths(
        &mut self,
        paths: Vec<PathBuf>,
        last: PathBuf,
        expected_sequence: u32,
    ) {
        if self.busy || paths.is_empty() {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.busy = true;
        self.message =
            crate::i18n::tr(self.preferences.language, "message.clipboard_preparing").into();
        let worker = thread::Builder::new()
            .name("capturador-clipboard".into())
            .spawn(move || {
                let result = platform::with_clipboard_owner(|owner| {
                    crate::clipboard::publish(owner, &paths, &last, expected_sequence)
                });
                handle.update(move |s, _| {
                    s.busy = false;
                    s.message = match result {
                        Ok(()) if paths.len() > 1 => {
                            crate::i18n::tr(s.preferences.language, "message.batch_copied").into()
                        }
                        Ok(()) => "Captura copiada como imagen y como archivo.".into(),
                        Err(e) => crate::i18n::trf(
                            s.preferences.language,
                            "message.batch_kept",
                            &[("error", &e.to_string())],
                        ),
                    };
                });
            });
        if let Err(e) = worker {
            self.busy = false;
            self.message = crate::i18n::trf(
                self.preferences.language,
                "message.copy_failed",
                &[("error", &e.to_string())],
            );
        }
    }
}
