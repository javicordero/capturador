//! Guardado del lote: diálogo nativo y escritura de PNG.
//!
//! Movido desde `ui.rs` sin cambios de lógica.

use super::*;

impl State {
    /// One capture uses a file dialog; a batch uses a folder dialog.
    fn save_dialog_is_file(count: usize) -> bool {
        count == 1
    }
    pub fn save(&mut self, tx: &mut Tx) {
        if self.busy {
            return;
        }
        if self.batch.count() == 0 {
            self.message = crate::hotkeys::NO_CAPTURES_NOTICE.into();
            return;
        }
        let paths = self.batch.paths();
        let suggested_name = self
            .batch
            .last()
            .and_then(|capture| self.suggested_name(capture));
        self.save_paths(paths, suggested_name, tx);
    }
    /// Nombre que el diálogo de guardado propone para una captura con la
    /// plantilla estándar. Lo comparten panel y galería para que ambos diálogos
    /// propongan lo mismo.
    pub(super) fn suggested_name(&self, capture: &crate::batch::Capture) -> Option<String> {
        let name = crate::naming::CaptureName {
            id: capture.id,
            unix_seconds: capture
                .created
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            width: capture.dimensions.0,
            height: capture.dimensions.1,
        };
        crate::naming::filename(crate::naming::DEFAULT_TEMPLATE, name).ok()
    }
    /// Flujo de guardado compartido: una captura pide un archivo; varias, una
    /// carpeta. `busy` se marca antes de abrir el diálogo nativo y lo limpia
    /// cada salida de su respuesta, igual que hacía la versión solo del panel.
    pub(super) fn save_paths(
        &mut self,
        paths: Vec<PathBuf>,
        suggested_name: Option<String>,
        tx: &mut Tx,
    ) {
        if self.busy || paths.is_empty() {
            return;
        }
        // El diálogo nativo necesita una ventana visible: con el panel oculto
        // (lo normal tras capturar, cuando la acción viene del aviso o de una
        // fijada) la petición queda esperando y el botón parece no hacer nada.
        if !self.panel_visibility.is_visible() {
            self.apply_panel(crate::panel_state::Event::ShowRequested(
                crate::panel_state::Reason::Action,
            ));
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        // El guard ocupa `busy` mientras el diálogo o el worker estén vivos y
        // lo libera también si el hilo de guardado entra en pánico.
        let Some(op) = self.begin_op() else {
            return;
        };
        let single = Self::save_dialog_is_file(paths.len());
        let options = FileDialogOptions {
            title: if single {
                "Guardar captura PNG".into()
            } else {
                "Elegir destino del lote".into()
            },
            file_name: if single { suggested_name } else { None },
            ..FileDialogOptions::default()
        }
        .filter("Imagen PNG", &["png"])
        .add_to_recent(false);
        let answer = move |s: &mut Self, reply: rune::FileDialogResult, _: &mut Tx| match reply {
            Ok(Some(target)) => {
                let target: PathBuf = target;
                let worker =
                    thread::Builder::new()
                        .name("capturador-save".into())
                        .spawn(move || {
                            // Se suelta al final del worker, también en error o pánico.
                            let _busy = op;
                            let result = if single {
                                batch::save_one(&paths[0], &target)
                                    .map(|p| format!("Guardada: {}", p.display()))
                            } else {
                                batch::save_many(&paths, &target).map(|saved| {
                                    format!("Guardados {} PNG en {}", saved.len(), target.display())
                                })
                            };
                            handle.update(move |s, _| {
                                s.message = result.unwrap_or_else(|e| {
                                    crate::i18n::trf(
                                        s.preferences.language,
                                        "message.save_failed",
                                        &[("error", &e.to_string())],
                                    )
                                });
                            });
                        });
                if let Err(e) = worker {
                    // Si el hilo no arrancó, su closure (y el guard) se soltó:
                    // el fin de la operación llega encolado al hilo de UI.
                    s.message = crate::i18n::trf(
                        s.preferences.language,
                        "message.save_start_failed",
                        &[("error", &e.to_string())],
                    );
                }
            }
            Ok(None) => {
                s.finish_op(op);
                s.message = "Guardado cancelado.".into();
            }
            Err(e) => {
                s.finish_op(op);
                s.message = crate::i18n::trf(
                    s.preferences.language,
                    "message.save_dialog_unavailable",
                    &[("error", &e.to_string())],
                );
            }
        };
        if single {
            tx.save_file(options, answer);
        } else {
            tx.open_folder(options, answer);
        }
    }
}
