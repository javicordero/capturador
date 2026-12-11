//! Diagnóstico del backend Linux.
//!
//! El subclass Win32 de `panel_click_diag` no se porta: aquí solo se escribe
//! en stderr lo que el diagnóstico portable marca como externo, y solo con
//! `CAPTURADOR_DIAG=1`. Ningún nombre de la parte Win32 cruza la fachada.
//!
//! Este módulo solo se compila en Linux (y sus tests solo corren allí).

/// true si el valor activa el diagnóstico.
fn enabled_from(value: Option<&str>) -> bool {
    let Some(value) = value else {
        return false;
    };
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

/// Escribe `name` en stderr si el diagnóstico está activo.
///
/// No hace nada más: no toca la ventana ni instala subclases.
pub fn mark_external(name: &str) {
    let value = std::env::var("CAPTURADOR_DIAG").ok();
    if enabled_from(value.as_deref()) {
        eprintln!("[capturador] {name}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_truthy_values_enable_diagnostics() {
        for on in ["1", "true", "TRUE", "yes", " on "] {
            assert!(enabled_from(Some(on)), "{on}");
        }
        for off in ["", "0", "false", "no", "off", "2"] {
            assert!(!enabled_from(Some(off)), "{off}");
        }
        assert!(!enabled_from(None));
    }
}
