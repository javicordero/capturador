//! Modelo del lote y acciones: [`Item`], [`Action`], [`Direction`] y los
//! helpers de orden y rutas que no dependen de la vista.
//!
//! También vive aquí la emisión de peticiones (`request_*`) y el callback
//! [`OnAction`]: la galería decide, pero nunca toca el lote ni el portapapeles.

use std::{path::PathBuf, sync::Arc, time::SystemTime};

use rune::Tx;

use super::Gallery;

/// Un PNG local. `id` es estable mientras viva el lote; `path` no se modifica.
///
/// `created` y `dimensions` llegan del `batch::Capture` en `ui.rs` y se
/// pintan en el pie de la tarjeta. `Item::new` deja ambos desconocidos
/// (`UNIX_EPOCH` y `(0, 0)`), que el pie representa como «PNG».
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Item {
    pub id: u64,
    pub path: PathBuf,
    pub created: SystemTime,
    pub dimensions: (u32, u32),
}

impl Item {
    /// Ítem sin metadatos: solo id y ruta.
    pub fn new(id: u64, path: impl Into<PathBuf>) -> Self {
        Self {
            id,
            path: path.into(),
            created: std::time::UNIX_EPOCH,
            dimensions: (0, 0),
        }
    }

    /// Ítem con la fecha y el tamaño que ya conoce el lote.
    pub fn with_metadata(
        id: u64,
        path: impl Into<PathBuf>,
        created: SystemTime,
        dimensions: (u32, u32),
    ) -> Self {
        Self {
            id,
            path: path.into(),
            created,
            dimensions,
        }
    }
}

/// Antes / después en el orden visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    Before,
    After,
}

/// Petición explícita emitida por una acción del usuario. Los IDs van en el
/// orden visible actual; las acciones de una sola captura llevan su ID estable.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// Copiar estas capturas al portapapeles (archivos y la última como imagen).
    Copy(Vec<u64>),
    /// Copiar las rutas de estos IDs como texto Unicode, una por línea.
    CopyPaths(Vec<u64>),
    /// Guardar estas capturas: una usa diálogo de archivo, varias de carpeta.
    Save(Vec<u64>),
    /// Fijar esta captura en pantalla.
    Pin(u64),
    /// Abrir esta captura con la aplicación predeterminada del sistema.
    Open(u64),
    /// Mostrar esta captura seleccionada en su carpeta.
    ShowInFolder(u64),
    /// Quitar estos IDs del lote; nunca borra el PNG ni toca el portapapeles.
    Remove(Vec<u64>),
    /// Mover los IDs seleccionados una posición contigua antes/después.
    Move(Vec<u64>, Direction),
    /// Cerrar (ocultar) la galería.
    Close,
}

/// Callback `Send + Sync`; la galería nunca toca el lote ni el portapapeles.
/// Recibe el `Tx` del manejador que originó la acción, como cualquier handler
/// de Rune; `ui.rs` reencola la acción en el panel con su propio `Tx`.
pub type OnAction = Arc<dyn Fn(Action, &mut Tx) + Send + Sync + 'static>;

impl Gallery {
    fn contains(&self, id: u64) -> bool {
        self.items.iter().any(|item| item.id == id)
    }

    /// Emite `Copy` con la selección en orden visible; vacío no emite.
    pub fn request_copy(&self, tx: &mut Tx) {
        let ids = self.selected_ids();
        if !ids.is_empty() {
            self.emit(Action::Copy(ids), tx);
        }
    }

    /// Emite `CopyPaths` con la selección en orden visible; vacío no emite.
    pub fn request_copy_paths(&self, tx: &mut Tx) {
        let ids = self.selected_ids();
        if !ids.is_empty() {
            self.emit(Action::CopyPaths(ids), tx);
        }
    }

    /// Emite `Save` con la selección en orden visible; vacío no emite.
    pub fn request_save(&self, tx: &mut Tx) {
        let ids = self.selected_ids();
        if !ids.is_empty() {
            self.emit(Action::Save(ids), tx);
        }
    }

    /// Emite `Pin` para una captura presente en el lote.
    pub fn request_pin(&self, id: u64, tx: &mut Tx) {
        if self.contains(id) {
            self.emit(Action::Pin(id), tx);
        }
    }

    /// Emite `Open` para una captura presente en el lote.
    pub fn request_open(&self, id: u64, tx: &mut Tx) {
        if self.contains(id) {
            self.emit(Action::Open(id), tx);
        }
    }

    /// Emite `ShowInFolder` para una captura presente en el lote.
    pub fn request_show_in_folder(&self, id: u64, tx: &mut Tx) {
        if self.contains(id) {
            self.emit(Action::ShowInFolder(id), tx);
        }
    }

    /// Emite `Remove` con la selección en orden visible; vacío no emite.
    pub fn request_remove(&self, tx: &mut Tx) {
        let ids = self.selected_ids();
        if !ids.is_empty() {
            self.emit(Action::Remove(ids), tx);
        }
    }

    /// Emite `Move` si el movimiento es posible.
    pub fn request_move(&self, direction: Direction, tx: &mut Tx) {
        if !self.can_move(direction) {
            return;
        }
        self.emit(Action::Move(self.selected_ids(), direction), tx);
    }

    /// Emite `Close`; `ui.rs` oculta la ventana sin vaciar el lote.
    pub fn request_close(&self, tx: &mut Tx) {
        self.emit(Action::Close, tx);
    }

    pub(super) fn emit(&self, action: Action, tx: &mut Tx) {
        let callback = Arc::clone(&self.on_action);
        callback(action, tx);
    }
}

pub(super) fn item_ids(items: &[Item]) -> Vec<u64> {
    items.iter().map(|item| item.id).collect()
}

/// Reordena por ID estable; los desconocidos se ignoran y no se duplica nada.
pub fn apply_move(items: &mut [Item], ids: &[u64], direction: Direction) {
    crate::selection_order::move_blocks(
        items,
        ids,
        matches!(direction, Direction::Before),
        |item| item.id,
    );
}

/// Resuelve IDs a rutas reales en orden visible; los desconocidos se ignoran.
pub fn paths_for_ids(items: &[Item], ids: &[u64]) -> Vec<PathBuf> {
    let ids: std::collections::HashSet<_> = ids.iter().copied().collect();
    items
        .iter()
        .filter(|item| ids.contains(&item.id))
        .map(|item| item.path.clone())
        .collect()
}

/// Rutas Unicode, una por línea, en orden visible.
pub fn copy_paths_text(items: &[Item], ids: &[u64]) -> String {
    let mut output = String::new();
    for (n, path) in paths_for_ids(items, ids).into_iter().enumerate() {
        if n > 0 {
            output.push('\n');
        }
        output.push_str(&path.to_string_lossy());
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gallery::test_support::item;

    #[test]
    fn actions_use_stable_ids_in_visible_order_and_empty_selection_emits_nothing() {
        let actions = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&actions);
        let mut gallery = Gallery::with_items(
            move |action, _tx| sink.lock().unwrap().push(action),
            vec![
                item(30, r"C:\Capturas\ñandú.png"),
                item(10, r"C:\Capturas\图片.png"),
                item(20, r"C:\Capturas\café.png"),
            ],
        );
        let mut tx = Tx::default();
        gallery.request_copy_paths(&mut tx);
        assert!(actions.lock().unwrap().is_empty());
        gallery.toggle_item(20);
        gallery.toggle_item(30);
        gallery.toggle_item(10);
        gallery.items.swap(0, 2);
        gallery.request_copy_paths(&mut tx);
        assert_eq!(
            actions.lock().unwrap().pop().unwrap(),
            Action::CopyPaths(vec![20, 10, 30])
        );

        gallery.clear_selection();
        gallery.toggle_item(10);
        gallery.request_copy_paths(&mut tx);
        assert_eq!(
            actions.lock().unwrap().pop().unwrap(),
            Action::CopyPaths(vec![10])
        );
    }

    #[test]
    fn paths_for_ids_ignores_unknown_and_uses_visible_order() {
        let source = [
            Item::new(9, r"C:\ñ\图片.png"),
            Item::new(4, r"C:\café\a.png"),
            Item::new(4, r"C:\duplicate-id-not-a-new-file.png"),
        ];
        assert_eq!(
            paths_for_ids(&source[..2], &[4, 999, 9, 4]),
            [
                PathBuf::from(r"C:\ñ\图片.png"),
                PathBuf::from(r"C:\café\a.png")
            ]
        );
        let text = copy_paths_text(&source[..2], &[4, 9]);
        assert!(text.contains("图片") && text.contains("café"));
        assert!(!text.contains('\r') && text.lines().count() == 2);
    }

    #[test]
    fn move_before_after_preserves_all_entries_and_relative_order() {
        let original: Vec<Item> = (1..=5)
            .map(|id| item(id, &format!(r"C:\Capturas\{id}.png")))
            .collect();
        let mut before = original.clone();
        apply_move(&mut before, &[1, 3], Direction::Before);
        assert_eq!(item_ids(&before), [1, 3, 2, 4, 5]);
        let mut after = original.clone();
        apply_move(&mut after, &[1, 3], Direction::After);
        assert_eq!(item_ids(&after), [2, 1, 4, 3, 5]);
        let mut unknown = original.clone();
        apply_move(&mut unknown, &[999], Direction::Before);
        assert_eq!(item_ids(&unknown), item_ids(&original));
        let mut empty = original.clone();
        apply_move(&mut empty, &[], Direction::After);
        assert_eq!(item_ids(&empty), item_ids(&original));
        let mut all = original.clone();
        apply_move(&mut all, &[1, 2, 3, 4, 5], Direction::Before);
        assert_eq!(item_ids(&all), item_ids(&original));
    }

    #[test]
    fn every_action_carries_visible_ids_and_the_target_capture() {
        let actions = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&actions);
        let mut gallery = Gallery::with_items(
            move |action, _tx| sink.lock().unwrap().push(action),
            vec![item(30, "c.png"), item(10, "a.png"), item(20, "b.png")],
        );
        let mut tx = Tx::default();
        gallery.toggle_item(20);
        gallery.toggle_item(10);
        assert_eq!(gallery.target_id(), Some(10), "el ancla manda");

        gallery.request_copy(&mut tx);
        gallery.request_copy_paths(&mut tx);
        gallery.request_save(&mut tx);
        gallery.request_pin(20, &mut tx);
        gallery.request_open(20, &mut tx);
        gallery.request_show_in_folder(20, &mut tx);
        gallery.request_remove(&mut tx);
        gallery.request_move(Direction::Before, &mut tx);
        gallery.request_close(&mut tx);
        assert_eq!(
            actions.lock().unwrap().as_slice(),
            [
                Action::Copy(vec![10, 20]),
                Action::CopyPaths(vec![10, 20]),
                Action::Save(vec![10, 20]),
                Action::Pin(20),
                Action::Open(20),
                Action::ShowInFolder(20),
                Action::Remove(vec![10, 20]),
                Action::Move(vec![10, 20], Direction::Before),
                Action::Close,
            ]
        );

        gallery.clear_selection();
        actions.lock().unwrap().clear();
        gallery.request_pin(999, &mut tx);
        gallery.request_open(999, &mut tx);
        gallery.request_show_in_folder(999, &mut tx);
        gallery.request_copy(&mut tx);
        gallery.request_copy_paths(&mut tx);
        gallery.request_save(&mut tx);
        gallery.request_remove(&mut tx);
        assert!(
            actions.lock().unwrap().is_empty(),
            "ids desconocidos y selección vacía no emiten"
        );
        assert_eq!(
            gallery.target_id(),
            Some(20),
            "sin ancla, la última captura"
        );
    }
}
