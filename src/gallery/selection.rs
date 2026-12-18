//! Selección, ancla y arrastre. Todo se resuelve por [`Item::id`] estable,
//! nunca por la posición del vector.

use rune::{DragItem, DragOperation, Mods, Tx};

use super::{Direction, Gallery};

/// Estado derivado de los ítems visibles en el modelo, incluso si hay una
/// reconciliación pendiente. Solo las acciones materializan el vector de ids.
#[derive(Default)]
pub(crate) struct SelectionSummary {
    pub count: usize,
    pub target: Option<u64>,
    pub can_before: bool,
    pub can_after: bool,
}

// Contador de pruebas: cuántas veces se reconstruye la selección. Solo existe
// bajo `cfg(test)`; mide que la vista no materialice ids por frame.
#[cfg(test)]
thread_local! {
    static SELECTED_IDS_CALLS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn selected_ids_calls() -> u64 {
    SELECTED_IDS_CALLS.with(std::cell::Cell::get)
}

#[cfg(test)]
pub(super) fn reset_selected_ids_calls() {
    SELECTED_IDS_CALLS.with(|calls| calls.set(0));
}

impl Gallery {
    /// IDs seleccionados en orden visible, sin duplicados.
    pub fn selected_ids(&self) -> Vec<u64> {
        #[cfg(test)]
        SELECTED_IDS_CALLS.with(|calls| calls.set(calls.get() + 1));
        self.items
            .iter()
            .filter(|item| self.selected.contains(&item.id))
            .map(|item| item.id)
            .collect()
    }

    pub fn is_selected(&self, id: u64) -> bool {
        // Con la reconciliación aplazada (galería oculta) la selección puede
        // conservar ids que ya no están en el lote hasta el siguiente
        // `sync_thumbnails`; se filtran aquí para no cambiar lo observable.
        self.selected.contains(&id)
            && (!self.prune_pending || self.items.iter().any(|item| item.id == id))
    }

    pub fn select_all(&mut self) {
        self.selected = self.items.iter().map(|item| item.id).collect();
        self.anchor = self.items.first().map(|item| item.id);
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    /// Alterna un ID sin modificadores; la selección no contigua se conserva.
    pub fn toggle_item(&mut self, id: u64) {
        if !self.items.iter().any(|item| item.id == id) {
            return;
        }
        if !self.selected.remove(&id) {
            self.selected.insert(id);
        }
        self.anchor = Some(id);
    }

    /// Ctrl/Cmd alterna, Shift amplía desde el ancla y Shift+Ctrl añade el
    /// rango; una pulsación simple selecciona solo `id`.
    pub fn click_item(&mut self, id: u64, mods: Mods) {
        let Some(index) = self.items.iter().position(|item| item.id == id) else {
            return;
        };
        let toggle = mods.ctrl || mods.cmd;
        let extend = mods.shift;

        if extend {
            let anchor_id = self.anchor.unwrap_or(id);
            let anchor = self
                .items
                .iter()
                .position(|item| item.id == anchor_id)
                .unwrap_or(index);
            let lo = anchor.min(index);
            let hi = anchor.max(index);
            let range = self.items[lo..=hi].iter().map(|item| item.id);
            if toggle {
                self.selected.extend(range);
            } else {
                self.selected = range.collect();
            }
            if self.anchor.is_none() {
                self.anchor = Some(id);
            }
        } else if toggle {
            if !self.selected.remove(&id) {
                self.selected.insert(id);
            }
            self.anchor = Some(id);
        } else {
            self.selected.clear();
            self.selected.insert(id);
            self.anchor = Some(id);
        }
    }

    /// Pulsación primaria en una tarjeta: sin modificadores abre la captura
    /// en la aplicación predeterminada; Ctrl/Cmd o Shift mantienen la
    /// selección múltiple de siempre.
    pub fn press_card(&mut self, id: u64, mods: Mods, tx: &mut Tx) {
        if mods.ctrl || mods.cmd || mods.shift {
            self.click_item(id, mods);
        } else {
            self.request_open(id, tx);
        }
    }

    /// Pulsación secundaria: alterna la captura en la selección múltiple sin
    /// abrirla y conserva el resto de la selección.
    pub fn secondary_click_item(&mut self, id: u64) {
        self.toggle_item(id);
    }

    /// Arrastre externo de archivos reales, solo copia.
    pub fn drag_item(&self, id: u64) -> Option<DragItem> {
        let source = self.items.iter().find(|item| item.id == id)?;
        let mut drag = DragItem::new().operation(DragOperation::Copy);
        if !self.selected.contains(&id) {
            return Some(drag.file(source.path.clone()));
        }
        for item in &self.items {
            if self.selected.contains(&item.id) {
                drag = drag.file(item.path.clone());
            }
        }
        Some(drag)
    }

    /// Una pasada para cabecera y barra. Para mover antes basta un hueco
    /// anterior a un seleccionado; para mover después, el caso inverso.
    pub(crate) fn selection_summary(&self) -> SelectionSummary {
        let mut summary = SelectionSummary::default();
        let mut anchor = None;
        let mut last_selected = None;
        if !self.selected.is_empty() || self.anchor.is_some() {
            for (index, item) in self.items.iter().enumerate() {
                if self.anchor == Some(item.id) {
                    anchor = self.anchor;
                }
                if self.selected.contains(&item.id) {
                    summary.can_before |= index > summary.count;
                    summary.count += 1;
                    last_selected = Some(item.id);
                } else {
                    summary.can_after |= summary.count > 0;
                }
            }
        }
        summary.target = anchor
            .or(last_selected)
            .or_else(|| self.items.last().map(|item| item.id));
        summary
    }

    pub fn can_move(&self, direction: Direction) -> bool {
        let summary = self.selection_summary();
        match direction {
            Direction::Before => summary.can_before,
            Direction::After => summary.can_after,
        }
    }

    pub fn target_id(&self) -> Option<u64> {
        self.selection_summary().target
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, path::PathBuf, sync::Arc};

    use rune::Tx;

    use crate::gallery::{
        Action, Direction, Item,
        model::{apply_move, item_ids},
        test_support::{item, items, mods},
    };

    /// La comprobación anterior, como oráculo: clonar, mover y comparar ids.
    fn reference_can_move(items: &[Item], selected: &BTreeSet<u64>, direction: Direction) -> bool {
        if selected.is_empty() {
            return false;
        }
        let ids = items
            .iter()
            .filter(|item| selected.contains(&item.id))
            .map(|item| item.id)
            .collect::<Vec<_>>();
        let mut reordered = items.to_vec();
        apply_move(&mut reordered, &ids, direction);
        item_ids(&reordered) != item_ids(items)
    }

    #[test]
    fn can_move_matches_apply_move_for_every_selection_subset() {
        let sources = [
            items(),
            // Ids repetidos: la pertenencia es por id, no por posición.
            vec![
                item(1, "a.png"),
                item(2, "b.png"),
                item(1, "a-otra.png"),
                item(3, "c.png"),
            ],
        ];
        for source in sources {
            for mask in 0u32..(1 << source.len()) {
                let mut gallery = Gallery::with_items(|_, _| {}, source.clone());
                let selected = source
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| mask >> index & 1 == 1)
                    .map(|(_, item)| item.id)
                    .collect::<BTreeSet<_>>();
                gallery.selected = selected.clone();
                gallery.anchor = selected.first().copied();
                assert_eq!(
                    gallery.selection_summary().count,
                    gallery.selected_ids().len()
                );
                for direction in [Direction::Before, Direction::After] {
                    assert_eq!(
                        gallery.can_move(direction),
                        reference_can_move(&source, &selected, direction),
                        "máscara {mask}, {direction:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn can_move_with_the_whole_batch_selected_is_false() {
        let items = (1..=5000)
            .map(|id| item(id, &format!("Captura-{id}.png")))
            .collect::<Vec<_>>();
        let mut gallery = Gallery::with_items(|_, _| {}, items);
        gallery.select_all();
        assert!(!gallery.can_move(Direction::Before));
        assert!(!gallery.can_move(Direction::After));
        // Un hueco en medio sí permite mover: primero sin seleccionar.
        gallery.toggle_item(1);
        assert!(gallery.can_move(Direction::Before));
        assert!(!gallery.can_move(Direction::After));
    }

    #[test]
    fn target_prefers_a_present_anchor_then_last_selected_then_last_item() {
        let mut gallery = Gallery::with_items(|_, _| {}, items());
        assert_eq!(gallery.target_id(), Some(5), "sin selección, la última");
        gallery.toggle_item(3);
        assert_eq!(gallery.target_id(), Some(3));
        gallery.toggle_item(1);
        assert_eq!(gallery.target_id(), Some(1), "el ancla manda");
        gallery.anchor = None;
        assert_eq!(
            gallery.target_id(),
            Some(3),
            "sin ancla, la última seleccionada"
        );
        gallery.anchor = Some(99);
        assert_eq!(
            gallery.target_id(),
            Some(3),
            "un ancla fuera del lote se ignora"
        );
        gallery.clear_selection();
        assert_eq!(gallery.target_id(), Some(5));
    }

    #[test]
    fn plain_ctrl_shift_and_accessible_selection_are_stable_and_non_contiguous() {
        let mut gallery = Gallery::with_items(|_, _| {}, items());
        gallery.click_item(2, mods(false, false));
        assert_eq!(gallery.selected_ids(), [2]);
        gallery.click_item(4, mods(true, false));
        gallery.click_item(5, mods(true, false));
        assert_eq!(gallery.selected_ids(), [2, 4, 5]);
        gallery.click_item(4, mods(true, false));
        assert_eq!(gallery.selected_ids(), [2, 5]);

        gallery.click_item(1, mods(false, false));
        gallery.click_item(4, mods(false, true));
        assert_eq!(gallery.selected_ids(), [1, 2, 3, 4]);
        gallery.clear_selection();
        gallery.click_item(1, mods(false, false));
        gallery.click_item(3, mods(true, false));
        gallery.click_item(5, mods(true, true));
        assert_eq!(gallery.selected_ids(), [1, 3, 4, 5]);
        gallery.toggle_item(3);
        assert_eq!(gallery.selected_ids(), [1, 4, 5]);
        gallery.toggle_item(99);
        assert_eq!(gallery.selected_ids(), [1, 4, 5]);
    }

    #[test]
    fn can_move_and_request_move_emit_selected_ids_once() {
        let actions = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&actions);
        let mut gallery = Gallery::with_items(
            move |action, _tx| sink.lock().unwrap().push(action),
            items(),
        );
        let mut tx = Tx::default();
        assert!(!gallery.can_move(Direction::Before));
        gallery.request_move(Direction::Before, &mut tx);
        assert!(actions.lock().unwrap().is_empty());
        gallery.toggle_item(3);
        assert!(gallery.can_move(Direction::Before));
        gallery.request_move(Direction::Before, &mut tx);
        assert_eq!(
            actions.lock().unwrap().as_slice(),
            [Action::Move(vec![3], Direction::Before)]
        );
    }

    #[test]
    fn primary_press_opens_and_right_press_selects_for_multiple() {
        let actions = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&actions);
        let mut gallery = Gallery::with_items(
            move |action, _tx| sink.lock().unwrap().push(action),
            items(),
        );
        let mut tx = Tx::default();

        gallery.press_card(2, mods(false, false), &mut tx);
        assert_eq!(actions.lock().unwrap().pop(), Some(Action::Open(2)));
        assert!(
            gallery.selected_ids().is_empty(),
            "abrir con clic izquierdo no cambia la selección"
        );

        gallery.press_card(4, mods(true, false), &mut tx);
        gallery.press_card(1, mods(true, false), &mut tx);
        assert_eq!(gallery.selected_ids(), [1, 4]);
        assert!(actions.lock().unwrap().is_empty(), "Ctrl+clic no abre");

        gallery.secondary_click_item(2);
        assert_eq!(gallery.selected_ids(), [1, 2, 4]);
        gallery.secondary_click_item(2);
        assert_eq!(gallery.selected_ids(), [1, 4]);
        assert!(actions.lock().unwrap().is_empty(), "clic derecho no abre");
    }

    #[test]
    fn drag_out_is_copy_only_real_paths_from_selection_in_visible_order() {
        let mut gallery = Gallery::with_items(
            |_, _| {},
            vec![
                Item::new(1, r"C:\Capturas\ñandú-图片.png"),
                Item::new(2, r"C:\Capturas\café.png"),
                Item::new(3, r"C:\Capturas\tercera.png"),
            ],
        );
        gallery.toggle_item(3);
        gallery.toggle_item(1);
        let drag = gallery.drag_item(3).expect("payload");
        assert_eq!(
            drag.paths(),
            &[
                PathBuf::from(r"C:\Capturas\ñandú-图片.png"),
                PathBuf::from(r"C:\Capturas\tercera.png"),
            ]
        );
        assert!(drag.offers(DragOperation::Copy));
        assert!(!drag.offers(DragOperation::Move));
        assert!(drag.png_data().is_none());
        assert!(!drag.drops_within_app());
        let single = gallery.drag_item(2).expect("unselected item drags alone");
        assert_eq!(single.paths(), &[PathBuf::from(r"C:\Capturas\café.png")]);
        assert!(gallery.drag_item(99).is_none());
    }
}
