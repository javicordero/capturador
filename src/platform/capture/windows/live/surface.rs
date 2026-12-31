//! Superficie de lectura exclusiva de una sesión. El DIB se reutiliza hasta
//! que cambia el tamaño de la ventana o termina la captura.

use super::super::hdr::WindowFrames;
use super::{Dib, Frame, HWND, RectI, check_snapshot_size, os_error};
use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, GdiFlush, GetDC, ReleaseDC, SRCCOPY,
};
use windows_sys::Win32::Storage::Xps::{PW_CLIENTONLY, PrintWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, PW_RENDERFULLCONTENT};

/// `PW_CLIENTONLY | PW_RENDERFULLCONTENT`: solo el área de cliente y el
/// contenido compuesto completo (ventanas aceleradas como Chrome).
const PRINT_CLIENT_FULL: u32 = PW_CLIENTONLY | PW_RENDERFULLCONTENT;

/// Lector de píxeles de la superficie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reader {
    /// `BitBlt` del DC de la ventana: rápido y fiel en ventanas GDI.
    BitBlt,
    /// `PrintWindow` con contenido compuesto: necesario cuando el DC de la
    /// ventana no entrega píxeles (ventanas aceleradas por GPU).
    PrintWindow,
}

/// Decide si una muestra negra de `BitBlt` pasa a `PrintWindow`.
///
/// Solo se cambia cuando `PrintWindow` funciona y devuelve contenido: un
/// frame legítimamente negro (o una ventana que tampoco responde) conserva el
/// lector actual y no gasta el intento en cada muestra.
fn upgrade_reader(reader: Reader, blit_black: bool, print_ok: bool, print_black: bool) -> Reader {
    if reader == Reader::BitBlt && blit_black && print_ok && !print_black {
        Reader::PrintWindow
    } else {
        reader
    }
}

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
pub(in crate::platform::capture::windows) fn client_screen_rect(
    hwnd: HWND,
) -> Result<RectI, String> {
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

pub(in crate::platform::capture::windows) struct Surface {
    hwnd: HWND,
    dib: Dib,
    reader: Reader,
    /// Lectura en coma flotante cuando el monitor está en HDR; sustituye a
    /// ambos lectores GDI, que no respetan el blanco SDR.
    hdr: Option<WindowFrames>,
}

impl Surface {
    pub(in crate::platform::capture::windows) fn new(
        hwnd: HWND,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        check_snapshot_size(width, height)?;
        let source = ClientDc::acquire(hwnd)?;
        let client = client_screen_rect(hwnd)?;
        let same_size = (client.width_u32(), client.height_u32()) == (width, height);
        Ok(Self {
            hwnd,
            dib: Dib::new_blank(source.dc, width, height)?,
            reader: Reader::BitBlt,
            hdr: same_size
                .then(|| WindowFrames::open(hwnd, client))
                .flatten(),
        })
    }

    /// Filas inferiores de cada muestra que solo valen para la última.
    pub(in crate::platform::capture::windows) fn footer(&self) -> u32 {
        self.hdr.as_ref().map_or(0, WindowFrames::footer)
    }

    #[cfg(test)]
    pub(in crate::platform::capture::windows) fn reads_hdr(&self) -> bool {
        self.hdr.is_some()
    }

    /// Lleva al DIB el último fotograma HDR. `false` si se lee por GDI.
    fn copy_hdr(&mut self) -> Result<bool, String> {
        let Some(frames) = &mut self.hdr else {
            return Ok(false);
        };
        let client = client_screen_rect(self.hwnd)?;
        let (width, height) = (self.dib.width(), self.dib.height());
        if (client.width_u32(), client.height_u32()) == (width, height) {
            // Un fallo suelto (la ventana está cambiando de tamaño) conserva el
            // fotograma anterior: mezclar GDI a mitad cambiaría los colores.
            let _ = frames.read(client);
        }
        let pixels = frames.pixels();
        // SAFETY: new_blank comprobó longitud, bits no nulos y formato top-down;
        // &mut self impide otro acceso al DIB.
        let target =
            unsafe { std::slice::from_raw_parts_mut(self.dib.bits().cast::<u8>(), pixels.len()) };
        debug_assert_eq!(pixels.len(), width as usize * height as usize * 4);
        target.copy_from_slice(pixels);
        Ok(true)
    }

    #[cfg(test)]
    pub(super) fn reader(&self) -> Reader {
        self.reader
    }

    fn blit(&self, source: &ClientDc) -> i32 {
        let (width, height) = (self.dib.width(), self.dib.height());
        // SAFETY: new_blank validó ambas dimensiones como i32 y posee el DC.
        unsafe {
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
        }
    }

    fn print_client_full(&self) -> i32 {
        // SAFETY: el DIB es compatible con el DC de la ventana y `PrintWindow`
        // solo escribe en él durante la llamada.
        unsafe { PrintWindow(self.hwnd, self.dib.dc(), PRINT_CLIENT_FULL) }
    }

    /// ¿La muestra actual no tiene ningún píxel con color (todo negro)?
    ///
    /// `BitBlt` de una ventana acelerada deja el DIB a cero: ese es el caso que
    /// justifica probar `PrintWindow`.
    fn is_blank(&self) -> bool {
        let len = self.dib.width() as usize * self.dib.height() as usize * 4;
        // SAFETY: new_blank comprobó longitud, bits no nulos y formato top-down;
        // GDI terminó de escribir y &self impide otro acceso al DIB.
        let pixels = unsafe { std::slice::from_raw_parts(self.dib.bits().cast::<u8>(), len) };
        pixels
            .chunks_exact(4)
            .all(|pixel| pixel[0] == 0 && pixel[1] == 0 && pixel[2] == 0)
    }

    /// El préstamo termina antes del siguiente BitBlt. Solo el acumulador
    /// retiene los píxeles que pasan a formar parte de la captura.
    pub(in crate::platform::capture::windows) fn sample_bgra(
        &mut self,
    ) -> Result<&mut [u8], String> {
        if !self.copy_hdr()? {
            self.read_gdi()?;
        }
        let (width, height) = (self.dib.width(), self.dib.height());
        // SAFETY: new_blank comprobó longitud, bits no nulos y formato top-down.
        // GDI terminó de escribir y &mut self impide otro acceso al DIB.
        let pixels = unsafe {
            std::slice::from_raw_parts_mut(
                self.dib.bits().cast::<u8>(),
                width as usize * height as usize * 4,
            )
        };
        Ok(pixels)
    }

    fn read_gdi(&mut self) -> Result<(), String> {
        let source = ClientDc::acquire(self.hwnd)?;
        let ok = match self.reader {
            Reader::BitBlt => self.blit(&source),
            Reader::PrintWindow => {
                let printed = self.print_client_full();
                if printed != 0 {
                    printed
                } else {
                    // La ventana dejó de responder a PrintWindow: no repetir
                    // el intento en cada muestra.
                    self.reader = Reader::BitBlt;
                    self.blit(&source)
                }
            }
        };
        if ok == 0 || unsafe { GdiFlush() } == 0 {
            return Err(os_error("No se pudo leer el área de cliente"));
        }
        if self.reader == Reader::BitBlt && self.is_blank() {
            let print_ok = self.print_client_full() != 0 && unsafe { GdiFlush() } != 0;
            let print_black = !print_ok || self.is_blank();
            self.reader = upgrade_reader(self.reader, true, print_ok, print_black);
        }
        Ok(())
    }

    pub(super) fn sample(&mut self) -> Result<Frame<&[u8]>, String> {
        let (width, height) = (self.dib.width(), self.dib.height());
        let pixels = self.sample_bgra()?;
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        Frame::new(width, height, &*pixels).map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_black_blit_upgrades_only_when_print_window_has_content() {
        // DC de ventana acelerada y PrintWindow con contenido: se cambia.
        assert_eq!(
            upgrade_reader(Reader::BitBlt, true, true, false),
            Reader::PrintWindow
        );
        // BitBlt con contenido: nunca se cambia.
        assert_eq!(
            upgrade_reader(Reader::BitBlt, false, true, false),
            Reader::BitBlt
        );
        // PrintWindow falla o también está negro: se conserva BitBlt.
        assert_eq!(
            upgrade_reader(Reader::BitBlt, true, false, true),
            Reader::BitBlt
        );
        assert_eq!(
            upgrade_reader(Reader::BitBlt, true, true, true),
            Reader::BitBlt
        );
        // Ya en PrintWindow no hay vuelta atrás por esta vía.
        assert_eq!(
            upgrade_reader(Reader::PrintWindow, true, true, false),
            Reader::PrintWindow
        );
    }
}
