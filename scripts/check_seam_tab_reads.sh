#!/usr/bin/env bash
#
# Seam tab-read count (#2326 decision D11 of 2026-11-28). `tabs` and
# `active_tab` are GUI state that still sits in DocumentState; they move in
# slice 6, with the active document as an operand, and must leave before
# DocumentState lifts into app/core/ with the seam modules (ADR-0006 "Stage
# C"). Until then each seam module's uses of them are counted:
#
#   sheet_change   crates/signex-app/src/app/state/sheet_change/
#   document_load  crates/signex-app/src/app/state/document_load/
#
# A use is a field access `<..>.tabs` / `<..>.active_tab` (a read, or a write
# through it), or a struct-pattern field of either name (`let Self { tabs, .. }
# = self`). Each count must equal its line in
# scripts/seam-tab-reads-baseline.txt: above it fails (pass the tab or the
# active document in as an operand instead), below it fails too, so the PR that
# removes a use lowers the baseline in the same change. The comment block right
# above each baseline line says `what:`, `evidence:` and `principle:`. The
# baselines only shrink: with `--no-growth <ref>`, a module whose baseline is
# higher than in `<ref>`'s baseline file fails, and a module `<ref>` lacks
# counts as 0 there (a `<ref>` without the file passes only if it has no guard
# script either).
#
# Test code is left out: files named `tests.rs`, `tests_*.rs` or `*_tests.rs`,
# anything under a `tests/` or `*_tests/` folder, and items under
# `#[cfg(test)]`. Comments do not count: ast-grep reads code nodes.
#
# Blind spots: a use inside a macro's token tree (`dbg!(..)`, `format!(..)`) is
# not parsed; the fields are matched by name, so a field of another type named
# `tabs` or `active_tab` in a seam module counts too; a use through a method
# that reads them (`self.active_tab_info()`) is not seen.
#
# Usage: scripts/check_seam_tab_reads.sh                    # check
#        scripts/check_seam_tab_reads.sh --no-growth <ref>  # check, and no baseline above <ref>'s (CI)
# SEAM_TAB_READS_ROOT=<dir> checks another tree (used by the controls).
set -euo pipefail

growth_ref=""
while (( $# )); do
  case "$1" in
    --no-growth)
      if [[ -z "${2:-}" ]]; then
        echo "Seam tab reads: FAIL — --no-growth needs a git ref."
        exit 2
      fi
      growth_ref="$2"
      shift
      ;;
    *) echo "Seam tab reads: FAIL — unknown argument $1."; exit 2 ;;
  esac
  shift
done

ROOT="${SEAM_TAB_READS_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
BASELINE="scripts/seam-tab-reads-baseline.txt"
STATE="crates/signex-app/src/app/state"
MODULES="sheet_change document_load"
TEST_FILE='(^|/)tests(_[A-Za-z0-9_]+)?\.rs$|_tests\.rs$|(^|/|_)tests/'

cd "$ROOT"
for tool in ast-grep jq; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "Seam tab reads: FAIL — $tool is not installed."
    exit 2
  fi
done
if [[ ! -f "$BASELINE" ]]; then
  echo "Seam tab reads: FAIL — no $BASELINE under $ROOT."
  exit 2
fi
for m in $MODULES; do
  if [[ ! -d "$STATE/$m" ]]; then
    echo "Seam tab reads: FAIL — no $STATE/$m under $ROOT; update the guard to its new place."
    exit 2
  fi
done

# The baseline: `<module>\t<count>` rows, or `BAD\t<message>`.
parsed="$(tr -d '\r' < "$BASELINE" | awk -v file="$BASELINE" '
  /^[[:space:]]*#/ { block = block " " $0; next }
  /^[[:space:]]*$/ { block = ""; next }
  {
    n = split($0, w, " ")
    if (n != 2 || w[2] !~ /^[0-9]+$/) print "BAD\t" file ":" NR ": is not `<module> <count>`: " $0
    else if (!(block ~ /what:/ && block ~ /evidence:/ && block ~ /principle:/))
      print "BAD\t" file ":" NR ": needs a comment block above it with what:, evidence: and principle:: " $0
    else print w[1] "\t" w[2]
    block = ""
  }')"

status=0
fail() { printf 'Seam tab reads: FAIL — %s\n' "$*"; status=1; }
while IFS=$'\t' read -r _ msg; do fail "$msg"; done < <(grep '^BAD' <<<"$parsed" || true)
while IFS=$'\t' read -r m _; do
  [[ -z "$m" || "$m" == BAD ]] && continue
  [[ " $MODULES " == *" $m "* ]] || fail "$BASELINE names $m, which is no seam module ($MODULES)."
done <<<"$parsed"

for m in $MODULES; do
  if ! scan="$(ast-grep scan --json=stream --inline-rules "
id: seam-tab-read
language: rust
rule:
  all:
    - any:
        - kind: field_expression
          has: {field: field, regex: '^(tabs|active_tab)\$'}
        - kind: field_pattern
          has: {field: name, regex: '^(tabs|active_tab)\$'}
        - kind: shorthand_field_identifier
          regex: '^(tabs|active_tab)\$'
          inside: {kind: field_pattern}
    - not:
        inside:
          stopBy: end
          any:
            - kind: mod_item
            - kind: function_item
            - kind: impl_item
          follows:
            stopBy:
              not:
                any:
                  - kind: attribute_item
                  - kind: line_comment
                  - kind: block_comment
            pattern: '#[cfg(test)]'" "$STATE/$m")"; then
    echo "Seam tab reads: FAIL — ast-grep could not scan $STATE/$m."
    exit 2
  fi
  uses="$(jq -r --arg tf "$TEST_FILE" '
    select(.file | test($tf) | not)
    | "\(.file):\(.range.start.line + 1):\(.range.start.column + 1): \(.text | split("\n")[0])"' <<<"$scan" | LC_ALL=C sort -u)"
  now="$(grep -c . <<<"$uses" || true)"
  base="$(awk -F'\t' -v m="$m" '$1 == m { print $2 }' <<<"$parsed" | tail -n 1)"
  if [[ -z "$base" ]]; then
    fail "$BASELINE has no line for $m ($now uses today)."
  elif (( now > base )); then
    fail "$m uses tabs / active_tab $now times, above its baseline $base:"
    awk '{ print "    " $0 }' <<<"$uses"
    echo "  Take the tab or the active document as an operand instead (#2326 D11)."
  elif (( now < base )); then
    fail "$m uses tabs / active_tab $now times, below its baseline $base. Lock in the gain:"
    echo "  set \`$m $now\` in $BASELINE and update its evidence."
  fi
done

# Shrink-only against <ref>: no module's baseline above its baseline there.
if [[ -n "$growth_ref" ]]; then
  if ! git rev-parse -q --verify "$growth_ref^{commit}" >/dev/null; then
    fail "--no-growth: $growth_ref is no commit here."
  elif ! old="$(git show "$growth_ref:$BASELINE" 2>/dev/null)"; then
    # Only the change that adds the guard has a base without either file.
    if git cat-file -e "$growth_ref:scripts/check_seam_tab_reads.sh" 2>/dev/null; then
      fail "--no-growth: $growth_ref has the guard but no $BASELINE."
    else
      echo "Seam tab reads: $growth_ref has no seam tab-read count yet; nothing to compare."
    fi
  else
    grown="$({
      tr -d '\r' <<<"$old" | awk '$1 !~ /^#/ && NF == 2 && $2 ~ /^[0-9]+$/ { print "O\t" $1 "\t" $2 }'
      awk -F'\t' '$1 != "BAD" && NF == 2 { print "N\t" $1 "\t" $2 }' <<<"$parsed"
    } | awk -F'\t' '
      $1 == "O" { was[$2] = $3 + 0; next }
      $1 == "N" && $3 + 0 > was[$2] + 0 { print $2 "\t" was[$2] + 0 "\t" $3 }')"
    while IFS=$'\t' read -r m was now_base; do
      [[ -z "$m" ]] && continue
      fail "$m's baseline grew from $was in $growth_ref to $now_base; the baselines only shrink (#2326 D11)."
    done <<<"$grown"
  fi
fi

if (( status )); then
  exit 1
fi
echo "Seam tab reads: OK — counts match $BASELINE."
