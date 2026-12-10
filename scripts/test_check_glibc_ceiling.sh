#!/usr/bin/env bash
#
# Controls for scripts/check_glibc_ceiling.sh (#3718): a binary or a folder
# of binaries over the ceiling must fail it, one at or under it must pass,
# and the ceiling comes from scripts/glibc-ceiling.txt unless GLIBC_CEILING
# says otherwise.
#
# The binaries are this machine's own: /bin/sh as found here, its newest
# GLIBC symbol version read the way the gate reads it, and an object file
# binutils' ld makes. Linux only.
#
# Usage: scripts/test_check_glibc_ceiling.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

failures=0
BIN="$(readlink -f /bin/sh)"
NEWEST="$(objdump -T "$BIN" | grep -o 'GLIBC_[0-9][0-9.]*' | sed 's/GLIBC_//' | sort -Vu | tail -n 1)"
if [[ -z "$NEWEST" ]]; then
  echo "FAIL  setup — $BIN imports no versioned glibc symbol"
  exit 1
fi

# A tree holding a copy of the gate and its ceiling file, so the file the gate
# reads is the one this test wrote. new_tree <name> <ceiling file body>
new_tree() {
  local tree="$TMP/$1"
  mkdir -p "$tree/scripts"
  cp "$ROOT/scripts/check_glibc_ceiling.sh" "$tree/scripts/"
  printf '%s\n' "$2" > "$tree/scripts/glibc-ceiling.txt"
  echo "$tree"
}

# expect <name> <fail|pass> <tree> <ceiling env or "-"> [gate args]; with
# want=fail, an optional NEED text must appear in the gate's output.
expect() {
  local name="$1" want="$2" tree="$3" ceiling="$4" status=0 out
  shift 4
  if [[ "$ceiling" == - ]]; then
    out="$(env -u GLIBC_CEILING bash "$tree/scripts/check_glibc_ceiling.sh" "$@" 2>&1)" || status=$?
  else
    out="$(GLIBC_CEILING="$ceiling" bash "$tree/scripts/check_glibc_ceiling.sh" "$@" 2>&1)" || status=$?
  fi
  if [[ "$want" == fail && $status -eq 0 ]] || [[ "$want" == pass && $status -ne 0 ]] \
    || [[ -n "${NEED:-}" && "$out" != *"$NEED"* ]]; then
    echo "FAIL  $name — expected $want${NEED:+ naming \"$NEED\"}, gate exit $status"
    echo "$out" | sed 's/^/        /'
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# A folder with the binary under a sub-folder and a text file beside it.
folder="$TMP/runtime"
mkdir -p "$folder/bin" "$folder/lib"
cp "$BIN" "$folder/bin/worker"
printf 'not a binary\n' > "$folder/lib/notes.txt"
text_only="$TMP/text-only"
mkdir -p "$text_only"
printf 'not a binary\n' > "$text_only/a.txt"
# The same folder with an ELF file that has no dynamic section (a relocatable
# object, as a static binary or a .o is), walked before the binary.
with_object="$TMP/with-object"
cp -r "$folder" "$with_object"
mkdir -p "$with_object/a"
ld -r -b binary -o "$with_object/a/data.o" "$folder/lib/notes.txt"

at="$(new_tree at "# the ceiling
$NEWEST")"
below="$(new_tree below "# the ceiling
2.0")"

# --- must pass --------------------------------------------------------------

expect binary_at_the_file_ceiling pass "$at" - "$BIN"
expect folder_at_the_file_ceiling pass "$at" - "$folder"
expect env_raises_the_ceiling pass "$below" "$NEWEST" "$BIN"
expect two_paths_both_under pass "$at" - "$BIN" "$folder"
NEED="2 ELF files" expect folder_with_a_non_dynamic_elf pass "$at" - "$with_object"

# --- must fail --------------------------------------------------------------

NEED="GLIBC_$NEWEST" expect binary_over_the_file_ceiling fail "$below" - "$BIN"
NEED="bin/worker" expect folder_names_the_file_over fail "$below" - "$folder"
NEED="bin/worker" expect non_dynamic_elf_does_not_hide_the_file_over fail "$below" - "$with_object"
expect env_lowers_the_ceiling fail "$at" 2.0 "$BIN"
NEED="no ELF file" expect folder_without_binaries fail "$at" - "$text_only"
expect missing_path fail "$at" - "$TMP/nowhere"
expect no_path fail "$at" -
none="$(new_tree none "# only a comment")"
expect ceiling_file_without_a_version fail "$none" - "$BIN"

# --- the repo's own ceiling file -------------------------------------------

version="$(grep -v '^#' "$ROOT/scripts/glibc-ceiling.txt" | grep -v '^[[:space:]]*$' || true)"
if [[ "$version" =~ ^[0-9]+\.[0-9]+$ ]]; then
  echo "ok    repo_ceiling_file_holds_one_version ($version)"
else
  echo "FAIL  repo_ceiling_file_holds_one_version — found: ${version:-nothing}"
  failures=$((failures + 1))
fi

if [[ $failures -ne 0 ]]; then
  echo "$failures control(s) failed"
  exit 1
fi
echo "all controls pass"
