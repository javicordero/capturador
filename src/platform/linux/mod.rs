//! Backend Linux de la fachada platform.
//!
//! X11 primero: la elección X11/Wayland es de ejecución
//! (crate::platform::session), no una feature de Cargo. Cada módulo agrupa una
//! responsabilidad y los que aún no tienen implementación (L2-L8) son stubs
//! honestos: Err o no-op documentado, nunca un éxito fingido.
//!
//! IMPORTANTE: este backend no se ha compilado en un Linux real desde el
//! equipo de desarrollo (Windows). Se escribió contra las firmas verificadas de
//! Rune a32440d y x11rb 0.13.2, y queda pendiente de cargo check y cargo test
//! en Ubuntu antes de darlo por bueno.

// El binario todavía no consume el backend Linux (L6 des-gatea la UI): sin
// este permiso cada función pública quedaría marcada como muerta. Se retira al
// conectarlo a main.
#![allow(dead_code)]

mod capabilities;
mod clipboard;
mod desktop;
mod diagnostics;
mod dpi;
mod folder;
mod frame;
mod hotkeys;
mod input;
mod kde_shortcuts;
mod lifecycle;
mod locale;
mod naming;
mod panel;
mod registry;
mod remote_desktop;
mod shell;
mod sound;
mod theme;
mod window;

pub(crate) mod x11;

pub use capabilities::*;
pub use clipboard::*;
pub use desktop::*;
pub use dpi::*;
pub use folder::*;
pub use frame::*;
pub use hotkeys::*;
pub use input::*;
pub(crate) use kde_shortcuts::{
    KdeShortcutOutcome, KdeShortcutRequest, KdeShortcutState, is_kde_session, reinforce_shortcuts,
};
pub use lifecycle::*;
pub use locale::*;
pub use naming::*;
pub use panel::*;
pub use registry::*;
pub use remote_desktop::ScrollInjector;
pub use shell::*;
pub use sound::*;
pub use theme::*;
pub use window::*;
