//! Backend Win32 de la captura.
//!
//! Cada archivo agrupa una responsabilidad; este módulo reexporta lo que la
//! fachada `capture` necesita.

pub(crate) mod auto_scroll;
pub(crate) mod gdi;
pub(crate) mod hdr;
pub(crate) mod jxr;
pub(crate) mod live;
pub(crate) mod modes;
pub(crate) mod overlay;
pub(crate) mod picker;

pub(crate) use gdi::*;
pub use live::live_capture;
pub use modes::capture;
pub use overlay::{diag_mark_external, select_region};
