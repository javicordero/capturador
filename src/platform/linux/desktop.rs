//! Integración con el escritorio Linux.
//!
//! Rune cubre el arranque al inicio con un fichero XDG autostart
//! (`rune::login_item_status` / `rune::set_login_item`) y el tema con
//! `ColorScheme`. Aquí solo se envuelve lo primero para que `startup.rs` no
//! dependa del registro `Run` de Windows; no se crea ningún `.desktop` a mano.
//!
//! `platform/linux/mod.rs` aún no reexporta este módulo: cuando `startup`
//! conecte con él habrá que añadir `pub use desktop::*;` allí.
//!
//! Este módulo solo se compila en Linux.

/// Estado del arranque al iniciar sesión según XDG autostart.
pub fn login_item_status() -> rune::LoginItemStatus {
    rune::login_item_status()
}

/// Activa o desactiva el arranque al iniciar sesión (XDG autostart).
///
/// Bloquea mientras toca el disco: llamar fuera del hilo de UI.
pub fn set_login_item(enabled: bool) -> Result<rune::LoginItemStatus, rune::LoginItemError> {
    rune::set_login_item(enabled)
}

/// Abre la configuración de aplicaciones de inicio.
///
/// Rune no tiene panel equivalente en Linux (`open_settings` devuelve
/// Unsupported): se propaga el error en vez de abrir otra cosa.
pub fn open_login_item_settings() -> Result<(), rune::LoginItemError> {
    rune::login_item::open_settings()
}
