# FULL-11 · Historial y retención

- **Fecha:** 2026-12-09
- **Alcance:** revisión de solo lectura de `src/history.rs` (2 986 líneas) y
  `src/history_runtime.rs` (1 782 líneas), del cableado de retención en
  `src/ui.rs`, `src/view.rs`, `src/settings.rs`, `src/settings_view.rs`,
  `src/preferences.rs`, y de las afirmaciones de `docs/` y `packaging/`.
- **Método:** lectura completa de ambos módulos y contraste con los documentos.
  No se ejecutó `cargo`, build ni tests, ni se lanzó la app. No se tocó registro,
  preferencias reales ni datos del usuario.
- **Tipos:** **Comprobado** = el comportamiento se deduce de forma directa del
  código/documento citado (no se ejecutó). **Sospecha** = inferencia razonada
  que exigiría ejecución en Windows para confirmar.
- **Severidad:** Alta / Media / Baja / Informativa.

## Resumen

| # | Hallazgo | Tipo | Severidad |
|---|---|---|---|
| H-01 | La retención configurada sigue sin ser alcanzable desde la UI; los documentos dicen que se aplica | Comprobado | Alta |
| H-02 | Fijadas y lote no se protegen con leases `UsageKind`; solo hay una guarda gruesa en la UI, con carrera | Comprobado | Media |
| H-03 | `History::lease` no cuenta leases por id: con dos leases solapados, soltar uno libera la protección | Comprobado | Media |
| H-04 | La exclusividad «un servicio por raíz» usa una clave lexical, no la identidad del sistema de archivos | Sospecha | Media |
| H-05 | Sin marcador, `History::open` inicializa cualquier directorio y puede sobrescribir su `index.txt` | Comprobado | Media |
| H-06 | Si falla la reescritura del índice, se pierde el informe de lo ya borrado/importado | Comprobado | Media |
| H-07 | `max_entries = Some(0)` contradice su documentación y puede vaciar el historial | Comprobado | Baja (hoy) |
| H-08 | La vista previa por política no aplica las guardas por entrada que sí aplica la ejecución | Comprobado | Baja |
| H-09 | En Windows no se detectan hard links de los PNG | Comprobado | Baja |
| H-10 | `atomic_replace` puede borrar un temporal preexistente y se bloquea si el nombre colisiona | Comprobado | Baja |
| H-11 | Un id puede aparecer a la vez en `deleted_ids` y en `skipped` | Comprobado | Baja |

## Hallazgos

### H-01 · La retención configurada no llega a la vista previa de la UI

- **Tipo:** Comprobado.
- **Severidad:** Alta (funcionalidad anunciada inerte; no hay pérdida de datos).
- **Ubicación:** `src/ui.rs:2994-3004`, `src/view.rs:431-437`,
  `src/settings_view.rs:1680-1684`, `src/settings.rs:1262-1269`,
  `src/ui.rs:3143-3150`.
- **Evidencia:** el helper sí aplica la retención cuando no hay selección:
  `if selection.is_empty() { service.preview_retention(retention) } else {
  service.preview_delete(&ids) }` (`src/ui.rs:2999-3004`). Pero los dos únicos
  puntos de entrada que lo llaman están deshabilitados precisamente sin
  selección: el botón del panel exige `s.history_selected_count() > 0`
  (`src/view.rs:435`) y el de Ajustes exige `selected > 0`
  (`src/settings_view.rs:1683`, misma condición en `src/settings.rs:1268`).
  La acción de Ajustes lleva `history_selected_ids.clone()`
  (`src/settings.rs:1263-1265`), así que con selección vacía nunca se emite.
  El único test de esta ruta llama al helper directamente
  (`src/ui.rs:4512-4536`, `preview_history(&mut service, &BTreeSet::new(), …)`),
  saltándose el gating de los botones, por lo que pasa aunque la ruta de
  producción sea inalcanzable.
- **Contradicción documental:** `docs/plan.md:128` («retención aplicada al
  previsualizar… cerrado en código + pruebas»), `docs/pruebas.md:176-177`
  («la retención se aplica al previsualizar») y `docs/swarm-status.md:74-77`
  («la previsualización aplica la retención configurada»). El propio
  `HIST-RETENTION-01` ya avisaba de que `ui.rs` no estaba cableado
  (`docs/swarm/reports/HIST-RETENTION-01.md:81-84`); `UI-FIX-01:87-90` reconoce
  que el botón del panel sigue deshabilitado sin selección.
- **Impacto:** los límites de días/entradas/tamaño configurados en Ajustes no
  influyen en ninguna vista previa de la app. Solo funciona el borrado explícito
  de ids seleccionados. La API del servicio (`preview_retention`) sí funciona,
  pero es código muerto en producción.
- **Propuesta:** habilitar el botón de vista previa cuando el historial no esté
  vacío (con o sin selección) y mantener la selección explícita cuando exista;
  o añadir un botón separado «Aplicar retención». Añadir una prueba de la
  condición de habilitación/acción real, no solo del helper.

### H-02 · Fijadas y lote no se protegen con leases; la guarda es una foto con carrera

- **Tipo:** Comprobado.
- **Severidad:** Media.
- **Ubicación:** `src/history_runtime.rs:431-432`, `src/ui.rs:1107-1114`,
  `src/ui.rs:3013-3022`.
- **Evidencia:** la documentación de `preview_retention` afirma: «Las capturas
  fijadas o del lote activo se protegen con leases (`UsageKind::Pin`,
  `UsageKind::Batch`) mantenidos por quien las usa»
  (`src/history_runtime.rs:431-432`). En `src/ui.rs` no hay ninguna llamada a
  `.lease(`/`.lease_many(` (solo aparecen `release` de atajos); la única
  protección es `cleanup_guard(pins_open, batch_count)` en el momento de
  confirmar (`src/ui.rs:1110-1114`): si hay fijadas o lote, se rechaza la
  ejecución completa. Es una foto tomada en el hilo de UI antes de lanzar el
  worker: una fijada o captura de lote que aparezca después no se ve, y la
  ejecución no tiene leases que revalidar. Además la vista previa puede listar
  esas copias como candidatas (no hay `protected: Leased` para ellas).
- **Impacto:** la afirmación «protegidas por leases» es falsa en producción;
  `UsageKind` no se usa fuera de pruebas. La guarda evita el borrado mientras
  la foto sea válida, pero no es atómica con la ejecución y la vista previa
  miente sobre bytes liberables.
- **Propuesta:** mantener leases reales por id desde la vista previa hasta la
  ejecución (requiere mapear fijadas/lote a ids de historial, pendiente ya
  reconocido en `UI-FIX-01:80-90`), o bien documentar que la protección es la
  guarda y moverla al mismo hilo/operación que ejecuta (o sostenerla con un
  lease global). Mostrar las protegidas en el plan.

### H-03 · Dos leases del mismo id en `History` no se cuentan

- **Tipo:** Comprobado.
- **Severidad:** Media (la capa de servicio lo compensa; la API pública no).
- **Ubicación:** `src/history.rs:574-582`, `src/history.rs:1050-1068`,
  `src/history_runtime.rs:1151-1202`.
- **Evidencia:** `History::lease` inserta el id en un `BTreeSet<u64>`
  (`src/history.rs:577`) y `LeaseGuard::drop` lo elimina sin más
  (`src/history.rs:1062-1068`). Con dos `LeaseGuard` del mismo id, el primero
  que se suelta quita el id del conjunto y el segundo ya no protege nada.
  `HistoryService` sí lleva contador por id (`LeaseSlot { _guard, holders }`,
  `src/history_runtime.rs:1151-1202`), lo que confirma que el conteo era
  necesario.
- **Impacto:** cualquier consumidor directo de `History` (API pública y
  documentada como RAII) puede perder la protección antes de tiempo y permitir
  que una limpieza borre una copia aún en uso.
- **Propuesta:** contar leases en `History` (`BTreeMap<u64, usize>`) o entregar
  un token compartido por id; añadir prueba con dos leases solapados y soltar
  uno.

### H-04 · La exclusividad por raíz se basa en una ruta lexical, no en la identidad del sistema de archivos

- **Tipo:** Sospecha (razonamiento sobre semántica de rutas de Windows; no
  ejecutado).
- **Severidad:** Media.
- **Ubicación:** `src/history_runtime.rs:1088-1097`,
  `src/history_runtime.rs:1112-1136`, `src/history_runtime.rs:12-19`.
- **Evidencia:** `RootClaim` usa `identity_key`, que hace absoluta,
  normaliza `.`/`..` y pasa a minúsculas en Windows
  (`src/history_runtime.rs:1112-1146`). No canonicaliza ni usa identidad de
  archivo. En Windows, alias habituales del mismo directorio conservan claves
  distintas: `…\History.` (punto final que Win32 ignora), nombre corto 8.3
  (`HISTOR~1`), prefijo verbatim `\\?\C:\…`, o una unidad `subst`. Nada de eso
  es un reparse point, así que `History::open` no lo rechaza
  (`src/history.rs:140-175`).
- **Impacto:** podrían coexistir dos `HistoryService` sobre la misma raíz con
  dos registros de leases separados, que es exactamente lo que la exclusividad
  pretende evitar (`src/history_runtime.rs:12-19`). Una limpieza de un servicio
  no vería leases del otro. También habría dos planes con `root` distinto y
  tickets por servicio que podrían colisionar numéricamente.
- **Propuesta:** usar identidad real (canonicalizar la raíz existente y, en
  Windows, id de archivo por handle: volumen + índice) para la clave; si la raíz
  aún no existe, canonicalizar el padre. Añadir prueba con prefijo verbatim o
  nombre corto si el entorno lo permite.

### H-05 · Sin marcador, `History::open` inicializa cualquier directorio y puede sobrescribir su `index.txt`

- **Tipo:** Comprobado.
- **Severidad:** Media (requiere pasar un directorio ajeno como raíz; la app usa
  una raíz fija).
- **Ubicación:** `src/history.rs:20-24`, `src/history.rs:140-175`,
  `src/history.rs:158-162`, `src/history.rs:1661-1703`,
  `src/history.rs:450`, `src/history.rs:1028-1036`,
  `src/history.rs:1820-1849`.
- **Evidencia:** la documentación del módulo dice: «A missing/corrupt root
  marker is an error rather than a reason to touch an unknown directory»
  (`src/history.rs:22-24`). Sin embargo, `ensure_marker` crea el marcador cuando
  no existe (`NotFound` → `atomic_replace`, `src/history.rs:1694-1700`), y
  `History::open` llama después a `recover()` (`src/history.rs:173`), que
  reescribe el índice (`src/history.rs:450`, `1028-1036`) con un `rename` sobre
  el destino (`src/history.rs:1842`). Además, `open` crea `images/`,
  `metadata/` y `.tmp/` antes de validar el marcador
  (`src/history.rs:158-162`). Si el directorio ajeno ya tiene un `index.txt`,
  será reemplazado; si tiene `images/<n>.png` válido y `metadata/<n>.meta`, la
  recuperación puede reescribir el sidecar.
- **Impacto:** mutación de un directorio que no pertenece al historial (y
  posible pérdida de un `index.txt` ajeno) cuando el llamador se equivoca de
  ruta. No hay borrado, pero sí sobrescritura.
- **Propuesta:** inicializar solo si la raíz es nueva o está vacía; si existe
  contenido sin marcador, devolver error (o exigir una llamada explícita
  `init`). Validar el marcador antes de crear `images/metadata/.tmp`. Añadir
  prueba con un directorio que contenga `index.txt`.

### H-06 · Un fallo al reescribir el índice pierde el informe de lo ya hecho

- **Tipo:** Comprobado.
- **Severidad:** Media.
- **Ubicación:** `src/history.rs:551`, `src/history.rs:932-935`,
  `src/history_runtime.rs:331-352`.
- **Evidencia:** en `import_png`, el PNG y el sidecar ya se escribieron y
  sincronizaron; si `self.rewrite_index()?` falla (`src/history.rs:551`), la
  función devuelve `Err` aunque la entrada quedó persistida. En
  `execute_cleanup`, tras borrar archivos, `if removed_any {
  self.rewrite_index()?; } Ok(report)` (`src/history.rs:932-935`): si falla, se
  descarta el `CleanupReport` con los ids y bytes ya liberados. En
  `import_batch`, un `import_png` que falla así no añade ese id a `imported`
  (`src/history_runtime.rs:331-352`), por lo que el mensaje «copias ya
  importadas» omite una copia que sí existe.
- **Impacto:** el llamador recibe un error que no describe el estado real:
  reintentar la importación puede duplicar la copia; en la limpieza, el usuario
  no sabe qué se borró y la vista previa ya se consumió. Un fallo de índice es
  recuperable al abrir (`recover`), pero el informe inmediato miente.
- **Propuesta:** no descartar el informe: añadir el error de índice al
  `CleanupReport` (campo `index_error`) y devolverlo; en import, o bien
  deshacer únicamente los archivos creados por esa llamada antes de devolver el
  error, o bien devolver la entrada con un aviso de índice pendiente (y no
  invalidar vistas previas a medias). Añadir prueba forzando el fallo (p. ej.
  `index.txt` convertido en directorio) con directorios temporales aislados.

### H-07 · `max_entries = Some(0)` contradice su documentación

- **Tipo:** Comprobado.
- **Severidad:** Baja hoy (la UI nunca ofrece 0); Alta si se expusiera como
  «sin límite».
- **Ubicación:** `src/history.rs:1070-1085` (documento),
  `src/history.rs:673-681` (código), `src/preferences.rs:356-357`,
  `src/settings.rs:1148-1152`.
- **Evidencia:** el comentario del campo dice: «`Some(0)` means no excess by
  this criterion alone; it never adds candidates»
  (`src/history.rs:1075-1078`). El código hace lo contrario:
  `retained_target = max_entries.max(keep_latest)` y
  `excess = len.saturating_sub(retained_target)`; con `Some(0)` y
  `keep_latest = 0`, `excess = len` y selecciona todas las entradas
  seleccionables (`src/history.rs:673-681`). A través del servicio,
  `keep_latest` se eleva a 1 (`src/history_runtime.rs:858-864`), así que
  conserva solo la más reciente. Preferencias solo documenta `None` como «sin
  límite» (`src/preferences.rs:356-357`) y la UI no ofrece 0
  (`src/settings.rs:1148-1152`), pero el JSON acepta 0
  (`src/preferences.rs:2875-2882`) y el desplegable lo mostraría como
  «0 entradas» (`src/settings.rs:1359-1384`).
- **Impacto:** un valor 0 editado a mano puede provocar un borrado masivo del
  historial en la siguiente vista previa de retención (cuando H-01 se arregle),
  justo lo contrario de lo que sugiere el comentario.
- **Propuesta:** fijar una convención única. Recomendado: tratar 0 como
  desactivado (`None`) al convertir preferencias, o rechazarlo al cargar; si se
  quiere «conservar cero», corregir el documento y no ofrecerlo en UI. Añadir
  prueba con `Some(0)`.

### H-08 · La vista previa por política no aplica las guardas por entrada de la ejecución

- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Ubicación:** `src/history.rs:643-733`,
  `src/history.rs:605-615`, `src/history.rs:814-821`,
  `src/history.rs:1851-1916`.
- **Evidencia:** `preview_delete` comprueba cada id con
  `safe_scope_and_reparse_checks` antes de ofrecerlo
  (`src/history.rs:605-615`), pero `plan_cleanup` construye candidatos
  directamente desde `scan().entries` sin esas comprobaciones
  (`src/history.rs:717-725`). La ejecución sí las repite
  (`src/history.rs:814-821`), incluido el rechazo de PNG con varios hard links
  (`src/history.rs:1863-1872`).
- **Impacto:** la vista previa de retención puede anunciar candidatos y bytes
  que la ejecución rechazará (en plataformas con conteo de enlaces), es decir,
  un plan optimista. Es conservador para el borrado, pero engaña en la cifra.
- **Propuesta:** aplicar la misma guarda por entrada en `plan_cleanup` y mover
  las rechazadas a `protected` con `UnsafePath`; prueba con hard link.

### H-09 · En Windows no se detectan hard links

- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Ubicación:** `src/history.rs:42-43`, `src/history.rs:1774-1785`.
- **Evidencia:** `has_multiple_links` devuelve `metadata.nlink() > 1` solo en
  Unix; en el resto (`#[cfg(not(unix))]`) devuelve `false`
  (`src/history.rs:1774-1785`). La documentación matiza «hard-linked PNGs on
  platforms exposing link counts» (`src/history.rs:42-43`), pero Windows es la
  plataforma objetivo y expone el conteo (por ejemplo
  `std::os::windows::fs::MetadataExt::number_of_links` en toolchains recientes,
  o `GetFileInformationByHandle`).
- **Impacto:** la limpieza puede borrar el nombre de historial de un archivo con
  otro nombre enlazado. Borrar un hard link no destruye el contenido mientras
  quede otro nombre, por eso la severidad es baja, pero no se cumple la guarda
  que sí existe en Unix.
- **Propuesta:** implementar el conteo en Windows y añadir prueba con
  `fs::hard_link` (no requiere privilegios).

### H-10 · `atomic_replace` puede borrar un temporal preexistente y bloquea si el nombre colisiona

- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Ubicación:** `src/history.rs:1826-1847`; comparar con
  `src/history.rs:1799-1818`.
- **Evidencia:** el nombre temporal es determinista por proceso y contador:
  `.atomic-{pid}-{counter}` (`src/history.rs:1826-1827`). El contador empieza en
  0 en cada proceso y los PIDs se reutilizan; un temporal huérfano de un cierre
  anterior puede coincidir. `create_new` falla con `AlreadyExists`, y el bloque
  `if result.is_err() { let _ = fs::remove_file(&tmp_path); }`
  (`src/history.rs:1845-1847`) borra entonces el archivo preexistente, aunque
  esta llamada no lo creó. `write_new_file` sí distingue con la bandera
  `created` (`src/history.rs:1801-1817`).
- **Impacto:** un archivo desconocido en `.tmp` se elimina, incumpliendo la
  preservación de archivos desconocidos, y la operación de índice/recuperación
  falla hasta que el nombre quede libre.
- **Propuesta:** reintentar con el contador incrementado en `AlreadyExists`, y
  borrar el temporal solo si esta llamada lo creó (misma pauta que
  `write_new_file`).

### H-11 · Un id puede aparecer a la vez en `deleted_ids` y en `skipped`

- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Ubicación:** `src/history.rs:895-929`.
- **Evidencia:** tras un `remove_file` correcto del PNG se hace
  `report.deleted_ids.push(id)` y `bytes_freed += …`
  (`src/history.rs:895-900`). Si después falla el borrado del sidecar, se añade
  también `CleanupSkip { id, reason: MetadataRemoveFailed, … }`
  (`src/history.rs:913-929`). En `src/ui.rs:1164-1175` se cuentan ambos campos
  sin distinguir que el skip es solo de metadatos.
- **Impacto:** el resumen puede decir «1 borrada, 1 omitida» para la misma
  entrada; un consumidor que trate «skipped» como «nada borrado» se equivoca.
- **Propuesta:** separar `metadata_retained: Vec<u64>` (o un detalle por id) del
  `skipped` de entradas no borradas; ajustar el texto de UI y añadir prueba
  (en Windows basta marcar el sidecar como solo lectura tras la vista previa).

## Observaciones menores (Informativo)

- **O-01 · Extensiones en mayúsculas.** `numeric_ids` compara
  `path.extension() == Some(extension)` de forma sensible a mayúsculas
  (`src/history.rs:2066`). En Windows, `1.PNG` queda invisible para listado y
  limpieza (se preserva, pero no se informa). Propuesta: comparación ASCII
  insensible a mayúsculas.
- **O-02 · Fechas irrecuperables = 0.** Una entrada recuperada sin mtime obtiene
  `created_unix_ms = 0` (`src/history.rs:110-111`, `423`,
  `2136-2143`) y la retención la ordena como la más antigua
  (`src/history.rs:648`), por lo que es la primera candidata por edad.
  Propuesta: proteger las de fecha desconocida o marcarlas.
- **O-03 · Coste de `scan`.** Cada listado, búsqueda, vista y vista previa
  decodifica todos los PNG y calcula CRC (`src/history.rs:1311-1375`);
  `recover` escanea dos veces (`src/history.rs:450-451`). No es un fallo, pero
  la retención se vuelve O(bytes totales) por previsualización. Propuesta:
  cachear verificación por (id, longitud, mtime) o documentar el coste.
- **O-04 · Versión no soportada tras abrir.** `ensure_marker` distingue
  `UnsupportedVersion` al abrir (`src/history.rs:1673-1687`), pero
  `check_layout` solo compara la primera línea y devuelve `Corrupt`
  (`src/history.rs:958-967`). Propuesta: compartir el parseo.
- **O-05 · `index_rebuilt` siempre `true`.** `RecoveryReport.index_rebuilt` se
  fija a `true` aunque el índice ya fuera correcto (`src/history.rs:460-467`).
  Es un campo engañoso; propuesta: comparar antes de reescribir.
- **O-06 · Abrir siempre escribe.** `History::open` → `recover()` →
  `rewrite_index()` se ejecuta aunque nada haya cambiado
  (`src/history.rs:173`, `450`, `1028-1036`). Un `index.txt` de solo lectura o
  bloqueado hace fallar la apertura aunque la lectura sería posible.

## Veredicto por área

| Área | Veredicto |
|---|---|
| Retención por días | Aritmética correcta y sin desbordamiento (`u32` días × `DAY_MS` cabe en `u64`); `>=` y saturación ante reloj hacia atrás. Correcta, pero inalcanzable desde UI (H-01). |
| Retención por entradas | Selección de las más antiguas no protegidas; conserva `keep_latest` y leases; puede quedar por encima del tope si hay protegidas. Documentación de 0 incorrecta (H-07). |
| Retención por tamaño | Cuenta bytes verificados; puede no alcanzar el presupuesto si lo protegido ya lo supera (documentado). Selección O(n²) sobre entradas. |
| Leases `UsageKind` | El servicio cuenta por id y la ejecución revalida; `History` directo no cuenta (H-03); la UI no usa leases (H-02); `UsageKind` no influye en la lógica. |
| Vista previa vs borrado real | Sólido: rutas del plan son informativas, la ejecución deriva `<id>.png`/`<id>.meta`, comprueba raíz, alcance canónico, reparse, lease, sidecar, checksum, bytes y dimensiones antes de borrar. Huecos en H-08 y H-11. |
| Guardas | Raíz permitida (Clipboard prohibido), reparse/junction, alcance canónico, checksum, lease. Hard links solo Unix (H-09). |
| Atomicidad | Importación: `create_new` + `sync_all` + índice con rename atómico. Limpieza: no transaccional (PNG y luego sidecar) con informe parcial; fallo de índice pierde el informe (H-06). |
| Recuperación de corrupción | No destructiva en general: conserva PNG corruptos, sidecars huérfanos, versiones no soportadas y archivos desconocidos; reconstruye índice/sidecar verificados. Excepción: inicialización de directorios ajenos sin marcador (H-05). |
| Pruebas | Buena base de seguridad (plan forjado, checksum cambiado, lease posterior, corrupción parcial, conversión de retención). Faltan los casos de la sección siguiente. |

## Pruebas

### Cobertura existente relevante

- `explicit_cleanup_removes_only_matching_history_copies_not_originals_exports_or_unknowns`
  (`src/history.rs:2496`): alcance del borrado.
- `forged_or_stale_plan_paths_cannot_escape_history_scope`
  (`src/history.rs:2780`): las rutas del plan no dirigen el borrado.
- `cleanup_rechecks_checksum_metadata_and_history_copy_validity`
  (`src/history.rs:2760`): revalidación.
- `leases_block_preview_and_execution_including_leases_acquired_after_preview`
  (`src/history.rs:2721`): lease posterior a la vista previa.
- `policy_max_entries_and_total_bytes_choose_only_oldest_unprotected_verified_history`
  (`src/history.rs:2580`) y `policy_keep_latest_protects_newest_and_preserves_the_first_reason`
  (`src/history.rs:2622`): selección de política.
- `retention_preview_respects_pinned_and_batch_leases_and_reports_removals`
  (`src/history_runtime.rs:1680`) y
  `retention_preview_applies_age_and_size_limits_with_keep_latest`
  (`src/history_runtime.rs:1743`): retención en el servicio.
- `history_preview_without_selection_plans_retention_instead_of_deleting`
  (`src/ui.rs:4512`): helper, **no** el gating de botones (ver H-01).

### Huecos concretos

1. **Gating real de la UI:** que el botón de vista previa esté habilitado sin
   selección cuando hay historial, o que exista una acción separada de
   retención. Hoy el test llama al helper directamente.
2. **Leases por id en `History`:** dos leases del mismo id, soltar uno y
   comprobar que la limpieza sigue bloqueada (H-03).
3. **Exclusividad por raíz:** `HistoryService::open` dos veces la misma raíz →
   `AlreadyOpen`, y permitido tras soltar; con alias de ruta en Windows (H-04).
   No hay ningún test de `AlreadyOpen` en el árbol.
4. **`max_entries = Some(0)`** (y `max_age_days = Some(0)` /
   `max_total_mb = Some(0)`) para fijar la semántica (H-07).
5. **Hard links:** vista previa y ejecución en Unix, y el conteo en Windows
   (H-08/H-09).
6. **Fallo de reescritura del índice:** importar y limpiar con `index.txt`
   inutilizable; comprobar informe y estado en disco (H-06).
7. **Directorio ajeno sin marcador:** abrir un directorio con `index.txt` y
   comprobar que no se modifica (H-05).
8. **Fallo de borrado de metadatos:** comprobar que el id no se presenta como
   totalmente borrado (H-11).
9. **Invalidación de vistas previas:** vista previa → importación/reparación →
   ejecutar la vista antigua debe dar `PreviewNotIssued` (el flujo existe en
   código, sin prueba).
10. **Contador de leases del servicio:** dos `HistoryLease` del mismo id y
    soltar uno (el `LeaseRegistry` lo soporta, sin prueba).
11. **Temporales huérfanos:** colisión de `.atomic-<pid>-<n>` (H-10).

## Comandos propuestos (no ejecutados)

Con `LOCALAPPDATA` aislado para no acercarse a datos reales:

```powershell
$env:LOCALAPPDATA = "$env:TEMP\opencode\capturador-full11-localappdata"
cargo test --locked history
cargo test --locked history_runtime
cargo test --locked ui::tests
```

Las pruebas de historial ya usan `%TEMP%\opencode` y borran sus directorios
(`src/history.rs:2220-2250`, `src/history_runtime.rs:1219-1251`). Para una
prueba manual de retención, abrir la app con ese `LOCALAPPDATA` aislado y un
historial sintético; no usar el `%LOCALAPPDATA%\Capturador` real.

## Límites del informe

- No se ejecutó nada: «Comprobado» significa deducido del código citado, no
  reproducido en una máquina.
- H-04 depende de la semántica de alias de rutas de Windows; H-09 depende del
  toolchain. Ambos requieren una prueba real para cerrarse.
- `packaging/` no contiene lógica de retención; el desinstalador no borra los
  datos de usuario del historial, lo cual está documentado en
  `packaging/impr-pant-guia.txt:25` y no es un defecto de este alcance.
