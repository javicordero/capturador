# CAP-WIN-antes — panel y Ajustes ANTES (oscuro y claro)
Fecha 2026-12-09 ~02:01–02:04. Solo capturas: sin editar código, sin cargo. Binario antiguo `%TEMP%\opencode\win01\capturador.exe` (81.223.168 B, mtime 01:45:45, sin toast). Perfil `LOCALAPPDATA=%TEMP%\opencode\cap-win\LocalAppData` (con `Capturador`); real intacto: `preferences.json` mtime 01:20:58, SHA-256 7EE648B2… antes y después.
Env por tema (1 proceso, cerrado por PID; captura con copia de `shot-by-pid.ps1` → EnumWindows+PID+título, PrintWindow flag 2):
```powershell
$env:CAPTURADOR_DEMO="lote"  # escena demo del README: abre panel y Ajustes
# oscuro: Remove-Item Env:CAPTURADOR_DEMO_THEME; --theme dark
# claro:  $env:CAPTURADOR_DEMO_THEME="claro"; --theme light
$p = Start-Process %TEMP%\opencode\win01\capturador.exe -PassThru -ArgumentList "--theme dark"
Start-Sleep 6; <captura "Capturador">; <captura "Ajustes de Capturador">; Stop-Process -Id $p.Id
```
| Archivo (docs\capturas\real) | Escena | PNG | Bytes | SHA-256(16) | Fondo |
|---|---|---|---|---|---|
| `panel-antes-oscuro.png` | lote, --theme dark | 1155×478 | 49744 | A7CE775A82D408A1 | 16,18,24 |
| `panel-antes-claro.png` | lote, DEMO_THEME=claro, --theme light | 1155×478 | 51492 | 89066274AEA7C0EF | 241,240,237 |
| `ajustes-antes-oscuro.png` | General, --theme dark | 1424×1184 | 120647 | C081DA073FBBEDA1 | 55,57,64 |
| `ajustes-antes-claro.png` | General, --theme light | 1424×1184 | 131676 | 9D760E8B1876274C | 244,243,239 |
Verificado a ojo: panel con 3 miniaturas, banda «El ajuste de Impr Pant no está definido…», Capturar + 9 iconos (incl. OCR), pie «3 capturas en el lote…»; Ajustes en General con «Estado del inicio» y «Cerrar ajustes» (binario previo a CAP-1/CAP-2). PIDs lanzados 18484 y 29128, ambos cerrados; al final 0 procesos capturador.
Desviaciones: (1) 2 procesos (uno por tema) capturando ambas ventanas del mismo PID, no uno por ventana — mismas escenas que CAP-02/CAP-03; (2) la barra de título nativa de Ajustes sale clara también en oscuro (cromo del SO); (3) el panel toma el tema de `CAPTURADOR_DEMO_THEME` y `--theme` solo pinta el cromo; (4) no se tocó el proceso ajeno con ventanas homónimas (localización por PID). Cero inyección de entrada, cero registro.
