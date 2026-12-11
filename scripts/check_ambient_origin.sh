#!/usr/bin/env bash
#
# Ambient-read ratchet (ADR-0008 D3, SS-0b; #3720): admission and `perform`
# read no ambient current origin. `with_origin` swaps `agent.origin` for one
# call and `agent.serving` marks an agent request in flight; owed work,
# effects and undo steps outlive the call, so SS-1 threads the subject
# through and this count reaches 0. Until then it may only get smaller: the
# production touches of `agent.origin` and `agent.serving` under crates/ must
# equal scripts/ambient-origin-baseline.txt. More fails, and fewer fails
# until the same change lowers the baseline.
#
# The touches come from ast-grep (scripts/ambient-origin.yml): `$X.agent.origin`
# and `$X.agent.serving`, the ADR's own count, not inside an item under
# `#[cfg(test)]`. Test files (`tests.rs`, `*_tests.rs`, anything under a
# `tests/` or `*_tests/` directory) are skipped. Blind spots: the fields
# reached without the `agent.` step (`let agent = &self.agent; agent.origin`,
# or `self.origin` inside an `impl` of the agent state), and a rename.
#
# Usage: scripts/check_ambient_origin.sh   (AMBIENT_ORIGIN_ROOT overrides the
# tree, for scripts/test_check_ambient_origin.sh)
set -euo pipefail

ROOT="${AMBIENT_ORIGIN_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
RULE="$(cd "$(dirname "$0")" && pwd)/ambient-origin.yml"
SRC="crates"
BASELINE="scripts/ambient-origin-baseline.txt"

cd "$ROOT"
for tool in ast-grep jq; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "Ambient-read ratchet: FAIL — $tool is not installed."
    exit 2
  fi
done
if [[ ! -d "$SRC" || ! -f "$BASELINE" ]]; then
  echo "Ambient-read ratchet: FAIL — no $SRC or $BASELINE under $ROOT."
  exit 2
fi

if ! scan="$(ast-grep scan --rule "$RULE" --json=compact "$SRC")"; then
  echo "Ambient-read ratchet: FAIL — ast-grep could not run $RULE."
  exit 2
fi
hits="$(printf '%s' "$scan" | jq -r '.[]
  | select(.file | test("(^|/|_)tests/|(^|/|_)tests\\.rs$") | not)
  | "\(.file):\(.range.start.line + 1)"' | sort)"
found="$(printf '%s\n' "$hits" | grep -c . || true)"
allowed="$(grep -vE '^[[:space:]]*(#|$)' "$BASELINE" | head -n 1 | tr -d '[:space:]')"

if [[ ! "$allowed" =~ ^[0-9]+$ ]]; then
  echo "Ambient-read ratchet: FAIL — $BASELINE holds no count."
  exit 2
fi
if (( found > allowed )); then
  echo "Ambient-read ratchet: FAIL — $found production touches of agent.origin and agent.serving, baseline $allowed."
  echo "Pass the subject or the origin the call came with instead (ADR-0008 D3):"
  printf '%s\n' "$hits" | awk 'NF { print "  " $0 }'
  exit 1
fi
if (( found < allowed )); then
  echo "Ambient-read ratchet: FAIL — $found production touches, baseline $allowed; lower $BASELINE to $found."
  exit 1
fi
echo "Ambient-read ratchet: OK — $found production touches of agent.origin and agent.serving (baseline $allowed)."
