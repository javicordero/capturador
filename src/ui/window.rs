//! Tamaños y opciones de las ventanas propias (panel, HUD, Ajustes).
//!
//! Las constantes y funciones vivían en `ui.rs`; se movieron aquí sin cambios.

use super::*;
/// Logical client size of the redesigned floating panel (WIN-01).
///
/// The root no longer keeps an outer margin: it fills the whole client with the
/// opaque window colour, so 572 x 176 is exactly what the card measures. The
/// width fits the strip of five thumbnails plus the "+N" indicator (547 pt)
/// with one point to spare inside the 12 pt card padding, and the height adds
/// up the compact rows (header, strip, actions, status) plus the column gaps.
/// The Print Screen band is not reserved here: panel_view::panel_height adds
/// NOTICE_EXTRA_HEIGHT when the band is shown (176 -> 213) and the secondary
/// row uses the expanded base (208 -> 245).
pub const PANEL_SIZE: (f32, f32) = (572.0, 176.0);
pub const PANEL_SIZE_EXPANDED: (f32, f32) = (572.0, 208.0);
/// Radio lógico del borde redondeado nativo de cada ventana propia, en puntos.
///
/// Coincide con el radio de la tarjeta que pinta la vista (`Metrics::radius_lg`
/// = 12 en panel y galería; `ui::session::hud` usa 14), para que el recorte nativo y
/// el borde dibujado sean la misma curva: un único borde redondeado, sin el
/// cuadrado exterior de la raíz. `platform::round_window` los aplica en
/// píxeles físicos. El aviso no lo necesita (raíz sin fondo, ventana
/// translúcida) y el pin redondea su propia raíz en `pin.rs`.
pub(super) const PANEL_WINDOW_RADIUS: f32 = 12.0;
pub(super) const HUD_WINDOW_RADIUS: f32 = 14.0;
pub(super) const GALLERY_WINDOW_RADIUS: f32 = 12.0;
/// Distance in points from the panel to the work area's bottom and right
/// edges (the same value `place_panel` anchors with).
pub(super) const PANEL_EDGE_MARGIN: f32 = 28.0;
pub(super) const PANEL_EDGE_INSET: f32 = 28.0;
/// Logical minimum of the panel; it must not exceed the compact height.
pub const PANEL_MIN_SIZE: (f32, f32) = (488.0, 160.0);
/// Logical size of the session indicator (HUD): one figure shared by its spec, its fixed
/// options and the exact client fit (SIZE-01), so the three cannot drift apart.
pub const HUD_SIZE: (f32, f32) = (334.0, 68.0);
/// The panel shows at most five thumbnails; keep a small buffer so selecting
/// or reordering near the visible edge does not re-decode. Older entries keep
/// only metadata/paths in memory.
pub const PANEL_THUMB_CACHE_LIMIT: usize = 8;

/// Portable options of the panel window (WIN-01): recta, opaca y sin marco,
/// siempre encima y con el mínimo que deja respirar al modo compacto.
///
/// `transparent: false` y ninguna `undecorated_shadow`: el redondeo lo dibuja
/// el borde de la tarjeta de `panel_view` y la silueta nativa se recorta con
/// `platform::round_window` al mismo radio. Vive en una función para que la
/// prueba global y la creación real no puedan divergir.
///
/// Con `start_hidden` el panel nace con `visible: false`: en Windows y X11 se
/// crea oculto y en Wayland se difiere hasta el primer `show()` desde la
/// bandeja o el atajo. Así el inicio automático (`--background`) no muestra
/// ninguna ventana.
pub fn panel_window_options(start_hidden: bool) -> WindowOptions {
    let mut options = WindowOptions::default();
    options.borderless = true;
    options.transparent = false;
    options.always_on_top = true;
    options.resizable = false;
    options.visible = !start_hidden;
    options.min_size = Some(PANEL_MIN_SIZE);
    options
}

/// Opciones Win32 del panel: ventana de herramienta fuera de la barra de
/// tareas, sin activación al mostrarse y excluida de las capturas (la demo de
/// capturas debe poder fotografiar el panel).
pub fn panel_windows_options() -> WindowsWindowOptions {
    WindowsWindowOptions::default()
        .no_activate(true)
        .tool_window(true)
        .skip_taskbar(true)
        .exclude_from_capture(std::env::var_os("CAPTURADOR_DEMO").is_none())
}

/// Portable options of the session indicator (WIN-01): the same opaque
/// treatment as the panel, fixed at [`HUD_SIZE`] and hidden at birth.
pub fn hud_window_options() -> WindowOptions {
    let mut options = WindowOptions::default();
    options.borderless = true;
    options.transparent = false;
    options.always_on_top = true;
    options.resizable = false;
    options.visible = false;
    options.min_size = Some(HUD_SIZE);
    options
}

/// Opciones Win32 del HUD: indicador pasivo (sin activación, fuera de la barra
/// de tareas) que nunca debe salir en una captura.
pub fn hud_windows_options() -> WindowsWindowOptions {
    WindowsWindowOptions::default()
        .tool_window(true)
        .no_activate(true)
        .exclude_from_capture(true)
}

/// Opciones Win32 de Ajustes: ventana normal; la demo de capturas la abre sin
/// robar el foco.
///
/// A diferencia del resto de ventanas propias, Ajustes **sí** debe salir en
/// las capturas (decisión explícita del usuario), así que no pide
/// `WDA_EXCLUDEFROMCAPTURE`; la exclusión del panel, HUD, galería, aviso y pin
/// no se toca.
pub fn settings_windows_options(demo_open_settings: bool) -> WindowsWindowOptions {
    WindowsWindowOptions::default().no_activate(demo_open_settings)
}
