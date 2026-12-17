//! Indicador de sesión (`Hud`) y operaciones de sesión del panel.
//!
//! Movido desde `ui.rs` sin cambios de lógica.

use super::*;
use crate::i18n;
use rune::{Cx, El, TextStyle, col, el, icon, row, text};

std::thread_local! {
    /// Último esquema nativo enviado a las ventanas desde este hilo (el de UI).
    /// La app es de instancia única y todas las ventanas reciben el mismo
    /// esquema, así que un solo registro evita reenviar cinco `WakeEvent` en
    /// cada captura o cambio de ajustes cuando el tema no cambió. Las ventanas
    /// nuevas ya aplican el esquema actual al crearse (`ui::run`).
    static APPLIED_SCHEME: std::cell::Cell<Option<rune::ColorScheme>> =
        const { std::cell::Cell::new(None) };
}

/// `true` la primera vez que se pide `scheme` (hay que enviarlo) y `false`
/// mientras siga siendo el último aplicado. Por hilo: cada prueba corre en el
/// suyo y no comparte el registro con la app real ni con otras pruebas.
fn scheme_needs_update(scheme: rune::ColorScheme) -> bool {
    APPLIED_SCHEME.with(|slot| {
        if slot.get() == Some(scheme) {
            false
        } else {
            slot.set(Some(scheme));
            true
        }
    })
}

/// Aplica tema e idioma a la pila del aviso y devuelve si algo cambió: el
/// `update_if` evita repintar cuando la captura no trae ningún cambio visual.
fn apply_toast_theme_language(
    toast: &mut toast::ToastStack,
    theme: Theme,
    language: crate::preferences::Language,
) -> bool {
    let theme_changed = toast.theme() != theme;
    if theme_changed {
        toast.set_theme(theme);
    }
    let language_changed = toast.language() != language;
    if language_changed {
        toast.set_language(language);
    }
    theme_changed || language_changed
}

/// Margen vertical de la tarjeta de sesión arriba a la derecha.
pub(super) const HUD_EDGE_MARGIN_PT: f32 = 16.0;

/// Colocación de la tarjeta de sesión arriba a la derecha, con el mismo margen
/// derecho que las tarjetas de captura (`toast::RIGHT_MARGIN_PT`).
pub(super) fn hud_placement() -> OverlayPlacement {
    OverlayPlacement::Edge {
        edge: ScreenEdge::Top,
        margin: HUD_EDGE_MARGIN_PT,
        align: Align::End,
        inset: crate::toast::RIGHT_MARGIN_PT,
    }
}

/// `true` cuando la tarjeta de sesión debe estar visible: solo con sesión
/// activa y fuera de una captura en curso, para no taparla.
pub(super) fn hud_should_show(in_session: bool, capturing: bool) -> bool {
    in_session && !capturing
}

/// Opciones del overlay de sesión en Wayland: arriba a la derecha, encima de
/// las demás ventanas e interactivo para poder pulsar «Finalizar sesión».
pub(super) fn hud_overlay_spec() -> rune::ConfiguredOverlay<Hud> {
    rune::OverlaySpec {
        edge: ScreenEdge::Top,
        margin: HUD_EDGE_MARGIN_PT,
        align: Align::End,
        inset: crate::toast::RIGHT_MARGIN_PT,
        interactive: true,
        ..rune::OverlaySpec::new("capturador-sesion", HUD_SIZE, hud)
    }
    .options(rune::OverlayOptions {
        display: rune::DisplayTarget::Primary,
        exclude_from_capture: true,
        ..rune::OverlayOptions::default()
    })
}

/// Crea la tarjeta de sesión como overlay de Rune en Wayland, donde una
/// ventana normal no puede colocarse arriba a la derecha (el compositor
/// ignoraba la posición y la centraba).
pub(super) fn attach_hud_overlay<T: 'static>(
    app: &mut rune::App<T>,
    state: Hud,
) -> rune::OverlayHandle<Hud> {
    app.overlay(hud_overlay_spec(), state)
}

/// Anfitrión de la tarjeta de sesión: ventana normal en X11/Windows u
/// overlay layer-shell en Wayland.
#[derive(Clone)]
pub(super) enum HudHost {
    Window(AppHandle<Hud>),
    Overlay(rune::OverlayHandle<Hud>),
    /// Sonda de pruebas: registra si la tarjeta está visible.
    #[cfg(test)]
    Fake(std::sync::Arc<std::sync::atomic::AtomicBool>),
}

impl HudHost {
    pub(super) fn update_if(
        &self,
        f: impl FnOnce(&mut Hud, &mut Tx) -> bool + Send + 'static,
    ) {
        match self {
            Self::Window(handle) => handle.update_if(f),
            Self::Overlay(handle) => handle.update_if(f),
            #[cfg(test)]
            Self::Fake(_) => {
                let _ = f;
            }
        }
    }

    /// Muestra la tarjeta de sesión sin robar el foco a la aplicación activa.
    pub(super) fn show(&self) {
        match self {
            Self::Window(handle) => handle.show(),
            Self::Overlay(handle) => handle.show(),
            #[cfg(test)]
            Self::Fake(visible) => visible.store(true, std::sync::atomic::Ordering::SeqCst),
        }
    }

    /// Oculta la tarjeta de sesión sin destruir su estado.
    pub(super) fn hide(&self) {
        match self {
            Self::Window(handle) => handle.hide(),
            Self::Overlay(handle) => handle.hide(),
            #[cfg(test)]
            Self::Fake(visible) => visible.store(false, std::sync::atomic::Ordering::SeqCst),
        }
    }

    /// Coloca la ventana clásica arriba a la derecha. En Wayland el overlay ya
    /// nace anclado por `hud_overlay_spec` y el compositor gestiona la posición.
    pub(super) fn place_top_right(&self) {
        if let Self::Window(handle) = self {
            handle.place(platform::active_display(), hud_placement());
        }
    }
}

pub struct Hud {
    pub count: usize,
    /// Atajo que anuncia el botón de fin; el panel lo sincroniza con el de
    /// finalizar mientras la sesión está activa.
    pub shortcut: String,
    pub theme: Theme,
    pub language: crate::preferences::Language,
    pub(super) panel: Option<AppHandle<State>>,
    /// Pulsaciones recibidas del botón «Finalizar sesión»: el panel no es
    /// inspeccionable en headless, así que las pruebas cuentan la solicitud.
    #[cfg(test)]
    pub finish_presses: usize,
}

impl Default for Hud {
    fn default() -> Self {
        Self {
            count: 0,
            shortcut: preferences::DEFAULT_HOTKEY_SESSION_FINISH.into(),
            theme: Theme::Dark,
            language: crate::preferences::Language::Es,
            panel: None,
            #[cfg(test)]
            finish_presses: 0,
        }
    }
}

impl Hud {
    /// Aplica el estado que sincroniza el panel y devuelve si algo cambió:
    /// con `update_if` la vista del HUD solo se repinta cuando hay algo nuevo.
    fn apply(
        &mut self,
        count: usize,
        shortcut: String,
        theme: Theme,
        language: crate::preferences::Language,
    ) -> bool {
        let mut changed = false;
        if self.count != count {
            self.count = count;
            changed = true;
        }
        if self.shortcut != shortcut {
            self.shortcut = shortcut;
            changed = true;
        }
        if self.theme != theme {
            self.theme = theme;
            changed = true;
        }
        if self.language != language {
            self.language = language;
            changed = true;
        }
        changed
    }

    #[cfg(test)]
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    pub fn finish(&mut self) {
        #[cfg(test)]
        {
            self.finish_presses += 1;
        }
        if let Some(panel) = &self.panel {
            panel.update(|s, _| s.finish());
        }
    }
}

impl State {
    pub(super) fn sync_hud(&self) {
        // Marco y contenido salen de la misma decisión (settings::resolve_theme).
        // Se aplica por ventana, nunca con AppHandle::set_color_scheme: si una
        // ventana nace bajo un esquema global explícito, winit fija su
        // preferred_theme y deja de recibir los cambios del SO para siempre.
        let scheme = settings::theme_scheme(self.preferences.theme);
        // Un solo envío por cambio de esquema: con el mismo tema no se manda un
        // `WakeEvent` a cada una de las cinco ventanas en cada captura.
        if scheme_needs_update(scheme) {
            for window in [
                &self.panel,
                &self.hud_native,
                &self.gallery_native,
                &self.toast_native,
                &self.settings_native,
            ]
            .into_iter()
            .flatten()
            {
                window.set_color_scheme(scheme);
            }
        }
        if self.gallery_open && let Some(gallery) = &self.gallery {
            let theme = self.preferences.theme;
            let language = self.preferences.language;
            gallery.update_if(move |g, _| g.apply_appearance(theme, language));
        }
        if let Some(toast) = &self.toast {
            let theme = self.preferences.theme;
            let language = self.preferences.language;
            toast.update_if(move |t, _| apply_toast_theme_language(t, theme, language));
        }
        if let Some(tray) = &self.tray {
            tray.set_status(tray_runtime::TrayStatus {
                session_active: self.batch.in_session(),
                captures: self.batch.count(),
            });
        }
        let Some(hud) = &self.hud else { return };
        let count = self.batch.count();
        let shortcut = self.session_shortcut_label();
        let theme = self.preferences.theme;
        let language = self.preferences.language;
        hud.update_if(move |s, _| s.apply(count, shortcut, theme, language));
    }
    /// Muestra la tarjeta de sesión solo con sesión activa y fuera de una
    /// captura; durante la captura la oculta para no tapar la selección.
    pub(super) fn sync_hud_visibility(&self) {
        let Some(hud) = &self.hud else { return };
        if hud_should_show(
            self.batch.in_session(),
            self.panel_visibility.is_capturing(),
        ) {
            hud.show();
        } else {
            hud.hide();
        }
    }
    /// Atajo que se anuncia junto al indicador de sesión: con la sesión activa
    /// es el de finalizarla (el que ya no alterna es el de inicio/captura).
    pub fn session_shortcut_label(&self) -> String {
        if self.batch.in_session() {
            self.preferences.hotkeys.session_finish.clone()
        } else {
            self.preferences.hotkeys.session_toggle.clone()
        }
    }
    /// Interruptor explícito de sesión (bandeja y botón del panel): inicia la
    /// sesión o la finaliza. El atajo global de sesión ya no pasa por aquí:
    /// usa [`Self::session_shortcut`], que nunca finaliza.
    pub fn toggle_session(&mut self) {
        if self.batch.in_session() {
            self.finish();
            return;
        }
        if self.busy {
            self.message =
                crate::i18n::tr(self.preferences.language, "message.capture_in_progress").into();
            return;
        }
        self.batch.toggle_session();
        self.sync_hud();
        self.sync_gallery();
        // Un solo update del aviso: fija el modo de sesión y deja el aviso de
        // texto, que sustituye las tarjetas viejas (sus rutas ya no están en
        // el lote nuevo).
        self.show_session_notice(true);
        if let Some(hud) = &self.hud {
            hud.place_top_right();
        }
        self.message = crate::i18n::tr(self.preferences.language, "message.session_started").into();
        // Iniciar sesión captura de inmediato: el mismo flujo que el atajo de
        // captura (región, reemplazar). No hay un modo activo guardado que
        // respetar. El aviso de sesión ya se emitió una sola vez; la tarjeta
        // de la captura solo lo sustituirá al completarse (AVI-01).
        self.start_capture(CaptureMode::Region, false);
        // Si la captura no pudo arrancar (sin runtime), la tarjeta ya puede
        // mostrarse porque no hay selección en curso.
        self.sync_hud_visibility();
    }
    /// Atajo global de sesión: si no hay sesión la inicia (y hace la primera
    /// captura); si ya está activa, captura y añade al lote. Nunca finaliza:
    /// esa es la ranura [`ShortcutAction::Finish`]. La bandeja y el botón del
    /// panel siguen usando [`Self::toggle_session`], que sí alterna.
    pub fn session_shortcut(&mut self) {
        if self.batch.in_session() {
            self.start_capture(CaptureMode::Region, false);
            return;
        }
        self.toggle_session();
    }
    /// Finaliza la sesión si existe; sin sesión no hace nada (sin aviso).
    pub fn finish(&mut self) {
        if self.batch.in_session() {
            self.batch.finish_session();
            self.sync_hud();
            self.sync_hud_visibility();
            // Un solo update: el aviso de fin sustituye las tarjetas, que
            // apuntan a rutas del lote de la sesión terminada.
            self.show_session_notice(false);
            self.message =
                crate::i18n::tr(self.preferences.language, "message.session_finished").into();
        }
    }
    pub fn clear(&mut self) {
        if self.busy {
            return;
        }
        self.batch.clear();
        self.sync_hud();
        self.sync_hud_visibility();
        self.sync_gallery();
        self.clear_toasts();
        self.message = crate::i18n::tr(self.preferences.language, "message.batch_cleared").into();
    }
}

pub fn hud(s: &Hud, cx: &mut Cx<Hud>) -> El {
    let palette = crate::panel_theme::palette(
        crate::settings::resolve_theme_for(s.theme, cx.system_dark()).dark(),
    );
    let count = i18n::capture_count(s.language, s.count as u32);
    let finish = i18n::tr(s.language, "action.finish_session");
    // El atajo deja de ser texto principal: solo queda en el tooltip accesible
    // del botón que finaliza la sesión.
    let finish_help = i18n::trf(
        s.language,
        "session.finish_help",
        &[("shortcut", &s.shortcut)],
    );
    let dot = el().size(8.0, 8.0).radius(4.0).fill(palette.accent);
    // Indicador pasivo (`no_activate`): ventana recta y opaca, sin margen
    // exterior, sin halo ni arrastre. La tarjeta usa el mismo relleno que la
    // raíz y conserva su padding interno, radio 14 y borde de 1.
    col()
        .key("hud-root")
        .w_full()
        .h_full()
        .radius(HUD_WINDOW_RADIUS)
        .clip_rounded(HUD_WINDOW_RADIUS)
        .fill(palette.window_opaque)
        .child(
            col()
                .key("hud-card")
                .w_full()
                .h_full()
                .padding(10.0)
                .gap(3.0)
                .radius(14.0)
                .fill(palette.window_opaque)
                .border(1.0, palette.border)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(7.0)
                        .child(dot)
                        .child(
                            text(i18n::tr(s.language, "session.active"))
                                .key("session-active")
                                .font(TextStyle::new(11.5, 600.0))
                                .color(palette.text)
                                .truncate(),
                        )
                        .child(
                            el().h(20.0)
                                .px(7.0)
                                .center()
                                .radius(10.0)
                                .fill(palette.accent.alpha(0.16))
                                .child(
                                    text(count)
                                        .key("session-count")
                                        .font(TextStyle::new(10.0, 600.0))
                                        .color(palette.accent),
                                ),
                        ),
                )
                .child(
                    // Único control de fin: texto + icono, 24 pt de alto y
                    // etiqueta accesible; Espacio/Return lo activan con foco.
                    row()
                        .key("session-finish")
                        .role("button")
                        .label(finish)
                        .help(finish_help)
                        .w_full()
                        .h(24.0)
                        .center()
                        .gap(5.0)
                        .radius(7.0)
                        .fill(palette.accent)
                        .hover_fill(palette.accent_hover)
                        .focusable(true)
                        .press_on_return()
                        .on_press_tx(|s: &mut Hud, _| s.finish())
                        .child(icon(&crate::icons::STOP, 11.0).color(palette.on_accent))
                        .child(
                            text(finish)
                                .font(TextStyle::new(10.5, 600.0))
                                .color(palette.on_accent),
                        ),
                ),
        )
}

#[cfg(test)]
#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    /// El esquema nativo solo se reenvía cuando cambia: evita cinco
    /// `WakeEvent` por captura con el mismo tema.
    #[test]
    fn the_native_scheme_is_only_sent_when_it_changes() {
        use rune::ColorScheme;
        // No depende del estado inicial del hilo: se fija uno conocido.
        scheme_needs_update(ColorScheme::System);
        assert!(scheme_needs_update(ColorScheme::Dark));
        assert!(!scheme_needs_update(ColorScheme::Dark));
        assert!(scheme_needs_update(ColorScheme::Light));
        assert!(!scheme_needs_update(ColorScheme::Light));
        assert!(scheme_needs_update(ColorScheme::System));
    }

    /// La sincronización solo marca la vista del HUD sucia cuando un campo
    /// cambió: el mismo estado no repinta.
    #[test]
    fn applying_the_same_hud_state_reports_no_change() {
        let mut hud = Hud::default();
        let (count, shortcut, theme, language) =
            (hud.count, hud.shortcut.clone(), hud.theme, hud.language);
        assert!(!hud.apply(count, shortcut.clone(), theme, language));
        assert!(hud.apply(count + 1, shortcut.clone(), theme, language));
        assert!(!hud.apply(count + 1, shortcut.clone(), theme, language));
        assert!(hud.apply(count + 1, format!("{shortcut}+x"), theme, language));
        assert!(hud.apply(count + 1, format!("{shortcut}+x"), Theme::Light, language));
        assert!(hud.apply(
            count + 1,
            format!("{shortcut}+x"),
            Theme::Light,
            crate::preferences::Language::En
        ));
    }

    /// La tarjeta de sesión se ancla arriba a la derecha con el mismo margen
    /// derecho que las tarjetas de captura (que crecen desde abajo a la
    /// derecha): misma columna, sin solaparse.
    #[test]
    fn hud_overlay_is_top_right_in_the_same_column_as_capture_toasts() {
        let configured = hud_overlay_spec();
        assert_eq!(configured.spec.edge, ScreenEdge::Top);
        assert_eq!(configured.spec.margin, HUD_EDGE_MARGIN_PT);
        assert_eq!(configured.spec.align, Align::End);
        assert_eq!(configured.spec.inset, crate::toast::RIGHT_MARGIN_PT);
        assert_eq!(configured.spec.size, HUD_SIZE);
        assert!(configured.spec.interactive, "el botón de fin debe ser clicable");
        assert_eq!(configured.options.display, rune::DisplayTarget::Primary);
        assert!(configured.options.exclude_from_capture);
        // El aviso de capturas comparte el mismo margen derecho (`RIGHT_MARGIN_PT`)
        // y alineación `End`, pero anclado al borde inferior; los dos ejes
        // horizontales coinciden.
        assert_eq!(configured.spec.align, Align::End);
        assert_eq!(configured.spec.inset, crate::toast::RIGHT_MARGIN_PT);
        assert_eq!(crate::toast::BOTTOM_MARGIN_PT, HUD_EDGE_MARGIN_PT);
    }

    #[test]
    fn hud_hides_during_capture_and_returns_only_with_an_active_session() {
        assert!(!hud_should_show(false, false));
        assert!(hud_should_show(true, false));
        assert!(!hud_should_show(true, true));
        assert!(!hud_should_show(false, true));

        let visible = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut state = State::default();
        state.hud = Some(HudHost::Fake(visible.clone()));
        state.batch.toggle_session();
        state.sync_hud_visibility();
        assert!(visible.load(std::sync::atomic::Ordering::SeqCst));
        state
            .panel_visibility
            .apply(crate::panel_state::Event::CaptureStarted);
        state.sync_hud_visibility();
        assert!(
            !visible.load(std::sync::atomic::Ordering::SeqCst),
            "la tarjeta no debe quedar visible durante la captura"
        );
        state
            .panel_visibility
            .apply(crate::panel_state::Event::CaptureFinished);
        state.sync_hud_visibility();
        assert!(
            visible.load(std::sync::atomic::Ordering::SeqCst),
            "al terminar la captura vuelve a mostrarse si sigue la sesión"
        );
        state.finish();
        assert!(!visible.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn capture_flow_hides_hud_at_start_and_restores_after_finish() {
        let flow = include_str!("capture_flow.rs");
        let start = flow.find("fn start_capture").expect("sin start_capture");
        let body = &flow[start..];
        let capturing = body
            .find("Event::CaptureStarted")
            .expect("sin CaptureStarted");
        let hide = body
            .find("self.sync_hud_visibility();")
            .expect("start_capture no oculta la tarjeta");
        assert!(
            hide > capturing,
            "la ocultación va al empezar la captura, antes del worker"
        );
        let worker = body.find("let worker = thread::Builder").unwrap();
        assert!(hide < worker, "la tarjeta se oculta antes de lanzar el worker");
        let finished = flow
            .find("Event::CaptureFinished);")
            .expect("sin CaptureFinished");
        let visibility = flow[finished..]
            .find("sync_hud_visibility();")
            .expect("el resultado no restaura la tarjeta");
        assert!(visibility > 0);
    }

    /// El aviso solo se marca sucio cuando el tema o el idioma cambian.
    #[test]
    fn the_toast_is_only_updated_when_its_theme_or_language_changes() {
        let mut toast = crate::toast::ToastStack::default();
        let (theme, language) = (toast.theme(), toast.language());
        assert!(!apply_toast_theme_language(&mut toast, theme, language));
        assert!(apply_toast_theme_language(
            &mut toast,
            Theme::Light,
            language
        ));
        assert!(!apply_toast_theme_language(
            &mut toast,
            Theme::Light,
            language
        ));
        assert!(apply_toast_theme_language(
            &mut toast,
            Theme::Light,
            crate::preferences::Language::En
        ));
    }

    #[test]
    fn hud_renders_in_both_themes_without_desktop_io() {
        for system_dark in [false, true] {
            let mut indicator = Runtime::new(
                Hud::default(),
                hud,
                (350.0, 84.0),
                Env {
                    system_dark,
                    scale: 1.5,
                },
            );
            indicator.frame(0.0);
            assert_eq!(indicator.state.count, 0);
            assert_eq!(
                indicator.state.shortcut,
                crate::preferences::DEFAULT_HOTKEY_SESSION_FINISH
            );
            for key in ["session-active", "session-count", "session-finish"] {
                assert!(
                    indicator.find(key).is_some(),
                    "el indicador no contiene {key}"
                );
            }
        }
    }

    #[test]
    fn hud_uses_the_preferred_theme_instead_of_the_system_one() {
        let light = Hud::default().with_theme(crate::preferences::Theme::Light);
        // The system is dark, but an explicit light preference wins.
        let mut indicator = Runtime::new(
            light,
            hud,
            (350.0, 84.0),
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        indicator.frame(0.0);
        assert!(indicator.find("session-finish").is_some());

        let system = Hud::default().with_theme(crate::preferences::Theme::System);
        assert!(crate::settings::theme_is_dark(system.theme, true));
        assert!(!crate::settings::theme_is_dark(system.theme, false));
    }

    /// El HUD en sesión ofrece un único control claro de fin: botón accesible
    /// de ≥24 pt, sin la línea de texto del atajo (que pasa al tooltip), y
    /// cada pulsación (ratón o teclado) finaliza exactamente una vez.
    #[test]
    fn hud_finish_button_is_the_only_finish_control_and_presses_once() {
        let mut indicator = Runtime::new(
            Hud::default(),
            hud,
            (334.0, 68.0),
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        indicator.update(|s, _| {
            s.count = 2;
            s.shortcut = "Ctrl+Mayús+Impr Pant".into();
        });
        indicator.frame(0.0);

        for removed in ["session-shortcut", "session-stop"] {
            assert!(
                indicator.find(removed).is_none(),
                "el HUD conserva el control antiguo {removed}"
            );
        }
        let finish = indicator
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("session-finish"))
            .expect("el HUD en sesión no ofrece «Finalizar sesión»");
        assert_eq!(finish.role, "button");
        assert_eq!(finish.label.as_deref(), Some("Finalizar sesión"));
        assert!(finish.focusable, "el botón de finalizar no es enfocable");
        assert_eq!(
            finish.help.as_deref(),
            Some("Finalizar sesión (Ctrl+Mayús+Impr Pant)"),
            "el atajo debe vivir en el tooltip, no en una línea de texto"
        );
        assert!(
            finish.rect[3] >= 24.0,
            "zona de pulsación insuficiente: {} pt",
            finish.rect[3]
        );

        let (x, y) = indicator.find("session-finish").expect("sin botón");
        indicator.pointer_down(x, y);
        indicator.pointer_up(x, y);
        indicator.frame(1.0 / 60.0);
        assert_eq!(
            indicator.state.finish_presses, 1,
            "una pulsación de ratón debe finalizar una vez"
        );

        // Teclado: con foco, Espacio y Return activan el botón una vez cada uno.
        indicator.update(|_, tx| tx.focus("session-finish", true));
        indicator.frame(0.0);
        for (key, expected) in [(Key::Text(" ".into()), 2), (Key::Enter, 3)] {
            indicator.key(KeyEvent {
                key,
                mods: Mods::default(),
            });
            indicator.frame(0.0);
            assert_eq!(
                indicator.state.finish_presses, expected,
                "la tecla no finalizó exactamente una vez"
            );
        }
    }

    /// Cliente == superficie: raíz y tarjeta cubren el viewport, el primer hijo
    /// empieza en (0, 0) y ambas usan el mismo relleno opaco (sin costura).
    #[test]
    fn hud_client_equals_surface_at_every_scale() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        for system_dark in [false, true] {
            for scale in [1.0_f32, 1.5, 1.75] {
                let mut runtime = Runtime::new(
                    Hud::default(),
                    hud,
                    (334.0, 68.0),
                    Env { system_dark, scale },
                );
                runtime.frame(0.0);
                let root_rect = runtime.presented("hud-root").expect("sin raíz").0;
                assert!(
                    near(root_rect[0], 0.0)
                        && near(root_rect[1], 0.0)
                        && near(root_rect[2], 334.0)
                        && near(root_rect[3], 68.0),
                    "la raíz del HUD no mide el cliente dark={system_dark} escala {scale}: {root_rect:?}"
                );

                let elements = runtime.elements();
                let root_index = elements
                    .iter()
                    .position(|e| e.key.as_deref() == Some("hud-root"))
                    .expect("sin elemento hud-root");
                let root = &elements[root_index];
                assert_eq!(
                    root.inset, [0.0; 4],
                    "el HUD lleva relleno exterior dark={system_dark} escala {scale}"
                );
                let first = elements
                    .iter()
                    .find(|e| e.parent == Some(root_index))
                    .expect("la raíz del HUD no tiene hijos");
                assert!(
                    near(first.rect[0], 0.0) && near(first.rect[1], 0.0),
                    "el primer hijo del HUD no empieza en (0, 0): {:?}",
                    first.rect
                );

                let card = elements
                    .iter()
                    .find(|e| e.key.as_deref() == Some("hud-card"))
                    .expect("sin elemento hud-card");
                assert!(
                    near(card.rect[0], 0.0)
                        && near(card.rect[1], 0.0)
                        && near(card.rect[2], 334.0)
                        && near(card.rect[3], 68.0),
                    "la tarjeta del HUD no cubre el cliente: {:?}",
                    card.rect
                );
                assert_eq!(
                    card.fill, root.fill,
                    "costura de color en el HUD dark={system_dark} escala {scale}"
                );
                assert!(
                    (card.radius - 14.0).abs() < 0.01,
                    "la tarjeta del HUD perdió su radio 14: {}",
                    card.radius
                );
            }
        }
    }
}
