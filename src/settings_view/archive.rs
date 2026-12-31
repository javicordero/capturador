//! Apartado Archivos: retención del historial y copias (actualizar,
//! previsualizar y confirmar borrado).
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use super::texts::{base_row, button_label, card, ui_label};
use super::*;
use crate::preferences::HistoryRetention;
use crate::settings::{Settings, SettingsAction};
use crate::settings_texts::Lang;
use rune_settings::Tone;
use std::borrow::Cow;

/// Campo numérico opcional de [`HistoryRetention`] editado como lista.
#[derive(Clone, Copy)]
pub(super) enum RetentionField {
    Age,
    Entries,
    TotalMb,
}

impl RetentionField {
    fn get(self, retention: HistoryRetention) -> Option<u32> {
        match self {
            Self::Age => retention.max_age_days,
            Self::Entries => retention.max_entries,
            Self::TotalMb => retention.max_total_mb,
        }
    }

    fn set(self, retention: &mut HistoryRetention, value: Option<u32>) {
        match self {
            Self::Age => retention.max_age_days = value,
            Self::Entries => retention.max_entries = value,
            Self::TotalMb => retention.max_total_mb = value,
        }
    }

    fn label(self, state: &SettingsViewState, value: Option<u32>) -> String {
        match (self, value) {
            (Self::Age, None) => ui_label(state, "settings.retention.never", "Sin límite"),
            (_, None) => ui_label(state, "settings.retention.no_limit", "Sin límite"),
            (Self::Age, Some(days)) => match state.lang {
                Lang::Es => format!("{days} días"),
                Lang::En => format!("{days} days"),
            },
            (Self::Entries, Some(entries)) => match state.lang {
                Lang::Es => format!("{entries} capturas"),
                Lang::En => format!("{entries} captures"),
            },
            (Self::TotalMb, Some(mb)) => format!("{mb} MB"),
        }
    }
}

pub(super) fn retention_choice(
    state: &SettingsViewState,
    base: HistoryRetention,
    field: RetentionField,
    presets: &[Option<u32>],
) -> (Vec<ChoiceItem>, usize) {
    let current = field.get(base);
    let mut values = presets.to_vec();
    if !values.contains(&current) {
        values.push(current);
    }
    let selected = values
        .iter()
        .position(|value| *value == current)
        .unwrap_or(0);
    let items = values
        .into_iter()
        .map(|value| {
            let mut next = base;
            field.set(&mut next, value);
            ChoiceItem {
                label: field.label(state, value),
                action: SettingsAction::SetHistoryRetention(next),
            }
        })
        .collect();
    (items, selected)
}

pub(super) fn keep_latest_choice(
    state: &SettingsViewState,
    base: HistoryRetention,
) -> (Vec<ChoiceItem>, usize) {
    let mut values = vec![0, 5, 20, 50];
    if !values.contains(&base.keep_latest) {
        values.push(base.keep_latest);
    }
    values.sort_unstable();
    let selected = values
        .iter()
        .position(|value| *value == base.keep_latest)
        .unwrap_or(0);
    let items = values
        .into_iter()
        .map(|value| {
            let mut next = base;
            next.keep_latest = value;
            ChoiceItem {
                label: if value == 0 {
                    ui_label(state, "settings.retention.not_forced", "Ninguna")
                } else {
                    match state.lang {
                        Lang::Es => format!("{value} más recientes"),
                        Lang::En => format!("Newest {value}"),
                    }
                },
                action: SettingsAction::SetHistoryRetention(next),
            }
        })
        .collect();
    (items, selected)
}

pub(super) fn archive_cards(s: &Settings, state: &SettingsViewState) -> Vec<Card> {
    let status = s.status();
    let retention = s.preferences().history_retention;
    let selected = status.history_selected_ids.len();

    let (age_items, age_current) = retention_choice(
        state,
        retention,
        RetentionField::Age,
        &[None, Some(30), Some(90), Some(365)],
    );
    let (entries_items, entries_current) = retention_choice(
        state,
        retention,
        RetentionField::Entries,
        &[None, Some(100), Some(500), Some(1000)],
    );
    let (size_items, size_current) = retention_choice(
        state,
        retention,
        RetentionField::TotalMb,
        &[None, Some(500), Some(2000), Some(10_000)],
    );
    let (keep_items, keep_current) = keep_latest_choice(state, retention);

    let retention_rows = vec![
        base_row(
            state,
            "retencion-dias",
            "settings.history.max_age",
            IconRef::History,
            "Conservar durante",
        )
        .choice(age_items, age_current),
        base_row(
            state,
            "retencion-entradas",
            "settings.history.max_entries",
            IconRef::Copy,
            "Máximo de capturas",
        )
        .choice(entries_items, entries_current),
        base_row(
            state,
            "retencion-tamano",
            "settings.history.max_size",
            IconRef::Save,
            "Espacio máximo",
        )
        .choice(size_items, size_current),
        base_row(
            state,
            "retencion-conservar",
            "settings.history.keep_latest",
            IconRef::Pin,
            "Proteger las más recientes",
        )
        .choice(keep_items, keep_current),
    ];

    let history_rows = vec![
        base_row(
            state,
            "actualizar",
            "settings.history.refresh",
            IconRef::Spinner,
            "Actualizar historial",
        )
        .button(
            button_label(state, "Actualizar", "Refresh"),
            SettingsAction::RefreshHistory,
            !status.busy,
            Tone::Soft,
        ),
        base_row(
            state,
            "abrir-carpeta",
            "settings.history.open_folder",
            IconRef::Folder,
            "Carpeta del historial",
        )
        .button(
            button_label(state, "Abrir", "Open"),
            SettingsAction::OpenHistoryFolder,
            !status.busy,
            Tone::Soft,
        ),
    ];
    let copies_rows = vec![
        base_row(
            state,
            "vista-previa",
            "settings.history.preview",
            IconRef::Search,
            "Revisar limpieza",
        )
        .button(
            button_label(state, "Revisar", "Review"),
            SettingsAction::PreviewHistoryDelete(status.history_selected_ids.clone()),
            // Con selección se previsualiza ese borrado; sin ella, la
            // retención configurada. Solo hace falta que haya historial.
            !status.busy && (selected > 0 || status.history_entries > 0),
            Tone::Soft,
        ),
        base_row(
            state,
            "confirmar",
            "settings.history.confirm",
            IconRef::Trash,
            "Confirmar borrado",
        )
        .button(
            button_label(state, "Borrar", "Delete"),
            SettingsAction::ConfirmHistoryCleanup,
            !status.busy && status.history_has_preview,
            Tone::Destroy,
        ),
    ];

    let mut copies = card(
        "copies",
        state,
        "Limpieza del historial",
        "History cleanup",
        copies_rows,
    );
    let mut history = card(
        "history",
        state,
        "Historial local",
        "Local history",
        history_rows,
    );
    if !status.history_notice.trim().is_empty() {
        let target = if status.history_has_preview {
            &mut copies
        } else {
            &mut history
        };
        target.note = Some(Cow::Owned(status.history_notice.clone()));
    }

    let mut retention = card(
        "retention",
        state,
        "Conservación del historial",
        "History limits",
        retention_rows,
    );
    retention.note = Some(button_label(
        state,
        "Los límites solo se aplican al confirmar una limpieza.",
        "Limits only apply when you confirm a cleanup.",
    ));
    vec![retention, history, copies]
}
// ---------------------------------------------------------------------------
// API pública: modelo, resolución y despacho
// ---------------------------------------------------------------------------

// Vistas y modelo declarativo de la ventana de Ajustes.
//
// Es un espacio de nombres: no guarda estado. El estado vive en
// [`Settings`] (preferencias y avisos) y en [`SettingsViewState`] (apartado,
// búsqueda y foco).

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{RuntimeStatus, Section, SettingsAction};
    use crate::settings_view::test_support::*;

    #[test]
    fn history_summary_and_deletion_preview_belong_to_distinct_cards() {
        let state = SettingsViewState::new(Section::Archivos);
        let mut settings = Settings::default();
        for (preview, owner) in [(false, "history"), (true, "copies")] {
            settings.set_status(RuntimeStatus {
                history_entries: 2,
                history_has_preview: preview,
                history_notice: "2 · 32 KiB".into(),
                ..RuntimeStatus::default()
            });
            let model = SettingsView::model(&settings, &state);
            assert!(
                model
                    .cards
                    .iter()
                    .any(|c| c.id == owner && c.note.as_deref() == Some("2 · 32 KiB"))
            );
            assert_eq!(find(&model, "confirmar").enabled, preview);
            assert_eq!(
                SettingsView::activate(&model, index_of(&model, "abrir-carpeta")),
                Some(RowAction::Dispatch(SettingsAction::OpenHistoryFolder))
            );
        }
    }

    /// La vista previa de retención no exige selección: `preview_history`
    /// aplica la retención cuando la selección está vacía (FULL-11 H-01).
    #[test]
    fn retention_preview_is_reachable_without_selection() {
        let state = SettingsViewState::new(Section::Historial);
        let mut settings = Settings::default();
        settings.set_status(RuntimeStatus {
            history_entries: 3,
            ..RuntimeStatus::default()
        });

        let model = SettingsView::model(&settings, &state);
        assert!(
            find(&model, "vista-previa").enabled,
            "sin selección la retención debe poder previsualizarse"
        );
        assert_eq!(
            SettingsView::activate(&model, index_of(&model, "vista-previa")),
            Some(RowAction::Dispatch(SettingsAction::PreviewHistoryDelete(
                Vec::new()
            ))),
            "sin selección la acción planifica la retención"
        );

        // Con selección se conserva el borrado explícito de esos ids.
        settings.set_status(RuntimeStatus {
            history_entries: 3,
            history_selected_ids: vec![4, 5],
            ..RuntimeStatus::default()
        });
        let model = SettingsView::model(&settings, &state);
        assert_eq!(
            SettingsView::activate(&model, index_of(&model, "vista-previa")),
            Some(RowAction::Dispatch(SettingsAction::PreviewHistoryDelete(
                vec![4, 5]
            )))
        );

        // Historial vacío: no hay nada que previsualizar.
        settings.set_status(RuntimeStatus::default());
        let model = SettingsView::model(&settings, &state);
        assert!(!find(&model, "vista-previa").enabled);
    }
}
