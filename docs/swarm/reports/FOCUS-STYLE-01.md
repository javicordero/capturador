# FOCUS-STYLE-01 — Indicador de foco por relleno, sin contorno

Fecha: 2026-12-09. Únicos archivos de código escritos:
`src/settings_view.rs` y `src/panel_theme.rs` (más este informe). No se tocó
`src/ui.rs` ni `src/hotkey_host.rs`; tampoco registro, preferencias reales,
release ni instalador.

## Resultado

El foco de teclado de Ajustes ya no dibuja el anillo azul: la fila enfocada se
pinta como una **píldora de relleno redondeada (7 pt), sin borde ni contorno**.
Se usa el API propio de Rune para eso (`El::focus_fill` + `El::no_focus_ring`),
no un anillo con color transparente.

- `src/panel_theme.rs:148`: nuevo token `Palette::focus_fill` (opaco).
  - Oscuro `src/panel_theme.rs:202`: `mix(surface, text, 0.25)` ≈ `#818388`.
  - Claro `src/panel_theme.rs:236`: `mix(surface, text, 0.76)` ≈ `#848482`.
  - El token existente `focus` (anillo) se conserva porque lo usa la galería;
    Ajustes ya no lo emplea.
- `src/settings_view.rs:952`: `focused_fill` (estado de fila del modelo) usa el
  mismo `focus_fill` neutro.
- `src/settings_view.rs:2137`: se retira el `cx.focus_ring(2.0, 1.0, …)` global
  de la vista; no queda anillo por defecto que heredar.
- `src/settings_view.rs:2443` (barra lateral) y `:2702` (filas de contenido):
  `.focus_fill(palette.focus_fill).no_focus_ring()`.
- La selección no cambia: `active_nav_fill` sigue siendo acento al 16 %
  (`src/settings_view.rs:956`) y el icono activo conserva el acento. Foco =
  neutro; selección = acento.
- Sin estados hover nuevos ni modificados: solo `focus_fill`, que el puntero no
  pinta.

## Cifras de contraste (WCAG 1.4.11, ≥ 3:1)

Luminancia relativa sobre canales lineales de Rune, relleno compuesto sobre el
fondo:

| Fondo | Oscuro | Claro |
|---|---|---|
| `window_opaque` | 4.881 | 3.631 |
| `surface` | 4.178 | 3.475 |
| `card_fill` (tarjetas) | 3.872 | 3.567 |
| Barra lateral (`mix(surface, text, 0.03)`) | 3.024 | 3.377 |

Distinción de la selección (acento 16 %): diferencia máxima de canal 0.204
(oscuro) / 0.625 (claro); croma del foco 0.026 / 0.007 frente a 0.116 / 0.066 de
la selección.

## Pruebas

- `panel_theme`: `focus_ring_is_visible_over_window_and_card` se conserva
  (galería) y se añaden `focus_fill_is_visible_on_window_surface_and_card`
  (3:1 sobre ventana/superficie/tarjeta en ambos temas) y
  `focus_fill_is_neutral_and_distinct_from_the_accent_selection`.
- `settings_view`: `keyboard_focus_paints_a_rounded_fill_and_no_ring` enfoca
  de verdad (`Tx::focus(key, true)`) una entrada de la barra lateral y una fila,
  y comprueba: foco de teclado visible, radio 7 pt, relleno pintado igual a
  `focus_fill`, sin borde (`params.x == 0`, alfa de borde 0) y sin ninguna
  instancia de contorno alrededor de la fila. `focus_fill_contrasts_on_settings_surfaces_in_both_themes`
  cubre los fondos reales de la vista (incluida la barra lateral).

Verificación ejecutada:

- `cargo check --locked --tests`: **OK**, exit 0 (solo los ~40 avisos
  `dead_code` preexistentes).
- `cargo test --locked`: **775 passed, 0 failed, 3 ignored** (antes 771; las 4
  nuevas).
- `cargo build --locked` (debug): **bloqueado**, `capturador.exe` está en uso
  (PID 37616, iniciado el 2026-12-09 16:58). No se mata el proceso ni se
  reintenta en bucle; el binario de pruebas sí se enlazó y ejecutó.

## Límites

- El relleno que llega a 3:1 sobre la barra lateral oscura es necesariamente un
  gris medio: en tema oscuro el texto sobre la píldora baja de contraste (texto
  principal ≈ 3.3:1; texto secundario de la barra lateral ≈ 1.8:1). En claro el
  texto principal queda ≈ 4.6:1. Si se prefiere mantener 4.5:1 de texto en
  oscuro habría que renunciar al 3:1 del indicador o cambiar los fondos de la
  barra lateral/tarjeta; queda a decisión del usuario.
- Falta la validación visual del usuario en su escritorio (el binario en uso no
  se pudo reemplazar).
