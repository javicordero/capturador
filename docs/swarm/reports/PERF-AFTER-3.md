# PERF-AFTER-3 · A/B de rendimiento de la ronda 3: headless, arranque, idle y memoria

Catálogo común: [capturador-windows-startup](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-windows-startup.json) (primer fotograma, §4.3) y
[capturador-windows-idle](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-windows-idle.json) (memoria en reposo, §5.2).

- **Fecha:** 2026-12-12
- **Alcance:** solo medición. No se modificó el árbol principal ni su historial; no hubo commits ni push. El único archivo escrito en el repositorio es este informe. Los worktrees y los perfiles temporales no se borran.
- **Convención:** 1 ms = 1 milisegundo; en memoria, 1 MB = 1 MiB = 1 048 576 bytes. Los decimales van con coma en la prosa y con punto dentro de las tablas. Δ = mediana new − mediana old, en las unidades de la métrica; Δ % sobre la mediana old; negativo = mejora. Se da el rango mín–máx de cada lado.

## 0. Resumen

| Bloque | Lectura |
|---|---|
| Headless (`--snap` + `--tree`) | Sin diferencias fuera del ruido: Δ de pared entre −3.9 y +2.3 ms (≤ 1.6 %). Salida determinista e idéntica entre lados (mismos hashes de PNG y árbol). |
| Arranque con ventana | `ventana` 17 → 8 ms y `on_ready` 27 → 18 ms (medianas). `preferences` 0 en ambos; `on_created` 8 → 7 ms. El working set al cierre es el mismo (~34.5 MB). |
| Idle 90 s | Sin diferencia atribuible: CPU 0.297 → 0.25 s (rangos solapados) y working set 102.5 MB en ambos. |
| Memoria (`memory_probe_4k_dib`) | Pico 104.5 → 72.8 MB (−31.7 MB, −30.3 %). |

## 1. Worktrees, builds y preflight

| Lado | Worktree | Commit |
|---|---|---|
| `old` | `C:\Users\Usuario\AppData\Local\Temp\opencode\perf-ab\old` | `3a83fb5` («test(perf): extend the benchmark harness for the new hot paths») |
| `new` | `C:\Users\Usuario\AppData\Local\Temp\opencode\perf-ab\new` | `47af9e8` («docs(swarm): record the performance round 3c2 worker reports and integration») |

Ambos worktrees estaban limpios (`git status --porcelain` vacío) antes de medir.

Builds (uno por worktree, con target propio):

```powershell
# en ...\perf-ab\old
$env:CARGO_TARGET_DIR = '...\perf-ab\target-old'
cargo build --release --locked --features rune/tooling

# en ...\perf-ab\new
$env:CARGO_TARGET_DIR = '...\perf-ab\target-new'
cargo build --release --locked --features rune/tooling
```

Ambos terminan con exit 0 (2 min 04 s el de old y 2 min 01 s el de new, lanzados en paralelo).

**Preflight de tooling:** `capturador.exe --help` sale con 0 y escribe la ayuda de Rune (4351 B en stderr) en los dos lados; `--list-scenes` lista las escenas y sale con 0 para panel (`vacio … combinar`), hud (`sesion, claro`) y settings (`general … claro`). La feature `rune/tooling` está activa en ambos binarios.

Los mismos binarios con tooling se usaron para el arranque con ventana y el idle (sin flags headless el camino es el de ventana). No se midió un build sin tooling: la comparación A/B es entre lados con el mismo perfil.

## 2. Condiciones de la máquina

| Dato | Valor |
|---|---|
| CPU | AMD Ryzen 7 7800X3D (8 núcleos, 16 hilos) |
| RAM | 32 GB (32729624 KB visibles); libre al terminar la campaña: 10258092 KB |
| SO | Windows 11 Pro 10.0.26300 |
| Toolchain | cargo 1.100.1 (3acc79c0c 2026-11-05), rustc 1.100.1 (20ddd0171 2026-11-25) |
| Plan de energía | **Equilibrado** (`381b4222-f694-41f0-9685-ff5bb260df2e`); no se cambió |
| Perfiles usados | `...\perf-ab\localdata-old` y `...\perf-ab\localdata-new` (nunca el perfil real) |
| Carga | Procesos ajenos no controlados (OpenCode, navegador, Explorer y builds de otras sesiones); las rondas con `cargo`/`rustc` ajenos se descartaron (§7) |

No se tocó el registro de Windows ni las preferencias reales de forma manual: cada lado usó su propio `LOCALAPPDATA`. Matiz honesto: `LOCALAPPDATA` aísla preferencias, historial y cachés, pero no `HKCU`; la app, al arrancar, lee el registro (idioma, Impr Pant) como en cualquier ejecución normal y yo no lo modifiqué.

## 3. Headless: `--snap` con `--tree`

Comando exacto por pasada (mismo para los dos lados; solo cambia el ejecutable y el `LOCALAPPDATA`):

```powershell
$env:LOCALAPPDATA = '...\perf-ab\localdata-old'   # localdata-new en el otro lado
$env:CAPTURADOR_SHOT = 'panel'                     # hud | settings
capturador.exe --snap <png> --tree <json> --settle --scale 2 --scene lote --size 572x176
# hud:      --scene sesion   (sin --size)
# settings: --scene general  (sin --size)
```

- Tiempo de pared medido con `Stopwatch` alrededor de `System.Diagnostics.Process` (desde `Start` hasta `WaitForExit`), con stdout/stderr redirigidos. Se descartó la primera campaña hecha con `Start-Process -Wait` porque el redireccionamiento de PowerShell inflaba la pared ~750 ms (§7).
- 5 pasadas por escena y lado, alternando old,new,old,new…; `cargo`/`rustc` ajenos comprobados antes y después de cada pasada: **ninguna ronda descartada** en esta campaña.

### 3.1 Tabla por métrica

| Escena | n | old mediana (ms) | new mediana (ms) | Δ ms | Δ % | old mín–máx | new mín–máx |
|---|---:|---:|---:|---:|---:|---|---|
| panel | 5 | 237.6 | 236.2 | −1.4 | −0.6 % | 235.6–262.2 | 231.8–237.1 |
| hud | 5 | 237.9 | 234.0 | −3.9 | −1.6 % | 225.9–245.1 | 226.4–239.6 |
| settings | 5 | 250.1 | 252.4 | +2.3 | +0.9 % | 248.6–265.3 | 248.8–259.7 |

Dentro de la pared, el desglose que imprime Rune en stderr (mediana de 5):

| Escena | gpu init old | gpu init new | first frame old | first frame new |
|---|---:|---:|---:|---:|
| panel | 177.3 | 176.0 | 7.14 | 6.89 |
| hud | 183.2 | 179.7 | 5.46 | 5.35 |
| settings | 177.1 | 178.4 | 8.12 | 8.14 |

`gpu init` domina la pared; `first frame` es 5–8 ms. Las diferencias de pared (≤ 3.9 ms) son del orden del ruido de arranque del proceso.

### 3.2 Salida: tamaño, hash y determinismo

Hash = prefijo de 16 hex del SHA-256. Las 5 pasadas de cada lado y **ambos lados entre sí** producen el mismo PNG y el mismo árbol para cada escena; exit code 0 en las 30 ejecuciones.

| Escena | PNG | bytes PNG | hash PNG | bytes árbol | hash árbol |
|---|---|---:|---|---:|---|
| panel | 1144×352 | 38419 | `CA973DDBAE96B981` | 33360 | `F8E487C332CE4279` |
| hud | 668×136 | 13866 | `3FF5CE050A8DCC87` | 7780 | `43A858C41E0FDEF7` |
| settings | 1600×1280 | 87475 | `FAD14B1D39B0D31F` | 51785 | `792126045CFD33A4` |

### 3.3 Pasadas individuales (pared en ms)

| Ronda | panel old | panel new | hud old | hud new | settings old | settings new |
|---:|---:|---:|---:|---:|---:|---:|
| 1 | 262.2 | 236.6 | 237.9 | 239.6 | 265.3 | 259.7 |
| 2 | 237.1 | 237.1 | 238.5 | 237.1 | 248.6 | 252.4 |
| 3 | 237.6 | 235.3 | 230.9 | 230.8 | 260.0 | 252.6 |
| 4 | 235.6 | 231.8 | 225.9 | 226.4 | 250.0 | 248.8 |
| 5 | 247.3 | 236.2 | 245.1 | 234.0 | 250.1 | 250.6 |
| **Mediana** | **237.6** | **236.2** | **237.9** | **234.0** | **250.1** | **252.4** |

La ronda 1 de cada lado es la más fría (caché de shaders propia de cada `LOCALAPPDATA`).

## 4. Arranque con ventana real (marcas `[startup]`)

Método por pasada:

```powershell
# entorno del proceso hijo
$env:LOCALAPPDATA = '...\perf-ab\localdata-<lado>'
$env:CAPTURADOR_DIAG = '1'
$env:CAPTURADOR_DIAG_FILE = '...\perf-ab\diag-<lado>-r<k>.txt'
# lanzar capturador.exe SIN flags, con System.Diagnostics.Process
# sondear cada 10 ms: MainWindowHandle != 0 y el fichero contiene "[startup] primer_frame"
# cerrar SOLO ese PID (Stop-Process -Id ... -Force) y esperar a que salga
```

5 pasadas por lado, alternando old,new. `CAPTURADOR_SHOT` no está definido. No hubo reintentos. La ventana del panel nace visible; el cierre es forzado por PID y no toca ninguna otra instancia.

### 4.1 Marcas comunes (ambos lados)

| Marca / métrica | n | old mediana | new mediana | Δ | old mín–máx | new mín–máx |
|---|---:|---:|---:|---:|---|---|
| `preferences` (ms) | 5 | 0 | 0 | 0 | 0–0 | 0–0 |
| `ventana` (ms) | 5 | 17 | 8 | −9 (−52.9 %) | 16–25 | 8–9 |
| `on_created` (ms) | 5 | 8 | 7 | −1 (−12.5 %) | 7–8 | 7–8 |
| `primer_frame` old ↔ `on_ready` new (ms) | 5 | 27 | 18 | −9 (−33.3 %) | 26–35 | 17–18 |
| pared→ventana (ms, sondeo) | 5 | 25.5 | 16.5 | −9 | 14.6–47.2 | 15.2–25.9 |
| pared→marca en fichero (ms) | 5 | 49.7 | 42.6 | −7.1 | 41.6–73.1 | 34.0–45.2 |
| CPU al cierre (s) | 5 | 0.047 | 0.047 | 0 | 0.031–0.078 | 0.047–0.078 |
| working set al cierre (MB) | 5 | 34.5 | 34.7 | +0.2 | 34.0–35.6 | 31.9–35.5 |
| privada al cierre (MB) | 5 | 39.0 | 39.1 | +0.1 | 38.8–39.1 | 38.5–39.1 |

La fila `primer_frame` old ↔ `on_ready` new compara el mismo punto lógico: en `old` la marca `primer_frame` se escribe al **inicio** del callback `on_ready`; en `new` se escribe `on_ready` en ese mismo punto. No se usa la marca legada `primer_frame` de `new`, que se escribe al final del callback (§8).

### 4.2 Marcas que solo existen en `new`

`new` añade marcas que `old` no tiene; no se equiparan a nada de `old`:

| Marca nueva | n | mediana | mín–máx | Lectura |
|---|---:|---:|---|---|
| `primer_frame_real` (ms desde el origen del proceso) | 5 | 27 | 27–29 | Primer frame real de Rune, marca `frame.first.presented`; **no** es `primer_frame` |
| `on_ready` (ms) | 5 | 18 | 17–18 | Inicio del callback `on_ready` |
| `factory` (ms) | 5 | 0 | 0–0 | Fin de la factory |
| `t0_proceso` (ms antes de `run()`) | 5 | 7 | 7–9 | Edad del proceso al entrar en `run()` |
| volcado `[marks]` | 5 | 34 marcas | — | Libro de marcas de Rune completo (gpu, ventana, frame, Capturador) |

### 4.3 Pasadas individuales

| Ronda | Lado | pared→ventana | pared→fichero | preferences | ventana | on_created | on_ready | primer_frame (legado) | primer_frame_real | CPU (s) | WS (MB) | Privada (MB) |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | old | 26.4 | 64.2 | 0 | 25 | 8 | – | 35 | – | 0.078 | 35.6 | 39.1 |
| 1 | new | 16.5 | 34.5 | 0 | 9 | 7 | 18 | 18 | 29 | 0.078 | 31.9 | 38.5 |
| 2 | old | 14.6 | 49.7 | 0 | 16 | 8 | – | 27 | – | 0.031 | 35.4 | 39.0 |
| 2 | new | 15.3 | 34.0 | 0 | 8 | 7 | 17 | 18 | 27 | 0.047 | 32.0 | 38.6 |
| 3 | old | 14.6 | 41.6 | 0 | 18 | 7 | – | 27 | – | 0.062 | 34.1 | 38.8 |
| 3 | new | 25.9 | 44.3 | 0 | 8 | 7 | 17 | 18 | 28 | 0.062 | 35.2 | 39.1 |
| 4 | old | 47.2 | 73.1 | 0 | 17 | 8 | – | 26 | – | 0.031 | 34.0 | 38.8 |
| 4 | new | 15.2 | 42.6 | 0 | 8 | 7 | 18 | 18 | 27 | 0.047 | 34.7 | 39.1 |
| 5 | old | 25.5 | 42.0 | 0 | 17 | 8 | – | 26 | – | 0.047 | 34.5 | 39.0 |
| 5 | new | 25.3 | 45.2 | 0 | 8 | 8 | 18 | 18 | 27 | 0.047 | 35.5 | 39.1 |

## 5. Idle (90 s)

Método: `capturador.exe` sin argumentos, `LOCALAPPDATA` aislado por lado, sin `CAPTURADOR_DIAG`. A los 5 s se lee el working set; a los 90 s, CPU acumulada, working set, pico y memoria privada con el objeto `Process` (equivalente a `Get-Process`). Después se cierra **solo ese PID**. 3 pasadas por lado, alternando old,new.

### 5.1 Tabla por métrica

| Métrica | n | old mediana | new mediana | Δ | old mín–máx | new mín–máx |
|---|---:|---:|---:|---:|---|---|
| CPU acumulada en 90 s (s) | 3 | 0.297 | 0.25 | −0.047 | 0.266–0.297 | 0.219–0.297 |
| working set a 5 s (MB) | 3 | 102.5 | 102.5 | 0 | 102.4–102.5 | 102.5–102.6 |
| working set a 90 s (MB) | 3 | 102.5 | 102.5 | 0 | 102.4–102.5 | 102.5–102.6 |
| pico de working set (MB) | 3 | 109.7 | 109.6 | −0.1 | 109.6–109.7 | 109.5–109.6 |
| memoria privada (MB) | 3 | 105.3 | 104.6 | −0.7 | 104.2–106.0 | 104.4–105.1 |

0.297 s de CPU en 90 s = 0.33 % de un núcleo; 0.25 s = 0.28 %. Los rangos se solapan: no hay diferencia atribuible. Hilos y handles: 16 / 488 en las 6 pasadas, en ambos lados.

### 5.2 Pasadas individuales

| Ronda | Lado | CPU (s) | WS 5 s (MB) | WS 90 s (MB) | Pico (MB) | Privada (MB) | Intentos |
|---:|---|---:|---:|---:|---:|---:|---:|
| 1 | old | 0.266 | 102.4 | 102.4 | 109.7 | 105.3 | 1 |
| 1 | new | 0.250 | 102.5 | 102.5 | 109.6 | 105.1 | 1 |
| 2 | old | 0.297 | 102.5 | 102.5 | 109.7 | 104.2 | 1 |
| 2 | new | 0.297 | 102.5 | 102.5 | 109.6 | 104.6 | 11 |
| 3 | old | 0.297 | 102.5 | 102.5 | 109.6 | 106.0 | 1 |
| 3 | new | 0.219 | 102.6 | 102.6 | 109.5 | 104.4 | 19 |

«Intentos» cuenta los intentos totales: los descartados por `cargo`/`rustc` ajenos se repitieron y no aparecen como pasadas (§7).

## 6. Memoria

| Momento | old mediana (MB) | new mediana (MB) |
|---|---:|---:|
| working set al cierre del arranque (justo tras `on_ready`) | 34.5 | 34.7 |
| working set en idle a 5 s | 102.5 | 102.5 |
| working set en idle a 90 s | 102.5 | 102.5 |
| pico en idle | 109.7 | 109.6 |
| memoria privada en idle | 105.3 | 104.6 |
| `memory_probe_4k_dib`, modo `new` (pico) | 104.5 | 72.8 |

El working set del arranque (34.5 MB) y el de idle (102.5 MB) son **momentos distintos**: no se leen como crecimiento ni como regresión, y ambos lados coinciden.

### 6.1 Sonda `memory_probe_4k_dib`

Binario de pruebas release de cada lado (`cargo test --release --locked --features rune/tooling --no-run`), filtro exacto `clipboard::windows::tests::memory_probe_4k_dib --exact --ignored --nocapture --test-threads=1`, `CAPTURADOR_MEM_PROBE=old|new`. El pico se muestrea cada 40 ms con `PeakWorkingSet64`. 5 pasadas por combinación (20 ejecuciones), todas con exit 0.

| Modo | Lado | n | mediana (MB) | mín–máx (MB) |
|---|---|---:|---:|---|
| `old` | old | 5 | 104.5 | 104.5–121.2 |
| `old` | new | 5 | 104.5 | 104.4–121.2 |
| `new` | old | 5 | 104.5 | 104.5–121.2 |
| `new` | new | 5 | 72.8 | 72.8–72.8 |

Pasadas: modo `old`/lado `old` = 121.2 / 104.5 / 104.5 / 104.5 / 104.5; modo `old`/lado `new` = 121.2 / 104.5 / 104.5 / 104.5 / 104.4; modo `new`/lado `old` = 121.2 / 104.5 / 104.5 / 104.5 / 104.5; modo `new`/lado `new` = 72.8 en las cinco. La primera pasada de cada combinación en el lado `old` marca 121.2 (fría) y no entra en la mediana. Diferencia de medianas: **−31.7 MB (−30.3 %)**. Incluye la base del arnés de pruebas, que no se resta.

**Abrir/cerrar el panel: no medido.** El panel ya está abierto al arrancar; cerrarlo y abrirlo exige interactuar con el atajo global o la bandeja reales. No es automatizable sin tocar la UI real, así que no se intentó.

## 7. Rondas descartadas y carga ajena

- **Campaña headless inicial (descartada entera).** Con `Start-Process -Wait` y redirección de stdout/stderr, la pared medida era ~1006–1045 ms para las tres escenas, frente a 226–265 ms medidas con el API de `Process`. El exceso (~750 ms) es del arnés de PowerShell, no de la app. Ninguna cifra de esa campaña aparece en este informe.
- **Idle:** `new` ronda 2 necesitó 11 intentos y `new` ronda 3, 19; los intentos descartados vieron `cargo`/`rustc` ajenos antes o después de la pasada y se repitieron. No se mató ningún proceso ajeno.
- **Sin reintentos:** headless final, arranque con ventana y sonda de memoria.
- La comprobación de carga ajena es antes y después de cada pasada: una carga que empiece y termine dentro de una pasada no sería detectable (límite conocido también en PERF-AFTER-2).

## 8. Qué NO es comparable y por qué

- **Marcas nuevas de `new`:** `primer_frame_real`, `on_ready`, `factory`, `t0_proceso` y el volcado `[marks]` no existen en `old`. `primer_frame_real` se mide desde el origen del proceso hasta `frame.first.presented`; no se equipara a `primer_frame` (que en `old` es la entrada de `on_ready`, medida desde la factory).
- **`primer_frame` legado:** cambia de punto entre lados. En `old` se escribe al inicio de `on_ready`; en `new`, al final (después del volcado). La comparación válida es `old` `primer_frame` ↔ `new` `on_ready` (§4.1).
- **pared→ventana:** sondeo cada 10 ms y refresco de `MainWindowHandle`; resolución ±10 ms. No sirve para diferencias menores.
- **pared→marca en fichero:** incluye creación del proceso, arranque y sondeo del fichero; no es un tiempo interno de la app.
- **Headless:** la pared incluye el arranque del proceso y `gpu init` (~176–183 ms, dominante); el `first frame` es 5–8 ms. Diferencias menores de 5 ms son ruido. La primera pasada de cada lado es fría (caché de shaders en su `LOCALAPPDATA`).
- **`gpu init` absoluto:** 176–183 ms aquí frente a 197–314 ms en PERF-W-X1: otro día y otra carga de máquina; no es una regresión y no se atribuye a la ronda.
- **Working set del arranque vs idle:** 34.5 MB frente a 102.5 MB son momentos distintos (justo tras `on_ready` frente a 5 s de ventana viva). No se leen como crecimiento ni como regresión; ambos lados coinciden.
- **CPU en idle:** 0.25–0.297 s en 90 s está cerca de la resolución del contador y los rangos se solapan; no hay diferencia atribuible.
- **Sonda de memoria:** incluye la base del arnés de pruebas (no restada) y la primera pasada fría del lado `old` (121.2 MB). Solo compara picos, no residencia estable.
- **Build con tooling:** arranque e idle se midieron con el build `--features rune/tooling` (igual en ambos lados). Los absolutos pueden diferir de PERF-BASE-1, que usó un release sin tooling; la comparación A/B es válida porque ambos lados usan el mismo perfil.
- **Alcance:** solo Windows, escenas sintéticas y carga ajena no controlada; el plan de energía no se cambió.

## 9. Reproducir

1. `git worktree` de `3a83fb5` (old) y `47af9e8` (new); compilar cada uno con `CARGO_TARGET_DIR` propio y `cargo build --release --locked --features rune/tooling`.
2. Comprobar `capturador.exe --help` (debe imprimir los flags de Rune y salir con 0) y `--list-scenes` por `CAPTURADOR_SHOT`.
3. Headless: `LOCALAPPDATA` aislado por lado; `CAPTURADOR_SHOT=panel|hud|settings`; `--snap … --tree … --settle --scale 2 --scene <escena>` (más `--size 572x176` en panel). Medir con el API de `Process`, no con `Start-Process -Wait`.
4. Arranque: `CAPTURADOR_DIAG=1` y `CAPTURADOR_DIAG_FILE` propio por pasada; esperar a que exista la ventana y a la marca `primer_frame` en el fichero; cerrar solo ese PID y leer las líneas `[startup]` y `[marks]`.
5. Idle: lanzar el exe sin flags con `LOCALAPPDATA` aislado, esperar 90 s, leer CPU/working set/pico/privada y cerrar solo ese PID.
6. Memoria: `cargo test --release --locked --features rune/tooling --no-run`, ejecutar `clipboard::windows::tests::memory_probe_4k_dib --exact --ignored --nocapture --test-threads=1` con `CAPTURADOR_MEM_PROBE=old|new` y muestrear `PeakWorkingSet64` cada 40 ms.