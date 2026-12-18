# SET-APPEARANCE-01 · Apariencia: solo el desplegable Tema

Fecha: 2026-12-09. Único escritor de `src/settings_view.rs` y
`src/settings_texts.rs`; no se editó `src/i18n.rs` (no usaba las claves
retiradas) ni ningún otro archivo de código. Sin release, instalador, registro
ni preferencias reales.

## Cambios

- `src/settings_view.rs:1599-1611` — `appearance_cards` queda con una sola fila:
  el desplegable `tema` (Oscuro/Claro/Sistema). Se eliminan `contraste`
  («Texto y foco») y `predeterminado` («Valor por defecto»); eran
  `Control::Static` y no persistan nada, así que no hay migración.
- `src/settings_texts.rs:160` (antes del cambio) — se retiran las entradas
  huérfanas `settings.appearance.contrast` y `settings.appearance.default_value`
  del catálogo, y sus líneas del `INVENTORY` de pruebas.
- `src/settings_view.rs:3733` — la lista de filas esperadas de Apariencia pasa a
  `["tema"]`.
- `src/settings_view.rs:4958` (aprox.) — la prueba de «clic fuera del popup» ya
  no usa la fila retirada `contraste`: pulsa la entrada de la barra lateral
  (`nav_key(Section::General)`) y el scrim sigue cerrando sin emitir.
- `src/settings_view.rs:3789-3813` — prueba nueva
  `appearance_only_offers_the_theme_choice`: falla si reaparecen los ids
  `contraste`/`predeterminado`, sus etiquetas ES/EN o sus claves de catálogo.

## Qué cambia visualmente

Al abrir Apariencia, la tarjeta «Tema» muestra una única fila con el desplegable
de tema; desaparecen «Texto y foco» y «Valor por defecto». La ventana mide lo
mismo (800×640): su tamaño no se deriva del contenido y no hay constantes de
geometría afectadas. ↑/↓ y Tab siguen funcionando con la única fila (la prueba
de navegación existente sigue pasando).

## Verificación

- `cargo check --locked --tests` → OK (0 errores; avisos preexistentes).
- `cargo test --locked` → **790 passed, 0 failed, 3 ignored**.
- `cargo build --locked` → OK; binario debug en `target\debug\capturador.exe`.

## Pendientes

- Validación visual manual del usuario en pantalla (DPI 175 %) de la tarjeta
  reducida; la suite no mide apariencia percibida.
- Las filas equivalentes de la vista legacy (`src/settings.rs:1175`) no se
  tocan: no son de este encargo.
