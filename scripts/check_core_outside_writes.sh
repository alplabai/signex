#!/usr/bin/env bash
#
# Outside-write count (#2326 slice 4, decision D5 of 2026-11-28, ADR-0006
# "Stage C": "private to the core" means ownership). The fields slice 4a made
# core-bound live only on DocumentState; every write to them from outside the
# core is counted per field group, and the count reaches 0 at the end of
# slice 6. scripts/core-outside-writes.txt holds the scope and the baseline:
#
#   core <path>                    inside the core: a file, or a folder ending
#                                  in `/`, under which nothing is counted
#   test <path>                    a file or folder (ending in `/`) whose
#                                  module is mounted only under a test cfg: the
#                                  `mod <name>;` line in its parent file has
#                                  `#[cfg(test)]` or `#[cfg(all(test, ..))]`
#                                  (`test` a bare operand of the `all`, the
#                                  others may nest: the test-module guard's
#                                  test cfg, scripts/test-mod-cfg.yml)
#                                  among the attributes right above it, stacked
#                                  `#[allow(..)]` lines too (checked).
#                                  `cfg(any(test, ..))` is NOT test-only, it
#                                  builds in the other configs, and fails; the
#                                  one exception is `any(test, feature =
#                                  "__internal_tests")`, whose feature only the
#                                  crate's own dev-dependency turns on
#   stays <field>                  a DocumentState field slice 4 does not move,
#                                  not counted (`tabs`, `active_tab`: D11)
#   group <name> <count>           a field group and its exact count
#   field <group> <field>          a DocumentState field counted in that group
#   counted-method <group> <name>  a method outside `impl DocumentState` that
#                                  hands a core map out for writing; each call
#                                  of it outside the core counts in <group>
#   approved <kind> <subject> <url>  a maintainer's approval of one change
#                                  that `--no-growth` refuses otherwise (below)
#
# The comment block right above each line but `field` says `what:`,
# `evidence:` and `principle:`. Every field of `struct DocumentState` in
# crates/signex-app/src/app/state/mod.rs is a `field` or a `stays` line; a
# field the struct no longer has fails, and so does a new field no line
# classifies. Two groups take no fields: `whole_struct` counts a write to the
# whole `document_state`, which can reach every field, and `accessors` counts
# a call of a DocumentState accessor that hands out a `&mut`.
#
# Inside the core: the `core` paths, and an `impl DocumentState` block under
# crates/signex-app/src/app/state/ (where the struct lives). An `impl
# DocumentState` block anywhere else is outside: its writes to `self.<field>`
# count like any other, unless a `core` line names its file.
#
# A write, in signex-app production code outside the core
# (scripts/core-outside-writes.yml), is:
#   - an assignment, plain or compound, to `<..>.document_state.<field>` (or
#     `self.<field>` in an outside `impl DocumentState` block), any field,
#     index or parenthesis chain below it, or the whole `document_state`;
#   - a `&mut` of such a place: `let x = &mut ..`, a call argument (UFCS,
#     `std::mem::take` / `replace` / `swap`), `for x in &mut ..`;
#   - a method call on a field place whose method writes: a std one that takes
#     `&mut self` or writes through `&self` (insert, push, remove, entry,
#     take, replace, set, ..; STD_WRITES below), any name ending in `_mut`
#     (get_mut, iter_mut, values_mut, borrow_mut, ..), or the name of a
#     `&mut self` method of any impl in signex-app but `get`;
#   - a method call on the whole `document_state`: a std `&mut self` trait
#     method (WHOLE_WRITES) counts in `whole_struct`; an accessor (an `impl
#     DocumentState` fn whose return type holds a `&mut`, or any name ending
#     in `_mut`) counts in `accessors`, whose field the script cannot name; any
#     other DocumentState method is a core op, not a write;
#   - a call of a `counted-method` name (`x.name(..)`), or a path to it through
#     a type, in call or value position, under any alias (`Signex::name(..)`,
#     `Self::name(..)`, `App::name(..)`, `let g = Signex::name`,
#     `.map(Signex::name)`); a path through a module (`library_state::name`,
#     the free fns of library/state/row_editor.rs) is not one;
#   - in an outside `impl DocumentState` block, a call of `self.<m>(..)` where
#     `<m>` is an accessor or ends in `_mut` (counted in `accessors`), and a
#     `let <x> = self` alias (counted once in `whole_struct`), so the block
#     cannot launder writes through its own methods;
#   - a destructure of `Signex` or `Self` that binds `document_state` (but a
#     plain `ref` binding or `_`), counted in `whole_struct`.
# Each group's count must equal its baseline: above it fails (a new outside
# write: add a DocumentState method in the core instead), below it fails too,
# so the PR that removes a write lowers the baseline in the same change.
#
# The baselines and the scope only shrink (ADR-0006 slice 4). With
# `--no-growth <ref>`, against `<ref>`'s groups file, each of these fails:
# a group baseline above the ref's (a group the ref lacks is 0 there); a new
# `core`, `test` or `stays` line; a `counted-method` line the ref had and this
# change drops; a field the ref counts in one group and this change counts in
# another. The one way through is an `approved` line this change adds, naming
# exactly that change and an issue, comment or PR review on
# github.com/alplabai/signex where a maintainer approved it:
#   approved raise <group>:<count> <url>    the group's new baseline
#   approved core|test <path> <url>         the new scope line
#   approved stays <field> <url>            the new stays line
#   approved uncount <name> <url>           the dropped counted-method line
#   approved regroup <field>:<group> <url>  the field's new group
# An `approved` line the ref already has is never honoured again, so an old
# approval cannot pass a later change; it may stay or go, but it cannot
# change. A new `approved` line that names no change of this PR fails as
# stale. There is no other way to raise a count or widen the scope; an admin
# merge over this guard failing is not one. A ref without the groups file
# passes only if it has no guard script either.
#
# Test code is left out: files named `tests.rs`, `tests_*.rs` or `*_tests.rs`,
# anything under a `tests/` or `*_tests/` folder, the `test` paths, and items
# under `#[cfg(test)]`. Comments do not count: ast-grep reads code nodes.
#
# Blind spots: a write through a binding or a parameter (`let ds = &mut
# self.document_state; ds.x.push(..)`, `fn f(ds: &mut DocumentState)`) is
# counted once, at the `&mut`, not per write; so is a write through a `&mut`
# a method returned (`get_mut(..)`, `entry(..)`, an accessor). Methods are
# matched by name, not type: a read named like a `&mut self` method of some
# other type in the crate is counted, and a `&mut self` method named `get`
# (two exist today, on no DocumentState field type) is not. In an outside
# `impl DocumentState` block, a call of a `&mut self` method on `self` that is
# no accessor is not counted, only its field writes (the method's own body is
# counted where it is written); `let x = &mut *self` and a `self` passed as an
# argument are not seen. A counted method reached through a type alias whose
# name is lowercase, or a `<Signex>::name` qualified path, is not seen. Code
# inside a macro's token tree (`dbg!(..)`, `vec![..]`) is not parsed; a `ref
# mut` pattern over a place (`match x { Some(ref mut v) => .. }`) and a
# `*place = ..` write through a deref are not seen; an item under a cfg other
# than `#[cfg(test)]` is production. A field reached through a binding or a
# parameter that is not `<..>.document_state` (`ds.tabs`, `document_state.x`
# with no `self.` before it) is not seen at all.
#
# Usage: scripts/check_core_outside_writes.sh                    # check
#        scripts/check_core_outside_writes.sh --no-growth <ref>  # check, and nothing grows against <ref> (CI)
#        scripts/check_core_outside_writes.sh --list             # also list each write
# CORE_OUTSIDE_WRITES_ROOT=<dir> checks another tree (used by the controls).
set -euo pipefail

SCRIPTS="$(cd "$(dirname "$0")" && pwd)"
ROOT="${CORE_OUTSIDE_WRITES_ROOT:-$(cd "$SCRIPTS/.." && pwd)}"
RULE="$SCRIPTS/core-outside-writes.yml"
GROUPS_FILE="scripts/core-outside-writes.txt"
APP="crates/signex-app/src"
STATE_DIR="$APP/app/state/"
STATE="$APP/app/state/mod.rs"
TEST_FILE='(^|/)tests(_[A-Za-z0-9_]+)?\.rs$|_tests\.rs$|(^|/|_)tests/'

# std methods that write their receiver: `&mut self`, or a write through
# `&self` (Cell, RefCell, atomics).
STD_WRITES="insert remove push push_back push_front pop pop_back pop_front clear
  retain extend extend_from_slice drain truncate append entry take replace swap
  swap_remove sort sort_by sort_by_key sort_unstable sort_unstable_by
  sort_unstable_by_key dedup dedup_by dedup_by_key reverse split_off resize
  get_or_insert get_or_insert_with remove_entry extract_if try_insert set store
  fill rotate_left rotate_right reserve shrink_to_fit clone_from as_mut"
# std trait methods that take `&mut self` on the whole struct (a derive or a
# blanket impl, so no impl in the crate names them).
WHOLE_WRITES='^(clone_from|extend|as_mut|borrow_mut|deref_mut|index_mut|(add|sub|mul|div|rem|bitand|bitor|bitxor|shl|shr)_assign)$'

list=0 growth_ref=""
while (( $# )); do
  case "$1" in
    --list) list=1 ;;
    --no-growth)
      if [[ -z "${2:-}" ]]; then
        echo "Outside-write count: FAIL — --no-growth needs a git ref."
        exit 2
      fi
      growth_ref="$2"
      shift
      ;;
    *) echo "Outside-write count: FAIL — unknown argument $1."; exit 2 ;;
  esac
  shift
done

cd "$ROOT"
for tool in ast-grep jq; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "Outside-write count: FAIL — $tool is not installed."
    exit 2
  fi
done
for f in "$GROUPS_FILE" "$STATE"; do
  if [[ ! -f "$f" ]]; then
    echo "Outside-write count: FAIL — no $f under $ROOT."
    exit 2
  fi
done

# parse_groups <name>: the groups file on stdin as rows `core|test|stays\t<x>`,
# `group\t<name>\t<n>`, `field|counted\t<group>\t<x>`,
# `approved\t<kind>\t<subject>\t<url>`, or `BAD\t<message>`. A comment block
# is the run of `#` lines right above a line.
parse_groups() {
  tr -d '\r' | awk -v file="$1" '
    function bad(why) { print "BAD\t" file ":" NR ": " why ": " $0 }
    function why_ok() { return block ~ /what:/ && block ~ /evidence:/ && block ~ /principle:/ }
    /^[[:space:]]*#/ { block = block " " $0; next }
    /^[[:space:]]*$/ { block = ""; next }
    {
      n = split($0, w, " ")
      kind = w[1]
      row = ""
      if (kind == "field" && n == 3) { print "field\t" w[2] "\t" w[3]; block = ""; next }
      if ((kind == "core" || kind == "stays" || kind == "test") && n == 2) row = kind "\t" w[2]
      else if (kind == "group" && n == 3 && w[3] ~ /^[0-9]+$/) row = "group\t" w[2] "\t" w[3]
      else if (kind == "counted-method" && n == 3) row = "counted\t" w[2] "\t" w[3]
      else if (kind == "approved" && n == 4) {
        if (w[4] !~ /^https:\/\/github\.com\/alplabai\/signex\/(issues|pull)\/[0-9]+(#issuecomment-[0-9]+)?$/ &&
            w[4] !~ /^https:\/\/github\.com\/alplabai\/signex\/pull\/[0-9]+#pullrequestreview-[0-9]+$/) {
          bad("needs an issue, comment or review URL on github.com/alplabai/signex"); block = ""; next
        }
        if (!(w[2] ~ /^(core|test|stays|uncount)$/ && w[3] !~ /:/ ||
              w[2] == "raise" && w[3] ~ /^[A-Za-z_][A-Za-z0-9_]*:[0-9]+$/ ||
              w[2] == "regroup" && w[3] ~ /^[A-Za-z_][A-Za-z0-9_]*:[A-Za-z_][A-Za-z0-9_]*$/)) {
          bad("is not `approved raise <group>:<count>|core <path>|test <path>|stays <field>|uncount <name>|regroup <field>:<group> <url>`")
          block = ""; next
        }
        row = "approved\t" w[2] "\t" w[3] "\t" w[4]
      }
      if (row == "") bad("is not a `core`, `test`, `stays`, `group`, `field`, `counted-method` or `approved` line")
      else if (!why_ok()) bad("needs a comment block above it with what:, evidence: and principle:")
      else print row
      block = ""
    }'
}
parsed="$(parse_groups "$GROUPS_FILE" < "$GROUPS_FILE")"

status=0
fail() { printf 'Outside-write count: FAIL — %s\n' "$*"; status=1; }

# The test cfg is the test-module guard's `test-cfg` util (#3883), read from
# its rule file so the two guards cannot drift: `cfg(test)`, `cfg(all(..,
# test, ..))` with `test` a bare operand of the `all` (the others may nest),
# or `cfg(any(test, feature = "__internal_tests"))`, whose feature only the
# crate's own dev-dependency turns on.
TEST_CFG_UTIL="$(awk '/^  test-cfg:$/ { on = 1; print; next }
  on && /^  [A-Za-z0-9_-]+:/ { exit } on' "$SCRIPTS/test-mod-cfg.yml")"
if [[ -z "$TEST_CFG_UTIL" ]]; then
  echo "Outside-write count: FAIL — no test-cfg util in $SCRIPTS/test-mod-cfg.yml."
  exit 2
fi

# A `test` path: its `mod <name>;` in the parent file has a test cfg among
# the attributes right above it.
test_mounted() {
  local p="${1%/}" name dir parent found
  name="$(basename "$p" .rs)"
  dir="$(dirname "$p")"
  for parent in "$dir.rs" "$dir/mod.rs" "$dir/lib.rs" "$dir/main.rs"; do
    [[ -f "$parent" ]] || continue
    if ! found="$(ast-grep scan --json=compact --inline-rules "id: test-mounted
language: rust
utils:
$TEST_CFG_UTIL
rule:
  kind: mod_item
  has: {field: name, regex: '^$name\$'}
  not: {has: {field: body, kind: declaration_list}}
  follows:
    stopBy:
      not:
        any:
          - kind: attribute_item
          - kind: line_comment
          - kind: block_comment
    matches: test-cfg" "$parent")"; then
      echo "Outside-write count: FAIL — ast-grep could not read $parent."
      exit 2
    fi
    if [[ "$(jq length <<<"$found")" -gt 0 ]]; then
      return 0
    fi
  done
  return 1
}
while IFS=$'\t' read -r kind path; do
  [[ "$kind" == core || "$kind" == test ]] || continue
  if [[ ! -e "$path" ]]; then
    fail "$GROUPS_FILE names $kind path $path, which does not exist; delete its line."
  elif [[ "$kind" == test ]] && ! test_mounted "$path"; then
    fail "$GROUPS_FILE names test path $path, but its \`mod\` line in the parent file has no #[cfg(test)] or #[cfg(all(test, ..))] with test a bare operand of that all (e.g. #[cfg(all(test, not(windows)))]) in the attributes above it."
  fi
done <<<"$parsed"
# The paths whose writes are not counted: the core and the test-only modules.
skip_json="$(awk -F'\t' '$1 == "core" || $1 == "test" { print $2 }' <<<"$parsed" | jq -Rnc '[inputs | select(. != "")]')"

# The fields of `struct DocumentState`.
if ! decl="$(ast-grep scan --json=compact --inline-rules "
id: document-state-field
language: rust
rule:
  kind: field_declaration
  has: {field: name, pattern: \$N}
  inside:
    stopBy: end
    kind: struct_item
    has: {field: name, regex: '^DocumentState\$'}" "$STATE")"; then
  echo "Outside-write count: FAIL — ast-grep could not read DocumentState in $STATE."
  exit 2
fi
fields="$(jq -r '.[].metaVariables.single.N.text' <<<"$decl" | LC_ALL=C sort -u)"
if [[ -z "$fields" ]]; then
  echo "Outside-write count: FAIL — no \`struct DocumentState\` with fields in $STATE."
  exit 2
fi

# The `counted-method` calls, scanned with the rule file in one pass.
counted_names="$(awk -F'\t' '$1 == "counted" { print $3 }' <<<"$parsed" | LC_ALL=C sort -u | paste -sd '|' -)"
counted_rule=""
if [[ -n "$counted_names" ]]; then
  counted_rule="
---
id: counted-call
language: rust
rule:
  all:
    - kind: call_expression
    - has:
        field: function
        kind: field_expression
        has: {field: field, regex: '^($counted_names)\$', pattern: \$M}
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
            pattern: '#[cfg(test)]'
---
# A path to the method through a type, in call or value position, under any
# alias: \`Signex::name(..)\`, \`App::name(self, ..)\`, \`let g = Signex::name\`,
# \`.map(Signex::name)\`. A path ending in a module (\`library_state::name\`,
# \`crate::library::state::name\`: the free fns of library/state/row_editor.rs)
# is no method, and neither is a \`use\` of one.
id: counted-path
language: rust
rule:
  all:
    - kind: scoped_identifier
    - has: {field: name, regex: '^($counted_names)\$', pattern: \$M}
    - has: {field: path, regex: '(^|::)[A-Z][A-Za-z0-9_]*\$'}
    - not: {inside: {stopBy: end, kind: use_declaration}}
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
fi
# ast-grep's JSON carries each match's whole source lines (well over 100 MB
# here), so one jq pass slims it before bash holds it.
if ! scan="$(set -o pipefail; ast-grep scan --json=stream --inline-rules "$(< "$RULE")$counted_rule" "$APP" |
  jq -c '{ruleId, file, range: {start: .range.start},
          text: (.text | split("\n")[0]),
          metaVariables: {single: {M: {text: .metaVariables.single.M.text},
                                   PLACE: {text: .metaVariables.single.PLACE.text}}}}')"; then
  echo "Outside-write count: FAIL — ast-grep could not run $RULE on $APP."
  exit 2
fi

# The writing method names: the crate's `&mut self` methods but `get`, and the
# std ones; the DocumentState accessors.
names_json="$(jq -nc --arg std "$STD_WRITES" --arg tf "$TEST_FILE" '
  reduce (inputs | select(.ruleId == "mut-self-fn" or .ruleId == "state-mut-accessor")
                 | select(.file | test($tf) | not)) as $m
    ({w: ($std | [splits("\\s+")] | map(select(. != "")) | map({key: ., value: true}) | from_entries), a: {}};
     if $m.ruleId == "mut-self-fn" then (if $m.text != "get" then .w[$m.text] = true else . end)
     else .a[$m.text] = true end)' <<<"$scan")"

# `<kind>\t<key>\t<file>:<line>:<col>: <first line>` of each counted write:
# kind F (key: the field), W (whole_struct), A (accessors) or C (key: the
# counted-method name).
# The name and skip tables go in through files, not argv: they outgrew the
# kernel's argument limit ("jq: Argument list too long").
hits="$(jq -r --slurpfile nfile <(printf '%s' "$names_json") \
  --slurpfile skipfile <(printf '%s' "$skip_json") --arg tf "$TEST_FILE" \
  --arg whole "$WHOLE_WRITES" --arg state "$STATE_DIR" '
  $nfile[0] as $n | $skipfile[0] as $skip
  | select(.ruleId == "core-outside-write" or .ruleId == "counted-call" or .ruleId == "counted-path"
         or .ruleId == "self-launder")
  | select(.file | test($tf) | not)
  | .file as $f
  | select([$skip[] as $c | if ($c | endswith("/")) then ($f | startswith($c)) else $f == $c end] | any | not)
  | "\($f):\(.range.start.line + 1):\(.range.start.column + 1): \(.text | split("\n")[0] | sub("^\\s+"; ""))" as $where
  | (.metaVariables.single.M.text // "") as $m
  | if .ruleId == "counted-call" or .ruleId == "counted-path" then "C\t\($m)\t\($where)"
    elif .ruleId == "self-launder" then
      # Outside the core only: an `impl DocumentState` under app/state/ is the core.
      select($f | startswith($state) | not)
      | if $m == "" then "W\t\t\($where)"
        elif ($n.a[$m] // false) or ($m | endswith("_mut")) then "A\t\t\($where)"
        else empty end
    else
      (.metaVariables.single.PLACE.text // "") as $p
      | ($p | test("document_state")) as $doc
      | ([$p | match(if $doc then "document_state\\s*\\.\\s*([A-Za-z_][A-Za-z0-9_]*)" else "^self\\s*\\.\\s*([A-Za-z_][A-Za-z0-9_]*)" end)
          | .captures[0].string] | first // "") as $field
      # A `self.<field>` write in an `impl DocumentState` block under app/state/ is the core.
      | select($doc or ($f | startswith($state) | not))
      | if $m == "" then (if $field == "" then "W\t\t\($where)" else "F\t\($field)\t\($where)" end)
        elif $field != "" then (if ($n.w[$m] // false) or ($m | endswith("_mut")) then "F\t\($field)\t\($where)" else empty end)
        elif ($m | test($whole)) then "W\t\t\($where)"
        elif ($n.a[$m] // false) or ($m | endswith("_mut")) then "A\t\t\($where)"
        else empty end
    end' <<<"$scan" | LC_ALL=C sort -u)"

# The ref's groups file, for --no-growth.
ref_parsed=""
if [[ -n "$growth_ref" ]]; then
  if ! git rev-parse -q --verify "$growth_ref^{commit}" >/dev/null; then
    fail "--no-growth: $growth_ref is no commit here."
    growth_ref=""
  elif ! old="$(git show "$growth_ref:$GROUPS_FILE" 2>/dev/null)"; then
    # Only the change that adds the guard has a base without either file.
    if git cat-file -e "$growth_ref:scripts/check_core_outside_writes.sh" 2>/dev/null; then
      fail "--no-growth: $growth_ref has the guard but no $GROUPS_FILE."
    else
      echo "Outside-write count: $growth_ref has no outside-write count yet; nothing to compare."
    fi
    growth_ref=""
  else
    ref_parsed="$(parse_groups "$growth_ref:$GROUPS_FILE" <<<"$old" | grep -v '^BAD' || true)"
  fi
fi

# Classify, count, compare. Output: `FAIL\t<message>`, `LIST\t<line>`,
# `SUM\t<total>\t<groups>`.
prefix() { awk -v p="$1" 'NF { print p "\t" $0 }'; }
report="$({
  prefix P <<<"$parsed"
  prefix R <<<"$ref_parsed"
  prefix D <<<"$fields"
  prefix H <<<"$hits"
} | awk -F'\t' -v file="$GROUPS_FILE" -v ref="$growth_ref" '
  function fail(m) { print "FAIL\t" m }
  $1 == "P" && $2 == "BAD" { fail($3); next }
  $1 == "P" && $2 == "group" { if ($3 in base) fail(file " lists group " $3 " twice."); base[$3] = $4 + 0; next }
  $1 == "P" && $2 == "field" { nf++; fg[nf] = $3; fn[nf] = $4; next }
  $1 == "P" && $2 == "stays" { ns++; sn[ns] = $3; scope["stays " $3] = 1; next }
  $1 == "P" && ($2 == "core" || $2 == "test") { scope[$2 " " $3] = 1; next }
  $1 == "P" && $2 == "counted" {
    if ($4 in cm) fail(file " lists counted-method " $4 " twice.")
    cm[$4] = $3; next
  }
  $1 == "P" && $2 == "approved" { na++; ak[na] = $3 " " $4; aline[na] = $3 " " $4 " " $5; next }
  $1 == "R" && $2 == "group" { rbase[$3] = $4 + 0; next }
  $1 == "R" && $2 == "field" { rfield[$4] = $3; next }
  $1 == "R" && ($2 == "core" || $2 == "test") { rscope[$2 " " $3] = 1; next }
  $1 == "R" && $2 == "stays" { rscope["stays " $3] = 1; next }
  $1 == "R" && $2 == "counted" { rcm[$4] = 1; next }
  $1 == "R" && $2 == "approved" { rappr[$3 " " $4 " " $5] = 1; next }
  $1 == "D" && $2 != "" { is_field[$2] = 1; next }
  $1 == "H" { nh++; hk[nh] = $2; hkey[nh] = $3; hw[nh] = $4; next }
  END {
    fieldless["whole_struct"] = 1; fieldless["accessors"] = 1
    for (g in fieldless) if (!(g in base)) fail(file " has no `group " g " <count>` line.")
    for (i = 1; i <= nf; i++) {
      if (!(fg[i] in base)) fail(file " puts " fn[i] " in group " fg[i] ", which has no `group` line.")
      if (fg[i] in fieldless) fail(file " puts " fn[i] " in " fg[i] ", which takes no fields.")
      if (fn[i] in cls) fail(file " classifies " fn[i] " twice.")
      cls[fn[i]] = fg[i]
    }
    for (i = 1; i <= ns; i++) {
      if (sn[i] in cls) fail(file " classifies " sn[i] " twice.")
      cls[sn[i]] = ""
    }
    for (m in cm) if (!(cm[m] in base)) fail(file " counts " m " in group " cm[m] ", which has no `group` line.")
    for (f in is_field) if (!(f in cls)) fail("DocumentState." f " is in no group of " file "; add a `field` or a `stays` line.")
    for (f in cls) if (!(f in is_field)) fail(file " classifies " f ", which DocumentState no longer has; delete its line.")
    for (i = 1; i <= nh; i++) {
      if (hk[i] == "W") g = "whole_struct"
      else if (hk[i] == "A") g = "accessors"
      else if (hk[i] == "C") g = cm[hkey[i]]
      else if (!(hkey[i] in cls)) { fail(hw[i] " writes document_state." hkey[i] ", which no line of " file " classifies."); continue }
      else if (cls[hkey[i]] == "") continue
      else g = cls[hkey[i]]
      now[g]++; total++
      at[g] = at[g] "\\n    " hw[i]
      print "LIST\t" g "\t" hw[i]
    }
    for (g in base) {
      n = now[g] + 0
      if (n > base[g]) fail("group " g " has " n " outside writes, above its baseline " base[g] ":" at[g] "\\n  Write through a DocumentState method (the core) instead (#2326 D5).")
      else if (n < base[g]) fail("group " g " has " n " outside writes, below its baseline " base[g] ". Lock in the gain:\\n  set `group " g " " n "` in " file " and update its evidence.")
      groups++
    }
    if (ref != "") {
      # Only an `approved` line this change adds is honoured.
      for (i = 1; i <= na; i++) if (!(aline[i] in rappr)) fresh[ak[i]] = aline[i]
      for (g in base) if (base[g] > rbase[g] + 0) need("raise " g ":" base[g], "the baseline of group " g " grew from " rbase[g] + 0 " in " ref " to " base[g])
      for (s in scope) if (!(s in rscope)) need(s, "the scope line `" s "` is new against " ref)
      for (m in rcm) if (!(m in cm)) need("uncount " m, "the counted-method " m " that " ref " counts is dropped")
      for (f in rfield) if ((f in cls) && cls[f] != "" && cls[f] != rfield[f]) need("regroup " f ":" cls[f], "the field " f " moved from group " rfield[f] " in " ref " to " cls[f])
      for (k in fresh) if (!(k in used)) fail(file " has `approved " fresh[k] "`, which names no change against " ref "; delete it.")
    }
    print "SUM\t" total + 0 "\t" groups + 0
  }
  # need <approval key> <what changed>: the change passes only with a fresh
  # `approved <key> <url>` line.
  function need(key, what) {
    if (key in fresh) { used[key] = 1; return }
    fail(what "; the baselines and the scope only shrink (ADR-0006 slice 4). A maintainer-approved change adds `approved " key " <issue or comment url>` with its what:, evidence: and principle:.")
  }')"

if (( list )); then
  { grep '^LIST' <<<"$report" || true; } | cut -f2- | LC_ALL=C sort
fi
if grep -q '^FAIL' <<<"$report"; then
  status=1
  { grep '^FAIL' <<<"$report" || true; } | cut -f2- | LC_ALL=C sort | while IFS= read -r m; do
    printf 'Outside-write count: FAIL — %b\n' "$m"
  done
fi
if (( status )); then
  exit 1
fi
IFS=$'\t' read -r _ total groups < <(grep '^SUM' <<<"$report")
echo "Outside-write count: OK — $total outside writes in $groups groups match $GROUPS_FILE."
