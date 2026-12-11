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

mod api;
mod geometry;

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
