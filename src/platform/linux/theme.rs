//! Tema del sistema en Linux.
//!
//! Se consulta en orden `gsettings color-scheme`, `gsettings gtk-theme` y
//! `GTK_THEME`; si ninguno responde se usa el valor de Rune que el llamador
//! pasa como `fallback`. El parseo es puro y se prueba con valores
//! inyectados, sin tocar el escritorio real.
//!
//! Rune ya lee el tema del escritorio (GSettings o portal) y expone
//! `ColorScheme`; esta consulta directa es el respaldo para el arranque y los
//! tests, no una segunda fuente de verdad.
//!
//! Este módulo solo se compila en Linux (y sus tests solo corren allí).

/// Quita comillas y espacios de un valor de gsettings y lo pasa a minúsculas.
fn normalized(value: &str) -> String {
    value.trim().trim_matches('\'').trim().to_ascii_lowercase()
}

/// Interpreta `color-scheme` de GNOME: prefer-dark es oscuro y
/// prefer-light/default son claros. Cualquier otro valor es desconocido.
fn color_scheme_is_dark(value: &str) -> Option<bool> {
    match normalized(value).as_str() {
        "prefer-dark" => Some(true),
        "prefer-light" | "default" => Some(false),
        _ => None,
    }
}

/// Interpreta el nombre de un tema GTK: contiene "dark" (Adwaita-dark,
/// Breeze-Dark, Adwaita:dark) o no.
fn gtk_theme_is_dark(value: &str) -> Option<bool> {
    let theme = normalized(value);
    if theme.is_empty() {
        return None;
    }
    Some(theme.split(':').any(|part| part.contains("dark")))
}

/// Decide el tema con las fuentes ya leídas, en orden de prioridad.
fn resolve(
    color_scheme: Option<&str>,
    gtk_theme: Option<&str>,
    gtk_theme_env: Option<&str>,
    fallback: bool,
) -> bool {
    color_scheme
        .and_then(color_scheme_is_dark)
        .or_else(|| gtk_theme.and_then(gtk_theme_is_dark))
        .or_else(|| gtk_theme_env.and_then(gtk_theme_is_dark))
        .unwrap_or(fallback)
}

/// Lee una clave de `org.gnome.desktop.interface`; None si gsettings no está
/// o no conoce la clave.
#[cfg(not(test))]
fn gsettings_get(key: &str) -> Option<String> {
    let output = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", key])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Devuelve si el escritorio prefiere tema oscuro; `fallback` es el valor que
/// Rune ya resolvió y se usa cuando ninguna fuente responde.
///
/// En pruebas nunca se consulta el escritorio real (gsettings o el entorno):
/// se devuelve `fallback`, igual que el backend de Windows con su registro.
pub fn system_theme_dark(fallback: bool) -> bool {
    #[cfg(test)]
    if let Some(value) = crate::platform::forced_system_theme_dark() {
        return value;
    }
    #[cfg(not(test))]
    {
        return desktop_theme_dark(fallback);
    }
    #[cfg(test)]
    {
        fallback
    }
}

/// Lee las fuentes del escritorio y decide con [`resolve`]; fuera de pruebas.
#[cfg(not(test))]
fn desktop_theme_dark(fallback: bool) -> bool {
    let color_scheme = gsettings_get("color-scheme");
    let gtk_theme = gsettings_get("gtk-theme");
    let gtk_theme_env = std::env::var("GTK_THEME").ok();
    resolve(
        color_scheme.as_deref(),
        gtk_theme.as_deref(),
        gtk_theme_env.as_deref(),
        fallback,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_scheme_values_are_understood() {
        assert_eq!(color_scheme_is_dark("'prefer-dark'"), Some(true));
        assert_eq!(color_scheme_is_dark("'prefer-light'"), Some(false));
        assert_eq!(color_scheme_is_dark("'default'"), Some(false));
        assert_eq!(color_scheme_is_dark("' Prefer-Dark '"), Some(true));
        assert_eq!(color_scheme_is_dark("'otro'"), None);
        assert_eq!(color_scheme_is_dark(""), None);
    }

    #[test]
    fn gtk_theme_names_are_classified_by_dark() {
        for dark in [
            "Adwaita-dark",
            "'Breeze-Dark'",
            "Adwaita:dark",
            "HighContrastDark",
        ] {
            assert_eq!(gtk_theme_is_dark(dark), Some(true), "{dark}");
        }
        for light in ["Adwaita", "Breeze", "Adwaita:light", "HighContrast"] {
            assert_eq!(gtk_theme_is_dark(light), Some(false), "{light}");
        }
        assert_eq!(gtk_theme_is_dark("  "), None);
    }

    #[test]
    fn sources_are_tried_in_order_and_fallback_is_last() {
        // color-scheme manda sobre todo lo demás.
        assert!(resolve(
            Some("'prefer-dark'"),
            Some("Adwaita"),
            Some("Adwaita"),
            false
        ));
        assert!(!resolve(
            Some("'prefer-light'"),
            Some("Adwaita-dark"),
            Some("Adwaita:dark"),
            true
        ));
        // Si color-scheme es desconocido se sigue con gtk-theme.
        assert!(resolve(
            Some("'otro'"),
            Some("Adwaita-dark"),
            Some("Adwaita"),
            false
        ));
        // Luego el entorno.
        assert!(resolve(None, None, Some("Adwaita:dark"), false));
        // Y por último el valor de Rune.
        assert!(resolve(None, None, None, true));
        assert!(!resolve(None, None, None, false));
        // Un tema claro conocido no cae al fallback oscuro.
        assert!(!resolve(Some("'default'"), None, None, true));
    }
}
