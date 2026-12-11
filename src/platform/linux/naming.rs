//! Hora local en Linux.
//!
//! Stub honesto de L1: L3 convierte la hora civil a epoch y usa
//! libc::localtime_r (libc ya está en Cargo.lock) sin crate de zonas horarias.
//! Devolver la hora UTC como si fuera local sería un éxito fingido, así que se
//! devuelve el error explícito.
//!
//! Pendiente de compilar en un Linux real.

use crate::platform::CivilTime;

/// La conversión a hora local todavía no está implementada.
pub fn local_time(_utc: CivilTime) -> Result<CivilTime, String> {
    Err("la hora local aún no está implementada en Linux".to_string())
}
