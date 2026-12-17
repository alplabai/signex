#!/usr/bin/env bash
#
# Port field-write ratchet (ADR-0006 N12, epic #2326; decision of
# 2026-12-12): a write to one field of the IO ports (`app.ui_state.io.clock =
# ..`, `&mut app.ui_state.io.bin`) sets a host answer by hand instead of
# through the configurator. They sit in tests today; PR4 and PR6 of the
# IoPorts split take them to 0. Until then the count under crates/ must equal
# scripts/port-field-writes-baseline.txt: more fails, and fewer fails until
# the same change lowers the baseline. The whole-port write has no baseline
# (ast-grep/rules/no-port-field-write.yml).
#
# The writes come from ast-grep (scripts/port-field-writes.yml), test code
# included. Left out, as the whole-port rule leaves them out: the
# configurator, crates/signex-app/src/headless.rs, and the headless gate's
# negative control, crates/signex-app/tests/headless_entry.rs (see the rule
# for why). Blind spots: a field reached without the `.io.` step (`let io =
# &mut app.ui_state.io; io.clock = ..`, which the whole-port rule refuses at
# the borrow), a method that writes for its caller, and a rename.
#
# Usage: scripts/check_port_field_writes.sh   (PORT_FIELD_WRITES_ROOT
# overrides the tree, for scripts/test_check_port_field_writes.sh)
set -euo pipefail

ROOT="${PORT_FIELD_WRITES_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
HERE="$(cd "$(dirname "$0")" && pwd)"
RULE="$HERE/port-field-writes.yml"
SRC="crates"
BASELINE="scripts/port-field-writes-baseline.txt"
LEFT_OUT='^crates/signex-app/(src/headless\.rs|tests/headless_entry\.rs)$'

cd "$ROOT"
for tool in ast-grep jq; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "Port field-write ratchet: FAIL — $tool is not installed."
    exit 2
  fi
done
if [[ ! -d "$SRC" || ! -f "$BASELINE" ]]; then
  echo "Port field-write ratchet: FAIL — no $SRC or $BASELINE under $ROOT."
  exit 2
fi

if ! scan="$(ast-grep scan --rule "$RULE" --json=compact "$SRC")"; then
  echo "Port field-write ratchet: FAIL — ast-grep could not run $RULE."
  exit 2
fi
hits="$(printf '%s' "$scan" | jq -r --arg left "$LEFT_OUT" '
  .[] | (.file | gsub("\\\\"; "/")) as $f
  | select($f | test($left) | not)
  | "\($f):\(.range.start.line + 1)"' | sort)"
found="$(printf '%s\n' "$hits" | grep -c . || true)"
allowed="$(grep -vE '^[[:space:]]*(#|$)' "$BASELINE" | head -n 1 | tr -d '[:space:]')"

if [[ ! "$allowed" =~ ^[0-9]+$ ]]; then
  echo "Port field-write ratchet: FAIL — $BASELINE holds no count."
  exit 2
fi
if (( found > allowed )); then
  echo "Port field-write ratchet: FAIL — $found writes to one field of the IO ports, baseline $allowed."
  echo "Configure the ports through Signex::configure_headless instead (ADR-0006 N12):"
  printf '%s\n' "$hits" | awk 'NF { print "  " $0 }'
  exit 1
fi
if (( found < allowed )); then
  echo "Port field-write ratchet: FAIL — $found writes, baseline $allowed; lower $BASELINE to $found."
  exit 1
fi
echo "Port field-write ratchet: OK — $found writes to one field of the IO ports (baseline $allowed)."
