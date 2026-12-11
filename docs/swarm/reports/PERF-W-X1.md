# PERF-W-X1: diagnóstico del «cuelgue» headless con `--snap`

- **Fecha:** 2026-12-12
- **Commit:** `7b63569` (`7b635692e84722b4956d4eeaf5d9e445f3b0d02f`)
- **Alcance:** solo diagnóstico. No se editó código, no se recompiló nada y no hubo
  commits ni push. Este informe es el único archivo escrito.
- **Regla de procesos:** solo se cerraron por PID los procesos lanzados por este
  worker; no se tocó ninguna instancia de Capturador del usuario.

## Resumen

El camino headless **no está colgado**. El `target\release\capturador.exe`
que hay ahora fue construido **sin la feature `rune/tooling`**; en ese build
Rune no parsea ningún flag headless y la app arranca **con ventana**
(`keep_running`), que es lo que se observa como «cuelgue»: ventana
«Capturador» viva, sin PNG, sin árbol y sin salida.

Con un binario **con** `rune/tooling` ya presente en el propio `target`
(`target\release\build\capturador\63a60d0740564451\out\capturador.exe`),
las 12 combinaciones probadas (panel, hud y settings; con y sin
`--settle`/`--tree`) terminan en **0,34–0,41 s** con PNG y árbol correctos.
La ruta de código headless es la misma que en `e47efd3`: entre ambos commits
solo cambiaron documentos.

## 1. Reproducción

### 1.1 Binario actual: `target\release\capturador.exe`

Arnés (PowerShell): `Start-Process` con stdout/stderr redirigidos a archivo,
espera acotada, muestreo de CPU/working set/ventana y cierre **solo** del PID
lanzado:

```powershell
$env:CAPTURADOR_SHOT = 'panel'   # panel | hud | settings
$p = Start-Process .\target\release\capturador.exe -NoNewWindow -PassThru `
  -RedirectStandardOutput out.txt -RedirectStandardError err.txt `
  -ArgumentList @('--snap', $png, '--tree', $tree, '--settle', '--scale','2',
                  '--size','572x176','--scene','lote')
$p.WaitForExit(10000)   # 8–10 s por caso
```

Resultado (panel, hud y settings; con y sin `--settle`/`--tree`; 8–10 s):

| Caso | ¿Termina? | PNG/árbol | CPU al cerrar | Ventana |
|---|---|---|---|---|
| panel `--snap --tree --settle` | **No** (10 s) | NO / NO | 0,219 s | «Capturador» |
| panel `--snap` | **No** | NO / — | 0,234 s | «Capturador» |
| panel `--tree` | **No** | — / NO | 0,219 s | «Capturador» |
| hud `--snap --tree --settle` | **No** (8 s) | NO / NO | 0,250 s | «Capturador» |
| settings `--snap --tree --settle` | **No** (8 s) | NO / NO | 0,281 s | «Capturador» |

Salida exacta (stdout vacío; stderr completo, una sola línea):

```
rune: GPU "NVIDIA GeForce RTX 4080 SUPER" (wgpu; Dx12, DiscreteGpu, 0000:01:00.0): the GPU driving the primary display
```

No aparece la línea de resumen `rune: … gpu init … first frame …`, ni
`first frame`, ni PNG, ni árbol. Working set estable en ~101,3 MiB.

### 1.2 El mismo binario ignora todos los flags

| Invocación | Comportamiento observado |
|---|---|
| `--list-scenes` | ventana + GPU; **no imprime escenas**; no termina |
| `--list-windows` | ventana + GPU; no imprime ventanas; no termina |
| `--html out.html` | ventana + GPU; no escribe HTML; no termina |
| `--tree … --scene apariencia` (escena inválida) | ventana + GPU; **no** da error; no termina |
| `--help` | ventana + GPU; **no imprime ayuda**; no termina |
| `--snap x.png --scale 0` | ventana + GPU; no valida; no termina |
| `--snap` (sin valor) | ventana + GPU; no da error; no termina |

Esto es exactamente el contrato documentado para un release sin la feature:
«Off, a release app … parses no Rune flags from the process command line»
(`crates/rune/Cargo.toml`). Nota: contra lo que se daba por supuesto en el
contexto, en **este** binario `--list-scenes` tampoco funciona.

### 1.3 Binario con tooling ya presente en `target`

Se localizó `target\release\build\capturador\63a60d0740564451\out\capturador.exe`
(mtime 2026-12-11 22:41:04, 40 342 528 B). `--help` imprime la ayuda con
`--snap`, `--tree`, `--settle`, etc. y sale con 0. Misma matriz, mismo equipo,
mismo GPU, `LOCALAPPDATA` aislado:

| Caso (panel 572×176, hud, settings) | Pared | PNG | Árbol |
|---|---:|---|---|
| panel `--snap` | 0,41 s | 38 419 B | — |
| panel `--snap --settle` | 0,35 s | 38 419 B | — |
| panel `--tree` | 0,36 s | — | 33 360 B |
| panel `--snap --tree --settle` | 0,36 s | 38 419 B | 33 360 B |
| hud `--snap` / `--settle` / `--tree` / ambos | 0,34–0,38 s | 13 866 B | 7 780 B |
| settings `--snap` / `--settle` / `--tree` / ambos | 0,35–0,37 s | 87 475 B | 51 785 B |

- Exit code 0 comprobado con `Start-Process -Wait` en una pasada de panel.
- Dimensiones: panel 1144×352, hud 668×136, settings 1600×1280 (= tamaño ×
  `--scale 2`).
- Perfil de Rune: `gpu init` 197–314 ms, `first frame` 5,9–19,1 ms.
- `--list-scenes` sale en 0,03 s con `vacio, uno, lote, seleccion, sesion,
  claro, modos, combinar`.

## 2. Evidencia binaria

| Binario | SHA-256 | ¿Contiene `this build has no agent tooling`? | ¿Headless? |
|---|---|---|---|
| `target\release\capturador.exe` | `EF63AB22…985` | **Sí** | **No** |
| `…\build\capturador\6de9413361bb41d9\out\capturador.exe` | `EF63AB22…985` (idéntico) | Sí | No |
| `…\build\capturador\63a60d0740564451\out\capturador.exe` | `2DDA1FA5…AB8` | **No** | **Sí** |

El literal `WITHOUT_TOOLING` solo se compila con
`not(any(feature = "tooling", debug_assertions))`
(`crates/rune/src/tooling.rs`). Su presencia en el exe release es prueba
directa de que ese binario se construyó sin `rune/tooling`. El binario con
tooling no lo contiene.

## 3. Ruta headless en el código

1. `src/main.rs`: con `--snap`/`--tree` llama a `rune::run(ui::spec())`
   (o `rune::run(...)` por `CAPTURADOR_SHOT`); no pasa por `ui::run`.
2. `rune::App::run_start` → `Args::try_parse_process_split()` →
   `args.headless()` (`crates/rune/src/tooling/args.rs`).
   - Con tooling: `--snap`, `--tree`, `--list-scenes`, `--html`, … son
     headless → `try_headless`.
   - **Sin tooling:** no se parsea ningún flag; `headless()` es falso →
     `window::run` (ventana real, `keep_running`), que es el caso observado.
3. `crates/rune/src/tooling/headless.rs`: `run_headless_pool` crea el GPU
   (`Gpu::for_headless_setup`), el renderer offscreen, corre el bucle de
   frames y al final escribe PNG/árbol y el resumen
   (`report_run_summary`, `capture.rs:254`).
4. `src/ui/run.rs` y `src/ui/demo.rs` solo aportan el `AppSpec` (escenas y
   estado); no intervienen en el bucle headless ni en la espera.

La línea de GPU que se ve en el «cuelgue» sale de `rune-gpu/src/pick.rs:593`
durante la creación del dispositivo de la **ventana**; no indica progreso
headless. Con tooling la misma línea dice «the GPU a window would get (it
drives the primary display)», mientras que en la ruta con superficie dice
«the GPU driving the primary display».

## 4. Git: `e47efd3..HEAD`

```
7b63569 docs: track the XPLAT research reports
56def97 docs: add reusable lessons for the Rune ecosystem
ccb8083 docs: update project status with the performance round
3ed61e8 docs: add the headless verification report
5593fd9 docs: record the reproducible performance baseline and final measurements
```

`git diff --stat e47efd3..HEAD`: 14 archivos, **todos** `docs/`
(`docs/plan.md`, `docs/pruebas.md`, informes…). `git diff e47efd3..HEAD --
src/ui/run.rs src/ui/demo.rs src/main.rs` está **vacío**, y también el de
`Cargo.toml`/`Cargo.lock`. La revisión de Rune es la misma en ambos commits
(`a32440d`). No hay ningún cambio de código que pueda haber roto la salida
headless.

## 5. Determinismo, escena/GPU, ¿espera o bucle?

- **Determinista:** 3 pasadas de panel `--snap --tree --settle` con el binario
  con tooling dan el mismo PNG (`CA973DDBAE96B981…`) y el mismo árbol
  (`F8E487C332CE4279…`), 0,35–0,36 s.
- **No depende de escena ni GPU:** panel, hud y settings se comportan igual;
  el mismo equipo/GPU funciona con el binario con tooling y no con el release.
- **En el «cuelgue» el proceso espera, no hace bucle:** CPU acumulada 0,219 s
  a 1 s y la misma a 10 s (panel); 20 hilos, el principal en
  `Wait/UserRequest` (bucle de mensajes) y el resto `Wait/EventPairLow`.
  No hay consumo de CPU ni crecimiento de memoria: es la ventana idle.

## 6. Hipótesis

- **H1 (causa raíz, confirmada):** el `target\release\capturador.exe`
  actual se construyó sin `rune/tooling`. Evidencia: literal
  `WITHOUT_TOOLING` presente; `--help`, `--scale 0`, `--snap` sin valor y
  `--list-scenes` ignorados; ventana «Capturador» viva con CPU plana; el
  mismo árbol de código con tooling termina en 0,35 s.
- **H2 (por qué PERF-BASE-1 vio 13 intentos colgados; plausible, no
  demostrada):** tras `cargo clean -p capturador` + `cargo build --release`
  para medir idle (§2 de PERF-BASE-1), los intentos headless usaron ese
  binario sin tooling; la comprobación de `--list-scenes` que cita el informe
  correspondería a la build anterior con tooling. Encaja con el
  comportamiento idéntico de los 13 intentos (ventana, línea de GPU, sin
  salida) y con que el binario actual sea el no-tooling.
- **H3 (descartada):** cuelgue del camino headless en GPU, escena o espera de
  frame. Las 12 combinaciones con tooling terminan en <½ s, de forma
  determinista, con PNG y árbol.
- **H4 (descartada):** regresión entre `e47efd3` y `HEAD`. El diff solo
  toca `docs/`; no cambian fuentes, dependencias ni la revisión de Rune.

## 7. Workaround para verificar headless mientras tanto

Sin tocar Rune ni recompilar (otra tarea usa cargo), usar el binario con
tooling que ya está en el árbol:

```
target\release\build\capturador\63a60d0740564451\out\capturador.exe
```

Preflight obligatorio antes de medir: `capturador.exe --help` debe imprimir
los flags de Rune y salir con 0. Si en su lugar se abre una ventana, ese
binario no sirve para headless.

```powershell
$exe = '.\target\release\build\capturador\63a60d0740564451\out\capturador.exe'
$env:CAPTURADOR_SHOT = 'panel'
& $exe --snap panel.png --tree panel.json --settle --scale 2 --size 572x176 --scene lote
```

Cuando cargo quede libre, la solución definitiva es
`cargo build --release --locked --features rune/tooling` (y no volver a
usar el binario release sin tooling para verificación headless).

## 8. Limitaciones

- No se puede demostrar por metadatos de build la feature exacta del exe con
  tooling encontrado (no hay `.fingerprint` en `target\release`); se
  clasificó por comportamiento (`--help`) y por ausencia de
  `WITHOUT_TOOLING`. Como entre `e47efd3` y `HEAD` no cambió ninguna
  fuente, cualquier build reciente del árbol es representativa.
- El exe con tooling está en `build\…\out`, un artefacto del build script;
  puede desaparecer en la próxima limpieza de `target`.
- No se probó `--frames`, `--video`, `--script` ni `--window`; el alcance
  es `--snap`/`--tree`/`--settle`.

## 9. Cómo repetirlo

1. `target\release\capturador.exe --help`: si no imprime ayuda y abre
   ventana, no es un binario headless.
2. Con un binario headless: `--list-scenes` debe listar las escenas y salir.
3. Lanzar la matriz panel/hud/settings con y sin `--settle`/`--tree`,
   midiendo pared, CPU y existencia/dimensiones de PNG y árbol.
4. Para el diagnóstico de «cuelgue»: muestrear CPU a 1, 3, 6 y 10 s y
   comprobar el estado de la ventana principal antes de cerrar por PID.
