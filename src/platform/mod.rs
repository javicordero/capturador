//! Fachada de plataforma del sistema operativo.
//!
//! Este módulo decide qué backend se compila y reexporta la API que consume el
//! resto del programa. Los `cfg` de sistema operativo viven **solo** aquí:
//!
//! - [`api`]: contrato compartido (hoy, geometría pura y documentación).
//! - [`geometry`]: matemática de DPI, tamaño de cliente y región redondeada.
//! - [`session`]: detección pura X11/Wayland desde el entorno.
//! - [`paths`]: resolución pura de las rutas base XDG.
//! - `windows`: backend Win32 real, repartido por responsabilidad.
//! - `linux`: backend Linux (X11 primero, Wayland después), repartido igual.
//! - `mock`: backend mínimo para pruebas y hosts sin backend propio.
//!
//! La API conserva los mismos nombres que tenía `platform.rs` para que los
//! llamadores no cambien en esta fase.

// En un host no Windows la fachada todavía no tiene llamadores en el binario:
// el backend `mock` se compila y se prueba, pero cada reexport quedaría sin
// uso. El aviso se silencia aquí y se retirará al migrar los servicios en F2.
#![cfg_attr(not(windows), allow(unused_imports))]

mod api;
mod geometry;
mod paths;
pub(crate) mod session;

pub(crate) fn wayland_session() -> bool {
    cfg!(target_os = "linux") && session::current().is_wayland()
}

pub(crate) mod capture;

pub use api::*;
pub(crate) use paths::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

// El mock es el backend de reserva y el doble de las
// pruebas; en Linux no se reexporta porque el backend real ocupa su lugar.
#[cfg(any(test, all(not(windows), not(target_os = "linux"))))]
mod mock;
#[cfg(all(not(windows), not(target_os = "linux")))]
pub use mock::*;

// Fuente del SO forzada por las pruebas: permite que el valor de plataforma
// discrepe del `fallback` que pasa Rune y demostrar cuál manda, sin leer el
// registro ni el entorno reales.
#[cfg(test)]
std::thread_local! {
    static FORCED_SYSTEM_DARK: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
}

/// Fija el valor que devolverá `system_theme_dark` durante una prueba.
#[cfg(test)]
pub(crate) fn force_system_theme_dark(value: Option<bool>) {
    FORCED_SYSTEM_DARK.with(|cell| cell.set(value));
}

/// Valor forzado, si la prueba fijó uno.
#[cfg(test)]
pub(crate) fn forced_system_theme_dark() -> Option<bool> {
    FORCED_SYSTEM_DARK.with(std::cell::Cell::get)
}

// El motor de visibilidad de captura es portable (`api`), pero cada host
// necesita el suyo: este alias explícito sombrea los glob y deja una sola
// respuesta para `platform::CaptureVisibility`.
#[cfg(windows)]
pub type CaptureVisibility = api::CaptureVisibility<windows::WindowsCaptureHost>;
#[cfg(target_os = "linux")]
pub type CaptureVisibility = api::CaptureVisibility<linux::LinuxCaptureHost>;
#[cfg(all(not(windows), not(target_os = "linux")))]
pub type CaptureVisibility = api::CaptureVisibility<mock::MockCaptureHost>;

#[cfg(test)]
mod contract_tests;
