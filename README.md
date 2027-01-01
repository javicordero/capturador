<h1 align="center">Capturador</h1>

<p align="center"><img src="docs/assets/capturador-header-light.png" alt="Capturador" width="88"></p>

<p align="center"><strong>Take three screenshots. Paste them all at once.</strong></p>

<p align="center">Batch screenshots for Linux and Windows · Project #001 in <em>My PC, My Software</em></p>

<p align="center">
  <a href="https://github.com/javicordero/capturador/releases/tag/v1.1.2"><img alt="Linux · 1.1.2" src="https://img.shields.io/badge/Linux-1.1.2-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=linux&amp;logoColor=FF6868"></a>
  <a href="https://github.com/javicordero/capturador/releases/tag/v1.1.2"><img alt="Windows x64 · 1.1.2" src="https://img.shields.io/badge/Windows_x64-1.1.2-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0iI0ZGNjg2OCIgZD0iTTAgMy40NDlMOS43NSAyLjF2OS40NTFIMG0xMC45NDktOS42MDJMMjQgMHYxMS40SDEwLjk0OU0wIDEyLjZoOS43NXY5LjQ1MUwwIDIwLjY5OU0xMC45NDkgMTIuNkgyNFYyNGwtMTIuOS0xLjgwMSIvPjwvc3ZnPg%3D%3D"></a>
  <a href="Cargo.toml"><img alt="Rust + Rune" src="https://img.shields.io/badge/Rust-Rune-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=rust&amp;logoColor=FF6868"></a><br>
  <a href="https://x.com/javicordero_dev"><img alt="X: @javicordero_dev" src="https://img.shields.io/badge/-@javicordero__dev-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=x&amp;logoColor=FF6868"></a>
</p>

<p align="center">
  <strong>Enjoying Capturador?</strong><br>
  <a href="https://ko-fi.com/javicordero"><img alt="Support development on Ko-fi" src="https://img.shields.io/badge/Support%20development%20on%20Ko--fi-73353B?style=flat&amp;logo=ko-fi&amp;logoColor=white" height="26"></a>
</p>

<p align="center"><b>English</b> · <a href="README.es.md">Español</a></p>

<p align="center">
  <a href="#features">Features</a> · <a href="#my-pc-my-software">The project</a> · <a href="#download-capturador-112">Download</a> · <a href="#install-with-ai">Install with AI</a> · <a href="#manual-installation">Manual installation</a>
  · <a href="#performance">Performance</a> · <a href="#shortcuts">Shortcuts</a>
</p>

[![Capturador in action: scrolling capture, sessions, capture modes, pinning and combining](https://raw.githubusercontent.com/javicordero/capturador/main/Capturador-001.webp)](https://raw.githubusercontent.com/javicordero/capturador/main/Capturador-001.mp4)

[Download the video with sound](https://raw.githubusercontent.com/javicordero/capturador/main/Capturador-001.mp4) · 0:34 · MP4 · 1080p60 · 14 MB

## Features

<table>
  <tr>
    <td colspan="2" align="center" valign="top"><img src="docs/assets/features/batch.webp" width="560" alt="Capturing a map, a calendar and a pizza one after another, then pasting all three into a chat with a single Ctrl+V"><br><b>Capture sessions</b><br>Chain several captures and paste the whole batch with a single <code>Ctrl+V</code>.</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/assets/features/scroll.webp" alt="Capturing a page from the space station down to the Mariana Trench and getting one tall image"><br><b>Scrolling capture</b><br>Scroll down a long page and save it as one image.</td>
    <td width="50%" valign="top"><img src="docs/assets/features/modes.webp" alt="Choosing region, window and desktop in the panel to capture a fish, its window and the whole screen"><br><b>Capture modes</b><br>Region, window, monitor under the pointer, primary monitor or full desktop.</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/assets/features/pin.webp" alt="A pinned guitar chord chart staying on top while the windows behind it change"><br><b>Pin on screen</b><br>Keep one or several captures above other windows.</td>
    <td width="50%" valign="top"><img src="docs/assets/features/combine.webp" alt="Four captures joined vertically, horizontally and in a grid that forms a camera lens"><br><b>Reorder and combine</b><br>Reorder the captures in the gallery and combine them horizontally, vertically or into a two-column grid.</td>
  </tr>
</table>

- **Drag a capture anywhere**: drag one capture or the whole batch into a folder, an editor or another app as PNG.
- **Save, copy and open**: save, copy, copy the path, open in the viewer or show the file in its folder, for one capture or the whole batch.
- **Start at login in the background**: when started at sign-in, Capturador stays in the system tray and opens the panel only when you ask for it.
- **HDR support on Windows**: every capture mode, scrolling included, keeps the colors you see on an HDR monitor and saves a regular PNG that looks right anywhere. For region, window, monitor and desktop captures you can also keep a lossless HDR original (`.jxr`) when something is brighter or more colorful than SDR allows: turn it on in **Settings → General**.
- **Local history**: go back to earlier captures and choose how long and how much space to keep. Everything stays on your computer.

## My PC, My Software

<p align="center"><a href="https://mypcmysoftware.com/en/"><img src="docs/assets/mypc-suite.webp" width="100%" alt="My PC My Software: a vintage computer typing 4 8 15 16 23 42 on its screen"></a></p>

Capturador is project **#001** in **My PC, My Software**.

The other projects:

- **#002** [Cacharrito](https://github.com/javicordero/cacharrito): Terminal that suggests commands as you type.
- **#003** [Marco](https://github.com/javicordero/marco): Image viewer that lets you copy text from a photo.
- **#004** [Cajonera](https://github.com/javicordero/cajonera): File manager for Linux and Windows.

Here’s the story:

I wanted to build something, but I couldn’t decide what. Then I thought: why not everything?

I started with a bare Arch Linux install and began building every app I needed.

[Explore My PC, My Software →](https://mypcmysoftware.com/en/)

## Download Capturador 1.1.2

Tested on Linux and Windows. Linux requires glibc 2.35 or later. The Windows installer is unsigned, so SmartScreen may warn. Free signing through SignPath Foundation is being requested: [Code signing policy](docs/code-signing-policy.md).

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/capturador/releases/download/v1.1.2/Capturador-1.1.2-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/capturador/releases/download/v1.1.2/capturador_1.1.2-1_amd64.deb) |
| Fedora / openSUSE x86_64 | [Package (.rpm)](https://github.com/javicordero/capturador/releases/download/v1.1.2/capturador-1.1.2-1.x86_64.rpm) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/capturador/releases/download/v1.1.2/Capturador-1.1.2-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/capturador/releases/download/v1.1.2/Capturador-1.1.2-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/capturador/releases/download/v1.1.2/SHA256SUMS) · [Release notes](https://github.com/javicordero/capturador/releases/tag/v1.1.2)

## Install with AI

To build from source on Linux, paste this into an agent with terminal access. The per-user installation was tested on Arch Linux.

```text
Install Capturador for my Linux user from the public repository
https://github.com/javicordero/capturador (v1.1.2).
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

[Download v1.1.2 (.exe)](https://github.com/javicordero/capturador/releases/download/v1.1.2/Capturador-1.1.2-x64-setup.exe) and check the [SHA-256 checksum and installation notes](https://github.com/javicordero/capturador/releases/tag/v1.1.2) before running the unsigned installer. It installs for your user without administrator access. Open Capturador from Start. Windows 11 is the test target; Windows 10 is unverified.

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

Linux builds target Ubuntu 22.04 or later and compatible systems. See [Linux validation and requirements](docs/linux-validacion.md).

Download the [v1.1.2 Linux artifacts](https://github.com/javicordero/capturador/releases/tag/v1.1.2) (built on Ubuntu 22.04, glibc 2.35 or newer):

```bash
# Per-user tarball, no root:
tar -xzf Capturador-1.1.2-x86_64.tar.gz
PREFIX="$HOME/.local" bash Capturador-1.1.2-x86_64/install.sh
~/.local/bin/capturador

# Or Debian/Ubuntu package:
sudo apt install ./capturador_1.1.2-1_amd64.deb
capturador

# Or Fedora / openSUSE package (not signed):
sudo dnf install ./capturador-1.1.2-1.x86_64.rpm
sudo zypper install --allow-unsigned-rpm ./capturador-1.1.2-1.x86_64.rpm
capturador

# Or the AppImage (no install; it does not use the built-in updater):
chmod +x Capturador-1.1.2-x86_64.AppImage
./Capturador-1.1.2-x86_64.AppImage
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

Signed desktop builds can check GitHub for updates and download them in the background. Use **Settings → General** to disable automatic checks or install on quit. Install [v1.1.2](https://github.com/javicordero/capturador/releases/tag/v1.1.2) manually. Ordinary source builds do not check for updates. The Linux AppImage does not use the built-in updater: download the new AppImage and replace the file; settings and history in `~/.local/share/Capturador` are kept.

Capturador works offline, without accounts or telemetry. History and preferences stay on your computer. Temporary clipboard PNGs are not removed automatically.

[Settings](docs/ajustes.md) · [Demo screenshots](docs/capturas/README.md) · [Testing](docs/pruebas.md) · [Windows installer](docs/instalador.md) · [Linux packages](packaging/linux/README.md) · [Architecture](docs/fase-1.md) · [Code signing policy](docs/code-signing-policy.md) · [MIT license](LICENSE) · [Third-party licenses](packaging/TERCEROS.txt)

---

<p align="center"><a href="https://github.com/javicordero"><strong>Javier Cordero</strong></a> · <a href="https://x.com/javicordero_dev">X</a> · <a href="https://www.linkedin.com/in/javier-cordero-toscano/">LinkedIn</a></p>
