//! Hora local en Linux.
//!
//! `std` no trae base de zonas horarias: se convierte la fecha civil UTC a
//! epoch con el algoritmo de días desde 1970 (puro y probado con fechas
//! conocidas) y `libc::localtime_r` aplica la zona y el horario de verano
//! configurados en el sistema. `libc` ya está en Cargo.lock por Rune: no se
//! añade ningún crate de zonas horarias.
//!
//! Este módulo solo se compila en Linux (y sus tests solo corren allí).

use crate::platform::CivilTime;

/// Año bisiesto del calendario gregoriano.
fn is_leap_year(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// Días que tiene un mes, o 0 si el mes no existe.
fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Días desde 1970-01-01 de una fecha civil gregoriana.
///
/// Algoritmo de Howard Hinnant (`days_from_civil`): exacto también para años
/// anteriores a 1970 (el resultado es negativo) y sin tablas ni estado.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400; // [0, 399]
    let month_prime = i64::from(if month > 2 { month - 3 } else { month + 9 });
    let day_of_year = (153 * month_prime + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Segundos Unix de una fecha civil interpretada como UTC.
///
/// Valida mes, día real del mes y hora antes de convertir: una fecha
/// imposible (30 de febrero) se rechaza en vez de dejar que libc la
/// normalice a otro día.
fn civil_to_epoch(time: CivilTime) -> Result<i64, String> {
    if !(1..=12).contains(&time.month)
        || time.day == 0
        || time.day > days_in_month(time.year, time.month)
    {
        return Err("La fecha de la captura no es válida".to_string());
    }
    if time.hour > 23 || time.minute > 59 || time.second > 59 {
        return Err("La hora de la captura no es válida".to_string());
    }
    let days = days_from_civil(time.year, time.month, time.day);
    days.checked_mul(86_400)
        .and_then(|seconds| {
            seconds.checked_add(
                i64::from(time.hour) * 3_600 + i64::from(time.minute) * 60 + i64::from(time.second),
            )
        })
        .ok_or_else(|| "La fecha de la captura está fuera del rango de Linux".to_string())
}

/// Hora civil local de `utc` en la zona configurada del sistema.
///
/// Linux aplica las reglas de la zona (incluido el horario de verano) a la
/// fecha pedida; las fechas históricas usan la zona configurada hoy, igual
/// que el backend Windows.
pub fn local_time(utc: CivilTime) -> Result<CivilTime, String> {
    if !(1601..=9999).contains(&utc.year) {
        return Err(
            "La fecha de la captura está fuera del rango que Linux puede convertir a hora local"
                .to_string(),
        );
    }
    let epoch = civil_to_epoch(utc)?;
    let seconds: libc::time_t = epoch
        .try_into()
        .map_err(|_| "La fecha de la captura está fuera del rango de Linux".to_string())?;
    // SAFETY: `tm` es un valor propio inicializado a cero y `seconds` vive
    // durante la llamada; localtime_r escribe en `tm` y no retiene punteros.
    let mut local: libc::tm = unsafe { std::mem::zeroed() };
    let converted = unsafe { libc::localtime_r(&seconds, &mut local) };
    if converted.is_null() {
        return Err(
            "No se pudo convertir la fecha de la captura a la hora local de Linux".to_string(),
        );
    }
    Ok(CivilTime {
        year: i64::from(local.tm_year) + 1900,
        month: (local.tm_mon + 1) as u32,
        day: local.tm_mday as u32,
        hour: local.tm_hour as u32,
        minute: local.tm_min as u32,
        second: local.tm_sec as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPOCH: CivilTime = CivilTime {
        year: 1970,
        month: 1,
        day: 1,
        hour: 0,
        minute: 0,
        second: 0,
    };

    #[test]
    fn civil_epoch_matches_known_instants() {
        assert_eq!(civil_to_epoch(EPOCH).unwrap(), 0);
        assert_eq!(
            civil_to_epoch(CivilTime {
                year: 2000,
                month: 2,
                day: 29,
                hour: 0,
                minute: 0,
                second: 0,
            })
            .unwrap(),
            951_782_400
        );
        assert_eq!(
            civil_to_epoch(CivilTime {
                year: 2023,
                month: 11,
                day: 14,
                hour: 22,
                minute: 13,
                second: 20,
            })
            .unwrap(),
            1_700_000_000
        );
        // Un segundo antes del epoch es negativo, no cero.
        assert_eq!(
            civil_to_epoch(CivilTime {
                year: 1969,
                month: 12,
                day: 31,
                hour: 23,
                minute: 59,
                second: 59,
            })
            .unwrap(),
            -1
        );
    }

    #[test]
    fn impossible_dates_and_times_are_rejected() {
        for bad in [
            CivilTime { month: 0, ..EPOCH },
            CivilTime { month: 13, ..EPOCH },
            CivilTime { day: 0, ..EPOCH },
            CivilTime { day: 32, ..EPOCH },
            CivilTime {
                year: 2023,
                month: 2,
                day: 29,
                ..EPOCH
            },
            CivilTime { hour: 24, ..EPOCH },
            CivilTime {
                minute: 60,
                ..EPOCH
            },
            CivilTime {
                second: 60,
                ..EPOCH
            },
        ] {
            assert!(civil_to_epoch(bad).is_err(), "{bad:?}");
        }
        // El 29 de febrero de 2024 sí existe.
        assert!(
            civil_to_epoch(CivilTime {
                year: 2024,
                month: 2,
                day: 29,
                ..EPOCH
            })
            .is_ok()
        );
    }

    #[test]
    fn local_time_applies_the_system_zone_without_touching_seconds() {
        // La zona solo desplaza minutos completos (o fracciones de hora), así
        // que los segundos se conservan; el día puede moverse uno.
        let local = local_time(CivilTime {
            second: 20,
            ..CivilTime {
                year: 2023,
                month: 11,
                day: 14,
                hour: 22,
                minute: 13,
                second: 20,
            }
        })
        .unwrap();
        assert_eq!(local.second, 20);
        assert!(local.hour < 24 && local.minute < 60);
        assert!(local.month >= 1 && local.month <= 12);
        assert!(local.day >= 1 && local.day <= 31);
    }

    #[test]
    fn out_of_range_years_are_rejected() {
        assert!(
            local_time(CivilTime {
                year: 1600,
                ..EPOCH
            })
            .is_err()
        );
        assert!(
            local_time(CivilTime {
                year: 10_000,
                ..EPOCH
            })
            .is_err()
        );
        assert!(local_time(EPOCH).is_ok());
    }
}
