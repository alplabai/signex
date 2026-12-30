#!/usr/bin/env bash
#
# Wrapper call-site count (ADR-0006 "Consequences", #2704; the slice 6
# inventory, docs/architecture/adr-0006-command-inventory.md). From the
# inventory on, the production call sites of the edit-tail and load wrappers
# may only get fewer: each area of slice 6 moves its sites with its handlers
# and lowers this count in the same change.
#
# Two groups, two baselines, two totals that are never added:
#   - the slice 6 count, scripts/wrapper-call-sites-baseline.txt: the
#     edit-tail wrappers of scripts/sheet-change-wrappers.txt, with
#     `apply_engine_commands_reporting`, which only tests name now, and
#     `apply_engine_command_recording`, which is gone: their counts stay 0. And the four load
#     wrappers of scripts/document-load-wrappers.txt that end in slice 6
#     (`apply_loaded_schematic`, `attach_parked_schematic_tab`,
#     `sync_visible_document_from_active_tab`, `clear_schematic_ui_state`);
#   - the 5b/5c count, scripts/wrapper-call-sites-io-baseline.txt: the two load
#     wrappers left that end in slice 5b (`open_schematic_tab` and its behind
#     form, `restore_loaded`; slice 5c removed `install_reloaded_schematic`).
#     That slice removes them. The file only bounds them until then; it is a
#     visible number of its own and is not part of the slice 6 count.
# In both, a call of a public form or forwarding method counts toward the
# wrapper it ends in (`apply_engine_command` toward
# `apply_engine_command_recording`, `attach_parked_schematic_tab_behind` toward
# `attach_parked_schematic_tab`, and so on; the maps are FORMS and IO_FORMS
# below).
#
# A call site is a call expression whose callee is one of those names: a
# method call `x.name(..)`, a path call `Self::name(..)` / `Signex::name(..)`
# or a plain `name(..)`, each also with a turbofish (`x.name::<T>(..)`). One
# count per call. The name is the callee's identifier node in the syntax tree,
# never a re-reading of the call's text, so a comment or a line break between
# the name and `(`, a string that holds a call, and a call chained on another
# call change no count. The module of a `#[cfg(test)] mod name;` is read the
# same way. A call inside the body of one of
# the 26 functions left of the inventory (the wrappers, their forms and the 5b
# load wrappers), or of `apply_engine_commands_noticing`, is delegation inside
# the set and is not counted. Neither that name nor
# `apply_engine_command_noticing` (removed with #2704) has a function; both
# stay listed, so a new function of either name is counted at once.
#
# Each count must equal its line `<wrapper> <count>` in its baseline file:
# above it fails (map the new site in the inventory and route it to a catalog
# command instead), below it fails too, so the PR that removes a call lowers
# the baseline in the same change. The comment block right above each line
# says `what:`, `evidence:` and `principle:`.
#
# The baselines only shrink, and nothing raises them: no exception, no
# approval line. With `--no-growth <ref>`, a wrapper whose baseline is higher
# than in `<ref>`'s file fails (a wrapper the ref lacks is 0 there). A ref
# without the files passes only if it has no guard script either.
#
# Test code is left out: files named `tests.rs`, `tests_*.rs` or `*_tests.rs`,
# anything under a `tests/` or `*_tests/` folder, the file of a module declared
# `#[cfg(test)] mod name;`, and items under `#[cfg(test)]`. Comments do not
# count: ast-grep reads code nodes.
#
# Blind spots: a call inside a macro's token tree (`dbg!(..)`, `assert!(..)`)
# is not parsed; callees are matched by name, so another type's method with a
# wrapper's name counts too; a wrapper named as a value (a fn pointer) is not
# counted, and neither is a free-function wrapper imported under another name
# (`use path::name as other;`, then `other(..)`); a `#[cfg(test)]` module
# loaded through `#[path]` is found only if its file name is test-named; the
# inside-the-set exemption matches the
# enclosing function by name only, so a fn of any type named like one of those
# is exempt too. None occurs at e33264217.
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
BASELINE_IO="scripts/wrapper-call-sites-io-baseline.txt"
CRATES="crates"
# <wrapper>:<name>,<name>..: the names whose calls count toward the wrapper.
FORMS="
apply_engine_commands_reporting:apply_engine_commands_reporting,apply_engine_commands,apply_engine_commands_checked,apply_engine_commands_noticing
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
# The load wrappers that end in 5b: counted apart, never added to FORMS'.
IO_FORMS="
open_schematic_tab:open_schematic_tab,open_schematic_tab_behind
restore_loaded:restore_loaded"
TEST_FILE='(^|/)tests(_[A-Za-z0-9_]+)?\.rs$|_tests\.rs$|(^|/|_)tests/'

WRAPPERS="$(awk -F: 'NF { print $1 }' <<<"$FORMS" | paste -sd ' ' -)"
IO_WRAPPERS="$(awk -F: 'NF { print $1 }' <<<"$IO_FORMS" | paste -sd ' ' -)"
COUNTED="$(awk -F: 'NF { print $2 }' <<<"$FORMS"$'\n'"$IO_FORMS" | tr ',' '\n' | paste -sd '|' -)"
INSIDE_SET="$COUNTED"

cd "$ROOT"
for tool in ast-grep jq; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "Wrapper call sites: FAIL — $tool is not installed."
    exit 2
  fi
done
for file in "$BASELINE" "$BASELINE_IO"; do
  if [[ ! -f "$file" ]]; then
    echo "Wrapper call sites: FAIL — no $file under $ROOT."
    exit 2
  fi
done
if [[ ! -d "$CRATES" ]]; then
  echo "Wrapper call sites: FAIL — no $CRATES under $ROOT."
  exit 2
fi

# parse_baseline <name>: the file on stdin as `count\t<wrapper>\t<n>` or
# `BAD\t<message>` rows.
parse_baseline() {
  tr -d '\r' | awk -v file="$1" '
    function bad(why) { print "BAD\t" file ":" NR ": " why ": " $0 }
    /^[[:space:]]*#/ { block = block " " $0; next }
    /^[[:space:]]*$/ { block = ""; next }
    {
      n = split($0, w, " ")
      row = ""
      if (n == 2 && w[2] ~ /^[0-9]+$/) row = "count\t" w[1] "\t" w[2]
      if (row == "") bad("is not `<wrapper> <count>`")
      else if (!(block ~ /what:/ && block ~ /evidence:/ && block ~ /principle:/)) bad("needs a comment block above it with what:, evidence: and principle:")
      else print row
      block = ""
    }'
}

status=0
fail() { printf 'Wrapper call sites: FAIL — %s\n' "$*"; status=1; }

# The match is the callee's own name node, so its text is the name: nothing
# parses the call's text again. The callee is the `function` of a call
# expression, directly or under a turbofish (`generic_function`): a plain
# identifier, the `field` of a field expression (`x.name(..)`) or the `name`
# of a scoped path (`Self::name(..)`).
NAME_RE="'^($COUNTED)\$'"
CALL_FN="{kind: call_expression, field: function}"
TURBOFISH="{kind: generic_function, field: function, inside: $CALL_FN}"
if ! scan="$(ast-grep scan --json=stream --inline-rules "
id: wrapper-call
language: rust
rule:
  all:
    - any:
        - {kind: identifier, regex: $NAME_RE, inside: $CALL_FN}
        - {kind: identifier, regex: $NAME_RE, inside: $TURBOFISH}
        - kind: field_identifier
          regex: $NAME_RE
          inside: {kind: field_expression, field: field, inside: $CALL_FN}
        - kind: field_identifier
          regex: $NAME_RE
          inside: {kind: field_expression, field: field, inside: $TURBOFISH}
        - kind: identifier
          regex: $NAME_RE
          inside: {kind: scoped_identifier, field: name, inside: $CALL_FN}
        - kind: identifier
          regex: $NAME_RE
          inside: {kind: scoped_identifier, field: name, inside: $TURBOFISH}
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
  kind: identifier
  inside:
    kind: mod_item
    field: name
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
# (the match is the module's name node; a raw name `r#async` is the file async.rs)
test_mod_paths="$(jq -r '
  (.text | sub("^r#"; "")) as $n
  | (.file | sub("/[^/]+$"; "")) as $dir
  | (.file | capture("(?<b>[^/]+)\\.rs$") .b) as $b
  | (if ($b == "mod" or $b == "lib" or $b == "main") then $dir else "\($dir)/\($b)" end) as $base
  | "\($base)/\($n).rs", "\($base)/\($n)/"' <<<"$mods_scan" | LC_ALL=C sort -u)"

# One row per call: `<name>\t<file>:<line>:<col>: <first line>`.
calls="$(jq -r --arg tf "$TEST_FILE" '
  select(.file | test($tf) | not)
  | "\(.file)\t\(.text)\t\(.file):\(.range.start.line + 1):\(.range.start.column + 1): \(.lines | split("\n")[0] | sub("^\\s+"; ""))"' <<<"$scan" \
  | awk -F'\t' 'NR == FNR { if ($0 ~ /\/$/) dir[$0] = 1; else file[$0] = 1; next }
      { if ($1 in file) next
        for (d in dir) if (index($1, d) == 1) next
        print $2 "\t" $3 }' <(printf '%s\n' "$test_mod_paths") - \
  | LC_ALL=C sort -u)"

# check_group <baseline file> <wrappers> <forms>: each count against its line;
# the group's total lands in `group_total`.
group_total=0
check_group() {
  local file="$1" wrappers="$2" forms="$3" parsed kind w names re sites now base
  parsed="$(parse_baseline "$file" < "$file")"
  while IFS=$'\t' read -r _ msg; do fail "$msg"; done < <(grep '^BAD' <<<"$parsed" || true)
  while IFS=$'\t' read -r kind w _; do
    [[ "$kind" == count ]] || continue
    [[ " $wrappers " == *" $w "* ]] || fail "$file names $w, which is no counted wrapper ($wrappers)."
  done <<<"$parsed"
  group_total=0
  while IFS=: read -r w names; do
    [[ -z "$w" ]] && continue
    re="^($(tr ',' '|' <<<"$names"))"$'\t'
    sites="$(grep -E "$re" <<<"$calls" | cut -f2- || true)"
    now="$(grep -c . <<<"$sites" || true)"
    group_total=$((group_total + now))
    base="$(awk -F'\t' -v w="$w" '$1 == "count" && $2 == w { print $3 }' <<<"$parsed" | tail -n 1)"
    if [[ -z "$base" ]]; then
      fail "$file has no line for $w ($now call sites today)."
    elif (( now > base )); then
      fail "$w has $now call sites, above its baseline $base:"
      awk '{ print "    " $0 }' <<<"$sites"
      echo "  Map the new site in the slice 6 inventory and route it to a catalog command instead (#2704)."
    elif (( now < base )); then
      fail "$w has $now call sites, below its baseline $base. Lock in the gain:"
      echo "  set \`$w $now\` in $file and update its evidence."
    else
      printf 'Wrapper call sites: %-40s %3d\n' "$w" "$now"
    fi
  done <<<"$forms"
}

check_group "$BASELINE" "$WRAPPERS" "$FORMS"
total=$group_total
check_group "$BASELINE_IO" "$IO_WRAPPERS" "$IO_FORMS"
io_total=$group_total

# Shrink-only against <ref>: no wrapper's baseline above its baseline there.
# check_growth <baseline file>
check_growth() {
  local file="$1" old verdicts v
  if ! old="$(git show "$growth_ref:$file" 2>/dev/null)"; then
    # Only the change that adds the guard has a base without either file.
    if git cat-file -e "$growth_ref:scripts/check_wrapper_call_sites.sh" 2>/dev/null; then
      fail "--no-growth: $growth_ref has the guard but no $file."
    else
      echo "Wrapper call sites: $growth_ref has no wrapper call-site count yet; nothing to compare."
    fi
    return
  fi
  verdicts="$({
    parse_baseline "$growth_ref:$file" <<<"$old" | awk -F'\t' '$1 != "BAD" { print "R\t" $0 }'
    parse_baseline "$file" < "$file" | awk -F'\t' '$1 != "BAD" { print "P\t" $0 }'
  } | awk -F'\t' -v ref="$growth_ref" '
    $1 == "R" { was[$3] = $4 + 0; next }
    $1 == "P" { now[$3] = $4 + 0; next }
    END {
      for (w in now)
        if (now[w] > was[w] + 0)
          print w " baseline grew from " was[w] + 0 " in " ref " to " now[w] "; the baselines only shrink (#2704)."
    }')"
  while IFS= read -r v; do
    [[ -z "$v" ]] && continue
    fail "$v"
  done <<<"$verdicts"
}
if [[ -n "$growth_ref" ]]; then
  if ! git rev-parse -q --verify "$growth_ref^{commit}" >/dev/null; then
    fail "--no-growth: $growth_ref is no commit here."
  else
    check_growth "$BASELINE"
    check_growth "$BASELINE_IO"
  fi
fi

if (( status )); then
  exit 1
fi
echo "Wrapper call sites: OK — $total call sites, counts match $BASELINE."
echo "Wrapper call sites: 5b/5c load wrappers, counted apart and not in that total: $io_total, match $BASELINE_IO."
