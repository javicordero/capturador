//! Ventana de Ajustes — rediseño visual compacto, al estilo de la app «Hex».
//!
//! Barra lateral de apartados (icono + etiqueta + estado activo sutil) y
//! contenido en tarjetas con título, separadores de un píxel y aire. Cada fila
//! ocupa **una línea**: icono y etiqueta a la izquierda, estado o control a la
//! derecha, y una descripción opcional de una sola línea en gris (64 caracteres
//! como máximo, sin vocabulario técnico). Menos texto, jerarquía tipográfica y
//! un control por fila.
//!
//! # Qué es y qué no es
//!
//! Este módulo es **vista + modelo declarativo**. No persiste preferencias, no
//! abre ventanas, no registra atajos con Windows, no toca el registro y no
//! escribe archivos. Toda acción sale como [`SettingsAction`] por
//! [`crate::settings::Settings::dispatch`] (o como [`RowAction::Select`] /
//! [`RowAction::BeginHotkey`], que ya resuelve el estado de
//! [`crate::settings::Settings`]). Quién aplica, valida y revierte es el
//! anfitrión, igual que con la vista anterior de `settings.rs`.
//!
//! # API
//!
//! - [`SettingsView::model`] construye el modelo declarativo puro a partir de
//!   [`Settings`] y [`SettingsViewState`]: apartado, tarjetas, filas y aviso.
//! - [`SettingsView::row_at`] / [`SettingsView::activate`] /
//!   [`SettingsView::step`] resuelven la fila `i` sin duplicar la lógica de
//!   activación: devuelven el [`RowAction`] ya concreto.
//! - [`apply`] ejecuta ese [`RowAction`] sobre [`Settings`] (mismo camino que
//!   los botones de la vista; sirve para el anfitrión y para pruebas).
//! - [`SettingsView::render`] es la función pura que produce el árbol [`El`]
//!   del modelo; [`view`] es la vista Rune que encaja en `AppSpec<Settings>`.
//!
//! # Integración (la hace el hub)
//!
//! 1. `mod settings_view;` en `main.rs` (junto a `settings`).
//! 2. En `settings::spec()`, sustituir la vista por [`view`]:
//!    `AppSpec::new("Ajustes de Capturador", (800.0, 640.0), Settings::default, settings_view::view)`.
//!    El estado sigue siendo [`crate::settings::Settings`]; no se toca `ui.rs`
//!    ni el callback `OnAction`.
//!
//! # Decisiones de presentación
//!
//! - **DPI**: Rune maqueta en puntos y ya escala por monitor; la vista compone
//!   con [`Metrics::new`] a 1.0. La escala del entorno solo se usa para que los
//!   separadores midan **un píxel físico** ([`Look::in_points`]).
//! - **Tokens**: todo el color y el espaciado salen de [`crate::panel_theme`]
//!   (paletas oscura y clara, [`Palette`], [`Metrics`]); no hay literales de
//!   color en la vista salvo `Color::TRANSPARENT`.
//! - **Texto**: [`crate::settings_texts`] es la fuente por defecto (ES/EN según
//!   [`Lang`]): la etiqueta va en la fila, el `hint` (≤ 64) debajo en gris y el
//!   `detail` técnico solo en el tooltip. [`TextProvider`] permite sobrescribir
//!   etiquetas; si nada resuelve, se usa el español de respaldo y nunca se
//!   pinta la clave.
//! - **Teclado**: cada fila enfocable recibe ↑/↓ (fila anterior/siguiente),
//!   Enter/Espacio (activar), Esc (cancelar la captura de atajo). Una elección
//!   no cambia con ←/→: se abre con Enter o un clic y, con el popup abierto,
//!   ↑/↓ mueven el resaltado (con vuelta), Enter lo confirma y Esc lo cierra.
//!   La barra lateral usa ↑/↓/Inicio/Fin. Tab lo resuelve Rune con
//!   `focusable` + `tab_into_view`.
//!
//! # Controles soportados
//!
//! [`Control`] cubre los controles de `settings.rs`: interruptor, elección,
//! chevron, botón, valor estático, atajo y campo de texto. El campo de texto se
//! Enter o perder el foco lo confirman con validación y vista previa. No hay
//! deslizadores.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "modelo declarativo de Ajustes ejercitado por las pruebas; la ventana usa un subconjunto"
    )
)]
// La API pública se cablea por partes desde `ui.rs`; igual que en `icons.rs`,
// no se fuerza a la vista a usar cada dato del modelo declarativo.

use crate::hotkeys::DELIVERY_UNVERIFIED_NOTE;
use crate::icons;
use crate::panel_theme::{self, Metrics, Palette};
use crate::preferences::{HistoryRetention, Language, Theme};
use crate::settings::{
    self, HotkeyField, NoticeKind, OpenChoice, PrintScreenConfirm, PrintScreenDelivery,
    PrintScreenPhase, RuntimeStatus, Section, Settings, SettingsAction,
};
use crate::settings_texts::{self, Lang};
use rune::{
    Align, Anim, Color, Cursor, Cx, El, Key, KeyEvent, ScrollSpec, Side, TextStyle, Transition, Tx,
    col, el, icon, row, rule, spacer, text,
    tok::{self, motion, type_},
};
use std::{borrow::Cow, fmt, sync::Arc};

// ---------------------------------------------------------------------------
// Tipografía y medidas (jerarquía: título > tarjeta > fila > valor > detalle)
// ---------------------------------------------------------------------------

/// Título del apartado.
const TYPE_TITLE: TextStyle = TextStyle::new(15.0, 600.0);
/// Título de tarjeta (versalita pequeña, gris).
const TYPE_CARD: TextStyle = TextStyle::new(11.0, 600.0);
/// Etiqueta de fila.
const TYPE_ROW: TextStyle = type_::BODY;
/// Valor o control a la derecha.
const TYPE_VALUE: TextStyle = type_::LABEL;
/// Descripción de una línea.
const TYPE_DESC: TextStyle = TextStyle::new(11.0, 400.0);

/// Ancho de la barra lateral, en puntos.
const SIDEBAR_WIDTH: f32 = 190.0;
/// Alto mínimo de una fila sin descripción.
const ROW_HEIGHT: f32 = 34.0;
/// Alto mínimo de una fila con descripción (sigue siendo una sola línea).
const ROW_HEIGHT_DESC: f32 = 46.0;
/// Límite duro de la descripción de fila; la prueba lo comprueba.
pub const MAX_DESCRIPTION_CHARS: usize = 64;

/// Ventana lógica por defecto de la vista (la de `AppSpec`), en puntos.
pub const WINDOW_SIZE: (f32, f32) = (800.0, 640.0);
/// Margen interior del panel de contenido, en puntos.
const CONTENT_PADDING: f32 = 20.0;
/// Margen interior horizontal de una fila, en puntos.
const ROW_PADDING_X: f32 = 14.0;
/// Separación entre icono, etiqueta y extremo de una fila, en puntos.
const ROW_GAP: f32 = 10.0;
/// Lado del icono de una fila, en puntos.
const ROW_ICON: f32 = 16.0;
/// Ancho máximo reservado al extremo derecho de una fila interactiva (chip,
/// botón, interruptor, atajo), en puntos.
pub const CONTROL_WIDTH: f32 = 240.0;
/// Ancho máximo reservado a un valor estático (estado, aviso, plantilla), en
/// puntos: los textos de estado necesitan más sitio que un control, que ya
/// tiene sus propias medidas.
pub const STATIC_VALUE_WIDTH: f32 = 340.0;
/// Ancho mínimo que se conserva para la etiqueta de la fila aunque el valor sea
/// largo, en puntos. La etiqueta trunca con su tooltip si no cabe.
pub const MIN_LABEL_WIDTH: f32 = 140.0;

// ---------------------------------------------------------------------------
// Iconos
// ---------------------------------------------------------------------------

/// Icono del catálogo de [`crate::icons`] que puede usar el modelo.
///
/// Es un tipo propio (no `&'static Icon`) para que las pruebas comparen filas
/// sin tocar el rasterizador.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconRef {
    /// Cámara.
    Camera,
    /// Monitor.
    Monitor,
    /// Copiar.
    Copy,
    /// Guardar.
    Save,
    /// Historial.
    History,
    /// Chincheta.
    Pin,
    /// Papelera.
    Trash,
    /// Detener.
    Stop,
    /// Engranaje.
    Settings,
    /// Ojo tachado.
    Hide,
    /// Flecha abajo.
    ChevronDown,
    /// Carpeta.
    Folder,
    /// Marca.
    Check,
    /// Lupa.
    Search,
    /// Arco de espera.
    Spinner,
    /// Información.
    Info,
    /// Sesión.
    Session,
}

impl IconRef {
    /// Referencia estática al icono de Rune, sin copiar el SVG.
    pub fn svg(self) -> &'static rune::Icon {
        match self {
            Self::Camera => &icons::CAMERA,
            Self::Monitor => &icons::MONITOR,
            Self::Copy => &icons::COPY,
            Self::Save => &icons::SAVE,
            Self::History => &icons::HISTORY,
            Self::Pin => &icons::PIN,
            Self::Trash => &icons::TRASH,
            Self::Stop => &icons::STOP,
            Self::Settings => &icons::SETTINGS,
            Self::Hide => &icons::HIDE,
            Self::ChevronDown => &icons::CHEVRON_DOWN,
            Self::Folder => &icons::FOLDER,
            Self::Check => &icons::CHECK,
            Self::Search => &icons::SEARCH,
            Self::Spinner => &icons::SPINNER,
            Self::Info => &icons::INFO,
            Self::Session => &icons::SESSION,
        }
    }
}

// ---------------------------------------------------------------------------
// Modelo declarativo
// ---------------------------------------------------------------------------

/// Una opción de [`Control::Choice`]: su etiqueta visible y la acción que emite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceItem {
    /// Texto visible de la opción.
    pub label: String,
    /// Acción que se emite al elegirla.
    pub action: SettingsAction,
}

/// Control que ocupa el extremo derecho de una fila.
///
/// Son los mismos controles que ya existían en `settings.rs`; el texto que se
/// muestra viaja en [`Row::value`] para que el modelo se pueda probar sin Rune.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    /// Interruptor; `true` = activado.
    Toggle(bool),
    /// Elección cerrada, con la opción seleccionada por índice.
    Choice(Vec<ChoiceItem>, usize),
    /// Botón de acción. `enabled = false` lo pinta atenuado y no responde.
    Button {
        /// Texto del botón.
        label: Cow<'static, str>,
        /// Si se puede pulsar.
        enabled: bool,
        /// Estilo de acción destructiva.
        danger: bool,
    },
    /// Valor de solo lectura.
    Static,
    /// Atajo; mientras `capturing` la fila espera una combinación.
    Hotkey {
        /// Valor tal cual (canónico o etiqueta guardada).
        value: String,
        /// Si la fila espera la siguiente combinación.
        capturing: bool,
    },
}

/// Qué hace una fila al activarse, antes de resolver el índice o el valor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowAction {
    /// Fila informativa: no responde.
    None,
    /// Cierra el diálogo de confirmación de Impr Pant sin cambiar nada.
    CancelPrintScreen,
    /// Emite esta acción tal cual.
    Dispatch(SettingsAction),
    /// Interruptor: emite una acción al encender y otra al apagar.
    Toggle {
        /// Estado actual.
        on: bool,
        /// Acción al pasar a encendido.
        on_action: SettingsAction,
        /// Acción al pasar a apagado.
        off_action: SettingsAction,
    },
    /// Empieza (o cancela) la captura de una combinación.
    BeginHotkey(HotkeyField),
    /// Abre (o cierra, si ya estaba abierta) la elección de la fila: es una
    /// elección, no un cambio de valor.
    OpenChoice {
        /// Apartado de la fila.
        section: Section,
        /// Identificador estable de la fila dentro del apartado.
        row: &'static str,
        /// Opción que aparece resaltada al abrir.
        selected: usize,
    },
}

/// Una fila del modelo declarativo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Identificador estable dentro del apartado.
    pub id: &'static str,
    /// Icono de la izquierda.
    pub icon: IconRef,
    /// Etiqueta ya resuelta (proveedor de texto o español).
    pub label: Cow<'static, str>,
    /// Clave de traducción de la etiqueta (para el catálogo EN).
    pub label_key: &'static str,
    /// Pista opcional de una línea (≤ 64 caracteres), nunca técnica.
    pub description: Option<Cow<'static, str>>,
    /// Valor a la derecha (estado, opción actual, atajo).
    pub value: Option<String>,
    /// Control de la derecha.
    pub control: Control,
    /// Acción abstracta que resuelve [`SettingsView::activate`].
    pub action: RowAction,
    /// `false` = fila atenuada y sin respuesta (por ejemplo, ocupado).
    pub enabled: bool,
    /// Tooltip: el detalle técnico (`settings_texts::detail`) o un aviso largo.
    pub tooltip: Option<String>,
}

impl Row {
    fn choice(mut self, items: Vec<ChoiceItem>, selected: usize) -> Self {
        let value = items
            .get(selected)
            .map(|item| item.label.clone())
            .unwrap_or_default();
        self.value = Some(value);
        self.control = Control::Choice(items, selected);
        self
    }

    fn toggle(mut self, on: bool, on_action: SettingsAction, off_action: SettingsAction) -> Self {
        self.control = Control::Toggle(on);
        self.action = RowAction::Toggle {
            on,
            on_action,
            off_action,
        };
        self
    }

    fn button(
        mut self,
        label: Cow<'static, str>,
        action: SettingsAction,
        enabled: bool,
        danger: bool,
    ) -> Self {
        self.enabled = enabled;
        self.control = Control::Button {
            label,
            enabled,
            danger,
        };
        self.action = RowAction::Dispatch(action);
        self
    }

    fn hotkey(mut self, field: HotkeyField, value: String, capturing: bool) -> Self {
        self.value = Some(value.clone());
        self.control = Control::Hotkey { value, capturing };
        self.action = RowAction::BeginHotkey(field);
        self
    }

    /// Valor de solo lectura (estado) sin acción.
    fn static_value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self.control = Control::Static;
        self.action = RowAction::None;
        self
    }

    /// Botón que desarma una confirmación pendiente sin cambiar nada.
    fn cancel(mut self, label: Cow<'static, str>) -> Self {
        self.control = Control::Button {
            label,
            enabled: true,
            danger: false,
        };
        self.action = RowAction::CancelPrintScreen;
        self
    }

    /// Etiqueta de accesibilidad (sin párrafos, con el estado actual).
    pub fn a11y_label(&self, lang: Lang) -> String {
        let mut label = self.label.to_string();
        let enabled = settings_texts::label("settings.a11y.enabled", lang);
        let disabled = settings_texts::label("settings.a11y.disabled", lang);
        let unavailable = settings_texts::label("settings.a11y.unavailable", lang);
        match &self.control {
            Control::Toggle(on) => {
                label.push_str(": ");
                label.push_str(if *on { enabled } else { disabled });
            }
            Control::Choice(_, _) | Control::Static => {
                if let Some(value) = &self.value {
                    label.push_str(": ");
                    label.push_str(value);
                }
            }
            Control::Button { enabled, .. } => {
                if let Some(value) = &self.value {
                    label.push_str(": ");
                    label.push_str(value);
                }
                if !*enabled {
                    label.push_str(": ");
                    label.push_str(unavailable);
                }
            }
            Control::Hotkey { capturing, .. } => {
                if *capturing {
                    label.push_str(": ");
                    label.push_str(settings_texts::label("settings.hotkeys.capturing", lang));
                } else if let Some(value) = &self.value {
                    label.push_str(": ");
                    label.push_str(value);
                }
            }
        }
        if !self.enabled && !matches!(self.control, Control::Button { .. }) {
            label.push_str(": ");
            label.push_str(unavailable);
        }
        label
    }
}

/// Una tarjeta del apartado: título corto y filas separadas por hilos de 1 px.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    /// Identificador estable de la tarjeta.
    pub id: &'static str,
    /// Título ya resuelto.
    pub title: Cow<'static, str>,
    /// Clave de traducción del título.
    pub title_key: &'static str,
    /// Filas de la tarjeta, en orden.
    pub rows: Vec<Row>,
    /// Nota única al pie de la tarjeta, de una línea y sin separador. `None`
    /// no pinta contenedor ni hueco. No es una fila: no tiene control, clave de
    /// fila ni foco, y nunca hay más de una por tarjeta.
    pub note: Option<Cow<'static, str>>,
}

/// Modelo completo de un apartado.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Model {
    /// Apartado visible.
    pub section: Section,
    /// Título del apartado, ya resuelto.
    pub title: Cow<'static, str>,
    /// Tarjetas en orden.
    pub cards: Vec<Card>,
    /// Filas de pie, después de las tarjetas. Hoy queda siempre vacío: el
    /// cierre de la ventana va por Escape o por petición del anfitrión, no por
    /// una fila, así que no se pinta contenedor, hueco ni separador.
    pub footer: Vec<Row>,
    /// Aviso del anfitrión (conflicto, error, confirmación), si lo hay.
    pub notice: Option<(NoticeKind, String)>,
    /// Filtro aplicado, si lo hay (minúsculas).
    pub query: Option<String>,
}

impl Model {
    /// Filas de las tarjetas, en orden de lectura.
    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.cards.iter().flat_map(|card| card.rows.iter())
    }

    /// Todas las filas visibles: tarjetas y pie, en el orden en que se pintan.
    pub fn flat(&self) -> Vec<&Row> {
        self.rows().chain(self.footer.iter()).collect()
    }

    /// Número de filas activables por índice.
    pub fn len(&self) -> usize {
        self.rows().count() + self.footer.len()
    }

    /// `true` si el apartado no tiene filas (por un filtro sin resultados).
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Fila con ese identificador, en tarjetas o en el pie.
    pub fn find(&self, id: &str) -> Option<&Row> {
        self.rows()
            .chain(self.footer.iter())
            .find(|row| row.id == id)
    }

    /// Aplica un filtro de búsqueda simple (etiqueta, descripción, valor o id).
    ///
    /// Basta para `query`; no normaliza acentos y no toca el estado.
    pub fn filter(&mut self, query: Option<&str>) {
        let Some(query) = query.map(str::trim).filter(|query| !query.is_empty()) else {
            return;
        };
        let needle = query.to_lowercase();
        for card in &mut self.cards {
            card.rows.retain(|row| row_matches(row, &needle));
        }
        self.cards.retain(|card| !card.rows.is_empty());
        self.footer.retain(|row| row_matches(row, &needle));
        self.query = Some(needle);
    }

    /// Clases de [`SettingsAction`] que alguna fila puede emitir.
    pub fn covered_actions(&self) -> Vec<ActionClass> {
        let mut out = Vec::new();
        for entry in self.rows().chain(self.footer.iter()) {
            if let Control::Choice(items, _) = &entry.control {
                for item in items {
                    out.push(action_class(&item.action));
                }
            }
            match &entry.action {
                RowAction::Dispatch(action) => out.push(action_class(action)),
                RowAction::Toggle {
                    on_action,
                    off_action,
                    ..
                } => {
                    out.push(action_class(on_action));
                    out.push(action_class(off_action));
                }
                RowAction::BeginHotkey(_) => out.push(ActionClass::SetHotkey),
                RowAction::OpenChoice { .. } | RowAction::CancelPrintScreen | RowAction::None => {}
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

fn row_matches(row: &Row, needle: &str) -> bool {
    let matches = |text: &str| text.to_lowercase().contains(needle);
    matches(row.label.as_ref())
        || row.id.contains(needle)
        || row
            .description
            .as_deref()
            .is_some_and(|description| matches(description))
        || row.value.as_deref().is_some_and(matches)
}

// ---------------------------------------------------------------------------
// Cobertura de acciones (prueba «no se pierde ninguna opción»)
// ---------------------------------------------------------------------------

/// Una clase por variante de [`SettingsAction`], sin sus datos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActionClass {
    /// Tema.
    SetTheme,
    /// Idioma.
    SetLanguage,
    /// Entrada de inicio de Windows.
    SetStartup,
    /// Ocultar el panel.
    SetAutoHidePanel,
    /// Sonido al capturar.
    SetCaptureSound,
    /// Atajo.
    SetHotkey,
    /// Restablecer valores.
    ResetDefaults,
    /// Actualizar el historial.
    RefreshHistory,
    /// Retención.
    SetHistoryRetention,
    /// Vista previa de borrado.
    PreviewHistoryDelete,
    /// Confirmar limpieza.
    ConfirmHistoryCleanup,
    /// Usar Capturador con Impr Pant.
    UseCapturadorForPrintScreen,
    /// Revertir el ajuste de Impr Pant.
    RevertPrintScreen,
    /// Atajo alternativo.
    UseAlternateCaptureShortcut,
    /// Comprobar la entrega de Impr Pant.
    CheckPrintScreenDelivery,
    /// Reintentar la lectura o la entrega de Impr Pant.
    RetryPrintScreen,
    /// Volver a tomar Impr Pant actualizando el previo.
    RetakePrintScreen,
    /// Descartar el respaldo de Impr Pant.
    DiscardPrintScreenBackup,
    /// Cerrar.
    Close,
}

impl ActionClass {
    /// Todas las clases, una por variante existente de [`SettingsAction`].
    pub const ALL: [Self; 19] = [
        Self::SetTheme,
        Self::SetLanguage,
        Self::SetStartup,
        Self::SetAutoHidePanel,
        Self::SetCaptureSound,
        Self::SetHotkey,
        Self::ResetDefaults,
        Self::RefreshHistory,
        Self::SetHistoryRetention,
        Self::PreviewHistoryDelete,
        Self::ConfirmHistoryCleanup,
        Self::UseCapturadorForPrintScreen,
        Self::RevertPrintScreen,
        Self::UseAlternateCaptureShortcut,
        Self::CheckPrintScreenDelivery,
        Self::RetryPrintScreen,
        Self::RetakePrintScreen,
        Self::DiscardPrintScreenBackup,
        Self::Close,
    ];

    /// Nombre de la variante (mensajes de prueba y diagnóstico).
    pub fn id(self) -> &'static str {
        match self {
            Self::SetTheme => "SetTheme",
            Self::SetLanguage => "SetLanguage",
            Self::SetStartup => "SetStartup",
            Self::SetAutoHidePanel => "SetAutoHidePanel",
            Self::SetCaptureSound => "SetCaptureSound",
            Self::SetHotkey => "SetHotkey",
            Self::ResetDefaults => "ResetDefaults",
            Self::RefreshHistory => "RefreshHistory",
            Self::SetHistoryRetention => "SetHistoryRetention",
            Self::PreviewHistoryDelete => "PreviewHistoryDelete",
            Self::ConfirmHistoryCleanup => "ConfirmHistoryCleanup",
            Self::UseCapturadorForPrintScreen => "UseCapturadorForPrintScreen",
            Self::RevertPrintScreen => "RevertPrintScreen",
            Self::UseAlternateCaptureShortcut => "UseAlternateCaptureShortcut",
            Self::CheckPrintScreenDelivery => "CheckPrintScreenDelivery",
            Self::RetryPrintScreen => "RetryPrintScreen",
            Self::RetakePrintScreen => "RetakePrintScreen",
            Self::DiscardPrintScreenBackup => "DiscardPrintScreenBackup",
            Self::Close => "Close",
        }
    }
}

/// Clase de una acción, sin sus datos.
pub fn action_class(action: &SettingsAction) -> ActionClass {
    match action {
        SettingsAction::SetTheme(_) => ActionClass::SetTheme,
        SettingsAction::SetLanguage(_) => ActionClass::SetLanguage,
        SettingsAction::SetStartup(_) => ActionClass::SetStartup,
        SettingsAction::SetAutoHidePanel(_) => ActionClass::SetAutoHidePanel,
        SettingsAction::SetCaptureSound(_) => ActionClass::SetCaptureSound,
        SettingsAction::SetHotkey { .. } => ActionClass::SetHotkey,
        SettingsAction::ResetDefaults => ActionClass::ResetDefaults,
        SettingsAction::RefreshHistory => ActionClass::RefreshHistory,
        SettingsAction::SetHistoryRetention(_) => ActionClass::SetHistoryRetention,
        SettingsAction::PreviewHistoryDelete(_) => ActionClass::PreviewHistoryDelete,
        SettingsAction::ConfirmHistoryCleanup => ActionClass::ConfirmHistoryCleanup,
        SettingsAction::UseCapturadorForPrintScreen => ActionClass::UseCapturadorForPrintScreen,
        SettingsAction::RevertPrintScreen => ActionClass::RevertPrintScreen,
        SettingsAction::UseAlternateCaptureShortcut => ActionClass::UseAlternateCaptureShortcut,
        SettingsAction::CheckPrintScreenDelivery => ActionClass::CheckPrintScreenDelivery,
        SettingsAction::RetryPrintScreen => ActionClass::RetryPrintScreen,
        SettingsAction::RetakePrintScreen => ActionClass::RetakePrintScreen,
        SettingsAction::DiscardPrintScreenBackup => ActionClass::DiscardPrintScreenBackup,
        SettingsAction::Close => ActionClass::Close,
    }
}

// ---------------------------------------------------------------------------
// Estado de la vista (mínimo, inyectable)
// ---------------------------------------------------------------------------

/// Proveedor de texto por clave para **sobrescribir** una etiqueta. Devuelve
/// `None` si no conoce la clave; entonces manda el catálogo
/// [`crate::settings_texts`] o, en último término, el texto español de la vista.
///
/// Por defecto no hay proveedor: la vista usa `settings_texts` con [`Lang`]
/// (español si no se indica). Es el punto de inyección para un catálogo
/// alternativo, sin acoplar este módulo a `i18n`.
pub type TextProvider = Arc<dyn Fn(&str) -> Option<String> + Send + Sync + 'static>;

/// Texto resuelto de una fila: etiqueta, pista de una línea y detalle técnico.
///
/// La pista (`hint`) nunca supera [`MAX_DESCRIPTION_CHARS`]: si el catálogo
/// trae una más larga se descarta para no pintar párrafos. El detalle
/// (`detail`) es el único texto que puede ser largo y va al tooltip, nunca a la
/// fila.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowText {
    /// Etiqueta visible.
    pub label: Cow<'static, str>,
    /// Pista de una línea, si la hay.
    pub hint: Option<Cow<'static, str>>,
    /// Detalle técnico para el tooltip.
    pub detail: Option<Cow<'static, str>>,
}

/// Convierte el idioma de las preferencias en el del catálogo de textos.
pub fn lang_from(language: Language) -> Lang {
    match language {
        Language::Es => Lang::Es,
        Language::En => Lang::En,
    }
}

/// Estado mínimo de la vista: apartado, búsqueda y fila enfocada.
#[derive(Clone, Default)]
pub struct SettingsViewState {
    /// Apartado visible.
    pub section: Section,
    /// Filtro opcional (vacío = sin filtro).
    pub query: Option<String>,
    /// Fila enfocada por teclado, por índice del modelo visible.
    pub focused_row: Option<usize>,
    /// Idioma de las etiquetas y pistas (español por defecto).
    pub lang: Lang,
    /// Copia por fotograma de la elección abierta. La fuente de verdad es
    /// [`Settings::open_choice`]; [`view`] la copia aquí para que
    /// [`SettingsView::render_model`] conserve su firma.
    pub open_choice: Option<OpenChoice>,
    text: Option<TextProvider>,
}

impl fmt::Debug for SettingsViewState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SettingsViewState")
            .field("section", &self.section)
            .field("query", &self.query)
            .field("focused_row", &self.focused_row)
            .field("lang", &self.lang)
            .field("open_choice", &self.open_choice)
            .field("text", &self.text.is_some())
            .finish()
    }
}

impl SettingsViewState {
    /// Estado del apartado dado, sin filtro ni foco.
    pub fn new(section: Section) -> Self {
        Self {
            section,
            ..Self::default()
        }
    }

    /// Añade o sustituye el filtro de búsqueda.
    pub fn with_query(mut self, query: impl Into<String>) -> Self {
        self.query = Some(query.into());
        self
    }

    /// Fija el idioma de los textos (por defecto, español).
    pub fn with_language(mut self, lang: Lang) -> Self {
        self.lang = lang;
        self
    }

    /// Copia la elección abierta del estado del panel para este fotograma.
    pub fn with_open_choice(mut self, open: Option<OpenChoice>) -> Self {
        self.open_choice = open;
        self
    }

    /// Inyecta un proveedor de textos que sobrescribe etiquetas del catálogo.
    pub fn with_text(mut self, provider: TextProvider) -> Self {
        self.text = Some(provider);
        self
    }

    /// Texto de una fila con clave: etiqueta, pista y detalle.
    ///
    /// Orden de resolución: proveedor inyectado → catálogo
    /// [`crate::settings_texts`] con [`Self::lang`] → `fallback_es`. La pista y
    /// el detalle solo salen del catálogo; nunca se inventan.
    pub fn text_of(&self, key: &'static str, fallback_es: &'static str) -> RowText {
        let entry = settings_texts::get(key);
        let override_label = self
            .text
            .as_ref()
            .and_then(|provider| provider(key))
            .filter(|text| !text.is_empty())
            .map(Cow::Owned);
        let label = match (override_label, entry) {
            (Some(label), _) => label,
            (None, Some(entry)) => Cow::Borrowed(entry.label(self.lang)),
            (None, None) => Cow::Borrowed(fallback_es),
        };
        let hint = entry
            .and_then(|entry| entry.hint(self.lang))
            .filter(|hint| hint.chars().count() <= MAX_DESCRIPTION_CHARS)
            .map(Cow::Borrowed);
        let detail = entry.map(|entry| Cow::Borrowed(entry.detail(self.lang)));
        RowText {
            label,
            hint,
            detail,
        }
    }

    /// Mueve el foco a la fila siguiente dentro de `len` filas.
    pub fn focus_next(&mut self, len: usize) {
        if len == 0 {
            self.focused_row = None;
            return;
        }
        self.focused_row = Some(match self.focused_row {
            Some(index) => (index + 1).min(len - 1),
            None => 0,
        });
    }

    /// Mueve el foco a la fila anterior dentro de `len` filas.
    pub fn focus_prev(&mut self) {
        self.focused_row = Some(match self.focused_row {
            Some(index) => index.saturating_sub(1),
            None => 0,
        });
    }

    /// Foco en la primera fila.
    pub fn focus_first(&mut self) {
        self.focused_row = Some(0);
    }

    /// Foco en la última fila de `len`.
    pub fn focus_last(&mut self, len: usize) {
        self.focused_row = len.checked_sub(1);
    }

    /// Quita el foco.
    pub fn clear_focus(&mut self) {
        self.focused_row = None;
    }
}

// ---------------------------------------------------------------------------
// Tokens resueltos para pintar
// ---------------------------------------------------------------------------

/// Paleta, métricas y grosor de hilo ya resueltos para un fotograma.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Paleta oscura o clara de [`crate::panel_theme`].
    pub palette: Palette,
    /// Espaciado y radios dependientes del DPI.
    pub metrics: Metrics,
    /// Grosor de un píxel físico, en puntos.
    pub hairline: f32,
}

impl Look {
    /// Vista Rune: Rune ya escala en puntos, así que las medidas no se
    /// multiplican; solo el hilo se corrige para medir 1 px físico.
    pub fn in_points(dark: bool, scale: f32) -> Self {
        Self {
            palette: panel_theme::palette(dark),
            metrics: Metrics::new(1.0),
            hairline: hairline_points(scale),
        }
    }

    /// Render fuera de Rune (pruebas o capturas headless): las medidas se
    /// escalan con `scale` como haría un monitor de ese DPI.
    pub fn for_theme(dark: bool, scale: f32) -> Self {
        Self {
            palette: panel_theme::palette(dark),
            metrics: Metrics::new(scale),
            hairline: hairline_points(scale),
        }
    }
}

/// Grosor en puntos que mide un píxel físico a la escala dada.
fn hairline_points(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        (1.0 / scale).clamp(0.25, 2.0)
    } else {
        1.0
    }
}

/// Superficie de tarjeta: el token opaco de la paleta (contraste medido en
/// `panel_theme`); no se mezcla blanco en espacio lineal.
fn card_fill(palette: Palette) -> Color {
    palette.card_fill
}

/// Superficie de la barra lateral.
///
/// Usa la misma superficie que el contenido y se separa con el hilo vertical:
/// un lateral más claro que `surface` en tema oscuro dejaría la píldora de
/// foco sin margen para llegar a 3:1 y a la vez mantener el texto a 4.5:1.
fn sidebar_fill(palette: Palette) -> Color {
    palette.surface
}

/// Fondo de la fila enfocada: la misma píldora suave de acento que la fila
/// seleccionada, para que foco y selección no usen dos estilos distintos.
fn focused_fill(palette: Palette) -> Color {
    palette.focus_fill
}

/// Tiñe `el` con la tinta del foco solo mientras la fila `row` tiene foco de
/// teclado.
///
/// La píldora de foco es la misma que la de la fila seleccionada, así que el
/// texto usa el color normal del tema ([`Palette::focus_text`], igual a
/// `text`). `group_focus_within` ata el tinte a la fila enfocada (no al
/// puntero) y `group_motion` hace que el color siga esa pista de foco en lugar
/// del hover del ratón.
fn focus_tint(el: El, row: &str, palette: Palette) -> El {
    el.group_color(palette.focus_text)
        .group_focus_within(row.to_string())
        .group_motion(Anim::INSTANT, Anim::INSTANT)
}

/// Igual que [`focus_tint`], pero para iconos: el foco comparte el acento de
/// la fila seleccionada.
fn focus_icon_tint(el: El, row: &str, palette: Palette) -> El {
    el.group_color(palette.accent)
        .group_focus_within(row.to_string())
        .group_motion(Anim::INSTANT, Anim::INSTANT)
}

/// Relleno del apartado activo en la barra lateral: la misma píldora suave que
/// el foco de teclado.
fn active_nav_fill(palette: Palette) -> Color {
    palette.focus_fill
}

// ---------------------------------------------------------------------------
// Claves de elemento
// ---------------------------------------------------------------------------

/// Clave de la entrada de la barra lateral.
pub fn nav_key(section: Section) -> String {
    format!("ajustes-nav-{}", section.id())
}

/// Clave de una fila.
pub fn row_key(section: Section, id: &str) -> String {
    format!("ajustes-{}-{id}", section.id())
}

/// Clave de la página de contenido.
pub fn pane_key(section: Section) -> String {
    format!("ajustes-pane-{}", section.id())
}
// ---------------------------------------------------------------------------
// Construcción del modelo
// ---------------------------------------------------------------------------

fn section_key(section: Section) -> &'static str {
    match section.canonical() {
        Section::General => "settings.section.general",
        Section::Capturas => "settings.section.captures",
        Section::Archivos => "settings.section.files",
        Section::Apariencia | Section::Atajos | Section::Historial | Section::Privacidad => {
            unreachable!()
        }
    }
}

fn section_icon(section: Section) -> IconRef {
    match section.canonical() {
        Section::General => IconRef::Settings,
        // No hay icono de teclado en el catálogo: la cámara sigue identificando
        // los atajos de captura.
        Section::Capturas => IconRef::Camera,
        Section::Archivos => IconRef::Folder,
        Section::Apariencia | Section::Atajos | Section::Historial | Section::Privacidad => {
            unreachable!()
        }
    }
}

/// Fila con clave del catálogo (\`settings.<apartado>.<id>\`).
///
/// La etiqueta, la pista y el detalle salen de \`settings_texts\`; \`fallback_es\`
/// solo se usa si la clave desapareciera del catálogo.
fn base_row(
    state: &SettingsViewState,
    id: &'static str,
    key: &'static str,
    icon: IconRef,
    fallback_es: &'static str,
) -> Row {
    let text = state.text_of(key, fallback_es);
    row_with_text(id, key, icon, text)
}

/// Fila cuya etiqueta sale solo del catálogo: no repite el literal en la vista,
/// así `settings_texts` es la única fuente de verdad (la prueba de catálogo
/// garantiza que la clave existe en los dos idiomas).
fn catalog_row(
    state: &SettingsViewState,
    id: &'static str,
    key: &'static str,
    icon: IconRef,
) -> Row {
    base_row(state, id, key, icon, settings_texts::label(key, Lang::Es))
}

/// Pistas visibles que se conservan en toda la vista (la regla es ≤ 3).
///
/// Estilo Hex: título corto y valor a la derecha. Un subtítulo solo sobrevive
/// cuando lleva un dato que el valor no puede mostrar y renombrar la fila no
/// bastaría; el resto de pistas del catálogo siguen disponibles para el
/// tooltip y la documentación, pero no se pintan bajo el título.
const VISIBLE_HINTS: [&str; 1] = ["confirmar"];

/// Pista que se pinta bajo el título: solo las tres documentadas.
fn visible_hint(id: &str, hint: Option<Cow<'static, str>>) -> Option<Cow<'static, str>> {
    hint.filter(|_| VISIBLE_HINTS.contains(&id))
}

fn row_with_text(id: &'static str, key: &'static str, icon: IconRef, text: RowText) -> Row {
    Row {
        id,
        icon,
        label: text.label,
        label_key: key,
        description: visible_hint(id, text.hint),
        value: None,
        control: Control::Static,
        action: RowAction::None,
        enabled: true,
        tooltip: text.detail.map(Cow::into_owned),
    }
}

/// Texto de un botón del modelo (no hay claves de botón en el catálogo).
fn button_label(
    state: &SettingsViewState,
    es: &'static str,
    en: &'static str,
) -> Cow<'static, str> {
    Cow::Borrowed(match state.lang {
        Lang::Es => es,
        Lang::En => en,
    })
}

/// Etiqueta de un estado del catálogo (\`settings.status.*\`, \`settings.retention.*\`).
fn ui_label(state: &SettingsViewState, key: &'static str, fallback_es: &'static str) -> String {
    state.text_of(key, fallback_es).label.into_owned()
}

/// Estado de registro de atajos compuesto por el anfitrión (`ui.rs`), traducido.
///
/// El anfitrión entrega una frase en español con los recuentos y, si los hay,
/// los rechazos (`campo (combinación): estado; motivo`). La vista traduce la
/// parte fija y las etiquetas de campo; los recuentos, las combinaciones y el
/// mensaje de Windows se dejan tal cual: son datos, no texto de la vista.
fn hotkey_status_text(state: &SettingsViewState, raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    if raw == "Registro de atajos: sin comprobar." {
        return match state.lang {
            Lang::Es => raw.to_string(),
            Lang::En => "Shortcut registration: not checked.".to_string(),
        };
    }
    if raw == "No hay atajos configurados." {
        return match state.lang {
            Lang::Es => raw.to_string(),
            Lang::En => "No shortcuts configured.".to_string(),
        };
    }
    // El anfitrión ya redacta en español: en español no se reescribe nada.
    if state.lang == Lang::Es {
        return raw.to_string();
    }
    // Formato nuevo de HK-ATOMIC-01/UI-01: cabecera cualificada por entrega y,
    // después, una línea por atajo rechazado.
    if let Some(text) = hotkey_headline_text(state, raw) {
        return text;
    }
    // Compatibilidad con los formatos antiguos del anfitrión.
    if let Some(rest) = raw.strip_prefix("Registro aceptado por Windows: ")
        && let Some((counts, tail)) = rest.split_once(" atajos.")
        && let Some((accepted, total)) = counts.split_once('/')
    {
        let mut text = format!("Accepted by Windows: {accepted}/{total} shortcuts.");
        let tail = hotkey_rejections(state, tail.trim());
        if !tail.is_empty() {
            text.push(' ');
            text.push_str(&tail);
        }
        return text;
    }
    if let Some(rest) = raw.strip_prefix("No se pudo registrar ")
        && let Some((counts, tail)) = rest.split_once(" atajos. ")
        && let Some((failed, total)) = counts.split_once(" de ")
    {
        return hotkey_failure_text(state, failed, total, tail);
    }
    raw.to_string()
}

/// Traduce la cabecera nueva conservando recuentos, campos, combinaciones,
/// motivos y estado de entrega. `None` si no es ese formato.
fn hotkey_headline_text(state: &SettingsViewState, raw: &str) -> Option<String> {
    let (accepted, rest) = if let Some(rest) = raw.strip_prefix("Windows aceptó ") {
        (true, rest)
    } else if let Some(rest) = raw.strip_prefix("Windows rechazó ") {
        (false, rest)
    } else {
        return None;
    };
    let (counts, mut tail) = rest.split_once(" registros.")?;
    let counts = counts.replace(" de ", " of ");
    let mut text = if accepted {
        format!("Windows accepted {counts} registrations.")
    } else {
        format!("Windows refused {counts} registrations.")
    };
    tail = tail.trim_start();
    if let Some(rest) = tail.strip_prefix("Ojo: ") {
        let (blocking, rest) = rest.split_once("; Capturador no la verá.")?;
        let blocking =
            hotkey_rejections(state, blocking).replace(" la recibe ", " is received by ");
        text.push_str(&format!(
            " Warning: {blocking}; Capturador will not receive it."
        ));
        tail = rest.trim_start();
    } else if let Some(rest) = tail.strip_prefix("Entrega comprobada en ") {
        let (delivered, rest) = rest.split_once("; el resto sin verificar.")?;
        let delivered = delivered.replace(" de ", " of ");
        text.push_str(&format!(
            " Delivery verified in {delivered}; the rest unverified."
        ));
        tail = rest.trim_start();
    } else if let Some(rest) = tail.strip_prefix(DELIVERY_UNVERIFIED_NOTE) {
        text.push_str(" Key delivery is not verified.");
        tail = rest.trim_start();
    }
    if !tail.is_empty() {
        text.push(' ');
        text.push_str(&failure_summaries_text(state, tail));
    }
    Some(text)
}

/// Líneas de atajo rechazado que añade `ui.rs`: traduce las palabras fijas y
/// las etiquetas de campo; combinación, motivo y salida se conservan.
fn failure_summaries_text(state: &SettingsViewState, tail: &str) -> String {
    let (summaries, has_advice) = match tail.strip_suffix(HOTKEY_FAILURE_ADVICE) {
        Some(summaries) => (summaries.trim_end(), true),
        None => (tail, false),
    };
    let mut text = hotkey_rejections(state, summaries)
        .replace("): no registrado; ", "): not registered; ")
        .replace("; Windows no lo aceptó.", "; Windows did not accept it.");
    if has_advice {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(
            "Try another combination in Settings → Shortcuts or close the app using that shortcut.",
        );
    }
    text
}

/// Cierre fijo del estado de fallo que compone `ui.rs`.
const HOTKEY_FAILURE_ADVICE: &str =
    "Prueba otra combinación en Ajustes → Atajos o cierra la aplicación que use ese atajo.";

/// Traduce al inglés la frase de fallo conservando recuentos, combinaciones y
/// motivos (los redacta el anfitrión o Windows y no se interpretan).
fn hotkey_failure_text(state: &SettingsViewState, failed: &str, total: &str, tail: &str) -> String {
    let summaries = failure_summaries_text(state, tail);
    let mut text = format!("Could not register {failed} of {total} shortcuts.");
    if !summaries.is_empty() {
        text.push(' ');
        text.push_str(&summaries);
    }
    text
}

/// Sustituye en los rechazos las etiquetas de campo en español por las del
/// idioma activo. El texto del error de Windows se conserva: es un dato.
fn hotkey_rejections(state: &SettingsViewState, tail: &str) -> String {
    if state.lang == Lang::Es {
        return tail.to_string();
    }
    let mut text = tail.to_string();
    // De la etiqueta más larga a la más corta: una etiqueta puede ser
    // prefijo de otra y no debe sustituirse dentro de ella.
    let mut pairs: Vec<(&str, &str)> = HotkeyField::ALL
        .iter()
        .map(|field| {
            (
                settings_texts::label(hotkey_row_key(*field), Lang::Es),
                settings_texts::label(hotkey_row_key(*field), state.lang),
            )
        })
        .collect();
    pairs.sort_by_key(|(es, _)| std::cmp::Reverse(es.chars().count()));
    for (es, en) in pairs {
        text = text.replace(es, en);
    }
    text
}

fn choices(pairs: Vec<(String, SettingsAction)>) -> Vec<ChoiceItem> {
    pairs
        .into_iter()
        .map(|(label, action)| ChoiceItem { label, action })
        .collect()
}

fn language_choice(language: Language) -> (Vec<ChoiceItem>, usize) {
    let items = choices(vec![
        (
            "Español".to_string(),
            SettingsAction::SetLanguage(Language::Es),
        ),
        (
            "English".to_string(),
            SettingsAction::SetLanguage(Language::En),
        ),
    ]);
    let selected = Language::ALL
        .iter()
        .position(|candidate| *candidate == language)
        .unwrap_or(0);
    (items, selected)
}

fn theme_choice(theme: Theme, lang: Lang) -> (Vec<ChoiceItem>, usize) {
    let (dark, light, system) = match lang {
        Lang::Es => ("Oscuro", "Claro", "Sistema"),
        Lang::En => ("Dark", "Light", "System"),
    };
    let items = choices(vec![
        (dark.to_string(), SettingsAction::SetTheme(Theme::Dark)),
        (light.to_string(), SettingsAction::SetTheme(Theme::Light)),
        (system.to_string(), SettingsAction::SetTheme(Theme::System)),
    ]);
    let selected = match theme {
        Theme::Dark => 0,
        Theme::Light => 1,
        Theme::System => 2,
    };
    (items, selected)
}

/// Campo numérico opcional de [`HistoryRetention`] editado como lista.
#[derive(Clone, Copy)]
enum RetentionField {
    Age,
    Entries,
    TotalMb,
}

impl RetentionField {
    fn get(self, retention: HistoryRetention) -> Option<u32> {
        match self {
            Self::Age => retention.max_age_days,
            Self::Entries => retention.max_entries,
            Self::TotalMb => retention.max_total_mb,
        }
    }

    fn set(self, retention: &mut HistoryRetention, value: Option<u32>) {
        match self {
            Self::Age => retention.max_age_days = value,
            Self::Entries => retention.max_entries = value,
            Self::TotalMb => retention.max_total_mb = value,
        }
    }

    fn label(self, state: &SettingsViewState, value: Option<u32>) -> String {
        match (self, value) {
            (Self::Age, None) => ui_label(state, "settings.retention.never", "Nunca"),
            (_, None) => ui_label(state, "settings.retention.no_limit", "Sin límite"),
            (Self::Age, Some(days)) => match state.lang {
                Lang::Es => format!("{days} días"),
                Lang::En => format!("{days} days"),
            },
            (Self::Entries, Some(entries)) => match state.lang {
                Lang::Es => format!("{entries} entradas"),
                Lang::En => format!("{entries} entries"),
            },
            (Self::TotalMb, Some(mb)) => format!("{mb} MB"),
        }
    }
}

fn retention_choice(
    state: &SettingsViewState,
    base: HistoryRetention,
    field: RetentionField,
    presets: &[Option<u32>],
) -> (Vec<ChoiceItem>, usize) {
    let current = field.get(base);
    let mut values = presets.to_vec();
    if !values.contains(&current) {
        values.push(current);
    }
    let selected = values
        .iter()
        .position(|value| *value == current)
        .unwrap_or(0);
    let items = values
        .into_iter()
        .map(|value| {
            let mut next = base;
            field.set(&mut next, value);
            ChoiceItem {
                label: field.label(state, value),
                action: SettingsAction::SetHistoryRetention(next),
            }
        })
        .collect();
    (items, selected)
}

fn keep_latest_choice(
    state: &SettingsViewState,
    base: HistoryRetention,
) -> (Vec<ChoiceItem>, usize) {
    let mut values = vec![0, 5, 20, 50];
    if !values.contains(&base.keep_latest) {
        values.push(base.keep_latest);
    }
    values.sort_unstable();
    let selected = values
        .iter()
        .position(|value| *value == base.keep_latest)
        .unwrap_or(0);
    let items = values
        .into_iter()
        .map(|value| {
            let mut next = base;
            next.keep_latest = value;
            ChoiceItem {
                label: if value == 0 {
                    ui_label(state, "settings.retention.not_forced", "No forzar")
                } else {
                    match state.lang {
                        Lang::Es => format!("{value} más recientes"),
                        Lang::En => format!("Newest {value}"),
                    }
                },
                action: SettingsAction::SetHistoryRetention(next),
            }
        })
        .collect();
    (items, selected)
}

fn hotkey_row_key(field: HotkeyField) -> &'static str {
    match field {
        HotkeyField::Capture => "settings.hotkeys.capture",
        HotkeyField::SessionToggle => "settings.hotkeys.session_toggle",
        HotkeyField::SessionFinish => "settings.hotkeys.session_finish",
        HotkeyField::SaveBatch => "settings.hotkeys.save_batch",
        HotkeyField::CaptureFallback => "settings.capture.fallback_custom",
    }
}

fn hotkey_icon(field: HotkeyField) -> IconRef {
    match field {
        HotkeyField::Capture => IconRef::Camera,
        HotkeyField::SessionToggle => IconRef::Session,
        HotkeyField::SessionFinish => IconRef::Stop,
        HotkeyField::SaveBatch => IconRef::Save,
        HotkeyField::CaptureFallback => IconRef::Session,
    }
}

fn card(
    id: &'static str,
    state: &SettingsViewState,
    title_es: &'static str,
    title_en: &'static str,
    rows: Vec<Row>,
) -> Card {
    Card {
        id,
        title: Cow::Borrowed(match state.lang {
            Lang::Es => title_es,
            Lang::En => title_en,
        }),
        title_key: "",
        rows,
        note: None,
    }
}

fn general_cards(s: &Settings, state: &SettingsViewState) -> Vec<Card> {
    let prefs = s.preferences();
    let status = s.status();

    let (language_items, language_current) = language_choice(prefs.language);
    let (theme_items, theme_current) = theme_choice(prefs.theme, state.lang);
    let app = vec![
        base_row(
            state,
            "idioma",
            "settings.general.language",
            IconRef::Info,
            "Idioma",
        )
        .choice(language_items, language_current),
        base_row(
            state,
            "tema",
            "settings.appearance.theme",
            IconRef::Monitor,
            "Tema",
        )
        .choice(theme_items, theme_current),
        base_row(
            state,
            "inicio-sesion",
            "settings.general.startup",
            IconRef::Session,
            "Iniciar con Windows",
        )
        .toggle(
            status.startup_enabled,
            SettingsAction::SetStartup(true),
            SettingsAction::SetStartup(false),
        ),
        catalog_row(
            state,
            "auto-ocultar",
            "settings.general.autohide",
            IconRef::Hide,
        )
        .toggle(
            prefs.auto_hide_panel,
            SettingsAction::SetAutoHidePanel(true),
            SettingsAction::SetAutoHidePanel(false),
        ),
        base_row(
            state,
            "sonido",
            "settings.general.capture_sound",
            IconRef::Camera,
            "Sonido al capturar",
        )
        .toggle(
            prefs.capture_sound,
            SettingsAction::SetCaptureSound(true),
            SettingsAction::SetCaptureSound(false),
        ),
        base_row(
            state,
            "restablecer",
            "settings.general.reset",
            IconRef::Spinner,
            "Restablecer valores",
        )
        .button(
            button_label(state, "Restablecer", "Reset"),
            SettingsAction::ResetDefaults,
            true,
            true,
        ),
    ];

    vec![card("app", state, "Aplicación", "Application", app)]
}

/// ¿Hay que enseñar la nota de estado de atajos? Se decide con datos de las
/// preferencias (algún campo vacío o dos campos con la misma combinación),
/// nunca leyendo el texto que compone el anfitrión. El registro real de
/// Windows no está estructurado en `RuntimeStatus`: si el anfitrión quiere
/// avisar de un rechazo sin conflicto local, debe exponer un booleano
/// (ver informe TXT-02/HOV-01).
fn shortcut_needs_attention(s: &Settings) -> bool {
    let hotkeys = &s.preferences().hotkeys;
    HotkeyField::ALL
        .iter()
        .any(|field| field.get(hotkeys).trim().is_empty())
        || !crate::preferences::find_conflicts(hotkeys).is_empty()
}

/// Presets cortos de la alternativa de captura, en orden de recomendación.
///
/// Se evitan `Ctrl+Alt+A` (conflicto conocido con QQ/WeChat) y `Ctrl+Mayús+X`
/// (ocupada con error 1409 en el equipo de referencia). El grabador permite
/// cualquier otra.
const CAPTURE_FALLBACK_PRESETS: [&str; 4] =
    ["Ctrl+Alt+C", "Ctrl+Alt+X", "Ctrl+Mayús+C", "Ctrl+Alt+F9"];

fn same_chord_text(first: &str, second: &str) -> bool {
    match (
        crate::hotkey_host::Chord::parse(first),
        crate::hotkey_host::Chord::parse(second),
    ) {
        (Ok(first), Ok(second)) => first == second,
        _ => first.trim().eq_ignore_ascii_case(second.trim()),
    }
}

fn fallback_choice(prefs: &crate::preferences::Preferences) -> (Vec<ChoiceItem>, usize) {
    let current = prefs.hotkeys.capture_fallback.clone();
    let mut values: Vec<String> = CAPTURE_FALLBACK_PRESETS
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    if !values.iter().any(|value| same_chord_text(value, &current)) {
        values.push(current.clone());
    }
    let selected = values
        .iter()
        .position(|value| same_chord_text(value, &current))
        .unwrap_or(0);
    let items = values
        .into_iter()
        .map(|value| ChoiceItem {
            label: value.clone(),
            action: SettingsAction::SetHotkey {
                field: HotkeyField::CaptureFallback,
                value,
            },
        })
        .collect();
    (items, selected)
}

fn capture_card(s: &Settings, state: &SettingsViewState) -> Card {
    let prefs = s.preferences();
    let using_printscreen = prefs.hotkeys.capture_uses_printscreen();
    let capturing = s.capturing();
    let mut rows = vec![
        base_row(
            state,
            "capture",
            "settings.capture.shortcut",
            IconRef::Camera,
            "Capturar",
        )
        .hotkey(
            HotkeyField::Capture,
            prefs.hotkeys.capture.clone(),
            capturing == Some(HotkeyField::Capture),
        ),
        // Interruptor derivado: no hay un booleano aparte. ON = Impr Pant;
        // OFF = la alternativa persistida.
        base_row(
            state,
            "capture-printscreen",
            "settings.capture.use_printscreen",
            IconRef::Camera,
            "Usar Impr Pant",
        )
        .toggle(
            using_printscreen,
            SettingsAction::SetHotkey {
                field: HotkeyField::Capture,
                value: "Impr Pant".into(),
            },
            SettingsAction::SetHotkey {
                field: HotkeyField::Capture,
                value: prefs.hotkeys.capture_fallback.clone(),
            },
        ),
    ];
    let (items, selected) = fallback_choice(prefs);
    rows.push(
        base_row(
            state,
            "capture-fallback",
            "settings.capture.fallback",
            IconRef::Session,
            "Alternativa si Impr Pant no está disponible",
        )
        .choice(items, selected),
    );
    rows.push(
        base_row(
            state,
            "capture-fallback-custom",
            "settings.capture.fallback_custom",
            IconRef::Session,
            "Otra alternativa",
        )
        .hotkey(
            HotkeyField::CaptureFallback,
            prefs.hotkeys.capture_fallback.clone(),
            capturing == Some(HotkeyField::CaptureFallback),
        ),
    );
    let mut card = card(
        "capture",
        state,
        "Atajo de captura",
        "Capture shortcut",
        rows,
    );
    card.note = Some(Cow::Owned(ui_label(
        state,
        "settings.capture.warning",
        "Con Impr Pant, Recortes deja de abrirse con esa tecla mientras Capturador esté abierto. Win+Mayús+S sigue funcionando; Windows puede pedir cerrar sesión.",
    )));
    card
}

fn combos_card(s: &Settings, state: &SettingsViewState) -> Card {
    let prefs = s.preferences();
    let mut combos = Vec::new();
    // Capturar vive en la tarjeta «Atajo de captura»: aquí no se repite para
    // que una sección nunca tenga dos filas con la misma etiqueta ni la misma
    // clave de elemento.
    for field in HotkeyField::ALL
        .into_iter()
        .filter(|field| *field != HotkeyField::Capture)
    {
        let value = field.get(&prefs.hotkeys).to_owned();
        let capturing = s.capturing() == Some(field);
        combos.push(
            base_row(
                state,
                field.id(),
                hotkey_row_key(field),
                hotkey_icon(field),
                field.label(),
            )
            .hotkey(field, value, capturing),
        );
    }
    // El apartado ya se titula «Atajos de teclado»: la tarjeta no lo repite.
    let mut shortcuts = card("combos", state, "Combinaciones", "Combinations", combos);
    if shortcut_needs_attention(s) {
        // El estado de registro no es una fila: se pinta como nota de la
        // tarjeta, junto a los atajos que sí se pueden cambiar.
        let status = hotkey_status_text(state, &s.status().hotkey_status);
        let status = if status.trim().is_empty() {
            ui_label(
                state,
                "settings.status.hotkey_pending",
                "Pendiente de la app",
            )
        } else {
            status
        };
        shortcuts.note = Some(Cow::Owned(status));
    }
    shortcuts
}

/// Texto corto del estado del ajuste de Windows.
fn printscreen_status_text(state: &SettingsViewState, status: &RuntimeStatus) -> String {
    use crate::printscreen::Summary;
    match status.printscreen_summary {
        Some(Summary::Snipping) => ui_label(
            state,
            "settings.printscreen.status.snipping",
            "Impr Pant abre Recortes",
        ),
        Some(Summary::Capturador) => ui_label(
            state,
            "settings.printscreen.status.capturador",
            "Impr Pant es de Capturador",
        ),
        Some(Summary::Undefined) => ui_label(
            state,
            "settings.printscreen.status.undefined",
            "Sin definir (usa Recortes)",
        ),
        Some(Summary::Unreadable) => {
            let raw = status.printscreen_status.trim();
            if raw.is_empty() {
                ui_label(
                    state,
                    "settings.printscreen.status.unreadable",
                    "No se pudo leer",
                )
            } else {
                raw.to_string()
            }
        }
        None => ui_label(
            state,
            "settings.printscreen.status.unknown",
            "Sin consultar",
        ),
    }
}

fn printscreen_delivery_text(
    state: &SettingsViewState,
    status: &RuntimeStatus,
    using_printscreen: bool,
) -> String {
    if !using_printscreen {
        return ui_label(
            state,
            "settings.printscreen.delivery.not_applicable",
            "El atajo no es Impr Pant",
        );
    }
    if status.printscreen_registration_failed {
        return ui_label(
            state,
            "settings.printscreen.delivery.unregistered",
            "Atajo no registrado",
        );
    }
    match status.printscreen_delivery {
        PrintScreenDelivery::Unknown => ui_label(
            state,
            "settings.printscreen.delivery.unverified",
            "Registro aceptado; sin verificar",
        ),
        PrintScreenDelivery::Waiting => ui_label(
            state,
            "settings.printscreen.delivery.press",
            "Esperando la tecla (15 s)",
        ),
        PrintScreenDelivery::Verified => ui_label(
            state,
            "settings.printscreen.delivery.verified",
            "Entrega verificada",
        ),
        PrintScreenDelivery::Timeout => ui_label(
            state,
            "settings.printscreen.delivery.timeout",
            "No verificada en 15 s",
        ),
    }
}

fn origin_text(state: &SettingsViewState, status: &RuntimeStatus) -> String {
    use crate::preferences::PrintScreenOrigin;
    let key = match status.printscreen_origin {
        Some(PrintScreenOrigin::Installer) => "settings.printscreen.origin.installer",
        Some(PrintScreenOrigin::AppStartup | PrintScreenOrigin::AppSettings) => {
            "settings.printscreen.origin.app"
        }
        Some(PrintScreenOrigin::LegacyInstaller) => "settings.printscreen.origin.legacy_installer",
        Some(PrintScreenOrigin::LegacyPreferences) => {
            "settings.printscreen.origin.legacy_preferences"
        }
        None => "settings.printscreen.origin.unknown",
    };
    ui_label(state, key, "origen desconocido")
}

fn printscreen_backup_text(state: &SettingsViewState, status: &RuntimeStatus) -> String {
    if !status.printscreen_can_revert {
        return ui_label(state, "settings.printscreen.backup.none", "Sin respaldo");
    }
    if status.printscreen_backup_incomplete {
        return ui_label(
            state,
            "settings.printscreen.backup.incomplete",
            "Respaldo incompleto",
        );
    }
    let origin = origin_text(state, status);
    if status.printscreen_was_present {
        let Some(previous) = status.printscreen_previous else {
            return ui_label(
                state,
                "settings.printscreen.backup.incomplete",
                "Respaldo incompleto",
            );
        };
        format!(
            "{} · {origin}",
            ui_label(
                state,
                "settings.printscreen.backup.present",
                "Valor anterior: {value}"
            )
            .replace("{value}", &previous.to_string())
        )
    } else {
        format!(
            "{} · {origin}",
            ui_label(
                state,
                "settings.printscreen.backup.absent",
                "No existía antes"
            )
        )
    }
}

fn printscreen_card(s: &Settings, state: &SettingsViewState) -> Card {
    let status = s.status();
    let phase = s.printscreen_phase();
    let blocked = phase == PrintScreenPhase::Blocked || s.printscreen_policy_blocked();
    let using_printscreen = s.preferences().hotkeys.capture_uses_printscreen();
    let confirm = s.printscreen_confirm();
    let backup = status.printscreen_can_revert;
    let mismatch = status.printscreen_mismatch;
    let incomplete = status.printscreen_backup_incomplete;
    let registration_failed = status.printscreen_registration_failed;
    let unreadable = status.printscreen_summary == Some(crate::printscreen::Summary::Unreadable);
    let delivery = status.printscreen_delivery;

    let state_text = if blocked {
        ui_label(
            state,
            "settings.printscreen.status.blocked",
            "Bloqueado por política",
        )
    } else {
        printscreen_status_text(state, status)
    };
    let mut rows = vec![
        base_row(
            state,
            "printscreen-estado",
            "settings.printscreen.state",
            IconRef::Monitor,
            "Estado",
        )
        .static_value(state_text),
        base_row(
            state,
            "printscreen-entrega",
            "settings.printscreen.delivery",
            IconRef::Session,
            "Entrega",
        )
        .static_value(printscreen_delivery_text(state, status, using_printscreen)),
        base_row(
            state,
            "printscreen-respaldo",
            "settings.printscreen.backup",
            IconRef::Save,
            "Respaldo",
        )
        .static_value(printscreen_backup_text(state, status)),
    ];

    if mismatch {
        let detail = settings_texts::detail("settings.printscreen.mismatch", state.lang)
            .unwrap_or("El ajuste actual no es el que escribió Capturador.");
        let detail = detail
            .replace("{current}", &describe_optional(status.printscreen_current))
            .replace("{written}", &describe_optional(status.printscreen_written));
        rows.push(
            base_row(
                state,
                "printscreen-aviso",
                "settings.printscreen.mismatch",
                IconRef::Info,
                "Cambiado por otro",
            )
            .static_value(detail),
        );
    }

    if registration_failed {
        rows.push(
            base_row(
                state,
                "printscreen-ocupado",
                "settings.printscreen.status.occupied",
                IconRef::Info,
                "Atajo ocupado",
            )
            .static_value(s.preferences().hotkeys.capture.clone()),
        );
    }

    // Tomar: solo si el valor actual no es 0, no hay respaldo propio y nada
    // bloquea el registro. Un 0 ajeno no se reclama.
    let can_take = matches!(
        status.printscreen_summary,
        Some(crate::printscreen::Summary::Snipping | crate::printscreen::Summary::Undefined)
    ) && !backup
        && !blocked
        && !registration_failed;
    if can_take {
        let label = if confirm == Some(PrintScreenConfirm::Disable) {
            Cow::Owned(ui_label(
                state,
                "settings.printscreen.action.confirm",
                "Confirmar",
            ))
        } else {
            Cow::Owned(ui_label(
                state,
                "settings.printscreen.action.take",
                "Usar Capturador",
            ))
        };
        rows.push(
            base_row(
                state,
                "printscreen-tomar",
                "settings.printscreen.action.take",
                IconRef::Camera,
                "Usar Capturador",
            )
            .button(
                label,
                SettingsAction::UseCapturadorForPrintScreen,
                true,
                false,
            ),
        );
    }

    if backup && !incomplete && !mismatch {
        let label = if confirm == Some(PrintScreenConfirm::Restore) {
            Cow::Owned(ui_label(
                state,
                "settings.printscreen.action.confirm",
                "Confirmar",
            ))
        } else {
            Cow::Owned(ui_label(
                state,
                "settings.printscreen.action.restore",
                "Restaurar ajuste",
            ))
        };
        rows.push(
            base_row(
                state,
                "printscreen-restaurar",
                "settings.printscreen.action.restore",
                IconRef::Spinner,
                "Restaurar ajuste",
            )
            .button(label, SettingsAction::RevertPrintScreen, true, false),
        );
    }

    if mismatch {
        rows.push(
            base_row(
                state,
                "printscreen-volver-tomar",
                "settings.printscreen.action.retake",
                IconRef::Camera,
                "Volver a tomar",
            )
            .button(
                Cow::Owned(ui_label(
                    state,
                    "settings.printscreen.action.retake",
                    "Volver a tomar",
                )),
                SettingsAction::RetakePrintScreen,
                true,
                false,
            ),
        );
    }

    if mismatch || incomplete {
        let label = if confirm == Some(PrintScreenConfirm::Discard) {
            Cow::Owned(ui_label(
                state,
                "settings.printscreen.action.confirm",
                "Confirmar",
            ))
        } else {
            Cow::Owned(ui_label(
                state,
                "settings.printscreen.action.discard",
                "Descartar respaldo",
            ))
        };
        rows.push(
            base_row(
                state,
                "printscreen-descartar",
                "settings.printscreen.action.discard",
                IconRef::Trash,
                "Descartar respaldo",
            )
            .button(label, SettingsAction::DiscardPrintScreenBackup, true, true),
        );
    }

    if blocked || registration_failed || delivery == PrintScreenDelivery::Timeout {
        rows.push(
            base_row(
                state,
                "printscreen-elegir-otro",
                "settings.printscreen.action.choose_other",
                IconRef::Session,
                "Elegir otro atajo",
            )
            .button(
                Cow::Owned(ui_label(
                    state,
                    "settings.printscreen.action.choose_other",
                    "Elegir otro atajo",
                )),
                SettingsAction::UseAlternateCaptureShortcut,
                true,
                false,
            ),
        );
    }

    if unreadable || delivery == PrintScreenDelivery::Timeout {
        rows.push(
            base_row(
                state,
                "printscreen-reintentar",
                "settings.printscreen.action.retry",
                IconRef::Spinner,
                "Reintentar",
            )
            .button(
                Cow::Owned(ui_label(
                    state,
                    "settings.printscreen.action.retry",
                    "Reintentar",
                )),
                SettingsAction::RetryPrintScreen,
                true,
                false,
            ),
        );
    }

    if using_printscreen
        && !registration_failed
        && !blocked
        && delivery == PrintScreenDelivery::Unknown
    {
        rows.push(
            base_row(
                state,
                "printscreen-comprobar",
                "settings.printscreen.action.check",
                IconRef::Check,
                "Comprobar entrega",
            )
            .button(
                Cow::Owned(ui_label(
                    state,
                    "settings.printscreen.action.check",
                    "Comprobar entrega",
                )),
                SettingsAction::CheckPrintScreenDelivery,
                true,
                false,
            ),
        );
    }

    if confirm.is_some() {
        let cancel = button_label(state, "Cancelar", "Cancel");
        rows.push(
            base_row(
                state,
                "printscreen-cancelar",
                "settings.printscreen.action.cancel",
                IconRef::Hide,
                "Cancelar",
            )
            .cancel(cancel),
        );
    }

    let mut card = card(
        "printscreen",
        state,
        "Impr Pant en Windows",
        "Print Screen in Windows",
        rows,
    );
    card.note = Some(Cow::Owned(ui_label(
        state,
        "settings.printscreen.note",
        "Windows puede pedir cerrar sesión para aplicar el cambio.",
    )));
    card
}

fn describe_optional(value: Option<u32>) -> String {
    match value {
        Some(value) => value.to_string(),
        None => "sin definir".into(),
    }
}

fn shortcut_cards(s: &Settings, state: &SettingsViewState) -> Vec<Card> {
    let mut cards = vec![capture_card(s, state), combos_card(s, state)];
    // La tarjeta de Impr Pant configura el registro y la política de Win32: en
    // hosts sin ese servicio (Linux hoy) no se ofrece, en vez de mostrar
    // acciones que solo devolverían Unsupported. En Windows la capacidad es
    // true y la vista no cambia.
    if crate::platform::capabilities().printscreen_setup {
        cards.push(printscreen_card(s, state));
    }
    cards
}

fn archive_cards(s: &Settings, state: &SettingsViewState) -> Vec<Card> {
    let status = s.status();
    let retention = s.preferences().history_retention;
    let selected = status.history_selected_ids.len();

    let (age_items, age_current) = retention_choice(
        state,
        retention,
        RetentionField::Age,
        &[None, Some(30), Some(90), Some(365)],
    );
    let (entries_items, entries_current) = retention_choice(
        state,
        retention,
        RetentionField::Entries,
        &[None, Some(100), Some(500), Some(1000)],
    );
    let (size_items, size_current) = retention_choice(
        state,
        retention,
        RetentionField::TotalMb,
        &[None, Some(500), Some(2000), Some(10_000)],
    );
    let (keep_items, keep_current) = keep_latest_choice(state, retention);

    let retention_rows = vec![
        base_row(
            state,
            "retencion-dias",
            "settings.history.max_age",
            IconRef::History,
            "Edad máxima",
        )
        .choice(age_items, age_current),
        base_row(
            state,
            "retencion-entradas",
            "settings.history.max_entries",
            IconRef::Copy,
            "Máximo de entradas",
        )
        .choice(entries_items, entries_current),
        base_row(
            state,
            "retencion-tamano",
            "settings.history.max_size",
            IconRef::Save,
            "Tamaño máximo",
        )
        .choice(size_items, size_current),
        base_row(
            state,
            "retencion-conservar",
            "settings.history.keep_latest",
            IconRef::Pin,
            "Conservar recientes",
        )
        .choice(keep_items, keep_current),
    ];

    let copies_rows = vec![
        base_row(
            state,
            "actualizar",
            "settings.history.refresh",
            IconRef::Spinner,
            "Actualizar historial",
        )
        .button(
            button_label(state, "Actualizar", "Refresh"),
            SettingsAction::RefreshHistory,
            !status.busy,
            false,
        ),
        base_row(
            state,
            "vista-previa",
            "settings.history.preview",
            IconRef::Search,
            "Previsualizar borrado",
        )
        .button(
            button_label(state, "Previsualizar", "Preview"),
            SettingsAction::PreviewHistoryDelete(status.history_selected_ids.clone()),
            // Con selección se previsualiza ese borrado; sin ella, la
            // retención configurada. Solo hace falta que haya historial.
            !status.busy && (selected > 0 || status.history_entries > 0),
            false,
        ),
        base_row(
            state,
            "confirmar",
            "settings.history.confirm",
            IconRef::Trash,
            "Confirmar borrado",
        )
        .button(
            button_label(state, "Borrar", "Delete"),
            SettingsAction::ConfirmHistoryCleanup,
            !status.busy && status.history_has_preview,
            true,
        ),
    ];

    let mut copies = card("copies", state, "Copias", "Copies", copies_rows);
    if !status.history_notice.trim().is_empty() {
        // El último estado del historial es información, no una fila: vive
        // como nota de la tarjeta que sí tiene botones.
        copies.note = Some(Cow::Owned(status.history_notice.clone()));
    }

    vec![
        card("retention", state, "Retención", "Retention", retention_rows),
        copies,
    ]
}
// ---------------------------------------------------------------------------
// API pública: modelo, resolución y despacho
// ---------------------------------------------------------------------------

/// Vistas y modelo declarativo de la ventana de Ajustes.
///
/// Es un espacio de nombres: no guarda estado. El estado vive en
/// [`Settings`] (preferencias y avisos) y en [`SettingsViewState`] (apartado,
/// búsqueda y foco).
pub struct SettingsView;

impl SettingsView {
    /// Construye el modelo puro del apartado `state.section`.
    pub fn model(s: &Settings, state: &SettingsViewState) -> Model {
        let section = state.section.canonical();
        let cards = match section {
            Section::General => general_cards(s, state),
            Section::Capturas => shortcut_cards(s, state),
            Section::Archivos => archive_cards(s, state),
            Section::Apariencia | Section::Atajos | Section::Historial | Section::Privacidad => {
                unreachable!()
            }
        };
        let mut model = Model {
            section,
            title: state.text_of(section_key(section), section.title()).label,
            cards,
            footer: Vec::new(),
            notice: s.notice().map(|notice| (notice.kind, notice.text.clone())),
            query: None,
        };
        model.filter(state.query.as_deref());
        model
    }

    /// Fila `index` del modelo visible (tarjetas y pie, en orden de pintado).
    pub fn row_at(model: &Model, index: usize) -> Option<&Row> {
        model.flat().get(index).copied()
    }

    /// Acción concreta que produce activar la fila `index`.
    ///
    /// Abre el desplegable de una elección ([`RowAction::OpenChoice`], nunca
    /// cambia el valor por sí misma), resuelve el sentido del interruptor y el
    /// destino del chevron; no muta nada. `None` si la fila no responde
    /// (informativa, deshabilitada o fuera de rango).
    pub fn activate(model: &Model, index: usize) -> Option<RowAction> {
        let row = Self::row_at(model, index)?;
        if !row.enabled {
            return None;
        }
        match &row.control {
            Control::Toggle(on) => match &row.action {
                RowAction::Toggle {
                    on_action,
                    off_action,
                    ..
                } => Some(RowAction::Dispatch(if *on {
                    off_action.clone()
                } else {
                    on_action.clone()
                })),
                RowAction::Dispatch(action) => Some(RowAction::Dispatch(action.clone())),
                _ => None,
            },
            Control::Choice(items, selected) if !items.is_empty() => {
                // Una elección nunca cambia el valor por sí misma: abre el
                // desplegable con la opción actual resaltada.
                Some(RowAction::OpenChoice {
                    section: model.section,
                    row: row.id,
                    selected: (*selected).min(items.len() - 1),
                })
            }
            Control::Button { .. } => match &row.action {
                RowAction::Dispatch(action) => Some(RowAction::Dispatch(action.clone())),
                RowAction::CancelPrintScreen => Some(RowAction::CancelPrintScreen),
                _ => None,
            },
            Control::Hotkey { .. } => match &row.action {
                RowAction::BeginHotkey(field) => Some(RowAction::BeginHotkey(*field)),
                _ => None,
            },
            Control::Choice(_, _) | Control::Static => None,
        }
    }

    /// Acción de un paso de teclado (`←` = -1, `→` = +1) sobre la fila `index`.
    ///
    /// Solo las elecciones y los interruptores tienen pasos. `None` si el paso
    /// no cambia nada (mismo estado).
    pub fn step(model: &Model, index: usize, delta: isize) -> Option<RowAction> {
        let row = Self::row_at(model, index)?;
        if !row.enabled || delta == 0 {
            return None;
        }
        match &row.control {
            // Una elección no cambia de valor con ←/→: el popup mueve el
            // resaltado y solo Enter o un clic confirman.
            Control::Choice(..) => None,
            Control::Toggle(on) => match &row.action {
                RowAction::Toggle {
                    on_action,
                    off_action,
                    ..
                } => {
                    // ← apaga y → enciende; el paso redundante no emite nada.
                    let target = if delta > 0 { on_action } else { off_action };
                    let same = if *on {
                        target == on_action
                    } else {
                        target == off_action
                    };
                    (!same).then(|| RowAction::Dispatch(target.clone()))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Función pura: modelo + píxeles. No necesita `Cx` ni escritorio.
    pub fn render(s: &Settings, state: &SettingsViewState, look: &Look) -> El {
        let model = Self::model(s, state);
        Self::render_model(&model, state, look)
    }

    /// Pinta un modelo ya construido (útil para capturas y pruebas).
    ///
    /// El panel y el popup de elección cuelgan de la misma raíz: el popup se
    /// monta ahí para no quedar recortado por el scroll ni por el borde de la
    /// tarjeta (ver [`choice_popup`]).
    pub fn render_model(model: &Model, state: &SettingsViewState, look: &Look) -> El {
        let palette = look.palette;
        let mut root = el()
            .w_full()
            .h_full()
            .fill(palette.surface)
            .motion(motion::SNAP)
            .child(
                row()
                    .w_full()
                    .h_full()
                    .child(sidebar(model, state, look))
                    .child(el().w(look.hairline).h_full().fill(palette.border))
                    .child(content(model, state, look)),
            );
        if let Some((scrim, popup)) = choice_popup(model, state, look) {
            root = root.child(scrim).child(popup);
        }
        root
    }
}

/// Vista Rune de la ventana de Ajustes.
///
/// Es la vista que monta `settings::spec()`; recibe el mismo `Settings` que el
/// resto del módulo.
pub fn view(s: &Settings, cx: &mut Cx<Settings>) -> El {
    let dark = s.is_dark(cx.system_dark());
    let look = Look::in_points(dark, cx.env().scale);
    let state = SettingsViewState::new(s.section())
        .with_language(lang_from(s.preferences().language))
        .with_open_choice(s.open_choice());

    cx.foreground(look.palette.text);
    cx.press_cursor(Cursor::Pointer);
    // El foco de teclado se muestra con relleno (`El::focus_fill`), no con
    // contorno: no se fija un anillo por defecto. Cada control enfocable llama
    // a `El::no_focus_ring` para no heredar el anillo del sistema.
    cx.tab_into_view();

    SettingsView::render(s, &state, &look)
}

/// Decides whether an item that measures `height` opens above its anchor.
///
/// Same rule as Rune's `anchored_fit`: below if it fits, otherwise above if it
/// fits, otherwise the side with more room (a tie stays below). Kept pure so
/// the criterion can be tested without a layout.
pub fn popup_opens_above(space_above: f32, space_below: f32, height: f32) -> bool {
    if height.is_finite() && height <= space_below {
        return false;
    }
    if height.is_finite() && height <= space_above {
        return true;
    }
    space_above > space_below
}

/// Clave de una opción del popup de la fila `anchor`.
pub fn choice_item_key(anchor: &str, index: usize) -> String {
    format!("{anchor}-opcion-{index}")
}

/// Clave de la marca (confirmación) de la opción actual.
pub fn choice_check_key(anchor: &str) -> String {
    format!("{anchor}-marca")
}

/// Scrim de cierre y superficie del popup de la elección abierta, si la hay.
///
/// Devuelve `None` si no hay popup, si pertenece a otro apartado o si la fila
/// ya no existe en el modelo (por ejemplo, tras filtrar). El scrim y la
/// superficie se montan como hermanos en la raíz: el primero cierra al pulsar
/// fuera sin emitir acción, el segundo se ancla a la fila y se acota a la
/// ventana.
fn choice_popup(model: &Model, state: &SettingsViewState, look: &Look) -> Option<(El, El)> {
    let palette = look.palette;
    let metrics = look.metrics;

    let open = state.open_choice?;
    if open.section != model.section {
        return None;
    }
    let spec = model.find(open.row)?;
    let Control::Choice(items, selected) = &spec.control else {
        return None;
    };
    if items.is_empty() || !spec.enabled {
        return None;
    }
    let anchor = row_key(model.section, spec.id);
    let highlight = open.highlight.min(items.len() - 1);

    let scrim = el()
        .key(format!("{anchor}-scrim"))
        .role("none")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .anchored_backdrop(anchor.clone())
        .on_press_tx(|s: &mut Settings, _tx: &mut Tx| s.close_choice());

    let mut list = col().w_full().gap(metrics.px(1.0));
    for (index, item) in items.iter().enumerate() {
        let chosen = index == *selected;
        let is_highlight = index == highlight;
        let action = item.action.clone();
        let mut line = row()
            .key(choice_item_key(&anchor, index))
            .w_full()
            .gap(metrics.px(8.0))
            .center_y()
            .px(metrics.px(8.0))
            .py(metrics.px(5.0))
            .radius(metrics.radius_sm())
            .role("option")
            .label(item.label.clone())
            .checked(chosen)
            .fill(if is_highlight {
                palette.accent.alpha(0.16)
            } else {
                Color::TRANSPARENT
            })
            .motion(motion::SNAP)
            .on_press_tx(move |s: &mut Settings, _tx: &mut Tx| {
                s.close_choice();
                s.dispatch(action.clone());
            })
            .child(
                text(item.label.clone())
                    .font(TYPE_VALUE)
                    .color(if chosen { palette.accent } else { palette.text })
                    .max_lines(1)
                    .truncate()
                    .grow(1.0),
            );
        if chosen {
            line = line.child(
                icon(IconRef::Check.svg(), metrics.px(12.0))
                    .key(choice_check_key(&anchor))
                    .color(palette.accent),
            );
        }
        list = list.child(line);
    }

    let actions: Vec<SettingsAction> = items.iter().map(|item| item.action.clone()).collect();
    let len = actions.len();
    let surface = col()
        .key(format!("{anchor}-popup"))
        .role("listbox")
        .label(spec.label.to_string())
        .padding(metrics.px(4.0))
        .min_w(metrics.px(150.0))
        .max_w(metrics.px(CONTROL_WIDTH))
        .radius(metrics.radius_md())
        .fill(palette.surface)
        .border(look.hairline, palette.border_strong)
        .shadow(metrics.px(6.0), metrics.px(18.0), palette.shadow)
        .motion(motion::SNAP)
        .anchored_fit(anchor, Side::Bottom, Align::End, metrics.px(4.0))
        .on_escape(|s: &mut Settings, _tx: &mut Tx| s.close_choice())
        .key_layer(move |s: &mut Settings, event: &KeyEvent, _tx: &mut Tx| {
            match &event.key {
                Key::Down => {
                    s.move_choice(1, len);
                    true
                }
                Key::Up => {
                    s.move_choice(-1, len);
                    true
                }
                Key::Enter => {
                    if let Some(open) = s.open_choice()
                        && let Some(action) = actions.get(open.highlight)
                    {
                        let action = action.clone();
                        s.close_choice();
                        s.dispatch(action);
                    }
                    true
                }
                Key::Escape => {
                    s.close_choice();
                    true
                }
                // Tab (y Shift+Tab) cierra la elección y sigue tabulando: el
                // popup no puede quedar abierto sobre otra fila enfocada
                // mientras Enter sigue actuando sobre él (FULL-21 H1).
                Key::Tab => {
                    s.close_choice();
                    false
                }
                // ←/→ no cambian el valor en silencio.
                _ => false,
            }
        })
        .child(list);

    Some((scrim, surface))
}

/// Ejecuta un [`RowAction`] sobre [`Settings`], por el mismo camino que la vista.
///
/// Es el único punto de despacho: no persiste nada, solo llama a
/// `Settings::dispatch`, `Settings::select`, `Settings::begin_capture` o
/// `Settings::cancel_capture`.
pub fn apply(s: &mut Settings, action: &RowAction) {
    match action {
        RowAction::Dispatch(action) => s.dispatch(action.clone()),
        RowAction::Toggle {
            on,
            on_action,
            off_action,
        } => s.dispatch(if *on {
            off_action.clone()
        } else {
            on_action.clone()
        }),
        RowAction::CancelPrintScreen => s.cancel_printscreen_confirm(),
        RowAction::OpenChoice {
            section,
            row,
            selected,
        } => s.toggle_choice(*section, row, *selected),
        RowAction::BeginHotkey(field) => {
            if s.capturing() == Some(*field) {
                s.cancel_capture();
            } else {
                s.begin_capture(*field);
            }
        }
        RowAction::None => {}
    }
}

/// Scrim y superficie del selector de carpeta propio, si está abierto.
///
/// Se monta sobre la vista completa (hermano del contenido), con la superficie
/// centrada y `modal_tx`: atrapa el foco, Esc cancela y un clic fuera cierra
/// sin cambiar el destino. Todo el estado sale de [`FolderPicker`]; la vista no
/// guarda rutas ni inventa destinos.
fn sidebar(model: &Model, state: &SettingsViewState, look: &Look) -> El {
    let palette = look.palette;
    let metrics = look.metrics;

    let mut nav = col().w_full().gap(metrics.px(2.0));
    for section in Section::ALL {
        nav = nav.child(nav_item(model.section, section, state, look));
    }

    col()
        .w(metrics.px(SIDEBAR_WIDTH))
        .h_full()
        .fill(sidebar_fill(palette))
        .child(
            row()
                .w_full()
                .gap(metrics.px(8.0))
                .center_y()
                .px(metrics.px(14.0))
                .py(metrics.px(14.0))
                .child(
                    icon(IconRef::Settings.svg(), metrics.px(16.0)).color(palette.text_secondary),
                )
                .child(
                    text(state.text_of("settings.window.title", "Ajustes").label)
                        .font(TYPE_TITLE)
                        .color(palette.text),
                ),
        )
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_w(0.0)
                .px(metrics.px(8.0))
                .child(nav),
        )
        .child(
            col()
                .w_full()
                .gap(metrics.px(2.0))
                .px(metrics.px(14.0))
                .py(metrics.px(12.0))
                .child(
                    text(format!(
                        "{} {}",
                        state.text_of("settings.window.version", "Versión").label,
                        env!("CARGO_PKG_VERSION")
                    ))
                    .font(TYPE_DESC)
                    .color(palette.text_tertiary),
                )
                .child(
                    text(
                        state
                            .text_of("settings.window.local", "Local · sin telemetría")
                            .label,
                    )
                    .font(TYPE_DESC)
                    .color(palette.text_tertiary),
                ),
        )
}

fn nav_item(
    active_section: Section,
    section: Section,
    state: &SettingsViewState,
    look: &Look,
) -> El {
    let palette = look.palette;
    let metrics = look.metrics;
    let active = active_section == section;
    let key = nav_key(section);
    let section_text = state.text_of(section_key(section), section.title());
    let title = section_text.label;
    let a11y_key = if active {
        "settings.a11y.section_active"
    } else {
        "settings.a11y.section"
    };
    let a11y = settings_texts::label(a11y_key, state.lang)
        .replace("{name}", &title)
        .replace("{nombre}", &title);

    let mut item = row()
        .w_full()
        .min_h(metrics.px(30.0))
        .gap(metrics.px(8.0))
        .px(metrics.px(10.0))
        .center_y()
        .radius(metrics.px(7.0))
        .fill(if active {
            active_nav_fill(palette)
        } else {
            Color::TRANSPARENT
        })
        .motion(motion::SNAP)
        .key(key.clone())
        .role("button")
        .label(a11y)
        .checked(active)
        .focusable(true)
        // Foco = relleno redondeado sin contorno; la selección sigue siendo el
        // tinte de acento de `active_nav_fill` (y el icono en acento).
        .focus_fill(palette.focus_fill)
        .no_focus_ring()
        .on_press_tx(move |s: &mut Settings, tx: &mut Tx| {
            s.select(section);
            tx.focus(nav_key(section), true);
        })
        .on_key(
            move |s: &mut Settings, event: &KeyEvent, tx: &mut Tx| match &event.key {
                Key::Up => {
                    let next = s.section().offset(-1);
                    s.select(next);
                    tx.focus(nav_key(next), true);
                    true
                }
                Key::Down => {
                    let next = s.section().offset(1);
                    s.select(next);
                    tx.focus(nav_key(next), true);
                    true
                }
                Key::Home => {
                    let next = Section::ALL[0];
                    s.select(next);
                    tx.focus(nav_key(next), true);
                    true
                }
                Key::End => {
                    let next = Section::ALL[Section::ALL.len() - 1];
                    s.select(next);
                    tx.focus(nav_key(next), true);
                    true
                }
                Key::Enter => {
                    s.select(section);
                    tx.focus(nav_key(section), true);
                    true
                }
                _ => false,
            },
        )
        .child(focus_icon_tint(
            icon(section_icon(section).svg(), metrics.px(16.0)).color(if active {
                palette.accent
            } else {
                palette.text_secondary
            }),
            &key,
            palette,
        ))
        .child(
            focus_tint(
                text(title)
                    .font(if active { TYPE_VALUE } else { TYPE_ROW })
                    .color(if active {
                        palette.text
                    } else {
                        palette.text_secondary
                    }),
                &key,
                palette,
            )
            .max_lines(1)
            .truncate(),
        );

    if let Some(detail) = section_text.detail {
        item = item.help(detail);
    }
    item
}

// ---------------------------------------------------------------------------
// Vista: contenido en tarjetas
// ---------------------------------------------------------------------------

fn content(model: &Model, state: &SettingsViewState, look: &Look) -> El {
    let palette = look.palette;
    let metrics = look.metrics;
    let flat = model.flat();

    let mut body = col()
        .w_full()
        .padding(metrics.px(CONTENT_PADDING))
        .gap(metrics.px(12.0))
        .key(pane_key(model.section))
        .transition(Transition::opacity().springs(tok::motion::pair::SNAP))
        .child(
            text(model.title.clone())
                .font(TYPE_TITLE)
                .color(palette.text),
        );

    if let Some((kind, notice)) = &model.notice {
        body = body.child(notice_bar(*kind, notice, look));
    }

    let mut index = 0usize;
    for card in &model.cards {
        body = body.child(card_element(card, model, &flat, &mut index, state, look));
    }
    for row_spec in &model.footer {
        body = body.child(row_element(model, &flat, index, row_spec, state, look));
        index += 1;
    }

    col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(body)
}

fn card_element(
    card: &Card,
    model: &Model,
    flat: &[&Row],
    index: &mut usize,
    state: &SettingsViewState,
    look: &Look,
) -> El {
    let palette = look.palette;
    let metrics = look.metrics;

    let mut container = col()
        .w_full()
        .fill(card_fill(palette))
        .radius(metrics.radius_lg())
        .border(look.hairline, palette.border)
        .motion(motion::SNAP)
        .child(
            row()
                .w_full()
                .px(metrics.px(14.0))
                .py(metrics.px(7.0))
                .child(
                    text(card.title.clone())
                        .font(TYPE_CARD)
                        .color(palette.text_tertiary),
                ),
        );

    let total = card.rows.len();
    for (position, row_spec) in card.rows.iter().enumerate() {
        container = container.child(row_element(model, flat, *index, row_spec, state, look));
        *index += 1;
        if position + 1 < total {
            container =
                container.child(rule(look.hairline, panel_theme::alpha(palette.border, 110)));
        }
    }
    // Nota al pie: una sola línea, sin separador ni contenedor propio. Solo se
    // pinta si hay texto; una tarjeta sin nota no deja hueco.
    if let Some(note) = &card.note {
        if !note.trim().is_empty() {
            container = container.child(
                text(note.clone())
                    .key(format!("{}-nota", card.id))
                    .font(TYPE_DESC)
                    .color(palette.text_tertiary)
                    .max_lines(1)
                    .truncate()
                    .help(note.clone())
                    .w_full()
                    .px(metrics.px(ROW_PADDING_X))
                    .py(metrics.px(6.0)),
            );
        }
    }
    container
}

/// Índice de la fila interactiva (enfocable) más cercana a `from` en la
/// dirección `delta`, saltando las informativas (estáticas o deshabilitadas).
/// `None` si no hay ninguna en esa dirección.
fn nearest_interactive_row(rows: &[&Row], from: usize, delta: isize) -> Option<usize> {
    let mut index = from as isize + delta;
    while (0..rows.len() as isize).contains(&index) {
        let candidate = rows[index as usize];
        if row_is_interactive(candidate) {
            return Some(index as usize);
        }
        index += delta;
    }
    None
}

/// Si la fila entera recibe foco. Un campo de texto enfoca su input, no la fila,
/// así que la navegación ↑/↓ lo salta (Tab sí llega a él).
fn row_is_interactive(row: &Row) -> bool {
    row.enabled && !matches!(row.control, Control::Static)
}

fn row_element(
    model: &Model,
    flat: &[&Row],
    index: usize,
    spec: &Row,
    state: &SettingsViewState,
    look: &Look,
) -> El {
    let palette = look.palette;
    let metrics = look.metrics;
    let key = row_key(model.section, spec.id);
    let has_description = spec.description.is_some();
    let interactive = row_is_interactive(spec);

    let activation = SettingsView::activate(model, index);
    let left = SettingsView::step(model, index, -1);
    let right = SettingsView::step(model, index, 1);
    let prev = nearest_interactive_row(flat, index, -1)
        .map(|previous| row_key(model.section, flat[previous].id));
    let next = nearest_interactive_row(flat, index, 1)
        .map(|following| row_key(model.section, flat[following].id));

    let focused = state.focused_row == Some(index);
    let choice_open = state
        .open_choice
        .is_some_and(|open| open.section == model.section && open.row == spec.id);
    let mut line = row()
        .w_full()
        .min_h(metrics.px(if has_description {
            ROW_HEIGHT_DESC
        } else {
            ROW_HEIGHT
        }))
        .gap(metrics.px(ROW_GAP))
        .px(metrics.px(ROW_PADDING_X))
        .py(metrics.px(5.0))
        .center_y()
        .radius(metrics.px(7.0))
        .key(key.clone())
        .motion(motion::SNAP);

    if focused {
        line = line.fill(focused_fill(palette));
    }
    // El tooltip se ancla a la etiqueta, no a la fila entera: si colgara de la
    // fila, al pasar por el control aparecería encima del valor vecino.
    let row_tooltip = spec.tooltip.clone();

    let switch = matches!(spec.control, Control::Toggle(_));
    let button = matches!(spec.control, Control::Button { .. });
    // Un botón deshabilitado conserva rol y etiqueta («no disponible») para que
    // el lector lo anuncie; solo deja de ser enfocable. Un interruptor
    // deshabilitado hace lo mismo y conserva su estado.
    if interactive || (!spec.enabled && (switch || button)) {
        line = line
            .role(if switch { "switch" } else { "button" })
            .label(spec.a11y_label(state.lang))
            .description_static(match state.lang {
                Lang::Es => "Fila de Ajustes",
                Lang::En => "Settings row",
            });
        if let Control::Toggle(on) = &spec.control {
            line = line.checked(*on);
        }
        if spec.enabled {
            let press = activation.clone();
            let keyed = activation.clone();
            line = line
                .focusable(true)
                // Igual que en la barra lateral: píldora de relleno, sin anillo.
                .focus_fill(palette.focus_fill)
                .no_focus_ring()
                .on_press_tx(move |s: &mut Settings, _tx: &mut Tx| {
                    if let Some(action) = &press {
                        apply(s, action);
                    }
                })
                .on_key(move |s: &mut Settings, event: &KeyEvent, tx: &mut Tx| {
                    row_key_event(s, event, tx, &keyed, &left, &right, &prev, &next)
                });
        } else {
            // Rol conservado, pero sin foco ni acción: un control apagado no
            // responde y no entra en el orden de tabulación.
            line = line.aria_disabled(true).focusable(false);
        }
    }

    let mut column = col().grow(1.0).min_w(0.0).gap(metrics.px(1.0));
    if let Some(tooltip) = row_tooltip {
        column = column.help(tooltip);
    }
    column = column.child(
        focus_tint(
            text(spec.label.clone())
                .font(TYPE_ROW)
                .color(if spec.enabled {
                    palette.text
                } else {
                    palette.text_tertiary
                }),
            &key,
            palette,
        )
        .max_lines(1)
        .truncate()
        .w_full(),
    );
    if let Some(description) = &spec.description {
        column = column.child(
            focus_tint(
                text(description.clone())
                    .font(TYPE_DESC)
                    .color(palette.text_secondary),
                &key,
                palette,
            )
            .max_lines(1)
            .truncate()
            .w_full(),
        );
    }

    let mut line = line
        .child(focus_icon_tint(
            icon(spec.icon.svg(), metrics.px(ROW_ICON)).color(if spec.enabled {
                palette.text_secondary
            } else {
                palette.text_tertiary
            }),
            &key,
            palette,
        ))
        .child(column);
    // Un botón puede llevar delante su estado corto:
    // texto real de una línea, con el íntegro en el tooltip. Los demás botones
    // no tienen valor y no pintan nada.
    if let (Control::Button { .. }, Some(status)) = (&spec.control, &spec.value) {
        line = line.child(
            focus_tint(
                text(status.clone())
                    .font(TYPE_VALUE)
                    .color(if spec.enabled {
                        palette.text_secondary
                    } else {
                        palette.text_tertiary
                    }),
                &key,
                palette,
            )
            .max_lines(1)
            .truncate()
            .help(status.clone()),
        );
    }
    line.child(
        control_element(spec, look, choice_open, state, &key)
            .max_w(right_budget(&spec.control, look))
            .min_w(0.0),
    )
}

fn row_key_event(
    s: &mut Settings,
    event: &KeyEvent,
    tx: &mut Tx,
    activation: &Option<RowAction>,
    left: &Option<RowAction>,
    right: &Option<RowAction>,
    prev: &Option<String>,
    next: &Option<String>,
) -> bool {
    // Captura de atajo en curso: la fila enfocada se lleva la pulsación.
    if let Some(field) = s.capturing() {
        return match &event.key {
            Key::Escape => {
                s.cancel_capture();
                true
            }
            Key::Modifier { .. } => false,
            _ => match settings::chord_spec_from_event(event) {
                Some(spec) => {
                    s.dispatch(SettingsAction::SetHotkey { field, value: spec });
                    true
                }
                None => {
                    let lang = lang_from(s.preferences().language);
                    let label = settings_texts::label("settings.notice.key_unusable", lang);
                    let hint =
                        settings_texts::hint("settings.notice.key_unusable", lang).unwrap_or("");
                    s.set_notice(NoticeKind::Warning, format!("{label}. {hint}"));
                    true
                }
            },
        };
    }

    match &event.key {
        Key::Up => match prev {
            Some(key) => {
                tx.focus(key.clone(), true);
                true
            }
            None => false,
        },
        Key::Down => match next {
            Some(key) => {
                tx.focus(key.clone(), true);
                true
            }
            None => false,
        },
        Key::Enter => {
            if let Some(action) = activation {
                apply(s, action);
            }
            true
        }
        Key::Text(content) if content.as_str() == " " => {
            if let Some(action) = activation {
                apply(s, action);
            }
            true
        }
        Key::Left => match left {
            Some(action) => {
                apply(s, action);
                true
            }
            None => false,
        },
        Key::Right => match right {
            Some(action) => {
                apply(s, action);
                true
            }
            None => false,
        },
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Presupuesto de ancho del extremo de la fila
// ---------------------------------------------------------------------------

/// Ancho máximo (sin escalar) del extremo derecho de una fila según su control.
///
/// Los controles interactivos (chip, botón, interruptor, atajo) miden lo que
/// miden; los valores estáticos son texto libre y necesitan más sitio para no
/// cortar estados como «Registro aceptado por Windows: 3/3 atajos.».
fn right_budget_points(control: &Control) -> f32 {
    match control {
        Control::Static => STATIC_VALUE_WIDTH,
        Control::Choice(..)
        | Control::Button { .. }
        | Control::Toggle(_)
        | Control::Hotkey { .. } => CONTROL_WIDTH,
    }
}

/// `right_budget_points` ya escalado para el fotograma.
fn right_budget(control: &Control, look: &Look) -> f32 {
    look.metrics.px(right_budget_points(control))
}

/// Ancho útil (en puntos) para etiqueta + extremo dentro de una tarjeta, a la
/// anchura de ventana dada. Suma los mismos tokens que usa el pintado; no
/// rasteriza nada y sirve para comprobar que el presupuesto cabe.
pub fn row_inner_width(window_width: f32, look: &Look) -> f32 {
    let metrics = look.metrics;
    window_width
        - metrics.px(SIDEBAR_WIDTH)
        - look.hairline
        - metrics.px(2.0 * CONTENT_PADDING)
        - metrics.px(2.0 * ROW_PADDING_X)
        - metrics.px(ROW_ICON)
        - metrics.px(2.0 * ROW_GAP)
}

/// Ancho estimado de un valor de una línea con la tipografía de valor, sin
/// rasterizar: un avance medio de 0,55 em por carácter (cifra conservadora de
/// las cajas de sistema). Solo dimensiona presupuestos en las pruebas.
pub fn value_text_width(text: &str) -> f32 {
    text.chars().count() as f32 * TYPE_VALUE.size * 0.55
}

/// Orden de los hijos del track del interruptor: el knob va al final (a la
/// derecha) solo cuando el interruptor está activo. El track es un `row()`
/// con un relleno flexible, así que la posición sale del layout y no de un
/// desplazamiento fijo en píxeles (funciona a cualquier escala/DPI).
fn knob_is_last(on: bool) -> bool {
    on
}

fn control_element(
    spec: &Row,
    look: &Look,
    choice_open: bool,
    state: &SettingsViewState,
    key: &str,
) -> El {
    let palette = look.palette;
    let metrics = look.metrics;
    let lang = state.lang;

    match &spec.control {
        Control::Static => {
            // El estado puede seguir siendo largo para su presupuesto: el
            // tooltip lleva siempre el texto íntegro, sin diálogos ni estado.
            let value = spec.value.clone().unwrap_or_default();
            focus_tint(
                text(value.clone()).font(TYPE_VALUE).color(if spec.enabled {
                    palette.text_secondary
                } else {
                    palette.text_tertiary
                }),
                key,
                palette,
            )
            .max_lines(1)
            .truncate()
            .help(value)
        }
        Control::Choice(_, _) => row()
            .gap(metrics.px(6.0))
            .center_y()
            .child(
                chip(
                    focus_tint(
                        text(spec.value.clone().unwrap_or_default())
                            .font(TYPE_VALUE)
                            .color(if choice_open {
                                palette.accent
                            } else {
                                palette.text
                            }),
                        key,
                        palette,
                    )
                    .max_lines(1)
                    .truncate(),
                    look,
                )
                .border(
                    look.hairline,
                    if choice_open {
                        palette.accent.alpha(0.55)
                    } else {
                        palette.border
                    },
                )
                .fill(if choice_open {
                    palette.accent.alpha(0.12)
                } else {
                    palette.text.alpha(0.06)
                }),
            )
            .child(focus_tint(
                icon(IconRef::ChevronDown.svg(), metrics.px(12.0)).color(if choice_open {
                    palette.accent
                } else {
                    palette.text_tertiary
                }),
                key,
                palette,
            )),
        Control::Button {
            label,
            enabled,
            danger,
        } => {
            let accent = if *danger {
                palette.danger
            } else {
                palette.accent
            };
            let (text_color, fill, border) = if *enabled {
                // El tinte conserva la identidad del acento, pero la tinta es
                // el texto de la paleta: acento sobre su propio tinte no llega
                // a 4,5:1 en oscuro (contrato de THEME-CONTRAST-01).
                (palette.text, accent.alpha(0.14), accent.alpha(0.45))
            } else {
                (
                    palette.text_tertiary,
                    palette.text.alpha(0.03),
                    palette.border,
                )
            };
            row()
                .center_y()
                .px(metrics.px(8.0))
                .py(metrics.px(3.0))
                .radius(metrics.radius_sm())
                .fill(fill)
                .border(look.hairline, border)
                .motion(motion::SNAP)
                .child(
                    focus_tint(
                        text(label.clone()).font(TYPE_VALUE).color(text_color),
                        key,
                        palette,
                    )
                    .max_lines(1)
                    .truncate(),
                )
        }
        Control::Toggle(on) => {
            let knob = el()
                .size(metrics.px(14.0), metrics.px(14.0))
                .radius(metrics.px(7.0))
                .fill(if *on {
                    palette.on_accent
                } else {
                    palette.text_secondary
                })
                .motion(motion::SNAP);
            let track = row()
                .size(metrics.px(30.0), metrics.px(18.0))
                .radius(metrics.px(9.0))
                .padding(metrics.px(2.0))
                .fill(if *on {
                    palette.accent
                } else {
                    panel_theme::mix(palette.surface, palette.text_tertiary, 0.35)
                })
                .motion(motion::SNAP);
            // El knob se pinta después del relleno (a la derecha) solo cuando el
            // interruptor está activo; el layout decide la posición, no un px fijo.
            let (first, last) = if knob_is_last(*on) {
                (spacer(), knob)
            } else {
                (knob, spacer())
            };
            track.child(first).child(last)
        }
        Control::Hotkey { value, capturing } => {
            if *capturing {
                let label = settings_texts::label("settings.hotkeys.capturing", lang);
                let hint = settings_texts::hint("settings.hotkeys.capturing", lang).unwrap_or("");
                focus_tint(
                    text(format!("{label}. {hint}"))
                        .font(TYPE_VALUE)
                        .color(palette.accent),
                    key,
                    palette,
                )
            } else {
                let mut caps = row().gap(metrics.px(4.0)).center_y();
                for cap in keycaps(value, lang) {
                    caps = caps.child(chip(
                        focus_tint(
                            text(cap).font(type_::MONO_CAPTION).color(palette.text),
                            key,
                            palette,
                        ),
                        look,
                    ));
                }
                caps
            }
        }
    }
}

fn chip(content: El, look: &Look) -> El {
    let palette = look.palette;
    let metrics = look.metrics;
    row()
        .center_y()
        .px(metrics.px(7.0))
        .py(metrics.px(2.0))
        .radius(metrics.radius_sm())
        // Opaco (el mismo tono que el tinte al 6 % sobre la tarjeta): sobre la
        // píldora de foco el fondo del chip no cambia y el texto de foco se
        // mide contra un color conocido.
        .fill(panel_theme::mix(palette.card_fill, palette.text, 0.06))
        .border(look.hairline, palette.border)
        .motion(motion::SNAP)
        .child(content)
}

fn notice_bar(kind: NoticeKind, notice: &str, look: &Look) -> El {
    let palette = look.palette;
    let metrics = look.metrics;
    let color = match kind {
        NoticeKind::Info => palette.accent,
        NoticeKind::Warning => panel_theme::mix(palette.accent, palette.danger, 0.45),
        NoticeKind::Error => palette.danger,
    };

    row()
        .w_full()
        .gap(metrics.px(8.0))
        .px(metrics.px(12.0))
        .py(metrics.px(8.0))
        .radius(metrics.radius_md())
        .fill(color.alpha(0.12))
        .border(look.hairline, color.alpha(0.4))
        .motion(motion::SNAP)
        .child(
            el().size(metrics.px(6.0), metrics.px(6.0))
                .radius(metrics.px(3.0))
                .fill(color),
        )
        .child(
            text(notice.to_owned())
                .font(TYPE_DESC)
                .color(palette.text)
                .w_full()
                .max_lines(2)
                .truncate(),
        )
}

/// Partes de un atajo para dibujarlas como teclas.
fn keycaps(value: &str, lang: Lang) -> Vec<String> {
    let value = value.trim();
    if value.is_empty() {
        return vec![settings_texts::label("settings.status.hotkey_unassigned", lang).to_string()];
    }
    value
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}
// ---------------------------------------------------------------------------
// Pruebas headless (sin escritorio, sin archivos y sin tocar el registro)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::{Language, Preferences};
    use crate::settings::RuntimeStatus;
    use rune::{ElementInfo, Env, Mods, Runtime};
    use std::collections::HashSet;

    /// Vocabulario técnico que SET-02 prohíbe en etiquetas y pistas.
    const FORBIDDEN: [&str; 10] = [
        "HKCU",
        "HKLM",
        ".json",
        "DWORD",
        "registro",
        "serializ",
        "versionad",
        "preferences",
        "%LOCALAPPDATA%",
        "\\\\",
    ];

    /// Claves que la vista usa fuera de las filas (ventana, barra lateral,
    /// estados y opciones de retención). Todas deben existir en el catálogo.
    const VIEW_KEYS: [&str; 13] = [
        "settings.window.title",
        "settings.window.local",
        "settings.window.version",
        "settings.a11y.section",
        "settings.a11y.section_active",
        "settings.a11y.enabled",
        "settings.a11y.disabled",
        "settings.a11y.unavailable",
        "settings.hotkeys.capturing",
        "settings.status.hotkey_pending",
        "settings.retention.never",
        "settings.retention.no_limit",
        "settings.retention.not_forced",
    ];

    fn model_in(section: Section, lang: Lang) -> Model {
        SettingsView::model(
            &Settings::default(),
            &SettingsViewState::new(section).with_language(lang),
        )
    }

    fn model_of(section: Section) -> Model {
        model_in(section, Lang::Es)
    }

    fn find<'a>(model: &'a Model, id: &str) -> &'a Row {
        model
            .find(id)
            .unwrap_or_else(|| panic!("falta la fila {id}"))
    }

    fn index_of(model: &Model, id: &str) -> usize {
        model
            .flat()
            .iter()
            .position(|row| row.id == id)
            .unwrap_or_else(|| panic!("falta la fila {id}"))
    }

    #[test]
    fn every_existing_settings_action_has_a_row() {
        let settings = Settings::default();
        let mut covered = Vec::new();
        for section in Section::ALL {
            for lang in Lang::ALL {
                let model = SettingsView::model(
                    &settings,
                    &SettingsViewState::new(section).with_language(lang),
                );
                covered.extend(model.covered_actions());
            }
        }

        covered.sort_unstable();
        covered.dedup();

        // Acciones que no aparecen en el modelo por defecto porque dependen de
        // un estado concreto (respaldo activo, desajuste, bloqueo…). Se
        // declaran aquí y la prueba `printscreen_states_cover_every_action_class`
        // las ejercita con estados explícitos.
        const HOST_ONLY: [ActionClass; 7] = [
            ActionClass::Close,
            ActionClass::UseCapturadorForPrintScreen,
            ActionClass::RevertPrintScreen,
            ActionClass::UseAlternateCaptureShortcut,
            ActionClass::RetryPrintScreen,
            ActionClass::RetakePrintScreen,
            ActionClass::DiscardPrintScreenBackup,
        ];
        assert!(
            !covered.contains(&ActionClass::Close),
            "ninguna fila debe ofrecer Close"
        );
        for class in ActionClass::ALL {
            if HOST_ONLY.contains(&class) {
                continue;
            }
            // La tarjeta de Impr Pant no existe en hosts sin el servicio
            // Win32 (Linux), así que su acción tampoco puede tener fila.
            if !crate::platform::capabilities().printscreen_setup
                && matches!(class, ActionClass::CheckPrintScreenDelivery)
            {
                continue;
            }
            assert!(
                covered.contains(&class),
                "ninguna fila permite {}; no se puede perder una opción",
                class.id()
            );
        }
        assert!(
            covered.contains(&ActionClass::SetHotkey),
            "Ctrl+Alt+X debe seguir asignable como atajo de captura"
        );
    }

    /// Los estados de Impr Pant, ejercitados uno a uno, cubren todas las
    /// acciones nuevas: ninguna opción del contrato se queda sin fila.
    #[cfg(windows)]
    #[test]
    fn printscreen_states_cover_every_action_class() {
        use crate::printscreen::Summary;

        fn covered_with(status: RuntimeStatus, blocked: bool) -> Vec<ActionClass> {
            let mut settings = Settings::default();
            settings.set_status(status);
            settings.set_printscreen_policy_blocked(blocked);
            let model = SettingsView::model(&settings, &SettingsViewState::new(Section::Capturas));
            model.covered_actions()
        }

        let mut covered = Vec::new();
        // Recortes activo sin respaldo: tomar (y comprobar entrega).
        covered.extend(covered_with(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Snipping),
                ..RuntimeStatus::default()
            },
            false,
        ));
        // Respaldo propio: restaurar.
        covered.extend(covered_with(
            RuntimeStatus {
                printscreen_can_revert: true,
                printscreen_previous: Some(1),
                printscreen_was_present: true,
                printscreen_written: Some(0),
                ..RuntimeStatus::default()
            },
            false,
        ));
        // Cambiado por otro: volver a tomar y descartar.
        covered.extend(covered_with(
            RuntimeStatus {
                printscreen_can_revert: true,
                printscreen_mismatch: true,
                ..RuntimeStatus::default()
            },
            false,
        ));
        // Política bloqueante: elegir otro atajo.
        covered.extend(covered_with(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Snipping),
                ..RuntimeStatus::default()
            },
            true,
        ));
        // Entrega agotada: reintentar.
        covered.extend(covered_with(
            RuntimeStatus {
                printscreen_delivery: PrintScreenDelivery::Timeout,
                ..RuntimeStatus::default()
            },
            false,
        ));

        for class in [
            ActionClass::UseCapturadorForPrintScreen,
            ActionClass::RevertPrintScreen,
            ActionClass::UseAlternateCaptureShortcut,
            ActionClass::CheckPrintScreenDelivery,
            ActionClass::RetryPrintScreen,
            ActionClass::RetakePrintScreen,
            ActionClass::DiscardPrintScreenBackup,
        ] {
            assert!(
                covered.contains(&class),
                "ningún estado ofrece {}",
                class.id()
            );
        }
    }

    #[test]
    fn every_section_keeps_its_functional_rows() {
        let expected: [(Section, &[&str]); 3] = [
            (
                Section::General,
                &[
                    "idioma",
                    "tema",
                    "inicio-sesion",
                    "auto-ocultar",
                    "sonido",
                    "restablecer",
                ],
            ),
            (
                Section::Capturas,
                &[
                    "capture",
                    "capture-printscreen",
                    "capture-fallback",
                    "capture-fallback-custom",
                    "session_toggle",
                    "session_finish",
                    "save_batch",
                    "printscreen-estado",
                    "printscreen-entrega",
                    "printscreen-respaldo",
                    "printscreen-comprobar",
                ],
            ),
            (
                Section::Archivos,
                &[
                    "retencion-dias",
                    "retencion-entradas",
                    "retencion-tamano",
                    "retencion-conservar",
                    "actualizar",
                    "vista-previa",
                    "confirmar",
                ],
            ),
        ];

        for (section, ids) in expected {
            // La tarjeta de Impr Pant solo existe donde hay servicio Win32.
            let expected_ids: Vec<&str> = ids
                .iter()
                .copied()
                .filter(|id| {
                    crate::platform::capabilities().printscreen_setup
                        || !id.starts_with("printscreen-")
                })
                .collect();
            for lang in Lang::ALL {
                let model = model_in(section, lang);
                let got: Vec<&str> = model.rows().map(|row| row.id).collect();
                assert_eq!(got, expected_ids, "filas de {} en {lang:?}", section.id());
            }
        }

        // Los alias de compatibilidad muestran el mismo apartado, sin filas
        // propias ni secciones extra en la barra lateral.
        for (alias, canonical) in [
            (Section::Atajos, Section::Capturas),
            (Section::Historial, Section::Archivos),
            (Section::Privacidad, Section::General),
            (Section::Apariencia, Section::General),
        ] {
            let alias_model = model_of(alias);
            let canonical_model = model_of(canonical);
            assert_eq!(alias_model.section, canonical);
            assert_eq!(
                alias_model, canonical_model,
                "{alias:?} no es alias de {canonical:?}"
            );
        }
        assert_eq!(
            Section::ALL.len(),
            3,
            "la barra lateral tiene tres apartados"
        );

        let general = model_of(Section::General);
        assert!(
            general.footer.is_empty(),
            "el pie de la sección no debe pintar filas"
        );
    }

    #[test]
    fn shortcuts_section_and_card_do_not_repeat_their_title() {
        let es = model_in(Section::Capturas, Lang::Es);
        let en = model_in(Section::Capturas, Lang::En);
        assert_eq!(es.title.as_ref(), "Atajos de teclado");
        assert_eq!(en.title.as_ref(), "Keyboard shortcuts");
        assert_eq!(es.cards[0].id, "capture");
        assert_eq!(es.cards[0].title.as_ref(), "Atajo de captura");
        assert_eq!(en.cards[0].title.as_ref(), "Capture shortcut");
        assert_eq!(es.cards[1].id, "combos");
        assert_eq!(es.cards[1].title.as_ref(), "Combinaciones");
        assert_eq!(en.cards[1].title.as_ref(), "Combinations");
        // La tarjeta de Impr Pant solo existe donde hay servicio Win32.
        if crate::platform::capabilities().printscreen_setup {
            assert_eq!(es.cards[2].id, "printscreen");
            assert_eq!(es.cards[2].title.as_ref(), "Impr Pant en Windows");
            assert_eq!(en.cards[2].title.as_ref(), "Print Screen in Windows");
        } else {
            assert_eq!(es.cards.len(), 2);
            assert_eq!(en.cards.len(), 2);
        }
    }

    #[cfg(windows)]
    #[test]
    fn printscreen_card_returns_with_its_state_rows_and_not_the_old_ones() {
        for lang in Lang::ALL {
            let model = model_in(Section::Capturas, lang);
            assert!(
                model.cards.iter().any(|card| card.id == "printscreen"),
                "{lang:?}: falta la tarjeta de Impr Pant"
            );
            for id in [
                "printscreen-estado",
                "printscreen-entrega",
                "printscreen-respaldo",
            ] {
                assert!(model.find(id).is_some(), "{lang:?}: falta la fila {id}");
            }
            // Las filas del diálogo antiguo no vuelven: la confirmación es el
            // patrón de dos pulsaciones, no botones Sí/No.
            for id in ["impr-pant", "impr-pant-si", "impr-pant-cancelar"] {
                assert!(model.find(id).is_none(), "{lang:?}: reaparece la fila {id}");
            }
        }
        // El catálogo retirado con la tarjeta vieja tampoco vuelve.
        for key in [
            "settings.captures.printscreen",
            "settings.printscreen.alternate",
            "settings.printscreen.fix",
            "settings.status.printscreen_capturador",
            "settings.status.not_checked",
        ] {
            assert!(
                settings_texts::get(key).is_none(),
                "reaparece la clave {key}"
            );
        }
    }

    /// Guardián: el bloque de cuatro consejos del final de «Atajos de teclado»
    /// no vuelve, ni sus textos al catálogo. Los tooltips accesibles de las
    /// filas son otra cosa y se mantienen.
    #[test]
    fn the_hotkey_tips_block_never_comes_back() {
        for language in [Language::Es, Language::En] {
            let mut settings = Settings::default();
            settings.dispatch(SettingsAction::SetLanguage(language));
            settings.select(Section::Capturas);
            let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
            runtime.frame(0.0);
            for element in runtime.elements() {
                let key = element.key.as_deref().unwrap_or("");
                assert!(
                    !key.starts_with("ajustes-atajos-consejos"),
                    "reaparece el bloque de consejos en {language:?}: {key}"
                );
            }
        }
        // Tampoco en el código de producción ni en el catálogo de textos.
        let view_source = include_str!("settings_view.rs");
        let view_production = view_source
            .split("#[cfg(test)]")
            .next()
            .expect("sin sección de implementación");
        assert!(
            !view_production.contains("ajustes-atajos-consejos"),
            "reaparece la clave del bloque de consejos"
        );
        assert!(
            !view_production.contains("tips_block"),
            "reaparece el bloque de consejos"
        );
        let texts_source = include_str!("settings_texts.rs");
        let texts_production = texts_source
            .split("#[cfg(test)]")
            .next()
            .expect("sin sección de implementación");
        assert!(!texts_production.contains("TIPS"), "reaparece TIPS");
        assert!(!texts_production.contains("TipText"), "reaparece TipText");
        assert!(
            !texts_production.contains("tips.hotkeys."),
            "reaparece un consejo del apartado de atajos"
        );
        assert!(
            !texts_production.contains("fn tip("),
            "reaparece la consulta de consejos"
        );
    }

    #[test]
    fn cancel_printscreen_row_action_still_disarms_the_host_dialog() {
        let mut settings = Settings::default();
        settings.dispatch(SettingsAction::UseCapturadorForPrintScreen);
        assert!(settings.printscreen_confirm().is_some());
        apply(&mut settings, &RowAction::CancelPrintScreen);
        assert_eq!(settings.printscreen_confirm(), None);
    }

    #[test]
    fn appearance_is_an_alias_of_general_and_never_a_section() {
        // Regresión: «Texto y foco» y «Valor por defecto» no vuelven, ni sus
        // textos en el catálogo.
        for lang in Lang::ALL {
            let general = model_in(Section::General, lang);
            assert!(general.find("tema").is_some(), "{lang:?}: falta el tema");
            assert!(
                general.find("sonido").is_some(),
                "{lang:?}: falta el sonido"
            );
            for banned in ["contraste", "predeterminado"] {
                assert!(
                    general.find(banned).is_none(),
                    "{lang:?}: reaparece {banned}"
                );
            }
            for banned in [
                "Texto y foco",
                "Valor por defecto",
                "Text and focus",
                "Default value",
            ] {
                assert!(
                    general.rows().all(|row| row.label.as_ref() != banned),
                    "{lang:?}: reaparece «{banned}»"
                );
            }
            // El alias muestra exactamente General, sin sección propia.
            assert_eq!(model_in(Section::Apariencia, lang), general);
        }
        assert!(settings_texts::get("settings.appearance.contrast").is_none());
        assert!(settings_texts::get("settings.appearance.default_value").is_none());
    }

    /// Guardián de la reestructuración: «Apariencia» no puede volver a la barra
    /// lateral y «Capturas» no puede volver como título visible (la variante
    /// interna se conserva por `ui.rs`, pero se presenta como atajos).
    #[test]
    fn appearance_and_captures_do_not_come_back_as_sections() {
        assert!(!Section::ALL.contains(&Section::Apariencia));
        assert_eq!(Section::Apariencia.canonical(), Section::General);
        assert_eq!(Section::Capturas.title(), "Atajos de teclado");
        for section in Section::ALL {
            for lang in Lang::ALL {
                let model = model_in(section, lang);
                for banned in ["Apariencia", "Appearance", "Capturas", "Captures"] {
                    assert_ne!(
                        model.title.as_ref(),
                        banned,
                        "{} en {lang:?}: reaparece la sección «{banned}»",
                        section.id()
                    );
                }
            }
        }
    }

    #[test]
    fn every_used_key_exists_in_settings_texts() {
        for key in VIEW_KEYS {
            assert!(
                settings_texts::has_key(key),
                "la vista usa la clave {key}, que no está en settings_texts"
            );
        }
        for section in Section::ALL {
            assert!(
                settings_texts::has_key(section_key(section)),
                "falta la clave del apartado {}",
                section.id()
            );
            for lang in Lang::ALL {
                let model = model_in(section, lang);
                for row in model.rows().chain(model.footer.iter()) {
                    if row.label_key.is_empty() {
                        continue;
                    }
                    assert!(
                        settings_texts::has_key(row.label_key),
                        "la fila {} usa la clave {} y no existe",
                        row.id,
                        row.label_key
                    );
                }
            }
        }
    }

    #[test]
    fn labels_hints_and_details_come_from_the_catalog_in_both_languages() {
        for section in Section::ALL {
            let es_model = model_in(section, Lang::Es);
            let en_model = model_in(section, Lang::En);
            let es_rows = es_model.flat();
            let en_rows = en_model.flat();
            assert_eq!(es_rows.len(), en_rows.len());

            for (es_row, en_row) in es_rows.iter().zip(en_rows.iter()) {
                assert_eq!(es_row.id, en_row.id);
                assert!(
                    !es_row.label_key.is_empty(),
                    "fila inline {} sin catálogo",
                    es_row.id
                );

                let key = es_row.label_key;
                assert_eq!(es_row.label.as_ref(), settings_texts::label(key, Lang::Es));
                assert_eq!(en_row.label.as_ref(), settings_texts::label(key, Lang::En));
                let expected_es = if VISIBLE_HINTS.contains(&es_row.id) {
                    settings_texts::hint(key, Lang::Es)
                } else {
                    None
                };
                let expected_en = if VISIBLE_HINTS.contains(&en_row.id) {
                    settings_texts::hint(key, Lang::En)
                } else {
                    None
                };
                assert_eq!(es_row.description.as_deref(), expected_es);
                assert_eq!(en_row.description.as_deref(), expected_en);
                assert_eq!(
                    es_row.tooltip.as_deref(),
                    Some(settings_texts::detail(key, Lang::Es).unwrap())
                );
                assert_eq!(
                    en_row.tooltip.as_deref(),
                    Some(settings_texts::detail(key, Lang::En).unwrap())
                );
            }
        }
    }

    #[test]
    fn labels_and_hints_are_short_and_plain_in_both_languages() {
        for section in Section::ALL {
            for lang in Lang::ALL {
                let model = model_in(section, lang);
                for row in model.rows().chain(model.footer.iter()) {
                    let label = row.label.as_ref();
                    assert!(!label.is_empty(), "{} sin etiqueta", row.id);
                    assert!(!label.contains('\n'), "{}: etiqueta con salto", row.id);
                    assert!(
                        label.chars().count() <= 28,
                        "{}: etiqueta de {} caracteres ({label})",
                        row.id,
                        label.chars().count()
                    );
                    for forbidden in FORBIDDEN {
                        assert!(
                            !label.contains(forbidden),
                            "{}: etiqueta técnica con «{forbidden}»",
                            row.id
                        );
                    }
                    if let Some(hint) = &row.description {
                        assert!(!hint.contains('\n'), "{}: pista con salto", row.id);
                        assert!(
                            hint.chars().count() <= MAX_DESCRIPTION_CHARS,
                            "{}: pista de {} caracteres ({hint})",
                            row.id,
                            hint.chars().count()
                        );
                        for forbidden in FORBIDDEN {
                            assert!(
                                !hint.contains(forbidden),
                                "{}: pista técnica con «{forbidden}»",
                                row.id
                            );
                        }
                    }
                    if let Some(value) = &row.value {
                        assert!(!value.contains('\n'), "{}: valor con salto", row.id);
                    }
                    match &row.control {
                        Control::Button { label, .. } => {
                            assert!(!label.contains('\n'), "{}: botón con salto", row.id)
                        }
                        Control::Choice(items, _) => {
                            for item in items {
                                assert!(!item.label.contains('\n'), "{}: opción con salto", row.id);
                            }
                        }
                        Control::Hotkey { value, .. } => {
                            assert!(!value.contains('\n'), "{}: atajo con salto", row.id)
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    /// Textos visibles del modelo con su origen (título, tarjeta, etiqueta,
    /// pista, valor, botón, nota y aviso), para comparar los dos idiomas.
    fn visible_texts(model: &Model) -> Vec<(String, String)> {
        let mut out = vec![("title".to_string(), model.title.to_string())];
        for card in &model.cards {
            out.push((format!("card:{}", card.id), card.title.to_string()));
            for row in &card.rows {
                out.push((format!("label:{}", row.id), row.label.to_string()));
                if let Some(hint) = &row.description {
                    out.push((format!("hint:{}", row.id), hint.to_string()));
                }
                if let Some(value) = &row.value {
                    out.push((format!("value:{}", row.id), value.clone()));
                }
                if let Control::Button { label, .. } = &row.control {
                    out.push((format!("button:{}", row.id), label.to_string()));
                }
            }
            if let Some(note) = &card.note {
                out.push((format!("note:{}", card.id), note.to_string()));
            }
        }
        if let Some((_kind, notice)) = &model.notice {
            out.push(("notice".to_string(), notice.clone()));
        }
        out
    }

    /// Valores que son datos y no texto de la vista: el atajo guardado, la
    /// plantilla del usuario y su vista previa. Se conservan byte a byte.
    fn is_data_value(key: &str) -> bool {
        matches!(
            key,
            "value:capture"
                | "value:capture-fallback"
                | "value:capture-fallback-custom"
                | "value:session_toggle"
                | "value:session_finish"
                | "value:save_batch"
                | "value:plantilla"
                | "value:vista-previa-plantilla"
        )
    }

    /// Textos que pueden coincidir en ambos idiomas sin estar sin traducir:
    /// siglas, nombres propios de formato, la unidad de tamaño y «General»,
    /// que es la misma palabra en español y en inglés (título del apartado).
    fn is_language_neutral(text: &str) -> bool {
        matches!(text, "PNG" | "Local" | "Español" | "English" | "General") || text.ends_with(" MB")
    }

    #[test]
    fn every_visible_text_is_translated_in_both_languages() {
        for section in Section::ALL {
            let es = visible_texts(&model_in(section, Lang::Es));
            let en = visible_texts(&model_in(section, Lang::En));
            assert_eq!(
                es.len(),
                en.len(),
                "{}: el modelo no tiene los mismos textos en ES y EN",
                section.id()
            );
            for ((es_key, es_text), (en_key, en_text)) in es.iter().zip(en.iter()) {
                assert_eq!(
                    es_key,
                    en_key,
                    "{}: el modelo cambia de forma",
                    section.id()
                );
                assert!(
                    !es_text.trim().is_empty(),
                    "{} {es_key}: ES vacío",
                    section.id()
                );
                assert!(
                    !en_text.trim().is_empty(),
                    "{} {en_key}: EN vacío",
                    section.id()
                );
                if es_text == en_text {
                    assert!(
                        is_data_value(es_key) || is_language_neutral(es_text),
                        "{} {es_key}: «{es_text}» es igual en ES y EN",
                        section.id()
                    );
                }
            }
            // Ningún texto EN puede ser, tal cual, un texto ES de otra fila:
            // detecta literales del idioma anterior que sobreviven al cambio.
            let es_texts: HashSet<&str> = es
                .iter()
                .map(|(_, text)| text.as_str())
                .filter(|text| !is_language_neutral(text))
                .collect();
            for (key, text) in &en {
                if is_data_value(key) || is_language_neutral(text) {
                    continue;
                }
                assert!(
                    !es_texts.contains(text.as_str()),
                    "{} {key}: el inglés repite el español «{text}»",
                    section.id()
                );
            }
        }
    }

    #[test]
    fn no_two_rows_share_a_label_within_a_section() {
        // Sin lista blanca: hoy ninguna sección repite etiqueta entre filas.
        // «Historial» es fila y apartado, pero el título no cuenta como fila.
        for section in Section::ALL {
            for lang in Lang::ALL {
                let model = model_in(section, lang);
                let mut seen = HashSet::new();
                for row in model.rows() {
                    assert!(
                        seen.insert(row.label.to_string()),
                        "{} en {lang:?}: etiqueta duplicada «{}»",
                        section.id(),
                        row.label
                    );
                }
            }
        }
    }

    #[test]
    fn switching_language_retranslates_every_section_without_reopening() {
        let mut settings = Settings::default();
        assert_eq!(settings.preferences().language, Language::Es);
        let es_texts: Vec<Vec<(String, String)>> = Section::ALL
            .iter()
            .map(|section| {
                visible_texts(&SettingsView::model(
                    &settings,
                    &SettingsViewState::new(*section).with_language(Lang::Es),
                ))
            })
            .collect();

        settings.dispatch(SettingsAction::SetLanguage(Language::En));
        assert_eq!(settings.preferences().language, Language::En);

        for (index, section) in Section::ALL.iter().enumerate() {
            let state = SettingsViewState::new(*section)
                .with_language(lang_from(settings.preferences().language));
            let en = visible_texts(&SettingsView::model(&settings, &state));
            // La vista pinta sin recargar la ventana ni cambiar de estado.
            let _ = SettingsView::render(&settings, &state, &Look::for_theme(true, 1.0));
            let es_set: HashSet<&str> = es_texts[index]
                .iter()
                .map(|(_, text)| text.as_str())
                .filter(|text| !is_language_neutral(text))
                .collect();
            for (key, text) in &en {
                if is_data_value(key) || is_language_neutral(text) {
                    continue;
                }
                assert!(
                    !es_set.contains(text.as_str()),
                    "{} en EN conserva «{text}» de ES ({key})",
                    section.id()
                );
            }
        }

        // Las filas vivas de Archivos se retraducen al idioma de la vista.
        let en_files = SettingsView::model(
            &settings,
            &SettingsViewState::new(Section::Archivos).with_language(Lang::En),
        );
        assert_eq!(
            find(&en_files, "retencion-dias").label.as_ref(),
            settings_texts::label("settings.history.max_age", Lang::En)
        );
        let es_files = SettingsView::model(
            &settings,
            &SettingsViewState::new(Section::Archivos).with_language(Lang::Es),
        );
        assert_eq!(
            find(&es_files, "retencion-dias").label.as_ref(),
            settings_texts::label("settings.history.max_age", Lang::Es)
        );

        settings.dispatch(SettingsAction::SetLanguage(Language::Es));
        assert_eq!(settings.preferences().language, Language::Es);
        let back = SettingsView::model(
            &settings,
            &SettingsViewState::new(Section::Archivos)
                .with_language(lang_from(settings.preferences().language)),
        );
        assert_eq!(
            find(&back, "retencion-dias").label.as_ref(),
            settings_texts::label("settings.history.max_age", Lang::Es)
        );
    }

    #[test]
    fn host_shortcut_status_is_translated_and_keeps_its_data() {
        // Un choque local hace visible la fila de estado
        // (`shortcut_needs_attention`); el texto del anfitrión se traduce igual.
        let mut prefs = Preferences::default();
        prefs.hotkeys.session_toggle = prefs.hotkeys.capture.clone();
        let (mut settings, _) = recording(prefs, Section::Atajos);
        settings.set_status(RuntimeStatus {
            hotkey_status:
                "Registro aceptado por Windows: 3/4 atajos. Capturar: Windows lo rechazó.".into(),
            ..RuntimeStatus::default()
        });

        let es = SettingsView::model(
            &settings,
            &SettingsViewState::new(Section::Atajos).with_language(Lang::Es),
        );
        let en = SettingsView::model(
            &settings,
            &SettingsViewState::new(Section::Atajos).with_language(Lang::En),
        );
        let note = |model: &Model| {
            model
                .cards
                .iter()
                .find(|card| card.id == "combos")
                .and_then(|card| card.note.as_deref())
                .map(str::to_owned)
        };
        assert_eq!(
            note(&es).as_deref(),
            Some("Registro aceptado por Windows: 3/4 atajos. Capturar: Windows lo rechazó.")
        );
        assert_eq!(
            note(&en).as_deref(),
            Some("Accepted by Windows: 3/4 shortcuts. Capture: Windows lo rechazó.")
        );

        settings.set_status(RuntimeStatus {
            hotkey_status: "Registro de atajos: sin comprobar.".into(),
            ..RuntimeStatus::default()
        });
        let unchecked = SettingsView::model(
            &settings,
            &SettingsViewState::new(Section::Atajos).with_language(Lang::En),
        );
        assert_eq!(
            note(&unchecked).as_deref(),
            Some("Shortcut registration: not checked.")
        );
    }

    #[test]
    fn failed_registration_status_is_translated_and_keeps_its_data() {
        // Formato actual de ui.rs: recuento, una línea por atajo rechazado
        // (campo, combinación, estado y motivo) y la salida sugerida.
        let raw = "No se pudo registrar 2 de 4 atajos. Capturar (Impr Pant): no registrado; atajo ocupado Guardar captura o lote (Ctrl+Mayús+S): no registrado; Windows no lo aceptó. Prueba otra combinación en Ajustes → Atajos o cierra la aplicación que use ese atajo.";
        let mut prefs = Preferences::default();
        prefs.hotkeys.session_toggle = prefs.hotkeys.capture.clone();
        let (mut settings, _) = recording(prefs, Section::Atajos);
        settings.set_status(RuntimeStatus {
            hotkey_status: raw.into(),
            ..RuntimeStatus::default()
        });

        let es = SettingsView::model(
            &settings,
            &SettingsViewState::new(Section::Atajos).with_language(Lang::Es),
        );
        let note = |model: &Model| {
            model
                .cards
                .iter()
                .find(|card| card.id == "combos")
                .and_then(|card| card.note.as_deref())
                .map(str::to_owned)
        };
        assert_eq!(
            note(&es).as_deref(),
            Some(raw),
            "en español el anfitrión ya entrega el texto final"
        );

        let en = SettingsView::model(
            &settings,
            &SettingsViewState::new(Section::Atajos).with_language(Lang::En),
        );
        assert_eq!(
            note(&en).as_deref(),
            Some(
                "Could not register 2 of 4 shortcuts. Capture (Impr Pant): not registered; atajo ocupado Save capture or batch (Ctrl+Mayús+S): not registered; Windows did not accept it. Try another combination in Settings → Shortcuts or close the app using that shortcut."
            )
        );
    }

    #[test]
    fn new_registration_headline_is_translated_without_losing_data() {
        let es = SettingsViewState::new(Section::Atajos);
        let en = SettingsViewState::new(Section::Atajos).with_language(Lang::En);

        // Cadenas reales de `State::shortcut_status()` (ui.rs).
        let accepted =
            "Windows aceptó 4 de 4 registros. La entrega de las teclas no está verificada.";
        assert_eq!(
            hotkey_status_text(&es, accepted),
            accepted,
            "en español se conserva"
        );
        assert_eq!(
            hotkey_status_text(&en, accepted),
            "Windows accepted 4 of 4 registrations. Key delivery is not verified."
        );

        let blocked = "Windows aceptó 4 de 4 registros. Ojo: Capturar (Impr Pant) la recibe Recortes de Windows; Capturador no la verá.";
        assert_eq!(hotkey_status_text(&es, blocked), blocked);
        assert_eq!(
            hotkey_status_text(&en, blocked),
            "Windows accepted 4 of 4 registrations. Warning: Capture (Impr Pant) is received by Recortes de Windows; Capturador will not receive it."
        );

        let verified = "Windows aceptó 4 de 4 registros. Entrega comprobada en 1 de 4; el resto sin verificar.";
        assert_eq!(
            hotkey_status_text(&en, verified),
            "Windows accepted 4 of 4 registrations. Delivery verified in 1 of 4; the rest unverified."
        );

        let refused = "Windows rechazó 1 de 4 registros. Capturar (Impr Pant): no registrado; atajo ocupado Prueba otra combinación en Ajustes → Atajos o cierra la aplicación que use ese atajo.";
        assert_eq!(
            hotkey_status_text(&en, refused),
            "Windows refused 1 of 4 registrations. Capture (Impr Pant): not registered; atajo ocupado Try another combination in Settings → Shortcuts or close the app using that shortcut."
        );

        assert_eq!(
            hotkey_status_text(&en, "No hay atajos configurados."),
            "No shortcuts configured."
        );

        // Los formatos antiguos siguen traduciéndose.
        assert_eq!(
            hotkey_status_text(&en, "Registro aceptado por Windows: 3/4 atajos."),
            "Accepted by Windows: 3/4 shortcuts."
        );
    }

    #[test]
    fn the_shortcut_status_note_only_appears_when_a_shortcut_needs_attention() {
        fn has_note(model: &Model) -> bool {
            // Solo la nota de la tarjeta de combinaciones: la de Impr Pant
            // (cierre de sesión) es informativa y está siempre.
            model
                .cards
                .iter()
                .find(|card| card.id == "combos")
                .is_some_and(|card| card.note.is_some())
        }

        let ok = model_of(Section::Atajos);
        assert!(
            !has_note(&ok),
            "con cuatro atajos distintos no se pinta la nota de estado"
        );

        let mut prefs = Preferences::default();
        prefs.hotkeys.session_toggle = prefs.hotkeys.capture.clone();
        let (duplicated, _) = recording(prefs, Section::Atajos);
        let model = SettingsView::model(&duplicated, &SettingsViewState::new(Section::Atajos));
        assert!(
            has_note(&model),
            "un choque entre atajos debe mostrar la nota"
        );

        let mut prefs = Preferences::default();
        prefs.hotkeys.save_batch.clear();
        let (empty, _) = recording(prefs, Section::Atajos);
        let model = SettingsView::model(&empty, &SettingsViewState::new(Section::Atajos));
        assert!(has_note(&model), "un atajo vacío debe mostrar la nota");
    }

    #[test]
    fn details_are_longer_than_hints_and_never_row_text() {
        for section in Section::ALL {
            let model = model_in(section, Lang::Es);
            for row in model.rows() {
                if row.label_key.is_empty() {
                    continue;
                }
                let detail = settings_texts::detail(row.label_key, Lang::Es).unwrap();
                assert_eq!(row.tooltip.as_deref(), Some(detail));
                if let Some(hint) = &row.description {
                    assert_ne!(
                        hint.as_ref(),
                        detail,
                        "{}: el detalle no va en la fila",
                        row.id
                    );
                }
            }
        }
    }

    #[test]
    fn hints_are_optional_and_can_disappear_when_the_state_makes_them_false() {
        // Solo la fila documentada («confirmar») puede llevar pista.
        for section in Section::ALL {
            for row in model_of(section).rows() {
                assert!(
                    row.id == "confirmar" || row.description.is_none(),
                    "{} de {} no debería llevar pista",
                    row.id,
                    section.id()
                );
            }
        }
    }

    #[test]
    fn inline_rows_are_the_only_ones_without_a_catalog_key() {
        let mut inline = std::collections::BTreeSet::new();
        for section in Section::ALL {
            let model = model_of(section);
            for row in model.rows().chain(model.footer.iter()) {
                if row.label_key.is_empty() {
                    inline.insert(row.id);
                }
            }
        }
        assert!(
            inline.is_empty(),
            "sin filas inline en el modelo: {inline:?}"
        );
    }

    #[test]
    fn the_start_on_login_row_is_gone_in_every_section_language_and_search() {
        for lang in Lang::ALL {
            for section in Section::ALL {
                let model = model_in(section, lang);
                for row in model.rows().chain(model.footer.iter()) {
                    assert_ne!(row.id, "abrir-en-sesion", "{}: sigue la fila", section.id());
                    assert!(
                        !row.label.contains("Empezar en sesión")
                            && !row.label.contains("Start in a session"),
                        "{}: sigue el texto «{}»",
                        section.id(),
                        row.label
                    );
                    assert!(
                        !row.description
                            .as_deref()
                            .is_some_and(|hint| hint.contains("Abre una sesión")
                                || hint.contains("Opens a session")),
                        "{}: sigue el subtítulo de la fila retirada",
                        section.id()
                    );
                }
            }
            for query in ["sesión", "sesion", "session", "login"] {
                let filtered = SettingsView::model(
                    &Settings::default(),
                    &SettingsViewState::new(Section::General)
                        .with_language(lang)
                        .with_query(query),
                );
                assert!(
                    filtered.rows().all(|row| row.id != "abrir-en-sesion"),
                    "la búsqueda «{query}» devuelve la fila retirada"
                );
            }
        }
        // La clase de acción tampoco existe ya: no se puede despachar.
        assert!(
            !ActionClass::ALL
                .iter()
                .any(|class| class.id() == "SetStartOnLogin")
        );
    }

    #[test]
    fn auto_hide_panel_still_dispatches_one_action_and_reverts_on_reject() {
        let mut settings = Settings::default();
        let model = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let index = index_of(&model, "auto-ocultar");
        let action = match SettingsView::activate(&model, index) {
            Some(RowAction::Dispatch(action)) => action,
            other => panic!("auto-ocultar no despacha una acción: {other:?}"),
        };
        assert_eq!(action, SettingsAction::SetAutoHidePanel(true));
        assert_eq!(
            SettingsView::step(&model, index, 1),
            Some(RowAction::Dispatch(action.clone())),
            "on es una sola acción"
        );
        assert_eq!(SettingsView::step(&model, index, -1), None);

        settings.dispatch(action);
        assert!(settings.preferences().auto_hide_panel);
        settings.reject("No se pudo aplicar");
        assert!(
            !settings.preferences().auto_hide_panel,
            "rechazar revierte el único cambio"
        );
    }

    #[test]
    fn capture_sound_toggle_is_on_by_default_and_dispatches_both_ways() {
        let mut settings = Settings::default();
        assert!(settings.preferences().capture_sound);
        let model = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let index = index_of(&model, "sonido");
        assert!(matches!(
            &find(&model, "sonido").control,
            Control::Toggle(true)
        ));
        assert_eq!(
            SettingsView::activate(&model, index),
            Some(RowAction::Dispatch(SettingsAction::SetCaptureSound(false)))
        );
        assert_eq!(
            SettingsView::step(&model, index, -1),
            Some(RowAction::Dispatch(SettingsAction::SetCaptureSound(false))),
            "← apaga el sonido activo"
        );

        let action = SettingsView::activate(&model, index).expect("sonido");
        apply(&mut settings, &action);
        assert!(!settings.preferences().capture_sound);
        let model = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let index = index_of(&model, "sonido");
        assert!(matches!(
            &find(&model, "sonido").control,
            Control::Toggle(false)
        ));
        assert_eq!(
            SettingsView::activate(&model, index),
            Some(RowAction::Dispatch(SettingsAction::SetCaptureSound(true)))
        );

        // Paridad ES/EN del catálogo.
        let es = model_in(Section::General, Lang::Es);
        let en = model_in(Section::General, Lang::En);
        assert_eq!(find(&es, "sonido").label.as_ref(), "Sonido al capturar");
        assert_eq!(find(&en, "sonido").label.as_ref(), "Sound on capture");
        assert_eq!(
            settings_texts::hint("settings.general.capture_sound", Lang::Es).is_some(),
            settings_texts::hint("settings.general.capture_sound", Lang::En).is_some()
        );
    }

    #[test]
    fn card_titles_are_bilingual_and_have_no_catalog_key() {
        for section in Section::ALL {
            let es_model = model_in(section, Lang::Es);
            let en_model = model_in(section, Lang::En);
            for (es_card, en_card) in es_model.cards.iter().zip(en_model.cards.iter()) {
                assert_eq!(es_card.id, en_card.id);
                assert!(es_card.title_key.is_empty());
                if es_card.title.as_ref() != en_card.title.as_ref() {
                    assert!(!en_card.title.is_empty());
                }
            }
        }
        let general = model_in(Section::General, Lang::En);
        assert_eq!(general.cards[0].title.as_ref(), "Application");
        assert_eq!(general.title.as_ref(), "General");
    }

    #[test]
    fn activate_opens_the_choice_instead_of_cycling_and_keeps_every_other_control() {
        // Nada de ciclado: activar una elección abre el desplegable con la
        // opción actual resaltada, sin cambiar el valor.
        let mut settings = Settings::default();
        let general = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let index = index_of(&general, "tema");
        let action = SettingsView::activate(&general, index);
        assert_eq!(
            action,
            Some(RowAction::OpenChoice {
                section: Section::General,
                row: "tema",
                selected: 2,
            })
        );
        apply(&mut settings, action.as_ref().expect("tema abre"));
        assert_eq!(
            settings.preferences().theme,
            Theme::System,
            "activar una elección no cambia el valor"
        );
        assert_eq!(
            settings.open_choice(),
            Some(OpenChoice {
                section: Section::General,
                row: "tema",
                highlight: 2,
            })
        );
        // Volver a activar la misma fila cierra (toggle, sin emitir nada).
        apply(&mut settings, action.as_ref().expect("tema abre"));
        assert_eq!(settings.open_choice(), None);

        // El resto de controles resuelven como antes.
        let general = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let index = index_of(&general, "auto-ocultar");
        assert_eq!(
            SettingsView::activate(&general, index),
            Some(RowAction::Dispatch(SettingsAction::SetAutoHidePanel(true)))
        );
        let index = index_of(&general, "restablecer");
        assert_eq!(
            SettingsView::activate(&general, index),
            Some(RowAction::Dispatch(SettingsAction::ResetDefaults))
        );
        let atajos = SettingsView::model(&settings, &SettingsViewState::new(Section::Atajos));
        let index = index_of(&atajos, "capture");
        assert_eq!(
            SettingsView::activate(&atajos, index),
            Some(RowAction::BeginHotkey(HotkeyField::Capture))
        );

        // Ninguna elección emite una acción al activarse.
        for section in Section::ALL {
            let model = model_of(section);
            for row in model.rows() {
                if !matches!(row.control, Control::Choice(..)) {
                    continue;
                }
                let index = index_of(&model, row.id);
                assert!(
                    matches!(
                        SettingsView::activate(&model, index),
                        Some(RowAction::OpenChoice { .. })
                    ),
                    "{} de {section:?} no abre el desplegable",
                    row.id
                );
            }
        }
    }

    #[test]
    fn step_never_changes_a_choice_value() {
        let settings = Settings::default();
        let general_with_theme =
            SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let index = index_of(&general_with_theme, "tema");
        for delta in [-1, 0, 1] {
            assert_eq!(
                SettingsView::step(&general_with_theme, index, delta),
                None,
                "←/→ no cambian una elección (delta {delta})"
            );
        }

        // El interruptor sigue teniendo paso: es el único control con uno.
        let general = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let index = index_of(&general, "auto-ocultar");
        assert_eq!(
            SettingsView::step(&general, index, 1),
            Some(RowAction::Dispatch(SettingsAction::SetAutoHidePanel(true)))
        );
        assert_eq!(
            SettingsView::step(&general, index, -1),
            None,
            "apagar algo ya apagado no emite nada"
        );

        for section in Section::ALL {
            let model = model_of(section);
            for row in model.rows() {
                if matches!(row.control, Control::Choice(..)) {
                    let index = index_of(&model, row.id);
                    assert_eq!(SettingsView::step(&model, index, 1), None, "{}", row.id);
                    assert_eq!(SettingsView::step(&model, index, -1), None, "{}", row.id);
                }
            }
        }
    }

    // -- desplegables de elección ------------------------------------------

    /// Panel con las acciones emitidas registradas (para comparar exactamente
    /// lo que sale al elegir).
    fn recording(
        prefs: Preferences,
        section: Section,
    ) -> (Settings, Arc<std::sync::Mutex<Vec<SettingsAction>>>) {
        let log = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&log);
        let mut settings = Settings::with_preferences(
            prefs,
            Arc::new(move |action| sink.lock().expect("registro").push(action)),
        );
        settings.select(section);
        (settings, log)
    }

    fn emitted(log: &Arc<std::sync::Mutex<Vec<SettingsAction>>>) -> Vec<SettingsAction> {
        log.lock().expect("registro").clone()
    }

    fn element<'a>(elements: &'a [ElementInfo], key: &str) -> &'a ElementInfo {
        elements
            .iter()
            .find(|element| element.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("falta {key}"))
    }

    fn open_items(section: Section, row: &str) -> usize {
        let model = SettingsView::model(&Settings::default(), &SettingsViewState::new(section));
        match &find(&model, row).control {
            Control::Choice(items, _) => items.len(),
            other => panic!("{row} no es una elección: {other:?}"),
        }
    }

    #[test]
    fn open_choice_lists_exactly_the_options_of_the_control() {
        // El modelo abierto lleva los ítems del control, sin recortes.
        for (section, row, expected) in [
            (
                Section::General,
                "tema",
                theme_choice(Theme::System, Lang::Es).0,
            ),
            (Section::General, "idioma", language_choice(Language::Es).0),
        ] {
            let settings = Settings::default();
            let model = SettingsView::model(&settings, &SettingsViewState::new(section));
            match &find(&model, row).control {
                Control::Choice(items, _) => assert_eq!(items, &expected),
                other => panic!("{row} no es una elección: {other:?}"),
            }

            let mut settings = Settings::default();
            settings.select(section);
            settings.open_choice_at(section, row, 0);
            let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
            // El overlay anclado necesita medir su fila: se monta en el segundo.
            runtime.frame(0.0);
            runtime.frame(0.0);
            let elements = runtime.elements();
            let anchor = row_key(section, row);
            for (index, item) in expected.iter().enumerate() {
                let element = element(&elements, &choice_item_key(&anchor, index));
                assert_eq!(element.role, "option");
                assert_eq!(
                    element.label.as_deref(),
                    Some(item.label.as_str()),
                    "{row}: la opción {index} no coincide"
                );
            }
            let absent = choice_item_key(&anchor, expected.len());
            assert!(
                !elements
                    .iter()
                    .any(|element| element.key.as_deref() == Some(absent.as_str())),
                "{row}: el popup lista una opción de más"
            );
        }

        // Idioma: las dos opciones, en español y en inglés.
        let en = theme_choice(Theme::System, Lang::En).0;
        assert_eq!(
            en.iter()
                .map(|item| item.label.as_str())
                .collect::<Vec<_>>(),
            vec!["Dark", "Light", "System"]
        );
    }

    #[test]
    fn the_open_choice_marks_the_persisted_value() {
        for (theme, index) in [(Theme::Dark, 0usize), (Theme::Light, 1), (Theme::System, 2)] {
            let prefs = Preferences {
                theme,
                ..Preferences::default()
            };
            let mut settings =
                Settings::with_preferences(prefs.clone(), Arc::new(|_: SettingsAction| {}));
            let model =
                SettingsView::model(&settings, &SettingsViewState::new(Section::Apariencia));
            match &find(&model, "tema").control {
                Control::Choice(items, selected) => {
                    assert_eq!(*selected, index, "el índice no es el valor persistido");
                    assert_eq!(items, &theme_choice(theme, Lang::Es).0);
                }
                other => panic!("tema no es una elección: {other:?}"),
            }

            settings.select(Section::Apariencia);
            settings.open_choice_at(Section::Apariencia, "tema", index);
            let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
            runtime.frame(0.0);
            runtime.frame(0.0);
            let elements = runtime.elements();
            let anchor = row_key(Section::Apariencia, "tema");
            let check_key = choice_check_key(&anchor);
            let marks: Vec<_> = elements
                .iter()
                .filter(|element| element.key.as_deref() == Some(check_key.as_str()))
                .collect();
            assert_eq!(marks.len(), 1, "solo la opción actual lleva marca");
            let chosen = element(&elements, &choice_item_key(&anchor, index)).rect;
            let mark = marks[0].rect;
            assert!(
                mark[1] >= chosen[1] - 0.5 && mark[1] + mark[3] <= chosen[1] + chosen[3] + 0.5,
                "la marca no está en la opción {index}: {mark:?} fuera de {chosen:?}"
            );
            // Y la opción actual va en color de acento (el check no tiene fill
            // propio: se pinta con trazo, así que se comprueba el texto).
            let chosen_row = element(&elements, &choice_item_key(&anchor, index));
            let label = elements
                .iter()
                .find(|element| {
                    element.path.starts_with(&chosen_row.path)
                        && element.text.as_deref() == chosen_row.label.as_deref()
                })
                .unwrap_or_else(|| panic!("sin texto en la opción {index}"));
            let other = (index + 1) % 3;
            let other_row = element(&elements, &choice_item_key(&anchor, other));
            let other_label = elements
                .iter()
                .find(|element| {
                    element.path.starts_with(&other_row.path)
                        && element.text.as_deref() == other_row.label.as_deref()
                })
                .unwrap_or_else(|| panic!("sin texto en la opción {other}"));
            assert!(label.text_color.is_some(), "la opción actual va sin color");
            assert_ne!(
                label.text_color, other_label.text_color,
                "la opción actual no se distingue por color de las demás"
            );
        }

        // Idioma: la marca cae en «Español» o «English» según lo guardado.
        for (language, index) in [(Language::Es, 0usize), (Language::En, 1)] {
            let prefs = Preferences {
                language,
                ..Preferences::default()
            };
            let settings = Settings::with_preferences(prefs, Arc::new(|_: SettingsAction| {}));
            let model = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
            match &find(&model, "idioma").control {
                Control::Choice(items, selected) => {
                    assert_eq!(*selected, index);
                    assert_eq!(items, &language_choice(language).0);
                }
                other => panic!("idioma no es una elección: {other:?}"),
            }
        }
    }

    #[test]
    fn choosing_with_the_mouse_emits_the_same_action_and_closes() {
        let (settings, log) = recording(Preferences::default(), Section::Apariencia);
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.state.open_choice_at(Section::Apariencia, "tema", 0);
        runtime.frame(0.0);

        let key = choice_item_key(&row_key(Section::Apariencia, "tema"), 1);
        runtime.click(&key);

        assert_eq!(runtime.state.preferences().theme, Theme::Light);
        assert_eq!(runtime.state.open_choice(), None, "elegir cierra el popup");
        assert_eq!(
            emitted(&log),
            vec![SettingsAction::SetTheme(Theme::Light)],
            "una sola acción, la misma que el control"
        );

        // Clic en la fila abierta: el scrim cierra (toggle) sin emitir nada.
        let anchor = row_key(Section::Apariencia, "tema");
        runtime.state.open_choice_at(Section::Apariencia, "tema", 1);
        runtime.frame(0.0);
        runtime.click(&anchor);
        assert_eq!(
            runtime.state.open_choice(),
            None,
            "clic en la fila abierta cierra"
        );

        // Cerrado, un clic en la fila lo abre con la opción persistida.
        runtime.frame(0.0);
        runtime.click(&anchor);
        assert_eq!(
            runtime.state.open_choice(),
            Some(OpenChoice {
                section: Section::General,
                row: "tema",
                highlight: 1,
            }),
            "clic en la fila cerrada abre con la opción actual"
        );

        // Y otro clic lo vuelve a cerrar.
        runtime.frame(0.0);
        runtime.click(&anchor);
        assert_eq!(runtime.state.open_choice(), None);
        assert_eq!(
            emitted(&log),
            vec![SettingsAction::SetTheme(Theme::Light)],
            "abrir y cerrar no emite acciones"
        );
    }

    #[test]
    fn keyboard_moves_the_highlight_with_wrap_and_confirms() {
        let (settings, log) = recording(Preferences::default(), Section::Apariencia);
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.state.open_choice_at(Section::Apariencia, "tema", 0);
        runtime.frame(0.0);
        assert_eq!(
            runtime.state.open_choice().map(|open| open.highlight),
            Some(0)
        );

        for (key, expected) in [
            (Key::Down, 1usize),
            (Key::Down, 2),
            (Key::Down, 0),
            (Key::Up, 2),
        ] {
            runtime.key(KeyEvent {
                key: key.clone(),
                mods: Mods::default(),
            });
            runtime.frame(0.0);
            assert_eq!(
                runtime.state.open_choice().map(|open| open.highlight),
                Some(expected),
                "el resaltado no se movió con {key:?}"
            );
        }

        // ←/→ no cambian el valor en silencio ni mueven el resaltado.
        for key in [Key::Left, Key::Right] {
            runtime.key(KeyEvent {
                key,
                mods: Mods::default(),
            });
            runtime.frame(0.0);
            assert_eq!(
                runtime.state.open_choice().map(|open| open.highlight),
                Some(2)
            );
        }
        assert_eq!(runtime.state.preferences().theme, Theme::System);
        assert!(emitted(&log).is_empty(), "navegar no emite nada");

        // Enter confirma la opción resaltada y cierra.
        runtime.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        runtime.frame(0.0);
        assert_eq!(runtime.state.preferences().theme, Theme::System);
        assert_eq!(runtime.state.open_choice(), None);
        assert_eq!(emitted(&log), vec![SettingsAction::SetTheme(Theme::System)]);
    }

    #[test]
    fn escape_closes_the_popup_without_changing_or_emitting() {
        let (settings, log) = recording(Preferences::default(), Section::Apariencia);
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.state.open_choice_at(Section::Apariencia, "tema", 2);
        runtime.frame(0.0);
        let before = runtime.state.preferences().clone();

        runtime.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        runtime.frame(0.0);

        assert_eq!(
            runtime.state.preferences(),
            &before,
            "Escape no cambia nada"
        );
        assert_eq!(runtime.state.open_choice(), None, "Escape cierra el popup");
        assert!(emitted(&log).is_empty(), "Escape no emite ninguna acción");
    }

    /// Tab y Shift+Tab cierran la elección y siguen tabulando; Enter después
    /// ya no puede confirmar una opción que el usuario no ve (FULL-21 H1).
    #[test]
    fn tab_closes_the_choice_and_enter_no_longer_confirms_a_hidden_option() {
        let prefs = Preferences {
            theme: Theme::Light,
            ..Preferences::default()
        };
        let (settings, log) = recording(prefs, Section::Apariencia);
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.frame(0.0);
        let anchor = row_key(Section::Apariencia, "tema");

        for (mods, label) in [
            (Mods::default(), "Tab"),
            (
                Mods {
                    shift: true,
                    ..Mods::default()
                },
                "Shift+Tab",
            ),
        ] {
            runtime.update(|s, _| s.select(Section::Apariencia));
            runtime.frame(0.0);
            let target = anchor.clone();
            runtime.update(move |_, tx| tx.focus(target, true));
            runtime.frame(0.0);
            runtime.update(|s, _| s.open_choice_at(Section::Apariencia, "tema", 2));
            runtime.frame(0.0);
            assert_eq!(
                runtime.state.open_choice().map(|open| open.highlight),
                Some(2),
                "{label}: el popup no estaba abierto en «Sistema»"
            );

            let emitted_before = emitted(&log).len();
            runtime.key(KeyEvent {
                key: Key::Tab,
                mods,
            });
            runtime.frame(0.0);

            assert_eq!(
                runtime.state.open_choice(),
                None,
                "{label} no cierra la elección"
            );
            assert!(
                runtime.find(&format!("{anchor}-popup")).is_none(),
                "{label}: el popup sigue montado"
            );
            assert_eq!(
                emitted(&log).len(),
                emitted_before,
                "{label} no elige nada: {:?}",
                emitted(&log)
            );
            let elements = runtime.elements();
            let focused = elements
                .iter()
                .find(|element| element.focused)
                .and_then(|element| element.key.clone());
            assert!(focused.is_some(), "{label} no movió el foco");
            assert_ne!(
                focused.as_deref(),
                Some(anchor.as_str()),
                "{label}: el foco se quedó en la fila del popup"
            );

            // Enter actúa sobre la fila nueva, no sobre la opción «Sistema».
            runtime.key(KeyEvent {
                key: Key::Enter,
                mods: Mods::default(),
            });
            runtime.frame(0.0);
            assert_eq!(
                runtime.state.preferences().theme,
                Theme::Light,
                "{label}: Enter confirmó la opción oculta"
            );
        }
    }

    #[test]
    fn clicking_outside_closes_without_emitting() {
        let (settings, log) = recording(Preferences::default(), Section::Apariencia);
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.state.open_choice_at(Section::Apariencia, "tema", 1);
        runtime.frame(0.0);

        // Un control del panel, fuera del popup: el scrim se lleva la pulsación.
        runtime.click(&nav_key(Section::General));

        assert_eq!(runtime.state.open_choice(), None, "clic fuera cierra");
        assert_eq!(runtime.state.preferences().theme, Theme::System);
        assert!(emitted(&log).is_empty(), "cerrar no emite ninguna acción");
    }

    #[test]
    fn popup_opens_above_only_when_there_is_no_room_below() {
        assert!(
            !popup_opens_above(300.0, 300.0, 120.0),
            "cabe abajo: se abre abajo"
        );
        assert!(
            popup_opens_above(300.0, 60.0, 120.0),
            "no cabe abajo y sí arriba: se abre arriba"
        );
        assert!(
            popup_opens_above(200.0, 40.0, 500.0),
            "no cabe en ningún lado: el lado con más sitio"
        );
        assert!(
            !popup_opens_above(40.0, 200.0, 500.0),
            "no cabe en ningún lado: abajo hay más sitio"
        );
        assert!(!popup_opens_above(300.0, 300.0, 300.0), "justo cabe abajo");
    }

    #[test]
    fn popup_renders_without_clipping_in_both_themes_and_scales() {
        for dark in [true, false] {
            for scale in [1.25, 1.5, 2.0] {
                for (section, row) in [(Section::General, "idioma"), (Section::General, "tema")] {
                    let mut settings = Settings::default();
                    settings.select(section);
                    settings.open_choice_at(section, row, 0);
                    let mut runtime =
                        Runtime::new(settings, view, WINDOW_SIZE, Env::new(dark, scale));
                    runtime.frame(0.0);
                    runtime.frame(0.0);
                    let elements = runtime.elements();
                    let anchor = row_key(section, row);
                    let popup_key = format!("{anchor}-popup");
                    let popup = element(&elements, &popup_key).rect;
                    assert!(
                        popup[2] > 0.0 && popup[3] > 0.0,
                        "{row} ({dark}, x{scale}): popup sin tamaño {popup:?}"
                    );
                    assert!(
                        popup[0] >= -0.5
                            && popup[1] >= -0.5
                            && popup[0] + popup[2] <= WINDOW_SIZE.0 + 0.5
                            && popup[1] + popup[3] <= WINDOW_SIZE.1 + 0.5,
                        "{row} ({dark}, x{scale}): el popup se sale de la ventana {popup:?}"
                    );
                    let row_rect = element(&elements, &anchor).rect;
                    if row == "idioma" {
                        assert!(
                            popup[1] >= row_rect[1] + row_rect[3] - 0.5,
                            "idioma ({dark}, x{scale}): con sitio abajo, el popup no se abre debajo"
                        );
                    }
                    for index in 0..open_items(section, row) {
                        let item = element(&elements, &choice_item_key(&anchor, index));
                        assert!(
                            item.visible[2] >= item.rect[2] - 0.5
                                && item.visible[3] >= item.rect[3] - 0.5,
                            "{row} ({dark}, x{scale}): la opción {index} se recorta {:?} de {:?}",
                            item.visible,
                            item.rect
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn keyboard_focus_walks_the_visible_rows() {
        let mut state = SettingsViewState::new(Section::General);
        assert_eq!(state.focused_row, None);
        state.focus_next(4);
        assert_eq!(state.focused_row, Some(0));
        state.focus_next(4);
        state.focus_next(4);
        state.focus_next(4);
        assert_eq!(state.focused_row, Some(3), "no se sale de la lista");
        state.focus_prev();
        assert_eq!(state.focused_row, Some(2));
        state.focus_prev();
        state.focus_prev();
        state.focus_prev();
        assert_eq!(state.focused_row, Some(0), "no baja de cero");
        state.focus_last(4);
        assert_eq!(state.focused_row, Some(3));
        state.focus_first();
        assert_eq!(state.focused_row, Some(0));
        state.clear_focus();
        assert_eq!(state.focused_row, None);
        state.focus_next(0);
        assert_eq!(state.focused_row, None);
    }

    #[test]
    fn arrow_navigation_walks_interactive_rows() {
        let model = model_of(Section::General);
        let rows = model.flat();
        let language = index_of(&model, "idioma");
        let theme = index_of(&model, "tema");
        let startup = index_of(&model, "inicio-sesion");

        assert_eq!(
            nearest_interactive_row(&rows, language, 1),
            Some(theme),
            "↓ pasa a la siguiente fila"
        );
        assert_eq!(
            nearest_interactive_row(&rows, startup, -1),
            Some(theme),
            "↑ vuelve a la anterior"
        );
        assert_eq!(
            nearest_interactive_row(&rows, rows.len() - 1, 1),
            None,
            "el final no inventa destino"
        );
    }

    #[test]
    fn the_focused_row_is_the_one_that_activates() {
        let settings = Settings::default();
        let model = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        let target = index_of(&model, "inicio-sesion");
        let mut state = SettingsViewState::new(Section::General);
        state.focused_row = Some(target);
        let action = SettingsView::activate(&model, state.focused_row.unwrap());
        assert_eq!(
            action,
            Some(RowAction::Dispatch(SettingsAction::SetStartup(true)))
        );
    }

    #[test]
    fn model_reflects_preferences_and_runtime_status() {
        let mut settings = Settings::default();
        settings.set_status(RuntimeStatus {
            history_entries: 4,
            history_selected_ids: vec![2],
            history_has_preview: true,
            startup_enabled: true,
            hotkey_status: "Registrados 4 de 4".into(),
            ..RuntimeStatus::default()
        });

        let general = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        assert!(matches!(
            &find(&general, "inicio-sesion").control,
            Control::Toggle(true)
        ));
        let historial = SettingsView::model(&settings, &SettingsViewState::new(Section::Historial));
        assert_eq!(
            historial.section,
            Section::Archivos,
            "Historial es un alias"
        );
        assert!(find(&historial, "confirmar").enabled);
        assert!(find(&historial, "vista-previa").enabled);

        let historial_en = SettingsView::model(
            &settings,
            &SettingsViewState::new(Section::Historial).with_language(Lang::En),
        );
        assert_eq!(
            find(&historial_en, "retencion-dias").value.as_deref(),
            Some(settings_texts::label("settings.retention.never", Lang::En))
        );
    }

    /// La vista previa de retención no exige selección: `preview_history`
    /// aplica la retención cuando la selección está vacía (FULL-11 H-01).
    #[test]
    fn retention_preview_is_reachable_without_selection() {
        let state = SettingsViewState::new(Section::Historial);
        let mut settings = Settings::default();
        settings.set_status(RuntimeStatus {
            history_entries: 3,
            ..RuntimeStatus::default()
        });

        let model = SettingsView::model(&settings, &state);
        assert!(
            find(&model, "vista-previa").enabled,
            "sin selección la retención debe poder previsualizarse"
        );
        assert_eq!(
            SettingsView::activate(&model, index_of(&model, "vista-previa")),
            Some(RowAction::Dispatch(SettingsAction::PreviewHistoryDelete(
                Vec::new()
            ))),
            "sin selección la acción planifica la retención"
        );

        // Con selección se conserva el borrado explícito de esos ids.
        settings.set_status(RuntimeStatus {
            history_entries: 3,
            history_selected_ids: vec![4, 5],
            ..RuntimeStatus::default()
        });
        let model = SettingsView::model(&settings, &state);
        assert_eq!(
            SettingsView::activate(&model, index_of(&model, "vista-previa")),
            Some(RowAction::Dispatch(SettingsAction::PreviewHistoryDelete(
                vec![4, 5]
            )))
        );

        // Historial vacío: no hay nada que previsualizar.
        settings.set_status(RuntimeStatus::default());
        let model = SettingsView::model(&settings, &state);
        assert!(!find(&model, "vista-previa").enabled);
    }

    #[test]
    fn query_filters_rows_without_touching_the_rest() {
        let settings = Settings::default();
        let state = SettingsViewState::new(Section::General).with_query("idioma");
        let model = SettingsView::model(&settings, &state);
        assert_eq!(
            model.rows().map(|row| row.id).collect::<Vec<_>>(),
            vec!["idioma"]
        );
        assert_eq!(model.query.as_deref(), Some("idioma"));

        let state = SettingsViewState::new(Section::General).with_query("zzz");
        let empty = SettingsView::model(&settings, &state);
        assert!(empty.is_empty());
    }

    #[test]
    fn text_provider_overrides_labels_and_keeps_details() {
        let provider: TextProvider = Arc::new(|key: &str| match key {
            "settings.section.general" => Some("General (catálogo propio)".to_string()),
            "settings.general.language" => Some("Lengua".to_string()),
            _ => None,
        });
        let state = SettingsViewState::new(Section::General).with_text(provider);
        let model = SettingsView::model(&Settings::default(), &state);
        assert_eq!(model.title, "General (catálogo propio)");
        let idioma = find(&model, "idioma");
        assert_eq!(idioma.label.as_ref(), "Lengua");
        assert!(
            idioma.description.is_none(),
            "solo quedan tres pistas visibles"
        );
        assert_eq!(
            idioma.tooltip.as_deref(),
            settings_texts::detail("settings.general.language", Lang::Es)
        );
        // Sin entrada en el proveedor manda el catálogo.
        assert_eq!(
            find(&model, "restablecer").label.as_ref(),
            "Restablecer valores"
        );
    }

    #[test]
    fn row_and_nav_keys_are_unique_and_stable() {
        for section in Section::ALL {
            for lang in Lang::ALL {
                let model = model_in(section, lang);
                let keys: Vec<String> = model.rows().map(|row| row_key(section, row.id)).collect();
                let unique: HashSet<&String> = keys.iter().collect();
                assert_eq!(keys.len(), unique.len(), "claves repetidas en {section:?}");
                assert!(keys.iter().all(|key| key.starts_with("ajustes-")));
            }
            assert_eq!(nav_key(section), format!("ajustes-nav-{}", section.id()));

            let ids: Vec<&str> = model_of(section).flat().iter().map(|row| row.id).collect();
            let unique: HashSet<&&str> = ids.iter().collect();
            assert_eq!(ids.len(), unique.len(), "ids repetidos en {section:?}");
        }
    }

    #[test]
    fn rows_and_nav_items_keep_their_fill_under_the_pointer() {
        let mut settings = Settings::default();
        settings.select(Section::General);
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.frame(0.0);

        for key in [
            row_key(Section::General, "idioma"),
            nav_key(Section::Capturas),
        ] {
            let (rect, rest) = {
                let elements = runtime.elements();
                let element = element(&elements, &key);
                (element.rect, element.fill)
            };
            // Borde izquierdo de la fila: dentro del relleno, fuera de los hijos.
            runtime.pointer_move(rect[0] + 2.0, rect[1] + rect[3] * 0.5);
            for _ in 0..3 {
                runtime.frame(0.016);
            }
            let hovered = {
                let elements = runtime.elements();
                element(&elements, &key).clone()
            };
            assert_eq!(hovered.hover, 0.0, "{key} reacciona al puntero");
            assert_eq!(hovered.fill, rest, "{key} cambia de fondo con el puntero");
            runtime.pointer_leave();
            runtime.frame(0.016);
        }
    }

    #[test]
    fn informative_rows_are_not_focusable_nor_tabbed() {
        for section in Section::ALL {
            let mut settings = Settings::default();
            settings.select(section);
            let model = SettingsView::model(&settings, &SettingsViewState::new(section));
            let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
            runtime.frame(0.0);
            let elements = runtime.elements();
            for row_spec in model.rows() {
                let key = row_key(section, row_spec.id);
                let element = element(&elements, &key);
                let interactive = row_is_interactive(row_spec);
                assert_eq!(
                    element.focusable,
                    interactive,
                    "{} de {}: foco incorrecto",
                    row_spec.id,
                    section.id()
                );
            }
        }
    }

    /// Dos rects coinciden salvo el ajuste a píxel del motor: la maqueta puede
    /// quedar en fracciones y la pintura se cuantiza (≤ 1/64 pt, más el redondeo
    /// de la fila).
    fn same_rect(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 0.5)
    }

    /// Color presentado en `Instance::fill` para `color` a `a` = 1: el motor
    /// premultiplica y, con `srgb_blend`, codifica sRGB.
    fn presented(color: Color, srgb: bool) -> [f32; 3] {
        let channel = |c: f32| {
            if srgb {
                if c <= 0.003_130_8 {
                    12.92 * c
                } else {
                    1.055 * c.powf(1.0 / 2.4) - 0.055
                }
            } else {
                c
            }
        };
        [channel(color.r), channel(color.g), channel(color.b)]
    }

    /// El foco de teclado de la barra lateral y de las filas es un relleno
    /// redondeado (radio de la fila) sin contorno: no añade instancias de anillo
    /// y pinta `focus_fill` en la propia fila.
    #[test]
    fn keyboard_focus_paints_a_rounded_fill_and_no_ring() {
        let focus_fill = panel_theme::palette(true).focus_fill;
        for key in [
            nav_key(Section::General),
            row_key(Section::General, "idioma"),
        ] {
            let mut runtime =
                Runtime::new(Settings::default(), view, WINDOW_SIZE, Env::new(true, 1.0));
            runtime.frame(0.0);
            runtime.frame(0.0);
            let instances_before = runtime.instances.len();

            let target = key.clone();
            runtime.update(move |_, tx| tx.focus(target.clone(), true));
            runtime.frame(0.0);

            let (rect, radius) = {
                let elements = runtime.elements();
                let item = element(&elements, &key);
                assert!(item.focused, "{key} no recibió el foco");
                assert!(item.focus_visible, "{key} no es foco de teclado");
                // Rune marca la visibilidad de `focus_fill` en `hover` (igual
                // que `focus_highlight`); no es un hover real del puntero.
                assert_eq!(item.hover, 1.0, "{key} no pinta el relleno de foco");
                assert_eq!(item.border_color, None, "{key} tiene borde con el foco");
                (item.rect, item.radius)
            };
            assert!(
                (radius - 7.0).abs() < 1e-4,
                "{key}: el relleno debe ser redondeado a 7 pt, mide {radius}"
            );

            // Un anillo de foco sería una instancia de borde pegada a la fila.
            // (El relleno puede añadir una instancia si la fila no tenía fondo.)
            assert!(
                runtime.instances.len() <= instances_before + 1,
                "{key}: el foco añadió más de un relleno"
            );
            let ring_like = |i: &rune::render::Instance| {
                i.params[0] > 0.0
                    && i.border[3] > 0.0
                    && i.rect[0] <= rect[0] + 0.5
                    && i.rect[1] <= rect[1] + 0.5
                    && i.rect[0] + i.rect[2] >= rect[0] + rect[2] - 0.5
                    && i.rect[1] + i.rect[3] >= rect[1] + rect[3] - 0.5
                    && i.rect[2] <= rect[2] + 8.0
                    && i.rect[3] <= rect[3] + 8.0
            };
            assert!(
                !runtime.instances.iter().any(ring_like),
                "{key}: hay un contorno pintado alrededor de la fila"
            );

            let painted = runtime
                .instances
                .iter()
                .find(|i| same_rect(i.rect, rect) && i.fill[3] > 0.5)
                .unwrap_or_else(|| panic!("{key}: la fila enfocada no pinta relleno"));
            assert_eq!(
                (painted.params[0], painted.border[3]),
                (0.0, 0.0),
                "{key}: el relleno de foco no debe llevar borde"
            );
            let expected = presented(focus_fill, runtime.srgb_blend());
            for (channel, got) in painted.fill[..3].iter().enumerate() {
                let want = expected[channel];
                assert!(
                    (got - want).abs() < 1e-3,
                    "{key}: canal {channel} del relleno = {got}, esperado {want}"
                );
            }
        }
    }

    /// Decisión del usuario: el foco de teclado se ve exactamente igual que la
    /// fila seleccionada. Comparten la misma píldora suave y los mismos colores
    /// en ambos temas; ya no hay un segundo estilo de foco más oscuro.
    #[test]
    fn focus_and_selection_share_the_same_pill_in_both_themes() {
        for dark in [true, false] {
            let palette = Look::for_theme(dark, 1.0).palette;
            assert_eq!(
                focused_fill(palette),
                palette.focus_fill,
                "el relleno del foco debe ser la píldora compartida dark={dark}"
            );
            assert_eq!(
                active_nav_fill(palette),
                palette.focus_fill,
                "la selección debe usar la misma píldora que el foco dark={dark}"
            );
            assert_eq!(
                palette.focus_text, palette.text,
                "el texto del foco debe ser el de la fila seleccionada dark={dark}"
            );
        }
    }

    /// La píldora de foco es opaca y tapa el fondo de la fila: el texto y los
    /// iconos que quedan encima deben cumplir contra ella (FULL-19-01), no solo
    /// el relleno contra las superficies.
    #[test]
    fn focused_row_text_contrasts_on_the_focus_fill_in_both_themes() {
        fn luminance(c: Color) -> f32 {
            0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
        }
        fn contrast(a: Color, b: Color) -> f32 {
            let (la, lb) = (luminance(a), luminance(b));
            let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
            (hi + 0.05) / (lo + 0.05)
        }

        /// Enfoca `id` en `section` y mide todo texto e icono pintado dentro de
        /// la fila contra la píldora de foco.
        fn measure(dark: bool, section: Section, status: RuntimeStatus, id: &str) {
            // La paleta sale del tema guardado, no del tema del SO inyectado.
            let prefs = Preferences {
                theme: if dark { Theme::Dark } else { Theme::Light },
                ..Preferences::default()
            };
            let mut settings = Settings::with_preferences(prefs, Arc::new(|_: SettingsAction| {}));
            settings.select(section);
            settings.set_status(status);
            let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(dark, 1.0));
            runtime.frame(0.0);
            runtime.frame(0.0);
            let key = row_key(section, id);
            let target = key.clone();
            runtime.update(move |_, tx| tx.focus(target, true));
            runtime.frame(0.0);

            let elements = runtime.elements();
            let row = element(&elements, &key);
            assert!(row.focused, "{id}: la fila no recibió el foco dark={dark}");
            assert_eq!(
                row.hover, 1.0,
                "{id}: la píldora de foco no se pintó dark={dark}"
            );
            let fill = Look::for_theme(dark, 1.0).palette.focus_fill;
            let prefix = format!("{}/", row.path);

            let mut texts = 0;
            let mut icons = 0;
            for child in elements
                .iter()
                .filter(|child| child.path.starts_with(&prefix))
            {
                let Some(color) = child.text_color else {
                    continue;
                };
                let ratio = contrast(color, fill);
                if child.text.is_some() {
                    assert!(
                        ratio >= 4.5,
                        "{id}: texto sobre la píldora dark={dark}: {ratio:.3} ({:?})",
                        child.text
                    );
                    texts += 1;
                } else {
                    // Los iconos enfocados van en acento (misma píldora que la
                    // selección); el mínimo no textual se mide en panel_theme.
                    icons += 1;
                }
            }
            assert!(texts > 0, "{id}: sin texto medido dark={dark}");
            assert!(icons > 0, "{id}: sin iconos medidos dark={dark}");
        }

        for dark in [true, false] {
            // Etiqueta, icono y valor de una fila normal...
            measure(dark, Section::General, RuntimeStatus::default(), "idioma");
            // ...y la pista secundaria de una fila con descripción visible.
            measure(
                dark,
                Section::Historial,
                RuntimeStatus {
                    history_entries: 3,
                    history_has_preview: true,
                    ..RuntimeStatus::default()
                },
                "confirmar",
            );
        }
    }

    #[test]
    fn render_is_pure_and_covers_both_themes_languages_and_focus() {
        let settings = Settings::default();
        for dark in [true, false] {
            let look = Look::for_theme(dark, 1.25);
            for lang in Lang::ALL {
                for focused in [None, Some(0), Some(2)] {
                    let mut state = SettingsViewState::new(Section::General).with_language(lang);
                    state.focused_row = focused;
                    let _ = SettingsView::render(&settings, &state, &look);
                }
            }
        }
        assert_ne!(
            Look::for_theme(true, 1.0).palette.surface,
            Look::for_theme(false, 1.0).palette.surface,
            "oscuro y claro no comparten superficie"
        );
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let look = Look::in_points(true, scale);
            assert_eq!(look.metrics.px(10.0), 10.0, "Rune ya escala");
            assert!((look.hairline * scale - 1.0).abs() < 1e-4, "hilo de 1 px");
        }
    }

    #[test]
    fn panel_renders_headless_in_every_section_language_and_theme() {
        for dark in [true, false] {
            for lang in Lang::ALL {
                for section in Section::ALL {
                    let mut settings = Settings::default();
                    settings.select(section);
                    let mut runtime =
                        Runtime::new(settings, view, (880.0, 760.0), Env::new(dark, 1.0));
                    runtime.frame(0.0);
                    assert!(
                        runtime.find(&nav_key(section)).is_some(),
                        "falta la entrada de {} (dark={dark}, {lang:?})",
                        section.id()
                    );
                    let model = model_in(section, lang);
                    for row_spec in model.rows() {
                        assert!(
                            runtime.find(&row_key(section, row_spec.id)).is_some(),
                            "falta la fila {} de {} (dark={dark}, {lang:?})",
                            row_spec.id,
                            section.id()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a11y_labels_use_the_catalog_and_the_section_name() {
        let general = model_of(Section::General);
        let row = find(&general, "inicio-sesion");
        assert_eq!(row.a11y_label(Lang::Es), "Iniciar con Windows: desactivado");

        let english = model_in(Section::General, Lang::En);
        let row = find(&english, "inicio-sesion");
        assert_eq!(row.a11y_label(Lang::En), "Start with Windows: off");
        assert_eq!(english.title.as_ref(), "General");
    }

    #[test]
    fn switches_announce_checked_and_disabled_buttons_keep_role_and_label() {
        use rune::accesskit::{Role, Toggled};

        // Interruptor activo: rol switch, estado checked y enfocable.
        let mut runtime = Runtime::new(
            settings_with(true, Theme::Dark),
            view,
            WINDOW_SIZE,
            Env::new(true, 1.0),
        );
        runtime.frame(0.0);
        let tree = runtime.accessibility_tree();
        let switch = tree
            .nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| {
                node.label()
                    .is_some_and(|label| label.starts_with("Ocultar al perder foco"))
            })
            .expect("interruptor de auto-ocultar en el árbol accesible");
        assert_eq!(switch.role(), Role::Switch);
        assert_eq!(
            switch.toggled(),
            Some(Toggled::True),
            "el interruptor comunica su estado"
        );
        let elements = runtime.elements();
        assert!(
            element(&elements, &row_key(Section::General, "auto-ocultar")).focusable,
            "el interruptor activo es enfocable"
        );

        // Botón deshabilitado: conserva rol y etiqueta «no disponible», sin foco.
        let mut settings = Settings::default();
        settings.select(Section::Historial);
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.frame(0.0);
        let tree = runtime.accessibility_tree();
        // El botón «Borrar» se anuncia con la etiqueta de su fila («Confirmar
        // borrado») y el estado «no disponible», no con el texto del chip.
        let remove = tree
            .nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| {
                node.label()
                    .is_some_and(|label| label.starts_with("Confirmar borrado"))
            })
            .expect("botón Confirmar borrado en el árbol accesible");
        assert_eq!(remove.role(), Role::Button);
        assert!(
            remove.is_disabled(),
            "el botón apagado se anuncia deshabilitado"
        );
        assert!(
            remove.label().unwrap_or_default().contains("no disponible"),
            "la etiqueta dice por qué no se puede: {:?}",
            remove.label()
        );
        let elements = runtime.elements();
        assert!(
            !element(&elements, &row_key(Section::Historial, "confirmar")).focusable,
            "un botón apagado no entra en el orden de foco"
        );
    }

    #[test]
    fn rows_keep_every_control_kind_available() {
        let settings = Settings::default();
        let general = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
        assert!(
            general
                .rows()
                .any(|row| matches!(row.control, Control::Toggle(_)))
        );
        assert!(
            general
                .rows()
                .any(|row| matches!(row.control, Control::Choice(..)))
        );
        assert!(
            general
                .rows()
                .any(|row| matches!(row.control, Control::Button { .. }))
        );

        let atajos = SettingsView::model(&settings, &SettingsViewState::new(Section::Atajos));
        // Los cuatro atajos globales más el grabador de la alternativa.
        assert_eq!(
            atajos
                .rows()
                .filter(|row| matches!(row.control, Control::Hotkey { .. }))
                .count(),
            HotkeyField::ALL.len() + 1
        );
        assert!(matches!(
            &find(&atajos, "capture").control,
            Control::Hotkey { value, capturing: false } if value == "Impr Pant"
        ));
    }

    #[test]
    fn no_section_or_row_without_an_interactive_control_comes_back() {
        // Regresión del adelgazamiento: cada apartado visible existe porque
        // tiene al menos una fila que cambia algo, cada tarjeta tiene filas y
        // ninguna fila es de solo información (sin control interactivo).
        for section in Section::ALL {
            for lang in Lang::ALL {
                let model = model_in(section, lang);
                assert!(
                    !model.is_empty(),
                    "{} quedó vacío en {lang:?}",
                    section.id()
                );
                for card in &model.cards {
                    assert!(
                        !card.rows.is_empty(),
                        "la tarjeta {} de {} quedó vacía en {lang:?}",
                        card.id,
                        section.id()
                    );
                }
                for row in model.flat() {
                    // Una fila deshabilitada por el estado (p. ej. un botón
                    // ocupado) sigue teniendo control. Las únicas filas de
                    // solo texto admitidas son los estados de la tarjeta de
                    // Impr Pant, que siempre llevan valor y explicación.
                    if matches!(row.control, Control::Static) {
                        assert!(
                            section == Section::Capturas
                                && row.id.starts_with("printscreen-")
                                && row.value.is_some(),
                            "{} de {} es una fila sin control interactivo en {lang:?}",
                            row.id,
                            section.id()
                        );
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Presupuesto de ancho del valor/estado (SET-04)
    // ------------------------------------------------------------------

    /// Estado de atajos tal y como lo entrega el anfitrión en el caso largo:
    /// es el texto que se veía como «…3/3 at…» a 800×640.
    const LONG_HOTKEY_STATUS: &str = "Registro aceptado por Windows: 4/4 atajos.";

    #[test]
    fn static_values_get_a_wider_budget_than_interactive_controls() {
        let look = Look::for_theme(true, 1.0);
        let button = Control::Button {
            label: Cow::Borrowed("Aplicar"),
            enabled: true,
            danger: false,
        };
        let value_width = right_budget(&Control::Static, &look);
        let control_width = right_budget(&button, &look);

        assert_eq!(value_width, STATIC_VALUE_WIDTH);
        assert_eq!(control_width, CONTROL_WIDTH);
        assert!(
            value_width > control_width,
            "el valor estático necesita más sitio que un control interactivo"
        );

        // El presupuesto cabe en una tarjeta a la ventana por defecto (800×640)
        // sin comerse la etiqueta: la etiqueta trunca con su tooltip si aprieta.
        let inner = row_inner_width(WINDOW_SIZE.0, &look);
        assert!(
            inner > value_width,
            "sin presupuesto: {inner} <= {value_width}"
        );
        assert!(
            inner - value_width >= MIN_LABEL_WIDTH,
            "la etiqueta se queda sin sitio: {inner} - {value_width}"
        );

        // Y cubre el estado largo que se truncaba con el presupuesto anterior.
        let needed = value_text_width(LONG_HOTKEY_STATUS);
        assert!(
            needed > control_width,
            "el caso reportado debería haberse truncado antes: {needed}"
        );
        assert!(
            needed <= value_width,
            "el estado sigue sin caber: {needed} > {value_width}"
        );

        // El escalado del fotograma se aplica al presupuesto, no al revés.
        let scaled = Look::for_theme(true, 1.5);
        assert_eq!(
            right_budget(&Control::Static, &scaled),
            STATIC_VALUE_WIDTH * 1.5
        );
    }

    #[test]
    fn shortcut_status_note_keeps_its_text_and_tooltip() {
        let mut prefs = Preferences::default();
        prefs.hotkeys.session_toggle = prefs.hotkeys.capture.clone();
        let (mut settings, _) = recording(prefs, Section::Atajos);
        settings.set_status(RuntimeStatus {
            hotkey_status: LONG_HOTKEY_STATUS.to_string(),
            ..RuntimeStatus::default()
        });

        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
        runtime.frame(0.0);

        assert!(
            runtime.find("combos-nota").is_some(),
            "la nota de estado de atajos conserva su clave a 800×640"
        );

        let elements = runtime.elements();
        let value = elements
            .iter()
            .find(|element| element.text.as_deref() == Some(LONG_HOTKEY_STATUS))
            .expect("no se pintó el texto completo del estado de atajos");
        assert_eq!(
            value.help.as_deref(),
            Some(LONG_HOTKEY_STATUS),
            "si el texto puede truncarse, el tooltip lleva el texto íntegro"
        );
        assert!(!value.text_cut, "la nota se pinta completa");
    }

    // ------------------------------------------------------------------
    // Interruptor: knob y track (TGL-01)
    // ------------------------------------------------------------------

    /// Preferencias mínimas para pintar un interruptor en un estado dado.
    ///
    /// Queda un único interruptor persistido en General (auto-ocultar) tras
    /// retirar «Empezar en sesión»; «Iniciar con Windows» depende del estado del
    /// anfitrión, no de las preferencias.
    fn settings_with(auto_hide_panel: bool, theme: Theme) -> Settings {
        let prefs = Preferences {
            auto_hide_panel,
            theme,
            ..Preferences::default()
        };
        Settings::with_preferences(prefs, Arc::new(|_action| {}))
    }

    /// Track del interruptor de la fila `key` y sus hijos directos, en orden
    /// de árbol (el orden de `Runtime::elements` es el de recorrido).
    fn toggle_of(elements: &[ElementInfo], key: &str) -> (ElementInfo, Vec<ElementInfo>) {
        let row = elements
            .iter()
            .find(|element| element.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("falta la fila {key}"));
        let below = |path: &str, element: &ElementInfo| {
            element.path.len() > path.len()
                && element.path.starts_with(path)
                && element.path.as_bytes()[path.len()] == b'/'
        };
        let track = elements
            .iter()
            .find(|element| {
                below(&row.path, element)
                    && (element.rect[2] - 30.0).abs() < 0.5
                    && (element.rect[3] - 18.0).abs() < 0.5
                    && (element.radius - 9.0).abs() < 0.5
            })
            .unwrap_or_else(|| panic!("falta el track de {key}"));
        let children = elements
            .iter()
            .filter(|element| {
                below(&track.path, element)
                    && element.path[track.path.len() + 1..].find('/').is_none()
            })
            .cloned()
            .collect();
        (track.clone(), children)
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.5
    }

    fn same_color(a: Color, b: Color) -> bool {
        [a.r, a.g, a.b, a.a]
            .iter()
            .zip([b.r, b.g, b.b, b.a].iter())
            .all(|(x, y)| (x - y).abs() < 1e-4)
    }

    /// Comprueba en el árbol pintado que el knob es el último hijo (y queda a
    /// la derecha) cuando el interruptor está activo, y el primero (izquierda)
    /// cuando no; que no se recorta y que el track lleva el color de su estado.
    fn assert_toggle(elements: &[ElementInfo], key: &str, on: bool, palette: &Palette) {
        let (track, children) = toggle_of(elements, key);
        assert_eq!(
            children.len(),
            2,
            "{key}: el track debería tener knob y relleno, y tiene {} hijos",
            children.len()
        );
        let is_knob =
            |element: &ElementInfo| near(element.rect[2], 14.0) && near(element.rect[3], 14.0);
        assert_eq!(
            children.iter().filter(|element| is_knob(element)).count(),
            1,
            "{key}: no hay un único knob de 14×14"
        );
        let knob = children
            .iter()
            .find(|element| is_knob(element))
            .expect("knob");
        let knob_goes_last = is_knob(children.last().expect("último hijo"));
        assert_eq!(
            knob_goes_last,
            on,
            "{key}: con on={on} el knob {} el último hijo",
            if knob_goes_last { "es" } else { "no es" }
        );
        assert_eq!(knob_goes_last, knob_is_last(on), "helper y árbol discrepan");

        // Sin recorte y siempre dentro del track, sea cual sea el estado.
        assert!(
            knob.rect[0] >= track.rect[0] - 0.5
                && knob.rect[0] + knob.rect[2] <= track.rect[0] + track.rect[2] + 0.5
                && knob.rect[1] >= track.rect[1] - 0.5
                && knob.rect[1] + knob.rect[3] <= track.rect[1] + track.rect[3] + 0.5,
            "{key}: el knob se sale del track: {:?} fuera de {:?}",
            knob.rect,
            track.rect
        );
        assert!(
            near(knob.visible[2], knob.rect[2]) && near(knob.visible[3], knob.rect[3]),
            "{key}: el knob se recorta: visible {:?} de {:?}",
            knob.visible,
            knob.rect
        );

        // La posición sale del layout: derecha si está activo, izquierda si no.
        let middle = track.rect[0] + track.rect[2] / 2.0;
        let knob_middle = knob.rect[0] + knob.rect[2] / 2.0;
        if on {
            assert!(
                knob_middle > middle,
                "{key}: activo y el knob no está a la derecha ({:?} en {:?})",
                knob.rect,
                track.rect
            );
        } else {
            assert!(
                knob_middle < middle,
                "{key}: inactivo y el knob no está a la izquierda ({:?} en {:?})",
                knob.rect,
                track.rect
            );
        }

        let expected = if on {
            palette.accent
        } else {
            panel_theme::mix(palette.surface, palette.text_tertiary, 0.35)
        };
        assert!(
            same_color(track.fill, expected),
            "{key}: con on={on} el track es {:?} y debería ser {:?}",
            track.fill,
            expected
        );
    }

    #[test]
    fn toggle_knob_is_last_when_on_and_first_when_off_in_both_themes() {
        for dark in [true, false] {
            let theme = if dark { Theme::Dark } else { Theme::Light };
            let palette = Look::for_theme(dark, 1.0).palette;
            for on in [true, false] {
                let settings = settings_with(on, theme);
                let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(dark, 1.0));
                runtime.frame(0.0);
                let elements = runtime.elements();
                assert_toggle(
                    &elements,
                    &row_key(Section::General, "auto-ocultar"),
                    on,
                    &palette,
                );
            }
        }
    }

    #[test]
    fn toggle_knob_stays_inside_the_track_at_higher_scales() {
        for scale in [1.25, 1.5, 2.0] {
            for on in [true, false] {
                let settings = settings_with(on, Theme::Dark);
                let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, scale));
                runtime.frame(0.0);
                let elements = runtime.elements();
                assert_toggle(
                    &elements,
                    &row_key(Section::General, "auto-ocultar"),
                    on,
                    &Look::for_theme(true, scale).palette,
                );
            }
        }
    }

    #[test]
    fn toggle_shows_the_persisted_state_of_each_row() {
        for on in [false, true] {
            let settings = settings_with(on, Theme::Dark);
            let model = SettingsView::model(&settings, &SettingsViewState::new(Section::General));
            match &find(&model, "auto-ocultar").control {
                Control::Toggle(shows) => assert_eq!(
                    *shows, on,
                    "auto-ocultar muestra {shows} y las preferencias guardan {on}"
                ),
                other => panic!("auto-ocultar no es un interruptor: {other:?}"),
            }

            // Y lo pintado coincide con el modelo: knob a la derecha solo si on.
            let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(true, 1.0));
            runtime.frame(0.0);
            let elements = runtime.elements();
            let palette = Look::for_theme(true, 1.0).palette;
            assert_toggle(
                &elements,
                &row_key(Section::General, "auto-ocultar"),
                on,
                &palette,
            );
        }
    }

    // ------------------------------------------------------------------
    // Tema Sistema: contenido inyectable y cambio en caliente
    // ------------------------------------------------------------------

    /// Firma visual del árbol: ruta y relleno de cada elemento, en orden.
    fn fills_of(settings: Settings, system_dark: bool) -> Vec<(String, Color)> {
        let mut runtime = Runtime::new(settings, view, WINDOW_SIZE, Env::new(system_dark, 1.0));
        runtime.frame(0.0);
        runtime
            .elements()
            .into_iter()
            .map(|element| (element.path, element.fill))
            .collect()
    }

    #[test]
    fn system_theme_paints_from_the_injected_os_value() {
        for system_dark in [false, true] {
            let explicit = fills_of(
                settings_with(
                    true,
                    if system_dark {
                        Theme::Dark
                    } else {
                        Theme::Light
                    },
                ),
                system_dark,
            );
            let system = fills_of(settings_with(true, Theme::System), system_dark);
            assert_eq!(
                system, explicit,
                "Sistema con system_dark={system_dark} no usa la paleta del tema correspondiente"
            );
            let opposite = fills_of(
                settings_with(
                    true,
                    if system_dark {
                        Theme::Light
                    } else {
                        Theme::Dark
                    },
                ),
                !system_dark,
            );
            assert_ne!(
                system, opposite,
                "las dos paletas deben distinguirse con system_dark={system_dark}"
            );
        }
    }

    /// Cambiar el tema desde Ajustes repinta el mismo runtime, sin recrearlo.
    #[test]
    fn changing_the_theme_repaints_the_same_runtime() {
        let mut runtime = Runtime::new(
            settings_with(true, Theme::Dark),
            view,
            WINDOW_SIZE,
            Env::new(true, 1.0),
        );
        runtime.frame(0.0);
        let dark: Vec<(String, Color)> = runtime
            .elements()
            .into_iter()
            .map(|element| (element.path, element.fill))
            .collect();

        runtime.update(|s, _| s.dispatch(SettingsAction::SetTheme(Theme::Light)));
        // Las transiciones (motion::SNAP) se asientan antes de comparar.
        runtime.settle_all();
        runtime.frame(0.0);
        runtime.frame(0.0);
        let light: Vec<(String, Color)> = runtime
            .elements()
            .into_iter()
            .map(|element| (element.path, element.fill))
            .collect();

        assert_ne!(dark, light, "el cambio de tema no repintó el árbol");
        assert_eq!(
            light,
            fills_of(settings_with(true, Theme::Light), true),
            "sin reiniciar, el árbol debe ser el del tema claro"
        );
    }

    #[cfg(windows)]
    fn printscreen_model(status: RuntimeStatus, blocked: bool) -> Model {
        let mut settings = Settings::default();
        settings.set_status(status);
        settings.set_printscreen_policy_blocked(blocked);
        SettingsView::model(&settings, &SettingsViewState::new(Section::Capturas))
    }

    #[test]
    fn the_use_printscreen_toggle_is_derived_from_the_capture_chord() {
        let mut settings = Settings::default();
        // Sin carácter AltGr: la prueba no depende del teclado real.
        settings.set_layout_probe(Arc::new(|_| None));
        let model = SettingsView::model(&settings, &SettingsViewState::new(Section::Capturas));
        let row = find(&model, "capture-printscreen");
        assert!(matches!(row.control, Control::Toggle(true)));
        match &row.action {
            RowAction::Toggle {
                on_action,
                off_action,
                ..
            } => {
                assert_eq!(
                    on_action,
                    &SettingsAction::SetHotkey {
                        field: HotkeyField::Capture,
                        value: "Impr Pant".into()
                    }
                );
                assert_eq!(
                    off_action,
                    &SettingsAction::SetHotkey {
                        field: HotkeyField::Capture,
                        value: "Ctrl+Alt+C".into()
                    }
                );
            }
            other => panic!("interruptor sin acción: {other:?}"),
        }
        // Grabar otra combinación en «Capturar» lo apaga: no hay booleano.
        settings.dispatch(SettingsAction::SetHotkey {
            field: HotkeyField::Capture,
            value: "Ctrl+Alt+F9".into(),
        });
        let model = SettingsView::model(&settings, &SettingsViewState::new(Section::Capturas));
        assert!(matches!(
            find(&model, "capture-printscreen").control,
            Control::Toggle(false)
        ));
        assert!(matches!(
            &find(&model, "capture-fallback-custom").control,
            Control::Hotkey { value, .. } if value == "Ctrl+Alt+C"
        ));
    }

    #[cfg(windows)]
    #[test]
    fn printscreen_card_rows_follow_the_state_matrix() {
        use crate::printscreen::Summary;
        use crate::settings::PrintScreenDelivery;

        // Recortes activo sin respaldo → tomar.
        let snipping = printscreen_model(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Snipping),
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(snipping.find("printscreen-tomar").is_some());
        assert_eq!(
            find(&snipping, "printscreen-estado").value.as_deref(),
            Some("Impr Pant abre Recortes")
        );

        // Desactivado ajeno (0 sin respaldo) → ninguna acción de tomar.
        let foreign = printscreen_model(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Capturador),
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(foreign.find("printscreen-tomar").is_none());
        assert!(foreign.find("printscreen-restaurar").is_none());
        assert_eq!(
            find(&foreign, "printscreen-respaldo").value.as_deref(),
            Some("Sin respaldo")
        );

        // Desactivado propio (0 + respaldo) → restaurar.
        let own = printscreen_model(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Capturador),
                printscreen_can_revert: true,
                printscreen_previous: Some(1),
                printscreen_was_present: true,
                printscreen_written: Some(0),
                printscreen_origin: Some(crate::preferences::PrintScreenOrigin::Installer),
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(own.find("printscreen-restaurar").is_some());
        assert!(
            find(&own, "printscreen-respaldo")
                .value
                .as_deref()
                .unwrap_or_default()
                .contains("Valor anterior: 1")
        );

        // Ausente → tomar.
        let missing = printscreen_model(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Undefined),
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(missing.find("printscreen-tomar").is_some());

        // Política bloqueante → aviso y elegir otro, sin tomar.
        let blocked = printscreen_model(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Snipping),
                ..RuntimeStatus::default()
            },
            true,
        );
        assert_eq!(
            find(&blocked, "printscreen-estado").value.as_deref(),
            Some("Bloqueado por política")
        );
        assert!(blocked.find("printscreen-elegir-otro").is_some());
        assert!(blocked.find("printscreen-tomar").is_none());
        assert!(blocked.find("printscreen-comprobar").is_none());

        // Ocupado (registro rechazado) → aviso y elegir otro.
        let occupied = printscreen_model(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Snipping),
                printscreen_registration_failed: true,
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(occupied.find("printscreen-elegir-otro").is_some());
        assert!(occupied.find("printscreen-tomar").is_none());
        assert_eq!(
            find(&occupied, "printscreen-ocupado").value.as_deref(),
            Some("Impr Pant")
        );

        // Cambiado por otro → aviso + volver a tomar o descartar.
        let mismatch = printscreen_model(
            RuntimeStatus {
                printscreen_can_revert: true,
                printscreen_mismatch: true,
                printscreen_previous: Some(1),
                printscreen_was_present: true,
                printscreen_written: Some(0),
                printscreen_current: Some(2),
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(mismatch.find("printscreen-aviso").is_some());
        assert!(mismatch.find("printscreen-volver-tomar").is_some());
        assert!(mismatch.find("printscreen-descartar").is_some());
        assert!(mismatch.find("printscreen-restaurar").is_none());

        // Respaldo incoherente → descartar con aviso.
        let incomplete = printscreen_model(
            RuntimeStatus {
                printscreen_can_revert: true,
                printscreen_backup_incomplete: true,
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(incomplete.find("printscreen-descartar").is_some());

        // Lectura fallida → reintentar.
        let unreadable = printscreen_model(
            RuntimeStatus {
                printscreen_summary: Some(Summary::Unreadable),
                printscreen_status: "No se pudo leer el ajuste de Impr Pant: acceso denegado."
                    .into(),
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(unreadable.find("printscreen-reintentar").is_some());

        // Entrega: esperando, verificada y agotada.
        for (delivery, expected) in [
            (PrintScreenDelivery::Waiting, "Esperando la tecla 15 s"),
            (PrintScreenDelivery::Verified, "Entrega verificada"),
            (PrintScreenDelivery::Timeout, "No verificada en 15 s"),
        ] {
            let model = printscreen_model(
                RuntimeStatus {
                    printscreen_delivery: delivery,
                    ..RuntimeStatus::default()
                },
                false,
            );
            assert_eq!(
                find(&model, "printscreen-entrega").value.as_deref(),
                Some(expected)
            );
        }
        let timeout = printscreen_model(
            RuntimeStatus {
                printscreen_delivery: PrintScreenDelivery::Timeout,
                ..RuntimeStatus::default()
            },
            false,
        );
        assert!(timeout.find("printscreen-reintentar").is_some());
    }
}
