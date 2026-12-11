//! Plan atómico de re-registro: liberar antes de registrar y restaurar si falla.

use std::{collections::BTreeSet, fmt};

use super::model::LOCAL_SAVE_SHORTCUT;
use super::parse::{is_local_save, translate_chord};

/// Paso del plan de re-registro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReregistrationStep {
    /// Suelta lo que la ranura tenga vivo (idempotente).
    Release { index: usize },
    /// Registra `chord` en `index`, que debe estar libre.
    Register { index: usize, chord: String },
}

impl ReregistrationStep {
    /// Ranura a la que afecta.
    pub fn index(&self) -> usize {
        match self {
            Self::Release { index } | Self::Register { index, .. } => *index,
        }
    }
}

/// Error al planificar. Todos son deterministas y no tocan el sistema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanError {
    /// Índice fuera de la tabla de ranuras.
    SlotOutOfRange { index: usize, slots: usize },
    /// El mismo índice aparece dos veces en el destino.
    DuplicateIndex { index: usize },
    /// Dos ranuras acabarían con el mismo atajo (comparado ya normalizado).
    DuplicateTarget {
        chord: String,
        first: usize,
        second: usize,
    },
    /// El atajo destino es `Ctrl+S`, reservado para la ventana.
    ReservedChord { index: usize },
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SlotOutOfRange { index, slots } => {
                write!(f, "La ranura {index} no existe (hay {slots}).")
            }
            Self::DuplicateIndex { index } => {
                write!(f, "La ranura {index} aparece dos veces en el destino.")
            }
            Self::DuplicateTarget {
                chord,
                first,
                second,
            } => write!(
                f,
                "Las ranuras {first} y {second} acabarían con el mismo atajo «{chord}»."
            ),
            Self::ReservedChord { index } => write!(
                f,
                "La ranura {index} no puede usar «{LOCAL_SAVE_SHORTCUT}»: es el atajo local de la ventana."
            ),
        }
    }
}

impl std::error::Error for PlanError {}

/// Clave de comparación: la misma traducción ES/EN del registro, en
/// minúsculas. Iguala «Impr Pant» con «printscreen» sin validar.
fn chord_key(chord: &str) -> String {
    translate_chord(chord)
}

/// Plan de re-registro atómico: primero suelta todo lo que estorba y solo
/// después registra, de modo que una permutación (A↔B) no falle por el doble
/// registro temporal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReregistrationPlan {
    steps: Vec<ReregistrationStep>,
    rollback: Vec<ReregistrationStep>,
}

impl ReregistrationPlan {
    /// Pasos en orden de ejecución.
    pub fn steps(&self) -> &[ReregistrationStep] {
        &self.steps
    }

    /// Pasos para restaurar el estado anterior si algo falla.
    pub fn rollback_steps(&self) -> &[ReregistrationStep] {
        &self.rollback
    }

    /// `true` si no hay nada que hacer.
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Índices que el plan suelta antes de registrar nada.
    pub fn released(&self) -> Vec<usize> {
        self.steps
            .iter()
            .filter_map(|step| match step {
                ReregistrationStep::Release { index } => Some(*index),
                ReregistrationStep::Register { .. } => None,
            })
            .collect()
    }

    /// Posición del primer `Register`; todo lo anterior son liberaciones.
    pub fn first_register(&self) -> Option<usize> {
        self.steps
            .iter()
            .position(|step| matches!(step, ReregistrationStep::Register { .. }))
    }
}

/// Planifica el re-registro de `desired` (ranura, atajo final) sobre `current`
/// (atajo vivo por ranura, `None` si está libre).
///
/// - Rechaza `Ctrl+S` en cualquier ranura (reserva de la ventana), aunque el
///   llamante no lo haya validado antes.
/// - No revalida la sintaxis de cada atajo: `hotkey_route` ya lo hace antes de
///   planificar. Rechaza índices repetidos o fuera de rango y destinos
///   duplicados.
/// - Suelta toda ranura cuyo atajo cambia antes de registrar la primera, así
///   una permutación no choca consigo misma.
/// - Si un registro falla al aplicar, [`apply_reregistration`] suelta lo nuevo
///   y restaura lo anterior.
pub fn plan_reregistration(
    current: &[Option<String>],
    desired: &[(usize, String)],
) -> Result<ReregistrationPlan, PlanError> {
    let slots = current.len();
    let mut final_state = current.to_vec();
    let mut seen = BTreeSet::new();
    for (index, chord) in desired {
        if *index >= slots {
            return Err(PlanError::SlotOutOfRange {
                index: *index,
                slots,
            });
        }
        if !seen.insert(*index) {
            return Err(PlanError::DuplicateIndex { index: *index });
        }
        if is_local_save(chord) {
            return Err(PlanError::ReservedChord { index: *index });
        }
        final_state[*index] = Some(chord.clone());
    }
    for first in 0..slots {
        for second in (first + 1)..slots {
            if let (Some(a), Some(b)) = (&final_state[first], &final_state[second])
                && chord_key(a) == chord_key(b)
            {
                return Err(PlanError::DuplicateTarget {
                    chord: a.clone(),
                    first,
                    second,
                });
            }
        }
    }

    let mut steps = Vec::new();
    let mut rollback = Vec::new();
    for (index, current_chord) in current.iter().enumerate() {
        let Some(current_chord) = current_chord else {
            continue;
        };
        let final_chord = final_state[index].as_deref().unwrap_or_default();
        if chord_key(current_chord) != chord_key(final_chord) {
            steps.push(ReregistrationStep::Release { index });
            rollback.push(ReregistrationStep::Register {
                index,
                chord: current_chord.clone(),
            });
        }
    }
    for (index, chord) in desired {
        let already = current[*index]
            .as_deref()
            .is_some_and(|held| chord_key(held) == chord_key(chord));
        if !already {
            steps.push(ReregistrationStep::Register {
                index: *index,
                chord: chord.clone(),
            });
        }
    }
    Ok(ReregistrationPlan { steps, rollback })
}

/// Fallo al aplicar un plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReregistrationFailure {
    /// Error del registro que falló.
    pub message: String,
    /// `true` si se pudo volver a registrar todo lo anterior.
    pub restored: bool,
}

impl fmt::Display for ReregistrationFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.restored {
            write!(f, "{} Se restauraron los atajos anteriores.", self.message)
        } else {
            write!(
                f,
                "{} Además no se pudieron restaurar todos los atajos anteriores.",
                self.message
            )
        }
    }
}

/// Aplica un [`ReregistrationPlan`] con las operaciones reales inyectadas.
///
/// `release` debe ser idempotente (soltar una ranura libre no hace nada) y
/// `register` debe dejar la ranura vacía si falla, como `install_hotkey`. Ante
/// un fallo: suelta todo lo nuevo, intenta restaurar lo anterior y devuelve el
/// motivo junto con si la restauración fue completa.
pub fn apply_reregistration<R, G>(
    plan: &ReregistrationPlan,
    mut release: R,
    mut register: G,
) -> Result<(), ReregistrationFailure>
where
    R: FnMut(usize),
    G: FnMut(usize, &str) -> Result<(), String>,
{
    let mut installed = Vec::new();
    for step in plan.steps() {
        match step {
            ReregistrationStep::Release { index } => release(*index),
            ReregistrationStep::Register { index, chord } => {
                if let Err(message) = register(*index, chord) {
                    release(*index);
                    for done in installed.iter().rev() {
                        release(*done);
                    }
                    let mut restored = true;
                    for step in plan.rollback_steps() {
                        if let ReregistrationStep::Register { index, chord } = step
                            && register(*index, chord).is_err()
                        {
                            restored = false;
                        }
                    }
                    return Err(ReregistrationFailure { message, restored });
                }
                installed.push(*index);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeRegistry {
        slots: Vec<Option<String>>,
        fail_on: Vec<(usize, String)>,
    }

    impl FakeRegistry {
        fn new(chords: &[Option<&str>]) -> Self {
            Self {
                slots: chords
                    .iter()
                    .map(|chord| chord.map(str::to_string))
                    .collect(),
                ..Self::default()
            }
        }

        fn release(&mut self, index: usize) {
            if let Some(slot) = self.slots.get_mut(index) {
                *slot = None;
            }
        }

        fn register(&mut self, index: usize, chord: &str) -> Result<(), String> {
            if self.fail_on.iter().any(|(fail_index, fail_chord)| {
                *fail_index == index && fail_chord.eq_ignore_ascii_case(chord)
            }) {
                return Err(format!("«{chord}» rechazado para la ranura {index}"));
            }
            for (other, slot) in self.slots.iter().enumerate() {
                if other != index && slot.as_deref() == Some(chord) {
                    return Err(format!("«{chord}» ya está registrado en la ranura {other}"));
                }
            }
            self.slots[index] = Some(chord.to_string());
            Ok(())
        }
    }

    // 25
    #[test]
    fn plan_releases_holders_before_registering() {
        let current = [
            Some("Impr Pant".to_string()),
            Some("Ctrl+Mayús+S".to_string()),
        ];
        let desired = vec![
            (0, "Ctrl+Mayús+S".to_string()),
            (1, "Impr Pant".to_string()),
        ];
        let plan = plan_reregistration(&current, &desired).unwrap();
        assert_eq!(
            plan.steps(),
            [
                ReregistrationStep::Release { index: 0 },
                ReregistrationStep::Release { index: 1 },
                ReregistrationStep::Register {
                    index: 0,
                    chord: "Ctrl+Mayús+S".into()
                },
                ReregistrationStep::Register {
                    index: 1,
                    chord: "Impr Pant".into()
                },
            ]
            .as_slice()
        );
        assert_eq!(plan.released(), vec![0, 1]);
        assert_eq!(
            plan.rollback_steps(),
            [
                ReregistrationStep::Register {
                    index: 0,
                    chord: "Impr Pant".into()
                },
                ReregistrationStep::Register {
                    index: 1,
                    chord: "Ctrl+Mayús+S".into()
                },
            ]
            .as_slice()
        );
    }

    // 26
    #[test]
    fn atomic_plan_permutes_shortcuts_that_slot_by_slot_cannot() {
        let old = ["Impr Pant", "Ctrl+Mayús+S", "Alt+F10", "Ctrl+Alt+X"];
        let current = old.map(|chord| Some(chord.to_string()));
        let desired = vec![(0, old[1].to_string()), (1, old[0].to_string())];
        // La secuencia ingenua (registrar la ranura 0 sin soltar la 1) falla:
        // Windows no admite el doble registro de la misma combinación.
        let mut naive = FakeRegistry::new(&old.map(Some));
        assert!(naive.register(0, old[1]).is_err());

        let plan = plan_reregistration(&current, &desired).unwrap();
        let registry = RefCell::new(FakeRegistry::new(&old.map(Some)));
        let result = apply_reregistration(
            &plan,
            |index| registry.borrow_mut().release(index),
            |index, chord| registry.borrow_mut().register(index, chord),
        );
        assert_eq!(result, Ok(()));
        assert_eq!(
            registry.into_inner().slots,
            [
                Some(old[1].to_string()),
                Some(old[0].to_string()),
                Some(old[2].to_string()),
                Some(old[3].to_string()),
            ]
            .to_vec()
        );
    }

    // 27
    #[test]
    fn plan_rejects_ctrl_s_duplicates_and_bad_slots() {
        let current = [None, None];
        assert_eq!(
            plan_reregistration(&current, &[(0, "Ctrl+S".into())]),
            Err(PlanError::ReservedChord { index: 0 })
        );
        assert_eq!(
            plan_reregistration(
                &current,
                &[(0, "Ctrl+Alt+X".into()), (1, "ctrl+alt+x".into())]
            ),
            Err(PlanError::DuplicateTarget {
                chord: "Ctrl+Alt+X".into(),
                first: 0,
                second: 1
            })
        );
        assert_eq!(
            plan_reregistration(&current, &[(2, "Ctrl+Alt+X".into())]),
            Err(PlanError::SlotOutOfRange { index: 2, slots: 2 })
        );
        assert_eq!(
            plan_reregistration(&current, &[(0, "Ctrl+Alt+X".into()), (0, "Alt+F10".into())]),
            Err(PlanError::DuplicateIndex { index: 0 })
        );
    }

    // 28
    #[test]
    fn plan_skips_slots_that_already_hold_the_same_chord() {
        let current = [Some("Impr Pant".to_string())];
        let plan = plan_reregistration(&current, &[(0, "printscreen".into())]).unwrap();
        assert!(plan.is_empty());
        assert!(plan.released().is_empty());
        assert_eq!(plan.first_register(), None);
    }

    // 29
    #[test]
    fn failed_registration_restores_every_previous_shortcut() {
        let old = ["Impr Pant", "Ctrl+Mayús+S", "Alt+F10"];
        let current = old.map(|chord| Some(chord.to_string()));
        let desired = vec![(0, "Ctrl+Alt+X".to_string()), (1, "Alt+F9".to_string())];
        let plan = plan_reregistration(&current, &desired).unwrap();
        let registry = RefCell::new(FakeRegistry::new(&old.map(Some)));
        registry
            .borrow_mut()
            .fail_on
            .push((0, "Ctrl+Alt+X".to_string()));
        let failure = apply_reregistration(
            &plan,
            |index| registry.borrow_mut().release(index),
            |index, chord| registry.borrow_mut().register(index, chord),
        )
        .unwrap_err();
        assert!(failure.restored, "{failure}");
        assert!(failure.message.contains("Ctrl+Alt+X"));
        assert_eq!(
            registry.into_inner().slots,
            old.map(|chord| Some(chord.to_string())).to_vec()
        );
    }

    // 30
    #[test]
    fn failed_restore_is_reported_not_hidden() {
        let old = ["Impr Pant", "Ctrl+Mayús+S"];
        let current = old.map(|chord| Some(chord.to_string()));
        let plan = plan_reregistration(&current, &[(0, "Ctrl+Alt+X".into()), (1, "Alt+F9".into())])
            .unwrap();
        let registry = RefCell::new(FakeRegistry::new(&old.map(Some)));
        {
            let mut fake = registry.borrow_mut();
            fake.fail_on.push((0, "Ctrl+Alt+X".to_string()));
            fake.fail_on.push((1, "Ctrl+Mayús+S".to_string()));
        }
        let failure = apply_reregistration(
            &plan,
            |index| registry.borrow_mut().release(index),
            |index, chord| registry.borrow_mut().register(index, chord),
        )
        .unwrap_err();
        assert!(!failure.restored);
        assert!(failure.to_string().contains("no se pudieron restaurar"));
    }
}
