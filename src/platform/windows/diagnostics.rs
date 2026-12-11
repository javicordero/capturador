//! Diagnóstico instrumentado del clic del panel: la parte Win32.
//!
//! `crate::panel_click_diag` conserva la activación opt-in
//! (`CAPTURADOR_CLICK_DIAG`), el estado global (`ACTIVE`, `SLOT`), el formato de
//! las líneas y la predicción de rectángulos. Aquí viven el `HWND`, la subclase
//! de ventana, la decodificación de los mensajes y las consultas de estado y
//! DPI, para que no quede `windows_sys` fuera de `src/platform/`.
//!
//! El ciclo de vida es el mismo que tenía el callback original: la subclase se
//! instala sobre el `HWND` vivo del panel y se retira en `WM_NCDESTROY`, que es
//! también cuando se liberan los datos de la subclase.
//!
//! No hay backend no Windows para esto: el diagnóstico solo se compila en
//! Windows (ver `main.rs`), así que el resto de hosts no lo necesita.

use rune::{WindowHandle, raw_window_handle::RawWindowHandle};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GWL_EXSTYLE, GetClientRect, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect,
            IsIconic, IsWindow, IsWindowVisible, SWP_HIDEWINDOW, SWP_SHOWWINDOW, WINDOWPOS,
            WM_ACTIVATE, WM_DPICHANGED, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_KILLFOCUS,
            WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_NCDESTROY,
            WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_SETFOCUS, WM_SHOWWINDOW,
            WM_WINDOWPOSCHANGED,
        },
    },
};

/// Estado nativo de la ventana que anota el diagnóstico.
#[derive(Clone, Copy, Debug)]
pub struct WindowState {
    /// La ventana es visible.
    pub visible: bool,
    /// La ventana está minimizada.
    pub iconic: bool,
    /// La ventana tiene el primer plano.
    pub foreground: bool,
    /// Tamaño del cliente en píxeles físicos; `None` si Windows no lo midió.
    pub client: Option<(i32, i32)>,
    /// Rectángulo exterior `(x, y, ancho, alto)`.
    pub outer: (i32, i32, i32, i32),
    /// Estilos extendidos (`GWL_EXSTYLE`), tal cual los devuelve Windows.
    pub exstyle: isize,
}

/// Botón izquierdo que llegó a la ventana.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// `WM_LBUTTONDOWN`.
    Down,
    /// `WM_LBUTTONUP`.
    Up,
    /// `WM_LBUTTONDBLCLK`.
    DoubleClick,
}

/// Mensaje Win32 ya decodificado que el diagnóstico portable anota.
///
/// Solo lleva datos planos: ni handles ni punteros cruzan la fachada.
#[derive(Clone, Copy, Debug)]
pub enum DiagMessage {
    /// `WM_NCHITTEST`: punto de pantalla, punto de cliente (si
    /// `ScreenToClient` funcionó) y la cadena de respuesta.
    HitTest {
        /// Coordenadas de pantalla de `lparam`.
        screen: (i32, i32),
        /// Coordenadas de cliente, o `None` si la conversión falló.
        client: Option<(i32, i32)>,
        /// Respuesta de la cadena de subclases (`HT*`).
        result: i32,
    },
    /// Botón izquierdo en el área de cliente.
    Button {
        /// Qué evento del botón llegó.
        kind: ButtonKind,
        /// Coordenadas físicas de `lparam`.
        physical: (i32, i32),
    },
    /// Botón izquierdo en el área no cliente (arrastre de ventana).
    NonClientButton {
        /// `true` para `WM_NCLBUTTONDOWN`, `false` para `WM_NCLBUTTONUP`.
        down: bool,
        /// Código `HT*` que Windows usó (`wparam`).
        hit: i32,
        /// Coordenadas de cliente, o `None` si la conversión falló.
        client: Option<(i32, i32)>,
    },
    /// `WM_MOUSEACTIVATE`: respuesta y campos de `lparam`.
    MouseActivate {
        /// Respuesta de la cadena (`MA_*`).
        result: i32,
        /// Zona de impacto (`LOWORD(lparam)`).
        hit: u32,
        /// Mensaje que provocó la activación (`HIWORD(lparam)`).
        trigger: u32,
    },
    /// `WM_SHOWWINDOW`.
    ShowWindow {
        /// `wparam != 0`: la ventana se muestra.
        shown: bool,
        /// `lparam`: motivo del cambio.
        status: isize,
    },
    /// `WM_WINDOWPOSCHANGED`, con las banderas de visibilidad ya separadas.
    WindowPos {
        /// `SWP_SHOWWINDOW` presente.
        show: bool,
        /// `SWP_HIDEWINDOW` presente.
        hide: bool,
        /// Banderas crudas para el registro.
        flags: u32,
        /// Posición y tamaño pedidos.
        x: i32,
        /// Posición y tamaño pedidos.
        y: i32,
        /// Posición y tamaño pedidos.
        cx: i32,
        /// Posición y tamaño pedidos.
        cy: i32,
    },
    /// `WM_ENTERSIZEMOVE` (`enter = true`) o `WM_EXITSIZEMOVE`.
    MoveLoop {
        /// `true` al entrar en el bucle de arrastre.
        enter: bool,
    },
    /// `WM_ACTIVATE`, con el estado bruto (`WA_*`).
    Activate(u32),
    /// `WM_SETFOCUS` (`true`) o `WM_KILLFOCUS`.
    Focus(bool),
    /// `WM_DPICHANGED`, con el DPI nuevo.
    DpiChanged(u32),
}

/// Callback que recibe cada mensaje Win32 ya decodificado.
pub type DiagnosticsCallback = fn(DiagMessage);

/// Callback que avisa de que la ventana se destruyó y la subclase se retiró.
pub type DiagnosticsDestroyedCallback = fn();

/// Datos que la subclase guarda entre mensajes.
struct SubclassData {
    id: usize,
    on_message: DiagnosticsCallback,
    on_destroyed: DiagnosticsDestroyedCallback,
}

/// `HWND` de `window` como entero opaco, si Rune expone uno de Win32.
pub fn window_hwnd(window: &WindowHandle) -> Option<isize> {
    window
        .with_raw_handle(|raw| match raw.as_raw() {
            RawWindowHandle::Win32(win32) => Some(win32.hwnd.get() as isize),
            _ => None,
        })
        .ok()
        .flatten()
}

/// DPI efectivo de la ventana, si sigue viva y Windows lo conoce.
pub fn window_dpi(hwnd: isize) -> Option<u32> {
    if hwnd == 0 {
        return None;
    }
    let hwnd = hwnd as HWND;
    // SAFETY: consultas de solo lectura sobre un HWND vivo que el llamador
    // presta durante la llamada, en el hilo que lo posee.
    unsafe {
        if IsWindow(hwnd) == 0 {
            return None;
        }
        let dpi = GetDpiForWindow(hwnd);
        (dpi != 0).then_some(dpi)
    }
}

/// Estado nativo de la ventana, si existe.
pub fn window_state(hwnd: isize) -> Option<WindowState> {
    if hwnd == 0 {
        return None;
    }
    let hwnd = hwnd as HWND;
    // SAFETY: consultas de solo lectura sobre un HWND vivo que el llamador
    // presta durante la llamada, en el hilo que lo posee.
    unsafe {
        if IsWindow(hwnd) == 0 {
            return None;
        }
        let mut client = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let client_ok = GetClientRect(hwnd, &mut client) != 0;
        // Igual que el diagnóstico original: si `GetWindowRect` falla queda el
        // rectángulo de cliente (ceros si tampoco se pudo medir).
        let mut outer = client;
        let _ = GetWindowRect(hwnd, &mut outer);
        Some(WindowState {
            visible: IsWindowVisible(hwnd) != 0,
            iconic: IsIconic(hwnd) != 0,
            foreground: GetForegroundWindow() == hwnd,
            client: client_ok.then_some((client.right - client.left, client.bottom - client.top)),
            outer: (
                outer.left,
                outer.top,
                outer.right - outer.left,
                outer.bottom - outer.top,
            ),
            exstyle: GetWindowLongPtrW(hwnd, GWL_EXSTYLE),
        })
    }
}

/// Instala la subclase de diagnóstico sobre `hwnd`.
///
/// Devuelve si `SetWindowSubclass` la aceptó. La subclase se retira en
/// `WM_NCDESTROY`; después de retirarla se llama a `on_destroyed` y se liberan
/// sus datos. Mientras viva, cada mensaje relevante llega a `on_message` ya
/// decodificado.
pub fn install_window_diagnostics(
    hwnd: isize,
    id: usize,
    on_message: DiagnosticsCallback,
    on_destroyed: DiagnosticsDestroyedCallback,
) -> bool {
    let data = Box::into_raw(Box::new(SubclassData {
        id,
        on_message,
        on_destroyed,
    }));
    // SAFETY: el HWND es vivo y de este hilo; `data` vive hasta que la subclase
    // se retira en WM_NCDESTROY (o se libera abajo si no se instala).
    let installed =
        unsafe { SetWindowSubclass(hwnd as HWND, Some(diagnostics_subclass), id, data as usize) };
    if installed == 0 {
        // SAFETY: la subclase no se instaló, así que nadie más tiene `data`.
        unsafe { drop(Box::from_raw(data)) };
    }
    installed != 0
}

/// Subclase que reenvía el mensaje y anota lo que interesa.
///
/// Nunca altera la respuesta de la cadena.
unsafe extern "system" fn diagnostics_subclass(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: se reenvía el mensaje tal cual a la cadena de subclases.
    let result = unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
    // SAFETY: `data` es la caja creada en `install_window_diagnostics`, válida
    // hasta WM_NCDESTROY (donde se retira la subclase antes de liberarla).
    let data = unsafe { &*(data as *const SubclassData) };
    if message == WM_NCDESTROY {
        // SAFETY: la ventana muere; se retira esta subclase antes de soltar sus
        // datos, para que el callback no pueda volver a entrar con ellos.
        unsafe { RemoveWindowSubclass(hwnd, Some(diagnostics_subclass), data.id) };
        (data.on_destroyed)();
        // SAFETY: la subclase ya no está instalada y nadie más usa `data`.
        unsafe {
            drop(Box::from_raw(
                data as *const SubclassData as *mut SubclassData,
            ))
        };
    } else if let Some(decoded) = decode(hwnd, message, wparam, lparam, result) {
        (data.on_message)(decoded);
    }
    result
}

/// Traduce el mensaje Win32 a [`DiagMessage`], o `None` si no interesa.
fn decode(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    result: LRESULT,
) -> Option<DiagMessage> {
    // `lparam` empaqueta dos enteros de 16 bits con signo (coordenadas).
    let signed_pair = |value: isize| {
        let x = i32::from(value as u16 as i16);
        let y = i32::from((value >> 16) as u16 as i16);
        (x, y)
    };

    match message {
        WM_NCHITTEST => {
            let (sx, sy) = signed_pair(lparam);
            let mut point = POINT { x: sx, y: sy };
            // SAFETY: `hwnd` es la ventana viva que recibe el mensaje.
            let ok = unsafe { ScreenToClient(hwnd, &mut point) };
            Some(DiagMessage::HitTest {
                screen: (sx, sy),
                client: (ok != 0).then_some((point.x, point.y)),
                result: result as i32,
            })
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
            let kind = match message {
                WM_LBUTTONDOWN => ButtonKind::Down,
                WM_LBUTTONUP => ButtonKind::Up,
                _ => ButtonKind::DoubleClick,
            };
            Some(DiagMessage::Button {
                kind,
                physical: signed_pair(lparam),
            })
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONUP => {
            let (x, y) = signed_pair(lparam);
            let mut point = POINT { x, y };
            // SAFETY: `hwnd` es la ventana viva que recibe el mensaje.
            let ok = unsafe { ScreenToClient(hwnd, &mut point) };
            Some(DiagMessage::NonClientButton {
                down: message == WM_NCLBUTTONDOWN,
                hit: wparam as i32,
                client: (ok != 0).then_some((point.x, point.y)),
            })
        }
        WM_MOUSEACTIVATE => Some(DiagMessage::MouseActivate {
            result: result as i32,
            hit: (lparam as usize & 0xFFFF) as u32,
            trigger: ((lparam as usize >> 16) & 0xFFFF) as u32,
        }),
        WM_SHOWWINDOW => Some(DiagMessage::ShowWindow {
            shown: wparam != 0,
            status: lparam,
        }),
        WM_WINDOWPOSCHANGED => {
            // SAFETY: el mensaje entrega un `WINDOWPOS` válido en `lparam`.
            let pos = unsafe { &*(lparam as *const WINDOWPOS) };
            Some(DiagMessage::WindowPos {
                show: pos.flags & SWP_SHOWWINDOW != 0,
                hide: pos.flags & SWP_HIDEWINDOW != 0,
                flags: pos.flags,
                x: pos.x,
                y: pos.y,
                cx: pos.cx,
                cy: pos.cy,
            })
        }
        WM_ENTERSIZEMOVE => Some(DiagMessage::MoveLoop { enter: true }),
        WM_EXITSIZEMOVE => Some(DiagMessage::MoveLoop { enter: false }),
        WM_ACTIVATE => Some(DiagMessage::Activate(wparam as u32 & 0xFFFF)),
        WM_SETFOCUS => Some(DiagMessage::Focus(true)),
        WM_KILLFOCUS => Some(DiagMessage::Focus(false)),
        WM_DPICHANGED => Some(DiagMessage::DpiChanged(wparam as u32 & 0xFFFF)),
        _ => None,
    }
}
