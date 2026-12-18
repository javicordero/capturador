# CAP-00 — galería ANTES (tema oscuro y claro)

Fecha: 2026-12-09 ~01:33–01:38. Solo capturas: no se editó código, ni se ejecutó cargo.

## Binario y aislamiento
- Copia usada: `%TEMP%\opencode\gallery-before\capturador.exe` (81.136.640 bytes, mtime 09/12/2026 01:29:20) desde `target\debug\capturador.exe`.
- `LOCALAPPDATA=%TEMP%\opencode\gallery-before\LocalAppData` (con `...\LocalAppData\Capturador` creado). El demo dejó sus fixtures/copias ahí.

## Lanzamiento (un proceso por captura, cerrado por PID)
```powershell
$env:CAPTURADOR_SHOT="gallery"; $env:CAPTURADOR_GALLERY_DEMO="4"
$p = Start-Process ...\capturador.exe -PassThru -ArgumentList "--theme dark"   # o "--theme light"
Start-Sleep -Seconds 5; <captura PrintWindow>; Stop-Process -Id $p.Id -Force
```
Tema: **`--theme light` y `--theme dark` funcionan** (rune `resolve_window_dark`); verificado por píxel de fondo: claro `240,241,244`, oscuro `18,19,20`. No fue necesaria `CAPTURADOR_DEMO_THEME` (su gancho vive en `ui::run`, no en la ruta `CAPTURADOR_SHOT`). Ojo: el tema del SO aquí es **claro**, así que sin `--theme` sale claro.

## Método de captura (desviación justificada)
`docs\capturas\capture-panel.ps1` usa `FindWindow(title)` y eligió una ventana **oculta del mismo título** de un proceso ajeno (PID 3448, «Ajustes de Capturador», arrancado 01:30:12, no mío): PNG negro de 1127×512 / 2367 bytes. Usé una copia en `%TEMP%\opencode\gallery-before\shot-by-pid.ps1`: mismo `PrintWindow` `PW_RENDERFULLCONTENT`, DPI-aware, pero localiza el hwnd por **PID + título** con `EnumWindows`+`GetWindowThreadProcessId`. Cero entrada inyectada; no toqué el proceso ajeno.

## Resultados (docs\capturas\real)
| Archivo | Tema | PNG | Bytes | SHA-256 (16) |
|---|---|---|---|---|
| `galeria-antes-oscuro.png` | `--theme dark` | 1127×764 | 72895 | 9FB3824BCBA91D36 |
| `galeria-antes-claro.png` | `--theme light` | 1127×764 | 74005 | 99BAEC2D0D522FAE |

Verificado a ojo: 4 capturas («muestra-1..4»), barra «Copiar rutas / Mover antes / Mover después / Seleccionar todo / Limpiar selección», grilla de 4 tarjetas con borde verde/naranja/rojo/morado; oscuro con fondos #121314 y tarjetas oscuras, claro con #F0F1F4.

## Desviaciones / notas
- 1127×764 px (≈644×437 pt a 175 %) en vez de 630×250 pt: la ruta `CAPTURADOR_SHOT=gallery` no fija `min_size` y Rune aplica su mínimo por defecto (420×400 pt), así que la página queda con aire inferior.
- La barra de título sale clara también en oscuro (ventana nativa con decoración del SO; la galería real de `ui::run` es `tool_window`+sin activar, no esta).
- Cierres: solo `Stop-Process -Id` del PID lanzado; comprobado «alive=False». `%LOCALAPPDATA%\Capturador\preferences.json` real intacto (mtime 01:20:58, hash 7EE648B2…, anterior a la pasada).
- Queda fuera de mi alcance: el proceso ajeno PID 3448 sigue vivo (no lo maté); si alguien más captura, filtre por PID.
