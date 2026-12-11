//! Panel principal rediseñado: tarjeta flotante compacta tipo CleanShot X.
//!
//! Estructura: cabecera (marca, contador, acciones), fila secundaria plegable
//! (modos de captura o variantes de combinación), tira de miniaturas reales con
//! selección/hover, botón primario de captura y barra de acciones por iconos con
//! tooltip, más una línea de estado.
//!
//! Todo el color sale de [`crate::panel_theme`]; los iconos de
//! [`crate::icons`]; las miniaturas de [`crate::ui::State::thumb_image`]. La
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
//! compacta **entre la cabecera y la fila secundaria** (clave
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

use crate::{
    capture::capture_modes::CaptureMode,
    i18n, icons,
    panel_theme::{Metrics, Palette, mix, palette},
    ui::State,
};
use rune::{Cx, El, Icon, PointerButton, TextStyle, col, el, icon, row, text};

fn label(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

fn icon_button(
    palette: &Palette,
    metrics: &Metrics,
    glyph: &'static Icon,
    tooltip: &str,
    enabled: bool,
    action: impl Fn(&mut State, &mut rune::Tx) + 'static,
) -> El {
    let mut button = el()
        .key(format!("panel-{}", glyph.name))
        .role("button")
        .label(tooltip)
        .help(tooltip)
        .size(metrics.px(26.0), metrics.px(26.0))
        .center()
        .radius(metrics.radius_sm())
        .fill(if enabled {
            palette.surface
        } else {
            palette.surface.alpha(0.35)
        })
        .border(metrics.px(1.0), palette.border)
        .hover_fill(if enabled {
            palette.surface_hover
        } else {
            palette.surface.alpha(0.35)
        })
        .disabled(!enabled)
        .focusable(enabled);
    if enabled {
        button = button.on_press_tx(move |s: &mut State, tx| action(s, tx));
    }
    button.child(icon(glyph, metrics.px(14.0)).color(if enabled {
        palette.text_secondary
    } else {
        palette.text_tertiary.alpha(0.47)
    }))
}

fn primary_button(
    palette: &Palette,
    metrics: &Metrics,
    glyph: &'static Icon,
    label_text: &str,
    enabled: bool,
    action: impl Fn(&mut State, &mut rune::Tx) + 'static,
) -> El {
    let mut button = el()
        .key("panel-capture")
        .role("button")
        .label(label_text)
        .h(metrics.px(30.0))
        .px(metrics.px(11.0))
        .center_y()
        .gap(metrics.px(6.0))
        .radius(metrics.radius_md())
        .fill(if enabled {
            palette.accent
        } else {
            palette.surface
        })
        .hover_fill(if enabled {
            palette.accent_hover
        } else {
            palette.surface
        })
        .disabled(!enabled)
        .focusable(enabled);
    if enabled {
        button = button.on_press_tx(move |s: &mut State, tx| action(s, tx));
    }
    button
        .child(icon(glyph, metrics.px(15.0)).color(if enabled {
            palette.on_accent
        } else {
            palette.text_tertiary
        }))
        .child(text(label_text).font(label(12.0, 600.0)).color(if enabled {
            palette.on_accent
        } else {
            palette.text_tertiary
        }))
}

fn chip(
    palette: &Palette,
    metrics: &Metrics,
    glyph: &'static Icon,
    label_text: &str,
    tooltip: &str,
    active: bool,
    action: impl Fn(&mut State, &mut rune::Tx) + 'static,
) -> El {
    el().key(format!("panel-chip-{}", chip_slug(label_text)))
        .role("button")
        // El texto visible es corto; la etiqueta accesible y el tooltip llevan
        // la explicación completa (no solo el hover).
        .label(tooltip)
        .help(tooltip)
        .h(metrics.px(26.0))
        .px(metrics.px(8.0))
        .center_y()
        .gap(metrics.px(5.0))
        .radius(metrics.radius_sm())
        .fill(if active {
            palette.surface_active
        } else {
            palette.surface
        })
        .hover_fill(palette.surface_hover)
        .focusable(true)
        .on_press_tx(move |s: &mut State, tx| action(s, tx))
        .child(icon(glyph, metrics.px(13.0)).color(if active {
            palette.accent
        } else {
            palette.text_secondary
        }))
        .child(text(label_text).font(label(11.0, 500.0)).color(if active {
            palette.text
        } else {
            palette.text_secondary
        }))
}

fn badge(palette: &Palette, metrics: &Metrics, value: &str, accent: bool) -> El {
    el().h(metrics.px(18.0))
        .px(metrics.px(7.0))
        .center()
        .radius(metrics.px(9.0))
        .fill(if accent {
            palette.accent.alpha(0.14)
        } else {
            palette.surface
        })
        .child(text(value).font(label(10.0, 600.0)).color(if accent {
            palette.accent
        } else {
            palette.text_secondary
        }))
}

fn chip_slug(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Aviso de Impr Pant
// ---------------------------------------------------------------------------

/// Alto lógico que la banda de Impr Pant añade a la tarjeta: sus 34 puntos más
/// el hueco de 9 que la columna de la tarjeta pone entre hijos.
///
/// Medido en headless (572 de ancho, `Metrics::new(1.0)`, sin margen exterior):
/// sin banda el contenido acaba en y=163 y con banda en y=200. Sumar este valor
/// al alto base conserva la misma holgura inferior de la tarjeta para la altura
/// que la ventana usa de verdad (destino WIN-01: `PANEL_SIZE` = 176 pt,
/// `PANEL_SIZE_EXPANDED` = 208 pt):
///
/// | ventana base | con banda (`panel_height`) | holgura inferior |
/// |---|---|---|
/// | 176 (`PANEL_SIZE`) | 213 | 1 → 1 |
/// | 208 (`PANEL_SIZE_EXPANDED`) | 245 | la misma que sin banda |
///
/// Sin redimensionar a `panel_height` la banda se recorta 24 puntos por abajo
/// en la base de 176 (el contenido acaba en 200), así que `ui.rs` debe llamar a
/// `panel_height` antes de mostrarla. Las pruebas de geometría montan a 176 sin
/// banda y a 213 con ella.
// La vista no lo necesita; lo consume `ui.rs` al dimensionar la ventana.
pub const NOTICE_EXTRA_HEIGHT: f32 = 37.0;

/// Geometría vertical compartida por la vista y el filtro de armado del teclado.
///
/// Un solo sitio para los números: la tarjeta, la cabecera y el observador de
/// `panel-root` (que decide si un clic arma el teclado) usan estas mismas
/// constantes, así que la zona de no armado es exactamente la cabecera. No hay
/// margen exterior: la raíz y la tarjeta empiezan en (0, 0).
const CARD_PAD: f32 = 12.0;
const HEADER_HEIGHT: f32 = 26.0;

/// Alto lógico de la banda (sin el hueco de la columna).
const NOTICE_HEIGHT: f32 = 30.0;

/// Claves de i18n de la banda. Se leen con [`i18n::try_tr`], que devuelve
/// `None` si la clave no está en el catálogo: mientras `src/i18n.rs` no las
/// añada, la banda usa el texto español de respaldo y nunca pinta la clave.
const KEY_FIX: &str = "panel.printscreen.fix";
const KEY_FIX_HELP: &str = "panel.printscreen.fix_help";
const KEY_WHY: &str = "panel.printscreen.why";
const KEY_POLICY: &str = "panel.printscreen.policy";
const KEY_THUMB_SELECT: &str = "panel.thumb.select";
const KEY_THUMB_DESELECT: &str = "panel.thumb.deselect";
const KEY_MORE: &str = "panel.more";

// Tooltips de los controles que no se explican con su etiqueta. Se usan como
// texto visible de ayuda y como etiqueta accesible (nunca solo en hover).
const KEY_DRAG_HELP: &str = "panel.drag_help";
const KEY_MODES_HELP: &str = "panel.modes_help";
const KEY_COMBINE_HELP: &str = "panel.combine_help";
const KEY_PIN_HELP: &str = "panel.pin_help";
const KEY_SAVE_HELP: &str = "panel.save_help";
const KEY_SESSION_START_HELP: &str = "panel.session_start_help";
const KEY_SESSION_FINISH_HELP: &str = "panel.session_finish_help";
const KEY_MODE_REGION_HELP: &str = "panel.mode.region_help";
const KEY_MODE_WINDOW_HELP: &str = "panel.mode.window_help";
const KEY_MODE_MONITOR_HELP: &str = "panel.mode.monitor_help";
const KEY_MODE_PRIMARY_HELP: &str = "panel.mode.primary_help";
const KEY_MODE_DESKTOP_HELP: &str = "panel.mode.desktop_help";
const KEY_LAYOUT_VERTICAL_HELP: &str = "panel.layout.vertical_help";
const KEY_LAYOUT_HORIZONTAL_HELP: &str = "panel.layout.horizontal_help";
const KEY_LAYOUT_GRID_HELP: &str = "panel.layout.grid_help";

/// Texto de `key` en `lang`, o `fallback` (español) si el catálogo aún no la
/// tiene.
fn tr_or(lang: crate::preferences::Language, key: &str, fallback: &'static str) -> &'static str {
    i18n::try_tr(lang, key).unwrap_or(fallback)
}

/// Texto de `key` con el marcador `{name}` sustituido por `value`, o
/// `fallback` (español) si el catálogo aún no tiene la clave.
///
/// Misma regla que [`tr_or`]: la clave ausente nunca se pinta; se usa el texto
/// de respaldo mientras otro worker la añade a `src/i18n.rs`.
fn trf_or(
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

/// Datos ya resueltos que la banda necesita, tomados del estado del panel.
///
/// No es estado nuevo: en `view` se construye desde
/// `State::printscreen_needs_fix`, `State::printscreen_status_label`,
/// `State::printscreen_notice` y `State::printscreen_policy_blocked`. Se pasa a
/// [`panel`] como `Option` para que las pruebas puedan renderizar el panel con y
/// sin aviso sin tocar el registro de Windows.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PrintScreenNotice {
    /// Etiqueta corta del ajuste (`printscreen_status_label`).
    status: String,
    /// Explicación larga del último intento (`printscreen_notice`), si la hay.
    notice: String,
    /// La política de equipo impide interceptar la tecla: el cambio de usuario no
    /// serviría y el botón de arreglo se deshabilita.
    blocked: bool,
    /// El botón de arreglo se puede pulsar (no ocupado y no bloqueado).
    fix_enabled: bool,
}

impl PrintScreenNotice {
    /// `None` cuando el estado no pide aviso (ajuste ya disponible o sin
    /// consultar): el panel no dibuja la banda.
    fn from_state(s: &State) -> Option<Self> {
        if !s.printscreen_needs_fix() {
            return None;
        }
        let blocked = s.printscreen_policy_blocked();
        Some(Self {
            status: s.printscreen_status_label(),
            notice: s.printscreen_notice().to_string(),
            blocked,
            fix_enabled: !blocked && !s.busy,
        })
    }
}

/// Banda compacta translúcida con el aviso de Impr Pant.
///
/// Ocupa una fila propia de la tarjeta: icono, texto truncado, botón de un clic
/// y enlace a Ajustes. Solo los dos botones capturan pulsaciones; el fondo de la
/// banda no tiene acción ni arrastre, y nada de ella se superpone a la cabecera.
fn printscreen_band(
    palette: &Palette,
    metrics: &Metrics,
    lang: crate::preferences::Language,
    notice: &PrintScreenNotice,
) -> El {
    let fix_label = tr_or(lang, KEY_FIX, "Arreglar Impr Pant");
    let fix_help = tr_or(
        lang,
        KEY_FIX_HELP,
        "Pide confirmación y cambia solo tu ajuste de Impr Pant; se puede revertir desde Ajustes.",
    );
    let why_label = tr_or(lang, KEY_WHY, "Por qué");
    let policy_hint = tr_or(
        lang,
        KEY_POLICY,
        "Windows lo retiene por una política del equipo.",
    );

    // Con política de equipo la explicación útil es esa, no el estado: el texto
    // visible lleva lo accionable (el resto queda en el tooltip).
    let line = if notice.blocked {
        policy_hint.to_string()
    } else {
        notice.status.clone()
    };
    let detail = if notice.notice.is_empty() {
        if notice.blocked {
            format!("{} · {}", notice.status, policy_hint)
        } else {
            line.clone()
        }
    } else {
        notice.notice.clone()
    };

    let mut fix = el()
        .key("panel-printscreen-fix")
        .role("button")
        .label(fix_label)
        .help(if notice.blocked {
            policy_hint
        } else {
            fix_help
        })
        .h(metrics.px(24.0))
        .px(metrics.px(8.0))
        .center()
        .radius(metrics.px(10.0))
        .fill(if notice.fix_enabled {
            palette.accent
        } else {
            palette.surface_active
        })
        .hover_fill(if notice.fix_enabled {
            palette.accent_hover
        } else {
            palette.surface_active
        })
        .disabled(!notice.fix_enabled)
        .focusable(notice.fix_enabled);
    if notice.fix_enabled {
        // Ruta de confirmación existente en `ui.rs`: diálogo, respaldo y
        // re-registro. Este módulo no escribe el registro.
        fix = fix.on_press_tx(|s: &mut State, _| s.use_capturador_for_printscreen());
    }
    fix = fix.child(
        text(fix_label)
            .font(label(10.0, 600.0))
            .color(if notice.fix_enabled {
                palette.on_accent
            } else {
                palette.text_tertiary
            }),
    );

    row()
        .key("panel-printscreen-notice")
        .w_full()
        .h(metrics.px(NOTICE_HEIGHT))
        .px(metrics.px(8.0))
        .center_y()
        .gap(metrics.px(6.0))
        .radius(metrics.radius_md())
        .fill(mix(palette.surface, palette.accent, 0.10))
        .border(metrics.px(1.0), mix(palette.border, palette.accent, 0.35))
        .role("group")
        .label(line.clone())
        .help(detail)
        .child(icon(&icons::WARNING, metrics.px(13.0)).color(palette.accent))
        .child(
            text(line)
                .key("panel-printscreen-status")
                .font(label(11.0, 500.0))
                .color(palette.text)
                .grow(1.0)
                .truncate(),
        )
        .child(fix)
        .child(
            el().key("panel-printscreen-why")
                .role("button")
                .label(why_label)
                .help(tr_or(
                    lang,
                    KEY_WHY,
                    "Abre Ajustes para ver por qué Impr Pant abre Recortes.",
                ))
                .h(metrics.px(24.0))
                .px(metrics.px(5.0))
                .center()
                .radius(metrics.px(6.0))
                .hover_fill(palette.surface_hover)
                .focusable(true)
                .on_press_tx(|s: &mut State, _| s.open_settings())
                .child(
                    text(why_label)
                        .font(label(10.0, 500.0))
                        .color(palette.text_secondary),
                ),
        )
}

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

fn thumbnail(
    palette: &Palette,
    metrics: &Metrics,
    lang: crate::preferences::Language,
    image: Option<rune::Image>,
    id: u64,
    selected: bool,
    name: &str,
) -> El {
    let width = metrics.px(96.0);
    let height = metrics.px(60.0);
    let mut card = el()
        .key(format!("panel-thumb-{id}"))
        .role("button")
        .label(if selected {
            trf_or(
                lang,
                KEY_THUMB_DESELECT,
                "Quitar {name} de la selección",
                "name",
                name,
            )
        } else {
            trf_or(lang, KEY_THUMB_SELECT, "Seleccionar {name}", "name", name)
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
        .on_press_tx(move |s: &mut State, _tx| s.toggle_panel_selection(id));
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

fn empty_strip(palette: &Palette, metrics: &Metrics, lang: crate::preferences::Language) -> El {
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
    let selected = s.panel_selected_count();

    // Cabecera: marca + contadores + acciones de ventana.
    let mut header = row()
        .key("panel-header")
        .w_full()
        .h(metrics.px(HEADER_HEIGHT))
        .center_y()
        .gap(metrics.px(7.0))
        .child(
            el().size(metrics.px(16.0), metrics.px(16.0))
                .center()
                .radius(metrics.px(4.0))
                .fill(palette.accent)
                .child(icon(&icons::CAMERA, metrics.px(10.0)).color(palette.on_accent)),
        )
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
        .child(badge(
            &palette,
            &metrics,
            &i18n::capture_count(lang, count as u32),
            false,
        ));
    if s.batch.in_session() {
        header = header.child(badge(
            &palette,
            &metrics,
            i18n::tr(lang, "panel.session"),
            true,
        ));
    }
    header = header
        .child(el().grow(1.0))
        .child(icon_button(
            &palette,
            &metrics,
            &icons::MONITOR,
            tr_or(
                lang,
                KEY_MODES_HELP,
                "Modos de captura: elige qué recuadro capturar.",
            ),
            idle,
            |s, tx| s.toggle_panel_secondary(crate::ui::PanelSecondary::Modes, tx),
        ))
        .child(icon_button(
            &palette,
            &metrics,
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
            &palette,
            &metrics,
            &icons::SETTINGS,
            i18n::tr(lang, "action.open_settings"),
            true,
            |s, _| s.open_settings(),
        ))
        .child(
            icon_button(
                &palette,
                &metrics,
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
    // cabecera (zona de arrastre y X) y la fila secundaria; nunca las solapa.
    if let Some(notice) = notice.as_ref() {
        card = card.child(printscreen_band(&palette, &metrics, lang, notice));
    }

    // Fila secundaria: modos o combinación, nunca dominante.
    match s.panel_secondary() {
        Some(crate::ui::PanelSecondary::Modes) => {
            card = card.child(
                row()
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
                    )),
            );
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
        for entry in s.batch.entries().take(5) {
            strip = strip.child(thumbnail(
                &palette,
                &metrics,
                lang,
                s.thumb_image(entry.id),
                entry.id,
                s.panel_is_selected(entry.id),
                &entry.path.file_name().unwrap_or_default().to_string_lossy(),
            ));
        }
        if count > 5 {
            let extra = count - 5;
            strip = strip.child(
                el().key("panel-more")
                    .size(metrics.px(42.0), metrics.px(60.0))
                    .center()
                    .radius(metrics.radius_md())
                    .fill(palette.surface)
                    // El "+N" visible es solo el número: la etiqueta accesible
                    // dice qué cuenta, en el idioma del panel.
                    .role("text")
                    .label(trf_or(
                        lang,
                        KEY_MORE,
                        "{n} capturas más",
                        "n",
                        &extra.to_string(),
                    ))
                    .child(
                        text(format!("+{extra}"))
                            .font(label(11.5, 600.0))
                            .color(palette.text_secondary),
                    ),
            );
        }
    }
    card = card.child(strip);

    // Barra inferior: acción primaria + iconos + estado.
    let mut actions = row()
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
        .child(el().grow(1.0))
        .child(icon_button(
            &palette,
            &metrics,
            &icons::COPY,
            i18n::tr(lang, "action.recopy"),
            count > 0 && idle,
            |s, _| s.copy(),
        ))
        .child(icon_button(
            &palette,
            &metrics,
            &icons::SAVE,
            tr_or(lang, KEY_SAVE_HELP, "Guardar todo el lote en archivos."),
            count > 0 && idle,
            |s, tx| s.save(tx),
        ))
        .child(icon_button(
            &palette,
            &metrics,
            &icons::PIN,
            tr_or(
                lang,
                KEY_PIN_HELP,
                "Fijar la última captura en una ventana aparte.",
            ),
            count > 0 && idle,
            |s, _| s.pin_last(),
        ));
    actions = actions
        .child(icon_button(
            &palette,
            &metrics,
            &icons::HISTORY,
            i18n::tr(lang, "history.title"),
            idle,
            |s, _| {
                s.refresh_history();
                s.open_settings();
            },
        ))
        .child(icon_button(
            &palette,
            &metrics,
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
        .child(icon_button(
            &palette,
            &metrics,
            &icons::TRASH,
            i18n::tr(lang, "action.clear_batch"),
            count > 0 && idle,
            |s, _| s.clear(),
        ));
    card = card.child(actions);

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

    if selected > 0 {
        // Selection is already visible on the cards; the status line keeps the
        // panel height compact instead of adding a second line.
        let _ = selected;
    }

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
mod tests {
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

    #[test]
    fn root_primary_press_arms_without_swallowing_child_actions() {
        // El observador pasivo de `panel-root` corre en el mismo press que la
        // miniatura: si consumiera el clic, la selección no cambiaría.
        let state = populated();
        let ids = state
            .batch
            .entries()
            .map(|capture| capture.id)
            .collect::<Vec<_>>();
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
        let (x, y) = runtime
            .find(&format!("panel-thumb-{}", ids[0]))
            .expect("sin miniatura");
        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        runtime.frame(0.0);
        assert!(
            runtime.state.panel_is_selected(ids[0]),
            "el clic no llegó a la miniatura"
        );
        assert_eq!(runtime.state.panel_selected_count(), 1);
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
            populated(),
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

        // Miniaturas: sí arma, y la acción de selección sigue llegando.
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
        assert!(runtime.state.panel_is_selected(id));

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
        let label = more.label.expect("el +N no tiene etiqueta accesible");
        assert!(
            label.contains('2'),
            "la etiqueta no cuenta las 2 ocultas: {label:?}"
        );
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
            if crate::i18n::try_tr(lang, KEY_THUMB_SELECT).is_some() {
                assert_eq!(
                    label,
                    crate::i18n::trf(lang, KEY_THUMB_SELECT, &[("name", &name)]),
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
        assert_eq!(KEY_THUMB_SELECT, "panel.thumb.select");
        assert_eq!(KEY_THUMB_DESELECT, "panel.thumb.deselect");
        assert_eq!(KEY_MORE, "panel.more");
    }
}
