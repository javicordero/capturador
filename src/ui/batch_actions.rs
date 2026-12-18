//! Acciones sobre el lote del panel: selección, miniaturas, combinar y fijar.
//!
//! Movido desde `ui.rs` sin cambios de lógica.

use super::*;
use crate::batch::CombineTicket;

/// Resultado del trabajador de combinar, listo para aplicarse en el hilo de UI.
struct CombineReport {
    ticket: CombineTicket,
    sources: usize,
    outcome: Result<batch::Capture, String>,
}

/// Mensaje de fallo cuando el trabajador termina sin entregar su informe.
const COMBINE_PANIC: &str = "la operación de combinar terminó inesperadamente";

/// Guard RAII del trabajador: si el cuerpo termina sin entregar un informe
/// (error no controlado o pánico), el `Drop` entrega un fallo para que `busy`
/// se libere en el hilo de UI. Nunca deja la interfaz bloqueada.
struct CombineGuard<F: FnMut(CombineReport)> {
    ticket: CombineTicket,
    sources: usize,
    deliver: Option<F>,
}

impl<F: FnMut(CombineReport)> CombineGuard<F> {
    fn new(ticket: CombineTicket, sources: usize, deliver: F) -> Self {
        Self {
            ticket,
            sources,
            deliver: Some(deliver),
        }
    }

    /// Entrega el informe real y desarma el guard.
    fn finish(mut self, outcome: Result<batch::Capture, String>) {
        if let Some(mut deliver) = self.deliver.take() {
            deliver(CombineReport {
                ticket: self.ticket,
                sources: self.sources,
                outcome,
            });
        }
    }
}

impl<F: FnMut(CombineReport)> Drop for CombineGuard<F> {
    fn drop(&mut self) {
        let Some(mut deliver) = self.deliver.take() else {
            return;
        };
        deliver(CombineReport {
            ticket: self.ticket,
            sources: self.sources,
            outcome: Err(COMBINE_PANIC.into()),
        });
    }
}

/// Trabajo pesado de combinar, siempre fuera del hilo de UI: decodifica los
/// PNG, combina, codifica una sola vez e importa la imagen ya decodificada.
fn combine_into_store(
    paths: &[PathBuf],
    layout: crate::combine::CombineLayout,
    store: &Arc<Mutex<Option<Store>>>,
) -> Result<batch::Capture, String> {
    let image = crate::combine::combine_from_paths(
        paths,
        layout,
        &crate::combine::MemoryLimits::default(),
    )?;
    let mut guard = store
        .lock()
        .map_err(|_| "El almacén del lote está bloqueado.".to_string())?;
    if guard.is_none() {
        *guard = Some(Store::new()?);
    }
    guard
        .as_mut()
        .expect("abierto arriba")
        .record(image.width(), image.height(), image.into_raw())
}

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
            pins.open_with_language(path.clone(), self.preferences.language);
        }
        // La fijada sustituye a la previsualización flotante: al pulsar fijar
        // no debe quedar la misma captura dos veces en pantalla.
        if let Some(toast) = &self.toast {
            let target = path;
            toast.update_if(move |stack, _| {
                super::notices::dismiss_capture_toast_path(stack, &target)
            });
        }
    }
    /// Acción emitida por la barra de una ventana fijada. Reutiliza los mismos
    /// flujos que la barra de captura del aviso: guardar, copiar, copiar ruta,
    /// mostrar en carpeta, abrir y quitar del lote.
    pub(super) fn apply_pin_action(
        &mut self,
        path: PathBuf,
        command: crate::pin::PinCommand,
        tx: &mut Tx,
    ) {
        if self.busy {
            return;
        }
        use crate::pin::PinCommand;
        match command {
            PinCommand::Save => {
                let suggested = self
                    .batch
                    .entries()
                    .find(|capture| capture.path == path)
                    .and_then(|capture| self.suggested_name(capture));
                self.save_paths(vec![path], suggested, tx);
            }
            PinCommand::Copy => {
                let sequence = crate::clipboard::sequence();
                self.publish_paths(vec![path.clone()], path, sequence);
            }
            PinCommand::CopyPath => self.copy_paths(vec![path]),
            PinCommand::ShowInFolder => {
                self.show_capture_in_folder(&path, toast::show_in_folder);
            }
            PinCommand::Open => {
                self.open_capture(&path, toast::open_in_default_app);
            }
            PinCommand::Remove => {
                let Some(id) = self
                    .batch
                    .entries()
                    .find(|capture| capture.path == path)
                    .map(|capture| capture.id)
                else {
                    return;
                };
                self.apply_gallery_action(gallery::Action::Remove(vec![id]), tx);
            }
            PinCommand::Unpin => {}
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
    /// El trabajo pesado (decodificar, combinar, codificar, escribir y
    /// `fsync`) corre en un hilo propio; el hilo de UI solo marca `busy` y
    /// aplica el resultado. Una generación descarta resultados viejos y un
    /// guard RAII libera `busy` incluso si el trabajador entra en pánico.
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
        let ticket = self.batch.begin_combine();
        let sources = paths.len();
        let Some(handle) = self.handle.clone() else {
            // Sin runtime (pruebas headless): mismo trabajo y mismas guardas,
            // en línea, porque no hay hilo de UI que bloquear.
            self.busy = true;
            let outcome: Result<batch::Capture, String> =
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    combine_into_store(&paths, layout, &self.store)
                })) {
                    Ok(outcome) => outcome,
                    Err(_) => Err(COMBINE_PANIC.into()),
                };
            self.apply_combine_outcome(CombineReport {
                ticket,
                sources,
                outcome,
            });
            return;
        };
        self.busy = true;
        let store = self.store.clone();
        let worker = thread::Builder::new()
            .name("capturador-combine".into())
            .spawn(move || {
                let deliver = move |report: CombineReport| {
                    handle.update(move |s, _| s.apply_combine_outcome(report));
                };
                let guard = CombineGuard::new(ticket, sources, deliver);
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    combine_into_store(&paths, layout, &store)
                })) {
                    Ok(outcome) => guard.finish(outcome),
                    // El Drop del guard entrega el fallo y libera `busy`.
                    Err(_) => drop(guard),
                }
            });
        if let Err(error) = worker {
            self.busy = false;
            self.retry_pending_history_refresh();
            self.message = crate::i18n::trf(
                self.preferences.language,
                "message.combine_failed",
                &[("error", &error.to_string())],
            );
        }
    }

    /// Aplica en el hilo de UI el informe de un trabajador de combinar.
    ///
    /// Un informe de una generación anterior se ignora por completo: no toca
    /// `busy` ni el mensaje de la operación vigente. Si el lote cambió desde
    /// que arrancó, `busy` se libera pero el resultado se descarta para no
    /// sobrescribir el estado actual.
    ///
    /// Política del PNG ya importado: solo se adopta si el resultado sigue
    /// vigente. Cualquier resultado descartado (generación vieja, lote
    /// cambiado o id ya presente) se borra del almacén en vez de quedar
    /// huérfano; nunca se borra un archivo que el lote referencie ni uno
    /// ajeno al almacén.
    ///
    /// Límite conocido de `busy`: el guard RAII cubre errores y pánicos, y
    /// mientras el bucle de eventos vive `AppHandle::update` entrega todas
    /// las actualizaciones en orden. Una pérdida total de la actualización
    /// implica que la aplicación se está cerrando (donde `busy` ya no
    /// gobierna nada) o un trabajador que nunca retorna; este último no se
    /// distingue de una combinación legítimamente lenta sin arriesgar dos
    /// operaciones a la vez, así que no hay recuperación por tiempo.
    fn apply_combine_outcome(&mut self, report: CombineReport) {
        let CombineReport {
            ticket,
            sources,
            outcome,
        } = report;
        if !self.batch.combine_owns(ticket) {
            // Otra operación tomó el relevo: ni `busy` ni el mensaje son
            // nuestros, pero el PNG importado no puede quedarse ahí.
            self.discard_combine_outcome(outcome);
            return;
        }
        self.busy = false;
        self.retry_pending_history_refresh();
        if !self.batch.combine_is_current(ticket) {
            self.discard_combine_outcome(outcome);
            return;
        }
        match outcome {
            Ok(capture) => {
                let discarded = capture.clone();
                if self.batch.adopt(capture, true) {
                    self.sync_hud();
                    self.sync_gallery();
                    self.message = crate::i18n::trf(
                        self.preferences.language,
                        "message.combined",
                        &[("count", &sources.to_string())],
                    );
                } else {
                    // El id ya estaba en el lote: este PNG no se adoptó.
                    self.discard_combine_capture(&discarded);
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

    /// Descarta el PNG de un informe que no se aplicará.
    fn discard_combine_outcome(&self, outcome: Result<batch::Capture, String>) {
        if let Ok(capture) = outcome {
            self.discard_combine_capture(&capture);
        }
    }

    /// Borra del almacén un PNG combinado que no llegó al lote.
    ///
    /// Nunca borra un archivo referenciado por el lote (misma ruta) y solo el
    /// almacén puede decidir si la ruta es suya ([Store::discard]): un
    /// archivo del usuario nunca se toca. Un id repetido no protege el
    /// archivo: el PNG nuevo tiene ruta propia y el lote no lo referencia.
    /// Si el almacén está ocupado por otro trabajador, la limpieza espera en
    /// un hilo corto para no bloquear el hilo de UI ni perder el archivo.
    fn discard_combine_capture(&self, capture: &batch::Capture) {
        if self.batch.entries().any(|item| item.path == capture.path) {
            return;
        }
        let capture = capture.clone();
        let store = self.store.clone();
        if let Ok(mut guard) = store.try_lock() {
            if let Some(store) = guard.as_mut() {
                store.discard(&capture);
            }
            return;
        }
        // Almacén ocupado (otro combinar importando): la limpieza corre
        // aparte; el hilo de UI no espera un fsync ajeno.
        let _ = thread::Builder::new()
            .name("capturador-discard".into())
            .spawn(move || {
                if let Ok(mut guard) = store.lock()
                    && let Some(store) = guard.as_mut()
                {
                    store.discard(&capture);
                }
            });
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::batch::Capture;
    use std::path::Path;
    use std::time::UNIX_EPOCH;

    fn capture(id: u64, path: PathBuf) -> Capture {
        Capture {
            id,
            created: UNIX_EPOCH,
            dimensions: (1, 1),
            path,
        }
    }

    fn scratch(tag: &str) -> PathBuf {
        let temp = std::env::temp_dir();
        let preferred = temp.join("opencode");
        let base = if preferred.is_dir() { preferred } else { temp };
        let unique = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = base.join(format!(
            "capturador-combine-{}-{unique}-{tag}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn files_under(root: &Path) -> usize {
        let mut count = 0;
        let mut pending = vec![root.to_path_buf()];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    count += 1;
                }
            }
        }
        count
    }

    #[test]
    fn a_current_success_adopts_the_combined_capture_and_clears_busy() {
        let mut state = State::default();
        let ticket = state.batch.begin_combine();
        state.busy = true;

        state.apply_combine_outcome(CombineReport {
            ticket,
            sources: 2,
            outcome: Ok(capture(7, "Captura-7.png".into())),
        });

        assert!(!state.busy);
        assert_eq!(state.batch.count(), 1);
        assert_eq!(state.batch.last().map(|item| item.id), Some(7));
        assert!(
            state.message.contains("2 capturas combinadas"),
            "{}",
            state.message
        );
    }

    #[test]
    fn a_failed_combine_clears_busy_and_keeps_the_batch() {
        let mut state = State::default();
        state
            .batch
            .complete(capture(1, "Captura-1.png".into()), true);
        let before = state.batch.paths();
        let ticket = state.batch.begin_combine();
        state.busy = true;

        state.apply_combine_outcome(CombineReport {
            ticket,
            sources: 2,
            outcome: Err("PNG inválido".into()),
        });

        assert!(!state.busy);
        assert_eq!(state.batch.paths(), before);
        assert!(state.message.contains("PNG inválido"), "{}", state.message);
    }

    #[test]
    fn a_result_from_a_changed_batch_is_discarded_without_overwriting_the_message() {
        let mut state = State::default();
        let ticket = state.batch.begin_combine();
        state.busy = true;
        state.message = "mensaje actual".into();
        state
            .batch
            .complete(capture(2, "Captura-2.png".into()), true);
        let before = state.batch.paths();

        state.apply_combine_outcome(CombineReport {
            ticket,
            sources: 2,
            outcome: Ok(capture(9, "Captura-9.png".into())),
        });

        assert!(!state.busy, "el busy de esta operación sí se libera");
        assert_eq!(state.batch.paths(), before, "el lote actual no se toca");
        assert_eq!(state.message, "mensaje actual");
    }

    #[test]
    fn a_result_from_an_older_generation_does_not_touch_the_new_busy() {
        let mut state = State::default();
        let old = state.batch.begin_combine();
        let _new = state.batch.begin_combine();
        state.busy = true;
        state.message = "nueva operación".into();

        state.apply_combine_outcome(CombineReport {
            ticket: old,
            sources: 2,
            outcome: Err("viejo".into()),
        });

        assert!(
            state.busy,
            "un informe viejo no libera el busy de la operación nueva"
        );
        assert_eq!(state.message, "nueva operación");
        assert_eq!(state.batch.count(), 0);
    }

    #[test]
    fn a_panicking_worker_still_clears_busy_through_the_guard() {
        let mut state = State::default();
        let ticket = state.batch.begin_combine();
        state.busy = true;

        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = CombineGuard::new(ticket, 2, |report| {
                state.apply_combine_outcome(report);
            });
            panic!("fallo simulado del trabajador de combinar");
        }));

        assert!(panicked.is_err());
        assert!(
            !state.busy,
            "el guard RAII debe liberar busy tras el pánico"
        );
        assert!(
            state.message.contains("inesperadamente"),
            "{}",
            state.message
        );
    }

    #[test]
    fn combine_batch_imports_the_decoded_result_and_adopts_it() {
        let root = scratch("ok");
        let mut store = Store::at(&root).unwrap();
        let first = store.record(2, 1, &[255; 8]).unwrap();
        let second = store.record(2, 1, &[128; 8]).unwrap();
        let mut state = State::default();
        state.batch.complete(first, true);
        state.batch.complete(second, true);
        state.store = Arc::new(Mutex::new(Some(store)));

        state.combine_batch(crate::combine::CombineLayout::Vertical);

        assert!(!state.busy);
        assert_eq!(state.batch.count(), 3);
        let combined = state.batch.last().unwrap();
        assert_eq!(combined.dimensions, (2, 2));
        assert_eq!(combined.id, 3);
        assert!(
            state.message.contains("2 capturas combinadas"),
            "{}",
            state.message
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_invalid_png_clears_busy_and_leaves_the_store_untouched() {
        let root = scratch("invalid");
        let store = Store::at(&root).unwrap();
        let first = root.join("roto-1.png");
        let second = root.join("roto-2.png");
        std::fs::write(&first, b"no soy un PNG").unwrap();
        std::fs::write(&second, b"tampoco").unwrap();
        let mut state = State::default();
        state.batch.complete(capture(1, first), true);
        state.batch.complete(capture(2, second), true);
        state.store = Arc::new(Mutex::new(Some(store)));

        state.combine_batch(crate::combine::CombineLayout::Vertical);

        assert!(!state.busy);
        assert_eq!(state.batch.count(), 2, "el lote no cambia");
        assert_eq!(files_under(&root), 2, "el almacén no recibe archivos");
        assert!(
            state.message.contains("No se pudo combinar"),
            "{}",
            state.message
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Un resultado que llega tarde no cambia lo visible y no deja el PNG
    /// importado huérfano en el almacén.
    #[test]
    fn a_stale_combine_result_is_discarded_without_orphans_or_visible_changes() {
        let root = scratch("stale");
        let mut store = Store::at(&root).unwrap();
        let first = store.record(2, 1, &[255; 8]).unwrap();
        let second = store.record(2, 1, &[128; 8]).unwrap();
        let mut state = State::default();
        state.batch.complete(first, true);
        state.batch.complete(second, true);
        state.store = Arc::new(Mutex::new(Some(store)));

        let combined = state
            .store
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .import_image(&image::RgbaImage::from_raw(2, 1, vec![9; 8]).unwrap())
            .unwrap();
        let path = combined.path.clone();
        assert!(path.is_file());

        // El lote cambió después de arrancar: el testigo deja de ser actual.
        let ticket = state.batch.begin_combine();
        state
            .batch
            .complete(capture(99, "Captura-99.png".into()), true);
        let visible = state.batch.paths();
        let files = files_under(&root);
        state.busy = true;

        state.apply_combine_outcome(CombineReport {
            ticket,
            sources: 2,
            outcome: Ok(combined),
        });

        assert!(!state.busy, "esta operación sí era la dueña del busy");
        assert_eq!(state.batch.paths(), visible, "lo visible no cambia");
        assert!(!path.exists(), "el PNG descartado no queda huérfano");
        assert_eq!(files_under(&root), files - 1, "solo se borró el descartado");
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Una generación más nueva manda: el informe viejo se descarta, no toca
    /// el busy/mensaje de la operación vigente y tampoco deja su PNG.
    #[test]
    fn a_result_from_an_older_generation_is_discarded_without_touching_the_new_busy() {
        let root = scratch("stale-generation");
        let mut store = Store::at(&root).unwrap();
        let first = store.record(1, 1, &[1, 2, 3, 255]).unwrap();
        let mut state = State::default();
        state.batch.complete(first, true);
        state.store = Arc::new(Mutex::new(Some(store)));

        let combined = state
            .store
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .import_image(&image::RgbaImage::from_raw(1, 1, vec![7, 7, 7, 255]).unwrap())
            .unwrap();
        let path = combined.path.clone();
        let old = state.batch.begin_combine();
        let _new = state.batch.begin_combine();
        state.busy = true; // la operación nueva
        state.message = "nueva operación".into();

        state.apply_combine_outcome(CombineReport {
            ticket: old,
            sources: 2,
            outcome: Ok(combined),
        });

        assert!(state.busy, "un informe viejo no libera el busy nuevo");
        assert_eq!(state.message, "nueva operación");
        assert!(!path.exists(), "el PNG viejo tampoco queda huérfano");
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// El descarte nunca borra un PNG que el lote referencia ni un archivo
    /// ajeno al almacén.
    #[test]
    fn a_discarded_result_never_deletes_referenced_or_foreign_files() {
        let root = scratch("safe-discard");
        let mut store = Store::at(&root).unwrap();
        let kept = store.record(1, 1, &[4, 5, 6, 255]).unwrap();
        let mut state = State::default();
        state.batch.complete(kept.clone(), true);
        state.store = Arc::new(Mutex::new(Some(store)));

        let ticket = state.batch.begin_combine();
        state
            .batch
            .complete(capture(50, "Captura-50.png".into()), true);
        state.busy = true;
        state.apply_combine_outcome(CombineReport {
            ticket,
            sources: 2,
            outcome: Ok(kept.clone()),
        });
        assert!(kept.path.is_file(), "un PNG del lote no se toca nunca");

        let foreign = root.join("del-usuario.png");
        std::fs::write(&foreign, b"del usuario").unwrap();
        let ticket = state.batch.begin_combine();
        state
            .batch
            .complete(capture(51, "Captura-51.png".into()), true);
        state.busy = true;
        state.apply_combine_outcome(CombineReport {
            ticket,
            sources: 2,
            outcome: Ok(capture(52, foreign.clone())),
        });
        assert_eq!(std::fs::read(&foreign).unwrap(), b"del usuario");
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Un id ya presente impide adoptar; el PNG nuevo (ruta distinta) se
    /// descarta igualmente en vez de quedar huérfano.
    #[test]
    fn a_result_with_an_id_already_in_the_batch_is_discarded_without_orphans() {
        let root = scratch("duplicate-id");
        let mut store = Store::at(&root).unwrap();
        let existing = store.record(1, 1, &[1, 2, 3, 255]).unwrap();
        let mut state = State::default();
        state.batch.complete(existing.clone(), true);
        state.store = Arc::new(Mutex::new(Some(store)));

        let imported = state
            .store
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .import_image(&image::RgbaImage::from_raw(1, 1, vec![9, 9, 9, 255]).unwrap())
            .unwrap();
        // El almacén real no repite ids; se fuerza la colisión que puede
        // darse al mezclar capturas de otro almacén (p. ej. historial).
        let duplicate = Capture {
            id: existing.id,
            ..imported
        };
        let path = duplicate.path.clone();
        let ticket = state.batch.begin_combine();
        state.busy = true;

        state.apply_combine_outcome(CombineReport {
            ticket,
            sources: 2,
            outcome: Ok(duplicate),
        });

        assert!(!state.busy);
        assert_eq!(state.batch.count(), 1, "no se duplica el id");
        assert!(!path.exists(), "el PNG no adoptado no queda huérfano");
        assert!(existing.path.is_file(), "el PNG del lote sigue intacto");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
