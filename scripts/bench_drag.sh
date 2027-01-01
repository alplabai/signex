#!/usr/bin/env bash
# Runs the drag benchmark (#4002) on the 10,000-track board: the time of
# one pointer move of a via drag preview (grid snap on and off), and of a
# via and a footprint drag that refill the pours and rebuild the ratsnest,
# with and without pours. Output: one `BENCH-DRAG` line per case
# (case, n, median_ms, p95_ms, first_ms, offsets), in $OUT.
#
#   bash scripts/bench_drag.sh [out-file]
#
# SIGNEX_BENCH_CASES (comma separated case names) narrows the run.
# SIGNEX_BENCH_PROFILE picks the cargo profile: fast-release when the
# workspace has it, else release.
set -uo pipefail

OUT="${1:-bench-drag.log}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PROFILE="${SIGNEX_BENCH_PROFILE:-}"
if [ -z "$PROFILE" ]; then
    if grep -q '^\[profile\.fast-release\]' "$ROOT/Cargo.toml"; then
        PROFILE=fast-release
    else
        PROFILE=release
    fi
fi
TMP="$(mktemp)"
trap 'rm -f "$TMP"' EXIT

echo "== profile=$PROFILE cases=${SIGNEX_BENCH_CASES:-all}" >"$OUT"
(cd "$ROOT" && cargo test -p signex-app --profile "$PROFILE" --lib pcb_drag_bench -- \
    --ignored --nocapture --test-threads=1) >"$TMP" 2>&1
status=$?
grep -E 'BENCH-DRAG|panicked|PANIC' "$TMP" >>"$OUT"
if [ "$status" -ne 0 ]; then
    echo "FAILED status=$status" >>"$OUT"
    tail -n 40 "$TMP" >>"$OUT"
fi
cat "$OUT"
exit "$status"
