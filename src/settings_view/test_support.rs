//! Ayudas compartidas por las pruebas de los submódulos de `settings_view`.
//!
//! Movido desde el módulo de pruebas de `settings_view.rs` sin cambios de
//! lógica; cada prueba vive junto al código que ejercita.

use super::*;
use crate::preferences::{Preferences, Theme};
use crate::settings::{Section, SettingsAction};
use crate::settings_texts::Lang;
use rune::ElementInfo;
use std::sync::Arc;

pub(super) fn model_in(section: Section, lang: Lang) -> Model {
    SettingsView::model(
        &Settings::default(),
        &SettingsViewState::new(section).with_language(lang),
    )
}

pub(super) fn model_of(section: Section) -> Model {
    model_in(section, Lang::Es)
}

pub(super) fn find<'a>(model: &'a Model, id: &str) -> &'a Row {
    model
        .find(id)
        .unwrap_or_else(|| panic!("falta la fila {id}"))
}

pub(super) fn index_of(model: &Model, id: &str) -> usize {
    model
        .flat()
        .iter()
        .position(|row| row.id == id)
        .unwrap_or_else(|| panic!("falta la fila {id}"))
}

/// Panel con las acciones emitidas registradas (para comparar exactamente
/// lo que sale al elegir).
pub(super) fn recording(
    prefs: Preferences,
    section: Section,
) -> (Settings, Arc<std::sync::Mutex<Vec<SettingsAction>>>) {
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = Arc::clone(&log);
    let mut settings = Settings::with_preferences(
        prefs,
        Arc::new(move |action| sink.lock().expect("registro").push(action)),
    );
    settings.select(section);
    (settings, log)
}

pub(super) fn emitted(log: &Arc<std::sync::Mutex<Vec<SettingsAction>>>) -> Vec<SettingsAction> {
    log.lock().expect("registro").clone()
}

pub(super) fn element<'a>(elements: &'a [ElementInfo], key: &str) -> &'a ElementInfo {
    elements
        .iter()
        .find(|element| element.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("falta {key}"))
}

pub(super) fn open_items(section: Section, row: &str) -> usize {
    let model = SettingsView::model(&Settings::default(), &SettingsViewState::new(section));
    match &find(&model, row).control {
        Control::Choice(items, _) => items.len(),
        other => panic!("{row} no es una elección: {other:?}"),
    }
}

/// Estado de atajos tal y como lo entrega el anfitrión en el caso largo:
/// es el texto que se veía como «…3/3 at…» a 800×640.
pub(super) const LONG_HOTKEY_STATUS: &str = "Registro aceptado por Windows: 4/4 atajos.";

/// Preferencias mínimas para pintar un interruptor en un estado dado.
///
/// Queda un único interruptor persistido en General (auto-ocultar) tras
/// retirar «Empezar en sesión»; «Iniciar con Windows» depende del estado del
/// anfitrión, no de las preferencias.
pub(super) fn settings_with(auto_hide_panel: bool, theme: Theme) -> Settings {
    let prefs = Preferences {
        auto_hide_panel,
        theme,
        ..Preferences::default()
    };
    Settings::with_preferences(prefs, Arc::new(|_action| {}))
}
