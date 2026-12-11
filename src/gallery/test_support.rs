//! Utilidades compartidas por las pruebas inline de los submódulos.
//!
//! Solo se compilan bajo `#[cfg(test)]`.

use std::{
    path::PathBuf,
    time::{Duration, UNIX_EPOCH},
};

use rune::Mods;

use super::{Gallery, Item};

pub(super) fn item(id: u64, name: &str) -> Item {
    Item::new(id, PathBuf::from(name))
}

pub(super) fn items() -> Vec<Item> {
    (1..=5)
        .map(|id| item(id, &format!("Captura-{id}.png")))
        .collect()
}

pub(super) fn mods(ctrl: bool, shift: bool) -> Mods {
    Mods {
        ctrl,
        shift,
        cmd: false,
        ..Mods::default()
    }
}

pub(super) fn with_details() -> Gallery {
    let mut gallery = Gallery::with_items(
        |_, _| {},
        (1..=6)
            .map(|id| {
                Item::with_metadata(
                    id,
                    format!("Captura-{id}.png"),
                    UNIX_EPOCH + Duration::from_secs(172_800),
                    (1920, 1080),
                )
            })
            .collect(),
    );
    gallery.sync_thumbnails(1.0);
    gallery
}
