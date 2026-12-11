# Capturador on Linux: packaging

Installable Linux artifacts for Capturador, plus the desktop metadata they
install. The real binary is built on Linux (or in the Linux CI job); Windows
can only prepare metadata and test the package structure, as
`docs/swarm/reports/XPLAT-06-linux-packaging-research.md` concludes.

## Formats

| Format | Status | Script | Notes |
|---|---|---|---|
| Debian `.deb` | Primary | `build-deb.sh` | Best desktop integration: binary, menu entry, icons, AppStream, docs |
| AppImage | Supported | `build-appimage.sh` | No sandbox and no repository; needs `linuxdeploy` + `appimagetool` on Linux |
| Tarball `.tar.gz` | Supported | `build-tarball.sh` | Fallback for CI and advanced users; includes a per-user `install.sh` |
| RPM | Later | - | Cheap to add with `cargo-generate-rpm` if Fedora users appear |
| Flatpak | Later | - | Needs Wayland portal capture, app id wiring, license and vendored Rune first |
| Snap | Not planned | - | Strict confinement fights X11 grabs and the tray; no WSL validation |

Flatpak is deliberately not created here: the project still has no license,
the window does not set `app_id`, Wayland capture is pending, autostart uses
XDG directly instead of the Background portal, and the tray has no SNI portal.
A manifest now would be a sandbox that cannot run the app properly.

## Files

```text
packaging/linux/
  common.sh                        Shared shell helpers (version, staging, ar)
  build-deb.sh                     Linux .deb builder (primary)
  build-deb.ps1                    Windows structure test of the .deb container
  build-appimage.sh                AppImage builder (Linux tools required)
  build-tarball.sh                 Portable .tar.gz with install.sh
  es.capturador.Capturador.desktop  Menu entry
  es.capturador.Capturador.metainfo.xml  AppStream metadata (version templated)
  icons/capturador.svg             Vector icon (provisional, see below)
  icons/render-icons.ps1           Generates the hicolor PNGs with GDI+
  icons/hicolor/<N>x<N>/apps/capturador.png
  README.md                        This file
  out/                             Generated artifacts (ignored by git)
```

## Requirements

- A Linux host with Rust (the pinned toolchain in `rust-toolchain.toml`),
  `pkg-config`, `libxkbcommon-dev` and `libwayland-dev` to compile.
- Optional: `dpkg-deb` (Debian/Ubuntu), `desktop-file-utils` and
  `appstream` to validate the metadata, `linuxdeploy` and `appimagetool`
  for the AppImage.
- Windows: PowerShell 5.1 and `tar.exe` (included since Windows 10) for
  `build-deb.ps1`.

## One version, one source

The application version lives only in `Cargo.toml`. The scripts read it with
`awk` (`common.sh`) or a regex (`build-deb.ps1`); nothing hardcodes it.

`es.capturador.Capturador.metainfo.xml` carries `@VERSION@` and
`@RELEASE_DATE@`; the build scripts substitute them from `Cargo.toml` and
`SOURCE_DATE_EPOCH` (or today). The desktop file has no application version
(the `Version=1.5` key is the desktop-entry spec version).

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
3. Writes `DEBIAN/control` (`Depends` from `readelf` + the dlopen libraries,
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

`Depends` is derived at build time: linked libraries are mapped to Debian
packages with `readelf` + `dpkg -S`, and the libraries Rune loads with
`dlopen` are added explicitly (`libxkbcommon0`, `libwayland-client0`,
`libxcb1`, `libvulkan1`, plus `libc6`). `Recommends` carries the optional
desktop pieces: Vulkan drivers, the portal frontend and a backend, Zenity or
KDialog, fontconfig, hicolor icons and a D-Bus session.

The package is built against the glibc of the build host. A .deb built on
Ubuntu 24.04 (glibc 2.39) will not run on older distributions; build on the
oldest supported runner (or a container) for wide compatibility. This is not
solved by the script.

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

## Building the tarball

```sh
packaging/linux/build-tarball.sh
packaging/linux/build-tarball.sh --skip-build
```

Output `Capturador-<version>-<uname -m>.tar.gz` (plus `.sha256`): the
binary, `install.sh` (per-user install into `${PREFIX:-$HOME/.local}`),
`README.txt`, desktop entry, icons, metainfo and docs.

## Desktop metadata

- **Application id:** this tree uses `es.capturador.Capturador` (the id named
  in this task). `src/platform/linux/lifecycle.rs` uses
  `com.capturador.Capturador` for single-instance, and the packaging research
  recommends `com.capturador.Capturador` everywhere. They must be unified
  before release; the desktop file, metainfo, icon name and package paths all
  depend on the choice.
- **StartupWMClass:** `capturador`, because the app does not call
  `rune::set_app_id`: winit derives `WM_CLASS` from `argv[0]` (verified in
  the vendored winit source). If `rune::set_app_id(...)` is added, this key
  must change to that id, or window-to-menu association breaks on Wayland.
- **MimeType:** intentionally absent. The app does not open files passed as
  arguments; captures are produced internally and saved through a dialog.
- **Screenshots:** intentionally absent from AppStream. The images in
  `docs/capturas/` are development captures with no public URLs, and
  AppStream wants hosted screenshot URLs.
- **Icon:** the project has no brand icon (the Windows installer uses the
  generic executable icon). `icons/capturador.svg` is a provisional design
  made for this packaging work; `render-icons.ps1` generated the hicolor
  PNGs with GDI+ (no new tool). Replace both when a real brand asset exists.
  On Linux the SVG can be re-rendered with `rsvg-convert` or Inkscape.
- **Licence:** the project declares none (no `LICENSE`, no `license` field).
  Nothing here invents one: `project_license` is `NOASSERTION` and the
  Debian copyright file says so explicitly. AppStream requires a real SPDX
  license, so **the package must not be published until the owner chooses
  one**; then set `license` in `Cargo.toml`, replace `NOASSERTION`, and update
  the copyright file. `metadata_license` (`CC0-1.0`) covers only this
  metadata file. Third-party notices stay in `packaging/TERCEROS.txt` and
  `packaging/licenses/`.
- **Maintainer:** `Javier Cordero <javicordero@users.noreply.github.com>`
  (GitHub noreply address, as the research suggests) until a public address
  is decided.

## CI

`.github/workflows/ci.yml` gets a `linux-package` job on `ubuntu-latest`:
it installs the build libraries plus `desktop-file-utils` and `appstream`,
builds the `.deb` and the tarball, and uploads them with
`actions/upload-artifact`. The AppImage step is commented out: it needs two
downloaded AppImages and FUSE, and the AppDir has not been validated on a real
Linux desktop yet.

Signing: a standalone `.deb` is not signed; for now GitHub Releases plus a
`SHA256SUMS` file is enough. An apt repository (signed `InRelease`) is only
needed for `apt upgrade`.

## What was validated on Windows, and what is not

Validated here:

- `cargo test --locked` in the worktree: 966 passed, 4 failed, 3 ignored.
  The four failures (`ui::tests::a_capture_shows_the_toast_instead_of_the_gallery`,
  `autosave_does_not_reappear_in_ui`,
  `toggle_session_starts_exactly_one_capture_and_finish_none`,
  `window_creation_keeps_the_native_round_calls`) come from the UI test
  helpers on the base sources, not from packaging: no Rust source changed
  here (only `Cargo.toml` metadata and files under `packaging/linux/`).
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
- `build-appimage.sh` with `linuxdeploy`/`appimagetool` and FUSE.
- `build-tarball.sh` with a real binary and `install.sh`.
- Runtime behaviour: X11 capture, global hotkeys, tray, clipboard, portals,
  Vulkan drivers, Wayland.
- The glibc baseline and the exact `Depends` list of the real binary.
