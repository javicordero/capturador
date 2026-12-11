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
//! sombra suave, sin secciones, filas ni textos de la
//! aplicación: la tarjeta no lleva controles. La ventana
//! mide exactamente la pila (una tarjeta o N), así que no
//! hay un recuadro grande con una captura diminuta dentro. No se abre una
//! ventana por captura, así que añadir o retirar una tarjeta no parpadea ni
//! salta.
//!
//! Además de capturas, la pila admite **tarjetas de texto** breves (por
//! ejemplo «Sesión iniciada»): no llevan miniatura, caducan como cualquier
//! tarjeta y son **exclusivas** (sustituyen la pila; nunca se mezclan con
//! miniaturas). Un aviso de texto jamás se apila detrás de otro: es un vistazo,
//! no un historial.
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
//! **En sesión** hay como mucho [`MAX_VISIBLE`] tarjetas a la vez. Al llegar a
//! ese tope se descarta la **más antigua** (la de arriba): el aviso es efímero y
//! lo que el usuario acaba de capturar es lo que interesa; así la ventana nunca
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
//! reloj simulado en milisegundos. Cada tarjeta (captura o texto) vive
//! [`AUTO_DISMISS_MS`] desde que llega y luego se desvanece durante
//! [`FADE_MS`], también en sesión: cada una expira por su cuenta. Con el
//! puntero encima el reloj no avanza (se reanuda el tiempo restante al salir);
//! un arrastre de archivo en curso también lo pausa hasta soltar.
//!
//! # Interacción
//!
//! La tarjeta de una captura no lleva botones: un **doble clic** abre el PNG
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

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API del aviso ejercitada por las pruebas; la ventana usa un subconjunto"
    )
)]
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

use rune::{
    Color, Cursor, Cx, DisplayTarget, DragItem, DragOperation, DragOutcome, El, Image, ImageCache,
    ScrollSpec, TextStyle, Tx, Waker, WindowHandle, WindowOptions, WindowsWindowOptions, col, el,
    icon, text,
};

use crate::preferences::{Language, Theme};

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
/// Plazo de cada tarjeta (captura o texto) antes de empezar a desvanecerse,
/// también en sesión. **Única** constante de duración: cambiarla aquí cambia
/// el comportamiento y las pruebas.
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

// ---------------------------------------------------------------------------
// Acciones
// ---------------------------------------------------------------------------

/// Acción que emite el aviso.
///
/// `ui.rs` (su dueño) aplica la acción. El módulo no ejecuta nada: solo
/// entrega al callback lo que reciba de `act`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Copiar imagen + archivo de la captura `id`.
    Copy(u64),
    /// Abrir la captura `id` con el visor por defecto. El aviso ya materializó
    /// su PNG en `%TEMP%` si la ruta original había desaparecido.
    Open(u64),
}

impl Action {
    /// Identificador de la captura a la que se refiere.
    pub fn id(self) -> u64 {
        match self {
            Self::Copy(id) | Self::Open(id) => id,
        }
    }
}

/// Por qué no se pudo abrir una captura desde el aviso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// No hay PNG: ni la ruta de la tarjeta ni una miniatura que materializar.
    Missing,
    /// El visor del sistema rechazó la ruta.
    Failed(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => f.write_str("la captura ya no está en disco"),
            Self::Failed(detail) => write!(f, "{detail}"),
        }
    }
}

/// Callback de acciones. `Send + Sync` porque puede guardarse en estado
/// compartido, aunque se invoque en el hilo de UI.
pub type OnToastAction = Arc<dyn Fn(Action) + Send + Sync + 'static>;

// ---------------------------------------------------------------------------
// Modelo
// ---------------------------------------------------------------------------

/// Contenido de una tarjeta del aviso.
enum CardContent {
    /// Miniatura de una captura.
    Capture {
        path: PathBuf,
        dimensions: (u32, u32),
    },
    /// Texto breve de estado (sesión iniciada/finalizada…).
    Message { text: String },
}

struct Card {
    id: u64,
    content: CardContent,
    /// Plazo absoluto del reloj simulado para empezar el desvanecido. Toda
    /// tarjeta tiene uno: en sesión también caduca.
    deadline_ms: u64,
    /// Instante absoluto en el que empezó el desvanecido.
    fade_started_ms: Option<u64>,
}

impl Card {
    fn is_capture(&self) -> bool {
        matches!(&self.content, CardContent::Capture { .. })
    }

    fn path(&self) -> Option<&Path> {
        match &self.content {
            CardContent::Capture { path, .. } => Some(path),
            CardContent::Message { .. } => None,
        }
    }

    fn dimensions(&self) -> Option<(u32, u32)> {
        match &self.content {
            CardContent::Capture { dimensions, .. } => Some(*dimensions),
            CardContent::Message { .. } => None,
        }
    }

    fn message(&self) -> Option<&str> {
        match &self.content {
            CardContent::Message { text } => Some(text),
            CardContent::Capture { .. } => None,
        }
    }
}

struct Thumb {
    path: PathBuf,
    /// Lado máximo pedido al decodificador, en puntos (el de la miniatura).
    edge: f32,
    scale: f32,
    image: Image,
}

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
    /// Reloj simulado, en milisegundos desde la creación de la pila.
    now_ms: u64,
    /// Último reloj absoluto (segundos de Rune) visto por [`poll`].
    last_poll_ms: Option<u64>,
    /// Tamaño aplicado a la ventana la última vez, para no repetir el ajuste en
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
    /// Idioma de las etiquetas accesibles y ayudas de las tarjetas.
    language: Language,
}

impl ToastStack {
    /// Crea la pila con su callback de acciones.
    pub fn new(on_action: OnToastAction) -> Self {
        Self {
            cards: Vec::new(),
            session: false,
            theme: Theme::Dark,
            on_action,
            images: ImageCache::new(Arc::new(|| {})),
            thumbs: HashMap::new(),
            scale: 1.0,
            window: None,
            now_ms: 0,
            last_poll_ms: None,
            applied_size_pt: (0.0, 0.0),
            max_thumb_pt: (THUMB_MAX_WIDTH_PT, THUMB_MAX_HEIGHT_PT),
            window_visible: false,
            show_wanted: false,
            message_seq: 0,
            dragging: false,
            language: Language::default(),
        }
    }

    // --- Consulta ---------------------------------------------------------

    /// Número de tarjetas (incluidas las que se están desvaneciendo).
    pub fn count(&self) -> usize {
        self.cards.len()
    }

    /// `true` si no queda ninguna tarjeta.
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// Identificadores en orden visible (arriba → abajo).
    pub fn ids(&self) -> Vec<u64> {
        self.cards.iter().map(|card| card.id).collect()
    }

    /// Ruta del PNG de `id`, si la tarjeta sigue viva y es una captura.
    pub fn path(&self, id: u64) -> Option<&Path> {
        self.cards
            .iter()
            .find(|card| card.id == id)
            .and_then(Card::path)
    }

    /// Texto de `id` si es una tarjeta de texto.
    pub fn message_text(&self, id: u64) -> Option<&str> {
        self.cards
            .iter()
            .find(|card| card.id == id)
            .and_then(Card::message)
    }

    /// `true` si `id` es una tarjeta de texto (sin miniatura).
    pub fn is_message(&self, id: u64) -> bool {
        self.message_text(id).is_some()
    }

    /// `true` si `id` está en la pila.
    pub fn contains(&self, id: u64) -> bool {
        self.cards.iter().any(|card| card.id == id)
    }

    /// `true` si el modo sesión está activo.
    pub fn in_session(&self) -> bool {
        self.session
    }

    /// Tamaño de la miniatura de una captura de `dimensions` dentro de la caja
    /// `max`, conservando el aspecto. Usa todo el lado que la caja permite: la
    /// captura nunca queda diminuta dentro de un área grande.
    pub fn thumb_size_pt(dimensions: (u32, u32), max: (f32, f32)) -> (f32, f32) {
        let (width, height) = sanitized_dimensions(dimensions);
        let max_w = sanitized_side(max.0, THUMB_MAX_WIDTH_PT);
        let max_h = sanitized_side(max.1, THUMB_MAX_HEIGHT_PT);
        let fit = (max_w / width).min(max_h / height);
        ((width * fit).max(1.0), (height * fit).max(1.0))
    }

    /// Caja máxima que admite el área de trabajo `work_area_pt` con `count`
    /// tarjetas: ancho útil entre márgenes y alto repartido entre la pila, de
    /// modo que N tarjetas sigan cabiendo por encima del borde inferior.
    pub fn budget_max_thumb(work_area_pt: (f32, f32), count: usize) -> (f32, f32) {
        let count = count.clamp(1, MAX_VISIBLE) as f32;
        let work_w = sanitized_side(work_area_pt.0, THUMB_MAX_WIDTH_PT);
        let work_h = sanitized_side(work_area_pt.1, THUMB_MAX_HEIGHT_PT);
        let max_w = (work_w - RIGHT_MARGIN_PT - LEFT_SAFE_PT - CARD_PADDING_PT * 2.0)
            .clamp(THUMB_MIN_PT, THUMB_MAX_WIDTH_PT);
        let usable_h = work_h
            - BOTTOM_MARGIN_PT
            - TOP_SAFE_PT
            - (count - 1.0) * CARD_GAP_PT
            - count * CARD_PADDING_PT * 2.0;
        let max_h = (usable_h / count).clamp(THUMB_MIN_PT, THUMB_MAX_HEIGHT_PT);
        (max_w, max_h)
    }

    /// Caja máxima actual de las miniaturas.
    pub fn max_thumb_pt(&self) -> (f32, f32) {
        self.max_thumb_pt
    }

    /// Fija la caja máxima de las miniaturas (pruebas y escenas sin ventana) y
    /// vuelve a pedir las miniaturas si cambió. Devuelve si cambió.
    pub fn set_max_thumb_pt(&mut self, max: (f32, f32)) -> bool {
        let max = (
            sanitized_side(max.0, THUMB_MAX_WIDTH_PT),
            sanitized_side(max.1, THUMB_MAX_HEIGHT_PT),
        );
        if (max.0 - self.max_thumb_pt.0).abs() > f32::EPSILON
            || (max.1 - self.max_thumb_pt.1).abs() > f32::EPSILON
        {
            self.max_thumb_pt = max;
            self.sync_thumbs();
            true
        } else {
            false
        }
    }

    /// Tamaño de la tarjeta `index`: la miniatura y su aire, sin estirarse; una
    /// tarjeta de texto mide su caja fija.
    pub fn card_size_pt(&self, index: usize) -> Option<(f32, f32)> {
        let card = self.cards.get(index)?;
        Some(match card.dimensions() {
            Some(dimensions) => {
                let (width, height) = Self::thumb_size_pt(dimensions, self.max_thumb_pt);
                (
                    width + CARD_PADDING_PT * 2.0,
                    height + CARD_PADDING_PT * 2.0,
                )
            }
            None => (MESSAGE_CARD_WIDTH_PT, MESSAGE_CARD_HEIGHT_PT),
        })
    }

    /// Ancho de la ventana: la tarjeta más ancha de la pila (sin hueco
    /// horizontal desperdiciado).
    pub fn window_width_pt(&self) -> f32 {
        (0..self.cards.len())
            .filter_map(|index| self.card_size_pt(index))
            .map(|(width, _)| width)
            .fold(MIN_WINDOW_SIZE_PT.0, f32::max)
    }

    /// Alto de la ventana: la pila completa, tarjetas y huecos.
    pub fn window_height_pt(&self) -> f32 {
        let count = self.cards.len().min(MAX_VISIBLE);
        if count == 0 {
            return 0.0;
        }
        let cards: f32 = (0..count)
            .filter_map(|index| self.card_size_pt(index))
            .map(|(_, height)| height)
            .sum();
        cards + count.saturating_sub(1) as f32 * CARD_GAP_PT
    }

    /// Rectángulo puro de la tarjeta `index` en coordenadas de la ventana, en
    /// puntos: `(x, y, ancho, alto)`. Las tarjetas se alinean a la derecha y se
    /// apilan de arriba abajo en orden de llegada.
    pub fn card_rect(&self, index: usize) -> Option<(f32, f32, f32, f32)> {
        if index >= MAX_VISIBLE {
            return None;
        }
        let (width, height) = self.card_size_pt(index)?;
        let mut y = 0.0;
        for previous in 0..index {
            let (_, previous_height) = self.card_size_pt(previous)?;
            y += previous_height + CARD_GAP_PT;
        }
        Some((self.window_width_pt() - width, y, width, height))
    }

    /// Posiciones `(x, y)` de las tarjetas actuales (sin scroll).
    pub fn card_positions(&self) -> Vec<(f32, f32)> {
        (0..self.cards.len().min(MAX_VISIBLE))
            .filter_map(|index| self.card_rect(index))
            .map(|(x, y, _, _)| (x, y))
            .collect()
    }

    /// Rectángulo físico `(x, y, ancho, alto)` de la tarjeta `index` a `dpi`,
    /// redondeando **cada borde** por separado.
    ///
    /// No usa `platform::client_pixels`: ese conversor es de *tamaños* y nunca
    /// devuelve 0 (Windows rechaza una ventana de tamaño cero), así que un
    /// desplazamiento de 0 pt saldría como 1 px y la tarjeta parecería
    /// sobresalir del cliente. Al redondear los bordes, dos tarjetas contiguas
    /// comparten la separación esperada y el borde derecho del aviso coincide
    /// exactamente con el ancho del cliente a cualquier escala.
    pub fn card_pixel_rect(&self, index: usize, dpi: u32) -> Option<(i32, i32, i32, i32)> {
        let (x, y, w, h) = self.card_rect(index)?;
        let scale = crate::platform::dpi_scale(dpi);
        let edge = |pt: f32| (f64::from(pt) * scale).round() as i32;
        let (left, top) = (edge(x), edge(y));
        Some((left, top, edge(x + w) - left, edge(y + h) - top))
    }

    /// Opacidad actual de `id` en `0.0..=1.0`. Durante el desvanecido baja
    /// linealmente desde 1 hasta 0 en [`FADE_MS`].
    pub fn opacity(&self, id: u64) -> f32 {
        let Some(card) = self.cards.iter().find(|card| card.id == id) else {
            return 0.0;
        };
        match card.fade_started_ms {
            Some(start) => {
                let elapsed = self.now_ms.saturating_sub(start);
                if elapsed >= FADE_MS {
                    0.0
                } else {
                    1.0 - elapsed as f32 / FADE_MS as f32
                }
            }
            None => 1.0,
        }
    }

    /// `true` si la tarjeta ya empezó a desvanecerse.
    pub fn is_fading(&self, id: u64) -> bool {
        self.cards
            .iter()
            .find(|card| card.id == id)
            .is_some_and(|card| card.fade_started_ms.is_some())
    }

    /// Milisegundos hasta el próximo cambio automático (empezar a desvanecer
    /// o retirar). `None` solo con la pila vacía. Nunca devuelve 0.
    pub fn next_deadline(&self) -> Option<u64> {
        self.cards
            .iter()
            .map(|card| match card.fade_started_ms {
                Some(start) => start.saturating_add(FADE_MS).saturating_sub(self.now_ms),
                None => card.deadline_ms.saturating_sub(self.now_ms),
            })
            .map(|remaining| remaining.max(1))
            .min()
    }

    fn has_fading(&self) -> bool {
        self.cards.iter().any(|card| card.fade_started_ms.is_some())
    }

    /// Olvida la base del reloj de [`poll`] cuando no queda ninguna alarma
    /// pendiente: sin `wake_after` no habrá polls que sigan el tiempo, así que
    /// el hueco de ocio no debe aplicarse de golpe al plazo de una tarjeta
    /// nueva (su plazo se calcula con `now_ms`, que quedaría viejo).
    fn reset_clock_if_idle(&mut self) {
        if self.cards.is_empty() {
            self.last_poll_ms = None;
        }
    }

    // --- Mutación ---------------------------------------------------------

    /// Añade una captura al aviso y devuelve su `id`.
    ///
    /// **En sesión se apila** al final (las anteriores no se mueven) con el
    /// tope de [`MAX_VISIBLE`]: al llegar a él se descarta la más antigua. La
    /// pila se considera en sesión si ya lo estaba o si esta captura llega con
    /// `session`.
    ///
    /// **Fuera de sesión no se apila**: la nueva captura reemplaza a la
    /// anterior y reinicia su plazo de [`AUTO_DISMISS_MS`], así que nunca hay
    /// más de una tarjeta suelta. Toda tarjeta, también en sesión, recibe su
    /// plazo de [`AUTO_DISMISS_MS`] al llegar.
    ///
    /// Una captura **nunca convive con una tarjeta de texto**: si había un
    /// aviso de sesión, se retira antes de empujar.
    pub fn push(
        &mut self,
        id: u64,
        path: impl Into<PathBuf>,
        _created: SystemTime,
        dimensions: (u32, u32),
        session: bool,
    ) -> u64 {
        self.reset_clock_if_idle();
        // Un aviso de texto es exclusivo: la captura lo sustituye.
        self.cards.retain(Card::is_capture);
        if !(self.session || session) {
            // Fuera de sesión el aviso no acumula: la nueva captura sustituye
            // a la anterior y su plazo vuelve a empezar.
            self.cards.clear();
        }
        self.cards.push(Card {
            id,
            content: CardContent::Capture {
                path: path.into(),
                dimensions,
            },
            deadline_ms: self.now_ms.saturating_add(AUTO_DISMISS_MS),
            fade_started_ms: None,
        });
        if session {
            self.set_session(true);
        }
        while self.cards.len() > MAX_VISIBLE {
            self.cards.remove(0);
        }
        self.sync_thumbs();
        id
    }

    /// Muestra un aviso breve de texto (sin miniatura) y devuelve su id.
    ///
    /// Es **exclusivo**: sustituye la pila actual en vez de apilarse, así que un
    /// aviso de sesión nunca se mezcla con miniaturas. Lleva el mismo plazo
    /// ([`AUTO_DISMISS_MS`]) que cualquier tarjeta, también en sesión: es
    /// efímero por naturaleza y no se queda fijo.
    pub fn push_message(&mut self, text: impl Into<String>) -> u64 {
        self.reset_clock_if_idle();
        self.message_seq = self.message_seq.wrapping_add(1);
        let id = MESSAGE_ID_BASE.wrapping_add(self.message_seq);
        self.cards.clear();
        self.cards.push(Card {
            id,
            content: CardContent::Message { text: text.into() },
            deadline_ms: self.now_ms.saturating_add(AUTO_DISMISS_MS),
            fade_started_ms: None,
        });
        id
    }

    /// Activa o desactiva el modo sesión.
    ///
    /// Es solo metadato de la pila: decide si las capturas siguientes se
    /// apilan o sustituyen a la anterior. No toca plazos ni desvanecidos: cada
    /// tarjeta caduca a los [`AUTO_DISMISS_MS`] de haber llegado, también en
    /// sesión.
    pub fn set_session(&mut self, session: bool) {
        self.session = session;
    }

    /// Quita la tarjeta `id`. Devuelve `true` si existía.
    pub fn dismiss(&mut self, id: u64) -> bool {
        let before = self.cards.len();
        self.cards.retain(|card| card.id != id);
        if self.cards.len() != before {
            self.sync_thumbs();
            true
        } else {
            false
        }
    }

    /// Reinicia el plazo de `id` (lo usan las acciones: usar una tarjeta vuelve
    /// a darle [`AUTO_DISMISS_MS`]). También en sesión.
    pub fn restart_timer(&mut self, id: u64) {
        if let Some(card) = self.cards.iter_mut().find(|card| card.id == id) {
            card.fade_started_ms = None;
            card.deadline_ms = self.now_ms.saturating_add(AUTO_DISMISS_MS);
        }
    }

    /// Emite `action` al callback tras reiniciar el plazo de su tarjeta.
    pub fn act(&mut self, action: Action) {
        self.restart_timer(action.id());
        (self.on_action)(action);
    }

    // --- Reloj simulado ---------------------------------------------------

    /// Avanza el reloj `delta_ms` (nada si el plazo está en pausa) y resuelve
    /// desvanecidos y retiradas. Devuelve `true` si cambió algo que la vista
    /// dibuje.
    ///
    /// `paused` cubre el puntero encima del aviso **y** un arrastre en curso:
    /// el tiempo restante se conserva y se reanuda exacto al soltar, porque
    /// cada `poll` actualiza su base aunque el delta no se aplique.
    pub fn tick(&mut self, delta_ms: u64, paused: bool) -> bool {
        let mut changed = false;
        let advanced = !paused && delta_ms > 0;
        if advanced {
            self.now_ms = self.now_ms.saturating_add(delta_ms);
        }
        for card in &mut self.cards {
            if card.fade_started_ms.is_none() && self.now_ms >= card.deadline_ms {
                card.fade_started_ms = Some(card.deadline_ms);
                changed = true;
            }
        }
        let before = self.cards.len();
        self.cards.retain(|card| match card.fade_started_ms {
            Some(start) => self.now_ms < start.saturating_add(FADE_MS),
            None => true,
        });
        if self.cards.len() != before {
            self.sync_thumbs();
            changed = true;
        }
        // Mientras el desvanecido avanza, la opacidad cambia en cada fotograma:
        // hay que declararlo para que Rune vuelva a pintar. `wake_after` solo
        // despierta; un `poll` que devuelve `false` no redibuja.
        changed |= advanced && self.has_fading();
        changed
    }

    /// Reloj simulado actual, en milisegundos.
    pub fn now_ms(&self) -> u64 {
        self.now_ms
    }

    // --- Tema -------------------------------------------------------------

    /// Tema explícito del aviso.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// Tema actual.
    pub fn theme(&self) -> Theme {
        self.theme
    }

    /// Idioma de las etiquetas accesibles y ayudas de las tarjetas.
    pub fn set_language(&mut self, language: Language) {
        self.language = language;
    }

    /// Arrastre externo de la captura `id` como archivo real, solo copia.
    ///
    /// Devuelve `None` si la tarjeta no existe o su PNG ya no está en disco:
    /// el arrastre exige un archivo real, no materializa nada.
    pub fn drag_item(&self, id: u64) -> Option<DragItem> {
        let path = self.path(id)?;
        if !path.is_file() {
            return None;
        }
        Some(DragItem::new().operation(DragOperation::Copy).file(path))
    }

    /// Asegura un PNG abrible para `id`: la ruta de la tarjeta si sigue en
    /// disco o, si no, la miniatura ya decodificada escrita en
    /// [`materialized_path`]. Devuelve la ruta lista para abrir.
    pub fn prepare_open(&mut self, id: u64) -> Option<PathBuf> {
        if let Some(path) = self.path(id).filter(|path| path.is_file()) {
            return Some(path.to_path_buf());
        }
        let target = materialized_path(id);
        if target.is_file() {
            return Some(target);
        }
        self.materialize_png(id)
    }

    /// Escribe la miniatura decodificada de `id` como PNG en la ruta estable.
    /// Sin miniatura decodificada no hay nada que materializar.
    fn materialize_png(&self, id: u64) -> Option<PathBuf> {
        let thumb = self.thumbs.get(&id)?;
        let (width, height, rgba) = thumb.image.pixels().to_rgba()?;
        if width == 0 || height == 0 {
            return None;
        }
        let path = materialized_path(id);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok()?;
        }
        image::RgbaImage::from_raw(width, height, rgba)?
            .save(&path)
            .ok()?;
        Some(path)
    }

    /// Mapea el esquema de color nativo de `ui.rs` al tema del aviso.
    pub fn set_color_scheme(&mut self, scheme: rune::ColorScheme) {
        self.theme = match scheme {
            rune::ColorScheme::Dark => Theme::Dark,
            rune::ColorScheme::Light => Theme::Light,
            rune::ColorScheme::System => Theme::System,
        };
    }

    /// `true` para la paleta oscura, resolviendo `Theme::System` con
    /// `system_dark` a través de la decisión única compartida con el marco.
    pub fn is_dark(&self, system_dark: bool) -> bool {
        crate::settings::resolve_theme_for(self.theme, system_dark).dark()
    }

    // --- Miniaturas -------------------------------------------------------

    /// Reconstruye la caché con el waker de la app y vuelve a pedir las
    /// miniaturas retenidas.
    pub fn connect_waker(&mut self, waker: Waker) {
        self.images = ImageCache::new(waker);
        let scale = self.effective_scale();
        let cache = &self.images;
        for entry in self.thumbs.values_mut() {
            entry.scale = scale;
            entry.image = cache.file_scaled(&entry.path, entry.edge, scale);
        }
    }

    /// Escala de decodificación de miniaturas (la de la ventana). Se sanea a
    /// `1.0..=3.0`; un cambio vuelve a pedir las miniaturas. Devuelve `true` si
    /// la escala cambió (estado que la vista dibuja), igual que
    /// `Gallery::set_thumbnail_scale`; lo usa `on_window_geometry`.
    pub fn set_scale(&mut self, scale: f32) -> bool {
        let scale = sanitize_scale(scale);
        if (self.scale - scale).abs() > f32::EPSILON {
            self.scale = scale;
            self.sync_thumbs();
            true
        } else {
            false
        }
    }

    /// Escala efectiva actual.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Miniatura ya pedida de `id` (clonar el handle es barato).
    pub fn thumbnail(&self, id: u64) -> Option<Image> {
        self.thumbs.get(&id).map(|entry| entry.image.clone())
    }

    /// Número de miniaturas retenidas (incluye las que aún decodifican).
    pub fn cached_thumbs(&self) -> usize {
        self.thumbs.len()
    }

    fn effective_scale(&self) -> f32 {
        sanitize_scale(self.scale)
    }

    fn sync_thumbs(&mut self) {
        let scale = self.effective_scale();
        let max_thumb = self.max_thumb_pt;
        let wanted: Vec<(u64, PathBuf, f32)> = self
            .cards
            .iter()
            .filter_map(|card| {
                let (width, height) = Self::thumb_size_pt(card.dimensions()?, max_thumb);
                Some((card.id, card.path()?.to_path_buf(), width.max(height)))
            })
            .take(MAX_CACHED_THUMBS)
            .collect();
        let mut old = std::mem::take(&mut self.thumbs);
        let mut next = HashMap::with_capacity(wanted.len());
        for (id, path, edge) in wanted {
            if let Some(entry) = old.remove(&id) {
                if entry.path == path
                    && entry.scale.to_bits() == scale.to_bits()
                    && entry.edge.to_bits() == edge.to_bits()
                {
                    next.insert(id, entry);
                    continue;
                }
            }
            let image = self.images.file_scaled(&path, edge, scale);
            next.insert(
                id,
                Thumb {
                    path,
                    edge,
                    scale,
                    image,
                },
            );
        }
        self.thumbs = next;
    }
    // --- Ventana ----------------------------------------------------------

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
        if Self::wants_reveal(self.cards.len(), self.show_wanted) {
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

    /// Muestra la ventana con la pila actual: le da el tamaño que necesita y
    /// la coloca abajo a la derecha. Sin ventana nativa solo recuerda la
    /// intención (la crea `AppHandle::show` y [`Self::set_window`] la aplica).
    pub fn show(&mut self) {
        let window = self.window.clone();
        let Some(window) = window else {
            self.show_wanted = !self.cards.is_empty();
            return;
        };
        if self.cards.is_empty() {
            self.show_wanted = false;
            self.hide_window();
            return;
        }
        self.show_wanted = false;
        self.refresh_size(&window);
        Self::place(&window, self.window_width_pt(), self.window_height_pt());
        if !self.window_visible {
            window.show();
            self.window_visible = true;
        }
    }

    /// Oculta la ventana sin cerrarla (el estado y las tarjetas se conservan).
    pub fn hide_window(&mut self) {
        if let Some(window) = &self.window {
            window.hide();
        }
        self.window_visible = false;
        self.show_wanted = false;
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
        }
    }

    /// Cambio de escala del monitor: re-mide las miniaturas y, si la ventana ya
    /// existe, re-aplica tamaño y anclaje al nuevo DPI. Devuelve si cambió.
    pub fn on_geometry(&mut self, scale: f32) -> bool {
        let changed = self.set_scale(scale);
        if changed && let Some(window) = self.window.clone() {
            // El mismo tamaño lógico son otros píxeles en otro DPI: hay que
            // volver a aplicarlo, no dar por bueno el anterior.
            self.applied_size_pt = (0.0, 0.0);
            self.refresh_size(&window);
            Self::place(&window, self.window_width_pt(), self.window_height_pt());
        }
        changed
    }

    /// Recalcula la caja de miniaturas según el área de trabajo de la ventana:
    /// N tarjetas deben caber enteras por encima del borde inferior.
    fn refresh_budget(&mut self, window: &WindowHandle) {
        let Some(display) = target_display(window) else {
            return;
        };
        let scale = sanitized_scale(display.scale);
        let (_, (width, height)) = display.work_area();
        let budget = Self::budget_max_thumb(
            (width as f32 / scale as f32, height as f32 / scale as f32),
            self.cards.len(),
        );
        self.set_max_thumb_pt(budget);
    }

    /// Ajusta el tamaño exacto de la ventana a la pila y re-ancla el borde
    /// inferior derecho si cambió.
    ///
    /// El tamaño se aplica sin mover (`SWP_NOMOVE`) y la posición se calcula
    /// con el tamaño nuevo, así el borde inferior no se mueve al crecer.
    fn refresh_size(&mut self, window: &WindowHandle) {
        self.refresh_budget(window);
        let width = self.window_width_pt();
        let height = self.window_height_pt().max(MIN_WINDOW_SIZE_PT.1);
        let unchanged = (width - self.applied_size_pt.0).abs() < 0.01
            && (height - self.applied_size_pt.1).abs() < 0.01;
        if unchanged {
            return;
        }
        match Self::apply_size(window, width, height) {
            Ok(()) => {
                self.applied_size_pt = (width, height);
                Self::place(window, width, height);
            }
            Err(error) => eprintln!("aviso: no se pudo ajustar el tamaño: {error}"),
        }
    }

    /// `true` si el cursor está sobre el rectángulo de la ventana, sin
    /// consultar ni cambiar el foco.
    pub fn pointer_inside(&self) -> bool {
        self.window
            .as_ref()
            .is_some_and(|window| pointer_over_window(window))
    }
}

impl Default for ToastStack {
    fn default() -> Self {
        Self::new(Arc::new(|_| {}))
    }
}

fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(MIN_SCALE, MAX_SCALE)
    } else {
        1.0
    }
}

/// Dimensiones de captura saneadas: un valor vacío cae a 16:10.
fn sanitized_dimensions(dimensions: (u32, u32)) -> (f32, f32) {
    let (width, height) = (dimensions.0 as f32, dimensions.1 as f32);
    if width.is_finite() && height.is_finite() && width >= 1.0 && height >= 1.0 {
        (width, height)
    } else {
        (16.0, 10.0)
    }
}

/// Lado saneado: no finito o no positivo cae a `fallback`.
fn sanitized_side(value: f32, fallback: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        fallback
    }
}

/// Escala de monitor saneada (winit siempre da una positiva).
fn sanitized_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

/// Convierte un tamaño lógico en puntos a píxeles físicos redondeando como
/// Rune, nunca a cero.
fn logical_to_px(size_pt: (f32, f32), scale: f64) -> (i32, i32) {
    let px = |value: f32| (f64::from(value.max(0.0)) * scale).round().max(1.0) as i32;
    (px(size_pt.0), px(size_pt.1))
}

/// Esquina superior izquierda, en píxeles físicos del escritorio, que deja una
/// ventana de `size_px` pegada a la esquina inferior derecha de `work_area`:
/// [`RIGHT_MARGIN_PT`] a la izquierda de su borde derecho y
/// [`BOTTOM_MARGIN_PT`] por encima de su borde inferior, ambos escalados por
/// `scale`.
///
/// Si la ventana no cabe, se recorta al origen del área de trabajo (nunca sale
/// por arriba ni por la izquierda). Puro, para probar la aritmética sin
/// ventana.
pub fn anchor_position(
    work_area: ((i32, i32), (u32, u32)),
    size_px: (i32, i32),
    scale: f64,
) -> (i32, i32) {
    let scale = sanitized_scale(scale);
    let inset = (f64::from(RIGHT_MARGIN_PT) * scale).round() as i32;
    let margin = (f64::from(BOTTOM_MARGIN_PT) * scale).round() as i32;
    let ((x, y), (width, height)) = work_area;
    let right = x.saturating_add(width as i32);
    let bottom = y.saturating_add(height as i32);
    (
        (right - size_px.0.max(1) - inset).max(x),
        (bottom - size_px.1.max(1) - margin).max(y),
    )
}

/// `true` si el punto físico `(x, y)` cae dentro de `display`.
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
    resolve_display(
        &crate::platform::active_display(),
        &displays,
        cursor_position(),
    )
    .or_else(|| window.display())
    .or_else(|| displays.first().cloned())
}

#[cfg(windows)]
fn cursor_position() -> Option<(i32, i32)> {
    use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};

    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: reads the system cursor into a local POINT; no window involved.
    if unsafe { GetCursorPos(&mut point) } == 0 {
        None
    } else {
        Some((point.x, point.y))
    }
}

#[cfg(not(windows))]
fn cursor_position() -> Option<(i32, i32)> {
    None
}

// ---------------------------------------------------------------------------
// Abrir la captura
// ---------------------------------------------------------------------------

/// Ruta estable donde el aviso materializa la miniatura de `id` cuando el PNG
/// original ya no está: `%TEMP%\capturador-aviso\captura-<id>.png`.
///
/// Es determinista para que `ui.rs` pueda comprobarla después de recibir
/// [`Action::Open`] sin consultar el estado del aviso, y sobrevive a la tarjeta
/// (el visor puede tardar en leer el archivo).
pub fn materialized_path(id: u64) -> PathBuf {
    std::env::temp_dir()
        .join(MATERIALIZED_DIR)
        .join(format!("captura-{id}.png"))
}

/// Abre `path` con `open` solo si el archivo existe.
///
/// La costura `open` permite probar la decisión (existe / falta / error) sin
/// lanzar ningún visor real; en producción es [`open_in_default_app`], que en
/// Windows es `ShellExecuteW` con el verbo «open».
pub fn open_capture_with(
    path: &Path,
    open: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), OpenError> {
    if !path.is_file() {
        return Err(OpenError::Missing);
    }
    open(path).map_err(OpenError::Failed)
}

/// Abre `path` con el visor por defecto del sistema.
#[cfg(windows)]
pub fn open_in_default_app(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `wide` termina en NUL y vive hasta el final de la llamada; el
    // verbo es estático y la ventana propietaria es nula (sin padre). Solo se
    // pide al shell abrir el archivo con su aplicación asociada: no escribe
    // nada ni toca el registro.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            windows_sys::w!("open"),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result > 32 {
        Ok(())
    } else {
        Err(format!(
            "Windows no pudo abrir el archivo (código {result})"
        ))
    }
}

/// Abre `path` con el visor por defecto del sistema.
#[cfg(not(windows))]
pub fn open_in_default_app(_path: &Path) -> Result<(), String> {
    Err("abrir archivos solo está soportado en Windows".into())
}

// ---------------------------------------------------------------------------
// Opciones de ventana (públicas para ui.rs)
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Poll
// ---------------------------------------------------------------------------

/// Hook `poll` de Rune: avanza con el reloj real (segundos desde el arranque),
/// consulta el puntero, programa el próximo `wake_after` y esconde la ventana
/// cuando la pila queda vacía.
///
/// Con el puntero encima se despierta cada [`HOVER_POLL_MS`] para detectar la
/// salida; durante el desvanecido, cada [`FADE_FRAME_MS`]; el resto del tiempo,
/// solo al vencer el plazo. Sin tarjetas no hay ninguna alarma pendiente.
pub fn poll(s: &mut ToastStack, seconds: f64, tx: &mut Tx) -> bool {
    let clock_ms = if seconds.is_finite() && seconds > 0.0 {
        (seconds * 1000.0) as u64
    } else {
        0
    };
    let delta = s
        .last_poll_ms
        .map_or(0, |last| clock_ms.saturating_sub(last));
    if s.last_poll_ms.is_none_or(|last| clock_ms > last) {
        s.last_poll_ms = Some(clock_ms);
    }

    let inside = s.pointer_inside();
    let paused = inside || s.dragging;
    let changed = s.tick(delta, paused);

    if s.cards.is_empty() {
        s.hide_window();
        // Sin tarjetas no queda alarma: no habrá polls que sigan el reloj, y
        // el ocio hasta el próximo aviso no debe aplicarse de golpe.
        s.last_poll_ms = None;
        return changed;
    }

    if s.window_visible {
        if let Some(window) = s.window.clone() {
            s.refresh_size(&window);
        }
    }

    if inside {
        tx.wake_after(Duration::from_millis(HOVER_POLL_MS));
    } else if s.has_fading() {
        tx.wake_after(Duration::from_millis(FADE_FRAME_MS));
    } else if let Some(remaining) = s.next_deadline() {
        tx.wake_after(Duration::from_millis(remaining));
    }
    changed
}

// ---------------------------------------------------------------------------
// Puntero (Win32, solo lectura)
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn pointer_over_window(window: &WindowHandle) -> bool {
    use windows_sys::Win32::{
        Foundation::{HWND, POINT, RECT},
        UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect, IsWindowVisible},
    };

    let Ok(inside) = window.with_raw_handle(|raw| {
        let rune::raw_window_handle::RawWindowHandle::Win32(win32) = raw.as_raw() else {
            return false;
        };
        let hwnd = win32.hwnd.get() as HWND;
        // SAFETY: consultas de solo lectura sobre una ventana viva de este
        // hilo; `GetCursorPos` lee el cursor del sistema sin pedir foco.
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return false;
            }
            let mut point = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut point) == 0 {
                return false;
            }
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return false;
            }
            point.x >= rect.left
                && point.x < rect.right
                && point.y >= rect.top
                && point.y < rect.bottom
        }
    }) else {
        return false;
    };
    inside
}

#[cfg(not(windows))]
fn pointer_over_window(_window: &WindowHandle) -> bool {
    false
}
// ---------------------------------------------------------------------------
// Vista
// ---------------------------------------------------------------------------

/// Relleno de vidrio de una tarjeta de captura: translúcido y claro, nunca un
/// slab opaco. En oscuro es un humo claro sobre el escritorio; en claro, un
/// blanco cálido. La miniatura tapa el centro: este vidrio es el aire que la
/// rodea (la tarjeta no dibuja contorno).
fn glass_fill(p: &crate::panel_theme::Palette) -> Color {
    use crate::panel_theme::{alpha, mix};
    if p.dark {
        alpha(mix(p.surface, p.text, 0.16), 100)
    } else {
        alpha(mix(p.surface, p.text, 0.05), 120)
    }
}

/// Relleno de una tarjeta de texto: el vidrio del tema con más cuerpo para que
/// el texto se lea sobre cualquier escritorio, todavía translúcido y con su
/// contorno. La legibilidad manda en un aviso de una línea.
fn message_fill(p: &crate::panel_theme::Palette) -> Color {
    crate::panel_theme::alpha(p.window_opaque, if p.dark { 225 } else { 232 })
}

/// Grosor del contorno de la tarjeta de texto, en puntos.
///
/// Token único para afinarlo: la tarjeta de captura ya no dibuja borde, así
/// que solo lo usa la de texto. Antes era `1.0` y luego `0.75`; `0.5` es el
/// mínimo que conserva el contorno visible con contraste en claro y en oscuro
/// sin el aspecto de marco grueso que reportó el usuario.
const GLASS_RIM_PT: f32 = 0.5;

/// Borde superior de la tarjeta de texto: luminoso en oscuro, un gris fino
/// en claro.
fn glass_rim_top(p: &crate::panel_theme::Palette) -> Color {
    use crate::panel_theme::{alpha, mix};
    if p.dark {
        alpha(mix(p.border_strong, Color::WHITE, 0.35), 170)
    } else {
        alpha(p.border_strong, 150)
    }
}

/// Borde inferior de la tarjeta de texto: más apagado que el superior.
fn glass_rim_bottom(p: &crate::panel_theme::Palette) -> Color {
    crate::panel_theme::alpha(p.border, if p.dark { 100 } else { 130 })
}

/// Brillo superior del vidrio, en degradado hasta transparente.
fn glass_sheen(p: &crate::panel_theme::Palette) -> Color {
    crate::panel_theme::alpha(Color::WHITE, if p.dark { 26 } else { 60 })
}

/// Sombra suave de cada tarjeta (la pila no comparte ninguna).
fn card_shadow(p: &crate::panel_theme::Palette) -> Color {
    if p.dark {
        crate::panel_theme::alpha(p.shadow, 150)
    } else {
        p.shadow
    }
}

/// Tarjeta de captura: la miniatura con su aspecto sobre vidrio. Sin textos
/// ni filas de la aplicación: el aviso es un vistazo, no un panel, y la
/// tarjeta no lleva controles visibles. El vidrio conserva brillo, sombra y
/// esquinas, pero no dibuja contorno.
///
/// La tarjeta entera es el gesto: doble pulsación abre el PNG y arrastrarla lo
/// exporta como archivo. La etiqueta accesible nombra el archivo (dato real) y
/// las dos interacciones; la ayuda es el tooltip corto.
fn capture_card_view(
    s: &ToastStack,
    p: &crate::panel_theme::Palette,
    id: u64,
    path: &Path,
    dimensions: (u32, u32),
    index: usize,
) -> El {
    let metrics = crate::panel_theme::Metrics::new(1.0);
    let (thumb_width, thumb_height) = ToastStack::thumb_size_pt(dimensions, s.max_thumb_pt);
    let (card_width, card_height) = s.card_size_pt(index).unwrap_or((thumb_width, thumb_height));
    let glass = glass_fill(p);
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let label = crate::i18n::trf(s.language, "toast.capture.label", &[("name", &name)]);
    let help = crate::i18n::tr(s.language, "toast.capture.help");

    let mut thumb = el()
        .key(format!("toast-thumb-{id}"))
        .size(thumb_width, thumb_height)
        .radius(metrics.radius_md())
        // El mismo vidrio que la tarjeta: si la imagen deja un borde de un
        // píxel por redondeo, no aparece una línea blanca alrededor.
        .fill(glass)
        .clip_rounded(metrics.radius_md())
        .border(0.5, crate::panel_theme::alpha(p.border, 120));
    match s.thumbnail(id) {
        Some(image) => {
            thumb = thumb.pixels_fit(image.pixels(), rune::SurfaceFit::Fit);
        }
        None => {
            thumb = thumb
                .center()
                .child(icon(&crate::icons::WARNING, 18.0).color(p.text_tertiary));
        }
    }

    el().key(format!("toast-card-{id}"))
        .size(card_width, card_height)
        .padding(CARD_PADDING_PT)
        .center()
        .radius(CAPTURE_CARD_RADIUS_PT)
        .fill(glass)
        .gradient(glass_sheen(p), Color::TRANSPARENT)
        .shadow(2.0, 8.0, card_shadow(p))
        .layer_opacity(s.opacity(id))
        .role("group")
        .label(label)
        .help(help)
        .cursor(Cursor::Pointer)
        // Doble pulsación: Rune la resuelve con el intervalo del sistema y la
        // misma tarjeta (4 pt), sin inventar un umbral propio. Antes de avisar
        // se materializa el PNG si la ruta original ya no existe.
        .on_double_press_tx(move |s: &mut ToastStack, _tx: &mut Tx| {
            s.prepare_open(id);
            s.act(Action::Open(id));
        })
        // Arrastre como archivo real (solo si el PNG existe): la sesión del
        // sistema saca el puntero de la ventana, así que se marca en curso
        // para pausar la expiración hasta `on_drag_end`.
        .drag_out(move |s: &ToastStack| s.drag_item(id))
        .on_drag_start(|s: &mut ToastStack, _tx: &mut Tx| s.dragging = true)
        .on_drag_end(|s: &mut ToastStack, _outcome: DragOutcome, _tx: &mut Tx| s.dragging = false)
        .child(thumb)
}

/// Tarjeta de texto (sesión iniciada/finalizada…): sin miniatura, con el mismo
/// vidrio y sombra que las capturas y su contorno fino propio.
fn message_card_view(
    s: &ToastStack,
    p: &crate::panel_theme::Palette,
    id: u64,
    message: &str,
    index: usize,
) -> El {
    let metrics = crate::panel_theme::Metrics::new(1.0);
    let (card_width, card_height) = s
        .card_size_pt(index)
        .unwrap_or((MESSAGE_CARD_WIDTH_PT, MESSAGE_CARD_HEIGHT_PT));
    el().key(format!("toast-card-{id}"))
        .size(card_width, card_height)
        .padding(14.0)
        .center()
        .radius(metrics.radius_lg())
        .fill(message_fill(p))
        .gradient(glass_sheen(p), Color::TRANSPARENT)
        .border_gradient(GLASS_RIM_PT, glass_rim_top(p), glass_rim_bottom(p))
        .shadow(2.0, 8.0, card_shadow(p))
        .layer_opacity(s.opacity(id))
        .role("status")
        .label(message.to_owned())
        .child(
            text(message)
                .key(format!("toast-text-{id}"))
                .font(TextStyle::new(13.0, 500.0))
                .color(p.text)
                .wrap(),
        )
}

/// Tarjeta `card`: captura o texto.
fn card_view(s: &ToastStack, p: &crate::panel_theme::Palette, card: &Card, index: usize) -> El {
    match &card.content {
        CardContent::Capture { path, dimensions } => {
            capture_card_view(s, p, card.id, path, *dimensions, index)
        }
        CardContent::Message { text } => message_card_view(s, p, card.id, text, index),
    }
}

/// Vista pública del aviso. Dibuja la pila en orden de llegada, alineada a la
/// derecha y pegada al borde inferior: la más nueva queda abajo.
///
/// La raíz **no pinta fondo**: la ventana es translúcida y el hueco entre
/// tarjetas enseña el escritorio. Si esta raíz volviera a rellenarse con
/// `window_opaque`, la pila recuperaría el bloque común detrás de todas.
pub fn view(s: &ToastStack, cx: &mut Cx<ToastStack>) -> El {
    let palette = crate::panel_theme::palette(s.is_dark(cx.system_dark()));
    let mut list = col()
        .key("toast-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(CARD_GAP_PT)
        .items_end()
        .justify_end()
        .scroll(ScrollSpec::default());
    for (index, card) in s.cards.iter().enumerate() {
        list = list.child(card_view(s, &palette, card, index));
    }
    col()
        .key("toast-root")
        .w_full()
        .h_full()
        // Sin `.window_drag()`: el aviso es pasivo y se re-ancla abajo-derecha
        // al mostrarse o cambiar de tamaño. Arrastrarlo lo dejaría donde se
        // suelte, incluso fuera de pantalla.
        .child(list)
}

// ---------------------------------------------------------------------------
// Spec headless (`CAPTURADOR_SHOT=toast`)
// ---------------------------------------------------------------------------

fn scene_demo(s: &mut ToastStack, count: u32, light: bool, session: bool) {
    s.set_session(false);
    s.set_theme(if light { Theme::Light } else { Theme::Dark });
    s.set_scale(2.0);
    // Fuera de sesión solo hay una tarjeta: una escena de varias es una pila de
    // sesión (que es el único modo en que el producto apila).
    let stack_session = session || count > 1;
    // Subcarpeta propia: las pruebas de otros módulos escriben en la raíz de
    // fixture_directory() y sample_png trunca el archivo.
    let directory = crate::screenshots::fixture_directory().join("aviso");
    for index in 1..=count {
        if let Ok(path) = crate::screenshots::sample_png(&directory, index) {
            let created = SystemTime::now()
                .checked_sub(Duration::from_secs(u64::from(index) * 4))
                .unwrap_or(SystemTime::now());
            s.push(u64::from(index), path, created, (640, 400), stack_session);
        }
    }
    if session {
        s.set_session(true);
    }
}

fn scene_uno(s: &mut ToastStack) {
    scene_demo(s, 1, false, false);
}

fn scene_tres(s: &mut ToastStack) {
    scene_demo(s, 3, false, false);
}

fn scene_claro(s: &mut ToastStack) {
    scene_demo(s, 1, true, false);
}

fn scene_claro_tres(s: &mut ToastStack) {
    scene_demo(s, 3, true, false);
}

fn scene_sesion(s: &mut ToastStack) {
    scene_demo(s, 3, false, true);
}

fn scene_sesion_claro(s: &mut ToastStack) {
    scene_demo(s, 3, true, true);
}

fn scene_texto_sesion(s: &mut ToastStack) {
    // El mismo modelo que deja `toggle_session`: sesión activa y un aviso de
    // texto efímero («Sesión iniciada»), sin mezclarse con miniaturas.
    s.set_session(true);
    s.set_theme(Theme::Dark);
    s.set_scale(2.0);
    s.push_message("Sesión iniciada");
}

fn demo_setup(s: &mut ToastStack, waker: Waker) {
    s.connect_waker(waker);
}

/// Spec para `--snap`/`--scene`: datos sintéticos en `%TEMP%`, sin ventana
/// nativa y sin tocar preferencias.
pub fn spec() -> rune::AppSpec<ToastStack> {
    rune::AppSpec {
        scenes: &[
            ("uno", scene_uno),
            ("tres", scene_tres),
            ("claro", scene_claro),
            ("claro-tres", scene_claro_tres),
            ("sesion", scene_sesion),
            ("sesion-claro", scene_sesion_claro),
            ("texto-sesion", scene_texto_sesion),
        ],
        setup: Some(demo_setup),
        poll: Some(poll),
        ..rune::AppSpec::new(
            "Capturador · Aviso",
            (MAX_CARD_WIDTH_PT, MAX_CARD_HEIGHT_PT),
            ToastStack::default,
            view,
        )
    }
}
// ---------------------------------------------------------------------------
// Pruebas
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Fixture propio de esta prueba: directorio por proceso y una escritura por
    /// índice. Varias pruebas corren en paralelo y sample_png trunca el archivo;
    /// compartir fixture_directory() haría que una decodificara el PNG a medio
    /// escribir («format could not be determined»).
    fn png(index: u32) -> PathBuf {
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

    fn stack() -> ToastStack {
        ToastStack::default()
    }

    fn push(stack: &mut ToastStack, id: u64, session: bool) {
        push_sized(stack, id, LANDSCAPE, session);
    }

    fn push_sized(stack: &mut ToastStack, id: u64, dimensions: (u32, u32), session: bool) {
        stack.push(id, png(id as u32), SystemTime::now(), dimensions, session);
    }

    /// Dimensiones apaisadas típicas (16:10) y verticales, para cubrir los dos
    /// ejes de la caja.
    const LANDSCAPE: (u32, u32) = (640, 400);
    const PORTRAIT: (u32, u32) = (400, 640);

    // --- Orden y geometría ------------------------------------------------

    #[test]
    fn appending_keeps_earlier_cards_and_heights_grow_at_the_bottom() {
        let mut s = stack();
        push(&mut s, 1, true);
        let first = s.card_rect(0).unwrap();
        push(&mut s, 2, true);
        push(&mut s, 3, true);

        assert_eq!(s.card_rect(0), Some(first));
        assert_eq!(s.card_rect(0).unwrap().1, 0.0, "la primera empieza arriba");
        let second = s.card_rect(1).unwrap();
        let third = s.card_rect(2).unwrap();
        assert!(second.1 > first.1 && third.1 > second.1);
        assert_eq!(s.ids(), vec![1, 2, 3]);
        assert_eq!(
            s.window_height_pt(),
            s.card_size_pt(0).unwrap().1 * 3.0 + CARD_GAP_PT * 2.0
        );
        assert_eq!(s.count(), 3);
    }

    #[test]
    fn dismissing_a_middle_card_reflows_and_lowers_the_window() {
        let mut s = stack();
        for id in 1..=3 {
            push(&mut s, id, true);
        }
        let (_, card_height) = s.card_size_pt(0).unwrap();
        let before = s.window_height_pt();
        assert!(s.dismiss(2));
        assert_eq!(s.ids(), vec![1, 3]);
        assert_eq!(
            s.card_rect(1).unwrap().1,
            s.card_rect(0).unwrap().1 + card_height + CARD_GAP_PT
        );
        assert_eq!(s.window_height_pt(), before - card_height - CARD_GAP_PT);
        assert!(!s.dismiss(99), "descartar dos veces no cambia nada");
    }

    /// La tarjeta se ciñe a la miniatura: ancho = miniatura + aire, alto según
    /// el aspecto de la captura (no un cuadrado fijo) y el ancho de la ventana
    /// es el de la tarjeta más ancha.
    #[test]
    fn the_card_hugs_the_thumbnail_and_follows_the_capture_aspect() {
        let mut s = stack();
        push_sized(&mut s, 1, LANDSCAPE, true);
        let (thumb_w, thumb_h) = ToastStack::thumb_size_pt(LANDSCAPE, s.max_thumb_pt());
        assert!(
            (thumb_w / thumb_h - 640.0 / 400.0).abs() < 0.01,
            "aspecto apaisado: {thumb_w}x{thumb_h}"
        );
        assert!(
            (thumb_w - THUMB_MAX_WIDTH_PT).abs() < 0.01
                || (thumb_h - THUMB_MAX_HEIGHT_PT).abs() < 0.01,
            "usa todo el lado que la caja permite: {thumb_w}x{thumb_h}"
        );
        let (card_w, card_h) = s.card_size_pt(0).unwrap();
        assert!((card_w - (thumb_w + CARD_PADDING_PT * 2.0)).abs() < 0.01);
        assert!((card_h - (thumb_h + CARD_PADDING_PT * 2.0)).abs() < 0.01);
        assert!(
            (s.window_width_pt() - card_w).abs() < 0.01,
            "sin hueco horizontal desperdiciado"
        );

        // Una captura vertical cambia el alto, no se fuerza a cuadrado.
        let mut portrait = stack();
        push_sized(&mut portrait, 2, PORTRAIT, true);
        let (portrait_w, portrait_h) = ToastStack::thumb_size_pt(PORTRAIT, portrait.max_thumb_pt());
        assert!(
            portrait_h > portrait_w,
            "vertical: {portrait_w}x{portrait_h}"
        );
        assert!((portrait_h - THUMB_MAX_HEIGHT_PT).abs() < 0.01);
        assert!(
            (portrait_w / portrait_h - 400.0 / 640.0).abs() < 0.01,
            "aspecto vertical"
        );

        // Dimensiones inválidas no rompen: cae a un aspecto sano.
        let (safe_w, safe_h) =
            ToastStack::thumb_size_pt((0, 0), (THUMB_MAX_WIDTH_PT, THUMB_MAX_HEIGHT_PT));
        assert!(safe_w >= 1.0 && safe_h >= 1.0);
        let (nan_w, nan_h) =
            ToastStack::thumb_size_pt((u32::MAX, u32::MAX), (f32::NAN, f32::INFINITY));
        assert!(nan_w.is_finite() && nan_h.is_finite());
    }

    #[test]
    fn heights_have_no_overlaps_or_gaps_at_common_scales() {
        for scale in [1.0_f32, 1.5, 1.75] {
            let dpi = (96.0 * scale).round() as u32;
            for n in 1..=MAX_VISIBLE {
                let mut s = stack();
                for id in 1..=n as u64 {
                    // Alterna aspectos: cada tarjeta tiene su alto.
                    let dimensions = if id % 2 == 0 { PORTRAIT } else { LANDSCAPE };
                    push_sized(&mut s, id, dimensions, true);
                }
                let (width_px, height_px) =
                    crate::platform::client_pixels(s.window_width_pt(), s.window_height_pt(), dpi);
                let mut previous_bottom = None;
                for index in 0..n {
                    // Bordes redondeados por separado (card_pixel_rect), no
                    // tamaños: `client_pixels` convertiría el desplazamiento 0
                    // en 1 px y la tarjeta parecería sobresalir.
                    let (x_px, y_px, w_px, h_px) = s.card_pixel_rect(index, dpi).expect("rect");
                    assert!(x_px >= 0 && x_px + w_px <= width_px, "ancho n={n}");
                    if let Some(bottom) = previous_bottom {
                        // Cada borde se redondea por separado: el hueco esperado es
                        // CARD_GAP_PT con tolerancia de 1 px.
                        let gap_px = crate::platform::client_pixels(0.0, CARD_GAP_PT, dpi).1;
                        assert!(y_px >= bottom, "solape n={n} scale={scale}");
                        assert!(
                            (y_px - bottom - gap_px).abs() <= 1,
                            "hueco n={n} scale={scale}: {} px, esperado {gap_px}",
                            y_px - bottom
                        );
                    }
                    previous_bottom = Some(y_px + h_px);
                }
                // WIN-01: la ventana mide exactamente la pila, sin aire exterior.
                assert_eq!(
                    height_px,
                    previous_bottom.unwrap(),
                    "alto n={n} scale={scale}"
                );
            }
        }
    }

    /// El hueco entre tarjetas apiladas es real y el alto total lo incluye, con
    /// alturas variables por aspecto (no un alto uniforme). Falla si el hueco
    /// es cero.
    #[test]
    fn stacked_cards_keep_a_visible_gap_and_the_total_height_includes_it() {
        let aspects: [(u32, u32); 4] = [(800, 200), (400, 400), (640, 400), (400, 640)];
        let mut s = stack();
        for (index, dimensions) in aspects.iter().enumerate() {
            push_sized(&mut s, index as u64 + 1, *dimensions, true);
        }
        let heights: Vec<f32> = (0..aspects.len())
            .filter_map(|index| s.card_size_pt(index))
            .map(|(_, height)| height)
            .collect();
        assert_eq!(heights.len(), aspects.len());
        assert!(
            heights
                .windows(2)
                .any(|pair| (pair[0] - pair[1]).abs() > 0.01),
            "la prueba necesita alturas variables: {heights:?}"
        );
        let total = heights.iter().sum::<f32>() + CARD_GAP_PT * (heights.len() - 1) as f32;
        assert!(
            (s.window_height_pt() - total).abs() < 0.01,
            "alto total {} != suma {} + huecos",
            s.window_height_pt(),
            heights.iter().sum::<f32>()
        );
        for index in 1..aspects.len() {
            let (_, previous_y, _, previous_height) = s.card_rect(index - 1).unwrap();
            let (_, y, _, _) = s.card_rect(index).unwrap();
            let gap = y - (previous_y + previous_height);
            assert!(gap > 0.0, "hueco cero antes de la tarjeta {index}");
            assert!(
                (gap - CARD_GAP_PT).abs() < 0.01,
                "hueco inconsistente {gap} != {CARD_GAP_PT}"
            );
        }

        // El layout real dibuja el mismo hueco y la pila entera llena la
        // ventana: si el alto total no contara los huecos, la de arriba se
        // saldría por el borde superior.
        let size = (s.window_width_pt(), s.window_height_pt());
        let runtime = render(s, size, true);
        let first = element(&runtime, "toast-card-1");
        assert!(
            first.rect[1].abs() < 0.01,
            "la pila no empieza arriba: {:?}",
            first.rect
        );
        let mut previous_bottom = first.rect[1] + first.rect[3];
        for id in 2..=aspects.len() as u64 {
            let card = element(&runtime, &format!("toast-card-{id}"));
            let gap = card.rect[1] - previous_bottom;
            assert!(
                gap > 0.0,
                "sin hueco dibujado antes de la tarjeta {id}: {gap}"
            );
            assert!(
                (gap - CARD_GAP_PT).abs() < 0.5,
                "hueco dibujado inconsistente antes de {id}: {gap}"
            );
            previous_bottom = card.rect[1] + card.rect[3];
        }
        assert!(
            (previous_bottom - size.1).abs() < 0.5,
            "la pila no llena la ventana: {previous_bottom} != {}",
            size.1
        );
    }

    #[test]
    fn height_is_capped_at_max_visible_and_card_rect_beyond_is_none() {
        let mut s = stack();
        for id in 1..=MAX_VISIBLE as u64 + 3 {
            push(&mut s, id, true);
        }
        assert_eq!(s.count(), MAX_VISIBLE);
        assert!(s.card_rect(MAX_VISIBLE).is_none());
        assert_eq!(ToastStack::default().window_height_pt(), 0.0);
    }

    /// Política del borde: al llegar al tope se descarta la más antigua; la
    /// pila llena sigue cabiendo en pantalla y ninguna tarjeta se sale.
    #[test]
    fn the_stack_keeps_the_newest_cards_and_never_leaves_the_screen() {
        let mut s = stack();
        for id in 1..=8 {
            push(&mut s, id, true);
            assert!(s.count() <= MAX_VISIBLE);
        }
        assert_eq!(s.ids(), vec![5, 6, 7, 8], "se descarta la más antigua");
        assert!(s.window_height_pt() > 0.0);
        let mut previous_bottom = 0.0;
        for index in 0..MAX_VISIBLE {
            let (_, y, _, h) = s.card_rect(index).expect("fila visible");
            assert!(y >= previous_bottom, "solape en la fila {index}");
            assert!(
                y + h <= s.window_height_pt(),
                "la fila {index} se sale de la ventana"
            );
            previous_bottom = y + h;
        }
    }

    // --- Temporizador -----------------------------------------------------

    #[test]
    fn a_lone_capture_fades_at_4500_and_is_gone_at_4720() {
        let mut s = stack();
        push(&mut s, 1, false);
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));

        assert!(!s.tick(AUTO_DISMISS_MS - 1, false));
        assert_eq!(s.count(), 1);
        assert!(!s.is_fading(1));
        assert_eq!(s.opacity(1), 1.0);

        assert!(s.tick(1, false), "a 4500 empieza el desvanecido");
        assert!(s.is_fading(1));
        assert!((s.opacity(1) - 1.0).abs() < 1e-6);

        assert!(
            s.tick(FADE_MS / 2, false),
            "el desvanecido se declara como cambio para que se repinte"
        );
        assert!((s.opacity(1) - 0.5).abs() < 0.01, "{}", s.opacity(1));

        assert!(s.tick(FADE_MS / 2 - 1, false), "sigue desvaneciéndose");
        assert_eq!(s.count(), 1, "a 4719 aún está");
        assert!(s.tick(1, false), "a 4720 se retira");
        assert_eq!(s.count(), 0);
        assert!(s.is_empty());
        assert_eq!(s.window_height_pt(), 0.0);
    }

    /// FULL-13-01: tras un ocio largo sin alarmas pendientes (pila vacía) el
    /// poll no vuelca todo el hueco en el reloj; un aviso nuevo conserva sus
    /// 4,5 s y el reloj sigue avanzando con el poll siguiente.
    #[test]
    fn a_push_after_a_long_idle_gap_keeps_its_full_deadline() {
        let mut s = stack();
        let mut tx = Tx::default();
        push(&mut s, 1, false);
        assert!(
            !poll(&mut s, 1.0, &mut tx),
            "el primer poll solo fija la base"
        );
        assert!(
            poll(&mut s, 8.0, &mut tx),
            "a los 7 s la tarjeta ya se desvaneció y se retiró"
        );
        assert!(s.is_empty());

        // La pila vacía no programa ningún `wake_after`: pasan 10 minutos sin
        // polls y el siguiente llega justo después de empujar un aviso nuevo.
        push(&mut s, 2, false);
        poll(&mut s, 601.0, &mut tx);
        assert!(
            s.contains(2),
            "el aviso nuevo no puede expirar por el ocio anterior"
        );
        assert_eq!(
            s.next_deadline(),
            Some(AUTO_DISMISS_MS),
            "conserva sus 4,5 s enteros"
        );

        poll(&mut s, 601.5, &mut tx);
        assert_eq!(
            s.next_deadline(),
            Some(AUTO_DISMISS_MS - 500),
            "el reloj vuelve a avanzar con el poll siguiente"
        );
    }

    /// FULL-13-01 (segunda pata): descartar la última tarjeta no programa un
    /// poll inmediato, así que `last_poll_ms` sigue apuntando al pasado. Si un
    /// aviso nuevo llega antes del siguiente poll, esa base vieja no puede
    /// aplicarse de golpe a su plazo.
    #[test]
    fn a_push_after_dismissing_the_last_card_does_not_inherit_the_old_clock() {
        let mut s = stack();
        let mut tx = Tx::default();
        push(&mut s, 1, false);
        assert!(!poll(&mut s, 1.0, &mut tx), "el primer poll fija la base");
        assert!(s.dismiss(1));
        // Sin poll entre el descarte y la captura: la base aún es 1 s.
        push(&mut s, 2, false);
        poll(&mut s, 601.0, &mut tx);
        assert_eq!(s.now_ms(), 0, "el ocio no se aplica al reloj simulado");
        assert!(
            s.contains(2),
            "el aviso nuevo no puede expirar por el reloj viejo"
        );
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));
    }

    /// FULL-13-03: cada poll que avanza el desvanecido declara cambio para que
    /// Rune repinte la opacidad intermedia (el `wake_after` solo despierta).
    #[test]
    fn every_fade_frame_reports_a_change() {
        let mut s = stack();
        let mut tx = Tx::default();
        push(&mut s, 1, false);
        poll(&mut s, 1.0, &mut tx);
        assert!(poll(&mut s, 5.5, &mut tx), "a 4,5 s empieza el desvanecido");
        assert!(
            poll(&mut s, 5.516, &mut tx),
            "16 ms después la opacidad bajó y hay que repintar"
        );
        assert!((s.opacity(1) - (1.0 - 16.0 / FADE_MS as f32)).abs() < 0.01);
    }

    #[test]
    fn hovering_pauses_the_clock_and_resumes_the_remaining_time() {
        let mut s = stack();
        push(&mut s, 1, false);
        s.tick(3_000, false);
        assert_eq!(s.next_deadline(), Some(1_500));

        s.tick(60_000, true);
        assert_eq!(s.now_ms(), 3_000, "con el puntero encima no avanza");
        assert_eq!(s.next_deadline(), Some(1_500));

        s.tick(1_499, false);
        assert!(!s.is_fading(1));
        s.tick(1, false);
        assert!(s.is_fading(1), "reanuda el restante exacto");
    }

    #[test]
    fn an_action_restarts_the_timer_of_its_card() {
        let mut s = stack();
        push(&mut s, 1, false);
        s.tick(4_400, false);
        assert_eq!(s.next_deadline(), Some(100));
        s.act(Action::Copy(1));
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));
        assert!(!s.is_fading(1));
    }

    /// Usar una tarjeta también reinicia su plazo en sesión (antes se ignoraba).
    #[test]
    fn an_action_restarts_the_timer_in_session_too() {
        let mut s = stack();
        push(&mut s, 1, true);
        s.tick(4_400, false);
        assert_eq!(s.next_deadline(), Some(100));
        s.act(Action::Copy(1));
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));
    }

    /// En sesión cada tarjeta caduca a los 4,5 s, no antes, igual que suelta.
    #[test]
    fn session_cards_expire_at_4500_and_not_before() {
        let mut s = stack();
        for id in 1..=3 {
            push(&mut s, id, true);
        }
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));

        assert!(!s.tick(AUTO_DISMISS_MS - 1, false));
        assert_eq!(s.count(), 3, "a 4499 ms ninguna se ha ido");
        assert!((1..=3).all(|id| !s.is_fading(id)));

        assert!(s.tick(1, false), "a 4500 ms empiezan los desvanecidos");
        assert!((1..=3).all(|id| s.is_fading(id)));

        assert!(s.tick(FADE_MS, false));
        assert!(s.is_empty(), "a 4720 ms se van todas");
    }

    /// El plazo es de cada tarjeta: la que llega después expira después y la
    /// retirada de la primera no toca el plazo de la segunda.
    #[test]
    fn session_cards_expire_individually() {
        let mut s = stack();
        push(&mut s, 1, true);
        s.tick(1_000, false);
        push(&mut s, 2, true);

        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS - 1_000));
        s.tick(AUTO_DISMISS_MS - 1_000, false); // now = 4500
        assert!(s.is_fading(1));
        assert!(!s.is_fading(2), "la segunda aún tiene 1000 ms");
        assert_eq!(
            s.next_deadline(),
            Some(FADE_MS),
            "el siguiente cambio es terminar el desvanecido de la 1"
        );

        s.tick(FADE_MS, false); // now = 4720
        assert!(
            !s.contains(1),
            "la primera se retira al acabar su desvanecido"
        );
        assert_eq!(s.next_deadline(), Some(1_000 - FADE_MS));

        s.tick(1_000 - FADE_MS, false); // now = 5500
        assert!(s.is_fading(2));
    }

    /// Pasar a sesión con una tarjeta visible no la fija: su plazo sigue.
    #[test]
    fn switching_to_session_keeps_the_visible_deadline_running() {
        let mut s = stack();
        push(&mut s, 1, false);
        s.tick(1_000, false);
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS - 1_000));
        s.set_session(true);
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS - 1_000));
        s.tick(AUTO_DISMISS_MS - 1_000, false);
        assert!(s.is_fading(1), "en sesión también se desvanece");
    }

    /// Fuera de sesión no se apila: cada captura suelta reemplaza a la anterior
    /// y reinicia su plazo de 4,5 s desde la última.
    #[test]
    fn loose_captures_replace_the_previous_card_and_restart_the_deadline() {
        let mut s = stack();
        for id in 1..=5 {
            push(&mut s, id, false);
            assert_eq!(s.ids(), vec![id], "una sola tarjeta suelta");
            assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));
        }
        s.tick(4_000, false);
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS - 4_000));
        push(&mut s, 6, false);
        assert_eq!(s.ids(), vec![6], "la nueva sustituye a la anterior");
        assert_eq!(
            s.next_deadline(),
            Some(AUTO_DISMISS_MS),
            "el plazo se reinicia desde la última"
        );
    }

    /// En sesión sí se apila, hasta [`MAX_VISIBLE`] (cae la más antigua).
    #[test]
    fn session_captures_stack_up_to_max_visible() {
        let mut s = stack();
        for id in 1..=6 {
            push(&mut s, id, true);
        }
        assert!(s.in_session());
        assert_eq!(s.ids(), vec![3, 4, 5, 6]);
        assert_eq!(s.count(), MAX_VISIBLE);
        assert_eq!(
            s.next_deadline(),
            Some(AUTO_DISMISS_MS),
            "toda tarjeta conserva su plazo"
        );
    }

    /// El aviso de texto es una tarjeta sola, siempre efímera (también en
    /// sesión) y nunca se apila: el siguiente lo sustituye.
    #[test]
    fn message_cards_are_exclusive_and_always_transient_even_in_session() {
        let mut s = stack();
        s.set_session(true);
        let first = s.push_message("Sesión iniciada");
        assert_eq!(s.count(), 1);
        assert_eq!(s.message_text(first), Some("Sesión iniciada"));
        assert!(s.is_message(first));
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));
        // Pasar a sesión no le quita el plazo a la tarjeta de texto.
        s.set_session(true);
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));
        // Otra la sustituye: nunca hay dos.
        let second = s.push_message("Sesión finalizada");
        assert_eq!(s.ids(), vec![second]);
        assert!(!s.contains(first));
        // Se desvanece y se retira sola.
        s.tick(AUTO_DISMISS_MS, false);
        assert!(s.is_fading(second));
        s.tick(FADE_MS, false);
        assert!(s.is_empty());
        assert!(s.in_session(), "la sesión sigue activa sin tarjetas");
    }

    /// Una captura retira el aviso de texto: nunca se mezclan miniaturas y
    /// texto en la misma pila.
    #[test]
    fn a_capture_replaces_a_message_card() {
        let mut s = stack();
        s.set_session(true);
        let message = s.push_message("Sesión iniciada");
        s.push(7, png(7), SystemTime::now(), LANDSCAPE, true);
        assert_eq!(s.ids(), vec![7]);
        assert!(!s.contains(message));
        assert!(!s.is_message(7));
        assert_eq!(
            s.next_deadline(),
            Some(AUTO_DISMISS_MS),
            "la captura de sesión también caduca"
        );
    }

    /// La regla de `push`: apila si la pila ya está en sesión o si la captura
    /// entrante es de sesión; si no, deja solo la nueva.
    #[test]
    fn push_stacks_when_the_stack_or_the_capture_is_in_session() {
        // Pila en sesión + captura suelta: se apila; ambas caducan.
        let mut s = stack();
        push(&mut s, 1, true);
        push(&mut s, 2, false);
        assert_eq!(s.ids(), vec![1, 2]);
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));

        // Pila suelta + captura de sesión: se apila; ambas caducan.
        let mut s = stack();
        push(&mut s, 1, false);
        push(&mut s, 2, true);
        assert_eq!(s.ids(), vec![1, 2]);
        assert!(s.in_session());
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));

        // Ambas sueltas: reemplazo, nunca dos tarjetas.
        let mut s = stack();
        push(&mut s, 1, false);
        push(&mut s, 2, false);
        assert_eq!(s.ids(), vec![2]);
    }

    /// Una captura deja una tarjeta; N de sesión dejan una pila de N de arriba
    /// a abajo, con tope [`MAX_VISIBLE`] que descarta la más antigua.
    #[test]
    fn one_capture_is_one_card_and_n_captures_stack_top_to_bottom() {
        let mut s = stack();
        push(&mut s, 1, false);
        assert_eq!(s.ids(), vec![1]);
        assert_eq!(s.window_height_pt(), s.card_size_pt(0).unwrap().1);

        for id in 2..=6 {
            push(&mut s, id, true);
        }
        assert_eq!(s.ids(), vec![3, 4, 5, 6], "máximo 4: cae la más antigua");
        assert_eq!(s.count(), MAX_VISIBLE);
        let positions = s.card_positions();
        assert_eq!(positions.len(), MAX_VISIBLE);
        for pair in positions.windows(2) {
            assert!(
                pair[1].1 > pair[0].1,
                "las tarjetas se apilan de arriba abajo"
            );
        }
    }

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

    // --- Ventana ----------------------------------------------------------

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

    /// WIN-01: el cliente es exactamente la pila: una captura 640×400 mide
    /// 358×226 (miniatura 352×220 + 6 de aire) y tres 358×694.
    #[test]
    fn one_card_is_358_by_226_and_three_cards_are_358_by_694() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        let mut one = stack();
        push_sized(&mut one, 1, LANDSCAPE, true);
        let (width, height) = one.card_size_pt(0).unwrap();
        assert!(
            near(width, 358.0) && near(height, 226.0),
            "{width}×{height}"
        );
        let (x, y, w, h) = one.card_rect(0).unwrap();
        assert!(near(x, 0.0) && near(y, 0.0) && near(w, width) && near(h, height));
        assert!(near(one.window_height_pt(), 226.0));

        let mut three = stack();
        for id in 1..=3 {
            push_sized(&mut three, id, LANDSCAPE, true);
        }
        assert!(near(
            three.window_height_pt(),
            226.0 * 3.0 + CARD_GAP_PT * 2.0
        ));
        assert!(near(three.card_rect(1).unwrap().1, 234.0));
        assert!(near(three.card_rect(2).unwrap().1, 468.0));
    }

    /// Cliente == superficie: la raíz llena el viewport exacto, sin relleno
    /// exterior, y la tarjeta ocupa la pila entera cuando es la única.
    #[test]
    fn client_equals_surface_at_every_scale() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        for scale in [1.0_f32, 1.5, 1.75] {
            let mut with_card = stack();
            push_sized(&mut with_card, 1, LANDSCAPE, true);
            let size = (with_card.window_width_pt(), with_card.window_height_pt());
            let mut card_runtime = rune::Runtime::new(
                with_card,
                view,
                size,
                rune::Env {
                    system_dark: true,
                    scale,
                },
            );
            card_runtime.frame(0.0);
            let elements = card_runtime.elements();
            let root_index = elements
                .iter()
                .position(|e| e.key.as_deref() == Some("toast-root"))
                .expect("sin elemento toast-root");
            let root_rect = elements[root_index].rect;
            assert!(
                near(root_rect[0], 0.0)
                    && near(root_rect[1], 0.0)
                    && near(root_rect[2], size.0)
                    && near(root_rect[3], size.1),
                "la raíz no mide el cliente a escala {scale}: {root_rect:?}"
            );
            assert_eq!(elements[root_index].inset, [0.0; 4], "relleno exterior");
            let card = element(&card_runtime, "toast-card-1");
            assert!(
                near(card.rect[0], 0.0)
                    && near(card.rect[1], 0.0)
                    && near(card.rect[2], size.0)
                    && near(card.rect[3], size.1),
                "la única tarjeta ocupa la pila a escala {scale}: {:?}",
                card.rect
            );
            assert!(
                (card.layer_opacity - 1.0).abs() < 0.01,
                "sin desvanecido la tarjeta es opaca"
            );
        }
    }

    /// La pila se ancla abajo a la derecha del área de trabajo: márgenes
    /// pequeños y un ancho máximo sensato, sin invadir el HUD de arriba.
    #[test]
    fn placement_constants_anchor_to_the_bottom_right() {
        assert_eq!(RIGHT_MARGIN_PT, 16.0);
        assert_eq!(BOTTOM_MARGIN_PT, 16.0);
        assert_eq!(MAX_CARD_WIDTH_PT, 366.0);
        assert_eq!(MAX_CARD_HEIGHT_PT, 226.0);
        assert!(MIN_WINDOW_SIZE_PT.0 < MAX_CARD_WIDTH_PT);
        assert!(MIN_WINDOW_SIZE_PT.1 < MAX_CARD_HEIGHT_PT);
    }

    /// 1/3/N tarjetas: la esquina inferior derecha del área de trabajo queda
    /// fija (con hueco para la barra de tareas) y la pila crece hacia arriba.
    #[test]
    fn anchor_position_one_three_or_n_stays_bottom_right_and_grows_upwards() {
        // 1080p con barra de tareas de 40 px: área de trabajo 1920×1040.
        let work = ((0, 0), (1920, 1040));
        let scale = 1.0;
        let mut previous_top = i32::MAX;
        for count in 1..=MAX_VISIBLE {
            let mut s = stack();
            s.set_max_thumb_pt(ToastStack::budget_max_thumb((1920.0, 1040.0), count));
            for id in 1..=count as u64 {
                push_sized(&mut s, id, LANDSCAPE, true);
            }
            let size = logical_to_px((s.window_width_pt(), s.window_height_pt()), scale);
            let (x, y) = anchor_position(work, size, scale);
            assert_eq!(
                x + size.0,
                1920 - RIGHT_MARGIN_PT as i32,
                "borde derecho fijo con {count} tarjetas"
            );
            assert_eq!(
                y + size.1,
                1040 - BOTTOM_MARGIN_PT as i32,
                "borde inferior fijo con {count} tarjetas"
            );
            assert!(y >= 0, "no se sale por arriba con {count} tarjetas");
            assert!(
                y < previous_top,
                "al crecer sube el borde superior ({count})"
            );
            assert!(
                size.1 + BOTTOM_MARGIN_PT as i32 <= 1040,
                "la pila cabe en el área de trabajo"
            );
            previous_top = y;
        }
    }

    /// Monitores a la izquierda o arriba del principal: el origen negativo se
    /// conserva y la ventana no se sale.
    #[test]
    fn anchor_position_keeps_negative_origins_inside_the_work_area() {
        let work = ((-1920, -100), (1920, 1032));
        let size = (358, 226);
        let (x, y) = anchor_position(work, size, 1.0);
        assert_eq!(x, -1920 + 1920 - 358 - 16);
        assert_eq!(y, -100 + 1032 - 226 - 16);
        assert!(x >= work.0.0 && y >= work.0.1);
    }

    /// DPI 175 %: márgenes y tamaño se escalan; una ventana más grande que el
    /// área de trabajo se recorta al origen en vez de salirse.
    #[test]
    fn anchor_position_scales_with_dpi_and_clamps_oversized_windows() {
        let work = ((0, 0), (3840, 2080));
        let (x, y) = anchor_position(work, (641, 396), 1.75);
        assert_eq!(x, 3840 - 641 - 28);
        assert_eq!(y, 2080 - 396 - 28);
        let (x, y) = anchor_position(((0, 0), (100, 100)), (500, 500), 1.0);
        assert_eq!((x, y), (0, 0), "no se sale por arriba/izquierda");
    }

    /// El presupuesto reparte el alto del área de trabajo: con N tarjetas la
    /// pila entera (y el margen inferior) cabe incluso en una pantalla pequeña.
    #[test]
    fn budget_keeps_the_full_stack_inside_small_work_areas() {
        for work in [(1920.0_f32, 1040.0_f32), (1366.0, 728.0), (800.0, 560.0)] {
            for count in 1..=MAX_VISIBLE {
                let max = ToastStack::budget_max_thumb(work, count);
                assert!(max.0 >= THUMB_MIN_PT && max.0 <= THUMB_MAX_WIDTH_PT);
                assert!(max.1 >= THUMB_MIN_PT && max.1 <= THUMB_MAX_HEIGHT_PT);
                let mut s = stack();
                s.set_max_thumb_pt(max);
                for id in 1..=count as u64 {
                    push_sized(&mut s, id, LANDSCAPE, true);
                }
                let total = s.window_height_pt() + BOTTOM_MARGIN_PT;
                assert!(
                    total <= work.1 + 0.01,
                    "{} tarjetas en {work:?}: {total} pt no caben",
                    count
                );
                assert!(
                    s.window_width_pt() + RIGHT_MARGIN_PT <= work.0,
                    "ancho fuera del área de trabajo"
                );
            }
        }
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

    // --- Miniaturas -------------------------------------------------------

    #[test]
    fn thumbnails_are_scaled_and_the_cache_is_bounded() {
        let mut s = stack();
        for id in 1..=3 {
            push(&mut s, id, true);
        }
        s.set_scale(2.0);
        assert!(s.cached_thumbs() <= MAX_CACHED_THUMBS);
        let (thumb_w, thumb_h) = ToastStack::thumb_size_pt(LANDSCAPE, s.max_thumb_pt());
        let edge = thumb_w.max(thumb_h);
        for id in 1..=3 {
            let image = s.thumbnail(id).expect("handle");
            let [width, height] = image.wait().expect("PNG sintético válido");
            assert!(
                width <= (edge * 2.0) as u32 + 1 && height <= (edge * 2.0) as u32 + 1,
                "miniatura {id}: {width}x{height}"
            );
            assert!(width <= 640 && height <= 400, "nunca más que el original");
        }
        // Con una caja pequeña se decodifica reducido, no el PNG entero.
        s.set_max_thumb_pt((64.0, 64.0));
        let image = s.thumbnail(2).expect("handle");
        let [width, height] = image.wait().expect("PNG sintético válido");
        assert!(width <= 129 && height <= 129, "reducida: {width}x{height}");
        assert!(width < 640 && height < 400);
        s.dismiss(1);
        assert!(s.thumbnail(1).is_none(), "al cerrar se suelta la miniatura");
    }

    #[test]
    fn set_scale_reports_whether_the_scale_changed() {
        let mut s = stack();
        assert!(s.set_scale(2.0), "1.0 → 2.0 cambia la escala");
        assert_eq!(s.scale(), 2.0);
        assert!(!s.set_scale(2.0), "la misma escala no re-sincroniza");
        assert!(s.set_scale(5.0), "5.0 se sanea a 3.0 y cambia");
        assert_eq!(s.scale(), 3.0);
        assert!(!s.set_scale(5.0), "la misma escala saneada no cambia");
        assert!(s.set_scale(f32::NAN), "NaN se sanea a 1.0 y cambia");
        assert_eq!(s.scale(), 1.0);
    }

    #[test]
    fn set_max_thumb_reports_whether_the_box_changed() {
        let mut s = stack();
        assert!(s.set_max_thumb_pt((300.0, 200.0)));
        assert!(!s.set_max_thumb_pt((300.0, 200.0)));
        assert!(s.set_max_thumb_pt((f32::NAN, 0.0)), "se sanea y cambia");
        assert_eq!(s.max_thumb_pt(), (THUMB_MAX_WIDTH_PT, THUMB_MAX_HEIGHT_PT));
    }

    // --- Vista headless ---------------------------------------------------

    fn render(s: ToastStack, size: (f32, f32), system_dark: bool) -> rune::Runtime<ToastStack> {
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

    fn element<'a>(runtime: &'a rune::Runtime<ToastStack>, key: &str) -> rune::ElementInfo {
        runtime
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("falta {key}"))
    }

    /// El aviso es solo un vistazo: una tarjeta por captura con su miniatura,
    /// sin títulos, metadatos ni controles.
    #[test]
    fn one_three_and_many_cards_render_the_preview_without_controls() {
        for count in [1_usize, 3, MAX_VISIBLE + 2] {
            for dark in [true, false] {
                let mut s = stack();
                s.set_theme(if dark { Theme::Dark } else { Theme::Light });
                for id in 1..=count as u64 {
                    push(&mut s, id, true);
                }
                let shown = s.count();
                assert_eq!(shown, count.min(MAX_VISIBLE));
                // La pila expulsa la más antigua al llegar al tope, así que
                // los ids visibles no son 1..=shown. Se capturan antes de
                // render, que consume la pila.
                let ids = s.ids();
                assert_eq!(ids.len(), shown);
                let size = (s.window_width_pt(), s.window_height_pt());
                let runtime = render(s, size, dark);
                assert!(runtime.find("toast-root").is_some());
                assert!(runtime.find("toast-scroll").is_some());
                for id in ids {
                    assert!(
                        runtime.find(&format!("toast-card-{id}")).is_some(),
                        "falta la tarjeta {id} (n={count}, dark={dark})"
                    );
                    assert!(
                        runtime.find(&format!("toast-thumb-{id}")).is_some(),
                        "falta la miniatura {id} (n={count}, dark={dark})"
                    );
                    let card = element(&runtime, &format!("toast-card-{id}"));
                    assert_eq!(card.role, "group", "accesibilidad de la tarjeta {id}");
                    let name = format!("muestra-{id}.png");
                    let expected =
                        crate::i18n::trf(Language::Es, "toast.capture.label", &[("name", &name)]);
                    assert_eq!(
                        card.label.as_deref(),
                        Some(expected.as_str()),
                        "etiqueta de la tarjeta {id}"
                    );
                    assert_eq!(
                        card.help.as_deref(),
                        Some(crate::i18n::tr(Language::Es, "toast.capture.help")),
                        "ayuda de la tarjeta {id}"
                    );
                    for extra in [
                        format!("toast-title-{id}"),
                        format!("toast-meta-{id}"),
                        format!("toast-copy-{id}"),
                        format!("toast-save-{id}"),
                    ] {
                        assert!(
                            runtime.find(&extra).is_none(),
                            "control de más {extra} (n={count}, dark={dark})"
                        );
                    }
                }
                let buttons: Vec<_> = runtime
                    .elements()
                    .into_iter()
                    .filter(|element| element.role == "button")
                    .collect();
                assert!(
                    buttons.is_empty(),
                    "la tarjeta no lleva controles: {:?}",
                    buttons
                        .iter()
                        .map(|button| button.key.clone())
                        .collect::<Vec<_>>()
                );
            }
        }
    }

    /// La tarjeta de texto se dibuja como texto legible, sin miniatura, con el
    /// mismo vidrio que las capturas y su contorno fino.
    #[test]
    fn a_message_renders_as_a_text_card_without_a_thumbnail() {
        for dark in [true, false] {
            let mut s = stack();
            s.set_theme(if dark { Theme::Dark } else { Theme::Light });
            let id = s.push_message("Sesión iniciada");
            let size = (s.window_width_pt(), s.window_height_pt());
            assert_eq!(size, (MESSAGE_CARD_WIDTH_PT, MESSAGE_CARD_HEIGHT_PT));
            let runtime = render(s, size, dark);
            assert!(
                runtime.find(&format!("toast-thumb-{id}")).is_none(),
                "el aviso de texto no lleva miniatura"
            );
            assert!(
                runtime.find(&format!("toast-dismiss-{id}")).is_none(),
                "la tarjeta de texto tampoco lleva X"
            );
            let card = element(&runtime, &format!("toast-card-{id}"));
            assert_eq!(card.role, "status");
            assert_eq!(card.label.as_deref(), Some("Sesión iniciada"));
            assert!(card.fill.a < 1.0, "también es vidrio dark={dark}");
            assert!(card.border_color.is_some(), "con contorno dark={dark}");
            let message = element(&runtime, &format!("toast-text-{id}"));
            assert_eq!(message.text.as_deref(), Some("Sesión iniciada"));
            assert_eq!(
                message.text_color,
                Some(crate::panel_theme::palette(dark).text),
                "texto del tema dark={dark}"
            );
        }
    }

    #[test]
    fn fade_opacity_is_applied_to_the_card_layer() {
        let mut s = stack();
        push(&mut s, 1, false);
        s.tick(AUTO_DISMISS_MS, false);
        s.tick(FADE_MS / 2, false);
        let opacity = s.opacity(1);
        assert!((opacity - 0.5).abs() < 0.01);
        let size = (s.window_width_pt(), s.window_height_pt());
        let runtime = render(s, size, true);
        let card = element(&runtime, "toast-card-1");
        assert!(
            (card.layer_opacity - opacity).abs() < 0.01,
            "opacidad aplicada: {} vs {opacity}",
            card.layer_opacity
        );
    }

    /// El tema correcto en cada modo: la raíz no pinta fondo (la ventana es
    /// translúcida) y la miniatura va sobre el mismo vidrio de la tarjeta (sin
    /// costura ni caja blanca).
    #[test]
    fn switching_dark_and_light_changes_the_surface() {
        let luminance = |c: rune::Color| 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
        for dark in [true, false] {
            let mut s = stack();
            s.set_theme(if dark { Theme::Dark } else { Theme::Light });
            push_sized(&mut s, 1, LANDSCAPE, true);
            let size = (s.window_width_pt(), s.window_height_pt());
            let runtime = render(s, size, dark);
            let palette = crate::panel_theme::palette(dark);
            let root = element(&runtime, "toast-root");
            assert_eq!(
                root.fill.a, 0.0,
                "la raíz no pinta fondo: el escritorio se ve entre tarjetas dark={dark}"
            );
            let card = element(&runtime, "toast-card-1");
            let thumb = element(&runtime, "toast-thumb-1");
            assert_eq!(
                thumb.fill, card.fill,
                "miniatura y tarjeta comparten vidrio dark={dark}"
            );
            assert!(card.fill.a < 1.0, "la tarjeta es translúcida dark={dark}");
            assert_ne!(
                card.fill, palette.window_opaque,
                "la tarjeta no es la caja de la ventana dark={dark}"
            );
            if dark {
                assert!(
                    luminance(palette.window_opaque) < 0.1,
                    "en oscuro el token de ventana no puede ser claro"
                );
                assert!(
                    luminance(card.fill) < 0.2,
                    "en oscuro la tarjeta no puede ser clara"
                );
            } else {
                assert!(
                    luminance(palette.window_opaque) > 0.8,
                    "en claro el token de ventana es claro"
                );
                assert!(
                    luminance(card.fill) < 0.9,
                    "en claro la tarjeta no puede ser blanca"
                );
            }
        }
    }

    /// El hueco entre tarjetas no tiene NINGÚN relleno: ni la raíz ni el
    /// contenedor de la pila pintan fondo, y ningún elemento translúcido u
    /// opaco se solapa con la banda del hueco. Falla si la pila vuelve a tener
    /// un bloque común detrás (el origen del fondo blanco en claro).
    #[test]
    fn stacked_cards_paint_no_common_background_between_them() {
        for dark in [true, false] {
            let mut s = stack();
            s.set_theme(if dark { Theme::Dark } else { Theme::Light });
            for id in 1..=3 {
                push_sized(&mut s, id, LANDSCAPE, true);
            }
            let size = (s.window_width_pt(), s.window_height_pt());
            let ids = s.ids();
            let runtime = render(s, size, dark);
            assert_eq!(
                runtime.clear_color(),
                [0.0; 4],
                "la ventana translúcida limpia a transparente dark={dark}"
            );
            for key in ["toast-root", "toast-scroll"] {
                let container = element(&runtime, key);
                assert_eq!(
                    container.fill.a, 0.0,
                    "{key} no puede pintar un fondo común dark={dark}"
                );
                assert!(
                    container.border_color.is_none(),
                    "{key} no puede pintar un borde común dark={dark}"
                );
            }
            // Bandas de hueco: del borde inferior de una tarjeta al superior
            // de la siguiente.
            let mut gaps = Vec::new();
            for pair in ids.windows(2) {
                let upper = element(&runtime, &format!("toast-card-{}", pair[0]));
                let lower = element(&runtime, &format!("toast-card-{}", pair[1]));
                let (top, bottom) = (upper.rect[1] + upper.rect[3], lower.rect[1]);
                assert!(bottom > top, "hueco real dark={dark}");
                gaps.push((top, bottom));
            }
            for painted in runtime
                .elements()
                .into_iter()
                .filter(|e| e.fill.a > 0.0 || e.border_color.is_some())
            {
                for (top, bottom) in &gaps {
                    // Tolerancia de medio punto: los bordes de tarjeta no
                    // cuentan como relleno del hueco, un bloque común sí.
                    let overlaps = painted.rect[1] < *bottom - 0.5
                        && painted.rect[1] + painted.rect[3] > *top + 0.5;
                    assert!(
                        !overlaps,
                        "{} pinta sobre el hueco ({top}..{bottom}) dark={dark}: {:?}",
                        painted.key.as_deref().unwrap_or(&painted.path),
                        painted.rect
                    );
                }
            }
        }
    }

    /// Vidrio obligatorio: la tarjeta de captura es translúcida (alfa < 1) y
    /// nunca blanco opaco, en ambos temas; no dibuja contorno (solo vidrio,
    /// brillo, sombra y esquinas redondeadas).
    #[test]
    fn the_capture_card_is_translucent_glass_in_both_themes() {
        let opaque_white = |c: rune::Color| c.a > 0.99 && c.r > 0.9 && c.g > 0.9 && c.b > 0.9;
        for dark in [true, false] {
            let mut s = stack();
            s.set_theme(if dark { Theme::Dark } else { Theme::Light });
            push_sized(&mut s, 1, LANDSCAPE, true);
            let size = (s.window_width_pt(), s.window_height_pt());
            let runtime = render(s, size, dark);
            let card = element(&runtime, "toast-card-1");
            assert!(card.fill.a > 0.0, "el vidrio debe teñir algo dark={dark}");
            assert!(card.fill.a < 1.0, "alfa < 1 dark={dark}: {:?}", card.fill);
            assert!(!opaque_white(card.fill), "no blanco opaco dark={dark}");
            assert!(
                card.border_color.is_none(),
                "la tarjeta de captura no lleva borde dark={dark}: {:?}",
                card.border_color
            );
            assert!(card.radius > 0.0, "esquinas redondeadas dark={dark}");
        }
    }

    /// El radio de la tarjeta de captura es su token propio (8 pt): moderado,
    /// ni cuadrado ni el radio grande de 12 pt que conserva la tarjeta de
    /// texto. Se mide en la vista renderizada, en ambos temas, y se comprueba
    /// que la miniatura no cambia (sigue con `radius_md`).
    #[test]
    fn capture_card_radius_is_moderate_and_message_card_keeps_the_large_one() {
        let metrics = crate::panel_theme::Metrics::new(1.0);
        for dark in [true, false] {
            let mut s = stack();
            s.set_theme(if dark { Theme::Dark } else { Theme::Light });
            push_sized(&mut s, 1, LANDSCAPE, true);
            let size = (s.window_width_pt(), s.window_height_pt());
            let runtime = render(s, size, dark);
            let card = element(&runtime, "toast-card-1");
            let thumb = element(&runtime, "toast-thumb-1");
            assert_eq!(
                card.radius, CAPTURE_CARD_RADIUS_PT,
                "radio de la tarjeta de captura dark={dark}"
            );
            assert!(
                card.radius > 0.0 && card.radius < metrics.radius_lg(),
                "moderado: ni cuadrado ni el radio grande dark={dark}: {}",
                card.radius
            );
            assert_eq!(
                thumb.radius,
                metrics.radius_md(),
                "la miniatura conserva su radio dark={dark}"
            );

            let mut m = stack();
            m.set_theme(if dark { Theme::Dark } else { Theme::Light });
            let id = m.push_message("Sesión iniciada");
            let size = (m.window_width_pt(), m.window_height_pt());
            let runtime = render(m, size, dark);
            let card = element(&runtime, &format!("toast-card-{id}"));
            assert_eq!(
                card.radius,
                metrics.radius_lg(),
                "la tarjeta de texto conserva 12 pt dark={dark}"
            );
        }
    }

    /// El anillo de vidrio que rodea la captura sale de un único token fino.
    /// Fija el valor final: era 6 pt y el usuario seguía viendo un «borde
    /// gordo» tras retirar el contorno de la tarjeta; si alguien lo sube,
    /// regresa el marco. Se mide en la vista, no solo en la constante.
    #[test]
    fn capture_glass_ring_uses_one_thin_documented_token() {
        assert_eq!(CARD_PADDING_PT, 3.0, "valor final decidido: 3 pt");
        let mut s = stack();
        push_sized(&mut s, 1, LANDSCAPE, true);
        let size = (s.window_width_pt(), s.window_height_pt());
        let runtime = render(s, size, true);
        let card = element(&runtime, "toast-card-1");
        let thumb = element(&runtime, "toast-thumb-1");
        for (name, card_side, thumb_side) in [
            ("ancho", card.rect[2], thumb.rect[2]),
            ("alto", card.rect[3], thumb.rect[3]),
        ] {
            let ring = (card_side - thumb_side) / 2.0;
            assert!(
                (ring - CARD_PADDING_PT).abs() < 0.01,
                "{name}: el anillo por lado es el token: {ring} vs {CARD_PADDING_PT}"
            );
            assert!(ring <= 3.0, "{name}: anillo fino por lado: {ring} pt");
        }
    }

    /// El contorno que queda (el de la tarjeta de texto) sale de un único
    /// token fino y aún visible. Fija el valor final: si alguien lo sube, el
    /// marco grueso regresa; si lo borra, el contorno desaparece.
    #[test]
    fn message_glass_rim_uses_one_thin_documented_token() {
        assert_eq!(GLASS_RIM_PT, 0.5, "valor final decidido: 0.5 pt");
        let source = include_str!("toast.rs");
        let implementation = source
            .split("#[cfg(test)]")
            .next()
            .expect("sin sección de implementación");
        assert!(
            !implementation.contains("border_gradient(1.0"),
            "algún contorno del vidrio volvió al grosor anterior"
        );
        assert_eq!(
            implementation
                .matches("border_gradient(GLASS_RIM_PT")
                .count(),
            1,
            "solo la tarjeta de texto conserva el contorno"
        );
    }

    /// La tarjeta es vidrio, no una caja blanca: ni ella ni la miniatura pintan
    /// un relleno blanco opaco alrededor de la captura en ninguno de los dos
    /// temas; en oscuro el cuerpo es oscuro y translúcido.
    #[test]
    fn the_card_never_paints_an_opaque_white_ring_around_the_thumbnail() {
        let luminance = |c: rune::Color| 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
        let opaque_white = |c: rune::Color| c.a > 0.99 && c.r > 0.9 && c.g > 0.9 && c.b > 0.9;
        for dark in [true, false] {
            let mut s = stack();
            s.set_theme(if dark { Theme::Dark } else { Theme::Light });
            push_sized(&mut s, 1, LANDSCAPE, true);
            let size = (s.window_width_pt(), s.window_height_pt());
            let runtime = render(s, size, dark);
            let card = element(&runtime, "toast-card-1");
            let thumb = element(&runtime, "toast-thumb-1");
            assert!(!opaque_white(card.fill), "tarjeta blanca opaca dark={dark}");
            assert!(
                !opaque_white(thumb.fill),
                "miniatura sobre blanco opaco dark={dark}"
            );
            assert!(
                card.fill.a < 1.0,
                "el cuerpo de la tarjeta es vidrio translúcido dark={dark}"
            );
            assert!(
                luminance(card.fill) < 0.9,
                "la tarjeta no puede ser blanca dark={dark}: {:?}",
                card.fill
            );
            if dark {
                assert!(
                    luminance(card.fill) < 0.2,
                    "en oscuro el cuerpo es oscuro: {:?}",
                    card.fill
                );
            }
            // La tarjeta mide exactamente la miniatura más su aire: el anillo
            // alrededor de la captura es el cuerpo de vidrio, no una caja de más.
            assert!(
                (card.rect[2] - (thumb.rect[2] + CARD_PADDING_PT * 2.0)).abs() < 0.01,
                "ancho de tarjeta = miniatura + aire: {:?} vs {:?}",
                card.rect,
                thumb.rect
            );
            assert!(
                (card.rect[3] - (thumb.rect[3] + CARD_PADDING_PT * 2.0)).abs() < 0.01,
                "alto de tarjeta = miniatura + aire: {:?} vs {:?}",
                card.rect,
                thumb.rect
            );
            assert!(
                thumb.rect[2] > 300.0 && thumb.rect[3] > 180.0,
                "la miniatura ocupa el área útil, no 64×64: {:?}",
                thumb.rect
            );
        }
    }

    #[test]
    fn themes_and_session_flag_are_public_state() {
        let mut s = stack();
        assert!(s.is_dark(false));
        s.set_theme(Theme::Light);
        assert!(!s.is_dark(true));
        s.set_color_scheme(rune::ColorScheme::System);
        assert_eq!(s.theme(), Theme::System);
        assert!(s.is_dark(true));
        assert!(!s.in_session());
        s.set_session(true);
        assert!(s.in_session());
        // El aviso comparte la decisión única con el marco y el resto de vistas.
        for theme in Theme::ALL {
            s.set_theme(theme);
            for system_dark in [false, true] {
                assert_eq!(
                    s.is_dark(system_dark),
                    crate::settings::resolve_theme(theme, system_dark).dark(),
                    "aviso: {theme:?}, sistema oscuro={system_dark}"
                );
            }
        }
    }

    #[test]
    fn spec_covers_the_documented_scenes() {
        let spec = spec();
        let names: Vec<_> = spec.scenes.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            vec![
                "uno",
                "tres",
                "claro",
                "claro-tres",
                "sesion",
                "sesion-claro",
                "texto-sesion"
            ]
        );
        assert_eq!(spec.title, "Capturador · Aviso");
        assert!(spec.poll.is_some());
        assert!(spec.setup.is_some());
        let mut state = (spec.init)();
        (spec.scenes[1].1)(&mut state);
        assert_eq!(state.count(), 3);
        let mut state = (spec.init)();
        (spec.scenes[4].1)(&mut state);
        assert!(state.in_session());
        assert_eq!(state.next_deadline(), Some(AUTO_DISMISS_MS));
        // `sesion-claro`: misma pila que `sesion` en tema claro y efímera.
        let mut state = (spec.init)();
        (spec.scenes[5].1)(&mut state);
        assert_eq!(state.count(), 3);
        assert!(state.in_session());
        assert!(!state.is_dark(true), "el tema claro no depende del sistema");
        // `texto-sesion`: una sola tarjeta de texto «Sesión iniciada».
        let mut state = (spec.init)();
        (spec.scenes[6].1)(&mut state);
        assert_eq!(state.count(), 1);
        let id = state.ids()[0];
        assert_eq!(state.message_text(id), Some("Sesión iniciada"));
        assert_eq!(state.next_deadline(), Some(AUTO_DISMISS_MS));
    }

    /// Guardián: la X de cerrar no vuelve. Ni botón ni clave `toast-dismiss-*`
    /// en la tarjeta (captura o texto), ni `Action::Dismiss`, ni la clave
    /// `toast.dismiss` en el catálogo.
    #[test]
    fn the_close_control_never_comes_back() {
        for message in [false, true] {
            let mut s = stack();
            if message {
                s.push_message("Sesión iniciada");
            } else {
                push(&mut s, 1, true);
            }
            let size = (s.window_width_pt(), s.window_height_pt());
            let runtime = render(s, size, true);
            for element in runtime.elements() {
                assert!(
                    element.role != "button",
                    "botón de descarte en la tarjeta (message={message})"
                );
                let key = element.key.as_deref();
                assert!(
                    key.is_none_or(|key| !key.starts_with("toast-dismiss-")),
                    "clave toast-dismiss-* en la tarjeta (message={message}): {key:?}"
                );
            }
        }
        // El código de producción tampoco menciona la acción ni la etiqueta.
        let source = include_str!("toast.rs");
        let production = source
            .split("#[cfg(test)]")
            .next()
            .expect("sin sección de implementación");
        assert!(
            !production.contains("Action::Dismiss"),
            "reaparece Action::Dismiss"
        );
        assert!(
            !production.contains("toast-dismiss-"),
            "reaparece toast-dismiss-*"
        );
        assert!(
            crate::i18n::label("toast.dismiss").is_none(),
            "reaparece la clave toast.dismiss"
        );
        assert!(
            crate::i18n::label("message.notice_dismissed").is_none(),
            "reaparece la clave message.notice_dismissed"
        );
    }

    // --- Interacción: abrir y arrastrar -----------------------------------

    fn recording_stack() -> (ToastStack, Arc<Mutex<Vec<Action>>>) {
        let seen: Arc<Mutex<Vec<Action>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        (
            ToastStack::new(Arc::new(move |action| sink.lock().unwrap().push(action))),
            seen,
        )
    }

    /// Doble clic: emite `Open(id)` una sola vez. Una pulsación simple no hace
    /// nada (la tarjeta no tiene `on_press`), y el gesto lo resuelve Rune con el
    /// intervalo del sistema, no un umbral inventado.
    #[test]
    fn double_press_opens_once_and_a_single_press_does_not() {
        let (mut s, seen) = recording_stack();
        s.push(1, png(1), SystemTime::now(), LANDSCAPE, false);
        let size = (s.window_width_pt(), s.window_height_pt());
        let mut runtime = rune::Runtime::new(s, view, size, rune::Env::new(true, 1.0));
        runtime.frame(0.0);
        let (x, y) = runtime.find("toast-card-1").expect("tarjeta visible");

        runtime.pointer_move(x, y);
        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        runtime.frame(1.0 / 60.0);
        assert!(
            seen.lock().unwrap().is_empty(),
            "una pulsación simple no abre"
        );

        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        runtime.frame(1.0 / 60.0);
        assert_eq!(
            *seen.lock().unwrap(),
            vec![Action::Open(1)],
            "el doble clic emite Open con su id, una sola vez"
        );
    }

    /// El arrastre de la tarjeta pide una sesión del sistema con el PNG real
    /// (no una ruta inventada) y no emite `Open`.
    #[test]
    fn dragging_the_card_asks_for_the_real_png_as_a_file() {
        let (mut s, seen) = recording_stack();
        let path = png(3);
        s.push(3, path.clone(), SystemTime::now(), LANDSCAPE, false);
        let size = (s.window_width_pt(), s.window_height_pt());
        let mut runtime = rune::Runtime::new(s, view, size, rune::Env::new(true, 1.0));
        runtime.frame(0.0);
        let (x, y) = runtime.find("toast-card-3").expect("tarjeta visible");

        runtime.pointer_move(x, y);
        runtime.pointer_down(x, y);
        runtime.pointer_move(x + 20.0, y);
        runtime.frame(1.0 / 60.0);
        assert!(
            runtime
                .events
                .iter()
                .any(|event| event.starts_with("drag-out ")),
            "la tarjeta pide el arrastre del sistema: {:?}",
            runtime.events
        );
        let drag = runtime.state.drag_item(3).expect("el PNG existe");
        assert_eq!(drag.paths().to_vec(), vec![path]);
        assert!(
            seen.lock().unwrap().is_empty(),
            "arrastrar no abre la captura"
        );

        runtime.pointer_up(x + 20.0, y);
        runtime.frame(1.0 / 60.0);

        // Sin archivo real no se ofrece ningún arrastre.
        let mut missing = stack();
        missing.push(
            9,
            std::env::temp_dir()
                .join("opencode")
                .join("toast-arrastre-sin-archivo.png"),
            SystemTime::now(),
            LANDSCAPE,
            false,
        );
        assert!(missing.drag_item(9).is_none());
    }

    /// El plazo se pausa mientras dura el arrastre y se reanuda con el tiempo
    /// restante exacto: el hueco de la pausa no se vuelca de golpe al reloj.
    #[test]
    fn a_drag_pauses_the_clock_and_resumes_without_a_catch_up() {
        let mut s = stack();
        let mut tx = Tx::default();
        push(&mut s, 1, false);
        poll(&mut s, 1.0, &mut tx);
        s.dragging = true;
        poll(&mut s, 5.0, &mut tx);
        assert_eq!(s.now_ms(), 0, "durante el arrastre el reloj no avanza");
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));
        s.dragging = false;
        poll(&mut s, 5.1, &mut tx);
        assert_eq!(s.now_ms(), 100, "solo el delta desde el último poll");
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS - 100));
    }

    /// Si el PNG de la tarjeta ya no está, el doble clic materializa la
    /// miniatura decodificada en la ruta estable de `%TEMP%`; sin miniatura no
    /// hay nada que materializar.
    #[test]
    fn prepare_open_materializes_the_thumbnail_when_the_original_png_is_gone() {
        let id = 90_000 + (std::process::id() as u64);
        let source = std::env::temp_dir()
            .join("opencode")
            .join(format!("toast-materialize-{}-{id}.png", std::process::id()));
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::copy(png(5), &source).expect("copia del PNG sintético");

        let mut s = stack();
        s.push(id, source.clone(), SystemTime::now(), LANDSCAPE, false);
        s.thumbnail(id)
            .expect("miniatura pedida")
            .wait()
            .expect("PNG decodificado");
        let target = materialized_path(id);
        let _ = std::fs::remove_file(&target);
        std::fs::remove_file(&source).expect("se borra el original");

        let opened = s.prepare_open(id).expect("materializa la miniatura");
        assert_eq!(opened, target);
        assert!(opened.is_file());
        let decoded = image::open(&opened).expect("PNG materializado válido");
        assert!(decoded.width() > 0 && decoded.height() > 0);
        let _ = std::fs::remove_file(&opened);

        let mut without_thumb = stack();
        without_thumb.push(
            id + 1,
            std::env::temp_dir()
                .join("opencode")
                .join("toast-sin-miniatura.png"),
            SystemTime::now(),
            LANDSCAPE,
            false,
        );
        assert_eq!(without_thumb.prepare_open(id + 1), None);
    }

    /// La costura de apertura solo llama al abridor si el archivo existe y
    /// propaga su error; las pruebas no lanzan ningún visor real.
    #[test]
    fn open_capture_with_checks_the_file_before_calling_the_opener() {
        let path = png(7);
        let opened = std::cell::RefCell::new(Vec::new());
        open_capture_with(&path, |p| {
            opened.borrow_mut().push(p.to_path_buf());
            Ok(())
        })
        .expect("abre el archivo existente");
        assert_eq!(opened.borrow().as_slice(), std::slice::from_ref(&path));

        let missing = std::env::temp_dir()
            .join("opencode")
            .join("toast-abrir-sin-archivo.png");
        let _ = std::fs::remove_file(&missing);
        let called = std::cell::Cell::new(false);
        assert_eq!(
            open_capture_with(&missing, |_| {
                called.set(true);
                Ok(())
            }),
            Err(OpenError::Missing)
        );
        assert!(!called.get(), "sin archivo no se llama al visor");

        assert_eq!(
            open_capture_with(&path, |_| Err("sin visor".into())),
            Err(OpenError::Failed("sin visor".into()))
        );
    }

    /// Etiqueta y ayuda accesibles en ES/EN; la etiqueta lleva el nombre del
    /// archivo (el dato), no solo la pista de interacción.
    #[test]
    fn card_labels_are_translated_and_carry_the_capture_name() {
        for language in Language::ALL {
            let mut s = stack();
            s.set_language(language);
            push_sized(&mut s, 1, LANDSCAPE, true);
            let size = (s.window_width_pt(), s.window_height_pt());
            let runtime = render(s, size, true);
            let card = element(&runtime, "toast-card-1");
            let expected = crate::i18n::trf(
                language,
                "toast.capture.label",
                &[("name", "muestra-1.png")],
            );
            assert_eq!(
                card.label.as_deref(),
                Some(expected.as_str()),
                "{language:?}"
            );
            assert_eq!(
                card.help.as_deref(),
                Some(crate::i18n::tr(language, "toast.capture.help")),
                "{language:?}"
            );
            assert!(
                expected.contains("muestra-1.png"),
                "la etiqueta accesible lleva el nombre del archivo: {expected}"
            );
        }
        assert_ne!(
            crate::i18n::tr(Language::Es, "toast.capture.help"),
            crate::i18n::tr(Language::En, "toast.capture.help"),
            "ES y EN no comparten texto"
        );
    }
}
