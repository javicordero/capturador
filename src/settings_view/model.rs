//! Modelo declarativo de la vista de Ajustes: iconos, filas, tarjetas,
//! controles, acciones y su clasificación.
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use super::actions::{ActionClass, action_class};
use crate::icons;
use crate::settings::{HotkeyField, NoticeKind, Section, SettingsAction};
use crate::settings_texts::{self, Lang};
use rune_settings::Tone;
use std::borrow::Cow;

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
    Globe,
    Sound,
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
            Self::Globe => &icons::GLOBE,
            Self::Sound => &icons::SOUND,
            Self::Camera => &icons::CAMERA,
            Self::Monitor => &icons::MONITOR,
            Self::Copy => &icons::COPY,
            Self::Save => &icons::SAVE,
            Self::History => &icons::HISTORY,
            Self::Pin => &icons::PIN,
            Self::Trash => &icons::TRASH,
            Self::Stop => &icons::STOP,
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
        /// Cuánto pesa la acción: `Soft` por defecto, `Destroy` solo en la
        /// última pulsación de algo irreversible y `Quiet` para salir.
        tone: Tone,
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
    pub(super) fn choice(mut self, items: Vec<ChoiceItem>, selected: usize) -> Self {
        let value = items
            .get(selected)
            .map(|item| item.label.clone())
            .unwrap_or_default();
        self.value = Some(value);
        self.control = Control::Choice(items, selected);
        self
    }

    pub(super) fn toggle(
        mut self,
        on: bool,
        on_action: SettingsAction,
        off_action: SettingsAction,
    ) -> Self {
        self.control = Control::Toggle(on);
        self.action = RowAction::Toggle {
            on,
            on_action,
            off_action,
        };
        self
    }

    pub(super) fn button(
        mut self,
        label: Cow<'static, str>,
        action: SettingsAction,
        enabled: bool,
        tone: Tone,
    ) -> Self {
        self.enabled = enabled;
        self.control = Control::Button {
            label,
            enabled,
            tone,
        };
        self.action = RowAction::Dispatch(action);
        self
    }

    pub(super) fn hotkey(mut self, field: HotkeyField, value: String, capturing: bool) -> Self {
        self.value = Some(value.clone());
        self.control = Control::Hotkey { value, capturing };
        self.action = RowAction::BeginHotkey(field);
        self
    }

    /// Valor de solo lectura (estado) sin acción.
    pub(super) fn static_value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self.control = Control::Static;
        self.action = RowAction::None;
        self
    }

    /// Botón que desarma una confirmación pendiente sin cambiar nada.
    pub(super) fn cancel(mut self, label: Cow<'static, str>, tone: Tone) -> Self {
        self.control = Control::Button {
            label,
            enabled: true,
            tone,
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

pub(super) fn row_matches(row: &Row, needle: &str) -> bool {
    let matches = |text: &str| text.to_lowercase().contains(needle);
    matches(row.label.as_ref())
        || row.id.contains(needle)
        || row
            .description
            .as_deref()
            .is_some_and(|description| matches(description))
        || row.value.as_deref().is_some_and(matches)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::settings::{RuntimeStatus, Section};
    use crate::settings_texts::Lang;
    use crate::settings_view::test_support::*;
    use crate::settings_view::*;
    use std::collections::HashSet;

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
            // Solo Windows lee monitores HDR.
            if !cfg!(windows) && matches!(class, ActionClass::SetKeepHdrOriginal) {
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
                    "original-hdr",
                    "restablecer",
                ],
            ),
            (
                Section::Capturas,
                &[
                    "capture",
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
                    "abrir-carpeta",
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
                    (crate::platform::capabilities().printscreen_setup
                        || !id.starts_with("printscreen-"))
                        && (cfg!(windows) || *id != "original-hdr")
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
}
