# FULL-07 · Lote (`Capture`, `Batch`, `Store`) y su cableado en `ui.rs`

- **Tarea:** FULL-07, subagente read-only de revisión.
- **Alcance:** `src/batch.rs` completo (`Capture`, `Batch`, `Store`) y sus usos
  en `src/ui.rs`; se contrastan `src/save_flow.rs`, `src/screenshots.rs`,
  `src/history_runtime.rs`, `src/capture.rs` y la documentación que afirma el
  comportamiento del lote.
- **Reglas cumplidas:** solo lectura de `src/`, `docs/` y `packaging/`; no se
  ejecutó `cargo`, ni la app, ni pruebas; no se tocó registro ni preferencias
  reales. Este informe es el único archivo escrito.
- **Aviso:** «Comprobado» significa deducido del código con ruta exacta, no
  ejecutado en vivo (ver Límites). «Sospecha» es una falta de decisión o de
  comprobación, no un fallo demostrado.

## Resumen

El núcleo de `Batch` (orden visible, `move_selection`, `remove_ids`, sesión) y
la numeración de `Store` (directorio único por ejecución + serial + `create_new`)
son coherentes y están bien probados en lo básico. Los problemas se concentran
en los bordes: **el almacén temporal nunca se purga**, **la recuperación del
historial descarta errores de copia**, **las copias adoptadas pierden su fecha y
adelantan `last()`**, la numeración de colisiones no conserva extensiones que no
sean `.png`, las escrituras no son atómicas y `Batch::complete` no impone la
unicidad de ids que sí exige `adopt`.

## Hallazgos

### H1 · Media · Comprobado · El almacén temporal `Capturador\Clipboard` crece sin límite y nadie lo purga

- **Evidencia:**
  - `Store::new` usa `%LOCALAPPDATA%\Capturador\Clipboard` (`src/batch.rs:144-148`)
    y `Store::under` reserva un subdirectorio **nuevo por proceso**
    (`{nanos}-{pid}-{n}`) con `serial: 0` (`src/batch.rs:150-166`).
  - `Store` no tiene `Drop` ni borrado (`src/batch.rs:138-141`); en `State` es un
    singleton perezoso que solo se asigna si está vacío, nunca se vacía
    (`src/ui.rs:181`, `977`, `2434`, `2627`). `rg remove_dir_all src` solo
    encuentra pruebas y módulos ajenos al almacén.
  - Cada captura (`record`), copia del historial o combinación (`import_png`)
    deja su PNG en ese directorio; ni limpiar el lote, ni reemplazarlo, ni
    salir los borra (documentado en `docs/fase-1.md:23`).
  - El historial y el desinstalador tampoco lo limpian a propósito:
    `src/history.rs:30-31` («History neither discovers nor cleans
    `Capturador/Clipboard`») y `docs/instalador.md:144-147` (datos de usuario
    conservados al desinstalar). `docs/plan.md:284` pide no purgar temporales
    publicados, pero no define ninguna purga de los antiguos.
  - Las pruebas que usan `Store::new()`/`sample_batch()` escriben en ese mismo
    `LOCALAPPDATA` real: `src/ui.rs:5550` (con guarda `StoreCleanup`, solo tras
    crear dos capturas), `src/panel_view.rs:982,1711` y
    `src/screenshots.rs:83,90` (sin limpieza).
- **Consecuencia:** un directorio por ejecución que use el almacén y todos sus
  PNG se acumulan para siempre; con uso real son cientos de MB con el tiempo.
  No hay política escrita para los directorios de ejecuciones anteriores.
- **Propuesta:** decidir y documentar una política. Como mínimo, purga al
  arrancar por antigüedad (excluyendo el directorio actual y, si se puede leer,
  los referenciados por el portapapeles actual), o una acción explícita
  «limpiar temporales»; en pruebas, usar un `LOCALAPPDATA` aislado o
  `Store::under` con un guard siempre armado. Añadir prueba de la política.
- **Hueco de pruebas:** ninguna prueba afirma qué pasa con los directorios de
  ejecuciones previas. Ya señalado como H3 en
  `docs/swarm/reports/REV-03-lote-sesion.md`.

### H2 · Media · Comprobado · Los errores de copia al lote se descartan al recuperar del historial

- **Evidencia:** en el worker de `restore_history_selection`,
  `if let Ok(capture) = store.import_png(&restored.bytes)` ignora el `Err`
  (`src/ui.rs:981-985`) y el resultado solo devuelve `report.failed.len()`, que
  son fallos de **lectura/verificación** del historial, no de escritura al
  almacén del lote (`src/ui.rs:986`; `RestoreReport` en
  `src/history_runtime.rs:672-694`). El aviso usa `adopted` y `failed`
  (`src/ui.rs:1000-1011`; textos en `src/i18n.rs:389-396`).
- **Consecuencia:** si `import_png` falla (disco lleno, permisos, archivo
  bloqueado), el usuario ve «N copias recuperadas al lote» o, si fallan todas,
  «0 copias recuperadas al lote.» **sin causa ni indicación de fallo**. Las
  copias del historial no se pierden, pero la operación parcial queda muda.
- **Propuesta:** contar los errores de importación y tratarlos como fallos
  (mensaje parcial con el primer error), o abortar la adopción parcial si
  ninguno se pudo copiar. Prueba: forzar un `Store` no escribible no es fácil;
  al menos una prueba con un PNG válido y un directorio de almacén bloqueado, o
  inyectar el error en una función pura.
- **Hueco de pruebas:** la única prueba de recuperación es la del aviso sin
  selección (`src/ui.rs:5210-5216`). Ya señalado como H5 en
  `docs/swarm/reports/REV-03-lote-sesion.md`.

### H3 · Baja · Comprobado · Las copias adoptadas del historial pierden su fecha y adelantan `Batch::last()`, contra lo documentado

- **Evidencia:**
  - `last()` es la captura de **id mayor** (`src/batch.rs:30-32`), no la última
    visible.
  - `adopt` documenta lo contrario: «la captura de adquisición más reciente
    sigue siendo la de id mayor (`Self::last`), no la adoptada»
    (`src/batch.rs:105-106`). Pero `import_png` toma `created = now`
    (`src/batch.rs:236`) y un id del **mismo serial** que `record`, que solo
    crece (`src/batch.rs:238-241,271`), de modo que una copia importada justo
    antes de adoptarse casi siempre tiene el id y la fecha mayores.
  - Flujos reales: recuperación del historial (`src/ui.rs:981-994`) y combinar
    (`src/ui.rs:2439-2443`). `publish()` usa `last()` como imagen del
    portapapeles (`src/ui.rs:2734-2743`), `save()` para el nombre sugerido
    (`src/ui.rs:2794-2797`) y `panel_target()` como fallback
    (`src/ui.rs:770-779`).
  - `docs/plan.md:271` fija el contrato: «la representación de imagen al pegar
    sigue siendo la captura de adquisición más reciente, aunque se reordene».
  - Las propias pruebas fijan el comportamiento contrario al documento:
    `combine_batch_*` afirma que la combinada es `batch.last()`
    (`src/ui.rs:5574-5576,5594-5596`); la prueba de `adopt` solo adopta ids
    menores que los ya presentes (`src/batch.rs:826-861`), así que no detecta
    el caso real.
  - `RestoredCapture` ya lleva `entry.created_unix_ms` y dimensiones
    (`src/history_runtime.rs:645-652`), pero `ui.rs` solo pasa `bytes` a
    `import_png`.
- **Consecuencia:** una copia restaurada se presenta como la captura más
  reciente (imagen al pegar, nombre sugerido, pin por fallback) y pierde la
  fecha original de la captura. Puede ser lo deseado para «pegar lo restaurado»,
  pero contradice la documentación de `adopt` y el plan.
- **Propuesta:** decidir el contrato. Si debe preservarse la adquisición más
  reciente, guardar en `Capture` la fecha original y un orden de adquisición
  aparte (o excluir las adoptadas de `last()`); si la adoptada debe ser «la
  última», corregir `src/batch.rs:105-106` y `docs/plan.md:271` y añadir pruebas
  del caso adoptar-id-mayor. Pasar `created`/dimensiones desde
  `RestoredCapture` en lugar de `SystemTime::now()`.

### H4 · Baja · Comprobado · `collision_name` no conserva una extensión que no sea `.png`

- **Evidencia:** `collision_name` documenta «`foto.jpg` → `foto.jpg (1).png`»
  (`src/batch.rs:323-329`), pero usa `file_stem()` y siempre añade
  `" (n).png"` (`src/batch.rs:330-338`): con `foto.jpg` produce
  `foto (1).png`, cambiando la extensión. `batch::save_one` no lo sufre porque
  antes añade `.png` al nombre (`src/batch.rs:348-349`), pero
  `save_flow::with_suffix` pasa el nombre crudo
  (`src/save_flow.rs:451-458`) y `Destination::File` no llama a `ensure_png`
  (`src/save_flow.rs:400-405`): para `foto.jpg`, el intento 0 escribe
  `foto.jpg` con bytes PNG y el intento 1 cambia a `foto (1).png`, a diferencia
  de `save_one` (`foto.jpg.png` / `foto.jpg (1).png`).
- **Consecuencia:** dos reglas que se documentan como «la única» producen
  nombres distintos para el mismo destino. Hoy `save_flow` no tiene llamadas de
  producción (`src/save_flow.rs:47-54`), así que el impacto es latente.
- **Propuesta:** normalizar a `.png` antes de sufijar en `save_flow`, o hacer
  que `collision_name` inserte el sufijo antes de la última extensión real sin
  sustituirla. Añadir prueba directa de `collision_name` con `foto.jpg` y con
  nombres sin extensión.

### H5 · Baja · Comprobado · Las escrituras de `record`, `import_png` y `save_one` no son atómicas

- **Evidencia:** las tres rutas crean el **nombre definitivo** con
  `create_new` y escriben sobre él (`src/batch.rs:183-202`, `242-270`,
  `353-380`). `flush` + `sync_all` garantizan que lo escrito llega al disco,
  pero no que el archivo esté completo: si el proceso muere o hay corte de
  energía durante la escritura, queda un PNG truncado con nombre definitivo.
  El comentario afirma que `sync_all` evita el PNG truncado
  (`src/batch.rs:194-197,253-256`), lo que solo es cierto para los bytes ya
  entregados al sistema, no para la escritura completa. El borrado del parcial
  solo ocurre si el error se devuelve (`src/batch.rs:199-202,258-261,370-379`),
  no si el proceso muere.
- **Consecuencia:** en `save_one`, un archivo del usuario puede quedar
  truncado con el nombre elegido y, como `create_new` nunca lo sobrescribe,
  los guardados posteriores se numeran en vez de reemplazarlo. En el almacén
  del lote el residuo es basura acumulada (H1).
- **Propuesta:** escribir en un temporal hermano (`nombre.png.part-<pid>`) y
  renombrar sin reemplazo al final; ante destino ocupado, reintentar con el
  siguiente sufijo. Alternativa mínima: documentar que la atomicidad no está
  garantizada y que un corte puede dejar un archivo truncado. También falta el
  `sync` del directorio (en Windows, disciplina de metadatos).
- **Hueco de pruebas:** no hay prueba de fallo de escritura ni de corte; solo
  del camino feliz y de colisiones.

### H6 · Baja · Comprobado · `Batch::complete` admite ids duplicados mientras `adopt` los rechaza

- **Evidencia:** `complete` hace `push` sin comprobar ids
  (`src/batch.rs:90-95`); `adopt` rechaza un id ya presente
  (`src/batch.rs:110-119`). `Store` numera con un serial por instancia que
  empieza en 0 (`src/batch.rs:160,176-180`), y la API permite varios `Store`
  por proceso: `screenshots::sample_batch` crea uno nuevo en cada llamada
  (`src/screenshots.rs:89-96`), de modo que dos llamadas reinician los ids. Si
  dos capturas con el mismo id entran por `complete`, `capture_path`
  (`src/ui.rs:1546-1551`), `remove_ids` (`src/batch.rs:127-135`) y
  `panel_selected` (por id) no pueden distinguirlas.
- **Consecuencia:** latente en producción (un solo `Store` en `State`,
  `src/ui.rs:181`), pero posible en demo/pruebas si se reutiliza un `State`, y
  frágil si el almacén se recreara alguna vez (el serial volvería a 0 y
  chocaría con el lote vivo).
- **Propuesta:** un único punto de inserción que rechace (o renumere) ids
  duplicados, o un contador de lote independiente del serial del almacén.
  Prueba: dos `Store::under` distintos completados en el mismo `Batch`.

### H7 · Baja · Sospecha · `combine_batch` decodifica, combina, codifica y escribe en el hilo de UI

- **Evidencia:** `combine_batch` es síncrono por diseño
  (`src/ui.rs:2377-2380`): lee todos los PNG seleccionados
  (`src/ui.rs:2399-2403`), codifica el PNG en memoria (`2414-2427`), bloquea el
  almacén e importa (`2428-2440`) en el hilo de Rune. `MemoryLimits` acota la
  memoria (`2402`), no el tiempo. Además, si `adopt` devolviera `false` no se
  muestra ningún mensaje (`2441-2452`).
- **Consecuencia:** con un lote grande o imágenes grandes el panel se congela
  sin indicador; no medido. La restauración del historial sí usa un worker
  (`src/ui.rs:962-1020`), así que hay dos políticas para trabajos similares.
- **Propuesta:** mover la combinación a un worker como la restauración (con
  `busy` y mensaje de resultado) o documentar explícitamente la congelación y
  el límite práctico. Añadir un `else` con error si `adopt` falla.

### H8 · Baja · Comprobado · La secuencia del portapapeles se lee al final de la restauración, no al empezarla

- **Evidencia:** al terminar la adopción, `restore_history_selection` llama
  `s.publish(crate::clipboard::sequence())` (`src/ui.rs:1012-1014`). El guard de
  `transfer` compara esa lectura con la del momento de abrir el portapapeles
  (`src/clipboard.rs:432-434,455`), así que solo protege una ventana mínima. La
  captura normal sí toma la secuencia al **empezar** la acción
  (`src/ui.rs:2567`) y la pasa al publicar al final (`src/ui.rs:2660`).
- **Consecuencia:** si otro programa copia algo mientras dura la restauración,
  la restauración lo sobrescribe; el guard no lo detecta.
- **Propuesta:** leer `sequence()` antes de lanzar el worker y pasarla a
  `publish` al adoptar; o no publicar automáticamente en la restauración (la
  combinación no lo hace). Prueba con secuencia inyectada.

### H9 · Baja · Comprobado · Comentario y `#[allow(dead_code)]` obsoletos en `capture.rs`

- **Evidencia:** `src/capture.rs:737-741` dice que `Store::record` «still calls
  `PngEncoder::new` (Fast + Adaptive + RGBA8) and should delegate here», y marca
  `encode_capture_png` con `#[allow(dead_code)]`. Hoy `Store::record` ya llama
  `crate::capture::encode_capture_png` (`src/batch.rs:192`, con la política
  Level(3)/Adaptive/RGB8 documentada en `src/batch.rs:189-191`).
- **Consecuencia:** documentación falsa y un `allow` que ocultaría un futuro
  código muerto real.
- **Propuesta:** actualizar el comentario y retirar el `allow`/atributo si ya no
  hace falta.

### H10 · Baja · Sospecha · La restauración adopta en orden de id de historial ascendente, no en el orden visible

- **Evidencia:** `history_selected` es un `BTreeSet<u64>` (`src/ui.rs:138`),
  así que `ids` se recoge en orden ascendente (`src/ui.rs:947`). La vista del
  historial se ordena por `(created_unix_ms, id)` **descendente**
  (`src/history_runtime.rs:155,225`), pero `restore_report` conserva el orden
  de la lista pedida (`src/history_runtime.rs:259-272`) y `ui.rs` adopta en ese
  orden (`src/ui.rs:992-994`), empujando al final del lote
  (`src/batch.rs:117`). El orden de clic del usuario no se guarda.
- **Consecuencia:** al recuperar varias entradas, el lote las recibe de la más
  antigua a la más nueva, al revés de como se ven en el historial; la galería y
  «copiar rutas» muestran después ese orden invertido respecto a la vista de
  origen. No hay contrato escrito sobre el orden de restauración.
- **Propuesta:** decidir el orden y fijarlo: adoptar en el orden visible
  (ordenar `report.restored` por `entry.created_unix_ms` descendente) o
  documentar que se usa el id ascendente. Prueba con tres entradas
  seleccionadas y la vista desordenada respecto al id.

## Cobertura de pruebas

Las pruebas de `batch` cubren bien `move_selection`, `remove_ids`, `adopt`
(caso ids menores), sesión, `save_one`/`save_many` y colisiones con archivo o
directorio. Faltan:

- `Store::record` con dimensiones 0×0 o `rgba` de longitud incorrecta
  (`src/batch.rs:168-174`).
- Fallo de escritura/limpieza en `record`/`import_png`/`save_one`.
- `adopt` con id **mayor** que los existentes (H3) y `adopt` duplicado con
  `append=false` (que no debe vaciar el lote, `src/batch.rs:110-119`).
- `collision_name` directo con un nombre sin `.png` (H4).
- Política de limpieza del almacén temporal (H1).
- Restauración del historial con selección, con error de importación (H2) y
  con varias entradas (orden, H10).
- Guard de secuencia en la restauración (H8) y `clear()` conservando la sesión
  (`src/batch.rs:76-78`).

## Verificado que está bien

- `move_selection` mueve cada bloque una posición conservando el orden relativo de seleccionados y no seleccionados (`src/batch.rs:52-75`, prueba `500-525`).
- `remove_ids` conserva orden, metadatos y sesión, ignora desconocidos y una lista vacía es no-op (`src/batch.rs:127-135`, pruebas `880-952`).
- `adopt` conserva id, fecha, dimensiones y ruta; rechaza duplicados y respeta `append`/sesión (`src/batch.rs:110-119`, prueba `825-861`).
- Sesión: iniciar vacía el lote, finalizar lo conserva y una captura en sesión se añade (`src/batch.rs:79-95`; prueba de UI `src/ui.rs:4049-4068`).
- `Store`: un directorio único por ejecución y nombres `Captura-<grupo>-<id:04>.png`; `create_new` nunca sobrescribe y `import_png` salta nombres ocupados incluso por directorios (`src/batch.rs:150-166,226-278`, prueba `788-821`).
- `record`, `import_png` y `save_one` hacen `flush` + `sync_all` antes de devolver la ruta y borran el parcial si el error se devuelve (`src/batch.rs:192-202,250-261,363-379`).
- `save_one` añade `.png` solo si falta, respeta `Captura.PNG` y sufija ` (1)`, ` (2)` sin pisar (`src/batch.rs:285-299,348-383`, pruebas `652-722`).
- `save_many_report`/`save_many` conservan las copias logradas, cuentan exacto y no llaman «parcial» a un fallo sin copias (`src/batch.rs:386-458`, prueba `724-752`).
- `sync_gallery` poda `panel_selected` a los ids vivos del lote (`src/ui.rs:1368-1374`), y la guarda de limpieza del historial es conservadora con lote o fijadas (`src/ui.rs:3013-3022`, prueba `4552-4563`).

## Detalles menores

- `Store::record` no reintenta si el nombre serial está ocupado (falla,
  `src/batch.rs:183-187`), mientras `import_png` sí salta al siguiente id
  (`242-270`). En un directorio nuevo solo importa ante manipulación externa.
- `import_png` decodifica el PNG completo antes de escribir
  (`src/batch.rs:230`): un PNG enormemente comprimido puede reservar mucha
  memoria. Los bytes del historial ya vienen verificados; el chequeo protege
  fuentes externas futuras.
- Tras `remove_ids` desde la galería, la tarjeta del aviso con ese id sigue en
  la pila de sesión (fija) y sus botones Copiar/Guardar no hacen nada porque
  `capture_path` devuelve `None` (`src/ui.rs:1586-1597,1546-1551`). Fuera de
  sesión la pila se reemplaza al empujar (`src/toast.rs:546-584`), así que es
  menor.

## Límites

- Sin ejecución: no se compiló, no se corrieron pruebas y no se abrió la app;
  no hay evidencia en vivo de portapapeles, galería ni de la acumulación real en
  disco. Todo lo «Comprobado» es lectura de código.
- No se revisó la implementación de Rune ni el comportamiento de `image` sobre
  límites de memoria; H7 y el detalle de `import_png` quedan como sospechas.
- No se tocaron registro, preferencias reales ni `LOCALAPPDATA` real. Los
  comandos propuestos para una verificación futura usarían un perfil aislado:

  ```powershell
  $env:LOCALAPPDATA = "$env:TEMP\opencode\full-07\LocalAppData"
  cargo test --locked batch::tests
  ```
