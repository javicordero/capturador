//! Fachada de plataforma del sistema operativo.
//!
//! Este módulo decide qué backend se compila y reexporta la API que consume el
//! resto del programa. Los `cfg` de sistema operativo viven **solo** aquí:
//!
//! - [`api`]: contrato compartido (hoy, geometría pura y documentación).
//! - [`geometry`]: matemática de DPI, tamaño de cliente y región redondeada.
//! - `windows`: backend Win32 real, repartido por responsabilidad.
//! - `mock`: backend mínimo para pruebas y hosts no Windows.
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
mod session;

pub(crate) mod capture;

pub use api::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(any(test, not(windows)))]
mod mock;
#[cfg(not(windows))]
pub use mock::*;

// El motor de visibilidad de captura es portable (`api`), pero cada host
// necesita el suyo: este alias explícito sombrea los glob y deja una sola
// respuesta para `platform::CaptureVisibility`.
#[cfg(windows)]
pub type CaptureVisibility = api::CaptureVisibility<windows::WindowsCaptureHost>;
#[cfg(not(windows))]
pub type CaptureVisibility = api::CaptureVisibility<mock::MockCaptureHost>;

#[cfg(test)]
mod contract_tests;
