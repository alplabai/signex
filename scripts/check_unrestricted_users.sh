#!/usr/bin/env bash
#
# Unrestricted guard (ADR-0008 D4, D6; #3720). `unrestricted()` hands the
# desktop, the CLI and the test boot the full ceiling with the default id, and
# the default id enters only through it. So, in production code under crates/:
#
#   unrestricted   named only in a configurator file listed in
#                  scripts/unrestricted-users.txt, in its defining file
#                  (admission/ceiling.rs) and on the `pub use ceiling::{..}`
#                  line of admission/mod.rs;
#   default_local  named only in admission/ceiling.rs and on its own `fn`
#                  line in signex-io's scope.rs;
#   Default        no `impl Default for ActorId` anywhere, and no derived
#                  `Default` on `struct ActorId`, since either would mint the
#                  default id outside `unrestricted()`.
#
# Left out: test files (`tests.rs`, `tests_*.rs`, `*_tests.rs`, anything under
# a `tests/` or `*_tests/` folder).
#
# Blind spots: a line-based read of whole words, so a renamed import
# (`use ..::unrestricted as u`) is caught at the import but not at its calls;
# `//` inside a string ends the code early; an `impl Default` split over lines
# before `for ActorId`, or a derive list split over lines, is not seen; a
# `#[cfg(test)]` block in a production file counts as production (it fails
# safe). Inside the two defining files, which a review of them sees: a wrapper
# around `unrestricted()` in ceiling.rs, re-exported on the allowed
# `pub use ceiling::{..}` line, and a second constructor of the default case
# (`Actor::Default`) in scope.rs.
#
# Usage: scripts/check_unrestricted_users.sh   (UNRESTRICTED_ROOT overrides
# the tree, for scripts/test_check_unrestricted_users.sh)
set -euo pipefail

ROOT="${UNRESTRICTED_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
LIST="scripts/unrestricted-users.txt"
CEILING="crates/signex-commands/src/admission/ceiling.rs"
REEXPORT="crates/signex-commands/src/admission/mod.rs"
ACTOR="crates/signex-io/src/scope.rs"
TESTS='(^|/|_)tests(/|\.rs$)|/tests_[a-z0-9_]+\.rs$'

cd "$ROOT"
if [[ ! -d crates || ! -f "$LIST" ]]; then
  echo "Unrestricted guard: FAIL — no crates/ or $LIST under $ROOT."
  exit 2
fi

# hits <ERE>: `path:line:code` of each production line whose code, comments
# stripped, matches <ERE>.
hits() {
  local pattern="$1" found status=0
  found="$(grep -rnE --include='*.rs' "$pattern" crates)" || status=$?
  if (( status > 1 )); then
    echo "Unrestricted guard: FAIL — grep could not scan crates/." >&2
    return 2
  fi
  printf '%s\n' "$found" | awk -F: -v pattern="$pattern" -v tests="$TESTS" '
    NF < 3 || $1 ~ tests { next }
    {
      code = $0
      sub(/^[^:]*:[0-9]+:/, "", code)
      sub(/\/\/.*/, "", code)
      if (code ~ pattern) print
    }'
}

word() { printf '(^|[^A-Za-z0-9_])%s([^A-Za-z0-9_]|$)' "$1"; }

unrestricted="$(hits "$(word unrestricted)")" || exit 2
default_id="$(hits "$(word default_local)")" || exit 2
default_impl="$(hits 'impl([^A-Za-z0-9_].*)?[^A-Za-z0-9_]Default[[:space:]]+for[[:space:]]+([A-Za-z0-9_]+::)*ActorId([^A-Za-z0-9_]|$)')" || exit 2

outside="$(printf '%s\n' "$unrestricted" | awk -F: -v list="$LIST" -v ceiling="$CEILING" -v reexport="$REEXPORT" '
  BEGIN {
    while ((getline entry < list) > 0) {
      sub(/#.*/, "", entry)
      gsub(/[[:space:]]+/, "", entry)
      if (entry != "") ok[entry] = 1
    }
  }
  NF < 3 { next }
  $1 == ceiling || ($1 in ok) { next }
  {
    code = $0
    sub(/^[^:]*:[0-9]+:/, "", code)
    if ($1 == reexport && code ~ /^[[:space:]]*pub use ceiling::\{[^}]*\};[[:space:]]*$/) next
    print
  }')"
stray="$(printf '%s\n' "$default_id" | awk -F: -v ceiling="$CEILING" -v actor="$ACTOR" '
  NF < 3 || $1 == ceiling { next }
  {
    code = $0
    sub(/^[^:]*:[0-9]+:/, "", code)
    if ($1 == actor && code ~ /fn[[:space:]]+default_local[[:space:]]*\(/) next
    print
  }')"

# A derived `Default` on `struct ActorId`: the attribute lines right above it.
derived=""
while IFS= read -r file; do
  [[ -z "$file" || "$file" =~ $TESTS ]] && continue
  derived+="$(awk -v file="$file" '
    { code = $0; sub(/\/\/.*/, "", code) }
    code ~ /^[[:space:]]*#\[/ { attrs = attrs " " code; next }
    code ~ /(^|[^A-Za-z0-9_])struct[[:space:]]+ActorId([^A-Za-z0-9_]|$)/ && attrs ~ /derive\([^)]*Default/ {
      print file ":" FNR ": #[derive(.., Default)] on struct ActorId"
    }
    code !~ /^[[:space:]]*$/ { attrs = "" }' "$file")"
done < <(grep -rlE --include='*.rs' "$(word ActorId)" crates || true)

if [[ -n "$outside" || -n "$stray" || -n "$default_impl" || -n "$derived" ]]; then
  echo "Unrestricted guard: FAIL (ADR-0008 D4, D6):"
  if [[ -n "$outside" ]]; then
    echo "  unrestricted() named outside $CEILING and the files in $LIST:"
    printf '%s\n' "$outside" | awk '{ print "    " $0 }'
  fi
  if [[ -n "$stray" ]]; then
    echo "  the default id named outside $CEILING and its definition in $ACTOR:"
    printf '%s\n' "$stray" | awk '{ print "    " $0 }'
  fi
  if [[ -n "$default_impl$derived" ]]; then
    echo "  a Default for ActorId, which mints the default id:"
    printf '%s\n' "$default_impl" "$derived" | awk 'NF { print "    " $0 }'
  fi
  echo "  Only a configurator passes unrestricted(); the default id comes from it."
  exit 1
fi
echo "Unrestricted guard: OK — unrestricted() only in the listed configurators, the default id only through it."
