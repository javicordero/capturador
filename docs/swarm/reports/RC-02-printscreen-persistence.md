# RC-02 — Persistencia y entrega del hotkey Impr Pant

Estado: **medido** (solo medición; sin cambios de código, registro ni preferencias).
Fecha: 2026-12-09. Máquina: Windows 11, sesión única, sin elevación, sin la app en marcha.
Método: PowerShell + `Add-Type` (user32 `CreateWindowExW`/`RegisterHotKey`/`UnregisterHotKey`/`PeekMessage`/`PostMessage`).
Scripts: `C:\Users\Usuario\AppData\Local\Temp\opencode\rc02\` (`A.ps1`, `Probe.ps1`, `Runner.ps1`, `V.ps1`).

## Pregunta

El registro de `VK_SNAPSHOT` (0x2C) con `MOD_NOREPEAT` (0x4000) desde la app devuelve éxito, pero la tecla queda libre para otra sonda.
¿Ese registro **persiste** en el tiempo o Windows lo suelta? ¿Y llega el `WM_HOTKEY`?

## Diseño

- **Titular**: proceso A crea ventana message-only (`HWND_MESSAGE` + clase `STATIC`), registra `id=7001`, y bombea mensajes (`PeekMessage`/`DispatchMessage`, 20 ms) durante N s; escribe cada `WM_HOTKEY` con `wParam`/`lParam`.
- **Sondas**: otro proceso intenta `RegisterHotKey(id=71xx)` en instantes fijos y libera en el acto. FALSE ⇒ **HELD** (el titular lo retiene); TRUE ⇒ **FREE** (el titular no lo retiene / Windows lo soltó).
- **Control de sonda**: cada sonda intenta además `F13` (0x7C) para probar que la sonda funciona: si la sonda estuviera rota, el control también saldría HELD.
- **Cierre**: sonda final tras `UnregisterHotKey` del titular.

## Resultados

Sondas desde otro proceso (NULL = registro en la cola del hilo; ventana = `RegisterHotKey` con hwnd propio):

| Corrida | Titular (clave / hwnd) | Vida | +2 s | +20 s | +50 s | Final (tras cerrar) |
|---|---|---|---|---|---|---|
| A2 | Impr Pant / ventana message-only | 60 s | FREE err 0 | FREE err 0 | FREE err 0 | FREE |
| A3 (repetición) | Impr Pant / ventana message-only | 60 s | FREE err 0 (ctrl FREE) | FREE (ctrl FREE) | FREE (ctrl FREE) | FREE |
| D1 | Impr Pant / ventana top-level oculta | 20 s | FREE err 0 | — | — | FREE |
| F1 | Impr Pant / ventana message-only, **sonda con ventana** | 20 s | FREE err 0 | — | — | FREE |
| C3 | Impr Pant / **NULL** (cola del hilo) | 60 s | HELD (err 203) | HELD | HELD | FREE |
| G1 (repetición con control) | Impr Pant / **NULL** | 25 s | HELD err 0, ctrl FREE | — (+12 s HELD err 0, ctrl FREE) | — | FREE |
| C1 | **Ctrl**+Impr Pant (mods 0x4002) / ventana | 60 s | HELD 1409 | HELD 1409 | HELD 1409 | FREE |
| C2 | **F13** (0x7C) / ventana | 60 s | HELD 1409 | HELD 1409 | HELD 1409 | FREE |
| smoke | F13 / ventana | 35 s | HELD 1409 | HELD (+25 s) | — | FREE |

En todos los casos el `RegisterHotKey` del titular devolvió `TRUE` con `GetLastError`=0.

Prueba intra-proceso (V.ps1, dos registros seguidos en el mismo proceso, mismo key/mods):

| Combo | 1.º registro | 2.º registro |
|---|---|---|
| Impr Pant ventana → NULL | ok=True err 0 | **FALSE err 0** |
| Impr Pant NULL → ventana | ok=True err 0 | **FALSE err 0** |
| Impr Pant top-level → NULL | ok=True err 0 | **FALSE err 0** |
| Ctrl+Impr Pant ventana → NULL | ok=True err 0 | FALSE **1409** |
| F13 ventana → NULL | ok=True err 0 | FALSE **1409** |

### Entrega (Experimento B)

`PostMessage(hwnd, 0x0312, 7001, 0)` en +30 s fue recogido por el bucle del titular en A2, A3, C1 y C2:
`WM_HOTKEY t=30,0x wParam=7001 lParam=0x0 n=1`. El canal ventana←mensaje funciona; **no** valida pulsación física (no se pulsó ninguna tecla).

## Veredicto

**El registro de Impr Pant sobre una ventana no persiste ni un instante: `RegisterHotKey` responde TRUE pero la tecla queda libre para cualquier otro proceso a los 2 s, 20 s y 50 s (impr Pant sola, ventana message-only o top-level). Sobre la cola del hilo (hwnd=NULL) la misma tecla sí se retiene ≥50 s y solo se libera al hacer `UnregisterHotKey`. Con modificador (Ctrl+Impr Pant) o con otra tecla (F13) el registro sobre ventana persiste ≥60 s.**

Lectura operativa: el fallo no es temporal, es de forma de registro. Windows acepta y descarta el registro de `VK_SNAPSHOT` sin modificadores ligado a una ventana; la tecla queda como si nada se hubiera registrado, y por eso otra app puede tomarla en cualquier momento (coincide con el síntoma de la app vía Rune, que registra sobre ventana).

## Limitaciones

- No se pulsó ninguna tecla: la entrega se validó con `PostMessage` (canal), no con una pulsación real; no se sabe si una pulsación física entregaría `WM_HOTKEY` al titular con ventana (dado que la tecla queda libre, es esperable que sí pero no exclusivo; no medido).
- Criterio de "retiene" = otro proceso no puede registrarla; no se inspeccionó estado interno de Windows.
- Una sesión, un usuario, sin elevación; no se probó con la app `capturador` en marcha.
- Muestreo en 3 instantes + sonda final; no es una vigilancia continua (no se descarta una liberación entre muestras, pero A2/A3 muestran FREE ya desde +2 s).
- `RegisterHotKey` con `VK_SNAPSHOT` devuelve a veces FALSE sin `GetLastError` útil (0 o 203 residual); la señal fiable es el booleano HELD/FREE, y el control F13 por sonda garantiza que la sonda es válida.
- En C1/C2 el error 1409 (`ERROR_HOTKEY_ALREADY_REGISTERED`) confirma el conflicto; en C3 el 203 es residual y G1 lo repite con err 0.

## Estado final

Todas las sondas de cierre dan FREE (Impr Pant ventana, Impr Pant NULL, Ctrl+Impr Pant, F13); ningún proceso de prueba sigue vivo y ningún registro queda tomado.
