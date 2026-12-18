# DOC-01 · Guía de pruebas manuales de los puntos abiertos

Fecha: 2026-12-08. Worker: DOC-01. Alcance: `docs/pruebas.md` (edición
quirúrgica) y este informe. No se han tocado `docs/plan.md`,
`docs/swarm-status.md`, `src/`, `packaging/` ni capturas.

## Qué se ha hecho

1. **Actualizado** el apartado `### Estado en este árbol` de la guía de Impr
   Pant: la afirmación «`main.rs` no declara `mod printscreen;` ni hay botón
   cableado» era falsa en este árbol. Ahora describe la integración real
   (`panel_view.rs` con `panel-printscreen-notice` / `-fix` / `-why`;
   `settings.rs` con `impr-pant-estado`, `-usar`, `-revertir`, `-alternativa`;
   `ui.rs` con `use_capturador_for_printscreen`,
   `revert_printscreen_setting`, `use_alternate_capture_shortcut`) y marca dos
   hechos de código que condicionan la prueba (B-1 y el texto heredado de la
   fila de estado).
2. **Añadido** al final un bloque nuevo: `## Guía de pruebas manuales de los
   puntos abiertos`, con leyenda de evidencia (`[C]` código, `[M]` medido,
   `[ ]` sin verificar), tabla de bloqueos, convenciones, índice y siete casos.
3. **No se ha duplicado** lo ya correcto: la matriz de destinos, el checklist
   de Fase 1, las comprobaciones de solo lectura de Impr Pant, el fallback y
   «qué no se automatiza» se conservan; el nuevo bloque los referencia.

## Índice de casos

| Caso | Punto | Preparación | Resultado esperado observable | Criterio de fallo |
|---|---|---|---|---|
| M-01 | Impr Pant: valor real, aplicar desde Ajustes con confirmación, atajo sin reiniciar, cierre de sesión, reversión, política de equipo | `reg query` de solo lectura de ambos valores + copia de `preferences.json` | Diálogo con consentimiento, `0x0` tras aplicar, respaldo guardado, selector desde otra app, reversión exacta, aviso de política sin escritura | Escritura sin confirmar, HKLM tocado, estado ≠ registro, reversión incorrecta, botón sin respaldo |
| M-02 | X del panel | Bandeja visible, 1 captura en lote, interruptor de clic `[pendiente X-01]` | Panel oculto, proceso vivo, icono y atajos vivos, lote y portapapeles intactos, «Salir» termina el proceso | Se cierra el proceso, se pierde el lote, «Salir» deja restos, log incoherente |
| M-03 | `Ctrl+S` local y `Ctrl+Mayús+S` global | 2 capturas, carpetas destino vacía y ocupada, Bloc de notas | Foco del panel (Esc), diálogo de carpeta, 2 PNG, sufijos ` (1)`, cancelación sin efectos, `Ctrl+S` no global | Diálogo sin foco, sobrescritura, cancelación con efectos, recuento distinto |
| M-04 | Tema claro en el editor | Captura en lote; fórmula de contraste WCAG incluida | Superficies del editor en claro con contraste ≥4,5:1; sin roturas al cambiar de tema | Texto invisible, editor roto, temas incoherentes entre ventanas |
| M-05 | OCR sin inglés | Build `--features ocr`, equipo sin `en-US`, muestra con texto conocido | Mensaje accionable con `en-US` y paquetes detectados; ES vuelve a reconocer; sin descargas | Éxito vacío, mensaje sin idioma/paquete, descarga o cambio de idioma automático |
| M-06 | Instalador | `cargo build --release`, ISCC, `reg query` previos | Sin UAC, casilla marcada por defecto, página explicativa, `ms-settings`, ningún cambio de registro; desinstalación sin tocar valores ajenos | UAC, escritura de ajustes, borrado de `Run` ajeno, restos de proceso o atajos |
| M-07 | Recuadro E2E con DPI mixto | Patrón sintético 400×300 (rejilla 20 px, bloques 10×10) e inspector PS | Etiqueta = PNG, sin reescalado (líneas de 1 px `#FF0000`), portapapeles con 1 imagen / 1 PNG | Desfase de contenido, etiqueta ≠ PNG, reescalado, negro en coordenadas negativas, doble imagen |

Cada caso incluye preparación, pasos numerados, resultado esperado observable,
evidencia concreta y criterio de fallo. Los scripts son PowerShell local,
generan solo PNG sintéticos en `%TEMP%` y no inyectan entrada.

## Bloqueos detectados leyendo el código (no ejecutados)

| id | Hallazgo | Impacto |
|---|---|---|
| B-1 | `State::printscreen` arranca en `None`; `refresh_printscreen()` solo se llama desde las dos acciones. | La banda del panel no se dibuja, Ajustes dice «Sin consultar» y «Usar» está deshabilitado: **el flujo de Impr Pant no es alcanzable en este build**. `M-01` queda bloqueado tras el paso 1 y se documenta así. |
| B-2 | Panel con `no_activate(true)`; `Ctrl+S` y `Esc` se atienden en `on_key`, que exige foco de teclado. | Riesgo de que `Ctrl+S` local sea inalcanzable. `M-03` empieza comprobando el foco con `Esc` y se detiene si falla. |
| B-3 | No existe interruptor de diagnóstico de clic en `src/` ni informe `X-01`. | `M-02` usa `CAPTURADOR_CLICK_DIAG` como **placeholder** `[pendiente X-01]`; no se inventa nombre ni formato de log. |
| B-4 | `src/editor.rs` pinta la raíz `Color::BLACK` y textos `Color::WHITE`. | `M-04` separa carencia conocida (el editor sigue oscuro) de regresión (se rompe al cambiar de tema). |
| B-5 | El panel en uso (`panel_view::view`) no tiene botón de OCR ni pinta `State::ocr_text`; el botón y el bloque de texto solo existen en `src/view.rs`, que ya solo aporta el HUD. | `M-05` queda **bloqueado** con la interfaz actual: la acción no es alcanzable y el texto no sería visible ni copiable. |

## Incoherencias de documentación (para el hub; no las he editado)

- `README.md`: «cerrarlo termina la aplicación» contradice el comportamiento
  actual (`keep_running` + X → ocultar; «Salir» termina).
- `settings.rs`: la fila `impr-pant-estado` afirma «este panel no consulta ni
  escribe el registro», pero `ui.rs` ya lee y escribe HKCU desde Ajustes.
- `packaging/capturador.iss`: el comentario dice que `--setup-printscreen`
  «todavía no existe», cuando `src/main.rs` ya lo implementa; el `#define
  UseSetupPrintScreenFlag` sigue comentado y la instalación abre solo
  `ms-settings`. El texto del instalador presenta el cambio de Impr Pant como
  exclusivo de Configuración de Windows, mientras la app ya lo escribe desde
  Ajustes.
- `docs/plan.md` y `docs/capturas/README.md` siguen diciendo que el editor no
  tiene tema claro: coincide con B-4 y no requiere cambio, pero el caso M-04 es
  el que debe decidir si se cierra.

## Verificación realizada

- Lectura de `src/printscreen.rs`, `printscreen_setup.rs`, `ui.rs`,
  `settings.rs`, `panel_view.rs`, `view.rs`, `editor.rs`, `batch.rs`,
  `preferences.rs`, `i18n.rs`, `tray_runtime.rs`, `ocr.rs`,
  `ocr_worker.rs`, `capture.rs` (diagnóstico), `platform.rs` (DPI),
  `packaging/capturador.iss`.
- Comprobado que `docs/pruebas.md` mantiene 20 vallas de código balanceadas, y
  que los únicos archivos citados con ruta real existen (`docs/plan.md`,
  `docs/capturas/README.md`, `packaging/capturador.iss`, `src/*.rs`).
- Comprobado con `git status --short` que no se ha modificado nada fuera de
  `docs/pruebas.md` y este informe.
- **No** se ha compilado ni ejecutado la app, ni se ha leído/escribido el
  registro, ni se ha tocado el portapapeles.

## Pruebas no realizadas (declaradas, no inferidas)

- Ningún caso M-01…M-07 se ha ejecutado: son especificaciones.
- No se ha verificado la entrega física de teclas, los diálogos nativos, la
  bandeja real, el foco del panel, el DPI mixto ni el instalador.
- La política de equipo bloqueada no se puede provocar sin administrador y no
  se ha tocado.

## Huecos pendientes de otros workers

- **X-01**: nombre real del interruptor de diagnóstico de clic, formato de sus
  líneas y qué debe registrar una pulsación en la X. Sustituye el placeholder
  de `M-02` (pasos 3 y 5).
- **Hub**: cablear `refresh_printscreen()` al arranque y al abrir Ajustes (B-1);
  decidir si el panel puede recibir foco de teclado o si `Ctrl+S`/`Esc` deben
  pasar a atajos registrados (B-2); exponer OCR en el panel con texto visible y
  copiable (B-5); alinear README y el comentario del instalador.
- **Editor (T-12/R-10)**: tema claro real si se decide cerrar B-4.

## Resumen (10 líneas)

1. Actualicé solo `docs/pruebas.md`: el estado de Impr Pant ya no dice que no
   está cableado, porque `ui.rs`, `settings.rs` y `panel_view.rs` lo integran.
2. Añadí una guía con siete casos (`M-01`…`M-07`), cada uno con preparación,
   pasos, resultado esperado, evidencia y criterio de fallo.
3. Todo lo afirmado va marcado: `[C]` lectura de código, `[M]` medición previa,
   `[ ]` por verificar; ningún caso se declara aprobado.
4. Encontré cinco bloqueos por código: sin lectura de Impr Pant al arrancar,
   panel sin foco de teclado, interruptor de clic inexistente, editor oscuro
   fijo y OCR no expuesto en el panel actual.
5. Por eso `M-01` y `M-05` quedan **bloqueados** en este build, no fallidos, y
   así se explica en el documento.
6. `M-02` deja `CAPTURADOR_CLICK_DIAG` como placeholder explícito de X-01, sin
   inventar nombre ni formato de log.
7. `M-03` cubre foco, un archivo, lote a carpeta, colisiones con sufijo,
   cancelación sin efectos y que `Ctrl+S` no sea global.
8. `M-06` y `M-07` incluyen comandos concretos: ISCC, `reg query` de solo
   lectura, patrón PNG sintético, inspector de píxeles y comprobación de
   contraste WCAG.
9. No ejecuté la app ni escribí el registro; las comprobaciones fueron leer
   código, contar vallas del Markdown y verificar que los archivos citados
   existen.
10. Pendiente de otros: X-01 (nombre del diagnóstico de clic) y el hub
    (B-1, B-2, B-5 y las incoherencias de README/instalador).