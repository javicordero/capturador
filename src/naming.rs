#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API de nombres completa: el binario usa una parte y las pruebas del módulo cubren el resto"
    )
)]
//! Autosave filename templates. The output is one Windows filename, never a path.
//!
//! A template is expanded strictly: every `{...}` field must be one of the
//! documented variables ([`VARIABLES`]); unknown or malformed fields are an
//! error instead of being copied literally. The result must be a single file
//! name component: path separators, colons (drive/ADS), reserved device names,
//! trailing dots/spaces, control characters and names longer than
//! [`MAX_NAME_UTF16`] UTF-16 code units (extension included) are rejected.
//!
//! Every variable has a Spanish and an English spelling with exactly the same
//! meaning: `{date}` = `{fecha_corta}`, `{time}` = `{hora}`, `{datetime}` =
//! `{fecha_hora}`, `{width}` = `{ancho}`, `{height}` = `{alto}` and `{name}` =
//! `{nombre}`. A field is exactly one of those names: there is no prefix, case
//! or separator matching, so the two spellings never collide.
//!
//! Local-time variables (`{hora}`, `{fecha_hora}`, `{fecha_corta}`, `{time}`,
//! `{datetime}`, `{date}`) are derived from `CaptureName::unix_seconds` with
//! the *current* Windows local time zone and its rules (DST included), not from
//! the wall clock of the process. The legacy `{fecha}` variable keeps its
//! original meaning: raw Unix seconds. It is *not* a Spanish spelling of
//! `{date}`, and it is not reinterpreted.
#![allow(unsafe_code)] // Confined to the single local-time call at the bottom.

pub const DEFAULT_TEMPLATE: &str = "Capture-{date}-{id}-{width}x{height}";

/// Windows limits one file-name component to 255 UTF-16 code units, counting
/// the extension. The limit is enforced on the complete returned name (with
/// `.png`), not on a stem before the extension is appended: otherwise a name
/// could pass the check and only exceed the limit after `.png` (or a collision
/// suffix) is added.
pub const MAX_NAME_UTF16: usize = 255;

/// Templates are bounded so a pathological string cannot be expanded forever.
const MAX_TEMPLATE_BYTES: usize = 1024;

/// Example capture used by [`Template::parse`] and [`example_preview`]. It is
/// fixed, so template validation never depends on the current time.
pub const EXAMPLE_CAPTURE: CaptureName = CaptureName {
    id: 42,
    unix_seconds: 1_700_000_000,
    width: 1920,
    height: 1080,
};

/// Example template shown in Ajustes next to the variable list. Short on
/// purpose: it mixes one English date alias, its Spanish time counterpart and
/// the stable capture id.
pub const EXAMPLE_TEMPLATE: &str = "Capture-{date}_{time}-{id}";

/// Deterministic local time used for the example preview, so the help text is
/// identical on every machine and in tests.
const EXAMPLE_TIME: CivilTime = CivilTime {
    year: 2024,
    month: 12,
    day: 31,
    hour: 23,
    minute: 59,
    second: 58,
};

/// Base name used only to validate templates that contain `{nombre}`/`{name}`.
const EXAMPLE_BASE_NAME: &str = "Capture";

#[derive(Clone, Copy, Debug)]
pub struct CaptureName {
    pub id: u64,
    pub unix_seconds: u64,
    pub width: u32,
    pub height: u32,
}

/// One documented template variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VariableHelp {
    /// Token as written in the template, braces included (for example `{id}`).
    pub token: &'static str,
    /// Short Spanish description for Ajustes.
    pub description: &'static str,
}

/// Every variable accepted by [`filename`], with its exact meaning.
pub const VARIABLES: &[VariableHelp] = &[
    VariableHelp {
        token: "{id}",
        description: "ID de la captura, rellenado con ceros hasta 4 dígitos",
    },
    VariableHelp {
        token: "{fecha}",
        description: "Segundos Unix de la captura, sin conversión de zona horaria",
    },
    VariableHelp {
        token: "{ancho}",
        description: "Ancho de la captura en píxeles",
    },
    VariableHelp {
        token: "{alto}",
        description: "Alto de la captura en píxeles",
    },
    VariableHelp {
        token: "{hora}",
        description: "Hora local HH-MM-SS",
    },
    VariableHelp {
        token: "{fecha_hora}",
        description: "Fecha y hora local AAAA-MM-DD_HH-MM-SS",
    },
    VariableHelp {
        token: "{fecha_corta}",
        description: "Fecha local AAAA-MM-DD",
    },
    VariableHelp {
        token: "{nombre}",
        description: "Nombre base del archivo de origen, sin extensión; solo si el llamador lo aporta",
    },
    VariableHelp {
        token: "{date}",
        description: "Fecha local AAAA-MM-DD (igual que {fecha_corta})",
    },
    VariableHelp {
        token: "{time}",
        description: "Hora local HH-MM-SS (igual que {hora})",
    },
    VariableHelp {
        token: "{datetime}",
        description: "Fecha y hora local AAAA-MM-DD_HH-MM-SS (igual que {fecha_hora})",
    },
    VariableHelp {
        token: "{width}",
        description: "Ancho de la captura en píxeles (igual que {ancho})",
    },
    VariableHelp {
        token: "{height}",
        description: "Alto de la captura en píxeles (igual que {alto})",
    },
    VariableHelp {
        token: "{name}",
        description: "Nombre base del archivo de origen, sin extensión; solo si el llamador lo aporta (igual que {nombre})",
    },
];

/// Variables accepted by the parser, ready for the Ajustes help list.
pub fn variables_help() -> &'static [VariableHelp] {
    VARIABLES
}

/// Template used in the help example.
pub fn example_template() -> &'static str {
    EXAMPLE_TEMPLATE
}

/// Deterministic example of the template help, independent of the clock and
/// of the machine time zone.
pub fn example_preview() -> Result<String, String> {
    render_with_parts(
        EXAMPLE_TEMPLATE,
        EXAMPLE_CAPTURE,
        Some(EXAMPLE_BASE_NAME),
        Some(EXAMPLE_TIME),
    )
}

/// A template that already produced a valid single file name for a
/// representative capture. Building one lets Ajustes validate and preview a
/// template once and hand it to [`crate::autosave::Destination`] without
/// changing `Destination::new`'s signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template(String);

impl Template {
    pub fn parse(template: &str) -> Result<Self, String> {
        // Validated with a fixed sample so a valid template is never rejected
        // because of the machine time zone or an unavailable clock.
        render_with_parts(
            template,
            EXAMPLE_CAPTURE,
            Some(EXAMPLE_BASE_NAME),
            Some(EXAMPLE_TIME),
        )?;
        Ok(Self(template.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for Template {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Expands `template` to one `.png` file name. `{nombre}` is unavailable here
/// because no base name is supplied; use [`filename_with_name`] for that.
pub fn filename(template: &str, capture: CaptureName) -> Result<String, String> {
    filename_with_name(template, capture, None)
}

/// Like [`filename`], but also accepts the optional `{nombre}` variable. The
/// base name is expected to be a single safe component (for example the source
/// file's stem); it is validated again here, never trusted.
pub fn filename_with_name(
    template: &str,
    capture: CaptureName,
    base_name: Option<&str>,
) -> Result<String, String> {
    if template.len() > MAX_TEMPLATE_BYTES {
        return Err("Plantilla demasiado larga".into());
    }
    let local = if uses_local_time(template) {
        Some(local_time(capture.unix_seconds)?)
    } else {
        None
    };
    render_with_parts(template, capture, base_name, local)
}

/// Alias of [`filename`] for Ajustes: the preview is exactly the name that
/// would be saved for the same capture.
pub fn preview(template: &str, capture: CaptureName) -> Result<String, String> {
    filename(template, capture)
}

/// Preview counterpart of [`filename_with_name`], for templates using
/// `{nombre}`.
pub fn preview_with_name(
    template: &str,
    capture: CaptureName,
    base_name: Option<&str>,
) -> Result<String, String> {
    filename_with_name(template, capture, base_name)
}

/// `true` when expansion needs the local-time conversion. Used to avoid the
/// Win32 call (and its range limits) for templates that only use `{fecha}`
/// (raw Unix seconds). Both spellings of every local variable are listed: a
/// template with `{date}` alone must still resolve the local time, or it would
/// fail with "no local time" although the variable only needs the date.
fn uses_local_time(template: &str) -> bool {
    [
        "{hora}",
        "{fecha_hora}",
        "{fecha_corta}",
        "{time}",
        "{datetime}",
        "{date}",
    ]
    .iter()
    .any(|token| template.contains(token))
}

/// Expands the template with an already resolved local time. `local` is `None`
/// only when the template needs no local time; it is exposed separately so
/// tests can use a fixed sample instead of the real clock.
fn render_with_parts(
    template: &str,
    capture: CaptureName,
    base_name: Option<&str>,
    local: Option<CivilTime>,
) -> Result<String, String> {
    if template.len() > MAX_TEMPLATE_BYTES {
        return Err("Plantilla demasiado larga".into());
    }
    let base = match base_name {
        Some(name) => Some(validate_base_name(name)?),
        None => None,
    };
    let mut filename = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let literal = &rest[..open];
        if literal.contains('}') {
            return Err("Llave de cierre sin un campo abierto".into());
        }
        filename.push_str(literal);
        let tail = &rest[open + 1..];
        let end = tail.find('}').ok_or("Campo sin llave de cierre")?;
        let value = match &tail[..end] {
            "id" => format!("{:04}", capture.id),
            // Raw Unix seconds. Deliberately not an alias of `{date}`.
            "fecha" => capture.unix_seconds.to_string(),
            "ancho" | "width" => capture.width.to_string(),
            "alto" | "height" => capture.height.to_string(),
            "hora" | "time" => format_time(local.ok_or(LOCAL_TIME_UNAVAILABLE)?),
            "fecha_hora" | "datetime" => format_date_time(local.ok_or(LOCAL_TIME_UNAVAILABLE)?),
            "fecha_corta" | "date" => format_date(local.ok_or(LOCAL_TIME_UNAVAILABLE)?),
            "nombre" | "name" => base
                .ok_or("La variable {nombre}/{name} requiere un nombre base de archivo")?
                .to_owned(),
            key => return Err(format!("Campo de plantilla desconocido: {{{key}}}")),
        };
        filename.push_str(&value);
        rest = &tail[end + 1..];
    }
    if rest.contains('}') {
        return Err("Llave de cierre sin un campo abierto".into());
    }
    filename.push_str(rest);

    validate_filename(filename)
}

const LOCAL_TIME_UNAVAILABLE: &str = "No se pudo obtener la hora local para la plantilla";

/// The base name must already be one safe component: it is used verbatim.
fn validate_base_name(name: &str) -> Result<&str, String> {
    if name.is_empty()
        || name.starts_with([' ', '.'])
        || name.ends_with([' ', '.'])
        || name.chars().any(|ch| {
            ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
    {
        return Err(
            "El nombre base de la captura no es un único componente de archivo válido".into(),
        );
    }
    if name.encode_utf16().count() > MAX_NAME_UTF16 {
        return Err("El nombre base de la captura supera el límite de 255 unidades UTF-16".into());
    }
    Ok(name)
}

/// Final gate: one Windows file-name component, `.png` ensured, length counted
/// on the complete name.
fn validate_filename(mut filename: String) -> Result<String, String> {
    if filename.is_empty() {
        return Err("La plantilla debe producir un nombre de archivo".into());
    }
    if filename.starts_with([' ', '.']) || filename.ends_with([' ', '.']) {
        return Err("El nombre no puede empezar ni terminar con espacio o punto".into());
    }
    if let Some(forbidden) = filename.chars().find(|ch| {
        ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
    }) {
        return Err(format!(
            "El nombre contiene el carácter no permitido {forbidden:?}"
        ));
    }
    let stem = filename
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CLOCK$" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].into_iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    if reserved {
        return Err("El resultado utiliza un nombre reservado por Windows".into());
    }
    if !filename.to_ascii_lowercase().ends_with(".png") {
        filename.push_str(".png");
    }
    // Checked on the final name, extension included.
    if filename.encode_utf16().count() > MAX_NAME_UTF16 {
        return Err(
            "El nombre resultante supera el límite de 255 unidades UTF-16 (extensión incluida)"
                .into(),
        );
    }
    Ok(filename)
}

fn format_date(time: CivilTime) -> String {
    format!("{:04}-{:02}-{:02}", time.year, time.month, time.day)
}

fn format_time(time: CivilTime) -> String {
    format!("{:02}-{:02}-{:02}", time.hour, time.minute, time.second)
}

fn format_date_time(time: CivilTime) -> String {
    format!("{}_{}", format_date(time), format_time(time))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CivilTime {
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
}

/// Converts Unix seconds to a UTC civil date/time without any crate. Days are
/// converted with Howard Hinnant's `civil_from_days` algorithm.
fn utc_time(unix_seconds: u64) -> CivilTime {
    let days = (unix_seconds / 86_400) as i64;
    let second_of_day = (unix_seconds % 86_400) as u32;
    let (year, month, day) = civil_from_days(days);
    CivilTime {
        year,
        month,
        day,
        hour: second_of_day / 3_600,
        minute: second_of_day / 60 % 60,
        second: second_of_day % 60,
    }
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = (z - era * 146_097) as u64; // [0, 146096]
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

#[cfg(windows)]
mod local {
    use super::{CivilTime, utc_time};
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

    /// Local civil time for `unix_seconds` in the current Windows time zone.
    /// Windows applies the zone's rules (including daylight saving) to the
    /// requested date; historical dates use the zone currently configured.
    pub(super) fn local_time(unix_seconds: u64) -> Result<CivilTime, String> {
        let utc = utc_time(unix_seconds);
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
        let converted = unsafe {
            system_time_to_tz_specific_local_time(core::ptr::null(), &universal, &mut local)
        };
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
}

#[cfg(windows)]
use local::local_time;

/// Capturador targets Windows. On any other host (never shipped) templates fall
/// back to UTC so pure unit tests can still exercise the parser.
#[cfg(not(windows))]
fn local_time(unix_seconds: u64) -> Result<CivilTime, String> {
    Ok(utc_time(unix_seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: CaptureName = CaptureName {
        id: 7,
        unix_seconds: 123,
        width: 145,
        height: 83,
    };

    const FIXED: CivilTime = CivilTime {
        year: 2024,
        month: 2,
        day: 29,
        hour: 0,
        minute: 4,
        second: 5,
    };

    fn render(template: &str, base: Option<&str>, time: CivilTime) -> Result<String, String> {
        render_with_parts(template, SAMPLE, base, Some(time))
    }

    #[test]
    fn expands_typed_values_and_preserves_unicode() {
        // The default template uses `{date}`, a local-time alias, so the exact
        // expectation needs a fixed local time instead of the machine zone.
        assert_eq!(
            render_with_parts(DEFAULT_TEMPLATE, SAMPLE, None, Some(FIXED)).unwrap(),
            "Capture-2024-02-29-0007-145x83.png"
        );
        assert_eq!(
            filename("Trabajó {id}.PNG", SAMPLE).unwrap(),
            "Trabajó 0007.PNG"
        );
    }

    #[test]
    fn default_template_is_english_and_names_the_capture() {
        let capture = CaptureName {
            id: 7,
            unix_seconds: 1_700_000_000,
            width: 1920,
            height: 1080,
        };
        // Shape `^Capture-\d{4}-\d{2}-\d{2}-0007-1920x1080\.png$` without a
        // regex crate; the calendar date itself depends on the machine zone.
        let name = filename(DEFAULT_TEMPLATE, capture).unwrap();
        assert!(name.starts_with("Capture-"), "{name}");
        assert!(name.ends_with("-0007-1920x1080.png"), "{name}");
        let date = name
            .strip_prefix("Capture-")
            .and_then(|rest| rest.strip_suffix("-0007-1920x1080.png"))
            .unwrap();
        assert_eq!(date.len(), 10, "{name}");
        for (index, byte) in date.as_bytes().iter().enumerate() {
            if index == 4 || index == 7 {
                assert_eq!(*byte, b'-', "{name}");
            } else {
                assert!(byte.is_ascii_digit(), "{name}");
            }
        }
        // With a fixed local time the expansion is exact.
        assert_eq!(
            render_with_parts(DEFAULT_TEMPLATE, capture, None, Some(FIXED)).unwrap(),
            "Capture-2024-02-29-0007-1920x1080.png"
        );
    }

    #[test]
    fn english_aliases_render_exactly_like_their_spanish_counterparts() {
        let capture = CaptureName {
            id: 7,
            unix_seconds: 1_700_000_000,
            width: 1920,
            height: 1080,
        };
        for (english, spanish) in [
            ("{date}", "{fecha_corta}"),
            ("{time}", "{hora}"),
            ("{datetime}", "{fecha_hora}"),
            ("{width}", "{ancho}"),
            ("{height}", "{alto}"),
            ("{name}", "{nombre}"),
        ] {
            assert_eq!(
                render_with_parts(
                    &format!("A{english}B"),
                    capture,
                    Some("Origen"),
                    Some(FIXED)
                )
                .unwrap(),
                render_with_parts(
                    &format!("A{spanish}B"),
                    capture,
                    Some("Origen"),
                    Some(FIXED)
                )
                .unwrap(),
                "{english} differs from {spanish}"
            );
        }
        // `{date}` is the local calendar date; `{fecha}` stays raw Unix seconds.
        assert_eq!(
            render_with_parts("{date}", capture, None, Some(FIXED)).unwrap(),
            "2024-02-29.png"
        );
        assert_eq!(
            render_with_parts("{fecha}", capture, None, None).unwrap(),
            "1700000000.png"
        );
        assert_eq!(
            render("{time}", None, FIXED).unwrap(),
            render("{hora}", None, FIXED).unwrap()
        );
    }

    #[test]
    fn uses_local_time_covers_both_spellings_and_skips_raw_unix() {
        for token in [
            "{hora}",
            "{time}",
            "{fecha_hora}",
            "{datetime}",
            "{fecha_corta}",
            "{date}",
        ] {
            assert!(uses_local_time(&format!("A{token}B")), "{token}");
        }
        for token in [
            "{id}", "{fecha}", "{ancho}", "{width}", "{alto}", "{height}", "{nombre}", "{name}",
        ] {
            assert!(!uses_local_time(&format!("A{token}B")), "{token}");
        }
        // The public path resolves the local time for `{date}` instead of
        // failing with "no local time available".
        assert!(filename("A-{date}", SAMPLE).is_ok());
    }

    #[test]
    fn unknown_token_is_an_error_and_never_produces_a_name() {
        let error = filename("{nope}", SAMPLE).unwrap_err();
        assert!(error.contains("Campo de plantilla desconocido"), "{error}");
        // Nothing is emitted for an unknown token; the final gate still rejects
        // empty names and the forbidden Windows characters.
        assert!(validate_filename(String::new()).is_err());
        for bad in [
            "a:b", "a/b", "a\\b", "a*b", "a?b", "a\"b", "a<b", "a>b", "a|b",
        ] {
            assert!(validate_filename(bad.to_owned()).is_err(), "{bad}");
        }
    }

    #[test]
    fn expands_every_local_time_variable_with_a_fixed_sample() {
        assert_eq!(render("{hora}", None, FIXED).unwrap(), "00-04-05.png");
        assert_eq!(
            render("{fecha_hora}", None, FIXED).unwrap(),
            "2024-02-29_00-04-05.png"
        );
        assert_eq!(
            render("{fecha_corta}", None, FIXED).unwrap(),
            "2024-02-29.png"
        );
        assert_eq!(
            render("A-{fecha_corta}_{hora}", None, FIXED).unwrap(),
            "A-2024-02-29_00-04-05.png"
        );
        // A different day/hour must change every local variable.
        let late = CivilTime {
            year: 2025,
            month: 1,
            day: 1,
            hour: 23,
            minute: 59,
            second: 59,
        };
        assert_eq!(
            render("{fecha_hora}", None, late).unwrap(),
            "2025-01-01_23-59-59.png"
        );
    }

    #[test]
    fn legacy_fecha_is_still_raw_unix_seconds_and_ignores_local_time() {
        // No local time is supplied (and none is needed) for `{fecha}`.
        assert_eq!(
            render_with_parts("{fecha}", SAMPLE, None, None).unwrap(),
            "123.png"
        );
        assert_eq!(render("{fecha}", None, FIXED).unwrap(), "123.png");
    }

    #[test]
    fn civil_conversion_matches_known_instants() {
        assert_eq!(
            utc_time(0),
            CivilTime {
                year: 1970,
                month: 1,
                day: 1,
                hour: 0,
                minute: 0,
                second: 0
            }
        );
        assert_eq!(
            utc_time(86_399),
            CivilTime {
                year: 1970,
                month: 1,
                day: 1,
                hour: 23,
                minute: 59,
                second: 59
            }
        );
        assert_eq!(
            utc_time(86_400),
            CivilTime {
                year: 1970,
                month: 1,
                day: 2,
                hour: 0,
                minute: 0,
                second: 0
            }
        );
        // Leap day in a leap century.
        assert_eq!(
            utc_time(951_782_400),
            CivilTime {
                year: 2000,
                month: 2,
                day: 29,
                hour: 0,
                minute: 0,
                second: 0
            }
        );
        assert_eq!(
            utc_time(1_700_000_000),
            CivilTime {
                year: 2023,
                month: 11,
                day: 14,
                hour: 22,
                minute: 13,
                second: 20
            }
        );
    }

    #[test]
    fn local_conversion_stays_within_the_world_time_zones() {
        let utc = utc_time(1_700_000_000);
        let local = local_time(1_700_000_000).unwrap();
        // UTC-12..UTC+14 can only move the date by one day and never changes
        // seconds (Windows offsets are whole minutes).
        assert_eq!(local.second, utc.second);
        assert!(
            (local.year, local.month, local.day) == (2023, 11, 14)
                || (local.year, local.month, local.day) == (2023, 11, 15),
            "{local:?}"
        );
        assert!(local.hour < 24 && local.minute < 60 && local.second < 60);

        let epoch = local_time(0).unwrap();
        assert!(
            (epoch.year, epoch.month, epoch.day) == (1970, 1, 1)
                || (epoch.year, epoch.month, epoch.day) == (1969, 12, 31),
            "{epoch:?}"
        );
    }

    #[test]
    fn preview_is_the_saved_name_for_the_same_capture() {
        for template in [
            "Captura-{id}",
            "{fecha_corta}_{hora}",
            "A-{fecha}",
            "{ancho}x{alto}",
        ] {
            assert_eq!(
                preview(template, SAMPLE).unwrap(),
                filename(template, SAMPLE).unwrap(),
                "{template}"
            );
        }
        // The preview must show the real local expansion of `{hora}`.
        let local = local_time(SAMPLE.unix_seconds).unwrap();
        assert_eq!(
            preview("A-{hora}", SAMPLE).unwrap(),
            format!(
                "A-{:02}-{:02}-{:02}.png",
                local.hour, local.minute, local.second
            )
        );

        let base = "Trabajó";
        assert_eq!(
            preview_with_name("{nombre}-{id}", SAMPLE, Some(base)).unwrap(),
            "Trabajó-0007.png"
        );
    }

    #[test]
    fn blocks_paths_devices_ads_and_bad_variables() {
        for value in [
            "../foto", "C:\\foto", "foo:bar", "CON.png", "LPT².p", "foo.", "{path}", "{alto", "A}",
            "",
        ] {
            assert!(filename(value, SAMPLE).is_err(), "{value}");
        }
    }

    #[test]
    fn strict_parser_rejects_unknown_suffixes_and_malformed_fields() {
        for value in [
            "{fecha:YYYY}",
            "{hora:HH}",
            "{ID}",
            "{nope}",
            "{Date}",
            "{fecha_cortas}",
            "{nombre:x}",
            "{{id}}",
            "{id}}",
            "{id}{",
            "{id} {",
        ] {
            assert!(filename(value, SAMPLE).is_err(), "{value}");
        }
        // `{nombre}`/`{name}` are valid only with a base name.
        assert!(filename("{nombre}", SAMPLE).is_err());
        assert!(filename("{name}", SAMPLE).is_err());
        assert!(filename_with_name("{nombre}", SAMPLE, Some("Informe")).is_ok());
        assert!(filename_with_name("{name}", SAMPLE, Some("Informe")).is_ok());
    }

    #[test]
    fn name_variable_accepts_only_one_safe_component() {
        assert_eq!(
            filename_with_name("{nombre}-{id}", SAMPLE, Some("Informe")).unwrap(),
            "Informe-0007.png"
        );
        assert_eq!(
            filename_with_name("{nombre}", SAMPLE, Some("Trabajó 2024")).unwrap(),
            "Trabajó 2024.png"
        );
        for bad in [
            "", "..", "../x", "C:\\x", "a/b", "a\\b", "CON", "a:b", "a\u{0}b", " x", "x ", "x.",
            ".x", "x.",
        ] {
            assert!(
                filename_with_name("{nombre}", SAMPLE, Some(bad)).is_err(),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn blocks_the_clock_device_name_with_or_without_extension() {
        for value in ["CLOCK$", "clock$.png", "Clock$"] {
            assert!(filename(value, SAMPLE).is_err(), "{value}");
        }
        // Only the bare device name is reserved, not a stem that merely starts
        // with it.
        assert!(filename("CLOCK$Captura", SAMPLE).is_ok());
    }

    #[test]
    fn length_limit_counts_the_complete_name_with_extension() {
        let at_limit = "a".repeat(MAX_NAME_UTF16 - ".png".len());
        let name = filename(&at_limit, SAMPLE).unwrap();
        assert_eq!(name.encode_utf16().count(), MAX_NAME_UTF16);

        // One unit more only overflows once `.png` is appended, which is
        // exactly the case the old stem-only limit let through.
        let over_limit = "a".repeat(MAX_NAME_UTF16 - ".png".len() + 1);
        assert!(filename(&over_limit, SAMPLE).is_err());

        // An explicit `.png` is preserved, not duplicated, and still counted
        // against the same limit.
        let explicit = format!("{at_limit}.png");
        assert_eq!(filename(&explicit, SAMPLE).unwrap(), explicit);
        assert!(filename(&format!("{over_limit}.png"), SAMPLE).is_err());

        // Non-BMP characters take two UTF-16 units each.
        assert!(filename(&"😀".repeat(125), SAMPLE).is_ok());
        assert!(filename(&"😀".repeat(126), SAMPLE).is_err());
    }

    #[test]
    fn length_limit_applies_with_variables_too() {
        // "0007" is four characters; the rest of the stem is literal.
        let stem = "a".repeat(MAX_NAME_UTF16 - ".png".len() - 4);
        let at_limit = format!("{stem}{{id}}");
        assert_eq!(
            filename(&at_limit, SAMPLE).unwrap().encode_utf16().count(),
            MAX_NAME_UTF16
        );
        let over = format!("{stem}a{{id}}");
        assert!(filename(&over, SAMPLE).is_err());
    }

    #[test]
    fn help_lists_every_supported_variable() {
        let tokens: Vec<&str> = variables_help().iter().map(|help| help.token).collect();
        for required in [
            "{id}",
            "{fecha}",
            "{ancho}",
            "{alto}",
            "{hora}",
            "{fecha_hora}",
            "{fecha_corta}",
            "{nombre}",
            "{date}",
            "{time}",
            "{datetime}",
            "{width}",
            "{height}",
            "{name}",
        ] {
            assert!(tokens.contains(&required), "{required}");
        }
        for help in variables_help() {
            assert!(!help.description.is_empty(), "{}", help.token);
            let base = matches!(help.token, "{nombre}" | "{name}").then_some(EXAMPLE_BASE_NAME);
            let template = format!("A{}", help.token);
            assert!(
                filename_with_name(&template, SAMPLE, base).is_ok(),
                "{}",
                help.token
            );
        }
        assert_eq!(
            example_preview().unwrap(),
            "Capture-2024-12-31_23-59-58-0042.png"
        );
        assert!(example_template().contains("{date}"));
        assert!(example_template().contains("{time}"));
    }

    #[test]
    fn validated_template_rejects_invalid_templates_once() {
        let template = Template::parse("Capture-{id}").unwrap();
        assert_eq!(template.as_str(), "Capture-{id}");
        assert_eq!(template.as_ref(), "Capture-{id}");
        assert!(Template::parse("{path}").is_err());
        assert!(Template::parse("..\\{id}").is_err());
        assert!(Template::parse("{nombre}").is_ok());
        // So does the reserved-device check applied to the final name.
        assert!(Template::parse("CON").is_err());
    }
}
