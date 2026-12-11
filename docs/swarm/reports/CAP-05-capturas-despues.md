# CAP-05 — Capturas reales del después (regeneración)

Fecha: 2026-12-09, 13:35–13:42. Solo capturas y documentación: no se editó
ningún `.rs` ni `AGENTS.md`, ni se tocó el registro, el DPI o las preferencias.

## Binario

- `cargo build --locked` (debug) OK.
- `target\debug\capturador.exe`: **09/12/2026 13:34:48**, **81.314.304 B**.
- Referencia CAP-04 (no reutilizada): 82.641.920 B a las 05:08:28.

## Método y aislamiento

- `LOCALAPPDATA=%TEMP%\opencode\cap-05\LocalAppData` (perfil temporal nuevo;
  nunca el real).
- Un proceso por captura: `Start-Process .\target\debug\capturador.exe
  -PassThru`, espera de 5 s, captura con `docs\capturas\capture-by-pid.ps1`
  (`PrintWindow` `PW_RENDERFULLCONTENT`; hwnd por **PID exacto + título** con
  `EnumWindows` + `GetWindowThreadProcessId`) y cierre **solo** con
  `Stop-Process -Id $p.Id`.
- Sin `--setup-printscreen`, sin tocar Impr Pant ni el registro, sin cambiar
  DPI/escala, cero inyección de entrada.
- Escala del sistema medida en esta pasada: **175 % (DPI 168)** con
  `GetDpiForSystem` desde proceso PMv2; pantalla 3840×2160. CAP-04 se hizo a
  200 %; la escala actual no se modificó.

## Hashes de preferencias

| Momento | `%LOCALAPPDATA%\Capturador\preferences.json` real |
|---|---|
| Antes de la pasada | `125DDB65655542E5E42DA45A5C9F20BEE213B0AF1696A23313B186AF77039307` |
| Después de la pasada | `125DDB65655542E5E42DA45A5C9F20BEE213B0AF1696A23313B186AF77039307` (idéntico) |

- `preferences.json` del perfil aislado al terminar: **ABSENT** (no se
  escribieron preferencias).
- Procesos `capturador` restantes al terminar: **0**.

## Capturas (8 archivos, sobrescritos en `docs\capturas\real\`)

| Archivo | Superficie | Tarjetas | Tema | PNG | Bytes | SHA-256 (16) | Media lum. | Colores | Modal |
|---|---|---|---|---|---|---|---|---|---|
| `panel-despues-una-oscuro.png` | panel (`CAPTURADOR_DEMO=uno`) | 1 | oscuro | 1099×422 | 41048 | `587F07ED98CFA894` | 38,5 | 51 | (17,19,26) |
| `panel-despues-una-claro.png` | panel (`uno`) | 1 | claro | 1099×422 | 40888 | `8DAD376717FFC6B7` | 239,3 | 49 | (252,251,248) |
| `panel-despues-lote-oscuro.png` | panel (`lote`) | 3 | oscuro | 1099×422 | 47332 | `50543004D396E010` | 56,1 | 70 | (17,19,26) |
| `panel-despues-lote-claro.png` | panel (`lote`) | 3 | claro | 1099×422 | 47234 | `DA58C831E3011056` | 235,1 | 69 | (252,251,248) |
| `ajustes-despues-oscuro.png` | Ajustes (General) | — | oscuro | 1424×1184 | 80931 | `0879836016B3C531` | 42,2 | 88 | (30,34,44) |
| `ajustes-despues-claro.png` | Ajustes (General) | — | claro | 1424×1184 | 81492 | `B3A3617C62B49482` | 241,2 | 86 | (247,246,242) |
| `galeria-despues-una-oscuro.png` | galería (`CAPTURADOR_SHOT=gallery`, `CAPTURADOR_GALLERY_DEMO=1`) | 1 | oscuro | 1004×764 | 39218 | `8920573C42503CEA` | 50,6 | 63 | (17,19,26) |
| `galeria-despues-lote-oscuro.png` | galería (`CAPTURADOR_GALLERY_DEMO=3`) | 3 | oscuro | 1004×764 | 49651 | `9DA305291744BD92` | 74,4 | 96 | (17,19,26) |

## Validación

- Dimensiones reales leídas del PNG con `System.Drawing.Bitmap` (no a ojo).
- Muestreo de píxeles cada 16 px: luminancia media/mín/máx, colores distintos
  y color modal. Ninguna imagen sale en negro ni blanco plano (medias 38,5–241,2;
  49–96 colores distintos).
- Fondos esperados del tema presentes: panel oscuro `(17,19,26)` y claro
  `(252,251,248)`; Ajustes oscuro `(30,34,44)` y claro `(247,246,242)`;
  galería oscura `(17,19,26)`.
- Los 8 hashes SHA-256 son únicos: distintas entre escenas de 1 y 3 tarjetas y
  entre oscuro y claro.

## Desviaciones y límites

- La escala del sistema es ahora 175 % (en CAP-04 era 200 %), así que los PNG
  salen menores que los de CAP-04 (panel 1099×422 frente a 1256×482; Ajustes
  1424×1184 frente a 1626×1351; galería 1004×764 frente a 1146×871). Es la
  escala real de la máquina en esta pasada y no se cambió.
- Un fallo transitorio: la primera captura de `panel-despues-una-claro` dio
  `NO_WINDOW` porque el proceso anterior aún estaba saliendo. Reintento único
  esperando a que no quede ningún proceso antes de arrancar y a que el PID
  desaparezca tras cerrarlo: OK (cierre en 0,27 s). Las otras 7 salieron a la
  primera.
- No capturables (mismos límites documentados en CAP-04, sin inventar
  imágenes): aviso flotante (`CAPTURADOR_DEMO_TOAST` siembra tarjetas pero su
  ventana `windowless` nunca se abre y está excluida de captura); galería en
  tema claro (`CAPTURADOR_SHOT=gallery` fija `Theme::Dark`); HUD y pin reales
  (el gancho de demo solo abre panel y Ajustes); editor real; y escalas
  100/150/200 % (no simulables sin cambiar el DPI del sistema, prohibido).

## Archivos

- Regenerados: los 8 PNG `-despues-` de `docs/capturas/real/`.
- Actualizado: `docs/capturas/README.md` (pasada CAP-05, escala 175 %, tabla y
  validación).
- Nuevo: este informe.
- No se tocó ningún archivo de código.
