# Capturador 1.0.5

Capturador now has an RPM package for Fedora and openSUSE. Nothing changes in
how it works on Windows or Linux.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/capturador/releases/download/v1.0.5/Capturador-1.0.5-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/capturador/releases/download/v1.0.5/capturador_1.0.5-1_amd64.deb) |
| Fedora / openSUSE x86_64 | [Package (.rpm)](https://github.com/javicordero/capturador/releases/download/v1.0.5/capturador-1.0.5-1.x86_64.rpm) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/capturador/releases/download/v1.0.5/Capturador-1.0.5-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/capturador/releases/download/v1.0.5/Capturador-1.0.5-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/capturador/releases/download/v1.0.5/SHA256SUMS)

Capture a region, window or screen, then copy the result or save a batch of
PNGs. To try a batch, press **Ctrl+Print Screen** for each region, finish
with **Ctrl+Shift+Print Screen** and save with **Ctrl+S** from the panel.
Global shortcuts depend on your desktop and permissions.

## Changes since 1.0.4

- **Fedora and openSUSE:** there is now an `.rpm` package with the same files as
  the `.deb`.
- **Updatable AppImage:** from this version on, AppImageUpdate can update the
  file without a manual download.

## Choose one download

Close Capturador before upgrading. Keep a copy of any unsaved captures.

- **Windows x64:** run `Capturador-1.0.5-x64-setup.exe` for a per-user
  installation. Review the optional Print Screen setting. The installer has
  no Authenticode signature. Windows 11 is the test target; Windows 10 and
  ARM64 emulation are unverified.
- **Linux x86_64, per user:** extract `Capturador-1.0.5-x86_64.tar.gz` and
  run `bash Capturador-1.0.5-x86_64/install.sh`. The default location is
  `~/.local/bin/capturador`.
- **Debian/Ubuntu amd64:** run `sudo apt install ./capturador_1.0.5-1_amd64.deb`.
  Install the new package to upgrade.
- **Fedora x86_64:** run `sudo dnf install ./capturador-1.0.5-1.x86_64.rpm`.
- **openSUSE x86_64:** run
  `sudo zypper install --allow-unsigned-rpm ./capturador-1.0.5-1.x86_64.rpm`.
  The package is not signed.
- **Linux x86_64, AppImage:** download
  `Capturador-1.0.5-x86_64.AppImage`, verify it against `SHA256SUMS`, run
  `chmod +x Capturador-1.0.5-x86_64.AppImage` and launch it. To uninstall,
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
On Windows, compare `Get-FileHash .\Capturador-1.0.5-x64-setup.exe -Algorithm SHA256`
with the installer entry. Stop if the hash differs.

The `.bin` and `.update` files are for the built-in updater. Default per-user
installs can check GitHub for stable updates and verify signed manifests.
Manage checks in **Settings → General**. The AppImage does **not** use the
built-in updater: to update it, use AppImageUpdate, or quit Capturador,
download the new AppImage from the release, verify `SHA256SUMS`, make it
executable and replace the old file. Your settings and history in `~/.local/share/Capturador` are not
stored in the AppImage and are kept when you replace the file. Screenshots
stay on your machine.
