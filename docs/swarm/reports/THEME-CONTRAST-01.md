# THEME-CONTRAST-01 — Contraste de la paleta del panel (REV-12)

**Worker:** THEME-CONTRAST-01 (único escritor de `src/panel_theme.rs`).
**Fuentes:** REV-08 (Ajustes) y REV-12 (accesibilidad y textos).
**Método:** luminancia relativa WCAG sobre sRGB lineal (los canales de `rune::Color`
ya son lineales), `ratio = (Lmax+0.05)/(Lmin+0.05)`; los tintes se componen con
`over()` sobre `card_fill`. Las cifras "antes" reproducen las de REV-08/REV-12.

## Tabla antes → después

| Par | Oscuro | Claro | Mínimo |
|---|---|---|---|
| `on_accent` / `accent` | 3.91 → **4.99** | 5.52 → 5.52 | 4.5 |
| `on_accent` / `accent_hover` | 3.39 → **4.61** | 6.76 → 6.76 | 4.5 |
| `text_tertiary` / `card_fill` (título 11 px) | 2.29 → **5.28** | 3.48 → **4.99** | 4.5 |
| `text_tertiary` / `surface` | 4.00 → **5.70** | 3.46 → **4.86** | 4.5 |
| `text_secondary` / `card_fill` | 4.27 → **6.91** | 6.60 → 6.75 | 4.5 |
| `danger` / `card_fill` | 2.93 → **5.05** | 4.90 → 5.45 | 4.5 |
| `danger` / `surface` | 5.11 → 5.44 | 4.88 → 5.31 | 4.5 |
| `success` / `card_fill` | 4.40 → **7.12** | 3.62 → **5.13** | 4.5 |
| `success` / `surface` | 7.68 → 7.68 | 3.61 → **5.00** | 4.5 |
| `focus` / `window_opaque` | 6.83 → 6.83 | 2.41 → **4.38** | 3.0 |
| `focus` / `card_fill` | 3.44 → **5.46** | 2.37 → **4.33** | 3.0 |
| `danger` / propio tinte 12 % | 2.38 → 3.40 ✗ | 4.43 → **4.92** | 4.5 |
| `accent` / propio tinte 14 % | 1.97 → 2.32 ✗ | 4.55 → 4.65 | 4.5 |

Los dos últimos pares **no pueden** llegar a 4.5 en oscuro conservando la identidad:
el tinte aporta el 12–14 % de la propia luminancia de la tinta; haría falta una
tinta con L ≥ 0.60 (casi blanca). Se resuelven por contrato (abajo), no en la paleta.

## Cambios (`src/panel_theme.rs`)

- `:114` nuevo token `Palette::card_fill` (opaco): fondo real de tarjeta.
- `:178` oscuro `card_fill = #242832`; `:207` claro `card_fill = #FAF9F5`.
- `:185` oscuro `text_tertiary #78808E → #939BAC`; `:214` claro `#80848E → #686C76`.
- `:186-187` oscuro `accent #367EEE → #2D6BD8` y `accent_hover #428AF6 → #3272DA`
  (azul de la misma familia, lo mínimo para que el blanco llegue a 4.5).
- `:189` oscuro `danger #EC6868 → #EE7070`; `:218` claro `#C63636 → #BE3030`.
- `:219` claro `success #1A944C → #157A3E`; `:221` claro `focus → rgba(26,91,192,235)`.
- `:391` la prueba de acento sube de `≥3.0` a `≥4.5` (endurecida, no debilitada).
- `:409`, `:430`, `:447`, `:465` pruebas nuevas: tarjeta/títulos, foco sobre
  ventana y tarjeta, texto semántico sobre superficies y contrato de tinte neutro.

## Contrato para SET-TEMPLATE-01 (no edité `settings_view.rs`)

1. **`card_fill` (obligatorio)** — en `src/settings_view.rs:965-968`:
   ```rust
   fn card_fill(palette: Palette) -> Color {
       palette.card_fill
   }
   ```
   Sustituye a `panel_theme::mix(palette.surface, palette.on_accent, 0.05)`. La
   mezcla lineal del 5 % de blanco subía la tarjeta oscura de L 0.016 a 0.065 y
   el título de 11 px no podía llegar a 4.5 sin superar a `text_secondary`.
2. **Etiqueta de botón sobre su tinte** — en `src/settings_view.rs:3304-3318`, para
   `enabled`, usar tinta neutra: `(palette.text, accent.alpha(0.14), accent.alpha(0.45))`.
   Medido: `text` sobre tinte acento = 9.15 / 14.72; sobre tinte peligro = 8.11 / 14.71.
   Alternativa equivalente: relleno sólido `(palette.on_accent, accent, accent_hover)`
   (4.99 / 5.52). Misma clase de fallo, fuera del encargo: valor del desplegable
   abierto (`:3272`, `:3289`), insignias (`:2274`, `:2492`) y `view.rs:599`.

## Pruebas

- `cargo test --locked panel_theme`: **13 passed, 0 failed** (incluye las 4 nuevas).
- `cargo test --locked`: **743 passed, 6 failed, 3 ignored** en el momento de la
  ejecución. Los 6 fallos son ajenos a este cambio:
  - 5 de `save_flow`: fallaron en la suite completa y **pasan al repetirlos
    aislados** (`collisions_are_case_insensitive_like_windows`,
    `multiple_collisions_skip_every_used_suffix` verificados); compatible con una
    compilación mezclada mientras otros workers escribían sus archivos.
  - 1 de `ui::tests::own_windows_measure_the_expected_client_at_175_percent`:
    `gallery::WINDOW_SIZE` cambió (gallery.rs, 04:21) y la prueba aún espera el
    tamaño anterior ((980,466) real frente a (1068,403) esperado).
- Sin release ni instalador; no se tocó registro ni preferencias reales.

## Riesgos y pendiente

- `Palette` es público: el campo nuevo rompe literales externos; en el repo solo
  se construye en `panel_theme.rs` (no hay otros literales).
- Hasta que SET-TEMPLATE-01 aplique el contrato, `settings_view` sigue midiendo la
  tarjeta con la mezcla antigua y los botones con tinte conservan 3.40 / 2.32 en oscuro.
- Validación visual del usuario pendiente (tonos y tinte real a 175 %).
