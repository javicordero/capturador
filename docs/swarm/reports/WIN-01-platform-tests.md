# WIN-01 — pruebas de `src/platform.rs` a la geometría nueva

Escritor único de `src/platform.rs` (solo `mod tests` y el comentario de sección; producción intacta).

- `banded_panel_heights()` deriva los altos con banda de `crate::panel_view::panel_height(PANEL_SIZE.1|PANEL_SIZE_EXPANDED.1, true)`; se acabaron los `241.0` literales sueltos (698/714/725).
- `the_notice_band_is_43_pt_tall_for_both_panels_at_175_percent`: normal 241 pt → **1099×422 px**; expandido 291 pt → **1099×509 px**.
- `panel_and_expanded_client_at_150_percent_come_from_client_pixels` (nuevo, `DPI_150 = 144`): 198→**942×297**, 241→**942×362**, 248→**942×372**, 291→**942×437** (todos `round` de `client_pixels`).
- Comentario de sección (`:380`) ya no cita 660×273 como estado actual: lo marca como medición histórica de PNL-05 y da 628×241 (198+43) de WIN-01.
- Se conservan las aserciones de `fit_client_size`/`plan_client_fit` y los literales de píxeles esperados (no se derivan del propio `client_pixels`, para que no sean tautológicas).

Verificación: `cargo test --locked platform` → **8 passed, 0 failed** (699 filtrados).
Suite completa: **702 passed, 2 failed, 3 ignored**; los fallos son `settings_view::tests::every_visible_text_is_translated_in_both_languages` y `settings_view::tests::switching_language_retranslates_every_section_without_reopening`, ajenos a este encargo (no tocados).
