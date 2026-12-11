# CAP-02 — Pasada final de capturas tras el cambio de tamaño

Fecha: 2026-12-08 23:28–23:29. Dueño único de `docs/capturas/**`; no se tocó
ningún `.rs` ni `Cargo.toml`. Build usado: `cargo build --locked` →
`Finished` (exe 23:23:49, posterior a `ui.rs`/`pin_runtime.rs` 23:23:03).

## Comandos

Headless (una orden por archivo, `--scale 2 --settle`; HUD `--scale 3`):

```powershell
$env:CAPTURADOR_SHOT="panel"
.\target\debug\capturador.exe --snap <out>\panel-lote.png   --scene lote      --size 660x230 --scale 2 --settle
.\target\debug\capturador.exe --snap <out>\panel-modos.png  --scene modos     --size 660x280 --scale 2 --settle
# vacio | uno | seleccion | sesion | claro:  --size 660x230 ; combinar: 660x280
$env:CAPTURADOR_SHOT="hud"  # --scene sesion|claro --size 350x84 --scale 3
```

Reales (un proceso por escena; sin entrada, sin registro, sin Impr Pant):

```powershell
$env:CAPTURADOR_DEMO="<escena>"; Remove-Item Env:CAPTURADOR_DEMO_THEME   # o "claro"
$env:LOCALAPPDATA="%TEMP%\opencode\cap-02\LocalAppData"
$p = Start-Process .\target\debug\capturador.exe -PassThru
# espera de ventana propia: EnumWindows + GetWindowThreadProcessId == $p.Id (0,4 s)
Start-Sleep (hasta t=5 s)
powershell -NoProfile -File docs\capturas\capture-panel.ps1 -Title "Capturador" -Out <stage>\<n>.png
Stop-Process -Id $p.Id
```

## Archivos instalados

| Archivo | Escena | PNG | Bytes |
|---|---|---|---|
| real/panel-vacio.png | `vacio` (sin escena) | 1155×478 | 47189 |
| real/panel-una.png | `uno` | 1155×478 | 43191 |
| real/panel-lote.png | `lote` | 1155×478 | 49546 |
| real/panel-seleccion.png | `seleccion` | 1155×478 | 50124 |
| real/panel-modos.png | `modos` | 1155×565 | 58569 |
| real/panel-claro.png | `lote` + claro | 1155×478 | 51261 |
| headless/panel-{vacio,uno,lote,seleccion,sesion,claro}.png | 660×230 @2 | 1320×460 | 41–50 kB |
| headless/panel-{modos,combinar}.png | 660×280 @2 | 1320×560 | 60 kB |
| headless/hud-{sesion,claro}.png | 350×84 @3 | 1050×252 | 27–29 kB |

Galería, editor y pin: re-renderizadas y comparadas por SHA-256 → **idénticas**,
no se tocaron. HUD: idéntico, reinstalado sin cambio. Ajustes (real y headless)
se conservan: render sin cambios.

## Verificación

- Las seis reales cuadran: 660×273 pt (230+43 de banda) → 1155×478 px a 175 %,
  y 660×323 → 1155×565 en `modos`. Todas >20 kB, decodificadas y vistas a ojo
  (banda, miniaturas, barra de acciones, estado).
- Márgenes: tarjeta a y=449 px (478−28) y y=536 en `modos` ⇒ **16 pt exactos**;
  sin aire muerto bajo el estado.
- Higiene: `preferences.json` real **no existe** («ABSENT» antes/después, 6/6);
  `LOCALAPPDATA` redirigido; `gone=True` tras cada `Stop-Process -Id`;
  `Get-Process capturador` → **0 procesos** al final.

## Desviaciones / notas

1. `GetWindowRect`/`GetClientRect` del host de PowerShell (no DPI-aware) dan
   660×273 y 660×322 **pt**; el PNG físico es 1155×478 / 1155×565. No es
   discrepancia real.
2. `modos` mide 565 px (322,9 pt) frente a 323 pt nominales: redondeo de 0,15 pt.
3. Cualquier `CAPTURADOR_DEMO` abre también Ajustes (`demo_hook`:
   `open_settings = demo.is_some()`), así que cada pasada tuvo dos ventanas;
   solo se capturó la titulada «Capturador».
4. Nombre real `panel-una.png` (el pedido) frente a `panel-uno.png` en headless:
   se borró una copia mía mal nombrada (`real/panel-uno.png`) para no duplicar.
5. HUD y pin reales **no son capturables** con el gancho actual (solo abre panel y
   Ajustes); quedan headless. Anotado en el README.

Copias de lo anterior: `%TEMP%\opencode\cap-02\prev-real\` y `prev-headless\`.
