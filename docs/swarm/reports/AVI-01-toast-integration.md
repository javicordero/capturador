# AVI-01 — Integración del aviso flotante (toast) en ui.rs

Fecha: 2026-12-09. Propiedad: `src/toast.rs` y `src/ui.rs` (único escritor).
No se tocó ningún otro archivo de código, ni el registro, ni preferencias
reales, ni datos del usuario. Solo pruebas en debug; sin release ni instalador.

## Fallos corregidos

### 1. `toast::tests::heights_have_no_overlaps_or_gaps_at_common_scales`

- **Causa real:** no había desbordamiento de la tarjeta. `card_rect` mide
  364 pt = ancho de ventana, pero la prueba convertía el desplazamiento
  `x = 0` con `platform::client_pixels`, que es un conversor de **tamaños** y
  nunca devuelve 0 (Windows rechaza una ventana vacía): 0 pt salía como 1 px y
  `1 + 364 > 364` a 1.0/1.5/1.75.
- **Arreglo (geometría, no aserción):** `ToastStack::card_pixel_rect`
  (`src/toast.rs:285-293`) redondea **cada borde** por escala y deriva el
  tamaño de la diferencia (`edge(x+w) − edge(x)`). El borde derecho coincide
  exactamente con el ancho de cliente y el fondo de una tarjeta con el borde
  superior de la siguiente. La aserción `x_px + w_px <= width_px` se conserva
  (más `x_px >= 0`) y la prueba la usa en `src/toast.rs:1226-1230`.

### 2. `ui::tests::a_capture_shows_the_toast_instead_of_the_gallery`

- **Causa real:** la prueba hace `include_str!("ui.rs")` y buscaba
  `"s.show_gallery();"`, que solo existía en su propia aserción: se encontraba
  a sí misma. En producción no queda ninguna llamada (la galería solo se abre
  bajo demanda en `show_gallery`).
- **Arreglo:** examina solo el código de producción, hasta `#[cfg(test)]`
  (`src/ui.rs:3545-3556`). Se conservan las dos aserciones (negativa y
  positiva) y la extracción de `apply_toast_action`.

## Contrato del aviso (AVI-01)

- Una **única** ventana borderless y **opaca** (`transparent: false`),
  `always_on_top`, no redimensionable, de `TOAST_WIDTH_PT = 364` pt, oculta al
  nacer; mínimo 364×96.
- Win32: `no_activate` (no roba foco), `tool_window` + `skip_taskbar` (fuera
  de Alt+Tab/taskbar), `exclude_from_capture` y **sin** `undecorated_shadow`
  (sin sombra nativa ni halo).
- Pila vertical: tarjeta 96 pt + hueco 8 pt, máx. 4 visibles; alto de ventana =
  `n×96 + (n−1)×8`. Sin solapes ni huecos a 1.0/1.5/1.75 (prueba).
- Captura suelta: `AUTO_DISMISS_MS = 5500` + `FADE_MS = 220`; con puntero
  encima el reloj se pausa, una acción reinicia el plazo y con >1 tarjeta no
  hay autodesvanecido. En sesión la tarjeta queda fija.
- Acciones: `toast::Action::{Copy, Save, Ocr, Dismiss}` se emiten desde la
  vista; `ui.rs::apply_toast_action` las ejecuta con `publish_paths`,
  `save_paths` y `ocr_capture`. `toast.rs` no abre diálogos ni toca el
  portapapeles/lote.
- Integración ui.rs ya presente y cubierta: creación de la ventana con
  `toast::window_options()/windows_options()`, `show_toast` tras cada
  captura (sin `show_gallery`), tema desde `sync_hud`, limpieza y modo sesión.

## Pruebas

| Comando | Resultado |
|---|---|
| `cargo test --locked toast` | **27 passed**, 0 failed (692 filtradas) |
| `cargo test --locked ui::tests` | **37 passed**, 0 failed (682 filtradas) |
| `cargo test --locked` | **714 passed, 2 failed, 3 ignored** |

Los 2 fallos de la suite completa son ajenos a esta tarea y ya existían, en
archivos que no toqué: `settings_view::tests::every_visible_text_is_translated_in_both_languages`
(settings_view.rs:3829) y `...switching_language_retranslates_every_section_without_reopening`
(settings_view.rs:3908). Ningún fallo de `toast` ni de `ui`.

## Pendiente

- Los 2 fallos de `settings_view.rs` corresponden a otro encargo.
- Validación visual/física del aviso real (ventana siempre encima, no
  activable, exclusión de capturas) sigue siendo manual: la suite solo prueba
  opciones y geometría.
