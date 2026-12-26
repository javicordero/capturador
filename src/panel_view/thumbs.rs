//! Tira de miniaturas reales y estado vacío.
//!
//! Una tarjeta por captura (miniatura, selección y etiqueta accesible) y el
//! recuadro que se dibuja cuando el lote está vacío.

use crate::{
    i18n, icons,
    panel_theme::{Metrics, Palette},
    ui::State,
};
use rune::{El, col, el, icon, text};

use super::{
    texts::{KEY_THUMB_OPEN, KEY_THUMB_OPEN_SELECTED, trf_or},
    widgets::label,
};

pub(super) fn thumbnail(
    palette: &Palette,
    metrics: &Metrics,
    lang: crate::preferences::Language,
    image: Option<rune::Image>,
    entry: &crate::batch::Capture,
    selected: bool,
    width: f32,
) -> El {
    let id = entry.id;
    let name: &str = &entry.path.file_name().unwrap_or_default().to_string_lossy();
    let width = metrics.px(width);
    let height = metrics.px(60.0);
    let mut card = el()
        .key(format!("panel-thumb-{id}"))
        .role("button")
        .label(if selected {
            trf_or(
                lang,
                KEY_THUMB_OPEN_SELECTED,
                "Abrir {name} (seleccionada)",
                "name",
                name,
            )
        } else {
            trf_or(lang, KEY_THUMB_OPEN, "Abrir {name}", "name", name)
        })
        .help(name)
        .size(width, height)
        .radius(metrics.radius_md())
        .fill(palette.surface)
        .border(
            if selected {
                metrics.px(2.0)
            } else {
                metrics.px(1.0)
            },
            if selected {
                palette.accent
            } else {
                palette.border
            },
        )
        .hover_brightness(1.08)
        .focusable(true)
        .on_press(move |s: &mut State, tx: &mut rune::Tx| {
            let mods = tx.mods();
            if mods.ctrl || mods.cmd || mods.shift {
                s.toggle_panel_selection(id);
            } else {
                s.open_capture_by_id(id);
            }
        })
        .on_secondary_press(move |s: &mut State, _point, _tx| s.toggle_panel_selection(id));
    if let Some(image) = image {
        card = card.child(
            el().w_full()
                .h_full()
                .radius(metrics.radius_sm())
                .pixels_fit(image.pixels(), rune::SurfaceFit::Fit),
        );
    } else {
        card = card.child(
            el().w_full()
                .h_full()
                .center()
                .child(icon(&icons::EDIT, metrics.px(18.0)).color(palette.text_tertiary)),
        );
    }
    if selected {
        card = card.child(
            el().absolute(width - metrics.px(16.0), metrics.px(4.0))
                .size(metrics.px(13.0), metrics.px(13.0))
                .center()
                .radius(metrics.px(6.5))
                .fill(palette.accent)
                .child(icon(&icons::CHECK, metrics.px(10.0)).color(palette.on_accent)),
        );
    }
    card
}

pub(super) fn empty_strip(
    palette: &Palette,
    metrics: &Metrics,
    lang: crate::preferences::Language,
) -> El {
    el().w_full()
        .h(metrics.px(60.0))
        .radius(metrics.radius_md())
        .border(metrics.px(1.0), palette.border)
        .fill(palette.surface.alpha(0.47))
        .center()
        .gap(metrics.px(8.0))
        .child(
            el().size(metrics.px(28.0), metrics.px(28.0))
                .center()
                .radius(metrics.px(9.0))
                .fill(palette.accent.alpha(0.12))
                .child(icon(&icons::CAMERA, metrics.px(16.0)).color(palette.accent)),
        )
        .child(
            col()
                .gap(metrics.px(1.0))
                .child(
                    text(i18n::tr(lang, "panel.empty.title"))
                        .font(label(12.0, 600.0))
                        .color(palette.text),
                )
                .child(
                    text(i18n::tr(lang, "panel.empty.hint"))
                        .font(label(10.5, 400.0))
                        .color(palette.text_secondary),
                ),
        )
}
