#!/bin/sh
# Builds a Capturador AppImage on Linux.
#
# Stages an AppDir (binary, desktop file, hicolor icons, AppStream metadata),
# then runs linuxdeploy (if installed) to bundle the shared libraries and
# appimagetool to produce the .AppImage. With --appdir-only it stops after
# staging, which is the only mode that also works outside Linux.
#
# Usage:
#   packaging/linux/build-appimage.sh
#   packaging/linux/build-appimage.sh --skip-build
#   packaging/linux/build-appimage.sh --binary path/to/capturador
#   packaging/linux/build-appimage.sh --appdir-only
#   packaging/linux/build-appimage.sh --output dir
#
# Tools: linuxdeploy and appimagetool in PATH (or LINUXDEPLOY / APPIMAGETOOL).
# This script is not tested on Windows and does not build the real binary here.

set -eu

LINUX_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
. "$LINUX_DIR/common.sh"

usage() {
    awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "$0"
}

OUTPUT_DIR=$LINUX_DIR/out
BINARY=
SKIP_BUILD=0
APPDIR_ONLY=0

while [ $# -gt 0 ]; do
    case $1 in
        --binary)
            [ $# -ge 2 ] || die "--binary needs a path"
            BINARY=$2
            shift 2
            ;;
        --output)
            [ $# -ge 2 ] || die "--output needs a directory"
            OUTPUT_DIR=$2
            shift 2
            ;;
        --skip-build)
            SKIP_BUILD=1
            shift
            ;;
        --appdir-only)
            APPDIR_ONLY=1
            shift
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        *) die "unknown option: $1 (see --help)" ;;
    esac
done

if [ "$APPDIR_ONLY" -eq 0 ] && [ "$(uname -s)" != Linux ]; then
    die "AppImage creation needs Linux; use --appdir-only to just stage the AppDir"
fi

VERSION=$(app_version)
TARGET_DIR=${CARGO_TARGET_DIR:-$REPO_ROOT/target}
if [ -z "$BINARY" ]; then
    BINARY=$TARGET_DIR/release/$APP_NAME
    if [ "$SKIP_BUILD" -eq 0 ]; then
        note "Building $APP_NAME $VERSION: cargo build --release --locked"
        (cd "$REPO_ROOT" && cargo build --release --locked)
    elif [ ! -f "$BINARY" ]; then
        die "--skip-build: $BINARY does not exist"
    fi
fi
[ -f "$BINARY" ] || die "binary not found: $BINARY"
check_elf "$BINARY"

APPDIR=$OUTPUT_DIR/Capturador.AppDir
rm -rf "$APPDIR"
install_binary "$APPDIR" "$BINARY"
install_metadata "$APPDIR"

# The AppImage spec expects the desktop file and an icon named like Icon= at
# the AppDir root, plus .DirIcon for file managers.
cp "$LINUX_DIR/$APP_ID.desktop" "$APPDIR/$APP_ID.desktop"
cp "$LINUX_DIR/icons/hicolor/512x512/apps/$APP_NAME.png" "$APPDIR/$APP_NAME.png"
cp "$LINUX_DIR/icons/hicolor/512x512/apps/$APP_NAME.png" "$APPDIR/.DirIcon"

# linuxdeploy leaves AppRun as a symlink to the binary. The main binary
# finds its bundled libraries through RUNPATH $ORIGIN/../lib, but the
# bundled GStreamer plugins carry RUNPATH $ORIGIN (= usr/lib/gstreamer-1.0),
# which does not contain libgstbase & friends, so they resolve against the
# host libraries. On a distro newer than the build host that mixes GStreamer
# versions (e.g. undefined symbol gst_vec_deque_free) and every bundled
# plugin fails to load. Replace the symlink with a small wrapper that puts
# the bundled libraries and plugins first (keeping any user values after
# them) and execs the real binary, preserving arguments and exit status.
install_app_run_wrapper() {
    rm -f "$APPDIR/AppRun"
    cat > "$APPDIR/AppRun" <<'APP_RUN_EOF'
#!/bin/sh
# Capturador AppImage entry point: prefer the bundled libraries and
# GStreamer plugins over the host ones, then exec the real binary.
APPDIR=${APPDIR:-$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)}
export APPDIR
if [ -d "$APPDIR/usr/lib" ]; then
    LD_LIBRARY_PATH="$APPDIR/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
    export LD_LIBRARY_PATH
fi
if [ -d "$APPDIR/usr/lib/gstreamer-1.0" ]; then
    GST_PLUGIN_PATH="$APPDIR/usr/lib/gstreamer-1.0${GST_PLUGIN_PATH:+:$GST_PLUGIN_PATH}"
    export GST_PLUGIN_PATH
    if [ -x "$APPDIR/usr/lib/gstreamer-1.0/gst-plugin-scanner" ]; then
        GST_PLUGIN_SCANNER="$APPDIR/usr/lib/gstreamer-1.0/gst-plugin-scanner"
        export GST_PLUGIN_SCANNER
    fi
fi
# Hosts without libxkbcommon-x11 cannot open an X11 window: use the bundled
# copy there, and only there. Hosts that have it keep their own.
if [ -d "$APPDIR/usr/lib/xkb-fallback" ]; then
    XKB_LIBS=$(PATH="$PATH:/usr/sbin:/sbin" ldconfig -p 2>/dev/null || true)
    case $XKB_LIBS in
        '' | *libxkbcommon-x11.so.0*) ;;
        *)
            LD_LIBRARY_PATH="$APPDIR/usr/lib/xkb-fallback${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
            export LD_LIBRARY_PATH
            ;;
    esac
    unset XKB_LIBS
fi
exec "$APPDIR/usr/bin/capturador" "$@"
APP_RUN_EOF
    chmod +x "$APPDIR/AppRun"
}

# winit loads libxkbcommon-x11 with dlopen, so linuxdeploy cannot see it, and
# minimal X11 systems lack it. Bundle it apart from usr/lib, together with the
# libxkbcommon it was built with (they share internals and must match). AppRun
# uses this directory only when the host has no libxkbcommon-x11.
install_xkb_fallback() {
    dest=$APPDIR/usr/lib/xkb-fallback
    mkdir -p "$dest"
    for lib in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
        src=$(PATH="$PATH:/usr/sbin:/sbin" ldconfig -p |
            awk -v lib="$lib" '$1 == lib && /x86-64|AArch64/ { print $NF; exit }')
        [ -n "$src" ] || die "$lib not found: install libxkbcommon-x11 (libxkbcommon-x11-0 on Debian/Ubuntu)"
        cp -L "$src" "$dest/$lib"
    done
}

if [ "$APPDIR_ONLY" -eq 1 ]; then
    install_app_run_wrapper
    note "AppDir ready: $APPDIR"
    exit 0
fi

# The scroll-capture pipeline (pipewiresrc ! videoconvert ! fakesink) loads
# its GStreamer plugins with dlopen, so linuxdeploy would never bundle them
# from DT_NEEDED alone. Stage the plugins and the plugin scanner next to the
# bundled libgstreamer before linuxdeploy runs: it then bundles their
# libraries too, and the bundled libgstreamer finds the plugins beside
# itself instead of in the host plugin directory (which the AppImage
# runtime does not shadow, but a relocated libgstreamer does not search).
GST_PLUGIN_SRC=
for dir in /usr/lib/gstreamer-1.0 \
    /usr/lib/x86_64-linux-gnu/gstreamer-1.0 \
    /usr/lib/aarch64-linux-gnu/gstreamer-1.0 \
    /usr/lib/arm-linux-gnueabihf/gstreamer-1.0 \
    /usr/local/lib/gstreamer-1.0; do
    if [ -f "$dir/libgstpipewire.so" ]; then
        GST_PLUGIN_SRC=$dir
        break
    fi
done
[ -n "$GST_PLUGIN_SRC" ] || die "libgstpipewire.so not found: install the GStreamer PipeWire plugin (gstreamer1.0-pipewire on Debian/Ubuntu)"
GST_PLUGIN_DEST=$APPDIR/usr/lib/gstreamer-1.0
mkdir -p "$GST_PLUGIN_DEST"
cp "$GST_PLUGIN_SRC/libgstpipewire.so" "$GST_PLUGIN_DEST/"
if [ -f "$GST_PLUGIN_SRC/libgstvideoconvert.so" ]; then
    cp "$GST_PLUGIN_SRC/libgstvideoconvert.so" "$GST_PLUGIN_DEST/"
elif [ -f "$GST_PLUGIN_SRC/libgstvideoconvertscale.so" ]; then
    cp "$GST_PLUGIN_SRC/libgstvideoconvertscale.so" "$GST_PLUGIN_DEST/"
else
    die "no videoconvert plugin in $GST_PLUGIN_SRC: install gstreamer1.0-plugins-base"
fi
[ -f "$GST_PLUGIN_SRC/libgstcoreelements.so" ] || die "libgstcoreelements.so (fakesink) not found in $GST_PLUGIN_SRC: install gstreamer1.0-plugins-base"
cp "$GST_PLUGIN_SRC/libgstcoreelements.so" "$GST_PLUGIN_DEST/"
# gst-plugin-scanner does not sit beside the plugins on every distro:
# Arch keeps it in the plugin directory, while Ubuntu puts it in
# <libdir>/gstreamer1.0/gstreamer-1.0/. Discover it instead of assuming
# the plugin directory, so both layouts work.
GST_PLUGIN_SCANNER_SRC=
GST_LIBDIR=
if command -v pkg-config >/dev/null 2>&1; then
    GST_LIBDIR=$(pkg-config --variable=libdir gstreamer-1.0 2>/dev/null || true)
fi
for candidate in "${GST_PLUGIN_SCANNER:-}" \
    "$GST_PLUGIN_SRC/gst-plugin-scanner" \
    "$(dirname -- "$GST_PLUGIN_SRC")/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner" \
    "$(dirname -- "$GST_PLUGIN_SRC")/gstreamer1.0/gst-plugin-scanner" \
    "${GST_LIBDIR:+$GST_LIBDIR/gstreamer-1.0/gst-plugin-scanner}" \
    "${GST_LIBDIR:+$GST_LIBDIR/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner}" \
    "${GST_LIBDIR:+$GST_LIBDIR/gstreamer1.0/gst-plugin-scanner}" \
    "$(command -v gst-plugin-scanner 2>/dev/null || true)"; do
    if [ -n "$candidate" ] && [ -f "$candidate" ]; then
        GST_PLUGIN_SCANNER_SRC=$candidate
        break
    fi
done
[ -n "$GST_PLUGIN_SCANNER_SRC" ] || die "gst-plugin-scanner not found (checked GST_PLUGIN_SCANNER, $GST_PLUGIN_SRC, the Ubuntu gstreamer1.0 layout, pkg-config libdir and PATH): install libgstreamer1.0-0"
cp "$GST_PLUGIN_SCANNER_SRC" "$GST_PLUGIN_DEST/"

LINUXDEPLOY=${LINUXDEPLOY:-$(command -v linuxdeploy || true)}
APPIMAGETOOL=${APPIMAGETOOL:-$(command -v appimagetool || true)}
if [ -z "$LINUXDEPLOY" ] && [ -z "$APPIMAGETOOL" ]; then
    die "linuxdeploy and appimagetool not found.
  Install both in PATH (https://github.com/linuxdeploy/linuxdeploy,
  https://github.com/AppImage/appimagetool), or use --appdir-only."
fi

if [ -n "$LINUXDEPLOY" ]; then
    note "Bundling shared libraries with $LINUXDEPLOY"
    "$LINUXDEPLOY" --appdir "$APPDIR" \
        --desktop-file "$APPDIR/$APP_ID.desktop" \
        --icon-file "$APPDIR/$APP_NAME.png"
else
    warn "linuxdeploy not found: the AppImage will use the system libraries"
fi

# Install the wrapper after linuxdeploy, which (re)creates AppRun as a symlink.
install_app_run_wrapper

# After linuxdeploy, so it does not move these into usr/lib.
install_xkb_fallback

if [ -z "$APPIMAGETOOL" ]; then
    die "appimagetool not found; install it or use --appdir-only"
fi

ARCH=$(appimage_arch)
APPIMAGE=$OUTPUT_DIR/Capturador-${VERSION}-${ARCH}.AppImage
rm -f "$APPIMAGE" "$APPIMAGE.sha256" "$APPIMAGE.zsync"
# Lets AppImageUpdate and similar tools fetch only what changed.
UPDATE_INFO="gh-releases-zsync|javicordero|capturador|latest|Capturador-*-$ARCH.AppImage.zsync"
command -v zsyncmake >/dev/null 2>&1 ||
    warn "zsyncmake not found: no .zsync file, so this AppImage cannot be a delta update"
# appimagetool writes the .zsync file in the current directory.
( cd "$OUTPUT_DIR" &&
    ARCH=$ARCH "$APPIMAGETOOL" -u "$UPDATE_INFO" "$(basename "$APPDIR")" "$(basename "$APPIMAGE")" )
chmod +x "$APPIMAGE"
( cd "$OUTPUT_DIR" && sha256sum "$(basename "$APPIMAGE")" > "$(basename "$APPIMAGE").sha256" )

note ""
note "AppImage: $APPIMAGE"
note "  bytes:  $(wc -c < "$APPIMAGE" | tr -d ' ')"
note "  sha256: $(cut -d' ' -f1 "$APPIMAGE.sha256")"
note "  run:    chmod +x \"$APPIMAGE\" && \"$APPIMAGE\" (FUSE) or --appimage-extract-and-run"
exit 0
