//! Pruebas de la vista completa del panel.
//!
//! Movidas desde `panel_view.rs` sin cambios de lógica: cubren la estructura,
//! la banda de Impr Pant, la tira de miniaturas, el armado del teclado, la
//! accesibilidad de los controles y los textos en todos los idiomas.

use super::printscreen::NOTICE_HEIGHT;
use super::texts::*;
use super::widgets::chip_slug;

use super::*;
use crate::ui::{PANEL_SIZE, PANEL_SIZE_EXPANDED};
use rune::{Env, Runtime};

fn populated() -> State {
    let mut state = State::default();
    for capture in crate::screenshots::sample_batch(3) {
        state.batch.complete(capture, true);
    }
    state.sync_thumbs();
    state
}

#[test]
fn panel_renders_primary_action_and_window_icons_in_both_themes() {
    for system_dark in [false, true] {
        let mut runtime = Runtime::new(
            State::default(),
            view,
            (PANEL_SIZE.0, PANEL_SIZE.1),
            Env {
                system_dark,
                scale: 2.0,
            },
        );
        runtime.frame(0.0);
        let keys = [
            "panel-capture".to_string(),
            format!("panel-{}", crate::icons::SETTINGS.name),
            format!("panel-{}", crate::icons::CLOSE.name),
            format!("panel-{}", crate::icons::MONITOR.name),
        ];
        for key in keys {
            assert!(runtime.find(&key).is_some(), "falta {key}");
        }
    }
}

/// La cabecera pinta la marca oficial sin placa: `panel-brand` existe en
/// ambos temas, mide 16×16 pt y no lleva ni fondo ni borde propios.
#[test]
fn panel_brand_is_the_official_mark_without_a_plate() {
    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
    for system_dark in [false, true] {
        let mut runtime = Runtime::new(
            State::default(),
            view,
            (PANEL_SIZE.0, PANEL_SIZE.1),
            Env {
                system_dark,
                scale: 2.0,
            },
        );
        runtime.frame(0.0);
        let brand = runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("panel-brand"))
            .unwrap_or_else(|| panic!("falta panel-brand dark={system_dark}"));
        assert!(
            near(brand.rect[2], 16.0) && near(brand.rect[3], 16.0),
            "la marca no mide 16×16 pt dark={system_dark}: {:?}",
            brand.rect
        );
        assert_eq!(
            brand.fill.a, 0.0,
            "la marca lleva placa dark={system_dark}: {:?}",
            brand.fill
        );
        assert!(
            brand.border_color.is_none(),
            "la marca lleva borde dark={system_dark}: {:?}",
            brand.border_color
        );
    }
}

/// Firma visual del panel: ruta y relleno de cada elemento, en orden.
/// Sin fuentes ni medidas: dos renders del mismo árbol solo difieren por la
/// paleta.
fn fills_of(theme: crate::preferences::Theme, system_dark: bool) -> Vec<(String, rune::Color)> {
    // Sin lote: los ids de captura cambian en cada ejecución y ensuciarían la
    // comparación con diferencias que no son de tema.
    let mut state = State::default();
    state.preferences.theme = theme;
    let mut runtime = Runtime::new(
        state,
        view,
        (PANEL_SIZE.0, PANEL_SIZE.1),
        Env {
            system_dark,
            scale: 2.0,
        },
    );
    runtime.frame(0.0);
    runtime
        .elements()
        .into_iter()
        .map(|element| (element.path, element.fill))
        .collect()
}

/// Claro y oscuro no pueden volver a colapsar en el mismo dibujo: si la
/// paleta deja de depender del tema, las capturas de ambos salen idénticas
/// (el defecto que dejó el set de capturas sin tema claro real).
#[test]
fn light_and_dark_panel_paint_differently() {
    use crate::preferences::Theme;
    for system_dark in [false, true] {
        assert_ne!(
            fills_of(Theme::Dark, system_dark),
            fills_of(Theme::Light, system_dark),
            "claro y oscuro pintan igual con system_dark={system_dark}"
        );
    }
}

/// Sistema sigue al valor que ya resolvió Rune (incluido `--theme`) para el
/// contenido del panel, igual que el tema explícito correspondiente.
#[test]
fn system_theme_paints_like_the_matching_explicit_theme() {
    use crate::preferences::Theme;
    for system_dark in [false, true] {
        let explicit = if system_dark {
            Theme::Dark
        } else {
            Theme::Light
        };
        assert_eq!(
            fills_of(Theme::System, system_dark),
            fills_of(explicit, system_dark),
            "Sistema no usa la paleta de {explicit:?} con system_dark={system_dark}"
        );
    }
}

#[test]
fn populated_panel_lists_each_capture_thumbnail_and_selection() {
    let mut state = populated();
    let ids = state
        .batch
        .entries()
        .map(|capture| capture.id)
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 3);
    state.panel_selected.insert(ids[1]);
    let mut runtime = Runtime::new(
        state,
        view,
        (PANEL_SIZE.0, PANEL_SIZE.1),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    runtime.frame(0.0);
    for id in ids {
        assert!(
            runtime.find(&format!("panel-thumb-{id}")).is_some(),
            "falta la miniatura {id}"
        );
    }
    assert!(runtime.find("panel-capture").is_some());
}

#[test]
fn secondary_rows_only_exist_when_opened() {
    let state = populated();
    let mut runtime = Runtime::new(
        state,
        view,
        (PANEL_SIZE.0, PANEL_SIZE_EXPANDED.1),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    runtime.frame(0.0);
    assert!(
        runtime
            .find(&format!("panel-chip-{}", chip_slug("Región")))
            .is_none()
    );
}

// --- Aviso de Impr Pant ------------------------------------------------

fn notice_data(blocked: bool) -> PrintScreenNotice {
    PrintScreenNotice {
        status: "Impr Pant está asignado a Recortes.".into(),
        notice: "Se escribirá el ajuste de usuario; se puede revertir desde Ajustes.".into(),
        blocked,
        fix_enabled: !blocked,
    }
}

fn with_notice_view(s: &State, cx: &mut Cx<State>) -> El {
    panel(s, cx, Some(notice_data(false)))
}

fn blocked_notice_view(s: &State, cx: &mut Cx<State>) -> El {
    panel(s, cx, Some(notice_data(true)))
}

/// Ventana real del panel con banda: la base de `ui.rs` (destino WIN-01:
/// 176) más lo que añade la banda. Sin `panel_height` recortaría 24 puntos.
fn notice_panel_size() -> (f32, f32) {
    (PANEL_SIZE.0, panel_height(PANEL_SIZE.1, true))
}

#[test]
fn default_state_asks_for_no_printscreen_notice() {
    assert!(PrintScreenNotice::from_state(&State::default()).is_none());
    // Los valores base los fija `ui.rs` (destino WIN-01: 572×176 pt); esta
    // prueba fija la relación: la banda solo existe si el llamador suma.
    assert_eq!(panel_height(PANEL_SIZE.1, false), PANEL_SIZE.1);
    assert_eq!(
        panel_height(PANEL_SIZE.1, true),
        PANEL_SIZE.1 + NOTICE_EXTRA_HEIGHT
    );
    assert_eq!(
        notice_panel_size(),
        (PANEL_SIZE.0, PANEL_SIZE.1 + NOTICE_EXTRA_HEIGHT)
    );
    // Una fila de 30 puntos más el hueco de 7 de la columna de la tarjeta.
    assert_eq!(NOTICE_EXTRA_HEIGHT, NOTICE_HEIGHT + 7.0);
}

/// Cliente == superficie: la raíz llena el viewport exacto y la tarjeta,
/// que es su primer hijo, empieza en (0, 0) y usa el mismo relleno opaco.
/// Sin relleno exterior y sin costura de color en ninguna escala.
#[test]
fn client_equals_surface_at_every_scale() {
    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
    for scale in [1.0_f32, 1.5, 1.75] {
        let mut runtime = Runtime::new(
            State::default(),
            view,
            (PANEL_SIZE.0, PANEL_SIZE.1),
            Env {
                system_dark: true,
                scale,
            },
        );
        runtime.frame(0.0);
        let root_rect = runtime.presented("panel-root").expect("sin raíz").0;
        assert!(
            near(root_rect[0], 0.0)
                && near(root_rect[1], 0.0)
                && near(root_rect[2], PANEL_SIZE.0)
                && near(root_rect[3], PANEL_SIZE.1),
            "la raíz no mide el cliente a escala {scale}: {root_rect:?}"
        );

        let elements = runtime.elements();
        let root_index = elements
            .iter()
            .position(|e| e.key.as_deref() == Some("panel-root"))
            .expect("sin elemento panel-root");
        let root = &elements[root_index];
        assert_eq!(
            root.inset, [0.0; 4],
            "la raíz lleva relleno exterior a escala {scale}: {:?}",
            root.inset
        );
        let first = elements
            .iter()
            .find(|e| e.parent == Some(root_index))
            .expect("la raíz no tiene hijos");
        assert!(
            near(first.rect[0], 0.0) && near(first.rect[1], 0.0),
            "el primer hijo no empieza en (0, 0) a escala {scale}: {:?}",
            first.rect
        );

        let card = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("panel-card"))
            .expect("sin elemento panel-card");
        assert!(
            near(card.rect[0], 0.0)
                && near(card.rect[1], 0.0)
                && near(card.rect[2], PANEL_SIZE.0)
                && near(card.rect[3], PANEL_SIZE.1),
            "la tarjeta no cubre el cliente a escala {scale}: {:?}",
            card.rect
        );
        assert_eq!(
            card.fill, root.fill,
            "costura de color entre raíz y tarjeta a escala {scale}"
        );
        assert!(
            (card.radius - 12.0).abs() < 0.01,
            "la tarjeta perdió su radio de dibujo a escala {scale}: {}",
            card.radius
        );
    }
}

#[test]
fn panel_without_notice_has_no_printscreen_band() {
    for system_dark in [false, true] {
        let mut runtime = Runtime::new(
            State::default(),
            view,
            (PANEL_SIZE.0, PANEL_SIZE.1),
            Env {
                system_dark,
                scale: 2.0,
            },
        );
        runtime.frame(0.0);
        assert!(
            runtime.find("panel-printscreen-notice").is_none(),
            "banda inesperada dark={system_dark}"
        );
        assert!(runtime.find("panel-printscreen-fix").is_none());
        assert!(runtime.find("panel-printscreen-why").is_none());
        assert!(runtime.find("panel-capture").is_some());
    }
}

#[test]
fn printscreen_notice_shows_status_and_one_click_actions_in_both_themes() {
    for system_dark in [false, true] {
        let mut runtime = Runtime::new(
            State::default(),
            with_notice_view,
            notice_panel_size(),
            Env {
                system_dark,
                scale: 2.0,
            },
        );
        runtime.frame(0.0);
        for key in [
            "panel-printscreen-notice",
            "panel-printscreen-status",
            "panel-printscreen-fix",
            "panel-printscreen-why",
        ] {
            assert!(
                runtime.find(key).is_some(),
                "falta {key} dark={system_dark}"
            );
        }
        let elements = runtime.elements();
        let find = |key: &str| {
            elements
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("falta {key} dark={system_dark}"))
        };
        assert!(
            find("panel-printscreen-status")
                .text
                .as_deref()
                .is_some_and(|text| text.contains("Recortes")),
            "la banda no muestra el estado de Impr Pant dark={system_dark}"
        );
        let fix = find("panel-printscreen-fix");
        assert_eq!(fix.label.as_deref(), Some("Arreglar Impr Pant"));
        assert!(fix.focusable, "el arreglo debe poder pulsarse");
        assert_eq!(
            find("panel-printscreen-why").label.as_deref(),
            Some("Por qué")
        );
        // La cabecera sigue intacta: la banda no tapa la X ni el engranaje.
        assert!(
            runtime
                .find(&format!("panel-{}", crate::icons::CLOSE.name))
                .is_some()
        );
        assert!(
            runtime
                .find(&format!("panel-{}", crate::icons::SETTINGS.name))
                .is_some()
        );
    }
}

#[test]
fn blocked_policy_disables_the_fix_and_keeps_the_settings_link() {
    let mut runtime = Runtime::new(
        State::default(),
        blocked_notice_view,
        notice_panel_size(),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    runtime.frame(0.0);
    let elements = runtime.elements();
    let fix = elements
        .iter()
        .find(|e| e.key.as_deref() == Some("panel-printscreen-fix"))
        .expect("sin botón de arreglo");
    assert!(!fix.focusable, "el arreglo no debe pulsarse con política");
    let status = elements
        .iter()
        .find(|e| e.key.as_deref() == Some("panel-printscreen-status"))
        .expect("sin texto de estado");
    assert!(
        status
            .text
            .as_deref()
            .is_some_and(|text| text.contains("política del equipo")),
        "texto = {:?}",
        status.text
    );
    assert!(runtime.find("panel-printscreen-why").is_some());
}

/// Estado con una captura cuyo PNG no existe: abrirla avisa sin lanzar un
/// visor real durante las pruebas.
fn missing_thumbnail_state(id: u64, count: u64) -> State {
    let mut state = State::default();
    for offset in 0..count {
        let id = id + offset;
        state.batch.complete(
            crate::batch::Capture {
                id,
                created: std::time::UNIX_EPOCH,
                dimensions: (1, 1),
                path: format!("no-existe-panel-{id}.png").into(),
            },
            true,
        );
    }
    state.sync_thumbs();
    state
}

#[test]
fn root_primary_press_arms_without_swallowing_child_actions() {
    // El observador pasivo de `panel-root` corre en el mismo press que la
    // miniatura: si consumiera el clic, la acción de abrir no llegaría.
    let state = missing_thumbnail_state(11, 1);
    let mut runtime = Runtime::new(
        state,
        view,
        (PANEL_SIZE.0, PANEL_SIZE.1),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    runtime.frame(0.0);
    let (x, y) = runtime.find("panel-thumb-11").expect("sin miniatura");
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(0.0);
    assert_eq!(
        runtime.state.message,
        crate::i18n::tr(
            crate::preferences::Language::Es,
            "message.open_missing"
        ),
        "el clic no llegó a la miniatura"
    );
    assert_eq!(runtime.state.panel_selected_count(), 0);
}

#[test]
fn panel_thumbnail_left_click_opens_and_right_click_selects_for_multiple() {
    let state = missing_thumbnail_state(21, 2);
    let mut runtime = Runtime::new(
        state,
        view,
        (PANEL_SIZE.0, PANEL_SIZE.1),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    runtime.frame(0.0);

    let (x, y) = runtime.find("panel-thumb-21").expect("sin miniatura 21");
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(0.0);
    assert_eq!(
        runtime.state.message,
        crate::i18n::tr(
            crate::preferences::Language::Es,
            "message.open_missing"
        ),
        "clic izquierdo abre la captura"
    );
    assert_eq!(
        runtime.state.panel_selected_count(),
        0,
        "abrir no cambia la selección"
    );

    runtime.state.message.clear();
    for id in [21, 22] {
        let (x, y) = runtime
            .find(&format!("panel-thumb-{id}"))
            .expect("sin miniatura");
        runtime.pointer_move(x, y);
        runtime.secondary_down(x, y);
        runtime.secondary_up(x, y);
        runtime.frame(0.0);
    }
    assert!(runtime.state.panel_is_selected(21));
    assert!(runtime.state.panel_is_selected(22));
    assert_eq!(runtime.state.panel_selected_count(), 2);
    assert!(
        runtime.state.message.is_empty(),
        "clic derecho no abre ni deja mensaje"
    );
}

#[test]
fn root_primary_press_in_the_corner_changes_nothing_visible() {
    // Un clic primario en el relleno superior de la tarjeta (donde no hay
    // control) no toca lote, mensaje ni selección. Que el armado ocurra no
    // es observable desde aquí: `State::panel_activation` es privado de
    // `ui.rs` y sin ventana nativa (`self.panel: None`) el efecto Win32 es
    // un no-op; las transiciones las cubren las pruebas de ACT-01.
    let mut runtime = Runtime::new(
        State::default(),
        with_notice_view,
        notice_panel_size(),
        Env {
            system_dark: false,
            scale: 2.0,
        },
    );
    runtime.frame(0.0);
    runtime.pointer_down(8.0, 8.0);
    runtime.pointer_up(8.0, 8.0);
    runtime.frame(0.0);
    assert_eq!(runtime.state.batch.count(), 0);
    assert_eq!(runtime.state.panel_selected_count(), 0);
    assert!(runtime.state.message.is_empty());
    assert!(runtime.find("panel-capture").is_some());
    assert!(runtime.find("panel-printscreen-notice").is_some());
}

/// La zona de arrastre de la raíz no se come los controles: un botón de la
/// cabecera (fuera del título arrastrable) sigue despachando su acción.
#[test]
fn root_window_drag_keeps_header_buttons_clickable() {
    let mut runtime = Runtime::new(
        State::default(),
        view,
        (PANEL_SIZE.0, PANEL_SIZE.1),
        Env {
            system_dark: true,
            scale: 1.5,
        },
    );
    runtime.frame(0.0);
    let (x, y) = runtime
        .find(&format!("panel-{}", crate::icons::MONITOR.name))
        .expect("sin botón de modos en la cabecera");
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(0.0);
    assert_eq!(
        runtime.state.panel_secondary(),
        Some(crate::ui::PanelSecondary::Modes),
        "el arrastre de la raíz se comió el clic del botón de modos"
    );
}

#[test]
fn root_observer_keeps_the_close_button_and_hover_working() {
    // La X sigue accionando con el observador puesto y el hover del puntero
    // no cambia la estructura de la vista.
    let mut runtime = Runtime::new(
        State::default(),
        view,
        (PANEL_SIZE.0, PANEL_SIZE.1),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    runtime.frame(0.0);
    let (x, y) = runtime
        .find(&format!("panel-{}", crate::icons::CLOSE.name))
        .expect("sin X");
    runtime.pointer_move(x, y);
    runtime.frame(0.0);
    assert!(
        runtime
            .find(&format!("panel-{}", crate::icons::CLOSE.name))
            .is_some()
    );
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(0.0);
    // `hide_panel` no borra el lote ni la selección: la vista sigue viva.
    assert!(runtime.find("panel-capture").is_some());
}

// --- X en down y armado fuera de cabecera ------------------------------

#[derive(Default)]
struct PressCounter {
    presses: u32,
}

fn press_on_down_view(_: &PressCounter, _: &mut Cx<PressCounter>) -> El {
    el().key("probe")
        .size(40.0, 40.0)
        .on_press(|s: &mut PressCounter| s.presses += 1)
        .press_on_down()
}

fn press_on_up_view(_: &PressCounter, _: &mut Cx<PressCounter>) -> El {
    el().key("probe")
        .size(40.0, 40.0)
        .on_press(|s: &mut PressCounter| s.presses += 1)
}

#[test]
fn press_on_down_runs_the_action_on_the_down_not_on_the_release() {
    // Semántica de Rune que usa la X: con `press_on_down` el down ya ejecuta
    // el press y el up no hace nada; sin él hace falta el up.
    let mut down = Runtime::new(
        PressCounter::default(),
        press_on_down_view,
        (60.0, 60.0),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    down.frame(0.0);
    down.pointer_down(20.0, 20.0);
    down.frame(0.0);
    assert_eq!(down.state.presses, 1, "el down no ejecutó la acción");
    down.pointer_up(20.0, 20.0);
    down.frame(0.0);
    assert_eq!(down.state.presses, 1, "el up repitió la acción");

    let mut up = Runtime::new(
        PressCounter::default(),
        press_on_up_view,
        (60.0, 60.0),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    up.frame(0.0);
    up.pointer_down(20.0, 20.0);
    up.frame(0.0);
    assert_eq!(
        up.state.presses, 0,
        "sin press_on_down el down no debe actuar"
    );
    up.pointer_up(20.0, 20.0);
    up.frame(0.0);
    assert_eq!(up.state.presses, 1);
}

#[test]
fn close_button_runs_on_down_and_survives_a_moved_pointer() {
    let mut runtime = Runtime::new(
        State::default(),
        view,
        (PANEL_SIZE.0, PANEL_SIZE.1),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    runtime.frame(0.0);
    let (x, y) = runtime
        .find(&format!("panel-{}", crate::icons::CLOSE.name))
        .expect("sin X");
    // Down en la X y up muy lejos (ventana movida / puntero fuera): con
    // `press_on_down` el cierre ya ocurrió y no se rompe nada.
    runtime.pointer_down(x, y);
    runtime.frame(0.0);
    runtime.pointer_up(0.0, 0.0);
    runtime.frame(0.0);
    assert!(runtime.find("panel-capture").is_some());
    assert_eq!(runtime.state.panel_selected_count(), 0);
    assert!(runtime.state.message.is_empty());
}

#[test]
fn click_in_header_is_the_only_zone_that_skips_arming() {
    // Geometría real de la vista: sin margen exterior, la cabecera va de
    // 12 (relleno de la tarjeta) a 38 (12 + 26 de fila) y la tarjeta ocupa
    // todo el cliente.
    let header_bottom = CARD_PAD + HEADER_HEIGHT;
    assert_eq!(header_bottom, 38.0);
    assert!(click_in_header(30.0, header_bottom)); // título y X
    assert!(click_in_header(8.0, header_bottom)); // relleno superior
    assert!(click_in_header(header_bottom, header_bottom)); // borde exacto
    assert!(!click_in_header(70.0, header_bottom)); // banda/tira
    assert!(!click_in_header(150.0, header_bottom)); // acciones
    assert!(!click_in_header(190.0, header_bottom)); // estado
}

#[test]
fn primary_press_arms_only_outside_the_header() {
    let mut runtime = Runtime::new(
        missing_thumbnail_state(31, 1),
        view,
        (PANEL_SIZE.0, PANEL_SIZE.1),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    runtime.frame(0.0);
    let _ = arming_probe::take();

    // Cabecera: título y X no arman (H5).
    let (hx, hy) = runtime.find("panel-header").expect("sin cabecera");
    runtime.pointer_down(hx, hy);
    runtime.pointer_up(hx, hy);
    runtime.frame(0.0);
    assert_eq!(
        arming_probe::take(),
        0,
        "un clic en la cabecera armó el teclado"
    );

    let (cx, cy) = runtime
        .find(&format!("panel-{}", crate::icons::CLOSE.name))
        .expect("sin X");
    runtime.pointer_down(cx, cy);
    runtime.frame(0.0);
    assert_eq!(arming_probe::take(), 0, "un clic en la X armó el teclado");
    runtime.pointer_up(cx, cy);
    runtime.frame(0.0);

    // Miniaturas: sí arma, y la acción de abrir sigue llegando.
    let id = runtime
        .state
        .batch
        .entries()
        .next()
        .map(|capture| capture.id)
        .expect("sin capturas");
    let (tx, ty) = runtime
        .find(&format!("panel-thumb-{id}"))
        .expect("sin miniatura");
    runtime.pointer_down(tx, ty);
    runtime.pointer_up(tx, ty);
    runtime.frame(0.0);
    assert_eq!(arming_probe::take(), 1, "un clic en una miniatura no armó");
    assert_eq!(
        runtime.state.message,
        crate::i18n::tr(
            crate::preferences::Language::Es,
            "message.open_missing"
        )
    );

    // Línea de estado: también arma.
    let (sx, sy) = runtime.find("panel-status").expect("sin estado");
    runtime.pointer_down(sx, sy);
    runtime.pointer_up(sx, sy);
    runtime.frame(0.0);
    assert_eq!(arming_probe::take(), 1, "un clic en el estado no armó");
}

#[test]
fn notice_band_sits_between_header_and_actions_without_overlapping_controls() {
    let mut runtime = Runtime::new(
        State::default(),
        with_notice_view,
        notice_panel_size(),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    runtime.frame(0.0);
    let rect = |key: &str| {
        runtime
            .presented(key)
            .unwrap_or_else(|| panic!("falta {key}"))
            .0
    };
    let header = rect("panel-header");
    let band = rect("panel-printscreen-notice");
    let status = rect("panel-status");
    let root = rect("panel-root");
    let inside = |child: [f32; 4], parent: [f32; 4]| {
        child[0] >= parent[0] - 0.5
            && child[1] >= parent[1] - 0.5
            && child[0] + child[2] <= parent[0] + parent[2] + 0.5
            && child[1] + child[3] <= parent[1] + parent[3] + 0.5
    };
    // La banda empieza debajo de la cabecera: no invade la zona de arrastre.
    assert!(
        band[1] >= header[1] + header[3] - 0.5,
        "la banda solapa la cabecera: band={band:?} header={header:?}"
    );
    // Y ocupa poco más de una fila de controles.
    assert!(
        band[3] > header[3] && band[3] < header[3] * 1.6,
        "alto de banda inesperado: {} (cabecera {})",
        band[3],
        header[3]
    );
    // Sus dos controles quedan dentro de la banda (no fuera, sobre otros).
    for key in ["panel-printscreen-fix", "panel-printscreen-why"] {
        assert!(
            inside(rect(key), band),
            "{key} se sale de la banda: band={band:?}"
        );
    }
    // El texto no invade el botón: la fila cede espacio al truncado.
    let text = rect("panel-printscreen-status");
    let fix = rect("panel-printscreen-fix");
    assert!(
        text[0] + text[2] <= fix[0] + 0.5,
        "el estado invade el botón: text={text:?} fix={fix:?}"
    );
    assert!(text[2] > 150.0, "sin sitio para el estado: {text:?}");
    // Con el alto de `panel_height` el panel entero cabe: nada se recorta.
    assert!(
        status[1] + status[3] <= root[1] + root[3] + 0.5,
        "el panel no cabe en su ventana: hace falta panel_height"
    );
    // La X de la cabecera no la cubre la banda.
    let close = rect(&format!("panel-{}", crate::icons::CLOSE.name));
    assert!(
        close[1] + close[3] <= band[1] + 0.5,
        "la banda tapa la X: close={close:?} band={band:?}"
    );
}

/// La banda **exige** `panel_height`: a la altura base de destino (176) el
/// contenido acaba en y=200 y la ventana recortaría 24 puntos por abajo.
/// Esta prueba fija el motivo por el que `ui.rs` no puede olvidar la suma.
#[test]
fn notice_band_without_panel_height_would_clip_the_status() {
    let mut compact = Runtime::new(
        State::default(),
        with_notice_view,
        (PANEL_SIZE.0, PANEL_SIZE.1),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    compact.frame(0.0);
    let status = compact.presented("panel-status").expect("sin estado").0;
    let root = compact.presented("panel-root").expect("sin raíz").0;
    let clipped = status[1] + status[3] - (root[1] + root[3]);
    assert!(
        clipped > 1.0,
        "la banda cupo a 176 sin panel_height (recorte {clipped}): status={status:?} root={root:?}"
    );
    // El recorte es el aviso completo (37) menos la holgura base (13).
    assert!(
        (clipped - 24.0).abs() < 0.5,
        "recorte inesperado: {clipped}"
    );

    // Y con la altura que calcula `panel_height` (213) cabe con 1 de holgura.
    let mut full = Runtime::new(
        State::default(),
        with_notice_view,
        (PANEL_SIZE.0, panel_height(PANEL_SIZE.1, true)),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    full.frame(0.0);
    let status = full.presented("panel-status").expect("sin estado").0;
    let root = full.presented("panel-root").expect("sin raíz").0;
    let below_card = root[1] + root[3] - (status[1] + status[3] + CARD_PAD);
    assert!(
        (below_card - 1.0).abs() < 0.5,
        "a 213 la holgura bajo la tarjeta debe ser 1: {below_card} (status={status:?} root={root:?})"
    );
}

#[test]
fn status_line_is_a_status_region() {
    let mut runtime = Runtime::new(
        State::default(),
        view,
        (PANEL_SIZE.0, PANEL_SIZE.1),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    runtime.frame(0.0);
    let status = runtime
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("panel-status"))
        .expect("sin línea de estado");
    assert_eq!(status.role, "status");
}

#[test]
fn overflow_indicator_labels_how_many_captures_are_hidden() {
    let mut state = State::default();
    for capture in crate::screenshots::sample_batch(7) {
        state.batch.complete(capture, true);
    }
    state.sync_thumbs();
    let mut runtime = Runtime::new(
        state,
        view,
        (PANEL_SIZE.0, PANEL_SIZE.1),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    runtime.frame(0.0);
    let more = runtime
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("panel-more"))
        .expect("sin indicador +N");
    assert!(more.focusable);
    assert!(runtime.find("panel-gallery").is_some());
    let label = more.label.expect("el +N no tiene etiqueta accesible");
    assert!(
        label.contains('2'),
        "la etiqueta no cuenta las 2 ocultas: {label:?}"
    );
}

#[test]
fn gallery_controls_explain_the_action_and_leave_tab_order_while_busy() {
    use crate::preferences::Language;
    for lang in [Language::Es, Language::En] {
        let mut state = State::default();
        state.preferences.language = lang;
        state.busy = true;
        for capture in crate::screenshots::sample_batch(7) {
            state.batch.complete(capture, true);
        }
        let mut runtime = Runtime::new(state, view, PANEL_SIZE, Env::default());
        runtime.frame(0.0);
        let elements = runtime.elements();
        for key in ["panel-gallery", "panel-more"] {
            let item = elements
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap();
            assert!(!item.focusable);
            assert!(
                item.label
                    .as_deref()
                    .unwrap()
                    .contains(i18n::tr(lang, "gallery.open"))
            );
        }
    }
}

/// FULL-14 PNL14-02: cinco miniaturas más el indicador «+N» caben dentro
/// del relleno de la tarjeta a `PANEL_SIZE`; no se recortan ni se solapan.
#[test]
fn five_thumbnails_plus_more_fit_inside_the_panel() {
    let mut state = State::default();
    for capture in crate::screenshots::sample_batch(7) {
        state.batch.complete(capture, true);
    }
    state.sync_thumbs();
    let mut runtime = Runtime::new(
        state,
        view,
        (PANEL_SIZE.0, PANEL_SIZE.1),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    runtime.frame(0.0);

    let mut strip: Vec<[f32; 4]> = runtime
        .elements()
        .into_iter()
        .filter(|element| {
            let key = element.key.as_deref().unwrap_or_default();
            key == "panel-more" || key.starts_with("panel-thumb-")
        })
        .map(|element| element.rect)
        .collect();
    assert_eq!(strip.len(), 6, "5 miniaturas + indicador: {strip:?}");
    strip.sort_by(|a, b| a[0].total_cmp(&b[0]));
    for rect in &strip {
        assert!(
            rect[0] + rect[2] <= PANEL_SIZE.0 - CARD_PAD + 0.01,
            "la tira se sale del relleno de la tarjeta: {rect:?} en {}",
            PANEL_SIZE.0
        );
    }
    for pair in strip.windows(2) {
        assert!(
            pair[1][0] >= pair[0][0] + pair[0][2] - 0.01,
            "miniaturas solapadas: {:?} y {:?}",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn thumbnail_labels_name_the_capture_in_both_languages() {
    for lang in crate::preferences::Language::ALL {
        let mut state = populated();
        state.preferences.language = lang;
        let (id, name) = {
            let capture = state.batch.entries().next().expect("sin capturas");
            (
                capture.id,
                capture
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            )
        };
        let mut runtime = Runtime::new(
            state,
            view,
            (PANEL_SIZE.0, PANEL_SIZE.1),
            Env {
                system_dark: true,
                scale: 2.0,
            },
        );
        runtime.frame(0.0);
        let thumb_key = format!("panel-thumb-{id}");
        let thumb = runtime
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(thumb_key.as_str()))
            .unwrap_or_else(|| panic!("falta la miniatura {id} en {lang:?}"));
        let label = thumb.label.expect("la miniatura no tiene etiqueta");
        assert!(
            label.contains(&name),
            "{lang:?}: la etiqueta {label:?} no nombra {name:?}"
        );
        if crate::i18n::try_tr(lang, KEY_THUMB_OPEN).is_some() {
            assert_eq!(
                label,
                crate::i18n::trf(lang, KEY_THUMB_OPEN, &[("name", &name)]),
                "{lang:?}: la clave existe y la etiqueta no la usa"
            );
        }
    }
}

#[test]
fn non_obvious_controls_expose_translated_tooltips() {
    use crate::preferences::Language;

    for lang in Language::ALL {
        let mut state = State::default();
        state.preferences.language = lang;
        let mut runtime = Runtime::new(
            state,
            view,
            (PANEL_SIZE.0, PANEL_SIZE_EXPANDED.1),
            Env::new(true, 1.0),
        );
        runtime.frame(0.0);
        // Abre la fila de modos con el botón de la cabecera.
        let (x, y) = runtime
            .find(&format!("panel-{}", crate::icons::MONITOR.name))
            .expect("sin botón de modos");
        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        runtime.frame(0.0);

        let elements = runtime.elements();
        let by_key = |key: &str| {
            elements
                .iter()
                .find(|element| element.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("falta {key} en {lang:?}"))
        };

        // Chip de modo: el texto visible es corto, pero la etiqueta
        // accesible y el tooltip explican el modo (no solo el hover).
        let region_key = format!("panel-chip-{}", chip_slug(i18n::tr(lang, "mode.region")));
        let region = by_key(&region_key);
        #[cfg(target_os = "linux")]
        assert!(
            !elements
                .iter()
                .any(|e| e.key.as_deref() == Some("panel-chip-scroll"))
        );
        #[cfg(windows)]
        {
            let scroll = by_key("panel-chip-scroll");
            assert_eq!(
                scroll.help.as_deref(),
                Some(i18n::tr(lang, "panel.mode.scroll_help"))
            );
            assert!(scroll.focusable);
            assert!(
                scroll.rect[0] + scroll.rect[2] <= PANEL_SIZE.0,
                "{:?}",
                scroll.rect
            );
        }
        let region_help = i18n::tr(lang, KEY_MODE_REGION_HELP);
        assert_eq!(region.label.as_deref(), Some(region_help));
        assert_eq!(region.help.as_deref(), Some(region_help));
        assert!(
            region.focusable,
            "el chip debe seguir en el recorrido de teclado"
        );

        // Zona de arrastre: tooltip en el título arrastrable.
        let drag = by_key("panel-drag-title");
        assert_eq!(drag.help.as_deref(), Some(i18n::tr(lang, KEY_DRAG_HELP)));

        // Acciones por icono: fijar, guardar y sesión.
        for (key, help_key) in [
            (format!("panel-{}", crate::icons::PIN.name), KEY_PIN_HELP),
            (format!("panel-{}", crate::icons::SAVE.name), KEY_SAVE_HELP),
            (
                format!("panel-{}", crate::icons::SESSION.name),
                KEY_SESSION_START_HELP,
            ),
        ] {
            let control = by_key(&key);
            let help = i18n::tr(lang, help_key);
            assert_eq!(
                control.label.as_deref(),
                Some(help),
                "{key}: etiqueta en {lang:?}"
            );
            assert_eq!(
                control.help.as_deref(),
                Some(help),
                "{key}: tooltip en {lang:?}"
            );
        }
    }
}

#[test]
fn combine_layout_chips_explain_the_layout_in_both_languages() {
    use crate::preferences::Language;

    for lang in Language::ALL {
        let mut state = populated();
        state.preferences.language = lang;
        let mut runtime = Runtime::new(
            state,
            view,
            (PANEL_SIZE.0, PANEL_SIZE_EXPANDED.1),
            Env::new(true, 1.0),
        );
        runtime.frame(0.0);
        let (x, y) = runtime
            .find(&format!("panel-{}", crate::icons::COMBINE.name))
            .expect("sin botón de combinar");
        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        runtime.frame(0.0);

        let elements = runtime.elements();
        for (label_key, help_key) in [
            ("action.combine_vertical", KEY_LAYOUT_VERTICAL_HELP),
            ("action.combine_horizontal", KEY_LAYOUT_HORIZONTAL_HELP),
            ("action.combine_grid", KEY_LAYOUT_GRID_HELP),
        ] {
            let chip_key = format!("panel-chip-{}", chip_slug(i18n::tr(lang, label_key)));
            let chip = elements
                .iter()
                .find(|element| element.key.as_deref() == Some(chip_key.as_str()))
                .unwrap_or_else(|| panic!("falta {chip_key} en {lang:?}"));
            let help = i18n::tr(lang, help_key);
            assert_eq!(chip.label.as_deref(), Some(help), "{chip_key}: etiqueta");
            assert_eq!(chip.help.as_deref(), Some(help), "{chip_key}: tooltip");
            assert!(chip.focusable, "{chip_key}: fuera del recorrido de teclado");
        }
    }
}

#[test]
fn requested_i18n_keys_keep_their_exact_names() {
    // Contrato con el worker de `i18n.rs`: estas claves son las que el
    // módulo pide y las que el informe enumera; renombrar una sin el otro
    // rompe esta prueba.
    assert_eq!(KEY_FIX, "panel.printscreen.fix");
    assert_eq!(KEY_FIX_HELP, "panel.printscreen.fix_help");
    assert_eq!(KEY_WHY, "panel.printscreen.why");
    assert_eq!(KEY_POLICY, "panel.printscreen.policy");
    assert_eq!(KEY_THUMB_OPEN, "panel.thumb.open");
    assert_eq!(KEY_THUMB_OPEN_SELECTED, "panel.thumb.open_selected");
    assert_eq!(KEY_MORE, "panel.more");
}
