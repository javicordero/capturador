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
        let Some(op) = self.begin_op() else {
            return;
        };
        let worker = thread::Builder::new()
            .name("capturador-paths".into())
            .spawn(move || {
                // Se suelta al final del worker, también en error o pánico.
                let _busy = op;
                let result = platform::with_clipboard_owner(|owner| {
                    crate::clipboard::publish_paths(owner, &paths, sequence)
                });
                handle.update(move |s, _| {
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
            // El closure no llegó a ejecutarse: el guard se soltó y su fin
            // llega encolado al hilo de UI.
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
        let Some(op) = self.begin_op() else {
            return;
        };
        self.message =
            crate::i18n::tr(self.preferences.language, "message.clipboard_preparing").into();
        let worker = thread::Builder::new()
            .name("capturador-clipboard".into())
            .spawn(move || {
                // Se suelta al final del worker, también en error o pánico.
                let _busy = op;
                let result = platform::with_clipboard_owner(|owner| {
                    crate::clipboard::publish(owner, &paths, &last, expected_sequence)
                });
                handle.update(move |s, _| {
                    s.message = match result {
                        Ok(()) => copied_message(s.preferences.language, paths.len()),
                        Err(e) => crate::i18n::trf(
                            s.preferences.language,
                            "message.batch_kept",
                            &[("error", &e.to_string())],
                        ),
                    };
                });
            });
        if let Err(e) = worker {
            // El closure no llegó a ejecutarse: el guard se soltó y su fin
            // llega encolado al hilo de UI.
            self.message = crate::i18n::trf(
                self.preferences.language,
                "message.copy_failed",
                &[("error", &e.to_string())],
            );
        }
    }
}

/// Mensaje de éxito al publicar el portapapeles, en el idioma activo.
///
/// Una sola captura se publica como imagen y como archivo; varias se anuncian
/// como lote. Es puro: no toca el portapapeles y se puede probar sin UI.
fn copied_message(language: crate::preferences::Language, captures: usize) -> String {
    let key = if captures > 1 {
        "message.batch_copied"
    } else {
        "message.copied"
    };
    crate::i18n::tr(language, key).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::Language;

    #[test]
    fn copied_message_translates_single_and_batch_notices() {
        for language in Language::ALL {
            assert_eq!(
                copied_message(language, 1),
                crate::i18n::tr(language, "message.copied"),
                "{language:?}"
            );
            assert_eq!(
                copied_message(language, 2),
                crate::i18n::tr(language, "message.batch_copied"),
                "{language:?}"
            );
        }
        assert_eq!(
            copied_message(Language::Es, 1),
            "Captura copiada como imagen y como archivo."
        );
        assert_eq!(
            copied_message(Language::En, 1),
            "Capture copied as image and as file."
        );
        assert_ne!(
            copied_message(Language::Es, 1),
            copied_message(Language::En, 1)
        );
    }
}
