# TOAST-GLASS-01 — Aviso de vidrio real, tarjetas sueltas y aviso de sesión

Fecha: 2026-12-09. Único escritor de `src/toast.rs` y `src/ui.rs`; además, dos
claves nuevas en `src/i18n.rs`. `src/panel_theme.rs` **no** se tocó: los tokens
existentes bastaron. No se tocó el registro de Windows, las preferencias reales
ni se hizo release/instalador.

## 1. «El fondo no parece liquid glass, se ve más oscuro»

**Causa.** `glass_fill` devolvía un tinte a 235/255 de alfa (92 %) casi igual a
la superficie: un slab prácticamente opaco, y encima la ventana era opaca.

**Cambio.** La tarjeta de captura usa ahora vidrio de verdad:

- relleno translúcido y claro: oscuro `mix(surface, text, 0.16)` con alfa 100;
  claro `mix(surface, text, 0.05)` con alfa 120 (antes 235);
- `border_gradient` fino (1 pt): borde superior luminoso y borde inferior
  apagado, en vez de un contorno uniforme;
- brillo superior en degradado (`gradient(blanco 26/60, transparente)`);
- sombra suave propia de cada tarjeta.

La tarjeta de texto usa el mismo vidrio con más cuerpo (alfa 225/232) para que
la frase se lea sobre cualquier escritorio; sigue siendo translúcida y con el
mismo contorno y sombra. El panel, el HUD y la galería siguen opacos por
WIN-01: el aviso tiene otra decisión porque su razón de ser es enseñar
capturas sueltas, no una superficie sólida.

## 2. «Al apilar varias capturas aparece un fondo blanco común detrás»

**Origen demostrado.** No eran las sombras (cada tarjeta proyecta la suya) ni
las tarjetas (cada una mide exactamente miniatura + aire). Eran dos capas:

1. `window_options()` declaraba `transparent: false`, así que Rune creaba una
   ventana opaca;
2. la raíz de la vista (`toast-root`) pintaba `.fill(palette.window_opaque)`,
   que en tema claro es casi blanco (#FCFBF8).

En una ventana opaca, Rune limpia al relleno de la raíz y ese relleno cubre
todo el cliente. El hueco de 8 pt entre tarjetas enseñaba ese bloque, no el
escritorio. La prueba
`stacked_cards_paint_no_common_background_between_them` falla si la raíz o el
contenedor vuelven a pintar relleno o borde, o si cualquier elemento pintado se
solapa con la banda del hueco; además exige `runtime.clear_color() ==
[0,0,0,0]`.

**Enfoque elegido: una sola ventana transparente** (no una ventana por
tarjeta). `WindowOptions { transparent: true, .. }` hace que Rune limpie a
negro transparente cuando la raíz no tiene relleno opaco, y la raíz ya no pinta
nada. Cada tarjeta conserva su vidrio, contorno y sombra, separadas por el
hueco real. Se descarta la ventana-por-tarjeta porque multiplica ventanas,
foco, anclaje y carreras justo cuando el resto del módulo ya se migró a una
sola ventana, y no hace falta para conseguir huecos transparentes.

No se degrada la geometría: la ventana sigue midiendo exactamente la pila y se
ancla abajo-derecha. La sombra exterior que cae fuera del cliente se recorta en
el borde de la ventana (comportamiento previo); dentro del hueco sí se ve y
refuerza la separación.

## 3. Aviso al iniciar/finalizar sesión

**Modelo.** `Card` ahora tiene `CardContent::Capture { path, dimensions }` o
`CardContent::Message { text }`. `push_message` crea una tarjeta de texto:

- **exclusiva**: sustituye la pila actual, nunca se apila con otra;
- **siempre efímera**: lleva plazo de 2,8 s incluso en sesión
  (`set_session` solo fija capturas), y se desvanece sola;
- una **captura la retira**: texto y miniaturas nunca se mezclan;
- ids propios desde `1 << 63` para no colisionar con los del lote.

**Emisión.** `toggle_session` arranca y pide el aviso «Sesión iniciada»;
`finish` pide «Sesión finalizada». Una sola llamada a `show_session_notice` por
cambio, que empuja la tarjeta y muestra la ventana (creándola si aún no
existe). Cubre atajo, bandeja, botón del panel y botón del HUD, porque todos
terminan en `toggle_session`/`finish`.

**Textos.** Dos claves nuevas en `i18n.rs` (únicas claves añadidas):
`toast.session_started` («Sesión iniciada» / «Session started») y
`toast.session_finished` («Sesión finalizada» / «Session finished»).

**Panel.** Ya reflejaba la sesión sin filas nuevas: insignia «Sesión» en la
cabecera, botón que alterna icono/etiqueta (empezar/finalizar) y línea de
estado (`message.*`). El cambio solo fija el comportamiento con pruebas; no se
añadió ninguna fila.

## Archivos

- `src/toast.rs`: modelo de tarjeta (captura/texto), `push_message`, ventana
  transparente, vidrio con contorno degradado y brillo, raíz sin relleno,
  pruebas nuevas y actualizadas.
- `src/ui.rs`: `session_notice_key`/`session_notice_text`/`toast_session_notice`,
  `State::show_session_notice` desde `toggle_session`/`finish`, pruebas de una
  sola emisión, idioma activo y panel.
- `src/i18n.rs`: solo `toast.session_started` y `toast.session_finished`.
- `docs/swarm/reports/TOAST-GLASS-01.md`: este informe.

## Pruebas (cifras reales)

Suite completa: **798 passed, 0 failed, 3 ignored** (`cargo test --locked`,
2,51 s).

Nuevas o adaptadas de este lote:

- `stacked_cards_paint_no_common_background_between_them`: raíz y contenedor
  sin relleno/borde, ningún elemento pintado sobre el hueco, limpieza
  transparente.
- `the_capture_card_is_translucent_glass_in_both_themes`: alfa > 0 y < 1, no
  blanco opaco, contorno translúcido y esquinas redondeadas en oscuro y claro.
- `switching_dark_and_light_changes_the_surface`: la raíz no pinta fondo y la
  miniatura comparte el vidrio de la tarjeta.
- `window_options_are_borderless_translucent_topmost_and_hidden`: el aviso nace
  oculto y ahora es translúcido.
- `only_the_toast_window_is_transparent` (ui): panel/HUD/galería siguen opacos;
  solo el aviso es translúcido.
- `message_cards_are_exclusive_and_always_transient_even_in_session`: no se
  apila, no se fija en sesión y se desvanece sola.
- `a_capture_replaces_a_message_card`: texto y miniaturas nunca conviven.
- `a_message_renders_as_a_text_card_without_a_thumbnail`: texto legible, sin
  miniatura, con vidrio y contorno.
- `a_session_change_shows_one_text_notice_in_the_active_language`: una tarjeta
  por cambio, texto ES/EN correcto y sin apilarse.
- `session_notice_is_emitted_exactly_once_per_change`: una sola llamada de
  arranque y una de cierre en el código de producción.
- `session_toggle_updates_the_panel_message_in_the_active_language`: el panel
  refleja el cambio con su texto existente en ES/EN.

Se conservan las de posición 1/3/N, pila y tope, gap, tiempos (5,5 s suelto,
fijo en sesión), hover, carreras (push tras crear ventana, N pushes, push antes
del cierre) y miniaturas acotadas.

## Verificación final

- `cargo check --locked --tests`: **OK** (exit 0; solo avisos preexistentes de
  otros módulos).
- `cargo test --locked`: **798 passed, 0 failed, 3 ignored**.
- `cargo build --locked` (debug): **OK**, 17,44 s.
- `target\debug\capturador.exe`: **2026-12-09 20:18:57**, **81.333.248 bytes**
  (≈77,6 MiB).

Antes de compilar había una instancia en ejecución de
`C:\Users\Usuario\Desktop\capturador\target\debug\capturador.exe` (PID 9760);
se cerró solo esa con `Stop-Process -Id 9760` y se compiló una vez.
