//! Backend Win32 de la fachada `platform`.
//!
//! Cada archivo agrupa una responsabilidad y este módulo reexporta solo la
//! superficie pública que consume `platform::mod`.

mod clipboard;
mod dpi;
mod frame;
mod lifecycle;
mod panel;
mod shell;
mod sound;
mod theme;
mod window;

pub use clipboard::*;
pub use dpi::*;
pub use frame::*;
pub use lifecycle::*;
pub use panel::*;
pub use shell::*;
pub use sound::*;
pub use theme::*;
pub use window::*;
