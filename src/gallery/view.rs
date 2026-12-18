//! Vista de la galería: cabecera, toolbar, rejilla virtual y tarjetas.
//!
//! Funciones puras: no abren rutas, no preparan miniaturas y no emiten
//! acciones. Todo el color sale de `crate::panel_theme` y los iconos de
//! `crate::icons`.

use std::{
    cell::{Ref, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    time::SystemTime,
};

use rune::{
    Cursor, Cx, El, Icon, Key, KeyEvent, ScrollSpec, SurfaceFit, TextStyle, Tx, col, el, icon, row,
    text,
};

use crate::{
    i18n, icons,
    panel_theme::{self, Metrics, Palette, alpha, mix},
    preferences::Language,
};

use super::{
    Action, Direction, Gallery, Item,
    virtualization::{CARD_HEIGHT, CARD_WIDTH, GRID_GAP, GRID_MARGIN, grid_columns},
};

pub(super) const CARD_PAD: f32 = 10.0;
pub(super) const HEADER_HEIGHT: f32 = 30.0;
pub(super) const TOOLBAR_HEIGHT: f32 = 30.0;
const THUMB_HEIGHT: f32 = 96.0;

/// Hueco entre la cabecera, la toolbar y el cuerpo dentro de la tarjeta exterior.
pub(super) const SECTION_GAP: f32 = 8.0;

const TYPE_TITLE: f32 = 15.0;
const TYPE_NAME: f32 = 12.5;
const TYPE_META: f32 = 10.5;
const TYPE_HINT: f32 = 10.5;

/// Paleta, métricas y grosor de hilo resueltos para un fotograma.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    palette: Palette,
    metrics: Metrics,
    hairline: f32,
}

impl Look {
    /// Rune ya escala puntos: las medidas no se multiplican; solo el hilo se
    /// corrige para medir un píxel físico.
    fn in_points(dark: bool, scale: f32) -> Self {
        Self {
            palette: panel_theme::palette(dark),
            metrics: Metrics::new(1.0),
            hairline: hairline_points(scale),
        }
    }
}

fn hairline_points(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        (1.0 / scale).clamp(0.25, 2.0)
    } else {
        1.0
    }
}

fn font(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

/// Tope de entradas del memo de tarjetas: acota la memoria aunque se recorra un
/// lote enorme sin que cambie nada que invalide el memo.
const CARD_MEMO_CAP: usize = 512;

/// Memo por tarjeta de los textos y claves que la vista reconstruía con
/// `format!` en cada frame. La clave es el id y cada entrada guarda la revisión
/// que la produjo (ruta, fecha, tamaño e idioma): si deja de coincidir se rehace.
#[derive(Default)]
pub(super) struct CardMemo {
    entries: RefCell<HashMap<u64, CardTexts>>,
}

impl CardMemo {
    pub(super) fn clear(&self) {
        self.entries.borrow_mut().clear();
    }

    fn get(&self, item: &Item, language: Language, now: SystemTime) -> Ref<'_, CardTexts> {
        let id = item.id;
        {
            let mut entries = self.entries.borrow_mut();
            if entries.len() > CARD_MEMO_CAP {
                entries.clear();
            }
            match entries.get_mut(&id) {
                Some(texts) if texts.matches(item, language) => texts.refresh_meta(now),
                _ => {
                    entries.insert(id, CardTexts::new(item, language, now));
                }
            }
        }
        Ref::map(self.entries.borrow(), |entries| &entries[&id])
    }
}

/// Textos y claves derivados de un ítem, reutilizables entre frames.
struct CardTexts {
    // Revisión: si cambia cualquiera de estos campos, la tarjeta se rehace.
    path: PathBuf,
    created: SystemTime,
    dimensions: (u32, u32),
    language: Language,
    name: String,
    item_key: String,
    toggle_key: String,
    drag_key: String,
    thumb_key: String,
    thumb_image_key: String,
    thumb_label: String,
    drag_label: String,
    drag_help: &'static str,
    meta: String,
    meta_bucket: u64,
    label_selected: String,
    label_unselected: String,
}

impl CardTexts {
    fn new(item: &Item, language: Language, now: SystemTime) -> Self {
        let name = item_name(&item.path);
        let meta = meta_text_parts(item.created, item.dimensions, now);
        Self {
            path: item.path.clone(),
            created: item.created,
            dimensions: item.dimensions,
            language,
            item_key: item_key(item.id),
            toggle_key: toggle_key(item.id),
            drag_key: drag_key(item.id),
            thumb_key: format!("gallery-thumb-{}", item.id),
            thumb_image_key: format!("gallery-thumb-{}-image", item.id),
            thumb_label: i18n::trf(language, "gallery.thumb.label", &[("name", &name)]),
            drag_label: i18n::trf(language, "gallery.drag.label", &[("name", &name)]),
            drag_help: i18n::tr(language, "gallery.drag.help"),
            label_selected: format!("{name}. {meta}. Seleccionada"),
            label_unselected: format!("{name}. {meta}. No seleccionada"),
            meta,
            meta_bucket: meta_bucket(item.created, now),
            name,
        }
    }

    fn matches(&self, item: &Item, language: Language) -> bool {
        self.language == language
            && self.path == item.path
            && self.created == item.created
            && self.dimensions == item.dimensions
    }

    /// Rehace el pie y las etiquetas accesibles solo cuando cambia el minuto:
    /// los umbrales de `relative_label` son múltiplos de 60 s.
    fn refresh_meta(&mut self, now: SystemTime) {
        let bucket = meta_bucket(self.created, now);
        if bucket == self.meta_bucket {
            return;
        }
        self.meta_bucket = bucket;
        self.meta = meta_text_parts(self.created, self.dimensions, now);
        self.label_selected = format!("{}. {}. Seleccionada", self.name, self.meta);
        self.label_unselected = format!("{}. {}. No seleccionada", self.name, self.meta);
    }
}

fn meta_bucket(created: SystemTime, now: SystemTime) -> u64 {
    if created == std::time::UNIX_EPOCH {
        return u64::MAX;
    }
    now.duration_since(std::time::UNIX_EPOCH)
        .map(|delta| delta.as_secs() / 60)
        .unwrap_or(0)
}

/// Vista pura: no abre rutas, no prepara miniaturas ni emite acciones.
pub fn view(s: &Gallery, cx: &mut Cx<Gallery>) -> El {
    let dark = s.is_dark(cx.system_dark());
    let look = Look::in_points(dark, cx.env().scale);
    let p = look.palette;
    let m = look.metrics;
    let viewport = cx.window_size();
    let cols = grid_columns(viewport.0);
    let now = SystemTime::now();
    let selection = s.selection_summary();

    cx.foreground(p.text);
    cx.press_cursor(Cursor::Pointer);
    cx.focus_ring(2.0, 2.0, p.focus);
    cx.tab_into_view();

    let body = if s.items.is_empty() {
        render_empty(look)
    } else {
        render_grid(s, look, cols, now)
    };

    col()
        .key("capturador-gallery")
        .w_full()
        .h_full()
        .fill(p.window_opaque)
        .on_escape(|s: &mut Gallery, tx| {
            if s.selected_ids().is_empty() {
                tx.close_window();
            } else {
                s.clear_selection();
            }
        })
        .child(
            col()
                .key("gallery-card")
                .w_full()
                .h_full()
                .padding(m.px(CARD_PAD))
                .gap(m.px(SECTION_GAP))
                .radius(m.radius_lg())
                .fill(p.window_opaque)
                .border(look.hairline, p.border)
                .child(render_header(s, look, selection.count))
                .child(render_toolbar(s, look, selection))
                .child(body),
        )
}

fn render_header(s: &Gallery, look: Look, selected: usize) -> El {
    let p = look.palette;
    let m = look.metrics;
    let total = s.items.len();
    let captures = if total == 1 {
        "1 captura".to_string()
    } else {
        format!("{total} capturas")
    };
    let counter = if selected == 1 {
        format!("{captures} · 1 seleccionada")
    } else if selected > 1 {
        format!("{captures} · {selected} seleccionadas")
    } else {
        captures
    };

    row()
        .key("gallery-header")
        .w_full()
        .h(m.px(HEADER_HEIGHT))
        .center_y()
        .gap(m.px(8.0))
        .window_drag()
        .child(icon(&icons::GRID, m.px(16.0)).color(p.text_secondary))
        .child(text("Galería").font(font(TYPE_TITLE, 600.0)).color(p.text))
        .child(
            text(counter)
                .font(font(11.5, 500.0))
                .color(p.text_secondary)
                .truncate(),
        )
        .child(rune::spacer())
        .child(
            el().key("gallery-close")
                .role("button")
                .label(i18n::tr(s.language, "gallery.close"))
                .help(i18n::tr(s.language, "gallery.close_help"))
                .size(m.px(26.0), m.px(26.0))
                .center()
                .radius(m.radius_sm())
                .fill(alpha(p.surface, 0))
                .hover_fill(p.surface_hover)
                .focusable(true)
                .on_press_tx(|_s: &mut Gallery, tx| tx.close_window())
                .child(icon(&icons::CLOSE, m.px(14.0)).color(p.text_secondary)),
        )
}

fn render_toolbar(s: &Gallery, look: Look, selection: super::selection::SelectionSummary) -> El {
    let has_selection = selection.count > 0;
    let target = selection.target;
    let can_before = selection.can_before;
    let can_after = selection.can_after;
    let p = look.palette;
    let m = look.metrics;
    let lang = s.language;

    row()
        .key("gallery-toolbar")
        .w_full()
        .h(m.px(TOOLBAR_HEIGHT))
        .center_y()
        .gap(m.px(4.0))
        .child(icon_button(
            look,
            "gallery-open",
            &icons::OPEN,
            i18n::tr(lang, "gallery.toolbar.open"),
            target.is_some(),
            move |s: &mut Gallery, tx| {
                if let Some(id) = target {
                    s.request_open(id, tx);
                }
            },
        ))
        .child(icon_button(
            look,
            "gallery-show-in-folder",
            &icons::FOLDER,
            i18n::tr(lang, "gallery.toolbar.show_in_folder"),
            target.is_some(),
            move |s: &mut Gallery, tx| {
                if let Some(id) = target {
                    s.request_show_in_folder(id, tx);
                }
            },
        ))
        .child(icon_button(
            look,
            "gallery-copy",
            &icons::COPY,
            i18n::tr(lang, "gallery.toolbar.copy"),
            has_selection,
            |s: &mut Gallery, tx| s.request_copy(tx),
        ))
        .child(icon_button(
            look,
            "gallery-copy-paths",
            &icons::COPY_PATH,
            i18n::tr(lang, "gallery.toolbar.copy_paths"),
            has_selection,
            |s: &mut Gallery, tx| s.request_copy_paths(tx),
        ))
        .child(icon_button(
            look,
            "gallery-save",
            &icons::SAVE,
            i18n::tr(lang, "gallery.toolbar.save"),
            has_selection,
            |s: &mut Gallery, tx| s.request_save(tx),
        ))
        .child(icon_button(
            look,
            "gallery-pin",
            &icons::PIN,
            i18n::tr(lang, "gallery.toolbar.pin"),
            target.is_some(),
            move |s: &mut Gallery, tx| {
                if let Some(id) = target {
                    s.request_pin(id, tx);
                }
            },
        ))
        .child(icon_button(
            look,
            "gallery-remove",
            &icons::TRASH,
            i18n::tr(lang, "gallery.toolbar.remove"),
            has_selection,
            |s: &mut Gallery, tx| s.request_remove(tx),
        ))
        .child(icon_button(
            look,
            "gallery-move-before",
            &icons::HISTORY,
            i18n::tr(lang, "gallery.toolbar.move_before"),
            can_before,
            |s: &mut Gallery, tx| s.request_move(Direction::Before, tx),
        ))
        .child(icon_button(
            look,
            "gallery-move-after",
            &icons::CHEVRON_DOWN,
            i18n::tr(lang, "gallery.toolbar.move_after"),
            can_after,
            |s: &mut Gallery, tx| s.request_move(Direction::After, tx),
        ))
        .child(icon_button(
            look,
            "gallery-select-all",
            &icons::CHECK,
            i18n::tr(lang, "gallery.toolbar.select_all"),
            !s.items.is_empty(),
            |s: &mut Gallery, _tx| s.select_all(),
        ))
        .child(icon_button(
            look,
            "gallery-clear-selection",
            &icons::STOP,
            i18n::tr(lang, "gallery.toolbar.clear_selection"),
            has_selection,
            |s: &mut Gallery, _tx| s.clear_selection(),
        ))
        .child(icon_button(
            look,
            "gallery-toolbar-close",
            &icons::CLOSE,
            i18n::tr(lang, "gallery.toolbar.close"),
            true,
            |s: &mut Gallery, tx| s.request_close(tx),
        ))
        .child(rune::spacer())
        .child(
            text(i18n::tr(lang, "gallery.hint"))
                .font(font(TYPE_HINT, 400.0))
                .color(p.text_tertiary)
                .truncate(),
        )
}

fn icon_button(
    look: Look,
    key: &'static str,
    glyph: &'static Icon,
    tooltip: &'static str,
    enabled: bool,
    action: impl Fn(&mut Gallery, &mut Tx) + 'static,
) -> El {
    let p = look.palette;
    let m = look.metrics;
    let mut button = el()
        .key(key)
        .role("button")
        .label(tooltip)
        .help(tooltip)
        .size(m.px(28.0), m.px(28.0))
        .center()
        .radius(m.radius_sm())
        .fill(if enabled {
            p.surface
        } else {
            mix(p.surface, p.window_tint, 0.6)
        })
        .border(look.hairline, p.border)
        .disabled(!enabled)
        .focusable(enabled);
    if enabled {
        button = button.hover_fill(p.surface_hover).on_press_tx(action);
    }
    button.child(icon(glyph, m.px(15.0)).color(if enabled {
        p.text_secondary
    } else {
        alpha(p.text_tertiary, 120)
    }))
}

fn render_empty(look: Look) -> El {
    let p = look.palette;
    let m = look.metrics;
    el().key("gallery-empty")
        .w_full()
        .grow(1.0)
        .center()
        .radius(m.radius_md())
        .fill(p.surface)
        .border(look.hairline, p.border)
        .role("status")
        .label("Sin capturas en el lote")
        .child(
            col()
                .center()
                .gap(m.px(6.0))
                .child(icon(&icons::CAMERA, m.px(26.0)).color(p.text_tertiary))
                .child(
                    text("Sin capturas en el lote")
                        .font(font(13.0, 600.0))
                        .color(p.text),
                )
                .child(
                    text("Haz una captura y aparecerá aquí, lista para copiar o guardar.")
                        .font(font(11.5, 400.0))
                        .color(p.text_secondary),
                ),
        )
}

fn render_grid(s: &Gallery, look: Look, cols: usize, now: SystemTime) -> El {
    let m = look.metrics;
    el().key("gallery-scroll")
        .w_full()
        .grow(1.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_margin(m.px(GRID_MARGIN))
        .child(
            col()
                .key("gallery-grid")
                .w_full()
                .gap(m.px(GRID_GAP))
                .role("listbox")
                .multiselectable(true)
                .virtual_grid(
                    s.items.len(),
                    (CARD_WIDTH, CARD_HEIGHT),
                    |s: &Gallery, index| item_key(s.items[index].id).into(),
                    move |s: &Gallery, index| render_card(s, index, look, cols, now),
                )
                .virtual_grid_cols(cols),
        )
}

fn render_card(s: &Gallery, index: usize, look: Look, cols: usize, now: SystemTime) -> El {
    let item = &s.items[index];
    let id = item.id;
    let selected = s.is_selected(id);
    // Textos y claves memoizados por (id, revisión): entre frames estables no
    // se repiten los format! ni las traducciones de esta tarjeta.
    let texts = s.card_memo.get(item, s.language, now);
    let p = look.palette;
    let m = look.metrics;
    let label = if selected {
        texts.label_selected.as_str()
    } else {
        texts.label_unselected.as_str()
    };

    col()
        .key(texts.item_key.as_str())
        .role("option")
        .checked(selected)
        .label(label)
        .size(CARD_WIDTH, CARD_HEIGHT)
        .padding(m.px(CARD_PAD))
        .gap(m.px(6.0))
        .radius(m.radius_md())
        .fill(if selected {
            mix(p.surface, p.accent, 0.14)
        } else {
            p.surface
        })
        .hover_fill(if selected {
            mix(p.surface_hover, p.accent, 0.18)
        } else {
            p.surface_hover
        })
        .border(
            if selected {
                (look.hairline * 2.0).max(1.0)
            } else {
                look.hairline
            },
            if selected { p.accent } else { p.border },
        )
        .focusable(true)
        .on_press_tx(move |s: &mut Gallery, tx| {
            let mods = tx.mods();
            s.press_card(id, mods, tx);
        })
        .on_secondary_press(move |s: &mut Gallery, _point, _tx| s.secondary_click_item(id))
        .on_key(move |s: &mut Gallery, event: &KeyEvent, tx| on_card_key(s, id, event, tx, cols))
        .on_visible(move |s: &mut Gallery, visible, tx| {
            if s.set_thumbnail_visible(id, visible) {
                tx.request_poll();
            }
        })
        .child(render_thumb(s, id, &texts, look))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(m.px(6.0))
                .child(
                    text(texts.name.as_str())
                        .font(font(TYPE_NAME, 500.0))
                        .color(p.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(render_check(id, selected, look, s.language, &texts)),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .gap(m.px(4.0))
                .child(
                    text(texts.meta.as_str())
                        .font(font(TYPE_META, 400.0))
                        .color(p.text_tertiary)
                        .truncate(),
                )
                .child(rune::spacer())
                .child(render_drag(id, &texts, look)),
        )
}

fn render_thumb(s: &Gallery, id: u64, texts: &CardTexts, look: Look) -> El {
    let p = look.palette;
    let m = look.metrics;
    let mut art = el()
        .key(texts.thumb_key.as_str())
        .w_full()
        .h(m.px(THUMB_HEIGHT))
        .radius(m.radius_sm())
        .fill(mix(p.surface, p.text, 0.05))
        .border(look.hairline, p.border)
        .center();
    if let Some(thumbnail) = s.thumbnails.get(&id) {
        art = art.child(
            el().key(texts.thumb_image_key.as_str())
                .w_full()
                .h_full()
                .radius(m.radius_sm())
                .pixels_fit(thumbnail.image.pixels(), SurfaceFit::Fit),
        );
        if thumbnail.image.error().is_some() {
            art = art.child(
                text("No disponible")
                    .font(font(TYPE_META, 400.0))
                    .color(p.text_tertiary),
            );
        }
    } else {
        art = art.child(icon(&icons::CAMERA, m.px(18.0)).color(alpha(p.text_tertiary, 120)));
    }
    art.label(texts.thumb_label.as_str())
}

fn render_check(id: u64, selected: bool, look: Look, lang: Language, texts: &CardTexts) -> El {
    let p = look.palette;
    let m = look.metrics;
    el().key(texts.toggle_key.as_str())
        .role("checkbox")
        .checked(selected)
        .label(i18n::tr(
            lang,
            if selected {
                "gallery.check.deselect"
            } else {
                "gallery.check.select"
            },
        ))
        .focusable(true)
        .size(m.px(16.0), m.px(16.0))
        .center()
        .radius(m.radius_sm())
        .fill(if selected {
            p.accent
        } else {
            mix(p.surface, p.text, 0.06)
        })
        .border(
            look.hairline,
            if selected { p.accent } else { p.border_strong },
        )
        .on_press_tx(move |s: &mut Gallery, _tx| s.toggle_item(id))
        .child(if selected {
            icon(&icons::CHECK, m.px(11.0)).color(p.on_accent)
        } else {
            icon(&icons::CHECK, m.px(11.0)).color(alpha(p.on_accent, 0))
        })
}

fn render_drag(id: u64, texts: &CardTexts, look: Look) -> El {
    let p = look.palette;
    let m = look.metrics;
    el().key(texts.drag_key.as_str())
        .role("button")
        .label(texts.drag_label.as_str())
        .help(texts.drag_help)
        .focusable(true)
        .size(m.px(18.0), m.px(18.0))
        .center()
        .radius(m.px(4.0))
        .fill(alpha(p.surface, 0))
        .hover_fill(p.surface_hover)
        .cursor(Cursor::Grab)
        .drag_out(move |s: &Gallery| s.drag_item(id))
        .child(icon(&icons::DRAG, m.px(13.0)).color(p.text_tertiary))
}

fn on_card_key(s: &mut Gallery, id: u64, event: &KeyEvent, tx: &mut Tx, cols: usize) -> bool {
    if event.is_command('a') {
        s.select_all();
        return true;
    }
    if event.is_command('c') {
        s.request_copy_paths(tx);
        return true;
    }
    if event.key == Key::Enter {
        s.request_open(id, tx);
        return true;
    }
    if matches!(&event.key, Key::Text(t) if t.as_str() == " ") {
        s.toggle_item(id);
        return true;
    }
    if event.key == Key::Delete {
        let ids = if s.is_selected(id) {
            s.selected_ids()
        } else {
            vec![id]
        };
        s.emit(Action::Remove(ids), tx);
        return true;
    }

    let Some(index) = s.items.iter().position(|item| item.id == id) else {
        return false;
    };
    if s.items.is_empty() {
        return false;
    }
    let last = s.items.len() - 1;
    let cols = cols.max(1);
    let target = match &event.key {
        Key::Left => index.checked_sub(1),
        Key::Right => (index + 1 <= last).then_some(index + 1),
        Key::Up => index.checked_sub(cols),
        Key::Down => {
            let next = index + cols;
            (next <= last).then_some(next)
        }
        Key::Home => Some(0),
        Key::End => Some(last),
        _ => None,
    };
    let Some(target) = target else {
        return false;
    };
    let target_id = s.items[target].id;

    if event.mods.shift {
        let anchor_id = s.anchor.unwrap_or(id);
        let anchor = s
            .items
            .iter()
            .position(|item| item.id == anchor_id)
            .unwrap_or(index);
        let lo = anchor.min(target);
        let hi = anchor.max(target);
        let range = s.items[lo..=hi].iter().map(|item| item.id);
        if event.mods.ctrl || event.mods.cmd {
            s.selected.extend(range);
        } else {
            s.selected = range.collect();
        }
        if s.anchor.is_none() {
            s.anchor = Some(id);
        }
    }

    tx.focus(item_key(target_id), true);
    tx.scroll_into_view(item_key(target_id));
    true
}

pub(super) fn item_key(id: u64) -> String {
    format!("gallery-item-{id}")
}

fn toggle_key(id: u64) -> String {
    format!("gallery-item-{id}-toggle")
}

pub(super) fn drag_key(id: u64) -> String {
    format!("gallery-item-{id}-drag")
}

fn item_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn meta_text(item: &Item, now: SystemTime) -> String {
    meta_text_parts(item.created, item.dimensions, now)
}

fn meta_text_parts(created: SystemTime, dimensions: (u32, u32), now: SystemTime) -> String {
    let mut parts = Vec::new();
    if created != std::time::UNIX_EPOCH {
        parts.push(relative_label(created, now));
    }
    if dimensions.0 > 0 && dimensions.1 > 0 {
        parts.push(format!("{}×{}", dimensions.0, dimensions.1));
    }
    if parts.is_empty() {
        "PNG".into()
    } else {
        parts.join(" · ")
    }
}

fn relative_label(created: SystemTime, now: SystemTime) -> String {
    let seconds = now
        .duration_since(created)
        .map(|delta| delta.as_secs())
        .unwrap_or(0);
    if seconds < 60 {
        "ahora".into()
    } else if seconds < 3_600 {
        format!("hace {} min", seconds / 60)
    } else if seconds < 86_400 {
        format!("hace {} h", seconds / 3_600)
    } else {
        format!("hace {} d", seconds / 86_400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    use rune::{Env, Runtime};

    use crate::gallery::{
        WINDOW_SIZE,
        test_support::{items, with_details},
    };

    #[test]
    fn relative_meta_text_uses_fresh_dates_and_dimensions() {
        let now = UNIX_EPOCH + Duration::from_secs(100_000);
        let item = Item::with_metadata(1, "a.png", now - Duration::from_secs(30), (800, 600));
        assert_eq!(meta_text(&item, now), "ahora · 800×600");
        let item = Item::with_metadata(2, "b.png", now - Duration::from_secs(120), (0, 0));
        assert_eq!(meta_text(&item, now), "hace 2 min");
        assert_eq!(
            meta_text(&Item::new(3, "c.png"), now),
            "PNG",
            "sin metadatos el pie no queda vacío"
        );
    }

    #[test]
    fn rendered_structure_and_geometry_hold_in_both_themes_and_all_scales() {
        for dark in [true, false] {
            for scale in [1.0_f32, 1.5, 1.75] {
                let mut runtime = Runtime::new(
                    with_details(),
                    view,
                    WINDOW_SIZE,
                    Env {
                        system_dark: dark,
                        scale,
                    },
                );
                runtime.frame(0.0);
                let elements = runtime.elements();
                let find = |key: &str| {
                    elements
                        .iter()
                        .find(|element| element.key.as_deref() == Some(key))
                        .unwrap_or_else(|| panic!("falta {key} (dark={dark}, scale={scale})"))
                };

                for key in [
                    "capturador-gallery",
                    "gallery-card",
                    "gallery-header",
                    "gallery-toolbar",
                    "gallery-grid",
                    "gallery-open",
                    "gallery-show-in-folder",
                    "gallery-copy",
                    "gallery-copy-paths",
                    "gallery-save",
                    "gallery-pin",
                    "gallery-remove",
                    "gallery-move-before",
                    "gallery-move-after",
                    "gallery-select-all",
                    "gallery-clear-selection",
                    "gallery-toolbar-close",
                    "gallery-close",
                ] {
                    find(key);
                }
                assert!(
                    !find("gallery-copy").focusable,
                    "copiar sin selección no debe ser enfocable"
                );
                assert!(
                    !find("gallery-remove").focusable,
                    "quitar sin selección no debe ser enfocable"
                );
                find(&item_key(1));
                find(&toggle_key(1));
                find(&drag_key(1));

                let card = find(&item_key(1)).rect;
                assert!(
                    (card[2] - CARD_WIDTH).abs() < 1.0,
                    "ancho de tarjeta {} en escala {scale}",
                    card[2]
                );
                assert!(
                    (card[3] - CARD_HEIGHT).abs() < 1.0,
                    "alto de tarjeta {} en escala {scale}",
                    card[3]
                );

                let thumb = find("gallery-thumb-1").rect;
                let expected_ratio = THUMB_HEIGHT / (CARD_WIDTH - 2.0 * CARD_PAD);
                let ratio = thumb[3] / thumb[2];
                assert!(
                    (ratio - expected_ratio).abs() < 0.02,
                    "miniatura deformada: {ratio} vs {expected_ratio} (scale={scale})"
                );
                let image = find("gallery-thumb-1-image").rect;
                assert!((image[2] - thumb[2]).abs() < 1.0);
                assert!((image[3] - thumb[3]).abs() < 1.0);

                for element in &elements {
                    for value in [element.text.as_deref(), element.label.as_deref()]
                        .into_iter()
                        .flatten()
                    {
                        assert!(!value.contains("Sele…"), "texto legacy: {value}");
                        assert!(!value.contains("Arrastrar"), "texto legacy: {value}");
                        assert!(
                            !value.trim_start().starts_with("id "),
                            "texto legacy: {value}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn empty_gallery_shows_a_centered_card_with_icon_title_and_explanation() {
        let mut runtime = Runtime::new(
            Gallery::new(|_, _| {}),
            view,
            WINDOW_SIZE,
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        runtime.frame(0.0);
        assert!(runtime.find("gallery-empty").is_some());
        assert!(runtime.find("gallery-grid").is_none());
        let elements = runtime.elements();
        let focusable = |key: &str| {
            elements
                .iter()
                .find(|element| element.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("falta {key}"))
                .focusable
        };
        for key in ["gallery-copy", "gallery-remove", "gallery-pin"] {
            assert!(!focusable(key), "{key} no debe ser enfocable sin capturas");
        }
        assert!(
            focusable("gallery-toolbar-close"),
            "cerrar siempre está disponible"
        );
        let elements = runtime.elements();
        let texts: Vec<_> = elements.iter().filter_map(|e| e.text.as_deref()).collect();
        assert!(texts.contains(&"Sin capturas en el lote"));
        assert!(texts.iter().any(|text| text.contains("aparecerá aquí")));
    }

    /// Clic izquierdo abre la tarjeta en el visor predeterminado; clic derecho
    /// la alterna en la selección múltiple y no abre nada.
    #[test]
    fn left_click_opens_card_and_right_click_selects_without_opening() {
        use std::sync::Arc;

        use crate::gallery::Action;

        let actions = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&actions);
        let mut gallery = Gallery::with_items(
            move |action, _tx| sink.lock().unwrap().push(action),
            items(),
        );
        gallery.sync_thumbnails(1.0);
        let mut runtime = Runtime::new(gallery, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.frame(0.0);

        let click = |rt: &mut Runtime<Gallery>, key: &str| {
            let (x, y) = rt.find(key).expect(key);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(1.0 / 60.0);
        };
        let right_click = |rt: &mut Runtime<Gallery>, key: &str| {
            let (x, y) = rt.find(key).expect(key);
            rt.pointer_move(x, y);
            rt.secondary_down(x, y);
            rt.secondary_up(x, y);
            rt.frame(1.0 / 60.0);
        };

        click(&mut runtime, &item_key(2));
        assert_eq!(actions.lock().unwrap().as_slice(), [Action::Open(2)]);
        assert!(
            runtime.state.selected_ids().is_empty(),
            "abrir con clic izquierdo no cambia la selección"
        );

        right_click(&mut runtime, &item_key(3));
        right_click(&mut runtime, &item_key(1));
        assert_eq!(runtime.state.selected_ids(), [1, 3]);
        assert_eq!(
            actions.lock().unwrap().len(),
            1,
            "el clic derecho solo selecciona, no abre"
        );
        right_click(&mut runtime, &item_key(3));
        assert_eq!(runtime.state.selected_ids(), [1]);
    }

    #[test]
    fn rendered_drag_affordance_starts_copy_only_drag_from_stable_id() {
        let mut runtime = Runtime::new(
            Gallery::with_items(|_, _| {}, items()),
            view,
            (940.0, 540.0),
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        runtime.frame(0.0);
        let key = drag_key(3);
        let (x, y) = runtime.find(&key).expect("icono de exportación");
        runtime.pointer_move(x, y);
        runtime.pointer_down(x, y);
        runtime.pointer_move(x + 20.0, y);
        runtime.frame(1.0 / 60.0);
        runtime.pointer_up(x + 20.0, y);
        runtime.frame(1.0 / 60.0);
        assert!(
            runtime
                .events
                .iter()
                .any(|event| event.starts_with("drag-out ") && event.ends_with(&key)),
            "{:?}",
            runtime.events
        );
    }

    #[test]
    fn control_tooltips_are_translated_and_accessible_in_both_languages() {
        use crate::preferences::Language;

        for lang in Language::ALL {
            let mut gallery = with_details();
            gallery.set_language(lang);
            assert_eq!(gallery.language(), lang);
            let mut runtime = Runtime::new(gallery, view, WINDOW_SIZE, Env::new(true, 1.0));
            runtime.frame(0.0);
            let elements = runtime.elements();
            let by_key = |key: &str| {
                elements
                    .iter()
                    .find(|element| element.key.as_deref() == Some(key))
                    .unwrap_or_else(|| panic!("falta {key} en {lang:?}"))
            };

            // La X de la cabecera separa etiqueta corta y ayuda con el atajo.
            let close = by_key("gallery-close");
            assert_eq!(
                close.label.as_deref(),
                Some(i18n::tr(lang, "gallery.close"))
            );
            assert_eq!(
                close.help.as_deref(),
                Some(i18n::tr(lang, "gallery.close_help"))
            );

            for (key, text_key) in [
                ("gallery-open", "gallery.toolbar.open"),
                ("gallery-show-in-folder", "gallery.toolbar.show_in_folder"),
                ("gallery-copy", "gallery.toolbar.copy"),
                ("gallery-copy-paths", "gallery.toolbar.copy_paths"),
                ("gallery-save", "gallery.toolbar.save"),
                ("gallery-pin", "gallery.toolbar.pin"),
                ("gallery-remove", "gallery.toolbar.remove"),
                ("gallery-move-before", "gallery.toolbar.move_before"),
                ("gallery-move-after", "gallery.toolbar.move_after"),
                ("gallery-select-all", "gallery.toolbar.select_all"),
                ("gallery-clear-selection", "gallery.toolbar.clear_selection"),
                ("gallery-toolbar-close", "gallery.toolbar.close"),
            ] {
                let control = by_key(key);
                let expected = i18n::tr(lang, text_key);
                assert_eq!(
                    control.label.as_deref(),
                    Some(expected),
                    "{key}: etiqueta en {lang:?}"
                );
                assert_eq!(
                    control.help.as_deref(),
                    Some(expected),
                    "{key}: tooltip en {lang:?}"
                );
            }

            // Arrastrar: la etiqueta lleva el nombre y la ayuda se traduce; no
            // depende solo del hover.
            let drag = by_key(&drag_key(1));
            let drag_label = i18n::trf(lang, "gallery.drag.label", &[("name", "Captura-1.png")]);
            assert_eq!(drag.label.as_deref(), Some(drag_label.as_str()), "{lang:?}");
            assert_eq!(
                drag.help.as_deref(),
                Some(i18n::tr(lang, "gallery.drag.help")),
                "{lang:?}"
            );
            assert!(
                drag.focusable,
                "el arrastre debe seguir en el recorrido de teclado"
            );

            // Casilla de selección: etiqueta traducida y enfocable.
            let check = by_key(&toggle_key(1));
            assert_eq!(
                check.label.as_deref(),
                Some(i18n::tr(lang, "gallery.check.select"))
            );
            assert!(check.focusable);
        }
    }

    #[test]
    fn card_memo_follows_item_revision_and_language() {
        let mut gallery = with_details();
        gallery.set_language(Language::Es);
        let mut runtime = Runtime::new(gallery, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.frame(0.0);
        {
            let entries = runtime.state.card_memo.entries.borrow();
            let first = entries.get(&1).expect("memo de la tarjeta 1");
            assert_eq!(first.name, "Captura-1.png");
            assert_eq!(
                first.thumb_label,
                i18n::trf(
                    Language::Es,
                    "gallery.thumb.label",
                    &[("name", "Captura-1.png")]
                )
            );
        }

        // Cambiar la ruta sin pasar por set_items se detecta por revisión.
        runtime.state.items[0].path = PathBuf::from("Renombrada.png");
        runtime.invalidate();
        runtime.frame(1.0 / 60.0);
        assert_eq!(
            runtime
                .state
                .card_memo
                .entries
                .borrow()
                .get(&1)
                .unwrap()
                .name,
            "Renombrada.png"
        );

        // Cambiar el idioma vacía el memo; el siguiente frame lo rehace.
        runtime.state.set_language(Language::En);
        assert!(runtime.state.card_memo.entries.borrow().is_empty());
        runtime.invalidate();
        runtime.frame(2.0 / 60.0);
        let entries = runtime.state.card_memo.entries.borrow();
        let keys = entries.keys().copied().collect::<Vec<_>>();
        let first = entries
            .get(&1)
            .unwrap_or_else(|| panic!("claves: {keys:?}"));
        assert!(first.thumb_label.contains("Renombrada.png"));
    }

    #[test]
    fn card_meta_is_rebuilt_only_when_the_minute_changes() {
        let created = UNIX_EPOCH + Duration::from_secs(10_000);
        let now = created + Duration::from_secs(61);
        let item = Item::with_metadata(1, "a.png", created, (800, 600));
        let mut texts = CardTexts::new(&item, Language::Es, now);
        assert_eq!(texts.meta, "hace 1 min · 800×600");
        let bucket = texts.meta_bucket;
        texts.refresh_meta(now + Duration::from_secs(5));
        assert_eq!(texts.meta_bucket, bucket, "mismo minuto: no se rehace");
        texts.refresh_meta(now + Duration::from_secs(60));
        assert_eq!(texts.meta, "hace 2 min · 800×600");

        // Sin fecha relativa (UNIX_EPOCH) el pie no depende del reloj.
        let mut plain = CardTexts::new(&Item::new(2, "b.png"), Language::Es, now);
        let bucket = plain.meta_bucket;
        plain.refresh_meta(now + Duration::from_secs(3_600));
        assert_eq!(plain.meta, "PNG");
        assert_eq!(plain.meta_bucket, bucket);
    }

    #[test]
    fn a_frame_does_not_materialize_selected_ids() {
        use crate::gallery::selection::{reset_selected_ids_calls, selected_ids_calls};

        let mut gallery = with_details();
        gallery.toggle_item(2);
        gallery.toggle_item(4);
        let mut runtime = Runtime::new(gallery, view, WINDOW_SIZE, Env::new(true, 1.0));
        reset_selected_ids_calls();
        runtime.frame(0.0);
        assert_eq!(
            selected_ids_calls(),
            0,
            "solo las acciones necesitan el vector de ids"
        );
    }
}
