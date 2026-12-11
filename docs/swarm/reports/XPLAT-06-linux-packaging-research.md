# XPLAT-06 · Empaquetado e instalación en Linux

- **Fecha:** 2026-12-11
- **Encargo:** decidir cómo empaquetar e instalar Capturador en Linux, con hechos concretos (versiones, licencias, mantenimiento, si la herramienta corre en Windows o exige Linux).
- **Alcance:** solo investigación de lectura. No se modificó código ni configuración; el único artefacto escrito es este informe.
- **Repositorio:** `C:\Users\Usuario\Desktop\capturador` (commit base `fc3c72e`, 2026-12-11).
- **Contexto leído:** `Cargo.toml`, `packaging/` (instalador Inno Setup y documentación), `docs/swarm/reports/XPLAT-00-rune.md`, `docs/linux-validacion.md`, `docs/investigacion.md`, `docs/instalador.md`, `README.md`, `.github/workflows/ci.yml`, `src/platform/linux/lifecycle.rs`, `src/startup.rs`.
- **Documentación externa consultada:** crates.io, README de cada herramienta, `docs.appimage.org`, `docs.flatpak.org`, `flatpak.github.io/xdg-desktop-portal`, `snapcraft.io`, `packages.debian.org`. Las versiones son las publicadas a fecha de hoy.

---

## Resumen ejecutivo

1. **Recomendación principal: `.deb` + AppImage + tarball `.tar.gz`.** El `.deb` es el formato natural para el público documentado hoy (el README ya da instrucciones `apt` de Debian/Ubuntu); el AppImage da instalación sin repositorio y sin sandbox, que es lo que mejor encaja con una app de captura de pantalla, atajos globales y bandeja; el tarball es el comodín de CI y de usuarios avanzados. El `.rpm` es barato de añadir después con `cargo-generate-rpm`. Flatpak es la mejor opción *sandboxed* a largo plazo, pero exige trabajo de portales y no compensa antes de que la captura Wayland exista. Snap no lo recomiendo ahora.
2. **El empaquetado real exige Linux.** Los metadatos, plantillas, iconos y scripts se pueden preparar hoy desde Windows, pero el binario Linux se compila en Linux (o WSL2), y `cargo-deb` no soporta Windows como host, el AppImage de `cargo-packager` descarga y ejecuta `linuxdeploy` (AppImage de Linux), `flatpak-builder` y `snapcraft` son Linux. La vía práctica es un job añadido al CI existente (`ubuntu-latest` ya está en la matriz `cross-check`).
3. **Faltan tres insumos que bloquean un paquete publicable:** no hay licencia declarada (un `.deb`/AppStream/Flatpak no se pueden publicar legalmente sin ella), no hay icono de marca en `packaging/`, y las rutas de datos de la app aún esperan `%LOCALAPPDATA%` en varios módulos (documentado en `docs/linux-validacion.md`). Además, las ventanas no fijan `app_id`, así que el `.desktop` no coincidiría con el `app_id` de Wayland hasta que se llame a `rune::set_app_id("com.capturador.Capturador")`.
4. **Las dependencias runtime se derivan, no se adivinan.** Las confirmadas por Rune son `libxkbcommon0` y `libwayland-client0` (dlopen), más las que enlace el binario (se verán con `dpkg-shlibdeps`/`ldd`) y Vulkan en tiempo de ejecución. Los portales, `zenity` y los drivers Vulkan son *Recommends*, no *Depends* duros.
5. **Firma:** para un proyecto local/offline sin autoactualización, no hace falta repositorio apt firmado. Basta GitHub Releases + `SHA256SUMS` (opcionalmente firmado con GPG). Un repositorio apt/rpm firmado solo tiene sentido cuando se quiera `apt upgrade`/`dnf upgrade` automático.

---

## 1. Formatos de distribución

### 1.1 Tabla comparativa

| Formato | Quién lo consume | Instalación / desinstalación | Integración de escritorio | Sandbox | Firma / repositorio | Esfuerzo inicial | Mantenimiento | ¿Se puede generar desde Windows? |
|---|---|---|---|---|---|---|---|---|
| `.deb` | Debian, Ubuntu, Mint, Pop!_OS, elementary, Zorin… | `sudo apt install ./x.deb`; desinstalar `sudo apt remove capturador` | Nativa: `/usr/bin`, `.desktop`, iconos hicolor, metainfo, `/usr/share/doc` | No | El paquete no va firmado; el repo apt firma `Release`/`InRelease` | Bajo | Bajo | No como build real (cargo-deb: host Unix); metadatos sí |
| `.rpm` | Fedora, RHEL, CentOS Stream, Rocky, Alma, openSUSE | `sudo dnf install ./x.rpm`; `sudo dnf remove capturador` | Nativa, igual que `.deb` | No | RPM firmable (`rpm --addsign`); repo con `repomd.xml.asc` | Bajo | Bajo | No documentado (WSL/CI); metadatos sí |
| AppImage | Cualquier distro x86_64/arm64 con glibc compatible | Descargar, `chmod +x`, ejecutar; desinstalar = borrar el archivo | Limitada: `.desktop` e icono dentro del AppDir; requiere AppImageLauncher/appimaged o entrada manual | No | Firma GPG opcional embebida; normalmente solo `SHA256SUMS` | Medio | Medio | No (appimagetool/linuxdeploy son AppImages de Linux) |
| Flatpak | Cualquier distro con Flatpak; Flathub | `flatpak install x.flatpak` / `flatpak uninstall` | Automática por el export del manifiesto (`.desktop`, icono, metainfo) | **Sí** (bubblewrap + portales) | Repo ostree firmado con GPG; Flathub firma | Alto | Medio-alto | No (`flatpak-builder` es Linux) |
| Snap | Ubuntu y otras con snapd | `sudo snap install capturador`; `sudo snap remove` | Parcial: `.desktop` del snap; bandeja problemática | **Sí** (strict/classic) | La Snap Store firma; `--dangerous` para local | Alto | Alto | Solo build en WSL; no se puede ejecutar el snap en WSL |
| Tarball `.tar.gz` | Usuarios avanzados, CI, cualquier distro | Extraer; ejecutar; desinstalar = borrar | Ninguna por defecto; se puede incluir un `.desktop` para instalar a mano | No | `SHA256SUMS` (+ `.asc` si se firma) | Muy bajo | Muy bajo | Estructura sí; el binario Linux no |

### 1.2 `.deb`

- **Quién lo consume:** Debian y sus derivadas (Ubuntu, Linux Mint, Pop!_OS, elementary, Zorin, Kali…). Es el formato que encaja con la documentación Linux actual del repo (requisitos en `apt`).
- **Instalación:** doble clic en la app de software o `sudo apt install ./Capturador-0.1.0-amd64.deb`; `apt` resuelve dependencias. Desinstalación por `apt remove capturador` (los datos del usuario en `~/.config`/`~/.local/share` no se borran salvo `--purge` y solo si el paquete los declara como conffiles, cosa que no debe hacer).
- **Integración:** la mejor del lote. El paquete instala:
  - `/usr/bin/capturador`
  - `/usr/share/applications/com.capturador.Capturador.desktop`
  - `/usr/share/icons/hicolor/{48x48,64x64,128x128,256x256,512x512}/apps/com.capturador.Capturador.png` (y/o `scalable/apps/….svg`)
  - `/usr/share/metainfo/com.capturador.Capturador.metainfo.xml` (visible en GNOME Software / KDE Discover)
  - `/usr/share/doc/capturador/copyright` (obligatorio por Debian Policy; hoy no hay licencia que poner) y avisos de terceros.
- **Sandbox:** ninguno. La captura X11, los grabs, la bandeja SNI y el portal funcionan como con el binario suelto. Es una ventaja para Capturador hoy.
- **Firma/repositorio:** un `.deb` suelto no se verifica criptográficamente; `apt` solo verifica los índices de un repositorio. Para `apt upgrade` hay que mantener un repo (reprepro/aptly + `Release.gpg`/`InRelease`). Para Releases basta el checksum.
- **Esfuerzo:** bajo. `cargo-deb` lee `Cargo.toml` y genera el paquete; los assets (desktop, iconos, metainfo, copyright) se declaran en `[package.metadata.deb]`.

### 1.3 `.rpm`

- **Quién lo consume:** Fedora, RHEL, CentOS Stream, Rocky, Alma, openSUSE, Oracle Linux.
- **Instalación:** `sudo dnf install ./Capturador-0.1.0-1.x86_64.rpm` (o `rpm -i`, que no resuelve dependencias). Desinstalación `sudo dnf remove capturador`.
- **Integración:** igual de nativa que `.deb` (mismas rutas FHS).
- **Sandbox:** ninguno.
- **Firma/repo:** RPM admite firma GPG por paquete (`rpm --addsign`, o `cargo generate-rpm --signing_key`). Un repo `createrepo_c` debe firmar `repomd.xml`. Para publicar en Releases no hace falta.
- **Esfuerzo:** bajo si ya existe el CI del `.deb`: `cargo-generate-rpm` usa una tabla `[package.metadata.generate-rpm]` análoga. Es el tercer formato más barato, pero no hay evidencia de usuarios Fedora del proyecto; lo dejaría como paso posterior.

### 1.4 AppImage

- **Quién lo consume:** cualquier distro, sin repositorio. Es el “.exe portable” de Linux.
- **Instalación:** descargar, `chmod +x`, ejecutar. No hay instalador ni desinstalador; se borra el archivo. La integración (menú, icono) la hacen herramientas externas (AppImageLauncher, `appimaged`, o crear un `.desktop` a mano).
- **Integración:** dentro del AppDir van `AppRun`, `*.desktop`, icono y metainfo; el usuario ve la app en el menú solo si integra el AppImage. El `Exec=` del `.desktop` embebido no siempre resuelve sin reescritura por la herramienta de integración.
- **Sandbox:** **no**. Es exactamente el binario más las librerías que decidas empaquetar. Para Capturador esto significa que la captura X11, los atajos globales X11, la bandeja y el portapapeles se comportan como en una instalación normal. Es su gran ventaja frente a Flatpak/Snap en esta etapa.
- **Firma:** AppImage permite firma GPG embebida (`appimagetool --sign`), pero casi nadie la verifica. En la práctica se publica `SHA256SUMS`.
- **Límites concretos:** necesita FUSE para montarse; en Ubuntu 24.04 no viene `libfuse2` por defecto (el paquete es `libfuse2t64`) y hay que usar `--appimage-extract-and-run` o instalarlo. No resuelve dependencias: hay que documentar `libxkbcommon0`, `libwayland-client0`, Vulkan, etc. La compatibilidad hacia atrás depende de la glibc con la que se compile (ver §6.5).
- **Esfuerzo:** medio. Hay que curar el AppDir, la exclusion list (no empaquetar libc, libGL, libvulkan ni drivers), probar en varias distros y aceptar que no hay “instalación” real.

### 1.5 Flatpak

- **Quién lo consume:** cualquier distro con Flatpak; Flathub es la tienda de facto. Es el formato sandboxed con mejor integración de escritorio.
- **Instalación:** `flatpak install flathub com.capturador.Capturador` (si se publica) o `flatpak install ./Capturador-0.1.0.flatpak`; desinstalación `flatpak uninstall`. Los datos quedan en `~/.var/app/com.capturador.Capturador`.
- **Integración:** el manifiesto exporta `.desktop`, iconos y metainfo automáticamente. Es la mejor integración después de `.deb`/`.rpm`.
- **Sandbox y permisos:** por defecto no hay acceso a X11, ni a la mayor parte del bus de sesión, ni a la red, ni a PulseAudio; se concede en `finish-args`. Para Capturador hace falta valorar:
  - `--socket=wayland` y `--socket=fallback-x11` (o `--socket=x11` si se necesita XWayland even en sesión Wayland para el overlay; decisión abierta, §6.5).
  - `--share=ipc` (suele ser necesario para X11).
  - `--device=dri` para Vulkan/GPU.
  - `--filesystem=xdg-pictures` (o portal FileChooser para guardar).
  - `--talk-name=org.kde.StatusNotifierWatcher` para la bandeja: **no existe portal de StatusNotifierItem** (issue flatpak/xdg-desktop-portal#266 abierto desde 2018). En GNOME además no hay host de bandeja sin extensión.
  - **Captura de pantalla:** en Wayland se hace por `org.freedesktop.portal.Screenshot` (funciona dentro de Flatpak porque el portal vive fuera del sandbox). En X11, con `--socket=x11`, la captura XGetImage funciona.
  - **Atajos globales:** por `org.freedesktop.portal.GlobalShortcuts`; solo lo implementan algunos escritorios (KDE y Hyprland confirmados; GNOME y wlroots iban por detrás). El usuario puede tener que aceptar o cambiar el atajo.
  - **Portapapeles:** funciona con los sockets Wayland/X11; no necesita portal. Persistir tras cerrar la app depende de un clipboard manager del escritorio.
  - **Autoarranque:** el código actual (`src/startup.rs`) escribe `~/.config/autostart/capturador.desktop`, que dentro del sandbox es invisible para el escritorio. En Flatpak hay que usar el portal `Background`; es un cambio de código, no solo de manifiesto.
  - **Impr Pant:** no aplica; lo gestiona el escritorio, igual que fuera del sandbox.
- **Firma/repo:** el repo ostree se firma con GPG; Flathub firma las builds que publica. Un `.flatpak` de un solo archivo puede ir sin firmar.
- **Esfuerzo/mantenimiento:** alto. Manifiesto, `cargo-sources.json` (Rune es dependencia git: hay que vendorizar), runtime que actualizar, portales que probar, bandeja con workaround, y revisión de Flathub si se publica. Merece la pena cuando la captura Wayland y el autoarranque por portal estén resueltos.

### 1.6 Snap

- **Quién lo consume:** Ubuntu y distros con snapd; la Snap Store.
- **Instalación:** `sudo snap install capturador`; desinstalación `sudo snap remove capturador`.
- **Integración:** el snap puede incluir `.desktop` e icono, pero la bandeja SNI no tiene plug estándar y es frágil (evidencia: pérdida del icono de bandeja de Slack en KDE tras una actualización del snap).
- **Sandbox:** confinement `strict` con interfaces (`x11`, `wayland`, `desktop`, `home`, `removable-media`, `audio-playback`…). Bajo X11, el plug `x11` da acceso completo a X11 (captura y grabs). En Wayland, portales a través de `desktop`. Las herramientas de captura suelen pedir **classic confinement** porque los grabs y el overlay completo no encajan bien en strict; conseguir strict con revisión de la Store es incierto.
- **Firma/repo:** la Snap Store firma; para local se instala con `snap install --dangerous x.snap`.
- **Esfuerzo/mantenimiento:** alto (snapcraft.yaml, base, plugs, revisión de la Store, bandeja). Además `snapcraft` se puede ejecutar en WSL pero **los snaps no se pueden instalar ni ejecutar en WSL**, así que la validación exige una máquina Linux.
- **Conclusión:** no lo recomiendo para esta etapa; es el formato con más fricción para una app que necesita grabs y bandeja.

### 1.7 Tarball genérico

- **Quién lo consume:** usuarios avanzados, CI, y cualquier distro sin paquete.
- **Instalación:** extraer en `~` o `/opt` y ejecutar `./capturador`; opcionalmente un `install.sh` que copie binario, `.desktop` e iconos a `~/.local/share`. Desinstalación manual.
- **Integración:** ninguna por defecto; se puede incluir un `.desktop` para que el usuario lo copie.
- **Sandbox:** no.
- **Firma:** `SHA256SUMS` y, si se quiere, `.asc` de los checksums.
- **Esfuerzo/mantenimiento:** mínimo. Útil como artefacto de CI y como fallback cuando el `.deb` no resuelve dependencias en una distro rara.

---

## 2. Herramientas Rust

### 2.1 Tabla

| Herramienta | Versión (2026-12-11) | Licencia | Genera | ¿Corre en Windows? | Metadatos que lee | Límites |
|---|---|---|---|---|---|---|
| `cargo-deb` | **3.8.0** (2026-09-01) | MIT | `.deb` | **No soportado**: el README documenta «any unix-like host, including macOS» | Campos de `Cargo.toml` (`name`, `version`, `license`, `description`, `readme`, `homepage`/`repository`) y `[package.metadata.deb]` | Sin firma de repo; los assets (desktop, iconos, metainfo) se declaran a mano; `dpkg-shlibdeps` solo está en Debian/Ubuntu |
| `cargo-generate-rpm` | **0.21.1** (2026-10-17) | MIT | `.rpm` | No documentado (Rust puro, sin `rpmbuild`); usar WSL/CI | `[package.metadata.generate-rpm]` (`assets`, `requires`, `recommends`, `license` con fallback a `package.license`) | No compila el binario ni hace `strip`; `find-requires` de RPM solo existe en sistemas RPM |
| `cargo-packager` | **0.11.8** (2025-11-27) | MIT OR Apache-2.0 | Linux: `.deb`, `.AppImage`, pacman; Windows: NSIS/MSI; macOS: `.app`/`.dmg` | Los formatos Linux exigen host Linux | `[package.metadata.packager]` o `Packager.toml`/`packager.json` | AppImage descarga y ejecuta `linuxdeploy` y su plugin (AppImages de Linux); el propio fuente comenta que esa ruta es incompatible con compilación cruzada. Sin RPM |
| `cargo-bundle` | **0.12.0** (2026-09-20) | MIT OR Apache-2.0 | `.app`/`.ipa`, `.deb` y `.AppImage`, `.msi` (experimental) | Depende del bundle; los de Linux exigen Linux | Campos de Cargo y `[package.metadata.bundle]` | Menos maduro que cargo-deb; sin RPM; la ruta macOS es la histórica |
| `linuxdeploy` + `appimagetool` | releases continuas | MIT (linuxdeploy; AppImageKit es software libre del proyecto AppImage) | AppDir → AppImage | **No**: ambos son AppImages ejecutables solo en Linux (WSL sirve) | No lee Cargo.toml: hay que preparar AppDir, `.desktop`, icono y metainfo | No resuelve dependencias por sí solo; hay que curar exclusiones y probar distros |
| `flatpak-builder` | 1.x (proyecto Flatpak) | LGPL-2.1 | build Flatpak, repo, `.flatpak` | **No**: es Linux (bubblewrap, namespaces) | Manifiesto JSON/YAML propio; no lee Cargo.toml | Hay que vendorizar crates (Rune es git); runtime que mantener; build lento |
| `snapcraft` (referencia) | actual | GPL-3.0 | `.snap` | Solo en WSL, y no se puede ejecutar el snap allí | `snapcraft.yaml` | Confinement, revisión de la Store, bandeja |

> Nota: el encargo decía «cargo-bundle (no Linux)». Eso ya no es exacto: la versión 0.12.0 documenta `.deb` y `.AppImage` para Linux, además de `.app`/`.ipa` y `.msi` experimental. Aun así, no lo elegiría frente a `cargo-deb` por madurez y separación de responsabilidades.

### 2.2 `cargo-deb`

- Crea un `.deb` binario a partir del proyecto Cargo sin depender de `debhelper`.
- Requiere Rust 1.85+ para la versión 3.8.0; `dpkg`, `dpkg-dev` y `liblzma-dev` son opcionales (para detección de dependencias y compresión).
- Si no se define `depends`, lo genera automáticamente con `dpkg-shlibdeps` **solo en un host Debian/Ubuntu**; en otro host hay que declararlas. Se puede mezclar: `depends = "$auto, libxkbcommon0, libwayland-client0"`.
- `assets` es la lista de archivos instalados: el prefijo `target/release/` se sustituye por el target real incluso con `--target`.
- Soporta `variants`, `changelog`, `maintainer-scripts` y símbolos de depuración separados. No gestiona repositorios ni firma.

### 2.3 `cargo-generate-rpm`

- Genera el `.rpm` con el crate `rpm`, sin `rpmbuild` ni spec.
- `--target`/`--target-dir`/`--profile` funcionan como en Cargo; el binario Linux debe existir ya.
- Admite `requires`, `recommends`, `suggests`, `conflicts`, `obsoletes`, `provides`; el `license` cae a `package.license`; los assets se declaran igual que en cargo-deb.
- Puede firmar el paquete con `--signing_key`.
- No compila ni hace `strip`: hay que ejecutar `cargo build --release` y `strip` antes.

### 2.4 `cargo-packager`

- Herramienta de CrabNebula (antes Tauri) en *public preview*; empaqueta binarios y también ofrece auto-updater.
- En Linux produce `.deb`, `.AppImage` y paquetes Pacman; en Windows NSIS/MSI y en macOS `.app`/`.dmg`.
- Configuración en `Packager.toml`/`packager.json` o `[package.metadata.packager]`: producto, identificador, iconos, categoría, formatos, archivos extra.
- **El AppImage no es multiplataforma:** `crates/packager/src/package/appimage/mod.rs` descarga `AppRun`, `linuxdeploy-*.AppImage` y `linuxdeploy-plugin-appimage.AppImage`, los ejecuta y usa `std::os::unix::fs::PermissionsExt`. El propio código comenta que es incompatible con compilación cruzada.
- Útil si se quiere una sola herramienta para Windows y Linux, pero hoy el proyecto ya tiene Inno Setup en Windows; para Linux preferiría `cargo-deb` + un script de AppImage, más explícitos.

### 2.5 `cargo-bundle`

- Genera bundles por SO: `.app`/`.ipa`, `.deb`/`.AppImage`, `.msi` experimental.
- Configuración en `[package.metadata.bundle]` (nombre, icono, identificador, categoría, recursos, scripts `.deb`).
- No hay soporte RPM. Es una alternativa monolítica; cargo-deb está más especializado y documentado para Debian.

### 2.6 `linuxdeploy` + `appimagetool`

- `linuxdeploy` prepara un AppDir (binario, librerías, plugins opcionales); `appimagetool` convierte el AppDir en AppImage. Ambos son AppImages de Linux.
- El AppDir es una estructura de ficheros estándar (`AppRun`, `.desktop`, `usr/bin`, `usr/share/icons`, `usr/share/metainfo`); se puede *ensamblar* desde Windows, pero **no se puede ejecutar `appimagetool` en Windows**.
- Ventaja: control total y buenos resultados con apps no-GTK/Qt. Desventaja: hay que mantener la lista de exclusiones y probar FUSE/`--appimage-extract-and-run`.

### 2.7 `flatpak-builder` (y `snapcraft`)

- `flatpak-builder` solo funciona en Linux (necesita namespaces y bubblewrap). En Windows solo cabe WSL2 o una VM Linux.
- El manifiesto describe runtime, SDK, módulos y `finish-args`; las fuentes Rust se vendorizan (`cargo vendor`) y se listan en `cargo-sources.json` (generado con `flatpak-cargo-generator`). Rune, al ser una dependencia git, también acaba en el vendor si se genera desde un checkout con red.
- `snapcraft` puede ejecutarse en WSL para construir, pero un snap no se puede instalar ni ejecutar en WSL; la validación siempre es en Linux real.

### 2.8 Qué se puede ejecutar hoy en Windows

| Acción | Windows nativo | WSL2 | CI Linux |
|---|---|---|---|
| Editar `Cargo.toml` con metadatos deb/rpm/packager | Sí | Sí | Sí |
| Crear `.desktop`, metainfo, manifiestos, iconos | Sí | Sí | Sí |
| Compilar el binario Linux | No (falla en build scripts C: `psm`, `blake3`) | Sí | Sí |
| `cargo deb` | **No soportado** | Sí | Sí |
| `cargo generate-rpm` | No documentado | Probable | Sí |
| `appimagetool` / `linuxdeploy` | No | Sí | Sí |
| `flatpak-builder` | No | Sí (WSL2) | Sí |
| `snapcraft` | No | Solo build | Sí (y ejecución real en máquina) |
| Probar el paquete instalado | No | Limitado (WSLg no representa X11/Wayland real) | Sí con VM/contenedor |

---

## 3. Dependencias runtime en Linux

### 3.1 Cómo derivarlas (y por qué no listarlas a mano)

Del informe `XPLAT-00-rune.md`:

- Rune carga con `dlopen` `libxkbcommon.so.0` y `libwayland-client.so.0`: no hay enlace, así que `dpkg-shlibdeps` **no las detecta**. Hay que añadirlas a mano.
- Vulkan (`libvulkan.so.1`) también se carga en runtime (ash/libloading): no aparece en `ldd`. Hay que declararla a mano.
- x11rb usa `dl-libxcb`: `libxcb.so.1` tampoco es un enlace directo.
- El resto de librerías enlazadas sí las detecta `dpkg-shlibdeps` en un runner Debian/Ubuntu; en otro host hay que declararlas.

Regla práctica: en CI Ubuntu, `depends = "$auto"` y añadir solo las dlopen (`libxkbcommon0`, `libwayland-client0`, `libvulkan1`). Después, `ldd target/release/capturador` y `dpkg -I paquete.deb` para revisar el resultado real.

### 3.2 Tabla esperada (Debian/Ubuntu)

| Paquete | Qué aporta | Clasificación | Evidencia |
|---|---|---|---|
| `libxkbcommon0` | `libxkbcommon.so.0` (teclado) | **Depends** | Confirmado por Rune (dlopen) |
| `libwayland-client0` | `libwayland-client.so.0` | **Depends** | Confirmado por Rune (dlopen) |
| `libvulkan1` | `libvulkan.so.1` | **Depends** (o Recommends si se acepta CPU fallback) | Cargada en runtime; Rune documenta Vulkan |
| `libxkbcommon-x11-0` | xkbcommon sobre X11 | **Depends** si se usa X11 | Guía Linux de Rune (`libxkbcommon-x11-0` para X11/Xvfb) |
| `libx11-6`, `libxcb1`, `libxcursor1`, `libxrandr2`, `libxi6` | X11 (winit/x11rb dlopen) | **Depends** para X11 (o `$auto` si quedan enlazadas) | Código Linux de Rune usa X11; winit x11-dl |
| `libwayland-cursor0`, `libwayland-egl1` | Wayland (cursor/EGL) | **Depends** si `ldd` las pide | winit/sctk en Wayland |
| `libfontconfig1` | Fontconfig | **Depends** si `ldd` la pide | La guía Linux la instala como `-dev`; confirmar `ldd` |
| `libgl1` / `libegl1` | GL/EGL (fallback) | **Depends** si `ldd` los pide | No confirmado |
| `libc6`, `libgcc-s1` | glibc/gcc | **Depends** automáticas | `dpkg-shlibdeps` |
| `mesa-vulkan-drivers` | ICD Vulkan (Intel/AMD/lavapipe) | **Recommends** | Rune CI lo instala; en NVIDIA lo aporta el driver |
| `xdg-desktop-portal` | Frontend de portales | **Recommends** (Depends en Wayland para diálogos/atajos) | Rune lo exige para FileChooser/GlobalShortcuts |
| `xdg-desktop-portal-gtk` \| `xdg-desktop-portal-kde` \| `xdg-desktop-portal-wlr` | Backend del portal | **Recommends** (alternativas) | Depende del escritorio |
| `zenity` \| `kdialog` | `MessageDialog` | **Recommends** | Rune usa zenity/kdialog |
| `dbus-user-session` | Bus de sesión | **Recommends** | Normalmente ya está
| `fonts-dejavu-core` | Fuentes base | **Recommends** | Evita una sesión sin fuentes
| `hicolor-icon-theme` | Tema de iconos base | **Recommends** | Los iconos van a hicolor
| `at-spi2-core` | Accesibilidad AT-SPI | **Recommends** | Rune con feature `accessibility`
| `libdbus-1-3` | libdbus | **Solo si `ldd` la pide** | zbus es Rust puro; la guía la instala como `-dev` «probar y ajustar»
| `xdg-utils` | `xdg-open` | **Suggests** | Solo si se abre carpeta/URL

### 3.3 Portales y escritorio

- Los portales que puede usar Capturador: **FileChooser** (guardar/abrir carpeta), **GlobalShortcuts** (Wayland), **Screenshot** (captura Wayland, cuando exista), **Background** (autoarranque dentro de Flatpak/Snap) y **Settings** (tema/acento, ya usado por Rune).
- Sin backend del portal no hay diálogo nativo ni atajos en Wayland. En GNOME el backend es `xdg-desktop-portal-gnome` (o `-gtk`), en KDE `-kde`, en wlroots `-wlr`/`-hyprland`.
- Bandeja: no es un paquete; requiere un host StatusNotifierItem (KDE, XFCE, waybar, la mayoría de barras; GNOME necesita extensión).
- `zenity`: solo para el diálogo de error de instancia única / mensajes; sin él, el mensaje va a stderr.

### 3.4 X11 vs Wayland

- **X11:** todo el stack de captura XGetImage, grabs de teclado, override-redirect y bandeja es accesible; el escritorio aporta el X server. Es la vía validable primero.
- **Wayland:** sin captura nativa propia hoy; el plan es el portal Screenshot. Sin posicionamiento de toplevel, sin observación global del puntero, sin exclusión de captura; atajos por portal. El paquete no cambia eso, pero sí conviene declarar `xdg-desktop-portal` como dependencia en Wayland.
- No empaquetar `xvfb` ni `dbus-x11` como dependencias de runtime: son de pruebas (van en CI).

### 3.5 Equivalencias Fedora/Arch (orientativas)

| Debian/Ubuntu | Fedora | Arch |
|---|---|---|
| `libxkbcommon0` | `libxkbcommon` | `libxkbcommon` |
| `libwayland-client0` | `wayland-libs-client` | `wayland` |
| `libvulkan1` | `vulkan-loader` | `vulkan-icd-loader` |
| `mesa-vulkan-drivers` | `mesa-vulkan-drivers` | `mesa` (o `vulkan-radeon`, `vulkan-intel`) |
| `libfontconfig1` | `fontconfig` | `fontconfig` |
| `xdg-desktop-portal` | `xdg-desktop-portal` | `xdg-desktop-portal` |
| `xdg-desktop-portal-gtk` | `xdg-desktop-portal-gtk` | `xdg-desktop-portal-gtk` |
| `zenity` | `zenity` | `zenity` |
| `dbus-user-session` | `dbus-daemon` | `dbus` |
| `at-spi2-core` | `at-spi2-core` | `at-spi2-core` |

Los nombres cambian entre versiones y distros; hay que confirmarlos con `dnf search`/`pacman -Ss` en el runner correspondiente.

---

## 4. Versión y metadatos

### 4.1 Versión desde una única fuente

- La fuente única es `Cargo.toml` (`version = "0.1.0"`). Hoy el `.iss` de Windows la repite en `#define AppVersion`; `packaging/README.md` ya lo documenta como deuda.
- `cargo-deb`, `cargo-generate-rpm` y `cargo-packager` la leen de Cargo directamente: no hay que duplicarla.
- Los ficheros que no la leen (`.desktop`, `metainfo.xml`, manifiesto Flatpak, nombre del AppImage/tarball) no deberían hardcodearla: o no llevan versión (el `.desktop` puede omitirla), o se generan con un script a partir de `cargo metadata --no-deps --format-version 1` (`jq -r '.packages[0].version'` en Linux; `ConvertFrom-Json` en PowerShell). En AppStream `<releases>` es opcional; se puede generar al hacer release.
- Versión Debian: `0.1.0-1` (upstream + revisión). Versión RPM: `0.1.0-1` (`Release: 1`).

### 4.2 Licencia

- **No hay licencia declarada** ni en `Cargo.toml` ni en un `LICENSE` en la raíz; el README lo dice explícitamente («No license has been declared for this project yet»). Por defecto eso significa copyright total: terceros no pueden redistribuir ni derivar, y un `.deb`/Flatpak/AppImage público no se podría publicar legalmente.
- Recomendación: elegir una licencia antes de publicar el primer paquete Linux. Opciones razonables:
  - **MIT** (o `MIT OR Apache-2.0`): es la más simple para una app de usuario, coincide con la de Rune (MIT) y no impone obligaciones al instalador.
  - **GPL-3.0-or-later**: si se quiere copyleft (coherente con algunas referencias del mundo de captura, pero no obliga haber copiado código de ellas).
- Pasos concretos: añadir `LICENSE` en la raíz, `license = "MIT"` (o la elegida) en `Cargo.toml`, actualizar el README y el `copyright` del paquete Debian. El metainfo AppStream exige `<project_license>` con el SPDX elegido.

### 4.3 Maintainer y contacto

- No hay datos de contacto en `Cargo.toml` ni en `packaging/`. El remoto git es `https://github.com/javicordero/capturador.git` y el README enlaza a `javicordero` en GitHub/X/LinkedIn.
- Usar en los metadatos: **`Javier Cordero <javicordero@users.noreply.github.com>`** (Debian exige un email con formato `Nombre <correo>`; el noreply de GitHub es un placeholder correcto hasta que se publique una dirección real). Homepage: `https://github.com/javicordero/capturador`.

### 4.4 Categoría y keywords

- `.desktop`: `Categories=Graphics;Utility;`, `Keywords=screenshot;capture;screen;clipboard;image;` (con `;` final).
- Sección Debian: `graphics` (o `x11` si se prefiere integración de escritorio); prioridad `optional`.
- RPM: `Group: Applications/Multimedia` (opcional en Fedora moderno).
- AppStream: `<categories><category>Graphics</category></categories>`, `<keywords><keyword>screenshot</keyword><keyword>screen capture</keyword><keyword>clipboard</keyword></keywords>`.
- Cargo (crates.io): `keywords = ["screenshot", "capture", "clipboard", "x11", "wayland"]`, `categories = ["graphics", "gui"]` (las categorías de Cargo son las de crates.io, no las de escritorio).

### 4.5 Iconos existentes

- **No hay icono de marca en el repositorio.** `packaging/README.md` lo confirma: el instalador de Windows usa el icono genérico del ejecutable porque no hay `.ico`.
- En `packaging/` solo hay textos y licencias; los PNG de `docs/capturas/` son capturas de pantalla de la UI, no iconos.
- Para Linux hace falta un icono cuadrado, legible a 16×16, con transparencia, que no sea texto:
  - `packaging/linux/icons/hicolor/scalable/apps/com.capturador.Capturador.svg`
  - `packaging/linux/icons/hicolor/{128x128,256x256,512x512}/apps/com.capturador.Capturador.png`
  - Mínimo recomendado: SVG escalable + 256×256 PNG (AppStream y Flathub piden al menos 128/256).
- Es el mismo activo que luego servirá para el `.ico` de Windows.

### 4.6 `app_id` y `.desktop` id

- `src/platform/linux/lifecycle.rs` define `APP_ID = "com.capturador.Capturador"` y lo usa `rune::single_instance`.
- Pero **ninguna ventana llama hoy a `.app_id(...)` ni a `rune::set_app_id(...)`** (grep en `src`: solo aparece en `lifecycle.rs`). En Wayland el `app_id` por defecto no será `com.capturador.Capturador`, así que el `.desktop` no se asociaría a la ventana.
- Acción de port necesaria antes de empaquetar: `rune::set_app_id("com.capturador.Capturador")` al arrancar (Rune expone `rune::set_app_id` y `WindowSpec::app_id`).
- Convención: `.desktop` = `com.capturador.Capturador.desktop`, metainfo = `com.capturador.Capturador.metainfo.xml`, Flatpak = `com.capturador.Capturador`, icono = `com.capturador.Capturador.{svg,png}`.

### 4.7 Ejemplos concretos

`.desktop`:

```ini
[Desktop Entry]
Type=Application
Name=Capturador
GenericName=Screenshot Tool
Comment=Capture more. Save when you're ready.
Exec=capturador
Icon=com.capturador.Capturador
Terminal=false
Categories=Graphics;Utility;
Keywords=screenshot;capture;screen;clipboard;image;
StartupNotify=true
StartupWMClass=com.capturador.Capturador
```

`metainfo.xml` (resumen; `project_license` requiere la licencia real):

```xml
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>com.capturador.Capturador</id>
  <name>Capturador</name>
  <summary>Take screenshots and organize them in batches</summary>
  <metadata_license>CC0-1.0</metadata_license>
  <project_license>MIT</project_license>
  <developer id="github.com.javicordero">
    <name>Javier Cordero</name>
  </developer>
  <description>
    <p>Capture regions, windows or monitors, keep them in a session, and copy, combine or save them when you are ready.</p>
  </description>
  <launchable type="desktop-id">com.capturador.Capturador.desktop</launchable>
  <url type="homepage">https://github.com/javicordero/capturador</url>
  <categories><category>Graphics</category></categories>
  <keywords><keyword>screenshot</keyword><keyword>capture</keyword><keyword>clipboard</keyword></keywords>
  <content_rating type="oars-1.1"/>
</component>
```

Metadatos Debian (`Cargo.toml`, futuro cambio):

```toml
[package.metadata.deb]
maintainer = "Javier Cordero <javicordero@users.noreply.github.com>"
section = "graphics"
priority = "optional"
depends = "$auto, libxkbcommon0, libwayland-client0, libvulkan1"
recommends = "mesa-vulkan-drivers, xdg-desktop-portal, zenity"
assets = [
  ["target/release/capturador", "usr/bin/", "755"],
  ["packaging/linux/com.capturador.Capturador.desktop", "usr/share/applications/", "644"],
  ["packaging/linux/icons/hicolor/256x256/apps/com.capturador.Capturador.png", "usr/share/icons/hicolor/256x256/apps/", "644"],
  ["packaging/linux/com.capturador.Capturador.metainfo.xml", "usr/share/metainfo/", "644"],
  ["packaging/TERCEROS.txt", "usr/share/doc/capturador/", "644"],
]
```

Metadatos RPM (`Cargo.toml` o `--metadata-overwrite`):

```toml
[package.metadata.generate-rpm]
assets = [
  { source = "target/release/capturador", dest = "/usr/bin/capturador", mode = "755" },
  { source = "packaging/linux/com.capturador.Capturador.desktop", dest = "/usr/share/applications/", mode = "644" },
]
[package.metadata.generate-rpm.requires]
"libxkbcommon" = "*"
"wayland-libs-client" = "*"
```

(En RPM es preferible requerir el soname `libxkbcommon.so.0()(64bit)` si el paquete que lo aporta declara ese Provides; hay que probarlo en Fedora.)

---

## 5. Firma GPG y distribución

### 5.1 Qué firma cada formato

| Formato | Firma del artefacto | Firma del repositorio | Quién verifica |
|---|---|---|---|
| `.deb` | No existe firma por paquete | `apt` verifica `InRelease`/`Release.gpg` del repo | `apt` solo con repo |
| `.rpm` | Sí, `rpm --addsign` (cargo-generate-rpm puede con `--signing_key`) | `repomd.xml.asc` | `dnf`/`rpm` según configuración |
| AppImage | GPG embebida opcional (`appimagetool --sign`) | No aplica | Nadie por defecto; el usuario tendría que extraer y verificar |
| Flatpak | El bundle puede ir sin firma | Repo ostree firmado con GPG | `flatpak` verifica el remoto |
| Snap | La Store firma | La Store | snapd |
| Tarball | `.asc` del checksum si se publica | No aplica | El usuario, manualmente |

### 5.2 Qué hace falta para un repositorio apt

1. Clave GPG dedicada (`gpg --full-generate-key`), publicar la clave pública.
2. Árbol `pool/` con los `.deb`, `dists/stable/main/binary-amd64/Packages(.gz)`.
3. `Release` con hashes y `InRelease`/`Release.gpg`.
4. Instalación por el usuario: clave en `/etc/apt/keyrings/capturador.gpg` y línea `deb [signed-by=...] https://... stable main`.
5. Hosting (GitHub Pages sirve) y regenerar índices en cada release.

Es mantenimiento real y solo compensa si se quiere `apt upgrade`. Sin autoactualización en la app, no lo veo necesario en esta fase.

### 5.3 Qué es razonable para un proyecto local/offline

- **Ahora:** GitHub Releases con los artefactos y un `SHA256SUMS`. Opcionalmente firmar el fichero de checksums con GPG y publicar `SHA256SUMS.asc` (cualquiera puede verificar sin infraestructura).
- **Cuando haya usuarios y actualizaciones:** repositorio apt firmado (y quizá rpm) o Flathub.
- **Nunca** depender de red en la app: Capturador no comprueba versiones ni telemetría; el paquete tampoco debe añadir un daemon de actualización.
- La clave GPG no va al repositorio; se documenta su huella en `SECURITY.md` o en el README.

---

## 6. Recomendación y plan

### 6.1 Formatos priorizados

1. **`.deb` (prioridad 1).** Encaja con el público documentado (Debian/Ubuntu; el README ya habla de `apt`), da la mejor integración de escritorio y la generación es sencilla con `cargo-deb`. Además permite declarar dependencias de sistema, que en Capturador importan (X11, Wayland, Vulkan, portales).
2. **AppImage (prioridad 2).** Instalación sin repositorio para cualquier distro y, sobre todo, **sin sandbox**: la captura X11, los atajos globales y la bandeja funcionan igual que en una instalación nativa. Es el formato que más gente podrá probar sin que se rompan las funciones que definen la app.
3. **Tarball `.tar.gz` (prioridad 3).** Coste casi cero, útil para CI, para usuarios avanzados y como fallback si el AppImage falla por FUSE.

**Después (no ahora):**

- **`.rpm`:** barato de añadir con `cargo-generate-rpm` cuando haya un usuario Fedora o se quiera cubrir RHEL/openSUSE. No lo pondría en la primera entrega.
- **Flatpak:** la mejor opción sandboxed a medio plazo, pero requiere resolver antes: captura Wayland por portal, atajos GlobalShortcuts en más escritorios, bandeja sin portal SNI (workaround), autoarranque por portal Background y un manifiesto con Rune vendorizado. Esfuerzo alto hoy.
- **Snap:** descartado por ahora (strict confinement, grabs, bandeja, Store, imposibilidad de probar en WSL).

### 6.2 Desde Windows ya / Linux CI / usuario

| Ya desde Windows (metadatos y scripts) | Exige runner Linux (CI) | Debe validar el usuario en su Linux |
|---|---|---|
| `.desktop`, `metainfo.xml`, iconos SVG/PNG (cuando exista el de marca) | Compilar el binario Linux (`cargo build --release --locked`) | Instalar el `.deb` con `apt` y ver dependencias reales |
| `[package.metadata.deb]` y `[package.metadata.generate-rpm]` | `cargo deb` (con `dpkg-shlibdeps`) | Que abre el panel, la bandeja y los atajos (`Ctrl+Alt+C`, no Impr Pant) |
| `build-deb.sh`, `build-appimage.sh`, `build-tarball.sh` | `cargo generate-rpm` | Guardar captura, diálogo portal, portapapeles |
| Workflow `.github/workflows/linux-release.yml` | Ensamblar AppDir + `appimagetool` | Captura (hoy error explícito esperado) |
| Documentación de instalación y checksums | `lintian`, `rpmlint`, `appstreamcli validate`, `desktop-file-validate` | Autoarranque XDG, instancia única, desinstalación |
| Tabla de dependencias y copyright | Smoke test de instalación en contenedor Ubuntu | X11 y Wayland, GNOME y KDE, DPI/monitores |

### 6.3 Plan por pasos con archivos concretos

**Fase A · Metadatos ahora (Windows, sin tocar código en esta tarea):**

1. `packaging/linux/com.capturador.Capturador.desktop` (contenido de §4.7).
2. `packaging/linux/com.capturador.Capturador.metainfo.xml`.
3. `packaging/linux/icons/hicolor/scalable/apps/com.capturador.Capturador.svg` + `{128,256,512}x{...}/apps/….png` — **pendiente del icono de marca**.
4. `packaging/linux/README.md` (convenciones, cómo construir, qué valida cada herramienta).
5. `packaging/linux/copyright` (licencia propia + terceros; hoy bloqueado por §4.2) reutilizando `packaging/TERCEROS.txt` y `packaging/licenses/`.
6. Editar `Cargo.toml`: `description`, `license`, `authors`, `homepage`, `repository`, `keywords`, `categories`, `[package.metadata.deb]` (y RPM cuando toque). **No hacerlo en esta tarea**: es solo investigación.
7. `packaging/linux/build-deb.sh`, `build-rpm.sh`, `build-appimage.sh`, `build-tarball.sh` (bash, ejecutables en CI).

**Fase B · CI Linux:**

8. `.github/workflows/linux-release.yml` (o ampliar `ci.yml`) con job `linux-package` en `ubuntu-latest` (o `ubuntu-22.04`/contenedor para glibc base):
   - instalar `build-essential pkg-config git libxkbcommon-dev libwayland-dev libvulkan1 mesa-vulkan-drivers libfontconfig1-dev xdg-desktop-portal xdg-desktop-portal-gtk zenity dpkg-dev rpm` (según lo que se construya);
   - `cargo build --release --locked`;
   - `cargo deb --no-build` / `cargo generate-rpm` / script AppImage / tarball;
   - validar `appstreamcli validate`, `desktop-file-validate`, `lintian`, `rpmlint`;
   - subir artefactos y `SHA256SUMS`.
9. Job de pruebas Linux (opcional pero recomendado): `dbus-run-session -- xvfb-run -a cargo test --locked` con `mesa-vulkan-drivers` (lavapipe), como ya insinúa `docs/linux-validacion.md`.
10. Smoke test del `.deb` en contenedor Ubuntu: `apt install ./x.deb`, ejecutar `xvfb-run -a timeout 15 capturador` (o `--help`) y desinstalar; comprobar que `~/.config/capturador` sobrevive.

**Fase C · Validación real del usuario:**

11. `docs/swarm/reports/LINUX-USER-VALIDATION.md` con la plantilla de `docs/linux-validacion.md` §6: distro, kernel, sesión X11/Wayland, escritorio, host de bandeja, backend de portales, DPI, GPU.
12. Probar `.deb` en Ubuntu 24.04 (X11 y Wayland) y AppImage en Fedora/Arch si se puede.
13. Comprobar: arranque, panel, bandeja, atajos, guardado por portal, portapapeles, autoarranque, instancia única, desinstalación sin borrar datos.

**Fase D · Después:**

14. RPM si hay demanda: `[package.metadata.generate-rpm]` + step de CI.
15. Flatpak cuando la captura Wayland y los portales estén resueltos: `packaging/linux/flatpak/com.capturador.Capturador.yml` + `cargo-sources.json`.
16. Snap solo si se pide y la Store lo acepta.

### 6.4 Criterios de aceptación del primer paquete

- `dpkg-deb -c` muestra solo las rutas previstas (binario, desktop, iconos, metainfo, copyright).
- `sudo apt install ./x.deb` resuelve dependencias en un Ubuntu limpio (o documenta exactamente lo que falta).
- `desktop-file-validate` y `appstreamcli validate` sin errores; `lintian` sin errores.
- La app arranca en X11 con el entorno del escritorio; el panel aparece; la bandeja aparece si hay host; `Ctrl+Alt+C` se registra.
- Guardar una captura abre el portal FileChooser y escribe el PNG.
- `apt remove capturador` deja intactos los datos del usuario.
- `SHA256SUMS` publicado junto a los artefactos.

### 6.5 Riesgos y decisiones pendientes

| Riesgo/decisión | Detalle | Propuesta |
|---|---|---|
| Licencia | Sin licencia no hay distribución legal | Decidir MIT (simple) o GPL-3.0 antes de publicar |
| Icono | No existe activo de marca | Crear SVG + PNGs; reutilizar para `.ico` de Windows |
| `app_id` | Hoy las ventanas no fijan `com.capturador.Capturador` | Llamar a `rune::set_app_id` al arrancar |
| Rutas XDG | Preferencias/lote/historial aún esperan `%LOCALAPPDATA%` | Terminar el port antes de dar el paquete por usable |
| glibc base | Compilar en Ubuntu 24.04 exige glibc ≥ 2.39 | Compilar en contenedor Ubuntu 22.04 (glibc 2.35) o documentar el mínimo |
| FUSE | Ubuntu 24.04 no trae `libfuse2` | Documentar `libfuse2t64` o `--appimage-extract-and-run` |
| Plataforma de captura | X11 hoy; Wayland pendiente | Empaquetar para X11 primero, portal después |
| Bandeja en GNOME | Sin host SNI | Documentar extensión; no es un fallo del paquete |
| Impr Pant | El escritorio la gestiona | No portar la lógica del instalador Windows; atajo alternativo por defecto |
| Arquitectura | Solo x86_64 al principio | aarch64 cuando haya runner o cross validado |
| Repositorio apt | Mantenimiento real | Empezar con Releases + checksums |

---

## Anexo · Fuentes

Locales:

- `Cargo.toml`, `packaging/capturador.iss`, `packaging/README.md`, `packaging/TERCEROS.txt`, `packaging/licenses/`
- `docs/swarm/reports/XPLAT-00-rune.md` (dependencias Linux de Rune)
- `docs/linux-validacion.md`, `docs/instalador.md`, `docs/investigacion.md`, `README.md`
- `src/platform/linux/lifecycle.rs` (`APP_ID`), `src/startup.rs` (autoarranque XDG), `.github/workflows/ci.yml`

Externas (consultadas el 2026-12-11):

- crates.io: <https://crates.io/crates/cargo-deb> (3.8.0), <https://crates.io/crates/cargo-generate-rpm> (0.21.1), <https://crates.io/crates/cargo-packager> (0.11.8), <https://crates.io/crates/cargo-bundle> (0.12.0)
- cargo-deb README (host Unix, `[package.metadata.deb]`, cross-compilation): <https://github.com/kornelski/cargo-deb>
- cargo-generate-rpm README: <https://github.com/cat-in-136/cargo-generate-rpm>
- cargo-packager (AppImage usa linuxdeploy; formatos por SO): <https://github.com/crabnebula-dev/cargo-packager> y <https://docs.crabnebula.dev/packager/>
- cargo-bundle: <https://github.com/burtonageo/cargo-bundle>
- AppImage: <https://docs.appimage.org/packaging-guide/manual.html>, <https://docs.appimage.org/introduction/software-overview.html>
- Flatpak: <https://docs.flatpak.org/en/latest/sandbox-permissions.html>, <https://docs.flatpak.org/en/latest/manifests.html>
- XDG Desktop Portal (Screenshot, GlobalShortcuts, Background): <https://flatpak.github.io/xdg-desktop-portal/docs/>
- Snapcraft (build en Windows/WSL): <https://snapcraft.io/docs/build-on-windows>
- Nombres de paquetes Debian: <https://packages.debian.org/search?searchon=names>