# CAP-03 — capturas de Ajustes con toggles y desplegable

Fecha: 2026-12-09 01:12 (local). Build debug de las 01:10:55,
`cargo build --locked` (sin release).

## Cambios en `src/ui.rs` (solo demo)

- `DemoHook` gana `toggles: Option<bool>` y `choice: Option<DemoChoice>`.
- Variables nuevas, todas inertes sin `CAPTURADOR_DEMO`:
  - `CAPTURADOR_DEMO_TOGGLES=on|off` (también `1`/`0`) siembra
    `auto_hide_panel` en la copia de preferencias del demo. Sin la variable se
    usa el valor cargado; un valor desconocido no siembra nada.
  - `CAPTURADOR_DEMO_CHOICE=tema|idioma|retencion-dias` abre ese desplegable
    tras `sync` con el valor actual resaltado (`show_section` +
    `open_choice_at`). Sin la variable o con nombre desconocido no se abre.
- `demo_hook` (2 args) se conserva como envoltorio; la lógica nueva está en
  `demo_hook_with_env`. `apply_demo` y `run` leen las cuatro variables.
- El hook no despacha acciones ni llama a `SetStartup`: la fila «Iniciar con
  Windows» sale del estado real de HKCU (en este equipo hay entrada en
  `HKCU\...\Run\Capturador`, por eso aparece activada). No se añadió código
  de demo fuera del hook existente.

## Comandos (uno por captura, un proceso por captura)

```powershell
$env:CAPTURADOR_DEMO="lote"; $env:LOCALAPPDATA="$env:TEMP\opencode\cap-03\LocalAppData"
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\Capturador" | Out-Null
# por cada combinación: set/remove Env:CAPTURADOR_DEMO_TOGGLES / _THEME / _CHOICE,
# Start-Process .\target\debug\capturador.exe -PassThru,
# esperar la ventana «Ajustes de Capturador» del PID (EnumWindows), Start-Sleep 3,
# powershell -NoProfile -File docs\capturas\capture-panel.ps1 -Title "Ajustes de Capturador" -Out <png>,
# Stop-Process -Id $p.Id + Wait-Process.
```

Combinaciones: `TOGGLES=on`; `TOGGLES=off`; `on`+`THEME=claro`;
`off`+`THEME=claro`; `CHOICE=tema`; `CHOICE=tema`+`THEME=claro`.

## Resultado (todas 1424×1184 px, PNG a 175 %)

| Archivo | Bytes | Qué se ve |
|---|---|---|
| `real/ajustes-toggles-on.png` | 117871 | Oscuro, General. «Ocultar al perder foco» **knob a la derecha**, track azul de acento |
| `real/ajustes-toggles-off.png` | 117831 | Oscuro, General. Misma fila **knob a la izquierda**, track gris neutro |
| `real/ajustes-toggles-on-claro.png` | 128951 | Claro, General. Knob derecha, track azul |
| `real/ajustes-toggles-off-claro.png` | 128876 | Claro, General. Knob izquierda, track gris |
| `real/ajustes-desplegable-oscuro.png` | 86310 | Oscuro, Apariencia. Popup de Tema con Oscuro/Claro/Sistema y ✓ en «Oscuro» |
| `real/ajustes-desplegable-claro.png` | 87888 | Claro, Apariencia. Mismo popup, ✓ en «Claro», trigger «Claro» |

Las imágenes se revisaron a ojo (adjuntas al informe de sesión) y se muestrearon
píxeles: 33–37 colores por rejilla, ninguna negra ni uniforme.

## Verificación

- `cargo check --locked`: OK (exit 0; solo warnings previos).
- `cargo test --locked ui`: 51 pasaron, 0 fallaron. Nuevas pruebas:
  `demo_toggles_seed_auto_hide_panel_only_when_asked`,
  `demo_choice_opens_the_row_and_highlights_the_current_value`.
- Perfil aislado: `LOCALAPPDATA=%TEMP%\opencode\cap-03\LocalAppData`, sin
  `preferences.json` creado; carpeta borrada al terminar (verificado que
  `%TEMP%\opencode\cap-03` ya no existe).
- `%LOCALAPPDATA%\Capturador\preferences.json` real: SHA-256 idéntico antes y
  después (70D4A5E9…58135). Entrada `HKCU\...\Run\Capturador` idéntica.
- Procesos: cada escena cerrada por PID; `Get-Process capturador` vacío al
  acabar (hubo un instante con uno en cierre en la comprobación inmediata).
- Cero inyección de entrada; solo `PrintWindow`; nada de `--setup-printscreen`.

## README y pendientes

- `docs/capturas/README.md`: seis filas nuevas en la tabla de `real/`, sección
  «Pasada real CAP-03» con tabla, comandos, nota de dependencia
  (`CAPTURADOR_DEMO_TOGGLES` / `CAPTURADOR_DEMO_CHOICE`) y límites. No había
  ninguna referencia a `start_on_login` que corregir (grep sin resultados).
- Limitación: el popup solo está capturado en reposo; no documenta teclado,
  hover ni cierre, y el claro se debe a `CAPTURADOR_DEMO_THEME`, no a una
  preferencia guardada.
- `retencion-dias` acepta el nombre y resalta el valor si está en la lista fija
  (None/30/90/365); para un valor personalizado resaltaría la primera opción.
