#!/usr/bin/env bash
#
# Controls for installer/product.sh: a package built under another name
# installs beside Signex, and a half-named one is refused. Builds two .deb
# packages from a stand-in binary; needs dpkg-deb.
#
# Usage: scripts/test_installer_product.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
cd "$TMP"

failures=0
check() { # check <name> <command...>
  if "${@:2}"; then
    echo "ok    $1"
  else
    echo "FAIL  $1"
    failures=$((failures + 1))
  fi
}
refused() { ! "$@" >/dev/null 2>&1; }

printf '#!/bin/sh\n' >stand-in
build() { bash "$ROOT/installer/linux/build-deb.sh" stand-in 1.2.3 amd64; }
other() { env PRODUCT_NAME="My Board Tool" PRODUCT_BIN=my-board PRODUCT_ID=com.example.my-board "$@"; }
export -f build
export ROOT

TEXTCONV_PATH=stand-in build >/dev/null
TEXTCONV_PATH=stand-in other bash -c build >/dev/null
dpkg-deb -x signex_1.2.3_amd64.deb signex
dpkg-deb -x my-board_1.2.3_amd64.deb my-board

files() { (cd "$1" && find . ! -type d | LC_ALL=C sort); }
no_shared_file() { [[ -z "$(LC_ALL=C comm -12 <(files signex) <(files my-board))" ]]; }

check "Signex keeps its own paths" test -f signex/usr/bin/signex
check "no file is in both packages" no_shared_file
check "the package has the product's name" \
  test "$(dpkg-deb -f my-board_1.2.3_amd64.deb Package)" = my-board
check "the command leads to the binary" \
  test "$(readlink my-board/usr/bin/my-board)" = /opt/my-board/bin/my-board
check "the binary is there" test -x my-board/opt/my-board/bin/my-board
check "Signex ships the footprint diff program" test -x signex/usr/bin/signex-textconv
check "the footprint diff program is beside the product's binary" \
  test -x my-board/opt/my-board/bin/signex-textconv
check "the menu shows the product's name" \
  grep -qx 'Name=My Board Tool' my-board/usr/share/applications/my-board.desktop

check "a binary name without an identifier is refused" \
  refused env PRODUCT_BIN=my-board bash -c build
check "an identifier without a binary name is refused" \
  refused env PRODUCT_ID=com.example.my-board bash -c build
check "a name that would break the files is refused" \
  refused other env PRODUCT_NAME=$'a\nExec=b' bash -c build

plist_has_no_placeholder() {
  # What build-dmg.sh fills in, so a placeholder nobody fills shows here.
  ! grep -oE '__[A-Z_]+__' "$ROOT/installer/macos/Info.plist" | sort -u |
    while read -r name; do
      grep -q -- "$name" "$ROOT/installer/macos/build-dmg.sh" || echo "$name"
    done | grep .
}
check "build-dmg.sh fills every placeholder of Info.plist" plist_has_no_placeholder

if [[ $failures -gt 0 ]]; then
  echo "$failures failed" >&2
  exit 1
fi
