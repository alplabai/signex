#!/usr/bin/env bash
#
# Outside-write count (#2326 slice 4, decision D5 of 2026-11-28, ADR-0006
# "Stage C": "private to the core" means ownership). The fields slice 4a made
# core-bound live only on DocumentState; every write to them from outside the
# core is counted per field group, and the count reaches 0 at the end of
# slice 6. scripts/core-outside-writes.txt holds the scope and the baseline:
#
#   core <path>              inside the core: a file, or a folder ending in
#                            `/`, under which nothing is counted
#   group <name> <count>     a field group and its exact count
#   field <group> <field>    a DocumentState field counted in that group
#   stays <field>            a DocumentState field slice 4 does not move,
#                            not counted (`tabs`, `active_tab`: slice 6, D11)
#   test <path>              a file or folder (ending in `/`) whose module is
#                            mounted only under a test cfg (`#[cfg(test)]` or
#                            `#[cfg(any(test, ..))]` on its `mod` line in
#                            another file), so it is test code
#
# The comment block right above each `core`, `group`, `stays` and `test` line says
# `what:`, `evidence:` and `principle:`. Every field of `struct DocumentState`
# in crates/signex-app/src/app/state/mod.rs is a `field` or a `stays` line; a
# field the struct no longer has fails, and so does a new field no line
# classifies. The group `whole_struct` has no fields: it counts a write to the
# whole `document_state`, which can reach every field.
#
# A write, in signex-app production code outside the core and outside an
# `impl DocumentState` block (scripts/core-outside-writes.yml), is:
#   - an assignment, plain or compound, to `<..>.document_state.<field>` or
#     any field, index or parenthesis chain below it, or to the whole field;
#   - a `&mut` of such a place: `let x = &mut ..`, a call argument (UFCS,
#     `std::mem::take` / `replace` / `swap`), `for x in &mut ..`;
#   - a method call on such a place whose method writes: a std one that takes
#     `&mut self` or writes through `&self` (insert, push, remove, entry,
#     take, replace, set, ..; STD_WRITES below), any name ending in `_mut`
#     (get_mut, iter_mut, values_mut, borrow_mut, ..), or the name of a
#     `&mut self` method of any impl in signex-app but `get` (see the blind
#     spots). On the whole `document_state` only the std trait methods in
#     WHOLE_WRITES count: a DocumentState method is a core op, not a write;
#   - a destructure of `Signex` or `Self` that binds `document_state` (but a
#     plain `ref` binding or `_`), counted in `whole_struct`.
# Each group's count must equal its baseline: above it fails (a new outside
# write: add a DocumentState method in the core instead), below it fails too,
# so the PR that removes a write lowers the baseline in the same change. The
# baselines only shrink (ADR-0006 slice 4): with `--no-growth <ref>`, a group
# whose baseline is higher than in `<ref>`'s groups file fails, and a group
# `<ref>` lacks counts as 0 there (a `<ref>` without the file passes only if
# it has no guard script either).
#
# Test code is left out: files named `tests.rs`, `tests_*.rs` or `*_tests.rs`,
# anything under a `tests/` or `*_tests/` folder, and items under
# `#[cfg(test)]`. Comments do not count: ast-grep reads code nodes.
#
# Blind spots: a write through a binding or a parameter (`let ds = &mut
# self.document_state; ds.x.push(..)`, `fn f(ds: &mut DocumentState)`) is
# counted once, at the `&mut`, not per write; so is a write through a `&mut`
# a method returned (`get_mut(..)`, `entry(..)`, `last_mut()`). Methods are
# matched by name, not type: a read named like a `&mut self` method of some
# other type in the crate is counted, and a `&mut self` method named `get`
# (two exist today, on no DocumentState field type) is not. Code inside a
# macro's token tree (`dbg!(..)`, `vec![..]`) is not parsed; a `ref mut`
# pattern over a place (`match x { Some(ref mut v) => .. }`) and a
# `*place = ..` write through a deref are not seen; an item under a cfg other
# than `#[cfg(test)]` is production. A field reached through a binding or a
# parameter that is not `<..>.document_state` (`ds.tabs`, `document_state.x`
# with no `self.` before it) is not seen at all.
#
# Usage: scripts/check_core_outside_writes.sh                    # check
#        scripts/check_core_outside_writes.sh --no-growth <ref>  # check, and no baseline above <ref>'s (CI)
#        scripts/check_core_outside_writes.sh --list             # also list each write
# CORE_OUTSIDE_WRITES_ROOT=<dir> checks another tree (used by the controls).
set -euo pipefail

SCRIPTS="$(cd "$(dirname "$0")" && pwd)"
ROOT="${CORE_OUTSIDE_WRITES_ROOT:-$(cd "$SCRIPTS/.." && pwd)}"
RULE="$SCRIPTS/core-outside-writes.yml"
GROUPS_FILE="scripts/core-outside-writes.txt"
APP="crates/signex-app/src"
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

# The groups file: `core|group|field|stays\t..` rows, or `BAD\t<message>`. A
# comment block is the run of `#` lines right above a line.
parsed="$(tr -d '\r' < "$GROUPS_FILE" | awk -v file="$GROUPS_FILE" '
  function bad(why) { print "BAD\t" file ":" NR ": " why ": " $0 }
  function why_ok() { return block ~ /what:/ && block ~ /evidence:/ && block ~ /principle:/ }
  /^[[:space:]]*#/ { block = block " " $0; next }
  /^[[:space:]]*$/ { block = ""; next }
  {
    n = split($0, w, " ")
    kind = w[1]
    if (kind == "field" && n == 3) { print "field\t" w[2] "\t" w[3]; next }
    if ((kind == "core" || kind == "stays" || kind == "test") && n == 2 || kind == "group" && n == 3 && w[3] ~ /^[0-9]+$/) {
      if (!why_ok()) bad("needs a comment block above it with what:, evidence: and principle:")
      else if (kind == "group") print "group\t" w[2] "\t" w[3]
      else print kind "\t" w[2]
      block = ""
      next
    }
    bad("is not `core <path>`, `test <path>`, `group <name> <count>`, `field <group> <field>` or `stays <field>`")
    block = ""
  }')"

status=0
while IFS=$'\t' read -r kind path; do
  if [[ ( "$kind" == core || "$kind" == test ) && ! -e "$path" ]]; then
    echo "Outside-write count: FAIL — $GROUPS_FILE names $kind path $path, which does not exist; delete its line."
    status=1
  fi
done <<<"$parsed"
# The paths whose writes are not counted: the core and the test-only modules.
core_json="$(awk -F'\t' '$1 == "core" || $1 == "test" { print $2 }' <<<"$parsed" | jq -Rnc '[inputs | select(. != "")]')"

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

# The names of the `&mut self` methods of every impl in the crate's
# production files, but `get` (see the blind spots), and the std writes.
if ! mut_decls="$(ast-grep scan --json=compact --inline-rules "
id: mut-fn
language: rust
rule:
  kind: function_item
  has: {field: name, pattern: \$N}
  all:
    - has:
        field: parameters
        has:
          kind: self_parameter
          regex: '^&.*\\bmut\\s+self\$'
    - inside: {kind: impl_item, stopBy: end}" "$APP")"; then
  echo "Outside-write count: FAIL — ast-grep could not list the \`&mut self\` methods in $APP."
  exit 2
fi
writes_json="$(jq -c --arg std "$STD_WRITES" --arg tf "$TEST_FILE" '
  [.[] | select(.file | test($tf) | not) | .metaVariables.single.N.text | select(. != "get")]
  + ($std | [splits("\\s+")] | map(select(. != "")))
  | map({key: ., value: true}) | from_entries' <<<"$mut_decls")"

if ! scan="$(ast-grep scan --rule "$RULE" --json=stream "$APP")"; then
  echo "Outside-write count: FAIL — ast-grep could not run $RULE on $APP."
  exit 2
fi
# `<field or empty>\t<file>:<line>: <first line>` of each counted write.
hits="$(jq -r --argjson w "$writes_json" --argjson core "$core_json" --arg tf "$TEST_FILE" --arg whole "$WHOLE_WRITES" '
  select(.file | test($tf) | not)
  | .file as $f
  | select([$core[] as $c | if ($c | endswith("/")) then ($f | startswith($c)) else $f == $c end] | any | not)
  | (.metaVariables.single.PLACE.text // "") as $p
  | (.metaVariables.single.M.text // "") as $m
  | ([$p | match("document_state\\s*\\.\\s*([A-Za-z_][A-Za-z0-9_]*)") | .captures[0].string] | first // "") as $field
  | select($m == ""
      or ($field == "" and ($m | test($whole)))
      or ($field != "" and (($w[$m] // false) or ($m | endswith("_mut")))))
  | "\($field)\t\($f):\(.range.start.line + 1): \(.text | split("\n")[0] | sub("^\\s+"; ""))"' <<<"$scan" | LC_ALL=C sort -u)"

# Classify, count and compare. Output: `FAIL\t<message>`, `LIST\t<line>`,
# `SUM\t<total>\t<groups>`.
prefix() { awk -v p="$1" 'NF { print p "\t" $0 }'; }
report="$({
  prefix P <<<"$parsed"
  prefix D <<<"$fields"
  prefix H <<<"$hits"
} | awk -F'\t' -v file="$GROUPS_FILE" -v whole=whole_struct '
  function fail(m) { print "FAIL\t" m }
  $1 == "P" && $2 == "BAD" { fail($3); next }
  $1 == "P" && $2 == "group" {
    if ($3 in base) fail(file " lists group " $3 " twice.")
    base[$3] = $4 + 0; next
  }
  $1 == "P" && $2 == "field" { nf++; fg[nf] = $3; fn[nf] = $4; next }
  $1 == "P" && $2 == "stays" { ns++; sn[ns] = $3; next }
  $1 == "D" && $2 != "" { is_field[$2] = 1; next }
  $1 == "H" && NF >= 3 { nh++; hf[nh] = $2; hw[nh] = $3; next }
  END {
    if (!(whole in base)) fail(file " has no `group " whole " <count>` line.")
    for (i = 1; i <= nf; i++) {
      if (!(fg[i] in base)) fail(file " puts " fn[i] " in group " fg[i] ", which has no `group` line.")
      if (fg[i] == whole) fail(file " puts " fn[i] " in " whole ", which takes no fields.")
      if (fn[i] in cls) fail(file " classifies " fn[i] " twice.")
      cls[fn[i]] = fg[i]
    }
    for (i = 1; i <= ns; i++) {
      if (sn[i] in cls) fail(file " classifies " sn[i] " twice.")
      cls[sn[i]] = ""
    }
    for (f in is_field) if (!(f in cls)) fail("DocumentState." f " is in no group of " file "; add a `field` or a `stays` line.")
    for (f in cls) if (!(f in is_field)) fail(file " classifies " f ", which DocumentState no longer has; delete its line.")
    for (i = 1; i <= nh; i++) {
      f = hf[i]
      if (f == "") g = whole
      else if (!(f in cls)) { fail(hw[i] " writes document_state." f ", which no line of " file " classifies."); continue }
      else if (cls[f] == "") continue
      else g = cls[f]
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
    print "SUM\t" total + 0 "\t" groups + 0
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

# Shrink-only against <ref>: no group's baseline above its baseline there.
if [[ -n "$growth_ref" ]]; then
  if ! git rev-parse -q --verify "$growth_ref^{commit}" >/dev/null; then
    echo "Outside-write count: FAIL — --no-growth: $growth_ref is no commit here."
    status=1
  elif ! old="$(git show "$growth_ref:$GROUPS_FILE" 2>/dev/null)"; then
    # Only the change that adds the guard has a base without either file.
    if git cat-file -e "$growth_ref:scripts/check_core_outside_writes.sh" 2>/dev/null; then
      echo "Outside-write count: FAIL — --no-growth: $growth_ref has the guard but no $GROUPS_FILE."
      status=1
    else
      echo "Outside-write count: $growth_ref has no outside-write count yet; nothing to compare."
    fi
  else
    grown="$({
      tr -d '\r' <<<"$old" | awk '$1 == "group" && NF >= 3 { print "O\t" $2 "\t" $3 }'
      awk -F'\t' '$1 == "group" { print "N\t" $2 "\t" $3 }' <<<"$parsed"
    } | awk -F'\t' '
      $1 == "O" { was[$2] = $3 + 0; next }
      $1 == "N" && $3 + 0 > was[$2] + 0 { print $2 "\t" was[$2] + 0 "\t" $3 }')"
    while IFS=$'\t' read -r g was now_base; do
      [[ -z "$g" ]] && continue
      echo "Outside-write count: FAIL — group $g's baseline grew from $was in $growth_ref to $now_base."
      echo "  The baselines only shrink (ADR-0006 slice 4): write through a DocumentState method instead."
      status=1
    done <<<"$grown"
  fi
fi

if (( status )); then
  exit 1
fi
IFS=$'\t' read -r _ total groups < <(grep '^SUM' <<<"$report")
echo "Outside-write count: OK — $total outside writes in $groups groups match $GROUPS_FILE."
