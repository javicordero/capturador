//! Consulta de la distribución de teclado activa.

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetKeyboardState, ToUnicodeEx, VK_CONTROL, VK_MENU,
};

/// Carácter que escribe `vk` con Ctrl+Alt en la distribución activa.
///
/// Es la comprobación de AltGr (= Ctrl+Alt): si devuelve un carácter
/// imprimible, registrar ese atajo impediría escribirlo. Solo lee la
/// distribución; no registra nada ni simula pulsaciones.
pub fn active_layout_char(vk: u16) -> Option<char> {
    let mut key_state = [0u8; 256];
    // SAFETY: `key_state` es un búfer válido de 256 bytes y `buffer` de 8
    // unidades UTF-16; no se retiene ningún puntero.
    unsafe {
        if GetKeyboardState(key_state.as_mut_ptr()) == 0 {
            return None;
        }
        key_state[VK_CONTROL as usize] = 0x80;
        key_state[VK_MENU as usize] = 0x80;
        let layout = GetKeyboardLayout(0);
        let mut buffer = [0u16; 8];
        let written = ToUnicodeEx(
            u32::from(vk),
            0,
            key_state.as_ptr(),
            buffer.as_mut_ptr(),
            buffer.len() as i32,
            0,
            layout,
        );
        if written <= 0 {
            return None;
        }
        char::from_u32(u32::from(buffer[0])).filter(|character| !character.is_control())
    }
}
