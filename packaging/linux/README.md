# Capturador on Linux: packaging

Installable Linux artifacts for Capturador, plus the desktop metadata they
install. The real binary is built on Linux (or in the Linux CI job); Windows
can only prepare metadata and test the package structure, as
`docs/swarm/reports/XPLAT-06-linux-packaging-research.md` concludes.

**Status (2026-12-18):** the AppImage build was validated on a real Linux
desktop (Arch Linux, KDE Plasma Wayland): packaging with `linuxdeploy` and
`appimagetool`, launch via FUSE and with `--appimage-extract-and-run`,
`--desktop-capabilities` output identical to the bare binary, and a panel
smoke test. Interactive capture, tray and global shortcuts were not re-tested
through the AppImage. The `.deb` was verified on WSL2; see
`docs/linux-validacion.md`. CI and the release workflow now build the
AppImage; the first GitHub run happens with the next push/tag.

## Formats

| Format | Status | Script | Notes |
|---|---|---|---|
| Debian `.deb` | Primary | `build-deb.sh` | Best desktop integration: binary, menu entry, icons, AppStream, docs |
| AppImage | Supported | `build-appimage.sh` | No sandbox and no repository; needs `linuxdeploy` + `appimagetool` on Linux |
| Tarball `.tar.gz` | Supported | `build-tarball.sh` | Fallback for CI and advanced users; includes a per-user `install.sh` |
| RPM `.rpm` | Supported | `build-rpm.sh` | Fedora, openSUSE and relatives; same files as the `.deb` |
| Flatpak | Later | - | Needs app id wiring and vendored Rune first |
| Snap | Not planned | - | Strict confinement fights X11 grabs and the tray; no WSL validation |

Flatpak is deliberately not created here: autostart uses XDG directly
instead of the Background portal, the tray has no SNI portal, and the Rune
sources are not vendored for a sandboxed build. A manifest now would be a
sandbox that cannot run the app properly.

## Files

```text
packaging/linux/
  common.sh                        Shared shell helpers (version, staging, ar)
  build-deb.sh                     Linux .deb builder (primary)
  build-deb.ps1                    Windows structure test of the .deb container
  build-rpm.sh                     Linux .rpm builder (needs rpmbuild)
  build-appimage.sh                AppImage builder (Linux tools required)
  build-tarball.sh                 Portable .tar.gz with install.sh
  com.capturador.Capturador.desktop  Menu entry
  com.capturador.Capturador.metainfo.xml  AppStream metadata (version templated)
  icons/capturador.svg             Official icon grid as rects (generated)
  icons/hicolor/<N>x<N>/apps/capturador.png  Official icon PNGs (generated)
  README.md                        This file
  out/                             Generated artifacts (ignored by git)
```

## Requirements

- A Linux host with Rust (the pinned toolchain in `rust-toolchain.toml`),
  `pkg-config`, `libxkbcommon-dev`, `libgstreamer1.0-dev` and `libwayland-dev` to compile.
  Scroll requires a ScreenCast portal backend, PipeWire, `gstreamer1.0-pipewire` and `gstreamer1.0-plugins-base`.
- Optional: `dpkg-deb` (Debian/Ubuntu), `desktop-file-utils` and
  `appstream` to validate the metadata, `linuxdeploy` and `appimagetool`
  for the AppImage.
- Windows: PowerShell 5.1 and `tar.exe` (included since Windows 10) for
  `build-deb.ps1`.

## One version, one source

The application version lives only in `Cargo.toml`. The scripts read it with
`awk` (`common.sh`) or a regex (`build-deb.ps1`); nothing hardcodes it.

`com.capturador.Capturador.metainfo.xml` carries `@VERSION@` and
`@RELEASE_DATE@`; the build scripts substitute them from `Cargo.toml` and
`SOURCE_DATE_EPOCH` (or today). The desktop file has no application version
and omits the optional spec `Version` key: Ubuntu 22.04's
`desktop-file-validate` rejects `1.5`.

## Building a Debian package

```sh
# Compiles target/release/capturador with cargo build --release --locked
packaging/linux/build-deb.sh

# Reuse an existing release binary
packaging/linux/build-deb.sh --skip-build

# Package an already built ELF, or change output/architecture
packaging/linux/build-deb.sh --binary /path/to/capturador --output /tmp/debs
packaging/linux/build-deb.sh --skip-build --arch arm64
```

The script:

1. Reads the version from `Cargo.toml` and checks the binary is ELF.
2. Stages `usr/bin/capturador`, the desktop entry, hicolor PNGs + scalable
   SVG, the rendered metainfo, `copyright`, `TERCEROS.txt` and
   `licenses/`.
3. Writes `DEBIAN/control` (runtime dependencies and glibc floor,
   `Recommends`, `Installed-Size`) and `md5sums`.
4. Packs with `dpkg-deb --root-owner-group` when available; otherwise with
   `tar` and a built-in `ar` writer, so a minimal host still works.
5. Prints the artifact, its size and its SHA-256, and writes `<deb>.sha256`.

Output: `packaging/linux/out/capturador_<version>-<revision>_<arch>.deb`
(the Debian revision defaults to 1; override with `DEB_REVISION`).

Useful options: `--keep-stage` keeps the staged tree for inspection,
`--maintainer "Name <mail>"` overrides the Debian Maintainer field (or set
`DEB_MAINTAINER`).

### Runtime dependencies

`Depends` lists the runtime packages for GCC, GLib and GStreamer, plus
the libraries Rune loads with `dlopen` (`libxkbcommon0`,
`libxkbcommon-x11-0`, `libwayland-client0`, `libx11-6`, `libx11-xcb1`,
`libxcb1`, `libxcursor1`, `libxi6`, `libvulkan1`). Check the list against `readelf -d` when changing
dependencies. `Recommends` carries the optional
desktop pieces: Vulkan drivers, the portal frontend and a backend, Zenity or
KDialog, fontconfig, hicolor icons and a D-Bus session.

For Wayland capture, use the Screenshot backend matching the session (e.g.
`xdg-desktop-portal-gnome`, `xdg-desktop-portal-kde` or
`xdg-desktop-portal-wlr`). The GTK file chooser alone cannot take screenshots.
The package manager cannot infer the active compositor from the distribution.

With `readelf`, the package declares the highest GLIBC symbol version
imported by the executable as its minimum `libc6` dependency. Without it,
the fallback is an unversioned `libc6`. Other libraries can impose stricter
requirements. Build on the oldest supported runner and test on the target
distribution.

The Linux shell scripts mark AppStream releases as stable only when
`GITHUB_REF` matches `refs/tags/v<package version>` exactly. Branch builds
and pre-release tags retain the development marker.

## RPM package

`build-rpm.sh` packages the same files as the `.deb` for Fedora, openSUSE and
relatives. It needs `rpmbuild` (package `rpm` on Debian/Ubuntu, `rpm-build` on
Fedora and openSUSE, `rpm-tools` on Arch). Dependencies are library names, so
one package serves every distribution; those loaded with `dlopen` are declared
by hand in the script. The package is not signed:

```sh
sudo dnf install ./capturador-<version>-1.x86_64.rpm                              # Fedora
sudo zypper install --allow-unsigned-rpm ./capturador-<version>-1.x86_64.rpm      # openSUSE
```

## Structure test on Windows

`build-deb.ps1` does **not** build an installable package. It stages the
metadata, icons and a README, deliberately ships no `usr/bin/capturador`,
and writes a real `ar` archive (`debian-binary`, `control.tar.gz`,
`data.tar.gz`) using Windows `tar`. It then reads the archive back, checks
the members, `control`, `md5sums` and data paths, and prints the result.

```powershell
powershell -ExecutionPolicy Bypass -File packaging\linux\build-deb.ps1
# Optional: keep the staging tree
powershell -ExecutionPolicy Bypass -File packaging\linux\build-deb.ps1 -KeepStage
```

Output: `packaging/linux/out/capturador-structure-test_<version>_all.deb`.
The banner says it is a structure test; the installable package is produced
on Linux by `build-deb.sh`.

## Building an AppImage

```sh
packaging/linux/build-appimage.sh                # builds and packages
packaging/linux/build-appimage.sh --skip-build
packaging/linux/build-appimage.sh --appdir-only  # stage AppDir, no tools needed
```

The script stages `Capturador.AppDir` (binary, root `.desktop`, root icon,
`.DirIcon`, hicolor icons and metainfo), runs `linuxdeploy` if present to
bundle libraries, and `appimagetool` to produce
`Capturador-<version>-<arch>.AppImage`. If both tools are missing it stops
with install instructions. On Ubuntu 24.04 the AppImage needs `libfuse2t64`
or `--appimage-extract-and-run`.

The AppImage embeds its update information and, when `zsyncmake` (package
`zsync`) is installed, the script also writes `<AppImage>.zsync`. The release
publishes that file so tools such as AppImageUpdate download only what changed.

The scroll pipeline loads its GStreamer plugins (`pipewiresrc`,
`videoconvert`, `fakesink`) with `dlopen`, so the script also stages those
plugin files plus `gst-plugin-scanner` into `usr/lib/gstreamer-1.0/` before
`linuxdeploy` runs; their libraries are bundled too and the bundled
`libgstreamer` finds the plugins next to itself. Without this the AppImage
reports `GStreamer: missing pipewiresrc, videoconvert` in
`--desktop-capabilities` even on a host with the plugins installed.

After `linuxdeploy` runs, the script replaces its default `AppRun` symlink
with a small wrapper script. A symlink lets the bundled plugins resolve
their `libgst*` dependencies (`RUNPATH $ORIGIN` = `usr/lib/gstreamer-1.0`)
against the host libraries, which breaks on a distribution newer than the
build host (mixed GStreamer symbols, e.g. `gst_vec_deque_free`). The wrapper
prepends `$APPDIR/usr/lib` to `LD_LIBRARY_PATH`, the bundled plugin
directory to `GST_PLUGIN_PATH` and sets `GST_PLUGIN_SCANNER` to the bundled
scanner (keeping any user values after them), then `exec`s the real binary
with the original arguments.

`linuxdeploy`'s bundled `strip` (binutils 2.35) cannot read RELR sections
(`.relr.dyn`) in current distribution libraries; on Arch Linux the build
fails with `unknown type [0x13] section '.relr.dyn'`. Extract the
`linuxdeploy` AppImage (`--appimage-extract`) and copy the host `strip`
over `squashfs-root/usr/bin/strip`, then point `LINUXDEPLOY` at the
extracted binary. The CI workflow does exactly this.

## Building the tarball

```sh
packaging/linux/build-tarball.sh
packaging/linux/build-tarball.sh --skip-build
```

Output `Capturador-<version>-<uname -m>.tar.gz` (plus `.sha256`): the
binary, `install.sh` (per-user install into `${PREFIX:-$HOME/.local}`),
`README.txt`, desktop entry, icons, metainfo and docs. `install.sh` rewrites
the installed desktop entry's `Exec=` to the absolute `${prefix}/bin/capturador`
path so xdg-desktop-portal can resolve the desktop entry during app-id
registration even when its service `PATH` lacks `~/.local/bin`.

## Desktop metadata

- **Application id:** `com.capturador.Capturador` everywhere: the desktop
  file, the AppStream metainfo, `common.sh` (`APP_ID`),
  `src/platform/linux/lifecycle.rs` and `rune::set_app_id` called by
  `src/main.rs` (single-instance, Wayland `app_id`, X11 `WM_CLASS` and the
  portal `Registry.Register` id for GlobalShortcuts) and the package paths.
  The icon name remains `capturador`. All of them must stay in sync.
- **StartupWMClass:** `com.capturador.Capturador`, matching
  `rune::set_app_id(APP_ID)`: Wayland `app_id` and X11 `WM_CLASS` use that
  id, so the window-to-menu association stays correct.
- **MimeType:** intentionally absent. The app does not open files passed as
  arguments; captures are produced internally and saved through a dialog.
- **Screenshots:** intentionally absent from AppStream. The images in
  `docs/capturas/` are development captures with no public URLs, and
  AppStream wants hosted screenshot URLs.
- **Icon:** the official Capturador icon published by the Rune Desktop
  guidelines, imported unchanged. The single source is
  `../icons/capturador-36x32.png` (36x32 RGBA, SHA-256
  `6e2b598584fd88ab6fc5dda18b7f1f2807541f7ae73543759fcaf0a8ce87e800`);
  `../icons/build-icons.py` (Python + Pillow)
  regenerates the hicolor PNGs and `icons/capturador.svg` with a square
  transparent canvas, intact aspect ratio and nearest-neighbour scaling.
  Both are derived files: edit neither by hand. The old provisional design
  and `render-icons.ps1` (GDI+) were removed.
- **Licence:** the project is MIT (`LICENSE` at the repository root and
  `license = "MIT"` in `Cargo.toml`), so `project_license` is `MIT` and the
  Debian copyright file declares the same. `metadata_license` (`CC0-1.0`)
  covers only this metadata file. Third-party notices stay in
  `packaging/TERCEROS.txt` and `packaging/licenses/`.
- **Maintainer:** `Javier Cordero <javicordero@users.noreply.github.com>`
  (GitHub noreply address, as the research suggests) until a public address
  is decided.

## CI

`.github/workflows/ci.yml` gets a `linux-package` job on `ubuntu-22.04`:
it installs the build libraries plus `desktop-file-utils` and `appstream`,
builds the `.deb`, the tarball and the AppImage, and uploads them with
`actions/upload-artifact`. The AppImage step downloads a pinned `linuxdeploy`
and `appimagetool`, runs the extracted `linuxdeploy` with the runner's
`strip` (see the RELR note above) and `appimagetool` via
`--appimage-extract-and-run` (no FUSE needed on the runner). The release
workflow builds the AppImage the same way and copies it next to the `.deb`
and tarball in `dist/`.

Signing: a standalone `.deb` is not signed; for now GitHub Releases plus a
`SHA256SUMS` file is enough. An apt repository (signed `InRelease`) is only
needed for `apt upgrade`.

## What was validated on Windows, and what is not

Validated here:

- `cargo test --locked` on `main`: the full suite passed (970 passed,
  0 failed, 3 ignored at that time, 2026-12-11; run it again for the current
  count, see `docs/pruebas.md`). An earlier run on the packaging branch reported 966 passed,
  4 failed, 3 ignored; the four failures came from the UI test helpers on the
  base sources, not from packaging (no Rust source changed here, only
  `Cargo.toml` metadata and files under `packaging/linux/`).
- `cargo check --locked` and `cargo fmt --check`.
- `build-deb.ps1`: ar members, `debian-binary`, control, md5sums and data
  paths read back from the generated test `.deb`.
- `build-deb.sh`, `build-appimage.sh --appdir-only` and
  `build-tarball.sh` under Git Bash on Windows with a throwaway 8-byte fake
  ELF (not committed): staging, control generation, the AppDir layout, the
  tarball layout and the manual `ar` + `tar` path. The resulting .deb was
  parsed independently with Python's `tarfile`; the tarball was listed with
  tar. These were script dry runs, not real packages.
- `sh -n` on every shell script and `--help` of each one.
- The ci.yml YAML parses.

Not validated (needs real Linux):

- `cargo build --release` for Linux and the real `.deb` with `dpkg-deb`,
  `appstreamcli validate`, `desktop-file-validate`, `lintian`,
  `apt install`, menu integration and uninstall.
- `build-appimage.sh` end to end on Arch Linux (KDE Plasma Wayland,
  2026-12-18) with the extracted `linuxdeploy` and the host `strip`:
  AppImage built, launched via FUSE and with
  `--appimage-extract-and-run`, `--desktop-capabilities` identical to the
  bare binary (`GStreamer: OK` after bundling the PipeWire/videoconvert/
  coreelements plugins), and a `CAPTURADOR_SHOT=panel` smoke test on an
  isolated D-Bus session (process alive, no panic). The local Arch build
  is not the portable reference: the `ubuntu-22.04` CI build (glibc 2.35)
  is. Interactive capture, tray and global shortcuts through the AppImage
  were not re-tested.
- `build-tarball.sh` with a real binary and `install.sh`.
- Runtime behaviour: X11 capture, global hotkeys, tray, clipboard, portals,
  Vulkan drivers, Wayland.
- The glibc baseline and the exact `Depends` list of the real binary.
