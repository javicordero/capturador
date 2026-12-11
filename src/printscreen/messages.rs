//! Textos y avisos de Impr Pant.
//!
//! Constantes y funciones puras de mensaje ([`ALTERNATE_SHORTCUT`],
//! [`RESTART_NOTE`], [`fallback_advice`], [`applied_notice`] y
//! [`restart_note`]); no leen ni escriben el registro.

/// Atajo alternativo que Ajustes ya ofrece cuando Impr Pant no se puede
/// interceptar (probado libre en el equipo de referencia).
pub const ALTERNATE_SHORTCUT: &str = "Ctrl+Alt+X";

/// Requisito de reinicio que debe acompañar al cambio: Windows puede exigir
/// una sesión nueva y la instancia nueva también registra la tecla al abrir.
pub const RESTART_NOTE: &str = "Windows puede pedir cerrar sesión y volver a entrar (o reiniciar) para aplicar el cambio; además, Capturador solo registra Impr Pant al abrir su ventana, así que reinícialo después.";

/// Texto de salida cuando la directiva de equipo retiene Impr Pant.
///
/// No promete que el atajo alternativo funcione: indica el atajo por defecto
/// (Ctrl+Alt+C), la reserva (Ctrl+Alt+X) y sus límites.
pub fn fallback_advice() -> &'static str {
    concat!(
        "La directiva de equipo MakePrintScreenKeyYieldable=0 hace que Windows retenga ",
        "Impr Pant: ninguna aplicación puede interceptarla, así que Capturador no ",
        "puede usarla. Como alternativa, el atajo de captura es Ctrl+Alt+C por ",
        "defecto (Ajustes → Atajos); si C está ocupado, se prueba Ctrl+Alt+X; no hay ",
        "garantía de que funcione: puede seguir sin funcionar si otra aplicación lo ",
        "tiene registrado o si la directiva del equipo restringe también esa ",
        "combinación.",
    )
}

/// Texto de éxito tras escribir 0 y confirmar la relectura, con el
/// requisito de reinicio incluido.
pub fn applied_notice() -> String {
    format!(
        "Se escribió 0 y la relectura lo confirma: Impr Pant queda para Capturador. {RESTART_NOTE}"
    )
}

/// Requisito de reinicio para mostrar junto al cambio.
pub fn restart_note() -> &'static str {
    RESTART_NOTE
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fallback_advice_offers_the_alternate_shortcut_without_promising_it() {
        let advice = fallback_advice();
        assert!(advice.contains("Ctrl+Alt+C"));
        assert!(advice.contains(ALTERNATE_SHORTCUT));
        assert!(advice.contains("ninguna aplicación puede interceptarla"));
        assert!(advice.contains("no hay garantía"));
        assert!(advice.contains("puede seguir sin funcionar"));
        assert!(
            !advice.contains("garantiz"),
            "no debe prometer el resultado"
        );
        assert!(!advice.contains("siempre funcionará"));
    }

    #[test]
    fn restart_note_demands_a_new_session_and_a_new_instance() {
        assert_eq!(restart_note(), RESTART_NOTE);
        assert!(RESTART_NOTE.contains("cerrar sesión"));
        assert!(RESTART_NOTE.contains("reinícialo"));
        let notice = applied_notice();
        assert!(notice.contains(RESTART_NOTE));
        assert!(notice.contains("Se escribió 0"));
    }
}
