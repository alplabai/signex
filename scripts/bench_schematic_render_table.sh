#!/usr/bin/env bash
# The #2128 after-table in one command. Runs scripts/bench_schematic_render.sh
# (variant `full`, MSAA off, canvas and GPU mount, views `work` and `fit`,
# no single-layer runs) and turns its BENCH lines into the markdown table of
# docs/architecture/schematic-render-bench.md, "After #2128". Needs a GPU.
#
#   bash scripts/bench_schematic_render_table.sh [out-dir]
#
# Writes <out-dir>/bench-schematic-render.log (the raw BENCH lines) and
# <out-dir>/bench-schematic-render-table.md (the table), and prints the table.
# out-dir defaults to bench-out. SIGNEX_BENCH_VARIANT, SIGNEX_BENCH_AAS and
# SIGNEX_BENCH_AUX override the defaults above; the other SIGNEX_BENCH_*
# variables pass through to the bench.
set -uo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
DIR="${1:-bench-out}"
mkdir -p "$DIR"
LOG="$DIR/bench-schematic-render.log"
TABLE="$DIR/bench-schematic-render-table.md"

SIGNEX_BENCH_VARIANT="${SIGNEX_BENCH_VARIANT:-full}" \
    SIGNEX_BENCH_AAS="${SIGNEX_BENCH_AAS:-off}" \
    SIGNEX_BENCH_AUX="${SIGNEX_BENCH_AUX:-0}" \
    bash "$HERE/bench_schematic_render.sh" "$LOG"
STATUS=$?

{
    echo "Schematic render bench (#2128), $(date -u +%Y-%m-%d), $(git -C "$HERE/.." rev-parse --short HEAD 2>/dev/null || echo unknown), $(uname -sm)."
    echo "Variant ${SIGNEX_BENCH_VARIANT:-full}, size ${SIGNEX_BENCH_SIZE:-large}, dpr ${SIGNEX_BENCH_DPR:-1}. Total ms per frame, median / p95."
    echo
    # A BENCH line: BENCH <path> aa=<aa> <view> <case> build .. TOTAL <med>/ <p95> | <note> <mem>
    awk '
        $1 == "BENCH" && $3 ~ /^aa=/ && $0 ~ / TOTAL / {
            row = $2 " | " substr($3, 4) " | " $4
            if (!(row in seen)) { seen[row] = 1; rows[++n] = row }
            for (i = 6; i <= NF; i++) if ($i == "TOTAL") break
            med = $(i + 1); p95 = ""
            if (med ~ /\/$/) { p95 = $(i + 2); sub(/\/$/, "", med) }
            else { split(med, parts, "/"); med = parts[1]; p95 = parts[2] }
            cell[row, $5] = med " / " p95
            for (j = i; j <= NF; j++) if ($j ~ /^footprint=/) foot[row] = substr($j, 11)
        }
        END {
            split("cold idle pan pan-frac zoom drag", cases, " ")
            print "| path | MSAA | view | cold | idle | pan | pan-frac | zoom | drag | footprint |"
            print "|---|---|---|---|---|---|---|---|---|---|"
            for (r = 1; r <= n; r++) {
                line = "| " rows[r]
                for (c = 1; c <= 6; c++) {
                    v = cell[rows[r], cases[c]]
                    line = line " | " (v == "" ? "-" : v)
                }
                print line " | " (foot[rows[r]] == "" ? "-" : foot[rows[r]]) " |"
            }
        }
    ' "$LOG"
    if [ "$STATUS" -ne 0 ]; then
        echo
        echo "Some runs failed; see the FAILED lines in $LOG."
    fi
} >"$TABLE"

cat "$TABLE"
exit "$STATUS"
