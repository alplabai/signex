#!/usr/bin/env bash
#
# Collects the facts the IO census counts helper calls from: runs the
# io_call_sites lint (tools/dylint/signex_arch, config dylint.toml) over the
# tree and writes one JSON object per line to <file>:
#   {"fact":"meta","os":..,"tree":..,"runs":[..]}  what was linted, and on which tree
#   {"fact":"name","name":..}                      each name the lint reported calls of
#   {"fact":"crate-key","crate":..,"key":..}       per crates/ folder and `@global`
#                                                  (check_io_census.sh --crate-keys)
#   {"fact":"call",..} / {"fact":"impl",..}        the io_call_sites facts
#   {"fact":"adt"|"field"|"module",..}             the type_uses facts
#                                                  (scripts/check_uifree_state.sh)
# The names are the census's IO functions (`check_io_census.sh --io-names`).
# Each OS compiles its own cfg(target_os) code: the scheduled CI run collects
# every OS and merges the files (cat). How the census reads them:
# docs/architecture/io-census.md, "The type-resolved callers".
#
# Usage: scripts/io-census/collect_facts.sh -o <file> [--cell-worker] [--reuse <facts>]
#   --cell-worker  also lint crates/signex-cell-worker (a workspace of its own;
#                  pyo3 needs PYO3_PYTHON pointing at a CPython 3.12).
#   --reuse <facts>  a complete facts file of an earlier tree on this OS (CI:
#                  trunk's): relint only the crates whose key moved and the
#                  crates that depend on them (cargo metadata), keep the rest.
#                  Any doubt (another OS, a missing run, @global moved, no
#                  keys) means a full run; never a match by name.
# IO_CENSUS_ROOT=<dir> lints another tree.
# IO_CENSUS_SHELL_OWN=<file> adds the names under another tree's shell-own
# list to this tree's: for --no-growth, the base's facts need the head's list
# and the head's facts the base's (#3999).
# Needs cargo-dylint and dylint-link (`cargo install cargo-dylint dylint-link`).
set -euo pipefail

die() { echo "collect_facts: $*" >&2; exit 2; }

out=""
reuse=""
cell_worker=0
while (( $# )); do
  case "$1" in
    -o) [[ -n "${2:-}" ]] || die "-o needs a file."; out="$2"; shift ;;
    --reuse) [[ -n "${2:-}" ]] || die "--reuse needs a facts file."; reuse="$2"; shift ;;
    --cell-worker) cell_worker=1 ;;
    *) die "unknown argument $1." ;;
  esac
  shift
done
[[ -n "$out" ]] || die "usage: collect_facts.sh -o <file> [--cell-worker] [--reuse <facts>]"
[[ "$out" == /* || "$out" =~ ^[A-Za-z]: ]] || out="$PWD/$out"
[[ -z "$reuse" || "$reuse" == /* || "$reuse" =~ ^[A-Za-z]: ]] || reuse="$PWD/$reuse"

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

# ---- the names: this tree's IO functions.
IO_CENSUS_ROOT="$ROOT" bash "$CENSUS" --io-names > "$tmp/names" || die "the census could not list the IO functions (output above)."
# Under another list, the tree's own list's names too: the --no-growth
# notice counts the base under both (#3999).
if [[ -n "${IO_CENSUS_SHELL_OWN:-}" ]]; then
  IO_CENSUS_ROOT="$ROOT" IO_CENSUS_SHELL_OWN="" bash "$CENSUS" --io-names >> "$tmp/names" || die "the census could not list the IO functions (output above)."
fi
sort -u "$tmp/names" -o "$tmp/names"
# The lint reads the catalogue path from dylint.toml, relative to the tree.
# Written only when it changed: cargo re-runs the lint on every crate when
# the file's time moves.
catalogue="$(tr -d '\r' < "$CONFIG" | awk -F'"' '/^[[:space:]]*catalogue[[:space:]]*=/ { print $2; exit }')"
[[ -n "$catalogue" ]] || die "$CONFIG sets no io_call_sites catalogue."
mkdir -p "$ROOT/$(dirname "$catalogue")"
cmp -s "$tmp/names" "$ROOT/$catalogue" 2>/dev/null || cp "$tmp/names" "$ROOT/$catalogue"
IO_CENSUS_ROOT="$ROOT" bash "$CENSUS" --crate-keys > "$tmp/keys" || die "the census could not key the crates (output above)."

runs='["workspace"]'
(( cell_worker )) && runs='["workspace","cell-worker"]'

# ---- what to lint: everything, or with --reuse the crates whose key moved
# and, through path dependencies, every crate that depends on one (a callee's
# place or IO-ness may have moved under it).
relint=""   # empty with full=1: everything
full=1
if [[ -n "$reuse" ]]; then
  why=""
  if [[ ! -f "$reuse" ]]; then why="$reuse is not a file"
  elif ! jq -e --arg os "$os" --argjson runs "$runs" 'select(.fact == "meta" and .os == $os and ((.runs // []) | contains($runs)))' "$reuse" >/dev/null 2>&1; then
    why="$reuse holds no complete $os run"
  else
    jq -r 'select(.fact == "crate-key") | [.crate, .key] | @tsv' "$reuse" > "$tmp/old-keys"
    jq -r 'select(.fact == "name") | .name' "$reuse" | sort -u > "$tmp/old-names"
    added="$(comm -13 "$tmp/old-names" "$tmp/names" | head -5 | tr '\n' ' ')"
    if ! cmp -s <(grep '^@global' "$tmp/keys") <(grep '^@global' "$tmp/old-keys"); then
      why="the lint, its config, the manifests, vendor/, the toolchain or the census rules changed (@global)"
    elif [[ -n "$added" ]]; then
      # The earlier facts were filtered by the names of their time: a call of
      # a name that became IO since is not in them. A dyn or generic call of a
      # trait method whose impl became IO is such a call, kept so the facts
      # stay complete; the census no longer counts it at the caller (a port
      # call, #3484, decided 2026-12-05).
      why="the IO function names grew (${added% })"
    fi
  fi
  if [[ -n "$why" ]]; then
    echo "collect_facts: full run: $why." >&2
  else
    full=0
    changed="$(awk -F'\t' 'FNR == NR { old[$1] = $2; next } $1 != "@global" && old[$1] != $2 { print $1 }' "$tmp/old-keys" "$tmp/keys")"
    # Path-dependency edges `<dependent folder>\t<dependency folder>`, from the
    # root workspace and the cell worker's.
    edges() {
      (cd "$ROOT" && cargo metadata --format-version 1 --no-deps "$@") \
        | jq -r '
          .packages[] | (.manifest_path | sub("\\\\"; "/"; "g") | capture("/crates/(?<d>[^/]+)/Cargo\\.toml$").d) as $from
          | .dependencies[] | select(.path != null) | (.path | sub("\\\\"; "/"; "g") | capture("/crates/(?<d>[^/]+)$").d // empty) as $to
          | [$from, $to] | @tsv'
    }
    { edges; if [[ -f "$ROOT/crates/signex-cell-worker/Cargo.toml" ]]; then edges --manifest-path crates/signex-cell-worker/Cargo.toml; fi; } > "$tmp/edges" \
      || die "cargo metadata failed; cannot find the dependents of the changed crates."
    relint="$(awk -F'\t' '
      FNR == NR { if (NF == 2) dependents[$2] = dependents[$2] " " $1; next }
      NF { want[$1] = 1; queue[++q] = $1 }
      END {
        for (i = 1; i <= q; i++) { n = split(dependents[queue[i]], d, " "); for (j = 1; j <= n; j++) if (!(d[j] in want)) { want[d[j]] = 1; queue[++q] = d[j] } }
        for (c in want) print c
      }' "$tmp/edges" <(printf '%s\n' "$changed") | sort)"
    echo "collect_facts: reusing $reuse; relinting $(grep -c . <<<"$relint" || true) crate(s): $(tr '\n' ' ' <<<"$relint")" >&2
  fi
fi

# ---- the lint. No lint is capped: the nightly is on the workspace's release
# line (1.100), so it warns where the pinned stable warns, and the tree is
# warning-clean under it (vendor/iced_aw denies warnings).
# The run's root as rustc sees folders (physical; `D:/..` on Windows): the
# lint names every file relative to it and reads the catalogue under it,
# also when it lints a nested workspace (the cell worker).
root_native="$(cd "$ROOT" && { pwd -W 2>/dev/null || pwd -P; })"
config="$(tr -d '\r' < "$CONFIG")
[signex_arch.run]
root = \"$root_native\""
# lint <dylint args..> -- <cargo check args..>
lint() {
  local dylint_args=() a
  while (( $# )) && [[ "$1" != -- ]]; do dylint_args+=("$1"); shift; done
  (( $# )) && shift
  (cd "$ROOT" && DYLINT_TOML="$config" \
    cargo dylint --path "$LINT" ${dylint_args[@]+"${dylint_args[@]}"} -- --all-features --message-format=json "$@") \
    | jq -c 'select(.reason == "compiler-message" and (.message.code.code == "io_call_sites" or .message.code.code == "type_uses")) | .message.message | fromjson' \
    || die "the lint run failed (${dylint_args[*]-} $*)."
}
: > "$tmp/facts"
if (( full )); then
  lint --workspace >> "$tmp/facts"
  (( cell_worker )) && lint --manifest-path crates/signex-cell-worker/Cargo.toml >> "$tmp/facts"
else
  # Package names of the relinted root-workspace folders.
  pkgs=()
  while IFS=$'\t' read -r folder name; do
    grep -qxF -- "$folder" <<<"$relint" && pkgs+=(-p "$name")
  done < <(cd "$ROOT" && cargo metadata --format-version 1 --no-deps \
    | jq -r '.packages[] | [(.manifest_path | sub("\\\\"; "/"; "g") | capture("/crates/(?<d>[^/]+)/Cargo\\.toml$").d // ""), .name] | @tsv')
  (( ${#pkgs[@]} )) && lint -- "${pkgs[@]}" >> "$tmp/facts"
  if (( cell_worker )) && grep -qxF signex-cell-worker <<<"$relint"; then
    lint --manifest-path crates/signex-cell-worker/Cargo.toml >> "$tmp/facts"
  fi
  # The facts of a crate come from this run when it was relinted, else from
  # the reused file, and only for a crate this tree still has (a deleted or
  # renamed crate's old facts go). A fact belongs to the folder of its site,
  # or of its impl.
  folder_of='(.file // .impl_file // "") | (capture("^crates/(?<d>[^/]+)/").d // "")'
  cut -f1 "$tmp/keys" | grep -vx '@global' > "$tmp/folders" || true
  jq -c --rawfile r <(printf '%s\n' "$relint") "select(($folder_of) as \$d | (\$r | split(\"\\n\") | index(\$d)) != null)" "$tmp/facts" > "$tmp/new"
  jq -c --rawfile r <(printf '%s\n' "$relint") --rawfile now "$tmp/folders" \
    "select(.fact == \"call\" or .fact == \"impl\" or .fact == \"adt\" or .fact == \"field\" or .fact == \"module\") | select(($folder_of) as \$d | \$d != \"\" and (\$r | split(\"\\n\") | index(\$d)) == null and (\$now | split(\"\\n\") | index(\$d)) != null)" "$reuse" >> "$tmp/new"
  mv "$tmp/new" "$tmp/facts"
fi

# Keys as the lint saw the tree (cargo may have written a lockfile).
IO_CENSUS_ROOT="$ROOT" bash "$CENSUS" --crate-keys > "$tmp/keys" || die "the census could not key the crates (output above)."
tree="$(IO_CENSUS_ROOT="$ROOT" bash "$CENSUS" --tree-key)"
{
  jq -cn --arg os "$os" --arg tree "$tree" --argjson runs "$runs" '{fact: "meta", os: $os, tree: $tree, runs: $runs}'
  jq -cR 'select(. != "") | {fact: "name", name: .}' "$tmp/names"
  jq -cR 'select(. != "") | split("\t") | {fact: "crate-key", crate: .[0], key: .[1]}' "$tmp/keys"
  sort -u "$tmp/facts"
} > "$out"
echo "collect_facts: $(grep -c '"fact":"call"' "$out" || true) call facts ($os, ${runs//\"/}$( (( full )) || echo ", incremental")) in $out."
