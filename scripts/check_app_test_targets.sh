#!/usr/bin/env bash
#
# App test-target guard (#3969). crates/signex-app/Cargo.toml sets
# `autotests = false`: its end-to-end tests are a few explicit `[[test]]`
# binaries, and most files in crates/signex-app/tests/ are modules of one of
# the roots tests/app.rs, tests/screens.rs and tests/probes.rs. A new top-level
# tests/<x>.rs that is neither would never compile, and its tests would never
# run, with nothing failing. This guard fails on such a file.
#
# A top-level tests/<x>.rs is covered when it is
#   - the `path` of a `[[test]]` in the Cargo.toml, or tests/<name>.rs for a
#     `[[test]]` without a `path`, or
#   - declared at the top level of a root as `mod <x>;` (`pub` allowed), or
#     as any `mod` under a `#[path = "<x>.rs"]` attribute.
#
# Blind spots: a `mod` inside an inline module, a `#[path]` across lines, and
# `include!` are not read; files in folders under tests/ are not checked.
#
# Usage: scripts/check_app_test_targets.sh   (APP_TEST_TARGETS_ROOT overrides
# the tree)
set -euo pipefail

ROOT="${APP_TEST_TARGETS_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
CRATE="crates/signex-app"
ROOTS=(app.rs screens.rs probes.rs)

cd "$ROOT/$CRATE"
if [[ ! -f Cargo.toml || ! -d tests ]]; then
  echo "App test-target guard: FAIL — no $CRATE/Cargo.toml or tests/ under $ROOT."
  exit 2
fi

# File names (relative to tests/) of the [[test]] targets.
targets() {
  awk '
    function emit() {
      if (!in_test) return
      if (path != "") print path
      else if (name != "") print "tests/" name ".rs"
    }
    /^\[/ { emit(); in_test = ($0 ~ /^\[\[test\]\]/); name = ""; path = ""; next }
    in_test && /^[[:space:]]*name[[:space:]]*=/ {
      v = $0; sub(/^[^=]*=[[:space:]]*"/, "", v); sub(/".*$/, "", v); name = v
    }
    in_test && /^[[:space:]]*path[[:space:]]*=/ {
      v = $0; sub(/^[^=]*=[[:space:]]*"/, "", v); sub(/".*$/, "", v); path = v
    }
    END { emit() }
  ' Cargo.toml | sed -n 's|^\(\./\)\{0,1\}tests/||p'
}

# File names (relative to tests/) the roots declare as top-level modules.
modules() {
  local r
  for r in "${ROOTS[@]}"; do
    [[ -f "tests/$r" ]] || continue
    awk '
      /^#\[path[[:space:]]*=[[:space:]]*"[^"]*"[[:space:]]*\]/ {
        v = $0; sub(/^#\[path[[:space:]]*=[[:space:]]*"/, "", v); sub(/".*$/, "", v)
        pending = v; next
      }
      /^(pub(\([^)]*\))?[[:space:]]+)?mod[[:space:]]+[A-Za-z_][A-Za-z0-9_]*[[:space:]]*;/ {
        v = $0; sub(/^(pub(\([^)]*\))?[[:space:]]+)?mod[[:space:]]+/, "", v); sub(/[[:space:]]*;.*$/, "", v)
        if (pending != "") print pending; else print v ".rs"
        pending = ""; next
      }
      /^#\[/ { next }
      /^[[:space:]]*$/ { next }
      /^[[:space:]]*\/\// { next }
      { pending = "" }
    ' "tests/$r" | sed 's|^\./||'
  done
}

covered="$( { targets; modules; } | sort -u)"
missing=""
for f in tests/*.rs; do
  [[ -e "$f" ]] || continue
  base="${f#tests/}"
  grep -qxF "$base" <<<"$covered" || missing+="$CRATE/$f"$'\n'
done

if [[ -n "$missing" ]]; then
  echo "App test-target guard: FAIL — a top-level test file is neither a [[test]] nor a module of tests/{app,screens,probes}.rs, so it never compiles:"
  printf '%s' "$missing" | awk '{ print "  " $0 }'
  echo "  Add \`mod <name>;\` to one of those roots, or a [[test]] to $CRATE/Cargo.toml (autotests = false, #3969)."
  exit 1
fi
echo "App test-target guard: OK — every top-level $CRATE/tests/*.rs is a [[test]] or a module of a test root."
