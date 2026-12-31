#!/usr/bin/env bash
# Runs the design rule check bench (#4300) on one board, by hand, never in
# CI: a check of the whole board, the answers to a seeded list of edits and
# two edit checks started at once. Output: a table and one DRC-BENCH-JSON
# line, also in $OUT.
#
#   bash scripts/bench_drc.sh <board.snxpcb> [out-file]
#
# SIGNEX_DRC_BENCH_RUNS (default 10), SIGNEX_DRC_BENCH_EDITS (default 60),
# SIGNEX_DRC_BENCH_SEED (default 0x4300) and SIGNEX_DRC_WORKERS pass through.
# Method and the proposed budgets: docs/architecture/pcb-drc.md, "Bench".
set -uo pipefail

if [ $# -lt 1 ]; then
    echo "usage: bash scripts/bench_drc.sh <board.snxpcb> [out-file]" >&2
    exit 2
fi
BOARD="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
OUT="${2:-bench-drc.log}"
cargo test -p signex-app --release --lib --no-run || exit 1
SIGNEX_DRC_BENCH_BOARD="$BOARD" cargo test -p signex-app --release --lib drc_bench -- \
    --ignored --nocapture --test-threads=1 2>&1 | grep -E 'DRC-BENCH|^measure|^full_check|^edit_answer|^at_once|panicked|test result' | tee "$OUT"
exit "${PIPESTATUS[0]}"
