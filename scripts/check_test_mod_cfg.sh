#!/usr/bin/env bash
#
# Test-module guard (#2708). The path guards (check_sheet_change_seam.sh,
# check_document_load_seam.sh, check_core_outside_writes.sh and the others)
# leave test files out by name: `tests.rs`, `tests_*.rs`, `*_tests.rs`, and
# anything under a `tests/` or `*_tests/` folder; check_engine_ids.sh also
# skips `test_support.rs` and check_command_entry.sh `test_adapter/` (#3853).
# This guard makes that safe: under crates/*/src/, such a file is compiled
# only under test. A new name a path guard skips is added here too.
#
#   mods  A `mod` named `tests`, `tests_<x>`, `<x>_tests`, `test_support` or
#         `test_adapter`, or with a `#[path]` to such a file or folder, has a
#         test cfg in the attributes above it, or sits in a mod, fn or impl
#         that has one. Inline mods count too: their `mod x;` lines load
#         files under their folder. A test cfg is `cfg(test)`,
#         `cfg(all(.., test, ..))` with `test` a bare operand of that outer
#         `all` (the others may nest, e.g. `all(test, not(windows))`), or
#         `cfg(any(test, feature = "__internal_tests"))` (DECISIONS,
#         2026-12-01). The `mod` lines inside a `tests`-named file (TEST_FILE)
#         are not read: that file is reached only through a `mod` checked
#         here. Those in `test_support.rs` and under `test_adapter/` are read.
#         The same holds for a `#[cfg_attr(.., path = ..)]` to such a file,
#         an `include!` of one (also through `concat!`), and a `mod <name>`
#         or `#[path]` written in a macro body or invocation (#3882).
#   bins  No binary target cargo finds by itself (`src/bin/<x>.rs`,
#         `src/bin/<x>/main.rs`) has a name a path guard skips (SKIPPED_FILE).
#
# The rule is scripts/test-mod-cfg.yml; ast-grep reads code nodes, so comments
# do not count.
#
# Blind spots: a test cfg as an inner attribute (`#![cfg(test)]` at the top of
# the file) is not read, so its `mod` line still needs the outer one; a
# `#[path]` or `include!` in a raw string or with `\` separators is not read;
# a module name or path a macro builds from its arguments (`mod $name;`), and
# a target whose path Cargo.toml sets (`[lib]`, `[[bin]]`) are not seen.
#
# Usage: scripts/check_test_mod_cfg.sh   (TEST_MOD_CFG_ROOT overrides the
# tree, for scripts/test_check_test_mod_cfg.sh)
set -euo pipefail

RULE="$(cd "$(dirname "$0")" && pwd)/test-mod-cfg.yml"
ROOT="${TEST_MOD_CFG_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
TEST_FILE='(^|/)tests(_[A-Za-z0-9_]+)?\.rs$|_tests\.rs$|(^|/|_)tests/'
SKIPPED_FILE="$TEST_FILE"'|(^|/)test_support\.rs$|(^|/)test_adapter/'

cd "$ROOT"
for tool in ast-grep jq; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "Test-module guard: FAIL — $tool is not installed."
    exit 2
  fi
done
shopt -s nullglob
srcs=(crates/*/src)
if (( ${#srcs[@]} == 0 )); then
  echo "Test-module guard: FAIL — no crates/*/src under $ROOT."
  exit 2
fi

if ! found="$(ast-grep scan --rule "$RULE" --json=compact "${srcs[@]}")"; then
  echo "Test-module guard: FAIL — ast-grep could not run $RULE."
  exit 2
fi
mods="$(jq -r --arg tf "$TEST_FILE" '.[] | select(.file | test($tf) | not)
  | "\(.file):\(.range.start.line + 1): \(.text | split("\n")[0])"' <<<"$found" | sort)"
bins="$(printf '%s\n' crates/*/src/bin/*.rs crates/*/src/bin/*/main.rs | grep -E "$SKIPPED_FILE" || true)"

fail=0
if [[ -n "$mods" ]]; then
  echo "Test-module guard: FAIL — a mod, cfg_attr path, include! or macro loads a test-named file without a test cfg:"
  printf '%s\n' "$mods" | awk '{ print "  " $0 }'
  echo "  Put #[cfg(test)] above it, or #[cfg(all(test, ..))] with test a bare operand of that all (e.g. #[cfg(all(test, not(windows)))]), or rename the file: the path guards skip test-named files (#2708)."
  fail=1
fi
if [[ -n "$bins" ]]; then
  echo "Test-module guard: FAIL — a binary target has a test name:"
  printf '%s\n' "$bins" | awk '{ print "  " $0 }'
  echo "  Rename it: the path guards skip test-named files (#2708)."
  fail=1
fi
if (( fail )); then
  exit 1
fi
echo "Test-module guard: OK — every mod that loads a test-named file is under a test cfg."
