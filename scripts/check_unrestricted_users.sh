#!/usr/bin/env bash
#
# Unrestricted guard (ADR-0008 D4, D6; #3720). `unrestricted()` hands the
# desktop, the CLI and the test boot the full ceiling with the default id, so
# only the configurator files listed in scripts/unrestricted-users.txt may
# name it; the default id (`ActorId::default_local`) enters only through it,
# so only signex-io's definition and the file that defines `unrestricted()`
# may name that. Production code under crates/ only.
#
# Left out: test files (`tests.rs`, `tests_*.rs`, `*_tests.rs`, anything under
# a `tests/` or `*_tests/` folder) and the admission vocabulary's own folder
# for `unrestricted` (its definition and re-export).
#
# Blind spots: a line-based read of whole words, so a renamed import
# (`use ..::unrestricted as u`) is caught at the import but not at its calls;
# `//` inside a string ends the code early; a `#[cfg(test)]` block in a
# production file counts as production (it fails safe).
#
# Usage: scripts/check_unrestricted_users.sh   (UNRESTRICTED_ROOT overrides
# the tree, for scripts/test_check_unrestricted_users.sh)
set -euo pipefail

ROOT="${UNRESTRICTED_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
LIST="scripts/unrestricted-users.txt"
VOCABULARY="crates/signex-commands/src/admission/"
CEILING="crates/signex-commands/src/admission/ceiling.rs"
ACTOR="crates/signex-io/src/scope.rs"

cd "$ROOT"
if [[ ! -d crates || ! -f "$LIST" ]]; then
  echo "Unrestricted guard: FAIL — no crates/ or $LIST under $ROOT."
  exit 2
fi

# hits <word>: `path:line:code` of each production line naming <word>.
hits() {
  local word="$1" found status=0
  found="$(grep -rnE --include='*.rs' "(^|[^A-Za-z0-9_])$word([^A-Za-z0-9_]|$)" crates)" || status=$?
  if (( status > 1 )); then
    echo "Unrestricted guard: FAIL — grep could not scan crates/." >&2
    return 2
  fi
  printf '%s\n' "$found" | awk -F: -v word="$word" '
    NF < 3 { next }
    $1 ~ /(^|\/|_)tests(\/|\.rs$)/ || $1 ~ /\/tests_[a-z0-9_]+\.rs$/ { next }
    {
      code = $0
      sub(/^[^:]*:[0-9]+:/, "", code)
      sub(/\/\/.*/, "", code)
      if (code ~ ("(^|[^A-Za-z0-9_])" word "([^A-Za-z0-9_]|$)")) print
    }'
}

unrestricted="$(hits unrestricted)" || exit 2
default_id="$(hits default_local)" || exit 2

outside="$(printf '%s\n' "$unrestricted" | awk -F: -v vocab="$VOCABULARY" -v list="$LIST" '
  BEGIN {
    while ((getline entry < list) > 0) {
      sub(/#.*/, "", entry)
      gsub(/[[:space:]]+/, "", entry)
      if (entry != "") ok[entry] = 1
    }
  }
  NF < 3 { next }
  index($1, vocab) == 1 || ($1 in ok) { next }
  { print }')"
stray="$(printf '%s\n' "$default_id" | awk -F: -v ceiling="$CEILING" -v actor="$ACTOR" '
  NF < 3 { next }
  $1 == ceiling || $1 == actor { next }
  { print }')"

if [[ -n "$outside" || -n "$stray" ]]; then
  echo "Unrestricted guard: FAIL (ADR-0008 D4, D6):"
  if [[ -n "$outside" ]]; then
    echo "  unrestricted() named outside the files in $LIST:"
    printf '%s\n' "$outside" | awk '{ print "    " $0 }'
  fi
  if [[ -n "$stray" ]]; then
    echo "  the default id named outside $ACTOR and $CEILING:"
    printf '%s\n' "$stray" | awk '{ print "    " $0 }'
  fi
  echo "  Only a configurator passes unrestricted(); the default id comes from it."
  exit 1
fi
echo "Unrestricted guard: OK — unrestricted() only in the listed configurators, the default id only through it."
