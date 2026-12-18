# Capturas de la interfaz

Fecha: 2026-12-13. Binario Linux: `target/debug/capturador`, compilado con
`cargo build --locked --features rune/tooling` (Rune `a32440d`).

El set vigente vive en [`actual/`](actual/) y son **renders deterministas** del
panel en modo demo (Rune headless con `--snap`), no ventanas nativas. Los datos
son sintéticos y cada captura fija su tema con `--theme`, para no depender del
tema del escritorio.

## Set actual

| Archivo | Escena | Tema | Tamaño lógico | PNG | Bytes | SHA-256 (16) |
|---|---|---|---|---|---|---|
| `actual/panel-lote-oscuro.png` | `lote` | oscuro | 572×176 pt | 1144×352 | 83447 | `BFFFCD9D36749707` |
| `actual/panel-lote-claro.png` | `lote` | claro | 572×176 pt | 1144×352 | 83108 | `EC1DF50E32A0268B` |
| `actual/panel-modos-oscuro.png` | `modos` | oscuro | 572×208 pt | 1144×416 | 94375 | `BB248F5CCB7A41B3` |
| `actual/panel-modos-claro.png` | `modos` | claro | 572×208 pt | 1144×416 | 93769 | `9BFB055CED746CE1` |

Todas con `--scale 2` (2×, texto nítido) y `--settle`. `PANEL_SIZE` es 572×176
y `PANEL_SIZE_EXPANDED` 572×208 (`src/ui/window.rs`); `modos` usa la base
expandida porque despliega la fila secundaria. La banda de Impr Pant no aparece
en estos renders: sumaría `NOTICE_EXTRA_HEIGHT` = 37 pt (213/245).

**Por qué estas dos escenas en dos temas:** `lote` muestra el estado compacto y
el flujo principal (cabecera, barra de acciones, galería con tres miniaturas
y estado); `modos` muestra la fila secundaria desplegada, que es la parte que más
ha cambiado. Las miniaturas salen de `screenshots::sample_batch` con tres ilustraciones
originales de `src/assets/demo/` (atardecer, velero y noche), sin nombres
de archivo reales, rutas ni historial del usuario. El par claro/oscuro enseña
las dos paletas propias del panel; la clara no es una inversión de la oscura.

## Cómo regenerarlas

En Linux, con el binario indicado arriba, se usó un perfil XDG temporal.
La fila de modos incluye «Scroll» solo en Windows.

```sh
out=$(mktemp -d)
export CAPTURADOR_SHOT=panel XDG_CONFIG_HOME="$out" XDG_DATA_HOME="$out"
for scene in lote modos; do
  size=176
  if [ "$scene" = modos ]; then size=208; fi
  for theme in light dark; do
    target/debug/capturador --snap "$out/$scene-$theme.png" --theme "$theme" \
      --scene "$scene" --size "572x$size" --scale 2 --settle
  done
done
```

En Windows:

1. Compilar con la feature de tooling. **El binario release empaquetado no la
   incluye y `--snap` no hace nada**:

   ```powershell
   cargo build --locked --features rune/tooling
   ```

2. Aislar datos con un `LOCALAPPDATA` temporal vacío:

   ```powershell
   $out = "$env:TEMP\capturador-capturas"
   New-Item -ItemType Directory -Force "$out\LocalAppData\Capturador" | Out-Null
   $env:LOCALAPPDATA = "$out\LocalAppData"
   $env:CAPTURADOR_SHOT = "panel"
   Remove-Item Env:CAPTURADOR_DEMO* -ErrorAction SilentlyContinue
   ```

3. Renderizar (una orden por archivo; el tema siempre explícito):

   ```powershell
   .\target\debug\capturador.exe --snap "$out\panel-lote-oscuro.png" --theme dark --scene lote --size 572x176 --scale 2 --settle
   .\target\debug\capturador.exe --snap "$out\panel-lote-claro.png" --theme light --scene lote --size 572x176 --scale 2 --settle
   .\target\debug\capturador.exe --snap "$out\panel-modos-oscuro.png" --theme dark --scene modos --size 572x208 --scale 2 --settle
   .\target\debug\capturador.exe --snap "$out\panel-modos-claro.png" --theme light --scene modos --size 572x208 --scale 2 --settle
   ```

4. Copiar los PNG a `docs/capturas/actual/`.

`CAPTURADOR_SHOT` elige la ventana (`panel` aquí), `--scene` la escena de
`src/ui/demo.rs`, `--theme` el tema (`dark`/`light`; sin él, Sistema sigue a
Windows), `--size` se da en puntos y `--scale` multiplica a píxeles.
`CAPTURADOR_DEMO` también siembra escenas (`lote` produce el mismo PNG que
`--scene lote`) y `CAPTURADOR_DEMO_THEME=claro` fija el tema claro; la escena
`claro` es equivalente a `--theme light` para el contenido del panel.

> Antes de `e22f02e` el contenido ignoraba `--theme`: `resolve_theme_for`
> releía el registro de Windows y descartaba el override de Rune. En este equipo
> (Windows en claro) el set llamado «oscuro» era en realidad el claro. Las
> capturas actuales fijan el tema explícito.

## Aislamiento de datos y riesgo en Windows

- `LOCALAPPDATA` redirigido a un perfil temporal vacío: al terminar, el
  directorio `Capturador` sigue vacío, sin `preferences.json`. Las
  preferencias reales no se leen ni se escriben.
- **HKCU no se aísla con `LOCALAPPDATA`.** En la ruta `--snap` el binario no
  llama a `platform::initialize` (`src/main.rs`): no registra atajos, no crea
  bandeja, no escribe preferencias y no toca «Iniciar con Windows» ni Impr Pant.
  La única lectura de HKCU posible es el tema del sistema; ya no la hace el
  contenido, que usa el valor resuelto por Rune. El idioma del instalador no
  aplica porque no se ejecuta el instalador.
- No se usaron `--setup-printscreen` ni `CAPTURADOR_SHOT=printscreen`.

## Set histórico retirado

El 2026-12-12 (commit `422f426`) se retiraron las cinco carpetas anteriores
(`real/`, `headless/`, `theme-sys-01/`, `aviso/` y `frame-round/`, 79 PNG)
junto con `capture-panel.ps1` y `capture-by-pid.ps1`. Mezclaban ventanas
nativas y renders, escalas (175 %, 200 %), estilos y tamaños de panel de builds
anteriores (660×230, 628×198/248…), así que no representaban la interfaz actual.
La vía nativa `PrintWindow` ya no se mantiene: la única vía documentada es la
de arriba. Los informes de `docs/swarm/reports/` son históricos y citan rutas
de esas carpetas que ya no existen; no se reescriben.

## Dirección visual

- Panel flotante compacto de 572×176 lógicos (572×208 con fila secundaria;
  +37 pt con la banda de Impr Pant: 213/245), sin barra de título clásica,
  esquinas redondeadas y fondo opaco del propio tema.
- HUD de sesión: 334×68 lógicos (`src/ui/window.rs`).
- Miniaturas reales en fila con selección/hover; el acceso a Galería indica el
  total o la relación entre selección y total.
- Sesión e historial en la cabecera. «Capturar» y su desplegable comparten
  barra con las acciones del lote. La papelera tiene un separador propio.
- Modos y combinación en filas secundarias plegables.
- Paletas oscura y clara propias (`src/panel_theme.rs`), no invertidas.
- Ventana sin activación (`WS_EX_NOACTIVATE`), fuera de Alt+Tab/taskbar, con
  exclusión de captura en uso normal y colocación abajo a la derecha del
  monitor activo.

Límites: un render headless no prueba translucidez, sombra DWM, redondeo
nativo, escalado DPI real, foco ni interacción.
