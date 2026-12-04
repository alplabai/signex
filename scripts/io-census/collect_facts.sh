#!/usr/bin/env bash
#
# Collects the facts the IO census counts helper calls from: runs the
# io_call_sites lint (tools/dylint/signex_arch, config dylint.toml) over the
# tree and writes one JSON object per line to <file>:
#   {"fact":"meta","os":..,"tree":..,"runs":[..]}  what was linted, and on which tree
#   {"fact":"name","name":..}                      each name the lint reported calls of
#   {"fact":"call",..} / {"fact":"impl",..}        the lint's facts
# The names are the census's IO functions (`check_io_census.sh --io-names`),
# with --names-from <ref> also <ref>'s, so one run of the lint serves both
# trees of a --no-growth check. Each OS compiles its own cfg(target_os) code:
# CI runs this on every OS and merges the files (cat). How the census reads
# them: docs/architecture/io-census.md, "The type-resolved callers".
#
# Usage: scripts/io-census/collect_facts.sh -o <file> [--names-from <ref>] [--cell-worker]
#   --cell-worker  also lint crates/signex-cell-worker (a workspace of its own;
#                  pyo3 needs PYO3_PYTHON pointing at a CPython 3.12).
# IO_CENSUS_ROOT=<dir> lints another tree (CI: the base checkout).
# Needs cargo-dylint and dylint-link (`cargo install cargo-dylint dylint-link`).
set -euo pipefail

die() { echo "collect_facts: $*" >&2; exit 2; }

out=""
names_from=""
cell_worker=0
while (( $# )); do
  case "$1" in
    -o) [[ -n "${2:-}" ]] || die "-o needs a file."; out="$2"; shift ;;
    --names-from) [[ -n "${2:-}" ]] || die "--names-from needs a git ref."; names_from="$2"; shift ;;
    --cell-worker) cell_worker=1 ;;
    *) die "unknown argument $1." ;;
  esac
  shift
done
[[ -n "$out" ]] || die "usage: collect_facts.sh -o <file> [--names-from <ref>] [--cell-worker]"
[[ "$out" == /* || "$out" =~ ^[A-Za-z]: ]] || out="$PWD/$out"

HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../.." && pwd)"
ROOT="$(cd "${IO_CENSUS_ROOT:-$REPO}" && pwd)"
CENSUS="$REPO/scripts/check_io_census.sh"
LINT="$REPO/tools/dylint/signex_arch"
CONFIG="$REPO/dylint.toml"
for tool in cargo-dylint jq git; do
  command -v "$tool" >/dev/null 2>&1 || die "$tool is not installed."
done
[[ -f "$CONFIG" ]] || die "no $CONFIG."

case "$(uname -s)" in
  Linux) os=linux ;;
  Darwin) os=macos ;;
  MINGW* | MSYS* | CYGWIN*) os=windows ;;
  *) die "unknown OS $(uname -s)." ;;
esac

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

# ---- the names: this tree's IO functions, and <ref>'s.
IO_CENSUS_ROOT="$ROOT" bash "$CENSUS" --io-names > "$tmp/names" || die "the census could not list the IO functions (output above)."
if [[ -n "$names_from" ]]; then
  mkdir "$tmp/ref"
  paths=(crates scripts)
  git -C "$ROOT" cat-file -e "$names_from:dylint.toml" 2>/dev/null && paths+=(dylint.toml)
  git -C "$ROOT" archive "$names_from" -- "${paths[@]}" | tar -x -C "$tmp/ref" || die "could not unpack $names_from."
  IO_CENSUS_ROOT="$tmp/ref" bash "$CENSUS" --io-names >> "$tmp/names" || die "the census could not list $names_from's IO functions (output above)."
fi
sort -u "$tmp/names" -o "$tmp/names"
# The lint reads the catalogue path from dylint.toml, relative to the tree.
# Written only when it changed: cargo re-runs the lint on every crate when
# the file's time moves.
catalogue="$(tr -d '\r' < "$CONFIG" | awk -F'"' '/^[[:space:]]*catalogue[[:space:]]*=/ { print $2; exit }')"
[[ -n "$catalogue" ]] || die "$CONFIG sets no io_call_sites catalogue."
mkdir -p "$ROOT/$(dirname "$catalogue")"
cmp -s "$tmp/names" "$ROOT/$catalogue" 2>/dev/null || cp "$tmp/names" "$ROOT/$catalogue"

# ---- the lint. --cap-lints=warn: the nightly may warn where the workspace's
# pinned stable does not, and vendor/iced_aw denies warnings. RUSTFLAGS, not
# DYLINT_RUSTFLAGS: only RUSTFLAGS reaches the path dependency iced_aw;
# dylint clears it for the lint library's own build.
# The run's root as rustc sees folders (physical; `D:/..` on Windows): the
# lint names every file relative to it and reads the catalogue under it,
# also when it lints a nested workspace (the cell worker).
root_native="$(cd "$ROOT" && { pwd -W 2>/dev/null || pwd -P; })"
config="$(tr -d '\r' < "$CONFIG")
[signex_arch.run]
root = \"$root_native\""
lint() {
  (cd "$ROOT" && DYLINT_TOML="$config" RUSTFLAGS="--cap-lints=warn" \
    cargo dylint --path "$LINT" "$@" -- --all-features --message-format=json) \
    | jq -c 'select(.reason == "compiler-message" and .message.code.code == "io_call_sites") | .message.message | fromjson' \
    || die "the lint run failed ($*)."
}
runs='["workspace"]'
lint --workspace > "$tmp/facts"
if (( cell_worker )); then
  lint --manifest-path crates/signex-cell-worker/Cargo.toml >> "$tmp/facts"
  runs='["workspace","cell-worker"]'
fi

tree="$(IO_CENSUS_ROOT="$ROOT" bash "$CENSUS" --tree-key)"
{
  jq -cn --arg os "$os" --arg tree "$tree" --argjson runs "$runs" '{fact: "meta", os: $os, tree: $tree, runs: $runs}'
  jq -cR 'select(. != "") | {fact: "name", name: .}' "$tmp/names"
  sort -u "$tmp/facts"
} > "$out"
echo "collect_facts: $(grep -c '"fact":"call"' "$out" || true) call facts ($os, ${runs//\"/}) in $out."
