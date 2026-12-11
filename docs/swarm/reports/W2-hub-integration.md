# W2 · integración del hub y cierre del enjambre

Fecha: 2026-12-08. Modelo de todo el enjambre:
`opencode-go/deepseek-v4.1-flash#high`. Sin errores de cuota.

## Qué se hizo

Ocho workers sobre archivos disjuntos (`W2-capture-diag`, `W2-editor`,
`W2-pin`, `W2-history`, `W2-naming`, `W2-settings`, `W2-startup-tray`,
`W2-installer`) y una integración única del hub en `ui.rs`, `view.rs`,
`main.rs`, `platform.rs`, `settings.rs`, `i18n.rs`, `batch.rs` y
`pin_runtime.rs`. Propiedad respetada: ningún worker editó los archivos del hub
salvo indicación expresa.

### Captura / recuadro / parpadeo (F1-01, R-01b) — ABIERTOS

- Diagnóstico opt-in `CAPTURADOR_DIAG=1` (y `CAPTURADOR_DIAG_FILE`): marcas QPC
  `t_entry`, `t_snapshot`, `t_dim`, `t_create`, `t_first_paint`, `t_show`,
  `t_activate`, primer `WM_PAINT`, teardown/crop; contadores de mensajes
  (total, antes de `ShowWindow`, primeros 500 ms) y de repintados por
  `WM_MOUSEMOVE`. Marcas externas cableadas desde `ui.rs`:
  `t_hide_start`, `t_hide_done`, `t_flush_done`.
- Prueba de flujo completo: DIB sintético (origen virtual negativo, huecos,
  arrastre inverso, clamp) → selección real → recorte → RGBA → PNG →
  decodificación, comparación píxel a píxel y comprobación de alfa.
- Defecto demostrado y corregido: dos rectángulos ya recortados idénticos
  reinvalidaban la banda completa en cada movimiento; ahora no invalidan nada.
- **No se marca resuelto.** Falta la matriz visual (ratón, DPI/refresco,
  `dev`/`release`, modo Ventana) y grabación externa. El informe separa lo
  comprobado por prueba de lo pendiente.

### Fases 2–5

- Panel: auto-ocultado opt-in al perder el foco (nunca con captura, guardado o
  diálogo en curso), ocultar con `Esc`/botón, cierre de ventana = ocultar
  (bandeja sigue), «Salir» explícito; limpiar lote y finalizar sesión siguen
  siendo acciones distintas. Filas de botones partidas para no recortarse.
- Editor: elipse con relleno opcional, resaltador translúcido, texto bitmap
  (ASCII + español), además de recorte/giro/rectángulo/flecha/trazo/redacción;
  exportación solo del render con `create_new`.
- Pin: opacidad 100/75/50/25 %, zoom Ajustar/100/200 %, flechas (Shift ×4),
  Escape/Desfijar, exclusión de captura y decodificación en worker.
- Historial: búsqueda por nombre/id/dimensiones, filtros 24 h y ≥1000 px,
  selección por id, vista previa/borrado con leases y **recuperar al lote**
  (copia verificada con `Store::import_png` + `Batch::adopt`, sin tocar el
  original).
- Nombres/autoguardado: variables `{id}`, `{fecha}`, `{hora}`,
  `{fecha_hora}`, `{fecha_corta}`, `{ancho}`, `{alto}`, `{nombre}`, vista
  previa, validación estricta y guardado sin sobrescritura con sufijo.
- Ajustes: plantilla editable con vista previa, retención por días/entradas/
  tamaño conservando las N recientes, auto-ocultado, estado real de atajos y
  de inicio con Windows. Persistencia tolerante (archivos viejos, BOM, claves
  desconocidas).
- Inicio con Windows: solo `HKCU\...\Run\Capturador`, sin admin, verificado tras
  escribir y reversible; nunca se aplica al arrancar.
- Bandeja completa: abrir panel, iniciar/finalizar sesión, capturar región,
  ajustes, historial, última captura y salir; estado/tooltip sincronizados.
- i18n: panel, HUD y controles principales en ES/EN, catálogo con fallback y
  teclas estables; las descripciones largas de Ajustes siguen en español
  (documentado).
- Instalador: Inno Setup por usuario (`PrivilegesRequired=lowest`), tarea
  «Usar Capturador para Impr Pant» marcada por defecto solo en el instalador,
  guía y reversión, sin `[Registry]`. `--setup-printscreen` ya implementado:
  explica, abre la página documentada solo si el usuario pulsa, pide
  verificación física y no cambia nada.

## Verificación en este entorno

- `cargo check --locked`: OK.
- `cargo test --locked`: **368 pasan, 0 fallan, 1 ignorada**.
- `cargo test --locked --features ocr`: **393 pasan, 0 fallan, 2 ignoradas**.
- `cargo build --release --locked`: OK (`target\release\capturador.exe`,
  35.794.432 bytes).
- OCR real (prueba ignorada ejecutada a mano con
  `cargo test --features ocr real_ocr -- --ignored --nocapture`):
  `es-ES` reconoció `"MUNDO"` de una muestra sintética; `en-US` devolvió
  `LanguagePackMissing` con `available = ["es-ES"]`, sin descargar nada.
- Ventanas nativas: panel real abierto y capturado; el proceso registró
  «3/3 atajos» y se cerró sin cambios de Windows. Las capturas se tomaron con
  `PrintWindow` desde un proceso PMv2, sin inyectar entrada.

## Capturas

Ver `docs/capturas/README.md`.

- `docs/capturas/real/panel.png`, `real/ajustes.png`: ventanas nativas reales.
- `docs/capturas/headless/…`: render Rune real con escenas sintéticas (panel
  vacío/sesión/historial, 7 secciones de Ajustes, indicador, galería, editor y
  pin). Identificadas como headless, no como ventanas nativas.

## Pendiente (no bloqueante, requiere interacción)

1. F1-01 y R-01b: matriz manual y grabación; no hay causa confirmada ni
   solución validada.
2. OCR inglés con paquete instalado y muestra real de pantalla.
3. Transparencia/zoom del pin y exclusión en capturas ajenas; DPI mixto.
4. Bandeja real (reinicio de Explorer), registro físico de atajos y conflicto
   con otra app.
5. Instalador: ISCC, instalación/desinstalación real, firma e icono.
6. Persistencia del historial entre reinicios y limpieza sobre copias reales.

## Riesgos

- El auto-ocultado es opt-in y por defecto está apagado; al ocultarse, la
  vuelta es por bandeja/atajo (documentado en el panel).
- El texto del editor usa una fuente bitmap propia: legible, no tipográfica.
- El botón de exportación nunca sobrescribe; un destino existente falla con
  error visible.
