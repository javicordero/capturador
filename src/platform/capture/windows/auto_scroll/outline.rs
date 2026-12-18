//! Sombreado y marco independientes de los píxeles de la ventana capturada.
use super::*;
use crate::platform::capture::{dim_channel, wide};
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::SystemServices::{SS_CENTER, SS_CENTERIMAGE, SS_WHITERECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, LWA_ALPHA, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetWindowPos, SetWindowTextW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use super::super::live::WindowClass;
pub(super) struct Outline {
    shade: WindowClass,
    windows: Vec<HWND>,
    desktop: RectI,
    last: Option<RectI>,
    size: (i32, i64),
}

fn pieces(d: RectI, r: RectI) -> [RectI; 9] {
    let (l, t, b, right) = (r.left, r.top, r.bottom, r.right);
    let y = if t >= d.top + 30 { t - 30 } else { b + 3 };
    [
        RectI::new(d.left, d.top, d.right, t - 2),
        RectI::new(d.left, b + 2, d.right, d.bottom),
        RectI::new(d.left, t - 2, l - 2, b + 2),
        RectI::new(right + 2, t - 2, d.right, b + 2),
        RectI::new(l - 2, t - 2, right + 2, t),
        RectI::new(l - 2, b, right + 2, b + 2),
        RectI::new(l - 2, t, l, b),
        RectI::new(right, t, right + 2, b),
        RectI::new(l, y, l + 152, y + 26),
    ]
}
impl Outline {
    pub(super) fn new() -> Result<Self, String> {
        let d = super::super::modes::virtual_desktop_rect()?;
        use windows_sys::Win32::{
            Graphics::Gdi::{BLACK_BRUSH, GetStockObject},
            UI::WindowsAndMessaging::DefWindowProcW,
        };
        // SS_BLACKRECT usa el gris del tema. Con negro puro se conserva la
        // misma atenuación que en la imagen fija al iniciar el arrastre.
        let shade =
            WindowClass::with_background("CapturadorShade", Some(DefWindowProcW), unsafe {
                GetStockObject(BLACK_BRUSH)
            })?;
        let mut this = Self {
            shade,
            windows: Vec::with_capacity(9),
            desktop: RectI::new(
                d.left,
                d.top,
                d.left + d.width as i32,
                d.top + d.height as i32,
            ),
            last: None,
            size: (0, 0),
        };
        for i in 0..9 {
            let (style, alpha) = match i {
                0..=3 => (0, 255 - dim_channel(255)),
                4..=7 => (SS_WHITERECT, 255),
                _ => (SS_CENTER | SS_CENTERIMAGE, 255),
            };
            let (class, instance) = if i < 4 {
                (this.shade.name.as_ptr(), this.shade.instance)
            } else {
                (windows_sys::w!("STATIC"), null_mut())
            };
            // SAFETY: la clase registrada vive hasta destruir las franjas.
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_LAYERED
                        | WS_EX_TRANSPARENT
                        | WS_EX_NOACTIVATE
                        | WS_EX_TOOLWINDOW
                        | WS_EX_TOPMOST,
                    class,
                    null(),
                    WS_POPUP | style,
                    0,
                    0,
                    1,
                    1,
                    null_mut(),
                    null_mut(),
                    instance,
                    null(),
                )
            };
            if hwnd.is_null() {
                return Err(os_error("CreateWindowExW (marco)"));
            }
            this.windows.push(hwnd);
            // SAFETY: ventana propia viva hasta soltar el marco.
            if unsafe { SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA) } == 0 {
                return Err(os_error("SetLayeredWindowAttributes (marco)"));
            }
        }
        Ok(this)
    }
    pub(super) fn update(&mut self, rect: RectI, height: i64) -> Result<(), String> {
        if self.last != Some(rect) {
            let previous = self.last.map(|r| pieces(self.desktop, r));
            for (i, p) in pieces(self.desktop, rect).into_iter().enumerate() {
                if previous.is_some_and(|old| old[i] == p) {
                    continue;
                }
                let flags = SWP_NOACTIVATE
                    | SWP_NOZORDER
                    | if p.is_empty() {
                        SWP_HIDEWINDOW
                    } else {
                        SWP_SHOWWINDOW
                    };
                // SAFETY: ventanas propias; no se cambia el orden Z ni el foco.
                if unsafe {
                    SetWindowPos(
                        self.windows[i],
                        null_mut(),
                        p.left,
                        p.top,
                        p.width(),
                        p.height(),
                        flags,
                    )
                } == 0
                {
                    return Err(os_error("SetWindowPos (marco)"));
                }
            }
            self.last = Some(rect);
        }
        if self.size != (rect.width(), height) {
            self.size = (rect.width(), height);
            let label = wide(&format!("{} × {} px", rect.width(), height));
            // SAFETY: SetWindowTextW copia la cadena durante la llamada.
            unsafe {
                SetWindowTextW(self.windows[8], label.as_ptr());
            }
        }
        Ok(())
    }
}
impl Drop for Outline {
    fn drop(&mut self) {
        for &hwnd in &self.windows {
            // SAFETY: ventanas propias creadas en este hilo.
            unsafe {
                DestroyWindow(hwnd);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shade_and_white_border_leave_the_interior_clear() {
        let desktop = RectI::new(-200, -20, 150, 180);
        let crop = RectI::new(-121, 22, 44, 138);
        let parts = pieces(desktop, crop);
        for x in desktop.left..desktop.right {
            for y in desktop.top..desktop.bottom {
                let inside = |r: &&RectI| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
                let count = parts[..8].iter().filter(inside).count();
                assert_eq!(count, usize::from(!inside(&&crop)));
            }
        }
    }
}
