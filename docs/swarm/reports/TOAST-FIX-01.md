# TOAST-FIX-01 — El aviso flotante no aparecía tras una captura

Fecha: 2026-12-09. Propietario único de `src/toast.rs` y `src/ui.rs` en este lote.
No se tocó el registro de Windows ni las preferencias reales. **No se ejecutó
cargo** en este lote (verificación única al final, en el hub).

## Causa raíz (confirmada en código, coherente con la instancia viva)

La ventana del aviso **nunca se creaba**:

1. `ui.rs` monta el aviso como `App::new(toast::spec()).windowless()` con
   `WindowOptions { visible: false }`.
2. En Rune, `App::windowless` implica `open_at_start = false`, y
   `resume_action(...)` devuelve `Defer`: la ventana nativa se difiere hasta el
   primer `open()`/`show()` del `AppHandle` (`window/state/reveal.rs`).
3. `ToastStack::show()` solo puede mostrar si ya tiene `WindowHandle`, y ese
   handle solo llega en `on_created` → `set_window(...)`, que solo corre cuando
   la ventana se crea.
4. Círculo: sin `show` no hay ventana; sin ventana `show` retorna en silencio.
   Resultado: ni la captura real ni `CAPTURADOR_DEMO_TOAST` mostraban nada.

Evidencia en vivo (solo lectura, instancia del usuario PID 37616): entre las
ventanas del proceso hay panel, `RuneSession`, `RuneTray`, event target de winit
e IME, pero **ninguna ventana del aviso** (ni de la galería ni de Ajustes, todas
`windowless` y nunca mostradas). `RuneSession` existe porque el HUD se mostró en
algún momento; el aviso, no.

## Cambios

### `src/toast.rs`

- `ToastStack.show_wanted`: si `show()` llega sin ventana nativa, recuerda la
  intención en vez de perderla.
- `ToastStack::set_window`: ya no oculta siempre; si hay tarjetas o una
  petición pendiente, muestra (pone `window_visible=false` y delega en `show`,
  que pide `window.show()`). Sin nada que enseñar, queda oculta.
- `hide_window` desarma la intención; `wants_show()` la expone.
- `windows_options`: la exclusión de capturas se desactiva solo con
  `CAPTURADOR_DEMO` (igual que el panel); en uso normal el aviso sigue excluido
  de las capturas. Sin esto `PrintWindow` no podría fotografiar la ventana real
  que siembra `CAPTURADOR_DEMO_TOAST`.
- La pila, el tope de 4 (descarta la más antigua), los 5,5 s de una suelta, la
  fijación en sesión, la miniatura única y el layout 1/3/N ya estaban y se
  conservan.

### `src/ui.rs`

- `show_toast`: si `toast_native` aún no existe, pide `toast.show()` al
  `AppHandle` para que Rune cree la ventana diferida. Los updates se drenan
  antes que las peticiones de ventana, así que la tarjeta ya está en la pila
  cuando la ventana nace; `set_window` la muestra.
- `seed_demo_toast` (demo de capturas): misma petición.
- `on_created` del aviso: `set_window` es ahora el único que decide mostrar.

## Pruebas añadidas

- `toast::tests::one_capture_is_one_card_and_n_captures_stack_top_to_bottom`:
  1 captura = 1 tarjeta; 6 → 4 tarjetas `[3,4,5,6]` de arriba abajo, alto exacto.
- `toast::tests::show_without_window_remembers_the_intent`: sin ventana se
  recuerda; ocultar desarma; sin tarjetas no se pide.
- `ui::tests::a_capture_leaves_one_toast_card_and_n_captures_a_stack`:
  `toast_capture` (la composición real que usa `show_toast`) deja 1 tarjeta con
  una captura, una pila de 4 con 5 y ninguna con plazo en sesión.
- `ui::tests::a_capture_shows_the_toast_instead_of_the_gallery` (ampliada):
  el código de producción de `show_toast` debe pedir la ventana diferida
  (`toast.show()`) solo mientras `toast_native` no exista.

## Límites

- No se pudo ejecutar `CAPTURADOR_DEMO_TOAST=1|3` con el exe actual: la
  instancia única del usuario está viva (PID 37616) y el `.exe` está bloqueado
  por ella; no se mató ni se reintentó en bucle. El hub puede repetirlo al
  verificar el lote.
- Las pruebas de ventana real (posición 112 pt arriba, 16 pt a la derecha,
  opacidad, foco) siguen siendo manuales: sin `WindowHandle` no hay ventana en
  pruebas. Lo cubierto es la decisión, la pila y el contrato de creación.
