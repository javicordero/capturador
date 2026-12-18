# TOAST-STACK-01 — Aviso: sin pila fuera de sesión, hueco real y tarjeta de vidrio

Fecha: 2026-12-09. Único escritor de `src/toast.rs` y `src/ui.rs` en este lote
(solo se añade este informe). Sin registro real, preferencias reales, release ni
instalador.

## 1. Fuera de sesión no se apila (`src/toast.rs`)

- `ToastStack::push` decide con `self.session || session`: si la pila ya está en
  sesión o la captura entrante es de sesión, apila al final (tope
  `MAX_VISIBLE = 4`, cae la más antigua). Si no, vacía la pila y deja solo la
  nueva, con `deadline = now + AUTO_DISMISS_MS`: una ráfaga de capturas sueltas
  deja 1 tarjeta con la última y su plazo de 5,5 s reiniciado.
- `set_session` conserva su contrato: al entrar en sesión fija las visibles
  (cancela plazos y desvanecidos); al salir no arma plazos nuevos.
- Escenas headless `tres`/`claro-tres` y demo `CAPTURADOR_DEMO_TOAST > 1`
  siembran en sesión, que es el único modo en que el producto apila; `uno` y
  `claro` siguen siendo capturas sueltas.

## 2. Hueco entre tarjetas apiladas

- El modelo ya separaba con `CARD_GAP_PT = 8` (`card_rect`,
  `window_height_pt`, presupuesto de alto y `.gap` de la vista) y se conserva;
  ahora hay una prueba que lo fija y fallaría con hueco 0:
  `stacked_cards_keep_a_visible_gap_and_the_total_height_includes_it`.
- Usa 4 tarjetas con aspectos distintos (altos variables 102/232/232/232 pt, no
  un alto uniforme) y comprueba: alto total = suma de tarjetas + 3×8; hueco por
  par = 8 en el modelo; en el layout real, hueco dibujado > 0 e igual a 8, la
  primera tarjeta en y = 0 y la última pegada al borde inferior (si el alto no
  contara los huecos, la de arriba se saldría).

## 3. Tarjeta de vidrio, no caja blanca (`src/toast.rs`)

- `glass_fill(paleta)`: velo translúcido (alfa 235/255) de
  `mix(surface, text, 0.03)` en oscuro y `0.18` en claro. Resultado aproximado:
  claro `#E5E5E1` (gris cálido, no blanco) y oscuro `#35353A`.
- La tarjeta y la miniatura comparten ese vidrio (sin costura si la imagen deja un
  píxel por redondeo). Tarjeta: radio grande, vidrio y sombra suave; miniatura:
  vidrio, clip redondeado y contorno fino. Se elimina el blanco opaco alrededor
  de la captura; el contenido de la propia imagen no se toca.
- Nuevas/adaptadas en `toast.rs`: `loose_captures_replace_the_previous_card_and_restart_the_deadline`,
  `session_captures_stack_up_to_max_visible`,
  `push_stacks_when_the_stack_or_the_capture_is_in_session`,
  `stacked_cards_keep_a_visible_gap_and_the_total_height_includes_it`,
  `the_card_never_paints_an_opaque_white_ring_around_the_thumbnail` (sustituye a
  la de «sin caja», que ya no describe el diseño pedido), más
  `one_capture_is_one_card_and_n_captures_stack_top_to_bottom`,
  `show_intent_survives_n_fast_pushes_and_a_close` y
  `switching_dark_and_light_changes_the_surface` adaptadas a la regla nueva.
- `ui.rs`: `seed_demo_toast` siembra pila de sesión cuando hay varias;
  adaptadas `a_capture_leaves_one_toast_card_and_n_captures_a_stack` (suelta →
  1 tarjeta con plazo 5500; sesión → 4) y
  `a_push_right_after_the_window_request_is_not_lost` (la segunda sustituye y
  la intención de mostrar sigue intacta).

## Verificación única del lote

- `cargo check --locked --tests`: **OK** (exit 0; 40 warnings preexistentes).
- `cargo test --locked`: **790 passed, 0 failed, 3 ignored** (2,22 s; antes 787:
  +3 netas por las pruebas nuevas).
- `cargo build --locked` (debug): compila y enlaza, pero **falla al reemplazar
  `target\debug\capturador.exe`**: `failed to remove file ... Acceso denegado
  (os error 5)`. Lo tiene abierto la instancia viva **PID 31468**
  (`capturador.exe`, iniciada 19:20:53). No se mató el proceso, no se reintentó
  y no hubo bucle.
  - `target\debug\capturador.exe`: **2026-12-09 19:19:43, 81 323 008 bytes**
    (sigue el anterior, sin reemplazar).
  - Binario nuevo enlazado por ese build:
    `target\debug\build\capturador\23554d9b693641f5\out\capturador.exe`,
    **2026-12-09 19:43:24, 81 323 520 bytes**.

## Evidencia headless (binario nuevo, modo snap)

En `%TEMP%\opencode` (no se tocaron `docs/capturas` ni preferencias):

- Claro, 1 tarjeta (380×320 @2): raíz `252,251,248`; anillo de la tarjeta
  `229,228,224` (antes era el fondo de ventana, casi blanco) ⇒ ya no hay
  cuadrado blanco alrededor de la captura.
- Oscuro, 3 tarjetas (380×760 @2): tres cuerpos de 464 px (232 pt) con huecos de
  **16 px = 8 pt** exactos, pegados al borde inferior.

## Límites

- `target\debug\capturador.exe` no se puede actualizar mientras la instancia del
  usuario siga abierta; el build debug queda pendiente de reintentarse con la
  aplicación cerrada.
- La percepción en ventana real (vidrio, anclaje, foco) sigue siendo manual; aquí
  quedan cubiertos el modelo, el layout headless, los snapshots y las decisiones.
