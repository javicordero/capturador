//! Silueta redondeada de la ventana y sincronización con el compositor.

use rune::WindowHandle;
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::{
        Dwm::{
            DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
            DwmFlush, DwmSetWindowAttribute,
        },
        Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn},
    },
    UI::{
        HiDpi::GetDpiForWindow,
        WindowsAndMessaging::{GetWindowRect, IsWindow},
    },
};

use super::window::with_window_hwnd;
use crate::platform::geometry::{region_radius_px, round_region};

// ---------------------------------------------------------------------------
// Rounded window silhouette (FRAME-ROUND-01)
//
// Cada vista pinta una tarjeta redondeada encima de una raíz que llena todo el
// cliente. En una ventana opaca y sin marco eso deja un cuadrado exterior
// visible bajo el redondeo interior. DWM redondea las ventanas
// WS_POPUP + WS_EX_TOOLWINDOW en Windows 11 (`DWMWA_WINDOW_CORNER_PREFERENCE`):
// probado en Windows 11 26H2 a 175 %, el primer píxel de fondo aparece en la
// diagonal a 6 px, o sea un radio de ~20 px frente a los 21 px (12 pt) de la
// tarjeta. Pero ese radio es una preferencia del sistema que no se puede
// consultar ni fijar: a otra escala o versión la diferencia entre las dos
// curvas dejaría una banda visible, y Windows 10 no redondea en absoluto. La
// alternativa fiable en todas las versiones y para ventanas tool es una región
// de ventana con el radio exacto de la tarjeta.
// ---------------------------------------------------------------------------

/// Recorta la silueta nativa de `window` a un rectángulo redondeado de
/// `radius_pt` con `SetWindowRgn`, para que el relleno cuadrado de la raíz no
/// asome bajo la tarjeta redondeada.
///
/// Es idempotente y se puede reaplicar tras cada cambio de tamaño o de DPI: la
/// región va en píxeles físicos y Windows no la escala con la ventana. Debe
/// correr en el hilo de UI de Rune, el dueño de la ventana; una ventana cerrada
/// o una región rechazada devuelven `Err` sin pánico.
///
/// No se usa en ventanas con marco nativo (Ajustes): ahí DWM ya redondea el
/// marco con [`request_rounded_corners`] y una región recortaría la barra de
/// título.
pub fn round_window(window: &WindowHandle, radius_pt: f32) -> Result<(), String> {
    with_window_hwnd(window, |hwnd| {
        // SAFETY: read-only queries, one GDI region creation and one SetWindowRgn on a live
        // top-level window borrowed for this call, on the thread that owns it. On success the
        // system owns the region; only the failure path deletes it.
        unsafe {
            if IsWindow(hwnd) == 0 {
                return Err("La ventana ya no existe.".to_string());
            }
            let mut outer = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &mut outer) == 0 {
                return Err("Windows no pudo medir la ventana.".to_string());
            }
            let size = (outer.right - outer.left, outer.bottom - outer.top);
            let radius = region_radius_px(radius_pt, GetDpiForWindow(hwnd));
            let (width, height, diameter) = round_region(size, radius);
            let region = CreateRoundRectRgn(0, 0, width, height, diameter, diameter);
            if region.is_null() {
                return Err("Windows no pudo crear la región redondeada.".to_string());
            }
            if SetWindowRgn(hwnd, region, 1) == 0 {
                DeleteObject(region);
                return Err("Windows no pudo aplicar la región redondeada.".to_string());
            }
            // El borde nativo de 1 px (claro en tema claro incluso sobre una
            // tarjeta oscura) sería el único borde exterior que queda: se pide a
            // DWM que no lo pinte. En Windows 10 el atributo no existe y el
            // error se ignora: la región ya recorta la silueta.
            let none: u32 = DWMWA_COLOR_NONE;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR as u32,
                std::ptr::from_ref(&none).cast(),
                std::mem::size_of_val(&none) as u32,
            );
            Ok(())
        }
    })
}

/// Pide a DWM esquinas redondeadas para una ventana que conserva su marco
/// nativo (Ajustes).
///
/// Las ventanas sin marco usan [`round_window`]: DWM las redondea con un radio
/// del sistema que no se puede fijar ni consultar, así que no garantiza la
/// curva de la tarjeta. En Windows 10 el atributo no existe y DWM devuelve
/// error; el marco se queda cuadrado.
pub fn request_rounded_corners(window: &WindowHandle) -> Result<(), String> {
    with_window_hwnd(window, |hwnd| {
        let preference: i32 = DWMWCP_ROUND;
        // SAFETY: `preference` is a live i32 and the attribute expects exactly its size;
        // `hwnd` is a live top-level window borrowed on its own thread.
        let status = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                std::ptr::from_ref(&preference).cast(),
                std::mem::size_of_val(&preference) as u32,
            )
        };
        if status < 0 {
            Err(format!("DWM no redondeó la ventana ({status:#x})"))
        } else {
            Ok(())
        }
    })
}

pub fn sync_compositor() -> Result<(), String> {
    // SAFETY: no parameters; used on the background thread after hiding our surface.
    let status = unsafe { DwmFlush() };
    if status < 0 {
        Err(format!(
            "No se pudo sincronizar el escritorio ({status:#x})"
        ))
    } else {
        Ok(())
    }
}
