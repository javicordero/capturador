//! Claves de i18n y resolución de textos de la vista del panel.
//!
//! Las claves viven en un solo sitio para que la estructura principal, la
//! banda de Impr Pant, la tira de miniaturas y las pruebas compartan
//! exactamente los mismos nombres. [`tr_or`] y [`trf_or`] caen al texto
//! español de respaldo mientras el catálogo no tenga la clave.

use crate::i18n;

/// Claves de i18n de la banda. Se leen con [`i18n::try_tr`], que devuelve
/// `None` si la clave no está en el catálogo: mientras `src/i18n.rs` no las
/// añada, la banda usa el texto español de respaldo y nunca pinta la clave.
pub(super) const KEY_FIX: &str = "panel.printscreen.fix";
pub(super) const KEY_FIX_HELP: &str = "panel.printscreen.fix_help";
pub(super) const KEY_WHY: &str = "panel.printscreen.why";
pub(super) const KEY_POLICY: &str = "panel.printscreen.policy";
pub(super) const KEY_THUMB_OPEN: &str = "panel.thumb.open";
pub(super) const KEY_THUMB_OPEN_SELECTED: &str = "panel.thumb.open_selected";
pub(super) const KEY_MORE: &str = "panel.more";

// Tooltips de los controles que no se explican con su etiqueta. Se usan como
// texto visible de ayuda y como etiqueta accesible (nunca solo en hover).
pub(super) const KEY_DRAG_HELP: &str = "panel.drag_help";
pub(super) const KEY_MODES_HELP: &str = "panel.modes_help";
pub(super) const KEY_COMBINE_HELP: &str = "panel.combine_help";
pub(super) const KEY_PIN_HELP: &str = "panel.pin_help";
pub(super) const KEY_SAVE_HELP: &str = "panel.save_help";
pub(super) const KEY_SESSION_START_HELP: &str = "panel.session_start_help";
pub(super) const KEY_SESSION_FINISH_HELP: &str = "panel.session_finish_help";
pub(super) const KEY_MODE_REGION_HELP: &str = "panel.mode.region_help";
pub(super) const KEY_MODE_WINDOW_HELP: &str = "panel.mode.window_help";
pub(super) const KEY_MODE_MONITOR_HELP: &str = "panel.mode.monitor_help";
pub(super) const KEY_MODE_PRIMARY_HELP: &str = "panel.mode.primary_help";
pub(super) const KEY_MODE_DESKTOP_HELP: &str = "panel.mode.desktop_help";
pub(super) const KEY_LAYOUT_VERTICAL_HELP: &str = "panel.layout.vertical_help";
pub(super) const KEY_LAYOUT_HORIZONTAL_HELP: &str = "panel.layout.horizontal_help";
pub(super) const KEY_LAYOUT_GRID_HELP: &str = "panel.layout.grid_help";

/// Texto de `key` en `lang`, o `fallback` (español) si el catálogo aún no la
/// tiene.
pub(super) fn tr_or(
    lang: crate::preferences::Language,
    key: &str,
    fallback: &'static str,
) -> &'static str {
    i18n::try_tr(lang, key).unwrap_or(fallback)
}

/// Texto de `key` con el marcador `{name}` sustituido por `value`, o
/// `fallback` (español) si el catálogo aún no tiene la clave.
///
/// Misma regla que [`tr_or`]: la clave ausente nunca se pinta; se usa el texto
/// de respaldo mientras otro worker la añade a `src/i18n.rs`.
pub(super) fn trf_or(
    lang: crate::preferences::Language,
    key: &'static str,
    fallback: &'static str,
    name: &str,
    value: &str,
) -> String {
    if i18n::try_tr(lang, key).is_some() {
        i18n::trf(lang, key, &[(name, value)])
    } else {
        fallback.replace(&format!("{{{name}}}"), value)
    }
}
