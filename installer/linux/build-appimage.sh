#!/bin/bash
# Build an AppImage from a compiled signex binary. AppImage is a
# single-file portable Linux app — users download, chmod +x, run.
#
# Invocation:
#   installer/linux/build-appimage.sh <binary_path> <version> <arch>
#
#   <arch> — "x86_64" or "aarch64".
# Output: Signex-<version>-<arch>.AppImage in the CWD.
#
# Another product name comes from the environment (installer/product.sh).

set -euo pipefail

BINARY_PATH="${1:?usage: build-appimage.sh <binary> <version> <arch>}"
VERSION="${2:?missing version}"
ARCH="${3:?missing arch}"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=../product.sh
source "$SCRIPT_DIR/../product.sh"

WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

APP_DIR="$WORK_DIR/Signex.AppDir"
mkdir -p "$APP_DIR/usr/bin"
mkdir -p "$APP_DIR/usr/share/applications"
mkdir -p "$APP_DIR/usr/share/icons/hicolor/128x128/apps"
mkdir -p "$APP_DIR/usr/share/icons/hicolor/256x256/apps"
mkdir -p "$APP_DIR/usr/share/icons/hicolor/512x512/apps"

cp "$BINARY_PATH" "$APP_DIR/usr/bin/$PRODUCT_BIN"
chmod +x "$APP_DIR/usr/bin/$PRODUCT_BIN"

# Stock library -> usr/share/signex/library (the app resolves it as
# <exe dir>/../share/signex/library). Skipped on a clone without the assets.
STOCK_LIB="$(cd "$SCRIPT_DIR/../.." && pwd)/assets/stock-library"
if [[ -f "$STOCK_LIB/Stock.snxlib" ]]; then
    mkdir -p "$APP_DIR/usr/share/signex/library"
    cp -R "$STOCK_LIB/." "$APP_DIR/usr/share/signex/library/"
    find "$APP_DIR/usr/share/signex/library" \( -name .git -o -name .gitkeep \) -exec rm -rf {} +
fi

# Licenses of the fonts compiled into the binary (#1179).
bash "$SCRIPT_DIR/../copy-font-licenses.sh" "$APP_DIR/usr/share/doc/$PRODUCT_BIN/fonts"
# Licence, NOTICE and third-party notices (Apache-2.0 §4(d), #2487).
bash "$SCRIPT_DIR/../copy-notices.sh" "$APP_DIR/usr/share/doc/$PRODUCT_BIN"
copy_product_licenses "$APP_DIR/usr/share/doc/$PRODUCT_BIN"

# AppRun — the entry point AppImage calls.
cat > "$APP_DIR/AppRun" <<APPRUN_EOF
#!/bin/bash
HERE="\$(dirname "\$(readlink -f "\$0")")"
exec "\$HERE/usr/bin/$PRODUCT_BIN" "\$@"
APPRUN_EOF
chmod +x "$APP_DIR/AppRun"

# Top-level .desktop for AppImage tooling.
cat > "$APP_DIR/$PRODUCT_BIN.desktop" <<DESKTOP_EOF
[Desktop Entry]
Type=Application
Name=$PRODUCT_NAME
Comment=AI-first EDA editor
Exec=$PRODUCT_BIN %F
Icon=$PRODUCT_BIN
Categories=Development;Electronics;Engineering;
MimeType=application/vnd.alpcaner.signex.snxprj;application/vnd.alpcaner.signex.snxsch;application/vnd.alpcaner.signex.snxpcb;application/vnd.alpcaner.signex.snxfpt;application/vnd.alpcaner.signex.snxsim;application/vnd.alpcaner.signex.snxlib;application/vnd.alpcaner.signex.snxsym;application/vnd.alpcaner.signex.snxblk;application/vnd.alpcaner.signex.snxpkg;application/vnd.alpcaner.signex.snxmat;application/vnd.alpcaner.signex.snxcfg;application/vnd.alpcaner.signex.snxmod;
Terminal=false
DESKTOP_EOF
cp "$APP_DIR/$PRODUCT_BIN.desktop" "$APP_DIR/usr/share/applications/$PRODUCT_BIN.desktop"

cp "$(product_png 256)" "$APP_DIR/$PRODUCT_BIN.png"
for size in 128 256 512; do
    cp "$(product_png $size)" "$APP_DIR/usr/share/icons/hicolor/${size}x${size}/apps/$PRODUCT_BIN.png"
done

# appimagetool runtime (linuxdeploy in CI handles this; fall back to
# appimagetool AppImage if available locally).
if [[ -n "${APPIMAGETOOL:-}" ]]; then
    TOOL="$APPIMAGETOOL"
elif command -v appimagetool &>/dev/null; then
    TOOL="$(command -v appimagetool)"
elif [[ -x "$SCRIPT_DIR/appimagetool" ]]; then
    TOOL="$SCRIPT_DIR/appimagetool"
else
    echo "appimagetool not found. Set APPIMAGETOOL=/path/to/appimagetool or place it next to build-appimage.sh." >&2
    exit 1
fi

OUTPUT="${PRODUCT_NAME// /-}-$VERSION-$ARCH.AppImage"
rm -f "$OUTPUT"

ARCH="$ARCH" "$TOOL" --no-appstream "$APP_DIR" "$OUTPUT"

chmod +x "$OUTPUT"
echo "Built $OUTPUT"
