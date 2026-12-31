use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

use windows::Win32::Graphics::Direct3D11::{ID3D11DeviceContext1, ID3D11RenderTargetView};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIFactory2, IDXGISwapChain3,
};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    SW_SHOWNOACTIVATE, ShowWindow, WM_MOUSEWHEEL, WS_EX_NOACTIVATE, WS_EX_TOPMOST,
    WS_OVERLAPPEDWINDOW,
};

use super::*;
use crate::platform::capture::windows::live::surface::client_screen_rect;

/// Página de prueba dibujada en HDR, con una fila de color distinto por píxel,
/// que se desplaza con la rueda. Vive en su propio hilo, como otra aplicación.
pub(crate) struct HdrPage {
    pub(crate) hwnd: usize,
    pub(crate) client: RectI,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl HdrPage {
    /// Filas que avanza cada muesca de rueda.
    pub(crate) const STEP: i32 = 45;

    /// Color SDR esperado de la fila `y` de la página.
    pub(crate) fn color(y: i32) -> [u8; 3] {
        if Self::glows(y) {
            return [255, 255, 0];
        }
        [(y * 7) as u8, (y * 13 + 50) as u8, (y / 4) as u8]
    }

    /// Filas a 4 × blanco: brillan más de lo que cabe en SDR, pero son pocas y
    /// la curva no toca el resto.
    fn glows(y: i32) -> bool {
        y % 240 == 60
    }

    /// `rounded`: con las esquinas de Windows 11, o rectas como una ventana
    /// acoplada a un lado de la pantalla.
    pub(crate) fn open(rounded: bool) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (ready, opened) = mpsc::channel();
        let thread = std::thread::spawn({
            let stop = Arc::clone(&stop);
            move || page(rounded, &stop, &ready)
        });
        let (hwnd, client) = opened.recv().expect("página HDR");
        Self {
            hwnd,
            client,
            stop,
            thread: Some(thread),
        }
    }

    /// Comprueba que `rgba` son las filas `from..` de la página, sin huecos,
    /// repeticiones ni esquinas recortadas. El borde de la ventana puede teñir
    /// un nivel la última, que es como se ve en pantalla.
    pub(crate) fn assert_rows(rgba: &[u8], width: u32, from: i32) {
        let last = rgba.len() / (width as usize * 4) - 1;
        for (index, row) in rgba.chunks_exact(width as usize * 4).enumerate() {
            let y = from + index as i32;
            let [r, g, b] = Self::color(y);
            let slack = u8::from(index == last);
            let bad = row.as_chunks::<4>().0.iter().position(|p| {
                p.iter()
                    .zip([r, g, b, 255])
                    .any(|(a, b)| a.abs_diff(b) > slack)
            });
            assert_eq!(
                bad.map(|x| (x, row[x * 4..x * 4 + 4].to_vec())),
                None,
                "fila {y}, esperado {:?}",
                [r, g, b]
            );
        }
    }
}

impl Drop for HdrPage {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn page(rounded: bool, stop: &AtomicBool, ready: &mpsc::Sender<(usize, RectI)>) {
    super::super::super::super::ensure_per_monitor_v2().expect("PMv2");
    let display = hdr_displays().into_iter().next().expect("monitor HDR");
    let adapter = adapter_of(&display).unwrap();
    // SAFETY: recursos propios de este hilo, vivos hasta el final de la función.
    unsafe {
        let factory: IDXGIFactory2 = adapter.GetParent().unwrap();
        let (device, context) = create_device(&adapter).unwrap();
        let context: ID3D11DeviceContext1 = context.cast().unwrap();
        let class: Vec<u16> = "Static\0".encode_utf16().collect();
        let null = std::ptr::null_mut();
        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            class.as_ptr(),
            class.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            160,
            160,
            700,
            520,
            null,
            null,
            null,
            std::ptr::null(),
        );
        assert!(!hwnd.is_null());
        if !rounded {
            let square = DWMWCP_DONOTROUND;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&raw const square).cast(),
                size_of_val(&square) as u32,
            );
        }
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let client = client_screen_rect(hwnd).unwrap();
        let chain = factory
            .CreateSwapChainForHwnd(
                &device,
                HWND(hwnd),
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: client.width_u32(),
                    Height: client.height_u32(),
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
            .unwrap();
        let color_space: IDXGISwapChain3 = chain.cast().unwrap();
        color_space
            .SetColorSpace1(DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709)
            .unwrap();
        let draw = |scroll: i32| {
            let buffer: ID3D11Texture2D = chain.GetBuffer(0).unwrap();
            let mut view: Option<ID3D11RenderTargetView> = None;
            device
                .CreateRenderTargetView(&buffer, None, Some(&mut view))
                .unwrap();
            let view = view.unwrap();
            for y in 0..client.height() {
                let row = scroll + y;
                let [r, g, b] = HdrPage::color(row).map(|c| decode_srgb(c) * display.white);
                let gain = if HdrPage::glows(row) { 4.0 } else { 1.0 };
                let line = windows::Win32::Foundation::RECT {
                    left: 0,
                    top: y,
                    right: client.width(),
                    bottom: y + 1,
                };
                context.ClearView(&view, &[r * gain, g * gain, b * gain, 1.0], Some(&[line]));
            }
            chain.Present(1, DXGI_PRESENT(0)).ok().unwrap();
        };
        let mut scroll = 0;
        for _ in 0..3 {
            draw(scroll);
        }
        std::thread::sleep(Duration::from_millis(150));
        ready.send((hwnd as usize, client)).unwrap();
        while !stop.load(Ordering::Acquire) {
            let mut message = MSG::default();
            while PeekMessageW(&mut message, null, 0, 0, PM_REMOVE) != 0 {
                if message.message == WM_MOUSEWHEEL {
                    let notches = i32::from((message.wParam >> 16) as u16 as i16) / -120;
                    scroll = (scroll + notches * HdrPage::STEP).max(0);
                    draw(scroll);
                }
                DispatchMessageW(&message);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(chain);
        DestroyWindow(hwnd);
    }
}

#[test]
fn cut_corners_are_filled_from_their_own_row() {
    let (width, height) = (60usize, 50usize);
    let clean: Vec<u8> = (0..height)
        .flat_map(|y| std::iter::repeat_n([y as u8, 1, 2, 255], width))
        .flatten()
        .collect();
    let mut pixels = clean.clone();
    // Esquinas inferiores de radio 8 en negro, como las entrega Windows.
    for edge in 0..8usize {
        let y = height - 1 - edge;
        for x in 0..(8 - edge) {
            for x in [x, width - 1 - x] {
                pixels[(y * width + x) * 4..][..4].fill(0);
            }
        }
    }
    let cut = pixels.clone();
    fill_corners(&mut pixels, width, [false; 4], 1.0);
    assert_eq!(pixels, cut, "sin esquinas recortadas no se toca nada");
    fill_corners(&mut pixels, width, [false, false, true, true], 1.0);
    assert_eq!(pixels, clean);
    // Una ventana diminuta no se sale de sus filas.
    fill_corners(&mut [0; 3 * 2 * 4], 3, [true; 4], 3.0);
}

/// Cerrar una ventana propia durante su captura bloquearía este hilo.
#[test]
fn a_window_of_the_same_thread_is_left_to_gdi() {
    // SAFETY: siempre hay un hilo actual; el nulo tampoco es de ningún hilo.
    let class: Vec<u16> = "Static\0".encode_utf16().collect();
    let null = std::ptr::null_mut();
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            0,
            0,
            0,
            50,
            50,
            null,
            null,
            null,
            std::ptr::null(),
        )
    };
    assert!(!hwnd.is_null());
    assert!(WindowFrames::open(hwnd, RectI::new(0, 0, 50, 50)).is_none());
    // SAFETY: ventana propia de este hilo.
    unsafe { DestroyWindow(hwnd) };
}

/// `cargo test hdr_window -- --ignored --nocapture`
#[test]
#[ignore = "necesita un monitor con HDR activo y muestra ventanas"]
fn hdr_window_closed_during_the_capture_does_not_block() {
    let page = HdrPage::open(true);
    let started = Instant::now();
    let mut frames = WindowFrames::open(page.hwnd as _, page.client).expect("lectura HDR");
    println!("apertura: {:?}", started.elapsed());
    HdrPage::assert_rows(
        &frames
            .pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[b, g, r, a]| [r, g, b, a])
            .collect::<Vec<_>>(),
        page.client.width_u32(),
        0,
    );
    let client = page.client;
    drop(page);
    assert!(!matches!(frames.read(client), Ok(true)));
    let started = Instant::now();
    drop(frames);
    assert!(started.elapsed() < Duration::from_secs(1));
}
