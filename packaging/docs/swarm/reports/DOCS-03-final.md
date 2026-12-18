# DOCS-03 — Ajustes de estado tras OCR-UI, COPY-01 y COPY-02

Worker: DOCS-03 · 2026-12-08 · Escritos: `docs/plan.md`, `docs/pruebas.md`,
`docs/swarm-status.md` y este informe. Nada de código, capturas ni informes ajenos.

## Qué cambió

| Documento | Cambio |
|---|---|
| `plan.md` | Cifras 607/3 → **616/3** y 644/4 → **653/4** (tabla y puntero de la sección histórica). Nueva subsección «OCR copiable (OCR-UI)»: `panel-copy-ocr`, `publish_text` solo `CF_UNICODETEXT`, `ocr_text` se olvida, 9 pruebas, entrega real pendiente. Bullet en Ajustes con COPY-01/02. Nuevo pendiente 8 (copiar/pegar OCR). |
| `swarm-status.md` | Filas OCR-UI, COPY-01, COPY-02 (+ DOCS-03) con su informe; verificación vigente a 616/3 y 653/4; nuevo pendiente 5 (OCR copiable) y renumeración 6–10. Workers activos: ninguno. |
| `pruebas.md` | «Evidencia en este entorno» y nota fechada a 616/3 y 653/4, con OCR copiable entre los cambios. Bullet de `detail_es` actualizado (COPY-01/02 lo rectifican). Fila B-5: botón de copiar existe, `ocr_text` sigue sin pintarse, portapapeles real sin probar. M-05: estado reescrito y pasos 2 (copiar → pegar en Notepad con acentos/emoji) y 3 (desaparición del botón al capturar sin OCR y al vaciar el lote); resto renumerado. |

## Comprobado

- Existen `reports/OCR-UI-copy.md`, `reports/COPY-01-printscreen-copy.md` y
  `reports/COPY-02-state-copy.md`.
- Sin rastro de 607/644 en los tres documentos; 616/653 coherentes.
- UTF-8 limpio (ni `Ã`/`â€` ni `U+FFFD`) y enlaces de informes existentes.
- M-05 no se marca como validada: sigue siendo la guía de lo que falta.

## Sin evidencia (no se afirma)

- Entrega real al portapapeles y pegado con acentos/emoji: no probada.
- Que el botón aparezca/desaparezca en la app real: solo código y pruebas de
  vista headless.
- Siguen abiertos: Impr Pant E2E, X del panel, Ctrl+S/Ctrl+Mayús+S,
  recuadro+DPI (R-01b), bandeja, tema claro del editor, instalador y F1-01.
