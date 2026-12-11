//! Backend mínimo para pruebas y hosts no Windows.
//!
//! Solo implementa lo que la fachada ya tiene abstraído hoy: el tema del
//! sistema. El resto de servicios sigue siendo Win32 y llegará aquí a medida
//! que se migren (ver `docs/swarm/reports/XPLAT-00-inventory.md`).

#![allow(dead_code)] // En Windows solo se compila para pruebas y no se reexporta.

/// Real OS dark preference for `Theme::System`.
///
/// En un host no Windows todavía no hay preferencia que leer: se devuelve el
/// valor de Rune que el llamador pasa como `fallback`.
pub fn system_theme_dark(fallback: bool) -> bool {
    fallback
}

/// En un host sin audio Win32 no se reproduce nada: el sonido solo confirma una
/// captura ya completada y nunca cambia su resultado.
pub fn play_sound(_wav: &'static [u8]) {}

/// Raíces del sistema fuera de Windows: la raíz de la jerarquía, que es la
/// única unidad lógica que existe en POSIX (el código del llamador ya la usaba).
pub fn logical_drives() -> Vec<std::path::PathBuf> {
    vec![std::path::PathBuf::from("/")]
}
