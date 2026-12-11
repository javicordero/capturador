//! Backend Win32 de la captura.
//!
//! Cada archivo agrupa una responsabilidad; este módulo reexporta lo que la
//! fachada `capture` necesita.

pub(crate) mod gdi;

pub(crate) use gdi::*;
