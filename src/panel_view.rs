//! Panel flotante: cabecera de sesión y ventana, barra de captura y acciones,
//! opciones desplegables, galería con miniaturas y línea de estado.
//!
//! Todo el color sale de [`crate::panel_theme`]; los iconos de
//! [`crate::icons`]; la marca oficial de `brand`; las miniaturas de
//! [`crate::ui::State::thumb_image`]. La
//! ventana es **opaca**: la raíz `panel-root` rellena todo el cliente con
//! `window_opaque`, arrastra la ventana y no tiene margen exterior; la tarjeta
//! `panel-card` usa el mismo color (sin costura) y dibuja el borde redondeado.
//! La silueta nativa se recorta a esa misma curva en `ui.rs`
//! (`platform::round_window`), así que no queda un cuadrado exterior bajo el
//! redondeo. `panel_frame` ya no toca DWM.
//!
//! # Aviso de Impr Pant
//!
//! Cuando Windows entrega Impr Pant a Recortes, el panel inserta una banda
//! compacta **entre la cabecera y la barra de acciones** (clave
//! `panel-printscreen-notice`) con dos controles: `panel-printscreen-fix`
//! («Arreglar Impr Pant», un clic) y `panel-printscreen-why` («Por qué», abre
//! Ajustes). La banda **solo** existe si [`State::printscreen_needs_fix`] es
//! verdadero; el estado por defecto (`printscreen: None`) no la dibuja, así que
//! las capturas y las pruebas sin consultar el ajuste no cambian.
//!
//! Este módulo no lee ni escribe el registro: el botón llama a
//! [`State::use_capturador_for_printscreen`], que es la ruta de confirmación ya
//! existente en `ui.rs` (diálogo + respaldo + re-registro de atajos), y «Por
//! qué» llama a [`State::open_settings`]. Si el panel crece con la banda, el
//! alto de la ventana debe sumar [`NOTICE_EXTRA_HEIGHT`] (ver
//! [`panel_height`]); la banda ocupa una fila propia y no se superpone a la
//! cabecera (zona de arrastre) ni a la X.
//!
//! # Estructura del módulo
//!
//! El código se agrupa por responsabilidad:
//!
//! - `widgets`: controles pequeños y helpers de estilo.
//! - `brand`: icono oficial de la cabecera, sin placa.
//! - `texts`: claves de i18n y resolución de textos.
//! - `printscreen`: banda de aviso de Impr Pant y su geometría extra.
//! - `thumbs`: tira de miniaturas y estado vacío.
//! - `tests`: pruebas de la vista completa (solo en compilación de pruebas).
//!
//! Este archivo conserva la estructura principal (`panel`), la geometría de
//! la cabecera ([`click_in_header`]) y la API pública ([`view`],
//! [`panel_height`], [`NOTICE_EXTRA_HEIGHT`]).

use crate::{
    i18n, icons,
    panel_theme::{Metrics, palette},
    platform::capture::CaptureMode,
    ui::State,
};
use rune::{Cx, El, PointerButton, col, el, row, text};

mod brand;
mod printscreen;
mod texts;
mod thumbs;
mod widgets;

pub use printscreen::NOTICE_EXTRA_HEIGHT;

use brand::brand_mark;
use printscreen::{PrintScreenNotice, printscreen_band};
use texts::{
    KEY_COMBINE_HELP, KEY_DRAG_HELP, KEY_LAYOUT_GRID_HELP, KEY_LAYOUT_HORIZONTAL_HELP,
    KEY_LAYOUT_VERTICAL_HELP, KEY_MODE_DESKTOP_HELP, KEY_MODE_MONITOR_HELP, KEY_MODE_PRIMARY_HELP,
    KEY_MODE_REGION_HELP, KEY_MODE_WINDOW_HELP, KEY_MODES_HELP, KEY_MORE, KEY_PIN_HELP,
    KEY_SAVE_HELP, KEY_SESSION_FINISH_HELP, KEY_SESSION_START_HELP, tr_or, trf_or,
};
use thumbs::{empty_strip, thumbnail};
use widgets::{chip, icon_button, label, primary_button};

/// Geometría vertical compartida por la vista y el filtro de armado del teclado.
///
/// Un solo sitio para los números: la tarjeta, la cabecera y el observador de
/// `panel-root` (que decide si un clic arma el teclado) usan estas mismas
/// constantes, así que la zona de no armado es exactamente la cabecera. No hay
/// margen exterior: la raíz y la tarjeta empiezan en (0, 0).
const CARD_PAD: f32 = 12.0;
const HEADER_HEIGHT: f32 = 26.0;

/// `true` si un clic a la altura `y` (puntos locales de la raíz, que empieza en
/// el origen de la ventana) cae en la **cabecera**: zona de arrastre + iconos de
/// ventana. Ahí no se arma el teclado del panel (H5: cambiar el estilo extendido
/// y tomar foco durante `WM_LBUTTONDOWN` puede comerse el clic); en miniaturas,
/// banda, acciones y línea de estado sí.
///
/// El límite es el borde inferior de la cabecera tal como la coloca la vista
/// (relleno de la tarjeta + alto de la fila); todo lo que queda por encima,
/// incluido el relleno superior, cuenta como cabecera: ahí no hay controles y
/// no armar es lo prudente. Desde WIN-01 no hay margen exterior.
fn click_in_header(y: f32, header_bottom: f32) -> bool {
    y <= header_bottom
}

/// Contador de armados para las pruebas: el armado real vive en `ui.rs`
/// (`State::panel_activation` es privado) y en headless el efecto Win32 es un
/// no-op, así que sin esta sonda el filtro de la cabecera no sería observable.
#[cfg(test)]
mod arming_probe {
    use std::cell::Cell;

    thread_local! {
        static CALLS: Cell<u32> = const { Cell::new(0) };
    }

    pub fn record() {
        CALLS.with(|calls| calls.set(calls.get() + 1));
    }

    /// Lee y pone a cero el contador.
    pub fn take() -> u32 {
        CALLS.with(|calls| calls.replace(0))
    }
}

/// Alto de ventana que necesita el panel con o sin aviso.
///
/// `base` es el alto de `PANEL_SIZE`/`PANEL_SIZE_EXPANDED` del llamador;
/// devuelve `base + NOTICE_EXTRA_HEIGHT` cuando hay que mostrar la banda, para
/// que nada se recorte al añadir la fila.
// La vista no lo necesita; lo consume `ui.rs` al dimensionar la ventana.
pub fn panel_height(base: f32, needs_notice: bool) -> f32 {
    if needs_notice {
        base + NOTICE_EXTRA_HEIGHT
    } else {
        base
    }
}

/// Vista pública del panel: dibuja el aviso de Impr Pant solo si el estado lo
/// pide.
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    panel(s, cx, PrintScreenNotice::from_state(s))
}

/// Cuerpo del panel. `notice` llega resuelto para que las pruebas puedan
/// renderizar con y sin banda sin consultar el registro.
fn panel(s: &State, cx: &mut Cx<State>, notice: Option<PrintScreenNotice>) -> El {
    let dark = s.is_dark(cx.system_dark());
    let palette = palette(dark);
    let metrics = Metrics::new(1.0);
    let lang = s.preferences.language;
    let idle = !s.busy;
    let count = s.batch.count();
    let controls = (&palette, &metrics);
    let selected = s.panel_selected_count();

    let gallery_button = |button: El, description: &str| {
        let action = i18n::tr(lang, "gallery.open");
        let button = button
            .role("button")
            .label(format!("{action} · {description}"))
            .help(action)
            .disabled(!idle)
            .focusable(idle);
        if idle {
            button
                .hover_fill(palette.accent.alpha(0.22))
                .on_press_tx(|s: &mut State, _| s.open_gallery())
        } else {
            button
        }
    };

    // Cabecera: marca + sesión e historial + acciones de ventana.
    let header = row()
        .key("panel-header")
        .w_full()
        .h(metrics.px(HEADER_HEIGHT))
        .center_y()
        .gap(metrics.px(7.0))
        .child(brand_mark(&metrics))
        .child(
            text(i18n::tr(lang, "app.title"))
                .key("panel-drag-title")
                .font(label(12.5, 650.0))
                .color(palette.text)
                // Arrastrar la ventana no es un botón: el tooltip explica la
                // zona de arrastre sin convertirla en control.
                .help(tr_or(
                    lang,
                    KEY_DRAG_HELP,
                    "Arrastra desde aquí para mover el panel.",
                ))
                .window_drag(),
        )
        .child(el().grow(1.0));
    let header = rune_updater::pill!(
        on_press_tx,
        header,
        lang == crate::preferences::Language::Es,
        palette.accent,
        idle && !s.batch.in_session() && count == 0,
        |s: &mut State, _| {
            if !s.busy && !s.batch.in_session() && s.batch.count() == 0 && rune_updater::restart() {
                s.quit();
            }
        }
    )
    .child(icon_button(
        controls,
        i18n::tr(
            lang,
            if s.batch.in_session() {
                "action.finish_session"
            } else {
                "panel.session"
            },
        ),
        s.batch.in_session(),
        if s.batch.in_session() {
            &icons::STOP
        } else {
            &icons::SESSION
        },
        if s.batch.in_session() {
            tr_or(
                lang,
                KEY_SESSION_FINISH_HELP,
                "Finalizar sesión: conserva el lote.",
            )
        } else {
            tr_or(
                lang,
                KEY_SESSION_START_HELP,
                "Iniciar sesión: agrupa capturas; los avisos se apilan y caducan solos.",
            )
        },
        idle,
        |s, _| s.toggle_session(),
    ))
    .child(
        el().size(metrics.px(1.0), metrics.px(16.0))
            .fill(palette.border),
    )
    .child(icon_button(
        controls,
        "",
        false,
        &icons::HISTORY,
        i18n::tr(lang, "history.title"),
        idle,
        |s, _| {
            s.refresh_history();
            s.open_settings();
        },
    ))
    .child(icon_button(
        controls,
        "",
        false,
        &icons::SETTINGS,
        i18n::tr(lang, "action.open_settings"),
        true,
        |s, _| s.open_settings(),
    ))
    .child(
        icon_button(
            controls,
            "",
            false,
            &icons::CLOSE,
            i18n::tr(lang, "panel.close"),
            true,
            |s, _| s.hide_panel(),
        )
        // H3: la X actúa en el *down*, no al soltar. Si la ventana se mueve o el
        // puntero sale entre down y up, el cierre ya ocurrió. Solo este botón.
        .press_on_down(),
    );

    // Tarjeta: mismo relleno opaco que la raíz (sin costura). El borde dibuja
    // el único redondeo visible; no hay sombra exterior.
    let mut card = col()
        .key("panel-card")
        .w_full()
        .h_full()
        .padding(metrics.px(CARD_PAD))
        .gap(metrics.px(7.0))
        .radius(metrics.radius_lg())
        .fill(palette.window_opaque)
        .border(metrics.px(1.0), palette.border)
        .child(header);

    // Aviso de Impr Pant: solo cuando el estado lo pide. Fila propia, entre la
    // cabecera (zona de arrastre y X) y la barra de acciones; nunca las solapa.
    if let Some(notice) = notice.as_ref() {
        card = card.child(printscreen_band(&palette, &metrics, lang, notice));
    }

    // Los modos se abren junto a Capturar; la papelera se separa del lote.
    let actions = row()
        .w_full()
        .gap(metrics.px(5.0))
        .center_y()
        .child(primary_button(
            &palette,
            &metrics,
            &icons::CAMERA,
            i18n::tr(lang, "panel.capture"),
            idle,
            |s, _| s.capture_mode(CaptureMode::Region),
        ))
        .child(
            icon_button(
                controls,
                "",
                s.panel_secondary() == Some(crate::ui::PanelSecondary::Modes),
                &icons::CHEVRON_DOWN,
                tr_or(
                    lang,
                    KEY_MODES_HELP,
                    "Modos de captura: elige qué recuadro capturar.",
                ),
                idle,
                |s, tx| s.toggle_panel_secondary(crate::ui::PanelSecondary::Modes, tx),
            )
            // Conservar la clave original del selector al cambiar el glifo.
            .key(format!("panel-{}", icons::MONITOR.name))
            .fill(
                if s.panel_secondary() == Some(crate::ui::PanelSecondary::Modes) {
                    palette.surface_active
                } else {
                    palette.surface
                },
            )
            .size(metrics.px(30.0), metrics.px(30.0))
            .radius(metrics.radius_md()),
        )
        .child(el().grow(1.0))
        .child(icon_button(
            controls,
            i18n::tr(lang, "action.recopy"),
            false,
            &icons::COPY,
            i18n::tr(lang, "action.recopy"),
            count > 0 && idle,
            |s, _| s.copy(),
        ))
        .child(icon_button(
            controls,
            i18n::tr(lang, "action.save"),
            false,
            &icons::SAVE,
            tr_or(lang, KEY_SAVE_HELP, "Guardar todo el lote en archivos."),
            count > 0 && idle,
            |s, tx| s.save(tx),
        ))
        .child(icon_button(
            controls,
            i18n::tr(lang, "panel.combine"),
            s.panel_secondary() == Some(crate::ui::PanelSecondary::Combine),
            &icons::COMBINE,
            tr_or(
                lang,
                KEY_COMBINE_HELP,
                "Combinar: elige la disposición del lote en una imagen.",
            ),
            count >= 2 && idle,
            |s, tx| s.toggle_panel_secondary(crate::ui::PanelSecondary::Combine, tx),
        ))
        .child(icon_button(
            controls,
            "",
            false,
            &icons::PIN,
            tr_or(
                lang,
                KEY_PIN_HELP,
                "Fijar la última captura en una ventana aparte.",
            ),
            count > 0 && idle,
            |s, _| s.pin_last(),
        ))
        .child(
            el().size(metrics.px(1.0), metrics.px(16.0))
                .fill(palette.border),
        )
        .child(icon_button(
            controls,
            "",
            false,
            &icons::TRASH,
            i18n::tr(lang, "action.clear_batch"),
            count > 0 && idle,
            |s, _| s.clear(),
        ));
    card = card.child(actions);

    match s.panel_secondary() {
        Some(crate::ui::PanelSecondary::Modes) => {
            let modes = row()
                .w_full()
                .gap(metrics.px(5.0))
                .child(chip(
                    &palette,
                    &metrics,
                    &icons::GRID,
                    i18n::tr(lang, "mode.region"),
                    tr_or(
                        lang,
                        KEY_MODE_REGION_HELP,
                        "Región: recuadro libre sobre el escritorio.",
                    ),
                    true,
                    |s, _| s.capture_mode(CaptureMode::Region),
                ))
                .child(chip(
                    &palette,
                    &metrics,
                    &icons::WINDOW,
                    i18n::tr(lang, "mode.window"),
                    tr_or(
                        lang,
                        KEY_MODE_WINDOW_HELP,
                        "Ventana: elige la ventana visible que quieres capturar.",
                    ),
                    false,
                    |s, _| s.capture_mode(CaptureMode::Window),
                ))
                .child(chip(
                    &palette,
                    &metrics,
                    &icons::MONITOR,
                    i18n::tr(lang, "mode.monitor"),
                    tr_or(
                        lang,
                        KEY_MODE_MONITOR_HELP,
                        "Monitor: captura el monitor bajo el puntero.",
                    ),
                    false,
                    |s, _| s.capture_mode(CaptureMode::Monitor),
                ))
                .child(chip(
                    &palette,
                    &metrics,
                    &icons::DISPLAY,
                    i18n::tr(lang, "mode.primary"),
                    tr_or(
                        lang,
                        KEY_MODE_PRIMARY_HELP,
                        "Principal: captura el monitor principal.",
                    ),
                    false,
                    |s, _| s.capture_mode(CaptureMode::Primary),
                ))
                .child(chip(
                    &palette,
                    &metrics,
                    &icons::DESKTOP,
                    i18n::tr(lang, "mode.desktop"),
                    tr_or(
                        lang,
                        KEY_MODE_DESKTOP_HELP,
                        "Escritorio: captura todos los monitores juntos.",
                    ),
                    false,
                    |s, _| s.capture_mode(CaptureMode::Desktop),
                ));
            #[cfg(any(windows, target_os = "linux"))]
            let modes = modes.child(chip(
                &palette,
                &metrics,
                &icons::CHEVRON_DOWN,
                i18n::tr(lang, "mode.scroll"),
                i18n::tr(lang, "panel.mode.scroll_help"),
                false,
                |s, _| s.capture_mode(CaptureMode::Scroll),
            ));
            card = card.child(modes);
        }
        Some(crate::ui::PanelSecondary::Combine) => {
            card = card.child(
                row()
                    .w_full()
                    .gap(metrics.px(5.0))
                    .child(chip(
                        &palette,
                        &metrics,
                        &icons::COMBINE,
                        i18n::tr(lang, "action.combine_vertical"),
                        tr_or(
                            lang,
                            KEY_LAYOUT_VERTICAL_HELP,
                            "Vertical: apila las capturas una sobre otra.",
                        ),
                        false,
                        |s, _| s.combine_batch(crate::combine::CombineLayout::Vertical),
                    ))
                    .child(chip(
                        &palette,
                        &metrics,
                        &icons::COMBINE,
                        i18n::tr(lang, "action.combine_horizontal"),
                        tr_or(
                            lang,
                            KEY_LAYOUT_HORIZONTAL_HELP,
                            "Horizontal: alinea las capturas en una fila.",
                        ),
                        false,
                        |s, _| s.combine_batch(crate::combine::CombineLayout::Horizontal),
                    ))
                    .child(chip(
                        &palette,
                        &metrics,
                        &icons::GRID,
                        i18n::tr(lang, "action.combine_grid"),
                        tr_or(
                            lang,
                            KEY_LAYOUT_GRID_HELP,
                            "Cuadrícula: reparte las capturas en dos columnas.",
                        ),
                        false,
                        |s, _| s.combine_batch(crate::combine::CombineLayout::Grid { columns: 2 }),
                    )),
            );
        }
        None => {}
    }

    // Tira de miniaturas reales (máximo 5 + resto).
    let mut strip = row().w_full().gap(metrics.px(5.0)).h(metrics.px(60.0));
    if count == 0 {
        strip = strip.child(empty_strip(&palette, &metrics, lang));
    } else {
        let count_text = i18n::capture_count(lang, count as u32);
        let gallery = col()
            .key("panel-gallery")
            .size(metrics.px(94.0), metrics.px(60.0))
            .radius(metrics.radius_md())
            .fill(palette.surface)
            .center()
            .gap(metrics.px(3.0))
            .child(
                row()
                    .center_y()
                    .gap(metrics.px(4.0))
                    .child(rune::icon(&icons::GRID, metrics.px(14.0)).color(palette.accent))
                    .child(
                        text(i18n::tr(lang, "action.gallery"))
                            .font(label(12.0, 600.0))
                            .color(palette.text),
                    ),
            )
            .child(
                text(if selected > 0 {
                    format!("{selected} / {count}")
                } else {
                    count_text.clone()
                })
                .font(label(10.5, 500.0))
                .color(palette.text_secondary),
            );
        strip = strip.child(gallery_button(gallery, &count_text));
        // Reservar el acceso +N solo al desbordar la tira.
        let thumb_width = match count {
            1..=4 => 96.0,
            5 => 85.0,
            _ => 76.0,
        };
        for entry in s.batch.entries().take(5) {
            strip = strip.child(thumbnail(
                &palette,
                &metrics,
                lang,
                s.thumb_image(entry.id),
                entry,
                s.panel_is_selected(entry.id),
                thumb_width,
            ));
        }
        if count > 5 {
            let extra = count - 5;
            let description = trf_or(lang, KEY_MORE, "{n} capturas más", "n", &extra.to_string());
            let more = el()
                .key("panel-more")
                .size(metrics.px(42.0), metrics.px(60.0))
                .center()
                .radius(metrics.radius_md())
                .fill(if idle {
                    palette.accent.alpha(0.14)
                } else {
                    palette.surface
                })
                .child(
                    text(format!("+{extra}"))
                        .font(label(11.5, 600.0))
                        .color(if idle {
                            palette.accent
                        } else {
                            palette.text_secondary
                        }),
                );
            strip = strip.child(gallery_button(more, &description));
        }
    }
    card = card.child(strip);

    // Estado del panel.
    let status = if s.busy {
        i18n::tr(lang, "panel.busy").to_string()
    } else if s.message.is_empty() {
        i18n::tr(lang, "panel.hint").to_string()
    } else {
        s.message.clone()
    };
    card = card.child(
        row()
            .key("panel-status")
            // Región viva: un lector anuncia el cambio de estado (REV-12).
            .role("status")
            .w_full()
            .h(metrics.px(14.0))
            .center_y()
            .gap(metrics.px(6.0))
            .child(
                el().size(metrics.px(6.0), metrics.px(6.0))
                    .radius(metrics.px(3.0))
                    .fill(if s.busy {
                        palette.accent
                    } else {
                        palette.success
                    }),
            )
            .child(
                text(status)
                    .font(label(10.0, 400.0))
                    .color(palette.text_secondary)
                    .truncate(),
            ),
    );

    // Raíz: toda la ventana es superficie. Sin margen exterior (el cliente mide
    // lo mismo que la tarjeta) y con el mismo relleno opaco para que no haya
    // costura ni esquinas translúcidas. `window_drag` hace que arrastre desde
    // cualquier punto libre; los controles hijos conservan sus clics.
    col()
        .key("panel-root")
        .w_full()
        .h_full()
        .fill(palette.window_opaque)
        .window_drag()
        // Observador pasivo (no consume el clic ni cambia hover, foco ni
        // arrastre): un clic primario arma el teclado del panel, que hasta
        // entonces vive con `WS_EX_NOACTIVATE`. H5: fuera de la cabecera, porque
        // cambiar el estilo extendido y tomar foco durante `WM_LBUTTONDOWN`
        // puede comerse el clic de la X o del arrastre. Miniaturas, banda,
        // acciones y línea de estado sí arman. La X, el título y los botones
        // conservan sus acciones.
        .on_any_press({
            let header_bottom = metrics.px(CARD_PAD + HEADER_HEIGHT);
            move |s: &mut State, button: PointerButton, event: rune::PointerEvent, _tx| {
                if button != PointerButton::Primary {
                    return;
                }
                if click_in_header(event.y, header_bottom) {
                    return;
                }
                #[cfg(test)]
                arming_probe::record();
                s.arm_panel_keyboard();
            }
        })
        .child(card)
}

#[cfg(test)]
mod tests;
