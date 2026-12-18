# PNL-03 — Altura base del panel (31 puntos sobrantes)

## Cambio (solo `src/ui.rs`)

- `PANEL_SIZE` (660, 260) → (660, 230); `PANEL_SIZE_EXPANDED` (660, 310) →
  (660, 280). Doc-comment actualizado con la suma del contenido (169 + pads).
- Sin más cambios: `panel_window_height` (`ui.rs:1246-1252`) ya usa ambos
  literales y `panel_height` (+43 de banda); `min_size` del panel (520×210)
  sigue por debajo y no depende del alto base. No quedan literales 260/310 en
  `ui.rs` (solo 230/280 y la mención de 273 en el comentario).

## Verificación

- `cargo test --locked`: **599 passed, 0 failed, 3 ignored** (`LASTEXIT=0`).
- `cargo check --locked`: OK. `cargo check --locked --features ocr`: OK
  (warnings preexistentes de `settings_view`, no relacionados).
- Alturas resultantes: sin banda 230; con banda 273; fila secundaria 280; con
  ambas 323. Holgura 1 / 14 respectivamente (igual que el diseño medido).

## Contrato pendiente para el dueño de `panel_view.rs` (no editado)

- `panel_view.rs:1065-1067`, `:1084` y `:1352-1360` fijan 260/303 explícitos:
  siguen pasando, pero dejan de reflejar el tamaño real; conviene 230/273.
- `panel_view.rs:228` dice "260 (`PANEL_SIZE`)": ya es 230; actualizar la tabla.
- `ui.rs:2337` `min_size` 520×210: opcional subirlo a 230 si se quiere que la
  ventana no pueda encogerse bajo el contenido.
- `panel_click_diag.rs:539,553,871` usan 660×260 como tamaño de reserva del
  panel (fallback sin Windows o si `GetClientRect` falla): desfasado, mejor
  `ui::PANEL_SIZE` o 230. Otro dueño.
- Aviso: `src/ui.rs` está sin seguimiento en git en este árbol (untracked), así
  que el cambio no aparece en `git diff`; verificar al commitear.

## Documentos/capturas a regenerar (delegar al hub)

- `docs/capturas/real/` y `docs/capturas/headless/` del panel (vacío, 1, 3,
  selección, modos, banda Impr Pant, tema claro) y su `README.md`/índice.
- `docs/swarm-status.md` (sección rediseño: "660x230/660x280") ya coincide; si
  alguna nota menciona 260/310, corregirla.
- Cualquier captura o informe que cite `PANEL_SIZE` como 260/310.