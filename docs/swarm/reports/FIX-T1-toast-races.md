# FIX-T1 · Carreras del aviso (FULL-13-01/02/03)

Fecha: 2026-12-09. Alcance: `src/toast.rs` (ÚNICO escritor). No se tocó ningún
otro archivo de código, ni el registro, ni preferencias reales; sin release ni
instalador. Comandos permitidos y ejecutados: `cargo check --locked --tests` y
`cargo test --locked toast`.

## Resumen

| Hallazgo | Severidad | Estado |
|---|---|---|
| FULL-13-01 · El reloj del `poll` se come el tiempo ocioso | Alta (sospecha) | Corregido y probado (dos patas) |
| FULL-13-02 · La raíz es zona de arrastre y nada re-ancla | Media (comprobado) | Corregido: arrastre retirado; decisión documentada |
| FULL-13-03 · El desvanecido no se declara como cambio | Media (sospecha) | Corregido y probado |

Al empezar la tarea el archivo ya contenía las tres correcciones y dos de sus
pruebas; esta pasada las ha verificado una a una y ha añadido la prueba que
faltaba para la segunda pata de FULL-13-01 (descartar sin poll intermedio).

## FULL-13-01 · Reloj ocioso

**Causa.** `last_poll_ms` solo se movía dentro de `poll`; con la pila vacía no se
programa `wake_after`, así que el siguiente `poll` aplicaba todo el ocio de golpe
a `now_ms` y el plazo de una tarjeta recién empujada (calculado con el `now_ms`
viejo) quedaba vencido.

**Arreglo (repone la base, no acota el delta).**
- `reset_clock_if_idle` (`src/toast.rs:530-538`): si no hay plazo ni
  desvanecido pendientes, `last_poll_ms = None`. Se llama al entrar en `push`
  (`:564`) y `push_message` (`:604`).
- `poll` ya ponía `last_poll_ms = None` al vaciar la pila (`:1213-1219`) y al no
  quedar alarma (`:1233-1237`).
- Con la base a `None`, el primer poll tras el ocio vale `delta = 0` y `now_ms`
  no salta; el aviso nuevo conserva sus `AUTO_DISMISS_MS` (5 500 ms).

**Pruebas.**
- `a_push_after_a_long_idle_gap_keeps_its_full_deadline` (`:1878`): 10 minutos
  de ocio con la pila vacía; el aviso nuevo sigue vivo con plazo completo y el
  poll siguiente vuelve a avanzar el reloj (5 000 ms restantes tras 500 ms).
- `a_push_after_dismissing_the_last_card_does_not_inherit_the_old_clock`
  (`:1916`, añadida): descarta la última tarjeta sin poll intermedio (la base aún
  es 1 s), empuja otra y hace poll a los 601 s. Comprueba `now_ms() == 0`, que la
  tarjeta sigue y que el plazo es 5 500 ms.
- Comprobación de regresión: con la llamada a `reset_clock_if_idle` retirada de
  `push`, esa prueba falla (`now_ms` = 600 000 en vez de 0); restaurada, pasa.
  Es la pata que la prueba anterior no ejercitaba (tras el poll vacío la base ya
  era `None`).

## FULL-13-02 · Arrastre

**Decisión: arrastrar no es requisito.** La raíz de la vista ya no lleva
`.window_drag()` (`src/toast.rs:1464-1471`, con el comentario de la decisión).
Evidencia:
- El aviso es pasivo: no dibuja botones ni controles (probado en
  `one_three_and_many_cards_render_only_the_preview_without_controls`), así que
  ningún control necesita el asa.
- El módulo promete anclaje abajo-derecha creciendo hacia arriba
  (`src/toast.rs:3-7, 57-63`); `place` se aplica en `show` (`:887-905`),
  cambio de tamaño (`:967-983`) y cambio de DPI (`:933-945`). Un arrastre
  dejaría el aviso donde se suelte, incluso fuera de pantalla, sin ningún
  re-anclaje.
- Ningún otro módulo espera arrastrar el aviso (grep de `window_drag`: solo
  panel, pin, galería y el diagnóstico del panel).

No se añade prueba headless: `ElementInfo` de Rune no expone el asa de arrastre
y el gesto real necesita HWND. La decisión queda documentada en el código.

## FULL-13-03 · Booleano del desvanecido

**Causa.** `tick` solo declaraba cambio al empezar el desvanecido o retirar la
tarjeta; mientras la opacidad bajaba devolvía `false`, y `wake_after` no obliga a
repintar.

**Arreglo.** `changed |= advanced && self.has_fading()` (`src/toast.rs:698-702`):
cada paso de reloj con una tarjeta desvaneciéndose declara cambio para que Rune
repinte la opacidad intermedia. Con el puntero encima (`advanced == false`) no
se declara cambio porque la opacidad no cambia (el hover congela el reloj).

**Pruebas.**
- `every_fade_frame_reports_a_change` (`:1936`): un poll a 6,5 s devuelve `true`
  al empezar el desvanecido y el poll 16 ms después también, con opacidad
  `1 - 16/220` ≈ 0,9273.
- La prueba de tiempos existente
  `a_lone_capture_fades_at_5500_and_is_gone_at_5720` (`:1846`) conserva todas sus
  cotas (a 5 499 no empieza; a 5 500 empieza; a 5 719 sigue; a 5 720 se retira) y
  ahora espera `true` en los pasos intermedios del desvanecido, que es
  exactamente el contrato corregido.

## Comportamiento conservado

Vidrio translúcido (alfa < 1, nunca blanco opaco), hueco de 8 pt sin fondo común,
tope de 4 tarjetas con expulsión de la más antigua, tarjetas de texto exclusivas y
efímeras, y las pruebas ya existentes de pila, geometría, DPI, miniaturas,
sesión, ventana y vista headless: todas siguen verdes.

## Verificación (cifras reales)

```
cargo check --locked --tests   -> exit 0; 37 warnings; 0 errores
cargo test --locked toast     -> exit 0
test result: ok. 49 passed; 0 failed; 0 ignored; 0 measured; 762 filtered out
```

Las 49 son 46 de `toast::tests` y 3 de `ui::tests` con "toast" en el nombre
(integración del aviso con la captura).

## Límites

Sin ventana real (`WindowHandle`) no se prueba el gesto de arrastre ni el
repintado físico del desvanecido: lo cubierto es la decisión pura del reloj y el
booleano que Rune consume. La semántica de "poll devuelve false no redibuja" es
la documentada por el propio contrato del módulo; devolver `true` es correcto en
ambos casos. No se ejecutó la suite completa (la hará el hub) ni la app.
