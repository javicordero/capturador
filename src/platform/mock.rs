//! Backend mínimo para pruebas y hosts no Windows.
//!
//! Implementa lo que la fachada ya tiene abstraído, con la alternativa
//! portable más pequeña y honesta: no-op cuando no hay servicio equivalente o
//! una lectura del entorno documentada. El resto de servicios sigue siendo
//! Win32 y llegará aquí a medida que se migren (ver
//! `docs/swarm/reports/XPLAT-00-inventory.md`).

#![allow(dead_code)] // En Windows solo se compila para pruebas y no se reexporta.

pub use super::HotkeyError;
use super::{
    CivilTime, ClipboardFormat, PlatformCapabilities, RegistryError, RegistryHive, SystemLanguage,
};

/// Instancia única del proceso fuera de Windows.
///
/// El mock no abre mutex ni handle: existe para que el arranque compile con la
/// misma forma que en Windows y se descarta sin efecto.
#[derive(Debug)]
pub struct Instance;

/// Arranque del proceso fuera de Windows.
///
/// Todavía no hay instancia única nativa en el mock: siempre se obtiene una
/// instancia no-op válida. El bloqueo real depende del backend.
pub fn initialize() -> Result<Instance, String> {
    Ok(Instance)
}

/// Reporte de error fuera de Windows: se escribe en stderr, sin abrir diálogo.
pub fn report(message: &str) {
    eprintln!("{message}");
}

/// Propietario del portapapeles fuera de Windows.
///
/// No hay ventana oculta que crear: el tipo solo mantiene la misma superficie
/// que el backend Win32 para que el llamador compile igual.
pub struct ClipboardOwner;

/// Bloque de portapapeles en memoria, sin `HGLOBAL` fuera de Windows.
///
/// Guarda los bytes ya serializados para que las pruebas de serialización
/// puedan leerlos; no se entrega a ningún sistema.
pub struct ClipboardBlock(Vec<u8>);

impl ClipboardBlock {
    /// Reserva `len` bytes y los rellena en sitio, igual que el backend Win32.
    pub fn with_len(
        len: usize,
        fill: impl FnOnce(&mut [u8]) -> Result<(), String>,
    ) -> Result<Self, String> {
        if len == 0 {
            return Err("Bloque de portapapeles vacío".into());
        }
        let mut data = vec![0; len];
        fill(&mut data)?;
        Ok(Self(data))
    }

    /// Bytes del bloque, solo para las pruebas de serialización.
    #[cfg(test)]
    pub fn bytes(&self) -> Vec<u8> {
        self.0.clone()
    }
}

impl ClipboardOwner {
    /// Fuera de Windows no hay portapapeles que publicar: mismo error
    /// explícito siempre, sin simular éxito.
    pub fn publish(
        &self,
        _expected_sequence: u32,
        _formats: &mut [(ClipboardFormat, ClipboardBlock)],
    ) -> Result<(), String> {
        Err("el portapapeles solo está soportado en Windows".into())
    }
}

/// Secuencia de portapapeles fuera de Windows: no hay contador que leer.
pub fn clipboard_sequence() -> u32 {
    0
}

/// Fuera de Windows no hay ventana propietaria ni portapapeles: se devuelve el
/// mismo error explícito sin ejecutar la escritura.
pub fn with_clipboard_owner<R>(
    _write: impl FnOnce(&ClipboardOwner) -> Result<R, String>,
) -> Result<R, String> {
    Err("el portapapeles solo está soportado en Windows".into())
}

/// Real OS dark preference for `Theme::System`.
///
/// En un host no Windows todavía no hay preferencia que leer: se devuelve el
/// valor de Rune que el llamador pasa como `fallback`.
pub fn system_theme_dark(fallback: bool) -> bool {
    #[cfg(test)]
    if let Some(value) = crate::platform::forced_system_theme_dark() {
        return value;
    }
    fallback
}

/// En un host sin audio Win32 no se reproduce nada: el sonido solo confirma una
/// captura ya completada y nunca cambia su resultado.
pub fn play_sound(_wav: &'static [u8]) {}

/// Raíces del sistema fuera de Windows: la raíz de la jerarquía, que es la
/// única unidad lógica que existe en POSIX (el código del llamador ya la usaba).
pub fn logical_drives() -> Vec<std::path::PathBuf> {
    vec![std::path::PathBuf::from("/")]
}

/// Idioma de interfaz fuera de Windows.
///
/// No hay LANGID que consultar: se mira `LC_ALL` y luego `LANG` (por ejemplo
/// `es_ES.UTF-8`) y se usa el idioma primario. Sin variable se asume inglés,
/// el respaldo que ya tenía la rama no Windows.
pub fn system_ui_language() -> SystemLanguage {
    let locale = std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LANG"))
        .unwrap_or_default();
    super::api::language_from_locale(&locale)
}

/// Fuera de Windows no hay registro que leer.
pub fn read_hkcu_string(_subkey: &str, _value: &str) -> Option<String> {
    None
}

/// Clave de registro del backend no Windows.
///
/// No hay nada que abrir: constructores y operaciones devuelven siempre
/// [`RegistryError::Unsupported`], nunca un éxito fingido. El tipo existe solo
/// para que los llamadores compilen con la misma forma que en Windows.
#[derive(Debug)]
pub struct RegistryKey;

fn unsupported() -> RegistryError {
    RegistryError::Unsupported
}

impl RegistryKey {
    /// Fuera de Windows no hay claves que abrir.
    pub fn open_query(_hive: RegistryHive, _subkey: &str) -> Result<Self, RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay claves que abrir.
    pub fn open_write(_hive: RegistryHive, _subkey: &str) -> Result<Self, RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay claves que abrir.
    pub fn open_read_write(_hive: RegistryHive, _subkey: &str) -> Result<Self, RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay claves que crear.
    pub fn create(_hive: RegistryHive, _subkey: &str) -> Result<Self, RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay valores que leer.
    pub fn read_dword(&self, _name: &str) -> Result<Option<u32>, RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay valores que escribir.
    pub fn write_dword(&self, _name: &str, _value: u32) -> Result<(), RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay valores que leer.
    pub fn read_string(&self, _name: &str) -> Result<Option<String>, RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay valores que leer.
    pub fn read_text(&self, _name: &str) -> Result<Option<String>, RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay valores que escribir.
    pub fn write_string(&self, _name: &str, _value: &str) -> Result<(), RegistryError> {
        Err(unsupported())
    }

    /// Fuera de Windows no hay valores que borrar.
    pub fn delete_value(&self, _name: &str) -> Result<(), RegistryError> {
        Err(unsupported())
    }
}

/// Fuera de Windows no hay claves que borrar.
pub fn delete_key(_hive: RegistryHive, _subkey: &str) -> Result<(), RegistryError> {
    Err(unsupported())
}

/// Fuera de Windows no hay claves que borrar.
pub fn delete_tree(_hive: RegistryHive, _subkey: &str) -> Result<(), RegistryError> {
    Err(unsupported())
}

/// Fuera de Windows no hay distribución Win32 que consultar: ninguna tecla
/// produce un carácter AltGr que deba avisarse.
pub fn active_layout_char(_vk: u16) -> Option<char> {
    None
}

/// Fuera de Windows no hay una página única de ajustes de teclado: se
/// devuelve el error explícito en vez de abrir otra cosa.
pub fn open_keyboard_settings_without_window() -> Result<(), String> {
    Err("los ajustes de teclado no tienen una página única fuera de Windows".into())
}

/// Abrir archivos fuera de Windows no tiene implementación todavía: se
/// devuelve el mismo error explícito de antes en vez de fingir éxito.
pub fn open_in_default_app(_path: &std::path::Path) -> Result<(), String> {
    Err("abrir archivos solo está soportado en Windows".into())
}

/// Mostrar en la carpeta no tiene implementación en el backend de reserva.
pub fn show_in_folder(_path: &std::path::Path) -> Result<(), String> {
    Err("mostrar en carpeta solo está soportado en Linux y Windows".into())
}

/// Fuera de Windows no hay cursor de sistema que consultar.
pub fn cursor_position() -> Option<(i32, i32)> {
    None
}

/// Fuera de Windows no hay HWND que comparar con el cursor.
pub fn pointer_over_window(_window: &rune::WindowHandle) -> bool {
    false
}

/// Hora local fuera de Windows: `std` no trae una base de zonas horarias, así
/// que se devuelve la hora UTC tal cual (el mismo respaldo que tenía la rama
/// no Windows). No inventa un desplazamiento.
pub fn local_time(utc: CivilTime) -> Result<CivilTime, String> {
    Ok(utc)
}

/// Capacidades del backend no Windows: el mock no implementa ningún servicio
/// nativo del contrato; lo que sí ofrece (idioma por entorno, unidades POSIX,
/// hora UTC) es una lectura degradada, no una capacidad declarada.
pub fn capabilities() -> PlatformCapabilities {
    PlatformCapabilities::default()
}

/// Monitor activo fuera de Windows: no se duplica el mapeo de displays; Rune
/// resuelve el puntero donde corresponda.
pub fn active_display() -> rune::DisplayTarget {
    rune::DisplayTarget::UnderPointer
}

/// Host del backend mock: no hay ventanas nativas ni compositor, así que
/// cada operación se resuelve sin tocar el sistema.
#[derive(Clone, Copy, Debug, Default)]
pub struct MockCaptureHost;

impl super::api::CaptureHost for MockCaptureHost {
    type Window = rune::WindowHandle;

    fn foreground(&self) -> isize {
        0
    }

    fn hide(&self, _window: &rune::WindowHandle) -> Result<Option<bool>, String> {
        // Nada que ocultar de verdad: se trata como ocultada sin foco.
        Ok(Some(false))
    }

    fn show(&self, _window: &rune::WindowHandle, _focus: bool) -> bool {
        true
    }

    fn sync_compositor(&self) -> Result<(), String> {
        // No hay compositor que esperar en el mock.
        Ok(())
    }
}

/// Ventanas propias ocultadas antes de una captura en el mock.
///
/// Usa el mismo motor portable que Windows con [`MockCaptureHost`]: no hay
/// ventana nativa ni foco, pero el orden, la reversión y el permiso de
/// restauración se comportan igual.
pub type CaptureVisibility = super::api::CaptureVisibility<MockCaptureHost>;

/// Ventana sintética de las pruebas del motor de visibilidad.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FakeWindow(pub u32);

/// Qué hace el host falso en cada `hide`, en orden.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FakeHide {
    /// Oculta la ventana; `focused` es si tenía el primer plano.
    Hidden { focused: bool },
    /// La ventana ya no existe: se salta.
    Closed,
    /// La ocultación falla.
    Fail,
}

/// Llamada registrada por el host falso.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FakeCall {
    Hide(u32),
    Show {
        window: u32,
        focus: bool,
    },
    /// Espera de composición (una por lote, tras la última ocultación).
    Sync,
}

#[cfg(test)]
#[derive(Default)]
struct FakeState {
    foreground: isize,
    settled: isize,
    pending: std::collections::VecDeque<FakeHide>,
    focus_granted: bool,
    sync_fails: bool,
    calls: Vec<FakeCall>,
}

/// Host de captura falso para las pruebas puras del motor portable.
///
/// Registra cada llamada y permite guionizar el resultado de cada ocultación
/// (éxito con o sin foco, ventana cerrada o fallo), el primer plano que queda
/// tras ocultar y si el sistema concede el foco al mostrar. El estado se
/// comparte entre clones, así que la prueba conserva una copia para consultar
/// el registro y cambiar el foco mientras el motor posee otra.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct FakeCaptureHost {
    state: std::rc::Rc<std::cell::RefCell<FakeState>>,
}

#[cfg(test)]
impl FakeCaptureHost {
    /// Host con este primer plano inicial y el que queda tras ocultar.
    pub fn new(foreground: isize, settled: isize) -> Self {
        let host = Self::default();
        {
            let mut state = host.state.borrow_mut();
            state.foreground = foreground;
            state.settled = settled;
            state.focus_granted = true;
        }
        host
    }

    /// Guioniza las siguientes ocultaciones, en orden.
    pub fn plan(self, hides: impl IntoIterator<Item = FakeHide>) -> Self {
        self.state.borrow_mut().pending = hides.into_iter().collect();
        self
    }

    /// Hace que el sistema rechace el foco al mostrar.
    pub fn refuse_focus(self) -> Self {
        self.state.borrow_mut().focus_granted = false;
        self
    }

    /// Hace que falle la espera de composición.
    pub fn fail_sync(self) -> Self {
        self.state.borrow_mut().sync_fails = true;
        self
    }

    /// Cambia el primer plano actual (p. ej. el usuario cambió de aplicación
    /// durante la selección).
    pub fn set_foreground(&self, foreground: isize) {
        self.state.borrow_mut().foreground = foreground;
    }

    /// Llamadas registradas hasta ahora, en orden.
    pub fn calls(&self) -> Vec<FakeCall> {
        self.state.borrow().calls.clone()
    }
}

#[cfg(test)]
impl super::api::CaptureHost for FakeCaptureHost {
    type Window = FakeWindow;

    fn foreground(&self) -> isize {
        self.state.borrow().foreground
    }

    fn hide(&self, window: &FakeWindow) -> Result<Option<bool>, String> {
        let mut state = self.state.borrow_mut();
        state.calls.push(FakeCall::Hide(window.0));
        match state
            .pending
            .pop_front()
            .unwrap_or(FakeHide::Hidden { focused: false })
        {
            FakeHide::Hidden { focused } => {
                let settled = state.settled;
                state.foreground = settled;
                Ok(Some(focused))
            }
            FakeHide::Closed => Ok(None),
            FakeHide::Fail => Err("fallo de ocultación simulado".into()),
        }
    }

    fn show(&self, window: &FakeWindow, focus: bool) -> bool {
        let mut state = self.state.borrow_mut();
        state.calls.push(FakeCall::Show {
            window: window.0,
            focus,
        });
        !focus || state.focus_granted
    }

    fn sync_compositor(&self) -> Result<(), String> {
        let mut state = self.state.borrow_mut();
        state.calls.push(FakeCall::Sync);
        if state.sync_fails {
            Err("fallo de sincronización simulado".into())
        } else {
            Ok(())
        }
    }
}

/// No-op documentado: fuera de Windows el tamaño interior que pide Rune ya es
/// el real; la corrección de `AdjustWindowRectExForDpi` es un defecto Win32.
pub fn fit_client_size(
    _window: &rune::WindowHandle,
    _width_pt: f32,
    _height_pt: f32,
) -> Result<(), String> {
    Ok(())
}

/// No-op documentado: el mock no tiene superficie nativa que recortar.
pub fn round_window(_window: &rune::WindowHandle, _radius_pt: f32) -> Result<(), String> {
    Ok(())
}

/// No-op documentado: solo DWM redondea el marco nativo.
pub fn request_rounded_corners(_window: &rune::WindowHandle) -> Result<(), String> {
    Ok(())
}

/// No-op documentado: no hay compositor que sincronizar en el mock.
pub fn sync_compositor() -> Result<(), String> {
    Ok(())
}

/// El mock no tiene panel nativo: no hay estilo que cambiar.
pub fn set_panel_no_activate(
    _window: &rune::WindowHandle,
    _no_activate: bool,
) -> Result<(), String> {
    Err("la activación del panel no está disponible en esta plataforma".into())
}

/// El mock no tiene panel nativo al que dar el teclado.
pub fn activate_for_keyboard(_window: &rune::WindowHandle) -> Result<(), String> {
    Err("la activación del panel no está disponible en esta plataforma".into())
}

/// Host de atajos globales fuera de Windows.
///
/// No hay cola de mensajes Win32 ni `RegisterHotKey`: registrar devuelve el
/// error explícito en vez de fingir éxito. Se conserva el nombre y la forma del
/// backend real (`spawn`/`stop`) para que la fachada exporte la misma
/// superficie cuando el host de atajos sea portable.
#[derive(Debug)]
pub struct ThreadHotkey;

impl ThreadHotkey {
    /// En este host no existe registro de atajos globales: siempre falla con
    /// [`HotkeyError::Unsupported`], el mismo motivo explícito que el host
    /// portable traduce a su mensaje de usuario.
    pub fn spawn(
        _modifiers: u32,
        _vk: u16,
        _on_trigger: Box<dyn Fn() + Send + 'static>,
    ) -> Result<Self, HotkeyError> {
        Err(HotkeyError::Unsupported)
    }

    /// Sin hilo no hay nada que parar; idempotente como el host real.
    pub fn stop(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_declares_no_native_capability() {
        // Literal completo a propósito: un campo nuevo del contrato obliga a
        // decidir aquí si el mock lo soporta.
        assert_eq!(
            capabilities(),
            PlatformCapabilities {
                capture: false,
                window_capture: false,
                capture_exclusion: false,
                global_pointer: false,
                global_hotkeys: false,
                printscreen_setup: false,
                panel_no_activate: false,
                tray: false,
                dialogs: false,
                login_item: false,
                clipboard: false,
                registry: false,
                system_theme: false,
                sound: false,
            }
        );
    }

    // --- motor portable de visibilidad ---

    use super::super::api::CaptureVisibility as Visibility;

    fn window(id: u32) -> FakeWindow {
        FakeWindow(id)
    }

    #[test]
    fn capture_visibility_hides_in_order_and_restores_in_reverse() {
        let host = FakeCaptureHost::new(10, 20).plan([
            FakeHide::Hidden { focused: false },
            FakeHide::Hidden { focused: false },
            FakeHide::Hidden { focused: false },
        ]);
        let (a, b, c) = (window(1), window(2), window(3));
        let visibility = Visibility::hide_windows_with(host.clone(), [&a, &b, &c]).unwrap();
        assert_eq!(
            host.calls(),
            vec![
                FakeCall::Hide(1),
                FakeCall::Hide(2),
                FakeCall::Hide(3),
                FakeCall::Sync
            ]
        );
        assert!(visibility.restore());
        assert_eq!(
            host.calls(),
            vec![
                FakeCall::Hide(1),
                FakeCall::Hide(2),
                FakeCall::Hide(3),
                FakeCall::Sync,
                FakeCall::Show {
                    window: 3,
                    focus: false
                },
                FakeCall::Show {
                    window: 2,
                    focus: false
                },
                FakeCall::Show {
                    window: 1,
                    focus: false
                },
            ]
        );
    }

    #[test]
    fn capture_visibility_rolls_back_the_windows_already_hidden() {
        let host =
            FakeCaptureHost::new(10, 20).plan([FakeHide::Hidden { focused: true }, FakeHide::Fail]);
        let (a, b) = (window(1), window(2));
        let error = Visibility::hide_windows_with(host.clone(), [&a, &b])
            .err()
            .expect("la ocultación debía fallar");
        assert_eq!(error, "fallo de ocultación simulado");
        // Solo vuelve la que llegó a ocultarse, y con el foco que tenía.
        assert_eq!(
            host.calls(),
            vec![
                FakeCall::Hide(1),
                FakeCall::Hide(2),
                FakeCall::Show {
                    window: 1,
                    focus: true
                },
            ]
        );
    }

    #[test]
    fn capture_visibility_skips_closed_windows() {
        let host = FakeCaptureHost::new(10, 10)
            .plan([FakeHide::Closed, FakeHide::Hidden { focused: false }]);
        let (a, b) = (window(1), window(2));
        let visibility = Visibility::hide_windows_with(host.clone(), [&a, &b]).unwrap();
        assert!(visibility.restore());
        assert_eq!(
            host.calls(),
            vec![
                FakeCall::Hide(1),
                FakeCall::Hide(2),
                FakeCall::Sync,
                FakeCall::Show {
                    window: 2,
                    focus: false
                },
            ]
        );
    }

    /// El lote entero se oculta antes de la única espera de composición.
    #[test]
    fn capture_visibility_waits_exactly_once_after_hiding_every_window() {
        let host = FakeCaptureHost::new(10, 20).plan([
            FakeHide::Hidden { focused: false },
            FakeHide::Hidden { focused: false },
            FakeHide::Hidden { focused: false },
        ]);
        let (a, b, c) = (window(1), window(2), window(3));
        let _visibility = Visibility::hide_windows_with(host.clone(), [&a, &b, &c]).unwrap();
        let calls = host.calls();
        assert_eq!(
            calls,
            vec![
                FakeCall::Hide(1),
                FakeCall::Hide(2),
                FakeCall::Hide(3),
                FakeCall::Sync
            ],
            "todas las ocultaciones van antes de la espera"
        );
        assert_eq!(
            calls
                .iter()
                .filter(|call| matches!(call, FakeCall::Sync))
                .count(),
            1,
            "una sola espera para todo el lote"
        );
    }

    /// Sin ventanas ocultas no hay nada que confirmar: cero esperas.
    #[test]
    fn capture_visibility_does_not_wait_when_nothing_was_hidden() {
        let host = FakeCaptureHost::new(10, 10).plan([FakeHide::Closed, FakeHide::Closed]);
        let (a, b) = (window(1), window(2));
        let _visibility = Visibility::hide_windows_with(host.clone(), [&a, &b]).unwrap();
        assert_eq!(host.calls(), vec![FakeCall::Hide(1), FakeCall::Hide(2)]);
    }

    /// Si el compositor no confirma el fotograma, las ventanas vuelven a su
    /// sitio (con el foco que tenían) y la captura no sigue.
    #[test]
    fn capture_visibility_rolls_back_when_the_composition_wait_fails() {
        let host = FakeCaptureHost::new(10, 20)
            .plan([
                FakeHide::Hidden { focused: true },
                FakeHide::Hidden { focused: false },
            ])
            .fail_sync();
        let (a, b) = (window(1), window(2));
        let error = Visibility::hide_windows_with(host.clone(), [&a, &b])
            .err()
            .expect("la espera debía fallar");
        assert_eq!(error, "fallo de sincronización simulado");
        assert_eq!(
            host.calls(),
            vec![
                FakeCall::Hide(1),
                FakeCall::Hide(2),
                FakeCall::Sync,
                FakeCall::Show {
                    window: 2,
                    focus: false
                },
                FakeCall::Show {
                    window: 1,
                    focus: true
                },
            ]
        );
    }

    /// Camino de error de la captura: capture_flow restaura en el mismo
    /// handle.update que en éxito y cancelación.
    #[test]
    fn capture_visibility_restores_every_window_after_a_capture_error() {
        let host = FakeCaptureHost::new(10, 20).plan([
            FakeHide::Hidden { focused: false },
            FakeHide::Hidden { focused: false },
        ]);
        let (a, b) = (window(1), window(2));
        let visibility = Visibility::hide_windows_with(host.clone(), [&a, &b]).unwrap();
        assert!(visibility.restore());
        let shown: Vec<_> = host
            .calls()
            .into_iter()
            .filter(|call| matches!(call, FakeCall::Show { .. }))
            .collect();
        assert_eq!(
            shown,
            vec![
                FakeCall::Show {
                    window: 2,
                    focus: false
                },
                FakeCall::Show {
                    window: 1,
                    focus: false
                },
            ]
        );
    }

    /// Camino de cancelación: el usuario cambió de aplicación mientras
    /// seleccionaba, así que las ventanas vuelven visibles sin robar foco.
    #[test]
    fn capture_visibility_restores_after_cancellation_without_stealing_focus() {
        let host = FakeCaptureHost::new(10, 20).plan([
            FakeHide::Hidden { focused: true },
            FakeHide::Hidden { focused: false },
        ]);
        let (a, b) = (window(1), window(2));
        let visibility = Visibility::hide_windows_with(host.clone(), [&a, &b]).unwrap();
        host.set_foreground(99);
        assert!(visibility.restore());
        let shown: Vec<_> = host
            .calls()
            .into_iter()
            .filter(|call| matches!(call, FakeCall::Show { .. }))
            .collect();
        assert_eq!(
            shown,
            vec![
                FakeCall::Show {
                    window: 2,
                    focus: false
                },
                FakeCall::Show {
                    window: 1,
                    focus: false
                },
            ],
            "se muestran sin activarse"
        );
    }

    #[test]
    fn capture_visibility_restores_focus_when_foreground_is_unchanged() {
        // El panel era el primer plano: al ocultarlo el escritorio queda en 20.
        let host = FakeCaptureHost::new(10, 20).plan([FakeHide::Hidden { focused: true }]);
        let a = window(1);
        let visibility = Visibility::hide_windows_with(host.clone(), [&a]).unwrap();
        assert!(visibility.restore());
        assert_eq!(
            host.calls().last(),
            Some(&FakeCall::Show {
                window: 1,
                focus: true
            })
        );
    }

    #[test]
    fn capture_visibility_does_not_restore_focus_after_the_user_switches_apps() {
        let host = FakeCaptureHost::new(10, 20).plan([FakeHide::Hidden { focused: true }]);
        let a = window(1);
        let visibility = Visibility::hide_windows_with(host.clone(), [&a]).unwrap();
        host.set_foreground(99); // otra aplicación durante la selección
        assert!(visibility.restore());
        assert_eq!(
            host.calls().last(),
            Some(&FakeCall::Show {
                window: 1,
                focus: false
            })
        );
    }

    #[test]
    fn capture_visibility_reports_a_refused_foreground() {
        let host = FakeCaptureHost::new(10, 10)
            .plan([FakeHide::Hidden { focused: true }])
            .refuse_focus();
        let a = window(1);
        let visibility = Visibility::hide_windows_with(host.clone(), [&a]).unwrap();
        assert!(!visibility.restore(), "el foco pedido no se concedió");
    }

    #[test]
    fn capture_visibility_restore_if_skips_denied_windows() {
        let host = FakeCaptureHost::new(10, 10).plan([
            FakeHide::Hidden { focused: false },
            FakeHide::Hidden { focused: false },
        ]);
        let (a, b) = (window(1), window(2));
        let visibility = Visibility::hide_windows_with(host.clone(), [&a, &b]).unwrap();
        assert!(visibility.restore_if(|w| w.0 == 1));
        // Se recorre en orden inverso: la 2 se deniega y solo vuelve la 1.
        assert_eq!(
            host.calls().last(),
            Some(&FakeCall::Show {
                window: 1,
                focus: false
            })
        );
    }
}
