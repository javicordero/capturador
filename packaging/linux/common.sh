# Helpers shared by the Linux packaging scripts.
#
# Usage, from a script that lives in packaging/linux/:
#
#   LINUX_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
#   . "$LINUX_DIR/common.sh"
#
# The caller owns the shell options (set -eu) and the exit message.
# This file is POSIX sh and only runs on Linux/Unix-like hosts.

REPO_ROOT=$(CDPATH= cd -- "$LINUX_DIR/../.." && pwd)
PACKAGING_DIR=$LINUX_DIR
# Application id, shared with src/platform/linux/lifecycle.rs (APP_ID).
APP_ID=com.capturador.Capturador
APP_NAME=capturador
CARGO_TOML=$REPO_ROOT/Cargo.toml

die() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}

note() {
    printf '%s\n' "$*"
}

warn() {
    printf 'warning: %s\n' "$*" >&2
}

# Reads one quoted value from the [package] table of Cargo.toml.
# Args: key (version, repository).
cargo_package_field() {
    awk -v key="$1" '
        /^[[:space:]]*\[/ {
            in_package = ($0 ~ /^[[:space:]]*\[package\][[:space:]]*$/)
            next
        }
        in_package && $0 ~ "^[[:space:]]*" key "[[:space:]]*=" {
            sub(/^[^"]*"/, "")
            sub(/".*$/, "")
            print
            exit
        }
    ' "$CARGO_TOML"
}

# The application version, from the single source of truth: Cargo.toml.
app_version() {
    version=$(cargo_package_field version)
    [ -n "$version" ] || die "no [package] version in $CARGO_TOML"
    printf '%s\n' "$version"
}

# The project URL declared in Cargo.toml, if any.
project_url() {
    cargo_package_field repository
}

# Debian architecture for this machine (amd64 on x86_64, arm64 on aarch64...).
debian_arch() {
    if command -v dpkg >/dev/null 2>&1; then
        dpkg --print-architecture
        return
    fi
    case $(uname -m) in
        x86_64) echo amd64 ;;
        aarch64 | arm64) echo arm64 ;;
        armv7l | armv8l) echo armhf ;;
        i?86) echo i386 ;;
        riscv64) echo riscv64 ;;
        *) die "unknown machine $(uname -m); pass --arch" ;;
    esac
}

# AppImage architecture name.
appimage_arch() {
    case $(uname -m) in
        x86_64) echo x86_64 ;;
        aarch64 | arm64) echo aarch64 ;;
        armv7l | armv8l) echo armhf ;;
        i?86) echo i686 ;;
        *) die "unknown machine $(uname -m)" ;;
    esac
}

# YYYY-MM-DD, honouring SOURCE_DATE_EPOCH for reproducible builds.
release_date() {
    if [ -n "${SOURCE_DATE_EPOCH:-}" ]; then
        date -u -d "@$SOURCE_DATE_EPOCH" +%Y-%m-%d 2>/dev/null ||
            date -u -r "$SOURCE_DATE_EPOCH" +%Y-%m-%d 2>/dev/null ||
            date -u +%Y-%m-%d
    else
        date -u +%Y-%m-%d
    fi
}

# Renders the AppStream file with the Cargo.toml version and the release date.
# Args: output path.
render_metainfo() {
    out=$1
    version=$(app_version)
    date=$(release_date)
    mkdir -p "$(dirname "$out")"
    release_type=development
    if [ "${GITHUB_REF:-}" = "refs/tags/v$version" ]; then
        release_type=stable
    fi
    sed -e "s/type=\"development\"/type=\"$release_type\"/" \
        -e "s/@VERSION@/$version/g" -e "s/@RELEASE_DATE@/$date/g" \
        "$LINUX_DIR/$APP_ID.metainfo.xml" > "$out"
}

# Installs the desktop file, hicolor icons and AppStream metadata under ROOT.
# Args: staging root.
install_metadata() {
    root=$1
    install -Dm644 "$LINUX_DIR/$APP_ID.desktop" \
        "$root/usr/share/applications/$APP_ID.desktop"
    render_metainfo "$root/usr/share/metainfo/$APP_ID.metainfo.xml"
    for png in "$LINUX_DIR/icons/hicolor"/*x*/apps/"$APP_NAME".png; do
        [ -f "$png" ] || die "no hicolor PNGs; run python packaging/icons/build-icons.py"
        size=$(basename "$(dirname "$(dirname "$png")")")
        install -Dm644 "$png" "$root/usr/share/icons/hicolor/$size/apps/$APP_NAME.png"
    done
    install -Dm644 "$LINUX_DIR/icons/$APP_NAME.svg" \
        "$root/usr/share/icons/hicolor/scalable/apps/$APP_NAME.svg"
}

# Installs the compiled binary as usr/bin/capturador.
# Args: staging root, binary path.
install_binary() {
    root=$1
    binary=$2
    [ -f "$binary" ] || die "binary not found: $binary"
    install -Dm755 "$binary" "$root/usr/bin/$APP_NAME"
}

# Rejects anything that is not an ELF executable: a Windows .exe must never be
# packaged as if it were the Linux binary.
check_elf() {
    binary=$1
    magic=$(od -An -tx1 -N4 "$binary" | tr -d ' \n')
    [ "$magic" = 7f454c46 ] ||
        die "$binary is not an ELF executable (magic: $magic); build it on Linux"
}

# Creates a tar.gz with stable metadata (GNU tar when available).
# Args: directory, output, paths...
make_tar() {
    dir=$1
    out=$2
    shift 2
    epoch=${SOURCE_DATE_EPOCH:-$(date +%s)}
    if tar --version 2>/dev/null | grep -q 'GNU tar'; then
        (cd "$dir" && GZIP=-n tar --sort=name --mtime="@$epoch" --owner=0 --group=0 \
            --numeric-owner -czf "$out" "$@")
    else
        (cd "$dir" && GZIP=-n tar -czf "$out" "$@")
    fi
}

# Installed size in KiB, as the Debian Installed-Size field expects.
installed_size_kib() {
    du -sk "$1" | cut -f1
}

# Runtime Depends: linked libraries mapped to their Debian packages, plus the
# libraries Rune loads with dlopen (they never appear in DT_NEEDED).
# Args: binary path.
runtime_depends() {
    binary=$1
    packages=
    if command -v readelf >/dev/null 2>&1 && command -v dpkg >/dev/null 2>&1; then
        for soname in $(readelf -d "$binary" 2>/dev/null |
            sed -n 's/.*NEEDED.*\[\(.*\)\]/\1/p'); do
            package=$(dpkg -S "$soname" 2>/dev/null | head -n 1 | cut -d: -f1) || true
            if [ -n "$package" ] && [ "$package" != libc6 ]; then packages="$packages,$package"; fi
        done
    fi
    # Require the highest GLIBC symbol version imported by this binary.
    libc=libc6
    if command -v readelf >/dev/null 2>&1; then
        minimum=$(LC_ALL=C readelf --version-info "$binary" 2>/dev/null |
            sed -n 's/.*Name: GLIBC_\([0-9][0-9.]*\) .*/\1/p' | sort -V | tail -1)
        if [ -n "$minimum" ]; then libc="libc6 (>= $minimum)"; fi
    fi
    # Loaded at run time (dlopen), so readelf cannot see them:
    # xkbcommon (keyboard), wayland-client, libxcb (X11) and Vulkan (rendering).
    packages="$packages,$libc,libxkbcommon0,libwayland-client0,libxcb1,libvulkan1,libgstreamer1.0-0"
    printf '%s\n' "$packages" |
        tr ',' '\n' |
        sed 's/^[[:space:]]*//;s/[[:space:]]*$//' |
        grep -v '^$' |
        sort -u |
        paste -sd, - |
        sed 's/,/, /g'
}

# Writes the Debian copyright file. Capturador is MIT, so the file declares
# that license and includes its full notice and permission text.
# Args: staging root.
install_docs() {
    root=$1
    docdir="$root/usr/share/doc/$APP_NAME"
    install -d "$docdir"
    cp "$REPO_ROOT/packaging/TERCEROS.txt" "$docdir/TERCEROS.txt"
    cp -R "$REPO_ROOT/packaging/licenses" "$docdir/licenses"
    cp "$REPO_ROOT/LICENSE" "$docdir/LICENSE"
    url=$(project_url)
    {
        printf 'Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/\n'
        printf 'Upstream-Name: Capturador\n'
        if [ -n "$url" ]; then printf 'Source: %s\n' "$url"; fi
        printf 'Files: *\n'
        printf 'Copyright: 2026 Javi Cordero\n'
        printf 'License: MIT\n'
        printf ' Permission is hereby granted, free of charge, to any person obtaining a copy\n'
        printf ' of this software and associated documentation files (the "Software"), to deal\n'
        printf ' in the Software without restriction, including without limitation the rights\n'
        printf ' to use, copy, modify, merge, publish, distribute, sublicense, and/or sell\n'
        printf ' copies of the Software, and to permit persons to whom the Software is\n'
        printf ' furnished to do so, subject to the following conditions:\n'
        printf ' .\n'
        printf ' The above copyright notice and this permission notice shall be included in all\n'
        printf ' copies or substantial portions of the Software.\n'
        printf ' .\n'
        printf ' THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR\n'
        printf ' IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,\n'
        printf ' FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE\n'
        printf ' AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER\n'
        printf ' LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,\n'
        printf ' OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE\n'
        printf ' SOFTWARE.\n'
    } > "$docdir/copyright"
}

# Runs the optional desktop/AppStream validators when the host has them.
# Args: staging root.
validate_metadata() {
    root=$1
    if command -v desktop-file-validate >/dev/null 2>&1; then
        desktop-file-validate "$root/usr/share/applications/$APP_ID.desktop"
    else
        warn "desktop-file-validate not found; desktop entry not validated"
    fi
    if command -v appstreamcli >/dev/null 2>&1; then
        if ! appstreamcli validate --no-net \
            "$root/usr/share/metainfo/$APP_ID.metainfo.xml"; then
            warn "appstreamcli validate reported issues (see output above)"
        fi
    else
        warn "appstreamcli not found; AppStream metadata not validated"
    fi
}
