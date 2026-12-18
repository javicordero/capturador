# DOCS-FINAL-01 · Documentación honesta y al día

Fecha: 2026-12-09. Único escritor de `docs/plan.md`, `docs/swarm-status.md`,
`docs/pruebas.md` y `README.md` en esta tarea. No se editó código ni
`docs/capturas/**`. Sin release, instalador, registro de Windows ni preferencias
reales. No se compiló ni se ejecutó la suite: las cifras vienen verificadas del
hub con el árbol quieto.

## Resumen (≤12 líneas)

- Apliqué las cifras reales de la suite: **789/0/3** y **841/0/4** con OCR.
- Tamaños vigentes: panel **628×198/248** (+43 con banda → **241/291**), HUD
  **334×68**, galería **560×266**, aviso **364**, editor **952×622** (mín. 692×492).
- Corregí las afirmaciones falsas de REV-13 en el README: la X oculta (no
  termina), el panel **sí** consulta Impr Pant, «Abrir Configuración de teclado»
  es de la vista legacy y el instalador existe como script.
- Sustituí referencias de línea obsoletas por función/clave y cifras viejas.
- Añadí la ronda de correcciones REV y la separación registro/entrega de atajos.
- Marqué como pendiente manual solo lo no validado (Impr Pant física, bandeja
  tras Explorer, pegado real entre apps, DPI mixto/175 %, tema claro del editor,
  desplegable real, HUD/pin, instalador, mediciones en vivo).
- Las capturas de `docs/capturas/` no se tocaron: son de un build anterior y
  quedan pendientes de regenerar por su worker.

## Archivos y secciones tocadas

### `README.md`

- Párrafo de uso: la X (o Escape) **oculta en la bandeja**; solo «Salir» termina
  el proceso. Se corrigió también el «cierra Capturador» de la guía de Impr Pant
  y del portapapeles para que signifique salir de verdad.
- Tabla de atajos: `Ctrl+S` es local y **nunca global**.
- Guía de Impr Pant: banda del panel con **Arreglar Impr Pant**/**Por qué**;
  Ajustes → General con **Usar**/**Revertir**/**Ctrl+Alt+X**; el botón «Abrir
  Configuración de teclado» se atribuye a la vista legacy.
- Se eliminó «el panel no modifica ni lee el interruptor»: ahora dice que lo
  consulta para informar y solo lo escribe con confirmación, sin tocar la
  política de equipo.
- Se sustituyó «no hay instalador aún» por el script `packaging/capturador.iss`
  enlazado a `docs/instalador.md`, con el `.exe` no compilado ni probado.

### `docs/plan.md`

- «Estado verificado»: suite 789/841; release existente desfasada e instalador
  no compilado (REV-13 H-7), sin marcar nada como terminado.
- Panel: `PANEL_SIZE` 628×198 y expandido 628×248; banda +43 → 241/291.
- SIZE-01: la medición de 1155×478 px (660×273,14 pt) queda como **histórica**;
  con los tamaños actuales no se repitió: **sin medir**. HUD 334×68; pin
  440×310 citado por `pin_runtime::PIN_SIZE`, sin número de línea.
- OCR copiable: texto visible en área de solo lectura (PANEL-I18N-01) y
  cancelación/timeout (OCR-CANCEL-01); entrega real al portapapeles, manual.
- Capturas: reales y headless marcadas como de builds anteriores, pendientes de
  regenerar; no se presentan como actuales.
- Nueva sección **«Ronda de correcciones REV (2026-12-09)»** con las 15 áreas
  arregladas, su informe y su estado real (código/prueba frente a manual).
- Pendientes manuales: lista actualizada, con un punto nuevo de mediciones en
  vivo. La sección W2 se marca como histórica y se quitó el «vigente» de 648.

### `docs/pruebas.md`

- Suite vigente 789/841 en la cabecera y en el bloque «Puesto al día»
  (DOCS-FINAL-01), con los cambios que afectan a los pasos.
- Referencias obsoletas sustituidas: `ui.rs:1542` → `show_panel()`,
  `ui.rs:384` → `open_settings()`, `settings_texts.rs:255` → la fila de Impr
  Pant, `ui.rs:1042` → `set_color_scheme`.
- Panel de M-01: 628×241 (628×198 sin banda).
- Atajos: se retiró el «4/4 atajos» esperado; ahora se espera la cabecera
  cualificada que separa registro de entrega (HK-ATOMIC-01). M-06 ya no supone
  «Sin consultar» para Impr Pant: debe coincidir con el `reg query`.
- B-5: dado por resuelto en UI (texto visible y seleccionable); solo el pegado
  real sigue siendo manual.
- «Abrir Configuración de teclado» se etiqueta como vista legacy.

### `docs/swarm-status.md`

- Estado del tablero, decisiones 8-11 (Ctrl+S reservado, PNG, retención con
  guarda, tamaños) y propietarios de `README.md`/docs.
- Registro de tareas: REV-01…REV-14, UI-FIX-01, SET-TEMPLATE-01,
  HIST-RETENTION-01, SAVE-SUFFIX-01, CAP-PNG-01, HK-ATOMIC-01, HK-02,
  OCR-CANCEL-01, ED-STATUS-01, GAL-FIT-01, PANEL-I18N-01, THEME-CONTRAST-01 y
  DOCS-FINAL-01.
- Verificación vigente: 789/841; se retiró la medición vieja como cifra actual
  (queda histórica y «sin medir» la nueva). Pendientes manuales con el punto de
  mediciones en vivo.

## Cifras aplicadas

| Dato | Valor |
|---|---|
| `cargo test --locked` | 789 passed, 0 failed, 3 ignored |
| `--features ocr` | 841 passed, 0 failed, 4 ignored |
| Panel / expandido | 628×198 / 628×248 |
| Banda Impr Pant | +43 → 241 / 291 |
| HUD | 334×68 |
| Galería | 560×266 |
| Aviso | 364 de ancho |
| Editor / mínimo | 952×622 / 692×492 |

## Pendiente manual (no marcado como hecho)

1. Impr Pant física frente a Recortes de extremo a extremo.
2. Bandeja, incluida la supervivencia tras reiniciar Explorer.
3. Pegado real entre aplicaciones (PNG, texto OCR con acentos/emoji).
4. DPI mixto, multi-monitor, coordenadas negativas y 175 %: recuadro y tamaños.
5. Tema claro del editor de punta a punta y contraste medido sobre PNG real.
6. Desplegable real: ratón, teclado, clic fuera y apertura hacia arriba.
7. HUD y pin reales; su tamaño con `fit_client_size` no se ha verificado en vivo.
8. Instalador: ISCC, instalar/desinstalar, UAC/AppMutex y firma.
9. Mediciones en vivo de panel, HUD, galería, aviso y editor.

## Restos conocidos (no manuales, sin marcar como cerrados)

- `hotkeys::unique_png_path` numera desde `(2)` y no tiene consumidor en
  producción; la ruta real usa `batch::collision_name` (` (1)`).
- La retención tiene guarda conservadora (no borra con fijadas o lote), pero
  faltan leases por id (`Pin/Batch`) para levantarla con seguridad.
- `src/view.rs` es legacy; el panel vivo es `panel_view::view`.
- `target\release\capturador.exe` existe pero es anterior a esta ronda.
- `docs/capturas/**` sigue con tamaños viejos: fuera de esta tarea, pendiente de
  su worker.

## Verificación y límites

- Leí el árbol y contrasté las constantes con `src/ui.rs`, `src/gallery.rs`,
  `src/editor.rs`, `src/editor_runtime.rs`, `src/toast.rs` y `src/panel_view.rs`;
  también comprobé con búsquedas que los arreglos citados están integrados
  (`encode_capture_png` en `batch.rs`, retención en `ui.rs`, host de hilo,
  `settings_windows_options`, `bottom_right_position`).
- **No ejecuté la suite ni compilé** en esta tarea: no hay evidencia propia de
  compilación; las cifras 789/841 las verificó el hub.
- Workers activos: ninguno al cerrar. El hub consolidó; este cierre documental
  no era delegable a otro archivo porque los cuatro documentos tienen un único
  escritor (yo).
