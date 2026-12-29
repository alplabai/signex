# The product a package is built for, read from the environment by the Linux
# and macOS scripts (source this file). With nothing set they build Signex as
# always. A binary of your own on signex-app sets these to install beside
# Signex (docs/BUILDING_ON_SIGNEX_APP.md, "Packages"):
#
#   PRODUCT_NAME         name people see                   (Signex)
#   PRODUCT_BIN          binary, package and file name     (signex)
#   PRODUCT_ID           macOS bundle identifier           (com.alpcaner.signex)
#   PRODUCT_URL          home page
#   PRODUCT_SUPPORT_URL  where to report a problem
#   PRODUCT_ICON_DIR     folder with <bin>-128.png, <bin>-256.png,
#                        <bin>-512.png and <bin>.icns      (Signex's own icons)
#   PRODUCT_LICENSE_DIR  folder of more licence files to ship (none)
#   TEXTCONV_PATH        compiled signex-textconv, put beside the binary (none)
# shellcheck shell=bash

PRODUCT_NAME="${PRODUCT_NAME:-Signex}"
PRODUCT_BIN="${PRODUCT_BIN:-signex}"
PRODUCT_ID="${PRODUCT_ID:-com.alpcaner.signex}"
PRODUCT_URL="${PRODUCT_URL:-https://github.com/alplabai/signex}"
PRODUCT_SUPPORT_URL="${PRODUCT_SUPPORT_URL:-https://github.com/alplabai/signex/issues}"
PRODUCT_ICON_DIR="${PRODUCT_ICON_DIR:-}"
PRODUCT_LICENSE_DIR="${PRODUCT_LICENSE_DIR:-}"
TEXTCONV_PATH="${TEXTCONV_PATH:-}"

# The values go into file names, a control file, a .desktop entry and a plist.
if [[ ! "$PRODUCT_NAME" =~ ^[A-Za-z0-9][A-Za-z0-9\ ]*$ ]]; then
    echo "PRODUCT_NAME takes letters, digits and spaces: '$PRODUCT_NAME'" >&2
    exit 1
fi
if [[ ! "$PRODUCT_BIN" =~ ^[a-z0-9][a-z0-9-]+$ ]]; then
    echo "PRODUCT_BIN takes lower-case letters, digits and '-': '$PRODUCT_BIN'" >&2
    exit 1
fi
if [[ ! "$PRODUCT_ID" =~ ^[A-Za-z0-9.-]+$ ]]; then
    echo "PRODUCT_ID takes letters, digits, '.' and '-': '$PRODUCT_ID'" >&2
    exit 1
fi
for url in "$PRODUCT_URL" "$PRODUCT_SUPPORT_URL"; do
    if [[ ! "$url" =~ ^https://[A-Za-z0-9./_-]+$ ]]; then
        echo "not a plain https address: '$url'" >&2
        exit 1
    fi
done
# Two products with one binary name or one identifier replace each other.
if [[ "$PRODUCT_BIN" == signex && "$PRODUCT_ID" != com.alpcaner.signex ]] ||
    [[ "$PRODUCT_BIN" != signex && "$PRODUCT_ID" == com.alpcaner.signex ]]; then
    echo "set PRODUCT_BIN and PRODUCT_ID together: '$PRODUCT_BIN', '$PRODUCT_ID'" >&2
    exit 1
fi

# The more licence files, into the folder the notices are in.
copy_product_licenses() {
    if [[ -n "$PRODUCT_LICENSE_DIR" ]]; then
        mkdir -p "$1/$PRODUCT_BIN"
        cp -R "$PRODUCT_LICENSE_DIR/." "$1/$PRODUCT_BIN/"
    fi
}

# The footprint diff program git runs, into the binary's folder: the app looks
# for it there and names its path in a library's git settings. Not for an
# AppImage, whose folder exists only while it runs.
copy_textconv() {
    if [[ -n "$TEXTCONV_PATH" ]]; then
        cp "$TEXTCONV_PATH" "$1/signex-textconv"
        chmod 755 "$1/signex-textconv"
    fi
}

# The product's PNG icon of one size; Signex's own without PRODUCT_ICON_DIR.
product_png() {
    if [[ -n "$PRODUCT_ICON_DIR" ]]; then
        echo "$PRODUCT_ICON_DIR/$PRODUCT_BIN-$1.png"
    else
        echo "$SCRIPT_DIR/signex-$1.png"
    fi
}
