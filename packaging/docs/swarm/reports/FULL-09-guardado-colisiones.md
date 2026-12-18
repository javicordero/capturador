# FULL-09 · Guardado y colisiones

Fecha 2026-12-09. Revisión de **SOLO LECTURA**: no se modificó código, configuración ni
documentación; el único archivo escrito es este informe. **No se ejecutó cargo, build ni
tests, y no se lanzó la app.** No se tocó el registro real, las preferencias reales ni
carpetas del usuario.

Para confirmar un mecanismo Win32 (nombres con `:`), se usó una sonda aislada por
PowerShell/P-Invoke en `%TEMP%\opencode\save09-probe*`: creó archivos solo ahí y los borró
al terminar. No tocó el repositorio ni datos del usuario. Las conclusiones de código no
dependen de esa sonda; se indica cuáles sí.

Alcance revisado:

- `src/save_flow.rs` completo (1432 líneas: motor, `DiskFs` y pruebas).
- Usos y duplicados de la regla: `src/batch.rs` (`collision_name`, `save_one`,
  `save_many_report`, `save_many`, `Store::record`, `Store::import_png`),
  `src/ui.rs` (`save`, `save_paths`, `save_batch_to_history`,
  `restore_history_selection`, `quit`), `src/hotkeys.rs` (`unique_png_path`,
  `plan_batch`, `on_trigger`), `src/naming.rs` (límite de nombre) y
  `src/history_runtime.rs` (importación del lote al historial).
- `docs/plan.md`, `docs/pruebas.md` (M-03), `docs/ajustes.md`, `docs/fase-1.md` y
  `packaging/` (`capturador.iss`, `README.md`).
- Contexto contrastado con el código de hoy: `REV-04-guardado.md`,
  `SAVE-SUFFIX-01.md`. No se reutiliza ninguna afirmación sin comprobarla.

## Resumen

- **Sin defecto importante completamente comprobado.**
- **1 media condicionada:** `batch::save_one` no valida el nombre final; un nombre con
  `:` escribe el PNG en un *alternate data stream* invisible y devuelve éxito. El
  mecanismo está comprobado con la sonda; falta confirmar que el diálogo nativo permita
  escribir `:`.
- **10 menores:** confirmación de reemplazo que la app no cumple; `save_flow` sin
  consumidor; planificador muerto de `hotkeys` con sufijo `(2)`; límite 255 sin reserva
  para el sufijo; salida de la app a mitad de guardado; errores parciales sin detalle;
  parciales perdidos al importar al historial; errores silenciados al restaurar del
  historial; `Store::record` sin reintento; documentación de autoguardado retirado.
- La no-sobrescritura de la ruta real está bien resuelta (`create_new` + sufijos
  case-insensitive). El problema no es pisar archivos, sino **lo que se informa** y
  **qué motor está probado**.

## Hallazgos

### 1 · media (importante si el diálogo permite `:`) · mecanismo Comprobado, alcance Sospecha · Un nombre con `:` guarda el PNG en un stream invisible y se informa éxito

- **Dónde:** `src/batch.rs:285-299` (`add_png_extension`) y `src/batch.rs:348-383`
  (`save_one`). Contraste: `src/save_flow.rs:464-513` (`validate_name`) **sí** rechaza
  `:` y nombres reservados, pero ese motor no se usa.
- **Evidencia:** `save_one` solo fuerza `.png`; no valida el componente final antes de
  `create_new`. Sonda Win32 aislada en `%TEMP%`:
  - `GetFileAttributesExW("…\base2.txt:flujo2.png")` → `false`, error 2 (la ruta no
    existe para la consulta de atributos que usa `is_occupied`/`symlink_metadata`).
  - `CreateFileW(..., GENERIC_WRITE, CREATE_NEW)` sobre esa misma ruta → **éxito**;
    `WriteFile` de 3 bytes → **éxito**.
  - Después, `Get-Item -Stream *` lista `:$DATA, flujo2.png`; el archivo visible
    `base2.txt` sigue midiendo 4 bytes y el PNG no aparece en Explorer.
  - Con `noexiste:flujo.png` se creó un archivo visible `noexiste` de **0 bytes** y el
    PNG quedó en su stream.
  - `NUL.png` y `CON.png` se crearon como archivos normales de 3 bytes en este Windows;
    no hay pérdida por dispositivo aquí, pero `save_flow` los rechaza y `batch` no:
    la validación es inconsistente.
- **Riesgo:** la UI mostraría «Guardada: …\noexiste:flujo.png», el usuario no encuentra
  el PNG y, al borrar el archivo base de 0 bytes, el stream desaparece con él; muchas
  copias de seguridad y herramientas ignoran los streams.
- **Alcance:** Sospecha: depende de que el nombre llegue con `:` (el usuario lo escriba
  en el diálogo «Guardar como» o un futuro export del historial, documentado en
  `history_runtime.rs:520-522`). La API `save_one` es pública y no se defiende.
- **Propuesta:** reutilizar `save_flow::validate_name` (moverla a `batch` o `naming`) en
  `save_one` antes de abrir, también para el nombre del lote. Rechazar `:` explícitamente
  y los nombres reservados, con pruebas `a:b.png`, `NUL.png`, `CON (1).png`.

### 2 · menor · Comprobado por código (no se abrió el diálogo) · El diálogo «Guardar como» confirma un reemplazo que la app nunca hace

- **Dónde:** `src/ui.rs:2821-2840` (opciones del diálogo) y `2841-2861` (guardado);
  `src/batch.rs:353-360` (siempre sufija, nunca reemplaza).
- **Evidencia:** `IFileSaveDialog` de Windows conserva por defecto
  `FOS_OVERWRITEPROMPT`. Rune obtiene `base = dialog.GetOptions()` y solo añade
  `FOS_FORCEFILESYSTEM`/`FOS_DONTADDTORECENT`
  (`rune a32440d crates/rune/src/file_dialog/windows.rs:45-64,356-358`); su propia prueba
  exige conservar `FOS_OVERWRITEPROMPT` (`windows_tests.rs:61-62`). La app no pasa
  ninguna opción para quitarlo (`FileDialogOptions` no lo expone). Si el usuario elige
  un archivo existente, Windows pregunta «¿Reemplazar?», pero `save_one` escribe
  `nombre (1).png` y deja el original intacto.
- **Riesgo:** la confirmación del usuario no significa nada; no hay pérdida (el original
  se conserva), pero el diálogo miente y el resultado difiere del gesto.
- **Propuesta:** mantener la no-sobrescritura (es el invariante correcto) y (a) pedir a
  Rune una opción para quitar `FOS_OVERWRITEPROMPT`, o (b) cambiar el mensaje para que
  diga «no se reemplazó; se guardó como …» y documentarlo. Nunca borrar el anterior.

### 3 · menor · Comprobado · `save_flow` no tiene consumidor: tres motores y el probado no es el usado

- **Dónde:** `src/main.rs:66-68` (`#[allow(dead_code)] mod save_flow`),
  `src/save_flow.rs:47-54` (lo declara) y `src/ui.rs:2848-2855` (guardado real con
  `batch::save_one`/`save_many`).
- **Evidencia:** ningún código de `src/` llama a `save_flow::run`; solo aparecen su
  archivo y `main.rs` (grep de `save_flow`). Sus pruebas cubren informe por archivo,
  cancelación, reserva de nombres dentro del lote y validación de nombre, garantías que
  la ruta real no tiene. `docs/plan.md:129` ya anota la unificación del sufijo, pero no
  que las demás garantías sigan solo en el motor muerto.
- **Propuesta:** integrarlo en `ui.rs` según el contrato de `SAVE-SUFFIX-01`, o retirarlo
  (`main.rs` + archivo). Mientras tanto, portar a `batch` lo que sea de seguridad
  (validación de nombre, informe por archivo) y no contar sus pruebas como cobertura
  de producción.

### 4 · menor · Comprobado · `hotkeys` mantiene un planificador de guardado muerto que salta ` (1)`

- **Dónde:** `src/hotkeys.rs:1116-1160` (`unique_png_path`), `1206-1250`
  (`plan_batch`), `963-998` (`on_trigger`) y contrato en `22-31`.
- **Evidencia:** el bucle empieza en 2 (`for attempt in 2..=MAX_NAME_ATTEMPTS`), así que
  con `captura.png` ocupado propone `captura (2).png`, saltándose ` (1)`; la prueba
  `unique_path_suffixes_until_free` lo consolida. El comentario dice «como en
  `save_flow::with_suffix`», pero `save_flow` empieza en ` (1)` (`save_flow.rs:409-410`
  delegando en `batch.rs:330-338`). Además, `plan_batch` y `on_trigger` no tienen
  consumidor: `ui.rs` despacha el atajo con `shortcut_action_for` y `s.save`
  (`ui.rs:2785-2799,3609-3621`).
- **Propuesta:** borrar el planificador muerto o reescribirlo sobre
  `batch::collision_name` (primer sufijo ` (1)`) y la validación de `naming`; corregir el
  contrato del módulo.

### 5 · menor · Comprobado por código · El límite de 255 no reserva espacio para el sufijo de colisión

- **Dónde:** `src/naming.rs:26-31,318-319,360-369`; `src/save_flow.rs:409-413`;
  `src/batch.rs:353-361`.
- **Evidencia:** `naming` acepta exactamente 255 unidades UTF-16 contando `.png`. Al
  colisionar, `collision_name` inserta ` (n).png` y el nombre supera 255. En
  `save_flow`, `validate_name(&name)?` devuelve `Err` y aborta esa captura (el `?` corta
  el bucle); en `batch`, `create_new` falla con `ERROR_FILENAME_EXCED_RANGE` y se informa
  el error. En ambos casos un guardado posible se convierte en fallo.
- **Propuesta:** reservar en `naming` el espacio del sufijo máximo o truncar el tallo al
  sufijar conservando `.png`; prueba con nombre de 255 y colisión.

### 6 · menor · Sospecha · Salir de la app a mitad de guardado puede dejar un PNG truncado con nombre definitivo

- **Dónde:** `src/ui.rs:1833-1841` (`quit` no mira `busy` ni espera hilos);
  `src/batch.rs:358-379` y `src/save_flow.rs:531-555` (se abre el **nombre final** con
  `create_new`, se escribe y se hace `sync_all`).
- **Evidencia:** el borrado del archivo parcial (`batch.rs:371`) solo ocurre si el error
  se devuelve normalmente. Si el proceso termina mientras el worker
  `capturador-save` escribe (Quit de la bandeja, cierre de sesión, fin de proceso), el
  archivo queda con el nombre definitivo y los bytes ya volcados, posiblemente
  truncados. `quit` no comprueba `busy`; el worker es un `std::thread` detached y Rune
  cierra el bucle sin conocerlo. No se reprodujo.
- **Propuesta:** escribir a un temporal único, `sync_all`, y renombrar al nombre libre
  sin reemplazo (patrón ya usado en `preferences.rs:1708-1732` e
  `history.rs:1831-1846`), o bloquear/esperar el cierre mientras haya guardado en curso
  (`on_quit`). El rename también elimina la carrera de borrar por ruta después de soltar
  el handle.

### 7 · menor · Comprobado · Los errores parciales del lote pierden el detalle y la UI descarta las rutas guardadas

- **Dónde:** `src/batch.rs:386-405` (`SaveManyReport`), `410-429`
  (`save_many_report`) y `src/ui.rs:2852-2860`.
- **Evidencia:** el informe guarda `failed: usize` y un solo `error`
  (`get_or_insert`): los demás motivos se pierden. En la rama `Err`, `ui.rs` usa solo el
  texto y descarta `saved`, aunque esos PNG existen: el usuario ve «Guardado parcial:
  1/2 PNG…» pero no qué ruta quedó. En éxito con colisiones, el mensaje solo dice
  cuántos y la carpeta, no qué archivos se renombraron.
- **Propuesta:** `failed: Vec<(PathBuf, String)>`; conservar y mostrar `saved` en el
  parcial; prueba con dos fallos de motivos distintos.

### 8 · menor · Comprobado · Guardar el lote en el historial pierde el parcial y duplica al reintentar

- **Dónde:** `src/ui.rs:801-843` (bucle `824-829`, mensaje `833-836`);
  `src/history_runtime.rs:325-375,929-952`.
- **Evidencia:** `service.import_png(path)?` aborta y `imported` se descarta al devolver
  `Err`: el mensaje «Historial: {error}» no dice cuántas se guardaron. Las ya importadas
  permanecen; reintentar importa otra vez todas (sin deduplicación, ver T-14), así que se
  duplican las que sí entraron. `HistoryService` ya tiene `import_batch` (error con ids
  importados) e `import_batch_report` (resultado por captura), sin llamadores de
  producción.
- **Propuesta:** usar o adaptar `import_batch_report`; mostrar «N/M importadas; primer
  error: …»; en reintentos, saltar las ya importadas (checksum/ruta) o avisar de los
  duplicados.

### 9 · menor · Comprobado · Restaurar del historial al lote ignora en silencio los errores de copia

- **Dónde:** `src/ui.rs:980-986` (copia) y `988-1017` (mensaje).
- **Evidencia:** `if let Ok(capture) = store.import_png(&restored.bytes)` descarta el
  `Err`; `failed` solo cuenta los fallos del historial (`report.failed`). Si todos
  fallan al copiar al lote, el mensaje puede ser «0 copias recuperadas al lote.» sin
  causa, o un parcial sin avisar. La copia del historial no se toca (no hay pérdida del
  original), pero el usuario no sabe por qué no se recuperó.
- **Propuesta:** contar y agregar los errores del almacén al informe, con motivo;
  prueba con fallo de `import_png` simulado.

### 10 · menor · Comprobado por código (impacto condicional) · `Store::record` no reintenta el nombre y descarta la captura ante un fallo de escritura

- **Dónde:** `src/batch.rs:168-209` (`record`) y `src/ui.rs:2622-2666` (worker de captura).
- **Evidencia:** `record` incrementa el serial e intenta `create_new` una sola vez; si el
  nombre está ocupado o la escritura falla, devuelve `Err` y el worker muestra
  `capture_failed`: la región RGBA se descarta, sin reintento ni copia alternativa.
  `import_png` (`batch.rs:238-270`) sí salta nombres ocupados. El nombre ocupado es
  improbable (directorio único + serial), pero un disco lleno o un permiso denegado sí
  es plausible y la captura se pierde.
- **Propuesta:** reintentar nombres como `import_png` y, ante error de escritura,
  conservar el RGBA para reintentar u ofrecer otro destino antes de descartarlo.

### 11 · menor · Comprobado · `docs/ajustes.md` sigue documentando el autoguardado retirado

- **Dónde:** `docs/ajustes.md:22` («Capturas guardadas | La carpeta que elijas para el
  autoguardado»), `160-171` («Autoguardado», «Carpeta de autoguardado»);
  `docs/fase-1.md:32`; contraste en `src/preferences.rs:84-85,208-229` (los campos
  `autosave_*` se reconocen y se descartan) y la ausencia del módulo `autosave`.
- **Evidencia:** el autoguardado se retiró y sus textos se prohíben con pruebas
  anti-regresión, pero el manual de usuario sigue prometiéndolo. `DOCS-REMOVE-01` no
  menciona `ajustes.md`.
- **Propuesta:** quitar esas filas/secciones y describir el guardado actual (Ctrl+S,
  atajo global, sufijos, historial).

## Verificado correcto

- **Nunca se sobrescribe en las rutas reales:** `create_new` en `batch::save_one`
  (`batch.rs:358`), `Store::record` (`183-187`), `Store::import_png` (`244-248`) y
  `save_flow::DiskFs` (`save_flow.rs:532`); el sufijo se aplica ante colisión y el
  archivo previo se conserva (pruebas `batch.rs:705-722`,
  `save_flow.rs:878-905,1371-1407`).
- **Sufijo antes de la extensión final y regla única:** `batch::collision_name`
  (`batch.rs:323-338`); `save_flow` delega (`save_flow.rs:451-458`); primer sufijo
  ` (1)` en la ruta real.
- **Reserva dentro de un mismo lote:** `save_flow` no confía solo en el disco
  (`save_flow.rs:283,409-425`; prueba `946-974`).
- **Case-insensitive como Windows:** comparación por clave en minúsculas y
  `create_new` como árbitro final (`batch.rs:330-338,358`; prueba
  `save_flow.rs:976-993`).
- **Un error por archivo no aborta el resto:** `save_many_report` (`batch.rs:410-429`) y
  `save_flow::run` (`save_flow.rs:296-299`).
- **Mensaje honesto en lote:** distingue «no se guardó ninguno» de «Guardado parcial:
  n/m» (`batch.rs:444-456`; prueba `743-751`).
- **Cancelar conserva lo ya guardado y no borra nada** (`save_flow.rs:20-25`;
  prueba `1126-1180`).
- **`sync_all` antes de informar éxito:** `batch.rs:363-368`, `save_flow.rs:539-544`,
  `batch.rs:192-197,250-256`.
- **Empaquetado:** el instalador usa `AppMutex` para no reemplazar el `.exe` en uso
  (`packaging/capturador.iss:54-60`; `packaging/README.md:228`). Sin hallazgos de
  colisión/sobrescritura en `packaging/` para este alcance.

## Pruebas faltantes (propuestas)

- `batch::save_one`: `Occupied` devuelto por `create_new` después de que `exists`
  dijera libre (carrera); nombre de 255 con colisión; colisión real case-insensitive en
  `%TEMP%`; destino inexistente o que es un archivo; nombre con `:`/reservado.
- `save_many`: dos fallos con motivos distintos (qué se conserva en el mensaje); éxito
  con sufijos (qué rutas se anuncian).
- `save_flow`: agotar `MAX_SUFFIX_ATTEMPTS`; colisión real en `DiskFs` (mayúsculas);
  `write_new` con `Occupied` intermitente.
- `ui`: mensajes de `save_paths` (archivo único, lote completo, parcial, cancelado);
  `save_batch_to_history` con fallo en la tercera de cinco; `restore_history_selection`
  con `import_png` fallando; salida con guardado en curso.

## Pendiente / notas

- M-03 sigue pendiente de validación manual (`docs/plan.md:88-95`,
  `docs/pruebas.md:451-515`); con `LOCALAPPDATA` aislado se puede probar sin tocar el
  perfil real.
- `REV-04-guardado.md` #6 (límite 255) y la nota de `SAVE-SUFFIX-01` sobre `hotkeys`
  siguen vigentes; este informe los confirma contra el código actual y añade el hueco de
  validación de `batch::save_one`.
- No se ejecutaron pruebas: los recuentos de la suite no se reclaman aquí.
