# ED-STATUS-01 · Estado del editor dentro de la ventana, alto y liberación

Fecha: 2026-12-09. Alcance: `src/editor.rs` y `src/editor_runtime.rs` (único
escritor). No se editó ningún otro archivo de código.

## Cambios

1. **Barra de estado dentro de la ventana (REV-06, importante)**
   - `src/editor.rs:1318`: la fila central pasa de `.h_full()` a `.grow(1.0)`.
     Con `h_full` la fila medía el 100 % del cliente y empujaba el estado por
     debajo del borde.
   - `src/editor.rs:1523`: prueba
     `editor_layout_fits_the_client_at_default_and_minimum_sizes`. Renderiza la
     vista a `EDITOR_SIZE` (952×622) y a `EDITOR_MIN_SIZE` (692×492) y:
     - afirma que **todos** los elementos de `runtime.elements()` quedan dentro
       del cliente (±0,01 pt) — falla si el estado vuelve a salirse;
     - el estado termina pegado al borde inferior (±0,5 pt);
     - el lateral termina exactamente 9 pt (el `gap`) antes del estado, es
       decir, la fila central llena el alto restante sin aire muerto;
     - el lienzo conserva más de 100×100 pt visibles.

2. **Alto tras quitar el halo (952×622 / mínimo 692×492)**
   - Medido en árbol headless con el binario actual (sin cambios de tamaño):
     - 952×622: `editor-status` [0, 605.75, 952, 16.25] → final 622.0;
       fila [0, 231.75, 952, 365], lateral hasta 596.75, lienzo 640×340.75.
     - 692×492: `editor-status` [0, 475.75, 692, 16.25] → final 492.0;
       fila [0, 231.75, 692, 235], lateral [392, 231.75, 300, 235],
       lienzo 380×210.75.
   - El contenido cabe exacto en ambos tamaños, sin sobrar altura por debajo del
     estado ni quedar hueco entre la fila central y él. No hizo falta cambiar
     `EDITOR_SIZE` ni `EDITOR_MIN_SIZE`.

3. **Liberación de documento y píxeles de previsualización**
   - `src/editor.rs:431`: `Editor::release_document()` olvida el documento,
     el gesto en curso y el RGBA de previsualización (`pixels.set(0,0,vec![])`),
     dejando el editor como recién arrancado.
   - `src/editor_runtime.rs:132`: `app()` engancha
     `.on_close(|editor, _| editor.release_document())`. Con `keep_running`
     (ui.rs:3312) cerrar la ventana solo la oculta; sin el hook el PNG original,
     las operaciones y el RGBA renderizado quedaban residentes.
   - `src/editor.rs:1625`: prueba que tras liberar no quedan documento, gesto,
     operaciones ni RGBA, y que se puede cargar otro PNG después.

## Contrato para UI-01 (`src/ui.rs`, no editado)

- `ui.rs:3312` debe seguir creando el editor con `editor_runtime::app()` (o
  `app_with`), que es quien instala el `on_close`. Si algún día construye la
  `App` desde `editor::spec()`, debe añadir
  `.on_close(|editor, _| editor.release_document())`.
- Sustituir las opciones de ventana (`ui.rs:3481-3490`) no afecta al hook.
- Reabrir es seguro: `open_editor_path` carga el documento antes de
  `editor.open()` (`ui.rs:713-732` y `775-796`), así que el estado liberado se
  repuebla; sin documento nuevo el editor muestra el lienzo vacío y el mensaje
  «Documento liberado al cerrar el editor.».

## Pruebas

- `cargo test --locked editor`: **29 passed, 0 failed** (incluye las 2 nuevas).
- `cargo test --locked`: **735 passed, 0 failed, 3 ignored** (cargo exit 0).
- Árbol headless: `capturador.exe --tree ... --size 952x622` y `--size 692x492`
  con `CAPTURADOR_SHOT=editor`; ningún elemento fuera del cliente.

## Pendiente / riesgos

- `editor-operations` sigue sin scroll ni altura máxima (sospecha de REV-06,
  fuera de alcance): con muchas operaciones el lateral puede desbordar.
- REV-06 punto 2 (`no_activate` + `tool_window` en `windows_options`) no se
  tocó en esta tarea.
- La validación visual en el escritorio del usuario sigue pendiente.
