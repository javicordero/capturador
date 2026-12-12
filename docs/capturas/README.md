# Capturas de la interfaz

Fecha: 2026-12-12. Commit del set: `422f426`. Binario:
`target/debug/capturador.exe`, compilado con
`cargo build --locked --features rune/tooling` (Rune `a32440d`).

El set vigente vive en [`actual/`](actual/) y son **renders deterministas** del
panel en modo demo (Rune headless con `--snap`), no ventanas nativas. Los datos
son sintéticos y todas las imágenes usan el tema oscuro, el tema por defecto.

## Set actual

| Archivo | Escena | Tema | Tamaño lógico | PNG | Bytes | SHA-256 (16) |
|---|---|---|---|---|---|---|
| `actual/panel-lote-oscuro.png` | `lote` | oscuro | 572×176 pt | 1144×352 | 38681 | `C8151576450A58E0` |
| `actual/panel-modos-oscuro.png` | `modos` | oscuro | 572×208 pt | 1144×416 | 50342 | `A62A8C88AF022B6F` |

Ambas con `--scale 2` (2×, texto nítido) y `--settle`. `PANEL_SIZE` es 572×176
y `PANEL_SIZE_EXPANDED` 572×208 (`src/ui/window.rs`); `modos` usa la base
expandida porque despliega la fila secundaria. La banda de Impr Pant no aparece
en estos renders: sumaría `NOTICE_EXTRA_HEIGHT` = 37 pt (213/245).

**Por qué estas dos:** `lote` muestra el estado compacto y el flujo principal
(cabecera, tira de tres miniaturas, acciones por icono y estado); `modos`
muestra la fila secundaria desplegada, que es la parte que más ha cambiado. Las
tres miniaturas salen de `screenshots::sample_batch`, sin nombres de archivo
reales, rutas ni historial del usuario. Se descartaron `seleccion`, `sesion` y
`vacio` por redundantes con `lote` para un set de dos.

## Cómo regenerarlas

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

3. Renderizar (una orden por archivo):

   ```powershell
   .\target\debug\capturador.exe --snap "$out\panel-lote-oscuro.png" --scene lote --size 572x176 --scale 2 --settle
   .\target\debug\capturador.exe --snap "$out\panel-modos-oscuro.png" --scene modos --size 572x208 --scale 2 --settle
   ```

4. Copiar los PNG a `docs/capturas/actual/`.

`CAPTURADOR_SHOT` elige la ventana (`panel` aquí), `--scene` la escena de
`src/ui/demo.rs`, `--size` se da en puntos y `--scale` multiplica a píxeles.
`CAPTURADOR_DEMO` también siembra escenas (`lote` produce el mismo PNG que
`--scene lote`), pero no conoce `claro`; el set usa `--scene`.

### Tema claro: no reproducible en este build

Se probaron `--theme light`, `CAPTURADOR_DEMO_THEME=claro` y un
`preferences.json` válido con `"theme":"light"`: los tres producen un PNG
**byte a byte idéntico** al oscuro (mismo SHA-256). La escena `claro` fija
`s.preferences.theme = Theme::Light`, pero el render sigue saliendo oscuro; la
causa no se ha tocado en esta tarea (no se modifica código). Por eso el set es
solo oscuro: la paleta clara está documentada en los README y en
`src/panel_theme.rs`, no en una captura.

## Aislamiento de datos y riesgo

- `LOCALAPPDATA` redirigido a un perfil temporal vacío: al terminar, el
  directorio `Capturador` seguía vacío, sin `preferences.json`. Las
  preferencias reales no se leen ni se escriben.
- **HKCU no se aísla con `LOCALAPPDATA`.** En la ruta `--snap` el binario no
  llama a `platform::initialize` (`src/main.rs`): no registra atajos, no crea
  bandeja, no escribe preferencias y no toca «Iniciar con Windows» ni Impr Pant.
  La única lectura posible de HKCU es `AppsUseLightTheme` (tema del sistema)
  al resolver `Theme::System`; es solo lectura. El idioma del instalador no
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
- Miniaturas reales en fila con selección/hover; contador en la cabecera.
- Acciones por icono con tooltip; «Capturar» es la acción primaria.
- Modos y combinación en filas secundarias plegables.
- Paletas oscura y clara propias (`src/panel_theme.rs`), no invertidas.
- Ventana sin activación (`WS_EX_NOACTIVATE`), fuera de Alt+Tab/taskbar, con
  exclusión de captura en uso normal y colocación abajo a la derecha del
  monitor activo.

Límites: un render headless no prueba translucidez, sombra DWM, redondeo
nativo, escalado DPI real, foco ni interacción; el tema claro no es
reproducible con este build.
