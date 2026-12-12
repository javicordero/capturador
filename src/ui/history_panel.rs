//! Historial: lista, filtros, restauración, vista previa y limpieza.
//!
//! Movido desde `ui.rs` y reforzado: cada worker ocupa `busy` con un guard
//! RAII (se libera también en pánico o error) y aplica su resultado solo si el
//! ticket con el que arrancó sigue vigente (última petición gana).

use std::cell::RefCell;

use super::*;

/// Ticket de una lectura de la lista del historial: el resultado solo se
/// aplica si la consulta y el filtro siguen siendo los mismos. Si cambiaron,
/// gana la última petición y el worker relanza la lectura con el estado actual.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ListTicket {
    query: String,
    filter: HistoryFilter,
}

thread_local! {
    /// Último refresco de la lista pedido mientras `busy` estaba ocupado.
    ///
    /// `State` no puede crecer en esta tanda (`ui.rs` es de otro worker), así
    /// que el pendiente vive aquí: hay un panel por hilo de UI y cada prueba
    /// corre en su propio hilo. Se consume una sola vez y siempre gana la
    /// petición más reciente (coalescido).
    static PENDING_REFRESH: RefCell<Option<ListTicket>> = const { RefCell::new(None) };
}

fn request_pending_refresh(ticket: ListTicket) {
    PENDING_REFRESH.with(|pending| *pending.borrow_mut() = Some(ticket));
}

fn take_pending_refresh() -> Option<ListTicket> {
    PENDING_REFRESH.with(|pending| pending.borrow_mut().take())
}

/// Ticket de una vista previa de limpieza: selección y retención con las que se
/// calculó. Si cambiaron mientras el worker corría, el plan no se ofrece.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PreviewTicket {
    selection: BTreeSet<u64>,
    retention: preferences::HistoryRetention,
}

impl State {
    #[cfg(test)]
    pub fn history_selected_count(&self) -> usize {
        self.history_selected.len()
    }
    #[cfg(test)]
    pub fn history_entry_selected(&self, id: u64) -> bool {
        self.history_selected.contains(&id)
    }
    #[cfg(test)]
    pub fn toggle_history_entry(&mut self, id: u64) {
        if !self.history_selected.remove(&id) {
            self.history_selected.insert(id);
        }
    }
    #[cfg(test)]
    pub fn select_all_history(&mut self) {
        self.history_selected = self.history_entries.iter().map(|entry| entry.id).collect();
    }
    #[cfg(test)]
    pub fn clear_history_selection(&mut self) {
        self.history_selected.clear();
    }
    pub fn refresh_history(&mut self) {
        if self.busy {
            // No se descarta: se reintenta al terminar la operación en curso
            // (coalescido, la última petición gana).
            request_pending_refresh(self.history_list_ticket());
            return;
        }
        // Esta lectura atiende el pendiente que hubiera.
        take_pending_refresh();
        let Some(panel) = self.handle.clone() else {
            return;
        };
        let history = self.history.clone();
        let ticket = self.history_list_ticket();
        let query = ticket.query.clone();
        let filter = ticket.filter;
        let narrowed = !query.is_empty() || filter.is_active();
        let Some(op) = self.begin_op() else {
            request_pending_refresh(ticket);
            return;
        };
        self.history_notice =
            crate::i18n::tr(self.preferences.language, "message.history_reading").into();
        self.sync_settings_status();
        let worker = thread::Builder::new()
            .name("capturador-history-list".into())
            .spawn(move || {
                let result = (|| -> Result<Vec<HistoryEntry>, String> {
                    let root = history_root()?;
                    let mut guard = history
                        .lock()
                        .map_err(|_| "El historial está bloqueado.".to_string())?;
                    if guard.is_none() {
                        *guard = Some(HistoryService::open(&root).map_err(|e| e.to_string())?);
                    }
                    guard
                        .as_ref()
                        .expect("abierto arriba")
                        .search(&query, &filter)
                        .map_err(|e| e.to_string())
                })();
                panel.update(move |s, _| {
                    s.finish_op(op);
                    if s.apply_history_list(&ticket, narrowed, result) {
                        s.sync_settings_status();
                    } else {
                        // Llegó tarde: gana la última petición.
                        s.refresh_history();
                    }
                    s.retry_pending_history_refresh();
                });
            });
        if let Err(error) = worker {
            self.history_notice = crate::i18n::trf(
                self.preferences.language,
                "message.history_read_failed",
                &[("error", &error.to_string())],
            );
            self.sync_settings_status();
        }
    }
    /// Atiende el último refresco que quedó pendiente mientras `busy` estaba
    /// ocupado. Coalescido: varias peticiones se reducen a la más reciente.
    pub fn retry_pending_history_refresh(&mut self) {
        if take_pending_refresh().is_some() {
            self.refresh_history();
        }
    }
    fn history_list_ticket(&self) -> ListTicket {
        ListTicket {
            query: self.history_edit.text.trim().to_owned(),
            filter: self.history_filter,
        }
    }

    /// Aplica una lectura de la lista si su ticket sigue vigente. Devuelve
    /// `false` cuando llegó tarde y hay que relanzar con el estado actual.
    fn apply_history_list(
        &mut self,
        ticket: &ListTicket,
        narrowed: bool,
        result: Result<Vec<HistoryEntry>, String>,
    ) -> bool {
        if self.history_list_ticket() != *ticket {
            return false;
        }
        match result {
            Ok(entries) => {
                self.history_notice = if narrowed {
                    crate::i18n::trf(
                        self.preferences.language,
                        "message.history_matches",
                        &[("count", &entries.len().to_string())],
                    )
                } else {
                    crate::i18n::trf(
                        self.preferences.language,
                        "message.history_total",
                        &[("count", &entries.len().to_string())],
                    )
                };
                self.history_selected
                    .retain(|id| entries.iter().any(|entry| entry.id == *id));
                // No reconstruir la vista si la lista es idéntica.
                if self.history_entries != entries {
                    self.history_entries = entries;
                }
                self.history_preview = None;
            }
            Err(error) => self.history_notice = format!("Historial: {error}"),
        }
        true
    }

    fn history_preview_ticket(&self) -> PreviewTicket {
        PreviewTicket {
            selection: self.history_selected.clone(),
            retention: self.preferences.history_retention,
        }
    }

    /// Aplica una vista previa si selección y retención no cambiaron.
    /// Devuelve `false` cuando llegó tarde y hay que recalcularla.
    fn apply_history_preview(
        &mut self,
        ticket: &PreviewTicket,
        result: Result<(CleanupPreview, usize, u64, usize), String>,
    ) -> bool {
        if self.history_preview_ticket() != *ticket {
            return false;
        }
        match result {
            Ok((preview, count, bytes, protected)) => {
                self.history_preview = Some(preview);
                self.history_notice = crate::i18n::trf(
                    self.preferences.language,
                    "message.history_preview",
                    &[
                        ("count", &count.to_string()),
                        ("bytes", &bytes.to_string()),
                        ("protected", &protected.to_string()),
                    ],
                );
            }
            Err(error) => {
                self.history_preview = None;
                self.history_notice = format!("Historial: {error}");
            }
        }
        true
    }

    /// Search text currently typed in the history box.
    #[cfg(test)]
    pub fn history_query(&self) -> &str {
        self.history_edit.text.trim()
    }
    /// Whether a search text or a filter narrows the visible history list.
    #[cfg(test)]
    pub fn history_filter_active(&self) -> bool {
        !self.history_query().is_empty() || self.history_filter.is_active()
    }
    /// Includes only copies created in the last 24 hours (the filter is local;
    /// the list refresh reads the store again).
    #[cfg(test)]
    pub fn history_filter_last_day(&mut self) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.history_filter = self
            .history_filter
            .with_since_unix_ms(now.saturating_sub(86_400_000));
        self.refresh_history();
    }
    /// Includes only copies at least 1000 pixels wide (and tall).
    #[cfg(test)]
    pub fn history_filter_large(&mut self) {
        self.history_filter = self
            .history_filter
            .with_min_width(1000)
            .with_min_height(1000);
        self.refresh_history();
    }
    /// Drops every filter but keeps the typed search text.
    #[cfg(test)]
    pub fn clear_history_filter(&mut self) {
        self.history_filter = HistoryFilter::default();
        self.refresh_history();
    }
    /// Copies the selected history entries back into the batch. The history
    /// store is only read; each PNG is copied into the batch's own temporary
    /// store (never the other way around, never overwriting).
    #[cfg(test)]
    pub fn restore_history_selection(&mut self) {
        if self.busy {
            return;
        }
        let ids = self.history_selected.iter().copied().collect::<Vec<_>>();
        if ids.is_empty() {
            self.history_notice =
                crate::i18n::tr(self.preferences.language, "message.history_select_first").into();
            self.sync_settings_status();
            return;
        }
        let Some(panel) = self.handle.clone() else {
            return;
        };
        let history = self.history.clone();
        let store = self.store.clone();
        let Some(op) = self.begin_op() else {
            return;
        };
        self.history_notice =
            crate::i18n::tr(self.preferences.language, "message.history_restoring").into();
        self.sync_settings_status();
        let worker = thread::Builder::new()
            .name("capturador-history-restore".into())
            .spawn(move || {
                let result = (|| -> Result<(Vec<crate::batch::Capture>, usize), String> {
                    let root = history_root()?;
                    let mut guard = history
                        .lock()
                        .map_err(|_| "El historial está bloqueado.".to_string())?;
                    if guard.is_none() {
                        *guard = Some(HistoryService::open(&root).map_err(|e| e.to_string())?);
                    }
                    let service = guard.as_ref().expect("abierto arriba");
                    // Streaming: cada PNG verificado se importa al lote y se
                    // suelta antes de leer el siguiente; el pico de memoria es
                    // como mucho una captura.
                    let mut captures = Vec::new();
                    let mut import_failed = 0_usize;
                    let summary = service.restore_stream(&ids, |restored| {
                        let imported = (|| -> Result<crate::batch::Capture, String> {
                            let mut store = store.lock().map_err(|e| e.to_string())?;
                            if store.is_none() {
                                *store = Some(Store::new()?);
                            }
                            store
                                .as_mut()
                                .expect("abierto arriba")
                                .import_png(&restored.bytes)
                        })();
                        match imported {
                            Ok(capture) => captures.push(capture),
                            Err(_) => import_failed += 1,
                        }
                    });
                    Ok((captures, summary.failed.len() + import_failed))
                })();
                panel.update(move |s, _| {
                    s.finish_op(op);
                    match result {
                        Ok((captures, failed)) => {
                            let mut adopted = 0;
                            for capture in captures {
                                if s.batch.adopt(capture, true) {
                                    adopted += 1;
                                }
                            }
                            s.sync_hud();
                            s.sync_gallery();
                            s.history_notice = if failed == 0 {
                                crate::i18n::trf(
                                    s.preferences.language,
                                    "message.history_adopted",
                                    &[("adopted", &adopted.to_string())],
                                )
                            } else {
                                crate::i18n::trf(
                                    s.preferences.language,
                                    "message.history_adopted_partial",
                                    &[
                                        ("adopted", &adopted.to_string()),
                                        ("failed", &failed.to_string()),
                                    ],
                                )
                            };
                            if adopted > 0 {
                                s.publish(crate::clipboard::sequence());
                            }
                        }
                        Err(error) => s.history_notice = format!("Historial: {error}"),
                    }
                    s.sync_settings_status();
                    s.retry_pending_history_refresh();
                });
            });
        if let Err(error) = worker {
            self.history_notice = crate::i18n::trf(
                self.preferences.language,
                "message.history_restore_failed",
                &[("error", &error.to_string())],
            );
            self.sync_settings_status();
        }
    }
    /// Builds a one-shot cleanup preview for the panel's history action:
    /// with an explicit selection it previews that deletion, without one it
    /// plans the configured retention. Nothing is deleted until
    /// [`Self::confirm_history_cleanup`] consumes that preview.
    pub fn preview_history_delete(&mut self) {
        if self.busy {
            return;
        }
        let selection = self.history_selected.clone();
        let retention = self.preferences.history_retention;
        let Some(panel) = self.handle.clone() else {
            return;
        };
        let history = self.history.clone();
        let ticket = self.history_preview_ticket();
        let Some(op) = self.begin_op() else {
            return;
        };
        self.history_notice =
            crate::i18n::tr(self.preferences.language, "message.history_previewing").into();
        self.sync_settings_status();
        let worker = thread::Builder::new()
            .name("capturador-history-preview".into())
            .spawn(move || {
                let result = (|| -> Result<(CleanupPreview, usize, u64, usize), String> {
                    let root = history_root()?;
                    let mut guard = history
                        .lock()
                        .map_err(|_| "El historial está bloqueado.".to_string())?;
                    if guard.is_none() {
                        *guard = Some(HistoryService::open(&root).map_err(|e| e.to_string())?);
                    }
                    let preview = preview_history(
                        guard.as_mut().expect("abierto arriba"),
                        &selection,
                        retention,
                    )?;
                    let count = preview.candidate_ids().len();
                    let bytes = preview.bytes_to_free();
                    let protected = preview.plan().protected.len();
                    Ok((preview, count, bytes, protected))
                })();
                panel.update(move |s, _| {
                    s.finish_op(op);
                    if s.apply_history_preview(&ticket, result) {
                        s.sync_settings_status();
                    } else {
                        // La selección o la retención cambiaron: se recalcula.
                        s.preview_history_delete();
                    }
                    s.retry_pending_history_refresh();
                });
            });
        if let Err(error) = worker {
            self.history_notice = crate::i18n::trf(
                self.preferences.language,
                "message.history_preview_failed",
                &[("error", &error.to_string())],
            );
            self.sync_settings_status();
        }
    }
    /// Executes exactly the pending preview with the explicit confirmation the
    /// history API requires. The preview is single-use.
    pub fn confirm_history_cleanup(&mut self) {
        if self.busy {
            return;
        }
        let Some(preview) = self.history_preview.take() else {
            self.history_notice =
                crate::i18n::tr(self.preferences.language, "message.history_no_preview").into();
            self.sync_settings_status();
            return;
        };
        // Conservative guard: without leases for pinned windows and the
        // active batch, no candidate can be proven free, so a candidate is
        // never deleted while either exists. The preview stays pending.
        let pins_open = self.pins.as_ref().map_or(0, |pins| pins.open_count());
        let batch_count = self.batch.count();
        if !preview.is_empty()
            && let Some(reason) = cleanup_guard(pins_open, batch_count)
        {
            let ids = preview.candidate_ids();
            let shown = ids
                .iter()
                .take(8)
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            let more = if ids.len() > 8 { "…" } else { "" };
            let ids_text = format!("{shown}{more}");
            let bytes_text = preview.bytes_to_free().to_string();
            self.history_notice = crate::i18n::trf(
                self.preferences.language,
                "message.history_guard",
                &[
                    ("reason", reason.as_str()),
                    ("ids", ids_text.as_str()),
                    ("bytes", bytes_text.as_str()),
                ],
            );
            self.history_preview = Some(preview);
            self.sync_settings_status();
            return;
        }
        let Some(panel) = self.handle.clone() else {
            self.history_preview = Some(preview);
            self.sync_settings_status();
            return;
        };
        let history = self.history.clone();
        let lang = self.preferences.language;
        let Some(op) = self.begin_op() else {
            self.history_preview = Some(preview);
            return;
        };
        self.history_notice = crate::i18n::tr(lang, "message.history_deleting").into();
        self.sync_settings_status();
        let worker = thread::Builder::new()
            .name("capturador-history-cleanup".into())
            .spawn(move || {
                let result = (|| -> Result<(String, Vec<HistoryEntry>), String> {
                    let root = history_root()?;
                    let mut guard = history
                        .lock()
                        .map_err(|_| "El historial está bloqueado.".to_string())?;
                    if guard.is_none() {
                        *guard = Some(HistoryService::open(&root).map_err(|e| e.to_string())?);
                    }
                    let service = guard.as_mut().expect("abierto arriba");
                    let report = service
                        .execute_cleanup(preview, ConfirmExplicitDeletion::explicit())
                        .map_err(|e| e.to_string())?;
                    let entries = service.list_newest_first().map_err(|e| e.to_string())?;
                    let deleted = report.deleted_ids.len().to_string();
                    let bytes = report.bytes_freed.to_string();
                    let skipped = report.skipped.len().to_string();
                    Ok((
                        crate::i18n::trf(
                            lang,
                            "message.history_deleted",
                            &[
                                ("deleted", deleted.as_str()),
                                ("bytes", bytes.as_str()),
                                ("skipped", skipped.as_str()),
                            ],
                        ),
                        entries,
                    ))
                })();
                panel.update(move |s, _| {
                    s.finish_op(op);
                    match result {
                        Ok((summary, entries)) => {
                            s.history_notice = summary;
                            s.history_entries = entries;
                            s.history_selected.clear();
                        }
                        Err(error) => s.history_notice = format!("Historial: {error}"),
                    }
                    s.sync_settings_status();
                    s.retry_pending_history_refresh();
                });
            });
        if let Err(error) = worker {
            self.history_notice = crate::i18n::trf(
                self.preferences.language,
                "message.history_execute_failed",
                &[("error", &error.to_string())],
            );
            self.sync_settings_status();
        }
    }
}

fn history_root() -> Result<PathBuf, String> {
    preferences::app_data_root()
        .map(|root| root.join("History"))
        .map_err(|error| format!("No se encontró la carpeta del historial: {error}"))
}
pub(super) fn preview_history(
    service: &mut HistoryService,
    selection: &BTreeSet<u64>,
    retention: preferences::HistoryRetention,
) -> Result<CleanupPreview, String> {
    if selection.is_empty() {
        service
            .preview_retention(retention)
            .map_err(|e| e.to_string())
    } else {
        let ids = selection.iter().copied().collect::<Vec<_>>();
        service.preview_delete(&ids).map_err(|e| e.to_string())
    }
}
pub(super) fn cleanup_guard(pins_open: usize, batch_count: usize) -> Option<String> {
    match (pins_open, batch_count) {
        (0, 0) => None,
        (pins, 0) => Some(format!("hay {pins} capturas fijadas abiertas")),
        (0, batch) => Some(format!("el lote activo tiene {batch} capturas")),
        (pins, batch) => Some(format!(
            "hay {pins} capturas fijadas abiertas y {batch} en el lote activo"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64) -> HistoryEntry {
        HistoryEntry {
            id,
            created_unix_ms: id,
            width: 2,
            height: 1,
            bytes: 10,
            checksum: "00000000".into(),
            origin_name: format!("{id}.png"),
        }
    }

    #[test]
    fn list_result_applies_only_while_its_ticket_is_current() {
        let mut state = State::default();
        state.history_entries = vec![entry(1)];
        state.history_selected.insert(1);
        state.history_edit.text = "uno".into();
        let ticket = state.history_list_ticket();

        // Otra petición cambió la consulta: el resultado viejo se descarta.
        state.history_edit.text = "dos".into();
        assert!(!state.apply_history_list(&ticket, true, Ok(vec![entry(2)])));
        assert_eq!(state.history_entries, vec![entry(1)]);
        assert!(state.history_selected.contains(&1));
        assert!(state.history_notice.is_empty());

        // La petición vigente sí se aplica y poda la selección que ya no está.
        let current = state.history_list_ticket();
        assert!(state.apply_history_list(&current, true, Ok(vec![entry(2)])));
        assert_eq!(state.history_entries, vec![entry(2)]);
        assert!(state.history_selected.is_empty());
        assert!(state.history_notice.contains('1'));
    }

    #[test]
    fn preview_result_is_dropped_when_selection_or_retention_changed() {
        let mut state = State::default();
        state.history_selected.insert(1);
        let ticket = state.history_preview_ticket();

        state.history_selected.insert(2);
        assert!(!state.apply_history_preview(&ticket, Err("tarde".into())));
        assert!(state.history_notice.is_empty());

        let current = state.history_preview_ticket();
        state.preferences.history_retention.max_entries = Some(1);
        assert!(!state.apply_history_preview(&current, Err("tarde".into())));

        let current = state.history_preview_ticket();
        assert!(state.apply_history_preview(&current, Err("fallo".into())));
        assert!(state.history_notice.contains("fallo"));
    }

    /// Un refresco pedido con `busy` ocupado no se pierde: queda pendiente,
    /// varias peticiones se reducen a la última y se consume al reintentar.
    #[test]
    fn pending_refresh_is_coalesced_and_retried_when_busy_ends() {
        take_pending_refresh();
        let mut state = State::default();
        let op = state.begin_op().expect("libre");
        state.history_edit.text = "uno".into();
        state.refresh_history();
        state.history_edit.text = "dos".into();
        state.refresh_history();
        let pending = take_pending_refresh().expect("no se descartó");
        assert_eq!(pending.query, "dos", "gana la última petición");

        // Mientras siga ocupado, el reintento conserva la petición.
        request_pending_refresh(pending);
        state.retry_pending_history_refresh();
        assert!(take_pending_refresh().is_some(), "busy la conserva");

        // Al liberar la operación, el reintento la consume una sola vez.
        state.finish_op(op);
        state.retry_pending_history_refresh();
        assert!(take_pending_refresh().is_none(), "se atiende una vez");
    }
}
