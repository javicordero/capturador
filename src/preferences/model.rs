//! Modelo de preferencias: tipos, defectos y operaciones puras.
//!
//! `Preferences` es el agregado que viaja entre la UI y la persistencia;
//! `Language`, `Theme`, `Hotkeys`, `HistoryRetention` y los tipos de Impr Pant
//! son sus piezas. Todo aquí es puro: no hay E/S ni acceso al sistema.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::preferences::defaults::{
    DEFAULT_HOTKEY_CAPTURE, DEFAULT_HOTKEY_CAPTURE_FALLBACK, DEFAULT_HOTKEY_SAVE_BATCH,
    DEFAULT_HOTKEY_SESSION_FINISH, DEFAULT_HOTKEY_SESSION_TOGGLE,
};

/// Idioma de la aplicación. Códigos en disco: `"es"` / `"en"`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Language {
    /// Español. Valor por defecto.
    #[default]
    Es,
    /// Inglés.
    En,
}

impl Language {
    /// Todos los idiomas soportados.
    pub const ALL: [Self; 2] = [Self::Es, Self::En];

    /// Código estable en disco (`es` / `en`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Es => "es",
            Self::En => "en",
        }
    }

    /// Interpreta el código estable; no aplica alias ni cambia mayúsculas.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "es" => Some(Self::Es),
            "en" => Some(Self::En),
            _ => None,
        }
    }

    /// Idioma a partir de un locale de interfaz (`es`, `es-ES`, `es_MX`,
    /// `en-US`, `pt-BR`…).
    ///
    /// Puro e inyectable: el idioma primario `es` (con cualquier región) es
    /// español y cualquier otro es inglés. No lee el sistema; la lectura real
    /// vive en [`system_ui_language`](crate::preferences::system_ui_language) y las pruebas pasan el locale fijo.
    pub fn from_locale(locale: &str) -> Self {
        let normalized = locale.trim().replace('_', "-").to_ascii_lowercase();
        match normalized.split('-').next().unwrap_or("") {
            "es" => Self::Es,
            _ => Self::En,
        }
    }

    /// Idioma a partir de un LANGID de Windows: el primario `0x0A` es
    /// español y cualquier otro es inglés.
    ///
    /// Solo mira los 10 bits del idioma primario, así que `0x0C0A` (es-ES),
    /// `0x040A` (es) y `0x080A` (es-MX) son español. Puro; no llama al SO.
    pub fn from_langid(langid: u16) -> Self {
        if langid & 0x03ff == 0x0a {
            Self::Es
        } else {
            Self::En
        }
    }

    /// Idioma a partir del marcador que deja el instalador (`english`,
    /// `spanish`, `en`, `es`, con prefijo o región tolerados: `en-US`).
    ///
    /// Puro: no lee el registro. Un marcador vacío o desconocido es `None`,
    /// para que la carga siga con el idioma de Windows.
    pub fn from_installer_marker(marker: &str) -> Option<Self> {
        let normalized = marker.trim().to_ascii_lowercase();
        if normalized.starts_with("english") {
            return Some(Self::En);
        }
        if normalized.starts_with("spanish") {
            return Some(Self::Es);
        }
        match normalized
            .split(|c: char| !c.is_ascii_alphabetic())
            .next()
            .unwrap_or("")
        {
            "en" => Some(Self::En),
            "es" => Some(Self::Es),
            _ => None,
        }
    }
}

/// Tema visual. Códigos estables en disco: `system` / `light` / `dark`.
/// El valor por defecto es `system`: seguir el tema de Windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Theme {
    /// Seguir el tema del sistema. Valor por defecto.
    #[default]
    System,
    /// Tema claro.
    Light,
    /// Tema oscuro.
    Dark,
}

impl Theme {
    /// Todos los temas soportados.
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    /// Código estable en disco.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// Interpreta el código estable; no aplica alias ni cambia mayúsculas.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

/// Atajos configurables. Son cadenas; este motor no interpreta chords ni
/// comprueba registro con Windows. Nombres de teclas, `+`, mayúsculas, espacios
/// y alias se conservan exactamente; una integración posterior debe validar y
/// revertir si no puede registrar.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Hotkeys {
    /// Capturar sustituyendo el lote. Defecto `Impr Pant`.
    pub capture: String,
    /// Alternativa mientras `capture` es Impr Pant y la tecla no está
    /// disponible. Defecto `Ctrl+Alt+C`.
    pub capture_fallback: String,
    /// Iniciar la sesión o capturar si ya está activa. Defecto
    /// `Ctrl+Impr Pant`.
    pub session_toggle: String,
    /// Finalizar la sesión si existe. Defecto `Ctrl+Mayús+Impr Pant`.
    pub session_finish: String,
    /// Guardar la captura o el lote desde cualquier aplicación. Defecto
    /// `Ctrl+Mayús+S`.
    pub save_batch: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            capture: DEFAULT_HOTKEY_CAPTURE.into(),
            capture_fallback: DEFAULT_HOTKEY_CAPTURE_FALLBACK.into(),
            session_toggle: DEFAULT_HOTKEY_SESSION_TOGGLE.into(),
            session_finish: DEFAULT_HOTKEY_SESSION_FINISH.into(),
            save_batch: DEFAULT_HOTKEY_SAVE_BATCH.into(),
        }
    }
}

impl Hotkeys {
    /// `true` si `capture` es Impr Pant sin modificadores.
    ///
    /// Se deriva del chord con el mismo analizador que clasifica la tecla
    /// ([crate::hotkey_host::Chord::is_bare_printscreen]): no se guarda un
    /// booleano aparte que pueda contradecir la cadena. La ruta de registro es
    /// otra decisión: en Windows esa tecla necesita el hilo propio y en Linux
    /// la registra Rune. Un atajo inválido o vacío no usa Impr Pant.
    pub fn capture_uses_printscreen(&self) -> bool {
        crate::hotkey_host::Chord::parse(&self.capture)
            .map(|chord| chord.is_bare_printscreen())
            .unwrap_or(false)
    }
}

/// Límites de retención para las copias gestionadas del historial.
///
/// Estos valores **no borran nada por sí mismos**. Son la política que la
/// limpieza explícita (vista previa + confirmación) puede usar; never se
/// aplican a archivos ajenos, activos o fuera del almacén. Todos los límites
/// son opcionales y desactivados por defecto; `keep_latest = 0` significa que
/// no se fuerza la conservación de ninguna entrada.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct HistoryRetention {
    /// Edad máxima en días; `None` = sin límite.
    pub max_age_days: Option<u32>,
    /// Máximo de entradas; `None` = sin límite.
    pub max_entries: Option<u32>,
    /// Tamaño total máximo en MiB; `None` = sin límite.
    pub max_total_mb: Option<u32>,
    /// Conservar siempre las `N` entradas más recientes; `0` = no forzar.
    pub keep_latest: u32,
}

impl HistoryRetention {
    /// `true` si no hay ningún límite activo (no hay nada que una limpieza
    /// pudiera seleccionar por política).
    pub fn is_disabled(self) -> bool {
        self.max_age_days.is_none()
            && self.max_entries.is_none()
            && self.max_total_mb.is_none()
            && self.keep_latest == 0
    }
}

/// Estado del respaldo de `Impr Pant` derivado del trío persistido
/// `printscreen_backup_active` / `printscreen_previous` /
/// `printscreen_was_present`.
///
/// Es una lectura **total** del trío: no consulta el registro ni implica que se
/// vaya a escribir en él. La reversión real sigue siendo una acción explícita de
/// la integración.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrintScreenBackupState {
    /// No hay un cambio pendiente de revertir. Los campos previos pueden ser
    /// remanentes y se ignoran.
    Inactive,
    /// El ajuste existía con este DWORD antes del cambio; revertir es
    /// restaurarlo.
    Present(u32),
    /// El ajuste no existía; revertir es borrarlo.
    Absent,
}

/// Última acción registrada sobre el cambio de `Impr Pant`, para que Ajustes
/// pueda mostrar qué se hizo. Códigos en disco: `"applied"` / `"reverted"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrintScreenChange {
    /// La integración aplicó el cambio (Impr Pant pasa a Capturador).
    Applied,
    /// La integración revirtió el cambio (se volvió al valor previo).
    Reverted,
}

impl PrintScreenChange {
    /// Todas las acciones persistibles.
    pub const ALL: [Self; 2] = [Self::Applied, Self::Reverted];

    /// Código estable en disco.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::Reverted => "reverted",
        }
    }

    /// Interpreta el código estable; no aplica alias ni cambia mayúsculas.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "applied" => Some(Self::Applied),
            "reverted" => Some(Self::Reverted),
            _ => None,
        }
    }
}

/// Quién creó el respaldo de `Impr Pant`. Solo informativo/diagnóstico: nunca
/// decide la restauración (para eso está `printscreen_written_value`). Códigos
/// en disco: `"installer"`, `"app-startup"`, `"app-settings"`,
/// `"legacy-installer"` y `"legacy-preferences"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrintScreenOrigin {
    /// Lo creó el instalador.
    Installer,
    /// Lo creó la app al arrancar (comportamiento antiguo).
    AppStartup,
    /// Lo creó una acción de Ajustes.
    AppSettings,
    /// Migrado desde la clave antigua del instalador.
    LegacyInstaller,
    /// Migrado desde el espejo de preferencias.
    LegacyPreferences,
}

impl PrintScreenOrigin {
    /// Todos los orígenes persistibles.
    pub const ALL: [Self; 5] = [
        Self::Installer,
        Self::AppStartup,
        Self::AppSettings,
        Self::LegacyInstaller,
        Self::LegacyPreferences,
    ];

    /// Código estable en disco.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Installer => "installer",
            Self::AppStartup => "app-startup",
            Self::AppSettings => "app-settings",
            Self::LegacyInstaller => "legacy-installer",
            Self::LegacyPreferences => "legacy-preferences",
        }
    }

    /// Interpreta el código estable; un valor desconocido no es corrupción y
    /// el llamador lo trata como `None`.
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|origin| origin.as_str() == code)
    }
}

/// Preferencias conocidas. Los campos desconocidos del documento no aparecen
/// aquí pero [`save`](crate::preferences::save) los conserva. Nada se aplica en esta fase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    /// Idioma ES/EN. Defecto `es`.
    pub language: Language,
    /// Tema sistema/claro/oscuro. Defecto `system` (sigue a Windows).
    pub theme: Theme,
    /// Atajos. Defectos incluyen `Impr Pant`.
    pub hotkeys: Hotkeys,
    /// Límites de retención del historial. Por defecto todos desactivados.
    pub history_retention: HistoryRetention,
    /// Ocultar el panel automáticamente. Defecto `false`; solo se persiste.
    pub auto_hide_panel: bool,
    /// Sonido al capturar. Defecto `true`: un archivo antiguo sin la clave
    /// suena igual; `false` lo silencia. Solo se persiste: reproducirlo es de
    /// `sound.rs`/`ui.rs`.
    pub capture_sound: bool,
    /// Guarda junto al PNG el original HDR (`.jxr`) de lo que no cabe en SDR.
    ///
    /// Defecto `false`. Solo tiene efecto en Windows con un monitor HDR.
    pub keep_hdr_original: bool,
    /// DWORD previo de HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled.
    ///
    /// Defecto `None`. Solo se persiste: este motor no lee ni escribe el
    /// registro; sirve para que la integración pueda revertir su propio cambio.
    pub printscreen_previous: Option<u32>,
    /// `true` si el valor existía antes del cambio; `false` si no existía
    /// (revertir = borrar). Defecto `false`.
    pub printscreen_was_present: bool,
    /// `true` mientras la app guarda un respaldo pendiente de revertir. Defecto
    /// `false`; distingue «sin cambio» de «el valor no existía».
    pub printscreen_backup_active: bool,
    /// Valor exacto que escribió Capturador (hoy `0`); prueba de propiedad
    /// para decidir si se puede restaurar. Defecto `None`; un respaldo activo
    /// sin valor se interpreta como `Some(0)` al cargar.
    pub printscreen_written_value: Option<u32>,
    /// Quién creó el respaldo; informativo. Defecto `None`.
    pub printscreen_origin: Option<PrintScreenOrigin>,
    /// Segundos desde la época UNIX (UTC) del último cambio aplicado o
    /// revertido; `None` = sin fecha. Informativo: sin rutas ni secretos.
    pub printscreen_changed_at: Option<u64>,
    /// Última acción registrada sobre Impr Pant; `None` = sin registro.
    pub printscreen_last_change: Option<PrintScreenChange>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: Language::default(),
            theme: Theme::default(),
            hotkeys: Hotkeys::default(),
            history_retention: HistoryRetention::default(),
            auto_hide_panel: false,
            capture_sound: true,
            keep_hdr_original: false,
            printscreen_previous: None,
            printscreen_was_present: false,
            printscreen_backup_active: false,
            printscreen_written_value: None,
            printscreen_origin: None,
            printscreen_changed_at: None,
            printscreen_last_change: None,
        }
    }
}

impl Preferences {
    /// Interpreta el trío de Impr Pant como estado total (sin efecto en disco).
    ///
    /// Un respaldo activo sin valor previo conocido (estado que [`save`](crate::preferences::save) y
    /// [`load`](crate::preferences::load) sanean) no es revertible: se informa como
    /// [`PrintScreenBackupState::Inactive`] para no arriesgar un borrado.
    pub fn printscreen_backup(&self) -> PrintScreenBackupState {
        if !self.printscreen_backup_active {
            return PrintScreenBackupState::Inactive;
        }
        match (self.printscreen_was_present, self.printscreen_previous) {
            (true, Some(value)) => PrintScreenBackupState::Present(value),
            (false, _) => PrintScreenBackupState::Absent,
            (true, None) => PrintScreenBackupState::Inactive,
        }
    }

    /// Escribe el trío de Impr Pant a partir del estado indicado.
    pub fn set_printscreen_backup(&mut self, backup: PrintScreenBackupState) {
        match backup {
            PrintScreenBackupState::Inactive => {
                self.printscreen_backup_active = false;
                self.printscreen_previous = None;
                self.printscreen_was_present = false;
            }
            PrintScreenBackupState::Present(value) => {
                self.printscreen_backup_active = true;
                self.printscreen_previous = Some(value);
                self.printscreen_was_present = true;
            }
            PrintScreenBackupState::Absent => {
                self.printscreen_backup_active = true;
                self.printscreen_previous = None;
                self.printscreen_was_present = false;
            }
        }
    }

    /// Registra la última acción y, si se indica, su marca temporal en segundos
    /// UNIX. Solo informa a Ajustes: no toca el registro ni el respaldo.
    pub fn record_printscreen_change(
        &mut self,
        change: PrintScreenChange,
        changed_at: Option<u64>,
    ) {
        self.printscreen_last_change = Some(change);
        self.printscreen_changed_at = changed_at;
    }

    /// Defectos de usuario conservando el respaldo de Impr Pant.
    ///
    /// Restablece idioma, tema, atajos (captura y alternativa incluidos),
    /// sonido, panel e historial; **conserva** el espejo del respaldo de Impr
    /// Pant (`printscreen_*`) para no perder la posibilidad de restaurar el
    /// ajuste de Windows. No toca el registro: solo devuelve una copia.
    pub fn reset_user_defaults_preserving_printscreen(&self) -> Self {
        Self {
            printscreen_previous: self.printscreen_previous,
            printscreen_was_present: self.printscreen_was_present,
            printscreen_backup_active: self.printscreen_backup_active,
            printscreen_written_value: self.printscreen_written_value,
            printscreen_origin: self.printscreen_origin,
            printscreen_changed_at: self.printscreen_changed_at,
            printscreen_last_change: self.printscreen_last_change,
            ..Self::default()
        }
    }
}

/// Segundos desde la época UNIX (UTC), o `None` si el reloj del sistema es
/// anterior a 1970. No inventa una fecha ni lee zona horaria.
pub fn now_unix_seconds() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|elapsed| elapsed.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::defaults::*;
    use crate::preferences::json::*;
    use crate::preferences::store::*;
    use crate::preferences::system::*;
    use crate::preferences::test_support::*;

    // -- valores por defecto y tipos ------------------------------------------

    #[test]
    fn defaults_are_documented_es_system_theme_and_capture_sound_on() {
        let preferences = Preferences::default();
        assert_eq!(CURRENT_VERSION, 1);
        assert_eq!(FILE_NAME, "preferences.json");
        assert_eq!(APP_DIR_NAME, "Capturador");
        assert_eq!(preferences.language, Language::Es);
        assert_eq!(preferences.language.as_str(), "es");
        assert_eq!(Language::En.as_str(), "en");
        assert_eq!(Language::ALL, [Language::Es, Language::En]);
        assert_eq!(Theme::default(), Theme::System);
        assert_eq!(preferences.theme, Theme::System);
        assert_eq!(preferences.theme.as_str(), "system");
        assert_eq!(Theme::Light.as_str(), "light");
        assert_eq!(Theme::Dark.as_str(), "dark");
        assert_eq!(Theme::ALL, [Theme::System, Theme::Light, Theme::Dark]);
        assert_eq!(preferences.hotkeys.capture, "Impr Pant");
        assert_eq!(preferences.hotkeys.capture_fallback, "Ctrl+Alt+C");
        assert_eq!(
            DEFAULT_HOTKEY_CAPTURE_FALLBACK,
            preferences.hotkeys.capture_fallback
        );
        assert_eq!(preferences.hotkeys.session_toggle, "Ctrl+Impr Pant");
        assert_eq!(preferences.hotkeys.session_finish, "Ctrl+Mayús+Impr Pant");
        assert_eq!(preferences.hotkeys.save_batch, "Ctrl+Mayús+S");
        assert_eq!(DEFAULT_HOTKEY_SAVE_BATCH, "Ctrl+Mayús+S");
        assert_eq!(DEFAULT_HOTKEY_CAPTURE, "Impr Pant");
        assert_eq!(DEFAULT_HOTKEY_SESSION_FINISH, "Ctrl+Mayús+Impr Pant");
        assert_eq!(preferences.history_retention, HistoryRetention::default());
        assert!(preferences.history_retention.is_disabled());
        assert_eq!(preferences.history_retention.max_age_days, None);
        assert_eq!(preferences.history_retention.max_entries, None);
        assert_eq!(preferences.history_retention.max_total_mb, None);
        assert_eq!(preferences.history_retention.keep_latest, 0);
        assert!(!preferences.auto_hide_panel);
        assert!(preferences.capture_sound);
        assert_eq!(
            crate::naming::DEFAULT_TEMPLATE,
            "Capture-{date}-{id}-{width}x{height}"
        );
    }

    #[test]
    fn language_and_theme_codes_are_strict_and_stable() {
        assert_eq!(Language::from_code("es"), Some(Language::Es));
        assert_eq!(Language::from_code("en"), Some(Language::En));
        assert_eq!(Language::from_code("ES"), None);
        assert_eq!(Language::from_code("fr"), None);
        assert_eq!(Theme::from_code("system"), Some(Theme::System));
        assert_eq!(Theme::from_code("light"), Some(Theme::Light));
        assert_eq!(Theme::from_code("dark"), Some(Theme::Dark));
        assert_eq!(Theme::from_code("claro"), None);
    }

    #[test]
    fn installer_marker_normalizes_english_spanish_and_codes() {
        for marker in ["english", "English", "english (United States)"] {
            assert_eq!(
                Language::from_installer_marker(marker),
                Some(Language::En),
                "{marker}"
            );
        }
        for marker in ["spanish", "Spanish", "spanish (Mexico)"] {
            assert_eq!(
                Language::from_installer_marker(marker),
                Some(Language::Es),
                "{marker}"
            );
        }
        assert_eq!(Language::from_installer_marker("en"), Some(Language::En));
        assert_eq!(Language::from_installer_marker(" EN "), Some(Language::En));
        assert_eq!(Language::from_installer_marker("en-US"), Some(Language::En));
        assert_eq!(Language::from_installer_marker("es"), Some(Language::Es));
        assert_eq!(Language::from_installer_marker("es-ES"), Some(Language::Es));
        for marker in ["", "   ", "french", "estonian", "enigma"] {
            assert_eq!(Language::from_installer_marker(marker), None, "{marker:?}");
        }
    }

    #[test]
    fn system_locale_maps_to_language_with_spanish_primary_only() {
        for spanish in ["es", "es-ES", "ES_es", "es-MX", " es-419 "] {
            assert_eq!(Language::from_locale(spanish), Language::Es, "{spanish}");
        }
        for other in ["en-US", "pt-BR", "fr", "", "estonian"] {
            assert_eq!(Language::from_locale(other), Language::En, "{other}");
        }
        assert_eq!(Language::from_langid(0x0c0a), Language::Es);
        assert_eq!(Language::from_langid(0x040a), Language::Es);
        assert_eq!(Language::from_langid(0x080a), Language::Es);
        assert_eq!(Language::from_langid(0x0409), Language::En);
        assert_eq!(Language::from_langid(0x0416), Language::En);
        assert_eq!(Language::from_langid(0), Language::En);
    }

    // -- valor previo de Impr Pant (reversión) --------------------------------

    #[test]
    fn printscreen_previous_defaults_to_none_and_was_present_false() {
        let preferences = Preferences::default();
        assert_eq!(preferences.printscreen_previous, None);
        assert!(!preferences.printscreen_was_present);

        let Json::Object(root) = Json::parse(&serialize(&preferences)).unwrap() else {
            panic!();
        };
        assert_eq!(obj(&root, "printscreen_previous"), Some(&Json::Null));
        assert_eq!(
            obj(&root, "printscreen_was_present"),
            Some(&Json::Bool(false))
        );
        assert_eq!(deserialize(&serialize(&preferences)).unwrap(), preferences);

        // `null` explícito y ausencia son equivalentes.
        assert_eq!(
            deserialize(r#"{"version":1,"printscreen_previous":null}"#).unwrap(),
            Preferences::default()
        );
    }

    #[test]
    fn capture_uses_printscreen_is_derived_from_the_chord() {
        let mut hotkeys = Hotkeys::default();
        assert!(hotkeys.capture_uses_printscreen());
        hotkeys.capture = "impr pant".into();
        assert!(hotkeys.capture_uses_printscreen());
        for other in ["Ctrl+Impr Pant", "Ctrl+Alt+C", "", "tecla inventada"] {
            hotkeys.capture = other.into();
            assert!(!hotkeys.capture_uses_printscreen(), "{other}");
        }
    }

    #[test]
    fn reset_user_defaults_preserves_printscreen_and_restores_capture_and_fallback() {
        let preferences = Preferences {
            language: Language::En,
            theme: Theme::Dark,
            hotkeys: Hotkeys {
                capture: "Ctrl+Alt+C".into(),
                capture_fallback: "Ctrl+Alt+X".into(),
                session_toggle: "Ctrl+F9".into(),
                session_finish: "Ctrl+F10".into(),
                save_batch: "Ctrl+F11".into(),
            },
            history_retention: HistoryRetention {
                max_age_days: Some(7),
                ..HistoryRetention::default()
            },
            auto_hide_panel: true,
            capture_sound: false,
            keep_hdr_original: true,
            printscreen_previous: Some(1),
            printscreen_was_present: true,
            printscreen_backup_active: true,
            printscreen_written_value: Some(0),
            printscreen_origin: Some(PrintScreenOrigin::Installer),
            printscreen_changed_at: Some(1_700_000_000),
            printscreen_last_change: Some(PrintScreenChange::Applied),
        };
        let reset = preferences.reset_user_defaults_preserving_printscreen();

        assert_eq!(reset.language, Language::Es);
        assert_eq!(reset.theme, Theme::System);
        assert_eq!(reset.hotkeys, Hotkeys::default());
        assert_eq!(reset.hotkeys.capture, DEFAULT_HOTKEY_CAPTURE);
        assert_eq!(
            reset.hotkeys.capture_fallback,
            DEFAULT_HOTKEY_CAPTURE_FALLBACK
        );
        assert_eq!(reset.history_retention, HistoryRetention::default());
        assert!(!reset.auto_hide_panel);
        assert!(reset.capture_sound);

        assert_eq!(reset.printscreen_previous, Some(1));
        assert!(reset.printscreen_was_present);
        assert!(reset.printscreen_backup_active);
        assert_eq!(reset.printscreen_written_value, Some(0));
        assert_eq!(reset.printscreen_origin, Some(PrintScreenOrigin::Installer));
        assert_eq!(reset.printscreen_changed_at, Some(1_700_000_000));
        assert_eq!(
            reset.printscreen_last_change,
            Some(PrintScreenChange::Applied)
        );
        assert_eq!(
            reset.printscreen_backup(),
            PrintScreenBackupState::Present(1)
        );
    }

    #[test]
    fn printscreen_helpers_set_backup_states_and_record_changes() {
        let mut preferences = Preferences::default();
        assert_eq!(
            preferences.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );

        preferences.set_printscreen_backup(PrintScreenBackupState::Present(1));
        assert!(preferences.printscreen_backup_active);
        assert!(preferences.printscreen_was_present);
        assert_eq!(preferences.printscreen_previous, Some(1));
        assert_eq!(
            preferences.printscreen_backup(),
            PrintScreenBackupState::Present(1)
        );

        preferences.set_printscreen_backup(PrintScreenBackupState::Absent);
        assert!(preferences.printscreen_backup_active);
        assert!(!preferences.printscreen_was_present);
        assert_eq!(preferences.printscreen_previous, None);
        assert_eq!(
            preferences.printscreen_backup(),
            PrintScreenBackupState::Absent
        );

        preferences.set_printscreen_backup(PrintScreenBackupState::Inactive);
        assert!(!preferences.printscreen_backup_active);
        assert!(!preferences.printscreen_was_present);
        assert_eq!(preferences.printscreen_previous, None);
        assert_eq!(
            preferences.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );

        // Un trío construido a mano sin valor previo no es revertible.
        let hand_built = Preferences {
            printscreen_backup_active: true,
            printscreen_was_present: true,
            printscreen_previous: None,
            ..Preferences::default()
        };
        assert_eq!(
            hand_built.printscreen_backup(),
            PrintScreenBackupState::Inactive
        );

        preferences.record_printscreen_change(PrintScreenChange::Applied, Some(1_700_000_000));
        assert_eq!(
            preferences.printscreen_last_change,
            Some(PrintScreenChange::Applied)
        );
        assert_eq!(preferences.printscreen_changed_at, Some(1_700_000_000));
        preferences.record_printscreen_change(PrintScreenChange::Reverted, None);
        assert_eq!(
            preferences.printscreen_last_change,
            Some(PrintScreenChange::Reverted)
        );
        assert_eq!(preferences.printscreen_changed_at, None);

        // Reloj: o hay fecha o el reloj es anterior a 1970; nunca se inventa.
        if let Some(seconds) = now_unix_seconds() {
            assert!(seconds >= 1_000_000_000, "{seconds}");
        }
    }
}
