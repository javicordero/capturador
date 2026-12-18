# CAP-01 — Regenerar capturas headless (panel y Ajustes)

Fecha: 2026-12-08 22:47–22:52. Worker único de `docs/capturas/**`; no se tocó
ningún `.rs`, `Cargo.toml` ni documento ajeno. Sin cambios de código.

## Comandos exactos

```powershell
& "C:\Users\Usuario\.cargo\bin\cargo.exe" build --locked      # debug; exe 22:46 y rebuilds 22:49/22:50
$env:CAPTURADOR_SHOT="panel"
.\target\debug\capturador.exe --snap <stage>\panel-lote.png --scene lote --size 660x260 --scale 2 --settle
.\target\debug\capturador.exe --snap <stage>\panel-modos.png --scene modos --size 660x310 --scale 2 --settle
$env:CAPTURADOR_SHOT="settings"
.\target\debug\capturador.exe --snap <stage>\ajustes-general.png --scene general --scale 2 --settle
$env:CAPTURADOR_SHOT="hud"
.\target\debug\capturador.exe --snap <stage>\hud-sesion.png --scene sesion --size 350x84 --scale 3 --settle
# galería/editor/pin: gallery --scene lote --size 900x420 | editor --scene documento --size 1100x760
#                    pin --scene fijada --size 520x380 ; escenas «claro» con --theme light
```

Staging: `%TEMP%\opencode\cap-01\` (v2/v3 = re-renders de control); solo se copiaron PNG válidos a `docs/capturas/headless`.

## Verificación

1. Las 23 escenas terminan con `rune: 1 frames` y escriben PNG (la primera
   tanda devolvió `EXIT=0`; en la segunda el `EXIT=-1` era artefacto de
   `Select-Object -First 1` cortando la tubería, no del proceso).
2. Cada PNG se decodifica con `System.Drawing.Bitmap` (`Add-Type`), ≥20 KB y
   dimensiones = `--size` × `--scale`.
3. Determinismo: se re-renderizaron con los builds 22:49 y 22:50 (7 escenas
   representativas) y los SHA-256 coinciden con lo instalado → las imágenes
   corresponden al código actual aunque `ui.rs`/`settings.rs` se siguieron
   editando mientras corría la tarea.
4. Ajustes vista nueva: verificado a ojo (general, atajos, capturas, archivos,
   historial y claro) y por píxeles: barra lateral `rgb 55,57,64` en oscuro y
   `rgb 244,243,239` en claro frente a contenido `rgb 30,34,44` / `247,246,242`;
   dos columnas con iconos + etiquetas y filas de una línea, no la parrilla.
5. Panel: botón OCR `(o)` presente en la barra de iconos, cierre «×», insignia
   «Sesión» + Detener, modos y combinar en fila secundaria.
6. `git status --porcelain`: idéntico al inicial. Ojo: todo `docs/` está sin
   seguimiento (`?? docs/`), así que git no puede aislar el cambio; se verificó
   por mtimes que ningún `.rs` cambió por mi parte.

## Archivos (bytes | PNG | hora)

| Archivo | Bytes | PNG | Hora |
|---|---|---|---|
| panel-vacio.png | 49115 | 1320x520 | 22:47 |
| panel-uno.png | 41486 | 1320x520 | 22:47 |
| panel-lote.png | 48325 | 1320x520 | 22:47 |
| panel-seleccion.png | 48868 | 1320x520 | 22:47 |
| panel-sesion.png | 49253 | 1320x520 | 22:47 |
| panel-claro.png | 50423 | 1320x520 | 22:47 |
| panel-modos.png | 60268 | 1320x620 | 22:47 |
| panel-combinar.png | 60878 | 1320x620 | 22:47 |
| hud-sesion.png | 26926 | 1050x252 | 22:47 |
| hud-claro.png | 28951 | 1050x252 | 22:47 |
| ajustes-general.png | 170960 | 1600x1280 | 22:47 |
| ajustes-apariencia.png | 93996 | 1600x1280 | 22:47 |
| ajustes-atajos.png | 137374 | 1600x1280 | 22:47 |
| ajustes-capturas.png | 143943 | 1600x1280 | 22:47 |
| ajustes-archivos.png | 154632 | 1600x1280 | 22:47 |
| ajustes-historial.png | 187706 | 1600x1280 | 22:47 |
| ajustes-privacidad.png | 86557 | 1600x1280 | 22:47 |
| ajustes-claro.png | 171521 | 1600x1280 | 22:47 |
| galeria-lote.png / galeria-claro.png | 72802 / 72492 | 1800x840 | 22:48 |
| editor-documento.png | 209944 | 2200x1520 | 22:48 |
| pin-fijada.png / pin-claro.png | 23702 / 23982 | 1040x760 | 22:48 |

## Qué no se puede comprobar desde aquí
- Translucidez, sombra/redondeo DWM, DPI real, foco/NOACTIVATE y el cierre en
  `pointer down`: un snapshot es un fotograma en reposo sin ventana nativa.
- Las capturas de `real/` siguen como estaban: `real/ajustes.png` (10:58) es el
  diseño **anterior** de Ajustes; falta una captura real nueva (y otra del panel
  con OCR). El README lo dice explícitamente.

## Desviaciones y defectos vistos (no corregidos)

- Ajustes se capturó al tamaño declarado por su `AppSpec` (800x640→1600x1280),
  no al 1000x780 de la tanda anterior (2000x1560): más honesto, pero cambia el
  marco respecto al README previo. El panel usa ahora `PANEL_SIZE` 660x260 y
  `PANEL_SIZE_EXPANDED` 660x310 (antes 230/280).
- Con 800 px lógicos, la columna de estado trunca con puntos suspensivos
  («Registro aceptado por Windows: 3/3 at…» en General y Atajos). Es un efecto
  del ancho, no un fallo del render; conviene decidir si se ensancha la ventana
  o se acorta el texto.
- Quedan ~23 px lógicos de aire bajo la línea de estado del panel en todas las
  escenas; parece relleno deliberado, sin documentar.
- Pin y editor recortan el lienzo en el borde inferior; es previo a esta tarea.
- Galería y pin salieron byte a byte iguales a los anteriores; el editor cambió
  de contenido (controles nuevos), como corresponde a `editor.rs` (22:10).
