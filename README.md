<h1 align="center">Capturador</h1>

<p align="center"><img src="docs/assets/capturador-header-light.png" alt="Capturador" width="88"></p>

<p align="center"><strong>Take three screenshots. Paste them all at once.</strong></p>

<p align="center">Batch screenshots for Linux and Windows · Project #001 in <em>My PC, My Software</em></p>

<p align="center">
  <a href="https://github.com/javicordero/capturador/releases/tag/v1.0.0"><img alt="Linux · 1.0.0" src="https://img.shields.io/badge/Linux-1.0.0-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=linux&amp;logoColor=FF6868"></a>
  <a href="https://github.com/javicordero/capturador/releases/tag/v1.0.0"><img alt="Windows x64 · 1.0.0" src="https://img.shields.io/badge/Windows_x64-1.0.0-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0iI0ZGNjg2OCIgZD0iTTAgMy40NDlMOS43NSAyLjF2OS40NTFIMG0xMC45NDktOS42MDJMMjQgMHYxMS40SDEwLjk0OU0wIDEyLjZoOS43NXY5LjQ1MUwwIDIwLjY5OU0xMC45NDkgMTIuNkgyNFYyNGwtMTIuOS0xLjgwMSIvPjwvc3ZnPg%3D%3D"></a>
  <a href="Cargo.toml"><img alt="Rust + Rune" src="https://img.shields.io/badge/Rust-Rune-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=rust&amp;logoColor=FF6868"></a><br>
  <a href="https://x.com/javicordero_dev"><img alt="X: @javicordero_dev" src="https://img.shields.io/badge/-@javicordero__dev-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=x&amp;logoColor=FF6868"></a>
</p>

<p align="center"><b>English</b> · <a href="README.es.md">Español</a></p>

<p align="center">
  <a href="#my-pc-my-software">The project</a> · <a href="#install-with-ai">Install with AI</a> · <a href="#manual-installation">Manual installation</a>
  · <a href="#highlights">Highlights</a> · <a href="#performance">Performance</a> · <a href="#shortcuts">Shortcuts</a>
</p>

## Download Capturador 1.0.0

Tested on Linux and Windows. Linux requires glibc 2.39 or later.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/capturador/releases/download/v1.0.0/Capturador-1.0.0-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/capturador/releases/download/v1.0.0/capturador_1.0.0-1_amd64.deb) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/capturador/releases/download/v1.0.0/Capturador-1.0.0-x86_64.tar.gz) |

[SHA256SUMS](https://github.com/javicordero/capturador/releases/download/v1.0.0/SHA256SUMS) · [Release notes](https://github.com/javicordero/capturador/releases/tag/v1.0.0)

[![Capturador in action: sessions, scrolling, combining screenshots and local history](https://raw.githubusercontent.com/javicordero/capturador/main/Capturador-001.webp)](https://raw.githubusercontent.com/javicordero/capturador/main/Capturador-001.mp4)

[Download the video with sound](https://raw.githubusercontent.com/javicordero/capturador/main/Capturador-001.mp4) · 1:50 · MP4 · 1080p60 · 28 MB

**Capture sessions**
Start a capture session. Chain captures and work with them as a batch. On Windows, press `Ctrl+Print Screen` for each region and finish with `Ctrl+Shift+Print Screen`; on Linux, the desktop's global shortcuts can trigger the same actions. The floating counter keeps the batch close at hand so you can review, select, reorder, copy or save every shot together.

**Scrolling capture**
Scroll down a long page and save it as one image. In **Region**, drag to select an area, keep the left mouse button down and scroll with the wheel in either direction or rest the pointer at the top or bottom edge. Resize, change direction and release when the whole page is captured. On Wayland, keep the page focused and share the monitor for automatic scrolling.

**Paste the whole batch**
Open an empty folder and press `Ctrl+V` to paste every capture in the session as separate PNG files. In an image editor, the same shortcut pastes the latest capture. You can also drag a single screenshot or a selection straight into a folder or app.

**Pin references**
Keep screenshots above other windows while you work. Move them with the mouse or arrow keys and press `Esc` to unpin.

**Combine screenshots**
Arrange captures in the gallery and export them as a row, a column or a two-column grid in one PNG. The original files stay untouched.

**Capture any surface**
Pick a region, a window, the monitor under the pointer, the primary monitor or the entire desktop. On Wayland, the desktop portal decides which modes are available.

**Save and share**
Save one PNG or send the whole batch to a folder without overwriting existing files. Copy an image or its path, open it in the default app or reveal it in your file manager.

**Local history, private by default**
Browse earlier captures and limit history by age, count or size; review what will be removed before cleaning it up. Capturador works offline, without accounts or telemetry, and stores history and preferences on your computer. Default per-user builds can check GitHub for signed stable updates, and you can manage or disable checks in **Settings → General**.

## My PC, My Software

I wanted to build something, but I couldn’t decide what. Then I thought: why not everything?

I started with a bare Arch Linux install and began building every app I needed. Capturador became **#001** because I needed a screenshot just to show you the empty desktop.

[Explore My PC, My Software →](https://mypcmysoftware.com/en/)

## Install with AI

To build from source on Linux, paste this into an agent with terminal access. The per-user installation was tested on Arch Linux.

```text
Install Capturador for my Linux user from the public repository
https://github.com/javicordero/capturador (v1.0.0).
Check the requirements in docs/linux-validacion.md, including the
Screenshot portal on Wayland and GStreamer 1.0 development headers (docs/scroll-manual.md). Use a clean checkout and no sudo.
From the repository root, stop if any step fails:
bash packaging/linux/build-tarball.sh
tar -xzf packaging/linux/out/Capturador-*.tar.gz
PREFIX="$HOME/.local" bash Capturador-*/install.sh
Verify the executable and launcher:
test -x ~/.local/bin/capturador
test -f ~/.local/share/applications/com.capturador.Capturador.desktop
Tell me how to launch it or what is missing.
```

## Manual installation

### Windows x64

[Download v1.0.0 (.exe)](https://github.com/javicordero/capturador/releases/download/v1.0.0/Capturador-1.0.0-x64-setup.exe) and check the [SHA-256 checksum and installation notes](https://github.com/javicordero/capturador/releases/tag/v1.0.0) before running the unsigned installer. It installs for your user without administrator access. Open Capturador from Start. Windows 11 is the test target; Windows 10 is unverified.

<details>
<summary>Build the latest Windows version</summary>

Install Git, [Rust](https://rustup.rs/) for `x86_64-pc-windows-msvc`, Visual Studio Build Tools with C++ and the Windows SDK.

```powershell
git clone https://github.com/javicordero/capturador.git
cd capturador
cargo build --release --locked
.\target\release\capturador.exe
```

</details>

### Linux

Linux builds target Ubuntu 24.04 or compatible systems. See [Linux validation and requirements](docs/linux-validacion.md).

Download the [v1.0.0 Linux artifacts](https://github.com/javicordero/capturador/releases/tag/v1.0.0) (built on Ubuntu 24.04, glibc 2.39 or newer):

```bash
# Per-user tarball, no root:
tar -xzf Capturador-1.0.0-x86_64.tar.gz
PREFIX="$HOME/.local" bash Capturador-1.0.0-x86_64/install.sh
~/.local/bin/capturador

# Or Debian/Ubuntu package:
sudo apt install ./capturador_1.0.0-1_amd64.deb
capturador
```

To build from source you’ll need Git, Bash, [rustup](https://rustup.rs/), a C/C++ toolchain, Vulkan drivers, [GStreamer development headers](docs/scroll-manual.md) and the [desktop dependencies](docs/linux-validacion.md). From a fresh checkout:

```bash
git clone https://github.com/javicordero/capturador.git
cd capturador
bash packaging/linux/build-tarball.sh
tar -xzf packaging/linux/out/Capturador-*.tar.gz
PREFIX="$HOME/.local" bash Capturador-*/install.sh
~/.local/bin/capturador
```

**X11** supports direct region, window, monitor and desktop capture. **Wayland** uses the desktop’s Screenshot portal. Choose Region to open its picker. Available options depend on the desktop, which may ask for permission or keep a copy. Direct window selection is unavailable. The desktop manages `Print Screen`.

## Highlights

![Light panel with the capture mode picker expanded](docs/capturas/actual/panel-modos-claro.png)

- **Capture a session.** Take screenshots in sequence. Click the floating counter to review the batch and select individual shots.
- **Capture a long page.** In **Region**, drag to select an area. On Windows, keep holding the left mouse button and scroll in either direction with the wheel or rest the pointer at the top or bottom edge. Drag to resize and release to finish. On Wayland, keep the page focused and share the monitor for automatic scrolling. [Linux permissions and manual scrolling](docs/scroll-manual.md).
- **Drag or paste.** Drop one PNG or a selection into a folder or editor. With `Ctrl+V`, file managers can paste the batch and image editors can paste the latest shot. Linux support depends on the desktop and destination.
- **Pin references.** Keep screenshots above other windows, move them with the mouse or arrow keys and press `Esc` to unpin.
- **Save and share.** Save a single PNG or choose a folder for the batch. Existing files are preserved. Copy images or paths, open a capture or reveal it in your file manager.
- **Reorder and combine.** Arrange the shots in the gallery and export a row, a column or a two-column grid as one PNG. The originals stay intact.
- **Choose what to capture.** Select a region, a window, the monitor under the pointer, the primary monitor or the entire desktop. On Wayland, the portal determines the available modes.
- **Find earlier captures.** Open local history and set limits by age, count or size. Protect recent copies and review what will be removed before confirming cleanup.

## Performance

Synthetic headless release benchmarks: five runs after one warm-up, excluding screen capture and UI; the combined PNG is not written to disk. Each machine uses different hardware; compare results within each platform, not across them.

**Arch Linux · HP Pavilion 15 · Intel Core i7-1255U · 16 GB · NVMe**

| Operation | Median |
| :--- | ---: |
| Scan 50 cached 1080p history entries | **1.0 ms** |
| Import a 4K PNG into history, including disk sync | **5.8 ms** |
| Combine eight 1080p images and encode a 3840 × 4320 PNG in memory | **261.2 ms** |
| Preview a 4K capture (pin) | **68.8 ms** |

[Full table and method](docs/rendimiento-linux.md).

**Windows 11 Pro · desktop · Ryzen 7 7800X3D · 32 GB · NVMe**

| Operation | Median |
| :--- | ---: |
| Scan 50 cached 1080p history entries | **7.2 ms** |
| Import a 4K PNG into history, including disk sync | **12.7 ms** |
| Combine eight 1080p images and encode a 3840 × 4320 PNG in memory | **239.6 ms** |
| Preview a 4K capture (pin) | **60.9 ms** |

[Full table and method](docs/rendimiento-windows.md).

Historical app-level Windows measurements: **27 ms** from process start to the first Rune frame (5 launches) and **102.5 MiB** resident after 90 seconds idle (3 runs); see [PERF-AFTER-3](docs/swarm/reports/PERF-AFTER-3.md). Separate benchmarks cover [scroll stitching](docs/rendimiento-scroll.md) and [gallery selection](docs/rendimiento-historial-galeria.md).

## Shortcuts

Defaults on Windows:

| Action | Default shortcut |
| --- | --- |
| Capture a region (replace the batch) | `Print Screen` |
| Start a session or capture and add | `Ctrl+Print Screen` |
| End a capture session | `Ctrl+Shift+Print Screen` |
| Save screenshots globally | `Ctrl+Shift+S` |
| Save from the panel | `Ctrl+S` |
| Cancel the selector | `Esc` |
| Alternative capture shortcut | `Ctrl+Alt+C` (second fallback `Ctrl+Alt+X`) |

Shortcuts can be customized in **Settings → Keyboard shortcuts**. `Ctrl+S` is reserved for the panel and cannot be assigned as a global shortcut.

On Linux they are registered automatically at startup: through Rune's X11 grabs on X11 and through the desktop's `GlobalShortcuts` portal on Wayland (the desktop may ask for permission). On KDE Plasma 6, Capturador reinforces through KGlobalAccel's D-Bus any entry the portal leaves without an active key (for example Print Screen or Ctrl+Print Screen), without overwriting custom shortcuts; if the portal cannot guarantee Print Screen, the `Ctrl+Alt+C` fallback is registered too (`Ctrl+Alt+X` as reserve).

If Windows keeps `Print Screen` for Snipping Tool, Capturador can take the key over with explicit confirmation. It saves a backup of the previous value and restores it only if the setting is still the one it wrote; the change is reversible. If the key is unavailable, use `Ctrl+Alt+C` (or `Ctrl+Alt+X` if that combination is taken too). Windows may require signing out and back in for the change to apply.

## Privacy and documentation

Signed desktop builds can check GitHub for updates and download them in the background. Use **Settings → General** to disable automatic checks or install on quit. Install [v1.0.0](https://github.com/javicordero/capturador/releases/tag/v1.0.0) manually. Ordinary source builds do not check for updates.

Capturador works offline, without accounts or telemetry. History and preferences stay on your computer. Temporary clipboard PNGs are not removed automatically.

[Settings](docs/ajustes.md) · [Demo screenshots](docs/capturas/README.md) · [Testing](docs/pruebas.md) · [Windows installer](docs/instalador.md) · [Linux packages](packaging/linux/README.md) · [Architecture](docs/fase-1.md) · [MIT license](LICENSE) · [Third-party licenses](packaging/TERCEROS.txt)

---

<p align="center"><a href="https://github.com/javicordero"><strong>Javier Cordero</strong></a> · <a href="https://x.com/javicordero_dev">X</a> · <a href="https://www.linkedin.com/in/javier-cordero-toscano/">LinkedIn</a></p>
