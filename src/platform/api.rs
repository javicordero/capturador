//! Contrato compartido de la fachada [`crate::platform`].
//!
//! Hoy los servicios del sistema operativo se exponen como funciones libres y
//! todos comparten el mismo tipo de error: [`String`] con un mensaje ya
//! redactado para el usuario. Todavía no hay un trait de capacidades: lo habrá
//! cuando se migre cada servicio (ventana, panel, tema, sonido, portapapeles…)
//! y tenga sentido que un mismo llamador elija backend. Mientras solo haya un
//! backend real por host, un trait con dos implementaciones que nunca se eligen
//! juntas añadiría ruido sin beneficio.
//!
//! La geometría pura se reexporta aquí porque forma parte del contrato común a
//! todos los backends: no depende de Win32 ni de Rune.

pub(crate) use super::geometry::*;

/// Resultado de un servicio de plataforma.
///
/// El backend devuelve el mensaje ya redactado para el usuario, de modo que el
/// llamador solo tenga que mostrarlo.
#[allow(dead_code)] // Todavía no hay servicios migrados que lo usen; evita inventar uno.
pub type PlatformResult<T> = Result<T, String>;
