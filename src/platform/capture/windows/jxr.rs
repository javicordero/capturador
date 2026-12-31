//! Original HDR de una captura en JPEG XR sin pérdida, con el códec de Windows.
//!
//! JPEG XR guarda medios flotantes scRGB tal cual y Windows lo abre sin
//! instalar nada.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatWmp, GUID_WICPixelFormat64bppRGBAHalf,
    IWICImagingFactory, WICBitmapEncoderNoCache,
};
use windows::Win32::System::Com::StructuredStorage::PROPBAG2;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{Error, PCWSTR, PWSTR, w};

use super::super::HdrImage;

/// COM en este hilo. Si ya estaba iniciado con otro modelo se usa tal cual, sin
/// descontar una inicialización que no es nuestra.
struct Com(bool);

impl Com {
    fn new() -> Self {
        // SAFETY: sin precondiciones; cada éxito se compensa en `Drop`.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: compensa el `CoInitializeEx` de este mismo hilo.
            unsafe { CoUninitialize() };
        }
    }
}

/// Escribe `image` en `path`, que se reemplaza si existe.
pub(crate) fn encode(image: &HdrImage, path: &Path) -> Result<(), String> {
    let expected = u64::from(image.width) * u64::from(image.height);
    if expected == 0 || expected != image.pixels.len() as u64 {
        return Err("Dimensiones inválidas".into());
    }
    let _com = Com::new();
    encode_with_wic(image, path).map_err(|error| error.to_string())
}

fn encode_with_wic(image: &HdrImage, path: &Path) -> windows::core::Result<()> {
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let stride = image.width as usize * size_of::<[u16; 4]>();
    // SAFETY: `[u16; 4]` no tiene relleno y todos sus bytes están iniciados.
    let bytes = unsafe {
        std::slice::from_raw_parts(
            image.pixels.as_ptr().cast::<u8>(),
            size_of_val(image.pixels.as_slice()),
        )
    };
    // SAFETY: COM está iniciado en el hilo, las cadenas acaban en NUL y viven
    // durante las llamadas, y cada interfaz se usa en el orden documentado.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromFilename(PCWSTR(path.as_ptr()), GENERIC_WRITE.0)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatWmp, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut frame, mut options) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let (Some(frame), Some(options)) = (frame, options) else {
            return Err(Error::from_thread());
        };
        let lossless = PROPBAG2 {
            pstrName: PWSTR(w!("Lossless").as_ptr().cast_mut()),
            ..Default::default()
        };
        options.Write(1, &lossless, &VARIANT::from(true))?;
        frame.Initialize(&options)?;
        frame.SetSize(image.width, image.height)?;
        let mut format = GUID_WICPixelFormat64bppRGBAHalf;
        frame.SetPixelFormat(&mut format)?;
        if format != GUID_WICPixelFormat64bppRGBAHalf {
            return Err(Error::from_thread());
        }
        for (index, rows) in bytes.chunks(stride * ROWS).enumerate() {
            let rows_here = (image.height as usize - index * ROWS).min(ROWS);
            frame.WritePixels(rows_here as u32, stride as u32, rows)?;
        }
        frame.Commit()?;
        encoder.Commit()
    }
}

/// Filas por llamada: `WritePixels` mide el búfer en 32 bits.
const ROWS: usize = 256;

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::Graphics::Imaging::WICDecodeMetadataCacheOnDemand;

    fn decode(path: &Path) -> (u32, u32, Vec<[u16; 4]>) {
        let _com = Com::new();
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        unsafe {
            let factory: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let decoder = factory
                .CreateDecoderFromFilename(
                    PCWSTR(path.as_ptr()),
                    None,
                    GENERIC_READ,
                    WICDecodeMetadataCacheOnDemand,
                )
                .unwrap();
            let frame = decoder.GetFrame(0).unwrap();
            assert_eq!(
                frame.GetPixelFormat().unwrap(),
                GUID_WICPixelFormat64bppRGBAHalf
            );
            let (mut width, mut height) = (0, 0);
            frame.GetSize(&mut width, &mut height).unwrap();
            let mut bytes = vec![0u8; (width * height * 8) as usize];
            frame
                .CopyPixels(std::ptr::null(), width * 8, &mut bytes)
                .unwrap();
            let pixels = bytes
                .as_chunks::<8>()
                .0
                .iter()
                .map(|p| [0, 2, 4, 6].map(|i| u16::from_le_bytes([p[i], p[i + 1]])))
                .collect();
            (width, height, pixels)
        }
    }

    #[test]
    fn hdr_values_survive_the_file_bit_for_bit() {
        let directory = std::env::temp_dir().join(format!("capturador-jxr-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        // Más filas que un bloque y valores por encima del blanco (hasta 4.0).
        let (width, height) = (33u32, ROWS as u32 + 7);
        let image = HdrImage {
            width,
            height,
            pixels: (0..width * height)
                .map(|i| {
                    let value = |step: u32| (0x3000 + (i * step) % 0x1400) as u16;
                    [value(1), value(7), value(31), 0x3c00]
                })
                .collect(),
        };
        let png = directory.join("Captura.png");
        let path = super::super::super::write_hdr_original(&image, &png).unwrap();
        assert_eq!(path, directory.join("Captura.jxr"));
        assert!(!directory.join("Captura.jxr.part").exists());
        let (w, h, pixels) = decode(&path);
        assert_eq!((w, h), (width, height));
        assert!(pixels == image.pixels, "sin pérdida");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_failed_write_leaves_nothing_behind() {
        let image = HdrImage {
            width: 2,
            height: 2,
            pixels: vec![[0; 4]; 3],
        };
        let png =
            std::env::temp_dir().join(format!("capturador-jxr-mal-{}.png", std::process::id()));
        assert!(super::super::super::write_hdr_original(&image, &png).is_err());
        assert!(!png.with_extension("jxr").exists());
        assert!(!png.with_extension("jxr.part").exists());
    }
}
