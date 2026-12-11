# CAP-3 — Selector de carpeta de autoguardado

Fecha: 2026-12-09 · Estado: completado; repo verde (661 tests, 0 fallos).

## Causa raíz (literal)

El botón abría el diálogo nativo desde la ventana de Ajustes, que vive en un
panel oculto/no activable. Con el panel oculto el diálogo no puede abrirse y
`rune` devuelve exactamente:

    cannot open a file dialog while the window is hidden

Comprobado con diálogo propio (`#32770`, «Elegir carpeta de autoguardado»):
solo aparece en primer plano con el panel visible; oculto, error. Por eso la
fila «Sin carpeta» no hacía nada visible.

## Diseño

- Selector propio dentro de la ventana de Ajustes; no se usa ningún diálogo
  del sistema para esta fila.
- `src/folder_picker.rs`: máquina de estados pura (abrir/cerrar, ruta actual,
  subcarpetas ordenadas, unidades, error/aviso, subir, raíz, elegir). Sin Rune
  ni ventanas; 5 tests headless. Raíces vía `GetLogicalDrives`; inicio en la
  carpeta configurada, si no USERPROFILE → cwd → primera raíz. La navegación
  nunca es destino hasta pulsar «Elegir esta carpeta».
- `settings.rs`: `ChooseAutosaveFolder` deja de ser acción de runtime y abre
  el selector sin emitir; `SetAutosaveDestination` pasa a acción normal
  (actualiza la copia de trabajo); Esc cancela en `window_key`; cambiar de
  sección cierra el selector.
- `settings_view.rs`: overlay modal con scrim, título, ruta completa con
  tooltip, Subir, chips de unidad, lista desplazable con estados vacío/error,
  Cancelar y Elegir esta carpeta. La fila muestra la **ruta completa** (no el
  basename) y su tooltip la repite; el detalle de ayuda se ancla a la columna
  de etiqueta, no a la fila, para que no tape el valor vecino (test de
  geometría).
- `ui.rs`: se elimina `choose_autosave_folder` y su rama nativa. El host
  valida con `autosave::Destination::new` (absoluta, existente, plantilla del
  usuario, fuera del almacén), escribe `prefs.autosave_folder` en la copia
  compartida y en `preferences.json`, reconstruye `State.autosave` al
  elegir/quitar/ResetDefaults/revertir y al arrancar. Quitar la carpeta
  desactiva el autoguardado y no borra archivos.
- `preferences.rs`: `autosave_folder: Option<PathBuf>` como texto o `null`,
  versión 1 sin cambios; rutas relativas/vacías se descartan al cargar.
- `settings_texts.rs`: el detalle de la fila describe el selector propio; las
  5 claves nuevas del selector ya estaban catalogadas.
- `docs/ajustes.md`: 3 frases sobre selector propio y persistencia.

## Archivos

`src/folder_picker.rs` (nuevo), `src/settings.rs`, `src/settings_view.rs`,
`src/settings_texts.rs`, `src/preferences.rs`, `src/ui.rs`, `src/view.rs`,
`src/main.rs`, `Cargo.toml`, `docs/ajustes.md`.

## Pruebas

- `cargo test --locked`: **661 passed, 0 failed, 3 ignored** (base 648; +13).
- `cargo test --locked --features ocr`: **698 passed, 0 failed, 4 ignored**
  (base 685; +13).
- `cargo check --locked` y `--features ocr`: 0 errores.
- Nuevas: navegar/subir/raíz, elegir emite y persiste, cancelar no cambia,
  quitar limpia, prefs antiguas sin campo, ida y vuelta, activación con
  plantilla del usuario, fila ES/EN («Sin carpeta»/«No folder») y tooltip
  anclado a la etiqueta con ruta completa.

## Capturas reales (`docs/capturas/real/`, 1424×1184)

- `ajustes-carpeta-oscuro.png` (126 481 B)
- `ajustes-carpeta-claro.png` (136 737 B)
- `ajustes-selector-oscuro.png` (100 654 B)
- `ajustes-selector-claro.png` (107 812 B)

Perfil aislado `%TEMP%\opencode\cap-03b\LocalAppData`; un proceso por escena,
cerrado por PID; sin clics inyectados (escenas por variable de demo, retirada
del código tras capturar). Persistencia medida sobre `preferences.json` con
`autosave_folder: null` antes de abrir el selector y elegir:

- SHA-256 antes: `4D6EB225ACADDE88B0C4F9BC03F2461654701153A9A3D535A32C84C4078E29D6`
- SHA-256 después: `D36BEFB6E12692A8EEE30BFEC495130668F13EB93EC85E31CA6B694E39575F09`

El archivo resultante contiene `"autosave_folder": "C:\\Users\\Usuario"`, la
carpeta que el selector mostró y se confirmó.

## Riesgos y pendientes

- El selector no crea carpetas ni acepta rutas UNC escritas a mano; navega
  unidades locales y subcarpetas.
- `GetLogicalDrives` exige `unsafe`; la excepción queda acotada al módulo
  `folder_picker` (`#[allow(unsafe_code)]`), no al crate.
- Las capturas usan la ruta de demo para abrir el selector; el código de UI y
  host es el mismo que usa el botón real. El clic real sobre la fila no se
  automatizó (sin inyección de entrada).
- Nada pendiente para cerrar CAP-3.
