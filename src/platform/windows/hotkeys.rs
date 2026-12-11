//! Host Win32 de atajos globales: hilo propio con cola de mensajes.
//!
//! `docs/swarm/reports/RC-02-printscreen-persistence.md` mide que
//! `RegisterHotKey(VK_SNAPSHOT)` sin modificadores ligado a una ventana
//! devuelve `TRUE` y Windows **no** retiene la tecla; con `hwnd = NULL`
//! (hotkey de hilo) sí la retiene mientras viva ese hilo. Este módulo
//! concentra ese caso: un hilo propio registra el atajo, bombea su cola de
//! mensajes y entrega cada `WM_HOTKEY` al llamador.
//!
//! La parte portable del contrato (analizar el atajo y decidir si necesita
//! hilo) vive en `crate::hotkey_host`; aquí solo queda el Win32.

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

/// Por qué no arrancó el host de atajos.
///
/// El llamador portable traduce cada variante a su mensaje de usuario; el
/// backend no redacta texto que dependa de tipos ajenos a la fachada.
#[derive(Debug)]
pub enum HotkeyError {
    /// No se pudo crear el hilo del host.
    ThreadSpawn(std::io::Error),
    /// `RegisterHotKey` rechazó el atajo con este `GetLastError`.
    Register(u32),
    /// El hilo terminó antes de confirmar el registro (el canal se cerró).
    EndedEarly,
}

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
    /// `modifiers` ya incluye `MOD_NOREPEAT` y `vk` es el código virtual: la
    /// fachada recibe valores planos para no depender del tipo de atajo del
    /// llamador. El hilo registra antes de bombear y, si el registro falla,
    /// sale sin bucle. `on_trigger` corre en ese hilo: reenvía a la UI con
    /// `AppHandle::update`.
    pub fn spawn(
        modifiers: u32,
        vk: u16,
        on_trigger: Box<dyn Fn() + Send + 'static>,
    ) -> Result<Self, HotkeyError> {
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, u32>>();
        let handle = thread::Builder::new()
            .name("hotkey-host".to_string())
            .spawn(move || run_host(modifiers, vk, on_trigger, &ready_tx))
            .map_err(HotkeyError::ThreadSpawn)?;

        match ready_rx.recv() {
            Ok(Ok(thread_id)) => Ok(Self {
                thread_id,
                handle: Some(handle),
            }),
            Ok(Err(code)) => {
                let _ = handle.join();
                Err(HotkeyError::Register(code))
            }
            Err(_) => {
                let _ = handle.join();
                Err(HotkeyError::EndedEarly)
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
    modifiers: u32,
    vk: u16,
    on_trigger: Box<dyn Fn() + Send + 'static>,
    ready: &mpsc::Sender<Result<u32, u32>>,
) {
    let null: HWND = std::ptr::null_mut();
    // SAFETY: `GetCurrentThreadId` no falla ni toca memoria.
    let thread_id = unsafe { GetCurrentThreadId() };

    // SAFETY: `hwnd = NULL` registra en la cola de este hilo, que es lo que
    // retiene Impr Pant (RC-02). El atajo ya está validado por el llamador.
    let registered = unsafe { RegisterHotKey(null, HOTKEY_ID, modifiers, u32::from(vk)) };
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
