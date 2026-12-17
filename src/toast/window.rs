//! Ventana nativa del aviso: creación diferida, tamaño exacto, anclaje abajo a
//! la derecha, visibilidad y opciones de ventana (portables y Win32).
use rune::{DisplayTarget, WindowOptions, WindowsWindowOptions};

use crate::toast::layout::{logical_to_px, sanitized_scale};

use super::*;

impl ToastStack {
    /// Un toplevel Wayland no admite posición global. Rune usa layer-shell
    /// para conservar ambos márgenes al cambiar el tamaño de la pila.
    pub fn attach_overlay<T: 'static>(
        app: &mut rune::App<T>,
        stack: Self,
    ) -> rune::OverlayHandle<Self> {
        let spec = rune::OverlaySpec {
            edge: rune::ScreenEdge::Bottom,
            margin: BOTTOM_MARGIN_PT,
            align: rune::Align::End,
            inset: RIGHT_MARGIN_PT,
            interactive: true,
            ..rune::OverlaySpec::new("capturador-aviso", MIN_WINDOW_SIZE_PT, view)
        }
        .options(rune::OverlayOptions::default())
        .setup(Self::connect_waker)
        .poll(poll);
        let overlay = app.overlay(spec, stack);
        let handle = overlay.clone();
        overlay.update(move |s, _| s.overlay = Some(handle));
        overlay
    }

    fn resize_overlay(&mut self, overlay: &rune::OverlayHandle<Self>) {
        if let Some(display) = resolve_display(&DisplayTarget::Primary, &rune::displays(), None) {
            self.set_scale(sanitized_scale(display.scale) as f32);
            self.fit_display(&display);
        }
        overlay.resize((
            self.window_width_pt(),
            self.window_height_pt().max(MIN_WINDOW_SIZE_PT.1),
        ));
    }

    /// Guarda la ventana nativa y aplica el estado inicial de `on_created`:
    /// `WS_EX_NOACTIVATE`, tamaño exacto de la pila, anclaje abajo-derecha y
    /// visibilidad.
    ///
    /// La ventana se crea bajo demanda (la app es `windowless`), así que este
    /// es el primer punto en que existe: si ya hay tarjetas o se pidió mostrar
    /// antes, se muestra aquí; si no, queda oculta hasta el primer aviso.
    pub fn set_window(&mut self, window: WindowHandle) {
        if let Err(error) = crate::platform::set_panel_no_activate(&window, true) {
            eprintln!("aviso: no se pudo marcar la ventana como no activable: {error}");
        }
        self.window = Some(window.clone());
        self.window_visible = false;
        self.applied_size_pt = (0.0, 0.0);
        self.refresh_size(&window);
        if !self.capture_paused && Self::wants_reveal(self.cards.len(), self.show_wanted) {
            self.show();
        } else {
            window.hide();
        }
    }

    /// Decisión pura de `set_window`: con tarjetas o con una petición pendiente
    /// se muestra; solo se oculta si no hay nada que enseñar. La intención de
    /// mostrar nunca se pierde.
    fn wants_reveal(cards: usize, show_wanted: bool) -> bool {
        cards > 0 || show_wanted
    }

    /// `true` si hay una petición de mostrar esperando ventana nativa.
    pub fn wants_show(&self) -> bool {
        self.show_wanted
    }

    /// Tamaño exacto de cliente (SIZE-01: Rune suma un marco teórico a las
    /// ventanas borderless y `fit_client_size` lo corrige sin mover la ventana,
    /// `SWP_NOMOVE`).
    pub fn apply_size(window: &WindowHandle, width_pt: f32, height_pt: f32) -> Result<(), String> {
        crate::platform::fit_client_size(
            window,
            width_pt.max(MIN_WINDOW_SIZE_PT.0),
            height_pt.max(MIN_WINDOW_SIZE_PT.1),
        )
    }

    /// Coloca la ventana pegada a la esquina inferior derecha del área de
    /// trabajo del monitor activo. El borde inferior queda fijo: al crecer, la
    /// pila se expande hacia arriba.
    pub fn place(window: &WindowHandle, width_pt: f32, height_pt: f32) {
        let Some(display) = target_display(window) else {
            return;
        };
        let scale = sanitized_scale(display.scale);
        let size_px = logical_to_px((width_pt, height_pt), scale);
        let (x, y) = anchor_position(display.work_area(), size_px, scale);
        window.set_position((x, y));
    }

    /// Congela el aviso mientras hay una captura en curso: lo oculta y detiene
    /// el reloj de las tarjetas efímeras sin tocar sus plazos. Al reanudar
    /// reaparece con el tiempo restante exacto. Devuelve si cambió el estado.
    pub fn set_capture_paused(&mut self, paused: bool) -> bool {
        if self.capture_paused == paused {
            return false;
        }
        self.capture_paused = paused;
        if paused {
            self.hide_window();
        } else {
            // El hueco oculto no puede cargarse al reloj del próximo poll.
            self.last_poll_ms = None;
            if self.cards.is_empty() {
                // La restauración de la captura pudo volver a mostrar la ventana
                // nativa aunque la pila se vaciara durante el proceso.
                if let Some(window) = &self.window {
                    window.hide();
                }
                if let Some(overlay) = &self.overlay {
                    overlay.hide();
                }
                self.window_visible = false;
                self.show_wanted = false;
            } else {
                self.show();
            }
        }
        true
    }

    /// `true` mientras una captura mantiene el aviso oculto y congelado.
    pub fn is_capture_paused(&self) -> bool {
        self.capture_paused
    }

    /// Muestra la ventana con la pila actual: le da el tamaño que necesita y
    /// la coloca abajo a la derecha. Sin ventana nativa solo recuerda la
    /// intención (la crea `AppHandle::show` y [`Self::set_window`] la aplica).
    pub fn show(&mut self) {
        if self.capture_paused {
            if self.cards.is_empty() {
                self.hide_window();
            } else {
                self.show_wanted = true;
            }
            return;
        }
        // Tras ocultar, la caché quedó vacía: al volver a mostrarse se piden
        // otra vez las miniaturas que la pila necesita (bajo demanda).
        if self.cards.is_empty() {
            self.hide_window();
            return;
        }
        self.sync_thumbs();
        if let Some(overlay) = self.overlay.clone() {
            self.resize_overlay(&overlay);
            if !self.window_visible {
                overlay.show();
                self.window_visible = true;
            }
            return;
        }
        let Some(window) = self.window.clone() else {
            self.show_wanted = true;
            return;
        };
        self.show_wanted = false;
        // `refresh_size` ya re-ancla cuando el tamaño cambió; solo si no
        // cambió hace falta colocar aquí (el monitor activo puede ser otro
        // desde la última vez). Antes se colocaba siempre dos veces.
        if !self.refresh_size(&window) {
            Self::place(&window, self.window_width_pt(), self.window_height_pt());
        }
        if !self.window_visible {
            window.show();
            self.window_visible = true;
        }
    }

    /// Oculta la ventana sin cerrarla (el estado y las tarjetas se conservan).
    ///
    /// Las miniaturas decodificadas **sí** se sueltan: un aviso oculto no debe
    /// retener RGBA (hasta [`MAX_CACHED_THUMBS`] capturas). Al volver a
    /// mostrarse, [`Self::show`] las pide otra vez bajo demanda a la caché de
    /// Rune; el tope visible sigue siendo el mismo.
    pub fn hide_window(&mut self) {
        // Solo se pide ocultar si de verdad está visible: el poll con la pila
        // vacía llega aquí a menudo y no debe mandar un mensaje nativo de más.
        if self.window_visible {
            if let Some(window) = &self.window {
                window.hide();
            } else if let Some(overlay) = &self.overlay {
                overlay.hide();
            }
        }
        self.window_visible = false;
        self.hovered = false;
        self.hovered_card = None;
        self.copy_feedback = None;
        self.show_wanted = false;
        if !self.thumbs.is_empty() {
            self.thumbs.clear();
        }
    }

    /// `true` si la ventana se cree visible.
    pub fn is_window_visible(&self) -> bool {
        self.window_visible
    }

    /// Aplica tamaño/visibilidad tras cambiar la pila desde el propio módulo
    /// (descartar desde la vista).
    pub fn sync_window(&mut self) {
        if self.cards.is_empty() {
            self.hide_window();
        } else if let Some(window) = self.window.clone() {
            self.refresh_size(&window);
        } else if let Some(overlay) = self.overlay.clone() {
            self.resize_overlay(&overlay);
        }
    }

    /// Cambio de escala del monitor: re-mide las miniaturas y, si la ventana ya
    /// existe, re-aplica tamaño y anclaje al nuevo DPI. Devuelve si cambió.
    pub fn on_geometry(&mut self, scale: f32) -> bool {
        let changed = self.set_scale(scale);
        if changed && let Some(window) = self.window.clone() {
            // El mismo tamaño lógico son otros píxeles en otro DPI: hay que
            // volver a aplicarlo, no dar por bueno el anterior. El reajuste ya
            // coloca la ventana; no se repite la colocación.
            self.applied_size_pt = (0.0, 0.0);
            if !self.refresh_size(&window) {
                Self::place(&window, self.window_width_pt(), self.window_height_pt());
            }
        }
        changed
    }

    /// Recalcula la caja de miniaturas según el área de trabajo de la ventana:
    /// N tarjetas deben caber enteras por encima del borde inferior.
    fn refresh_budget(&mut self, window: &WindowHandle) {
        let Some(display) = target_display(window) else {
            return;
        };
        self.fit_display(&display);
    }

    fn fit_display(&mut self, display: &rune::Display) {
        let scale = sanitized_scale(display.scale);
        let (_, (width, height)) = display.work_area();
        let budget = Self::budget_max_thumb(
            (
                width as f32 / scale as f32,
                height as f32 / scale as f32 - self.group_height(),
            ),
            self.cards.len(),
        );
        self.set_max_thumb_pt(budget);
    }

    /// Ajusta el tamaño exacto de la ventana a la pila y re-ancla el borde
    /// inferior derecho si cambió. Devuelve `true` si aplicó tamaño y posición.
    ///
    /// El tamaño se aplica sin mover (`SWP_NOMOVE`) y la posición se calcula
    /// con el tamaño nuevo, así el borde inferior no se mueve al crecer.
    pub(super) fn refresh_size(&mut self, window: &WindowHandle) -> bool {
        self.refresh_budget(window);
        let width = self.window_width_pt();
        let height = self.window_height_pt().max(MIN_WINDOW_SIZE_PT.1);
        let unchanged = (width - self.applied_size_pt.0).abs() < 0.01
            && (height - self.applied_size_pt.1).abs() < 0.01;
        if unchanged {
            return false;
        }
        match Self::apply_size(window, width, height) {
            Ok(()) => {
                self.applied_size_pt = (width, height);
                Self::place(window, width, height);
                true
            }
            Err(error) => {
                eprintln!("aviso: no se pudo ajustar el tamaño: {error}");
                false
            }
        }
    }

    /// `true` si el cursor está sobre el rectángulo de la ventana, sin
    /// consultar ni cambiar el foco.
    pub fn pointer_inside(&self) -> bool {
        self.window
            .as_ref()
            .is_some_and(|window| crate::platform::pointer_over_window(window))
    }
}

fn display_contains(display: &rune::Display, x: i32, y: i32) -> bool {
    x >= display.position.0
        && y >= display.position.1
        && x < display.position.0.saturating_add(display.size.0 as i32)
        && y < display.position.1.saturating_add(display.size.1 as i32)
}

/// Resuelve un [`DisplayTarget`] contra la lista del escritorio: el monitor
/// pedido, el de debajo del puntero o el primario; si no hay coincidencia, el
/// primario y, en último término, el primero. Puro.
pub fn resolve_display(
    target: &DisplayTarget,
    displays: &[rune::Display],
    pointer: Option<(i32, i32)>,
) -> Option<rune::Display> {
    let primary = || {
        displays
            .iter()
            .find(|display| display.primary)
            .or_else(|| displays.first())
            .cloned()
    };
    let found = match target {
        DisplayTarget::Primary => None,
        DisplayTarget::UnderPointer => pointer
            .and_then(|(x, y)| {
                displays
                    .iter()
                    .find(|display| display_contains(display, x, y))
            })
            .cloned(),
        DisplayTarget::Id(id) => displays
            .iter()
            .find(|display| display.id.as_ref() == Some(id))
            .cloned(),
        DisplayTarget::Native(native) => displays
            .iter()
            .find(|display| display.native_id() == Some(*native))
            .cloned(),
    };
    found.or_else(primary)
}

/// Monitor donde debe vivir el aviso: el activo (ventana en primer plano o
/// puntero), con la ventana y la lista del escritorio como respaldo.
fn target_display(window: &WindowHandle) -> Option<rune::Display> {
    let displays = rune::displays();
    if displays.is_empty() {
        return window.display();
    }
    let target = crate::platform::active_display();
    // `GetCursorPos` solo hace falta cuando el objetivo es «bajo el puntero»:
    // en el resto de los casos no se consulta.
    let pointer = if matches!(target, DisplayTarget::UnderPointer) {
        crate::platform::cursor_position()
    } else {
        None
    };
    resolve_display(&target, &displays, pointer)
        .or_else(|| window.display())
        .or_else(|| displays.first().cloned())
}
/// Opciones portables: una sola ventana sin marco, **translúcida**, siempre
/// encima, no redimensionable y **oculta al nacer**. El mínimo es la tarjeta
/// más pequeña que admite el presupuesto ([`MIN_WINDOW_SIZE_PT`]).
///
/// `transparent: true` es lo que deja ver el escritorio entre tarjeta y tarjeta:
/// la raíz de la vista no pinta fondo y Rune limpia a negro transparente. El
/// panel sigue opaco por WIN-01; el aviso tiene otra decisión porque su razón de
/// ser es enseñar capturas sueltas, no una superficie sólida.
pub fn window_options() -> WindowOptions {
    WindowOptions {
        borderless: true,
        transparent: true,
        always_on_top: true,
        resizable: false,
        visible: false,
        min_size: Some(MIN_WINDOW_SIZE_PT),
        ..WindowOptions::default()
    }
}

/// Opciones Win32: sin activación (no roba foco al pulsar), fuera de Alt+Tab y
/// de la barra de tareas y excluida de las capturas (`WDA_EXCLUDEFROMCAPTURE`,
/// no sale ni en las nuestras ni en las de terceros). **Sin**
/// `undecorated_shadow`: la ventana no pide sombra nativa; la sombra suave la
/// dibuja cada tarjeta.
///
/// La demo de capturas es la excepción, como en el panel: si el aviso queda
/// excluido, `PrintWindow` no puede fotografiar la ventana real que la demo
/// siembra (`CAPTURADOR_DEMO_TOAST`).
///
/// `WS_EX_NOACTIVATE` impide activar la ventana, no recibir el clic: el
/// `WM_MOUSEACTIVATE` por defecto devuelve `MA_ACTIVATE`, que **no descarta**
/// el mensaje del ratón, y el estilo solo cancela la activación. El panel usa
/// el mismo estilo y sus controles responden. Por eso no se subclasifica el wndproc para
/// devolver `MA_NOACTIVATE`: sería código nativo extra sin un síntoma que
/// arreglar (y Rune no expone un hook de mensajes para hacerlo sin duplicar su
/// bucle de mensajes).
pub fn windows_options() -> WindowsWindowOptions {
    WindowsWindowOptions::default()
        .no_activate(true)
        .tool_window(true)
        .skip_taskbar(true)
        .exclude_from_capture(std::env::var_os("CAPTURADOR_DEMO").is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toast::test_support::*;

    /// Sin ventana nativa (creación diferida de `App::windowless`) mostrar
    /// recuerda la intención en vez de perderla en silencio; ocultar la
    /// desarma.
    #[test]
    fn show_without_window_remembers_the_intent() {
        let mut s = stack();
        push(&mut s, 1, false);
        s.show();
        assert!(
            !s.is_window_visible(),
            "sin ventana no hay nada que mostrar"
        );
        assert!(
            s.wants_show(),
            "la intención queda para cuando la ventana exista"
        );
        s.hide_window();
        assert!(!s.wants_show(), "ocultar desarma la intención");
        s.show();
        assert!(s.wants_show());
        s.dismiss(1);
        s.show();
        assert!(!s.wants_show(), "sin tarjetas no se pide mostrar");
    }

    /// La intención de mostrar no se pierde con capturas rápidas consecutivas
    /// ni con un cierre que llega justo después: cada `push` + `show` sin
    /// ventana la deja armada, y solo el cierre la desarma al vaciar la pila.
    #[test]
    fn show_intent_survives_n_fast_pushes_and_a_close() {
        let mut s = stack();
        for id in 1..=6 {
            push(&mut s, id, false);
            s.show();
            assert!(s.wants_show(), "la intención se pierde en el push {id}");
            assert_eq!(s.count(), 1, "fuera de sesión no se apila");
        }
        // Cierre justo después: vaciar y sincronizar oculta y desarma.
        for id in s.ids() {
            s.dismiss(id);
        }
        s.sync_window();
        assert!(!s.wants_show());
        assert!(!s.is_window_visible());
        // Nueva captura inmediata: vuelve a pedir mostrarse.
        push(&mut s, 7, false);
        s.show();
        assert!(
            s.wants_show(),
            "una captura tras el cierre rearma la intención"
        );
    }

    /// `set_window` decide mostrar con la misma regla pura: nunca oculta si
    /// hay tarjetas o una petición pendiente.
    #[test]
    fn set_window_never_drops_a_pending_intent() {
        assert!(ToastStack::wants_reveal(1, false));
        assert!(ToastStack::wants_reveal(0, true));
        assert!(ToastStack::wants_reveal(3, true));
        assert!(!ToastStack::wants_reveal(0, false));
    }

    #[test]
    fn window_options_are_borderless_translucent_topmost_and_hidden() {
        let options = window_options();
        assert!(options.borderless);
        assert!(
            options.transparent,
            "el aviso es translúcido para que el hueco entre tarjetas sea escritorio"
        );
        assert!(options.always_on_top);
        assert!(!options.resizable);
        assert!(!options.visible, "nace oculta");
        assert_eq!(options.min_size, Some(MIN_WINDOW_SIZE_PT));
    }

    #[test]
    fn windows_options_do_not_activate_or_appear_in_captures() {
        let demo = std::env::var_os("CAPTURADOR_DEMO").is_some();
        assert_eq!(
            windows_options(),
            WindowsWindowOptions::default()
                .no_activate(true)
                .tool_window(true)
                .skip_taskbar(true)
                .exclude_from_capture(!demo),
            "sin foco, fuera de Alt+Tab/taskbar, excluida de capturas (salvo demo) y sin halo"
        );
        assert!(
            !format!("{:?}", windows_options()).contains("undecorated_shadow: Some(true)"),
            "WIN-01: el aviso no pide la sombra nativa"
        );
    }

    /// El monitor se resuelve por id nativo, bajo el puntero o primario; sin
    /// coincidencia, el primario.
    #[test]
    fn resolve_display_picks_the_target_and_falls_back_to_primary() {
        let primary = rune::Display {
            id: None,
            name: Some("principal".into()),
            position: (0, 0),
            size: (1920, 1080),
            scale: 1.0,
            primary: true,
        };
        let secondary = rune::Display {
            id: None,
            name: Some("secundaria".into()),
            position: (-2560, 0),
            size: (2560, 1440),
            scale: 1.5,
            primary: false,
        };
        let displays = vec![primary, secondary];
        let name = |display: Option<rune::Display>| display.and_then(|d| d.name);
        assert_eq!(
            name(resolve_display(&DisplayTarget::Primary, &displays, None)),
            Some("principal".into())
        );
        assert_eq!(
            name(resolve_display(
                &DisplayTarget::UnderPointer,
                &displays,
                Some((-10, 10))
            )),
            Some("secundaria".into())
        );
        assert_eq!(
            name(resolve_display(
                &DisplayTarget::UnderPointer,
                &displays,
                Some((10, 10))
            )),
            Some("principal".into())
        );
        assert_eq!(
            name(resolve_display(
                &DisplayTarget::UnderPointer,
                &displays,
                None
            )),
            Some("principal".into()),
            "sin puntero conocido cae al primario"
        );
        assert_eq!(
            name(resolve_display(
                &DisplayTarget::Native(rune::NativeDisplayId::Windows(42)),
                &displays,
                None
            )),
            Some("principal".into()),
            "un id desconocido cae al primario"
        );
        assert!(resolve_display(&DisplayTarget::Primary, &[], None).is_none());
    }
}
