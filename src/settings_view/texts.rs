//! Textos, etiquetas y opciones del modelo de Ajustes: catálogo, estados
//! del anfitrión y elecciones de idioma y tema.
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use super::*;
use crate::preferences::{Language, Theme};
use crate::settings::{HotkeyField, Section, SettingsAction};
use crate::settings_texts::{self, Lang};
use std::borrow::Cow;

// ---------------------------------------------------------------------------
// Construcción del modelo
// ---------------------------------------------------------------------------

pub(super) fn section_key(section: Section) -> &'static str {
    match section.canonical() {
        Section::General => "settings.section.general",
        Section::Capturas => "settings.section.captures",
        Section::Archivos => "settings.section.files",
        Section::Apariencia | Section::Atajos | Section::Historial | Section::Privacidad => {
            unreachable!()
        }
    }
}

pub(super) fn section_icon(section: Section) -> IconRef {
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
pub(super) fn base_row(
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
pub(super) fn catalog_row(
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
pub(super) const VISIBLE_HINTS: [&str; 2] = ["confirmar", "capture-fallback-custom"];

/// Pista que se pinta bajo el título: solo las tres documentadas.
pub(super) fn visible_hint(id: &str, hint: Option<Cow<'static, str>>) -> Option<Cow<'static, str>> {
    hint.filter(|_| VISIBLE_HINTS.contains(&id))
}

pub(super) fn row_with_text(
    id: &'static str,
    key: &'static str,
    icon: IconRef,
    text: RowText,
) -> Row {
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
pub(super) fn button_label(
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
pub(super) fn ui_label(
    state: &SettingsViewState,
    key: &'static str,
    fallback_es: &'static str,
) -> String {
    state.text_of(key, fallback_es).label.into_owned()
}

pub(super) fn choices(pairs: Vec<(String, SettingsAction)>) -> Vec<ChoiceItem> {
    pairs
        .into_iter()
        .map(|(label, action)| ChoiceItem { label, action })
        .collect()
}

pub(super) fn language_choice(language: Language) -> (Vec<ChoiceItem>, usize) {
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

pub(super) fn theme_choice(theme: Theme, lang: Lang) -> (Vec<ChoiceItem>, usize) {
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

pub(super) fn hotkey_row_key(field: HotkeyField) -> &'static str {
    match field {
        HotkeyField::Capture => "settings.hotkeys.capture",
        HotkeyField::SessionToggle => "settings.hotkeys.session_toggle",
        HotkeyField::SessionFinish => "settings.hotkeys.session_finish",
        HotkeyField::SaveBatch => "settings.hotkeys.save_batch",
        HotkeyField::CaptureFallback => "settings.capture.fallback_custom",
    }
}

pub(super) fn hotkey_icon(field: HotkeyField) -> IconRef {
    match field {
        HotkeyField::Capture => IconRef::Camera,
        HotkeyField::SessionToggle => IconRef::Session,
        HotkeyField::SessionFinish => IconRef::Stop,
        HotkeyField::SaveBatch => IconRef::Save,
        HotkeyField::CaptureFallback => IconRef::Session,
    }
}

pub(super) fn card(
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::Language;
    use crate::settings::{Section, SettingsAction};
    use crate::settings_texts::Lang;
    use crate::settings_view::test_support::*;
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
        // Las pistas se reservan para la alternativa y la confirmación.
        for section in Section::ALL {
            for row in model_of(section).rows() {
                assert!(
                    matches!(row.id, "confirmar" | "capture-fallback-custom")
                        || row.description.is_none(),
                    "{} de {} no debería llevar pista",
                    row.id,
                    section.id()
                );
            }
        }
    }
}
