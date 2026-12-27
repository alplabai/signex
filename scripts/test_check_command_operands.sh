#!/usr/bin/env bash
#
# Controls for scripts/check_command_operands.sh: each change that breaks a
# client's call fails against the base, and each it must allow passes.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_command_operands.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0

BASE='alpha at point optional
alpha text text required
beta at point required'
BASE_IDS='alpha
beta
bare'

new_tree() {
  local tree="$TMP/$1"
  mkdir -p "$tree/scripts"
  git -C "$tree" init -q
  printf '%s\n' "$BASE" > "$tree/scripts/command-operands.txt"
  printf '%s\n' "$BASE_IDS" > "$tree/scripts/catalog-ids.txt"
  if [[ "${2:-}" == no_list ]]; then rm "$tree/scripts/command-operands.txt"; fi
  if [[ "${3:-}" == guard ]]; then : > "$tree/scripts/check_command_operands.sh"; fi
  git -C "$tree" add -A
  git -C "$tree" -c user.name=t -c user.email=t@example.com -c commit.gpgsign=false \
    -c core.hooksPath=/dev/null commit -qm base
  printf '%s' "$tree"
}

expect() {
  local name="$1" want="$2" tree="$3" status=0
  shift 3
  COMMAND_OPERANDS_ROOT="$tree" bash "$GATE" "$@" >/dev/null 2>&1 || status=$?
  if [[ $status -ne $want ]]; then
    echo "FAIL  $name — expected exit $want, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# run_case <name> <expected exit> <list> [ids]
run_case() {
  local tree
  tree="$(new_tree "$1")"
  printf '%s\n' "$3" > "$tree/scripts/command-operands.txt"
  printf '%s\n' "${4:-$BASE_IDS}" > "$tree/scripts/catalog-ids.txt"
  expect "$1" "$2" "$tree" --no-growth HEAD
}

run_case unchanged 0 "$BASE"
run_case removed 1 'alpha text text required
beta at point required'
run_case renamed 1 'alpha place point optional
alpha text text required
beta at point required'
run_case kind_changed 1 'alpha at text optional
alpha text text required
beta at point required'
run_case made_required 1 'alpha at point required
alpha text text required
beta at point required'
run_case new_required 1 "$BASE
beta why text required"
run_case new_required_on_a_command_without_operands 1 "alpha at point optional
alpha text text required
bare why text required
beta at point required"
run_case made_optional 0 'alpha at point optional
alpha text text optional
beta at point required'
run_case new_optional 0 "$BASE
beta why text optional"
run_case new_command 0 "$BASE
gamma why text required" "$BASE_IDS
gamma"
run_case removed_command 0 'alpha at point optional
alpha text text required' 'alpha
bare'
run_case unsorted 1 'beta at point required
alpha at point optional
alpha text text required'
run_case twice 1 'alpha at point optional
alpha at text optional
alpha text text required
beta at point required'
run_case malformed 1 "$BASE
beta why text maybe"
run_case empty 2 '# nothing'

expect base_before_the_lock 0 "$(tree="$(new_tree before no_list)"; printf '%s\n' "$BASE" > "$tree/scripts/command-operands.txt"; printf '%s' "$tree")" --no-growth HEAD
expect base_lost_the_list 1 "$(tree="$(new_tree lost no_list guard)"; printf '%s\n' "$BASE" > "$tree/scripts/command-operands.txt"; printf '%s' "$tree")" --no-growth HEAD
expect no_base 0 "$(new_tree plain)"
expect unknown_ref 2 "$(new_tree unknown)" --no-growth nope
expect ref_missing 2 "$(new_tree usage)" --no-growth

if [[ $failures -ne 0 ]]; then
  echo "check_command_operands controls: $failures case(s) failed"
  exit 1
fi
echo "check_command_operands controls: OK"
