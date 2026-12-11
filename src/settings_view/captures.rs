//! Atajos de captura y combinaciones: tarjetas, alternativa de captura y
//! estado de registro.
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use super::*;
use crate::settings::{HotkeyField, Settings, SettingsAction};
use std::borrow::Cow;
use super::printscreen::printscreen_card;
use super::hotkey_status::hotkey_status_text;
use super::texts::{base_row, card, hotkey_icon, hotkey_row_key, ui_label};

/// ¿Hay que enseñar la nota de estado de atajos? Se decide con datos de las
/// preferencias (algún campo vacío o dos campos con la misma combinación),
/// nunca leyendo el texto que compone el anfitrión. El registro real de
/// Windows no está estructurado en `RuntimeStatus`: si el anfitrión quiere
/// avisar de un rechazo sin conflicto local, debe exponer un booleano
/// (ver informe TXT-02/HOV-01).
pub(super) fn shortcut_needs_attention(s: &Settings) -> bool {
    let hotkeys = &s.preferences().hotkeys;
    HotkeyField::ALL
        .iter()
        .any(|field| field.get(hotkeys).trim().is_empty())
        || !crate::preferences::find_conflicts(hotkeys).is_empty()
}

/// Presets cortos de la alternativa de captura, en orden de recomendación.
///
/// Se evitan `Ctrl+Alt+A` (conflicto conocido con QQ/WeChat) y `Ctrl+Mayús+X`
/// (ocupada con error 1409 en el equipo de referencia). El grabador permite
/// cualquier otra.
pub(super) const CAPTURE_FALLBACK_PRESETS: [&str; 4] =
    ["Ctrl+Alt+C", "Ctrl+Alt+X", "Ctrl+Mayús+C", "Ctrl+Alt+F9"];

pub(super) fn same_chord_text(first: &str, second: &str) -> bool {
    match (
        crate::hotkey_host::Chord::parse(first),
        crate::hotkey_host::Chord::parse(second),
    ) {
        (Ok(first), Ok(second)) => first == second,
        _ => first.trim().eq_ignore_ascii_case(second.trim()),
    }
}

pub(super) fn fallback_choice(prefs: &crate::preferences::Preferences) -> (Vec<ChoiceItem>, usize) {
    let current = prefs.hotkeys.capture_fallback.clone();
    let mut values: Vec<String> = CAPTURE_FALLBACK_PRESETS
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    if !values.iter().any(|value| same_chord_text(value, &current)) {
        values.push(current.clone());
    }
    let selected = values
        .iter()
        .position(|value| same_chord_text(value, &current))
        .unwrap_or(0);
    let items = values
        .into_iter()
        .map(|value| ChoiceItem {
            label: value.clone(),
            action: SettingsAction::SetHotkey {
                field: HotkeyField::CaptureFallback,
                value,
            },
        })
        .collect();
    (items, selected)
}

pub(super) fn capture_card(s: &Settings, state: &SettingsViewState) -> Card {
    let prefs = s.preferences();
    let using_printscreen = prefs.hotkeys.capture_uses_printscreen();
    let capturing = s.capturing();
    let mut rows = vec![
        base_row(
            state,
            "capture",
            "settings.capture.shortcut",
            IconRef::Camera,
            "Capturar",
        )
        .hotkey(
            HotkeyField::Capture,
            prefs.hotkeys.capture.clone(),
            capturing == Some(HotkeyField::Capture),
        ),
        // Interruptor derivado: no hay un booleano aparte. ON = Impr Pant;
        // OFF = la alternativa persistida.
        base_row(
            state,
            "capture-printscreen",
            "settings.capture.use_printscreen",
            IconRef::Camera,
            "Usar Impr Pant",
        )
        .toggle(
            using_printscreen,
            SettingsAction::SetHotkey {
                field: HotkeyField::Capture,
                value: "Impr Pant".into(),
            },
            SettingsAction::SetHotkey {
                field: HotkeyField::Capture,
                value: prefs.hotkeys.capture_fallback.clone(),
            },
        ),
    ];
    let (items, selected) = fallback_choice(prefs);
    rows.push(
        base_row(
            state,
            "capture-fallback",
            "settings.capture.fallback",
            IconRef::Session,
            "Alternativa si Impr Pant no está disponible",
        )
        .choice(items, selected),
    );
    rows.push(
        base_row(
            state,
            "capture-fallback-custom",
            "settings.capture.fallback_custom",
            IconRef::Session,
            "Otra alternativa",
        )
        .hotkey(
            HotkeyField::CaptureFallback,
            prefs.hotkeys.capture_fallback.clone(),
            capturing == Some(HotkeyField::CaptureFallback),
        ),
    );
    let mut card = card(
        "capture",
        state,
        "Atajo de captura",
        "Capture shortcut",
        rows,
    );
    card.note = Some(Cow::Owned(ui_label(
        state,
        "settings.capture.warning",
        "Con Impr Pant, Recortes deja de abrirse con esa tecla mientras Capturador esté abierto. Win+Mayús+S sigue funcionando; Windows puede pedir cerrar sesión.",
    )));
    card
}

pub(super) fn combos_card(s: &Settings, state: &SettingsViewState) -> Card {
    let prefs = s.preferences();
    let mut combos = Vec::new();
    // Capturar vive en la tarjeta «Atajo de captura»: aquí no se repite para
    // que una sección nunca tenga dos filas con la misma etiqueta ni la misma
    // clave de elemento.
    for field in HotkeyField::ALL
        .into_iter()
        .filter(|field| *field != HotkeyField::Capture)
    {
        let value = field.get(&prefs.hotkeys).to_owned();
        let capturing = s.capturing() == Some(field);
        combos.push(
            base_row(
                state,
                field.id(),
                hotkey_row_key(field),
                hotkey_icon(field),
                field.label(),
            )
            .hotkey(field, value, capturing),
        );
    }
    // El apartado ya se titula «Atajos de teclado»: la tarjeta no lo repite.
    let mut shortcuts = card("combos", state, "Combinaciones", "Combinations", combos);
    if shortcut_needs_attention(s) {
        // El estado de registro no es una fila: se pinta como nota de la
        // tarjeta, junto a los atajos que sí se pueden cambiar.
        let status = hotkey_status_text(state, &s.status().hotkey_status);
        let status = if status.trim().is_empty() {
            ui_label(
                state,
                "settings.status.hotkey_pending",
                "Pendiente de la app",
            )
        } else {
            status
        };
        shortcuts.note = Some(Cow::Owned(status));
    }
    shortcuts
}

/// Texto corto del estado del ajuste de Windows.
pub(super) fn shortcut_cards(s: &Settings, state: &SettingsViewState) -> Vec<Card> {
    let mut cards = vec![capture_card(s, state), combos_card(s, state)];
    // La tarjeta de Impr Pant configura el registro y la política de Win32: en
    // hosts sin ese servicio (Linux hoy) no se ofrece, en vez de mostrar
    // acciones que solo devolverían Unsupported. En Windows la capacidad es
    // true y la vista no cambia.
    if crate::platform::capabilities().printscreen_setup {
        cards.push(printscreen_card(s, state));
    }
    cards
}

#[cfg(test)]
mod tests {
    use crate::settings_view::test_support::*;
    use super::*;
    use crate::preferences::Preferences;
    use crate::settings::{RuntimeStatus, Section};
    use rune::{Env, Runtime};

    #[test]
    fn the_shortcut_status_note_only_appears_when_a_shortcut_needs_attention() {
        fn has_note(model: &Model) -> bool {
            // Solo la nota de la tarjeta de combinaciones: la de Impr Pant
            // (cierre de sesión) es informativa y está siempre.
            model
                .cards
                .iter()
                .find(|card| card.id == "combos")
                .is_some_and(|card| card.note.is_some())
        }

        let ok = model_of(Section::Atajos);
        assert!(
            !has_note(&ok),
            "con cuatro atajos distintos no se pinta la nota de estado"
        );

        let mut prefs = Preferences::default();
        prefs.hotkeys.session_toggle = prefs.hotkeys.capture.clone();
        let (duplicated, _) = recording(prefs, Section::Atajos);
        let model = SettingsView::model(&duplicated, &SettingsViewState::new(Section::Atajos));
        assert!(
            has_note(&model),
            "un choque entre atajos debe mostrar la nota"
        );

        let mut prefs = Preferences::default();
        prefs.hotkeys.save_batch.clear();
        let (empty, _) = recording(prefs, Section::Atajos);
        let model = SettingsView::model(&empty, &SettingsViewState::new(Section::Atajos));
        assert!(has_note(&model), "un atajo vacío debe mostrar la nota");
    }

    #[test]
    fn shortcut_status_note_keeps_its_text_and_tooltip() {
        let mut prefs = Preferences::default();
        prefs.hotkeys.session_toggle = prefs.hotkeys.capture.clone();
        let (mut settings, _) = recording(prefs, Section::Atajos);
        settings.set_status(RuntimeStatus {
            hotkey_status: LONG_HOTKEY_STATUS.to_string(),
            ..RuntimeStatus::default()
        });

        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.frame(0.0);

        assert!(
            runtime.find("combos-nota").is_some(),
            "la nota de estado de atajos conserva su clave a 800×640"
        );

        let elements = runtime.elements();
        let value = elements
            .iter()
            .find(|element| element.text.as_deref() == Some(LONG_HOTKEY_STATUS))
            .expect("no se pintó el texto completo del estado de atajos");
        assert_eq!(
            value.help.as_deref(),
            Some(LONG_HOTKEY_STATUS),
            "si el texto puede truncarse, el tooltip lleva el texto íntegro"
        );
        assert!(!value.text_cut, "la nota se pinta completa");
    }
}
