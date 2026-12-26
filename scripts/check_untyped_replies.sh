#!/usr/bin/env bash
#
# Untyped replies (#2326): scripts/untyped-replies.txt lists the commands an
# agent can run whose answer has no reply type, so `describe` serves no output
# schema for them. The list only shrinks: a command added later answers with a
# type (crates/signex-commands/src/reply/). The test
# `every_command_an_agent_can_run_is_typed_or_listed` (signex-app) holds it to
# the catalog.
#
# Always: sorted with LC_ALL=C, no line twice. With --no-growth <ref>: no line
# the list of <ref> does not have.
#
# Usage: scripts/check_untyped_replies.sh [--no-growth <ref>]
# (UNTYPED_REPLIES_ROOT overrides the tree, for the controls script)
set -euo pipefail

SCRIPTS="$(cd "$(dirname "$0")" && pwd)"
ROOT="${UNTYPED_REPLIES_ROOT:-$(cd "$SCRIPTS/.." && pwd)}"
LIST="scripts/untyped-replies.txt"
GUARD="scripts/check_untyped_replies.sh"

ref=""
if [[ $# -gt 0 ]]; then
  if [[ "$1" != --no-growth || -z "${2:-}" || $# -gt 2 ]]; then
    echo "Untyped replies: FAIL — usage: $GUARD [--no-growth <ref>]"
    exit 2
  fi
  ref="$2"
fi

cd "$ROOT"
if [[ ! -f "$LIST" ]]; then
  echo "Untyped replies: FAIL — no $LIST under $ROOT."
  exit 2
fi

lines() { grep -v -e '^#' -e '^[[:space:]]*$' || true; }

now="$(lines < "$LIST")"
status=0
if [[ "$now" != "$(LC_ALL=C sort -u <<<"$now")" ]]; then
  echo "Untyped replies: FAIL — $LIST must be sorted with LC_ALL=C, no line twice."
  status=1
fi

if [[ -n "$ref" ]]; then
  if ! git rev-parse --verify --quiet "$ref^{commit}" >/dev/null; then
    echo "Untyped replies: FAIL — $ref is no commit."
    exit 2
  fi
  if git cat-file -e "$ref:$LIST" 2>/dev/null; then
    added="$(LC_ALL=C comm -13 \
      <(git show "$ref:$LIST" | lines | LC_ALL=C sort -u) \
      <(LC_ALL=C sort -u <<<"$now"))"
    if [[ -n "$added" ]]; then
      echo "Untyped replies: FAIL — new on $LIST, which only shrinks:"
      sed 's/^/  /' <<<"$added"
      echo "  Give the answer a type in crates/signex-commands/src/reply/ instead."
      status=1
    fi
  elif git cat-file -e "$ref:$GUARD" 2>/dev/null; then
    echo "Untyped replies: FAIL — $ref has $GUARD but no $LIST."
    status=1
  fi
fi

if [[ $status -eq 0 ]]; then
  echo "Untyped replies: OK ($(grep -c . <<<"$now" || true) commands left)."
fi
exit $status
