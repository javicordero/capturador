//! Cadenas de interfaz ES/EN preparadas para más idiomas.
//!
//! Catálogo **constante** de etiquetas con clave estable, texto en español y
//! texto en inglés. No hay estado global mutable, no se lee disco, entorno ni
//! preferencias, no se abre UI y no se formatea según la configuración del
//! sistema: [`tr`] es una función pura y segura entre hilos. El llamador decide
//! el idioma con `crate::preferences::Language` (persistido en
//! `preferences.json`); este módulo no aplica el idioma a ninguna ventana ni
//! promete que la UI existente ya lo use.
//!
//! # Claves y fallback
//!
//! Las claves son literales `&'static str` con forma `familia.nombre`
//! (`action.recopy`, `session.active`, `settings.section.privacy`, …). Si la
//! clave no existe, [`tr`] devuelve **la propia clave** en lugar de entrar en
//! pánico o inventar texto; por eso el parámetro es `&'static str` y no `&str`:
//! devolver el fallback como `&'static str` sin asignar memoria ni filtrar
//! requiere que la clave viva todo el programa. Todas las claves de UI son
//! literales, así que la restricción no cuesta nada en la práctica. Las claves
//! ausentes se detectan con [`has_key`] y los tests del hub pueden recorrer
//! [`keys`].
//!
//! # Textos con marcadores
//!
//! Algunos textos incluyen marcadores `{nombre}` (`session.finish_help`,
//! `error.capture_failed`, …). [`trf`] los sustituye con los pares
//! `(&str, &str)` recibidos; un marcador sin argumento se deja tal cual, y una
//! llave sin cerrar se copia literalmente sin pánico. Los textos ES/EN de una
//! misma clave declaran exactamente los mismos marcadores (lo comprueba un
//! test). El contador singular/plural se resuelve con [`capture_count`].
//!
//! # Cómo añadir un idioma
//!
//! 1. Añadir la variante a `crate::preferences::Language` (lo hace el dueño de
//!    `preferences.rs`, no este módulo).
//! 2. Añadir el campo correspondiente a [`Label`] y al `match` de
//!    [`Label::text`]. El compilador marcará cada sitio que falte.
//! 3. Rellenar ese campo en todas las entradas de [`LABELS`].
//!
//! `Language` no está marcado `non_exhaustive`; ampliarlo produce errores de
//! compilación explícitos, no fallbacks silenciosos. Las claves, en cambio, sí
//! admiten ampliación sin romper llamadores: añadir una entrada y ordenarla.
//! [`LABELS`] debe permanecer **ordenado por `key`** (búsqueda binaria); un test
//! verifica orden, unicidad y ausencia de textos vacíos.
//!
//! # Límites
//!
//! Esto es solo presentación. No normaliza atajos (los atajos son cadenas
//! opacas de `preferences.rs`), no traduce mensajes de Windows, no cambia el
//! registro ni el idioma del sistema, y no garantiza que un texto traducido
//! quepa en el panel de configuración. `app.title` es deliberadamente igual en
//! ambos idiomas: es un nombre propio.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "catálogo de textos completo; no todas las claves se usan"
    )
)]
use crate::preferences::{Language, Theme};

/// Entrada del catálogo: clave estable y un texto por idioma soportado.
///
/// Los textos no son cadenas de formato de `std::format!`; los marcadores
/// `{nombre}` los resuelve [`trf`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Label {
    /// Clave estable, única y ordenada en [`LABELS`].
    pub key: &'static str,
    /// Texto en español.
    pub es: &'static str,
    /// Texto en inglés.
    pub en: &'static str,
}

impl Label {
    /// Texto del idioma pedido. El `match` obliga a cubrir cada variante.
    pub fn text(&self, lang: Language) -> &'static str {
        match lang {
            Language::Es => self.es,
            Language::En => self.en,
        }
    }
}

/// Catálogo completo, ordenado por [`Label::key`] (orden de bytes, sin
/// mayúsculas). La búsqueda es binaria: no desordenar al añadir entradas.
pub const LABELS: &[Label] = &[
    Label {
        key: "action.cancel",
        es: "Cancelar",
        en: "Cancel",
    },
    Label {
        key: "action.clear_batch",
        es: "Limpiar lote",
        en: "Clear batch",
    },
    Label {
        key: "action.close",
        es: "Cerrar",
        en: "Close",
    },
    Label {
        key: "action.combine_grid",
        es: "Cuadrícula 2 col.",
        en: "Grid, 2 columns",
    },
    Label {
        key: "action.combine_horizontal",
        es: "Combinar horizontal",
        en: "Combine horizontally",
    },
    Label {
        key: "action.combine_vertical",
        es: "Combinar vertical",
        en: "Combine vertically",
    },
    Label {
        key: "action.copy_paths",
        es: "Copiar rutas",
        en: "Copy paths",
    },
    Label {
        key: "action.finish_session",
        es: "Finalizar sesión",
        en: "End session",
    },
    Label {
        key: "action.gallery",
        es: "Galería",
        en: "Gallery",
    },
    Label {
        key: "action.hide_panel",
        es: "Ocultar panel",
        en: "Hide panel",
    },
    Label {
        key: "action.ok",
        es: "Aceptar",
        en: "OK",
    },
    Label {
        key: "action.open_keyboard_settings",
        es: "Abrir Configuración de teclado",
        en: "Open keyboard settings",
    },
    Label {
        key: "action.open_settings",
        es: "Ajustes",
        en: "Settings",
    },
    Label {
        key: "action.pin_last",
        es: "Fijar última",
        en: "Pin last",
    },
    Label {
        key: "action.quit",
        es: "Salir",
        en: "Quit",
    },
    Label {
        key: "action.recopy",
        es: "Recopiar",
        en: "Recopy",
    },
    Label {
        key: "action.restore_history",
        es: "Recuperar al lote",
        en: "Restore to batch",
    },
    Label {
        key: "action.save",
        es: "Guardar",
        en: "Save",
    },
    Label {
        key: "action.save_history",
        es: "Guardar en historial",
        en: "Save to history",
    },
    Label {
        key: "action.search",
        es: "Buscar",
        en: "Search",
    },
    Label {
        key: "action.stop",
        es: "Detener",
        en: "Stop",
    },
    Label {
        key: "app.title",
        es: "Capturador",
        en: "Capturador",
    },
    Label {
        key: "error.capture_failed",
        es: "No se pudo capturar: {detail}",
        en: "Could not capture: {detail}",
    },
    Label {
        key: "error.clipboard",
        es: "No se pudo copiar; el lote sigue disponible: {detail}",
        en: "Could not copy; the batch is still available: {detail}",
    },
    Label {
        key: "error.clipboard_paths",
        es: "No se pudieron copiar las rutas: {detail}",
        en: "Could not copy the paths: {detail}",
    },
    Label {
        key: "error.dialog_unavailable",
        es: "Diálogo no disponible: {detail}",
        en: "Dialog unavailable: {detail}",
    },
    Label {
        key: "error.hotkey_conflict",
        es: "El atajo ya está en uso: {detail}",
        en: "The shortcut is already in use: {detail}",
    },
    Label {
        key: "error.hotkey_register",
        es: "No se pudo registrar el atajo: {detail}",
        en: "Could not register the shortcut: {detail}",
    },
    Label {
        key: "error.preferences_corrupt",
        es: "El archivo de preferencias está dañado y no se ha sobrescrito.",
        en: "The preferences file is damaged and was not overwritten.",
    },
    Label {
        key: "error.preferences_load",
        es: "No se pudieron leer las preferencias: {detail}",
        en: "Could not read the preferences: {detail}",
    },
    Label {
        key: "error.preferences_save",
        es: "No se pudieron guardar las preferencias: {detail}",
        en: "Could not save the preferences: {detail}",
    },
    Label {
        key: "error.preferences_version",
        es: "El archivo de preferencias es de una versión más nueva y no se ha modificado.",
        en: "The preferences file comes from a newer version and was not modified.",
    },
    Label {
        key: "error.save",
        es: "No se pudo completar el guardado: {detail}",
        en: "Could not complete the save: {detail}",
    },
    Label {
        key: "error.title",
        es: "Error",
        en: "Error",
    },
    Label {
        key: "error.unknown",
        es: "Error inesperado: {detail}",
        en: "Unexpected error: {detail}",
    },
    Label {
        key: "gallery.check.deselect",
        es: "Quitar esta captura de la selección",
        en: "Remove this capture from the selection",
    },
    Label {
        key: "gallery.check.select",
        es: "Seleccionar esta captura",
        en: "Select this capture",
    },
    Label {
        key: "gallery.close",
        es: "Cerrar galería",
        en: "Close gallery",
    },
    Label {
        key: "gallery.close_help",
        es: "Cerrar galería (Esc)",
        en: "Close gallery (Esc)",
    },
    Label {
        key: "gallery.drag.help",
        es: "Exportar como copia a otra aplicación",
        en: "Export as a copy to another application",
    },
    Label {
        key: "gallery.drag.label",
        es: "Exportar {name} como copia",
        en: "Export {name} as a copy",
    },
    Label {
        key: "gallery.hint",
        es: "Clic abre · der. marca · Supr quita",
        en: "Click opens · right marks · Del removes",
    },
    Label {
        key: "gallery.open",
        es: "Abrir la galería del lote",
        en: "Open the batch gallery",
    },
    Label {
        key: "gallery.thumb.label",
        es: "Miniatura PNG de {name}",
        en: "PNG thumbnail of {name}",
    },
    Label {
        key: "gallery.toolbar.clear_selection",
        es: "Limpiar selección (Esc)",
        en: "Clear selection (Esc)",
    },
    Label {
        key: "gallery.toolbar.close",
        es: "Cerrar galería (Esc)",
        en: "Close gallery (Esc)",
    },
    Label {
        key: "gallery.toolbar.copy",
        es: "Copiar imagen",
        en: "Copy image",
    },
    Label {
        key: "gallery.toolbar.copy_paths",
        es: "Copiar rutas (Ctrl+C)",
        en: "Copy paths (Ctrl+C)",
    },
    Label {
        key: "gallery.toolbar.move_after",
        es: "Mover después",
        en: "Move after",
    },
    Label {
        key: "gallery.toolbar.move_before",
        es: "Mover antes",
        en: "Move before",
    },
    Label {
        key: "gallery.toolbar.open",
        es: "Abrir en visor predeterminado",
        en: "Open in default viewer",
    },
    Label {
        key: "gallery.toolbar.pin",
        es: "Fijar en pantalla",
        en: "Pin on screen",
    },
    Label {
        key: "gallery.toolbar.remove",
        es: "Quitar del lote (Supr)",
        en: "Remove from batch (Del)",
    },
    Label {
        key: "gallery.toolbar.save",
        es: "Guardar selección",
        en: "Save selection",
    },
    Label {
        key: "gallery.toolbar.select_all",
        es: "Seleccionar todo (Ctrl+A)",
        en: "Select all (Ctrl+A)",
    },
    Label {
        key: "gallery.toolbar.show_in_folder",
        es: "Mostrar en carpeta",
        en: "Show in folder",
    },
    Label {
        key: "history.description",
        es: "Solo copias gestionadas por Capturador. La vista previa no borra nada; la confirmación borra únicamente sus candidatas.",
        en: "Capturador-managed copies only. The preview deletes nothing; confirmation deletes only its candidates.",
    },
    Label {
        key: "history.filter.clear",
        es: "Quitar filtros",
        en: "Clear filters",
    },
    Label {
        key: "history.filter.day",
        es: "Últimas 24 h",
        en: "Last 24 h",
    },
    Label {
        key: "history.filter.large",
        es: "Grandes (≥1000 px)",
        en: "Large (≥1000 px)",
    },
    Label {
        key: "history.search",
        es: "Buscar en el historial",
        en: "Search history",
    },
    Label {
        key: "history.title",
        es: "Historial local",
        en: "Local history",
    },
    Label {
        key: "language.en",
        es: "Inglés",
        en: "English",
    },
    Label {
        key: "language.es",
        es: "Español",
        en: "Spanish",
    },
    Label {
        key: "language.label",
        es: "Idioma",
        en: "Language",
    },
    Label {
        key: "message.batch_cleared",
        es: "Lote vacío. No se modificó el portapapeles.",
        en: "Empty batch. The clipboard was not changed.",
    },
    Label {
        key: "message.batch_copied",
        es: "Lote copiado. Para pegar como imagen, se ofrece la última.",
        en: "Batch copied. To paste as an image, the latest one is offered.",
    },
    Label {
        key: "message.batch_kept",
        es: "El lote sigue disponible. {error}",
        en: "The batch is still available. {error}",
    },
    Label {
        key: "message.batch_removed",
        es: "{removed} capturas quitadas del lote; los PNG siguen en disco.",
        en: "{removed} captures removed from the batch; the PNGs stay on disk.",
    },
    Label {
        key: "message.batch_reordered",
        es: "Lote reordenado. Usa Recopiar para publicar el nuevo orden.",
        en: "Batch reordered. Use Recopy to publish the new order.",
    },
    Label {
        key: "message.capture_desktop",
        es: "Capturando el escritorio virtual…",
        en: "Capturing the virtual desktop…",
    },
    Label {
        key: "message.capture_failed",
        es: "No se pudo capturar: {error}",
        en: "Could not capture: {error}",
    },
    Label {
        key: "message.capture_in_progress",
        es: "Hay una captura en curso; espera a que termine.",
        en: "A capture is already running; wait for it to finish.",
    },
    Label {
        key: "message.capture_monitor",
        es: "Selecciona un monitor",
        en: "Select a monitor",
    },
    Label {
        key: "message.capture_primary",
        es: "Capturando la pantalla principal…",
        en: "Capturing the main screen…",
    },
    Label {
        key: "message.capture_region",
        es: "Selecciona un área (Esc para cancelar)",
        en: "Select an area (Esc to cancel)",
    },
    Label {
        key: "message.capture_window",
        es: "Elige la ventana que quieres capturar (Esc para cancelar)",
        en: "Choose the window to capture (Esc to cancel)",
    },
    Label {
        key: "message.clipboard_preparing",
        es: "Preparando portapapeles…",
        en: "Preparing the clipboard…",
    },
    Label {
        key: "message.combine_failed",
        es: "No se pudo combinar: {error}",
        en: "Could not combine: {error}",
    },
    Label {
        key: "message.combined",
        es: "{count} capturas combinadas en una sola.",
        en: "{count} captures combined into one.",
    },
    Label {
        key: "message.copied",
        es: "Captura copiada como imagen y como archivo.",
        en: "Capture copied as image and as file.",
    },
    Label {
        key: "message.copy_failed",
        es: "No se pudo copiar; el lote sigue disponible: {error}",
        en: "Could not copy; the batch is still available: {error}",
    },
    Label {
        key: "message.history_adopted",
        es: "{adopted} copias recuperadas al lote.",
        en: "{adopted} copies restored to the batch.",
    },
    Label {
        key: "message.history_adopted_partial",
        es: "{adopted} copias recuperadas; {failed} no se pudieron leer.",
        en: "{adopted} copies restored; {failed} could not be read.",
    },
    Label {
        key: "message.history_deleted",
        es: "Borradas {deleted} copias ({bytes} bytes); {skipped} omitidas por protección o cambio.",
        en: "Deleted {deleted} copies ({bytes} bytes); {skipped} skipped for protection or change.",
    },
    Label {
        key: "message.history_deleting",
        es: "Borrando las copias confirmadas…",
        en: "Deleting the confirmed copies…",
    },
    Label {
        key: "message.history_execute_failed",
        es: "No se pudo ejecutar la limpieza: {error}",
        en: "Could not run the cleanup: {error}",
    },
    Label {
        key: "message.history_guard",
        es: "No se ejecutó la limpieza: {reason} y no se puede demostrar que las copias previstas ({ids}; {bytes} bytes) estén libres. Cierra las fijadas y vacía el lote; la vista previa sigue pendiente.",
        en: "Cleanup not run: {reason}, so the planned copies ({ids}; {bytes} bytes) cannot be proven free. Close the pinned windows and empty the batch; the preview is still pending.",
    },
    Label {
        key: "message.history_matches",
        es: "Coincidencias: {count} · {size}",
        en: "Matches: {count} · {size}",
    },
    Label {
        key: "message.history_no_preview",
        es: "No hay una vista previa pendiente de confirmar.",
        en: "There is no pending preview to confirm.",
    },
    Label {
        key: "message.history_preview",
        es: "Para borrar: {count} · {bytes} · Protegidas: {protected}",
        en: "To delete: {count} · {bytes} · Protected: {protected}",
    },
    Label {
        key: "message.history_preview_failed",
        es: "No se pudo calcular la vista previa: {error}",
        en: "Could not compute the preview: {error}",
    },
    Label {
        key: "message.history_previewing",
        es: "Calculando la vista previa…",
        en: "Computing the preview…",
    },
    Label {
        key: "message.history_read_failed",
        es: "No se pudo leer el historial: {error}",
        en: "Could not read the history: {error}",
    },
    Label {
        key: "message.history_reading",
        es: "Leyendo el historial…",
        en: "Reading the history…",
    },
    Label {
        key: "message.history_restore_failed",
        es: "No se pudo recuperar: {error}",
        en: "Could not restore: {error}",
    },
    Label {
        key: "message.history_restoring",
        es: "Recuperando copias al lote…",
        en: "Restoring copies to the batch…",
    },
    Label {
        key: "message.history_saved",
        es: "{count} capturas guardadas en el historial.",
        en: "{count} captures saved to the history.",
    },
    Label {
        key: "message.history_saving",
        es: "Guardando en el historial…",
        en: "Saving to the history…",
    },
    Label {
        key: "message.history_select_first",
        es: "Selecciona al menos una copia del historial para recuperarla.",
        en: "Select at least one history copy to restore it.",
    },
    Label {
        key: "message.history_start_failed",
        es: "No se pudo iniciar el historial: {error}",
        en: "Could not start the history: {error}",
    },
    Label {
        key: "message.history_total",
        es: "Copias en el historial: {count} · {size}",
        en: "History copies: {count} · {size}",
    },
    Label {
        key: "message.open_failed",
        es: "No se pudo abrir la captura: {error}",
        en: "Could not open the capture: {error}",
    },
    Label {
        key: "message.open_missing",
        es: "No se pudo abrir la captura: el archivo ya no existe.",
        en: "Could not open the capture: the file no longer exists.",
    },
    Label {
        key: "message.paths_copied",
        es: "{count} rutas copiadas como texto.",
        en: "{count} paths copied as text.",
    },
    Label {
        key: "message.paths_copy_failed",
        es: "No se pudieron copiar las rutas: {error}",
        en: "Could not copy the paths: {error}",
    },
    Label {
        key: "message.paths_copy_start_failed",
        es: "No se pudo iniciar la copia de rutas: {error}",
        en: "Could not start copying the paths: {error}",
    },
    Label {
        key: "message.printscreen_unknown",
        es: "Sin consultar",
        en: "Not checked",
    },
    Label {
        key: "message.save_dialog_unavailable",
        es: "Diálogo no disponible: {error}",
        en: "Dialog unavailable: {error}",
    },
    Label {
        key: "message.save_failed",
        es: "No se pudo completar el guardado: {error}",
        en: "Could not complete the save: {error}",
    },
    Label {
        key: "message.save_start_failed",
        es: "No se pudo iniciar el guardado: {error}",
        en: "Could not start saving: {error}",
    },
    Label {
        key: "message.selector_failed",
        es: "El selector falló de forma inesperada; el panel se ha restaurado.",
        en: "The selector failed unexpectedly; the panel has been restored.",
    },
    Label {
        key: "message.selector_start_failed",
        es: "No se pudo iniciar el selector: {error}",
        en: "Could not start the selector: {error}",
    },
    Label {
        key: "message.session_finished",
        es: "Sesión finalizada. El lote se conserva.",
        en: "Session finished. The batch is kept.",
    },
    Label {
        key: "message.session_started",
        es: "Sesión iniciada",
        en: "Session started",
    },
    Label {
        key: "message.show_in_folder_failed",
        es: "No se pudo mostrar la captura en su carpeta: {error}",
        en: "Could not show the capture in its folder: {error}",
    },
    Label {
        key: "message.show_in_folder_missing",
        es: "No se pudo mostrar la captura en su carpeta: el archivo ya no existe.",
        en: "Could not show the capture in its folder: the file no longer exists.",
    },
    Label {
        key: "mode.desktop",
        es: "Escritorio",
        en: "Desktop",
    },
    Label {
        key: "mode.monitor",
        es: "Monitor",
        en: "Monitor",
    },
    Label {
        key: "mode.primary",
        es: "Principal",
        en: "Primary",
    },
    Label {
        key: "mode.region",
        es: "Región",
        en: "Region",
    },
    #[cfg(windows)]
    Label {
        key: "mode.scroll",
        es: "Scroll",
        en: "Scroll",
    },
    Label {
        key: "mode.window",
        es: "Ventana",
        en: "Window",
    },
    Label {
        key: "panel.busy",
        es: "Capturando…",
        en: "Capturing…",
    },
    Label {
        key: "panel.capture",
        es: "Capturar",
        en: "Capture",
    },
    Label {
        key: "panel.clear_help",
        es: "Limpiar el lote sin tocar los archivos guardados.",
        en: "Clear the batch without touching saved files.",
    },
    Label {
        key: "panel.close",
        es: "Ocultar panel (sigue en la bandeja)",
        en: "Hide panel (keeps running in the tray)",
    },
    Label {
        key: "panel.combine",
        es: "Combinar lote",
        en: "Combine batch",
    },
    Label {
        key: "panel.combine_help",
        es: "Combinar: elige la disposición del lote en una imagen.",
        en: "Combine: choose how the batch is laid out into one image.",
    },
    Label {
        key: "panel.drag_help",
        es: "Arrastra desde aquí para mover el panel.",
        en: "Drag from here to move the panel.",
    },
    Label {
        key: "panel.empty.hint",
        es: "Pulsa Impr Pant o el botón Capturar",
        en: "Press Print Screen or the Capture button",
    },
    Label {
        key: "panel.empty.title",
        es: "Sin capturas todavía",
        en: "No captures yet",
    },
    Label {
        key: "panel.hint",
        es: "Impr Pant captura un recuadro · Ctrl+Impr Pant inicia o cierra sesión",
        en: "Print Screen captures a region · Ctrl+Print Screen starts or ends a session",
    },
    Label {
        key: "panel.layout.grid_help",
        es: "Cuadrícula: reparte las capturas en dos columnas.",
        en: "Grid: lays the captures out in two columns.",
    },
    Label {
        key: "panel.layout.horizontal_help",
        es: "Horizontal: alinea las capturas en una fila.",
        en: "Horizontal: lines the captures up in a row.",
    },
    Label {
        key: "panel.layout.vertical_help",
        es: "Vertical: apila las capturas una sobre otra.",
        en: "Vertical: stacks the captures on top of each other.",
    },
    Label {
        key: "panel.mode.desktop_help",
        es: "Escritorio: captura todos los monitores juntos.",
        en: "Desktop: captures all monitors together.",
    },
    Label {
        key: "panel.mode.monitor_help",
        es: "Monitor: captura el monitor bajo el puntero.",
        en: "Monitor: captures the monitor under the pointer.",
    },
    Label {
        key: "panel.mode.primary_help",
        es: "Principal: captura el monitor principal.",
        en: "Primary: captures the main monitor.",
    },
    #[cfg(target_os = "linux")]
    Label {
        key: "panel.mode.region_help",
        es: "Región: selecciona un área. Baja en la ventana original para alargar la captura.",
        en: "Region: select an area. Scroll down in the original window to extend it.",
    },
    #[cfg(not(target_os = "linux"))]
    Label {
        key: "panel.mode.region_help",
        es: "Región: recuadro libre sobre el escritorio.",
        en: "Region: free selection over the desktop.",
    },
    #[cfg(windows)]
    Label {
        key: "panel.mode.scroll_help",
        es: "Mantén pulsado el botón izquierdo sobre la ventana, baja con la rueda o lleva el puntero al borde inferior y suelta para capturar. Esc cancela.",
        en: "Hold the left mouse button over the window, scroll down or move to the bottom edge, then release to capture. Esc cancels.",
    },
    Label {
        key: "panel.mode.window_help",
        es: "Ventana: elige la ventana visible que quieres capturar.",
        en: "Window: pick the visible window to capture.",
    },
    Label {
        key: "panel.modes",
        es: "Modos de captura",
        en: "Capture modes",
    },
    Label {
        key: "panel.modes_help",
        es: "Modos de captura: elige qué recuadro capturar.",
        en: "Capture modes: choose what to capture.",
    },
    Label {
        key: "panel.more",
        es: "{n} capturas más",
        en: "{n} more captures",
    },
    Label {
        key: "panel.pin_help",
        es: "Fijar la última captura en una ventana aparte.",
        en: "Pins the last capture in a separate window.",
    },
    Label {
        key: "panel.printscreen.fix",
        es: "Arreglar Impr Pant",
        en: "Fix Print Screen",
    },
    Label {
        key: "panel.printscreen.fix_help",
        es: "Pide confirmación y cambia solo tu ajuste de Impr Pant; para deshacerlo, usa Configuración de Windows.",
        en: "Asks for confirmation and changes only your Print Screen setting; to undo it, use Windows Settings.",
    },
    Label {
        key: "panel.printscreen.policy",
        es: "Windows lo retiene por una política del equipo.",
        en: "Windows keeps it because of a machine policy.",
    },
    Label {
        key: "panel.printscreen.why",
        es: "Por qué",
        en: "Why",
    },
    Label {
        key: "panel.save_help",
        es: "Guardar todo el lote en archivos.",
        en: "Saves the whole batch to files.",
    },
    Label {
        key: "panel.selected",
        es: "{n} capturas seleccionadas",
        en: "{n} captures selected",
    },
    Label {
        key: "panel.session",
        es: "Sesión",
        en: "Session",
    },
    Label {
        key: "panel.session_finish_help",
        es: "Finalizar sesión: conserva el lote.",
        en: "End session: keeps the batch.",
    },
    Label {
        key: "panel.session_start_help",
        es: "Iniciar sesión: agrupa capturas; los avisos se apilan y se conservan hasta el máximo.",
        en: "Start session: groups captures; notices stack and stay up to the maximum.",
    },
    Label {
        key: "panel.start_session",
        es: "Iniciar sesión de capturas",
        en: "Start capture session",
    },
    Label {
        key: "panel.thumb.open",
        es: "Abrir {name}",
        en: "Open {name}",
    },
    Label {
        key: "panel.thumb.open_selected",
        es: "Abrir {name} (seleccionada)",
        en: "Open {name} (selected)",
    },
    Label {
        key: "pin.drag_help",
        es: "Arrastra desde la barra o la imagen para mover la captura fijada.",
        en: "Drag from the bar or the image to move the pinned capture.",
    },
    Label {
        key: "pin.empty",
        es: "Captura fijada",
        en: "Pinned capture",
    },
    Label {
        key: "pin.loading",
        es: "Cargando vista previa…",
        en: "Loading preview…",
    },
    Label {
        key: "pin.pinned",
        es: "Fijada en pantalla",
        en: "Pinned to screen",
    },
    Label {
        key: "pin.title",
        es: "Fijada · {width} × {height}",
        en: "Pinned · {width} × {height}",
    },
    Label {
        key: "pin.unpin",
        es: "Desfijar",
        en: "Unpin",
    },
    Label {
        key: "session.active",
        es: "Sesión de capturas activa",
        en: "Capture session active",
    },
    Label {
        key: "session.count.plural",
        es: "{n} capturas",
        en: "{n} captures",
    },
    Label {
        key: "session.count.singular",
        es: "{n} captura",
        en: "{n} capture",
    },
    Label {
        key: "session.finish_help",
        es: "Finalizar sesión ({shortcut})",
        en: "End session ({shortcut})",
    },
    Label {
        key: "settings.hotkeys.capture",
        es: "Capturar",
        en: "Capture",
    },
    Label {
        key: "settings.hotkeys.session_finish",
        es: "Finalizar sesión",
        en: "End session",
    },
    Label {
        key: "settings.hotkeys.session_toggle",
        es: "Iniciar o capturar en sesión",
        en: "Start or capture in session",
    },
    Label {
        key: "settings.section.captures",
        es: "Atajos de teclado",
        en: "Keyboard shortcuts",
    },
    Label {
        key: "settings.section.files",
        es: "Archivos e historial",
        en: "Files and history",
    },
    Label {
        key: "settings.section.general",
        es: "General",
        en: "General",
    },
    Label {
        key: "settings.title",
        es: "Configuración",
        en: "Settings",
    },
    Label {
        key: "theme.dark",
        es: "Oscuro",
        en: "Dark",
    },
    Label {
        key: "theme.label",
        es: "Tema",
        en: "Theme",
    },
    Label {
        key: "theme.light",
        es: "Claro",
        en: "Light",
    },
    Label {
        key: "theme.system",
        es: "Sistema",
        en: "System",
    },
    Label {
        key: "toast.capture.help",
        es: "Clic derecho para seleccionar · Doble clic para abrir · Arrastra para exportar",
        en: "Right-click to select · Double-click to open · Drag to export",
    },
    Label {
        key: "toast.capture.label",
        es: "Captura {name}: doble clic para abrir, arrastrar para exportar",
        en: "Capture {name}: double-click to open, drag to export",
    },
    Label {
        key: "toast.copied",
        es: "Copiado",
        en: "Copied",
    },
    Label {
        key: "toast.copy",
        es: "Copiar",
        en: "Copy",
    },
    Label {
        key: "toast.open",
        es: "Abrir",
        en: "Open",
    },
    Label {
        key: "toast.path",
        es: "Copiar ruta",
        en: "Copy path",
    },
    Label {
        key: "toast.path_copied",
        es: "Ruta copiada",
        en: "Path copied",
    },
    Label {
        key: "toast.paths_copied",
        es: "Rutas copiadas",
        en: "Paths copied",
    },
    Label {
        key: "toast.remove",
        es: "Quitar del lote",
        en: "Remove from batch",
    },
    Label {
        key: "toast.select",
        es: "Seleccionar captura",
        en: "Select capture",
    },
    Label {
        key: "toast.session_finished",
        es: "Sesión finalizada",
        en: "Session finished",
    },
    Label {
        key: "toast.session_started",
        es: "Sesión iniciada",
        en: "Session started",
    },
    Label {
        key: "toast.show_in_folder",
        es: "Mostrar en carpeta",
        en: "Show in folder",
    },
];

/// Entrada del catálogo para `key`, si existe. Pura; no asigna.
pub fn label(key: &str) -> Option<&'static Label> {
    LABELS
        .binary_search_by(|label| label.key.cmp(key))
        .ok()
        .map(|index| &LABELS[index])
}

/// Traduce `key` al idioma `lang`; si la clave no existe, devuelve `key`.
///
/// Nunca entra en pánico ni asigna memoria. Las claves son literales para que
/// el fallback sea `&'static str` sin filtrar.
pub fn tr(lang: Language, key: &'static str) -> &'static str {
    match label(key) {
        Some(label) => label.text(lang),
        None => key,
    }
}

/// Como [`tr`], pero distingue clave ausente (`None`) de texto traducido.
pub fn try_tr(lang: Language, key: &str) -> Option<&'static str> {
    label(key).map(|label| label.text(lang))
}

/// `true` si la clave está en el catálogo. No depende del idioma.
pub fn has_key(key: &str) -> bool {
    label(key).is_some()
}

/// Claves del catálogo en orden. Útil para auditorías y tests; no incluye
/// textos.
pub fn keys() -> impl Iterator<Item = &'static str> {
    LABELS.iter().map(|label| label.key)
}

/// Traduce y sustituye marcadores `{nombre}` con `args`.
///
/// Los marcadores sin argumento se conservan literalmente; una llave sin cerrar
/// se copia tal cual y no provoca pánico ni bucle. La sustitución es textual y
/// no interpreta el valor: los argumentos vienen de datos no confiables (rutas,
/// mensajes del sistema), así que no se reinyectan como marcadores.
pub fn trf(lang: Language, key: &'static str, args: &[(&str, &str)]) -> String {
    let template = tr(lang, key);
    let mut output = String::with_capacity(template.len() + 16 * args.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        output.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            // Llave sin cerrar: se copia el resto tal cual y se termina.
            output.push('{');
            output.push_str(after);
            return output;
        };
        let name = &after[..end];
        match args.iter().find(|(argument, _)| *argument == name) {
            Some((_, value)) => output.push_str(value),
            None => {
                output.push('{');
                output.push_str(name);
                output.push('}');
            }
        }
        rest = &after[end + 1..];
    }
    output.push_str(rest);
    output
}

/// Contador del indicador de sesión con singular/plural por idioma.
///
/// `0` y `2` usan plural; solo `1` usa singular. El número se inserta como
/// texto decimal sin separadores de miles ni localización adicional.
pub fn capture_count(lang: Language, count: u32) -> String {
    let key = if count == 1 {
        "session.count.singular"
    } else {
        "session.count.plural"
    };
    let number = count.to_string();
    trf(lang, key, &[("n", number.as_str())])
}

/// Nombre del tema para el selector de apariencia.
pub fn theme_label(lang: Language, theme: Theme) -> &'static str {
    tr(
        lang,
        match theme {
            Theme::System => "theme.system",
            Theme::Light => "theme.light",
            Theme::Dark => "theme.dark",
        },
    )
}

/// Nombre del idioma `target` tal como se muestra en el selector.
pub fn language_label(lang: Language, target: Language) -> &'static str {
    tr(
        lang,
        match target {
            Language::Es => "language.es",
            Language::En => "language.en",
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Extrae los nombres de marcadores `{nombre}` de una plantilla.
    fn placeholders(template: &str) -> Vec<&str> {
        let mut names = Vec::new();
        let mut rest = template;
        while let Some(start) = rest.find('{') {
            let after = &rest[start + 1..];
            let Some(end) = after.find('}') else {
                break;
            };
            names.push(&after[..end]);
            rest = &after[end + 1..];
        }
        names.sort_unstable();
        names
    }

    #[test]
    fn catalog_is_sorted_unique_static_and_non_empty() {
        assert!(LABELS.len() >= 40, "catálogo incompleto: {}", LABELS.len());
        let mut previous: Option<&str> = None;
        for label in LABELS {
            assert!(!label.key.is_empty(), "clave vacía");
            assert!(
                label.key.bytes().all(|byte| byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'.' | b'_')),
                "clave fuera de convención: {:?}",
                label.key
            );
            if let Some(previous) = previous {
                assert!(
                    previous < label.key,
                    "orden roto: {previous:?} no es menor que {:?}",
                    label.key
                );
            }
            assert!(!label.es.trim().is_empty(), "ES vacío en {:?}", label.key);
            assert!(!label.en.trim().is_empty(), "EN vacío en {:?}", label.key);
            previous = Some(label.key);
        }
    }

    #[test]
    fn every_label_has_identical_placeholders_in_both_languages() {
        for label in LABELS {
            assert_eq!(
                placeholders(label.es),
                placeholders(label.en),
                "marcadores distintos en {:?}",
                label.key
            );
        }
    }

    #[test]
    fn lookup_finds_every_key_and_misses_are_none() {
        for label in LABELS {
            assert_eq!(try_tr(Language::Es, label.key), Some(label.es));
            assert_eq!(try_tr(Language::En, label.key), Some(label.en));
            assert!(has_key(label.key));
        }
        assert_eq!(try_tr(Language::Es, "no.existe"), None);
        assert!(!has_key("no.existe"));
        assert_eq!(keys().count(), LABELS.len());
    }

    #[test]
    fn missing_key_falls_back_to_the_key_without_panic() {
        assert_eq!(tr(Language::Es, "action.missing"), "action.missing");
        assert_eq!(tr(Language::En, ""), "");
        assert_eq!(tr(Language::En, "con espacios y ñ"), "con espacios y ñ");
    }

    #[test]
    fn required_ui_strings_resolve_in_both_languages() {
        // Título y acciones del panel.
        assert_eq!(tr(Language::Es, "app.title"), "Capturador");
        assert_eq!(tr(Language::Es, "action.recopy"), "Recopiar");
        assert_eq!(tr(Language::En, "action.recopy"), "Recopy");
        assert_eq!(tr(Language::Es, "action.save"), "Guardar");
        assert_eq!(tr(Language::Es, "action.clear_batch"), "Limpiar lote");
        assert_eq!(
            tr(Language::Es, "action.finish_session"),
            "Finalizar sesión"
        );
        assert_eq!(tr(Language::Es, "action.gallery"), "Galería");
        assert_eq!(tr(Language::Es, "action.copy_paths"), "Copiar rutas");
        assert_eq!(
            tr(Language::Es, "action.open_keyboard_settings"),
            "Abrir Configuración de teclado"
        );
        assert_eq!(
            tr(Language::En, "action.open_keyboard_settings"),
            "Open keyboard settings"
        );

        // Indicador de sesión.
        assert_eq!(
            tr(Language::Es, "session.active"),
            "Sesión de capturas activa"
        );
        assert_eq!(tr(Language::En, "session.active"), "Capture session active");
        assert_eq!(tr(Language::En, "action.finish_session"), "End session");
        assert_eq!(
            trf(
                Language::Es,
                "session.finish_help",
                &[("shortcut", "Ctrl+Mayús+Impr Pant")]
            ),
            "Finalizar sesión (Ctrl+Mayús+Impr Pant)"
        );
        assert_eq!(
            trf(
                Language::En,
                "session.finish_help",
                &[("shortcut", "Ctrl+Shift+Print Screen")]
            ),
            "End session (Ctrl+Shift+Print Screen)"
        );

        // Modos de captura.
        assert_eq!(tr(Language::Es, "mode.region"), "Región");
        assert_eq!(tr(Language::En, "mode.region"), "Region");
        assert_eq!(tr(Language::Es, "mode.window"), "Ventana");
        assert_eq!(tr(Language::Es, "mode.monitor"), "Monitor");
        assert_eq!(tr(Language::Es, "mode.primary"), "Principal");
        assert_eq!(tr(Language::Es, "mode.desktop"), "Escritorio");
        assert_eq!(tr(Language::En, "mode.desktop"), "Desktop");

        // Secciones del panel de configuración.
        assert_eq!(tr(Language::Es, "settings.title"), "Configuración");
        assert_eq!(tr(Language::Es, "settings.section.general"), "General");
        assert_eq!(
            tr(Language::Es, "settings.section.captures"),
            "Atajos de teclado"
        );
        assert_eq!(
            tr(Language::En, "settings.section.captures"),
            "Keyboard shortcuts"
        );
        assert_eq!(
            tr(Language::Es, "settings.section.files"),
            "Archivos e historial"
        );

        // Tema e idioma.
        assert_eq!(tr(Language::Es, "theme.label"), "Tema");
        assert_eq!(tr(Language::Es, "theme.dark"), "Oscuro");
        assert_eq!(tr(Language::Es, "theme.light"), "Claro");
        assert_eq!(tr(Language::Es, "theme.system"), "Sistema");
        assert_eq!(tr(Language::En, "theme.system"), "System");
        assert_eq!(tr(Language::Es, "language.label"), "Idioma");
        assert_eq!(tr(Language::Es, "language.es"), "Español");
        assert_eq!(tr(Language::En, "language.en"), "English");
        assert_eq!(tr(Language::En, "language.es"), "Spanish");

        // Aviso: la miniatura es interactiva (abrir/arrastrar) en ambos idiomas.
        assert_eq!(
            tr(Language::Es, "toast.capture.help"),
            "Clic derecho para seleccionar · Doble clic para abrir · Arrastra para exportar"
        );
        assert_eq!(
            tr(Language::En, "toast.capture.help"),
            "Right-click to select · Double-click to open · Drag to export"
        );
        assert_eq!(
            trf(
                Language::Es,
                "toast.capture.label",
                &[("name", "muestra-1.png")]
            ),
            "Captura muestra-1.png: doble clic para abrir, arrastrar para exportar"
        );
        assert_eq!(
            trf(
                Language::En,
                "toast.capture.label",
                &[("name", "muestra-1.png")]
            ),
            "Capture muestra-1.png: double-click to open, drag to export"
        );
        assert_eq!(tr(Language::Es, "toast.copied"), "Copiado");
        assert_eq!(tr(Language::En, "toast.copied"), "Copied");
        assert_eq!(tr(Language::Es, "toast.path_copied"), "Ruta copiada");
        assert_eq!(tr(Language::En, "toast.path_copied"), "Path copied");
        assert_eq!(tr(Language::Es, "toast.paths_copied"), "Rutas copiadas");
        assert_eq!(tr(Language::En, "toast.paths_copied"), "Paths copied");
        assert_eq!(
            tr(Language::Es, "message.open_missing"),
            "No se pudo abrir la captura: el archivo ya no existe."
        );
        assert_eq!(
            trf(
                Language::En,
                "message.open_failed",
                &[("error", "denegado")]
            ),
            "Could not open the capture: denegado"
        );
        assert_eq!(
            tr(Language::Es, "toast.show_in_folder"),
            "Mostrar en carpeta"
        );
        assert_eq!(tr(Language::En, "toast.show_in_folder"), "Show in folder");
        assert_eq!(
            tr(Language::Es, "message.show_in_folder_missing"),
            "No se pudo mostrar la captura en su carpeta: el archivo ya no existe."
        );
        assert_eq!(
            trf(
                Language::En,
                "message.show_in_folder_failed",
                &[("error", "denegado")]
            ),
            "Could not show the capture in its folder: denegado"
        );
    }

    #[test]
    fn panel_printscreen_and_thumb_strings_resolve() {
        // Banda de Impr Pant.
        assert_eq!(
            tr(Language::Es, "panel.printscreen.fix"),
            "Arreglar Impr Pant"
        );
        assert_eq!(
            tr(Language::En, "panel.printscreen.fix"),
            "Fix Print Screen"
        );
        assert_eq!(
            tr(Language::Es, "panel.printscreen.fix_help"),
            "Pide confirmación y cambia solo tu ajuste de Impr Pant; para deshacerlo, usa Configuración de Windows."
        );
        assert_eq!(
            tr(Language::En, "panel.printscreen.fix_help"),
            "Asks for confirmation and changes only your Print Screen setting; to undo it, use Windows Settings."
        );
        assert_eq!(tr(Language::Es, "panel.printscreen.why"), "Por qué");
        assert_eq!(tr(Language::En, "panel.printscreen.why"), "Why");
        assert_eq!(
            tr(Language::Es, "panel.printscreen.policy"),
            "Windows lo retiene por una política del equipo."
        );
        assert_eq!(
            tr(Language::En, "panel.printscreen.policy"),
            "Windows keeps it because of a machine policy."
        );

        // Miniaturas y contador de desbordamiento, con sus marcadores.
        assert_eq!(
            trf(Language::Es, "panel.thumb.open", &[("name", "captura 3")]),
            "Abrir captura 3"
        );
        assert_eq!(
            trf(Language::En, "panel.thumb.open", &[("name", "capture 3")]),
            "Open capture 3"
        );
        assert_eq!(
            trf(
                Language::Es,
                "panel.thumb.open_selected",
                &[("name", "captura 3")]
            ),
            "Abrir captura 3 (seleccionada)"
        );
        assert_eq!(
            trf(
                Language::En,
                "panel.thumb.open_selected",
                &[("name", "capture 3")]
            ),
            "Open capture 3 (selected)"
        );
        assert_eq!(
            trf(Language::Es, "panel.more", &[("n", "4")]),
            "4 capturas más"
        );
        assert_eq!(
            trf(Language::En, "panel.more", &[("n", "4")]),
            "4 more captures"
        );
    }

    #[test]
    fn panel_and_gallery_tooltips_are_translated() {
        for key in [
            "panel.clear_help",
            "panel.combine_help",
            "panel.drag_help",
            "panel.layout.grid_help",
            "panel.layout.horizontal_help",
            "panel.layout.vertical_help",
            "panel.mode.desktop_help",
            "panel.mode.monitor_help",
            "panel.mode.primary_help",
            "panel.mode.region_help",
            "panel.mode.window_help",
            "panel.modes_help",
            "panel.pin_help",
            "panel.save_help",
            "panel.session_finish_help",
            "panel.session_start_help",
            "gallery.check.deselect",
            "gallery.check.select",
            "gallery.close",
            "gallery.close_help",
            "gallery.drag.help",
            "gallery.drag.label",
            "gallery.hint",
            "gallery.thumb.label",
            "gallery.toolbar.clear_selection",
            "gallery.toolbar.close",
            "gallery.toolbar.copy",
            "gallery.toolbar.copy_paths",
            "gallery.toolbar.move_after",
            "gallery.toolbar.move_before",
            "gallery.toolbar.open",
            "gallery.toolbar.pin",
            "gallery.toolbar.remove",
            "gallery.toolbar.save",
            "gallery.toolbar.select_all",
            "gallery.toolbar.show_in_folder",
        ] {
            let es = tr(Language::Es, key);
            let en = tr(Language::En, key);
            assert_ne!(es, key, "{key} no está en el catálogo");
            assert_ne!(en, key, "{key} no está en el catálogo");
            assert_ne!(es, en, "{key} sin traducir");
        }
    }

    #[test]
    fn placeholders_are_replaced_left_to_right_and_unknown_kept() {
        assert_eq!(
            trf(
                Language::Es,
                "error.capture_failed",
                &[("detail", "denegado")]
            ),
            "No se pudo capturar: denegado"
        );
        assert_eq!(
            trf(Language::En, "error.capture_failed", &[]),
            "Could not capture: {detail}"
        );
        assert_eq!(
            trf(Language::Es, "error.unknown", &[("otro", "x")]),
            "Error inesperado: {detail}"
        );
        // Los argumentos no se reinterpretan como marcadores.
        assert_eq!(
            trf(
                Language::En,
                "error.save",
                &[("detail", "C:\\{detail}\\x.png")]
            ),
            "Could not complete the save: C:\\{detail}\\x.png"
        );
        // Clave ausente: fallback con marcadores resueltos igualmente.
        assert_eq!(
            trf(Language::Es, "no.existe", &[("detail", "v")]),
            "no.existe"
        );
    }

    #[test]
    fn unclosed_brace_is_copied_without_panic() {
        // La plantilla no existe en el catálogo, así que es la clave misma.
        assert_eq!(trf(Language::Es, "x {detail", &[]), "x {detail");
        assert_eq!(trf(Language::Es, "{}", &[("", "v")]), "v");
    }

    #[test]
    fn capture_count_uses_singular_only_for_one() {
        assert_eq!(capture_count(Language::Es, 0), "0 capturas");
        assert_eq!(capture_count(Language::Es, 1), "1 captura");
        assert_eq!(capture_count(Language::Es, 2), "2 capturas");
        assert_eq!(capture_count(Language::En, 1), "1 capture");
        assert_eq!(capture_count(Language::En, 7), "7 captures");
        assert_eq!(capture_count(Language::En, u32::MAX), "4294967295 captures");
    }

    #[test]
    fn theme_and_language_labels_follow_preferences_codes() {
        for theme in Theme::ALL {
            for lang in Language::ALL {
                let text = theme_label(lang, theme);
                assert!(!text.is_empty());
                assert!(
                    text != theme.as_str(),
                    "el selector debe mostrar un nombre, no el código {:?}",
                    theme.as_str()
                );
            }
        }
        assert_eq!(theme_label(Language::Es, Theme::Dark), "Oscuro");
        assert_eq!(theme_label(Language::En, Theme::Dark), "Dark");
        assert_eq!(theme_label(Language::Es, Theme::System), "Sistema");
        assert_eq!(language_label(Language::Es, Language::En), "Inglés");
        assert_eq!(language_label(Language::En, Language::En), "English");
        assert_eq!(language_label(Language::Es, Language::Es), "Español");
    }

    #[test]
    fn catalog_is_send_sync_and_needs_no_global_state() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Label>();
        assert_send_sync::<&'static [Label]>();

        // Uso concurrente real: solo lectura del catálogo constante.
        let handles: Vec<_> = (0..4)
            .map(|index| {
                std::thread::spawn(move || {
                    let lang = if index % 2 == 0 {
                        Language::Es
                    } else {
                        Language::En
                    };
                    let mut total = 0usize;
                    for _ in 0..100 {
                        for label in LABELS {
                            total += label.text(lang).len();
                        }
                    }
                    total
                })
            })
            .collect();
        for handle in handles {
            assert!(handle.join().unwrap() > 0);
        }
    }

    #[test]
    fn error_strings_keep_their_placeholders_in_both_languages() {
        for key in [
            "error.capture_failed",
            "error.clipboard",
            "error.clipboard_paths",
            "error.dialog_unavailable",
            "error.hotkey_conflict",
            "error.hotkey_register",
            "error.preferences_load",
            "error.preferences_save",
            "error.unknown",
        ] {
            for lang in Language::ALL {
                assert!(
                    tr(lang, key).contains("{detail}"),
                    "{key} sin marcador en {lang:?}"
                );
            }
        }
        for key in [
            "error.preferences_corrupt",
            "error.preferences_version",
            "error.title",
        ] {
            for lang in Language::ALL {
                assert!(
                    !tr(lang, key).contains('{'),
                    "{key} no debe llevar marcadores"
                );
            }
        }
    }

    #[test]
    fn retired_autosave_and_append_strings_do_not_come_back() {
        const RETIRED: &[&str] = &["autosave", "autoguardado", "append", "añade"];
        for label in LABELS {
            for token in RETIRED {
                assert!(
                    !label.key.to_lowercase().contains(token),
                    "clave retirada {token}: {:?}",
                    label.key
                );
                assert!(
                    !label.es.to_lowercase().contains(token)
                        && !label.en.to_lowercase().contains(token),
                    "{} menciona {token}",
                    label.key
                );
            }
        }
    }
}
