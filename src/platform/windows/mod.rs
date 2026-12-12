//! Backend Win32 de la fachada `platform`.
//!
//! Cada archivo agrupa una responsabilidad y este módulo reexporta solo la
//! superficie pública que consume `platform::mod`.

mod capabilities;
mod clipboard;
mod diagnostics;
mod dpi;
mod folder;
mod frame;
mod hotkeys;
mod input;
mod lifecycle;
mod locale;
mod naming;
mod panel;
mod registry;
mod shell;
mod sound;
mod theme;
mod window;

// La UI aún no consulta capacidades: el reexport completa la superficie de la
// fachada y lo referencia la prueba de contrato.
#[allow(unused_imports)]
pub use capabilities::*;
pub use clipboard::*;
pub use diagnostics::*;
pub use dpi::*;
// El selector de carpetas todavía solo se compila en pruebas; la unidad
// lógica se expone igual para el futuro binario multiplataforma.
#[cfg_attr(not(test), allow(unused_imports))]
pub use folder::*;
pub use frame::*;
pub use hotkeys::*;
pub use input::*;
pub use lifecycle::*;
pub use locale::*;
pub use naming::*;
pub use panel::*;
pub use registry::*;
pub use shell::*;
pub use sound::*;
// El tema del SO lo resuelve Rune para el contenido (`Cx::system_dark`, que
// incluye el override `--theme`); esta lectura directa se conserva como
// superficie del backend y la referencia la prueba de contrato. No debe usarse
// para decidir la paleta del contenido: descartaría el override de Rune.
#[allow(unused_imports)]
pub use theme::*;
pub use window::*;
