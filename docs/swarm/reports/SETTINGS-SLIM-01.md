# SETTINGS-SLIM-01 — Adelgazar el menú de Ajustes

Worker: SETTINGS-SLIM-01 · Fecha: 2026-12-09 · Proyecto: Capturador (Windows, Rust 2024)

## Alcance y archivos

- **Editados:** `src/settings.rs`, `src/settings_view.rs`, `src/settings_texts.rs`, `src/i18n.rs`.
- **No editados:** `src/preferences.rs` (no se retiró ningún ajuste: `autosave_folder` y
  `autosave_template` ya estaban retirados con `RETIRED_ROOT_KEYS`), `src/ui.rs`,
  `src/view.rs`, `src/printscreen.rs`, `AGENTS.md`.
- **Informe:** este archivo.

## 1. Inventario previo (vista real, `settings_view`)

Siete apartados. «Cambia» = control que emite una `SettingsAction` o abre un desplegable;
«Informa» = fila estática sin control. Las condicionales van marcadas.

| Sección | Tarjeta | Fila (id) | Qué hace | Clase |
|---|---|---|---|---|
| General | Aplicación | `idioma` | Elige ES/EN (`SetLanguage`) | cambia |
| General | Aplicación | `inicio-sesion` | Interruptor HKCU\...\Run (`SetStartup`) | cambia |
| General | Aplicación | `auto-ocultar` | Interruptor `auto_hide_panel` | cambia |
| General | Datos y estado | `alcance` | Texto «Sin conexión» | informa |
| General | Datos y estado | `restablecer` | Botón `ResetDefaults` | cambia |
| General | Datos y estado | `historial` | Chevron al apartado Historial | duplicada (barra lateral) |
| Apariencia | Tema | `tema` | Oscuro / Claro / Sistema | cambia |
| Atajos | Combinaciones | `capture`, `capture_append`, `session_toggle`, `save_batch` | Capturan cada combinación | cambian |
| Atajos | Combinaciones | `registro` (condicional) | Estado del registro de atajos | informa; duplicado en el modelo de respaldo (`atajos-estado`) |
| Capturas | Captura | `modos` | «Región, ventana, monitor» | informa |
| Capturas | Captura | `formato` | «PNG» | informa |
| Capturas | Captura | `exclusion` | «Activado» | informa |
| Capturas | Impr Pant | `impr-pant` | Estado corto + botón usar/revertir | cambia |
| Capturas | Impr Pant | `impr-pant-confirmar` (condicional) | Pregunta de confirmación | informa |
| Capturas | Impr Pant | `impr-pant-si` (condicional) | Confirma el cambio | cambia |
| Capturas | Impr Pant | `impr-pant-cancelar` (condicional) | Cancela sin escribir | cambia |
| Archivos | Ubicación | `carpeta` | «Carpeta del usuario» | informa |
| Historial | Retención | `retencion-dias`, `retencion-entradas`, `retencion-tamano`, `retencion-conservar` | Límites de retención | cambian |
| Historial | Retención | `limpieza` | «Conservadora» | informa |
| Historial | Copias | `servicio` | «N copias · M elegidas» | informa |
| Historial | Copias | `problemas` | Último estado del historial | informa |
| Historial | Copias | `actualizar` | Botón `RefreshHistory` | cambia |
| Historial | Copias | `vista-previa` | Botón `PreviewHistoryDelete` | cambia |
| Historial | Copias | `confirmar` | Botón `ConfirmHistoryCleanup` | cambia |
| Historial | Copias | `hint-seleccion` | «Panel principal» | informa |
| Privacidad | Datos | `red` | «Ninguna» | informa |
| Privacidad | Datos | `permisos` | «Sin elevación» | informa |

Además, el modelo de filas de respaldo de `settings.rs` (`Settings::rows()`, usado solo
por pruebas headless; la ventana monta `settings_view`) tenía ids extra: `atajos-estado`
(General), `impr-pant-politica`, `impr-pant-sesion` e `impr-pant-atajos` (Capturas),
todos informativos.

**Recuento previo:** 29 filas fijas (+ `registro` y 3 de confirmación condicionales):
19 cambian algo y 13 solo informan; `historial` es navegación duplicada.

## 2. Clasificación y decisión

- **Solo informan y se eliminan (13):** `alcance`, `registro`, `modos`, `formato`,
  `exclusion`, `impr-pant-confirmar`, `carpeta`, `limpieza`, `servicio`, `problemas`,
  `hint-seleccion`, `red`, `permisos`.
  - El estado de atajos y el último estado del historial pasan a **nota de una línea**
    de su tarjeta (junto a los controles que sí cambian); no crean sección.
  - `carpeta` desaparece: no hay ajuste de carpeta que cambiar (la carpeta de datos es
    fija y `autosave_folder` ya está retirado).
- **Duplicadas:** `historial` (chevron) se elimina porque la barra lateral ya navega;
  `registro` y `problemas` repetían estado ya presente en el host; `impr-pant-atajos`
  (solo respaldo) repetía el diagnóstico de Atajos.
- **Se conservan (19 + confirmaciones):** todos los controles que cambian algo.

## 3. Estructura nueva: 4 apartados

`Section::ALL = [General, Apariencia, Capturas, Archivos]`

| Apartado | Tarjetas y filas |
|---|---|
| **General** | Aplicación: `idioma`, `inicio-sesion`, `auto-ocultar`, `restablecer` |
| **Apariencia** | Tema: `tema` |
| **Capturas** | Combinaciones: `capture`, `capture_append`, `session_toggle`, `save_batch` (+ nota de registro si hace falta) · Impr Pant: `impr-pant` (+ `impr-pant-si` y `impr-pant-cancelar` al confirmar) |
| **Archivos e historial** | Retención: `retencion-dias`, `retencion-entradas`, `retencion-tamano`, `retencion-conservar` · Copias: `actualizar`, `vista-previa`, `confirmar` (+ nota con el último estado) |

**Total: 17 filas fijas** (+2 de confirmación de Impr Pant), todas con control
interactivo; ninguna tarjeta ni sección queda vacía. Sin apartados de solo información.

## 4. Ajustes funcionales conservados

Tema, idioma, inicio con Windows, auto-ocultar panel, restablecer valores, los cuatro
atajos, Impr Pant (usar y revertir, con confirmación), los cuatro límites de retención,
actualizar historial, vista previa de borrado y confirmar borrado.

No se retiró ninguna preferencia. La carpeta y la plantilla de nombre ya no existen como
ajustes: `preferences.rs` las retira tolerantemente desde `RETIRED_ROOT_KEYS`
(`autosave_folder`, `autosave_template`), así que no había nada nuevo que migrar.

## 5. Contrato de API (compatibilidad con `ui.rs`)

- Se conservan las variantes `Section::{General, Apariencia, Atajos, Capturas, Archivos,
  Historial, Privacidad}`. Solo las cuatro de `ALL` se pintan en la barra lateral.
- `Section::canonical()` resuelve los alias: `Atajos → Capturas`,
  `Historial → Archivos`, `Privacidad → General`. `show_section`, `open_choice_at` y
  `toggle_choice` los canonicalizan, así que el anfitrión sigue compilando sin cambios:
  - `ui.rs` abre `Historial` desde la bandeja → ve Archivos e historial.
  - `ui.rs` (demo) usa `Apariencia/tema`, `General/idioma` y `Archivos/retencion-dias`,
    que siguen existiendo con el mismo id de fila.
- Ids de fila conservados: `tema`, `idioma`, `retencion-dias` (y el resto de controles).

## 6. Textos y pruebas

- `settings_texts.rs`: 17 claves sin uso retiradas (filas y apartados eliminados) y
  `settings.section.files` pasa a «Archivos e historial» / «Files and history».
- `i18n.rs`: retiradas `settings.section.{history,privacy,shortcuts}` y actualizada la de
  Archivos.
- **Prueba nueva:** `no_section_or_row_without_an_interactive_control_comes_back`:
  falla si un apartado queda vacío, si una tarjeta no tiene filas o si vuelve una fila
  `Control::Static` en cualquiera de los dos idiomas.
- Pruebas actualizadas: inventario por apartado (con comprobación de alias), navegación
  por flechas, notas de estado de atajos, confirmación de Impr Pant, pistas visibles,
  retraducción ES/EN, `sections_wrap_around`, pie de Impr Pant y modelo con estado del
  anfitrión.

## 7. Verificación

Ejecutado en `C:\Users\Usuario\Desktop\capturador`, una compilación a la vez:

| Comando | Resultado |
|---|---|
| `cargo check --locked --tests` | **OK**, exit 0, `Finished` (3,87 s) |
| `cargo test --locked` | **OK: 762 passed; 0 failed; 3 ignored** (2,37 s) |
| `cargo build --locked` | **OK**, exit 0, `Finished dev profile`; `target/debug/capturador.exe` 81 309 184 bytes |

Línea base antes de empezar: 754 pruebas superadas. El total final (+8) incluye la prueba
nueva de este encargo y los cambios concurrentes de otro worker en `ui.rs`/`printscreen.rs`.
No hubo errores transitorios ni «Acceso denegado» al enlazar.

## 8. Pendiente / notas

- El modelo de filas de respaldo de `settings.rs` (`Settings::rows()`, `#[allow(dead_code)]`,
  solo pruebas headless) no se reestructuró: la ventana real monta `settings_view`. Sus
  ids antiguos siguen cubiertos por pruebas y no afectan al menú visible.
- El pie explicativo por apartado (`Section::footnote`) se acortó, pero solo lo usa la
  vista de respaldo; la vista real no pinta pie.
- Nada pendiente de release ni instalador (fuera de alcance).
