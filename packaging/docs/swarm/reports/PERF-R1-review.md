# PERF-R1 · Revisión independiente de cierre de la ronda de rendimiento

- **Fecha:** 2026-12-12 · **Rama:** `main` (Windows 11) · **Rango:** `7b63569..HEAD` (`47af9e8`).
- **Ámbito:** revisión crítica de los 13 commits, de los informes `PERF-*` y de la
  documentación actualizada (`docs/plan.md`, `docs/pruebas.md`,
  `docs/swarm-status.md`, `docs/lecciones-ecosistema.md`, todavía sin commitear).
  Solo lectura salvo este informe. Sin commits ni push.
- **Comprobaciones ejecutadas:** `git log/diff/status`, `cargo check --locked
  --all-targets` (exit 0, 0 avisos), `cargo test --locked` (1093/0/13) y
  `cargo test --locked -- --ignored --list` (13).

## Veredicto

**APROBADO.** No hay hallazgos bloqueantes ni mayores. Hay **3 menores** (uno de
comportamiento de borde en la UI del historial y dos de documentación/comentario) y
**5 notas**. El código de la ronda no introduce carreras, deadlocks, fugas de leases o
tickets, desbordes de contabilidad ni pérdida de datos que haya podido demostrar; la
documentación es coherente con los informes salvo los matices indicados.

## 1. Alcance: qué cambió

```
git rev-list --count 7b63569..HEAD  ->  13
```

- **13 commits** = 11 de código/arnés + 2 documentales (`586b844`, `47af9e8`).
  `git log --reverse --name-only` reparte los 48 archivos entre esos commits y no
  muestra ningún archivo ajeno a lo documentado en `PERF-I1.md` §6 e `PERF-I2.md` §5.
- `Cargo.toml` y `Cargo.lock` **sin cambios** en el rango; la revisión de Rune sigue
  siendo `a32440d`. No hay dependencias nuevas.
- `unsafe` añadido: solo en `platform/capture/windows/gdi.rs`,
  `platform/capture/windows/overlay.rs` y `platform/windows/clipboard.rs`, todos
  dentro de la envoltura Win32 con `#[allow(unsafe_code)]`. Nada nuevo fuera de ella.
- **Sin código sin commitear:** el árbol de trabajo solo tiene la documentación de D1
  (4 archivos modificados) y los informes/borradores sin rastrear. La suite que ejecuté
  es exactamente la del código de HEAD.

## 2. Revisión por área

### Galería (`b6c2b6e`)
**Sin hallazgos.** `can_move` en O(n·log m) se contrasta con la implementación de
referencia en un test exhaustivo por subconjuntos (incluidos ids repetidos) y con
5000 ítems: es equivalente a clonar, mover y comparar. El top-k con
`select_nth_unstable_by` + `truncate` conserva el mismo conjunto que ordenar y cortar
porque la clave incluye el id (sin empates). El memo por id + (ruta, fecha,
dimensiones, idioma) refresca el pie por minuto y tiene tope de 512 entradas. Con la
galería oculta, `is_selected` filtra los ids fuera del lote mientras `prune_pending`
está activo y la reconciliación se hace al mostrarse (`set_window_visible` invalida
`synced`), sin cambiar lo observable.

### Portapapeles (`2802637`)
**Sin hallazgos de comportamiento** (salvo la nota N-3). Una sola lectura alimenta el
decode y el bloque `PNG`; el `CF_DIB` se construye desde RGB8 nativo y el `CF_DIBV5`
se deriva del DIB ya materializado, con los píxeles decodificados ya soltados. Los
tests comparan el V5 derivado con el directo en anchos con relleno y el DIB desde RGB
con el DIB desde RGBA.

### Historial y verificación PNG (`02c8a3d`)
**Un menor (M-1).** `read_entry_with_png` usa `read_verified`: metadatos y bytes
salen de la misma lectura, con CRC global y dimensiones contrastadas contra el
sidecar, sin TOCTOU de dos lecturas. El verificador compartido comprueba longitudes
con checked, CRC por chunk, IEND final y datos sobrantes. M-1: `inspect_png` ya no
decodifica píxeles, así que la **importación** al historial acepta ahora un PNG con
contenedor íntegro y zlib dañado (antes lo rechazaba al decodificar). La lectura y el
escaneo ya tenían el contrato estructural; `PERF-I1.md:117` dice «es el mismo
contrato que ya tenía el historial», cierto para leer/escanear pero no para importar.
La documentación de la ronda solo nombra el riesgo para el `import_png` del lote
(`swarm-status.md:500`), no para el historial.

### Combinar y lote (`f0bade5`)
**Sin hallazgos.** El streaming retiene una entrada (vertical/horizontal) o una fila
de cuadrícula; la salida se reserva exacta y se escribe una vez (horizontal es el
único zero-fill). `append_row` RGB→RGBA fija alfa 255 y no toca más píxeles de los
pedidos. `check_operation_budget` corre después de `check_raster`: como cada entrada
tiene dimensiones ≤ las de la salida, su `w*h*4` no puede desbordar `u64` si la
salida no lo hizo; la suma de fila usa `saturating_add` y el pico `checked_add`.
`Store::import_png` valida cabecera + contenedor antes de escribir nada y el test
fija el contrato nuevo (CRC de IDAT roto se rechaza; zlib dañado se acepta).

### Pin (`43f25c1`)
**Sin hallazgos de corrección; nota N-1.** La admisión con `Condvar` y permiso RAII
se libera también en error y pánico; los que esperan son workers ya lanzados, y no se
retiene el lock de caché ni el de estado mientras se espera (el orden cache→state es
consistente en `land`, `release_lease` y `enforce_budget`; `request` suelta el estado
antes de `spawn`). `is_current` antes de decodificar evita trabajo cancelado y
`land` descarta resultados viejos. `decode_preview` suelta el original (el
`thumbnail` ya es propio) antes de convertir a RGBA. N-1: como toda entrada retenida
tiene al menos un lease (`release_lease` la retira al llegar a 0), `enforce_budget`
no desaloja nada en producción (solo con `max == 0`); `MAX_DECODED_PREVIEWS` ya no
acota la memoria con N pins abiertos. Es deliberado y se declara como superación a
propósito, pero el nombre «presupuesto» puede leerse como un tope efectivo que ya no
actúa.

### Arnés de benchmarks (`a499644`)
**Sin hallazgos.** Los 7 benchmarks nuevos son `#[ignore]`, usan datos sintéticos y
directorios temporales, y no tocan portapapeles real, registro ni preferencias.
`git diff a499644 HEAD -- src/perf_bench.rs` está **vacío**: el arnés es idéntico en
`old` y `new`, como exige el A/B. Los benchmarks miden trabajo lógico (no layout ni
pintado de Rune), limitación ya declarada en `PERF-AFTER-2.md` §6.

### Miniaturas (`7fe791c`)
**Un menor (M-2).** La contabilidad es `w*h*4` deduplicada por `Image::id`, 0 para
pendientes/fallidas; hay tope de bytes además del de entradas; el panel protege las 5
de la tira y el aviso las tarjetas vivas; un sync idéntico no re-decodifica lo
desalojado y `trim` encoge los mapas. M-2: `toast/thumbs.rs:162` y
`swarm-status.md:424` hablan de «LRU» / «de la más antigua a la más reciente», pero
`evict_thumbs` recorre `HashMap::keys()` sin ninguna marca de recencia. La
protección de lo visible es real; el orden no existe. Nota adicional: el presupuesto se
reaplica en `sync`/cambio de escala, así que una decodificación que termina después
puede superar el tope hasta el siguiente sync (el tope de entradas sigue acotando).

### Arranque (`26a7b08`)
**Sin hallazgos.** Las marcas distinguen `on_ready` del primer frame real
(`primer_frame_real`) y el alias legado se escribe al final; el volcado `[marks]`
atribuye GPU/Rune/Capturador. La bandeja y `sync_hud` se difieren a `on_ready` (el
riesgo del fallback de 1 s está declarado) y se elimina el segundo fit, porque
`place_panel` ya ajusta. El fichero de diagnóstico conserva el handle y hace flush por
marca, sin locks anidados.

### Toast / HUD (`c277e08`)
**Sin hallazgos.** Con la pila vacía el poll no consulta puntero, monitores ni ventana y
olvida la base del reloj. El reajuste de tamaño solo al cambiar el número de tarjetas
es suficiente: `card_size_pt` depende de dimensiones y del presupuesto de miniatura,
no del texto, y tema/idioma no cambian geometría. `hide_window` no envía mensajes
nativos de más y mantiene la limpieza. `update_if` solo repinta cuando cambia algo
real. El aviso de sesión pasa a un único update que sustituye las tarjetas viejas.

### Overlay (`fcdfe44`)
**Sin hallazgos de corrección; nota N-2.** El recorte por filas valida una vez por fila
y usa trozos `[u8;4]` exactos; un test lo compara con la referencia ingenua para todos
los rectángulos de un frame pequeño. La tabla de oscurecido y el proceso por pares dan
el mismo resultado que `dim_channel`, con el resto 1–3 bytes ignorado igual que antes.
`PaintBuffer` restaura el objeto previo, borra el bitmap viejo y el nuevo si
`SelectObject` falla; el plan crece con holgura 2×, encoge si retiene más de 4× y nunca
excede el presupuesto. N-2: con el tope actual por DIB (128 MiB), `overlay_paint_budget`
siempre deja sitio para un frame completo, así que el tope agregado de 384 MiB no
cambia el comportamiento de hoy (el propio código lo dice); las ganancias efectivas son
liberar el back buffer tras los primeros frames y soltar `dimmed` antes del recorte, y
los picos de memoria siguen siendo H sin sonda de working set.

### Preferencias (`cb9695a`)
**Sin hallazgos.** `active` se pone y se quita bajo el mismo lock que la retirada del
job, así que `flush` no puede ver la cola vacía con una escritura en curso;
`notify_all` despierta a escritor y `flush`; `Drop` cierra el canal y `join` espera la
última escritura. El gancho `fast_exit` es único y su pérdida si otro lo registrara
antes está documentada, igual que el plazo de 2 s. Verifiqué en la fuente de Rune que
`AppHandle::update` solo encola (no bloquea), así que el flush del hilo de UI no puede
interbloquear con las finalizaciones del worker.

### Tickets y guards del historial (`02c8a3d`)
**Un menor (M-3).** `ListTicket`/`PreviewTicket` comparan consulta/filtro y
selección/retención, el resultado tardío se descarta y se relanza, y `BusyOp` libera en
pánico o error. M-3: `refresh_history` (`history_panel.rs:61`) retorna si `begin_op`
falla, sin reintento ni aviso: un cambio de búsqueda/filtro durante una restauración o
una vista previa deja la lista sin actualizar hasta el siguiente cambio. Antes se
lanzaba igualmente; un reintento al terminar la operación cerraría el hueco.

## 3. Coherencia documental

- **Suite 1093/0/13 (1106 ejecutadas):** reproducido con `cargo test --locked`
  (exit 0). Las 13 ignoradas coinciden con `--ignored --list`: 3 sondas opt-in
  (`memory_probe_4k_dib`, `reg01_t7...`, `manual_registry_roundtrip`) y 10
  benchmarks (los 3 previos + los 7 de `PERF-W-M1`). Ninguna prueba antes activa se
  silenció: el diff solo añade 7 líneas `#[ignore]`, todas de benchmarks nuevos.
- **Recuento de commits:** 13 reales en el rango. Desglose: I1 aporta 6 de código +
  `586b844`; I2 aporta 5 de código + `47af9e8` → **11 de código + 2 documentales**.
  `PERF-D1.md` («tabla de los 11 commits de código») y `swarm-status.md` (tabla
  titulada «Commits de código», 11 filas) son **correctos**. La premisa «7 de I1 + 6 de
  I2» cuenta también los dos commits documentales; no contradice a D1. `PERF-V1.md`
  §1 enumera 11 hashes tras decir «10 de código/benchmarks … y el propio `a499644`»:
  el total (13) es correcto, pero la redacción es enrevesada.
- **Cifras A/B contrastadas una a una** con `PERF-AFTER-2.md` §3/§4 y
  `PERF-AFTER-3.md` §3.1/§4.1/§5.1/§6.1: combinar 341,7→260,2; `import_png`
  65,3→4,6; almacén 225,1→169,2 y 163,3→163,9; historial 48,8→17,6; galería
  7,18→0,681 y 1,4→1,3; pin 60,8→61,8; portapapeles 42,3→41,6; overlay 9,8→6,8;
  `DwmFlush` 6,665→6,461; arranque 17→8, 8→7 y 27→18; idle 0,297→0,25; headless
  237,6/237,9/250,1→236,2/234,0/252,4; sonda 104,5→72,8. **Todas coinciden.**
- **Medido frente a H:** las cifras con fuente se presentan como A/B medido; los picos
  de overlay, pin, miniaturas y combinar se declaran teóricos; la sonda de memoria se
  aclara como comparación de dos modos dentro del mismo binario; el escaneo en frío se
  declara no comparable con `PERF-BASE-1`; «~1/3 de mips» es una cota explicativa, no
  una medida. No he encontrado ninguna cifra medida sin informe de origen ni ninguna H
  presentada como medida.
- La fecha añadida a la cifra Linux (907/0/0, 2026-12-11) coincide con
  `docs/linux-validacion.md:36`.

## 4. Hallazgos

| Id | Severidad | Ubicación | Hallazgo | Evidencia / recomendación |
|---|---|---|---|---|
| M-1 | Menor | `src/history/png.rs:191` · `docs/swarm/reports/PERF-I1.md:117` | La importación al historial deja de rechazar un PNG con zlib dañado, y la doc dice que es «el mismo contrato que ya tenía el historial». | `git show 02c8a3d -- src/history/png.rs`: se elimina `image::load_from_memory_with_format` de `inspect_png`. Era cierto para lectura/scan, no para importación. Precisar la frase; opcionalmente añadir el historial al riesgo de `swarm-status.md:500`. |
| M-2 | Menor | `src/toast/thumbs.rs:162` · `docs/swarm-status.md:424` | Se anuncia desalojo «LRU» / «de la más antigua a la más reciente», pero `evict_thumbs` recorre `HashMap::keys()`, sin orden de recencia. | `src/toast/thumbs.rs:166-175`: no hay campo de uso ni orden; cualquier entrada no dibujada es candidata. La protección de lo visible sí se cumple. Corregir la palabra LRU o añadir una marca de uso si se quiere el orden. |
| M-3 | Menor | `src/ui/history_panel.rs:61` | `refresh_history` descarta la petición si hay otra operación en curso, sin reintento ni aviso; la lista puede quedar desactualizada respecto al filtro escrito. | El diff de `02c8a3d` sustituye `self.busy = true` por `begin_op()` con `return`. Reintentar la lectura al terminar la operación (o avisar) cerraría el hueco. |
| N-1 | Nota | `src/pin.rs:81` · `src/pin.rs:264` | Los leases hacen que toda entrada retenida esté en uso: el desalojo por presupuesto nunca actúa en producción (salvo `max == 0`). Con N pins abiertos la memoria crece con N. | `release_lease` retira la entrada al llegar a 0 leases y `enforce_budget` solo elige víctimas sin uso. Es deliberado y documentado («se supera a propósito»); conviene que la doc no lo lea como un tope efectivo. |
| N-2 | Nota | `src/platform/capture/limits.rs:54` | Con el tope actual de 128 MiB por DIB, el presupuesto agregado de 384 MiB siempre deja sitio a un frame completo: hoy no cambia el comportamiento. | El propio comentario de `overlay_paint_budget` lo reconoce. Las ganancias reales son `release()` tras los primeros frames y `drop(dimmed_dib)` antes del recorte; los picos siguen sin sonda. |
| N-3 | Nota | `src/platform/windows/clipboard.rs:113` | `with_bytes` no ejecuta `GlobalUnlock` si `read` entra en pánico. | El cierre es interno y no debería entrar en pánico; un guard RAII lo haría robusto. Está dentro de la envoltura permitida. |
| N-4 | Nota | `src/image_budget.rs:17` | `raster_bytes` multiplica sin `checked`: en un `usize` de 32 bits podría desbordar con dimensiones enormes. | Las plataformas objetivo son 64-bit; si alguna vez se soporta 32 bits, usar `checked_mul`/`saturating_mul`. |
| N-5 | Nota | `docs/swarm/reports/PERF-V1.md` §1 | «10 de código/benchmarks … y el propio `a499644`» enumera en realidad 11 hashes. | El total de 13 es correcto; solo la redacción es confusa. |

## 5. Límites de esta revisión

- **No he re-ejecutado los benchmarks A/B ni las campañas de arranque/headless/idle:**
  he verificado que cada cifra citada existe en `PERF-AFTER-2/3` y coincide, no que se
  reproduzca. Siguen aplicando las limitaciones declaradas (datos sintéticos, solo
  Windows, carga ajena no controlada).
- No he podido verificar el worktree `old` (`3a83fb5`) porque no está en `main`; su
  equivalencia con `7b63569` + `a499644` se apoya en `PERF-AFTER-2.md` §1 y en que
  `git diff a499644 HEAD -- src/perf_bench.rs` está vacío.
- No he validado GPU real, DPI, foco ni interacción; no existe sonda de working set
  para overlay, pin, miniaturas ni combinar.
- No he leído los demás `PERF-R1-*` para mantener la independencia.

## 6. Veredicto final

**APROBADO.** La ronda está bien delimitada, la suite pasa (1093/0/13, verificada
independientemente), no hay `unsafe` nuevo fuera de la envoltura ni dependencias
tocadas, y la documentación coincide con los informes salvo M-1/M-2. Los tres menores
no requieren bloquear: M-1 y M-2 son correcciones de texto, y M-3 un reintento de UI
que puede hacerse aparte. Las notas no cambian el comportamiento.
