#!/usr/bin/env bash
#
# Controls for scripts/check_untyped_replies.sh: the list may shrink against
# the base and never grow.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_untyped_replies.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0

# run_case <name> <expected exit> <base list, or - for none> <list> [guard in base]
run_case() {
  local name="$1" want="$2" base="$3" list="$4" tree="$TMP/$1" status=0
  mkdir -p "$tree/scripts"
  git -C "$tree" init -q
  : > "$tree/README"
  if [[ "$base" != - ]]; then printf '%s\n' "$base" > "$tree/scripts/untyped-replies.txt"; fi
  if [[ "${5:-}" == guard ]]; then : > "$tree/scripts/check_untyped_replies.sh"; fi
  git -C "$tree" add -A
  git -C "$tree" -c user.name=t -c user.email=t@example.com -c commit.gpgsign=false \
    -c core.hooksPath=/dev/null commit -qm base
  printf '%s\n' "$list" > "$tree/scripts/untyped-replies.txt"
  UNTYPED_REPLIES_ROOT="$tree" bash "$GATE" --no-growth HEAD >/dev/null 2>&1 || status=$?
  if [[ $status -ne $want ]]; then
    echo "FAIL  $name — expected exit $want, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

run_case unchanged 0 $'alpha\nbeta' $'# a comment\nalpha\nbeta'
run_case shrunk 0 $'alpha\nbeta' 'alpha'
run_case emptied 0 'alpha' '# none left'
run_case grown 1 'alpha' $'alpha\nbeta'
run_case swapped 1 'alpha' 'beta'
run_case unsorted 1 $'alpha\nbeta' $'beta\nalpha'
run_case twice 1 'alpha' $'alpha\nalpha'
run_case base_before_the_list 0 - 'alpha'
run_case base_lost_the_list 1 - 'alpha' guard

if [[ $failures -ne 0 ]]; then
  echo "check_untyped_replies controls: $failures case(s) failed"
  exit 1
fi
echo "check_untyped_replies controls: OK"
