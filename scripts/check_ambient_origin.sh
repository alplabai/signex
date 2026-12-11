#!/usr/bin/env bash
#
# Ambient-read ratchet (ADR-0008 D3, SS-0b; #3720): admission and `perform`
# read no ambient current origin. `with_origin` swaps `agent.origin` for one
# call and `agent.serving` marks an agent request in flight; owed work,
# effects and undo steps outlive the call, so SS-1 threads the subject
# through and this count reaches 0. Until then it may only get smaller: the
# production touches under crates/ must equal
# scripts/ambient-origin-baseline.txt. More fails, and fewer fails until the
# same change lowers the baseline.
#
# The touches come from ast-grep (scripts/ambient-origin.yml): `$X.agent.origin`
# and `$X.agent.serving`, the ADR's own count, and the calls of the two
# helpers that read or swap the origin for their caller, `$X.agent_peer()`
# and `$X.with_origin(..)`, not inside an item under `#[cfg(test)]`. Test
# code is skipped by module, as the IO census does
# (scripts/io-census/test-mods.jq: the file an outline `#[cfg(test)] mod x;`
# names and every module under it), and by name (`tests.rs`, `*_tests.rs`,
# anything under a `tests/` or `*_tests/` directory). Blind spots: the fields
# reached without the `agent.` step (`let agent = &self.agent; agent.origin`,
# or `self.origin` inside an `impl` of the agent state), any other helper that
# reads them for its caller, and a rename.
#
# Usage: scripts/check_ambient_origin.sh   (AMBIENT_ORIGIN_ROOT overrides the
# tree, for scripts/test_check_ambient_origin.sh)
set -euo pipefail

ROOT="${AMBIENT_ORIGIN_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
HERE="$(cd "$(dirname "$0")" && pwd)"
RULE="$HERE/ambient-origin.yml"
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
# The outline test modules, by the census's own rules and program.
if ! mods="$(ast-grep scan -c "$HERE/io-census/sgconfig.yml" --filter '^census-' --json=stream "$SRC")" ||
  ! testmods="$(jq -n "$(<"$HERE/io-census/test-mods.jq")" <<<"$mods")"; then
  echo "Ambient-read ratchet: FAIL — the test modules could not be listed."
  exit 2
fi
# A file, as the census hands it over: Linux caps one argument at 128 KiB, and
# the native jq on Windows cannot open Git Bash's /dev/fd paths.
testmods_file="$(mktemp)"
trap 'rm -f "$testmods_file"' EXIT
printf '%s' "$testmods" > "$testmods_file"
hits="$(printf '%s' "$scan" | jq -r --slurpfile testmods "$testmods_file" '
  def folders: split("/") | range(1; length) as $i | .[0:$i] | join("/");
  .[] | (.file | gsub("\\\\"; "/")) as $f
  | select($f | test("(^|/|_)tests/|(^|/|_)tests\\.rs$") | not)
  | select(any(($f | sub("\\.rs$"; "")), ($f | folders); $testmods[0][.]) | not)
  | "\($f):\(.range.start.line + 1)"' | sort)"
found="$(printf '%s\n' "$hits" | grep -c . || true)"
allowed="$(grep -vE '^[[:space:]]*(#|$)' "$BASELINE" | head -n 1 | tr -d '[:space:]')"

if [[ ! "$allowed" =~ ^[0-9]+$ ]]; then
  echo "Ambient-read ratchet: FAIL — $BASELINE holds no count."
  exit 2
fi
if (( found > allowed )); then
  echo "Ambient-read ratchet: FAIL — $found production touches of the ambient origin, baseline $allowed."
  echo "Pass the subject or the origin the call came with instead (ADR-0008 D3):"
  printf '%s\n' "$hits" | awk 'NF { print "  " $0 }'
  exit 1
fi
if (( found < allowed )); then
  echo "Ambient-read ratchet: FAIL — $found production touches, baseline $allowed; lower $BASELINE to $found."
  exit 1
fi
echo "Ambient-read ratchet: OK — $found production touches of the ambient origin (baseline $allowed)."
