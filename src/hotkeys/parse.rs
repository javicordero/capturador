//! Traducción ES/EN, análisis y validación global de atajos.

use super::model::{LOCAL_SAVE_SHORTCUT, Modifier, ParsedShortcut, ShortcutSpecError};

/// Traduce un token aislado al nombre canónico (el mismo criterio que
/// `ui::translate_hotkey_part`, ampliado con sinónimos ES/EN).
///
/// Los tokens desconocidos se devuelven en minúsculas y sin espacios
/// exteriores, sin inventar significado: [`parse`] los rechazará como
/// [`ShortcutSpecError::UnknownKey`] si no son teclas válidas. Una cadena vacía
/// devuelve vacío para que el llamante la trate como
/// [`ShortcutSpecError::EmptyPart`].
pub fn translate_part(part: &str) -> String {
    let normalized = part.trim().to_lowercase();
    match normalized.as_str() {
        "" => String::new(),
        "ctrl" | "control" | "ctl" => "ctrl".into(),
        "alt" | "alternativa" => "alt".into(),
        "shift" | "mayús" | "mayus" | "mays" => "shift".into(),
        "super" | "meta" | "win" | "windows" | "tecla windows" => "super".into(),
        "impr pant" | "imprimir pantalla" | "impr pantalla" | "print pant" | "printscreen"
        | "print" | "prt sc" | "prtsc" => "printscreen".into(),
        "escape" | "esc" => "escape".into(),
        "enter" | "return" | "intro" => "enter".into(),
        "space" | "espacio" | "espaciadora" => "space".into(),
        "backspace" | "retroceso" => "backspace".into(),
        "delete" | "del" | "supr" | "suprimir" => "delete".into(),
        "insert" | "ins" | "insertar" => "insert".into(),
        "home" | "inicio" => "home".into(),
        "end" | "fin" => "end".into(),
        "pageup" | "pgup" | "repág" | "repag" | "re pág" | "re pag" => "pageup".into(),
        "pagedown" | "pgdn" | "avpág" | "avpag" | "av pág" | "av pag" => "pagedown".into(),
        "up" | "arriba" | "flecha arriba" => "up".into(),
        "down" | "abajo" | "flecha abajo" => "down".into(),
        "left" | "izquierda" | "flecha izquierda" => "left".into(),
        "right" | "derecha" | "flecha derecha" => "right".into(),
        "capslock" | "bloq mayus" | "bloq mayús" => "capslock".into(),
        "numlock" | "bloq num" => "numlock".into(),
        "scrolllock" | "bloq despl" => "scrolllock".into(),
        "pause" | "pausa" => "pause".into(),
        "menu" | "menú" => "menu".into(),
        other => other.to_string(),
    }
}

/// Traduce una cadena completa conservando el separador `+`.
pub fn translate_chord(chord: &str) -> String {
    chord
        .split('+')
        .map(translate_part)
        .collect::<Vec<_>>()
        .join("+")
}

fn modifier_token(token: &str) -> Option<Modifier> {
    match token {
        "ctrl" => Some(Modifier::Control),
        "alt" => Some(Modifier::Alt),
        "shift" => Some(Modifier::Shift),
        "super" => Some(Modifier::Super),
        _ => None,
    }
}

const NAMED_KEYS: [&str; 21] = [
    "printscreen",
    "escape",
    "enter",
    "tab",
    "space",
    "backspace",
    "delete",
    "insert",
    "home",
    "end",
    "pageup",
    "pagedown",
    "up",
    "down",
    "left",
    "right",
    "capslock",
    "numlock",
    "scrolllock",
    "pause",
    "menu",
];

fn canonical_key(token: &str) -> Option<String> {
    let chars: Vec<char> = token.chars().collect();
    if chars.len() == 1 {
        let key = chars[0];
        let is_symbol = ",./;'[]\\-=".contains(key);
        return (key.is_ascii_alphanumeric() || is_symbol).then(|| key.to_lowercase().to_string());
    }
    if NAMED_KEYS.contains(&token) {
        return Some(token.to_string());
    }
    if let Some(rest) = token.strip_prefix('f') {
        if let Ok(number) = rest.parse::<u8>() {
            if (1..=24).contains(&number) {
                return Some(format!("f{number}"));
            }
        }
    }
    None
}

/// Analiza y valida un atajo configurable.
///
/// Reglas: exactamente una tecla final; al menos `Ctrl` o `Alt`; ningún
/// modificador repetido (contando sinónimos ES/EN); sin partes vacías.
pub fn parse(chord: &str) -> Result<ParsedShortcut, ShortcutSpecError> {
    let trimmed = chord.trim();
    if trimmed.is_empty() {
        return Err(ShortcutSpecError::Empty);
    }

    let mut control = false;
    let mut alt = false;
    let mut shift = false;
    let mut super_key = false;
    let mut key: Option<String> = None;

    for raw in trimmed.split('+') {
        let part = translate_part(raw);
        if part.is_empty() {
            return Err(ShortcutSpecError::EmptyPart);
        }
        if let Some(modifier) = modifier_token(&part) {
            let slot = match modifier {
                Modifier::Control => &mut control,
                Modifier::Alt => &mut alt,
                Modifier::Shift => &mut shift,
                Modifier::Super => &mut super_key,
            };
            if *slot {
                return Err(ShortcutSpecError::DuplicateModifier(modifier));
            }
            *slot = true;
            continue;
        }
        let Some(canonical) = canonical_key(&part) else {
            return Err(ShortcutSpecError::UnknownKey(part));
        };
        if let Some(first) = key.replace(canonical.clone()) {
            return Err(ShortcutSpecError::MultipleKeys {
                first,
                second: canonical,
            });
        }
    }

    let key = key.ok_or(ShortcutSpecError::MissingKey)?;
    let parsed = ParsedShortcut {
        control,
        alt,
        shift,
        super_key,
        key,
    };
    if !parsed.has_required_modifier() {
        return Err(ShortcutSpecError::MissingModifier);
    }
    Ok(parsed)
}

/// `true` si el atajo cumple las reglas de [`parse`].
pub fn is_valid(chord: &str) -> bool {
    parse(chord).is_ok()
}

/// Valida y devuelve la forma canónica que entiende `rune::Shortcut`.
pub fn canonical_chord(chord: &str) -> Result<String, ShortcutSpecError> {
    parse(chord).map(|parsed| parsed.canonical())
}

/// `true` si el atajo es exactamente `Ctrl+S` (local de `ui.rs`).
pub fn is_local_save(chord: &str) -> bool {
    canonical_chord(chord).is_ok_and(|canonical| canonical == LOCAL_SAVE_SHORTCUT)
}

/// Valida un atajo antes de registrarlo como atajo **global**, sea del campo
/// que sea.
///
/// Es [`parse`] más la reserva de [`LOCAL_SAVE_SHORTCUT`]: `Ctrl+S` pertenece a
/// la ventana (guardado local) y ningún campo puede registrarlo globalmente,
/// porque el registro global consume la tecla antes de que llegue al handler
/// local. `parse` sigue aceptándolo para poder mostrarlo y compararlo.
pub fn validate_global(chord: &str) -> Result<ParsedShortcut, ShortcutSpecError> {
    let parsed = parse(chord)?;
    if parsed.canonical() == LOCAL_SAVE_SHORTCUT {
        return Err(ShortcutSpecError::ReservedForLocalEditing);
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotkeys::{Modifier, ShortcutSpecError, registration_spec_for};

    // 2
    #[test]
    fn spanish_and_english_tokens_translate() {
        assert_eq!(translate_part("Impr Pant"), "printscreen");
        assert_eq!(translate_part("Mayús"), "shift");
        assert_eq!(translate_part("Win"), "super");
        assert_eq!(translate_part("Control"), "ctrl");
        assert_eq!(translate_part("SUPR"), "delete");
        assert_eq!(translate_part("espacio"), "space");
        assert_eq!(
            translate_chord("Ctrl+Mayús+Impr Pant"),
            "ctrl+shift+printscreen"
        );
    }

    // 3
    #[test]
    fn modifier_order_and_case_are_normalized() {
        assert_eq!(canonical_chord("Shift+Ctrl+S").unwrap(), "ctrl+shift+s");
        assert_eq!(canonical_chord("ALT+CTRL+F11").unwrap(), "ctrl+alt+f11");
        assert_eq!(
            canonical_chord("mayus+control+alt+tecla windows+s").unwrap(),
            "ctrl+alt+shift+super+s"
        );
    }

    // 4
    #[test]
    fn key_only_is_rejected() {
        assert_eq!(parse("s"), Err(ShortcutSpecError::MissingModifier));
        assert_eq!(parse("f11"), Err(ShortcutSpecError::MissingModifier));
        assert_eq!(
            parse("printscreen"),
            Err(ShortcutSpecError::MissingModifier)
        );
    }

    // 5
    #[test]
    fn shift_or_super_alone_is_not_enough() {
        assert_eq!(parse("shift+s"), Err(ShortcutSpecError::MissingModifier));
        assert_eq!(parse("super+s"), Err(ShortcutSpecError::MissingModifier));
    }

    // 6
    #[test]
    fn duplicate_modifiers_are_rejected() {
        assert_eq!(
            parse("ctrl+ctrl+s"),
            Err(ShortcutSpecError::DuplicateModifier(Modifier::Control))
        );
        assert_eq!(
            parse("control+ctrl+s"),
            Err(ShortcutSpecError::DuplicateModifier(Modifier::Control))
        );
        assert_eq!(
            parse("shift+mayús+s"),
            Err(ShortcutSpecError::DuplicateModifier(Modifier::Shift))
        );
    }

    // 7
    #[test]
    fn modifiers_without_key_are_rejected() {
        assert_eq!(parse("ctrl+shift"), Err(ShortcutSpecError::MissingKey));
        assert_eq!(parse("ctrl"), Err(ShortcutSpecError::MissingKey));
        assert_eq!(parse("alt+mayus"), Err(ShortcutSpecError::MissingKey));
    }

    // 8
    #[test]
    fn empty_and_dangling_parts_are_rejected() {
        assert_eq!(parse(""), Err(ShortcutSpecError::Empty));
        assert_eq!(parse("   "), Err(ShortcutSpecError::Empty));
        assert_eq!(parse("ctrl++s"), Err(ShortcutSpecError::EmptyPart));
        assert_eq!(parse("ctrl+"), Err(ShortcutSpecError::EmptyPart));
        assert_eq!(parse("+s"), Err(ShortcutSpecError::EmptyPart));
    }

    // 9
    #[test]
    fn unknown_keys_are_rejected() {
        assert_eq!(
            parse("ctrl+banana"),
            Err(ShortcutSpecError::UnknownKey("banana".into()))
        );
        assert_eq!(
            parse("ctrl+f25"),
            Err(ShortcutSpecError::UnknownKey("f25".into()))
        );
        assert_eq!(
            parse("ctrl+alt+tecla"),
            Err(ShortcutSpecError::UnknownKey("tecla".into()))
        );
    }

    // 10
    #[test]
    fn multiple_keys_are_rejected() {
        assert_eq!(
            parse("ctrl+s+a"),
            Err(ShortcutSpecError::MultipleKeys {
                first: "s".into(),
                second: "a".into()
            })
        );
    }

    // 11
    #[test]
    fn ctrl_or_alt_combinations_are_accepted() {
        assert!(is_valid("alt+s"));
        assert!(is_valid("ctrl+alt+shift+f12"));
        assert!(is_valid("super+ctrl+s"));
        assert!(is_valid("ctrl+printscreen"));
        assert!(is_valid("Ctrl+Mayús+S"));
    }

    // 12
    #[test]
    fn local_ctrl_s_is_reserved_for_the_window() {
        assert!(is_local_save("Ctrl+S"));
        assert!(is_local_save("ctrl + s"));
        assert!(!is_local_save("ctrl+shift+s"));
        assert_eq!(
            registration_spec_for("Ctrl+S"),
            Err(ShortcutSpecError::ReservedForLocalEditing)
        );
        assert!(registration_spec_for("Ctrl+Mayús+S").is_ok());
    }

    // 23
    #[test]
    fn global_validation_reserves_ctrl_s_for_every_field() {
        // La reserva no depende del campo: el mismo atajo se rechaza para
        // captura, sesión y guardado.
        for field in ["capture", "session_toggle", "session_finish", "save_batch"] {
            for local in ["Ctrl+S", "ctrl + s", "S+Ctrl"] {
                assert_eq!(
                    validate_global(local),
                    Err(ShortcutSpecError::ReservedForLocalEditing),
                    "{field}: «{local}»"
                );
            }
            assert!(validate_global("Ctrl+Mayús+S").is_ok(), "{field}");
        }
        // `parse` lo sigue aceptando: hace falta para mostrarlo y compararlo.
        assert!(parse("Ctrl+S").is_ok());
        assert!(is_local_save("Ctrl+S"));
    }

    // 24
    #[test]
    fn print_and_prtsc_aliases_mean_printscreen() {
        assert_eq!(translate_part("print"), "printscreen");
        assert_eq!(translate_part("PRTSC"), "printscreen");
        assert_eq!(translate_chord("Ctrl+print"), "ctrl+printscreen");
        assert_eq!(
            canonical_chord("Ctrl+print"),
            canonical_chord("Ctrl+Impr Pant")
        );
        assert_eq!(
            canonical_chord("prtsc"),
            Err(ShortcutSpecError::MissingModifier)
        );
    }
}
