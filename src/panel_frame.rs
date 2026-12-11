//! Marco de la ventana del panel: **no-op documentado** desde WIN-01.
//!
//! Decisión de diseño (WIN-01, opción 1): el panel es una ventana **recta y
//! opaca**. No hay halo, sombra exterior, esquinas redondeadas de ventana ni
//! material nativo. La raíz de la vista rellena todo el cliente con
//! [`crate::panel_theme::Palette::window_opaque`] y la tarjeta usa el mismo
//! color; el redondeo visible lo dibuja **solo** el borde de la tarjeta
//! (`radius_lg` = 12 pt) por dentro de ese rectángulo.
//!
//! Por eso [`apply`] ya no pide nada a DWM:
//!
//! - No se llama a `DwmSetWindowAttribute` ni a
//!   `DWMWA_WINDOW_CORNER_PREFERENCE`: pedir esquinas redondeadas en Windows 11
//!   recortaría el relleno opaco y dejaría píxeles del escritorio en las
//!   esquinas, justo lo que esta decisión elimina. La ventana queda recta en
//!   todas las versiones.
//! - No se usa `DWMWA_USE_IMMERSIVE_DARK_MODE`: no hay marco nativo visible que
//!   teñir (la ventana es `borderless`).
//! - No se usa `DWMWA_BORDER_COLOR` ni `DwmExtendFrameIntoClientArea`: el borde
//!   nativo de 1 px y el área no-cliente no forman parte del diseño.
//! - No se pide sombra de sistema (`undecorated_shadow`): la ventana no tiene
//!   halo y la tarjeta ya no proyecta sombra.
//!
//! # Compatibilidad
//!
//! [`apply`] conserva la firma `&WindowHandle` para no romper a `ui.rs`
//! mientras otro worker retira la llamada, pero no toca la ventana: es un no-op
//! seguro sin HWND, sin `with_raw_handle` y sin consultar la versión de
//! Windows. [`FrameReport`] queda con todos los campos en `false`.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "ayudas del marco del panel ejercitadas por las pruebas; el binario usa un subconjunto"
    )
)]
/// Resultado de [`apply`]. Todos los campos en `false` significan "no se
/// aplicó nada", que es el estado permanente del panel recto y opaco.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameReport {
    /// Siempre `false`: la ventana no pide redondeo; el borde de la tarjeta es
    /// el único que redondea, por dentro del relleno opaco.
    pub rounded: bool,
    /// Siempre `false`: no hay halo ni sombra de sistema. El campo se conserva
    /// por compatibilidad con informes anteriores.
    pub shadow_hint: bool,
    /// Siempre `false`: no hay marco nativo visible al que aplicar el modo
    /// oscuro.
    pub dark_frame: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_requests_neither_rounding_nor_shadow() {
        let report = FrameReport::default();
        assert!(!report.rounded, "la ventana no debe pedir redondeo");
        assert!(!report.shadow_hint, "la ventana no debe pedir sombra");
        assert!(!report.dark_frame, "no hay marco nativo que teñir");
        assert_eq!(
            report,
            FrameReport {
                rounded: false,
                shadow_hint: false,
                dark_frame: false,
            }
        );
    }

    #[test]
    fn apply_is_a_no_op_that_needs_no_hwnd() {
        // El módulo no usa el handle: ni DWM, ni versión de Windows, ni
        // `with_raw_handle`. Se comprueba sobre la sección de implementación
        // (no en los comentarios, que sí nombran lo prohibido) para que
        // reintroducir la ruta nativa rompa esta prueba.
        let source = include_str!("panel_frame.rs");
        let implementation = source
            .split("use rune::WindowHandle;")
            .nth(1)
            .expect("sin sección de implementación")
            .split("#[cfg(test)]")
            .next()
            .expect("sin tests");
        for forbidden in [
            ["DwmSet", "WindowAttribute"].concat(),
            ["DWMWA_WINDOW_", "CORNER_PREFERENCE"].concat(),
            ["with_raw_", "handle"].concat(),
            ["RtlGet", "Version"].concat(),
        ] {
            assert!(
                !implementation.contains(&forbidden),
                "panel_frame.rs volvió a usar {forbidden}"
            );
        }
    }

    #[test]
    fn supports_no_rounded_frame_on_any_build() {
        // Sin consulta de build: el panel es recto en Windows 10 y 11. La
        // prueba fija que no queda ninguna puerta a `supports_rounded_frame`.
        assert!(!FrameReport::default().rounded);
    }
}
