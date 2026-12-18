//! Avisos flotantes (`toast`) y sus acciones desde el panel.
//!
//! Movido desde `ui.rs` sin cambios de lógica.

use super::*;

pub(super) enum ToastHost {
    Window(AppHandle<toast::ToastStack>),
    Overlay(rune::OverlayHandle<toast::ToastStack>),
}

impl ToastHost {
    pub(super) fn update(&self, f: impl FnOnce(&mut toast::ToastStack, &mut Tx) + Send + 'static) {
        match self {
            Self::Window(handle) => handle.update(f),
            Self::Overlay(handle) => handle.update(f),
        }
    }

    pub(super) fn update_if(
        &self,
        f: impl FnOnce(&mut toast::ToastStack, &mut Tx) -> bool + Send + 'static,
    ) {
        match self {
            Self::Window(handle) => handle.update_if(f),
            Self::Overlay(handle) => handle.update_if(f),
        }
    }

    fn show(&self) {
        if let Self::Window(handle) = self {
            handle.show();
        }
    }

    /// En Wayland el aviso es un overlay: se oculta ya al iniciar la captura
    /// para que no aparezca en la selección. En ventana nativa lo hace
    /// `CaptureVisibility`, que además espera al compositor.
    fn hide_overlay_now(&self) {
        if let Self::Overlay(handle) = self {
            handle.hide();
        }
    }
}

/// Quita del aviso la tarjeta de captura que corresponde a `path`.
///
/// Al fijar una captura no debe quedar también su previsualización abajo a la
/// derecha: se retira solo esa tarjeta (y se oculta la ventana si la pila queda
/// vacía) sin tocar otras capturas, avisos de texto ni las demás acciones.
pub(super) fn dismiss_capture_toast_path(
    stack: &mut toast::ToastStack,
    path: &std::path::Path,
) -> bool {
    let ids: Vec<u64> = stack
        .ids()
        .into_iter()
        .filter(|id| stack.path(*id) == Some(path))
        .collect();
    let mut changed = false;
    for id in ids {
        changed |= stack.dismiss(id);
    }
    if changed {
        stack.sync_window();
    }
    changed
}

/// Finishing capture: push one card into the floating toast and show it
/// (AVI-01). This replaces the automatic `show_gallery()` the panel used
/// to call, so the workspace is not covered by a window after a capture.
/// Pushes one capture into the floating toast and asks its window to show.
///
/// Pure state composition (no AppHandle): the caller in `run()` adds the
/// window-creation request when the native window does not exist yet.
pub(super) fn toast_capture(
    stack: &mut toast::ToastStack,
    id: u64,
    path: PathBuf,
    created: SystemTime,
    dimensions: (u32, u32),
    session: bool,
) {
    stack.push(id, path, created, dimensions, session);
    stack.show();
}

/// Clave del aviso de texto de un cambio de sesión.
pub(super) fn session_notice_key(started: bool) -> &'static str {
    if started {
        "toast.session_started"
    } else {
        "toast.session_finished"
    }
}

/// Texto del aviso de sesión en el idioma activo.
pub(super) fn session_notice_text(language: preferences::Language, started: bool) -> &'static str {
    crate::i18n::tr(language, session_notice_key(started))
}

/// Empuja el aviso de sesión (una sola tarjeta de texto, efímera) y lo muestra.
/// Devuelve el id de la tarjeta.
pub(super) fn toast_session_notice(
    stack: &mut toast::ToastStack,
    language: preferences::Language,
    started: bool,
) -> u64 {
    let id = stack.push_message(session_notice_text(language, started));
    stack.show();
    id
}

/// Un solo update para el cambio de sesión del aviso: fija el modo de la
/// pila y deja el aviso de texto, que sustituye las tarjetas anteriores.
fn apply_session_notice(
    stack: &mut toast::ToastStack,
    language: preferences::Language,
    started: bool,
) {
    stack.set_session(started);
    toast_session_notice(stack, language, started);
}

impl State {
    /// Oculta el aviso y congela su reloj al empezar una captura.
    pub(super) fn pause_toast_for_capture(&self) {
        let Some(toast) = &self.toast else { return };
        toast.hide_overlay_now();
        toast.update(|t, _| {
            t.set_capture_paused(true);
        });
    }

    /// Devuelve el aviso a la pantalla con el tiempo restante que tenía:
    /// es idempotente si la captura ya lo había reanudado.
    pub(super) fn resume_toast_after_capture(&self) {
        let Some(toast) = &self.toast else { return };
        toast.update(|t, tx| {
            if t.set_capture_paused(false) && !t.is_empty() {
                // Reanudar reinicia la base del poll: despertar enseguida para
                // volver a programar el plazo restante con el reloj real.
                tx.wake_after(std::time::Duration::from_millis(1));
            }
        });
    }

    pub(super) fn show_toast(
        &self,
        id: u64,
        path: PathBuf,
        created: SystemTime,
        dimensions: (u32, u32),
        session: bool,
    ) {
        let Some(toast) = &self.toast else { return };
        // Primero la tarjeta (push + show recuerdan la intención dentro de la
        // pila) y después la creación de la ventana diferida (App::windowless).
        // En ese orden la intención no se pierde aunque el drenado de updates
        // y de peticiones de ventana se reordene.
        toast.update(move |t, _| {
            toast_capture(t, id, path, created, dimensions, session);
        });
        if self.toast_native.is_none() {
            toast.show();
        }
    }
    /// Shows the session notice exactly once per change: a short text card in
    /// the same toast window, in the active language. Every path (shortcut,
    /// tray, panel) ends in `toggle_session`/`finish`, so they all get it.
    pub(super) fn show_session_notice(&self, started: bool) {
        let Some(toast) = &self.toast else { return };
        let language = self.preferences.language;
        toast.update(move |t, _| apply_session_notice(t, language, started));
        if self.toast_native.is_none() {
            toast.show();
        }
    }
    /// Empties the toast stack and hides its window (batch cleared, session
    /// started or finished). Cards carry paths that no longer belong to the
    /// batch, so they must not outlive it.
    pub(super) fn clear_toasts(&self) {
        let Some(toast) = &self.toast else { return };
        // Sin tarjetas no hay nada que cambiar ni que repintar.
        toast.update_if(|t, _| {
            let mut changed = false;
            for id in t.ids() {
                changed |= t.dismiss(id);
            }
            t.sync_window();
            changed
        });
    }
    /// Demo only: `CAPTURADOR_DEMO_TOAST=1|3` seeds one or three real cards so
    /// docs/capturas can photograph the actual window. Inert in normal use.
    pub(super) fn seed_demo_toast(&self, count: u32) {
        let Some(toast) = &self.toast else { return };
        let directory = crate::screenshots::fixture_directory().join("aviso");
        // Fuera de sesión solo hay una tarjeta: la demo de varias siembra una
        // pila de sesión, que es el único modo en que el producto apila.
        let stack_session = count > 1;
        toast.update(move |t, _| {
            t.set_session(false);
            for index in 1..=count {
                if let Ok(path) = crate::screenshots::sample_png(&directory, index) {
                    t.push(
                        u64::from(index),
                        path,
                        SystemTime::now(),
                        (640, 400),
                        stack_session,
                    );
                }
            }
            t.show();
        });
        if self.toast_native.is_none() {
            toast.show();
        }
    }
    /// A toast action: the toast only emits, so every side effect (clipboard,
    /// file dialog) runs here through the helpers the panel already uses.
    pub(super) fn apply_toast_action(&mut self, action: toast::Action, tx: &mut Tx) {
        use toast::Command;
        if self.busy {
            return;
        }
        let toast::Action { command, ids } = action;
        let shared = match command {
            Command::Copy => gallery::Action::Copy(ids),
            Command::CopyPaths => gallery::Action::CopyPaths(ids),
            Command::Save => gallery::Action::Save(ids),
            Command::Remove => gallery::Action::Remove(ids),
            Command::Pin => {
                for id in ids {
                    if let Some(path) = self.capture_path(id) {
                        self.pin_path(path);
                    }
                }
                return;
            }
            Command::ShowInFolder => {
                for id in ids {
                    if let Some(path) = self.resolve_open_path(id) {
                        self.show_capture_in_folder(&path, toast::show_in_folder);
                    } else {
                        self.message = crate::i18n::tr(
                            self.preferences.language,
                            "message.show_in_folder_missing",
                        )
                        .into();
                    }
                }
                return;
            }
            Command::Open => {
                for id in ids {
                    if let Some(path) = self.resolve_open_path(id) {
                        self.open_capture(&path, toast::open_in_default_app);
                    } else {
                        self.message =
                            crate::i18n::tr(self.preferences.language, "message.open_missing")
                                .into();
                    }
                }
                return;
            }
        };
        self.apply_gallery_action(shared, tx);
    }
    /// PNG que abrirían `Open(id)` o `ShowInFolder(id)`: el del lote si sigue
    /// en disco o, si ya no está, el que el aviso materializó desde su miniatura
    /// en `%TEMP%`.
    pub(super) fn resolve_open_path(&self, id: u64) -> Option<PathBuf> {
        self.capture_path(id)
            .filter(|path| path.is_file())
            .or_else(|| Some(toast::materialized_path(id)).filter(|path| path.is_file()))
    }
    /// Abre `path` con `open` y deja el fallo como mensaje breve del panel.
    pub(super) fn open_capture(
        &mut self,
        path: &std::path::Path,
        open: impl FnOnce(&std::path::Path) -> Result<(), String>,
    ) {
        let Err(error) = toast::open_capture_with(path, open) else {
            return;
        };
        let language = self.preferences.language;
        self.message = match error {
            toast::OpenError::Missing => crate::i18n::tr(language, "message.open_missing").into(),
            toast::OpenError::Failed(detail) => {
                crate::i18n::trf(language, "message.open_failed", &[("error", &detail)])
            }
        };
    }
    /// Muestra `path` en su carpeta con `reveal` y deja el fallo como mensaje
    /// breve del panel.
    pub(super) fn show_capture_in_folder(
        &mut self,
        path: &std::path::Path,
        reveal: impl FnOnce(&std::path::Path) -> Result<(), String>,
    ) {
        let Err(error) = toast::show_in_folder_with(path, reveal) else {
            return;
        };
        let language = self.preferences.language;
        self.message = match error {
            toast::OpenError::Missing => {
                crate::i18n::tr(language, "message.show_in_folder_missing").into()
            }
            toast::OpenError::Failed(detail) => crate::i18n::trf(
                language,
                "message.show_in_folder_failed",
                &[("error", &detail)],
            ),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un solo paso deja el aviso en modo sesión con su tarjeta de texto: la
    /// secuencia anterior hacía tres updates de la misma ventana (vaciar, fijar
    /// modo y empujar el aviso).
    #[test]
    fn a_session_notice_resets_the_stack_in_one_step() {
        let mut stack = toast::ToastStack::default();
        stack.push_message("aviso viejo");
        stack.set_session(false);

        apply_session_notice(&mut stack, preferences::Language::Es, true);
        assert!(stack.in_session());
        assert_eq!(stack.count(), 1);
        let id = stack.ids()[0];
        assert_eq!(stack.message_text(id), Some("Sesión iniciada"));
        assert_eq!(stack.next_deadline(), Some(toast::AUTO_DISMISS_MS));
        // El aviso de texto caduca; las capturas de la sesión no.
        stack.push(
            9,
            PathBuf::from("/tmp/nueve.png"),
            std::time::SystemTime::now(),
            (640, 400),
            true,
        );
        assert_eq!(stack.next_deadline(), None);

        apply_session_notice(&mut stack, preferences::Language::Es, false);
        assert!(!stack.in_session());
        let id = stack.ids()[0];
        assert_eq!(stack.message_text(id), Some("Sesión finalizada"));
    }

    /// Fijar una captura retira exactamente su tarjeta del aviso y deja
    /// intactas las demás; si no es la del aviso, no cambia nada.
    #[test]
    fn pinning_dismisses_only_the_matching_capture_toast() {
        let mut stack = toast::ToastStack::default();
        let first = PathBuf::from("/tmp/primera.png");
        let second = PathBuf::from("/tmp/segunda.png");
        let now = std::time::SystemTime::now();
        stack.push(1, first.clone(), now, (640, 400), true);
        stack.push(2, second.clone(), now, (640, 400), true);
        assert_eq!(stack.ids(), vec![1, 2]);

        assert!(!dismiss_capture_toast_path(
            &mut stack,
            std::path::Path::new("/tmp/otra.png")
        ));
        assert_eq!(stack.ids(), vec![1, 2]);

        assert!(dismiss_capture_toast_path(&mut stack, &first));
        assert_eq!(stack.ids(), vec![2], "solo se va la captura fijada");
        assert!(dismiss_capture_toast_path(&mut stack, &second));
        assert!(stack.is_empty(), "la pila queda vacía y el aviso se oculta");
    }
}
