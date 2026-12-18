//! Traducción de los estados de atajos que compone el anfitrión (`ui.rs`)
//! conservando recuentos, combinaciones, campos y motivos como datos.
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use super::texts::hotkey_row_key;
use super::*;
use crate::hotkeys::DELIVERY_UNVERIFIED_NOTE;
use crate::settings::HotkeyField;
use crate::settings_texts::{self, Lang};

/// Estado de registro de atajos compuesto por el anfitrión (`ui.rs`), traducido.
///
/// El anfitrión entrega una frase en español con los recuentos y, si los hay,
/// los rechazos (`campo (combinación): estado; motivo`). La vista traduce la
/// parte fija y las etiquetas de campo; los recuentos, las combinaciones y el
/// mensaje de Windows se dejan tal cual: son datos, no texto de la vista.
pub(super) fn hotkey_status_text(state: &SettingsViewState, raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    if raw == "Registro de atajos: sin comprobar." {
        return match state.lang {
            Lang::Es => raw.to_string(),
            Lang::En => "Shortcut registration: not checked.".to_string(),
        };
    }
    if raw == "No hay atajos configurados." {
        return match state.lang {
            Lang::Es => raw.to_string(),
            Lang::En => "No shortcuts configured.".to_string(),
        };
    }
    // El anfitrión ya redacta en español: en español no se reescribe nada.
    if state.lang == Lang::Es {
        return raw.to_string();
    }
    // Formato nuevo de HK-ATOMIC-01/UI-01: cabecera cualificada por entrega y,
    // después, una línea por atajo rechazado.
    if let Some(text) = hotkey_headline_text(state, raw) {
        return text;
    }
    // Compatibilidad con los formatos antiguos del anfitrión.
    if let Some(rest) = raw.strip_prefix("Registro aceptado por Windows: ")
        && let Some((counts, tail)) = rest.split_once(" atajos.")
        && let Some((accepted, total)) = counts.split_once('/')
    {
        let mut text = format!("Accepted by Windows: {accepted}/{total} shortcuts.");
        let tail = hotkey_rejections(state, tail.trim());
        if !tail.is_empty() {
            text.push(' ');
            text.push_str(&tail);
        }
        return text;
    }
    if let Some(rest) = raw.strip_prefix("No se pudo registrar ")
        && let Some((counts, tail)) = rest.split_once(" atajos. ")
        && let Some((failed, total)) = counts.split_once(" de ")
    {
        return hotkey_failure_text(state, failed, total, tail);
    }
    raw.to_string()
}

/// Traduce la cabecera nueva conservando recuentos, campos, combinaciones,
/// motivos y estado de entrega. `None` si no es ese formato.
pub(super) fn hotkey_headline_text(state: &SettingsViewState, raw: &str) -> Option<String> {
    let (accepted, rest, actor) = if let Some(rest) = raw.strip_prefix("Windows aceptó ") {
        (true, rest, "Windows")
    } else if let Some(rest) = raw.strip_prefix("Windows rechazó ") {
        (false, rest, "Windows")
    } else if let Some(rest) = raw.strip_prefix("El escritorio aceptó ") {
        (true, rest, "The desktop")
    } else if let Some(rest) = raw.strip_prefix("El escritorio rechazó ") {
        (false, rest, "The desktop")
    } else {
        return None;
    };
    let (counts, mut tail) = rest.split_once(" registros.")?;
    let counts = counts.replace(" de ", " of ");
    let mut text = if accepted {
        format!("{actor} accepted {counts} registrations.")
    } else {
        format!("{actor} refused {counts} registrations.")
    };
    tail = tail.trim_start();
    if let Some(rest) = tail.strip_prefix("Ojo: ") {
        let (blocking, rest) = rest.split_once("; Capturador no la verá.")?;
        let blocking =
            hotkey_rejections(state, blocking).replace(" la recibe ", " is received by ");
        text.push_str(&format!(
            " Warning: {blocking}; Capturador will not receive it."
        ));
        tail = rest.trim_start();
    } else if let Some(rest) = tail.strip_prefix("Entrega comprobada en ") {
        let (delivered, rest) = rest.split_once("; el resto sin verificar.")?;
        let delivered = delivered.replace(" de ", " of ");
        text.push_str(&format!(
            " Delivery verified in {delivered}; the rest unverified."
        ));
        tail = rest.trim_start();
    } else if let Some(rest) = tail.strip_prefix(DELIVERY_UNVERIFIED_NOTE) {
        text.push_str(" Key delivery is not verified.");
        tail = rest.trim_start();
    }
    if !tail.is_empty() {
        text.push(' ');
        text.push_str(&failure_summaries_text(state, tail));
    }
    Some(text)
}

/// Líneas de atajo rechazado que añade `ui.rs`: traduce las palabras fijas y
/// las etiquetas de campo; combinación, motivo y salida se conservan.
pub(super) fn failure_summaries_text(state: &SettingsViewState, tail: &str) -> String {
    let (summaries, has_advice) = match tail.strip_suffix(HOTKEY_FAILURE_ADVICE) {
        Some(summaries) => (summaries.trim_end(), true),
        None => (tail, false),
    };
    let mut text = hotkey_rejections(state, summaries)
        .replace("): no registrado; ", "): not registered; ")
        .replace("; Windows no lo aceptó.", "; Windows did not accept it.")
        .replace(
            "; el escritorio no lo aceptó.",
            "; the desktop did not accept it.",
        );
    if has_advice {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(
            "Try another combination in Settings → Shortcuts or close the app using that shortcut.",
        );
    }
    text
}

/// Cierre fijo del estado de fallo que compone `ui.rs`.
pub(super) const HOTKEY_FAILURE_ADVICE: &str =
    "Prueba otra combinación en Ajustes → Atajos o cierra la aplicación que use ese atajo.";

/// Traduce al inglés la frase de fallo conservando recuentos, combinaciones y
/// motivos (los redacta el anfitrión o Windows y no se interpretan).
pub(super) fn hotkey_failure_text(
    state: &SettingsViewState,
    failed: &str,
    total: &str,
    tail: &str,
) -> String {
    let summaries = failure_summaries_text(state, tail);
    let mut text = format!("Could not register {failed} of {total} shortcuts.");
    if !summaries.is_empty() {
        text.push(' ');
        text.push_str(&summaries);
    }
    text
}

/// Sustituye en los rechazos las etiquetas de campo en español por las del
/// idioma activo. El texto del error de Windows se conserva: es un dato.
pub(super) fn hotkey_rejections(state: &SettingsViewState, tail: &str) -> String {
    if state.lang == Lang::Es {
        return tail.to_string();
    }
    let mut text = tail.to_string();
    // De la etiqueta más larga a la más corta: una etiqueta puede ser
    // prefijo de otra y no debe sustituirse dentro de ella.
    let mut pairs: Vec<(&str, &str)> = HotkeyField::ALL
        .iter()
        .map(|field| {
            (
                settings_texts::label(hotkey_row_key(*field), Lang::Es),
                settings_texts::label(hotkey_row_key(*field), state.lang),
            )
        })
        .collect();
    pairs.sort_by_key(|(es, _)| std::cmp::Reverse(es.chars().count()));
    for (es, en) in pairs {
        text = text.replace(es, en);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::Preferences;
    use crate::settings::{RuntimeStatus, Section};
    use crate::settings_view::test_support::*;

    #[test]
    fn host_shortcut_status_is_translated_and_keeps_its_data() {
        // Un choque local hace visible la fila de estado
        // (`shortcut_needs_attention`); el texto del anfitrión se traduce igual.
        let mut prefs = Preferences::default();
        prefs.hotkeys.session_toggle = prefs.hotkeys.capture.clone();
        let (mut settings, _) = recording(prefs, Section::Atajos);
        settings.set_status(RuntimeStatus {
            hotkey_status:
                "Registro aceptado por Windows: 3/4 atajos. Capturar: Windows lo rechazó.".into(),
            ..RuntimeStatus::default()
        });

        let es = SettingsView::model(
            &settings,
            &SettingsViewState::new(Section::Atajos).with_language(Lang::Es),
        );
        let en = SettingsView::model(
            &settings,
            &SettingsViewState::new(Section::Atajos).with_language(Lang::En),
        );
        let note = |model: &Model| {
            model
                .cards
                .iter()
                .find(|card| card.id == "combos")
                .and_then(|card| card.note.as_deref())
                .map(str::to_owned)
        };
        assert_eq!(
            note(&es).as_deref(),
            Some("Registro aceptado por Windows: 3/4 atajos. Capturar: Windows lo rechazó.")
        );
        assert_eq!(
            note(&en).as_deref(),
            Some("Accepted by Windows: 3/4 shortcuts. Capture: Windows lo rechazó.")
        );

        settings.set_status(RuntimeStatus {
            hotkey_status: "Registro de atajos: sin comprobar.".into(),
            ..RuntimeStatus::default()
        });
        let unchecked = SettingsView::model(
            &settings,
            &SettingsViewState::new(Section::Atajos).with_language(Lang::En),
        );
        assert_eq!(
            note(&unchecked).as_deref(),
            Some("Shortcut registration: not checked.")
        );
    }

    #[test]
    fn failed_registration_status_is_translated_and_keeps_its_data() {
        // Formato actual de ui.rs: recuento, una línea por atajo rechazado
        // (campo, combinación, estado y motivo) y la salida sugerida.
        let raw = "No se pudo registrar 2 de 4 atajos. Capturar (Impr Pant): no registrado; atajo ocupado Guardar captura o lote (Ctrl+Mayús+S): no registrado; Windows no lo aceptó. Prueba otra combinación en Ajustes → Atajos o cierra la aplicación que use ese atajo.";
        let mut prefs = Preferences::default();
        prefs.hotkeys.session_toggle = prefs.hotkeys.capture.clone();
        let (mut settings, _) = recording(prefs, Section::Atajos);
        settings.set_status(RuntimeStatus {
            hotkey_status: raw.into(),
            ..RuntimeStatus::default()
        });

        let es = SettingsView::model(
            &settings,
            &SettingsViewState::new(Section::Atajos).with_language(Lang::Es),
        );
        let note = |model: &Model| {
            model
                .cards
                .iter()
                .find(|card| card.id == "combos")
                .and_then(|card| card.note.as_deref())
                .map(str::to_owned)
        };
        assert_eq!(
            note(&es).as_deref(),
            Some(raw),
            "en español el anfitrión ya entrega el texto final"
        );

        let en = SettingsView::model(
            &settings,
            &SettingsViewState::new(Section::Atajos).with_language(Lang::En),
        );
        assert_eq!(
            note(&en).as_deref(),
            Some(
                "Could not register 2 of 4 shortcuts. Capture (Impr Pant): not registered; atajo ocupado Save capture or batch (Ctrl+Mayús+S): not registered; Windows did not accept it. Try another combination in Settings → Shortcuts or close the app using that shortcut."
            )
        );
    }

    #[test]
    fn new_registration_headline_is_translated_without_losing_data() {
        let es = SettingsViewState::new(Section::Atajos);
        let en = SettingsViewState::new(Section::Atajos).with_language(Lang::En);

        // Cadenas reales de `State::shortcut_status()` (ui.rs).
        let accepted =
            "Windows aceptó 4 de 4 registros. La entrega de las teclas no está verificada.";
        assert_eq!(
            hotkey_status_text(&es, accepted),
            accepted,
            "en español se conserva"
        );
        assert_eq!(
            hotkey_status_text(&en, accepted),
            "Windows accepted 4 of 4 registrations. Key delivery is not verified."
        );

        let blocked = "Windows aceptó 4 de 4 registros. Ojo: Capturar (Impr Pant) la recibe Recortes de Windows; Capturador no la verá.";
        assert_eq!(hotkey_status_text(&es, blocked), blocked);
        assert_eq!(
            hotkey_status_text(&en, blocked),
            "Windows accepted 4 of 4 registrations. Warning: Capture (Impr Pant) is received by Recortes de Windows; Capturador will not receive it."
        );

        let verified = "Windows aceptó 4 de 4 registros. Entrega comprobada en 1 de 4; el resto sin verificar.";
        assert_eq!(
            hotkey_status_text(&en, verified),
            "Windows accepted 4 of 4 registrations. Delivery verified in 1 of 4; the rest unverified."
        );

        let refused = "Windows rechazó 1 de 4 registros. Capturar (Impr Pant): no registrado; atajo ocupado Prueba otra combinación en Ajustes → Atajos o cierra la aplicación que use ese atajo.";
        assert_eq!(
            hotkey_status_text(&en, refused),
            "Windows refused 1 of 4 registrations. Capture (Impr Pant): not registered; atajo ocupado Try another combination in Settings → Shortcuts or close the app using that shortcut."
        );

        let desktop_accepted =
            "El escritorio aceptó 4 de 4 registros. La entrega de las teclas no está verificada.";
        assert_eq!(
            hotkey_status_text(&es, desktop_accepted),
            desktop_accepted,
            "en español se conserva"
        );
        assert_eq!(
            hotkey_status_text(&en, desktop_accepted),
            "The desktop accepted 4 of 4 registrations. Key delivery is not verified."
        );

        let desktop_refused = "El escritorio rechazó 1 de 4 registros. Capturar (Impr Pant): no registrado; atajo ocupado Prueba otra combinación en Ajustes → Atajos o cierra la aplicación que use ese atajo.";
        assert_eq!(
            hotkey_status_text(&en, desktop_refused),
            "The desktop refused 1 of 4 registrations. Capture (Impr Pant): not registered; atajo ocupado Try another combination in Settings → Shortcuts or close the app using that shortcut."
        );

        let desktop_no_reason = "El escritorio rechazó 1 de 4 registros. Capturar (Impr Pant): no registrado; el escritorio no lo aceptó.";
        assert_eq!(
            hotkey_status_text(&en, desktop_no_reason),
            "The desktop refused 1 of 4 registrations. Capture (Impr Pant): not registered; the desktop did not accept it."
        );

        assert_eq!(
            hotkey_status_text(&en, "No hay atajos configurados."),
            "No shortcuts configured."
        );

        // Los formatos antiguos siguen traduciéndose.
        assert_eq!(
            hotkey_status_text(&en, "Registro aceptado por Windows: 3/4 atajos."),
            "Accepted by Windows: 3/4 shortcuts."
        );
    }
}
