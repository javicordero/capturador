//! Puntero y foco del servidor X11.
//!
//! Pendiente de compilar en un Linux real: se escribió contra las firmas de
//! x11rb 0.13.2.

use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

use super::connection;

/// Posición global del puntero en coordenadas de la raíz.
///
/// None si el puntero no está en esta pantalla (servidor multi-pantalla), el
/// mismo caso que documenta Rune.
pub(crate) fn position() -> Result<Option<(i32, i32)>, String> {
    connection::with_connection(|conn| {
        let pointer = conn.connection.query_pointer(conn.root)?.reply()?;
        Ok(pointer
            .same_screen
            .then_some((i32::from(pointer.root_x), i32::from(pointer.root_y))))
    })
}

/// Ventana con el primer plano según EWMH; si el gestor de ventanas no
/// publica _NET_ACTIVE_WINDOW, la que tiene el foco de entrada.
pub(crate) fn active_window() -> Result<u32, String> {
    connection::with_connection(|conn| {
        let atom = conn
            .connection
            .intern_atom(false, b"_NET_ACTIVE_WINDOW")?
            .reply()?
            .atom;
        if atom != 0 {
            let reply = conn
                .connection
                .get_property(false, conn.root, atom, AtomEnum::WINDOW, 0, 1)?
                .reply()?;
            if let Some(active) = reply.value32().and_then(|mut values| values.next())
                && active != 0
            {
                return Ok(active);
            }
        }
        Ok(conn.connection.get_input_focus()?.reply()?.focus)
    })
}
