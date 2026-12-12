//! Orden estable compartido por el lote y la galería.

use std::collections::HashSet;

/// Desplaza cada bloque seleccionado una posición. Se recorre desde el
/// extremo de destino para no mover dos veces el mismo elemento.
pub(crate) fn move_blocks<T>(
    items: &mut [T],
    ids: &[u64],
    earlier: bool,
    id: impl Fn(&T) -> u64,
) -> bool {
    if ids.is_empty() || items.len() < 2 {
        return false;
    }
    let selected: HashSet<_> = ids.iter().copied().collect();
    let mut moved = false;
    let len = items.len();
    for offset in 1..len {
        let (from, to) = if earlier {
            (offset, offset - 1)
        } else {
            (len - 1 - offset, len - offset)
        };
        if selected.contains(&id(&items[from])) && !selected.contains(&id(&items[to])) {
            items.swap(from, to);
            moved = true;
        }
    }
    moved
}
