#!/usr/bin/env bash
#
# Wrapper call-site count (ADR-0006 "Consequences", #2704; the slice 6
# inventory, docs/architecture/adr-0006-command-inventory.md). From the
# inventory on, the production call sites of the edit-tail and load wrappers
# that end in slice 6 may only get fewer: each area of slice 6 moves its sites
# with its handlers and lowers this count in the same change.
#
# Counted, per wrapper:
#   - the nine edit-tail wrappers of scripts/sheet-change-wrappers.txt and the
#     four load wrappers of scripts/document-load-wrappers.txt that end in
#     slice 6 (`apply_loaded_schematic`, `attach_parked_schematic_tab`,
#     `sync_visible_document_from_active_tab`, `clear_schematic_ui_state`);
#   - a call of a public form or forwarding method counts toward the wrapper it
#     ends in (`apply_engine_command` toward `apply_engine_command_recording`,
#     `attach_parked_schematic_tab_behind` toward
#     `attach_parked_schematic_tab`, and so on; the map is FORMS below).
# The three load wrappers that end in slices 5b and 5c (`open_schematic_tab`,
# `restore_loaded`, `install_reloaded_schematic`, and the behind form of the
# first) are left out: their own slices remove them.
#
# A call site is a call expression whose callee is one of those names: a
# method call `x.name(..)`, a path call `Self::name(..)` / `Signex::name(..)`
# or a plain `name(..)`. One count per call. A call inside the body of one of
# the 28 functions of the inventory (the wrappers, their forms and the 5b/5c
# load wrappers) is delegation inside the set and is not counted.
#
# Each count must equal its line `<wrapper> <count>` in
# scripts/wrapper-call-sites-baseline.txt: above it fails (map the new site in
# the inventory and route it to a catalog command instead), below it fails too,
# so the PR that removes a call lowers the baseline in the same change. The
# comment block right above each line says `what:`, `evidence:` and
# `principle:`.
#
# The baselines only shrink. With `--no-growth <ref>`, a wrapper whose baseline
# is higher than in `<ref>`'s file fails (a wrapper the ref lacks is 0 there),
# unless this change adds `approved raise <wrapper>:<count> <url>`, with <url>
# an issue or comment on github.com/alplabai/signex where a maintainer
# approved exactly that count. An `approved` line the ref already has is never
# honoured again; a new one that names no raise fails as stale. A ref without
# the file passes only if it has no guard script either.
#
# Test code is left out: files named `tests.rs`, `tests_*.rs` or `*_tests.rs`,
# anything under a `tests/` or `*_tests/` folder, the file of a module declared
# `#[cfg(test)] mod name;`, and items under `#[cfg(test)]`. Comments do not
# count: ast-grep reads code nodes.
#
# Blind spots: a call inside a macro's token tree (`dbg!(..)`, `assert!(..)`)
# is not parsed; callees are matched by name, so another type's method with a
# wrapper's name counts too; a wrapper named as a value (a fn pointer) is not
# counted; a `#[cfg(test)]` module loaded through `#[path]` is found only if
# its file name is test-named; a call is credited to the first counted name in
# its text, so a counted call whose receiver holds another counted call
# (`a.apply_engine_command(..).after_sheet_change(..)`) is credited to the
# inner call's wrapper (the total stays right); the inside-the-set exemption
# matches the enclosing function by name only, so a fn of any type named like
# one of the 28 is exempt too. Neither of the last two occurs at 9e6b02899.
#
# Usage: scripts/check_wrapper_call_sites.sh                    # check
#        scripts/check_wrapper_call_sites.sh --no-growth <ref>  # check, and no baseline above <ref>'s (CI)
# WRAPPER_CALL_SITES_ROOT=<dir> checks another tree (used by the controls).
set -euo pipefail

growth_ref=""
while (( $# )); do
  case "$1" in
    --no-growth)
      if [[ -z "${2:-}" ]]; then
        echo "Wrapper call sites: FAIL — --no-growth needs a git ref."
        exit 2
      fi
      growth_ref="$2"
      shift
      ;;
    *) echo "Wrapper call sites: FAIL — unknown argument $1."; exit 2 ;;
  esac
  shift
done

ROOT="${WRAPPER_CALL_SITES_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
BASELINE="scripts/wrapper-call-sites-baseline.txt"
CRATES="crates"
# <wrapper>:<name>,<name>..: the names whose calls count toward the wrapper.
FORMS="
apply_engine_commands_reporting:apply_engine_commands_reporting,apply_engine_commands,apply_engine_commands_checked
apply_engine_command_recording:apply_engine_command_recording,apply_engine_command,apply_engine_command_checked,apply_engine_command_reporting,apply_engine_command_unrecorded,apply_engine_command_noticing
finish_schematic_mutation:finish_schematic_mutation
apply_engine_step:apply_engine_step,apply_engine_undo,apply_engine_redo
mark_active_document_dirty:mark_active_document_dirty
execute_on_sheet:execute_on_sheet
step_sheet_on:step_sheet_on
after_sheet_change:after_sheet_change
refuse_if_read_only_at:refuse_if_read_only_at,refuse_if_active_read_only
apply_loaded_schematic:apply_loaded_schematic
attach_parked_schematic_tab:attach_parked_schematic_tab,attach_parked_schematic_tab_behind
sync_visible_document_from_active_tab:sync_visible_document_from_active_tab
clear_schematic_ui_state:clear_schematic_ui_state"
# Wrappers of the inventory left out of the count (they end in 5b / 5c).
LEFT_OUT="open_schematic_tab open_schematic_tab_behind restore_loaded install_reloaded_schematic"
TEST_FILE='(^|/)tests(_[A-Za-z0-9_]+)?\.rs$|_tests\.rs$|(^|/|_)tests/'

WRAPPERS="$(awk -F: 'NF { print $1 }' <<<"$FORMS" | paste -sd ' ' -)"
COUNTED="$(awk -F: 'NF { print $2 }' <<<"$FORMS" | tr ',' '\n' | paste -sd '|' -)"
INSIDE_SET="$COUNTED|$(tr ' ' '|' <<<"$LEFT_OUT")"

cd "$ROOT"
for tool in ast-grep jq; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "Wrapper call sites: FAIL — $tool is not installed."
    exit 2
  fi
done
if [[ ! -f "$BASELINE" ]]; then
  echo "Wrapper call sites: FAIL — no $BASELINE under $ROOT."
  exit 2
fi
if [[ ! -d "$CRATES" ]]; then
  echo "Wrapper call sites: FAIL — no $CRATES under $ROOT."
  exit 2
fi

# parse_baseline <name>: the file on stdin as `count\t<wrapper>\t<n>`,
# `approved\t<wrapper>:<n>\t<url>` or `BAD\t<message>` rows.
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
      if (row == "") bad("is not `<wrapper> <count>` or `approved raise <wrapper>:<count> <url>`")
      else if (!(block ~ /what:/ && block ~ /evidence:/ && block ~ /principle:/)) bad("needs a comment block above it with what:, evidence: and principle:")
      else print row
      block = ""
    }'
}
parsed="$(parse_baseline "$BASELINE" < "$BASELINE")"

status=0
fail() { printf 'Wrapper call sites: FAIL — %s\n' "$*"; status=1; }
while IFS=$'\t' read -r _ msg; do fail "$msg"; done < <(grep '^BAD' <<<"$parsed" || true)
while IFS=$'\t' read -r kind w _; do
  [[ "$kind" == count ]] || continue
  [[ " $WRAPPERS " == *" $w "* ]] || fail "$BASELINE names $w, which is no counted wrapper ($WRAPPERS)."
done <<<"$parsed"

if ! scan="$(ast-grep scan --json=stream --inline-rules "
id: wrapper-call
language: rust
rule:
  all:
    - kind: call_expression
    - has:
        field: function
        any:
          - kind: identifier
            regex: '^($COUNTED)\$'
          - kind: field_expression
            has: {field: field, regex: '^($COUNTED)\$'}
          - kind: scoped_identifier
            has: {field: name, regex: '^($COUNTED)\$'}
    - not:
        inside:
          stopBy: end
          kind: function_item
          has: {field: name, regex: '^($INSIDE_SET)\$'}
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
            pattern: '#[cfg(test)]'" "$CRATES")"; then
  echo "Wrapper call sites: FAIL — ast-grep could not scan $CRATES."
  exit 2
fi
# Files of modules declared `#[cfg(test)] mod name;` (`name.rs` or
# `name/mod.rs` beside the declaring file, under its own folder unless it is a
# mod.rs, lib.rs or main.rs) are test code too, whatever they are named.
if ! mods_scan="$(ast-grep scan --json=stream --inline-rules "
id: cfg-test-mod
language: rust
rule:
  kind: mod_item
  not: {has: {field: body, kind: declaration_list}}
  follows:
    stopBy:
      not:
        any:
          - kind: attribute_item
          - kind: line_comment
          - kind: block_comment
    pattern: '#[cfg(test)]'" "$CRATES")"; then
  echo "Wrapper call sites: FAIL — ast-grep could not scan $CRATES for test modules."
  exit 2
fi
test_mod_paths="$(jq -r '
  (.text | capture("mod\\s+(?<n>[A-Za-z0-9_]+)") .n) as $n
  | (.file | sub("/[^/]+$"; "")) as $dir
  | (.file | capture("(?<b>[^/]+)\\.rs$") .b) as $b
  | (if ($b == "mod" or $b == "lib" or $b == "main") then $dir else "\($dir)/\($b)" end) as $base
  | "\($base)/\($n).rs", "\($base)/\($n)/"' <<<"$mods_scan" | LC_ALL=C sort -u)"

# One row per call: `<name>\t<file>:<line>:<col>: <first line>`.
calls="$(jq -r --arg tf "$TEST_FILE" --arg names "$COUNTED" '
  select(.file | test($tf) | not)
  | (.text | capture("(?<![A-Za-z0-9_])(?<n>" + $names + ")\\s*\\(") .n) as $n
  | "\(.file)\t\($n)\t\(.file):\(.range.start.line + 1):\(.range.start.column + 1): \(.text | split("\n")[0])"' <<<"$scan" \
  | awk -F'\t' 'NR == FNR { if ($0 ~ /\/$/) dir[$0] = 1; else file[$0] = 1; next }
      { if ($1 in file) next
        for (d in dir) if (index($1, d) == 1) next
        print $2 "\t" $3 }' <(printf '%s\n' "$test_mod_paths") - \
  | LC_ALL=C sort -u)"

total=0
while IFS=: read -r w names; do
  [[ -z "$w" ]] && continue
  re="^($(tr ',' '|' <<<"$names"))"$'\t'
  sites="$(grep -E "$re" <<<"$calls" | cut -f2- || true)"
  now="$(grep -c . <<<"$sites" || true)"
  total=$((total + now))
  base="$(awk -F'\t' -v w="$w" '$1 == "count" && $2 == w { print $3 }' <<<"$parsed" | tail -n 1)"
  if [[ -z "$base" ]]; then
    fail "$BASELINE has no line for $w ($now call sites today)."
  elif (( now > base )); then
    fail "$w has $now call sites, above its baseline $base:"
    awk '{ print "    " $0 }' <<<"$sites"
    echo "  Map the new site in the slice 6 inventory and route it to a catalog command instead (#2704)."
  elif (( now < base )); then
    fail "$w has $now call sites, below its baseline $base. Lock in the gain:"
    echo "  set \`$w $now\` in $BASELINE and update its evidence."
  else
    printf 'Wrapper call sites: %-40s %3d\n' "$w" "$now"
  fi
done <<<"$FORMS"

# Shrink-only against <ref>: no wrapper's baseline above its baseline there,
# unless this change adds `approved raise <wrapper>:<count> <url>` for it.
if [[ -n "$growth_ref" ]]; then
  if ! git rev-parse -q --verify "$growth_ref^{commit}" >/dev/null; then
    fail "--no-growth: $growth_ref is no commit here."
  elif ! old="$(git show "$growth_ref:$BASELINE" 2>/dev/null)"; then
    # Only the change that adds the guard has a base without either file.
    if git cat-file -e "$growth_ref:scripts/check_wrapper_call_sites.sh" 2>/dev/null; then
      fail "--no-growth: $growth_ref has the guard but no $BASELINE."
    else
      echo "Wrapper call sites: $growth_ref has no wrapper call-site count yet; nothing to compare."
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
        for (w in now) {
          if (now[w] <= was[w] + 0) continue
          key = w ":" now[w]
          if (key in fresh) { used[key] = 1; continue }
          print w " baseline grew from " was[w] + 0 " in " ref " to " now[w] "; the baselines only shrink (#2704). A maintainer-approved raise adds `approved raise " key " <issue or comment url>` with its what:, evidence: and principle:."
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
echo "Wrapper call sites: OK — $total call sites, counts match $BASELINE."
