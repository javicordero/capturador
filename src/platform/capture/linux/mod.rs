//! Linux: X11 nativo y portal Screenshot en Wayland, según la sesión.
//!
//! Todo lo puro vive en este `mod.rs` y se prueba en cualquier host (Windows
//! incluido): normalización de monitores RandR, unión del escritorio con huecos y
//! coordenadas negativas, parseo EWMH (lista de ventanas, frame extents, tipos) y
//! conversión de la imagen ZPixmap del root a RGBA.
//!
//! ## Escala y DPI en X11
//!
//! El root de X11 está en píxeles físicos del servidor. Este backend **no aplica
//! ninguna escala**: cada rectángulo de RandR, EWMH o `GetImage` ya está en esas
//! unidades. `Xft.dpi` (o la escala que Rune lea para la UI) afecta a las métricas
//! de fuentes y a la colocación de ventanas de la interfaz, no a lo que el
//! servidor compone; el escalado fraccional de un compositor X11/XWayland llega
//! ya compuesto a `GetImage`. No se inventa un factor de DPI por ventana porque
//! X11 no lo tiene.
//!
//! ## Límites conocidos
//!
//! - Wayland: la selección depende del portal del escritorio.
//! - X11: `GetImage` del root devuelve lo que el servidor tiene compuesto; en
//!   modo ventana una ventana ocluida se captura ocluida, igual que el
//!   `BitBlt` de Windows. No hay sprite de cursor en la imagen.
//! - Una sesión Wayland que solo declare `DISPLAY` se detecta como X11 (ver
//!   `platform::session`): bajo XWayland `GetImage` solo ve las ventanas
//!   XWayland, no las nativas Wayland. Se documenta, no se finge.
//! - El origen del root es siempre `(0,0)`: a diferencia del escritorio virtual
//!   de Win32, los monitores X11 se colocan dentro del root y no hay coordenadas
//!   negativas de root. Sí puede haber monitores desplazados y huecos.

use super::geometry::{PointI, RectI, clamp_rect, rect_contains_i64, union_rects};
#[cfg(target_os = "linux")]
use super::{CaptureMode, Region};

#[cfg(target_os = "linux")]
mod wayland;

#[cfg(target_os = "linux")]
mod x11;

/// Dispatch de sesión: Wayland usa el portal, el resto intenta X11.
#[cfg(target_os = "linux")]
pub fn capture(mode: CaptureMode) -> Result<Option<Region>, String> {
    if crate::platform::session::current().is_wayland() {
        wayland::capture(mode)
    } else {
        x11::capture(mode)
    }
}

/// Selección interactiva de región (misma regla de dispatch).
#[cfg(target_os = "linux")]
pub fn select_region() -> Result<Option<Region>, String> {
    capture(CaptureMode::Region)
}

/// El panel reutiliza su bucle Rune. Este punto de entrada es para la CLI.
#[cfg(target_os = "linux")]
pub fn live_capture() -> Result<Option<Region>, String> {
    crate::ui::scroll::standalone()
}
/// Captura con scroll por borde inferior en X11 nativo: overlay real sobre
/// la pantalla y rueda sintética (XTEST) mientras el arrastre se mantiene
/// en el borde inferior. Devuelve None cuando no aplica (sesión Wayland
/// u otro entorno, o sin la extensión XTEST) para degradar al flujo
/// ScreenCast manual, que no inyecta nada.
#[cfg(target_os = "linux")]
pub fn try_x11_scroll() -> Option<Result<Option<Region>, String>> {
    if crate::platform::session::current().is_wayland() || !x11::scroll_supported() {
        return None;
    }
    Some(x11::scroll_capture())
}

/// Marca de diagnóstico: no-op en Linux (la sonda QPC es de Windows).
#[cfg(target_os = "linux")]
pub fn diag_mark_external(name: &'static str) {
    if !crate::platform::session::current().is_wayland() {
        x11::diag_mark_external(name);
    }
}

// ---------------------------------------------------------------------------
// Geometría RandR (pura)
// ---------------------------------------------------------------------------

/// Un monitor tal y como lo reporta RandR: origen `i16` y tamaño `u16`.
///
/// Se convierte a [`RectI`] (i32) antes de cualquier operación para no repetir
/// el rango limitado del protocolo en la lógica.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MonitorGeometry {
    pub(crate) x: i16,
    pub(crate) y: i16,
    pub(crate) width: u16,
    pub(crate) height: u16,
    pub(crate) primary: bool,
}

impl MonitorGeometry {
    pub(crate) fn new(x: i16, y: i16, width: u16, height: u16, primary: bool) -> Self {
        Self {
            x,
            y,
            width,
            height,
            primary,
        }
    }

    /// Rectángulo half-open en píxeles del root.
    pub(crate) fn rect(self) -> RectI {
        RectI::new(
            i32::from(self.x),
            i32::from(self.y),
            i32::from(self.x) + i32::from(self.width),
            i32::from(self.y) + i32::from(self.height),
        )
    }
}

/// Rectángulos no vacíos de una lista RandR, en orden del servidor y sin
/// duplicados exactos (RandR puede repetir un monitor clonado).
pub(crate) fn monitor_rects(monitors: &[MonitorGeometry]) -> Vec<RectI> {
    let mut out: Vec<RectI> = Vec::with_capacity(monitors.len());
    for monitor in monitors {
        let rect = monitor.rect();
        if rect.is_empty() || out.contains(&rect) {
            continue;
        }
        out.push(rect);
    }
    out
}

/// Caja envolvente de los monitores: el escritorio X11 completo.
///
/// Es la unión con huecos incluidos y conserva orígenes negativos (un monitor a
/// la izquierda del primario). `None` sin monitores.
pub(crate) fn desktop_bounds(monitors: &[RectI]) -> Option<RectI> {
    monitors
        .iter()
        .copied()
        .filter(|rect| !rect.is_empty())
        .reduce(union_rects)
}

/// Monitor que contiene el punto (half-open); si el punto cae en un hueco o
/// fuera del escritorio, el más cercano por distancia al cuadrado.
pub(crate) fn monitor_at_or_nearest(monitors: &[RectI], point: PointI) -> Option<RectI> {
    if let Some(hit) = monitors
        .iter()
        .copied()
        .find(|rect| rect_contains_i64(*rect, i64::from(point.x), i64::from(point.y)))
    {
        return Some(hit);
    }
    monitors
        .iter()
        .copied()
        .filter(|rect| !rect.is_empty())
        .min_by_key(|rect| rect_distance_sq(*rect, point))
}

/// Distancia al cuadrado de un punto a un rectángulo (0 si está dentro).
///
/// Se mide al píxel más cercano del rectángulo half-open, así que un punto
/// justo en el borde derecho está a 1, no a 0. `i64` para no desbordar.
pub(crate) fn rect_distance_sq(rect: RectI, point: PointI) -> i64 {
    fn axis(lo: i64, hi: i64, value: i64) -> i64 {
        if value < lo {
            lo - value
        } else if value >= hi {
            value - hi + 1
        } else {
            0
        }
    }
    let dx = axis(
        i64::from(rect.left),
        i64::from(rect.right),
        i64::from(point.x),
    );
    let dy = axis(
        i64::from(rect.top),
        i64::from(rect.bottom),
        i64::from(point.y),
    );
    dx * dx + dy * dy
}

/// Monitor primario: manda la marca de RandR; sin ella, el primero no vacío.
pub(crate) fn primary_monitor(monitors: &[MonitorGeometry]) -> Option<RectI> {
    if let Some(primary) = monitors
        .iter()
        .find(|monitor| monitor.primary && !monitor.rect().is_empty())
    {
        return Some(primary.rect());
    }
    monitor_rects(monitors).first().copied()
}

/// Recorta un rectángulo (posiblemente negativo, p. ej. un marco de ventana) al
/// root `[0,width)×[0,height)`. Reutiliza [`clamp_rect`].
/// Zona inferior (px desde el borde inferior) que dispara el auto-scroll
/// al arrastrar en X11: puntero mantenido en el borde o más allá de él.
pub(crate) const EDGE_SCROLL_ZONE: i32 = 24;

/// Ticks de rueda sin filas nuevas antes de entregar el parcial cosido.
pub(crate) const EDGE_SCROLL_MAX_STALL_TICKS: u32 = 12;

/// Observaciones sin filas nuevas en modo rueda (~32 ms cada una,
/// unos 13 s) antes de entregar el parcial cosido.
pub(crate) const WHEEL_SCROLL_MAX_STALL_TICKS: u32 = 400;

/// Cómo se desplaza el contenido bajo la selección en X11: manteniendo el
/// arrastre en el borde inferior (rueda sintética) o girando la rueda real
/// del usuario durante el arrastre (tras reponer el primer giro, los siguientes
/// llegan directamente a la ventana bajo el puntero).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScrollDrive {
    Edge,
    Wheel,
}

/// Puro: ¿debe seguir la observación en modo rueda durante el arrastre?
/// Exige el botón primario pulsado y no agotar el presupuesto sin avance.
pub(crate) fn keep_wheel_scrolling(button_down: bool, stalled_ticks: u32) -> bool {
    button_down && stalled_ticks < WHEEL_SCROLL_MAX_STALL_TICKS
}

/// Puro: ¿el arrastre hacia abajo llega a la zona inferior del destino?
/// edge_bottom es el fondo de la ventana destino (o del root si no hay
/// ventana): la selección debe alcanzarlo y el puntero mantenerse en la
/// zona (últimas EDGE_SCROLL_ZONE px) o más allá. anchor es la esquina
/// inicial; arrastrar hacia abajo exige point.y mayor o igual que anchor.y.
pub(crate) fn bottom_edge_active(
    selection: RectI,
    anchor: PointI,
    point: PointI,
    edge_bottom: i32,
) -> bool {
    let zone_top = edge_bottom.saturating_sub(EDGE_SCROLL_ZONE);
    !selection.is_empty()
        && point.y >= anchor.y
        && selection.bottom >= zone_top
        && point.y >= zone_top
}

/// Puro: ¿debe seguir el auto-scroll por borde en el siguiente tick?
/// Exige botón primario pulsado, puntero en la zona inferior y que los
/// ticks no lleven EDGE_SCROLL_MAX_STALL_TICKS seguidos sin avanzar.
pub(crate) fn keep_edge_scrolling(
    selection: RectI,
    anchor: PointI,
    point: PointI,
    button_down: bool,
    stalled_ticks: u32,
    edge_bottom: i32,
) -> bool {
    button_down
        && stalled_ticks < EDGE_SCROLL_MAX_STALL_TICKS
        && bottom_edge_active(selection, anchor, point, edge_bottom)
}

pub(crate) fn clamp_to_root(rect: RectI, root_width: u16, root_height: u16) -> RectI {
    clamp_rect(rect, i32::from(root_width), i32::from(root_height))
}

// ---------------------------------------------------------------------------
// EWMH (puro)
// ---------------------------------------------------------------------------

/// Extensión del marco del gestor de ventanas: `_NET_FRAME_EXTENTS` es
/// `CARDINAL[4] = [left, right, top, bottom]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FrameExtents {
    pub(crate) left: i32,
    pub(crate) right: i32,
    pub(crate) top: i32,
    pub(crate) bottom: i32,
}

/// Lee `_NET_FRAME_EXTENTS`; valores ausentes son 0 y los que no caben en
/// `i32` saturan (nunca se envuelven).
pub(crate) fn frame_extents(values: &[u32]) -> FrameExtents {
    let field = |index: usize| {
        values
            .get(index)
            .copied()
            .map(|value| value.min(i32::MAX as u32) as i32)
            .unwrap_or(0)
    };
    FrameExtents {
        left: field(0),
        right: field(1),
        top: field(2),
        bottom: field(3),
    }
}

/// Rectángulo del marco (lo que el usuario ve) a partir del cliente y sus
/// extents. Aritmética saturante; el llamador lo recorta al root.
pub(crate) fn expand_to_frame(client: RectI, extents: FrameExtents) -> RectI {
    RectI::new(
        client.left.saturating_sub(extents.left),
        client.top.saturating_sub(extents.top),
        client.right.saturating_add(extents.right),
        client.bottom.saturating_add(extents.bottom),
    )
}

/// Payload de una propiedad de 32 bits según el orden de bytes del servidor.
///
/// X11 entrega las propiedades como palabras de 32 bits: `WINDOW`,
/// `CARDINAL` o `ATOM` se leen igual. Las palabras incompletas del final se
/// ignoran en vez de inventar un valor.
pub(crate) fn parse_cardinal32(bytes: &[u8], big_endian: bool) -> Vec<u32> {
    bytes
        .chunks_exact(4)
        .map(|word| {
            let word = [word[0], word[1], word[2], word[3]];
            if big_endian {
                u32::from_be_bytes(word)
            } else {
                u32::from_le_bytes(word)
            }
        })
        .collect()
}

/// Propiedades EWMH que descalifican una ventana como objetivo del picker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WindowFlags {
    pub(crate) desktop: bool,
    pub(crate) dock: bool,
    pub(crate) toolbar: bool,
    pub(crate) menu: bool,
    pub(crate) splash: bool,
    pub(crate) hidden: bool,
}

/// ¿Es una ventana que el usuario puede elegir?
///
/// Se excluyen las superficies del escritorio/shell (`DESKTOP`, `DOCK`,
/// `TOOLBAR`, `MENU`, `SPLASH`) y las ocultas (`_NET_WM_STATE_HIDDEN`), igual
/// que el picker de Windows excluye el shell y las minimizadas. Diálogos,
/// utilidades y ventanas normales sí son elegibles.
pub(crate) fn window_is_pickable(flags: WindowFlags) -> bool {
    !(flags.desktop || flags.dock || flags.toolbar || flags.menu || flags.splash || flags.hidden)
}

/// Orden de apilado de clientes, de abajo a arriba.
///
/// Usa `_NET_CLIENT_LIST_STACKING` cuando el gestor la publica; si no,
/// `_NET_CLIENT_LIST`. Descarta el id 0 y duplicados conservando el orden.
pub(crate) fn client_stacking(clients: &[u32], stacking: &[u32]) -> Vec<u32> {
    let source = if stacking.iter().any(|&id| id != 0) {
        stacking
    } else {
        clients
    };
    let mut out: Vec<u32> = Vec::with_capacity(source.len());
    for &id in source {
        if id != 0 && !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// Ventana más alta (última del orden de apilado) que contiene el punto.
pub(crate) fn window_under_pointer(windows: &[(u32, RectI)], point: PointI) -> Option<u32> {
    windows
        .iter()
        .rev()
        .find(|(_, rect)| rect_contains_i64(*rect, i64::from(point.x), i64::from(point.y)))
        .map(|(id, _)| *id)
}

/// Rectángulo de la etiqueta `WxH px` dentro de la pantalla.
///
/// Se coloca encima de la selección si cabe; si no, dentro bajo su borde
/// superior; siempre recortada a la pantalla. Rect vacío sin selección o sin
/// pantalla.
pub(crate) fn label_rect(
    selection: RectI,
    screen_width: u32,
    screen_height: u32,
    label_width: u32,
    label_height: u32,
) -> RectI {
    if selection.is_empty()
        || screen_width == 0
        || screen_height == 0
        || label_width == 0
        || label_height == 0
    {
        return RectI::new(0, 0, 0, 0);
    }
    let max_w = i32::try_from(screen_width).unwrap_or(i32::MAX);
    let max_h = i32::try_from(screen_height).unwrap_or(i32::MAX);
    let width = i32::try_from(label_width).unwrap_or(max_w).min(max_w);
    let height = i32::try_from(label_height).unwrap_or(max_h).min(max_h);

    let x = selection.left.clamp(0, max_w - width);
    let above = selection.top.saturating_sub(height).saturating_sub(2);
    let y = if above >= 0 {
        above
    } else {
        selection.top.saturating_add(2)
    }
    .clamp(0, max_h - height);
    RectI::new(x, y, x + width, y + height)
}

/// Crece un rectángulo por `by` píxeles en cada lado (saturante).
///
/// Lo usa el overlay para repintar borde y etiqueta al restaurar la zona
/// atenuada; un rectángulo vacío o un grosor no positivo se devuelven igual.
pub(crate) fn expand_rect(rect: RectI, by: i32) -> RectI {
    if rect.is_empty() || by <= 0 {
        return rect;
    }
    RectI::new(
        rect.left.saturating_sub(by),
        rect.top.saturating_sub(by),
        rect.right.saturating_add(by),
        rect.bottom.saturating_add(by),
    )
}

/// Cuatro rectángulos del borde de una selección (arriba, abajo, izquierda,
/// derecha), sin recortar a la pantalla: el llamador los recorta.
///
/// Los lados cortos se omiten para que un borde más grueso que la selección no
/// genere rectángulos invertidos.
pub(crate) fn outline_rects(selection: RectI, thickness: i32) -> Vec<RectI> {
    if selection.is_empty() || thickness <= 0 {
        return Vec::new();
    }
    let t = thickness.min(selection.width()).min(selection.height());
    let mut rects = vec![
        RectI::new(
            selection.left,
            selection.top,
            selection.right,
            selection.top + t,
        ),
        RectI::new(
            selection.left,
            selection.bottom - t,
            selection.right,
            selection.bottom,
        ),
        RectI::new(
            selection.left,
            selection.top + t,
            selection.left + t,
            selection.bottom - t,
        ),
        RectI::new(
            selection.right - t,
            selection.top + t,
            selection.right,
            selection.bottom - t,
        ),
    ];
    // En selecciones más finas que 2×t los lados cortos quedan vacíos: no se
    // pintan rectángulos invertidos.
    rects.retain(|rect| !rect.is_empty());
    rects
}

// ---------------------------------------------------------------------------
// Imagen X11 (pura)
// ---------------------------------------------------------------------------

/// Comprueba la profundidad y calcula el stride de fila de un ZPixmap.
///
/// X11 rellena cada fila hasta `scanline_pad` bits (el del formato de la
/// profundidad, normalmente 32). Solo se soportan 24 y 32 bpp, que son los que
/// expone un root típico; cualquier otro valor es `Err`, no una imagen torcida.
pub(crate) fn x11_stride(
    width: u32,
    bits_per_pixel: u8,
    scanline_pad: u8,
) -> Result<usize, String> {
    if !matches!(bits_per_pixel, 24 | 32) {
        return Err(format!(
            "Profundidad de pantalla no soportada: {bits_per_pixel} bits por píxel"
        ));
    }
    if scanline_pad == 0 || scanline_pad % 8 != 0 {
        return Err(format!(
            "Alineación de fila X11 no soportada: {scanline_pad} bits"
        ));
    }
    let bits = (width as usize)
        .checked_mul(bits_per_pixel as usize)
        .ok_or_else(|| "El ancho de la imagen X11 desborda usize".to_string())?;
    let pad = scanline_pad as usize;
    let padded = bits
        .div_ceil(pad)
        .checked_mul(pad)
        .ok_or_else(|| "El ancho de la imagen X11 desborda usize".to_string())?;
    Ok(padded / 8)
}

/// Convierte un ZPixmap nativo (`GetImage`) a RGBA opaco, recortando `rect`.
///
/// `data` son las filas completas de `image_width × image_height`, con el
/// relleno de `scanline_pad`; `rect` está en coordenadas de esa imagen. El
/// orden de bytes lo fija el servidor (`lsb_first`): 32 bpp LSB es BGRX y MSB
/// XRGB; 24 bpp LSB es BGR y MSB RGB. La salida es siempre opaca y top-down.
#[allow(clippy::too_many_arguments)]
pub(crate) fn x11_image_to_rgba(
    data: &[u8],
    image_width: u32,
    image_height: u32,
    bits_per_pixel: u8,
    lsb_first: bool,
    scanline_pad: u8,
    rect: RectI,
) -> Result<Vec<u8>, String> {
    let stride = x11_stride(image_width, bits_per_pixel, scanline_pad)?;
    let needed = stride
        .checked_mul(image_height as usize)
        .ok_or_else(|| "La imagen X11 desborda usize".to_string())?;
    if data.len() < needed {
        return Err(format!(
            "Imagen X11 incompleta: {} bytes < {needed} esperados",
            data.len()
        ));
    }
    let max_w = i32::try_from(image_width).unwrap_or(i32::MAX);
    let max_h = i32::try_from(image_height).unwrap_or(i32::MAX);
    if rect.is_empty() || rect.left < 0 || rect.top < 0 || rect.right > max_w || rect.bottom > max_h
    {
        return Err(format!(
            "El recorte {rect:?} no cabe en la imagen X11 {image_width}x{image_height}"
        ));
    }

    let bytes_per_pixel = (bits_per_pixel / 8) as usize;
    let out_w = rect.width_u32() as usize;
    let out_h = rect.height_u32() as usize;
    let out_len = out_w
        .checked_mul(out_h)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "El recorte X11 desborda usize".to_string())?;
    let mut out = vec![0u8; out_len];

    for row in 0..out_h {
        let src_row = (rect.top as usize + row) * stride;
        for col in 0..out_w {
            let s = src_row + (rect.left as usize + col) * bytes_per_pixel;
            let d = (row * out_w + col) * 4;
            let (red, green, blue) = match (bytes_per_pixel, lsb_first) {
                (4, true) => (data[s + 2], data[s + 1], data[s]),
                (4, false) => (data[s + 1], data[s + 2], data[s + 3]),
                (3, true) => (data[s + 2], data[s + 1], data[s]),
                (3, false) => (data[s], data[s + 1], data[s + 2]),
                _ => unreachable!("x11_stride ya validó 24/32 bpp"),
            };
            out[d] = red;
            out[d + 1] = green;
            out[d + 2] = blue;
            out[d + 3] = 255;
        }
    }
    Ok(out)
}

/// Oscurece in situ un buffer ZPixmap nativo (misma política que Windows:
/// brillo al 45 %). No toca el byte de relleno/alfa.
pub(crate) fn dim_x11_image(
    data: &mut [u8],
    bits_per_pixel: u8,
    lsb_first: bool,
) -> Result<(), String> {
    match bits_per_pixel {
        32 => {
            let (red, green, blue) = if lsb_first { (2, 1, 0) } else { (1, 2, 3) };
            for px in data.chunks_exact_mut(4) {
                px[red] = super::dim_channel(px[red]);
                px[green] = super::dim_channel(px[green]);
                px[blue] = super::dim_channel(px[blue]);
            }
            Ok(())
        }
        24 => {
            for px in data.chunks_exact_mut(3) {
                px[0] = super::dim_channel(px[0]);
                px[1] = super::dim_channel(px[1]);
                px[2] = super::dim_channel(px[2]);
            }
            Ok(())
        }
        other => Err(format!(
            "Profundidad de pantalla no soportada: {other} bits por píxel"
        )),
    }
}

/// Extrae `rect` de una imagen ZPixmap nativa conservando el relleno por fila.
///
/// Es lo que se reenvía con `PutImage` para restaurar o pintar una parte del
/// snapshot congelado sin reconstruir la imagen entera.
pub(crate) fn x11_sub_image(
    data: &[u8],
    image_width: u32,
    image_height: u32,
    bits_per_pixel: u8,
    scanline_pad: u8,
    rect: RectI,
) -> Result<Vec<u8>, String> {
    let stride = x11_stride(image_width, bits_per_pixel, scanline_pad)?;
    let needed = stride
        .checked_mul(image_height as usize)
        .ok_or_else(|| "La imagen X11 desborda usize".to_string())?;
    if data.len() < needed {
        return Err(format!(
            "Imagen X11 incompleta: {} bytes < {needed} esperados",
            data.len()
        ));
    }
    let max_w = i32::try_from(image_width).unwrap_or(i32::MAX);
    let max_h = i32::try_from(image_height).unwrap_or(i32::MAX);
    if rect.is_empty() || rect.left < 0 || rect.top < 0 || rect.right > max_w || rect.bottom > max_h
    {
        return Err(format!(
            "El recorte {rect:?} no cabe en la imagen X11 {image_width}x{image_height}"
        ));
    }
    let width = rect.width_u32();
    let out_stride = x11_stride(width, bits_per_pixel, scanline_pad)?;
    let bytes_per_pixel = (bits_per_pixel / 8) as usize;
    let row_bytes = (width as usize)
        .checked_mul(bytes_per_pixel)
        .ok_or_else(|| "El recorte X11 desborda usize".to_string())?;
    let mut out = vec![
        0u8;
        out_stride
            .checked_mul(rect.height_u32() as usize)
            .ok_or_else(|| "El recorte X11 desborda usize".to_string())?
    ];
    for row in 0..rect.height_u32() as usize {
        let src = (rect.top as usize + row) * stride + rect.left as usize * bytes_per_pixel;
        let dst = row * out_stride;
        out[dst..dst + row_bytes].copy_from_slice(&data[src..src + row_bytes]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i32, y: i32) -> PointI {
        PointI::new(x, y)
    }

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RectI {
        RectI::new(left, top, right, bottom)
    }

    // --- RandR --------------------------------------------------------------

    #[test]
    fn monitor_geometry_keeps_signed_origin_and_size() {
        let left = MonitorGeometry::new(-1920, 0, 1920, 1080, false);
        assert_eq!(left.rect(), r(-1920, 0, 0, 1080));
        let stacked = MonitorGeometry::new(0, -1080, 1920, 1080, true);
        assert_eq!(stacked.rect(), r(0, -1080, 1920, 0));
        // i16::MIN + u16::MAX sigue cabiendo en i32.
        let extreme = MonitorGeometry::new(i16::MIN, i16::MIN, u16::MAX, u16::MAX, false);
        assert_eq!(extreme.rect().left, -32768);
        assert_eq!(extreme.rect().right, 32767);
    }

    #[test]
    fn monitor_rects_drop_empty_and_exact_duplicates() {
        let monitors = [
            MonitorGeometry::new(0, 0, 1920, 1080, true),
            MonitorGeometry::new(0, 0, 1920, 1080, false), // clon
            MonitorGeometry::new(1920, 0, 0, 1080, false), // vacío
            MonitorGeometry::new(1920, 0, 1280, 1024, false),
        ];
        assert_eq!(
            monitor_rects(&monitors),
            vec![r(0, 0, 1920, 1080), r(1920, 0, 3200, 1024)]
        );
    }

    #[test]
    fn desktop_bounds_is_the_monitor_union_with_holes_and_negative_origin() {
        let monitors = [
            r(-1920, 0, -640, 1080),
            r(0, 0, 1920, 1080),
            r(1920, 200, 3840, 900),
        ];
        let bounds = desktop_bounds(&monitors).expect("hay monitores");
        assert_eq!(bounds, r(-1920, 0, 3840, 1080));
        // El hueco entre -640 y 0 queda dentro de la caja envolvente: se
        // conserva (negro al capturar), no se comprime.
        assert!(crate::platform::capture::virtual_screen_has_holes(
            PointI::new(-1920, 0),
            bounds.width_u32(),
            bounds.height_u32(),
            &monitors,
        ));
        assert_eq!(desktop_bounds(&[]), None);
        assert_eq!(desktop_bounds(&[r(5, 5, 5, 5)]), None);
    }

    #[test]
    fn monitor_at_or_nearest_prefers_containing_then_nearest() {
        let monitors = [r(0, 0, 100, 100), r(200, 0, 300, 100)];
        assert_eq!(
            monitor_at_or_nearest(&monitors, p(50, 50)),
            Some(monitors[0])
        );
        // Hueco 100..200: 150 está a 50 px del segundo (borde 200) y a 51 del
        // primero (último píxel 99), así que gana el segundo.
        assert_eq!(
            monitor_at_or_nearest(&monitors, p(150, 50)),
            Some(monitors[1])
        );
        assert_eq!(
            monitor_at_or_nearest(&monitors, p(400, 50)),
            Some(monitors[1])
        );
        // Empate exacto: con el segundo en 201, 150 está a 51 de ambos y
        // `min_by_key` conserva el primero.
        let tied = [r(0, 0, 100, 100), r(201, 0, 301, 100)];
        assert_eq!(monitor_at_or_nearest(&tied, p(150, 50)), Some(tied[0]));
        assert_eq!(monitor_at_or_nearest(&[], p(0, 0)), None);
    }

    #[test]
    fn rect_distance_is_zero_inside_and_counts_half_open_edges() {
        let rect = r(0, 0, 10, 10);
        assert_eq!(rect_distance_sq(rect, p(5, 5)), 0);
        assert_eq!(rect_distance_sq(rect, p(10, 5)), 1, "borde derecho: 1 px");
        assert_eq!(rect_distance_sq(rect, p(12, 5)), 9);
        assert_eq!(rect_distance_sq(rect, p(-1, -1)), 2);
        assert_eq!(rect_distance_sq(rect, p(-3, 12)), 9 + 9);
    }

    #[test]
    fn primary_monitor_respects_the_flag_and_falls_back_to_the_first() {
        let flagged = [
            MonitorGeometry::new(0, 0, 100, 100, false),
            MonitorGeometry::new(100, 0, 50, 50, true),
        ];
        assert_eq!(primary_monitor(&flagged), Some(r(100, 0, 150, 50)));
        let unflagged = [
            MonitorGeometry::new(10, 20, 30, 40, false),
            MonitorGeometry::new(100, 0, 50, 50, false),
        ];
        assert_eq!(primary_monitor(&unflagged), Some(r(10, 20, 40, 60)));
        assert_eq!(primary_monitor(&[]), None);
    }

    #[test]
    fn bottom_edge_triggers_only_on_downward_drag_at_the_lower_zone() {
        let selection = r(100, 100, 500, 400);
        let anchor = p(200, 150);
        assert!(bottom_edge_active(selection, anchor, p(300, 376), 400));
        assert!(bottom_edge_active(selection, anchor, p(300, 399), 400));
        assert!(bottom_edge_active(selection, anchor, p(300, 450), 400));
        assert!(!bottom_edge_active(selection, anchor, p(300, 375), 400));
        assert!(!bottom_edge_active(selection, anchor, p(300, 120), 400));
        assert!(!bottom_edge_active(r(0, 0, 0, 0), anchor, p(300, 390), 400));
        // Puntero en la zona pero la selección no alcanza el fondo: no dispara.
        assert!(!bottom_edge_active(
            r(100, 100, 500, 300),
            anchor,
            p(300, 390),
            400
        ));
    }

    #[test]
    fn keep_edge_scrolling_requires_button_zone_and_progress_budget() {
        let selection = r(100, 100, 500, 400);
        let anchor = p(200, 150);
        let edge = p(300, 390);
        assert!(keep_edge_scrolling(selection, anchor, edge, true, 0, 400));
        assert!(keep_edge_scrolling(
            selection,
            anchor,
            edge,
            true,
            EDGE_SCROLL_MAX_STALL_TICKS - 1,
            400
        ));
        assert!(!keep_edge_scrolling(selection, anchor, edge, false, 0, 400));
        assert!(!keep_edge_scrolling(
            selection,
            anchor,
            p(300, 200),
            true,
            0,
            400
        ));
        assert!(!keep_edge_scrolling(
            selection,
            anchor,
            edge,
            true,
            EDGE_SCROLL_MAX_STALL_TICKS,
            400
        ));
    }

    #[test]
    fn keep_wheel_scrolling_requires_button_and_progress_budget() {
        assert!(keep_wheel_scrolling(true, 0));
        assert!(keep_wheel_scrolling(true, WHEEL_SCROLL_MAX_STALL_TICKS - 1));
        assert!(!keep_wheel_scrolling(false, 0));
        assert!(!keep_wheel_scrolling(true, WHEEL_SCROLL_MAX_STALL_TICKS));
    }

    #[test]
    fn clamp_to_root_clips_frames_that_leave_the_screen() {
        assert_eq!(
            clamp_to_root(r(-10, -5, 100, 50), 1920, 1080),
            r(0, 0, 100, 50)
        );
        assert_eq!(
            clamp_to_root(r(1900, 1000, 2000, 1200), 1920, 1080),
            r(1900, 1000, 1920, 1080)
        );
        assert!(clamp_to_root(r(-100, -100, -10, -10), 1920, 1080).is_empty());
    }

    // --- EWMH ---------------------------------------------------------------

    #[test]
    fn frame_extents_reads_left_right_top_bottom_and_defaults() {
        assert_eq!(
            frame_extents(&[5, 6, 7, 8]),
            FrameExtents {
                left: 5,
                right: 6,
                top: 7,
                bottom: 8
            }
        );
        assert_eq!(frame_extents(&[]), FrameExtents::default());
        assert_eq!(frame_extents(&[9]).left, 9);
        assert_eq!(
            frame_extents(&[u32::MAX]).left,
            i32::MAX,
            "satura, no envuelve"
        );
    }

    #[test]
    fn expand_to_frame_grows_the_client_rect_and_saturates() {
        let client = r(100, 100, 300, 200);
        let extents = FrameExtents {
            left: 4,
            right: 4,
            top: 20,
            bottom: 4,
        };
        assert_eq!(expand_to_frame(client, extents), r(96, 80, 304, 204));
        let huge = FrameExtents {
            left: i32::MAX,
            right: i32::MAX,
            top: i32::MAX,
            bottom: i32::MAX,
        };
        let expanded = expand_to_frame(client, huge);
        assert_eq!(expanded.left, 100 - i32::MAX);
        assert_eq!(expanded.top, 100 - i32::MAX);
        assert_eq!(expanded.right, i32::MAX);
        assert_eq!(expanded.bottom, i32::MAX);
    }

    #[test]
    fn parse_cardinal32_honours_the_server_byte_order_and_ignores_partial_words() {
        let little = [1u8, 0, 0, 0, 2, 0, 0, 0, 9];
        assert_eq!(parse_cardinal32(&little, false), vec![1, 2]);
        let big = [0u8, 0, 0, 1, 0, 0, 0, 2, 9];
        assert_eq!(parse_cardinal32(&big, true), vec![1, 2]);
        assert_eq!(parse_cardinal32(&[], false), Vec::<u32>::new());
    }

    #[test]
    fn window_is_pickable_rejects_each_shell_flag_and_hidden() {
        assert!(window_is_pickable(WindowFlags::default()));
        for flags in [
            WindowFlags {
                desktop: true,
                ..WindowFlags::default()
            },
            WindowFlags {
                dock: true,
                ..WindowFlags::default()
            },
            WindowFlags {
                toolbar: true,
                ..WindowFlags::default()
            },
            WindowFlags {
                menu: true,
                ..WindowFlags::default()
            },
            WindowFlags {
                splash: true,
                ..WindowFlags::default()
            },
            WindowFlags {
                hidden: true,
                ..WindowFlags::default()
            },
        ] {
            assert!(!window_is_pickable(flags), "{flags:?} debe excluirse");
        }
    }

    #[test]
    fn client_stacking_prefers_stacking_and_drops_zero_and_duplicates() {
        let clients = [1, 2, 3];
        assert_eq!(client_stacking(&clients, &[]), vec![1, 2, 3]);
        assert_eq!(client_stacking(&clients, &[3, 0, 3, 1]), vec![3, 1]);
        // Una lista de apilado solo con ceros no gana a la de clientes.
        assert_eq!(client_stacking(&clients, &[0, 0]), vec![1, 2, 3]);
        assert_eq!(client_stacking(&[], &[]), Vec::<u32>::new());
    }

    #[test]
    fn window_under_pointer_returns_the_topmost_containing_window() {
        let windows = [
            (1, r(0, 0, 100, 100)),
            (2, r(50, 50, 150, 150)),
            (3, r(200, 0, 300, 100)),
        ];
        assert_eq!(window_under_pointer(&windows, p(10, 10)), Some(1));
        assert_eq!(window_under_pointer(&windows, p(75, 75)), Some(2));
        assert_eq!(window_under_pointer(&windows, p(250, 10)), Some(3));
        assert_eq!(window_under_pointer(&windows, p(120, 10)), None);
        assert_eq!(window_under_pointer(&[], p(0, 0)), None);
    }

    // --- Etiqueta y contorno ------------------------------------------------

    #[test]
    fn label_rect_sits_above_the_selection_when_there_is_room() {
        let label = label_rect(r(100, 100, 200, 200), 1920, 1080, 80, 17);
        assert_eq!(label, r(100, 81, 180, 98));
    }

    #[test]
    fn label_rect_moves_inside_near_the_top_edge() {
        let label = label_rect(r(100, 5, 200, 105), 1920, 1080, 80, 17);
        assert_eq!(
            label.top, 7,
            "sin sitio arriba, dentro bajo el borde superior"
        );
    }

    #[test]
    fn label_rect_clamps_horizontally_at_the_right_edge() {
        let label = label_rect(r(1900, 100, 1910, 200), 1920, 1080, 80, 17);
        assert_eq!(label.left, 1920 - 80);
        assert_eq!(label.right, 1920);
        // Cerca del borde inferior también se recorta verticalmente.
        let label = label_rect(r(100, 1070, 200, 1080), 1920, 1080, 80, 17);
        assert!(label.bottom <= 1080);
    }

    #[test]
    fn label_rect_is_empty_without_selection_or_screen() {
        assert!(label_rect(r(10, 10, 10, 20), 100, 100, 80, 17).is_empty());
        assert!(label_rect(r(10, 10, 20, 20), 0, 100, 80, 17).is_empty());
        assert!(label_rect(r(10, 10, 20, 20), 100, 0, 80, 17).is_empty());
        assert!(label_rect(r(10, 10, 20, 20), 100, 100, 0, 17).is_empty());
        assert!(label_rect(r(10, 10, 20, 20), 100, 100, 80, 0).is_empty());
    }

    #[test]
    fn expand_rect_grows_each_side_and_keeps_empty_rects() {
        assert_eq!(expand_rect(r(10, 20, 30, 40), 2), r(8, 18, 32, 42));
        assert_eq!(expand_rect(r(10, 20, 30, 40), 0), r(10, 20, 30, 40));
        assert_eq!(expand_rect(r(10, 20, 10, 40), 2), r(10, 20, 10, 40));
    }

    #[test]
    fn outline_rects_covers_every_edge_without_inverted_rectangles() {
        let selection = r(100, 100, 300, 200);
        let outline = outline_rects(selection, 2);
        assert_eq!(outline.len(), 4);
        assert!(outline.iter().all(|rect| !rect.is_empty()));
        // Cada rectángulo del borde cae dentro de la selección.
        for rect in &outline {
            assert!(rect.left >= selection.left && rect.right <= selection.right);
            assert!(rect.top >= selection.top && rect.bottom <= selection.bottom);
        }
        assert!(outline_rects(selection, 0).is_empty());
        assert!(outline_rects(r(10, 10, 10, 10), 2).is_empty());
        // Un borde mayor que la selección se recorta a su tamaño.
        let tiny = r(0, 0, 3, 1);
        assert!(outline_rects(tiny, 5).iter().all(|rect| !rect.is_empty()));
    }

    // --- Imagen X11 ---------------------------------------------------------

    #[test]
    fn x11_stride_pads_rows_to_scanline_pad_and_rejects_unknown_depths() {
        assert_eq!(x11_stride(3, 32, 32), Ok(12));
        assert_eq!(x11_stride(3, 24, 32), Ok(12), "9 bytes se rellenan a 12");
        assert_eq!(x11_stride(2, 24, 32), Ok(8));
        assert_eq!(x11_stride(4, 24, 16), Ok(12));
        assert!(x11_stride(1, 16, 32).is_err());
        assert!(x11_stride(1, 32, 0).is_err());
        assert!(x11_stride(1, 32, 7).is_err());
    }

    /// 32 bpp LSB (BGRX) de 3x2: el byte X alterna 0/0xA5 y nunca debe ser alfa.
    fn synthetic_bgrx(width: u32, height: u32) -> Vec<u8> {
        let mut data = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let at = ((y * width + x) * 4) as usize;
                data[at] = (x * 10 + y) as u8; // B
                data[at + 1] = (y * 10 + 1) as u8; // G
                data[at + 2] = (x + y + 2) as u8; // R
                data[at + 3] = if (x + y) % 2 == 0 { 0 } else { 0xA5 };
            }
        }
        data
    }

    #[test]
    fn x11_image_32bpp_lsb_matches_the_shared_bgra_crop_helper() {
        let (width, height) = (4u32, 3u32);
        let data = synthetic_bgrx(width, height);
        let rect = r(1, 1, 4, 3);
        let mine = x11_image_to_rgba(&data, width, height, 32, true, 32, rect).unwrap();
        let shared = super::super::crop_bgra_to_rgba(&data, width, height, rect).unwrap();
        assert_eq!(mine, shared);
        assert!(mine.as_chunks::<4>().0.iter().all(|px| px[3] == 255));
    }

    #[test]
    fn x11_image_honours_the_server_byte_order() {
        // 32 bpp MSB (XRGB): X se ignora, los canales se leen R,G,B.
        let data = [0u8, 1, 2, 3, 9, 10, 11, 12];
        let rgba = x11_image_to_rgba(&data, 2, 1, 32, false, 32, r(0, 0, 2, 1)).unwrap();
        assert_eq!(rgba, vec![1, 2, 3, 255, 10, 11, 12, 255]);
        // 24 bpp LSB es BGR y MSB es RGB.
        let data = [1u8, 2, 3, 4, 5, 6];
        assert_eq!(
            x11_image_to_rgba(&data, 2, 1, 24, true, 16, r(0, 0, 2, 1)).unwrap(),
            vec![3, 2, 1, 255, 6, 5, 4, 255]
        );
        assert_eq!(
            x11_image_to_rgba(&data, 2, 1, 24, false, 16, r(0, 0, 2, 1)).unwrap(),
            vec![1, 2, 3, 255, 4, 5, 6, 255]
        );
    }

    #[test]
    fn x11_image_24bpp_skips_row_padding() {
        // 3x2 a 24 bpp con scanline_pad 32: stride 12 (3 bytes de relleno).
        let mut data = vec![0u8; 24];
        for y in 0..2u32 {
            for x in 0..3u32 {
                let at = (y * 12 + x * 3) as usize;
                data[at] = (x + 1) as u8; // B
                data[at + 1] = (y + 1) as u8; // G
                data[at + 2] = 9; // R
            }
            // Relleno envenenado: si se leyera como píxel, se vería aquí.
            data[(y * 12 + 9) as usize] = 0xFF;
        }
        let rgba = x11_image_to_rgba(&data, 3, 2, 24, true, 32, r(0, 0, 3, 2)).unwrap();
        let px = |x: usize, y: usize| {
            let at = (y * 3 + x) * 4;
            [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
        };
        assert_eq!(px(0, 0), [9, 1, 1, 255]);
        assert_eq!(px(2, 0), [9, 1, 3, 255]);
        assert_eq!(px(0, 1), [9, 2, 1, 255]);
        assert_eq!(px(2, 1), [9, 2, 3, 255]);
    }

    #[test]
    fn x11_image_rejects_bad_buffers_rectangles_and_depths() {
        let data = vec![0u8; 4 * 4 * 4];
        // Longitud insuficiente para el stride calculado.
        assert!(x11_image_to_rgba(&data[..10], 4, 4, 32, true, 32, r(0, 0, 1, 1)).is_err());
        // Rectángulos vacíos, negativos o fuera de la imagen.
        for bad in [r(0, 0, 0, 0), r(-1, 0, 1, 1), r(0, 0, 5, 1), r(0, 0, 1, 5)] {
            assert!(x11_image_to_rgba(&data, 4, 4, 32, true, 32, bad).is_err());
        }
        // Profundidad no soportada.
        assert!(x11_image_to_rgba(&data, 4, 4, 16, true, 32, r(0, 0, 1, 1)).is_err());
        // Recorte válido en el borde exacto.
        assert!(x11_image_to_rgba(&data, 4, 4, 32, true, 32, r(3, 3, 4, 4)).is_ok());
    }

    #[test]
    fn dim_x11_image_darkens_color_channels_only() {
        let mut lsb = [100u8, 100, 100, 7];
        dim_x11_image(&mut lsb, 32, true).unwrap();
        assert_eq!(lsb, [45, 45, 45, 7], "el byte de relleno no se toca");

        let mut msb = [7u8, 100, 100, 100];
        dim_x11_image(&mut msb, 32, false).unwrap();
        assert_eq!(msb, [7, 45, 45, 45]);

        let mut rgb = [100u8, 50, 255];
        dim_x11_image(&mut rgb, 24, true).unwrap();
        assert_eq!(rgb, [45, 22, 114]);

        let mut unsupported = [0u8; 6];
        assert!(dim_x11_image(&mut unsupported, 16, true).is_err());
    }

    #[test]
    fn x11_sub_image_extracts_rows_and_keeps_row_padding() {
        // 4x3 a 32 bpp: cada píxel vale y*4+x en sus cuatro bytes.
        let mut data = vec![0u8; 4 * 3 * 4];
        for y in 0..3u32 {
            for x in 0..4u32 {
                let at = ((y * 4 + x) * 4) as usize;
                data[at..at + 4].fill((y * 4 + x) as u8);
            }
        }
        let sub = x11_sub_image(&data, 4, 3, 32, 32, r(1, 1, 3, 3)).unwrap();
        assert_eq!(sub.len(), 2 * 2 * 4);
        assert_eq!(&sub[0..4], &[5, 5, 5, 5]);
        assert_eq!(&sub[4..8], &[6, 6, 6, 6]);
        assert_eq!(&sub[8..12], &[9, 9, 9, 9]);
        assert_eq!(&sub[12..16], &[10, 10, 10, 10]);

        // 24 bpp: ancho 2 -> 6 bytes útiles, fila rellenada a 8.
        let mut data = vec![0u8; 16];
        data[0..6].copy_from_slice(&[1, 2, 3, 4, 5, 6]);
        let sub = x11_sub_image(&data, 2, 2, 24, 32, r(0, 0, 2, 1)).unwrap();
        assert_eq!(sub, vec![1, 2, 3, 4, 5, 6, 0, 0]);
        assert!(x11_sub_image(&data, 2, 2, 24, 32, r(0, 0, 3, 1)).is_err());
    }

    // --- Paridad del contrato ----------------------------------------------

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_backends_expose_the_capture_contract() {
        let _: fn(CaptureMode) -> Result<Option<Region>, String> = wayland::capture;
        let _: fn(CaptureMode) -> Result<Option<Region>, String> = x11::capture;
        let _: fn() -> Result<Option<Region>, String> = x11::select_region;
        let _: fn(&'static str) = x11::diag_mark_external;
        let _: fn(CaptureMode) -> Result<Option<Region>, String> = self::capture;
        let _: fn() -> Result<Option<Region>, String> = self::select_region;
        let _: fn(&'static str) = self::diag_mark_external;
    }
}
