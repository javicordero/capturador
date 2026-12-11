//! Host de atajos globales: contrato portable y delegación al backend.
//!
//! `docs/swarm/reports/RC-02-printscreen-persistence.md` mide que
//! `RegisterHotKey(VK_SNAPSHOT)` sin modificadores ligado a una ventana devuelve
//! `TRUE` y Windows **no** retiene la tecla; con `hwnd = NULL` (hotkey de hilo)
//! sí la retiene mientras viva ese hilo. Este módulo conserva la parte portable
//! de ese caso y delega el hilo, la cola de mensajes y el registro en la
//! fachada de plataforma (`crate::platform`, backend `windows::hotkeys`).
//!
//! Contrato con `ui.rs`:
//!
//! - [`Chord::parse`] acepta lo que guarda `preferences::Hotkeys` («Impr Pant»,
//!   «Ctrl+Mayús+S») y la forma canónica («ctrl+shift+printscreen»). Los tokens
//!   se traducen con [`crate::hotkeys::translate_part`], la misma tabla que usa
//!   el atajo de guardado, así que aquí no se duplica. No se usa
//!   [`crate::hotkeys::parse`] porque exige `Ctrl` o `Alt`, y el caso central de
//!   este host es justamente «Impr Pant» sin modificadores.
//! - [`Chord::needs_thread_hotkey`] es pura: solo mira modificadores y tecla,
//!   nunca la visibilidad ni la existencia de una ventana.
//! - [`ThreadHotkey::spawn`] bloquea hasta conocer el resultado del registro.
//!   `on_trigger` se ejecuta **en el hilo del host**, no en la UI: el handler
//!   debe reenviar a la interfaz con `AppHandle::update` y no tocar widgets
//!   desde ese hilo.
//! - [`ThreadHotkey::stop`] es idempotente y `Drop` lo llama.
//!
//! Qué **no** hace: no escribe preferencias, no toca el registro de Windows ni
//! el disco y no crea ventanas (el atajo vive en la cola del hilo). El registro
//! y el bucle de mensajes Win32 viven en la fachada; aquí solo queda el atajo
//! portable y el contrato que consume `ui.rs`.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API del host de atajos ejercitada por las pruebas; el binario usa un subconjunto"
    )
)]

/// Código virtual de Impr Pant.
pub const VK_SNAPSHOT: u16 = 0x2C;
/// `MOD_ALT` de `RegisterHotKey`.
pub const MOD_ALT: u32 = 0x0001;
/// `MOD_CONTROL` de `RegisterHotKey`.
pub const MOD_CONTROL: u32 = 0x0002;
/// `MOD_SHIFT` de `RegisterHotKey`.
pub const MOD_SHIFT: u32 = 0x0004;
/// `MOD_WIN` de `RegisterHotKey` (tecla Windows).
pub const MOD_SUPER: u32 = 0x0008;
/// `MOD_NOREPEAT`: sin repetición al mantener la tecla. Va siempre.
pub const MOD_NOREPEAT: u32 = 0x4000;

/// Forma de registro de un atajo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostKind {
    /// Registro normal de Rune sobre la ventana del panel.
    Window,
    /// Hilo propio con `RegisterHotKey(hwnd = NULL, ...)`.
    Thread,
}

/// Atajo global: máscara de modificadores (`MOD_*`, sin `MOD_NOREPEAT`) y tecla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    pub modifiers: u32,
    pub vk: u16,
}

/// Decisión de [`Chord::needs_thread_hotkey`] con el host inyectado.
///
/// Separarla del `cfg!` permite probar en cualquier SO las dos ramas: en
/// Windows el Impr Pant desnudo necesita hilo propio; fuera de Windows nunca,
/// porque Rune registra el atajo en el hilo de UI.
fn needs_thread_hotkey_on(windows: bool, modifiers: u32, vk: u16) -> bool {
    windows && modifiers == 0 && vk == VK_SNAPSHOT
}

impl Chord {
    /// Analiza un atajo guardado o canónico.
    ///
    /// Acepta las formas que escribe `preferences::Hotkeys` («Impr Pant»,
    /// «Ctrl+Mayús+S») y las canónicas («ctrl+shift+printscreen», «alt+f13»),
    /// sin distinguir mayúsculas ni espacios exteriores. Los modificadores se
    /// acumulan (repetirlos no cambia la máscara). Un token que no sea
    /// modificador ni tecla soportada produce el error documentado.
    pub fn parse(stored: &str) -> Result<Self, String> {
        let trimmed = stored.trim();
        if trimmed.is_empty() {
            return Err("el atajo está vacío.".to_string());
        }

        let mut modifiers = 0_u32;
        let mut key: Option<String> = None;
        for raw in trimmed.split('+') {
            let part = crate::hotkeys::translate_part(raw);
            if part.is_empty() {
                return Err("el atajo tiene un separador «+» sin tecla o modificador.".to_string());
            }
            let modifier = match part.as_str() {
                "ctrl" => MOD_CONTROL,
                "alt" => MOD_ALT,
                "shift" => MOD_SHIFT,
                "super" => MOD_SUPER,
                _ => {
                    if let Some(first) = key.replace(part.clone()) {
                        return Err(format!(
                            "solo se admite una tecla final; llegaron «{first}» y «{part}»."
                        ));
                    }
                    continue;
                }
            };
            modifiers |= modifier;
        }

        let key = key.ok_or_else(|| "falta la tecla final del atajo.".to_string())?;
        let vk = vk_for_key(&key)
            .ok_or_else(|| format!("tecla no soportada para atajo global: {key}"))?;
        Ok(Self { modifiers, vk })
    }

    /// `true` para Impr Pant sin modificadores, en cualquier plataforma.
    ///
    /// Es la tecla que en Windows no se retiene sobre una ventana (RC-02) y la
    /// que en Linux registra Rune como atajo de ventana. No dice nada del host:
    /// eso lo decide [`Self::needs_thread_hotkey`].
    pub fn is_bare_printscreen(&self) -> bool {
        self.modifiers == 0 && self.vk == VK_SNAPSHOT
    }

    /// `true` solo para Impr Pant sin modificadores, y solo en Windows.
    ///
    /// Es el único caso medido en que Windows no retiene el registro ligado a
    /// ventana (RC-02), así que debe ir a un hotkey de hilo. Fuera de Windows
    /// Rune gestiona los atajos globales en el hilo de UI (Carbon en macOS,
    /// grabs X11 o el portal en Linux) y el host de hilo Win32 no existe:
    /// `ThreadHotkey::spawn` devuelve `Unsupported`. La decisión no depende de
    /// ninguna ventana ni de su visibilidad: esta función no recibe ni
    /// consulta ese estado a propósito.
    pub fn needs_thread_hotkey(&self) -> bool {
        cfg!(windows) && self.is_bare_printscreen()
    }

    /// Elige la forma de registro como valor explícito, para que `ui.rs` no
    /// duplique la decisión de [`Self::needs_thread_hotkey`].
    pub fn host_kind(&self) -> HostKind {
        if self.needs_thread_hotkey() {
            HostKind::Thread
        } else {
            HostKind::Window
        }
    }

    /// Máscara que se pasa a `RegisterHotKey`: modificadores y `MOD_NOREPEAT`.
    ///
    /// `MOD_NOREPEAT` va siempre para que mantener la tecla no dispare el
    /// handler en ráfaga; `modifiers` nunca lo incluye y esta función lo añade.
    pub fn win32_modifiers(&self) -> u32 {
        self.modifiers | MOD_NOREPEAT
    }
}

/// Traduce la tecla canónica a su código virtual, o `None` si no se soporta.
///
/// El conjunto es deliberadamente corto: `printscreen`, `a`..`z`, `0`..`9` y
/// `f1`..`f24`. Cualquier otra tecla de `crate::hotkeys` (flechas, `tab`, …)
/// queda fuera hasta que haga falta y se pruebe.
fn vk_for_key(key: &str) -> Option<u16> {
    if key == "printscreen" {
        return Some(VK_SNAPSHOT);
    }
    let mut chars = key.chars();
    if let (Some(first), None) = (chars.next(), chars.next()) {
        if first.is_ascii_lowercase() {
            return Some(first.to_ascii_uppercase() as u16);
        }
        if first.is_ascii_digit() {
            return Some(first as u16);
        }
        return None;
    }
    let number = key.strip_prefix('f')?.parse::<u8>().ok()?;
    (1..=24)
        .contains(&number)
        .then(|| 0x70 + u16::from(number) - 1)
}

// ---------------------------------------------------------------------------
// Host de hilo
// ---------------------------------------------------------------------------

/// Atajo global registrado en un hilo propio de la fachada.
///
/// El hilo, su cola de mensajes y `RegisterHotKey` viven en
/// [`crate::platform`]; este tipo conserva la firma que usa `ui.rs` (atajo ya
/// analizado) y traduce los fallos del backend a los mensajes de siempre.
#[derive(Debug)]
pub struct ThreadHotkey(crate::platform::ThreadHotkey);

impl ThreadHotkey {
    /// Arranca el hilo y bloquea hasta saber si `RegisterHotKey` funcionó.
    ///
    /// `on_trigger` corre en el hilo del host: reenvía a la UI con
    /// `AppHandle::update`.
    pub fn spawn(chord: Chord, on_trigger: Box<dyn Fn() + Send + 'static>) -> Result<Self, String> {
        crate::platform::ThreadHotkey::spawn(chord.win32_modifiers(), chord.vk, on_trigger)
            .map(Self)
            .map_err(|error| match error {
                crate::platform::HotkeyError::ThreadSpawn(error) => {
                    format!("no se pudo crear el hilo del atajo: {error}")
                }
                crate::platform::HotkeyError::Register(code) => {
                    format!("RegisterHotKey falló ({chord:?}, GetLastError={code})")
                }
                crate::platform::HotkeyError::EndedEarly => {
                    "el hilo del atajo terminó antes de confirmar el registro.".to_string()
                }
                crate::platform::HotkeyError::Unsupported => {
                    "los atajos globales de hilo solo están soportados en Windows.".to_string()
                }
            })
    }

    /// Señala al hilo que salga y lo espera. Idempotente.
    pub fn stop(&mut self) {
        self.0.stop();
    }
}

// ---------------------------------------------------------------------------
// Pruebas
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(text: &str) -> Chord {
        Chord::parse(text).unwrap_or_else(|error| panic!("«{text}» debería analizar: {error}"))
    }

    // 1a
    #[test]
    fn parse_accepts_stored_and_canonical_forms() {
        assert_eq!(
            chord("Impr Pant"),
            Chord {
                modifiers: 0,
                vk: VK_SNAPSHOT
            }
        );
        assert_eq!(chord("Ctrl+Impr Pant").modifiers, MOD_CONTROL);
        assert_eq!(chord("Ctrl+Impr Pant").vk, VK_SNAPSHOT);
        assert_eq!(
            chord("Ctrl+Mayús+S"),
            Chord {
                modifiers: MOD_CONTROL | MOD_SHIFT,
                vk: 0x53
            }
        );
        assert_eq!(
            chord("ctrl+shift+printscreen"),
            Chord {
                modifiers: MOD_CONTROL | MOD_SHIFT,
                vk: VK_SNAPSHOT
            }
        );
        assert_eq!(
            chord("alt+f13"),
            Chord {
                modifiers: MOD_ALT,
                vk: 0x7C
            }
        );
        assert_eq!(
            chord("super+f9"),
            Chord {
                modifiers: MOD_SUPER,
                vk: 0x78
            }
        );
    }

    // 1b
    #[test]
    fn parse_ignores_case_and_outer_spaces() {
        assert_eq!(chord("  impr pant  "), chord("Impr Pant"));
        assert_eq!(chord("CTRL+MAYÚS+S"), chord("ctrl+shift+s"));
        assert_eq!(chord(" Control + Shift + S "), chord("ctrl+shift+s"));
        assert_eq!(chord("Alt+F13"), chord("alt+f13"));
        assert_eq!(chord("tecla windows+f9"), chord("super+f9"));
    }

    // 1c
    #[test]
    fn parse_maps_every_supported_key() {
        assert_eq!(chord("ctrl+a").vk, 0x41);
        assert_eq!(chord("ctrl+z").vk, 0x5A);
        assert_eq!(chord("ctrl+0").vk, 0x30);
        assert_eq!(chord("ctrl+9").vk, 0x39);
        assert_eq!(chord("ctrl+f1").vk, 0x70);
        assert_eq!(chord("ctrl+f24").vk, 0x87);
    }

    // 1d
    #[test]
    fn parse_rejects_invalid_chords() {
        for text in ["no es un atajo", "ctrl+", "f25", "", "   ", "ctrl+banana"] {
            let error = Chord::parse(text).expect_err(text);
            assert!(!error.is_empty(), "«{text}» necesita mensaje");
        }
        let unsupported = Chord::parse("f25").unwrap_err();
        assert!(
            unsupported.starts_with("tecla no soportada para atajo global: "),
            "mensaje inesperado: {unsupported}"
        );
        assert!(Chord::parse("ctrl+f25").is_err());
        assert!(Chord::parse("ctrl+shift").is_err());
        assert!(Chord::parse("ctrl+s+a").is_err());
    }

    // 2
    #[test]
    fn only_plain_printscreen_needs_the_thread_host_on_windows() {
        let bare = chord("Impr Pant");
        assert!(bare.is_bare_printscreen());
        assert!(chord("impr pant").is_bare_printscreen());
        assert!(!chord("Ctrl+Impr Pant").is_bare_printscreen());
        assert!(!chord("Ctrl+Mayús+S").is_bare_printscreen());
        assert_eq!(bare.needs_thread_hotkey(), cfg!(windows));
        assert_eq!(chord("impr pant").needs_thread_hotkey(), cfg!(windows));
        assert!(!chord("Ctrl+Impr Pant").needs_thread_hotkey());
        assert!(!chord("Ctrl+Mayús+Impr Pant").needs_thread_hotkey());
        assert!(!chord("Ctrl+Mayús+S").needs_thread_hotkey());
        assert!(!chord("F13").needs_thread_hotkey());
        let bare_kind = if cfg!(windows) {
            HostKind::Thread
        } else {
            HostKind::Window
        };
        assert_eq!(bare.host_kind(), bare_kind);
        assert_eq!(chord("Ctrl+Impr Pant").host_kind(), HostKind::Window);
    }

    // 2a
    #[test]
    fn the_thread_host_is_windows_only_even_for_a_bare_printscreen() {
        // La rama no Windows se prueba en cualquier host: Rune registra el
        // atajo en el hilo de UI y `ThreadHotkey::spawn` devuelve Unsupported.
        assert!(needs_thread_hotkey_on(true, 0, VK_SNAPSHOT));
        assert!(!needs_thread_hotkey_on(false, 0, VK_SNAPSHOT));
        assert!(!needs_thread_hotkey_on(true, MOD_CONTROL, VK_SNAPSHOT));
        assert!(!needs_thread_hotkey_on(true, 0, 0x41));
        assert!(!needs_thread_hotkey_on(false, MOD_CONTROL, VK_SNAPSHOT));
    }

    // 2b
    #[test]
    fn print_and_prtsc_aliases_share_the_host_decision() {
        let bare_kind = if cfg!(windows) {
            HostKind::Thread
        } else {
            HostKind::Window
        };
        for alias in ["print", "prtsc", "prt sc", "printscreen"] {
            assert_eq!(chord(alias), chord("Impr Pant"), "«{alias}»");
            assert_eq!(chord(alias).host_kind(), bare_kind, "«{alias}»");
            assert_eq!(
                chord(&format!("Ctrl+{alias}")).host_kind(),
                HostKind::Window,
                "Ctrl+«{alias}»"
            );
        }
    }

    // 3
    #[test]
    fn win32_modifiers_always_include_norepeat() {
        assert_eq!(chord("Ctrl+Impr Pant").win32_modifiers(), 0x4002);
        assert_eq!(chord("Impr Pant").win32_modifiers(), MOD_NOREPEAT);
        assert_eq!(chord("Impr Pant").win32_modifiers(), 0x4000);
        assert_eq!(
            chord("Ctrl+Mayús+S").win32_modifiers(),
            MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT
        );
        assert_eq!(chord("Ctrl+Mayús+S").win32_modifiers(), 0x4006);
        // `MOD_NOREPEAT` nunca se mezcla con el campo: lo añade la función.
        assert_eq!(chord("Ctrl+Impr Pant").modifiers, MOD_CONTROL);
    }

    // 4
    #[test]
    fn needs_thread_hotkey_is_pure_and_never_asks_about_windows() {
        // Contrato de vida: la decisión es función solo del atajo. Si alguien
        // la ata al panel, necesitará otro parámetro y esta firma no compilará.
        let decision: fn(&Chord) -> bool = Chord::needs_thread_hotkey;
        let plain = Chord {
            modifiers: 0,
            vk: VK_SNAPSHOT,
        };
        assert_eq!(decision(&plain), cfg!(windows));
        // Repetir la consulta no cambia nada: no lee estado del proceso.
        assert_eq!(decision(&plain), chord("Impr Pant").needs_thread_hotkey());
        // Mismos campos, mismo resultado, venga de `parse` o a mano.
        let manual = Chord {
            modifiers: MOD_CONTROL,
            vk: VK_SNAPSHOT,
        };
        assert_eq!(
            decision(&manual),
            chord("ctrl+printscreen").needs_thread_hotkey()
        );
        assert!(!decision(&manual));
    }
}

/// Utilidades solo para pruebas de este crate.
///
/// El hilo real y su cola de mensajes los ofrece el backend de la fachada sin
/// llamar a `RegisterHotKey`: ninguna prueba toca el registro de atajos de
/// Windows ni puede robarle Impr Pant al usuario.
#[cfg(all(test, windows))]
pub(crate) mod test_support {
    use super::ThreadHotkey;
    use std::sync::{Arc, atomic::AtomicBool};

    /// Arranca un hilo con cola de mensajes que termina al recibir `WM_QUIT`,
    /// igual que el host real. Devuelve el host y la bandera que el hilo marca
    /// justo antes de terminar.
    pub(crate) fn fake_host() -> (ThreadHotkey, Arc<AtomicBool>) {
        let (host, ended) = crate::platform::test_support::fake_host();
        (ThreadHotkey(host), ended)
    }
}
