# FULL-28 · Calidad de la suite de pruebas

- **Tarea:** FULL-28, subagente de revisión de solo lectura.
- **Alcance:** pruebas de `src/` (módulos `#[cfg(test)]`), la documentación de la
  suite en `docs/` y `packaging/` (este último no contiene pruebas).
- **Reglas cumplidas:** solo lectura; no se ejecutó `cargo`, ni la app, ni
  pruebas; no se tocó el registro real, preferencias reales ni el portapapeles.
  Este informe es el único archivo escrito.
- **Aviso:** «Comprobado» significa comprobado **por lectura de código**, no en
  vivo. Nada de lo que sigue se ejecutó (ver Límites).

## Resumen

La suite es amplia y, en su mayoría, está bien diseñada: 36 de los 39 archivos
de `src/` contienen pruebas; el recuento estático en este árbol da **801
atributos `#[test]`**, de los cuales **3 están `#[ignore]`**. Hay muy buenos
patrones: funciones puras con valores inyectados, DIB/PNG sintéticos en vez de
pantalla real, guardas `Drop` para directorios temporales, hosts de atajo falsos
que nunca llaman `RegisterHotKey` y tiempo inyectado en lugar de `sleep`.

Los problemas se concentran en hermetismo y en pruebas que no prueban lo que su
nombre promete:

1. Varias pruebas escriben en el perfil **real** del usuario
   (`%LOCALAPPDATA%\Capturador\Clipboard`), en contra de la regla que el propio
   repositorio documenta en otras pruebas.
2. `manual_registry_roundtrip` escribe el valor real de arranque en
   `HKCU\...\Run` sin restauración garantizada y, si falta la variable de
   entorno, «pasa» sin probar nada.
3. Hay aserciones condicionadas al entorno (`CAPTURADOR_DEMO`), saltos
   silenciosos (enlaces simbólicos) y alguna prueba «documental» que no
   comprueba lo que anuncia.
4. Las cifras publicadas de la suite no coinciden entre documentos (771, 776)
   y el recuento estático actual es mayor.

## Las tres pruebas ignoradas

| Prueba | Archivo:línea | Qué hace | Qué prueba de verdad | Riesgo |
|---|---|---|---|---|
| `manual_registry_roundtrip` | `src/startup.rs:480-516` | Activa/desactiva el arranque en sesión y restaura el valor previo | El ciclo real de `HKCU\...\Run` | Escritura real; restauración no RAII; «pasa» si falta `CAPUTURADOR_ALLOW_REGISTRY_TEST` |
| `reg01_t7_real_virtual_rect_matches_monitor_union_probe` | `src/capture_modes.rs:2839-2917` | Compara `SM_*VIRTUALSCREEN` con la unión de monitores, antes y en PMv2 | Geometría real del escritorio | Depende del hardware; la aserción en contexto previo puede omitirse; falla si el cambio de DPI no surte efecto |
| `memory_probe_4k_dib` | `src/clipboard.rs:534-553` | Repite 40 veces una asignación de un DIB 4K y duerme 75 ms | **Nada**: no tiene ninguna aserción | Es una medición manual con `CAPTURADOR_MEM_PROBE=old\|new`, no una prueba |

La documentación de la suite no nombra estas tres pruebas ni tiene un runbook
con criterio de éxito (ver H12/H17).

## Hallazgos

### H1 · Media · Comprobado · Pruebas que escriben en el perfil real (`%LOCALAPPDATA%`)

- **Evidencia:**
  - `src/screenshots.rs:81` documenta «writes only to the temp dir», pero
    `sample_capture` (`src/screenshots.rs:82-85`) y `sample_batch`
    (`src/screenshots.rs:89-96`) llaman a `Store::new()`.
  - `src/batch.rs:143-148`: `Store::new()` resuelve
    `%LOCALAPPDATA%\Capturador\Clipboard` y crea un subdirectorio. `Store` no
    tiene `Drop` que lo borre (en pruebas de `batch.rs` se borra a mano:
    `src/batch.rs:578`, `src/batch.rs:649`).
  - En pruebas: `src/panel_view.rs:982` (`sample_batch(3)`) y
    `src/panel_view.rs:1711` (`sample_batch(7)`), sin limpieza; y
    `src/ui.rs:5550` (`store_with_two`), cuya limpieza (`src/ui.rs:5535-5538`)
    solo se crea si las dos capturas se registraron bien.
  - Contraste: `src/preferences.rs:1867` documenta «nunca perfil real» para sus
    pruebas.
- **Riesgo:** cada `cargo test` deja directorios y PNG en el perfil del usuario;
  si Capturador está abierto, comparten la misma carpeta de trabajo del lote;
  un fallo entre `record` y `StoreCleanup` deja residuos. Además
  `sample_batch` devuelve `Vec::new()` si `Store::new` falla
  (`src/screenshots.rs:90-92`), así que sin `LOCALAPPDATA` las pruebas siguen
  con un lote vacío en vez de fallar.
- **Propuesta:** exponer `Store::under` como `pub(crate)` (o un
  `#[cfg(test)] Store::for_tests(root)`) y hacer que los tests de
  `panel_view`/`ui` usen un directorio único bajo `%TEMP%\opencode` con guarda
  `Drop`. Añadir `sample_batch_in(root, count)` para pruebas (la ruta de demo
  puede seguir usando el perfil real). Hacer que el fixture falle con
  `expect` en vez de devolver vacío.
- **Verificación propuesta (no ejecutada):** contar los subdirectorios de
  `%LOCALAPPDATA%\Capturador\Clipboard` antes y después de
  `cargo test --locked panel_view::tests`; o ejecutar con
  `$env:LOCALAPPDATA = "$env:TEMP\opencode\full-28\LocalAppData"` y comprobar
  que no aparece nada fuera de ese árbol.

### H2 · Media · Comprobado · `manual_registry_roundtrip`: escritura real sin restauración garantizada y «pasa» si se omite

- **Evidencia:** `src/startup.rs:467-516`.
  - Si falta `CAPUTURADOR_ALLOW_REGISTRY_TEST`, imprime y hace `return`
    (`src/startup.rs:483-488`): `cargo test -- --ignored` lo cuenta como `ok`.
  - La restauración (`src/startup.rs:503-506`) ocurre **después** de las
    aserciones de activación (`src/startup.rs:493-496`) y desactivación
    (`src/startup.rs:498-501`). Si una de ellas falla, el valor de `Run`
    queda apuntando al ejecutable de pruebas.
  - El propio documento lo admite (`src/startup.rs:476-479`).
- **Riesgo:** un fallo o una interrupción deja un arranque automático real; y la
  ejecución «verde» sin variable da falsa confianza.
- **Propuesta:** guarda RAII que capture el valor previo al empezar y lo
  restaure en `Drop` (registrando el error sin entrar en pánico). Sustituir el
  `return` por un fallo con instrucciones claras. Mejor aún: parametrizar el
  acceso al registro por `(HKEY, subkey, value)` y automatizar el ciclo contra
  `HKCU\Software\Capturador-Test`, igual que hace `printscreen` (H15); dejar
  `#[ignore]` solo para la sonda contra la clave real.
- **Comando propuesto (no ejecutado):**
  `$env:CAPUTURADOR_ALLOW_REGISTRY_TEST = "1";
  cargo test --locked startup::manual_registry_roundtrip -- --ignored --exact`

### H3 · Media · Comprobado · Aserciones debilitadas por variables de entorno (`CAPTURADOR_DEMO`)

- **Evidencia:**
  - `src/toast.rs:2100`: `let demo = std::env::var_os("CAPTURADOR_DEMO").is_some();`
    y la expectativa cambia a `exclude_from_capture(!demo)`
    (`src/toast.rs:2101-2109`).
  - `src/ui.rs:4309-4324`: con demo se **omite** la aserción del panel
    (`if name != "panel" || !demo`).
  - Las funciones de producción leen la misma variable (`src/ui.rs:82`,
    `src/toast.rs:1166`).
- **Riesgo:** un desarrollador con `CAPTURADOR_DEMO` exportado (por la demo de
  capturas) ejecuta una suite más débil sin saberlo; la rama demo del panel ni
  siquiera se afirma en positivo.
- **Propuesta:** extraer `panel_windows_options_for(demo: bool)` y
  `toast_windows_options_for(demo: bool)`; las pruebas llaman a ambas ramas y el
  envoltorio actual solo lee la variable. Es el patrón que ya usa
  `platform::system_theme_dark` con `#[cfg(not(test))]`
  (`src/platform.rs:704-710`).

### H4 · Media · Comprobado · Prueba «documental» sin la comprobación que anuncia

- **Evidencia:** `src/preferences.rs:3617-3623`,
  `no_windows_global_settings_registry_or_os_apis_are_used`: el comentario dice
  que el módulo no llama a registro ni APIs de Windows, pero la única aserción
  es `assert!(!preferences.auto_hide_panel)`, es decir, comprueba un valor por
  defecto que no tiene relación con el nombre.
- **Riesgo:** da cobertura aparente de una restricción de diseño que nadie
  verifica; una regresión que introduzca `Reg*` o `windows_sys` pasaría.
- **Propuesta:** o se borra/renombra a lo que de verdad comprueba, o se
  implementa como las demás pruebas estructurales del árbol: tomar
  `include_str!("preferences.rs")`, recortar el módulo de pruebas y afirmar que
  no aparecen `Reg`, `windows_sys`, `HKLM`, `ms-settings`, etc. (patrón de
  `src/panel_frame.rs:76-101` y `src/ui.rs:4110-4124`).

### H5 · Media · Comprobado · Saltos silenciosos: las pruebas de enlaces pueden pasar sin probar nada

- **Evidencia:** `src/history.rs:2836-2885`. Las aserciones centrales están
  dentro de `if try_symlink_file(...)` (`src/history.rs:2850`),
  `if try_symlink_dir(...)` (`src/history.rs:2866`) y otra vez en
  `src/history.rs:2881`. Los ayudantes devuelven `false` sin avisar cuando
  Windows no concede el privilegio (`src/history.rs:2957-2985`; comentario
  «test skipped, no privilege requested» en `src/history.rs:2982`).
- **Riesgo:** sin Modo desarrollador el test se ve verde y nunca ejercita el
  rechazo de reparse points ni la limpieza que no sigue enlaces.
- **Propuesta:** para directorios usar una junction (`cmd /c mklink /J`), que no
  requiere privilegio en NTFS; para archivos, marcar la prueba `#[ignore]` con
  motivo si no hay privilegio, o imprimir un aviso explícito y documentar la
  dependencia. Nunca dejar que el caso principal desaparezca en silencio.

### H6 · Media · Comprobado · `memory_probe_4k_dib` no afirma nada y duerme 3 s

- **Evidencia:** `src/clipboard.rs:534-553`. No hay `assert`; reserva
  ~33 MB (`src/clipboard.rs:539`), repite 40 veces (`:541`) durmiendo 75 ms
  (`:551`) y elige el camino con `CAPTURADOR_MEM_PROBE` (`:540`), que por
  defecto es `new` incluso con un valor inválido.
- **Riesgo:** no puede fallar; solo sirve si una persona mira el Administrador de
  tareas. Ocupa tiempo si se ejecuta con `--ignored`.
- **Propuesta:** moverla a un ejemplo/bench (`examples/mem_probe.rs`) o
  convertirla en medición real con un allocator contador en pruebas
  (`#[cfg(test)]` + `#[global_allocator]` envolviendo el de sistema): afirmar
  que `Memory::from_dib` reserva como máximo un bloque de `w*h*4` y que el camino
  antiguo reserva dos. Alternativa mínima: imprimir el uso de memoria antes y
  después con `GetProcessMemoryInfo` y dejar el criterio escrito, pero seguiría
  siendo frágil.

### H7 · Baja · Comprobado · `reg01_t7`: sonda útil con aserciones condicionales

- **Evidencia:** `src/capture_modes.rs:2839-2917`.
  - Cambia el contexto DPI del hilo (`:2889-2890`) y restaura (`:2894-2896`),
    pero la comparación física se hace siempre (`:2901-2909`), aunque el cambio
    haya fallado (`previous` nulo no se afirma).
  - La comparación en el contexto previo solo se ejecuta si
    `!current_monitors.is_empty()` (`:2910-2916`).
  - `union` es un ayudante local duplicado (`:2857-2863`).
- **Riesgo:** en un equipo sin monitores enumerables o si el cambio de contexto
  no surte efecto, el resultado puede ser un fallo espurio o una prueba a medias.
- **Propuesta:** afirmar el éxito del cambio (`assert!(!previous.is_null(),
  "...")`) o saltar la comparación física si no; mantener la comparación
  del contexto previo siempre que haya métricas; extraer `union` a una función
  pura y probarla con disposiciones sintéticas (origen negativo, hueco, un solo
  monitor). La sonda de hardware puede seguir siendo opt-in.
- **Comando propuesto (no ejecutado):**
  `cargo test --locked reg01_t7_real_virtual_rect -- --ignored --exact --nocapture`

### H8 · Baja · Comprobado · Fixtures en directorios fijos sin limpieza

- **Evidencia:**
  - `src/pin_runtime.rs:632-635`: escribe en
    `%TEMP%\capturador-pin-runtime-tests\<tag>-<pid>.png`; los archivos solo se
    borran tras una decodificación correcta (`:527`, `:577-578`, `:596`), y el
    directorio nunca se borra.
  - `src/toast.rs:1554-1565`: `%TEMP%\opencode\toast-fixtures-<pid>` se crea una
    vez y no se limpia nunca.
  - `src/panel_thumbs.rs:192-194`: usa siempre `%TEMP%\opencode` (sin el
    fallback que sí tienen otros ayudantes) y limpia solo si la prueba llega al
    final.
- **Riesgo:** basura acumulada entre ejecuciones; si una prueba falla a mitad,
  quedan PNG y directorios. Bajo impacto, pero es hermeticidad incompleta.
- **Propuesta:** una guarda `TempFixture` con `Drop` (como
  `src/preferences.rs:1871-1899`) por prueba, o un directorio único por
  ejecución que se elimine al soltarse. Para `toast`, usar un directorio por
  prueba en lugar de uno por proceso compartido.

### H9 · Baja · Comprobado · Estado global compartido entre pruebas (orden/paralelismo)

- **Evidencia:**
  - `src/capture.rs:3820-3873` manipula el búfer global `EXTERNAL`
    (`src/capture.rs:946`) y afirma su contenido exacto tras `drain`
    (`:3823-3829`). Hoy pasa porque ninguna otra prueba lo toca, pero las
    pruebas del mismo módulo corren en paralelo.
  - `src/tray_runtime.rs:1104-1115` usa el singleton global `ACTIVE_TRAY`
    (`src/tray_runtime.rs:421`); si otra prueba creara un `TrayHost` a la vez,
    fallaría.
  - `src/history_runtime.rs:1081-1106`: `OPEN_ROOTS` global; no hay ninguna
    prueba del rechazo de raíz duplicada.
  - Positivo: `src/printscreen.rs:1036` serializa las pruebas de registro con
    `TEST_KEY_LOCK`.
- **Propuesta:** un mutex estático para las pruebas de diagnóstico o
  aserciones tolerantes (`contains` en vez de igualdad exacta); añadir una
  prueba de `RootClaim` (abrir, segundo intento `AlreadyOpen`, soltar, tercer
  intento `Ok`) con un directorio temporal único; documentar qué pruebas son
  dueñas de un recurso global.

### H10 · Baja · Comprobado · Acoplamiento a textos de UI y a `Debug` de estructuras

- **Evidencia:**
  - `src/gallery.rs:1831-1841` localiza el pie de la tarjeta buscando un texto
    que contenga `"hace"` (etiqueta de antigüedad relativa). Cambiar la copia,
    el idioma o el formato rompe la prueba aunque el layout sea correcto.
  - Mensajes exactos o por subcadena: `src/ui.rs:4134-4142` (`state.message`),
    `src/ui.rs:4505`, `src/ui.rs:5667` (`contains("no terminó")`).
  - Aserciones sobre `format!("{:?}", ...)`: `src/ui.rs:4311-4324`,
    `src/toast.rs:2111`, `src/ui.rs:4276`.
  - Títulos exactos de tarjetas: `src/settings_view.rs:3042-3048`.
  - Duplicación del catálogo: `src/i18n.rs:944-1017` repite textos que ya viven
    en `LABELS`.
- **Riesgo:** cambios de copy o del `Debug` derivado rompen pruebas sin que haya
  un fallo funcional; y un `contains` puede seguir pasando si el texto cambia de
  forma no prevista.
- **Propuesta:** afirmar estado/claves en vez de literales (o comparar con
  `i18n::tr`), concentrar las pruebas de copy en un único módulo, y comparar
  estructuras `WindowsWindowOptions` directamente (como hace bien
  `src/pin_runtime.rs:558-566`) en lugar de mirar su `Debug`.

### H11 · Baja · Comprobado · Pruebas estructurales que escanean el propio código fuente

- **Evidencia:** 13 usos de `include_str!` en pruebas: `src/ui.rs:4112`,
  `:4212`, `:4225`, `:4329`, `:4649`, `:4689`; `src/panel_frame.rs:82`;
  `src/capture_modes.rs:2472-2473`, `:2717-2718`, `:2770-2771`. Ejemplos:
  contar apariciones exactas de `"ensure_per_monitor_v2()?"`
  (`src/capture_modes.rs:2500-2504`) o localizar funciones por su texto
  (`src/ui.rs:4666-4687`). Además, el recorte del módulo de pruebas asume que
  `"#[cfg(test)]"` aparece una sola vez en una posición concreta
  (`src/ui.rs:4113`).
- **Riesgo:** falsos fallos por reformatear o renombrar; falsos positivos si el
  texto existe en código muerto o inalcanzable. Es mantenimiento caro.
- **Propuesta:** conservar solo los «tombstones» de funcionalidad retirada
  (OCR, autoguardado) con listas de tokens, y sustituir el resto por funciones
  puras pequeñas: p. ej. que la decisión de DPI devuelva un enum y se afirme el
  enum, no el texto de la llamada.

### H12 · Media · Comprobado que los documentos discrepan; Sospecha sobre la cifra real · Cifras de la suite desfasadas

- **Evidencia:**
  - `docs/plan.md:5` y `:15`: **771 passed, 0 failed, 3 ignored**.
  - `docs/pruebas.md:6-9`: la misma cifra 771 y el binario de 81 316 864 bytes
    (16:02:31).
  - `docs/swarm-status.md:157` dice «hoy 771», pero `docs/swarm-status.md:168`
    dice **776 passed, 0 failed, 3 ignored**; y `:172-175` da un binario de
    81 298 432 bytes a las 18:25:38.
  - `docs/swarm/reports/FINAL-VERIFY-02.md:27`, `:52` y `:56` declara 776 como
    «las únicas cifras vigentes» y 771 como anteriores.
  - Recuento estático en este árbol (FULL-28, sin ejecutar): **801**
    atributos `#[test]` y **3** `#[ignore]`.
- **Riesgo:** tres documentos afirman cifras distintas de la misma suite; el
  lector no sabe cuál creer. El recuento estático indica que 771 y 776 ya están
  desfasados (no puedo confirmar el número ejecutado sin correr la suite).
- **Propuesta:** una sola línea canónica (por ejemplo en `docs/plan.md`)
  regenerada tras cada cambio de suite con
  `cargo test --locked 2>&1 | Select-String "test result"`, y que los demás
  documentos la referencien en lugar de copiarla. Actualizar también tamaño y
  fecha del binario en un solo sitio.

### H13 · Baja · Comprobado · Tautologías puntuales

- `src/printscreen.rs:765-770` `previous_roundtrips_without_registry`:
  `assert_eq!(Previous::Missing, Previous::Missing)` y
  `assert_eq!(Previous::Value(1), Previous::Value(1))` prueban el `PartialEq`
  derivado; no hay ningún roundtrip. Única aserción útil: `assert_ne!`.
- `src/tray_runtime.rs:844-848` `generated_icon_is_deterministic`:
  `assert_eq!(icon_rgba(32), icon_rgba(32))` compara dos llamadas idénticas en la
  misma expresión; si no hay estado global, es trivial. Mejor un valor dorado
  (hash de píxeles) o eliminar.
- `src/panel_frame.rs:60-74` y `:103-108`: afirman campos de
  `FrameReport::default()`; nunca llaman a `apply`. La cobertura real es el
  escaneo de fuente de `:76-101`.
- `src/printscreen.rs:1027`: `assert_eq!(restart_note(), RESTART_NOTE)` es
  tautológico si la función devuelve la constante; las aserciones `contains`
  siguientes sí aportan.
- `src/settings_view.rs:4834-4835`: `right_budget` se compara con las mismas
  constantes de las que se deriva; es un detector de cambios, no una prueba de
  comportamiento (las aserciones relativas vecinas sí lo son).
- `src/clipboard.rs:510-519`: `Memory::from_dib` se contrasta con `dib`, otra
  implementación del mismo módulo; si ambas comparten el error, la prueba pasa.
  Mitigado por las pruebas de cabecera DIB (`:654-748`) y el roundtrip PNG de
  `capture_modes`.

### H14 · Baja · Comprobado · `is_err()` como única aserción (más de un centenar)

- **Evidencia:** 125 apariciones de `is_err()` en `src/` (no todas en pruebas).
  Ejemplos de bucle donde cada caso se rechaza por un motivo distinto pero solo
  se exige «algún error»: `src/naming.rs:824-856`, `src/pin_runtime.rs:588-590`,
  `src/hotkeys.rs:1587-1598`. El mismo archivo muestra el patrón correcto
  justo después: `matches!(..., Err(SaveError::InvalidName { .. }))`
  (`src/hotkeys.rs:1600-1603`).
- **Riesgo:** un error por la razón equivocada (p. ej. una ruta inválida que
  falla antes de validar el campo que se quería probar) mantiene la prueba verde.
- **Propuesta:** cuando exista enum de error, usar `matches!(err, Err::Variante)`
  (ya se hace en `history`/`preferences`); cuando sea `String`, afirmar el token
  distinguible del mensaje. En los bucles, asociar cada entrada a su variante
  esperada.

### H15 · Baja · Comprobado · La suite escribe el registro real (clave de prueba) y depende de HKCU

- **Evidencia:** `src/printscreen.rs:1035-1079` (`TempKey` crea
  `HKCU\Software\Capturador-Test\<pid>-...`), usado por
  `temporary_key_distinguishes_absent_zero_one_and_other_values`
  (`:1157-1180`), las reversiones (`:1182-1203`) y
  `temporary_key_operations_never_touch_the_real_setting` (`:1206-1220`).
  Está bien aislado (candado, clave única, `Drop`), pero es registro real.
- **Riesgo:** en un entorno sin permiso de escritura en HKCU las pruebas fallan
  (no se saltan); si el proceso se mata, queda `Capturador-Test`; dos ejecuciones
  concurrentes comparten la clave padre (Win32 impide borrar una clave no vacía,
  así que no se ha visto pérdida de datos, pero no está probado).
- **Propuesta:** documentar el requisito en `docs/pruebas.md`; limpiar raíces de
  prueba antiguas al empezar; opcionalmente permitir `--ignored` para estas
  pruebas en entornos restringidos en vez de fallar. El patrón de
  `src/platform.rs:704-710` (`#[cfg(not(test))]` para no leer el registro real)
  es el ejemplo a seguir para lo que sea solo lectura.

### H16 · Baja · Comprobado · Hueco de cobertura: rechazo de raíz duplicada (`RootClaim`)

- **Evidencia:** `src/history_runtime.rs:1081-1106` implementa la exclusividad
  de raíz con `OPEN_ROOTS`; el listado de pruebas (`:1322-1743`) no incluye
  ningún caso de doble apertura ni de liberación al soltar.
- **Propuesta:** con un `TestTemp` único: abrir servicio, comprobar que el
  segundo `HistoryService::open` devuelve `AlreadyOpen`, soltar el primero y
  comprobar que el tercero abre. Es hermético y prueba estado global real.

### H17 · Baja · Comprobado · Las ignoradas no tienen runbook ni criterio de éxito

- **Evidencia:** solo hay motivos en línea (`src/startup.rs:481`,
  `src/clipboard.rs:535`, `src/capture_modes.rs:2840`); `docs/pruebas.md` no las
  nombra. `memory_probe_4k_dib` no dice qué observar (`CAPTURADOR_MEM_PROBE`),
  y `reg01_t7` no dice qué salida es un éxito más allá de la aserción.
- **Propuesta:** tabla en `docs/pruebas.md` con: nombre, motivo, comando exacto
  (`--ignored --exact`), qué observar y criterio de éxito/fallo. Evitar
  `cargo test -- --ignored` a secas, que ejecuta las tres juntas.

## Aspectos positivos confirmados (sin acción)

- Funciones puras con valores inyectados: `platform::system_theme_dark`
  (`src/platform.rs:704-710`), `desktop_rect_from_metrics`
  (`src/capture_modes.rs:270`, probado en `:1909-1928`), clasificación de
  Impr Pant (`src/printscreen.rs:746-795`).
- Pruebas con DIB/PNG sintéticos y píxeles exactos, nunca pantalla real:
  `src/capture_modes.rs:2569-2620`, `src/capture.rs:3472-3594`.
- Guardas `Drop` para temporales: `src/preferences.rs:1871-1899`,
  `src/history.rs:2220-2250`, `src/history_runtime.rs:1221-1251`,
  `src/combine.rs:446-476`.
- Hosts de atajo falsos sin `RegisterHotKey`, con orden FIFO de mensajes y
  parada determinista: `src/hotkey_host.rs:563-657` y pruebas `:496-560`.
- Tiempo inyectado en lugar de `sleep` en las pruebas normales
  (`src/toast.rs` usa `now_ms`; `src/printscreen.rs` pasa `Instant` explícitos).
- Aislamiento del registro de prueba con candado y `Drop`
  (`src/printscreen.rs:1035-1079`).
- Escaneos de fuente usados como «tombstone» consciente de funciones retiradas
  (`src/ui.rs:4210-4220`) son aceptables si se mantienen así de acotados.

## Propuestas priorizadas

1. **P1 (H1):** eliminar las escrituras al perfil real de las pruebas y hacer
   que los fixtures fallen en vez de devolver vacío.
2. **P2 (H2, H17):** RAII en `manual_registry_roundtrip`, fallar si falta la
   variable y documentar las tres ignoradas con criterio de éxito.
3. **P3 (H3, H4, H5):** quitar el entorno de las aserciones, completar la prueba
   documental y no dejar que las pruebas de enlaces se salten en silencio.
4. **P4 (H6):** medir de verdad la memoria o mover la sonda fuera de la suite.
5. **P5 (H12):** una sola cifra canónica de la suite en la documentación.
6. **P6 (H8, H9):** guardas `Drop` para fixtures y mutex/estado global
   documentado.
7. **P7 (H10, H11, H13, H14):** reducir acoplamiento a texto/`Debug`/fuente y
   reforzar aserciones de error.

## Límites

- No se compiló ni se ejecutó nada: no hay evidencia en vivo de qué pruebas
  pasan, de la cifra real de la suite ni de si los enlaces simbólicos están
  disponibles en esta máquina. El recuento de 801 `#[test]` es estático; podría
  incluir módulos que no se compilen en otra configuración (en este árbol se
  cuentan los 39 archivos de `src/`, con `capture_modes` incluido vía
  `#[path]` desde `capture.rs:170-171` en Windows).
- No se revisó la implementación de Rune (dependencia git remota): los juicios
  sobre `Image`, `ImageCache`, `WindowsWindowOptions` o `Runtime` se limitan a
  cómo los usa este árbol.
- No se tocaron registro, preferencias, portapapeles ni `%LOCALAPPDATA%` reales;
  los comandos propuestos que lo necesitaran usan un perfil aislado bajo
  `%TEMP%\opencode`.
