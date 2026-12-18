# PERF-R1-strobe — Patrones de rendimiento de strobe aplicables a Capturador

- **Tarea:** PERF-R1-strobe (ronda de rendimiento, lectura de referencia).
- **Fecha:** 2026-12-11.
- **Repo estudiado:** `https://github.com/anomalyco/strobe`, clon en
  `C:\Users\Usuario\AppData\Local\Temp\opencode\research\strobe`, commit
  `53da950254324632d8abaaf830958622ea7e8c40` («release: 0.44.1», 2026-11-23).
  El clon ya estaba en el temporal; no hizo falta red.
- **Qué leí de strobe:** `SPEC.md` (§4.3, §9.1, §9.3, §9.4, §10.3, §10.4,
  §14, §16 y §19), `AGENTS.md`, `README.md`, `Cargo.toml` y los módulos
  `src/lib.rs`, `src/app/mod.rs`, `src/app/bench/{sequential,slot,batch}.rs`,
  `src/stats.rs`, `src/history/mod.rs`, `src/store.rs`,
  `src/host/{paths,cache,disk,cycle_clock,jobs}.rs`, `src/engine.rs`,
  `src/heapsnap.rs`, `src/png.rs`, `src/app/prune.rs` (parte del recorrido),
  `src/probe/memory.rs` y `src/app/record.rs` (parcial).
- **Contexto leído de Capturador:** `AGENTS.md`,
  `docs/lecciones-ecosistema.md` y la sección «Ronda de rendimiento» de
  `docs/swarm-status.md`; para la aplicabilidad, los módulos actuales
  (`src/history/`, `src/gallery/`, `src/preferences/`, `src/save_flow.rs`,
  `src/perf_bench.rs`).
- **Límite:** solo lectura. No se compiló ni ejecutó strobe, y no se tocó el
  código de Capturador.

## 1. Qué es strobe y cómo está armado

strobe es una herramienta de línea de comandos (y un daemon por usuario) en
Rust para medir y explicar rendimiento: compara dos comandos o un bench file
de una rama contra otra, mide páginas web, apps Electron y nativas, programas
de terminal, servidores, librerías y comandos, y emite un veredicto con
intervalo de confianza o se niega a darlo. `SPEC.md` es la fuente de verdad.

La arquitectura en capas es deliberada y simple: `cli → app → backends`
(`target`, `probe`, `engine`, `store`, `symbol`), con `host` para el sistema
operativo y `model` para datos planos (`src/lib.rs:3-27`; `SPEC.md:222-293`).
`app/` solo orquesta y devuelve un `Output` que la CLI imprime y MCP devuelve
(`src/app/mod.rs:1`). Dos invariantes destacan: **solo `engine` ejecuta
trace_processor** y **solo `store` escribe `experiments/` y `recordings/`**
(`SPEC.md:290`); y hay **un backend por responsabilidad, sin traits ni capas de
plugin por adelantado** (`SPEC.md:293`). El daemon es un proceso longevo por
usuario con hilos bloqueados y un tick de mantenimiento de 10 s
(`SPEC.md:9229`). Los datos viven en `<state>/{recordings,experiments,history}`
y todo archivo se escribe entero o no se escribe (`SPEC.md:9087`;
`src/host/paths.rs:138-238`).

No es una app de escritorio: buena parte de su código (Chromium, ETW, WebKit,
V8, Perfetto) no traslada a Capturador. Lo reutilizable es la infraestructura de
medición, la higiene del almacenamiento y algunos patrones de concurrencia.

## 2. Patrones concretos

Leyenda de aplicabilidad: **Aplica** = hueco real en Capturador; **Parcial** =
útil bajo cierta condición; **Ya cubierto** = Capturador ya lo hace (se cita
dónde); **No copiar** = anti-patrón.

### 2.1 Cachés, invalidación y retención

| # | Patrón (strobe, archivo:línea) | Qué hace | Aplicabilidad a Capturador |
|---|---|---|---|
| 1 | `src/host/cache.rs:13,31,96-125,150-186` | Cada entrada de caché tiene un sello `<entrada>.used`. Quien la usa mantiene un lock **compartido** sobre el sello mientras vive (`Lease`, Drop en `:119`); `prune` solo borra bajo lock **exclusivo** (`hold`, `:150`). El SO suelta el lock si el proceso muere. | **Aplica.** La retención del historial ya tiene leases en proceso (`src/history/retention.rs:142-196`, `LeaseGuard`), pero el sello `.used` añade (a) edad por **último uso**, no por mtime del PNG, y (b) un lock de SO que valdría si otro proceso mira el archivo. Es la pieza que la decisión 10 de `docs/swarm-status.md` pedía. |
| 2 | `src/app/prune.rs:658-746` | `KEEP_FILES=1000`, `KEEP_FOR=1 día`, `CACHE_FORM` versiona el formato. `fingerprint` (`:671`) hashea nombres, tipos, tamaños y fechas de las entradas directas más los sellos `.used`; si la huella no cambió y no venció, se reutiliza el recorrido del disco. | **Aplica.** El `ScanCache` de Capturador vive en memoria y se indexa por (ruta, mtime, tamaño) (`src/history/scan.rs:47-62,143-152`). Persistirlo con huella de carpeta + TTL + versión de formato acelera el arranque en frío sin quedar obsoleto; `clear_scan_cache()` (`:253`) sigue permitiendo medir en frío. |
| 3 | `src/host/cycle_clock.rs:49-78,141`; `src/engine.rs:44-58` | El veredicto caro del reloj de ciclos se guarda en `<state>/cycle-clock.json` con clave (arranque, build del SO, build de strobe); si la clave no coincide, se re-mide. El hash del motor se hace una vez por proceso y se reutiliza mientras (tamaño, mtime) no cambien. | **Aplica.** Sondas caras de Capturador (estado del registro de Impr Pant, geometría/DPI de monitores, tema resuelto, disponibilidad de atajos) pueden cachearse por sesión/arranque y build; y toda relectura periódica debe ir precedida de un `stat` barato. |
| 4 | `src/history/mod.rs:35-45` | `series_id = hash(familia + fingerprint)`: un cambio de SO, GPU, driver, plan de energía o versión abre serie nueva en vez de contaminar la histórica. | **Aplica.** Cualquier caché derivada del entorno debe llevar su huella en la clave. En Capturador, las miniaturas decodificadas dependen de la escala/DPI (`src/gallery/thumbnails.rs:17-26`); conviene comprobar que la clave incluya la escala, o un cambio de DPI servirá miniaturas del tamaño viejo. |
| 5 | `src/history/mod.rs:57-176` | `history/` es append-only: una línea JSON por evento; al cargar, los eventos posteriores corrigen campos de los anteriores y se derivan puntos y cambios. | **Parcial.** El índice del historial de Capturador podría ser incremental así (append por captura importada) en vez de reescribir `index.txt` entero. Las escrituras de preferencias ya se coalescen en worker (`src/preferences/store.rs:3-6,78-99`). |

### 2.2 Streaming, memoria y límites

| # | Patrón (strobe, archivo:línea) | Qué hace | Aplicabilidad a Capturador |
|---|---|---|---|
| 6 | `src/host/paths.rs:165-238`; `src/store.rs:352-361,383-400` | `Atomic` escribe en `.nombre.pid-rand.tmp`; `commit` hace `sync_all` y rename, reintentando el rename en Windows hasta ~2,5 s ante sharing violation (antivirus); `Drop` borra el temporal. `Draft` borra la carpeta incompleta salvo `keep()`. | **Parcial.** Capturador ya hace temporal + `sync_all` + rename en preferencias (`src/preferences/store.rs:3-6`). El delta para capturas/PNG del historial y salidas del lote es el mismo contrato para archivos grandes (nunca un PNG a medias) más el reintento de rename en Windows; `Draft` encaja con el flujo del lote. |
| 7 | `src/heapsnap.rs:999-1010,1236-1299` | Parser sobre buffer fijo de 1 MiB: los arrays grandes de enteros se parsean directamente del buffer a columnas (`ints`, `:1299`), sin materializar JSON por nodo. | **Parcial.** El escaneo de cabeceras PNG del historial ya va en streaming; el patrón sirve para leer `index.txt`/JSONL línea a línea y para no cargar un PNG entero solo para validarlo o importarlo. |
| 8 | `src/heapsnap.rs:1074-1082` | Reserva `min(recuento de la cabecera, 1<<20)`; las columnas crecen al leer. La cabecera es «palabra del archivo», no una orden de asignación. | **Aplica.** Al decodificar una miniatura o importar un PNG, no reservar `width*height*4` fiándose de IHDR: validar dimensiones contra el tamaño real del archivo y topear la decodificación. |
| 9 | `src/store.rs:282-330,470-510`; `src/engine.rs:287-296` | JSON externo ≤1 GiB; gzip ≤64× su tamaño con suelo 64 MiB y techo 4 GiB; profundidad JSON ≤512 comprobada en una pasada iterativa antes de desactivar el límite de serde; el plazo de una consulta crece con el tamaño del trace. | **Aplica.** Recuperación de `preferences.json`, importación de historial desde carpetas ajenas, lectura de PNG del usuario: tope por tamaño, por expansión y por profundidad antes de asignar o parsear. |
| 10 | `SPEC.md:9304-9325` (§19) | Tabla escrita de presupuestos: daemon idle ≤8 MB y ≤0,1 % de un núcleo, samplers ≤0,5 %, overhead de strobe ≤5 %/10 %, etc.; cada bloque mide su propio overhead y lo registra, y los presupuestos deciden (no el gusto). | **Aplica.** Capturador ya tiene constantes de tamaño y caps de caché; una tabla así en docs (idle, RAM, arranque, cachés) convierte «exprimirlo más» en criterios que se pasan o fallan, y `perf_bench` puede imprimir el overhead del propio arnés por fase. |
| 11 | `src/host/disk.rs:113-256,280-368` | `Tally` cuenta cada archivo una vez por (volumen, id), separa únicos de compartidos, corta por deadline (`:121,148`) y puede restaurarse desde caché (`:214,228`); `remove` (`:280`) no cruza enlaces y reintenta archivos retenidos. | **Aplica.** Tamaño del historial y previsualización de retención en Ajustes con muchos PNG; y borrado de retención que nunca salga de la carpeta del historial por un junction. |

### 2.3 Arranque e idle

| # | Patrón (strobe, archivo:línea) | Qué hace | Aplicabilidad a Capturador |
|---|---|---|---|
| 12 | `SPEC.md:9229-9231` | El daemon idle son hilos bloqueados y un tick de 10 s. Una vez por minuto mira el mtime de su ejecutable y **solo entonces** lo lee: leer 16 MB por minuto era casi todo su CPU/IO en idle (0,02 % de un núcleo, 3 MB privados). | **Aplica.** Cualquier comprobación periódica de Capturador (preferencias, registro, carpeta del historial) debe hacer `stat` primero; el bucle idle debe ser hilos bloqueados + tick, no polling. |
| 13 | `src/engine.rs:108-125` | Mutex de instalación con doble comprobación dentro de la sección crítica. | **Aplica** a inicializaciones caras de Capturador (GPU de Rune, host de atajos, bandeja): dos rutas no deben hacer el trabajo dos veces. |
| 14 | `src/app/mod.rs:50-61,151` | `main` → parse → dispatch; ninguna inicialización pesada antes del comando. | **Parcial.** Capturador ya difiere trabajo con `on_ready`; el recordatorio es mantener `main` mínimo y medir las marcas `[startup]` de la ruta con ventana por separado de la headless (como recoge la lección del ecosistema). |

### 2.4 Workers, colas y procesos

| # | Patrón (strobe, archivo:línea) | Qué hace | Aplicabilidad a Capturador |
|---|---|---|---|
| 15 | `src/app/bench/slot.rs:183-380,383-388` | Un solo bloque a la vez por máquina: lock exclusivo de SO sobre `<run>/bench.slot` (el SO lo suelta si el dueño muere), cola FIFO por `queued_at`, un JSON de registro por bench con estado (`building/queued/running/idle`) reemplazado atómicamente, `Drop` libera y desregistra (`:369`), y el que tiene el slot lo cede si alguien hace cola (`:383`). | **Parcial.** Aplica a la cola del worker de guardado/combinación si algún día hay varios procesos; lo valioso es la cola justa sin locks huérfanos y el archivo de estado que la bandeja/panel puede leer. Para una app monoinstancia, el lock de SO es complejidad sin dueño (ver §4). |
| 16 | `src/app/bench/batch.rs:1-20` | Casos que comparten target, params y GPU comparten un lanzamiento y su preparación; tras cada caso se comprueba que el estado volvió al inicial (`ResetIncomplete`) y si no, ese caso falla solo y se descarta el lanzamiento. | **Aplica** al lote de capturas/guardado de Capturador: compartir una preparación cara entre elementos homogéneos (el `setupKey`), aislar el fallo de un elemento y exigir reset verificado antes del siguiente. |
| 17 | `src/engine.rs:322-370` | stdout y stderr se drenan en hilos propios, se espera con timeout y al vencer se mata **y** se hace `wait` (`run_within`). | **Parcial.** Solo si Capturador espera a un hijo (reproductor, explorador, herramienta externa): evita el interbloqueo por pipe lleno y el proceso zombi. |
| 18 | `src/host/jobs.rs:88-180,402-470` | Un puerto de completación retiene cada proceso del job desde su creación para leer su CPU exacta al terminar; la lectura espera como mucho 100 ms y reintenta si los contadores se movieron. | **No prioritario.** Solo si Capturador necesitara CPU/memoria fiable de lo que lanza; hoy no es el caso. |

### 2.5 Medición y benchmarks

| # | Patrón (strobe, archivo:línea) | Qué hace | Aplicabilidad a Capturador |
|---|---|---|---|
| 19 | `SPEC.md:3415,3435` (§9.1) | Bloque = un lanzamiento fresco de una variante; nunca dos builds a la vez; el orden alterna A B, B A, A B… para repartir deriva y ruido; se descarta un bloque de calentamiento por lado. | **Aplica** al diseño de `perf_bench`: ejecuciones intercaladas de la misma build y del cambio, no una tanda de A y luego una de B. El lanzamiento limpio solo para los benchmarks de arranque. |
| 20 | `SPEC.md:3437`; `src/app/bench/sequential.rs:15,25,105-159` | Warmup por **trabajo**, no por reloj: se lee un contador acumulativo y se para cuando dos pasadas seguidas quedan a ≤5 % o ≤1 ms (tope de 10); si no estabiliza se avisa `NotSteady` distinguiendo crecimiento (Spearman) de oscilación, con guarda de meseta. Después, looks secuenciales [8,12,18,26,40] a 98,42 % (Pocock) y parada por futilidad desde 12 pares. | **Aplica** la parte de warmup: `perf_bench` mide fases con pasadas fijas (`src/perf_bench.rs:1-21`); calentar hasta estabilizar evita reportar el primer lanzamiento frío. Los looks secuenciales: aplazar (ver §3). |
| 21 | `SPEC.md:3660-3819`; `src/stats.rs:27,120,735-755` | Mediana por lado y diferencias por par; Wilcoxon signed-rank, estimación de Hodges–Lehmann e intervalo libre de distribución (Walsh); los outliers **nunca se eliminan**, se listan; el spread de planificación es 1,4826·MAD con respaldo cuando la MAD es 0. | **Aplica.** Los informes de Capturador comparan medianas; añadir el intervalo de la diferencia pareada con ejecuciones intercaladas evita declarar ganador por ruido. La MAD es barata y sirve para decidir el número de pasadas. |
| 22 | `SPEC.md:6274-6340` (§10.3-10.4) | Calibración con costes conocidos (fixtures que plantan trabajo y comprueban que se recupera dentro de tolerancia) y A/A del mismo build en ambos lados para medir falsos positivos; un contador es exacto tras 3 pares A/A sin dispersión. | **Aplica.** Un A/A de `perf_bench` y una fixture sintética de coste conocido (N PNG de tamaño sabido) validarían el arnés antes de creer sus deltas. |
| 23 | `SPEC.md:3952` (§9.4) | Todo experimento guarda procedencia: CPU, topología, pinning, plan de energía, build del SO, GPU y driver, pantallas, tamaño y escala, versiones, SHAs, flags. | **Aplica.** Cabecera legible por máquina en los informes de rendimiento de Capturador: equipo, commit, escala y fecha junto al número. BASELINE/AFTER ya citan el equipo; el mínimo-máximo-mediana y el commit deben viajar con cada cifra. |

### 2.6 Arquitectura de módulos

| # | Patrón (strobe, archivo:línea) | Qué hace | Aplicabilidad a Capturador |
|---|---|---|---|
| 24 | `SPEC.md:222-293`; `src/lib.rs:3-27`; `src/app/mod.rs:1` | Raíz de librería que solo declara módulos; `app/` orquesta; backends separados por responsabilidad; cada almacén tiene un único escritor; sin traits hasta que haya un segundo backend. | **Ya cubierto** en su mayor parte: Capturador dividió sus módulos en la ronda anterior (`docs/lecciones-ecosistema.md` §1). El delta es hacer explícitas las invariantes de «único escritor» (historial, galería, preferencias) y mantener los tests junto a su código. |

## 3. Candidatos priorizados

| Prioridad | Candidato | Impacto | Riesgo | Esfuerzo | Por qué |
|---|---|---|---|---|---|
| 1 | Sellos `.used` + leases compartidos en la retención del historial (patrón 1) | Alto | Medio | Medio | Completa la guarda actual de `retention.rs` y la decisión 10 pendiente; ojo con locks en Windows y con la limpieza de sellos. |
| 2 | Temporal + rename para PNG y salidas del lote, con reintento de rename (patrón 6) | Medio-alto | Bajo | Bajo | Nunca un PNG a medias; el caso Windows + antivirus es real; `Draft` RAII para lo parcial. |
| 3 | Clave de caché de miniaturas con escala/entorno y TTL persistente del escaneo (patrones 2 y 4) | Medio-alto | Bajo | Medio | Evita el bug silencioso de DPI y acelera el arranque en frío. |
| 4 | Topes de entrada no fiable: tamaño, expansión, profundidad y dimensiones (patrones 8 y 9) | Medio-alto | Bajo | Medio | Protege memoria y parseo ante datos del usuario o corruptos. |
| 5 | Metodología de `perf_bench`: pares alternos, warmup por trabajo, MAD/intervalo, A/A y procedencia (patrones 19-23) | Alto | Bajo | Medio | No mejora la app, mejora las decisiones: es lo que permite no engañarse con los próximos cambios. |
| 6 | `stat`/mtime antes de leer y caché de sondas por arranque/build (patrones 3 y 12) | Medio | Bajo | Bajo | Arranque e idle. |
| 7 | Tabla de presupuestos en docs y overhead del arnés por fase (patrón 10) | Medio | Bajo | Bajo | Da criterio compartido y se apoya en el candidato 5. |
| 8 | Recorrido de disco con deadline/hardlinks y borrado sin seguir enlaces (patrón 11) | Medio | Bajo | Medio | Retención y tamaño del historial. |
| 9 | Lote compartido con reset verificado y fallo aislado (patrón 16) | Medio | Medio | Medio | Lote de guardado/combinación. |
| 10 | Estadística secuencial/Pocock/Holm completa (patrón 20, parte secuencial) | Bajo-medio | Medio | Alto | Solo tiene sentido si `perf_bench` se vuelve puerta de CI; aplazar. |

## 4. Qué no copiar

- **La política «nunca tests»** del `AGENTS.md` de strobe (se verifica con
  calibración en dispositivos reales). Capturador tiene suite y la necesita;
  el patrón bueno es calibrar el arnés, no eliminar las pruebas.
- **El tamaño**: `src/app/bench.rs` tiene 14 147 líneas y `SPEC.md` 10 019.
  Capturador acaba de dividir módulos grandes; no volver a monolitos ni
  importar la masa documental.
- **Sondas específicas de V8/Chromium/WebKit/ETW/Perfetto** y
  `heapsnap.rs`: son de un medidor de navegadores, no de una app nativa de
  captura.
- **El daemon HTTP/MCP completo**, tokens bearer y autostart por
  LaunchAgent/systemd: Capturador ya tiene bandeja y modelo de proceso.
- **El aparato secuencial completo** (Pocock, Hodges–Lehmann, familias,
  no-inferioridad) para cada micro-benchmark: para medir a mano es de más; se
  adopta solo lo barato.
- **Lanzamiento nuevo por bloque siempre**: en benchmarks en proceso sale
  carísimo; reservarlo a los casos que midan arranque.
- **`src/png.rs:15-57` como modelo de memoria**: acumula todos los IDAT y
  luego infla sin cota antes de validar dimensiones. Capturador ya optimizó su
  codificador (CAP-PNG-01); el decodificador de PNG del usuario debe topear.
- **El lock machine-wide y la cola entre usuarios**: para una app de
  instancia única es complejidad sin dueño.
- **La tabla de dependencias** (TLS de iOS, WebKit, FFmpeg…) y desactivar
  límites de `serde_json` en todas partes: mantener el árbol de dependencias
  de Capturador mínimo.

## 5. Fuentes leídas

strobe: `SPEC.md` §4.3 (222), §9.1 (3415), §9.3 (3660), §9.4 (3832), §10.3
(6274), §10.4 (6325), §14.1-14.2 (9025, 9093), §16 (9173) y §19 (9304);
`AGENTS.md`, `README.md`, `Cargo.toml`; `src/lib.rs`, `src/app/mod.rs`,
`src/app/bench/{sequential,slot,batch}.rs`, `src/stats.rs`,
`src/history/mod.rs`, `src/store.rs`,
`src/host/{paths,cache,disk,cycle_clock,jobs}.rs`, `src/engine.rs`,
`src/heapsnap.rs`, `src/png.rs`, `src/app/prune.rs`, `src/probe/memory.rs`,
`src/app/record.rs`.

Capturador (solo para aplicabilidad): `AGENTS.md`,
`docs/lecciones-ecosistema.md`, `docs/swarm-status.md`, `Cargo.toml`,
`src/history/retention.rs`, `src/history/scan.rs`, `src/gallery/thumbnails.rs`,
`src/preferences/store.rs`, `src/save_flow.rs`, `src/history/import.rs`,
`src/perf_bench.rs`.
