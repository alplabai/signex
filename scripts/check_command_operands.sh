#!/usr/bin/env bash
#
# Operand lock (#2326; ADR-0006, "An operand lock sits beside
# `catalog-ids.txt`"): agents and scripts send a command's operands by name
# and kind, so a changed one breaks them. scripts/command-operands.txt lists
# every operand as `command operand kind required|optional`; the test
# `compiled_operands_match_the_accepted_list` (signex-commands) holds it to
# the compiled catalog.
#
# Always: every line has that form, sorted with LC_ALL=C, one per operand.
# With --no-growth <ref>, against the list of <ref>, these fail:
#   - an operand gone (removed or renamed);
#   - an operand of another kind;
#   - an optional operand made required;
#   - a new required operand on a command <ref> has (scripts/catalog-ids.txt).
# A new command, a new optional operand and a required operand made optional
# pass. The operands of a removed command are the command-id gate's matter.
#
# Usage: scripts/check_command_operands.sh [--no-growth <ref>]
# (COMMAND_OPERANDS_ROOT overrides the tree, for the controls script)
set -euo pipefail

SCRIPTS="$(cd "$(dirname "$0")" && pwd)"
ROOT="${COMMAND_OPERANDS_ROOT:-$(cd "$SCRIPTS/.." && pwd)}"
LIST="scripts/command-operands.txt"
IDS="scripts/catalog-ids.txt"
GUARD="scripts/check_command_operands.sh"

ref=""
if [[ $# -gt 0 ]]; then
  if [[ "$1" != --no-growth || -z "${2:-}" || $# -gt 2 ]]; then
    echo "Operand lock: FAIL — usage: $GUARD [--no-growth <ref>]"
    exit 2
  fi
  ref="$2"
fi

cd "$ROOT"
for file in "$LIST" "$IDS"; do
  if [[ ! -f "$file" ]]; then
    echo "Operand lock: FAIL — no $file under $ROOT."
    exit 2
  fi
done

lines() { grep -v -e '^#' -e '^[[:space:]]*$' || true; }

now="$(lines < "$LIST")"
if [[ -z "$now" ]]; then
  echo "Operand lock: FAIL — $LIST lists no operand."
  exit 2
fi
status=0
if [[ "$now" != "$(LC_ALL=C sort <<<"$now")" ]]; then
  echo "Operand lock: FAIL — $LIST must be sorted with LC_ALL=C."
  status=1
fi
bad="$(grep -vE '^[a-z0-9_]+ [a-z0-9_]+ [a-z]+ (required|optional)$' <<<"$now" || true)"
bad+="$(cut -d' ' -f1,2 <<<"$now" | LC_ALL=C sort | uniq -d)"
if [[ -n "$bad" ]]; then
  echo "Operand lock: FAIL — not one \`command operand kind required|optional\` line per operand:"
  sed 's/^/  /' <<<"$bad"
  status=1
fi

if [[ -n "$ref" ]]; then
  if ! git rev-parse --verify --quiet "$ref^{commit}" >/dev/null; then
    echo "Operand lock: FAIL — $ref is no commit."
    exit 2
  fi
  if git cat-file -e "$ref:$LIST" 2>/dev/null; then
    before="$(git show "$ref:$LIST" | lines)"
    # A command <ref> has and the tree still has.
    kept="$(LC_ALL=C comm -12 \
      <(git show "$ref:$IDS" | lines | LC_ALL=C sort) \
      <(lines < "$IDS" | LC_ALL=C sort))"
    broken="$(awk '
      FILENAME == ARGV[1] { kept[$1] = 1; next }
      FILENAME == ARGV[2] { kind[$1 " " $2] = $3; need[$1 " " $2] = $4; next }
      { key = $1 " " $2; now[key] = 1 }
      !($1 in kept) { next }
      !(key in kind) { if ($4 == "required") print key ": new and required"; next }
      kind[key] != $3 { print key ": was " kind[key] ", is " $3 }
      need[key] == "optional" && $4 == "required" { print key ": was optional, is required" }
      END {
        for (key in kind) {
          split(key, part, " ")
          if ((part[1] in kept) && !(key in now)) print key ": gone"
        }
      }' <(cat <<<"$kept") <(cat <<<"$before") <(cat <<<"$now") | LC_ALL=C sort)"
    if [[ -n "$broken" ]]; then
      echo "Operand lock: FAIL — a client's call of today would break:"
      sed 's/^/  /' <<<"$broken"
      echo "  Add an optional operand or a new command instead; a breaking change needs"
      echo "  a maintainer decision."
      status=1
    fi
  elif git cat-file -e "$ref:$GUARD" 2>/dev/null; then
    echo "Operand lock: FAIL — $ref has $GUARD but no $LIST."
    status=1
  fi
fi

if [[ $status -eq 0 ]]; then
  echo "Operand lock: OK ($(wc -l <<<"$now" | tr -d ' ') operands)."
fi
exit $status
