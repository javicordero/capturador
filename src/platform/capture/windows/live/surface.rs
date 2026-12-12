//! Superficie de lectura exclusiva de una sesión. El DIB se reutiliza hasta
//! que cambia el tamaño de la ventana o termina la captura.

use super::{Dib, Frame, HWND, RectI, check_snapshot_size, os_error};
use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, GdiFlush, GetDC, ReleaseDC, SRCCOPY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

/// `HDC` de cliente prestado; `ReleaseDC` en `Drop`.
struct ClientDc {
    hwnd: HWND,
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
}

impl Drop for ClientDc {
    fn drop(&mut self) {
        // SAFETY: `dc` came from `GetDC(self.hwnd)` on this thread and is released once.
        unsafe { ReleaseDC(self.hwnd, self.dc) };
    }
}

/// Rectángulo del área de cliente en coordenadas de pantalla (píxeles físicos).
pub(super) fn client_screen_rect(hwnd: HWND) -> Result<RectI, String> {
    let mut client = RECT::default();
    // SAFETY: `hwnd` is a live window; `client` is a valid out-param.
    if unsafe { GetClientRect(hwnd, &mut client) } == 0 {
        return Err(os_error("GetClientRect de la ventana objetivo falló"));
    }
    let mut origin = POINT { x: 0, y: 0 };
    // SAFETY: `hwnd` is live; `origin` is a valid in/out point (0,0) in client space.
    if unsafe { ClientToScreen(hwnd, &mut origin) } == 0 {
        return Err(os_error("ClientToScreen de la ventana objetivo falló"));
    }
    let right = i64::from(origin.x) + i64::from(client.right - client.left);
    let bottom = i64::from(origin.y) + i64::from(client.bottom - client.top);
    let right = i32::try_from(right)
        .map_err(|_| "El área de cliente de la ventana objetivo desborda i32".to_string())?;
    let bottom = i32::try_from(bottom)
        .map_err(|_| "El área de cliente de la ventana objetivo desborda i32".to_string())?;
    let rect = RectI::new(origin.x, origin.y, right, bottom);
    if rect.is_empty() {
        return Err("La ventana objetivo no tiene área de cliente visible.".to_string());
    }
    Ok(rect)
}

impl ClientDc {
    fn acquire(hwnd: HWND) -> Result<Self, String> {
        // SAFETY: el DC se libera en Drop en este mismo hilo.
        let dc = unsafe { GetDC(hwnd) };
        if dc.is_null() {
            return Err(os_error("GetDC de la ventana objetivo falló"));
        }
        Ok(Self { hwnd, dc })
    }
}

pub(super) struct Surface {
    hwnd: HWND,
    dib: Dib,
}

impl Surface {
    pub(super) fn new(hwnd: HWND, width: u32, height: u32) -> Result<Self, String> {
        check_snapshot_size(width, height)?;
        let source = ClientDc::acquire(hwnd)?;
        Ok(Self {
            hwnd,
            dib: Dib::new_blank(source.dc, width, height)?,
        })
    }

    /// El préstamo termina antes del siguiente BitBlt. Solo el acumulador
    /// retiene los píxeles que pasan a formar parte de la captura.
    pub(super) fn sample(&mut self) -> Result<Frame<&[u8]>, String> {
        let source = ClientDc::acquire(self.hwnd)?;
        let (width, height) = (self.dib.width(), self.dib.height());
        // SAFETY: new_blank validó ambas dimensiones como i32 y posee el DC.
        let ok = unsafe {
            BitBlt(
                self.dib.dc(),
                0,
                0,
                width as i32,
                height as i32,
                source.dc,
                0,
                0,
                SRCCOPY,
            )
        };
        if ok == 0 || unsafe { GdiFlush() } == 0 {
            return Err(os_error("No se pudo leer el área de cliente"));
        }
        // SAFETY: new_blank comprobó longitud, bits no nulos y formato top-down.
        // GDI terminó de escribir y &mut self impide otro acceso al DIB.
        let pixels = unsafe {
            std::slice::from_raw_parts_mut(
                self.dib.bits().cast::<u8>(),
                width as usize * height as usize * 4,
            )
        };
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        Frame::new(width, height, &*pixels).map_err(|error| error.to_string())
    }
}
