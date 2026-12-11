//! Hints ICCCM/EWMH del panel: no activación, foco y estado.
//!
//! Equivalente X11 de lo que el backend Win32 hace con WS_EX_NOACTIVATE y
//! SetForegroundWindow: WM_HINTS.input decide si el gestor de ventanas puede
//! dar el foco, y _NET_ACTIVE_WINDOW es la petición EWMH de activación. Todo es
//! best effort: cada gestor de ventanas (GNOME, KDE, XFCE...) puede ignorar
//! hints tardíos; si lo hace, la política de la app reintenta en el siguiente
//! clic y el atajo de teclado sigue disponible.
//!
//! Pendiente de compilar en un Linux real: se escribió contra las firmas de
//! x11rb 0.13.2.

use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt as _, EventMask, InputFocus};

use super::connection;

/// Indicación de origen de EWMH: 1 = aplicación normal.
const SOURCE_APPLICATION: u32 = 1;
/// _NET_WM_STATE: añadir la propiedad.
const NET_WM_STATE_ADD: u32 = 1;
/// _NET_WM_STATE: quitar la propiedad.
const NET_WM_STATE_REMOVE: u32 = 0;

/// Fija el hint ICCCM WM_HINTS.input.
///
/// Si la propiedad no existe o no se puede interpretar se parte de hints
/// vacíos: es un hint, no una razón para abortar la activación.
pub(crate) fn set_input_hint(window: u32, input: bool) -> Result<(), String> {
    connection::with_connection(|conn| {
        // El cookie de WM_HINTS ya devuelve los hints interpretados; una
        // propiedad ausente o ilegible se trata como hints vacíos.
        let mut hints = x11rb::properties::WmHints::get(&conn.connection, window)?
            .reply()
            .ok()
            .flatten()
            .unwrap_or_default();
        hints.input = Some(input);
        hints.set(&conn.connection, window)?.check()?;
        Ok(())
    })
}

/// Pide añadir o quitar _NET_WM_STATE_SKIP_TASKBAR y _NET_WM_STATE_ABOVE.
fn set_panel_state(window: u32, on: bool) -> Result<(), String> {
    connection::with_connection(|conn| {
        let net_wm_state = conn
            .connection
            .intern_atom(false, b"_NET_WM_STATE")?
            .reply()?
            .atom;
        let skip_taskbar = conn
            .connection
            .intern_atom(false, b"_NET_WM_STATE_SKIP_TASKBAR")?
            .reply()?
            .atom;
        let above = conn
            .connection
            .intern_atom(false, b"_NET_WM_STATE_ABOVE")?
            .reply()?
            .atom;
        if net_wm_state == 0 {
            return Ok(());
        }
        let action = if on {
            NET_WM_STATE_ADD
        } else {
            NET_WM_STATE_REMOVE
        };
        let event = ClientMessageEvent::new(
            32,
            window,
            net_wm_state,
            [action, skip_taskbar, above, SOURCE_APPLICATION, 0],
        );
        conn.connection
            .send_event(
                false,
                conn.root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                event,
            )?
            .check()?;
        Ok(())
    })
}

/// Activa o desactiva el modo no-activable del panel.
pub(crate) fn set_no_activate(window: u32, no_activate: bool) -> Result<(), String> {
    set_input_hint(window, !no_activate)?;
    set_panel_state(window, no_activate)?;
    connection::sync()
}

/// Da el teclado al panel: input=true, petición EWMH y foco de entrada.
pub(crate) fn activate(window: u32) -> Result<(), String> {
    set_input_hint(window, true)?;
    connection::with_connection(|conn| {
        let net_active = conn
            .connection
            .intern_atom(false, b"_NET_ACTIVE_WINDOW")?
            .reply()?
            .atom;
        if net_active != 0 {
            // data.l[0] = origen, l[1] = timestamp (CurrentTime), l[2] = ventana
            // activa del peticionario (ninguna), l[3..5] = 0.
            let event =
                ClientMessageEvent::new(32, window, net_active, [SOURCE_APPLICATION, 0, 0, 0, 0]);
            conn.connection
                .send_event(
                    false,
                    conn.root,
                    EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                    event,
                )?
                .check()?;
        }
        conn.connection
            .set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME)?
            .check()?;
        // Round-trip: los errores del servidor llegan antes de devolver éxito.
        conn.connection.get_input_focus()?.reply()?;
        Ok(())
    })
}
