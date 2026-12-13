# Lecciones reutilizables del ecosistema

Rondas de rendimiento y división estructural en Capturador (Rust + Rune),
cerradas el 2026-12-11 y el 2026-12-12. Solo se recoge lo verificado en cada
ronda; los números y su detalle están en
[BASELINE-perf](swarm/reports/BASELINE-perf.md),
[AFTER-perf](swarm/reports/AFTER-perf.md),
[VERIFICACION-headless](swarm/reports/VERIFICACION-headless.md),
[PERF-BASE-1](swarm/reports/PERF-BASE-1.md),
[PERF-BASE-2](swarm/reports/PERF-BASE-2.md),
[PERF-AFTER-2](swarm/reports/PERF-AFTER-2.md),
[PERF-AFTER-3](swarm/reports/PERF-AFTER-3.md),
[PERF-I1](swarm/reports/PERF-I1.md) y
[PERF-I2](swarm/reports/PERF-I2.md). Aplica a Capturador, Cacharrito, Cajonera,
Chivato, Papelillo, Insta Scouting y futuras apps Rune.

Guía de aplicación a otros repositorios: [Arquitectura Rune](arquitectura-rune.md).
Las [mediciones de scroll y consumidores 4K](rendimiento-scroll.md) amplían
las estimaciones históricas de las rondas anteriores.

## 1. Separar por responsabilidad, con fachada estable

El patrón que funcionó: el archivo raíz conserva la API pública y reexporta; los
submódulos agrupan una responsabilidad concreta (modelo, estado, vista, IO,
ventana, tests) y son privados del módulo.

- `preferences.rs` (4692 líneas) → `defaults, error, json, model, normalize,
  schema, store, system, test_support`.
- `settings_view.rs` (6491) → `api, model, state, render, rows, keys, look,
  captures, archive, general, popup, printscreen, hotkey_status…`.
- `history.rs` (3452) → `entry, layout, png, scan, import, recovery,
  retention`; `toast.rs` (3359) → `model, queue, layout, view, window, clock,
  thumbs, capture`; `printscreen.rs` (3085) → `record, integration, registry,
  state, messages`; `gallery` (2196), `hotkeys` (2038) y `panel_view`
  (1521) siguieron la misma forma.

Composición/ciclo de vida, estado, lógica de negocio, IO y vista quedan en
archivos distintos. Funcionó sin cambiar la API porque la raíz mantiene los
mismos tipos y funciones, los tests se movieron con su código
(`test_support.rs`, `tests.rs`) y la suite siguió en verde (1032 pasadas al
cierre). La división se hizo en commits separados y revisables, no de golpe.

## 2. Patrones que generalizan

- **Worker + generación para resultados obsoletos.** El ticket lleva una
  generación; al llegar el resultado se aplica solo si sigue vigente. Se usó en
  combinar del lote y en la vista previa del pin. Si se descarta, hay que
  limpiar el artefacto huérfano (`a9941f3`).
- **Guard RAII para `busy`.** `State::begin_op()` devuelve un token cuyo
  `Drop` libera; `busy` se deriva del conjunto de operaciones vivas. Libera
  también en pánico o error, y un token viejo no puede apagar una operación
  nueva.
- **Escritura coalescida en worker.** Un mapa `ruta → último trabajo`; el hilo
  de UI encola y no espera al disco. Solo se escribe el último estado por ruta.
- **Caché acotada con tope duro y presupuesto en frío.** Galería:
  `MAX_CACHED_THUMBS = 48` con desalojo por prioridad (visible > seleccionado >
  LRU) y `MAX_COLD_THUMBS = 0` al ocultarse; el panel recorta miniaturas al
  ocultarse y las pide de nuevo bajo demanda.
- **Escaneo incremental por (ruta, mtime, tamaño).** El historial cachea por id
  y clave (ruta, mtime, tamaño); al escanear lee y valida solo cabeceras PNG
  (firma, IHDR, chunks, IEND, CRC) sin decodificar píxeles. Hay un
  `clear_scan_cache()` explícito para poder medir en frío.
- **Una sola espera de composición por lote.** Al ocultar N ventanas se
  desactivan transiciones y se hace un único `DwmFlush` al final, no uno por
  ventana.
- **Una sola política de restauración.** `restore_permitted` decide igual en
  éxito, error, cancelación y pánico: el panel solo vuelve si su intención
  sigue siendo visible, la sesión solo si sigue activa.
- **`on_ready` para diferir trabajo secundario.** El arranque hace lo mínimo
  para el primer fotograma; limpieza de temporales, lecturas de registro y
  reconciliaciones se posponen a `on_ready`.
- **Medir antes/después con arnés ignorado reproducible.** Benchmarks
  `#[test] #[ignore]` en `cfg(test)` (no entran al binario), con las funciones
  reales y una fase cronometrada por paso. Primero baseline, luego el cambio,
  luego after con la misma metodología; si no hay baseline para un banco, vale
  solo el A/B interno de la misma ejecución.

## 3. Qué es específico de Capturador

No copiar a ciegas: las superficies `CAPTURADOR_SHOT`, el mutex de instancia
única, el layout del historial (`index.txt`, sidecars, `images/`), la política
de retención con `fsync`, la integración de Print Screen con el registro de
Windows, la variable `LOCALAPPDATA` del arnés y los detalles de DWM. Copiar el
patrón, no las constantes: 48 miniaturas, 224 px o 0 en frío son valores de esta
app y deben remedirse en cada una.

## 4. Reglas prácticas de verificación

- **Flags headless en release.** Rune en release sin la feature
  `rune/tooling` ignora `--snap`, `--tree`, `--list-scenes`… Compilar con
  `cargo build --release --locked --features rune/tooling` (o usar debug) y
  comprobar que el flag surtió efecto (imprime escenas y termina), no solo que
  no dio error.
- **Escenas demo.** Cada superficie tiene escenas; una escena inválida sale con
  código 2 y sin PNG ni árbol, que es el comportamiento correcto. Éxito = salida
  0, PNG no vacío y `warnings: []`.
- **Dimensiones por AppSpec × escala.** Verificar `viewport × --scale`
  (p. ej. panel 572×176 ×2 = 1144×352; Ajustes 800×640 ×2 = 1600×1280).
- **Comparar solo contra baseline comparable.** Si las dimensiones o el arnés
  cambiaron, no hay comparación: `docs/capturas` tenía tamaños antiguos. Y el
  tema del sistema puede ganarle a `--theme`, así que una diferencia de paleta
  no es una regresión.
- **Marcas de arranque.** `[startup]` vive en `ui::run` (ruta con ventana), no
  en la ruta headless; medir ambas por separado. El primer arranque en frío
  incluye lectura de preferencias.
- **Headless no prueba GPU ni ventana real.** No cubre translucidez, sombra
  DWM, redondeo nativo, DPI, foco/NOACTIVATE ni interacción; tampoco el camino
  asíncrono con placeholder si la escena siempre llega resuelta (eso lo cubren
  los tests unitarios).
- **Reportar mediana, mínimo y máximo** de varias pasadas; un único valor con
  ruido engaña (la tercera pasada del historial en el baseline fue 534,6 ms).

## 5. Números medidos que respaldan las enseñanzas

Solo de los informes, en este equipo y arnés (Ryzen 7 7800X3D, Windows 11,
datos sintéticos, caché del sistema caliente salvo `fsync`). No son objetivos
absolutos:

| Camino | Antes | Después | Lectura |
|---|---:|---:|---|
| Historial, escaneo de 50×1080p | 500,9 ms | 7,1 ms | −98,6 % (medido; misma fase, sin decodificar) |
| Importación al almacén (A/B interno) | 223,9 ms | 165,1 ms | −26,3 %; sin baseline, solo A/B |
| Combinar 8×1080p, total | 326,7 ms | 320,2 ms | −2,0 % (fases: encode ≈50 %, decode+combine ≈30 %, import ≈20 %) |
| Arranque con ventana, suma de fases | — | 47 ms mediana | 44–76 ms; pared hasta primer fotograma 57 ms |
| Arranque headless (Rune) | — | gpu init 193,4 ms; first frame 7,0 ms | La init de GPU domina; panel con `--snap` ≈350 ms de pared |

## 6. Checklist para una app nueva del ecosistema

- [ ] Raíz como fachada estable; submódulos por responsabilidad; tests junto a
      su código.
- [ ] Trabajo largo o bloqueante en worker, con generación y descarte de
      obsoletos (y limpieza de artefactos huérfanos).
- [ ] `busy` derivado de guards RAII, nunca un bool manual.
- [ ] Escrituras de estado coalescidas en worker; la UI no espera al disco.
- [ ] Cachés con tope duro y presupuesto en frío al ocultar.
- [ ] Escaneos incrementales por (ruta, mtime, tamaño), leyendo cabeceras.
- [ ] Una espera de composición por lote y una sola política de restauración.
- [ ] `on_ready` para todo lo que no hace falta para el primer fotograma.
- [ ] Arnés de rendimiento ignorado y reproducible, con baseline previo.
- [ ] Verificación headless con tooling: código de salida, dimensiones y
      warnings; saber qué no prueba.

## 7. Lecciones de la ronda 2026-12-12

Cada lección va marcada con lo que la respalda: **C** = código o prueba, **M** =
medición A/B en esta ronda, **H** = estimación sin medir.

- **Presupuesto en bytes con contabilidad real (C; panel 3 MiB, aviso 12 MiB).**
  Contar el raster ya decodificado (`w*h*4`), no el número de entradas: ocho
  miniaturas de 336² pesan 3,4 MiB aunque parezcan pocas. Sumar una vez cada
  `Image::id` (Rune comparte el raster por contenido), contar 0 lo pendiente o
  fallido y proteger lo que la vista dibuja. El tope de entradas y el de bytes
  son complementarios: el de bytes acota el pico, el de entradas evita trabajo
  de reconciliación.
- **Admisión de decodes (C).** Un semáforo con `Condvar` y permiso RAII limita
  los decodes concurrentes (2 en el pin) sin hilos nuevos: quien espera es un
  worker ya lanzado. El permiso se suelta también en error o pánico.
- **Lease de previews en uso (C).** El LRU no debe desalojar lo que una ventana
  sigue mostrando: sin lease se entra en desalojo → re-decode → desalojo con más
  ventanas que huecos. Con lease, el presupuesto se supera a propósito cuando hay
  más ventanas abiertas que cupo; eso es una decisión de producto explícita, no
  un fallo silencioso.
- **Validación estructural PNG sin decodificar (C; M en importación al
  historial: 48,8 → 17,6 ms).** Firma + IHDR + CRC por chunk + IEND + CRC-32
  global acepta un PNG íntegro sin materializar 33 MB RGBA a 4K. Es validación
  estructural, no de flujo: un IDAT con CRC correcto y zlib dañado pasa; para
  rechazarlo habría que inflar a un sumidero o aceptar el fallo del consumidor.
- **Coalescing de finalizaciones + drenaje al salir (C).** Un buzón que ejecuta
  todo en un update por turno evita 2N updates por N cambios sin fundir
  finalizaciones (orden y errores intactos). Y la salida rápida del anfitrión no
  corre destructores: hay que registrar un gancho de salida
  (`rune::fast_exit`) que espere a la cola de disco, con plazo.
- **Marcas de arranque honestas (M: `ventana` 17 → 8 ms, `on_ready` 27 → 18
  ms).** Un origen único (`process_age`) y una marca de primer frame real
  (`frame.first.*`) valen más que nombres heredados; si se conserva el alias
  legado, se documenta como lo que es y se escribe al final para que un arnés no
  corte el proceso antes de la marca real.
- **A/B con worktrees y arnés idéntico (M).** Dos worktrees (old/new) con el
  mismo `perf_bench.rs` verificado por `git diff`, builds con targets
  separados, ejecuciones alternadas old/new y descarte del par completo si
  aparece `cargo`/`rustc` ajeno antes o después. En Windows hay que esperar al
  proceso de un binario GUI (`Start-Process -Wait` o el API de `Process`), no
  con `&`: el solapamiento silencioso invalida la ronda entera.
- **Medir no es atribuir (M).** Una caída grande con dispersión grande sigue
  siendo una caída (`import_png` −93 %), pero −3 % en `DwmFlush` o −1,7 % en
  portapapeles es ruido. Y comparar dos implementaciones dentro del mismo
  binario (sonda `memory_probe_4k_dib`, 104,5 → 72,8 MB) no mide la ronda.
- **Streaming por filas con presupuesto agregado (C; M: combinar total −23,9
  %).** Decodificar → pegar → soltar retiene una entrada o una fila, no todas; el
  presupuesto se cuenta sobre el pico real (salida + retenidas), no sobre la suma
  de todas las entradas. El zero-fill solo donde se escribe fuera de orden.
- **Una sola lectura y derivar en vez de duplicar (C).** El mismo bloque del PNG
  alimenta el decode y el formato del portapapeles; el DIBV5 se deriva del DIB ya
  materializado. Menos copias y menos pico sin cambiar los formatos ofrecidos.
- **Top-k sin ordenar todo (C).** `select_nth_unstable_by` + `truncate` deja el
  mismo conjunto que ordenar y cortar, en O(n) esperado: con 5000 ítems y todo
  seleccionado ya no se ordenan 5000 para retener 48.
- **Memo por revisión, no por llamada (C; M: galería 5000 ítems −90,5 %).**
  Cachear textos/claves derivados con una revisión (id + campos + idioma) y
  recalcular el pie solo al cambiar el minuto. Un `RefCell` en la vista es
  aceptable si el tipo sigue siendo `Send`.
- **Tickets «última gana» y guard RAII para workers de UI (C).** El ticket
  (consulta/filtro, selección/retención) descarta el resultado obsoleto y relanza
  con el estado actual, sin campos nuevos en el estado; el guard libera `busy`
  también en pánico o error.
- **Liberar antes de materializar lo siguiente (C; magnitud H).** Soltar la
  imagen completa antes del RGBA de la preview recorta el pico; `drop(dimmed)`
  antes del recorte baja de 3F a 2F. El orden de las operaciones también es memoria.
- **Números diminutos no son señal (M).** Por debajo de ~0,05 ms manda la
  resolución del cronómetro: «0,2 → 0,0 ms (−100 %)» es un artefacto, no una
  mejora.

## 8. Propuestas reutilizables para las hermanas

Para Cacharrito, Cajonera, Chivato, Papelillo, Insta Scouting (y futuras apps Rune),
por coste/beneficio. Cada propuesta cita la evidencia de Capturador; las
constantes y los picos hay que remedirlos en cada app.

1. **Validación estructural antes de decodificar** en todo import de PNG
   (historial, lote, portapapeles): firma + IHDR + CRC por chunk + IEND.
   Capturador midió 48,8 → 17,6 ms y evita ~33 MB RGBA transitorios a 4K.
   Empezar extrayendo el verificador a un módulo común (`src/png.rs`).
2. **Presupuesto en bytes en toda caché de imágenes** (miniaturas de panel,
   aviso, galería): contar `w*h*4` deduplicado por `Image::id`, proteger lo
   visible y recortar al ocultar. El tope de entradas solo no acota el pico.
3. **Admisión + lease en cualquier cola de decodes** (pins, previews,
   miniaturas): semáforo con `Condvar`, generación comprobada antes de
   decodificar y LRU que no desaloja lo que está en uso.
4. **Streaming por filas con presupuesto agregado** en composición de imágenes
   (combinar, collages, exportaciones): una entrada o fila retenida, salida
   escrita una vez y error explícito que nombre el presupuesto.
5. **Coalescing de finalizaciones y drenaje al salir** en escritores de estado:
   buzón por turno de UI + gancho de salida con plazo. Aplicable a
   preferencias, ajustes, cachés persistentes y telemetría local si existiera.
6. **Marcas de arranque con origen único y primer frame real**, más un volcado
   de marcas del anfitrión: permite atribuir GPU/anfitrión/app sin tocar el
   anfitrión y evita optimizar el sitio equivocado (`gpu init` dominó la pared
   headless: 176–183 ms de ~236).
7. **Arnés de benchmarks ignorado y A/B con worktrees**: el mismo
   `perf_bench` en ambos lados, alternancia old/new, descarte por carga ajena y
   mediana de ≥5 pasadas. Sin esto, las cifras de humo no deciden nada.
8. **Memo por revisión y top-k sin ordenar** en listas grandes (galería,
   historial, pickers): revisión por ítem + idioma, `select_nth_unstable_by`
   para retener K y poda de selección una vez por frame.
9. **Tickets «última gana» + guard RAII** en paneles con workers (historial,
   galería, previsualizaciones): evita aplicar resultados viejos sin añadir
   estado nuevo.
10. **Una lectura y derivación** en portapapeles: los mismos bytes del bloque
    para decode y formato nativo, DIBV5 derivado del DIB. Menos copias con el
    mismo contrato de formatos.
11. **Sondas de memoria reales antes de prometer MB**: Capturador sigue sin
    sonda de working set para overlay, pin y miniaturas; sus cifras de búfer son
    H. Las hermanas deberían medir con `PeakWorkingSet64` desde el principio.

