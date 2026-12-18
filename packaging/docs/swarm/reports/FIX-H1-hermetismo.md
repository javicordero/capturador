# FIX-H1 · Hermetismo de fixtures de capturas y de la prueba de registro

- **Fecha:** 2026-12-09
- **Alcance:** FULL-28 H1 (`screenshots::sample_batch`/`sample_capture`) y H2
  (`startup::tests::manual_registry_roundtrip`).
- **Archivos a cargo (únicos):** `src/screenshots.rs`, `src/startup.rs`.
- **Sin release ni instalador.**

## `src/screenshots.rs`

### Qué cambia

- `sample_capture` y `sample_batch` ya **no usan `Store::new()`**: no resuelven
  `%LOCALAPPDATA%\Capturador\Clipboard` ni crean directorios en el perfil real.
- Cada llamada crea un directorio único bajo
  `%TEMP%\opencode\capturador-screenshots\<nanos>-<pid>-<serial>`
  (`fresh_capture_directory`) y escribe allí los PNG con `sample_png`.
- Los `Capture` se construyen con id global único (`AtomicU64`, único en todo el
  proceso), `created = SystemTime::now()` y dimensiones 640×400: dos llamadas de
  la misma prueba no colisionan por id ni por ruta.
- `sample_batch` conserva su firma (`Vec<Capture>`, usada por `panel_view`,
  `gallery` y las escenas de `ui`) pero ya **no devuelve vacío en silencio**:
  `try_sample_batch` propaga el error y `sample_batch` falla con
  `panic!("No se pudo preparar el lote sintético de capturas: …")`.
  `sample_capture` sigue devolviendo `Result` y propaga el error.
- Comentarios corregidos para que digan la verdad: la garantía es que no se toca
  el almacén de la app (`%LOCALAPPDATA%\Capturador`) ni el portapapeles del
  usuario. Se aclara que `%TEMP%` puede estar él mismo bajo `%LOCALAPPDATA%`
  (`\Temp`), así que la afirmación no es sobre todo `%LOCALAPPDATA%`.
- Dos pruebas unitarias nuevas:
  - `synthetic_captures_live_in_temp_and_never_in_the_user_profile`: lote de 2
    completo, PNGs existentes, rutas bajo `%TEMP%`, fuera de
    `%LOCALAPPDATA%\Capturador`, rutas e ids distintos.
  - `sample_capture_propagates_a_complete_capture`: la captura individual
    devuelve dimensiones 640×400 y un PNG existente bajo `%TEMP%`.

### Qué no cambia

- `sample_png` y `fixture_directory` siguen igual (ya usaban `%TEMP%`).
- Los consumidores no cambian de firma: reciben capturas válidas con miniatura
  decodificable.

## `src/startup.rs`

### Decisión

Se mantiene la prueba manual **contra la clave real** `HKCU\...\Run\Capturador`
con una guarda RAII, en vez de crear una clave temporal propia: el acceso Win32
de producción está fijado a `RUN_KEY`/`VALUE_NAME`, y parametrizarlo obligaría a
cambiar el registro de producción, fuera del alcance de este arreglo y del
archivo asignado. Queda documentado en el doc de la propia prueba.

### Qué cambia

- `RunValueGuard` captura el valor previo al empezar y lo restaura en `Drop`
  (también si una aserción entra en pánico o si `set_enabled` devuelve error).
  `restore()` se llama además explícitamente al final para poder afirmar que la
  restauración funcionó; el `Drop` solo reintenta lo pendiente y registra el
  error sin entrar en pánico.
- Sin `CAPTURADOR_ALLOW_REGISTRY_TEST` la prueba ya **no hace `return` en
  verde**: falla con instrucciones. Con `#[ignore]` sigue sin ejecutarse en la
  suite normal.
- Si el proceso se mata a mitad (`kill`), la guarda RAII no puede actuar; el doc
  lo advierte y pide revisar/borrar el valor a mano.
- Ningún código de producción de `startup.rs` cambia.

## Verificación (ejecutada en esta sesión)

| Comando | Resultado |
|---|---|
| `cargo check --locked --tests` | **OK, exit 0, 0 errores**; 37 avisos `dead_code` preexistentes |
| `cargo test --locked screenshots` | **2 passed, 0 failed, 0 ignored** (808 filtradas) |
| `cargo test --locked startup` | **13 passed, 0 failed, 1 ignored** (796 filtradas; el filtro también alcanza pruebas de `printscreen`/`ui` con «startup» en el nombre) |
| `cargo test --locked startup::tests::manual_registry_roundtrip -- --ignored --exact` sin variable | **FAILED esperado, exit 101**: «prueba manual: define CAPTURADOR_ALLOW_REGISTRY_TEST=1…»; el registro quedó igual (consulta `reg query` antes = después) |

La prueba manual **no se ejecutó con `CAPTURADOR_ALLOW_REGISTRY_TEST=1`**: la
regla de aislamiento del enjambre prohíbe tocar el registro real durante las
pruebas. La guarda RAII queda verificada por compilación y revisión de código,
no por una ejecución real en esta sesión.

### Medición de hermetismo

Con el perfil real existente, alrededor de una ejecución de
`cargo test --locked screenshots`:

- `%LOCALAPPDATA%\Capturador\Clipboard`: **2843 subdirectorios antes y 2843
  después**; diferencia exacta de conjuntos: **0**.
- `%TEMP%\opencode\capturador-screenshots`: **11 → 13 directorios** (+2: uno por
  cada llamada a `sample_batch`/`sample_capture` de las pruebas).

## Limitaciones y seguimiento

- Los directorios de fixture bajo `%TEMP%\opencode` no se borran automáticamente
  (la limpieza de temporales es H8 de FULL-28, no H1). Nunca viven en el perfil.
- `src/ui.rs:5550` (`store_with_two`) sigue usando `Store::new()` directamente;
  está fuera de los archivos asignados y necesita su propio arreglo
  (LOCALAPPDATA aislado o `Store::for_tests`).
- En esta máquina existe ya un valor `Run\Capturador` que apunta a
  `target\debug\capturador.exe`; es previo a esta sesión y **no se modificó ni se
  borró**. Si algún día se ejecuta la prueba manual con la variable activa, la
  guarda restaurará ese valor tal cual; si el proceso se mata a mitad, habrá que
  revisarlo a mano.
