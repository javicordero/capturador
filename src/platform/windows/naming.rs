//! Hora local del sistema a partir de una fecha civil UTC.

use crate::platform::CivilTime;
use windows_sys::Win32::Foundation::SYSTEMTIME;

// `SystemTimeToTzSpecificLocalTime` lives in `Win32_System_Time`, a feature
// this crate does not enable in Cargo.toml; declaring the one function we
// need keeps the module self-contained (no new dependency and no reliance
// on features enabled by another crate in the graph).
#[link(name = "kernel32")]
unsafe extern "system" {
    #[link_name = "SystemTimeToTzSpecificLocalTime"]
    fn system_time_to_tz_specific_local_time(
        time_zone_information: *const core::ffi::c_void,
        universal_time: *const SYSTEMTIME,
        local_time: *mut SYSTEMTIME,
    ) -> i32;
}

fn system_time(time: CivilTime) -> SYSTEMTIME {
    SYSTEMTIME {
        wYear: time.year as u16,
        wMonth: time.month as u16,
        wDayOfWeek: 0, // Ignored on input by the Windows API.
        wDay: time.day as u16,
        wHour: time.hour as u16,
        wMinute: time.minute as u16,
        wSecond: time.second as u16,
        wMilliseconds: 0,
    }
}

/// Local civil time for `utc` in the current Windows time zone.
///
/// Windows applies the zone's rules (including daylight saving) to the
/// requested date; historical dates use the zone currently configured.
pub fn local_time(utc: CivilTime) -> Result<CivilTime, String> {
    if !(1601..=9999).contains(&utc.year) {
        return Err(
            "La fecha de la captura está fuera del rango que Windows puede convertir a hora local"
                .into(),
        );
    }
    let universal = system_time(utc);
    let mut local = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    // SAFETY: both pointers reference initialized `SYSTEMTIME` values for
    // the whole call, and a null time-zone pointer is documented to mean
    // "use the current local time zone". The return value is checked.
    let converted =
        unsafe { system_time_to_tz_specific_local_time(core::ptr::null(), &universal, &mut local) };
    if converted == 0 {
        return Err(
            "No se pudo convertir la fecha de la captura a la hora local de Windows".into(),
        );
    }
    Ok(CivilTime {
        year: i64::from(local.wYear),
        month: u32::from(local.wMonth),
        day: u32::from(local.wDay),
        hour: u32::from(local.wHour),
        minute: u32::from(local.wMinute),
        second: u32::from(local.wSecond),
    })
}
