//! Host de atajos globales que Windows solo retiene ligados a la cola de un hilo.
//!
//! `docs/swarm/reports/RC-02-printscreen-persistence.md` mide que
//! `RegisterHotKey(VK_SNAPSHOT)` sin modificadores ligado a una ventana devuelve
//! `TRUE` y Windows **no** retiene la tecla; con `hwnd = NULL` (hotkey de hilo)
//! sí la retiene mientras viva ese hilo. Este módulo concentra ese caso: un
//! hilo propio registra el atajo, bombea su cola de mensajes y entrega cada
//! `WM_HOTKEY` al llamador.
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
//! el disco y no crea ventanas (el atajo vive en la cola del hilo). La única
//! parte que usa Win32 es el registro y el bucle de mensajes.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API del host de atajos ejercitada por las pruebas; el binario usa un subconjunto"
    )
)]
use std::{
    sync::mpsc,
    thread::{self, JoinHandle},
    time::Duration,
};

use windows_sys::Win32::{
    Foundation::{GetLastError, HWND},
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey},
        WindowsAndMessaging::{GetMessageW, MSG, PostThreadMessageW, WM_HOTKEY, WM_QUIT},
    },
};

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

/// Identificador del atajo dentro de la cola del hilo del host.
///
/// Solo se compara contra `wParam` en ese hilo, así que un valor fijo no choca
/// con nada: cada `ThreadHotkey` tiene su propia cola y su propio registro.
const HOTKEY_ID: i32 = 0x484B;

/// Intentos de `PostThreadMessageW` al parar el hilo (1 ms entre intentos).
const STOP_POST_ATTEMPTS: u32 = 50;

/// Qué pide un mensaje de la cola del host.
///
/// Es la única regla que convierte mensajes en disparos, separada del bucle
/// para poder probarla con `MSG` propios (sin registro real ni entrada).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HostMessage {
    /// `WM_HOTKEY` con el id de este host: el llamador corre exactamente una vez.
    Trigger,
    /// Cualquier otra cosa: seguir bombeando.
    Ignore,
}

/// Clasifica un mensaje ya recibido de la cola del hilo.
fn classify_message(message: &MSG) -> HostMessage {
    if message.message == WM_HOTKEY && message.wParam == HOTKEY_ID as usize {
        HostMessage::Trigger
    } else {
        HostMessage::Ignore
    }
}

/// Atajo global: máscara de modificadores (`MOD_*`, sin `MOD_NOREPEAT`) y tecla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    pub modifiers: u32,
    pub vk: u16,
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

    /// `true` solo para Impr Pant sin modificadores.
    ///
    /// Es el único caso medido en que Windows no retiene el registro ligado a
    /// ventana (RC-02), así que debe ir a un hotkey de hilo. La decisión no
    /// depende de ninguna ventana ni de su visibilidad: esta función no recibe
    /// ni consulta ese estado a propósito.
    pub fn needs_thread_hotkey(&self) -> bool {
        self.modifiers == 0 && self.vk == VK_SNAPSHOT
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

/// Atajo registrado en un hilo propio con `RegisterHotKey(0, …)`.
///
/// Mientras el hilo vive, Windows retiene la tecla; el hilo bombea su cola y
/// llama al handler por cada `WM_HOTKEY` de [`HOTKEY_ID`]. Al parar, desregistra
/// el atajo y termina.
#[derive(Debug)]
pub struct ThreadHotkey {
    /// Id del hilo, necesario para `PostThreadMessageW`.
    thread_id: u32,
    /// `None` tras `stop()`, para que sea idempotente.
    handle: Option<JoinHandle<()>>,
}

impl ThreadHotkey {
    /// Arranca el hilo y bloquea hasta saber si `RegisterHotKey` funcionó.
    ///
    /// El hilo registra antes de bombear y, si el registro falla, sale sin
    /// bucle. `on_trigger` corre en ese hilo: reenvía a la UI con
    /// `AppHandle::update`.
    pub fn spawn(chord: Chord, on_trigger: Box<dyn Fn() + Send + 'static>) -> Result<Self, String> {
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, u32>>();
        let handle = thread::Builder::new()
            .name("hotkey-host".to_string())
            .spawn(move || run_host(chord, on_trigger, &ready_tx))
            .map_err(|error| format!("no se pudo crear el hilo del atajo: {error}"))?;

        match ready_rx.recv() {
            Ok(Ok(thread_id)) => Ok(Self {
                thread_id,
                handle: Some(handle),
            }),
            Ok(Err(code)) => {
                let _ = handle.join();
                Err(format!(
                    "RegisterHotKey falló ({chord:?}, GetLastError={code})"
                ))
            }
            Err(_) => {
                let _ = handle.join();
                Err("el hilo del atajo terminó antes de confirmar el registro.".to_string())
            }
        }
    }

    /// Señala al hilo que salga y lo espera. Idempotente.
    ///
    /// Se postea `WM_QUIT` a la cola del hilo; `GetMessageW` lo devuelve como 0,
    /// el hilo desregistra el atajo y termina. `PostThreadMessageW` exige que
    /// la cola exista, y existe desde que el registro tuvo éxito, pero se
    /// reintenta por si el hilo aún no había llegado a `GetMessageW`.
    pub fn stop(&mut self) {
        let Some(handle) = self.handle.take() else {
            return;
        };
        let mut attempts = 0;
        // SAFETY: `thread_id` salió de `GetCurrentThreadId` en el hilo vivo;
        // `WM_QUIT` sin parámetros es el cierre normal de un bucle de mensajes.
        while unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) } == 0
            && attempts < STOP_POST_ATTEMPTS
        {
            attempts += 1;
            thread::sleep(Duration::from_millis(1));
        }
        let _ = handle.join();
    }
}

impl Drop for ThreadHotkey {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Cuerpo del hilo: registrar, confirmar, bombear y cerrar.
///
/// El registro va antes que cualquier bombeo: si Windows lo rechaza no queda
/// bucle que alimentar y el hilo termina. La confirmación se manda por canal
/// para que [`ThreadHotkey::spawn`] bloquee hasta conocerla.
fn run_host(
    chord: Chord,
    on_trigger: Box<dyn Fn() + Send + 'static>,
    ready: &mpsc::Sender<Result<u32, u32>>,
) {
    let null: HWND = std::ptr::null_mut();
    // SAFETY: `GetCurrentThreadId` no falla ni toca memoria.
    let thread_id = unsafe { GetCurrentThreadId() };

    // SAFETY: `hwnd = NULL` registra en la cola de este hilo, que es lo que
    // retiene Impr Pant (RC-02). `chord` ya está validado por `Chord::parse`.
    let registered = unsafe {
        RegisterHotKey(
            null,
            HOTKEY_ID,
            chord.win32_modifiers(),
            u32::from(chord.vk),
        )
    };
    if registered == 0 {
        // SAFETY: `GetLastError` solo lee el último error del hilo.
        let code = unsafe { GetLastError() };
        let _ = ready.send(Err(code));
        return;
    }

    if ready.send(Ok(thread_id)).is_err() {
        // El llamador desapareció: nadie va a parar el hilo, así que se cierra.
        // SAFETY: mismo registro que se acaba de crear en este hilo.
        unsafe { UnregisterHotKey(null, HOTKEY_ID) };
        return;
    }

    let mut message = MSG::default();
    loop {
        // SAFETY: `message` es un MSG válido y propio; hwnd NULL filtra la cola
        // del hilo, que es donde vive el registro.
        let result = unsafe { GetMessageW(&mut message, null, 0, 0) };
        if result <= 0 {
            // 0 = WM_QUIT (parada pedida por `stop`), -1 = error de la cola.
            break;
        }
        if classify_message(&message) == HostMessage::Trigger {
            on_trigger();
        }
    }

    // SAFETY: desregistra el mismo atajo del mismo hilo antes de terminar.
    unsafe { UnregisterHotKey(null, HOTKEY_ID) };
}

// ---------------------------------------------------------------------------
// Pruebas
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_KEYDOWN;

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
    fn only_plain_printscreen_needs_the_thread_host() {
        assert!(chord("Impr Pant").needs_thread_hotkey());
        assert!(chord("impr pant").needs_thread_hotkey());
        assert!(!chord("Ctrl+Impr Pant").needs_thread_hotkey());
        assert!(!chord("Ctrl+Mayús+Impr Pant").needs_thread_hotkey());
        assert!(!chord("Ctrl+Mayús+S").needs_thread_hotkey());
        assert!(!chord("F13").needs_thread_hotkey());
        assert_eq!(chord("Impr Pant").host_kind(), HostKind::Thread);
        assert_eq!(chord("Ctrl+Impr Pant").host_kind(), HostKind::Window);
    }

    // 2b
    #[test]
    fn print_and_prtsc_aliases_share_the_host_decision() {
        for alias in ["print", "prtsc", "prt sc", "printscreen"] {
            assert_eq!(chord(alias), chord("Impr Pant"), "«{alias}»");
            assert_eq!(chord(alias).host_kind(), HostKind::Thread, "«{alias}»");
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
        assert!(decision(&plain));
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

    // 5
    #[test]
    fn stop_is_idempotent_and_ends_the_host_thread() {
        use std::sync::atomic::Ordering;

        let (mut host, ended) = test_support::fake_host();
        host.stop();
        assert!(
            ended.load(Ordering::SeqCst),
            "stop debe esperar a que el hilo termine"
        );
        // Idempotente: la segunda llamada no bloquea ni falla.
        host.stop();
    }

    // 6
    #[test]
    fn dropping_the_host_stops_it_too() {
        use std::sync::atomic::Ordering;

        let (host, ended) = test_support::fake_host();
        drop(host);
        assert!(ended.load(Ordering::SeqCst), "Drop debe parar el hilo");
    }

    // 7
    #[test]
    fn classification_triggers_only_for_our_hotkey_id() {
        let hotkey = MSG {
            message: WM_HOTKEY,
            wParam: HOTKEY_ID as usize,
            ..MSG::default()
        };
        assert_eq!(classify_message(&hotkey), HostMessage::Trigger);
        let other_id = MSG {
            message: WM_HOTKEY,
            wParam: HOTKEY_ID as usize + 1,
            ..MSG::default()
        };
        assert_eq!(classify_message(&other_id), HostMessage::Ignore);
        let other_message = MSG {
            message: WM_KEYDOWN,
            wParam: HOTKEY_ID as usize,
            ..MSG::default()
        };
        assert_eq!(classify_message(&other_message), HostMessage::Ignore);
    }

    // 8
    #[test]
    fn one_wm_hotkey_with_the_host_id_runs_the_handler_exactly_once() {
        use std::sync::atomic::Ordering;

        let (mut host, presses) = test_support::triggerable_host();
        // El id ajeno y un mensaje cualquiera no cuentan; el propio, una vez.
        test_support::post(&host, WM_HOTKEY, HOTKEY_ID as usize + 1);
        test_support::post(&host, WM_KEYDOWN, HOTKEY_ID as usize);
        test_support::post(&host, WM_HOTKEY, HOTKEY_ID as usize);
        // `stop` postea WM_QUIT detrás: la cola FIFO ya procesó lo anterior.
        host.stop();
        assert_eq!(
            presses.load(Ordering::SeqCst),
            1,
            "un WM_HOTKEY propio dispara el handler una sola vez"
        );
    }
}

/// Utilidades solo para pruebas de este crate.
///
/// Permiten ejercitar la parada del host con un hilo real y su cola de
/// mensajes, pero **sin** llamar a `RegisterHotKey`: ninguna prueba toca el
/// registro de atajos de Windows ni puede robarle Impr Pant al usuario.
#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{PM_NOREMOVE, PeekMessageW};

    /// Arranca un hilo con cola de mensajes que termina al recibir `WM_QUIT`,
    /// igual que el host real. Devuelve el host y la bandera que el hilo marca
    /// justo antes de terminar.
    pub(crate) fn fake_host() -> (ThreadHotkey, Arc<AtomicBool>) {
        let ended = Arc::new(AtomicBool::new(false));
        let flag = ended.clone();
        let (id_tx, id_rx) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("hotkey-host-test".to_string())
            .spawn(move || {
                let mut message = MSG::default();
                // Crea la cola del hilo antes de publicar su id: `stop` postea
                // WM_QUIT y `PostThreadMessageW` exige que la cola ya exista.
                // SAFETY: mensaje propio y cola del hilo actual; no se retira nada.
                unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE) };
                // SAFETY: `GetCurrentThreadId` no falla ni toca memoria.
                id_tx
                    .send(unsafe { GetCurrentThreadId() })
                    .expect("id del hilo");
                // SAFETY: mismo MSG válido; bloquea hasta que `stop` postee WM_QUIT.
                unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) };
                flag.store(true, Ordering::SeqCst);
            })
            .expect("no se pudo crear el hilo de prueba");
        let thread_id = id_rx.recv().expect("el hilo de prueba no publicó su id");
        (
            ThreadHotkey {
                thread_id,
                handle: Some(handle),
            },
            ended,
        )
    }

    /// Arranca un hilo con cola de mensajes que cuenta cada `WM_HOTKEY` con el
    /// id del host usando la misma clasificación que el bucle real, y termina
    /// con `WM_QUIT`. Sin `RegisterHotKey`: no reclama ninguna tecla.
    pub(crate) fn triggerable_host() -> (ThreadHotkey, Arc<AtomicUsize>) {
        let presses = Arc::new(AtomicUsize::new(0));
        let counter = presses.clone();
        let (id_tx, id_rx) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("hotkey-host-test".to_string())
            .spawn(move || {
                let mut message = MSG::default();
                // SAFETY: cola del hilo actual; solo se consulta, nada se retira.
                unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE) };
                // SAFETY: `GetCurrentThreadId` no falla ni toca memoria.
                id_tx
                    .send(unsafe { GetCurrentThreadId() })
                    .expect("id del hilo");
                loop {
                    // SAFETY: MSG propio de este hilo; mismo bucle que `run_host`.
                    let result = unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) };
                    if result <= 0 {
                        break;
                    }
                    if classify_message(&message) == HostMessage::Trigger {
                        counter.fetch_add(1, Ordering::SeqCst);
                    }
                }
            })
            .expect("no se pudo crear el hilo de prueba");
        let thread_id = id_rx.recv().expect("el hilo de prueba no publicó su id");
        (
            ThreadHotkey {
                thread_id,
                handle: Some(handle),
            },
            presses,
        )
    }

    /// Encola un mensaje en la cola del hilo del host (pruebas).
    pub(crate) fn post(host: &ThreadHotkey, message: u32, wparam: usize) {
        // SAFETY: `thread_id` salió de `GetCurrentThreadId` en un hilo vivo con
        // cola creada; el mensaje es un número y no toca memoria.
        let posted = unsafe { PostThreadMessageW(host.thread_id, message, wparam, 0) };
        assert_ne!(posted, 0, "PostThreadMessageW({message:#x}) falló");
    }
}
