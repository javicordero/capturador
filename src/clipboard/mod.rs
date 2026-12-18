//! Publicación al portapapeles desde el worker, con la serialización de cada SO.
//!
//! La API es portable (`sequence`, `publish`, `publish_paths`) y cada backend
//! materializa los bloques que entiende su fachada de plataforma:
//!
//! - Windows (`windows`): conserva la semántica `CF_*` intacta (`CF_HDROP`,
//!   `CF_DIB`/`CF_DIBV5`, `CF_UNICODETEXT` y los formatos registrados).
//! - Linux (`linux`): publica MIME (`text/uri-list`, `image/png`,
//!   `text/plain;charset=utf-8`); copiar ruta publica solo
//!   `text/plain;charset=utf-8`. Los formatos DIB de Windows no se envían.
//! - Otros hosts (`unsupported`): devuelve un error explícito;
//!   nunca finge que copió.
//!
//! La propiedad del bloque y el dueño nativo viven en `platform`; este módulo
//! solo serializa los bytes.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(all(not(windows), not(target_os = "linux")))]
mod unsupported;
#[cfg(all(not(windows), not(target_os = "linux")))]
pub use unsupported::*;
