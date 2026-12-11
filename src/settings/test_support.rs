//! Ayudas compartidas por las pruebas de los submódulos de Ajustes.

use super::{OnAction, SettingsAction};
use rune::{Key, KeyEvent, Mods};
use std::sync::{Arc, Mutex};

pub(super) fn recorder() -> (OnAction, Arc<Mutex<Vec<SettingsAction>>>) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    let on_action: OnAction = Arc::new(move |action| {
        sink.lock().unwrap().push(action);
    });
    (on_action, log)
}

pub(super) fn event(key: Key, mods: Mods) -> KeyEvent {
    KeyEvent { key, mods }
}
