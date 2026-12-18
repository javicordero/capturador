# QUERY-01 - Hover/cursor/foco en filas informativas de Ajustes

## 1. Causa exacta (evidencia)
- La vista viva es `src/settings_view.rs::view` (`:2257`): `settings::spec()` monta `crate::settings_view::view` en `src/settings.rs:2150-2168`; `src/ui.rs:2788` usa ese `spec()`. `settings.rs::view` (`:2082`) no se llama en produccion (solo el test `:4296`).
- En el arbol actual `row_element` (`:2533`) calcula `interactive = spec.enabled && !matches!(spec.control, Control::Static)` (`:2545`). Solo dentro de ese `if` aplica `hover_fill` (`:2580`) y `role/label/focusable/focus_ring/on_press/on_key` (`:2586-2604`). Por tanto una fila `Static` **no** recibe hover, mano, anillo, clic ni Tab.
- Cursor: `cx.press_cursor(Cursor::Pointer)` (`:2265`) solo pinta mano sobre un nodo con `on_press`/`on_double_press` habilitado (`rune` `runtime/input/pointer/cursor.rs:322-331`). Recorre ancestros, pero `card_element`/`content`/scroll no tienen `on_press`, asi que las filas `Static` quedan con cursor normal. El checkout de `rune` no es legible por permisos de directorio; las citas se verificaron en el crudo de GitHub al mismo rev a32440d3.
- Foco: `focus_ring` (`:2266`) es solo estilo por defecto; el anillo lo pinta el elemento enfocado. Las filas `Static` no son `focusable(true)`. `cx.tab_into_view()` (`:2267`) solo ajusta el punto de entrada del Tab, no anade paradas (`rune` `runtime/cx.rs:473-477`).
- **Unica ruta que si puede pintar una fila estatica**: `focused` se calcula sin mirar `interactive` (`:2558`) y aplica `focused_fill` (`:2577-2578`). Pero `view()` crea `SettingsViewState::new` con `focused_row: None` (`:2260`, `:784-789`) y nadie lo asigna en produccion (solo `focus_*` `:866-898` y tests `:4025`, `:4156`). Es un defecto latente de `render_model`/capturas, no reproducible por la ruta viva.
- Hover real que si existe en `Static`: `.help(...)` en la fila (`:2582-2584`) y en el valor estatico (`control_element`, `:2795`). `help` es un tooltip tras el retardo; no toma entrada (`rune` `el/help.rs:282-289`). No cambia fondo ni cursor.
- Corroboracion visual (solo reposo): la captura real vigente docs/capturas/real/ajustes-toggles-on.png (binario de 01:10:55 local usado por CAP-03) muestra las tres filas citadas sin fondo resaltado; el PNG no prueba interaccion ni hover.

**Conclusion**: con este arbol, "Estado del inicio/atajos/alcance" no deberian verse resaltados. Si el sintoma persiste en una captura viva, la hipotesis mas fuerte es binario/artefacto anterior al montaje de `settings_view`, o confusion con el tooltip; no hay camino vivo que aplique hover/foco. Queda un hueco estructural: `interactive` deriva del `Control`, no de que exista accion real (`RowAction::None` con control no-Static se veria interactivo pero `activate` devuelve `None`, `:1957-1995`).

## 2. Inventario estructural (no literal)
| Clase | `interactive` en `row_element` | `activate` exige | Incoherencia |
|---|---|---|---|
| `Control::Static` | siempre `false` | `None` | ninguna viva; si puede recibir `focused_fill` si el estado lo enfoca |
| `Control::Toggle` | `enabled && !Static` | `RowAction::Toggle`/`Dispatch` | con `action: None` se pinta interactiva y no hace nada |
| `Control::Choice` | `enabled && !Static` | items no vacios | items vacios: interactiva pero `activate` = `None` |
| `Control::Chevron` | `enabled && !Static` | `Dispatch`/`Select` | con `None`, foco/hover sin efecto |
| `Control::Button{enabled}` | `spec.enabled` (= el del builder) | `Dispatch` | deshabilitado: bien (sin hover/foco); si se construye a mano desacoplado, no |
| `Control::Hotkey` | `enabled && !Static` | `BeginHotkey` | con `None`, foco/hover sin efecto |
| Pie (`footer_rows`, `:1891`) | `Button` con `enabled:true`, interactiva | `Dispatch(Close)` | correcta |

Ejemplos ilustrativos (no tocar): `Static` = `inicio-estado` (`:1334-1346`, se retira), `atajos-estado` (`:1361-1373`), `alcance` (`:1374-1381`), `registro`, `plantilla`, `vista-previa`, `limpieza`, `servicio`, `problemas`, `red/ocr/permisos`; `Toggle` = `inicio-sesion`, `auto-ocultar`, `autoguardado`; `Choice` = `idioma`, `tema`, retencion; `Chevron` = `historial`; `Hotkey` = los `HotkeyField::ALL`; `Button` = `restablecer`, `elegir-destino`, `actualizar`, etc. Seccion "Impr Pant" (`:1511-1585`): `Static` (`impr-pant`, `impr-pant-estado`) + `Button{enabled: status...}` + `Static` opcional `impr-pant-aviso`; solo los botones habilitados son interactivos; los deshabilitados ya no reciben hover/foco. La reduccion futura a una fila no cambia el criterio.
- `enabled=false` (botones por `busy`/estado) correctamente queda sin hover, foco ni `on_press`; conserva tooltip si lo tiene.

## 3. Vista legacy `settings.rs`
- `settings.rs::view` (`:2082`) es codigo muerto: `spec()` (`:2150`) monta `crate::settings_view::view` (`:2168`); el unico otro uso es el test (`:4296`). No la referencian `ui.rs` ni `main.rs` (via `settings::spec()`).
- Su patron si explica el sintoma: hover incondicional en `:2451-2455` y `cx.press_cursor` en `:2090`. Si un binario antiguo aun montara `settings.rs::view`, las filas informativas tendrian hover. No se toca.

## 4. Otras vistas
- No comparten helper: `row_element` es privado de `settings_view.rs` (`:2533`). Cada modulo tiene sus builders; son widgets distintos.
- `panel_view.rs:135-160`: boton local con `hover_fill` (`:158`), `focusable(true)` (`:159`) y `on_press` (`:160`); `:401-415` es un boton accionable; `:67` da hover a un boton deshabilitado (efecto visual, no fila informativa).
- `editor.rs:892-902`: boton local con `focusable(enabled)` (`:892`) y `hover_fill` (`:899`); deshabilitado no entra en foco.
- `view.rs:510-518`: boton "detener" con hover/foco/on_press. `gallery.rs:698-710`: boton; `:781-793`: tarjeta con `role("button")`+`focusable(true)`+`on_press` (abre un elemento: accionable).
- `history.rs`: sin `role("button")`, `hover_fill`, `on_press` ni `focusable` (grep vacio); no hay caso informativo que documentar. Solo se documentan; quedan fuera del alcance de Ajustes.

## 5. Tabulacion
- Parada de Tab = `focusable(true)` (y `tab_always`/roles bajo `web_focus`), no `.key` ni `.help` (`rune` `el/focus.rs:19,264-267,304,337`). `cx.tab_into_view()` (`:2267`) solo ajusta el punto de entrada (`rune` `runtime/cx.rs:473-477`).
- `tx.focus(key, true)` enfoca el primer elemento visible focusable con esa clave (`rune` `el/tx/focus.rs:44-48`). `row_key_event` mueve con `prev/next` sobre todo `flat` (`settings_view.rs:2550-2556`, `:2678-2692`), incluidas filas `Static`. `Tx::focus` documenta que no hace nada si ningun elemento visible y focusable tiene esa clave (`rune` `el/tx/focus.rs:43-47`), asi que el foco se queda donde estaba; el handler consume la tecla y Arriba/Abajo dejan de avanzar al llegar a una fila estatica. Arreglo: `prev`/`next` deben ser la fila interactiva mas cercana, no `flat[index +/- 1]` (`:2550-2556`).

## 6. Propuesta minima por archivo/funcion (sin aplicarla)

**a) Predicado unico (`src/settings_view.rs`).** Nuevo `impl Row { pub fn is_interactive(&self) -> bool }` que combine `self.enabled`, la clase de `Control` y la presencia de accion declarada: `Static` siempre `false`; `Toggle/Chevron/Button/Hotkey` exigen `action != RowAction::None` (y `Button{enabled}` coherente); `Choice` exige items no vacios (caso propio) y accion `OpenChoice` resultante. Usarlo en `row_element` (`:2545`) para hover/rol/foco/on_press/on_key, en `activate` (`:1957`) y en `step` (`:2002`), y calcular `prev`/`next` como la fila interactiva mas cercana (saltando `Static`) en `row_key_event` (`:2550-2556`), para que pintado y comportamiento no divergan.

**b) Constructores (`src/settings_view.rs`, `Row` ~`:351` y builders `:374-435`).** Anadir `Row::info(...)` (solo lectura: `Static` + `RowAction::None`) y `Row::actionable(...)` con `debug_assert` de coherencia. Los builders actuales (`static_`, `toggle`, `choice`, `chevron`, `button`, `hotkey`) pasan por ellos. Mantener los campos `pub` por compatibilidad con tests de `settings.rs`; la coherencia se garantiza con constructor y test, sin romper la API publica.

**c) Foco (`src/settings_view.rs:2577-2578`).** Condicionar `focused_fill` a `interactive` (`if focused && interactive`), o eliminar/aislar `focused_row` si sigue sin uso en produccion (hoy solo lo usan tests/capturas).

**d) Cursor (`src/settings_view.rs:2265`).** Mover `press_cursor` del `Cx` global a la fila interactiva si `El` expone cursor por elemento; si no, documentar que la mano ya queda limitada por `on_press` en `rune` (`runtime/input/pointer/cursor.rs:322-331`).

**e) Pruebas (`src/settings_view.rs`, modulo tests).** Con `Runtime`/`ElementInfo` (helper `element` `:3624-3629`; campos en `rune` `el/element_info.rs:12-13,21,44,58`):
- (i) para toda fila de toda seccion e idioma, `row.is_interactive() == SettingsView::activate(&model, i).is_some()`;
- (ii) en el arbol pintado, una fila informativa no tiene `role` de boton/switch, `focusable == false` y no es parada de Tab; una accionable si. El campo `hover` de `ElementInfo` no se verifico y no se usa como asercion;
- (iii) coherencia: falla si una fila nueva declara `Control` accionable sin `RowAction` (o `Choice` vacio) y si una `Static` tiene accion;
- (iv) un `Control` nuevo debe romper un `match` exhaustivo que lo obligue a clasificarse (o un test de tabla por clase).

**f) Limite de prueba.** No verificado: no se comprobo que `Runtime` permita simular puntero/hover en este arbol. Si no lo permite, la prueba de hover se limita al estado inicial y al predicado; el hover real con puntero queda para captura manual.

## 7. Riesgos y limites
- No se compilo ni ejecuto nada: `cargo` no esta en PATH para este worker; no se hicieron capturas. Las pruebas son propuestas.
- Los campos `pub` de `Row` permiten incoherencia desde fuera; el predicado y el test la detectan, no la impiden en compilacion.
- Los PNG deterministas usan `focused_row` (`:4156`); condicionar `focused_fill` puede cambiarlos, no la UI viva.
- Exigir accion podria desactivar filas con accion resuelta fuera del modelo; auditar los cinco builders. El sintoma reportado (hover con puntero) no se ha reproducido con el arbol ni con capturas; la confirmacion definitiva requiere una captura real con el puntero encima, que no se ha hecho.

## 8. Que queda para el encargo de implementacion
- Dueno unico de `src/settings_view.rs`: la cadena principal (no este worker).
- Capturas reales oscuro/claro con puntero sobre una fila informativa y una accionable; actualizar `docs/capturas/README.md`. No las hace este worker.
