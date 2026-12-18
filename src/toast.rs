//! Aviso flotante mínimo tras cada captura, al estilo Recortes.
//!
//! Una **única** ventana borderless, **translúcida** y siempre encima contiene
//! la pila vertical de avisos: una tarjeta por captura en sesión, de arriba
//! hacia abajo, en orden de llegada. La pila se ancla a la esquina **inferior
//! derecha del área de trabajo** del monitor activo y crece **hacia arriba**: la
//! primera tarjeta queda arriba y la más nueva abajo, pegada al borde inferior.
//!
//! # Vidrio sin fondo común
//!
//! La ventana se crea con `transparent: true` y la vista **no pinta fondo en la
//! raíz**: lo que no cubre una tarjeta (el hueco de [`CARD_GAP_PT`] entre ellas)
//! es escritorio, nunca un bloque de color compartido detrás de la pila. Cada
//! tarjeta es independiente: la miniatura de la captura con su aspecto sobre un
//! cuerpo de vidrio translúcido del tema (nunca una caja blanca opaca), con
//! sombra suave y una barra de acciones propia que solo aparece al pasar el
//! puntero por encima, superpuesta a la captura y sin agrandar la tarjeta. La
//! ventana mide exactamente la pila (una tarjeta o N), así que no
//! hay un recuadro grande con una captura diminuta dentro. No se abre una
//! ventana por captura, así que añadir o retirar una tarjeta no parpadea ni
//! salta.
//!
//! Además de capturas, la pila admite **tarjetas de texto** breves (por
//! ejemplo «Sesión iniciada»): no llevan miniatura, caducan por su cuenta y son
//! **exclusivas** (sustituyen la pila; nunca se mezclan con miniaturas). Un
//! aviso de texto jamás se apila detrás de otro: es un vistazo, no un historial.
//!
//! # Contrato de integración (ui.rs)
//!
//! * Crear la ventana con [`window_options`] + [`windows_options`] (visible=false
//!   al nacer), y en `on_created` llamar a [`ToastStack::set_window`].
//! * Tras cada captura, `push` + [`ToastStack::show`] desde el estado del aviso.
//! * Sincronizar el tema con [`ToastStack::set_theme`].
//! * [`poll`] temporiza con el reloj de Rune y esconde la ventana vacía.
//!
//! # Pila
//!
//! **En sesión** hay como mucho [`MAX_VISIBLE`] tarjetas a la vez y las
//! capturas **no caducan por tiempo**: se quedan hasta que una nueva supera el
//! tope. Al llegar a ese tope se descarta la **más antigua** (la de arriba): lo
//! que el usuario acaba de capturar es lo que interesa; así la ventana nunca
//! crece más allá de un alto que cabe en pantalla y la más nueva siempre queda
//! visible, sin una pila desplazable que la esconda bajo el pliegue.
//!
//! **Fuera de sesión no se apila**: la ventana enseña solo la última captura.
//! Una captura nueva reemplaza a la anterior y reinicia su plazo, de modo que
//! una ráfaga de capturas sueltas deja una tarjeta, no una torre que el usuario
//! no pidió.
//!
//! # Tiempo
//!
//! El temporizador es **puro y determinista**: [`ToastStack::tick`] avanza un
//! reloj simulado en milisegundos. Cada tarjeta efímera (captura suelta o aviso
//! de texto) vive [`AUTO_DISMISS_MS`] desde que llega y luego se desvanece
//! durante [`FADE_MS`]. Las capturas de sesión no tienen plazo y no se
//! desvanecen con el tiempo. Con el puntero encima el reloj no avanza (se
//! reanuda el tiempo restante al salir); un arrastre de archivo en curso también
//! lo pausa hasta soltar. Al iniciar una captura el aviso se oculta y su reloj
//! se congela: al terminar (o cancelar) reaparece con el tiempo restante exacto.
//!
//! # Interacción
//!
//! El clic derecho alterna la selección. Un **doble clic** abre el PNG
//! con el visor del sistema y **arrastrarla** la exporta como archivo (solo si
//! el PNG existe en disco). Ambas cosas usan la API de Rune sobre el elemento
//! (`on_double_press_tx`, `drag_out`), no código propio de otra vista.
//!
//! # Hilos y ventana
//!
//! El módulo no lee ni escribe preferencias, registro ni archivos del usuario:
//! solo pide a `rune::ImageCache` miniaturas reducidas de los PNG que le pasa
//! el llamador. El tamaño se fija con `SetWindowPos` sin mover (`SWP_NOMOVE`) y
//! después la posición se re-ancla al borde inferior derecho, ambos en el hilo
//! de UI.
//!
//! # Estructura
//!
//! El módulo se reparte por responsabilidad; esta raíz conserva la fachada
//! pública ([`ToastStack`], acciones, constantes y opciones) y re-exporta lo
//! que vive en los submódulos:
//!
//! * `model` — acciones, contenido de tarjeta, miniatura y estado de tema/idioma.
//! * `queue` — consulta y mutación de la pila (empujar, descartar, reiniciar).
//! * `clock` — reloj simulado, plazos, desvanecido y `poll`.
//! * `layout` — geometría pura: tamaños, presupuesto y anclaje en píxeles.
//! * `thumbs` — caché acotada de miniaturas y escala de decodificación.
//! * `capture` — abrir, arrastrar y materializar el PNG de una captura.
//! * `view` — pintado de las tarjetas, vista y escenas headless.
//! * `window` — ventana nativa, visibilidad, anclaje y opciones.
//!
//! Las pruebas viven junto al código que cubren, en el submódulo `tests` de
//! cada archivo; `test_support` (solo en pruebas) comparte sus ayudas.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API del aviso ejercitada por las pruebas; la ventana usa un subconjunto"
    )
)]
mod capture;
mod clock;
mod layout;
mod model;
mod queue;
mod thumbs;
mod view;
mod window;

pub use capture::{
    materialized_path, open_capture_with, open_in_default_app, show_in_folder, show_in_folder_with,
};
pub use clock::poll;
pub use layout::anchor_position;
pub use model::{Action, Command, OnToastAction, OpenError};
#[allow(unused_imports)]
pub use view::{spec, view};
#[allow(unused_imports)]
pub use window::{resolve_display, window_options, windows_options};

use std::{collections::HashMap, sync::Arc};

use rune::{ImageCache, WindowHandle};

use crate::preferences::{Language, Theme};

use model::{Card, Thumb};

/// Lado máximo útil de una miniatura, en puntos: la captura se dibuja lo más
/// grande que quepa en esta caja conservando su aspecto (320–400 pt de ancho
/// para capturas apaisadas típicas).
pub const THUMB_MAX_WIDTH_PT: f32 = 360.0;
/// Alto máximo útil de una miniatura.
pub const THUMB_MAX_HEIGHT_PT: f32 = 220.0;
/// Suelo de la miniatura cuando el área de trabajo es pequeña con N tarjetas.
pub const THUMB_MIN_PT: f32 = 48.0;
/// Aire interior de la tarjeta alrededor de la miniatura. Pequeño a propósito:
/// la tarjeta es la miniatura, no una caja que la envuelva.
///
/// Token único del anillo de vidrio que rodea la captura: era `6.0` (12 px de
/// dispositivo a 200 %) y el usuario seguía viendo un «borde gordo» después de
/// retirar el contorno de la tarjeta; a la mitad el anillo mide 6 px a 200 % y
/// 3 px a 100 % sin dejar de ser vidrio.
pub const CARD_PADDING_PT: f32 = 3.0;
/// Ancho máximo de una tarjeta: miniatura máxima + su aire.
pub const MAX_CARD_WIDTH_PT: f32 = THUMB_MAX_WIDTH_PT + CARD_PADDING_PT * 2.0;
/// Alto máximo de una tarjeta.
pub const MAX_CARD_HEIGHT_PT: f32 = THUMB_MAX_HEIGHT_PT + CARD_PADDING_PT * 2.0;
/// Alto de la barra de acciones: en la tarjeta se superpone a la miniatura; la
/// barra común de selección sí ocupa su propia fila encima de la pila.
const BAR_HEIGHT: f32 = 30.0;
const BUTTON_SIZE: f32 = 28.0;
const BAR_MIN_WIDTH: f32 = BUTTON_SIZE * 8.0 + 8.0;
/// Tamaño mínimo de ventana: la tarjeta más pequeña que el presupuesto admite.
pub const MIN_WINDOW_SIZE_PT: (f32, f32) = (
    THUMB_MIN_PT + CARD_PADDING_PT * 2.0,
    THUMB_MIN_PT + CARD_PADDING_PT * 2.0,
);
/// Hueco entre tarjetas. Al ser la ventana translúcida, este hueco enseña el
/// escritorio: no hay ningún relleno común detrás de la pila.
pub const CARD_GAP_PT: f32 = 8.0;
/// Radio de las esquinas de la tarjeta de captura, en puntos.
///
/// Token propio y no `Metrics::radius_lg()`: la tarjeta de texto también usa
/// el radio grande (12 pt) y debe conservarlo, mientras que la de captura es
/// solo una miniatura con su anillo de vidrio y 12 pt la redondeaban de más.
/// 8 pt mantiene las esquinas redondeadas pero moderadas (un tercio menos); no
/// se comparte con la miniatura, que conserva su `radius_md()`.
pub const CAPTURE_CARD_RADIUS_PT: f32 = 8.0;
/// Ancho de una tarjeta de texto (sin miniatura).
pub const MESSAGE_CARD_WIDTH_PT: f32 = 300.0;
/// Alto de una tarjeta de texto: cabe en una o dos líneas cortas.
pub const MESSAGE_CARD_HEIGHT_PT: f32 = 60.0;

/// Base de los identificadores de tarjetas de texto: alto y lejos de los ids
/// del lote, para que las claves de la vista no colisionen nunca.
pub const MESSAGE_ID_BASE: u64 = 1 << 63;
/// Margen con el borde derecho del área de trabajo.
pub const RIGHT_MARGIN_PT: f32 = 16.0;
/// Margen con el borde inferior del área de trabajo: la pila crece hacia
/// arriba desde aquí.
pub const BOTTOM_MARGIN_PT: f32 = 16.0;
/// Aire mínimo que se reserva arriba al calcular el presupuesto de alto.
const TOP_SAFE_PT: f32 = 8.0;
/// Aire mínimo que se reserva a la izquierda al calcular el presupuesto.
const LEFT_SAFE_PT: f32 = 8.0;
/// Tarjetas visibles a la vez.
pub const MAX_VISIBLE: usize = 4;
/// Duración del acuse visual tras copiar en la barra del aviso.
pub const COPY_FEEDBACK_MS: u64 = 1_400;
/// Plazo de cada tarjeta efímera (captura suelta o texto) antes de empezar a
/// desvanecerse. Las capturas de sesión no caducan por tiempo. **Única**
/// constante de duración: cambiarla aquí cambia el comportamiento y las pruebas.
pub const AUTO_DISMISS_MS: u64 = 4_500;
/// Duración del desvanecido.
pub const FADE_MS: u64 = 220;
/// Máximo de miniaturas retenidas en la caché.
pub const MAX_CACHED_THUMBS: usize = 8;
/// Subcarpeta de `%TEMP%` donde el aviso materializa el PNG de una captura que
/// ya no está en disco (a partir de su miniatura decodificada). Es estable por
/// id, así que `ui.rs` puede abrirla sin preguntar al aviso.
pub const MATERIALIZED_DIR: &str = "capturador-aviso";

/// Cadencia de repetición mientras el puntero está encima (para detectar que
/// sale sin esperar a un evento de la ventana).
const HOVER_POLL_MS: u64 = 120;
/// Cadencia de fotogramas durante el desvanecido (220 ms ≈ 14 pasos).
const FADE_FRAME_MS: u64 = 16;
/// Escala mínima/máxima aceptada para las miniaturas.
const MIN_SCALE: f32 = 1.0;
const MAX_SCALE: f32 = 3.0;

/// Pila de avisos con su reloj, su tema y su ventana.
pub struct ToastStack {
    cards: Vec<Card>,
    session: bool,
    theme: Theme,
    on_action: OnToastAction,
    images: ImageCache,
    thumbs: HashMap<u64, Thumb>,
    scale: f32,
    window: Option<WindowHandle>,
    overlay: Option<rune::OverlayHandle<Self>>,
    /// Reloj simulado, en milisegundos desde la creación de la pila.
    now_ms: u64,
    /// Último reloj absoluto (segundos de Rune) visto por [`poll`].
    last_poll_ms: Option<u64>,
    /// Último tamaño solicitado a la ventana, para no repetir el ajuste en
    /// cada fotograma.
    applied_size_pt: (f32, f32),
    /// Caja máxima de cada miniatura. Se recalcula al mostrar según el área de
    /// trabajo del monitor y el número de tarjetas, para que la pila entera
    /// quepa; sin ventana vale el máximo de diseño.
    max_thumb_pt: (f32, f32),
    /// Si la ventana se cree visible.
    window_visible: bool,
    /// Se pidió mostrar la pila antes de tener ventana nativa (se crea bajo
    /// demanda: `App::windowless` difiere su creación). `set_window` la aplica.
    show_wanted: bool,
    /// Secuencia de tarjetas de texto, para ids únicos en la vista.
    message_seq: u64,
    /// Arrastre de archivo en curso: el puntero sale de la ventana durante la
    /// sesión del sistema, así que este indicador sustituye al hover para
    /// pausar la expiración hasta que se suelte.
    dragging: bool,
    /// Captura en curso: el aviso está oculto y el reloj de las tarjetas
    /// efímeras congelado; al reanudar conserva el tiempo restante exacto.
    capture_paused: bool,
    hovered: bool,
    /// Tarjeta bajo el puntero: solo ella enseña su barra de acciones.
    hovered_card: Option<u64>,
    /// Acuse visual breve de la última acción de copia en una barra.
    copy_feedback: Option<model::CopyFeedback>,
    /// Idioma de las etiquetas accesibles y ayudas de las tarjetas.
    language: Language,
}

impl Default for ToastStack {
    fn default() -> Self {
        Self::new(Arc::new(|_| {}))
    }
}

#[cfg(test)]
mod test_support {
    use super::*;
    use std::{path::PathBuf, sync::Mutex, time::SystemTime};

    /// Fixture propio de esta prueba: directorio por proceso y una escritura por
    /// índice. Varias pruebas corren en paralelo y sample_png trunca el archivo;
    /// compartir fixture_directory() haría que una decodificara el PNG a medio
    /// escribir («format could not be determined»).
    pub(crate) fn png(index: u32) -> PathBuf {
        static WRITTEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());
        let directory = std::env::temp_dir()
            .join("opencode")
            .join(format!("toast-fixtures-{}", std::process::id()));
        let mut written = WRITTEN.lock().unwrap();
        if !written.contains(&index) {
            crate::screenshots::sample_png(&directory, index).expect("PNG sintético");
            written.push(index);
        }
        directory.join(format!("muestra-{index}.png"))
    }

    /// Código de producción del aviso completo, sin los módulos de prueba.
    pub(crate) fn production_source() -> String {
        [
            include_str!("toast.rs"),
            include_str!("toast/model.rs"),
            include_str!("toast/queue.rs"),
            include_str!("toast/clock.rs"),
            include_str!("toast/layout.rs"),
            include_str!("toast/thumbs.rs"),
            include_str!("toast/capture.rs"),
            include_str!("toast/view.rs"),
            include_str!("toast/window.rs"),
        ]
        .iter()
        .map(|source| source.split("#[cfg(test)]").next().unwrap_or(source))
        .collect::<Vec<_>>()
        .join("\n")
    }

    pub(crate) fn stack() -> ToastStack {
        ToastStack::default()
    }

    pub(crate) fn push(stack: &mut ToastStack, id: u64, session: bool) {
        push_sized(stack, id, LANDSCAPE, session);
    }

    pub(crate) fn push_sized(
        stack: &mut ToastStack,
        id: u64,
        dimensions: (u32, u32),
        session: bool,
    ) {
        stack.push(id, png(id as u32), SystemTime::now(), dimensions, session);
    }

    /// Dimensiones apaisadas típicas (16:10) y verticales, para cubrir los dos
    /// ejes de la caja.
    pub(crate) const LANDSCAPE: (u32, u32) = (640, 400);
    pub(crate) const PORTRAIT: (u32, u32) = (400, 640);

    pub(crate) fn render(
        s: ToastStack,
        size: (f32, f32),
        system_dark: bool,
    ) -> rune::Runtime<ToastStack> {
        let mut runtime = rune::Runtime::new(
            s,
            view,
            size,
            rune::Env {
                system_dark,
                scale: 1.5,
            },
        );
        // Igual que la ventana real del aviso: fondo transparente.
        runtime.set_transparent(true);
        runtime.frame(0.0);
        runtime
    }

    pub(crate) fn element<'a>(
        runtime: &'a rune::Runtime<ToastStack>,
        key: &str,
    ) -> rune::ElementInfo {
        runtime
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("falta {key}"))
    }

    pub(crate) fn recording_stack() -> (ToastStack, Arc<Mutex<Vec<Action>>>) {
        let seen: Arc<Mutex<Vec<Action>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        (
            ToastStack::new(Arc::new(move |action| sink.lock().unwrap().push(action))),
            seen,
        )
    }
}
