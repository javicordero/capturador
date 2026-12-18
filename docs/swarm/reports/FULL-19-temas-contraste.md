# FULL-19 — Temas y contraste

**Estado:** completado (revisión de solo lectura). **Fecha:** 2026-12-09.
**Alcance:** `src/panel_theme.rs`, `src/settings.rs` (`ThemeDecision`),
`src/ui.rs` (`set_color_scheme` por ventana), `src/platform.rs`
(`AppsUseLightTheme`), `src/settings_view.rs`, `src/panel_view.rs`,
`src/gallery.rs`, `src/toast.rs`, `src/view.rs`, `src/pin.rs` y
`src/pin_runtime.rs`. Se leyeron también `docs/swarm/reports/THEME-SYS-01.md`,
`THEME-CONTRAST-01.md`, `TOAST-GLASS-01.md` y `TGL-01-toggle-knob.md`.
**Único archivo escrito:** este informe. No se tocó código, configuración,
registro real ni preferencias reales; no se ejecutó `cargo`, ni pruebas, ni la app.

**Método de medición:** lectura de código y cálculo WCAG reproducido aparte
(no dentro de la app): se decodificaron los valores sRGB de 8 bits con la misma
curva que `panel_theme::srgb_channel`, se compuso con `over`/`mix` en espacio
lineal como hace el módulo, y se aplicó
`ratio = (Lmax + 0.05) / (Lmin + 0.05)` con
`L = 0.2126·r + 0.7152·g + 0.0722·b`. Los números de este informe salen de las
constantes del código, no de una captura de pantalla. Umbrales: 4.5:1 para
texto normal (WCAG 1.4.3) y 3:1 para indicadores/iconos no textuales
(WCAG 1.4.11).

---

## Contexto: THEME-SYS-01

THEME-SYS-01 ya cerró el problema de la doble resolución (contenido por
`Cx::system_dark()` frente a marco global). En esta revisión se confirma en el
código actual:

- Una sola decisión en `src/settings.rs:1463-1526`
  (`theme_is_dark` / `theme_scheme` / `resolve_theme` / `resolve_theme_for`).
- Marco por ventana en `src/ui.rs:1319-1336` (`sync_hud`): no queda ninguna
  llamada a `AppHandle::set_color_scheme` en `src/`.
- Esquema inicial por ventana en `src/ui.rs:3939`, `3957`, `3975` y `3999`.
- Fuente del tema del SO en `src/platform.rs:691-742`
  (`AppsUseLightTheme = 0` → oscuro), solo lectura y con tests inyectables.

Esta auditoría busca lo que queda **después** de THEME-SYS-01; no repite su
hallazgo. Lo principal que queda: el foco de teclado de Ajustes vuelve ilegible
su propia fila, el acento como tinta no cumple en oscuro, y `pin.rs` sigue fuera
de la decisión única.

---

## Resumen

| ID | Severidad | Tipo | Resumen |
|---|---|---|---|
| FULL-19-01 | **Alta** | Comprobado | La píldora de foco es opaca y tapa el fondo, pero el texto conserva sus colores: 3.28:1 (texto) y 1.78:1 (secundario) en oscuro. |
| FULL-19-02 | Media | Comprobado | `accent` usado como tinta/icono sobre fondos oscuros: 2.36–3.19:1 (mínimo 4.5/3). |
| FULL-19-03 | Media | Comprobado | `pin.rs` resuelve el tema solo con `cx.system_dark()`: ignora Claro/Oscuro guardado y no usa la decisión única. |
| FULL-19-04 | Media | **Sospecha** | El marco forzado (Claro/Oscuro) puede volver al tema del SO tras `WM_SETTINGCHANGE` si `set_color_scheme` no fija `preferred_theme`. |
| FULL-19-05 | Baja | Comprobado | Vidrio del aviso: el icono de reserva puede quedar en 1.91:1 (oscuro) / 2.31:1 (claro) sobre escritorios reales; las pruebas solo miden alfa. |
| FULL-19-06 | Baja | Comprobado | Interruptor apagado: knob/track 2.82:1 en oscuro; track/fondo 1.45:1 en claro. |
| FULL-19-07 | Baja | Comprobado | `resolve_theme_for` lee HKCU en cada fotograma de cada vista, incluso con tema explícito. |

---

## FULL-19-01 — El relleno de foco opaco deja el texto de la fila por debajo de 4.5:1

**Severidad:** Alta (navegación por teclado). **Tipo:** Comprobado.

**Dónde:**
- `src/settings_view.rs:951-953` (`focused_fill` = `palette.focus_fill`).
- `src/settings_view.rs:2416-2418`: `if focused { line = line.fill(focused_fill(palette)); }`.
- `src/settings_view.rs:2445`: `.focus_fill(palette.focus_fill)` en filas interactivas.
- `src/settings_view.rs:2186`: `.focus_fill(palette.focus_fill)` en la barra lateral.
- Texto que queda encima: etiqueta `palette.text` (`:2466-2473`), descripción
  `palette.text_secondary` (`:2478-2486`), icono `text_secondary` (`:2491-2495`),
  valor estático `text_secondary` (`:2671-2677`), icono de acento del apartado
  activo (`:2227-2231`).
- Tokens: `src/panel_theme.rs:202` (oscuro, `mix(surface, text, 0.25)`) y
  `src/panel_theme.rs:236` (claro, `mix(surface, text, 0.76)`), ambos opacos
  (`panel_theme.rs:468` lo exige).

**Evidencia:** `focus_fill` se pinta como fondo de la fila; los hijos se dibujan
después conservando sus colores. Medido sobre el relleno de foco:

| Contenido | Oscuro | Claro | Mínimo |
|---|---|---|---|
| texto principal (`text`) | **3.28** | 4.58 | 4.5 |
| descripción/valor (`text_secondary`) | **1.78** | **1.89** | 4.5 |
| texto deshabilitado (`text_tertiary`) | **1.36** | **1.40** | 4.5 |
| icono de acento del apartado activo | **1.31** | **1.47** | 3.0 |

La prueba existente `focus_fill_contrasts_on_settings_surfaces_in_both_themes`
(`src/settings_view.rs:4580-4608`) solo mide `focus_fill` contra los fondos
(≥3:1), que sí cumple; no mide texto sobre `focus_fill`. `panel_theme.rs:465-482`
hace lo mismo a nivel de paleta.

**Propuesta:** al enfocar, no sustituir el fondo por un token opaco: o bien
bajar el relleno a un tinte translúcido y añadir un contorno de 1 px con
`palette.focus` (≥3:1 ya comprobado), o bien cambiar también las tintas de la
fila enfocada a colores medidos contra `focus_fill`. En cualquier caso, ampliar
la prueba para que exija 4.5:1 al texto (principal y secundario) y 3:1 a los
iconos **sobre** `focus_fill`, no solo al relleno contra el fondo.

---

## FULL-19-02 — `accent` como tinta e icono no cumple en el tema oscuro

**Severidad:** Media (legibilidad; solo tema oscuro). **Tipo:** Comprobado.

**Dónde:**
- Texto en acento:
  - `src/view.rs:535-540` (contador del HUD, 10 px).
  - `src/panel_view.rs:171-180` (insignia de acento del panel, 10.5 px).
  - `src/settings_view.rs:1973-1986` (valor elegido y check del desplegable).
  - `src/settings_view.rs:2689-2717` (valor y chevrón del desplegable abierto).
  - `src/settings_view.rs:2793-2795` (pista «capturando» del atajo).
- Iconos en acento:
  - `src/panel_view.rs:401` (aviso de Impr Pant).
  - `src/panel_view.rs:569-570` (estado vacío).
  - `src/settings_view.rs:2227-2231` (apartado activo).
- Tokens: `src/panel_theme.rs:194` (`accent` oscuro `#2D6BD8`) y
  `src/panel_theme.rs:227` (`accent` claro `#1C64D2`).
- Cobertura actual: `panel_theme.rs:405-417` solo compara `accent`/`accent_hover`
  contra `on_accent`; ningún test mide acento como texto sobre superficie o
  tinte. THEME-CONTRAST-01 ya anotó parte de esto como «fuera del encargo»
  (`docs/swarm/reports/THEME-CONTRAST-01.md:60`).

**Evidencia (medido):**

| Par | Oscuro | Claro | Mínimo |
|---|---|---|---|
| `accent` / `surface` (valor elegido) | **3.19** | 5.11 | 4.5 |
| `accent` / `card_fill` (pista capturando) | **2.95** | 5.24 | 4.5 |
| `accent` / tinte de acento 12 % sobre tarjeta | **2.39** | 4.73 | 4.5 |
| `accent` / tinte 16 % sobre ventana (insignias HUD/panel) | **2.59** | 4.64 | 4.5 |
| `accent` / tinte 12 % sobre tira vacía | **2.66** | 4.72 | 3.0 (icono) |
| `accent` / tinte 10 % (icono de Impr Pant) | **2.61** | 4.70 | 3.0 (icono) |
| `accent` / tinte 16 % (icono de apartado activo) | **2.36** | 4.45 | 3.0 (icono) |

Es la misma clase de fallo que THEME-CONTRAST-01 resolvió por contrato para las
etiquetas de botón: la tinta sobre su propio tinte no puede llegar al mínimo
conservando la identidad del color.

**Propuesta:** separar el acento de relleno del acento de tinta: un token
`accent_text` (o reutilizar `text`/`on_accent`) para texto e iconos sobre
superficies y tintes oscuros, medido a ≥4.5:1 (texto) y ≥3:1 (icono), y dejar
`accent` solo para rellenos. Añadir esos pares a las pruebas de
`panel_theme` y a las de las vistas que pintan las insignias.

---

## FULL-19-03 — La ventana fijada (`pin`) ignora el tema guardado

**Severidad:** Media (inconsistencia visible). **Tipo:** Comprobado.

**Dónde:** `src/pin.rs:435-436`:
`let theme = tok::theme(cx.system_dark());`. El estado `Pin`
(`src/pin.rs:320-326`) no tiene campo de tema ni acceso a `Preferences`, y
`pin_runtime::pinned_window_with` (`src/pin_runtime.rs:232-250`) no aplica
`set_color_scheme` a la ventana. THEME-SYS-01 ya lo dejó documentado como fuera
de alcance (`docs/swarm/reports/THEME-SYS-01.md:178-180`).

**Evidencia:** con preferencia **Claro** y SO oscuro, el pin se pinta oscuro
(usa `cx.system_dark()`); con preferencia **Oscuro** y SO claro, se pinta claro.
Además usa la paleta `tok` de Rune, no `panel_theme`, así que tampoco comparte
los tokens medidos del resto de la app. Es la única vista que no delega en
`settings::resolve_theme_for`.

**Propuesta:** pasar `Theme` (o `Preferences`) a `Pin`/`pinned_window` desde
`ui.rs` y resolver con `settings::resolve_theme_for(theme, cx.system_dark())`;
si se migra a `panel_theme`, mejor todavía. Añadir una prueba headless con los
tres temas y los dos valores del sistema, como ya tienen galería/aviso.

---

## FULL-19-04 — Sospecha: el marco de un tema explícito puede perderse al cambiar el tema del SO

**Severidad:** Media. **Tipo:** Sospecha (no verificable en `src/`).

**Dónde:** `src/ui.rs:1319-1336` (aplica `theme_scheme` por ventana) y
`src/ui.rs:3939/3957/3975/3999` (esquema inicial en `on_created`).

**Evidencia:** THEME-SYS-01 documenta, citando el código de Rune/winit, que
`Window::set_theme` solo llama a `try_theme` y **no** actualiza
`preferred_theme`, y que `WM_SETTINGCHANGE` ignora la ventana solo si
`preferred_theme` es `Some` (`docs/swarm/reports/THEME-SYS-01.md:38-42`). Si
`WindowHandle::set_color_scheme(Light)` no fija `preferred_theme`, un cambio de
tema de Windows mientras la app corre podría repintar el marco con el tema del
SO aunque el contenido siga forzado a Claro/Oscuro: reaparecería el «oscuro por
dentro y claro por fuera», en la dirección contraria. No lo puedo confirmar en
esta revisión porque el código de Rune/winit está fuera del alcance permitido
(`src/`, `docs/`, `packaging/`).

**Propuesta:** verificar en la revisión de Rune si `set_color_scheme` fija o no
`preferred_theme`; si no lo fija, reaplicar el esquema en `ThemeChanged` (o
fijarlo una vez en las opciones de creación de la ventana) y añadir una prueba
de regresión. Para una prueba manual, usar un perfil temporal
(`LOCALAPPDATA` redirigido + `preferences.json` temporal), nunca preferencias ni
registro reales.

---

## FULL-19-05 — Vidrio del aviso: el icono de reserva puede quedar por debajo de 3:1 y no se mide

**Severidad:** Baja. **Tipo:** Comprobado (medición sobre tokens).

**Dónde:** `src/toast.rs:1275-1281` (`glass_fill`) y `src/toast.rs:1345-1353`
(el icono de advertencia con `p.text_tertiary` se pinta cuando no hay miniatura).
Las pruebas del vidrio (`src/toast.rs:2659-2706`) solo exigen alfa entre 0 y 1,
que sea translúcido y que no sea una caja blanca opaca; no miden contraste.

**Evidencia:** el vidrio de la tarjeta de captura es translúcido (alfa 100/255
en oscuro, 120/255 en claro) y compone con el escritorio real. Medido:

| Escritorio detrás | Icono `text_tertiary`/vidrio, oscuro | Icono, claro | Mínimo |
|---|---|---|---|
| blanco | **1.91** | 4.96 | 3.0 |
| gris (#808080) | **1.57** | **2.88** | 3.0 |
| negro | 3.45 | **2.31** | 3.0 |
| azul medio | **2.17** | **2.59** | 3.0 |

La tarjeta de texto está mejor: su vidrio es alfa 225/232 y `p.text` mide
5.22:1 en el peor caso (escritorio blanco, tema oscuro), así que la frase se
lee; el problema es el icono de reserva y los bordes finos sobre escritorios
extremos.

**Propuesta:** respaldar el icono con una superficie opaca del tema (p. ej.
`p.surface` o el mismo vidrio de mensaje) o elegir una tinta medida contra el
peor caso; añadir una prueba de contraste con los tokens del vidrio compuestos
sobre blanco/negro/gris, no solo de alfa.

---

## FULL-19-06 — Interruptor apagado: knob y track por debajo de 3:1

**Severidad:** Baja. **Tipo:** Comprobado.

**Dónde:** `src/settings_view.rs:2760-2778` (track
`mix(surface, text_tertiary, 0.35)` apagado; knob `text_secondary` apagado,
`on_accent` encendido).

**Evidencia:** knob apagado contra su track: **2.82** en oscuro (mínimo 3.0 para
componente de interfaz, WCAG 1.4.11), 4.75 en claro. Track apagado contra la
tarjeta: 3.09 en oscuro pero **1.45** en claro (el límite del control casi no se
distingue en claro). Encendido knob blanco/acento: 4.99 oscuro / 5.52 claro.

**Propuesta:** oscurecer el track o aclarar el knob en oscuro (≥3:1), y dar al
track claro un borde o tono que lo separe de la tarjeta. TGL-01 solo cubrió el
orden del knob, no el contraste.

---

## FULL-19-07 — Lectura del registro en cada fotograma aunque el tema sea explícito

**Severidad:** Baja (rendimiento). **Tipo:** Comprobado (código).

**Dónde:** `src/settings.rs:1521-1525`:
`resolve_theme_for` llama siempre a `platform::system_theme_dark`, y
`platform.rs:704-710` lee HKCU (`RegGetValueW`) en producción. Los llamadores
están en `panel_view.rs:597`, `view.rs:495`, `gallery.rs:725`, `toast.rs:1427` y
`settings_view.rs:1872`; es decir, una lectura por vista y fotograma (hasta 5
ventanas), incluso con `Theme::Light`/`Theme::Dark`, donde el valor se descarta
en `theme_is_dark` (`settings.rs:1464-1470`).

**Evidencia:** la evaluación del argumento es anticipada: `resolve_theme` recibe
`system_theme_dark(...)` ya leído antes de decidir si el tema lo necesita. Ya
está anotado como pendiente en `THEME-SYS-01.md:175-177`.

**Propuesta:** leer el registro solo si `theme == Theme::System` (corto
circuito en `resolve_theme_for`) y, si el perfilado lo pide, cachear el valor
invalidándolo con `ThemeChanged`. Las pruebas siguen siendo inyectables porque
`read_apps_use_light_theme` no existe con `cfg(test)`.

---

## Lo que se comprobó correcto

- **Una sola decisión:** panel, HUD, galería, aviso y Ajustes delegan en
  `settings::resolve_theme_for` (`settings.rs:1521`); no queda ningún `match`
  de `Theme::System` para oscuro/claro fuera de `settings.rs` (salvo el índice
  del desplegable, `settings.rs:1044-1048`).
- **Marco por ventana:** `sync_hud` (`ui.rs:1319-1336`) aplica
  `WindowHandle::set_color_scheme` a panel, HUD, galería, aviso y Ajustes; no
  hay `AppHandle::set_color_scheme` en `src/`. Claro/Oscuro fuerzan el marco
  (`theme_scheme`, `settings.rs:1497-1503`) y Sistema se deja en `System` para
  seguir al SO.
- **Fuente del tema del SO:** `apps_use_light_theme_is_dark` (0 = oscuro) y
  `system_theme_dark` con `RegGetValueW` de solo lectura; en pruebas nunca se
  toca el registro real (`platform.rs:694-742`, tests en `:876-890`).
- **Pares de texto de la paleta que sí cumplen** (medidos): `text`/`window_opaque`
  16.00 (oscuro) y 16.61 (claro); `text_secondary`/`window_opaque` 8.69 / 6.87;
  `text_tertiary`/`window_opaque` 6.65 / 5.08; `text_tertiary`/`card_fill`
  5.28 / 4.99; `on_accent`/`accent` 4.99 / 5.52.
- **Marco de título frente a contenido en Ajustes:** el marco nativo se pinta con
  el esquema decidido y el cliente con `palette.surface`; no hay costura de tema
  entre ambos (las capturas de THEME-SYS-01 lo muestran).

## Límites de esta revisión

- No se ejecutó la app ni las pruebas: los ratios se calculan sobre las
  constantes del código; una medición en pantalla (175 %, fondos reales) sigue
  pendiente.
- El código de Rune/winit no está en el alcance permitido, así que
  FULL-19-04 queda como sospecha razonada a partir de lo documentado en
  THEME-SYS-01.
- `pin.rs` usa la paleta `tok` de Rune: su contraste no se mide aquí, solo su
  fuente de tema.
