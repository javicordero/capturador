# TOAST-NO-X-01 · Sin X de cerrar en el aviso, sin bloque de consejos y contorno a 0,5 pt

Fecha: 2026-12-10
Alcance (único escritor): `src/toast.rs`, `src/ui.rs`, `src/i18n.rs`,
`src/settings_view.rs`, `src/settings_texts.rs`.

## 1. La X de cerrar no vuelve (decisión del usuario)

Se eliminó de **todas** las tarjetas del aviso, tanto de captura como de texto:

- `toast.rs`: `close_button`, la constante `CLOSE_BUTTON_PT`, la variante
  `Action::Dismiss(u64)` (y su brazo en `Action::id`), el campo `language` con
  `set_language`/`language` y el caso especial de `act`. La tarjeta ya no
  añade ningún hijo de control; la tarjeta de texto tampoco reserva aire a la
  derecha para la X.
- `ui.rs`: fuera el brazo `toast::Action::Dismiss` de `apply_toast_action` y la
  llamada `t.set_language(...)` de `sync_hud`.
- `i18n.rs`: fuera `toast.dismiss` y `message.notice_dismissed` (quedó huérfana
  al irse el brazo que la usaba), con sus aserciones.
- Se conserva `ToastStack::dismiss(id)` como API programática (la usa
  `clear_toasts` y la pila al vaciarse); lo que desaparece es el botón y la
  acción que lo emitían.
- Sin botón, el descarte en sesión queda como ya existía: las tarjetas de
  sesión siguen fijas y se retiran al limpiar lote/sesión o al sustituirlas.

Se conserva lo pedido: 4,5 s (`AUTO_DISMISS_MS`) en captura suelta, pila en
sesión, sonido, vidrio, posición abajo-derecha, hueco (`CARD_GAP_PT`) y las
carreras (`FIX-T1-toast-races`).

## 2. Bloque de cuatro consejos eliminado (decisión del usuario)

En «Atajos de teclado» ya no se pinta el bloque estático `ajustes-atajos-consejos`:

- `settings_view.rs`: fuera `Model::tips`, su filtrado, la construcción desde
  el catálogo, el pintado `tips_block` y sus pruebas.
- `settings_texts.rs`: fuera `TIPS`, `TipText` y `tip()`, con sus pruebas.
- Los **tooltips accesibles de las filas se mantienen intactos** (`hint`,
  `detail`, `help`).

## 3. Contorno del vidrio más fino

`GLASS_RIM_PT`: **0,75 → 0,5 pt**. Es el mínimo decidido que conserva el
contorno con contraste en claro y oscuro; el brillo superior (`glass_sheen`) y
el resto del aviso no cambian. El doc del token y
`glass_rim_uses_one_thin_documented_token` fijan ahora el valor exacto `0.5`.

## Guardianes añadidos

- `toast::tests::the_close_control_never_comes_back`: renderiza tarjeta de
  captura y de texto y falla si aparece un botón o una clave
  `toast-dismiss-*`; además exige que el código de producción no mencione
  `Action::Dismiss` ni `toast-dismiss-` y que el catálogo no tenga
  `toast.dismiss` ni `message.notice_dismissed`.
- `settings_view::tests::the_hotkey_tips_block_never_comes_back`: renderiza
  «Atajos de teclado» en ES/EN y falla si aparece una clave
  `ajustes-atajos-consejos*`; además exige que el código de producción no
  mencione `ajustes-atajos-consejos`/`tips_block` y que el catálogo no tenga
  `TIPS`, `TipText`, `tips.hotkeys.*` ni `fn tip(`.

## Verificación (cifras reales)

- `cargo check --locked --tests`: **OK** (primera pasada compilando, 3,63 s;
  confirmación en caché, 0,39 s). Solo warnings de código muerto ya existentes.
- `cargo test --locked`: **846 pruebas: 843 pasaron, 0 fallaron, 3 ignoradas**
  (2,33 s). Incluye los dos guardianes nuevos.
- `cargo build --locked` (debug): **OK** (6,58 s).
- `target\debug\capturador.exe`: **81 425 408 bytes** (77,65 MiB),
  última escritura **10/12/2026 11:51:52**.

Nota de build: la primera compilación falló con «Acceso denegado» al reemplazar
`target\debug\capturador.exe`. La instancia en uso era `capturador` PID
**34468**, con ruta exacta `C:\Users\Usuario\Desktop\capturador\target\debug\capturador.exe`;
se cerró solo con `Stop-Process -Id 34468` y la siguiente compilación terminó
bien.
