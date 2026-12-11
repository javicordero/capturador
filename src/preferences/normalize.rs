//! Normalización y validación de valores: atajos y coherencia de Impr Pant.
//!
//! La normalización de atajos solo colapsa espacios y mayúsculas alrededor de
//! `+` (nunca reescribe lo persistido), detecta duplicados internos y migra el
//! defecto retirado de sesión. `sanitize` corrige en memoria los tríos
//! incoherentes de Impr Pant; no toca el registro ni el disco.

use crate::preferences::defaults::{
    DEFAULT_HOTKEY_SESSION_TOGGLE, FALLBACK_HOTKEY_SESSION_TOGGLE, LEGACY_HOTKEY_SESSION_TOGGLE,
    SECOND_FALLBACK_HOTKEY_SESSION_TOGGLE,
};
use crate::preferences::model::{Hotkeys, Preferences};

/// Conflicto interno entre dos atajos de Capturador. No demuestra disponibilidad
/// en el sistema ni en otras aplicaciones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotkeyConflict {
    /// Nombre del campo de [`Hotkeys`] que aparece primero.
    pub first: &'static str,
    /// Nombre del campo de [`Hotkeys`] que repite el atajo.
    pub second: &'static str,
    /// Forma normalizada usada para comparar duplicados internos.
    pub normalized: String,
}

/// Busca duplicados internos entre atajos, sin hablar con el SO.
///
/// Normaliza espacios exteriores, espacios alrededor de `+` y mayúsculas. No
/// reescribe el valor persistido. Atajos vacíos siguen guardándose; la validez
/// sintáctica, conflictos externos, registro y reversión son de integración.
pub fn find_conflicts(hotkeys: &Hotkeys) -> Vec<HotkeyConflict> {
    let fields = [
        ("capture", hotkeys.capture.as_str()),
        ("session_toggle", hotkeys.session_toggle.as_str()),
        ("session_finish", hotkeys.session_finish.as_str()),
        ("save_batch", hotkeys.save_batch.as_str()),
    ];
    let mut conflicts = Vec::new();
    for (index, (name, value)) in fields.iter().enumerate() {
        let normalized = normalize_hotkey(value);
        for (earlier, earlier_value) in &fields[..index] {
            if normalize_hotkey(earlier_value) == normalized {
                conflicts.push(HotkeyConflict {
                    first: earlier,
                    second: name,
                    normalized: normalized.clone(),
                });
            }
        }
    }
    conflicts
}

fn normalize_hotkey(value: &str) -> String {
    value
        .trim()
        .split('+')
        .map(|part| part.trim().to_lowercase())
        .collect::<Vec<_>>()
        .join("+")
}

/// `true` si `candidate` ya está asignado a otra ranura viva (captura,
/// finalización o guardado) según la normalización de [`find_conflicts`].
fn hotkey_taken(hotkeys: &Hotkeys, candidate: &str) -> bool {
    [
        &hotkeys.capture,
        &hotkeys.session_finish,
        &hotkeys.save_batch,
    ]
    .iter()
    .any(|other| normalize_hotkey(other) == normalize_hotkey(candidate))
}

/// Migra en memoria el defecto retirado de sesión al interruptor único.
///
/// Solo actúa si el valor guardado es (normalizado) el antiguo
/// `Ctrl+Mayús+Impr Pant`; un valor personalizado se respeta. Si el nuevo
/// defecto `Ctrl+Impr Pant` ya está ocupado por otra ranura, prueba
/// alternativas documentadas para no crear un duplicado; si todas están
/// ocupadas deja el defecto nuevo y [`find_conflicts`] lo señalará.
pub(super) fn migrate_session_toggle(hotkeys: &mut Hotkeys) {
    if normalize_hotkey(&hotkeys.session_toggle) != normalize_hotkey(LEGACY_HOTKEY_SESSION_TOGGLE) {
        return;
    }
    for candidate in [
        DEFAULT_HOTKEY_SESSION_TOGGLE,
        FALLBACK_HOTKEY_SESSION_TOGGLE,
        SECOND_FALLBACK_HOTKEY_SESSION_TOGGLE,
    ] {
        if !hotkey_taken(hotkeys, candidate) {
            hotkeys.session_toggle = candidate.to_owned();
            return;
        }
    }
    hotkeys.session_toggle = DEFAULT_HOTKEY_SESSION_TOGGLE.to_owned();
}

impl Preferences {
    /// Copia con el trío de Impr Pant saneado según las reglas documentadas.
    ///
    /// Idempotente: sanear dos veces da el mismo resultado. [`load`](crate::preferences::load),
    /// [`deserialize`](crate::preferences::deserialize), [`save`](crate::preferences::save) y [`serialize`](crate::preferences::serialize) ya la aplican; se expone por si
    /// la integración quiere normalizar antes de comparar o guardar.
    pub fn sanitized(&self) -> Self {
        let mut copy = self.clone();
        copy.sanitize();
        copy
    }

    pub(super) fn sanitize(&mut self) {
        // Un DWORD previo concreto demuestra que el valor existía.
        if self.printscreen_previous.is_some() && !self.printscreen_was_present {
            self.printscreen_was_present = true;
        }
        // Existía según la bandera pero no se conoce el valor: sin respaldo
        // revertible. Se vuelve a los valores por defecto en lugar de arriesgar
        // un borrado del ajuste de Windows.
        if self.printscreen_previous.is_none() && self.printscreen_was_present {
            self.printscreen_was_present = false;
            self.printscreen_backup_active = false;
        }
        // Un respaldo que «cambió» al mismo valor no tiene nada que revertir:
        // se desactiva y ambos valores quedan como histórico (nunca se
        // reactiva un trío inactivo).
        if self.printscreen_backup_active
            && self.printscreen_previous.is_some()
            && self.printscreen_previous == self.printscreen_written_value
        {
            self.printscreen_backup_active = false;
        }
        // Una fecha sin acción registrada no informa de nada.
        if self.printscreen_last_change.is_none() && self.printscreen_changed_at.is_some() {
            self.printscreen_changed_at = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::defaults::*;
    use crate::preferences::model::*;
    use crate::preferences::error::*;
    use crate::preferences::json::*;
    use crate::preferences::store::*;
    use crate::preferences::system::*;
    use crate::preferences::test_support::*;

    #[test]
    fn legacy_session_toggle_is_migrated_to_the_single_toggle() {
        // El defecto retirado pasa al interruptor único.
        let migrated =
            deserialize(r#"{"version":1,"hotkeys":{"session_toggle":"Ctrl+Mayús+Impr Pant"}}"#)
                .unwrap();
        assert_eq!(migrated.hotkeys.session_toggle, "Ctrl+Impr Pant");
        // La finalización conserva su propio defecto y no choca con la sesión.
        assert_eq!(
            migrated.hotkeys.session_finish,
            DEFAULT_HOTKEY_SESSION_FINISH
        );
        assert!(find_conflicts(&migrated.hotkeys).is_empty());
        // También con espacios/mayúsculas distintas.
        let normalized = deserialize(
            r#"{"version":1,"hotkeys":{"session_toggle":" ctrl + mayús + impr pant "}}"#,
        )
        .unwrap();
        assert_eq!(normalized.hotkeys.session_toggle, "Ctrl+Impr Pant");

        // Un valor personalizado no se toca.
        let custom =
            deserialize(r#"{"version":1,"hotkeys":{"session_toggle":"Alt+F10"}}"#).unwrap();
        assert_eq!(custom.hotkeys.session_toggle, "Alt+F10");

        // Si el nuevo defecto ya está ocupado por capture, se conserva capture
        // y la sesión elige la alternativa documentada.
        let conflict = deserialize(
            r#"{"version":1,"hotkeys":{"capture":"Ctrl+Impr Pant","session_toggle":"Ctrl+Mayús+Impr Pant"}}"#,
        )
        .unwrap();
        assert_eq!(conflict.hotkeys.capture, "Ctrl+Impr Pant");
        assert_eq!(conflict.hotkeys.session_toggle, "Ctrl+Alt+Impr Pant");
        assert!(find_conflicts(&conflict.hotkeys).is_empty());

        // Si también está ocupada la alternativa, la segunda.
        let second = deserialize(
            r#"{"version":1,"hotkeys":{"capture":"Ctrl+Impr Pant","save_batch":"Ctrl+Alt+Impr Pant","session_toggle":"Ctrl+Mayús+Impr Pant"}}"#,
        )
        .unwrap();
        assert_eq!(second.hotkeys.session_toggle, "Ctrl+Alt+Mayús+Impr Pant");
        assert!(find_conflicts(&second.hotkeys).is_empty());

        // Archivo antiguo completo: al guardar queda el nuevo valor y ya no
        // aparece ni el atajo retirado ni el antiguo de sesión.
        let temp = TempDir::new("session-migration");
        let path = temp.path(FILE_NAME);
        write(
            &path,
            r#"{"version":1,"hotkeys":{"capture":"Impr Pant","capture_append":"Ctrl+Impr Pant","session_toggle":"Ctrl+Mayús+Impr Pant","save_batch":"Ctrl+Mayús+S"}}"#,
        );
        let report = load(&path);
        assert_eq!(report.status, LoadStatus::Loaded);
        assert_eq!(report.preferences.hotkeys.session_toggle, "Ctrl+Impr Pant");
        save(&path, &report.preferences).unwrap();
        let root = read_object(&path);
        let Some(Json::Object(hotkeys)) = obj(&root, "hotkeys") else {
            panic!();
        };
        assert_eq!(
            obj(hotkeys, "session_toggle"),
            Some(&Json::String("Ctrl+Impr Pant".into()))
        );
        assert!(obj(hotkeys, "capture_append").is_none());
    }

    #[test]
    fn previous_equal_to_written_deactivates_backup_keeping_history() {
        let preferences = deserialize(
            r#"{"version":1,"printscreen_previous":0,"printscreen_was_present":true,"printscreen_backup_active":true,"printscreen_written_value":0,"printscreen_origin":"app-settings"}"#,
        )
        .unwrap();
        assert!(!preferences.printscreen_backup_active);
        assert_eq!(preferences.printscreen_previous, Some(0));
        assert_eq!(preferences.printscreen_written_value, Some(0));
        assert_eq!(
            preferences.printscreen_origin,
            Some(PrintScreenOrigin::AppSettings)
        );
        assert_eq!(
            preferences.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );
        // No se reactiva al guardar y volver a cargar.
        assert_eq!(deserialize(&serialize(&preferences)).unwrap(), preferences);

        // `written_value` con el respaldo inactivo se conserva como histórico.
        let inactive = deserialize(r#"{"version":1,"printscreen_written_value":0}"#).unwrap();
        assert_eq!(inactive.printscreen_written_value, Some(0));
        assert!(!inactive.printscreen_backup_active);
        assert_eq!(inactive.printscreen_previous, None);
    }

    #[test]
    fn incoherent_printscreen_backup_is_sanitized_on_load_and_save() {
        // DWORD previo con bandera de presencia falsa → se corrige a `true`:
        // un valor concreto demuestra que existía.
        let corrected = deserialize(
            r#"{"version":1,"printscreen_previous":7,"printscreen_was_present":false,"printscreen_backup_active":true}"#,
        )
        .unwrap();
        assert!(corrected.printscreen_was_present);
        assert_eq!(corrected.printscreen_previous, Some(7));
        assert_eq!(
            corrected.printscreen_backup(),
            PrintScreenBackupState::Present(7)
        );

        // Presencia sin valor conocido → respaldo descartado: revertir borraría
        // el ajuste de Windows sin saber qué había.
        let discarded = deserialize(
            r#"{"version":1,"printscreen_backup_active":true,"printscreen_was_present":true}"#,
        )
        .unwrap();
        assert_eq!(
            discarded.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );
        assert!(!discarded.printscreen_backup_active);
        assert!(!discarded.printscreen_was_present);
        assert_eq!(discarded.printscreen_previous, None);

        // Valor ausente con respaldo activo es coherente: revertir = borrar.
        let absent = deserialize(
            r#"{"version":1,"printscreen_backup_active":true,"printscreen_was_present":false,"printscreen_previous":null}"#,
        )
        .unwrap();
        assert_eq!(absent.printscreen_backup(), PrintScreenBackupState::Absent);

        // Una fecha sin acción no informa de nada.
        let dated = deserialize(r#"{"version":1,"printscreen_changed_at":1700000000}"#).unwrap();
        assert_eq!(dated.printscreen_changed_at, None);
        assert_eq!(dated.printscreen_last_change, None);

        // Reglas idempotentes.
        for preferences in [&corrected, &discarded, &absent, &dated] {
            let once = preferences.sanitized();
            assert_eq!(once, preferences.sanitized());
            assert_eq!(once.sanitized(), once);
        }

        // Lo saneado se escribe tal cual y vuelve a cargar sin cambios.
        let temp = TempDir::new("printscreen-sanitize-disk");
        let path = temp.path(FILE_NAME);
        write(
            &path,
            r#"{"version":1,"printscreen_previous":2,"printscreen_was_present":false}"#,
        );
        let mut preferences = load(&path).preferences;
        assert_eq!(
            preferences.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );
        assert!(preferences.printscreen_was_present, "corregido al cargar");
        preferences.theme = Theme::Light;
        save(&path, &preferences).unwrap();
        let root = read_object(&path);
        assert_eq!(
            obj(&root, "printscreen_previous"),
            Some(&Json::Number("2".into()))
        );
        assert_eq!(
            obj(&root, "printscreen_was_present"),
            Some(&Json::Bool(true))
        );
        assert_eq!(
            obj(&root, "printscreen_backup_active"),
            Some(&Json::Bool(false))
        );

        // Incluso si el llamador construye el trío incoherente en memoria,
        // `save` escribe el estado saneado (no toca el registro).
        let incoherent = Preferences {
            printscreen_backup_active: true,
            printscreen_was_present: true,
            printscreen_previous: None,
            ..Preferences::default()
        };
        save(&path, &incoherent).unwrap();
        let root = read_object(&path);
        assert_eq!(
            obj(&root, "printscreen_backup_active"),
            Some(&Json::Bool(false))
        );
        assert_eq!(
            obj(&root, "printscreen_was_present"),
            Some(&Json::Bool(false))
        );
        assert_eq!(obj(&root, "printscreen_previous"), Some(&Json::Null));
        assert_eq!(
            load(&path).preferences.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );
    }

    // -- conflictos de atajos (sin prometer registro) --------------------------

    #[test]
    fn find_conflicts_reports_internal_duplicates_without_rejecting_save() {
        let mut hotkeys = Hotkeys::default();
        assert!(find_conflicts(&hotkeys).is_empty());
        hotkeys.session_toggle = " impr pant ".into();
        hotkeys.capture = "IMPR PANT".into();
        let conflicts = find_conflicts(&hotkeys);
        assert_eq!(conflicts.len(), 1, "{conflicts:?}");
        assert_eq!(conflicts[0].first, "capture");
        assert_eq!(conflicts[0].second, "session_toggle");
        assert_eq!(conflicts[0].normalized, "impr pant");

        hotkeys.capture = "Impr Pant".into();
        hotkeys.session_toggle = "Ctrl+Impr Pant".into();
        // La normalización no traduce nombres de teclas: «shift» y «Mayús» no
        // son el mismo chord para este motor, así que no hay conflicto.
        hotkeys.save_batch = "ctrl+shift+impr pant".into();
        assert!(
            find_conflicts(&hotkeys).is_empty(),
            "no se traducen alias de teclas"
        );

        // Solo se ignoran espacios exteriores/alrededor de `+` y mayúsculas.
        hotkeys.save_batch = " ctrl + impr pant ".into();
        let conflicts = find_conflicts(&hotkeys);
        assert_eq!(conflicts.len(), 1, "{conflicts:?}");
        assert_eq!(conflicts[0].first, "session_toggle");
        assert_eq!(conflicts[0].second, "save_batch");
        assert_eq!(conflicts[0].normalized, "ctrl+impr pant");

        let temp = TempDir::new("conflicts-save");
        let path = temp.path(FILE_NAME);
        let preferences = Preferences {
            hotkeys,
            ..Preferences::default()
        };
        // Este motor informa; registro/reversión son Fase 5 de integración.
        save(&path, &preferences).unwrap();
    }
}
