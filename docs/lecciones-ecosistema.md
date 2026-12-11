# Lecciones reutilizables del ecosistema

Ronda de rendimiento y división estructural en Capturador (Rust + Rune), cerrada
el 2026-12-11. Solo se recoge lo verificado en esta ronda; los números y su
detalle están en [BASELINE-perf](swarm/reports/BASELINE-perf.md),
[AFTER-perf](swarm/reports/AFTER-perf.md) y
[VERIFICACION-headless](swarm/reports/VERIFICACION-headless.md). Aplica a
Capturador, Mandao, Cajonera, Chivato, Papelillo, Insta Scouting y futuras apps
Rune.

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
