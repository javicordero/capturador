//! Vista y pintado: vidrio de las tarjetas, miniaturas, texto, pila completa y
//! escenas headless para capturas de documentación.
use std::{
    path::Path,
    time::{Duration, SystemTime},
};

use rune::{
    Color, Cursor, Cx, DragOutcome, El, ScrollSpec, TextStyle, Tx, Waker, col, el, icon, text,
};

use crate::toast::model::CardContent;

use super::*;
/// Relleno de vidrio de una tarjeta de captura: translúcido y claro, nunca un
/// slab opaco. En oscuro es un humo claro sobre el escritorio; en claro, un
/// blanco cálido. La miniatura tapa el centro: este vidrio es el aire que la
/// rodea (la tarjeta no dibuja contorno).
fn glass_fill(p: &crate::panel_theme::Palette) -> Color {
    use crate::panel_theme::{alpha, mix};
    if p.dark {
        alpha(mix(p.surface, p.text, 0.16), 100)
    } else {
        alpha(mix(p.surface, p.text, 0.05), 120)
    }
}

/// Relleno de una tarjeta de texto: el vidrio del tema con más cuerpo para que
/// el texto se lea sobre cualquier escritorio, todavía translúcido y con su
/// contorno. La legibilidad manda en un aviso de una línea.
fn message_fill(p: &crate::panel_theme::Palette) -> Color {
    crate::panel_theme::alpha(p.window_opaque, if p.dark { 225 } else { 232 })
}

/// Grosor del contorno de la tarjeta de texto, en puntos.
///
/// Token único para afinarlo: la tarjeta de captura ya no dibuja borde, así
/// que solo lo usa la de texto. Antes era `1.0` y luego `0.75`; `0.5` es el
/// mínimo que conserva el contorno visible con contraste en claro y en oscuro
/// sin el aspecto de marco grueso que reportó el usuario.
const GLASS_RIM_PT: f32 = 0.5;

/// Borde superior de la tarjeta de texto: luminoso en oscuro, un gris fino
/// en claro.
fn glass_rim_top(p: &crate::panel_theme::Palette) -> Color {
    use crate::panel_theme::{alpha, mix};
    if p.dark {
        alpha(mix(p.border_strong, Color::WHITE, 0.35), 170)
    } else {
        alpha(p.border_strong, 150)
    }
}

/// Borde inferior de la tarjeta de texto: más apagado que el superior.
fn glass_rim_bottom(p: &crate::panel_theme::Palette) -> Color {
    crate::panel_theme::alpha(p.border, if p.dark { 100 } else { 130 })
}

/// Brillo superior del vidrio, en degradado hasta transparente.
fn glass_sheen(p: &crate::panel_theme::Palette) -> Color {
    crate::panel_theme::alpha(Color::WHITE, if p.dark { 26 } else { 60 })
}

/// Sombra suave de cada tarjeta (la pila no comparte ninguna).
fn card_shadow(p: &crate::panel_theme::Palette) -> Color {
    if p.dark {
        crate::panel_theme::alpha(p.shadow, 150)
    } else {
        p.shadow
    }
}

fn toolbar(s: &ToastStack, p: &crate::panel_theme::Palette, target: Option<u64>) -> El {
    use crate::{i18n::tr, icons};
    let scope = target.map_or_else(|| "group".to_owned(), |id| id.to_string());
    let mut bar = rune::row()
        .key(format!("toast-bar-{scope}"))
        .h(BAR_HEIGHT)
        .center()
        .radius(6.0)
        .fill(message_fill(p));
    if let Some(id) = target {
        let checked = s.selected_ids().any(|selected| selected == id);
        let mut mark = el()
            .size(16.0, 16.0)
            .radius(4.0)
            .center()
            .border(1.5, p.text_secondary);
        if checked {
            mark = mark
                .fill(p.accent)
                .border(1.5, p.accent)
                .child(icon(&icons::CHECK, 14.0).color(p.on_accent));
        }
        let label = tr(s.language, "toast.select");
        bar = bar.child(
            el().key(format!("toast-select-{id}"))
                .role("checkbox")
                .checked(checked)
                .label(label)
                .help(label)
                .focusable(true)
                .cursor(Cursor::Pointer)
                .size(BUTTON_SIZE, BUTTON_SIZE)
                .radius(5.0)
                .hover_fill(p.surface_hover)
                .center()
                .on_press_tx(move |s: &mut ToastStack, _| s.toggle_selection(id))
                .child(mark),
        );
    } else {
        bar = bar.border(1.0, p.accent).child(
            el().size(BUTTON_SIZE, BUTTON_SIZE)
                .radius(5.0)
                .fill(p.accent)
                .center()
                .child(text(s.selected_ids().count().to_string()).color(p.on_accent)),
        );
    }
    bar = bar.child(el().grow(1.0));
    for (command, glyph, key) in [
        (Command::Save, &icons::SAVE, "action.save"),
        (Command::Copy, &icons::COPY, "toast.copy"),
        (
            Command::CopyPaths,
            &icons::COPY_PATH,
            if target.is_some() {
                "toast.path"
            } else {
                "action.copy_paths"
            },
        ),
        (Command::Pin, &icons::PIN, "gallery.toolbar.pin"),
        (
            Command::ShowInFolder,
            &icons::WINDOW,
            "toast.show_in_folder",
        ),
        (Command::Open, &icons::OPEN, "toast.open"),
        (Command::Remove, &icons::TRASH, "toast.remove"),
    ] {
        let confirmation = s.confirmation_key(command, target);
        let confirming = confirmation.is_some();
        let label = tr(s.language, confirmation.unwrap_or(key));
        let shown_glyph = if confirming { &icons::CHECK } else { glyph };
        let ink = if confirming {
            p.success
        } else if command == Command::Remove {
            p.danger
        } else {
            p.text
        };
        let mut button = el()
            .key(format!("toast-{command:?}-{scope}"))
            .role("button")
            .label(label)
            .help(label)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .size(BUTTON_SIZE, BUTTON_SIZE)
            .radius(5.0)
            .hover_fill(p.surface_hover)
            .center()
            .on_press_tx(move |s: &mut ToastStack, _| s.act(command, target))
            .child(icon(shown_glyph, 16.0).color(ink));
        if confirming {
            button = button.fill(crate::panel_theme::alpha(p.success, 48));
        }
        bar = bar.child(button);
    }
    bar
}

fn capture_card_view(
    s: &ToastStack,
    p: &crate::panel_theme::Palette,
    id: u64,
    path: &Path,
    dimensions: (u32, u32),
    index: usize,
) -> El {
    let metrics = crate::panel_theme::Metrics::new(1.0);
    let (thumb_width, thumb_height) = ToastStack::thumb_size_pt(dimensions, s.max_thumb_pt);
    let (card_width, card_height) = s.card_size_pt(index).unwrap_or((thumb_width, thumb_height));
    let glass = glass_fill(p);
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let label = crate::i18n::trf(s.language, "toast.capture.label", &[("name", &name)]);
    let help = crate::i18n::tr(s.language, "toast.capture.help");

    let mut thumb = el()
        .key(format!("toast-thumb-{id}"))
        .size(thumb_width, thumb_height)
        .radius(metrics.radius_md())
        // El mismo vidrio que la tarjeta: si la imagen deja un borde de un
        // píxel por redondeo, no aparece una línea blanca alrededor.
        .fill(glass)
        .clip_rounded(metrics.radius_md())
        .border(0.5, crate::panel_theme::alpha(p.border, 120));
    match s.thumbnail(id) {
        Some(image) => {
            thumb = thumb.pixels_fit(image.pixels(), rune::SurfaceFit::Fit);
        }
        None => {
            thumb = thumb
                .center()
                .child(icon(&crate::icons::WARNING, 18.0).color(p.text_tertiary));
        }
    }

    let mut card = col()
        .key(format!("toast-card-{id}"))
        .size(card_width, card_height)
        .padding(CARD_PADDING_PT)
        .center()
        .radius(CAPTURE_CARD_RADIUS_PT)
        .fill(glass)
        .gradient(glass_sheen(p), Color::TRANSPARENT)
        .shadow(2.0, 8.0, card_shadow(p))
        .layer_opacity(s.opacity(id))
        .role("group")
        .label(label)
        .help(help)
        .on_secondary_press(move |s: &mut ToastStack, _, _| s.toggle_selection(id))
        // Mostrar solo al mover el puntero sobre la tarjeta: si el aviso aparece
        // bajo un puntero quieto (por ejemplo al soltar una selección en la
        // esquina inferior derecha), la barra no debe salir por sí sola.
        .on_hover_change(move |s: &mut ToastStack, inside, _| {
            if !inside {
                s.set_card_hovered(id, false);
            }
        })
        .on_pointer_move(move |s: &mut ToastStack, _| s.set_card_hovered(id, true))
        .child(
            thumb
                .cursor(Cursor::Pointer)
                // Doble pulsación: Rune la resuelve con el intervalo del sistema y la
                // misma tarjeta (4 pt), sin inventar un umbral propio. Antes de avisar
                // se materializa el PNG si la ruta original ya no existe.
                .on_double_press_tx(move |s: &mut ToastStack, _tx: &mut Tx| {
                    s.act(Command::Open, Some(id));
                })
                // Arrastre como archivo real (solo si el PNG existe): la sesión del
                // sistema saca el puntero de la ventana, así que se marca en curso
                // para pausar la expiración hasta `on_drag_end`.
                .drag_out(move |s: &ToastStack| s.drag_item(id))
                .on_drag_start(|s: &mut ToastStack, _tx: &mut Tx| s.dragging = true)
                .on_drag_end(|s: &mut ToastStack, _outcome: DragOutcome, _tx: &mut Tx| {
                    s.dragging = false
                }),
        );
    if s.card_hovered(id) {
        // Superpuesta dentro de la tarjeta: el tamaño de la tarjeta no cambia
        // y la barra no empuja la miniatura.
        let bar_width = (card_width - CARD_PADDING_PT * 2.0).max(0.0);
        card = card.child(
            toolbar(s, p, Some(id))
                .absolute(CARD_PADDING_PT, CARD_PADDING_PT)
                .w(bar_width),
        );
    }
    card
}

/// Tarjeta de texto (sesión iniciada/finalizada…): sin miniatura, con el mismo
/// vidrio y sombra que las capturas y su contorno fino propio.
fn message_card_view(
    s: &ToastStack,
    p: &crate::panel_theme::Palette,
    id: u64,
    message: &str,
    index: usize,
) -> El {
    let metrics = crate::panel_theme::Metrics::new(1.0);
    let (card_width, card_height) = s
        .card_size_pt(index)
        .unwrap_or((MESSAGE_CARD_WIDTH_PT, MESSAGE_CARD_HEIGHT_PT));
    el().key(format!("toast-card-{id}"))
        .size(card_width, card_height)
        .padding(14.0)
        .center()
        .radius(metrics.radius_lg())
        .fill(message_fill(p))
        .gradient(glass_sheen(p), Color::TRANSPARENT)
        .border_gradient(GLASS_RIM_PT, glass_rim_top(p), glass_rim_bottom(p))
        .shadow(2.0, 8.0, card_shadow(p))
        .layer_opacity(s.opacity(id))
        .role("status")
        .label(message.to_owned())
        .child(
            text(message)
                .key(format!("toast-text-{id}"))
                .font(TextStyle::new(13.0, 500.0))
                .color(p.text)
                .wrap(),
        )
}

/// Tarjeta `card`: captura o texto.
fn card_view(s: &ToastStack, p: &crate::panel_theme::Palette, card: &Card, index: usize) -> El {
    match &card.content {
        CardContent::Capture { path, dimensions } => {
            capture_card_view(s, p, card.id, path, *dimensions, index)
        }
        CardContent::Message { text } => message_card_view(s, p, card.id, text, index),
    }
}

/// Vista pública del aviso. Dibuja la pila en orden de llegada, alineada a la
/// derecha y pegada al borde inferior: la más nueva queda abajo.
///
/// La raíz **no pinta fondo**: la ventana es translúcida y el hueco entre
/// tarjetas enseña el escritorio. Si esta raíz volviera a rellenarse con
/// `window_opaque`, la pila recuperaría el bloque común detrás de todas.
pub fn view(s: &ToastStack, cx: &mut Cx<ToastStack>) -> El {
    let palette = crate::panel_theme::palette(s.is_dark(cx.system_dark()));
    let mut list = col()
        .key("toast-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(CARD_GAP_PT)
        .items_end()
        .justify_end()
        .scroll(ScrollSpec::default());
    for (index, card) in s.cards.iter().enumerate() {
        list = list.child(card_view(s, &palette, card, index));
    }
    let mut root = col()
        .key("toast-root")
        .w_full()
        .h_full()
        .on_hover_change(|s: &mut ToastStack, inside, _| s.hovered = inside);
    if s.group_height() > 0.0 {
        root = root
            .gap(CARD_GAP_PT)
            .child(toolbar(s, &palette, None).w_full());
    }
    root.child(list)
}

fn scene_demo(s: &mut ToastStack, count: u32, light: bool, session: bool) {
    s.set_session(false);
    s.set_theme(if light { Theme::Light } else { Theme::Dark });
    s.set_scale(2.0);
    // Fuera de sesión solo hay una tarjeta: una escena de varias es una pila de
    // sesión (que es el único modo en que el producto apila).
    let stack_session = session || count > 1;
    // Subcarpeta propia: las pruebas de otros módulos escriben en la raíz de
    // fixture_directory() y sample_png trunca el archivo.
    let directory = crate::screenshots::fixture_directory().join("aviso");
    for index in 1..=count {
        if let Ok(path) = crate::screenshots::sample_png(&directory, index) {
            let created = SystemTime::now()
                .checked_sub(Duration::from_secs(u64::from(index) * 4))
                .unwrap_or(SystemTime::now());
            s.push(u64::from(index), path, created, (640, 400), stack_session);
        }
    }
    if session {
        s.set_session(true);
    }
}

fn scene_uno(s: &mut ToastStack) {
    scene_demo(s, 1, false, false);
}

fn scene_tres(s: &mut ToastStack) {
    scene_demo(s, 3, false, false);
}

fn scene_claro(s: &mut ToastStack) {
    scene_demo(s, 1, true, false);
}

fn scene_claro_tres(s: &mut ToastStack) {
    scene_demo(s, 3, true, false);
}

fn scene_sesion(s: &mut ToastStack) {
    scene_demo(s, 3, false, true);
}

fn scene_sesion_claro(s: &mut ToastStack) {
    scene_demo(s, 3, true, true);
}

fn scene_texto_sesion(s: &mut ToastStack) {
    // El mismo modelo que deja `toggle_session`: sesión activa y un aviso de
    // texto efímero («Sesión iniciada»), sin mezclarse con miniaturas.
    s.set_session(true);
    s.set_theme(Theme::Dark);
    s.set_scale(2.0);
    s.push_message("Sesión iniciada");
}

fn demo_setup(s: &mut ToastStack, waker: Waker) {
    s.connect_waker(waker);
}

/// Spec para `--snap`/`--scene`: datos sintéticos en `%TEMP%`, sin ventana
/// nativa y sin tocar preferencias.
pub fn spec() -> rune::AppSpec<ToastStack> {
    rune::AppSpec {
        scenes: &[
            ("uno", scene_uno),
            ("tres", scene_tres),
            ("claro", scene_claro),
            ("claro-tres", scene_claro_tres),
            ("sesion", scene_sesion),
            ("sesion-claro", scene_sesion_claro),
            ("texto-sesion", scene_texto_sesion),
        ],
        setup: Some(demo_setup),
        poll: Some(poll),
        ..rune::AppSpec::new(
            "Capturador · Aviso",
            (MAX_CARD_WIDTH_PT, MAX_CARD_HEIGHT_PT),
            ToastStack::default,
            view,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toast::test_support::*;

    #[test]
    fn right_click_groups_only_checked_cards_for_actions_and_drag() {
        let (mut stack, seen) = recording_stack();
        for id in 1..=3 {
            push_sized(&mut stack, id, PORTRAIT, true);
        }
        let size = (
            stack.window_width_pt(),
            stack.window_height_pt() + BAR_HEIGHT + CARD_GAP_PT,
        );
        let mut rt = render(stack, size, true);
        let toggle = |rt: &mut rune::Runtime<ToastStack>, id: u64| {
            let (x, y) = rt.find(&format!("toast-thumb-{id}")).unwrap();
            rt.pointer_move(x, y);
            rt.secondary_down(x, y);
            rt.secondary_up(x, y);
            rt.frame(0.016);
        };
        toggle(&mut rt, 3);
        assert_eq!(rt.state.selected_ids().collect::<Vec<_>>(), [3]);
        assert!(rt.find("toast-bar-group").is_none());
        toggle(&mut rt, 1);
        assert!(rt.find("toast-bar-group").is_some());
        assert_eq!(rt.state.drag_item(3).unwrap().paths(), &[png(1), png(3)]);
        assert_eq!(rt.state.drag_item(2).unwrap().paths(), &[png(2)]);
        let click = |rt: &mut rune::Runtime<ToastStack>, key: &str| {
            let (x, y) = rt.find(key).unwrap();
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.016);
        };
        // La barra de cada tarjeta solo existe mientras el puntero está encima.
        let (x, y) = rt.find("toast-thumb-3").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.016);
        assert!(rt.find("toast-Save-3").is_some());
        click(&mut rt, "toast-Save-3");
        click(&mut rt, "toast-CopyPaths-group");
        let (x, y) = rt.find("toast-thumb-1").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.016);
        assert!(rt.find("toast-select-1").is_some());
        click(&mut rt, "toast-select-1");
        assert_eq!(
            *seen.lock().unwrap(),
            [
                Action {
                    command: Command::Save,
                    ids: vec![3]
                },
                Action {
                    command: Command::CopyPaths,
                    ids: vec![1, 3]
                },
            ]
        );
        assert!(rt.find("toast-bar-group").is_none());
        toggle(&mut rt, 3);
        assert_eq!(rt.state.selected_ids().count(), 0);
    }

    /// Al copiar, el botón cambia a una marca de verificación y su etiqueta
    /// confirma la acción; al cabo de `COPY_FEEDBACK_MS` vuelve a su icono.
    #[test]
    fn copy_buttons_show_a_check_confirmation_for_a_moment() {
        let (mut stack, seen) = recording_stack();
        push_sized(&mut stack, 1, LANDSCAPE, true);
        let size = (stack.window_width_pt(), stack.window_height_pt());
        let mut rt = render(stack, size, true);
        let (x, y) = rt.find("toast-thumb-1").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.016);
        let click = |rt: &mut rune::Runtime<ToastStack>, key: &str| {
            let (x, y) = rt.find(key).unwrap();
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.016);
        };
        click(&mut rt, "toast-Copy-1");
        assert_eq!(
            element(&rt, "toast-Copy-1").label.as_deref(),
            Some("Copiado")
        );
        assert!(element(&rt, "toast-Copy-1").fill.a > 0.0);

        click(&mut rt, "toast-CopyPaths-1");
        assert_eq!(
            element(&rt, "toast-CopyPaths-1").label.as_deref(),
            Some("Ruta copiada")
        );
        assert_eq!(
            element(&rt, "toast-Copy-1").label.as_deref(),
            Some("Copiar")
        );
        assert_eq!(seen.lock().unwrap().len(), 2);

        rt.update(|s, _| {
            s.tick(COPY_FEEDBACK_MS, true);
        });
        rt.frame(0.016);
        assert_eq!(
            element(&rt, "toast-CopyPaths-1").label.as_deref(),
            Some("Copiar ruta")
        );
    }

    /// El aviso es solo un vistazo: una tarjeta por captura con su miniatura
    /// y su selector/acciones, que solo se muestran al pasar el puntero por
    /// encima y se superponen a la captura sin cambiar el tamaño de la tarjeta.
    #[test]
    fn one_three_and_many_cards_render_the_preview_with_hover_controls() {
        for count in [1_usize, 3, MAX_VISIBLE + 2] {
            for dark in [true, false] {
                let mut s = stack();
                s.set_theme(if dark { Theme::Dark } else { Theme::Light });
                for id in 1..=count as u64 {
                    push(&mut s, id, true);
                }
                let shown = s.count();
                assert_eq!(shown, count.min(MAX_VISIBLE));
                // La pila expulsa la más antigua al llegar al tope, así que
                // los ids visibles no son 1..=shown. Se capturan antes de
                // render, que consume la pila.
                let ids = s.ids();
                assert_eq!(ids.len(), shown);
                let size = (s.window_width_pt(), s.window_height_pt());
                let mut runtime = render(s, size, dark);
                assert!(runtime.find("toast-root").is_some());
                assert!(runtime.find("toast-scroll").is_some());
                for id in &ids {
                    assert!(
                        runtime.find(&format!("toast-card-{id}")).is_some(),
                        "falta la tarjeta {id} (n={count}, dark={dark})"
                    );
                    assert!(
                        runtime.find(&format!("toast-thumb-{id}")).is_some(),
                        "falta la miniatura {id} (n={count}, dark={dark})"
                    );
                    let card = element(&runtime, &format!("toast-card-{id}"));
                    assert_eq!(card.role, "group", "accesibilidad de la tarjeta {id}");
                    let name = format!("muestra-{id}.png");
                    let expected =
                        crate::i18n::trf(Language::Es, "toast.capture.label", &[("name", &name)]);
                    assert_eq!(
                        card.label.as_deref(),
                        Some(expected.as_str()),
                        "etiqueta de la tarjeta {id}"
                    );
                    assert_eq!(
                        card.help.as_deref(),
                        Some(crate::i18n::tr(Language::Es, "toast.capture.help")),
                        "ayuda de la tarjeta {id}"
                    );
                    assert!(
                        runtime.find(&format!("toast-bar-{id}")).is_none(),
                        "sin hover no hay barra en la tarjeta {id} (n={count}, dark={dark})"
                    );
                    for key in [
                        "select",
                        "Copy",
                        "Save",
                        "CopyPaths",
                        "ShowInFolder",
                        "Open",
                        "Pin",
                        "Remove",
                    ] {
                        assert!(
                            runtime.find(&format!("toast-{key}-{id}")).is_none(),
                            "sin hover no hay {key} en la tarjeta {id}"
                        );
                    }
                }
                assert!(runtime.find("toast-bar-group").is_none());
                // Al pasar el puntero por cada tarjeta aparece solo su barra,
                // superpuesta a la captura y sin cambiar el tamaño del recuadro.
                for id in &ids {
                    let before = element(&runtime, &format!("toast-card-{id}")).rect;
                    let (x, y) = runtime.find(&format!("toast-thumb-{id}")).unwrap();
                    runtime.pointer_move(x, y);
                    runtime.frame(0.016);
                    let after = element(&runtime, &format!("toast-card-{id}")).rect;
                    for (a, b) in before.iter().zip(after.iter()) {
                        assert!(
                            (a - b).abs() < 0.01,
                            "la tarjeta {id} cambió de tamaño al hacer hover: {before:?} → {after:?}"
                        );
                    }
                    let thumb = element(&runtime, &format!("toast-thumb-{id}")).rect;
                    let bar = element(&runtime, &format!("toast-bar-{id}")).rect;
                    assert!(
                        bar[0] >= thumb[0] - 0.01
                            && bar[0] + bar[2] <= thumb[0] + thumb[2] + 0.01
                            && bar[1] >= thumb[1] - 0.01
                            && bar[1] + bar[3] <= thumb[1] + thumb[3] + 0.01,
                        "la barra {id} debe superponerse dentro de la captura: bar={bar:?} thumb={thumb:?}"
                    );
                    for key in [
                        "select",
                        "Copy",
                        "Save",
                        "CopyPaths",
                        "ShowInFolder",
                        "Open",
                        "Pin",
                        "Remove",
                    ] {
                        assert!(
                            runtime.find(&format!("toast-{key}-{id}")).is_some(),
                            "falta {key} en la tarjeta {id} tras hover"
                        );
                    }
                    for other in ids.iter().filter(|other| *other != id) {
                        assert!(
                            runtime.find(&format!("toast-bar-{other}")).is_none(),
                            "solo la tarjeta {id} bajo el puntero muestra barra, no {other}"
                        );
                    }
                }
                runtime.pointer_leave();
                runtime.frame(0.016);
                for id in &ids {
                    assert!(
                        runtime.find(&format!("toast-bar-{id}")).is_none(),
                        "al salir el puntero desaparece la barra de {id}"
                    );
                }
            }
        }
    }

    /// Si el aviso aparece bajo un puntero quieto, la barra permanece oculta:
    /// solo un movimiento real del puntero sobre la tarjeta la muestra.
    #[test]
    fn a_card_mounted_under_a_still_pointer_keeps_its_bar_hidden_until_the_pointer_moves() {
        let mut with_card = stack();
        push(&mut with_card, 1, true);
        let size = (with_card.window_width_pt(), with_card.window_height_pt());
        let mut rt = render(stack(), size, true);
        rt.pointer_move(100.0, 100.0);
        rt.frame(0.016);
        rt.update(|s, _| {
            push(s, 1, true);
        });
        for _ in 0..5 {
            rt.frame(0.016);
        }
        assert!(rt.find("toast-card-1").is_some());
        assert!(
            rt.find("toast-bar-1").is_none(),
            "la barra no debe aparecer solo porque la tarjeta nazca bajo el puntero"
        );
        assert!(rt.find("toast-Save-1").is_none());
        rt.pointer_move(101.0, 100.0);
        rt.frame(0.016);
        assert!(
            rt.find("toast-bar-1").is_some(),
            "al mover el puntero sobre la tarjeta aparece la barra"
        );
    }

    /// La tarjeta de texto se dibuja como texto legible, sin miniatura, con el
    /// mismo vidrio que las capturas y su contorno fino.
    #[test]
    fn a_message_renders_as_a_text_card_without_a_thumbnail() {
        for dark in [true, false] {
            let mut s = stack();
            s.set_theme(if dark { Theme::Dark } else { Theme::Light });
            let id = s.push_message("Sesión iniciada");
            let size = (s.window_width_pt(), s.window_height_pt());
            assert_eq!(size, (MESSAGE_CARD_WIDTH_PT, MESSAGE_CARD_HEIGHT_PT));
            let runtime = render(s, size, dark);
            assert!(
                runtime.find(&format!("toast-thumb-{id}")).is_none(),
                "el aviso de texto no lleva miniatura"
            );
            assert!(
                runtime.find(&format!("toast-dismiss-{id}")).is_none(),
                "la tarjeta de texto tampoco lleva X"
            );
            let card = element(&runtime, &format!("toast-card-{id}"));
            assert_eq!(card.role, "status");
            assert_eq!(card.label.as_deref(), Some("Sesión iniciada"));
            assert!(card.fill.a < 1.0, "también es vidrio dark={dark}");
            assert!(card.border_color.is_some(), "con contorno dark={dark}");
            let message = element(&runtime, &format!("toast-text-{id}"));
            assert_eq!(message.text.as_deref(), Some("Sesión iniciada"));
            assert_eq!(
                message.text_color,
                Some(crate::panel_theme::palette(dark).text),
                "texto del tema dark={dark}"
            );
        }
    }

    #[test]
    fn fade_opacity_is_applied_to_the_card_layer() {
        let mut s = stack();
        push(&mut s, 1, false);
        s.tick(AUTO_DISMISS_MS, false);
        s.tick(FADE_MS / 2, false);
        let opacity = s.opacity(1);
        assert!((opacity - 0.5).abs() < 0.01);
        let size = (s.window_width_pt(), s.window_height_pt());
        let runtime = render(s, size, true);
        let card = element(&runtime, "toast-card-1");
        assert!(
            (card.layer_opacity - opacity).abs() < 0.01,
            "opacidad aplicada: {} vs {opacity}",
            card.layer_opacity
        );
    }

    /// El tema correcto en cada modo: la raíz no pinta fondo (la ventana es
    /// translúcida) y la miniatura va sobre el mismo vidrio de la tarjeta (sin
    /// costura ni caja blanca).
    #[test]
    fn switching_dark_and_light_changes_the_surface() {
        let luminance = |c: rune::Color| 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
        for dark in [true, false] {
            let mut s = stack();
            s.set_theme(if dark { Theme::Dark } else { Theme::Light });
            push_sized(&mut s, 1, LANDSCAPE, true);
            let size = (s.window_width_pt(), s.window_height_pt());
            let runtime = render(s, size, dark);
            let palette = crate::panel_theme::palette(dark);
            let root = element(&runtime, "toast-root");
            assert_eq!(
                root.fill.a, 0.0,
                "la raíz no pinta fondo: el escritorio se ve entre tarjetas dark={dark}"
            );
            let card = element(&runtime, "toast-card-1");
            let thumb = element(&runtime, "toast-thumb-1");
            assert_eq!(
                thumb.fill, card.fill,
                "miniatura y tarjeta comparten vidrio dark={dark}"
            );
            assert!(card.fill.a < 1.0, "la tarjeta es translúcida dark={dark}");
            assert_ne!(
                card.fill, palette.window_opaque,
                "la tarjeta no es la caja de la ventana dark={dark}"
            );
            if dark {
                assert!(
                    luminance(palette.window_opaque) < 0.1,
                    "en oscuro el token de ventana no puede ser claro"
                );
                assert!(
                    luminance(card.fill) < 0.2,
                    "en oscuro la tarjeta no puede ser clara"
                );
            } else {
                assert!(
                    luminance(palette.window_opaque) > 0.8,
                    "en claro el token de ventana es claro"
                );
                assert!(
                    luminance(card.fill) < 0.9,
                    "en claro la tarjeta no puede ser blanca"
                );
            }
        }
    }

    /// El hueco entre tarjetas no tiene NINGÚN relleno: ni la raíz ni el
    /// contenedor de la pila pintan fondo, y ningún elemento translúcido u
    /// opaco se solapa con la banda del hueco. Falla si la pila vuelve a tener
    /// un bloque común detrás (el origen del fondo blanco en claro).
    #[test]
    fn stacked_cards_paint_no_common_background_between_them() {
        for dark in [true, false] {
            let mut s = stack();
            s.set_theme(if dark { Theme::Dark } else { Theme::Light });
            for id in 1..=3 {
                push_sized(&mut s, id, LANDSCAPE, true);
            }
            let size = (s.window_width_pt(), s.window_height_pt());
            let ids = s.ids();
            let runtime = render(s, size, dark);
            assert_eq!(
                runtime.clear_color(),
                [0.0; 4],
                "la ventana translúcida limpia a transparente dark={dark}"
            );
            for key in ["toast-root", "toast-scroll"] {
                let container = element(&runtime, key);
                assert_eq!(
                    container.fill.a, 0.0,
                    "{key} no puede pintar un fondo común dark={dark}"
                );
                assert!(
                    container.border_color.is_none(),
                    "{key} no puede pintar un borde común dark={dark}"
                );
            }
            // Bandas de hueco: del borde inferior de una tarjeta al superior
            // de la siguiente.
            let mut gaps = Vec::new();
            for pair in ids.windows(2) {
                let upper = element(&runtime, &format!("toast-card-{}", pair[0]));
                let lower = element(&runtime, &format!("toast-card-{}", pair[1]));
                let (top, bottom) = (upper.rect[1] + upper.rect[3], lower.rect[1]);
                assert!(bottom > top, "hueco real dark={dark}");
                gaps.push((top, bottom));
            }
            for painted in runtime
                .elements()
                .into_iter()
                .filter(|e| e.fill.a > 0.0 || e.border_color.is_some())
            {
                for (top, bottom) in &gaps {
                    // Tolerancia de medio punto: los bordes de tarjeta no
                    // cuentan como relleno del hueco, un bloque común sí.
                    let overlaps = painted.rect[1] < *bottom - 0.5
                        && painted.rect[1] + painted.rect[3] > *top + 0.5;
                    assert!(
                        !overlaps,
                        "{} pinta sobre el hueco ({top}..{bottom}) dark={dark}: {:?}",
                        painted.key.as_deref().unwrap_or(&painted.path),
                        painted.rect
                    );
                }
            }
        }
    }

    /// Vidrio obligatorio: la tarjeta de captura es translúcida (alfa < 1) y
    /// nunca blanco opaco, en ambos temas; no dibuja contorno (solo vidrio,
    /// brillo, sombra y esquinas redondeadas).
    #[test]
    fn the_capture_card_is_translucent_glass_in_both_themes() {
        let opaque_white = |c: rune::Color| c.a > 0.99 && c.r > 0.9 && c.g > 0.9 && c.b > 0.9;
        for dark in [true, false] {
            let mut s = stack();
            s.set_theme(if dark { Theme::Dark } else { Theme::Light });
            push_sized(&mut s, 1, LANDSCAPE, true);
            let size = (s.window_width_pt(), s.window_height_pt());
            let runtime = render(s, size, dark);
            let card = element(&runtime, "toast-card-1");
            assert!(card.fill.a > 0.0, "el vidrio debe teñir algo dark={dark}");
            assert!(card.fill.a < 1.0, "alfa < 1 dark={dark}: {:?}", card.fill);
            assert!(!opaque_white(card.fill), "no blanco opaco dark={dark}");
            assert!(
                card.border_color.is_none(),
                "la tarjeta de captura no lleva borde dark={dark}: {:?}",
                card.border_color
            );
            assert!(card.radius > 0.0, "esquinas redondeadas dark={dark}");
        }
    }

    /// El radio de la tarjeta de captura es su token propio (8 pt): moderado,
    /// ni cuadrado ni el radio grande de 12 pt que conserva la tarjeta de
    /// texto. Se mide en la vista renderizada, en ambos temas, y se comprueba
    /// que la miniatura no cambia (sigue con `radius_md`).
    #[test]
    fn capture_card_radius_is_moderate_and_message_card_keeps_the_large_one() {
        let metrics = crate::panel_theme::Metrics::new(1.0);
        for dark in [true, false] {
            let mut s = stack();
            s.set_theme(if dark { Theme::Dark } else { Theme::Light });
            push_sized(&mut s, 1, LANDSCAPE, true);
            let size = (s.window_width_pt(), s.window_height_pt());
            let runtime = render(s, size, dark);
            let card = element(&runtime, "toast-card-1");
            let thumb = element(&runtime, "toast-thumb-1");
            assert_eq!(
                card.radius, CAPTURE_CARD_RADIUS_PT,
                "radio de la tarjeta de captura dark={dark}"
            );
            assert!(
                card.radius > 0.0 && card.radius < metrics.radius_lg(),
                "moderado: ni cuadrado ni el radio grande dark={dark}: {}",
                card.radius
            );
            assert_eq!(
                thumb.radius,
                metrics.radius_md(),
                "la miniatura conserva su radio dark={dark}"
            );

            let mut m = stack();
            m.set_theme(if dark { Theme::Dark } else { Theme::Light });
            let id = m.push_message("Sesión iniciada");
            let size = (m.window_width_pt(), m.window_height_pt());
            let runtime = render(m, size, dark);
            let card = element(&runtime, &format!("toast-card-{id}"));
            assert_eq!(
                card.radius,
                metrics.radius_lg(),
                "la tarjeta de texto conserva 12 pt dark={dark}"
            );
        }
    }

    /// El anillo de vidrio que rodea la captura sale de un único token fino.
    /// Fija el valor final: era 6 pt y el usuario seguía viendo un «borde
    /// gordo» tras retirar el contorno de la tarjeta; si alguien lo sube,
    /// regresa el marco. Se mide en la vista, no solo en la constante.
    #[test]
    fn capture_glass_ring_uses_one_thin_documented_token() {
        assert_eq!(CARD_PADDING_PT, 3.0, "valor final decidido: 3 pt");
        let mut s = stack();
        push_sized(&mut s, 1, LANDSCAPE, true);
        let size = (s.window_width_pt(), s.window_height_pt());
        let runtime = render(s, size, true);
        let card = element(&runtime, "toast-card-1");
        let thumb = element(&runtime, "toast-thumb-1");
        for (name, card_side, thumb_side) in [
            ("ancho", card.rect[2], thumb.rect[2]),
            ("alto", card.rect[3], thumb.rect[3]),
        ] {
            let ring = (card_side - thumb_side) / 2.0;
            assert!(
                (ring - CARD_PADDING_PT).abs() < 0.01,
                "{name}: el anillo por lado es el token: {ring} vs {CARD_PADDING_PT}"
            );
            assert!(ring <= 3.0, "{name}: anillo fino por lado: {ring} pt");
        }
    }

    /// El contorno que queda (el de la tarjeta de texto) sale de un único
    /// token fino y aún visible. Fija el valor final: si alguien lo sube, el
    /// marco grueso regresa; si lo borra, el contorno desaparece.
    #[test]
    fn message_glass_rim_uses_one_thin_documented_token() {
        assert_eq!(GLASS_RIM_PT, 0.5, "valor final decidido: 0.5 pt");
        let source = production_source();
        let implementation = source
            .split("#[cfg(test)]")
            .next()
            .expect("sin sección de implementación");
        assert!(
            !implementation.contains("border_gradient(1.0"),
            "algún contorno del vidrio volvió al grosor anterior"
        );
        assert_eq!(
            implementation
                .matches("border_gradient(GLASS_RIM_PT")
                .count(),
            1,
            "solo la tarjeta de texto conserva el contorno"
        );
    }

    /// La tarjeta es vidrio, no una caja blanca: ni ella ni la miniatura pintan
    /// un relleno blanco opaco alrededor de la captura en ninguno de los dos
    /// temas; en oscuro el cuerpo es oscuro y translúcido.
    #[test]
    fn the_card_never_paints_an_opaque_white_ring_around_the_thumbnail() {
        let luminance = |c: rune::Color| 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
        let opaque_white = |c: rune::Color| c.a > 0.99 && c.r > 0.9 && c.g > 0.9 && c.b > 0.9;
        for dark in [true, false] {
            let mut s = stack();
            s.set_theme(if dark { Theme::Dark } else { Theme::Light });
            push_sized(&mut s, 1, LANDSCAPE, true);
            let size = (s.window_width_pt(), s.window_height_pt());
            let runtime = render(s, size, dark);
            let card = element(&runtime, "toast-card-1");
            let thumb = element(&runtime, "toast-thumb-1");
            assert!(!opaque_white(card.fill), "tarjeta blanca opaca dark={dark}");
            assert!(
                !opaque_white(thumb.fill),
                "miniatura sobre blanco opaco dark={dark}"
            );
            assert!(
                card.fill.a < 1.0,
                "el cuerpo de la tarjeta es vidrio translúcido dark={dark}"
            );
            assert!(
                luminance(card.fill) < 0.9,
                "la tarjeta no puede ser blanca dark={dark}: {:?}",
                card.fill
            );
            if dark {
                assert!(
                    luminance(card.fill) < 0.2,
                    "en oscuro el cuerpo es oscuro: {:?}",
                    card.fill
                );
            }
            // La tarjeta mide exactamente la miniatura más su aire: el anillo
            // alrededor de la captura es el cuerpo de vidrio, no una caja de más.
            assert!(
                (card.rect[2] - (thumb.rect[2] + CARD_PADDING_PT * 2.0)).abs() < 0.01,
                "ancho de tarjeta = miniatura + aire: {:?} vs {:?}",
                card.rect,
                thumb.rect
            );
            assert!(
                (card.rect[3] - (thumb.rect[3] + CARD_PADDING_PT * 2.0)).abs() < 0.01,
                "alto de tarjeta = miniatura + aire: {:?} vs {:?}",
                card.rect,
                thumb.rect
            );
            assert!(
                thumb.rect[2] > 300.0 && thumb.rect[3] > 180.0,
                "la miniatura ocupa el área útil, no 64×64: {:?}",
                thumb.rect
            );
        }
    }

    #[test]
    fn spec_covers_the_documented_scenes() {
        let spec = spec();
        let names: Vec<_> = spec.scenes.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            vec![
                "uno",
                "tres",
                "claro",
                "claro-tres",
                "sesion",
                "sesion-claro",
                "texto-sesion"
            ]
        );
        assert_eq!(spec.title, "Capturador · Aviso");
        assert!(spec.poll.is_some());
        assert!(spec.setup.is_some());
        let mut state = (spec.init)();
        (spec.scenes[1].1)(&mut state);
        assert_eq!(state.count(), 3);
        let mut state = (spec.init)();
        (spec.scenes[4].1)(&mut state);
        assert!(state.in_session());
        assert_eq!(
            state.next_deadline(),
            None,
            "las capturas de sesión no caducan"
        );
        // `sesion-claro`: misma pila que `sesion` en tema claro y persistente.
        let mut state = (spec.init)();
        (spec.scenes[5].1)(&mut state);
        assert_eq!(state.count(), 3);
        assert!(state.in_session());
        assert!(!state.is_dark(true), "el tema claro no depende del sistema");
        // `texto-sesion`: una sola tarjeta de texto «Sesión iniciada».
        let mut state = (spec.init)();
        (spec.scenes[6].1)(&mut state);
        assert_eq!(state.count(), 1);
        let id = state.ids()[0];
        assert_eq!(state.message_text(id), Some("Sesión iniciada"));
        assert_eq!(state.next_deadline(), Some(AUTO_DISMISS_MS));
    }

    /// Guardián: la X de cerrar no vuelve. Ni botón ni clave `toast-dismiss-*`
    /// en la tarjeta (captura o texto), ni `Action::Dismiss`, ni la clave
    /// `toast.dismiss` en el catálogo.
    #[test]
    fn the_close_control_never_comes_back() {
        for message in [false, true] {
            let mut s = stack();
            if message {
                s.push_message("Sesión iniciada");
            } else {
                push(&mut s, 1, true);
            }
            let size = (s.window_width_pt(), s.window_height_pt());
            let runtime = render(s, size, true);
            for element in runtime.elements() {
                assert!(
                    !message || element.role != "button",
                    "botón de descarte en la tarjeta (message={message})"
                );
                let key = element.key.as_deref();
                assert!(
                    key.is_none_or(|key| !key.starts_with("toast-dismiss-")),
                    "clave toast-dismiss-* en la tarjeta (message={message}): {key:?}"
                );
            }
        }
        // El código de producción tampoco menciona la acción ni la etiqueta.
        let source = production_source();
        let production = source
            .split("#[cfg(test)]")
            .next()
            .expect("sin sección de implementación");
        assert!(
            !production.contains("Action::Dismiss"),
            "reaparece Action::Dismiss"
        );
        assert!(
            !production.contains("toast-dismiss-"),
            "reaparece toast-dismiss-*"
        );
        assert!(
            crate::i18n::label("toast.dismiss").is_none(),
            "reaparece la clave toast.dismiss"
        );
        assert!(
            crate::i18n::label("message.notice_dismissed").is_none(),
            "reaparece la clave message.notice_dismissed"
        );
    }

    /// Etiqueta y ayuda accesibles en ES/EN; la etiqueta lleva el nombre del
    /// archivo (el dato), no solo la pista de interacción.
    #[test]
    fn card_labels_are_translated_and_carry_the_capture_name() {
        for language in Language::ALL {
            let mut s = stack();
            s.set_language(language);
            push_sized(&mut s, 1, LANDSCAPE, true);
            let size = (s.window_width_pt(), s.window_height_pt());
            let runtime = render(s, size, true);
            let card = element(&runtime, "toast-card-1");
            let expected = crate::i18n::trf(
                language,
                "toast.capture.label",
                &[("name", "muestra-1.png")],
            );
            assert_eq!(
                card.label.as_deref(),
                Some(expected.as_str()),
                "{language:?}"
            );
            assert_eq!(
                card.help.as_deref(),
                Some(crate::i18n::tr(language, "toast.capture.help")),
                "{language:?}"
            );
            assert!(
                expected.contains("muestra-1.png"),
                "la etiqueta accesible lleva el nombre del archivo: {expected}"
            );
        }
        assert_ne!(
            crate::i18n::tr(Language::Es, "toast.capture.help"),
            crate::i18n::tr(Language::En, "toast.capture.help"),
            "ES y EN no comparten texto"
        );
    }
}
