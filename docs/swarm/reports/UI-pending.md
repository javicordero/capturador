# UI-pending (Fase 5 y pendientes del tablero)

## Alcance y archivos

- Escritos: `src/ui.rs`, `src/view.rs` y este informe.
- Leídos sin modificar: `settings.rs`, `preferences.rs`, `platform.rs`, `autosave.rs`,
  `history.rs`, `history_runtime.rs`, `naming.rs`, `batch.rs`, `main.rs`, `docs/plan.md`,
  `docs/swarm-status.md`.
- No se tocaron ajustes de Windows, historial real ni destinos no consentidos.

## Implementado

### 1. Re-registro de atajos al cambiarlos en Ajustes

- Los atajos ya no salen de constantes: `State::hotkey_specs()` lee
  `preferences.hotkeys` y `retry_shortcuts()` registra esos valores.
- `parse_hotkey()` acepta tanto los códigos canónicos del grabador
  (`printscreen`, `ctrl+shift+printscreen`) como las etiquetas españolas por
  defecto (`Impr Pant`, `Ctrl+Impr Pant`, `Ctrl+Mayús+Impr Pant`), traduciendo
  solo nombres conocidos. Lo persistido no se reescribe.
- Registro vivo en `Arc<Mutex<[Option<ShortcutId>; 3]>>` compartido por el panel
  y el callback de Ajustes.
- `SetHotkey` y `ResetDefaults` pasan por `reregister_hotkeys()`: valida todos
  los chords antes de tocar nada, da de baja los anteriores, registra los
  nuevos y, si uno falla (conflicto, chord inválido…), libera los nuevos y
  vuelve a registrar los confirmados. Si tampoco puede restaurar, lo dice.
- En fallo, las preferencias compartidas vuelven a la copia anterior, no se
  guarda el archivo y el panel de Ajustes recibe `reject` (revierte su copia
  optimista). En éxito se guarda y se hace `sync`.
- El HUD y el panel usan `preferences.hotkeys.session_toggle` como etiqueta.

### 2. Autoguardado en la UI

- Botones en el panel principal: «Elegir carpeta de autoguardado» y
  «Desactivar autoguardado», con estado visible.
- La carpeta se elige con `Tx::open_folder`; se activa solo si
  `autosave::Destination::new(dir, naming::DEFAULT_TEMPLATE)` la acepta
  (absoluta, existente, fuera de `Capturador\Clipboard`). Cancelar no cambia
  nada y nunca hay destino implícito.
- Cada captura completada se copia al destino elegido con `Destination::save`;
  el resultado se muestra aparte del mensaje del portapapeles.

### 3. Tema del indicador

- `Hud` lleva `theme: Theme` y `view::hud` resuelve con
  `settings::theme_is_dark(s.theme, cx.system_dark())`, igual que el panel.
- `sync_hud()` copia tema y etiqueta de atajo al abrir/actualizar la sesión; un
  cambio de tema en Ajustes también actualiza el HUD.

### 4. Vista y limpieza del historial

- Sección «Historial local» en el panel: listar (máximo 12 filas visibles),
  seleccionar/deseleccionar por id, seleccionar todo, quitar selección.
- «Vista previa de borrado» usa `HistoryService::preview_delete` y muestra
  número de candidatas y bytes; no borra nada.
- «Confirmar borrado» consume esa vista previa de un solo uso con
  `execute_cleanup(preview, ConfirmExplicitDeletion::explicit())` y refresca la
  lista. Solo se borran copias gestionadas candidatas del plan; la API protege
  leases y archivos ajenos.
- Las operaciones de disco corren en hilos trabajadores; la UI solo recibe el
  resultado.

## Verificación real

- `cargo check --locked`: OK.
- `cargo check --locked --features ocr`: OK.
- `cargo test --locked`: 280 pasan, 1 falla.
  - Fallo ajeno a estos archivos: `capture::tests::drawn_selection_matches_the_rectangle_captured_on_release`
    (`src/capture.rs:2552`, `left: RectI {5,3,6,5}` vs `right: RectI {0,0,5,3}`).
    `capture.rs` lo está editando otro worker; no lo modifiqué.
- `cargo test --locked ui::`: 9/9 OK.
- `cargo test --locked view::`: 2/2 OK.
- Pruebas nuevas: traducción de atajos españoles a canónicos, specs según
  preferencias, tema por defecto del HUD, autoguardado solo con destino válido
  (carpeta temporal), selección del historial por id, y el test de re-registro
  adaptado (solo reintenta los rechazados).

## Bloqueos y decisiones pendientes

No hay bloqueo de API para lo implementado: `ShortcutId`,
`register_shortcut`/`unregister_shortcut`, `autosave::Destination`,
`HistoryService::{list_newest_first, preview_delete, execute_cleanup}` y
`ConfirmExplicitDeletion::explicit()` existen y se usaron.

Sí hay un límite de propiedad: la ventana de Ajustes es `src/settings.rs`, que
no puedo editar. Por eso los controles de autoguardado e historial están en el
panel principal, no dentro de la ventana de Ajustes. Para moverlos allí hace
falta una de estas dos decisiones del hub:

1. Autorizar edición de `src/settings.rs` y añadir filas/acciones.
2. Añadir al contrato de `settings.rs` algo equivalente a:

```rust
pub enum SettingsAction {
    // ...
    SetAutosaveDestination(Option<std::path::PathBuf>),
    SetAutosaveEnabled(bool),
    RefreshHistory,
    PreviewHistoryDelete(Vec<u64>),
    ConfirmHistoryCleanup,
}
```

El anfitrión (`ui.rs`) ya tiene los métodos que esas acciones necesitarían.

## Pendiente manual (no comprobable aquí)

- Registrar un atajo real, provocar conflicto con otra aplicación y comprobar
  que se revierte y que el panel/HUD muestran el valor confirmado.
- Elegir una carpeta real de autoguardado, capturar y verificar el PNG copiado.
- Vista previa y borrado sobre un historial real de prueba (nunca el del
  usuario) y comprobar que un archivo ajeno o activo no se borra.
- Tema claro/oscuro/sistema del HUD con ventanas reales, DPI y foco.
