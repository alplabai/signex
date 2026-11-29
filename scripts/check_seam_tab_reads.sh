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
# A use is:
#   - a field access `<..>.tabs` / `<..>.active_tab` (a read, or a write
#     through it), or a struct-pattern field of either name (`let Self { tabs,
#     .. } = self`);
#   - a call of a tab reader, one level deep: an `impl DocumentState` fn
#     anywhere in signex-app whose body reads `self.tabs` or `self.active_tab`
#     (collected by ast-grep), called as `x.name(..)`, `Self::name(..)` or
#     `DocumentState::name(..)`.
# Each count must equal its line `<module> <count>` in
# scripts/seam-tab-reads-baseline.txt: above it fails (pass the tab or the
# active document in as an operand instead), below it fails too, so the PR that
# removes a use lowers the baseline in the same change. The comment block right
# above each line says `what:`, `evidence:` and `principle:`.
#
# The baselines only shrink. With `--no-growth <ref>`, a module whose baseline
# is higher than in `<ref>`'s file fails (a module the ref lacks is 0 there),
# unless this change adds `approved raise <module>:<count> <url>`, with <url>
# an issue or comment on github.com/alplabai/signex where a maintainer
# approved exactly that count. An `approved` line the ref already has is never
# honoured again; a new one that names no raise fails as stale. There is no
# other way to raise a count; an admin merge over this guard failing is not
# one. A ref without the file passes only if it has no guard script either.
#
# Test code is left out: files named `tests.rs`, `tests_*.rs` or `*_tests.rs`,
# anything under a `tests/` or `*_tests/` folder, and items under
# `#[cfg(test)]`. Comments do not count: ast-grep reads code nodes.
#
# Blind spots: a use inside a macro's token tree (`dbg!(..)`, `format!(..)`) is
# not parsed; fields and readers are matched by name, so a field of another
# type named `tabs` or `active_tab`, or another type's method named like a tab
# reader, counts too; a reader two levels deep (a helper that calls a reader)
# is not seen; a reader called through a fn pointer or named as a value is not
# counted.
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
APP="crates/signex-app/src"
STATE="$APP/app/state"
MODULES="sheet_change document_load"
TEST_FILE='(^|/)tests(_[A-Za-z0-9_]+)?\.rs$|_tests\.rs$|(^|/|_)tests/'
NOT_IN_TEST="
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
            pattern: '#[cfg(test)]'"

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

# parse_baseline <name>: the file on stdin as `count\t<module>\t<n>`,
# `approved\t<module>:<n>\t<url>` or `BAD\t<message>` rows.
parse_baseline() {
  tr -d '\r' | awk -v file="$1" '
    function bad(why) { print "BAD\t" file ":" NR ": " why ": " $0 }
    /^[[:space:]]*#/ { block = block " " $0; next }
    /^[[:space:]]*$/ { block = ""; next }
    {
      n = split($0, w, " ")
      row = ""
      if (n == 2 && w[2] ~ /^[0-9]+$/) row = "count\t" w[1] "\t" w[2]
      else if (n == 4 && w[1] == "approved" && w[2] == "raise" && w[3] ~ /^[A-Za-z_]+:[0-9]+$/) {
        if (w[4] ~ /^https:\/\/github\.com\/alplabai\/signex\/(issues|pull)\/[0-9]+(#issuecomment-[0-9]+)?$/) row = "approved\t" w[3] "\t" w[4]
        else { bad("needs an issue or comment URL on github.com/alplabai/signex"); block = ""; next }
      }
      if (row == "") bad("is not `<module> <count>` or `approved raise <module>:<count> <url>`")
      else if (!(block ~ /what:/ && block ~ /evidence:/ && block ~ /principle:/)) bad("needs a comment block above it with what:, evidence: and principle:")
      else print row
      block = ""
    }'
}
parsed="$(parse_baseline "$BASELINE" < "$BASELINE")"

status=0
fail() { printf 'Seam tab reads: FAIL — %s\n' "$*"; status=1; }
while IFS=$'\t' read -r _ msg; do fail "$msg"; done < <(grep '^BAD' <<<"$parsed" || true)
while IFS=$'\t' read -r kind m _; do
  [[ "$kind" == count ]] || continue
  [[ " $MODULES " == *" $m "* ]] || fail "$BASELINE names $m, which is no seam module ($MODULES)."
done <<<"$parsed"

# The tab readers: `impl DocumentState` fns whose body reads `self.tabs` or
# `self.active_tab`.
if ! readers_scan="$(ast-grep scan --json=stream --inline-rules "
id: tab-reader
language: rust
rule:
  all:
    - kind: identifier
    - inside:
        field: name
        kind: function_item
        all:
          - has:
              field: body
              has:
                stopBy: end
                kind: field_expression
                all:
                  - has: {field: value, kind: self}
                  - has: {field: field, regex: '^(tabs|active_tab)\$'}
          - inside:
              stopBy: end
              kind: impl_item
              has: {field: type, regex: '(^|::)DocumentState(<.*>)?\$'}$NOT_IN_TEST" "$APP")"; then
  echo "Seam tab reads: FAIL — ast-grep could not scan $APP for tab readers."
  exit 2
fi
readers="$(jq -r --arg tf "$TEST_FILE" 'select(.file | test($tf) | not) | .text' <<<"$readers_scan" | LC_ALL=C sort -u | paste -sd '|' -)"
reader_rule=""
if [[ -n "$readers" ]]; then
  reader_rule="
        - kind: call_expression
          has:
            field: function
            any:
              - kind: field_expression
                has: {field: field, regex: '^($readers)\$'}
              - kind: scoped_identifier
                all:
                  - has: {field: name, regex: '^($readers)\$'}
                  - has: {field: path, regex: '(^|::)(Self|DocumentState)\$'}"
fi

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
          inside: {kind: field_pattern}$reader_rule$NOT_IN_TEST" "$STATE/$m")"; then
    echo "Seam tab reads: FAIL — ast-grep could not scan $STATE/$m."
    exit 2
  fi
  uses="$(jq -r --arg tf "$TEST_FILE" '
    select(.file | test($tf) | not)
    | "\(.file):\(.range.start.line + 1):\(.range.start.column + 1): \(.text | split("\n")[0])"' <<<"$scan" | LC_ALL=C sort -u)"
  now="$(grep -c . <<<"$uses" || true)"
  base="$(awk -F'\t' -v m="$m" '$1 == "count" && $2 == m { print $3 }' <<<"$parsed" | tail -n 1)"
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

# Shrink-only against <ref>: no module's baseline above its baseline there,
# unless this change adds `approved raise <module>:<count> <url>` for it.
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
    verdicts="$({
      parse_baseline "$growth_ref:$BASELINE" <<<"$old" | awk -F'\t' '$1 != "BAD" { print "R\t" $0 }'
      awk -F'\t' '$1 != "BAD" { print "P\t" $0 }' <<<"$parsed"
    } | awk -F'\t' -v ref="$growth_ref" '
      $1 == "R" && $2 == "count" { was[$3] = $4 + 0; next }
      $1 == "R" && $2 == "approved" { rappr[$3 " " $4] = 1; next }
      $1 == "P" && $2 == "count" { now[$3] = $4 + 0; next }
      $1 == "P" && $2 == "approved" { if (!(($3 " " $4) in rappr)) fresh[$3] = $4; next }
      END {
        for (m in now) {
          if (now[m] <= was[m] + 0) continue
          key = m ":" now[m]
          if (key in fresh) { used[key] = 1; continue }
          print m " baseline grew from " was[m] + 0 " in " ref " to " now[m] "; the baselines only shrink (#2326 D11). A maintainer-approved raise adds `approved raise " key " <issue or comment url>` with its what:, evidence: and principle:."
        }
        for (k in fresh) if (!(k in used)) print "the baseline file has `approved raise " k " " fresh[k] "`, which names no raise against " ref "; delete it."
      }')"
    while IFS= read -r v; do
      [[ -z "$v" ]] && continue
      fail "$v"
    done <<<"$verdicts"
  fi
fi

if (( status )); then
  exit 1
fi
echo "Seam tab reads: OK — counts match $BASELINE."
