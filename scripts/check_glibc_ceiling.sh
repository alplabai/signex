#!/usr/bin/env bash
# Fail when a Linux binary Signex ships needs a newer glibc than the oldest
# distribution Signex supports (#1688): the app binary, and every binary of
# the Notebook's Python runtime (#3718).
#
# Usage: check_glibc_ceiling.sh <binary or folder>...
#   A binary must import at least one versioned glibc symbol. A folder is
#   walked: every ELF file in it is checked, a file that imports no versioned
#   glibc symbol (or has no dynamic section) passes, and a folder without any
#   ELF file fails.
#
# The ceiling is scripts/glibc-ceiling.txt; GLIBC_CEILING overrides it.
set -euo pipefail

ceiling_file="$(cd "$(dirname "$0")" && pwd)/glibc-ceiling.txt"
if [[ -n "${GLIBC_CEILING:-}" ]]; then
  CEILING="$GLIBC_CEILING"
else
  CEILING="$({ grep -v '^#' "$ceiling_file" 2>/dev/null || true; } | { grep -v '^[[:space:]]*$' || true; })"
fi
if [[ ! "$CEILING" =~ ^[0-9]+\.[0-9]+$ ]]; then
  echo "::error::no glibc ceiling: $ceiling_file must hold one version line, as 2.35"
  exit 1
fi
if [[ $# -eq 0 ]]; then
  echo "usage: check_glibc_ceiling.sh <binary or folder>..." >&2
  exit 2
fi

# GLIBCXX_/CXXABI_ are not checked: the 22.04 libstdc++ is older than any
# supported distribution's. The newest versioned glibc symbol a file imports,
# empty when it imports none. An ELF file with no dynamic section (a .o, a
# static binary) makes objdump -T fail; it imports nothing, so it is empty too.
newest_of() {
  { objdump -T "$1" 2>/dev/null || true; } | { grep -o 'GLIBC_[0-9][0-9.]*' || true; } | sed 's/GLIBC_//' | sort -Vu | tail -n 1
}

is_elf() {
  [[ "$(head -c 4 "$1" | od -An -tx1 | tr -d ' \n')" == 7f454c46 ]]
}

# over_ceiling <version>: true when it is newer than the ceiling.
over_ceiling() {
  [[ "$(printf '%s\n%s\n' "$1" "$CEILING" | sort -V | tail -n 1)" != "$CEILING" ]]
}

over=0
for path in "$@"; do
  if [[ -d "$path" ]]; then
    found=0
    highest=""
    while IFS= read -r -d '' file; do
      is_elf "$file" || continue
      found=$((found + 1))
      newest="$(newest_of "$file")"
      [[ -n "$newest" ]] || continue
      if over_ceiling "$newest"; then
        echo "::error::${file#"$path"/} in $path needs GLIBC_$newest; the ceiling is GLIBC_$CEILING"
        over=$((over + 1))
      fi
      highest="$(printf '%s\n%s\n' "$newest" "$highest" | sort -V | tail -n 1)"
    done < <(find "$path" -type f -print0 | sort -z)
    if [[ $found -eq 0 ]]; then
      echo "::error::no ELF file in $path"
      exit 1
    fi
    echo "glibc ceiling: $found ELF files in $path, the newest need GLIBC_${highest:-none} (ceiling GLIBC_$CEILING)"
  elif [[ -f "$path" ]]; then
    newest="$(newest_of "$path")"
    if [[ -z "$newest" ]]; then
      echo "::error::no GLIBC symbol versions found in $path"
      exit 1
    fi
    if over_ceiling "$newest"; then
      echo "::error::$path needs GLIBC_$newest; the ceiling is GLIBC_$CEILING"
      over=$((over + 1))
    else
      echo "glibc ceiling OK: $path needs GLIBC_$newest (ceiling GLIBC_$CEILING)"
    fi
  else
    echo "::error::$path is neither a file nor a folder"
    exit 1
  fi
done

if [[ $over -ne 0 ]]; then
  echo "::error::$over file(s) need a newer glibc than GLIBC_$CEILING"
  exit 1
fi
