#!/bin/bash
# Build a Debian .deb package from a compiled signex binary.
# Produces: signex_<version>_<arch>.deb (Debian naming convention).
#
# Invocation:
#   installer/linux/build-deb.sh <binary_path> <version> <arch>
#
#   <arch> — "amd64" (x86_64) or "arm64" (aarch64) in Debian terminology.
#
# Another product name comes from the environment (installer/product.sh).

set -euo pipefail

BINARY_PATH="${1:?usage: build-deb.sh <binary> <version> <arch>}"
VERSION="${2:?missing version}"
ARCH="${3:?missing arch}"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=../product.sh
source "$SCRIPT_DIR/../product.sh"

# The libc6 floor is the glibc ceiling the binary was checked against
# (scripts/glibc-ceiling.txt, #3718): it needs no newer glibc, so no older
# one may install it.
GLIBC_FLOOR="$({ grep -v '^#' "$SCRIPT_DIR/../../scripts/glibc-ceiling.txt" || true; } | { grep -v '^[[:space:]]*$' || true; })"
if [[ ! "$GLIBC_FLOOR" =~ ^[0-9]+\.[0-9]+$ ]]; then
  echo "scripts/glibc-ceiling.txt must hold one version line, as 2.35" >&2
  exit 1
fi

WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

PKG_DIR="$WORK_DIR/${PRODUCT_BIN}_${VERSION}_${ARCH}"
# The binary looks for <exe dir>/../share/signex/library, and no file may be
# in two packages, so another product lives in its own folder under /opt with
# a link in /usr/bin.
if [[ "$PRODUCT_BIN" == signex ]]; then
  PREFIX="$PKG_DIR/usr"
else
  PREFIX="$PKG_DIR/opt/$PRODUCT_BIN"
  mkdir -p "$PREFIX/bin"
fi
DOC_DIR="$PKG_DIR/usr/share/doc/$PRODUCT_BIN"
mkdir -p "$PKG_DIR/DEBIAN"
mkdir -p "$PKG_DIR/usr/bin"
mkdir -p "$PKG_DIR/usr/share/applications"
mkdir -p "$PKG_DIR/usr/share/icons/hicolor/128x128/apps"
mkdir -p "$PKG_DIR/usr/share/icons/hicolor/256x256/apps"
mkdir -p "$PKG_DIR/usr/share/icons/hicolor/512x512/apps"
mkdir -p "$PKG_DIR/usr/share/icons/hicolor/scalable/apps"
mkdir -p "$PKG_DIR/usr/share/icons/hicolor/scalable/mimetypes"
mkdir -p "$PKG_DIR/usr/share/mime/packages"
mkdir -p "$DOC_DIR"

cp "$BINARY_PATH" "$PREFIX/bin/$PRODUCT_BIN"
# Licenses of the fonts compiled into the binary (#1179).
bash "$SCRIPT_DIR/../copy-font-licenses.sh" "$DOC_DIR/fonts"
# Licence, NOTICE and third-party notices (Apache-2.0 §4(d), #2487).
bash "$SCRIPT_DIR/../copy-notices.sh" "$DOC_DIR"
copy_product_licenses "$DOC_DIR"
chmod 755 "$PREFIX/bin/$PRODUCT_BIN"
copy_textconv "$PREFIX/bin"
if [[ "$PRODUCT_BIN" != signex ]]; then
  ln -s "/opt/$PRODUCT_BIN/bin/$PRODUCT_BIN" "$PKG_DIR/usr/bin/$PRODUCT_BIN"
fi

# Stock library -> /usr/share/signex/library (the app resolves it as
# <exe dir>/../share/signex/library). Skipped on a clone without the assets.
STOCK_LIB="$(cd "$SCRIPT_DIR/../.." && pwd)/assets/stock-library"
if [[ -f "$STOCK_LIB/Stock.snxlib" ]]; then
  mkdir -p "$PREFIX/share/signex/library"
  cp -R "$STOCK_LIB/." "$PREFIX/share/signex/library/"
  find "$PREFIX/share/signex/library" \( -name .git -o -name .gitkeep \) -exec rm -rf {} +
fi

# Application icons for desktop launchers. The desktop entry below
# uses Icon=<bin>, so hicolor app icons must be installed under the
# matching basename at each available size.
for size in 128 256 512; do
  cp "$(product_png $size)" "$PKG_DIR/usr/share/icons/hicolor/${size}x${size}/apps/$PRODUCT_BIN.png"
done

# Signex file-format icons (SVG) — Linux uses the SVG source
# directly, scaled by the desktop environment. Names follow the
# freedesktop.org MIME-icon convention
# `application-vnd.alpcaner.<bin>.<ext>.svg`; the MIME types below
# name them, so another product has files of its own here too.
MIME_ICON="application-vnd.alpcaner.$PRODUCT_BIN"
REPO_ROOT_FOR_ICONS="$(cd "$SCRIPT_DIR/../.." && pwd)"
FILE_ICON_DIR="$REPO_ROOT_FOR_ICONS/crates/signex-app/assets/icons/files"
for ext in snxprj snxsch snxpcb snxfpt snxsim snxlib snxsym snxblk snxpkg snxmat snxcfg snxmod; do
  src="$FILE_ICON_DIR/$ext.svg"
  if [[ -f "$src" ]]; then
    cp "$src" "$PKG_DIR/usr/share/icons/hicolor/scalable/mimetypes/$MIME_ICON.$ext.svg"
  fi
done

# freedesktop.org MIME XML — one glob per Signex extension.
cat > "$PKG_DIR/usr/share/mime/packages/$PRODUCT_BIN.xml" <<MIME_EOF
<?xml version="1.0" encoding="UTF-8"?>
<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
  <mime-type type="application/vnd.alpcaner.signex.snxprj">
    <comment>Signex Project</comment>
    <glob pattern="*.snxprj"/>
    <icon name="$MIME_ICON.snxprj"/>
  </mime-type>
  <mime-type type="application/vnd.alpcaner.signex.snxsch">
    <comment>Signex Schematic</comment>
    <glob pattern="*.snxsch"/>
    <icon name="$MIME_ICON.snxsch"/>
  </mime-type>
  <mime-type type="application/vnd.alpcaner.signex.snxpcb">
    <comment>Signex PCB</comment>
    <glob pattern="*.snxpcb"/>
    <icon name="$MIME_ICON.snxpcb"/>
  </mime-type>
  <mime-type type="application/vnd.alpcaner.signex.snxfpt">
    <comment>Signex Footprint</comment>
    <glob pattern="*.snxfpt"/>
    <icon name="$MIME_ICON.snxfpt"/>
  </mime-type>
  <mime-type type="application/vnd.alpcaner.signex.snxsim">
    <comment>Signex Simulation</comment>
    <glob pattern="*.snxsim"/>
    <icon name="$MIME_ICON.snxsim"/>
  </mime-type>
  <mime-type type="application/vnd.alpcaner.signex.snxlib">
    <comment>Signex Library</comment>
    <glob pattern="*.snxlib"/>
    <icon name="$MIME_ICON.snxlib"/>
  </mime-type>
  <mime-type type="application/vnd.alpcaner.signex.snxsym">
    <comment>Signex Symbol</comment>
    <glob pattern="*.snxsym"/>
    <icon name="$MIME_ICON.snxsym"/>
  </mime-type>
  <mime-type type="application/vnd.alpcaner.signex.snxblk">
    <comment>Signex Block Diagram</comment>
    <glob pattern="*.snxblk"/>
    <icon name="$MIME_ICON.snxblk"/>
  </mime-type>
  <mime-type type="application/vnd.alpcaner.signex.snxpkg">
    <comment>Signex Package</comment>
    <glob pattern="*.snxpkg"/>
    <icon name="$MIME_ICON.snxpkg"/>
  </mime-type>
  <mime-type type="application/vnd.alpcaner.signex.snxmat">
    <comment>Signex PCB Material</comment>
    <glob pattern="*.snxmat"/>
    <icon name="$MIME_ICON.snxmat"/>
  </mime-type>
  <mime-type type="application/vnd.alpcaner.signex.snxcfg">
    <comment>Signex Config</comment>
    <glob pattern="*.snxcfg"/>
    <icon name="$MIME_ICON.snxcfg"/>
  </mime-type>
  <mime-type type="application/vnd.alpcaner.signex.snxmod">
    <comment>Signex SPICE Model</comment>
    <glob pattern="*.snxmod"/>
    <icon name="$MIME_ICON.snxmod"/>
  </mime-type>
</mime-info>
MIME_EOF

# Debian orders "1.0.0-rc.1" ABOVE "1.0.0" (the part after the hyphen is a
# revision), so an rc could never upgrade to the final release. A semver
# pre-release X.Y.Z-rc.N becomes X.Y.Z~rc.N in the control file, which sorts
# below X.Y.Z. The file name keeps the tag's version string.
DEB_VERSION="${VERSION/-/\~}"

# Control file — Installed-Size is approx (binary + assets); dpkg-deb
# computes the actual compressed size when it builds.
INSTALLED_SIZE=$(du -sk "$PKG_DIR/usr" | cut -f1)
if [[ "$PRODUCT_BIN" != signex ]]; then
  INSTALLED_SIZE=$(( INSTALLED_SIZE + $(du -sk "$PREFIX" | cut -f1) ))
fi
cat > "$PKG_DIR/DEBIAN/control" <<CONTROL_EOF
Package: $PRODUCT_BIN
Version: $DEB_VERSION
Section: electronics
Priority: optional
Architecture: $ARCH
Depends: libc6 (>= $GLIBC_FLOOR), libgcc-s1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libx11-6, libxcursor1, libxrandr2, libxi6, libxinerama1, libvulkan1
Installed-Size: $INSTALLED_SIZE
Maintainer: alpCaner <alpcaner92@gmail.com>
Homepage: $PRODUCT_URL
Description: AI-first EDA editor
 $PRODUCT_NAME is an electronics design automation editor with an
 Altium-inspired interaction layer and native .snx* file
 formats.
CONTROL_EOF

# .desktop entry for menu integration. MimeType covers the Signex
# native extensions declared in `usr/share/mime/packages/<bin>.xml`.
cat > "$PKG_DIR/usr/share/applications/$PRODUCT_BIN.desktop" <<DESKTOP_EOF
[Desktop Entry]
Type=Application
Name=$PRODUCT_NAME
Comment=AI-first EDA editor
Exec=/usr/bin/$PRODUCT_BIN %F
Icon=$PRODUCT_BIN
Terminal=false
Categories=Development;Electronics;Engineering;
MimeType=application/vnd.alpcaner.signex.snxprj;application/vnd.alpcaner.signex.snxsch;application/vnd.alpcaner.signex.snxpcb;application/vnd.alpcaner.signex.snxfpt;application/vnd.alpcaner.signex.snxsim;application/vnd.alpcaner.signex.snxlib;application/vnd.alpcaner.signex.snxsym;application/vnd.alpcaner.signex.snxblk;application/vnd.alpcaner.signex.snxpkg;application/vnd.alpcaner.signex.snxmat;application/vnd.alpcaner.signex.snxcfg;application/vnd.alpcaner.signex.snxmod;
StartupNotify=true
DESKTOP_EOF

# postinst / postrm refresh the MIME + icon caches so Nautilus and
# friends pick up the new .snx*** types without a logout. Both
# scripts tolerate missing tools (update-mime-database, update-desktop-database,
# gtk-update-icon-cache) silently — user may be on a minimal install.
cat > "$PKG_DIR/DEBIAN/postinst" <<'POSTINST_EOF'
#!/bin/sh
set -e
if command -v update-mime-database >/dev/null 2>&1; then
  update-mime-database /usr/share/mime >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
fi
exit 0
POSTINST_EOF
chmod 755 "$PKG_DIR/DEBIAN/postinst"

cat > "$PKG_DIR/DEBIAN/postrm" <<'POSTRM_EOF'
#!/bin/sh
set -e
if command -v update-mime-database >/dev/null 2>&1; then
  update-mime-database /usr/share/mime >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
fi
exit 0
POSTRM_EOF
chmod 755 "$PKG_DIR/DEBIAN/postrm"

# README copied into the docs dir — Debian policy expects at least a
# changelog, but a short README keeps the lintian warning small.
cat > "$DOC_DIR/README.Debian" <<DOC_EOF
$PRODUCT_NAME $VERSION
---------------
Installed by ${PRODUCT_BIN}_${VERSION}_${ARCH}.deb.
Report issues at $PRODUCT_SUPPORT_URL.
DOC_EOF

OUTPUT="${PRODUCT_BIN}_${VERSION}_${ARCH}.deb"
rm -f "$OUTPUT"

# --root-owner-group emits root:root for every file, which lintian requires.
dpkg-deb --root-owner-group --build "$PKG_DIR" "$OUTPUT"

echo "Built $OUTPUT"
