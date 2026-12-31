//! Banda de aviso de Impr Pant.
//!
//! Datos ya resueltos del estado ([`PrintScreenNotice`]), geometría propia de
//! la banda y el constructor de la fila. No lee ni escribe el registro: los
//! botones llaman a las rutas ya existentes de `State`.

use crate::{
    icons,
    panel_theme::{Metrics, Palette, mix},
    ui::State,
};
use rune::{El, el, icon, row, text};
use rune_settings::Tone;

use super::{
    texts::{KEY_FIX, KEY_FIX_HELP, KEY_POLICY, KEY_WHY, tr_or},
    widgets::label,
};

/// Alto lógico de la banda (sin el hueco de la columna).
pub(super) const NOTICE_HEIGHT: f32 = 30.0;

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

/// Datos ya resueltos que la banda necesita, tomados del estado del panel.
///
/// No es estado nuevo: en `view` se construye desde
/// `State::printscreen_needs_fix`, `State::printscreen_status_label`,
/// `State::printscreen_notice` y `State::printscreen_policy_blocked`. Se pasa a
/// [`panel`] como `Option` para que las pruebas puedan renderizar el panel con y
/// sin aviso sin tocar el registro de Windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PrintScreenNotice {
    /// Etiqueta corta del ajuste (`printscreen_status_label`).
    pub(super) status: String,
    /// Explicación larga del último intento (`printscreen_notice`), si la hay.
    pub(super) notice: String,
    /// La política de equipo impide interceptar la tecla: el cambio de usuario no
    /// serviría y el botón de arreglo se deshabilita.
    pub(super) blocked: bool,
    /// El botón de arreglo se puede pulsar (no ocupado y no bloqueado).
    pub(super) fix_enabled: bool,
}

impl PrintScreenNotice {
    /// `None` cuando el estado no pide aviso (ajuste ya disponible o sin
    /// consultar): el panel no dibuja la banda.
    pub(super) fn from_state(s: &State) -> Option<Self> {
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
pub(super) fn printscreen_band(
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

    // El acento del panel es de Capturar: aquí el arreglo va en `Soft` y el
    // enlace a Ajustes, que no cambia nada, en `Quiet` y delante.
    let button = |key: &'static str, title: &'static str, tone: Tone| {
        let colors = palette.look().tone(tone);
        el().key(key)
            .role("button")
            .label(title)
            .h(metrics.px(24.0))
            .px(metrics.px(8.0))
            .center()
            .radius(metrics.px(6.0))
            .fill(colors.fill)
            .press_on_return()
            .child(
                text(title)
                    .font(label(11.0, colors.weight))
                    // La banda ya está teñida: la tinta apagada de `Quiet` no
                    // llegaría a 4,5:1 encima.
                    .color(palette.text),
            )
    };
    let soft = palette.look().tone(Tone::Soft);
    let mut fix = button("panel-printscreen-fix", fix_label, Tone::Soft)
        .help(if notice.blocked {
            policy_hint
        } else {
            fix_help
        })
        .disabled(!notice.fix_enabled)
        .focusable(notice.fix_enabled);
    if notice.fix_enabled {
        // Ruta de confirmación existente en `ui.rs`: diálogo, respaldo y
        // re-registro. Este módulo no escribe el registro.
        fix = fix
            .hover_fill(soft.hover)
            .press_fill(soft.press)
            .on_press(|s: &mut State| s.use_capturador_for_printscreen());
    } else {
        fix = fix.opacity(0.45);
    }
    let quiet = palette.look().tone(Tone::Quiet);
    let why = button("panel-printscreen-why", why_label, Tone::Quiet)
        .help(tr_or(
            lang,
            KEY_WHY,
            "Abre Ajustes para ver por qué Impr Pant abre Recortes.",
        ))
        .hover_fill(quiet.hover)
        .press_fill(quiet.press)
        .focusable(true)
        .on_press(|s: &mut State| s.open_settings());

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
        .child(why)
        .child(fix)
}
