# Capturador 1.0.3

Capturador now starts at login in the background on Windows and Linux: it
stays in the system tray without opening the panel, while the tray menu and
global shortcuts remain available.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/capturador/releases/download/v1.0.3/Capturador-1.0.3-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/capturador/releases/download/v1.0.3/capturador_1.0.3-1_amd64.deb) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/capturador/releases/download/v1.0.3/Capturador-1.0.3-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/capturador/releases/download/v1.0.3/Capturador-1.0.3-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/capturador/releases/download/v1.0.3/SHA256SUMS)

Capture a region, window or screen, then copy the result or save a batch of
PNGs. To try a batch, press **Ctrl+Print Screen** for each region, finish
with **Ctrl+Shift+Print Screen** and save with **Ctrl+S** from the panel.
Global shortcuts depend on your desktop and permissions.

## Changes since 1.0.2

- **Start at login in the background:** the Windows startup entry and the
  Linux XDG autostart entry now launch Capturador with `--background`. The
  panel is created hidden and the app stays in the system tray; opening
  Capturador manually still shows the panel. The tray icon and global
  shortcuts are registered without waiting for a visible window, including
  on Wayland.
- **Existing startup entries migrate:** an entry from an earlier version that
  points to the exact same executable without `--background` is updated
  automatically without enabling or disabling startup. The Windows
  uninstaller now accepts both forms of the entry.
- The startup setting text in Settings now explains that launch at login
  starts in the background.
- The Linux AppImage remains manually updated; the per-user Linux tarball and
  the Windows installer use the signed `.bin` / `.update` updater channel.

The Rust test suite passes on Linux (`cargo test --locked`: 1,116 passed,
22 ignored). The release workflow runs the test suite on Ubuntu 24.04 and
Windows before publishing. Background launch was checked in an isolated
KDE/KWin Wayland session: the panel window was not created while the tray and
shortcut threads were active. A live sign-out and sign-in check on the target
Windows and Linux desktops, and the first migration of an existing startup
entry, still need a manual check.

## Choose one download

Close Capturador before upgrading. Keep a copy of any unsaved captures.

- **Windows x64:** run `Capturador-1.0.3-x64-setup.exe` for a per-user
  installation. Review the optional Print Screen setting. The installer has
  no Authenticode signature. Windows 11 is the test target; Windows 10 and
  ARM64 emulation are unverified.
- **Linux x86_64, per user:** extract `Capturador-1.0.3-x86_64.tar.gz` and
  run `bash Capturador-1.0.3-x86_64/install.sh`. The default location is
  `~/.local/bin/capturador`.
- **Debian/Ubuntu amd64:** run `sudo apt install ./capturador_1.0.3-1_amd64.deb`.
  Use your package manager for upgrades.
- **Linux x86_64, AppImage:** download
  `Capturador-1.0.3-x86_64.AppImage`, verify it against `SHA256SUMS`, run
  `chmod +x Capturador-1.0.3-x86_64.AppImage` and launch it. To uninstall,
  delete the file.

Linux builds target Ubuntu 24.04 or compatible systems. They need a Vulkan
driver and GStreamer. Wayland capture depends on the desktop portal. Scroll
capture may ask for screen sharing and remote control; it needs PipeWire
and the GStreamer `pipewiresrc` and `videoconvert` plugins. On Wayland,
focus the scrollable content first: a focused text field can receive the
arrow keys instead. X11 scroll capture extends downwards only.

## Verification and updates

Compare the download with `SHA256SUMS` from this release. On Linux, run
`sha256sum --check --ignore-missing SHA256SUMS` in the download directory.
On Windows, compare `Get-FileHash .\Capturador-1.0.3-x64-setup.exe -Algorithm SHA256`
with the installer entry. Stop if the hash differs.

The `.bin` and `.update` files are for the built-in updater. Default per-user
installs can check GitHub for stable updates and verify signed manifests.
Manage checks in **Settings → General**. The AppImage does **not** use the
built-in updater: to update it, quit Capturador, download the new AppImage
from the release, verify `SHA256SUMS`, make it executable and replace the
old file. Your settings and history in `~/.local/share/Capturador` are not
stored in the AppImage and are kept when you replace the file. Screenshots
stay on your machine.
