use super::*;

fn half(value: f32) -> u16 {
    // Búsqueda directa: solo para pruebas y solo con valores representables.
    (0..=u16::MAX)
        .find(|&bits| half_to_f32(bits) == value)
        .expect("valor representable en medio flotante")
}

const CLIP: Curve = Curve {
    knee: 1.0,
    peak: 4.0,
};

#[test]
fn half_floats_decode_the_values_dwm_uses() {
    assert_eq!(half_to_f32(0x0000), 0.0);
    assert_eq!(half_to_f32(0x3c00), 1.0);
    assert_eq!(half_to_f32(0x4200), 3.0);
    assert_eq!(half_to_f32(0xbc00), -1.0);
    assert_eq!(half_to_f32(0x0001), 2f32.powi(-24));
    assert_eq!(half_to_f32(0x7e00), 0.0, "NaN no contamina el píxel");
    assert_eq!(half_to_f32(0x7c00), f32::INFINITY);
}

/// Medio flotante más próximo, por redondeo sobre la tabla ordenada.
fn nearest_half(value: f32) -> u16 {
    let upper = (0..0x7c00u16)
        .collect::<Vec<_>>()
        .partition_point(|&bits| half_to_f32(bits) < value) as u16;
    let lower = upper.saturating_sub(1);
    if value - half_to_f32(lower) < half_to_f32(upper) - value {
        lower
    } else {
        upper
    }
}

#[test]
fn every_sdr_level_survives_every_common_white_level() {
    // 80, 200, 240 y 480 nits: el ajuste «Brillo del contenido SDR».
    for white in [1.0, 2.5, 3.0, 6.0] {
        let tables = Tables::new(white);
        for byte in 0..=255u8 {
            let bits = nearest_half(decode_srgb(byte) * white);
            assert_eq!(
                tables.bgrx([bits, bits, bits, 0], CLIP),
                [byte, byte, byte, 255],
                "blanco {white}, nivel {byte}"
            );
        }
    }
}

#[test]
fn a_few_highlights_clip_to_white_and_leave_sdr_untouched() {
    let curve = Curve::new(0.001, 4.0);
    assert_eq!(curve.knee, 1.0);
    assert_eq!(curve.map(0.5), 0.5);
    assert_eq!(curve.map(1.0), 1.0);
    assert_eq!(curve.map(3.0), 1.0);
}

#[test]
fn widespread_highlights_compress_without_steps_or_inversions() {
    let curve = Curve::new(0.9, 5.0);
    assert_eq!(curve.knee, KNEE);
    assert_eq!(curve.map(0.5), 0.5, "los medios tonos no cambian");
    assert!(
        (curve.map(5.0) - 1.0).abs() < 1e-6,
        "el pico llega a blanco"
    );
    let mut previous = 0.0;
    for step in 1..=5000 {
        let value = curve.map(step as f32 / 1000.0);
        assert!(value > previous, "monótona en {step}");
        assert!(value - previous < 0.0015, "continua en {step}");
        previous = value;
    }
}

#[test]
fn bright_colors_keep_their_hue_instead_of_turning_white() {
    let tables = Tables::new(1.0);
    // Naranja a 4 × blanco: (4, 2, 0) debe quedar como (1, 0.5, 0).
    let [b, g, r, _] = tables.bgrx([half(4.0), half(2.0), 0, 0], CLIP);
    assert_eq!((r, g, b), (255, encode_srgb(0.5), 0));
}

#[test]
fn out_of_gamut_and_invalid_channels_stay_in_range() {
    let tables = Tables::new(1.0);
    assert_eq!(
        tables.bgrx([half(1.0), half(-0.25), 0, 0], CLIP),
        [0, 0, 255, 255]
    );
    let infinite = tables.bgrx([0x7c00, 0x7c00, 0x7c00, 0], CLIP);
    assert_eq!(infinite, [255, 255, 255, 255]);
    let odd = tables.bgrx(
        [0x7c00, half(1.0), 0xfc00, 0],
        Curve::new(1.0, f32::INFINITY),
    );
    assert_eq!((odd[0], odd[2], odd[3]), (0, 255, 255));
}

/// Comprueba el recorrido con una textura cuyos píxeles saben su posición.
#[test]
fn rotated_monitors_read_back_in_desktop_order() {
    // Escritorio de 5 × 3; la textura nativa se construye girándolo.
    let (width, height) = (5i32, 3i32);
    let id = |x: i32, y: i32| (y * 10 + x) as u16;
    for rotation in [
        Rotation::None,
        Rotation::Quarter,
        Rotation::Half,
        Rotation::ThreeQuarters,
    ] {
        // Posición nativa de un punto del escritorio, según la documentación de
        // Desktop Duplication (la imagen se gira en sentido horario al mostrarse).
        let to_native = |x: i32, y: i32| match rotation {
            Rotation::None => (x, y),
            Rotation::Quarter => (y, width - 1 - x),
            Rotation::Half => (width - 1 - x, height - 1 - y),
            Rotation::ThreeQuarters => (height - 1 - y, x),
        };
        let swapped = matches!(rotation, Rotation::Quarter | Rotation::ThreeQuarters);
        let (native_w, native_h) = if swapped {
            (height, width)
        } else {
            (width, height)
        };
        let mut texture = vec![0u16; (native_w * native_h) as usize];
        for y in 0..height {
            for x in 0..width {
                let (nx, ny) = to_native(x, y);
                texture[(ny * native_w + nx) as usize] = id(x, y);
            }
        }
        for rect in [
            RectI::new(0, 0, width, height),
            RectI::new(1, 1, 4, 3),
            RectI::new(4, 0, 5, 1),
        ] {
            let native = rotation.native(rect, width, height);
            // Copia de la zona con relleno al final de cada fila.
            let pitch = native.width() as usize * PIXEL as usize + 16;
            let mut staging = vec![0u8; pitch * native.height() as usize];
            for y in 0..native.height() {
                for x in 0..native.width() {
                    let value = texture[((native.top + y) * native_w + native.left + x) as usize];
                    let at = y as usize * pitch + x as usize * PIXEL as usize;
                    staging[at..at + 2].copy_from_slice(&value.to_le_bytes());
                }
            }
            let (start, step_x, step_y) =
                rotation.steps(native.width(), native.height(), pitch as isize);
            for y in 0..rect.height() {
                for x in 0..rect.width() {
                    let at = start + x as isize * step_x + y as isize * step_y;
                    let at = usize::try_from(at).expect("dentro de la zona");
                    let value = u16::from_le_bytes([staging[at], staging[at + 1]]);
                    assert_eq!(
                        value,
                        id(rect.left + x, rect.top + y),
                        "{rotation:?} {rect:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn halves_round_to_the_nearest_value() {
    for bits in (0..0x7c00u16).step_by(7) {
        assert_eq!(f32_to_half(half_to_f32(bits)), bits);
    }
    for value in [0.0001, 0.003, 0.2, 0.9999, 2.7, 12.0] {
        assert_eq!(f32_to_half(value), nearest_half(value), "{value}");
    }
    assert_eq!(f32_to_half(-1.0), 0);
    assert_eq!(f32_to_half(1e9), 0x7bff, "sin infinitos");
}

#[test]
fn intersection_is_empty_for_touching_monitors() {
    let left = RectI::new(-1920, 0, 0, 1080);
    let right = RectI::new(0, 0, 3840, 2160);
    assert_eq!(intersection(left, right), None);
    assert_eq!(
        intersection(RectI::new(-10, 5, 10, 20), right),
        Some(RectI::new(0, 5, 10, 20))
    );
}

#[test]
fn without_frames_nothing_is_covered_or_written() {
    let frames = HdrFrames(Vec::new());
    let area = RectI::new(0, 0, 2, 1);
    let mut pixels = [7u8; 8];
    assert!(!frames.cover(area));
    frames.write(&mut pixels, area);
    assert_eq!(pixels, [7u8; 8]);
}

/// Ventanas reales con colores conocidos, capturadas por la ruta de producción.
/// Requiere un monitor HDR activo; muestra dos franjas durante medio segundo.
///
/// `cargo test --release hdr_monitor -- --ignored --nocapture`
#[test]
#[ignore = "necesita un monitor con HDR activo y muestra ventanas"]
fn a_real_hdr_monitor_is_captured_with_the_colors_on_screen() {
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Direct3D11::{ID3D11DeviceContext1, ID3D11RenderTargetView};
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709, DXGI_SAMPLE_DESC,
    };
    use windows::Win32::Graphics::Dxgi::{
        DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIFactory2, IDXGISwapChain3,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        CreateSolidBrush, DeleteObject, FillRect, GdiFlush, GetDC, ReleaseDC,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
        SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };

    const CELL: i32 = 8;
    super::super::super::ensure_per_monitor_v2().expect("PMv2");
    let display = hdr_displays().into_iter().next().expect("monitor HDR");
    let factory: IDXGIFactory2 = unsafe { CreateDXGIFactory1() }.unwrap();
    let (adapter, desc) = (0..)
        .map_while(|i| unsafe { factory.EnumAdapters1(i) }.ok())
        .find_map(|adapter| {
            (0..)
                .map_while(|i| unsafe { adapter.EnumOutputs(i) }.ok())
                .filter_map(|o| unsafe { o.cast::<IDXGIOutput6>().ok()?.GetDesc1() }.ok())
                .find(|desc| desc.DeviceName == display.name)
                .map(|desc| (adapter.clone(), desc))
        })
        .expect("salida HDR");
    let (device, context) = create_device(&adapter).unwrap();
    let context: ID3D11DeviceContext1 = context.cast().unwrap();
    let (left, top) = (
        desc.DesktopCoordinates.left + 100,
        desc.DesktopCoordinates.top + 100,
    );
    let class: Vec<u16> = "Static\0".encode_utf16().collect();
    let window = |y: i32| unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            left,
            y,
            256 * CELL,
            CELL,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        assert!(!hwnd.is_null());
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        hwnd
    };
    let pump = |ms: u64| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            let mut message = MSG::default();
            while unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0
            {
                unsafe { DispatchMessageW(&message) };
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    };

    // Franja HDR: los 256 grises SDR al nivel de blanco del monitor.
    let hdr = window(top);
    let chain = unsafe {
        factory.CreateSwapChainForHwnd(
            &device,
            HWND(hdr),
            &DXGI_SWAP_CHAIN_DESC1 {
                Width: (256 * CELL) as u32,
                Height: CELL as u32,
                Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                ..Default::default()
            },
            None,
            None,
        )
    }
    .unwrap();
    let chain3: IDXGISwapChain3 = chain.cast().unwrap();
    unsafe { chain3.SetColorSpace1(DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709) }.unwrap();
    // Franja GDI normal con los mismos grises.
    let sdr = window(top + 2 * CELL);
    pump(50);
    for _ in 0..3 {
        let buffer: ID3D11Texture2D = unsafe { chain.GetBuffer(0) }.unwrap();
        let mut view: Option<ID3D11RenderTargetView> = None;
        unsafe { device.CreateRenderTargetView(&buffer, None, Some(&mut view)) }.unwrap();
        let view = view.unwrap();
        for level in 0..256 {
            let light = decode_srgb(level as u8) * display.white;
            let cell = windows::Win32::Foundation::RECT {
                left: level * CELL,
                top: 0,
                right: (level + 1) * CELL,
                bottom: CELL,
            };
            unsafe { context.ClearView(&view, &[light, light, light, 1.0], Some(&[cell])) };
        }
        unsafe { chain.Present(1, DXGI_PRESENT(0)) }.ok().unwrap();
        pump(30);
    }
    unsafe {
        let dc = GetDC(sdr);
        for level in 0..256 {
            let brush = CreateSolidBrush(level as u32 * 0x0001_0101);
            let cell = windows_sys::Win32::Foundation::RECT {
                left: level * CELL,
                top: 0,
                right: (level + 1) * CELL,
                bottom: CELL,
            };
            FillRect(dc, &cell, brush);
            DeleteObject(brush);
        }
        GdiFlush();
        ReleaseDC(sdr, dc);
    }
    pump(200);

    // Todo cabe en SDR: aunque se pida, no hay original que guardar.
    super::super::super::keep_hdr_original(true);
    let area = RectI::new(left, top, left + 256 * CELL, top + 3 * CELL);
    assert!(HdrFrames::acquire(area).cover(area), "lectura HDR completa");
    let started = Instant::now();
    let region = super::super::modes::capture_screen_rect(super::super::modes::ScreenRect {
        left,
        top,
        width: area.width() as u32,
        height: area.height() as u32,
    });
    println!("franja: {:?}", started.elapsed());
    // Ahora la primera celda brilla a 4 × blanco.
    let buffer: ID3D11Texture2D = unsafe { chain.GetBuffer(0) }.unwrap();
    let mut view: Option<ID3D11RenderTargetView> = None;
    unsafe { device.CreateRenderTargetView(&buffer, None, Some(&mut view)) }.unwrap();
    let bright = 4.0 * display.white;
    unsafe {
        context.ClearView(&view.unwrap(), &[bright, bright, 0.0, 1.0], None);
        chain.Present(1, DXGI_PRESENT(0)).ok().unwrap();
    }
    pump(200);
    let glowing = super::super::modes::capture_screen_rect(super::super::modes::ScreenRect {
        left,
        top,
        width: 64,
        height: 3 * CELL as u32,
    })
    .unwrap();
    super::super::super::keep_hdr_original(false);
    unsafe {
        DestroyWindow(hdr);
        DestroyWindow(sdr);
    }
    let region = region.unwrap();
    assert!(region.hdr.is_none(), "SDR puro no deja original");
    let original = glowing.hdr.expect("original HDR");
    assert_eq!((original.width, original.height), (64, 3 * CELL as u32));
    let [r, g, b, a] = original.pixels[0].map(half_to_f32);
    println!("original: {r} {g} {b} (pedido {bright})");
    assert!((r - bright).abs() < 0.02 && (g - bright).abs() < 0.02 && b.abs() < 0.02 && a == 1.0);
    assert_eq!(
        &glowing.rgba[..4],
        &[255, 255, 0, 255],
        "el PNG conserva el tono"
    );
    let mut worst = [0i32; 2];
    for (strip, y) in [CELL / 2, 2 * CELL + CELL / 2].into_iter().enumerate() {
        for level in 0..256 {
            let at = ((y * region.width as i32 + level * CELL + CELL / 2) * 4) as usize;
            for channel in &region.rgba[at..at + 3] {
                worst[strip] = worst[strip].max((i32::from(*channel) - level).abs());
            }
        }
    }
    println!("error máximo HDR/SDR: {worst:?}");

    for _ in 0..3 {
        let bounds = desc.DesktopCoordinates;
        let started = Instant::now();
        super::super::modes::capture_screen_rect(super::super::modes::ScreenRect {
            left: bounds.left,
            top: bounds.top,
            width: (bounds.right - bounds.left) as u32,
            height: (bounds.bottom - bounds.top) as u32,
        })
        .unwrap();
        println!("monitor completo: {:?}", started.elapsed());
    }
    assert!(worst[0] <= 1 && worst[1] <= 1, "{worst:?}");
}
