# W3 · Rediseño visual del panel

Fecha: 2026-12-08. Modelo del enjambre y de esta integración:
`opencode-go/deepseek-v4.1-flash#high`. Sin errores de cuota.

## Dirección

Tarjeta flotante compacta tipo CleanShot X: sin barra de título clásica,
esquinas redondeadas, sombra, fondo oscuro translúcido, miniaturas reales,
acciones por icono con tooltip y modos secundarios plegados. El panel anterior
(filas de botones de texto) queda como `docs/capturas/real/panel-antes.png`.

## Qué cambió

- **`src/panel_view.rs` (nuevo)**: toda la vista del panel.
  - Cabecera: marca, contador («N capturas»), insignia de sesión y acciones de
    ventana (modos, combinar, ajustes, ocultar).
  - Tira de miniaturas reales (máx. 5 + «+N») con borde de selección, check y
    `hover_brightness`.
  - Botón primario «Capturar» (región) y barra de iconos: recopiar, guardar,
    editar, fijar, historial, iniciar/detener sesión, limpiar.
  - Estado vacío ilustrado, línea de estado (ocupado/éxito/aviso) y filas
    secundarias para modos y combinación.
- **`src/ui.rs`**: `State::panel_selected`, `PanelSecondary`, caché de
  miniaturas (`RefCell<Thumbs>`), `sync_thumbs`, `thumb_image`, selección,
  `show_panel` abajo-derecha, tamaño 660×230/280, ventana borderless +
  transparent + `no_activate` + `tool_window` + `skip_taskbar` +
  `undecorated_shadow` + `exclude_from_capture` (salvo modo demo), y
  `panel_frame::apply`.
- **`src/panel_theme.rs` (nuevo)**: paletas oscura/clara propias con contraste
  WCAG, métricas y helpers `alpha`/`mix`. Decisión del worker: conversión
  sRGB→lineal como `rune::Color` (correcta).
- **`src/icons.rs` (nuevo)**: 28 iconos SVG monocromos (cámara, copiar,
  guardar, historial, lápiz, pin, capas, papelera, ajustes, cerrar, ocultar,
  monitor/ventana/escritorio, rejilla, check, etc.), renderizados por Rune.
- **`src/panel_thumbs.rs` (nuevo)**: caché `ImageCache` que conserva identidad
  al reordenar y solo pide decodificación de nuevas/rutas cambiadas.
- **`src/panel_frame.rs` (nuevo)**: redondeo DWM best-effort en Windows 11
  22000+; el redondeo visible lo dibuja Rune (radio 12 pt).
- **`src/view.rs`**: HUD rediseñado con la misma paleta (tarjeta, punto de
  sesión, contador, atajo y botón Detener con icono).
- **Tema claro**: paletas propias; `set_color_scheme` propaga el tema a
  galería/editor; ajustes ya tenían oscuro/claro. El editor conserva su tema
  oscuro por defecto (sus controles no usan tokens de tema todavía).
- **Modo demo de captura** (`CAPTURADOR_DEMO`/`CAPTURADOR_DEMO_THEME`):
  siembra miniaturas sintéticas y desactiva la exclusión de captura para poder
  fotografiar la ventana real sin inyectar entrada.

## Evidencia visual (rutas)

- `docs/capturas/real/panel-vacio.png`
- `docs/capturas/real/panel-una.png`
- `docs/capturas/real/panel-lote.png`
- `docs/capturas/real/panel-seleccion.png`
- `docs/capturas/real/panel-modos.png`
- `docs/capturas/real/panel-claro.png`
- `docs/capturas/real/panel-antes.png` (antes)
- `docs/capturas/headless/panel-*.png`, `hud-sesion.png`, `hud-claro.png`,
  `ajustes-claro.png`, `galeria-claro.png`, `pin-claro.png` (render Rune)
- Índice y comandos: `docs/capturas/README.md`; capturador reproducible:
  `docs/capturas/capture-panel.ps1`.

## Verificación

- `cargo test --locked`: **399 pasan, 0 fallan, 1 ignorada**.
- `cargo test --locked --features ocr`: **424 pasan, 0 fallan, 2 ignoradas**.
- `cargo build --release --locked`: OK (`target\release\capturador.exe`,
  35.776.512 bytes).
- Pruebas nuevas: panel vacío/poblado/selección en ambos temas; iconos con
  tinta real a 16/20/22 px; contraste de paletas; caché de miniaturas;
  `supports_rounded_frame` por build; HUD renderiza en ambos temas.
- Capturas reales con `PrintWindow` desde proceso PMv2, sin clics ni teclas.

## Límites / pendientes

- El editor no sigue el tema claro todavía (fondo/controles sin tokens).
- La translucidez depende de la composición (sin Acrylic nativo; fallback de
  relleno). En equipos sin composición se verá la tarjeta opaca.
- DWM redondea el marco exterior (~8 px) pero el radio bonito lo dibuja la
  tarjeta; verificado solo en este Windows 11 26300.
- Las capturas reales muestran un pequeño aspa en la esquina superior derecha:
  artefacto de `PrintWindow` con la sombra nativa, no del panel en pantalla.
- No se probó el arrastre de miniaturas desde el nuevo panel (la galería ya
  tiene drag-out propio); selección/hover sí.
- F1-01/R-01b siguen abiertos: este trabajo es visual, no de captura.
