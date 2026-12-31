//! Lectura continua de una ventana en un monitor HDR, para la captura con
//! scroll.
//!
//! GDI y `PrintWindow` tampoco respetan el blanco SDR en las ventanas que
//! dibujan en HDR. Windows.Graphics.Capture entrega la ventana compuesta en
//! coma flotante, sin lo que tenga encima ni el puntero.
//!
//! La curva se elige con el primer fotograma y no cambia: si dependiera de lo
//! que asoma en cada muestra, la misma fila saldría distinta y no se podría
//! unir con la anterior.
//!
//! El fotograma trae también las esquinas redondeadas y el borde de la ventana.
//! Se rellenan con el contenido vecino, y [`WindowFrames::footer`] dice cuántas
//! filas de abajo conviene sustituir al llegar las limpias.

use std::mem::size_of;
use std::time::{Duration, Instant};

use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::{ID3D11Multithread, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::core::{Error, Interface, Result, factory};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromWindow,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, GetWindowThreadProcessId};

use super::*;

/// Espera del primer fotograma; agotarla deja la ventana con GDI.
const FIRST_FRAME: Duration = Duration::from_millis(500);
/// Radio de las esquinas de Windows 11, con margen, y grosor de su borde
/// suavizado, a 96 ppp.
const CORNER: f32 = 10.0;
const BORDER: f32 = 2.0;

pub(crate) struct WindowFrames {
    hwnd: windows_sys::Win32::Foundation::HWND,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    white: f32,
    tables: Tables,
    curve: Option<Curve>,
    /// Último fotograma (BGRX) del área de cliente.
    pixels: Vec<u8>,
    scale: f32,
    footer: u32,
}

impl Drop for WindowFrames {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

impl WindowFrames {
    /// Abre la lectura de `hwnd` y espera su primer fotograma. `None` si su
    /// monitor no está en HDR o Windows no la entrega.
    pub(crate) fn open(hwnd: windows_sys::Win32::Foundation::HWND, client: RectI) -> Option<Self> {
        // Cerrar la captura de una ventana propia ya destruida bloquea el hilo
        // que la creó. Desde otro hilo no ocurre.
        // SAFETY: consultas sin punteros retenidos; se admite el nulo.
        if unsafe { GetWindowThreadProcessId(hwnd, std::ptr::null_mut()) == GetCurrentThreadId() } {
            return None;
        }
        let display = display_of(hwnd)?;
        let mut frames = Self::start(hwnd, &display).ok()?;
        let started = Instant::now();
        while started.elapsed() < FIRST_FRAME {
            match frames.read(client) {
                Ok(true) => return Some(frames),
                Ok(false) => std::thread::sleep(Duration::from_millis(2)),
                Err(_) => return None,
            }
        }
        None
    }

    fn start(hwnd: windows_sys::Win32::Foundation::HWND, display: &HdrDisplay) -> Result<Self> {
        let (device, context) = create_device(&adapter_of(display)?)?;
        // El grupo de fotogramas usa el dispositivo desde sus propios hilos.
        // SAFETY: interfaz viva; solo activa el bloqueo interno de D3D.
        let _ = unsafe {
            device
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true)
        };
        let dxgi: IDXGIDevice = device.cast()?;
        // SAFETY: `dxgi` es un dispositivo vivo; el resultado es un objeto propio.
        let winrt: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }?.cast()?;
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: un `HWND` no válido devuelve error.
        let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(HWND(hwnd)) }?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt,
            DirectXPixelFormat::R16G16B16A16Float,
            2,
            item.Size()?,
        )?;
        let session = pool.CreateCaptureSession(&item)?;
        session.SetIsCursorCaptureEnabled(false)?;
        // Windows 10 no permite quitar el borde amarillo; no sale en la imagen.
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture()?;
        Ok(Self {
            hwnd,
            device,
            context,
            pool,
            session,
            white: display.white,
            tables: Tables::new(display.white),
            curve: None,
            pixels: Vec::new(),
            // SAFETY: un `HWND` no válido devuelve 0, que se trata como 96.
            scale: unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0,
            footer: 0,
        })
    }

    pub(crate) fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Filas inferiores alteradas por las esquinas y el borde de la ventana.
    pub(crate) fn footer(&self) -> u32 {
        self.footer
    }

    /// Lee el último fotograma. `false` si la ventana no ha cambiado desde la
    /// lectura anterior, que se conserva.
    pub(crate) fn read(&mut self, client: RectI) -> Result<bool> {
        let mut latest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            latest = Some(frame);
        }
        let Some(frame) = latest else {
            return Ok(false);
        };
        let size = frame.ContentSize()?;
        let origin =
            frame_origin(self.hwnd, size.Width, size.Height).ok_or_else(Error::from_thread)?;
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: `access` está viva y la textura pertenece a `frame`.
        let texture: ID3D11Texture2D = unsafe { access.GetInterface() }?;
        let native = RectI::new(
            client.left - origin.x,
            client.top - origin.y,
            client.right - origin.x,
            client.bottom - origin.y,
        );
        let zone = map_zone(
            &texture,
            native,
            client,
            Rotation::None,
            self.white,
            &self.device,
            &self.context,
        )?;
        let curve = *self.curve.get_or_insert_with(|| zone.curve(&self.tables));
        let corner = PointI::new(client.left, client.top);
        let (width, height) = (client.width() as usize, client.height() as usize);
        self.pixels.resize(width * height * 4, 0);
        zone.write_with(&self.tables, curve, &mut self.pixels, width, corner);
        let source = zone.pixels();
        // SAFETY: las cuatro esquinas pertenecen a la zona, que no está vacía.
        let cut = [
            (0, 0),
            (width - 1, 0),
            (0, height - 1),
            (width - 1, height - 1),
        ]
        .map(|(x, y)| unsafe { source.get(x, y) }[3] != HALF_ONE);
        fill_corners(&mut self.pixels, width, cut, self.scale);
        // Aun con esquinas rectas, el borde puede teñir la última fila.
        let rounded = cut[2] || cut[3];
        let footer = if rounded { CORNER } else { BORDER } * self.scale;
        self.footer = (footer.ceil() as u32).min(height as u32 / 4);
        Ok(true)
    }
}

/// Extiende cada fila sobre las esquinas recortadas `cut`: superior izquierda,
/// superior derecha, inferior izquierda e inferior derecha.
fn fill_corners(pixels: &mut [u8], width: usize, cut: [bool; 4], scale: f32) {
    let radius = CORNER * scale;
    let (rows, _) = pixels.as_chunks_mut::<4>();
    let height = rows.len() / width;
    for edge in 0..(radius.ceil() as usize).min(height / 2) {
        let rise = radius - edge as f32 - 0.5;
        let inset = radius - (radius * radius - rise * rise).max(0.0).sqrt() + BORDER * scale;
        let inset = (inset.ceil() as usize).min(width / 2);
        for (y, [left, right]) in [
            (edge, [cut[0], cut[1]]),
            (height - 1 - edge, [cut[2], cut[3]]),
        ] {
            let row = &mut rows[y * width..(y + 1) * width];
            if left {
                let inner = row[inset];
                row[..inset].fill(inner);
            }
            if right {
                let inner = row[width - 1 - inset];
                row[width - inset..].fill(inner);
            }
        }
    }
}

/// Monitor HDR en el que está la ventana.
fn display_of(hwnd: windows_sys::Win32::Foundation::HWND) -> Option<HdrDisplay> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `info` declara su tamaño ampliado y vive durante la llamada; un
    // `HWND` no válido da el monitor más cercano.
    let known = unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, (&raw mut info).cast()) != 0
    };
    hdr_displays()
        .into_iter()
        .find(|display| known && display.name == info.szDevice)
}

fn adapter_of(display: &HdrDisplay) -> Result<IDXGIAdapter1> {
    // SAFETY: función sin precondiciones; el resultado es un objeto COM propio.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }?;
    // SAFETY: enumerar por índice hasta el primer error es el uso documentado.
    (0..)
        .map_while(|index| unsafe { factory.EnumAdapters1(index) }.ok())
        .find(|adapter| {
            // SAFETY: ídem.
            (0..)
                .map_while(|index| unsafe { adapter.EnumOutputs(index) }.ok())
                .filter_map(|output| unsafe { output.GetDesc() }.ok())
                .any(|desc| desc.DeviceName == display.name)
        })
        .ok_or_else(Error::from_thread)
}

/// Punto de pantalla de la esquina del fotograma. Windows recorta la ventana a
/// su marco visible, sin la sombra; si el tamaño no casa, no se adivina.
fn frame_origin(
    hwnd: windows_sys::Win32::Foundation::HWND,
    width: i32,
    height: i32,
) -> Option<PointI> {
    let (mut visible, mut whole) = (RECT::default(), RECT::default());
    // SAFETY: ambos punteros son válidos y el tamaño declarado es el de `RECT`.
    let known = unsafe {
        [
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&raw mut visible).cast(),
                size_of::<RECT>() as u32,
            ) == 0,
            GetWindowRect(hwnd, &mut whole) != 0,
        ]
    };
    [visible, whole]
        .into_iter()
        .zip(known)
        .find(|(rect, known)| {
            *known && rect.right - rect.left == width && rect.bottom - rect.top == height
        })
        .map(|(rect, _)| PointI::new(rect.left, rect.top))
}

#[cfg(test)]
pub(crate) mod tests;
