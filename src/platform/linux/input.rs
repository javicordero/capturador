//! Layout de teclado en Linux.
//!
//! Stub honesto de L1: X11 podría resolver el carácter con xkbcommon-dl (ya en
//! Cargo.lock) en una fase posterior; Wayland no expone un layout global
//! equivalente. ToUnicodeEx se queda en Windows.
//!
//! Pendiente de compilar en un Linux real.

/// Sin layout consultado no hay carácter que devolver: el aviso de AltGr no
/// aplica fuera de Windows por ahora.
pub fn active_layout_char(_vk: u16) -> Option<char> {
    None
}
