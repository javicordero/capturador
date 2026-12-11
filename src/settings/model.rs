//! Modelo puro de atajos del panel de Ajustes.
//!
//! Conflictos internos, validación de atajos y conversión de una pulsación a
//! su especificación canónica. Sin Rune ni efectos.

use super::state::{HotkeyField, Notice};
use crate::preferences::{HotkeyConflict, Hotkeys, Preferences, find_conflicts};
use rune::{Chord, ChordKey, ChordMod, Key, KeyEvent};

// ---------------------------------------------------------------------------
// Modelo de filas (sin Rune)
// ---------------------------------------------------------------------------

pub(super) fn conflict_notice(prefs: &Preferences) -> Option<Notice> {
    let conflict = all_hotkey_conflicts(&prefs.hotkeys).into_iter().next()?;
    Some(Notice::warning(format!(
        "Atajo repetido: «{}» está en «{}» y en «{}». La app no podrá registrar los dos; \
         cambia uno para evitarlo.",
        conflict.normalized,
        HotkeyField::label_for(conflict.first),
        HotkeyField::label_for(conflict.second)
    )))
}

/// Duplicados internos entre los atajos, incluida la alternativa **solo si
/// estará activa** (la captura es Impr Pant): si no se registra, no choca.
pub fn all_hotkey_conflicts(hotkeys: &Hotkeys) -> Vec<HotkeyConflict> {
    let mut conflicts = find_conflicts(hotkeys);
    if !hotkeys.capture_uses_printscreen() {
        return conflicts;
    }
    let fallback = hotkeys.capture_fallback.trim();
    if fallback.is_empty() {
        return conflicts;
    }
    let fields = [
        ("capture", hotkeys.capture.as_str()),
        ("session_toggle", hotkeys.session_toggle.as_str()),
        ("session_finish", hotkeys.session_finish.as_str()),
        ("save_batch", hotkeys.save_batch.as_str()),
    ];
    for (first, value) in fields {
        if same_chord(value, fallback) {
            conflicts.push(HotkeyConflict {
                first,
                second: "capture_fallback",
                normalized: fallback.to_string(),
            });
        }
    }
    conflicts
}

/// `true` si dos textos son el mismo atajo ya normalizado.
pub(super) fn same_chord(first: &str, second: &str) -> bool {
    match (
        crate::hotkey_host::Chord::parse(first),
        crate::hotkey_host::Chord::parse(second),
    ) {
        (Ok(first), Ok(second)) => first == second,
        _ => first.trim().eq_ignore_ascii_case(second.trim()),
    }
}

/// `true` si el atajo es Impr Pant sin modificadores.
pub(super) fn chord_is_printscreen(value: &str) -> bool {
    crate::hotkey_host::Chord::parse(value).is_ok_and(|chord| chord.is_bare_printscreen())
}

/// Valida sintaxis y reservas de un atajo antes de aceptarlo en Ajustes.
///
/// Impr Pant sin modificadores es válido (en Windows va al hilo propio y en
/// Linux lo registra Rune); el resto pasa por `hotkeys::validate_global`, que
/// reserva `Ctrl+S` para la ventana.
pub(super) fn validate_recorded_hotkey(value: &str) -> Result<(), String> {
    // Impr Pant sin modificadores es válido aunque `hotkeys::parse` exija
    // Ctrl o Alt. El resto se valida con el analizador de Rune, que acepta más
    // teclas que el registro de hilo.
    if crate::hotkey_host::Chord::parse(value).is_ok_and(|chord| chord.is_bare_printscreen()) {
        return Ok(());
    }
    crate::hotkeys::validate_global(value).map_err(|error| error.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Captura de combinaciones (tecla -> especificación canónica)
// ---------------------------------------------------------------------------

/// Especificación canónica (`"ctrl+printscreen"`, `"f12"`, `"shift+enter"`) de
/// una pulsación, o `None` si la tecla no sirve como atajo (modificadores
/// solos, teclas multimedia, botones de navegador).
///
/// Los códigos que produce `Chord` son los que entiende el registro de atajos
/// (`Shortcut`/`Chord::parse`), no las etiquetas en español guardadas por
/// defecto. La app puede validar y revertir; aquí no se registra nada.
pub fn chord_spec_from_event(event: &KeyEvent) -> Option<String> {
    let key = match &event.key {
        Key::Text(content) => {
            let mut chars = content.chars();
            match (chars.next(), chars.next()) {
                (Some(character), None) => ChordKey::Char(character),
                _ => return None,
            }
        }
        Key::Command(character) => ChordKey::Char(*character),
        Key::Enter => ChordKey::Enter,
        Key::Tab => ChordKey::Tab,
        Key::Escape => ChordKey::Escape,
        Key::Backspace => ChordKey::Backspace,
        Key::Delete => ChordKey::Delete,
        Key::Insert => ChordKey::Insert,
        Key::Home => ChordKey::Home,
        Key::End => ChordKey::End,
        Key::PageUp => ChordKey::PageUp,
        Key::PageDown => ChordKey::PageDown,
        Key::Left => ChordKey::Left,
        Key::Right => ChordKey::Right,
        Key::Up => ChordKey::Up,
        Key::Down => ChordKey::Down,
        Key::PrintScreen => ChordKey::PrintScreen,
        Key::CapsLock => ChordKey::CapsLock,
        Key::NumLock => ChordKey::NumLock,
        Key::ScrollLock => ChordKey::ScrollLock,
        Key::ModeChange => ChordKey::ModeChange,
        Key::GroupNext => ChordKey::GroupNext,
        Key::Pause => ChordKey::Pause,
        Key::Function(number) => ChordKey::Function(*number),
        Key::ContextMenu => ChordKey::ContextMenu,
        Key::BrowserBack => ChordKey::BrowserBack,
        Key::BrowserForward => ChordKey::BrowserForward,
        // Modificadores solos, teclas multimedia y variantes futuras.
        _ => return None,
    };

    let mut chord = Chord::new(key);
    if event.mods.ctrl || event.mods.cmd {
        chord = chord.with(ChordMod::Ctrl);
    }
    if event.mods.alt {
        chord = chord.with(ChordMod::Alt);
    }
    if event.mods.shift {
        chord = chord.with(ChordMod::Shift);
    }
    if event.mods.logo {
        chord = chord.with(ChordMod::Super);
    }
    Some(chord.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::test_support::event;
    use rune::Mods;

    #[test]
    fn chord_specs_are_canonical_and_reject_useless_keys() {
        assert_eq!(
            chord_spec_from_event(&event(Key::PrintScreen, Mods::default())).as_deref(),
            Some("printscreen")
        );
        assert_eq!(
            chord_spec_from_event(&event(
                Key::PrintScreen,
                Mods {
                    ctrl: true,
                    cmd: true,
                    ..Mods::default()
                }
            ))
            .as_deref(),
            Some("ctrl+printscreen")
        );
        assert_eq!(
            chord_spec_from_event(&event(
                Key::Function(12),
                Mods {
                    shift: true,
                    ..Mods::default()
                }
            ))
            .as_deref(),
            Some("shift+f12")
        );
        assert_eq!(
            chord_spec_from_event(&event(Key::Text("s".into()), Mods::default())).as_deref(),
            Some("s")
        );
        assert_eq!(
            chord_spec_from_event(&event(Key::Text(" ".into()), Mods::default())).as_deref(),
            Some("space")
        );
        assert!(chord_spec_from_event(&event(Key::Text("ab".into()), Mods::default())).is_none());
        assert!(
            chord_spec_from_event(&event(
                Key::Media(rune::MediaKey::PlayPause),
                Mods::default()
            ))
            .is_none()
        );
    }

    #[test]
    fn the_fallback_counts_as_a_conflict_only_while_it_is_active() {
        let mut hotkeys = Hotkeys {
            capture: "Impr Pant".into(),
            capture_fallback: "Ctrl+Alt+C".into(),
            session_toggle: "Ctrl+Alt+C".into(),
            ..Hotkeys::default()
        };
        assert!(
            all_hotkey_conflicts(&hotkeys)
                .iter()
                .any(|conflict| conflict.second == "capture_fallback")
        );
        hotkeys.capture = "Ctrl+Alt+X".into();
        assert!(
            !all_hotkey_conflicts(&hotkeys)
                .iter()
                .any(|conflict| conflict.second == "capture_fallback"),
            "si la alternativa no se registra no puede chocar"
        );
    }
}
