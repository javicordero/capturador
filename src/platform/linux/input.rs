//! Layout de teclado en Linux.
//!
//! `active_layout_char` recibe un código virtual de Windows y responde qué
//! carácter escribe Ctrl+Alt (AltGr) en la distribución activa. En Linux eso
//! exige consultar el keymap de X11 (xkbcommon-dl, ya en Cargo.lock) o el del
//! compositor Wayland, que no expone un layout global equivalente; `ToUnicodeEx`
//! se queda en Windows. Mientras no haya esa consulta se devuelve None: el
//! aviso de AltGr no aplica fuera de Windows, en vez de adivinar con una tabla
//! US fija que mentiría en cualquier otra distribución.
//!
//! Este módulo solo se compila en Linux (y sus tests solo corren allí).

/// Sin layout consultado no hay carácter que devolver.
pub fn active_layout_char(_vk: u16) -> Option<char> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_key_reports_a_character_until_the_layout_is_read() {
        // Un rango amplio de códigos virtuales: ninguno inventa un carácter.
        for vk in [0, 1, 65, 81, 0xE9, 255, 1024] {
            assert_eq!(active_layout_char(vk), None, "vk {vk}");
        }
    }
}
