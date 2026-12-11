//! Selección, ancla y arrastre. Todo se resuelve por [`Item::id`] estable,
//! nunca por la posición del vector.

use rune::{DragItem, DragOperation, Mods};

use super::{
    Direction, Gallery,
    model::{apply_move, item_ids, paths_for_ids},
};

impl Gallery {
    /// IDs seleccionados en orden visible, sin duplicados.
    pub fn selected_ids(&self) -> Vec<u64> {
        self.items
            .iter()
            .filter(|item| self.selected.contains(&item.id))
            .map(|item| item.id)
            .collect()
    }

    pub fn is_selected(&self, id: u64) -> bool {
        self.selected.contains(&id)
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

    /// IDs que se exportarían desde `id`: la selección si lo contiene, o solo
    /// ese ítem.
    pub fn drag_ids(&self, id: u64) -> Vec<u64> {
        if !self.items.iter().any(|item| item.id == id) {
            return Vec::new();
        }
        let selected = self.selected_ids();
        if selected.contains(&id) {
            selected
        } else {
            vec![id]
        }
    }

    /// Arrastre externo de archivos reales, solo copia.
    pub fn drag_item(&self, id: u64) -> Option<DragItem> {
        let ids = self.drag_ids(id);
        if ids.is_empty() {
            return None;
        }
        let mut drag = DragItem::new().operation(DragOperation::Copy);
        for path in paths_for_ids(&self.items, &ids) {
            drag = drag.file(path);
        }
        Some(drag)
    }

    /// `true` si el movimiento cambia realmente el orden visible.
    pub fn can_move(&self, direction: Direction) -> bool {
        let ids = self.selected_ids();
        if ids.is_empty() {
            return false;
        }
        let mut reordered = self.items.clone();
        apply_move(&mut reordered, &ids, direction);
        item_ids(&reordered) != item_ids(&self.items)
    }

    /// ID de la captura enfocada o, si no hay ancla, la última seleccionada;
    /// es el objetivo de fijar desde la toolbar.
    pub fn target_id(&self) -> Option<u64> {
        if let Some(anchor) = self.anchor {
            if self.items.iter().any(|item| item.id == anchor) {
                return Some(anchor);
            }
        }
        self.selected_ids()
            .last()
            .copied()
            .or_else(|| self.items.last().map(|item| item.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::PathBuf, sync::Arc};

    use rune::Tx;

    use crate::gallery::{
        Action, Direction, Item,
        test_support::{items, mods},
    };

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
