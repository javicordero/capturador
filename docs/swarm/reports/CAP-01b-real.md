# CAP-01b — Capturas REALES de demostración (panel y Ajustes)

Fecha: 2026-12-08 22:53–22:59. Dueño único de `docs/capturas/**`; no se tocó
ningún `.rs` ni `Cargo.toml`. Autorización respetada al pie de la letra.

## Build y comandos

`& "C:\Users\Usuario\.cargo\bin\cargo.exe" build --locked` → OK. Exe de las
22:53:04 (posterior a `ui.rs` 22:50:24, con `demo_hook`), reconstruido a las
22:56:42 y 22:59:05 por ediciones concurrentes ajenas; sin release ni instalador.

```powershell
$env:CAPTURADOR_DEMO="lote"; Remove-Item Env:CAPTURADOR_DEMO_THEME   # o "claro"
$env:LOCALAPPDATA="C:\Users\Usuario\AppData\Local\Temp\opencode\cap-01b\LocalAppData"
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\Capturador" | Out-Null
$p = Start-Process .\target\debug\capturador.exe -PassThru
Start-Sleep -Seconds 5                      # y comprobación de hwnd por PID (EnumWindows)
powershell -NoProfile -File docs\capturas\capture-panel.ps1 -Title "Capturador" -Out <stage>\panel-*.png
powershell -NoProfile -File docs\capturas\capture-panel.ps1 -Title "Ajustes de Capturador" -Out <stage>\ajustes*.png
Stop-Process -Id $p.Id
```

Sin `SendKeys`/`SetForegroundWindow`/`SendInput`; sin `--setup-printscreen`;
sin tocar registro ni Impr Pant; nunca `Get-Process capturador | Stop-Process`.

## Pasadas (PID y ventanas)

| Pasada | PID | Ventanas (hwnd propio, px) | Tiempo |
|---|---|---|---|
| oscuro 22:53 | 7952 | Capturador (1179×594), Ajustes de Capturador (1424×1184) | 5,5 s + 0,6 s |
| claro 22:54 | 36776 | idem | 5,6 s |
| Ajustes oscuro 22:58 | 35356 | Ajustes hallada a 1 s, capturada a 5 s | 6,1 s |
| Ajustes claro 22:58 | 28800 | idem | 6,0 s |

Ventana verificada como del propio PID con `EnumWindows` + `GetWindowThreadProcessId`
(no solo por título) antes de cada captura. `PROC_GONE=True` siempre;
`Get-Process capturador` → **0 procesos** al terminar. Escrituras de la demo solo
en el `LocalAppData` temporal (`Clipboard\<id>-<pid>-0\Captura-*.png`); el árbol
real `%LOCALAPPDATA%\Capturador` no cambió (mtime más reciente 22:52:31, anterior
a mis pasadas).

## Preferencias reales

`%LOCALAPPDATA%\Capturador\preferences.json` **no existe** en esta máquina:
hash «ABSENT» antes y después de **cada** pasada (`REAL_PREFS_SAME=True`). No
había nada que alterar; el hijo usó el `LOCALAPPDATA` redirigido.

## Archivos en `docs/capturas/real/`

| Archivo | Bytes | PNG | Hora | Origen |
|---|---|---|---|---|
| panel-lote.png | 50649 | 1179×594 | 22:53:20 | nueva (oscuro, 3 capturas) |
| panel-claro.png | 52343 | 1179×594 | 22:54:27 | nueva (claro) |
| ajustes.png | 125751 | 1424×1184 | 22:58:37 | **sustituye** el diseño anterior |
| ajustes-claro.png | 137993 | 1424×1184 | 22:58:43 | nueva |

Todas >20 KB, decodificadas con `System.Drawing` y revisadas a ojo: no están en
blanco. Copias previas en `%TEMP%\opencode\cap-01b\prev-real\`.

## Efecto colateral del árbol en movimiento

A las 22:56 otro worker arregló el truncado de estados en `settings_view.rs`.
Se reconstruyó y se re-renderizaron `headless/ajustes-{general,atajos,archivos,claro}`
(cambiaron) y se repitieron las dos capturas reales de Ajustes, **byte a byte
idénticas** a las de 22:53/22:54: con datos reales el estado ya era corto, así
que el arreglo no se ve en la captura real pero sí en `headless/ajustes-atajos.png`.

## Verificación de la vista nueva

Ajustes: barra lateral con icono + etiqueta por sección y filas de una línea.
Píxeles: lateral `55,57,64` (oscuro) / `244,243,239` (claro) frente a contenido
`30,34,44` / `247,246,242`. Es `settings_view`, no la parrilla anterior. Panel:
botón OCR `(o)`, «×», insignia y miniaturas.

## Defectos y observaciones (no corregidos)

1. **Banda de Impr Pant**: el panel real muestra «Impr Pant está asignado a
   Recortes (valor de Windows sin definir)» + «Arreglar Impr Pant»/«Por qué». Es
   UI real (Windows asigna Impr Pant a Recortes aquí), no diseño del panel; el
   alto lógico sube a 674×339.
2. **Aire bajo la línea de estado**: contenido hasta y≈408 de 594, tarjeta hasta
   y≈580 → ~160 px físicos (~92 lógicos) vacíos con la banda visible, frente a
   ~38 px físicos en headless sin banda. Sospecha: `NOTICE_EXTRA_HEIGHT` (43)
   sumado de más o tarjeta que no encoge. Revisión en `panel_view.rs`/`ui.rs`.
3. **Truncado de estado**: corregido en código a las 22:56 (ver arriba); ya no es
   defecto abierto.
4. **Escala**: esta máquina está al **175 % (DPI 168)**, no al 200 %; reales
   1179×594 / 1424×1184 frente a headless 1320×520 / 1600×1280 (`--scale 2`).
   Corregido en el README.
5. `real/panel-vacio|una|seleccion|modos` siguen de las 12:00 (1320×460, sin OCR
   ni banda). Fuera del encargo; anotado como pendiente en el README.

## Límites

Un `PrintWindow` no prueba translucidez, sombra/redondeo DWM, foco
`WS_EX_NOACTIVATE` ni el cierre en `pointer down`: son fotogramas en reposo.
