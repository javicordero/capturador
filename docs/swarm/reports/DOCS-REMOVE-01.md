# DOCS-REMOVE-01 · Retirada documental de editor, OCR y autoguardado

**Alcance:** solo documentación. No se tocó código, registro, preferencias reales,
release/instalador ni `docs/capturas/README.md`.

## Archivos y secciones

- `docs/plan.md`
  - Estado verificado: fila de `cargo test --features ocr` retirada; `cargo check`
    queda solo en la configuración base; la cifra 789 se conserva marcada
    «pendiente de la verificación final del hub».
  - Secciones `OCR-02` y `OCR copiable (OCR-UI)` retiradas.
  - Pendientes manuales: tema claro del editor y pegado de OCR retirados; lista
    renumerada. Mediciones de tamaño sin el editor.
  - Tabla REV: filas de editor, OCR y plantilla de nombre retiradas; fila del panel
    sin OCR. Tamaños vigentes sin el editor.
  - Estado de ejecución: filas Fase 3 (sin editor/OCR), Fase 4 (sin autoguardado)
    y Fase 5 (sin plantilla); actualización de Fase 5 sin plantilla.
  - Rediseño del panel: acción `editar`, tema propagado al editor, cifra 424/424
    con OCR y límite del tema del editor retirados.
  - Auditoría de rendimiento: PNG del editor, operaciones de editor y cancelación
    de OCR retirados.
  - Fase 3: sin editor ni OCR (queda fijar/combinar). Fase 4: sin autosave ni
    plantillas.
- `docs/pruebas.md`
  - Evidencia: suite sin la cifra 841/4 con OCR; cifra base marcada pendiente.
  - Bloque «Puesto al día»: sin OCR, editor ni plantilla editable.
  - Bloqueos B-4 (tema del editor) y B-5 (OCR) retirados.
  - Índice y secciones `M-04` (tema claro del editor) y `M-05` (OCR) retirados.
  - M-03: mención a la plantilla de autoguardado retirada; el nombre sugerido de
    `Ctrl+S` queda «pendiente de la verificación final del hub».
- `docs/swarm-status.md`
  - Decisión 11: tamaños sin el editor.
  - Propiedad de archivos: `ocr.rs`/`ocr_worker.rs`, `editor.rs`, «OCR cancelable»
    y «plantilla editable» retirados.
  - Registro de tareas: OCR-02, OCR-UI, OCR-CANCEL-01 y ED-STATUS-01 retirados;
    descripciones de DOCS-03, REV, PANEL-I18N-01 y SET-TEMPLATE-01 sin OCR,
    editor ni plantilla; ED-01 fuera de tareas anteriores.
  - Verificación vigente: sin `--features ocr`; 789 marcada pendiente.
  - Pendientes: OCR copiable y tema claro del editor retirados; mediciones sin el
    editor; lista renumerada.
- `README.md`: no contenía referencias a editor, OCR ni autoguardado; **no se
  modificó**.

## Verificación

- `rg` final sin coincidencias de `ocr`, `autoguard\w*`, `plantilla`,
  `--features`, `ED-0*`, `M-04`, `M-05`, `B-4`, `B-5`, `952` ni `692` en los
  cuatro documentos.
- Las menciones restantes de «editor» en `docs/pruebas.md` son editores externos
  (Paint, Discord, navegador, Bloc de notas), no el editor de Capturador.
- Cifras de suite y tamaños no modificados por iniciativa propia: donde dependen
  de las retiradas llevan «pendiente de la verificación final del hub».

**Resumen:** retiradas documentales completas de editor, OCR y autoguardado;
cifras conservadas y marcadas como pendientes de verificación; README sin cambios.
