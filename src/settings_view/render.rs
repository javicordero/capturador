//! Pintado del panel: barra lateral, navegación y contenido en tarjetas.
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use super::control::notice_bar;
use super::keys::{nav_key, pane_key};
use super::look::{
    CONTENT_PADDING, ROW_PADDING_X, SIDEBAR_WIDTH, TYPE_CARD, TYPE_DESC, TYPE_ROW, TYPE_TITLE,
    active_nav_fill, card_fill, focus_icon_tint, focus_tint, sidebar_fill,
};
use super::rows::row_element;
use super::texts::{section_icon, section_key};
use super::*;
use crate::panel_theme;
use crate::settings::Section;
use crate::settings_texts;
use rune::{
    Color, Key, KeyEvent, ScrollSpec, Transition, Tx, col, icon, row, rule, text,
    tok::{self, motion},
};

pub(super) fn sidebar(model: &Model, state: &SettingsViewState, look: &Look) -> El {
    let palette = look.palette;
    let metrics = look.metrics;

    let mut nav = col().w_full().gap(metrics.px(2.0));
    for section in Section::ALL {
        nav = nav.child(nav_item(model.section, section, state, look));
    }

    rune_settings::sidebar(sidebar_fill(palette))
        .w(metrics.px(SIDEBAR_WIDTH))
        .child(
            row()
                .w_full()
                .gap(metrics.px(8.0))
                .center_y()
                .px(metrics.px(14.0))
                .py(metrics.px(14.0))
                .child(icon(&rune_settings::GEAR, metrics.px(16.0)).color(palette.text_secondary))
                .child(
                    text(state.text_of("settings.window.title", "Ajustes").label)
                        .font(TYPE_TITLE)
                        .color(palette.text),
                ),
        )
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_w(0.0)
                .px(metrics.px(8.0))
                .child(nav),
        )
        .child(
            col()
                .w_full()
                .gap(metrics.px(2.0))
                .px(metrics.px(14.0))
                .py(metrics.px(12.0))
                .child(
                    text(format!(
                        "{} {}",
                        state.text_of("settings.window.version", "Versión").label,
                        env!("CARGO_PKG_VERSION")
                    ))
                    .font(TYPE_DESC)
                    .color(palette.text_tertiary),
                )
                .child(
                    text(
                        state
                            .text_of("settings.window.local", "Local · sin telemetría")
                            .label,
                    )
                    .font(TYPE_DESC)
                    .color(palette.text_tertiary),
                ),
        )
}

fn navigate(s: &mut Settings, section: Section, tx: &mut Tx) {
    let entering_history = section == Section::Archivos && s.section().canonical() != section;
    s.select(section);
    if entering_history && !s.status().history_has_preview {
        s.dispatch(crate::settings::SettingsAction::RefreshHistory);
    }
    tx.focus(nav_key(section), true);
}

pub(super) fn nav_item(
    active_section: Section,
    section: Section,
    state: &SettingsViewState,
    look: &Look,
) -> El {
    let palette = look.palette;
    let metrics = look.metrics;
    let active = active_section == section;
    let key = nav_key(section);
    let section_text = state.text_of(section_key(section), section.title());
    let title = section_text.label;
    let a11y_key = if active {
        "settings.a11y.section_active"
    } else {
        "settings.a11y.section"
    };
    let a11y = settings_texts::label(a11y_key, state.lang)
        .replace("{name}", &title)
        .replace("{nombre}", &title);

    let mut item = rune_settings::navigation()
        .w_full()
        .min_h(metrics.px(30.0))
        .gap(metrics.px(8.0))
        .px(metrics.px(10.0))
        .center_y()
        .radius(metrics.px(7.0))
        .fill(if active {
            active_nav_fill(palette)
        } else {
            Color::TRANSPARENT
        })
        .motion(motion::SNAP)
        .key(key.clone())
        .role("button")
        .label(a11y)
        .checked(active)
        .focusable(true)
        // Foco = relleno redondeado sin contorno; la selección sigue siendo el
        // tinte de acento de `active_nav_fill` (y el icono en acento).
        .focus_fill(palette.focus_fill)
        .no_focus_ring()
        .on_press_tx(move |s: &mut Settings, tx: &mut Tx| {
            navigate(s, section, tx);
        })
        .on_key(
            move |s: &mut Settings, event: &KeyEvent, tx: &mut Tx| match &event.key {
                Key::Up => {
                    let next = s.section().offset(-1);
                    navigate(s, next, tx);
                    true
                }
                Key::Down => {
                    let next = s.section().offset(1);
                    navigate(s, next, tx);
                    true
                }
                Key::Home => {
                    let next = Section::ALL[0];
                    navigate(s, next, tx);
                    true
                }
                Key::End => {
                    let next = Section::ALL[Section::ALL.len() - 1];
                    navigate(s, next, tx);
                    true
                }
                Key::Enter => {
                    navigate(s, section, tx);
                    true
                }
                _ => false,
            },
        )
        .child(focus_icon_tint(
            icon(section_icon(section), metrics.px(16.0)).color(if active {
                palette.accent
            } else {
                palette.text_secondary
            }),
            &key,
            palette,
        ))
        .child(
            focus_tint(
                text(title).font(rune_settings::BODY).color(if active {
                    palette.text
                } else {
                    palette.text_secondary
                }),
                &key,
                palette,
            )
            .max_lines(1)
            .truncate(),
        );

    if let Some(detail) = section_text.detail {
        item = item.help(detail);
    }
    item
}

// ---------------------------------------------------------------------------
// Vista: contenido en tarjetas
// ---------------------------------------------------------------------------

pub(super) fn content(model: &Model, state: &SettingsViewState, look: &Look) -> El {
    let palette = look.palette;
    let metrics = look.metrics;
    let flat = model.flat();

    let mut body = col()
        .w_full()
        .padding(metrics.px(CONTENT_PADDING))
        .gap(metrics.px(12.0))
        .key(pane_key(model.section))
        .transition(Transition::opacity().springs(tok::motion::pair::SNAP))
        .child(
            text(model.title.clone())
                .font(TYPE_TITLE)
                .color(palette.text),
        );

    if let Some((kind, notice)) = &model.notice {
        body = body.child(notice_bar(*kind, notice, look));
    }

    let mut index = 0usize;
    for card in &model.cards {
        body = body.child(card_element(card, model, &flat, &mut index, state, look));
    }
    if model.section == Section::General
        && let Some(updates) = rune_updater::status()
    {
        use rune_updater::{Action, Phase};
        let es = state.lang == settings_texts::Lang::Es;
        let tr = |es_text, en_text| if es { es_text } else { en_text };
        let status = match updates.phase {
            Phase::Idle => tr("Actualizaciones", "Updates"),
            Phase::Checking => tr("Buscando…", "Checking…"),
            Phase::Current => tr("Al día", "Up to date"),
            Phase::Ready => tr("Lista en el panel", "Ready in the panel"),
            Phase::Error => tr("Error al actualizar", "Update failed"),
        };
        let button = |key: &'static str, label: &'static str, action: Action| {
            let enabled = updates.phase != Phase::Checking;
            rune_settings::button_face(palette.card_fill, palette.text, false)
                .key(key)
                .role("button")
                .label(label)
                .focusable(enabled)
                .disabled(!enabled)
                .h(metrics.px(32.))
                .px(metrics.px(10.))
                .focus_fill(palette.accent.alpha(0.15))
                .child(text(label).font(TYPE_ROW).color(palette.text))
                .on_press_tx(move |_: &mut Settings, _| {
                    if enabled {
                        rune_updater::request(action);
                    }
                })
        };
        let auto = if updates.automatic {
            tr("Descarga automática: sí", "Auto-download: on")
        } else {
            tr("Descarga automática: no", "Auto-download: off")
        };
        let quit = if updates.on_quit {
            tr("Instalar al salir: sí", "Install on quit: on")
        } else {
            tr("Instalar al salir: no", "Install on quit: off")
        };
        body = body.child(
            col()
                .w_full()
                .gap(metrics.px(8.0))
                .child(
                    text(format!("{} · {}", status, env!("CARGO_PKG_VERSION")))
                        .font(TYPE_CARD)
                        .color(palette.text),
                )
                .child(button(
                    "update-check",
                    tr("Buscar actualizaciones", "Check for updates"),
                    Action::Check,
                ))
                .child(button(
                    "update-auto",
                    auto,
                    Action::Automatic(!updates.automatic),
                ))
                .child(button(
                    "update-quit",
                    quit,
                    Action::OnQuit(!updates.on_quit),
                )),
        );
    }
    for row_spec in &model.footer {
        body = body.child(row_element(model, &flat, index, row_spec, state, look));
        index += 1;
    }

    let colors = rune_settings::Look {
        family: rune::Family::Sans,
        background: palette.window_opaque,
        surface: palette.card_fill,
        text: palette.text,
        muted: palette.text_secondary,
        border: palette.border,
        accent: palette.accent,
    };
    let es = state.lang == settings_texts::Lang::Es;
    let close = colors
        .button(if es { "Cerrar" } else { "Close" }, true)
        .key("settings-close")
        .on_press(|s: &mut crate::settings::Settings| {
            s.dispatch(crate::settings::SettingsAction::Close)
        });
    let bar = colors
        .bar(if es {
            "Los cambios se aplican al instante."
        } else {
            "Changes take effect immediately."
        })
        .child(close);
    let scrolling = col()
        .grow(1.)
        .min_h(0.)
        .w_full()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(body);
    col().grow(1.).min_w(0.).h_full().child(scrolling).child(
        col()
            .w_full()
            .px(metrics.px(CONTENT_PADDING))
            .pb(metrics.px(CONTENT_PADDING))
            .gap(12.)
            .child(rune_settings::divider(palette.border))
            .child(bar),
    )
}

pub(super) fn card_element(
    card: &Card,
    model: &Model,
    flat: &[&Row],
    index: &mut usize,
    state: &SettingsViewState,
    look: &Look,
) -> El {
    let palette = look.palette;
    let metrics = look.metrics;

    let mut container = rune_settings::card(card_fill(palette), palette.border, look.hairline)
        .radius(metrics.radius_lg())
        .motion(motion::SNAP)
        .child(
            row()
                .w_full()
                .px(metrics.px(14.0))
                .py(metrics.px(7.0))
                .child(
                    text(card.title.clone())
                        .font(TYPE_CARD)
                        .color(palette.text_tertiary),
                ),
        );

    let total = card.rows.len();
    for (position, row_spec) in card.rows.iter().enumerate() {
        container = container.child(row_element(model, flat, *index, row_spec, state, look));
        *index += 1;
        if position + 1 < total {
            container =
                container.child(rule(look.hairline, panel_theme::alpha(palette.border, 110)));
        }
    }
    // Nota al pie: una sola línea, sin separador ni contenedor propio. Solo se
    // pinta si hay texto; una tarjeta sin nota no deja hueco.
    if let Some(note) = &card.note {
        if !note.trim().is_empty() {
            container = container.child(
                text(note.clone())
                    .key(format!("{}-nota", card.id))
                    .font(TYPE_DESC)
                    .color(palette.text_tertiary)
                    .max_lines(1)
                    .truncate()
                    .help(note.clone())
                    .w_full()
                    .px(metrics.px(ROW_PADDING_X))
                    .py(metrics.px(6.0)),
            );
        }
    }
    container
}

/// Índice de la fila interactiva (enfocable) más cercana a `from` en la
/// dirección `delta`, saltando las informativas (estáticas o deshabilitadas).
/// `None` si no hay ninguna en esa dirección.

#[cfg(test)]
mod tests {
    use super::super::rows::row_is_interactive;
    use super::*;
    use crate::preferences::Theme;
    use crate::settings::{HotkeyField, Section};
    use crate::settings_texts::Lang;
    use crate::settings_view::test_support::*;
    use rune::{Env, Runtime};

    #[test]
    fn rows_and_nav_items_keep_their_fill_under_the_pointer() {
        let mut settings = Settings::default();
        settings.select(Section::General);
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.frame(0.0);

        for key in [
            row_key(Section::General, "idioma"),
            nav_key(Section::Capturas),
        ] {
            let (rect, rest) = {
                let elements = runtime.elements();
                let element = element(&elements, &key);
                (element.rect, element.fill)
            };
            // Borde izquierdo de la fila: dentro del relleno, fuera de los hijos.
            runtime.pointer_move(rect[0] + 2.0, rect[1] + rect[3] * 0.5);
            for _ in 0..3 {
                runtime.frame(0.016);
            }
            let hovered = {
                let elements = runtime.elements();
                element(&elements, &key).clone()
            };
            assert_eq!(hovered.hover, 0.0, "{key} reacciona al puntero");
            assert_eq!(hovered.fill, rest, "{key} cambia de fondo con el puntero");
            runtime.pointer_leave();
            runtime.frame(0.016);
        }
    }

    #[test]
    fn informative_rows_are_not_focusable_nor_tabbed() {
        for section in Section::ALL {
            let mut settings = Settings::default();
            settings.select(section);
            let model = SettingsView::model(&settings, &SettingsViewState::new(section));
            let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
            runtime.frame(0.0);
            let elements = runtime.elements();
            for row_spec in model.rows() {
                let key = row_key(section, row_spec.id);
                let element = element(&elements, &key);
                let interactive = row_is_interactive(row_spec);
                assert_eq!(
                    element.focusable,
                    interactive,
                    "{} de {}: foco incorrecto",
                    row_spec.id,
                    section.id()
                );
            }
        }
    }

    #[test]
    fn render_is_pure_and_covers_both_themes_languages_and_focus() {
        let settings = Settings::default();
        for dark in [true, false] {
            let look = Look::for_theme(dark, 1.25);
            for lang in Lang::ALL {
                for focused in [None, Some(0), Some(2)] {
                    let mut state = SettingsViewState::new(Section::General).with_language(lang);
                    state.focused_row = focused;
                    let _ = SettingsView::render(&settings, &state, &look);
                }
            }
        }
        assert_ne!(
            Look::for_theme(true, 1.0).palette.surface,
            Look::for_theme(false, 1.0).palette.surface,
            "oscuro y claro no comparten superficie"
        );
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let look = Look::in_points(true, scale);
            assert_eq!(look.metrics.px(10.0), 10.0, "Rune ya escala");
            assert!((look.hairline * scale - 1.0).abs() < 1e-4, "hilo de 1 px");
        }
    }

    #[test]
    fn panel_renders_headless_in_every_section_language_and_theme() {
        for dark in [true, false] {
            for lang in Lang::ALL {
                for section in Section::ALL {
                    let mut settings = Settings::default();
                    settings.select(section);
                    let mut runtime =
                        Runtime::new(settings, view, (880.0, 760.0), Env::new(dark, 1.0));
                    runtime.frame(0.0);
                    assert!(
                        runtime.find(&nav_key(section)).is_some(),
                        "falta la entrada de {} (dark={dark}, {lang:?})",
                        section.id()
                    );
                    let model = model_in(section, lang);
                    for row_spec in model.rows() {
                        assert!(
                            runtime.find(&row_key(section, row_spec.id)).is_some(),
                            "falta la fila {} de {} (dark={dark}, {lang:?})",
                            row_spec.id,
                            section.id()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a11y_labels_use_the_catalog_and_the_section_name() {
        let general = model_of(Section::General);
        let row = find(&general, "inicio-sesion");
        let expected_es = if cfg!(target_os = "linux") {
            "Abrir al iniciar sesión: desactivado"
        } else {
            "Iniciar con Windows: desactivado"
        };
        assert_eq!(row.a11y_label(Lang::Es), expected_es);

        let english = model_in(Section::General, Lang::En);
        let row = find(&english, "inicio-sesion");
        let expected_en = if cfg!(target_os = "linux") {
            "Launch at login: off"
        } else {
            "Start with Windows: off"
        };
        assert_eq!(row.a11y_label(Lang::En), expected_en);
        assert_eq!(english.title.as_ref(), "General");
    }

    #[test]
    fn switches_announce_checked_and_disabled_buttons_keep_role_and_label() {
        use rune::accesskit::{Role, Toggled};

        // Interruptor activo: rol switch, estado checked y enfocable.
        let mut runtime = Runtime::new(
            settings_with(true, Theme::Dark),
            view,
            WINDOW_SIZE,
            Env::new(true, 1.0),
        );
        runtime.frame(0.0);
        let tree = runtime.accessibility_tree();
        let switch = tree
            .nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| {
                node.label()
                    .is_some_and(|label| label.starts_with("Ocultar al cambiar de app"))
            })
            .expect("interruptor de auto-ocultar en el árbol accesible");
        assert_eq!(switch.role(), Role::Switch);
        assert_eq!(
            switch.toggled(),
            Some(Toggled::True),
            "el interruptor comunica su estado"
        );
        let elements = runtime.elements();
        assert!(
            element(&elements, &row_key(Section::General, "auto-ocultar")).focusable,
            "el interruptor activo es enfocable"
        );

        // Botón deshabilitado: conserva rol y etiqueta «no disponible», sin foco.
        let mut settings = Settings::default();
        settings.select(Section::Historial);
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.frame(0.0);
        let tree = runtime.accessibility_tree();
        // El botón «Borrar» se anuncia con la etiqueta de su fila («Confirmar
        // borrado») y el estado «no disponible», no con el texto del chip.
        let remove = tree
            .nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| {
                node.label()
                    .is_some_and(|label| label.starts_with("Confirmar borrado"))
            })
            .expect("botón Confirmar borrado en el árbol accesible");
        assert_eq!(remove.role(), Role::Button);
        assert!(
            remove.is_disabled(),
            "el botón apagado se anuncia deshabilitado"
        );
        assert!(
            remove.label().unwrap_or_default().contains("no disponible"),
            "la etiqueta dice por qué no se puede: {:?}",
            remove.label()
        );
        let elements = runtime.elements();
        assert!(
            !element(&elements, &row_key(Section::Historial, "confirmar")).focusable,
            "un botón apagado no entra en el orden de foco"
        );
    }

    #[test]
    fn rows_keep_every_control_kind_available() {
        let settings = Settings::default();
        let general = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        assert!(
            general
                .rows()
                .any(|row| matches!(row.control, Control::Toggle(_)))
        );
        assert!(
            general
                .rows()
                .any(|row| matches!(row.control, Control::Choice(..)))
        );
        assert!(
            general
                .rows()
                .any(|row| matches!(row.control, Control::Button { .. }))
        );

        let atajos = SettingsView::model(&settings, &SettingsViewState::new(Section::Atajos));
        // Los cuatro atajos globales más el grabador de la alternativa.
        assert_eq!(
            atajos
                .rows()
                .filter(|row| matches!(row.control, Control::Hotkey { .. }))
                .count(),
            HotkeyField::ALL.len() + 1
        );
        assert!(matches!(
            &find(&atajos, "capture").control,
            Control::Hotkey { value, capturing: false } if value == "Impr Pant"
        ));
    }
}
