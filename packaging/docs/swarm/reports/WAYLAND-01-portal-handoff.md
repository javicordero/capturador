# Captura en Wayland: portal pendiente (handoff para implementar)

**Fecha:** 2026-12-12
**Commit de referencia:** `780f283`
**Entorno donde se observó:** Arch Linux, KDE Plasma 6.8.4 en Wayland
(`XDG_SESSION_TYPE=wayland`, `WAYLAND_DISPLAY=wayland-1`, XWayland en
`DISPLAY=:0`), Rust 1.100.1, Capturador 0.1.0 instalado por usuario desde el
tarball (`~/.local`).
**Autor:** sesión de validación en el escritorio del usuario.
**Estado:** diagnóstico cerrado; **no se ha modificado código**.

Este documento existe para que otra IA pueda implementar la captura en Wayland
sin repetir la investigación. Incluye evidencia, el diseño ya escrito en el
repo, comandos reproducibles, criterios de aceptación, riesgos y los huecos
restantes para el objetivo «funcionar en cualquier Linux desde cero».

---

## 1. Síntoma

En una sesión Wayland, al capturar (atajo o acción del panel) la app muestra:

> La captura de pantalla en Wayland necesita el portal
> `org.freedesktop.portal.Screenshot`, que todavía no está implementado; no se
> simula la captura.

No es un cuelgue ni un fallo de instalación: es el límite declarado por el
código.

## 2. El límite está en el código, a propósito

| Dónde | Qué hace |
|---|---|
| `src/platform/capture/linux/wayland.rs:13` | Constante `LIMITS` con el mensaje exacto. |
| `src/platform/capture/linux/wayland.rs:26-33` | `capture()` y `select_region()` devuelven `Err(LIMITS)` siempre. Nunca `Ok(None)` (que significaría cancelación del usuario). |
| `src/platform/capture/linux/wayland.rs:50-63` | Tests que **exigen** ese error nombrando el portal. Si se implementa el portal, estos tests hay que reescribirlos. |
| `src/platform/capture/linux/mod.rs:57-70` | Dispatch por sesión: Wayland → `wayland.rs`; resto → `x11.rs`. |
| `src/platform/linux/capabilities.rs:23-24` y `:81-82` | `capture`/`window_capture` = `true` en X11 y `false` en Wayland. |
| `src/platform/session.rs` | Detección: `CAPTURADOR_TEST_SESSION` (test) > `XDG_SESSION_TYPE` > `WAYLAND_DISPLAY` > `DISPLAY`. |

Prueba de que no hay cliente del portal:

```bash
grep -rn "org.freedesktop.portal" src/    # solo comentarios en wayland.rs y mod.rs
grep -n 'zbus\|ashpd' Cargo.toml          # ninguna dependencia directa
```

`zbus 5.19.0` y `zvariant 5.15.1` **ya están en `Cargo.lock`** (los usa Rune),
así que no hace falta una versión nueva; sí declararlos como dependencia
directa si se usan (o adoptar `ashpd`, que el diseño pospone: ver
`XPLAT-03` §5).

## 3. No es un problema del entorno

En esta máquina el portal **existe, corre y expone Screenshot**:

```text
xdg-desktop-portal 1.22.1-2
xdg-desktop-portal-kde 6.8.4-1
xdg-desktop-portal.service            active
plasma-xdg-desktop-portal-kde.service active

busctl --user introspect org.freedesktop.portal.Desktop \
  /org/freedesktop/portal/desktop | grep -i screenshot
→ org.freedesktop.portal.Screenshot
→ .Screenshot  method  sa{sv}  o
```

`/usr/share/xdg-desktop-portal/portals/kde.portal` incluye
`org.freedesktop.impl.portal.Screenshot` con `UseIn=KDE`.

Conclusión: la dependencia externa está; lo que falta es el cliente en
Capturador. Por eso el mensaje dice «todavía no está implementado».

## 4. Qué falta implementar (diseño ya escrito)

El diseño está en
`docs/swarm/reports/XPLAT-04-linux-impl-plan.md` §C.4.2 (líneas ~270-320) y
`XPLAT-03-linux-macos-design.md` (líneas 139-151, 295, 319). Resumen:

1. **Llamada** (`zbus::blocking`):
   - `Connection::session()`.
   - Objeto `/org/freedesktop/portal/desktop`, interfaz
     `org.freedesktop.portal.Screenshot`, método
     `Screenshot(parent_window: &str, options: a{sv}) -> ObjectPath`.
   - `parent_window`: cadena vacía si no se puede componer el handle
     `xdg-foreign` de la ventana de Rune.
2. **Carrera de respuesta (crítica):** suscribirse a
   `org.freedesktop.portal.Request::Response(u response, a{sv} results)`
   **antes** de llamar, a la ruta esperada
   `/org/freedesktop/portal/desktop/request/{sender}/{token}`, con `sender`
   sin `:` y `.`→`_`. El portal responde rápido y se pierde si se escucha
   después.
3. **Respuesta:**
   - `response == 0`: éxito; leer `results["uri"]` (`s`, `file://…`) y
     decodificar `%20` y similares; abrir el PNG con `image` (ya es
     dependencia).
   - `response == 1`: cancelado por el usuario → `Ok(None)`.
   - `response == 2` u otro: `Err` con el mensaje del portal.
4. **Modos** (degradaciones honestas):
   - `Region` → `interactive=true`.
   - `Desktop` → `interactive=false` (escritorio completo).
   - `Monitor`/`Primary` → `interactive=false`; el portal entrega el
     escritorio completo, no el monitor elegido: recortar usando la geometría
     X11/RandR **no aplica en Wayland**; documentar el degradado o pedir al
     usuario un recorte.
   - `Window` → `Err("La captura de ventana no está disponible en Wayland.")`
     (no hay lista de ventanas).
5. **Sin portal / D-Bus caído:** `Err` explicativo (no pánico, no captura
   falsa). Valorar degradar `capabilities().capture` en runtime si la conexión
   falla, como propone XPLAT-04 §C.9.
6. **Pruebas sin D-Bus:** crear `capture/linux/portal_wire.rs` (o similar) con
   helpers puros: construir opciones, calcular la ruta de request esperada,
   parsear `file://` con escapes, interpretar `Response`/resultados. Los
   valores `zvariant` se construyen a mano, como indica XPLAT-04 §C.8.
7. **Limpieza:** el portal escribe un PNG temporal; decidir si se copia al
   lote y se borra el original (hoy no existe esa ruta).

## 5. Cómo investigar y verificar (comandos)

```bash
# 1) Sesión y entorno
echo "$XDG_SESSION_TYPE $XDG_CURRENT_DESKTOP $WAYLAND_DISPLAY $DISPLAY"
systemctl --user list-units --no-pager | grep -i portal

# 2) Portal y backend
pacman -Q xdg-desktop-portal xdg-desktop-portal-kde
busctl --user introspect org.freedesktop.portal.Desktop \
  /org/freedesktop/portal/desktop | grep -i screenshot
cat /usr/share/xdg-desktop-portal/portals/kde.portal

# 3) Probar el portal a mano (crea un PNG; no toca Capturador)
gdbus call --session --dest org.freedesktop.portal.Desktop \
  --object-path /org/freedesktop/portal/desktop \
  --method org.freedesktop.portal.Screenshot.Screenshot "" "{}"
# Devuelve un ObjectPath de request; la respuesta llega por señal.
# En otra terminal: gdbus monitor --session --dest org.freedesktop.portal.Desktop
# Si gdbus rechaza el diccionario vacío, usar @a{sv} {}.
# En KDE puede pedir permiso o mostrar diálogo: es el comportamiento esperado.

# 4) Forzar el dispatch (solo prueba; no es solución)
CAPTURADOR_TEST_SESSION=wayland cargo run --locked   # límite actual
CAPTURADOR_TEST_SESSION=x11 cargo run --locked       # OJO: en Wayland solo
#   captura lo que XWayland compone; no ve ventanas Wayland nativas.

# 5) Suite
cargo test --locked
```

**Matriz mínima de validación manual:** KDE Wayland, GNOME Wayland y un
compositor wlroots (sway). En los tres: portal presente, permiso/diálogo,
región interactiva, escritorio completo y cancelación. GNOME no tiene
layer-shell, así que el overlay propio no es opción allí.

## 6. Criterios de aceptación propuestos

- [ ] `capture()` en Wayland usa el portal y devuelve un `Region` real; ningún
      modo finge una captura.
- [ ] `Region` abre la selección interactiva del portal; cancelar → `Ok(None)`.
- [ ] `Desktop` captura el escritorio completo.
- [ ] `Monitor`/`Primary` tienen comportamiento documentado (degradado
      explícito o recorte si se decide).
- [ ] `Window` devuelve error honesto.
- [ ] Sin portal: `Err` explicativo; la UI lo muestra igual que hoy.
- [ ] La respuesta del portal no se pierde (suscripción antes de llamar) y se
      verifica con pruebas puras del cálculo de ruta/token y del parseo de URI.
- [ ] `capabilities()` coherente (estático o sondeado).
- [ ] Tests actualizados (los de `wayland.rs` hoy exigen el `Err`).
- [ ] README y `docs/linux-validacion.md` dejan de decir «portal pendiente».

## 7. Riesgos y decisiones abiertas

- **Carrera Request/Response** (la más probable de romper en producción).
- **Permisos:** algunos backends muestran diálogo o exigen interacción aunque
  `interactive=false`; no anunciar éxito sin comprobar la respuesta.
- **Multi-monitor y DPI:** el portal puede devolver el escritorio completo o
  la salida enfocada; no hay RandR en Wayland. Decidir recorte o degradado.
- **Portal ausente o D-Bus sin sesión** (SSH, TTY): error claro.
- **Archivos temporales:** el portal deja un PNG; decidir copia/borrado.
- **Sandbox (Flatpak):** el portal es la vía correcta, pero requiere que el
  `app_id` coincida y que el manifiesto declare el portal; hoy Flatpak está
  bloqueado por esto (ver `packaging/linux/README.md`).
- **zbus vs ashpd:** el diseño pospone `ashpd`; `zbus` ya está en el árbol.
- **Tests actuales:** `wayland_capture_is_an_explicit_error_naming_the_portal`
  debe cambiar de expectativa, no borrarse sin sustituto.

## 8. Huecos para «funcionar en cualquier Linux desde cero»

Objetivo del usuario; el portal es solo una pieza.

| Pieza | Estado | Evidencia / nota |
|---|---|---|
| Captura X11 completa | Implementada | `src/platform/capture/linux/x11.rs` |
| Captura Wayland por portal | **Pendiente** | este documento |
| Selector de ventana en Wayland | No existe en el protocolo | error honesto |
| Overlay de región en Wayland | Pendiente | layer-shell (no hay en GNOME) |
| Atajos globales Wayland | Vía portal GlobalShortcuts de Rune | puede pedir permiso y no garantiza combinación |
| Bandeja | SNI | GNOME requiere extensión |
| Diálogos de fichero | Portal FileChooser (Rune) | necesita portal o zenity/kdialog |
| Paquetes | `.deb`, AppImage, tarball | **faltan RPM, PKGBUILD/Arch y Flatpak**; nada publicado |
| Dependencias por distro | Lista orientativa | README y `docs/linux-validacion.md` §2 |
| Vulkan | Requerido por Rune | aquí faltaba `vulkan-mesa-layers` |
| Sesión X11 | No instalada en esta máquina | `plasma-x11-session` ausente; el login solo ofrece Wayland |

**Definición de hecho razonable para «cualquier Linux»:** (1) portal en
Wayland; (2) paquete por distro o Flatpak funcionando; (3) validación en KDE,
GNOME y sway; (4) dependencias resueltas por el paquete; (5) documentación
pública actualizada.

## 9. Hallazgos colaterales de la instalación (útiles para la otra IA)

1. **El menú no encontraba el programa.** El `.desktop` instalado usa
   `Exec=capturador`, pero en Arch el `PATH` de la sesión KDE no incluye
   `~/.local/bin` (`systemctl --user show-environment`). El instalador
   (`packaging/linux/build-tarball.sh`, bloque `install.sh`) no lo resuelve:
   solo imprime «Add … to PATH».
   - Parche local aplicado (fuera del repo):
     `~/.config/plasma-workspace/env/10-local-bin.sh` con
     `export PATH="$HOME/.local/bin:$PATH"`, más
     `systemctl --user set-environment` y reinicio de
     `plasma-plasmashell.service`.
   - Mejora propuesta: que `install.sh` escriba `Exec` con la ruta absoluta
     del binario, o instale en un directorio que ya esté en `PATH`.
2. **Icono viejo en el menú.** El arte de marca cambió en `50644be`; KDE
   conservaba pixmaps en `~/.cache/plasma_theme_*.kcache` y en `ksycoca6`.
   Los ficheros instalados eran los nuevos (`sha256` idénticos al repo) y el
   icono de ventana (`_NET_WM_ICON`) se verificó **byte a byte** igual al PNG
   del repo. Con caché limpia y plasmashell reiniciado, el menú usa el nuevo.
3. **Dependencias opcionales ausentes en Arch:** `zenity` y `kdialog`
   (diálogos y aviso de instancia única), `xvfb` (tests headless) y
   `vulkan-mesa-layers`. No afectan a este fallo, sí a la experiencia completa.
4. **La app arranca bien** en Wayland y en X11 forzado; no hay pánico ni
   errores en stderr.

## 10. Referencias

- `src/platform/capture/linux/wayland.rs` — límite actual y tests.
- `src/platform/capture/linux/mod.rs` — dispatch por sesión.
- `src/platform/linux/capabilities.rs` — capacidades por sesión.
- `src/platform/session.rs` — detección y `CAPTURADOR_TEST_SESSION`.
- `docs/swarm/reports/XPLAT-04-linux-impl-plan.md` §C.4.2, §C.8, §C.9, §C.10.
- `docs/swarm/reports/XPLAT-03-linux-macos-design.md` — tabla por plataforma.
- `docs/swarm/reports/XPLAT-02-capture-plan.md` — plan de captura.
- `docs/linux-validacion.md` §4.3 — límites esperados en Wayland.
- `README.md:136,157` — estado público (inglés).
- `packaging/linux/README.md` — formatos y bloqueo de Flatpak.

## 11. Estado de verificación

- `cargo test --locked` en Linux: **907 passed, 0 failed** el 2026-12-11 con
  `71e1e4c` (no repetido en `780f283` por esta sesión).
- Instalación por usuario verificada; arranque en Wayland y X11 forzado.
- Portal verificado de forma independiente (`busctl`/paquetes), no invocado
  por la app.
- **No probado:** captura real por portal (no implementada), GNOME, sway,
  multi-monitor Wayland, Flatpak.

## 12. Primeros pasos sugeridos

1. Leer `XPLAT-04` §C.4.2 completo y `XPLAT-03` §5 (dependencias).
2. Añadir `zbus` como dependencia directa (ya está en `Cargo.lock`).
3. Crear helpers puros + tests (sin D-Bus) antes de tocar `wayland.rs`.
4. Implementar `capture()`/`select_region()` con la suscripción previa a
   `Response`.
5. Cambiar los tests de límite por tests de comportamiento y mantener un test
   de «portal ausente = error honesto».
6. Validar a mano en KDE, GNOME y sway; actualizar README y la guía de
   validación.

> Regla del repo: documentación interna en español, commits en inglés y suite
> en verde antes de commitear (ver `AGENTS.md`).
