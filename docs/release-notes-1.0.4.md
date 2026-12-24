# Capturador 1.0.4

A Linux packaging release. The downloads now run on Ubuntu 22.04 and other
systems with glibc 2.35 or later. Nothing changes in how Capturador works on
Windows or Linux.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/capturador/releases/download/v1.0.4/Capturador-1.0.4-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/capturador/releases/download/v1.0.4/capturador_1.0.4-1_amd64.deb) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/capturador/releases/download/v1.0.4/Capturador-1.0.4-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/capturador/releases/download/v1.0.4/Capturador-1.0.4-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/capturador/releases/download/v1.0.4/SHA256SUMS)

Capture a region, window or screen, then copy the result or save a batch of
PNGs. To try a batch, press **Ctrl+Print Screen** for each region, finish
with **Ctrl+Shift+Print Screen** and save with **Ctrl+S** from the panel.
Global shortcuts depend on your desktop and permissions.

## Changes since 1.0.3

- **Older distributions:** Linux builds are now made on Ubuntu 22.04, so they
  need glibc 2.35 instead of 2.39.
- **AppImage on minimal X11 systems:** it now carries `libxkbcommon-x11` and
  uses it only when the system does not have it. Before, the app closed at
  startup there.
- **Debian package:** it declares the X11 libraries the app loads at startup,
  so `apt` installs them.
- The desktop entry passes the validator in Ubuntu 22.04.

The Rust test suite passes on Ubuntu 22.04 (`cargo test --locked`: 1,116
passed, 22 ignored). The AppImage opened its panel on X11 in Ubuntu 22.04,
with and without `libxkbcommon-x11`, and on X11 and Wayland in Arch Linux. The
Debian package was installed, opened and removed on a clean Ubuntu 22.04.
Interactive scroll capture on a real Wayland desktop was not repeated for this
release.

## Choose one download

Close Capturador before upgrading. Keep a copy of any unsaved captures.

- **Windows x64:** run `Capturador-1.0.4-x64-setup.exe` for a per-user
  installation. Review the optional Print Screen setting. The installer has
  no Authenticode signature. Windows 11 is the test target; Windows 10 and
  ARM64 emulation are unverified.
- **Linux x86_64, per user:** extract `Capturador-1.0.4-x86_64.tar.gz` and
  run `bash Capturador-1.0.4-x86_64/install.sh`. The default location is
  `~/.local/bin/capturador`.
- **Debian/Ubuntu amd64:** run `sudo apt install ./capturador_1.0.4-1_amd64.deb`.
  Use your package manager for upgrades.
- **Linux x86_64, AppImage:** download
  `Capturador-1.0.4-x86_64.AppImage`, verify it against `SHA256SUMS`, run
  `chmod +x Capturador-1.0.4-x86_64.AppImage` and launch it. To uninstall,
  delete the file.

Linux builds need glibc 2.35 or later (Ubuntu 22.04 or newer). They need a Vulkan
driver and GStreamer. Wayland capture depends on the desktop portal. Scroll
capture may ask for screen sharing and remote control; it needs PipeWire
and the GStreamer `pipewiresrc` and `videoconvert` plugins. On Wayland,
focus the scrollable content first: a focused text field can receive the
arrow keys instead. X11 scroll capture extends downwards only.

## Verification and updates

Compare the download with `SHA256SUMS` from this release. On Linux, run
`sha256sum --check --ignore-missing SHA256SUMS` in the download directory.
On Windows, compare `Get-FileHash .\Capturador-1.0.4-x64-setup.exe -Algorithm SHA256`
with the installer entry. Stop if the hash differs.

The `.bin` and `.update` files are for the built-in updater. Default per-user
installs can check GitHub for stable updates and verify signed manifests.
Manage checks in **Settings → General**. The AppImage does **not** use the
built-in updater: to update it, quit Capturador, download the new AppImage
from the release, verify `SHA256SUMS`, make it executable and replace the
old file. Your settings and history in `~/.local/share/Capturador` are not
stored in the AppImage and are kept when you replace the file. Screenshots
stay on your machine.
