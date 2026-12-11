# CAP-04 — Capturas reales del después

Fecha: 2026-12-09, ~05:08–05:35. Solo capturas y documentación: no se editó
ningún `.rs`, ni registro, ni preferencias.

## Binario y método

- `cargo build --locked` (debug) OK a las 05:08:28
  (`target\debug\capturador.exe`, 82.641.920 B).
- Captura con `docs\capturas\capture-by-pid.ps1` (nuevo): `PrintWindow`
  `PW_RENDERFULLCONTENT`, proceso DPI-aware, hwnd localizado por **PID exacto +
  título** (`EnumWindows` + `GetWindowThreadProcessId`, título exacto o comodín
  ASCII). No inyecta entrada y no gestiona procesos ajenos.
- Cada proceso lo lanzó el driver con `Start-Process -PassThru` y se cerró con
  `Stop-Process -Id $p.Id`; nunca `Get-Process capturador | Stop-Process`.
- Sin `--setup-printscreen`, sin tocar Impr Pant ni el registro.

## Aislamiento

- `LOCALAPPDATA=%TEMP%\opencode\cap-04\LocalAppData` (perfil temporal).
- `preferences.json` real: SHA-256 `7EE648B209CBBF65CE26E45013E3D7CFFB0A38904EBE1FD705C5A8FCE7FE58B8`
  antes y después (sin cambios).
- `preferences.json` del perfil aislado: `ABSENT` antes y después.
- Procesos `capturador` restantes al terminar: 0 (el «1» que imprimió el driver
  era el propio proceso de la última galería aún saliendo; ya no existe).

## Capturas

Escala real del sistema: **200 % (DPI 192)**, 3840×2160. No se cambió.

| Archivo | Superficie | Tarjetas | Tema | PNG |
|---|---|---|---|---|
| `real/panel-despues-una-oscuro.png` | panel (`CAPTURADOR_DEMO=uno`) | 1 | oscuro | 1256×482 |
| `real/panel-despues-una-claro.png` | panel (`uno`) | 1 | claro | 1256×482 |
| `real/panel-despues-lote-oscuro.png` | panel (`lote`) | 3 | oscuro | 1256×482 |
| `real/panel-despues-lote-claro.png` | panel (`lote`) | 3 | claro | 1256×482 |
| `real/ajustes-despues-oscuro.png` | Ajustes (General) | — | oscuro | 1626×1351 |
| `real/ajustes-despues-claro.png` | Ajustes (General) | — | claro | 1626×1351 |
| `real/galeria-despues-una-oscuro.png` | galería (`CAPTURADOR_SHOT=gallery`, `CAPTURADOR_GALLERY_DEMO=1`) | 1 | oscuro | 1146×871 |
| `real/galeria-despues-lote-oscuro.png` | galería (`CAPTURADOR_GALLERY_DEMO=3`) | 3 | oscuro | 1146×871 |

Validación por dimensiones y muestreo de píxeles (cada 16 px): el panel oscuro
da fondo `(17,19,26)` y luminancia media 56,6; el claro `(252,251,248)` y 232,8.
Ajustes oscuro `(32,32,32)` / 41,8 y claro `(243,243,243)` / 235,7. Las escenas
de 1 y 3 tarjetas dan hashes distintos, y oscuro/claro también. Nada sale en
negro ni en blanco plano.

## No capturable (documentado, sin inventar imágenes)

- **Aviso flotante (1 y 3 tarjetas)**: `CAPTURADOR_DEMO_TOAST=1|3` siembra las
  tarjetas, pero la ventana del aviso pertenece a un app `windowless` y el demo
  nunca llama a `AppHandle::open`; sin ventana no hay hwnd. Además
  `toast::windows_options()` la excluye de captura siempre
  (`WDA_EXCLUDEFROMCAPTURE`). Falta un hook de demo; no se tocó `ui.rs`.
- **Galería en tema claro**: `CAPTURADOR_SHOT=gallery` crea `Gallery` con
  `Theme::Dark` por defecto; `--theme` solo cambia el cromo de la ventana, no el
  tema del estado, y `CAPTURADOR_DEMO_THEME` vive en `ui::run`, que no abre la
  galería. Las dos capturas claras salieron idénticas a las oscuras, así que se
  descartaron.
- **HUD y pin reales**: el gancho de demo no los abre (solo panel y Ajustes);
  siguen solo en headless.
- **Escalas 100/150/175 %**: no simulables en ventanas reales sin cambiar el DPI
  del sistema (prohibido; aquí es 200 %). `--scale` de Rune solo aplica al modo
  headless y esos renders no son ventanas reales.

## Desviaciones

- La galería por `CAPTURADOR_SHOT=gallery` mide 1146×871 px (cliente 560×400 pt)
  porque esa ruta no fija `min_size` y Rune aplica su mínimo por defecto
  (420×400); la galería real de `ui::run` usa 560×266 pt.
- Los PNG de ventanas con marco (Ajustes, galería) incluyen el cromo nativo, por
  eso superan el tamaño de cliente (Ajustes 1626×1351 = 800×640 pt + marco a
  200 %).

## Archivos

- Nuevos: `docs/capturas/capture-by-pid.ps1` y las 8 capturas `-despues-`.
- Actualizado: `docs/capturas/README.md` (método, tabla, escala 200 %, límites).
- Eliminados: dos capturas propias con sufijo inglés y dos galerías «claras»
  duplicadas de las oscuras.
- No se tocó ningún archivo de código.
