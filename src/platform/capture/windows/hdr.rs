//! Lectura de los monitores HDR para la captura.
//!
//! Con HDR activo el escritorio se compone en scRGB lineal (`1.0` = 80 nits) y
//! el blanco normal queda al nivel que fija «Brillo del contenido SDR». GDI
//! ignora ese nivel en las ventanas que dibujan en HDR: multiplica su brillo y
//! recorta lo que se pasa. Aquí se lee el escritorio compuesto en coma flotante
//! con Desktop Duplication, se divide por el blanco SDR y se codifica en sRGB.
//!
//! * Lo que cabe en SDR sale con su valor exacto.
//! * Lo que supera el blanco conserva el tono. Unas pocas luces sueltas se
//!   recortan al blanco para no tocar el resto; cuando ocupan buena parte del
//!   monitor (vídeo o juego) se comprimen para conservar su detalle.
//! * Los monitores sin HDR no pasan por aquí, y cualquier fallo (otra
//!   aplicación ocupa la duplicación, GPU híbrida, sin memoria) deja ese
//!   monitor con la lectura GDI de siempre.

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
    DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_TYPE,
    DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SDR_WHITE_LEVEL, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DisplayConfigGetDeviceInfo,
    GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{HMODULE, LUID};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_MODE_ROTATION,
    DXGI_MODE_ROTATION_ROTATE90, DXGI_MODE_ROTATION_ROTATE180, DXGI_MODE_ROTATION_ROTATE270,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_OUTDUPL_FRAME_INFO, DXGI_OUTPUT_DESC1, IDXGIAdapter1, IDXGIFactory1,
    IDXGIOutput5, IDXGIOutput6, IDXGIOutputDuplication,
};
use windows::core::Interface;

use super::super::{HdrImage, PointI, RectI};

/// Espera máxima por fotograma. Una duplicación nueva entrega el escritorio
/// actual enseguida; agotarla significa que ese monitor se queda con GDI.
const FRAME_TIMEOUT_MS: u32 = 250;
/// Las primeras entregas pueden traer solo el puntero, sin escritorio.
const FRAME_ATTEMPTS: usize = 3;
/// Bytes de un píxel `R16G16B16A16_FLOAT`.
const PIXEL: isize = 8;
/// `1.0` en medio flotante: alfa opaco.
const HALF_ONE: u16 = 0x3c00;
/// Margen sobre el blanco SDR antes de contar un píxel como luz HDR.
const OVER_WHITE: f32 = 1.02;
/// Entre estas proporciones de luces HDR se pasa de recortar a comprimir.
const COMPRESS_FROM: f32 = 0.02;
const COMPRESS_FULL: f32 = 0.20;
/// Codo de la curva a plena compresión, en luz lineal relativa al blanco.
const KNEE: f32 = 0.75;

// ---------------------------------------------------------------------------
// Color: puro, sin Win32
// ---------------------------------------------------------------------------

fn half_to_f32(bits: u16) -> f32 {
    let sign = if bits >> 15 == 1 { -1.0 } else { 1.0 };
    let exponent = i32::from((bits >> 10) & 31);
    let mantissa = f32::from(bits & 1023);
    match exponent {
        0 => sign * mantissa * 2f32.powi(-24),
        31 if mantissa != 0.0 => 0.0, // NaN: negro, nunca basura
        31 => sign * f32::INFINITY,
        _ => sign * (1.0 + mantissa / 1024.0) * 2f32.powi(exponent - 15),
    }
}

/// Medio flotante más próximo, sin signo: solo codifica luz.
fn f32_to_half(value: f32) -> u16 {
    if value < 2f32.powi(-14) {
        // Subnormales: pasos de 2^-24.
        return (value.max(0.0) * 2f32.powi(24)).round() as u16;
    }
    // El redondeo de la mantisa puede subir el exponente, que es lo correcto.
    let bits = value.min(65504.0).to_bits() + (1 << 12);
    ((bits >> 13) - ((127 - 15) << 10)) as u16
}

fn decode_srgb(byte: u8) -> f32 {
    let value = f32::from(byte) / 255.0;
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn encode_srgb(linear: f32) -> u8 {
    let linear = linear.clamp(0.0, 1.0);
    let encoded = if linear <= 0.003_130_8 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0 + 0.5) as u8
}

/// Curva que lleva `[0, peak]` a `[0, 1]`: identidad hasta `knee`, continua y
/// monótona a partir de ahí. Con `knee == 1` recorta al blanco.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Curve {
    knee: f32,
    peak: f32,
}

impl Curve {
    /// `share` es la proporción de píxeles por encima del blanco y `peak` el
    /// valor más alto, ambos relativos al blanco SDR.
    fn new(share: f32, peak: f32) -> Self {
        let t = ((share - COMPRESS_FROM) / (COMPRESS_FULL - COMPRESS_FROM)).clamp(0.0, 1.0);
        Self {
            knee: 1.0 - (1.0 - KNEE) * t,
            // Más de 125 × blanco supera los 10 000 nits de la señal HDR.
            peak: peak.clamp(1.0, 125.0),
        }
    }

    fn map(self, value: f32) -> f32 {
        if value <= self.knee {
            return value;
        }
        let room = 1.0 - self.knee;
        if room <= f32::EPSILON {
            return 1.0;
        }
        let peak = (self.peak - self.knee) / room;
        let x = ((value - self.knee) / room).min(peak);
        self.knee + room * x * (1.0 + x / (peak * peak)) / (1.0 + x)
    }
}

/// Tablas por monitor: evitan `powf` en los millones de píxeles del escritorio.
struct Tables {
    /// Medio flotante → luz relativa al blanco SDR (`1.0` = blanco).
    linear: Vec<f32>,
    /// Medio flotante → byte sRGB, para lo que cabe en SDR.
    direct: Vec<u8>,
    /// Luz `[0, 1]` en 16 bits → byte sRGB, para lo que pasa por la curva.
    encoded: Vec<u8>,
}

impl Tables {
    fn new(white: f32) -> Self {
        let linear: Vec<f32> = (0..=u16::MAX)
            .map(|bits| half_to_f32(bits) / white)
            .collect();
        Self {
            direct: linear.iter().map(|&value| encode_srgb(value)).collect(),
            encoded: (0..=u16::MAX)
                .map(|value| encode_srgb(f32::from(value) / 65535.0))
                .collect(),
            linear,
        }
    }

    fn brightest(&self, [r, g, b, _]: [u16; 4]) -> f32 {
        self.linear[usize::from(r)]
            .max(self.linear[usize::from(g)])
            .max(self.linear[usize::from(b)])
    }

    /// Píxel BGRX. Escalar los tres canales por igual conserva el tono, que un
    /// recorte por canal desviaría.
    fn bgrx(&self, pixel: [u16; 4], curve: Curve) -> [u8; 4] {
        let [r, g, b, _] = pixel.map(usize::from);
        let brightest = self.brightest(pixel);
        if brightest <= curve.knee {
            return [self.direct[b], self.direct[g], self.direct[r], 255];
        }
        let brightest = brightest.min(curve.peak.max(1.0));
        let scale = curve.map(brightest) / brightest;
        let encode = |channel: usize| {
            let value = (self.linear[channel].min(brightest) * scale).clamp(0.0, 1.0);
            self.encoded[(value * 65535.0 + 0.5) as usize]
        };
        [encode(b), encode(g), encode(r), 255]
    }
}

// ---------------------------------------------------------------------------
// Rotación: puro, sin Win32
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rotation {
    None,
    Quarter,
    Half,
    ThreeQuarters,
}

impl From<DXGI_MODE_ROTATION> for Rotation {
    fn from(rotation: DXGI_MODE_ROTATION) -> Self {
        match rotation {
            DXGI_MODE_ROTATION_ROTATE90 => Self::Quarter,
            DXGI_MODE_ROTATION_ROTATE180 => Self::Half,
            DXGI_MODE_ROTATION_ROTATE270 => Self::ThreeQuarters,
            _ => Self::None,
        }
    }
}

impl Rotation {
    /// Zona de la textura nativa que muestra `rect`, relativo a un monitor de
    /// `width × height` tal como se ve en el escritorio. La duplicación entrega
    /// los monitores girados en su orientación nativa.
    fn native(self, rect: RectI, width: i32, height: i32) -> RectI {
        let RectI {
            left,
            top,
            right,
            bottom,
        } = rect;
        match self {
            Self::None => rect,
            Self::Quarter => RectI::new(top, width - right, bottom, width - left),
            Self::Half => RectI::new(width - right, height - bottom, width - left, height - top),
            Self::ThreeQuarters => RectI::new(height - bottom, left, height - top, right),
        }
    }

    /// `(inicio, paso_x, paso_y)` en bytes para recorrer en orden de escritorio
    /// una zona nativa de `width × height` píxeles y `pitch` bytes por fila.
    fn steps(self, width: i32, height: i32, pitch: isize) -> (isize, isize, isize) {
        let last_column = (width as isize - 1) * PIXEL;
        let last_row = (height as isize - 1) * pitch;
        match self {
            Self::None => (0, PIXEL, pitch),
            Self::Quarter => (last_row, -pitch, PIXEL),
            Self::Half => (last_row + last_column, -PIXEL, -pitch),
            Self::ThreeQuarters => (last_column, pitch, -PIXEL),
        }
    }
}

// ---------------------------------------------------------------------------
// Monitores HDR y su nivel de blanco
// ---------------------------------------------------------------------------

struct HdrDisplay {
    /// Nombre GDI (`\\.\DISPLAY1`), igual que en DXGI.
    name: [u16; 32],
    /// Blanco SDR en unidades scRGB (`1.0` = 80 nits).
    white: f32,
}

fn device_info<T: Default>(
    kind: DISPLAYCONFIG_DEVICE_INFO_TYPE,
    adapter: LUID,
    id: u32,
    header: impl Fn(&mut T) -> &mut DISPLAYCONFIG_DEVICE_INFO_HEADER,
) -> Option<T> {
    let mut info = T::default();
    *header(&mut info) = DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: kind,
        size: size_of::<T>() as u32,
        adapterId: adapter,
        id,
    };
    // SAFETY: la cabecera es el primer campo de `T` y declara su tamaño exacto;
    // Windows escribe solo dentro de esos bytes durante la llamada.
    let status = unsafe { DisplayConfigGetDeviceInfo((&raw mut info).cast()) };
    (status == 0).then_some(info)
}

/// Monitores con color avanzado activo. Es la única consulta que paga un equipo
/// sin HDR: no carga DXGI ni crea dispositivo.
fn hdr_displays() -> Vec<HdrDisplay> {
    let (mut path_count, mut mode_count) = (0, 0);
    // SAFETY: ambos punteros de salida son válidos durante la llamada.
    if unsafe {
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
    }
    .is_err()
    {
        return Vec::new();
    }
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
    // SAFETY: los búferes tienen exactamente los elementos que declaran los
    // contadores, y Windows los actualiza con los que ha escrito.
    if unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            None,
        )
    }
    .is_err()
    {
        return Vec::new();
    }
    paths.truncate(path_count as usize);
    paths
        .iter()
        .filter_map(|path| {
            let (source, target) = (&path.sourceInfo, &path.targetInfo);
            let color = device_info::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(
                DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
                target.adapterId,
                target.id,
                |info| &mut info.header,
            )?;
            // SAFETY: la unión solo da otra vista de los mismos 32 bits.
            let enabled = unsafe { color.Anonymous.value } & 0b10 != 0;
            if !enabled {
                return None;
            }
            let white = device_info::<DISPLAYCONFIG_SDR_WHITE_LEVEL>(
                DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
                target.adapterId,
                target.id,
                |info| &mut info.header,
            )?;
            let name = device_info::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(
                DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                source.adapterId,
                source.id,
                |info| &mut info.header,
            )?;
            // 1000 = 80 nits. Sin un nivel creíble es mejor GDI que inventarlo.
            (white.SDRWhiteLevel > 0).then(|| HdrDisplay {
                name: name.viewGdiDeviceName,
                white: white.SDRWhiteLevel as f32 / 1000.0,
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Fotogramas
// ---------------------------------------------------------------------------

/// Zona de un monitor HDR ya leída y mapeada en memoria.
struct Frame {
    context: ID3D11DeviceContext,
    staging: ID3D11Texture2D,
    /// Zona cubierta, en coordenadas de pantalla.
    rect: RectI,
    white: f32,
    first: *const u8,
    step_x: isize,
    step_y: isize,
}

impl Drop for Frame {
    fn drop(&mut self) {
        // SAFETY: `staging` se mapeó una vez al construir y sigue viva; nadie
        // conserva punteros a sus bytes después de esto.
        unsafe { self.context.Unmap(&self.staging, 0) };
    }
}

/// Vista de solo lectura de los píxeles para los hilos de conversión.
#[derive(Clone, Copy)]
struct Pixels {
    first: *const u8,
    step_x: isize,
    step_y: isize,
}

// SAFETY: solo se leen bytes de una textura mapeada para lectura, que el
// `Frame` mantiene viva y sin escrituras mientras duran los hilos con ámbito.
unsafe impl Send for Pixels {}
// SAFETY: ídem; no hay mutabilidad interior.
unsafe impl Sync for Pixels {}

impl Pixels {
    /// # Safety
    /// `(x, y)` debe caer dentro de la zona del `Frame` de origen.
    unsafe fn get(self, x: usize, y: usize) -> [u16; 4] {
        // SAFETY: el llamador garantiza el rango y los pasos recorren la zona.
        unsafe {
            self.first
                .offset(x as isize * self.step_x + y as isize * self.step_y)
                .cast::<[u16; 4]>()
                .read()
        }
    }
}

impl Frame {
    fn pixels(&self) -> Pixels {
        Pixels {
            first: self.first,
            step_x: self.step_x,
            step_y: self.step_y,
        }
    }

    /// Proporción de luces HDR y valor más alto, en una muestra de 1 de cada 16.
    fn highlights(&self, tables: &Tables) -> (f32, f32) {
        let pixels = self.pixels();
        let (mut total, mut over, mut peak) = (0u32, 0u32, 0f32);
        for y in (0..self.rect.height() as usize).step_by(4) {
            for x in (0..self.rect.width() as usize).step_by(4) {
                // SAFETY: los bucles se limitan a la zona del fotograma.
                let value = tables.brightest(unsafe { pixels.get(x, y) });
                total += 1;
                over += u32::from(value > OVER_WHITE);
                peak = peak.max(value);
            }
        }
        (over as f32 / total.max(1) as f32, peak)
    }

    /// ¿Hay en `part` (coordenadas de pantalla) brillos o colores fuera de SDR?
    fn exceeds_sdr(&self, part: RectI) -> bool {
        let pixels = self.pixels();
        let (over, under) = (self.white * OVER_WHITE, self.white * (1.0 - OVER_WHITE));
        let outside: Vec<bool> = (0..=u16::MAX)
            .map(|bits| !(under..=over).contains(&half_to_f32(bits)))
            .collect();
        (part.top..part.bottom).any(|y| {
            (part.left..part.right).any(|x| {
                // SAFETY: `part` es la intersección con la zona del fotograma.
                let [r, g, b, _] = unsafe {
                    pixels.get((x - self.rect.left) as usize, (y - self.rect.top) as usize)
                };
                outside[usize::from(r)] || outside[usize::from(g)] || outside[usize::from(b)]
            })
        })
    }

    /// Escribe la zona en un búfer BGRX de `width` píxeles por fila cuya
    /// esquina superior izquierda es `origin`.
    fn write(&self, target: &mut [u8], width: usize, origin: PointI) {
        let tables = Tables::new(self.white);
        let curve = self.curve(&tables);
        self.write_with(&tables, curve, target, width, origin);
    }

    /// Curva adecuada para lo que muestra ahora la zona.
    fn curve(&self, tables: &Tables) -> Curve {
        let (share, peak) = self.highlights(tables);
        Curve::new(share, peak)
    }

    fn write_with(
        &self,
        tables: &Tables,
        curve: Curve,
        target: &mut [u8],
        width: usize,
        origin: PointI,
    ) {
        let pixels = self.pixels();
        let columns = self.rect.width() as usize;
        let rows = self.rect.height() as usize;
        let left = (self.rect.left - origin.x) as usize * 4;
        let top = (self.rect.top - origin.y) as usize;
        let stride = width * 4;
        let band = &mut target[top * stride..(top + rows) * stride];
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
        let chunk = rows.div_ceil(threads).max(1);
        std::thread::scope(|scope| {
            for (index, lines) in band.chunks_mut(chunk * stride).enumerate() {
                scope.spawn(move || {
                    for (offset, line) in lines.chunks_exact_mut(stride).enumerate() {
                        let y = index * chunk + offset;
                        let line = line[left..left + columns * 4].as_chunks_mut::<4>().0;
                        for (x, out) in line.iter_mut().enumerate() {
                            // SAFETY: `x < columns` e `y < rows` por construcción.
                            *out = tables.bgrx(unsafe { pixels.get(x, y) }, curve);
                        }
                    }
                });
            }
        });
    }
}

/// Fotogramas de los monitores HDR que tocan un rectángulo de pantalla.
#[derive(Default)]
pub(crate) struct HdrFrames(Vec<Frame>);

impl HdrFrames {
    /// Lee ahora los monitores HDR que tocan `area`. Vacío sin HDR o si nada se
    /// pudo leer; nunca es un error para la captura.
    pub(crate) fn acquire(area: RectI) -> Self {
        let displays = hdr_displays();
        if displays.is_empty() {
            return Self(Vec::new());
        }
        Self(frames(area, &displays).unwrap_or_default())
    }

    /// `true` si los fotogramas cubren `area` entera y GDI sobra.
    pub(crate) fn cover(&self, area: RectI) -> bool {
        let pixels = |rect: RectI| i64::from(rect.width()) * i64::from(rect.height());
        self.0.iter().map(|frame| pixels(frame.rect)).sum::<i64>() == pixels(area)
    }

    /// Sustituye en `target` (BGRX, con `area` como contenido) las zonas HDR.
    pub(crate) fn write(&self, target: &mut [u8], area: RectI) {
        for frame in &self.0 {
            frame.write(
                target,
                area.width() as usize,
                PointI::new(area.left, area.top),
            );
        }
    }

    /// Original HDR del recorte `rect`, relativo a `origin`, cuyos píxeles SDR
    /// son `rgba`. `None` si todo lo capturado cabe en SDR: el PNG ya lo tiene.
    ///
    /// Lo que cae fuera de un monitor HDR se rellena desde el PNG al nivel de
    /// blanco del primero, para que ambas zonas casen al verlas juntas.
    pub(crate) fn original(&self, rect: RectI, origin: PointI, rgba: &[u8]) -> Option<HdrImage> {
        let area = RectI::new(
            origin.x + rect.left,
            origin.y + rect.top,
            origin.x + rect.right,
            origin.y + rect.bottom,
        );
        let parts: Vec<(&Frame, RectI)> = self
            .0
            .iter()
            .filter_map(|frame| Some((frame, intersection(area, frame.rect)?)))
            .collect();
        if !parts.iter().any(|(frame, part)| frame.exceeds_sdr(*part)) {
            return None;
        }
        let white = parts.first()?.0.white;
        let levels: Vec<u16> = (0..=255)
            .map(|byte| f32_to_half(decode_srgb(byte) * white))
            .collect();
        let mut pixels: Vec<[u16; 4]> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&[r, g, b, _]| {
                let [r, g, b] = [r, g, b].map(|channel| levels[usize::from(channel)]);
                [r, g, b, HALF_ONE]
            })
            .collect();
        let width = area.width() as usize;
        for (frame, part) in parts {
            let source = frame.pixels();
            for y in part.top..part.bottom {
                let row = (y - area.top) as usize * width;
                for x in part.left..part.right {
                    // SAFETY: `part` es la intersección con la zona del fotograma.
                    let [r, g, b, _] = unsafe {
                        source.get(
                            (x - frame.rect.left) as usize,
                            (y - frame.rect.top) as usize,
                        )
                    };
                    pixels[row + (x - area.left) as usize] = [r, g, b, HALF_ONE];
                }
            }
        }
        Some(HdrImage {
            width: area.width() as u32,
            height: area.height() as u32,
            pixels,
        })
    }
}

fn intersection(a: RectI, b: RectI) -> Option<RectI> {
    let rect = RectI::new(
        a.left.max(b.left),
        a.top.max(b.top),
        a.right.min(b.right),
        a.bottom.min(b.bottom),
    );
    (rect.left < rect.right && rect.top < rect.bottom).then_some(rect)
}

fn frames(area: RectI, displays: &[HdrDisplay]) -> windows::core::Result<Vec<Frame>> {
    let mut frames: Vec<Frame> = Vec::new();
    // SAFETY: función sin precondiciones; el resultado es un objeto COM propio.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }?;
    // SAFETY: enumerar por índice hasta el primer error es el uso documentado.
    let adapters = (0..).map_while(|index| unsafe { factory.EnumAdapters1(index) }.ok());
    for adapter in adapters {
        let mut device = None;
        // SAFETY: ídem.
        let outputs = (0..).map_while(|index| unsafe { adapter.EnumOutputs(index) }.ok());
        for output in outputs {
            let Ok(output) = output.cast::<IDXGIOutput6>() else {
                continue;
            };
            // SAFETY: `output` es una interfaz viva.
            let Ok(desc) = (unsafe { output.GetDesc1() }) else {
                continue;
            };
            let bounds = desc.DesktopCoordinates;
            let bounds = RectI::new(bounds.left, bounds.top, bounds.right, bounds.bottom);
            let Some(rect) = intersection(area, bounds) else {
                continue;
            };
            let display = displays.iter().find(|d| d.name == desc.DeviceName);
            // Los monitores en espejo comparten rectángulo: basta uno.
            let repeated = frames.iter().any(|frame| frame.rect == rect);
            if desc.ColorSpace != DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020 || repeated {
                continue;
            }
            let Some(display) = display else { continue };
            if device.is_none() {
                device = create_device(&adapter).ok();
            }
            let Some((device, context)) = &device else {
                break;
            };
            if let Ok(frame) =
                read_output(&output, &desc, bounds, rect, display.white, device, context)
            {
                frames.push(frame);
            }
        }
    }
    Ok(frames)
}

fn create_device(
    adapter: &IDXGIAdapter1,
) -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    // SAFETY: con un adaptador explícito el tipo debe ser UNKNOWN; las salidas
    // son `Option` propias que solo se usan si la llamada tuvo éxito.
    unsafe {
        D3D11CreateDevice(
            adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    }?;
    device
        .zip(context)
        .ok_or_else(windows::core::Error::from_thread)
}

/// Duplicación con un fotograma retenido; lo devuelve al soltarse.
struct Held {
    duplication: IDXGIOutputDuplication,
    texture: ID3D11Texture2D,
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: hay exactamente un fotograma adquirido y sin devolver.
        let _ = unsafe { self.duplication.ReleaseFrame() };
    }
}

fn hold_desktop(duplication: IDXGIOutputDuplication) -> windows::core::Result<Held> {
    for _ in 0..FRAME_ATTEMPTS {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource = None;
        // SAFETY: salidas válidas; no hay otro fotograma retenido.
        unsafe { duplication.AcquireNextFrame(FRAME_TIMEOUT_MS, &mut info, &mut resource) }?;
        let texture = resource.and_then(|r| r.cast::<ID3D11Texture2D>().ok());
        if let Some(texture) = texture
            && info.LastPresentTime != 0
        {
            return Ok(Held {
                duplication,
                texture,
            });
        }
        // SAFETY: el fotograma recién adquirido se devuelve una sola vez.
        unsafe { duplication.ReleaseFrame() }?;
    }
    Err(windows::core::Error::from_thread())
}

fn read_output(
    output: &IDXGIOutput6,
    desc: &DXGI_OUTPUT_DESC1,
    bounds: RectI,
    rect: RectI,
    white: f32,
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
) -> windows::core::Result<Frame> {
    let output: IDXGIOutput5 = output.cast()?;
    // SAFETY: el hilo ya es PMv2 (lo exige toda captura) y el dispositivo es
    // del mismo adaptador que la salida.
    let duplication =
        unsafe { output.DuplicateOutput1(device, 0, &[DXGI_FORMAT_R16G16B16A16_FLOAT]) }?;
    let held = hold_desktop(duplication)?;

    let rotation = Rotation::from(desc.Rotation);
    let local = RectI::new(
        rect.left - bounds.left,
        rect.top - bounds.top,
        rect.right - bounds.left,
        rect.bottom - bounds.top,
    );
    let native = rotation.native(local, bounds.width(), bounds.height());

    map_zone(
        &held.texture,
        native,
        rect,
        rotation,
        white,
        device,
        context,
    )
}

/// Copia a memoria la zona `native` de `source`, que muestra `rect` en pantalla.
fn map_zone(
    source: &ID3D11Texture2D,
    native: RectI,
    rect: RectI,
    rotation: Rotation,
    white: f32,
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
) -> windows::core::Result<Frame> {
    let mut texture = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: consulta de solo lectura sobre una textura viva.
    unsafe { source.GetDesc(&mut texture) };
    if texture.Format != DXGI_FORMAT_R16G16B16A16_FLOAT
        || native.left < 0
        || native.top < 0
        || native.right as u32 > texture.Width
        || native.bottom as u32 > texture.Height
    {
        return Err(windows::core::Error::from_thread());
    }
    texture.Width = native.width() as u32;
    texture.Height = native.height() as u32;
    texture.Usage = D3D11_USAGE_STAGING;
    texture.BindFlags = 0;
    texture.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    texture.MiscFlags = 0;
    let mut staging = None;
    // SAFETY: descripción completa y salida propia.
    unsafe { device.CreateTexture2D(&texture, None, Some(&mut staging)) }?;
    let staging = staging.ok_or_else(windows::core::Error::from_thread)?;
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: la caja se comprobó contra la textura de origen y mide lo mismo
    // que la de destino; `Map` espera a que termine la copia.
    unsafe {
        context.CopySubresourceRegion(
            &staging,
            0,
            0,
            0,
            0,
            source,
            0,
            Some(&D3D11_BOX {
                left: native.left as u32,
                top: native.top as u32,
                front: 0,
                right: native.right as u32,
                bottom: native.bottom as u32,
                back: 1,
            }),
        );
        context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
    }
    let (start, step_x, step_y) =
        rotation.steps(native.width(), native.height(), mapped.RowPitch as isize);
    Ok(Frame {
        context: context.clone(),
        staging,
        rect,
        white,
        // SAFETY: `start` cae dentro de la zona mapeada (primera o última fila
        // y columna según el giro).
        first: unsafe { mapped.pData.cast::<u8>().offset(start) },
        step_x,
        step_y,
    })
}

pub(crate) mod window;
pub(crate) use window::WindowFrames;

#[cfg(test)]
mod tests;
