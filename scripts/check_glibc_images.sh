#!/usr/bin/env bash
# The runner images that build what Signex ships for Linux must have a glibc
# no newer than the ceiling (scripts/glibc-ceiling.txt, #1688, #3718): a binary
# needs the glibc it was linked against or newer. Checked:
#   - every `os: ubuntu-…` leg of .github/workflows/release.yml (the app);
#   - the `runs-on` of the `cell-escapes` job of .github/workflows/ci.yml,
#     which builds the Notebook's Python runtime and checks it file by file.
# `ubuntu-latest` and any image the table below does not know fail: the image
# moves under the build, so it is named.
#
# Usage: scripts/check_glibc_images.sh
# GLIBC_IMAGES_ROOT: the tree to check (the repo by default).
set -euo pipefail

ROOT="${GLIBC_IMAGES_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
ceiling_file="$ROOT/scripts/glibc-ceiling.txt"
CEILING="$({ grep -v '^#' "$ceiling_file" 2>/dev/null || true; } | { grep -v '^[[:space:]]*$' || true; })"
if [[ ! "$CEILING" =~ ^[0-9]+\.[0-9]+$ ]]; then
  echo "::error::no glibc ceiling: $ceiling_file must hold one version line, as 2.35"
  exit 1
fi

# The glibc of each GitHub-hosted Ubuntu image.
glibc_of() {
  case "$1" in
    ubuntu-22.04 | ubuntu-22.04-arm) echo 2.35 ;;
    ubuntu-24.04 | ubuntu-24.04-arm) echo 2.39 ;;
    *) echo "" ;;
  esac
}

failures=0
# check <where> <image>
check() {
  local where="$1" image="$2" glibc
  glibc="$(glibc_of "$image")"
  if [[ -z "$glibc" ]]; then
    echo "::error::$where runs on $image, whose glibc this check does not know; name an image from scripts/check_glibc_images.sh"
    failures=$((failures + 1))
  elif [[ "$(printf '%s\n%s\n' "$glibc" "$CEILING" | sort -V | tail -n 1)" != "$CEILING" ]]; then
    echo "::error::$where runs on $image (glibc $glibc), newer than the ceiling $CEILING"
    failures=$((failures + 1))
  else
    echo "ok: $where runs on $image (glibc $glibc, ceiling $CEILING)"
  fi
}

release="$ROOT/.github/workflows/release.yml"
legs="$(sed -n 's/^[[:space:]]*os:[[:space:]]*\(ubuntu-[^[:space:]#]*\).*$/\1/p' "$release")"
if [[ -z "$legs" ]]; then
  echo "::error::no Linux leg (os: ubuntu-…) found in $release"
  failures=$((failures + 1))
fi
while IFS= read -r image; do
  [[ -n "$image" ]] && check "release.yml Linux leg" "$image"
done <<< "$legs"

ci="$ROOT/.github/workflows/ci.yml"
runtime_image="$(awk '
  /^  cell-escapes:[[:space:]]*$/ { in_job = 1; next }
  in_job && /^  [^[:space:]#]/ { exit }
  in_job && /^    runs-on:/ { sub(/^    runs-on:[[:space:]]*/, ""); sub(/[[:space:]]*(#.*)?$/, ""); print; exit }
' "$ci")"
if [[ -z "$runtime_image" ]]; then
  echo "::error::no runs-on for the cell-escapes job in $ci"
  failures=$((failures + 1))
else
  check "ci.yml cell-escapes (the Python runtime)" "$runtime_image"
fi

if [[ $failures -ne 0 ]]; then
  exit 1
fi
