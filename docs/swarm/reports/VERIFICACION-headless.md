# Verificación headless: arranque y superficies

Fecha: 2026-12-11. Commit: `e47efd3`. Sin cambios de código de producción,
sin commits. Equipo: Windows 11, sesión 1, GPU NVIDIA RTX 4080 SUPER.

## 0. Punto de partida (condiciona el arnés)

Dos hechos comprobados antes de medir:

1. **`cargo run --release` sin la feature `rune/tooling` ignora los flags
   headless.** En release sin esa feature Rune no parsea `--snap`, `--tree`,
   `--list-scenes`… (`crates/rune/Cargo.toml`: «Off, a release app … parses no
   Rune flags from the process command line»). Evidencia: `--list-scenes` no
   imprimía nada y dejaba un proceso vivo con ventana «Capturador»; con la
   feature imprime las escenas y termina. La build instalada (más antigua) se
   comporta igual, así que no es una regresión de este commit.
2. **Las marcas `[startup]` viven en `ui::run` (ruta con ventana), no en la
   ruta headless.** Un `--snap` con `CAPTURADOR_DIAG=1` no crea el archivo de
   marcas: `main.rs` llama a `rune::run(ui::spec())` y nunca pasa por
   `ui/run.rs`.

Por eso se compiló `cargo build --release --locked --features rune/tooling`
(solo una feature de compilación; la fuente no se tocó) y se midió:
(a) las marcas de arranque en la ruta con ventana, (b) el perfil que Rune
imprime en stderr para la ruta headless (`gpu init`, `first frame`).

## 1. Medición de arranque

### 1.1 Marcas `[startup]` (ruta con ventana, 5 arranques)

`CAPTURADOR_DIAG=1`, `CAPTURADOR_DIAG_FILE=<tmp>\win-diag-N.txt`; se espera a
que aparezca `primer_frame` y se cierra por PID.

| Run | preferences | ventana | on_created | primer_frame | suma | pared hasta primer_frame |
|---|---|---|---|---|---|---|
| 1 (frío) | 7 ms | 26 ms | 8 ms | 35 ms | 76 ms | 64 ms |
| 2 | 0 ms | 15 ms | 8 ms | 24 ms | 47 ms | 61 ms |
| 3 | 0 ms | 14 ms | 7 ms | 23 ms | 44 ms | 54 ms |
| 4 | 0 ms | 15 ms | 7 ms | 24 ms | 46 ms | 51 ms |
| 5 | 0 ms | 16 ms | 6 ms | 25 ms | 47 ms | 57 ms |

| Fase | Mediana | Mín | Máx |
|---|---|---|---|
| preferences | 0 ms | 0 ms | 7 ms |
| ventana | 15 ms | 14 ms | 26 ms |
| on_created | 7 ms | 6 ms | 8 ms |
| primer_frame | 24 ms | 23 ms | 35 ms |
| **total (suma de fases)** | **47 ms** | **44 ms** | **76 ms** |
| pared hasta primer_frame | 57 ms | 51 ms | 64 ms |

`preferences` es acumulativo desde su propio inicio (no desde el arranque);
`ventana` y `primer_frame` desde el inicio del cierre de `ui::run`;
`on_created` desde la creación de la ventana. El único valor alto es el primer
arranque en frío (lectura de preferencias); después queda en 0.

### 1.2 Ruta headless (perfil de Rune, 15 ejecuciones)

Extraído de `rune: … gpu init X ms, first frame Y ms` en stderr:

| Métrica | Mediana | Mín | Máx |
|---|---|---|---|
| gpu init | **193,4 ms** | 190,3 ms | 235,1 ms |
| first frame | **7,0 ms** | 4,3 ms | 8,6 ms |

La inicialización de GPU domina el arranque headless. Tiempo de pared total de
5 ejecuciones de panel con `--snap --settle` y escritura de PNG (incluye
creación del proceso): 341–397 ms, mediana **350 ms**.

### 1.3 Comparación con W4 (solo referencia metodológica)

W4 midió **~107 ms** hasta que existía `MainWindowHandle` (y 61 ms en otra
pasada), sondeando desde fuera del proceso. Aquí las marcas son internas
(`Instant` desde el inicio del cierre de arranque) y no cuentan carga del exe
ni inicialización previa de Rune; el perfil headless sí incluye la init de GPU.
El arnés es distinto: no se equiparan los números. Ambos apuntan a decenas de
ms para la primera ventana, con el trabajo de GPU como coste dominante en
headless.

### 1.4 Sin `CAPTURADOR_DIAG` no se emite ninguna marca

Arranque con ventana sin la variable: **0 líneas `[startup]`** en stderr y
ningún archivo de marcas. Ruta headless con la variable activa: tampoco hay
marcas (por diseño, ver §0).

## 2. Superficies verificadas (headless)

Comando por caso:

```powershell
$env:CAPTURADOR_SHOT="<superficie>"
.\target\release\capturador.exe --snap <tmp>\x.png --tree <tmp>\x.json --settle --scale 2 --scene <escena> [--size WxH]
```

| Superficie | Escenas | Viewport declarado | PNG observado | Claves relevantes del árbol | Avisos |
|---|---|---|---|---|---|
| panel | vacio, uno, lote, seleccion, claro | 572×176 | 1144×352 | `panel-root/card/header`, `panel-thumb-N`, `panel-cap-*`, `panel-status` | 0 |
| panel | modos, combinar | 572×208 | 1144×416 | + `panel-chip-*` (5 modos / 3 combinaciones) | 0 |
| settings | general, atajos, capturas, archivos, historial, privacidad, claro | 800×640 | 1600×1280 | `ajustes-nav-*`, `ajustes-pane-*`, `ajustes-general-*` / `ajustes-capturas-*` | 0 |
| hud | sesion | 334×68 | 668×136 | `hud-root`, `hud-card`, `session-active`, `session-count`, `session-finish` | 0 |
| gallery | lote | 560×266 | 1120×532 | `capturador-gallery`, `gallery-card/header/toolbar/grid`, `gallery-item-N` | 0 |
| pin | fijada | 440×310 | 880×620 | `pin-root`, `pin-opacity`, `unpin`, `pin-zoom-*`, `pin-viewport`, `pin-image` | 0 |
| toast | tres | 366×226 | 732×452 | `toast-root`, `toast-card-1..3`, `toast-thumb-1..3` | 0 |
| printscreen | — | No es superficie Rune headless | No ejecutado | — | — |

- **Código de salida 0** en las 18 ejecuciones medidas con `System.Diagnostics.Process`
  (7 de panel, 7 de Ajustes, HUD, galería, pin y aviso). Una escena inválida
  (`apariencia`) sale con **2** y sin PNG/árbol, que es el error correcto.
- **PNG no vacío**: todos > 5 KB; dimensiones = `AppSpec`/`--size` × `--scale`,
  exactas (p. ej. panel 572×176×2 = 1144×352; Ajustes 800×640×2 = 1600×1280;
  pin 440×310×2 = 880×620).
- **Sin secciones perdidas**: el árbol de Ajustes conserva General, Capturas
  («Atajos de teclado») y Archivos e historial. Los alias son intencionales
  (`settings/navigation.rs`): Atajos→Capturas, Privacidad y Apariencia→General,
  Historial→Archivos; por eso esas escenas rinden igual que su sección real.
- `warnings` vacío en los 18 árboles inspeccionados (sin desbordes de layout).

### 2.1 Baseline de `docs/capturas`

- Panel, HUD, galería y pin: el baseline tiene dimensiones antiguas
  (1320×460, 1050×252, 1800×840, 1040×760) porque los tamaños actuales son
  otros (panel 572×176/208, HUD 334×68, galería 560×266, pin 440×310). No es
  comparable y no es una regresión: el `docs/capturas/README.md` está
  desactualizado en esos tamaños.
- Ajustes (mismas dimensiones, 1600×1280), comparado por muestreo cada 16 px:
  - `ajustes-general`: 100 % de muestras distintas, diferencia media alta.
    Explicado: el baseline es oscuro (luminancia media 62,2) y el actual es
    claro (244,1) porque `Theme::System` resuelve contra el tema actual de
    Windows (claro). No es una regresión.
  - `ajustes-claro`: 72,8 % de muestras distintas con diferencia media pequeña
    (26,6 sobre 765) y luminancia media casi igual (240,7 vs 244,2): misma
    composición clara con cambios de contenido desde el 2026-12-08 (rediseño y
    ajustes posteriores de Ajustes).

### 2.2 Pin con previews asíncronas

La escena `fijada` siembra una imagen de 640×400 (por debajo del umbral de
reducción de 1080). Con y sin `--settle` el árbol trae `pin-image` y **nunca**
`pin-image-placeholder`; los PNG son idénticos (SHA-256 `7F6C32B8…`,
21 007 B). No se observó placeholder en esta escena; el camino asíncrono con
placeholder está cubierto por pruebas unitarias (`view_shows_a_placeholder_while_the_preview_is_redecoded`).
`--settle` es un no-op aquí: la app no llama a `App::settle_ready`.

## 3. `RUNE_STRICT_KEYS` / `RUNE_VERIFY_MEMO`

No existen en la revisión de Rune fijada (`a32440d`): `git grep` no encuentra
ninguna coincidencia en el checkout. No se ejecutó ninguna pasada con ellos.
La clave estricta que sí aplica al árbol es la de Rune; los árboles de §2 no
mostraron avisos.

## 4. Limitaciones

- **Headless ≠ GPU real**: no prueba translucidez, sombra DWM, redondeo nativo,
  DPI real, foco/NOACTIVATE ni interacción. Solo el fotograma en reposo.
- `--theme dark|light` no fuerza la paleta del panel: `platform::system_theme_dark`
  lee `HKCU\…\Personalize\AppsUseLightTheme` y gana sobre el flag. Como el tema
  del sistema es claro y no hay escena que fije `Theme::Dark`, el panel headless
  sale claro en todas las escenas; la paleta oscura solo está cubierta por
  pruebas unitarias.
- `CAPTURADOR_SHOT=printscreen` no es una superficie Rune headless: ejecuta
  `run_printscreen_setup()` (efectos secundarios de atajos/registro) e ignora
  `--snap`. No se ejecutó.
- Solo se ejercitaron `--snap`, `--tree`, `--settle`, `--scale 2`, `--size`,
  `--scene` y `--html`; no `--frames`, `--video`, `--script` ni `--window`.
- Para medir las marcas con ventana se cerró una instancia instalada dejada
  abierta desde las 11:49 (PID 55512) que retenía el mutex de instancia única;
  no se reinició. No quedan procesos `capturador` de esta verificación.
- `target\release\capturador.exe` quedó compilado con `rune/tooling`; un
  `cargo build --release` normal lo reconstruye sin tooling.

## 5. Cómo repetirlo

```powershell
# 1) build con tooling (necesario en release; en debug está siempre)
cargo build --release --locked --features rune/tooling

# 2) marcas de arranque (ruta con ventana)
$env:CAPTURADOR_DIAG='1'; $env:CAPTURADOR_DIAG_FILE="$env:TEMP\diag.txt"
.\target\release\capturador.exe        # esperar primer_frame y cerrar por PID

# 3) superficies headless
$env:CAPTURADOR_SHOT='panel'
.\target\release\capturador.exe --snap "$env:TEMP\panel.png" --tree "$env:TEMP\panel.json" --settle --scale 2 --size 572x176 --scene lote
$env:CAPTURADOR_SHOT='settings'
.\target\release\capturador.exe --snap "$env:TEMP\ajustes.png" --tree "$env:TEMP\ajustes.json" --settle --scale 2 --scene general
$env:CAPTURADOR_SHOT='hud'
.\target\release\capturador.exe --snap "$env:TEMP\hud.png" --tree "$env:TEMP\hud.json" --settle --scale 2 --scene sesion
$env:CAPTURADOR_SHOT='gallery'
.\target\release\capturador.exe --snap "$env:TEMP\galeria.png" --tree "$env:TEMP\galeria.json" --settle --scale 2 --scene lote
$env:CAPTURADOR_SHOT='pin'
.\target\release\capturador.exe --snap "$env:TEMP\pin.png" --tree "$env:TEMP\pin.json" --settle --scale 2 --scene fijada
$env:CAPTURADOR_SHOT='toast'
.\target\release\capturador.exe --snap "$env:TEMP\aviso.png" --tree "$env:TEMP\aviso.json" --settle --scale 2 --scene tres
```

Salida esperada: exit 0, PNG con `viewport × scale` y árbol JSON con
`warnings: []`. Sin `CAPTURADOR_DIAG` no aparece ninguna línea `[startup]`.