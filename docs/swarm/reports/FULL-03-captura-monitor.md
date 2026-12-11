# FULL-03 · Captura de monitor / multi-monitor

Fecha: 2026-12-09 · Subagente de solo lectura · Proyecto: `capturador`

Alcance revisado: `src/capture_modes.rs` (Monitor/Primary/Desktop y selector de
ventana), `src/capture.rs` (enumeración de monitores, snapshot del escritorio
virtual, máscara de huecos, límite de memoria, DPI), `src/platform.rs` (DPI de
arranque, `active_display`, ocultado de ventanas propias) y las pruebas de esos
módulos. En `docs/` se revisó `docs/plan.md`; `docs/pruebas.md` solo se consultó
para el criterio de fallo de M-07.

Método: lectura de código y de las pruebas existentes. **No se ejecutó
`cargo`, ni build, ni pruebas, ni la aplicación**, y no se leyó ningún registro
ni preferencia real. Por tanto, en este informe:

- **Comprobado** = verificado por lectura de código/pruebas del árbol, no por
  ejecución en pantalla.
- **Sospecha** = plausible con la evidencia disponible, sin medición que lo
  confirme.

---

## Resumen

| # | Severidad | Tipo | Tema |
|---|---|---|---|
| F-01 | Media | Comprobado | Los modos Monitor/Principal/Escritorio no tienen ninguna prueba de captura real; solo geometría sintética y una sonda `#[ignore]` de métricas |
| F-02 | Media | Sospecha | DPI mixto: el overlay del modo Ventana (extensión = escritorio virtual completo) puede cancelarse al abrirse por `WM_DPICHANGED` o `WM_ACTIVATE(WA_INACTIVE)` |
| F-03 | Media | Comprobado | El tope de 128 MiB por DIB (33,55 Mpx) inutiliza Ventana/Escritorio en disposiciones multi-monitor grandes; no está cuantificado en `plan.md` |
| F-04 | Media | Sospecha | BitBlt desde origen negativo no está validado en hardware; `pruebas.md` admite «captura negra» como fallo y R-01b sigue abierto |
| F-05 | Baja | Comprobado | Enumeración parcial de monitores (`EnumDisplayMonitors` falla) puede pintar de negro píxeles reales del monitor capturado |
| F-06 | Baja | Comprobado | El DPI de arranque es best-effort con resultado ignorado: si no queda PMv2, los cinco modos fallan con `Err` sin aviso previo |
| F-07 | Baja | Sospecha | Monitor usa la posición del puntero en el hilo worker, tras `DwmFlush`; un movimiento rápido podría cambiar el monitor elegido |
| F-08 | Baja | Comprobado | `mask_monitor_holes` es O(ancho×alto×monitores) (ya señalado en `REV-01`); sigue vigente |
| F-09 | Baja | Comprobado | Resto local muerto `width_i64` en la máscara de huecos |

Lo verificado como correcto, sin hallazgo, está al final.

---

## Hallazgos

### F-01 · Media · Comprobado · Cobertura real nula de los modos Monitor/Principal/Escritorio

**Evidencia**
- Las pruebas de `capture_modes.rs` son puramente geométricas o estructurales:
  `exclusive_rect_*` (`src/capture_modes.rs:1830-1867`), métricas sintéticas
  (`:1908-1928`), DPI sintético (`:2286-2293`, `:2685-2727`), vectores de recorte
  (`:2362-2833`).
- La prueba T-4 «DPI fail-closed en los cinco modos» no ejecuta Win32: cuenta
  cadenas en el texto fuente (`src/capture_modes.rs:2470-2512`).
- La única sonda que lee el escritorio real está marcada `#[ignore]` y solo
  compara `SM_*VIRTUALSCREEN` con la unión de `EnumDisplayMonitors`; **no
  captura píxeles ni ejercita `Monitor`, `Primary` o `Desktop`**
  (`src/capture_modes.rs:2835-2917`).
- No hay prueba de `monitor_rect_under_pointer` ni de `primary_monitor_rect`
  (las dos funciones Win32 de elección, `:396-423`).

**Impacto**: la afirmación de `docs/plan.md:266` («`Monitor` captura el monitor
bajo el puntero, `Principal` el primario y `Escritorio` el escritorio virtual
completo») está respaldada por lectura de código, no por medición. El propio
`plan.md` reconoce pendientes: validación con monitores negativos
(`plan.md:273`), mediciones en vivo a 175 %/DPI mixto/multi-monitor
(`plan.md:104-107`) y matriz de monitores/DPI no ejecutada (`plan.md:242`,
`plan.md:251-253`).

**Propuesta**: ejecutar la sonda opt-in y la prueba manual M-07
(`docs/pruebas.md:600-708`) con un patrón conocido en cada monitor, incluido un
monitor con coordenadas negativas; registrar resultado por modo. No requiere
tocar código.

---

### F-02 · Media · Sospecha · DPI mixto puede cancelar el selector de Ventana al abrirse

**Evidencia**
- El selector cancela ante `WM_DISPLAYCHANGE | WM_DPICHANGED`
  (`src/capture_modes.rs:1479-1483`) y ante `WM_ACTIVATE`/`WA_INACTIVE`
  (`:1484-1491`).
- El overlay se crea abarcando **todo el escritorio virtual**, que por
  definición cruza monitores de DPI distinto (`:1563-1617`, tamaño en
  `:1588-1611`).
- `docs/plan.md:259` ya registra como candidatos no confirmados para el overlay
  de región «cancelación espuria por `WM_ACTIVATE(WA_INACTIVE)` o
  `WM_DPICHANGED` al abrir en DPI mixto». El selector de ventana usa el mismo
  patrón de overlay a pantalla completa y el mismo tipo de cancelación.

**Impacto**: si se confirma, el modo Ventana se cerraría solo en configuraciones
de DPI mixto (o al perder foco justo al abrir), devolviendo `Ok(None)` sin que el
usuario haya cancelado. Hoy no hay medición ni en un sentido ni en otro.

**Propuesta**: prueba manual en DPI mixto (100 % + 150 %) abriendo Ventana y
comprobando si se cancela sola. Si se confirma, ignorar el primer
`WM_DPICHANGED`/`WM_ACTIVATE(WA_INACTIVE)` posterior a la creación y activación
inicial, o reaccionar a DPI solo después del primer frame presentado.

---

### F-03 · Media · Comprobado · El tope de 128 MiB limita más de lo que dice `plan.md`

**Evidencia**
- `MAX_SNAPSHOT_BYTES = 128 MiB` por DIB (`src/capture.rs:2490`), aplicado en
  `check_snapshot_size` (`src/capture.rs:2492-2503`).
- Se aplica al rectángulo de salida de cada modo
  (`src/capture_modes.rs:258-268`) y también al **escritorio virtual entero**
  antes de crear el overlay de Ventana (`src/capture_modes.rs:1585`).
- 128 MiB / 4 B = **33 554 432 px** de caja envolvente máxima. Ejemplos:
  - 2×2 monitores 4K (7680×4320 = 33,18 Mpx): cabe por poco (126,6 MiB).
  - 3×2 monitores 4K (11520×6480 = 74,6 Mpx): **falla** Ventana, Escritorio y,
    si el escritorio virtual es el de la caja, también el selector.
  - Un solo monitor 8K (7680×4320): cabe por poco para el modo Monitor.
- `docs/plan.md:272` deja pendiente «Aclarar límites de ventanas ocluidas,
  memoria, HDR y monitores activos»; no hay cifra en `plan.md`.
- La memoria real agregada es mayor que un DIB: en Escritorio conviven DIB
  (≤128 MiB) + RGBA de salida (≤128 MiB) + superficie de redirección DWM.

**Impacto**: en escritorios grandes, Ventana y Escritorio fallan con `Err`
aunque el equipo tenga memoria de sobra, porque el tope es por DIB y el
overlay de Ventana asigna toda la caja envolvente para elegir una ventana
pequeña. Es un fallo seguro (no trunca), pero no está cuantificado para el
usuario.

**Propuesta**: documentar el umbral exacto (33,55 Mpx de caja envolvente) y el
mensaje de error en `plan.md`/panel; opcionalmente, para Ventana, dimensionar
la superficie por unión de monitores en lugar de la caja envolvente.

---

### F-04 · Media · Sospecha · BitBlt con origen negativo sin validación real

**Evidencia**
- Monitor/Primary/Desktop capturan con `BitBlt(screen, origin.x, origin.y, …)`
  reutilizando la ruta del padre (`src/capture_modes.rs:356-361`;
  `src/capture.rs:1698-1710`). `origin` puede ser negativo
  (`docs/plan.md`/módulo `capture.rs:1-70`).
- `docs/pruebas.md:704-707` incluye como criterio de fallo que «la captura sale
  negra en monitores con coordenadas negativas o al cruzar el seam», y M-07
  sigue pendiente.
- `docs/plan.md:152` mantiene R-01b **abierto** (sin validación visual) y
  `plan.md:1-9` recuerda que «integrada» no equivale a «validada físicamente».

**Impacto**: si BitBlt no tratara bien el origen negativo en algún driver, el
modo Monitor sobre un monitor a la izquierda/arriba del primario (o Escritorio
con origen negativo) saldría negro o desplazado, y las pruebas sintéticas no lo
detectarían porque no leen la pantalla.

**Propuesta**: prueba manual con patrón de píxeles conocido en un monitor
secundario colocado a la izquierda y arriba del principal; comparar el PNG con
la zona esperada.

---

### F-05 · Baja · Comprobado · Enumeración parcial de monitores puede enmascarar píxeles reales

**Evidencia**
- `monitor_rects` devuelve `out` aunque `EnumDisplayMonitors` falle: el
  comentario reconoce que puede ser una lista parcial (`src/capture.rs:1655-1668`).
- `capture_virtual_desktop` usa esa lista para decidir y aplicar la máscara de
  huecos (`src/capture.rs:1719-1728`).
- `virtual_screen_has_holes` solo es conservador cuando la lista está
  **vacía**; con una lista parcial detecta «huecos» falsos y
  `mask_monitor_holes` los pinta de negro opaco (`src/capture.rs:443-537`).

**Impacto**: fallo raro (la enumeración casi nunca falla), pero si falla
parcialmente, el PNG tendría bandas negras que sí eran píxeles reales, en
cualquier modo, incluido Monitor.

**Propuesta**: si `EnumDisplayMonitors` devuelve 0, devolver `Vec::new()` en
lugar de una lista parcial, para que la máscara se omita (comportamiento ya
documentado como «huecos desconocidos»).

---

### F-06 · Baja · Comprobado · DPI de arranque best-effort sin comprobación

**Evidencia**
- `platform::initialize` llama `SetProcessDpiAwarenessContext(PMv2)` e ignora el
  resultado (`src/platform.rs:33-52`).
- `ensure_per_monitor_v2` vuelve a intentarlo y devuelve `Err` si el contexto de
  hilo no es PMv2 (`src/capture.rs:1334-1365`); los cinco modos propagan el
  error (`src/capture_modes.rs:170,181,188,195`).

**Impacto**: el comportamiento es correcto (falla cerrado en vez de mezclar
unidades lógicas y físicas), pero si el manifiesto o Rune fijaron otra
conciencia DPI, el usuario vería un error de captura sin explicación de causa.

**Propuesta**: comprobar el retorno en `initialize` y registrar/reportar una vez
la causa («el proceso no quedó PMv2»); no cambiar la política fail-closed.

---

### F-07 · Baja · Sospecha · El monitor elegido se lee tarde, en el hilo worker

**Evidencia**
- `start_capture` oculta el panel y lanza el hilo (`src/ui.rs:2538-2607`).
- El hilo llama primero `sync_compositor()` (`DwmFlush`, puede bloquear un
  frame) y después `capture(mode)` (`src/ui.rs:2604-2607`).
- `Monitor` lee el puntero dentro de `capture(mode)` con `GetCursorPos`
  (`src/capture_modes.rs:396-410`).

**Impacto**: entre el clic y la lectura pasa al menos un `DwmFlush` más el
arranque del hilo; si el usuario mueve el ratón a otro monitor en ese margen,
se captura el monitor nuevo y no el que estaba bajo el clic. La documentación
define «monitor bajo el puntero» en el momento de captura, así que es un
contrato determinista pero quizá sorprendente.

**Propuesta**: si se quiere fijar el monitor del gesto, leer puntero/monitor en
el hilo UI al iniciar la captura y pasarlo al worker; o documentar el margen.

---

### F-08 · Baja · Comprobado · Coste de la máscara de huecos (ya reportado)

**Evidencia**: doble bucle por píxel con `monitors.iter().any(...)`
(`src/capture.rs:523-536`), mientras `virtual_screen_has_holes` ya resuelve por
tramos por fila (`:443-495`). Ya señalado en `docs/swarm/reports/REV-01-captura.md`
(punto 4). En un escritorio 4K × 4 monitores son decenas de millones de
comprobaciones antes de mostrar el overlay.

**Propuesta**: reutilizar los tramos cubiertos por fila para rellenar solo los
tramos descubiertos (mismo resultado, coste O(ancho×alto + filas×monitores)).

---

### F-09 · Baja · Comprobado · Resto local muerto

**Evidencia**: `let width_i64 = i64::from(width); let _ = width_i64;` en
`src/capture.rs:521-522`; no se usa después.

**Propuesta**: eliminar las dos líneas.

---

## Verificado correcto (sin hallazgo)

- **Orígenes negativos y coordenadas i32**: `rect_from_exclusive` convierte en
  `i64`, rechaza rectángulos vacíos/invertidos y dimensiones > `i32::MAX`, sin
  `i16` ni `GET_X/LPARAM` (`src/capture_modes.rs:218-268`; pruebas
  `:1830-1867`).
- **Monitor usa `rcMonitor`, no `rcWork`** (`src/capture_modes.rs:409`), y
  Primary usa `rcMonitor` + `MONITORINFOF_PRIMARY` (`:412-423`). La premisa
  «el primario contiene (0,0)» es válida por el contrato de Windows; si (0,0)
  no cayera en ningún monitor, devuelve `Err` en lugar de adivinar.
- **Monitor bajo puntero**: `MONITOR_DEFAULTTONEAREST` resuelve hueco/fuera de
  pantalla al más cercano; `GetCursorPos` fallido es `Err`
  (`src/capture_modes.rs:396-410`).
- **Escritorio**: se usa `SM_X/Y/CXVIRTUALSCREEN/CYVIRTUALSCREEN`, se conserva el
  origen negativo y se rechazan tamaños no positivos
  (`src/capture_modes.rs:270-290`, `:425-437`).
- **Huecos**: se enmascaran solo si la cobertura demuestra que faltan monitores;
  la lista vacía deja el BitBlt intacto; la máscara escribe negro opaco y no
  inventa áreas (`src/capture.rs:443-537`, `:1719-1728`;
  vector en `src/capture_modes.rs:2571-2620`).
- **DPI**: los cinco modos exigen PMv2 antes de leer geometría
  (`src/capture_modes.rs:170,181,188,195`; `src/capture.rs:1334-1365`). La
  prueba T-4 fija la estructura, no el comportamiento (ver F-01).
- **Overlay de Ventana**: el mapeo a cliente satura sin desbordar en `i32`
  (`src/capture_modes.rs:469-479`, prueba `:2246-2263`), y la máscara de
  píxeles del overlay mantiene alpha ≠ 0 para recibir ratón (`:724-762`,
  prueba `:2266-2284`).
- **`platform::active_display`**: usa `MONITOR_DEFAULTTONULL` sobre la ventana
  en primer plano y cae a `UnderPointer`; el `HMONITOR` se usa como id opaco,
  nunca se desreferencia (`src/platform.rs:508-523`).
- **Ocultado de ventanas propias**: panel/HUD/galería se ocultan antes de la
  captura y se restauran después; Ajustes queda fuera a propósito
  (`src/ui.rs:2552-2621`, `:4285-4340`). Esto aplica igual a los modos de
  monitor.

---

## Qué afirma `docs/plan.md` sin medir

- `plan.md:266`: «Monitor captura el monitor bajo el puntero, Principal el
  monitor primario y Escritorio el escritorio virtual completo». Es contrato de
  código; no hay prueba en pantalla (F-01).
- `plan.md:272`: integración de modos en lote/sesión y aclaración de límites de
  memoria/HDR/monitores activos: **pendiente** (F-03).
- `plan.md:273`: validación con monitores negativos: **pendiente** (F-04).
- `plan.md:104-107`: mediciones en vivo a 175 %, DPI mixto y multi-monitor:
  pendientes; hoy son constantes y pruebas headless.
- `plan.md:242` y `plan.md:251-253`: matriz de monitores/DPI e instrumentación
  de tiempos: **no ejecutadas**.
- `plan.md:152`: R-01b (recuadro con DPI mixto) sigue abierto; afecta al mismo
  camino de snapshot.
- `plan.md:197`: las capturas reales del rediseño usan `PrintWindow` y muestran
  un aspa de artefacto; no es evidencia de la ruta BitBlt de los modos.

---

## Comandos propuestos (no ejecutados)

Ejecutar en PowerShell, con datos aislados (nunca preferencias reales):

```powershell
$env:LOCALAPPDATA = "$env:TEMP\capturador-full03"
# Pruebas puras de los modos (no leen pantalla)
cargo test --locked capture_modes
# Sonda opt-in del escritorio real: métricas vs unión de monitores
cargo test --locked reg01_t7_real_virtual_rect -- --ignored --nocapture
```

Y la prueba manual M-07 de `docs/pruebas.md:600-708` lanzando la app con
`$env:LOCALAPPDATA` aislado, con patrón conocido en cada monitor (incluido uno
con coordenadas negativas y otro con DPI distinto), comprobando Monitor,
Principal y Escritorio además de Región.

---

## Límites de este informe

- Solo lectura: no se compiló, no se ejecutaron pruebas y no se lanzó la app.
- No se tocó registro, preferencias reales ni portapapeles.
- Los modos no se pudieron observar en pantalla; los «Comprobado» son de
  código/pruebas existentes y los «Sospecha» necesitan la validación manual
  indicada.
