//! Conexión X11 perezosa compartida por el backend Linux.
//!
//! No es la conexión de winit/Rune: el backend abre la suya para consultas y
//! hints (puntero, foco, WM_HINTS, Shape) y la reutiliza entre llamadas. Se
//! abre en la primera operación y se descarta si el transporte falla, para
//! que la siguiente reconecte.
//!
//! Pendiente de compilar en un Linux real: se escribió contra las firmas de
//! x11rb 0.13.2.

use std::sync::Mutex;

use x11rb::{
    connection::Connection as _, errors::ReplyError, protocol::xproto::ConnectionExt as _,
    rust_connection::RustConnection,
};

/// Conexión propia al servidor X11 y la pantalla por defecto.
pub(crate) struct SharedConnection {
    pub(crate) connection: RustConnection,
    pub(crate) root: u32,
}

impl SharedConnection {
    fn connect() -> Option<Self> {
        let (connection, screen) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots.get(screen)?.root;
        Some(Self { connection, root })
    }
}

static SHARED: Mutex<Option<SharedConnection>> = Mutex::new(None);

/// Ejecuta run sobre la conexión compartida.
///
/// La conexión se abre en la primera llamada. Un error de transporte la
/// descarta para que la siguiente operación reconecte; un error de protocolo
/// (petición rechazada) mantiene la conexión. No anidar llamadas que también
/// tomen la conexión: el mutex no es reentrante.
pub(crate) fn with_connection<T>(
    run: impl FnOnce(&SharedConnection) -> Result<T, ReplyError>,
) -> Result<T, String> {
    let mut slot = SHARED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if slot.is_none() {
        *slot = SharedConnection::connect();
    }
    let Some(connection) = slot.as_ref() else {
        return Err("No se pudo conectar con el servidor X11.".to_string());
    };
    let result = run(connection);
    match result {
        Ok(value) => Ok(value),
        Err(ReplyError::ConnectionError(error)) => {
            *slot = None;
            Err(format!("La conexión con el servidor X11 falló: {error}"))
        }
        Err(error) => Err(format!("X11 rechazó la operación: {error}")),
    }
}

/// Confirma con el servidor que procesó todo lo enviado (round-trip).
pub(crate) fn sync() -> Result<(), String> {
    with_connection(|conn| {
        conn.connection.get_input_focus()?.reply()?;
        Ok(())
    })
}
