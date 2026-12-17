#!/usr/bin/env bash
#
# Controls for scripts/check_panic_sites.sh. Canned clippy JSON over small
# Rust files (the enclosing items come from ast-grep), baseline edits against
# a base commit, and real clippy runs on a one-crate workspace for the rules
# only a compiler can show (#[allow] and #[expect] hide nothing, an unlisted
# feature fails). A gate never shown a violation can go dead and still say
# "OK".
#
# Usage: scripts/test_check_panic_sites.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_panic_sites.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0
T=$'\t'
A=src/a.rs
B=src/b.rs
DONE='{"reason":"build-finished","success":true}'
# Line 2 is in m, 4 in m::S::a, 5 in m::S::b, 8 in top, 9 in W::c.
RUST='mod m {
    struct S;
    impl S {
        fn a(x: Option<u8>) -> u8 { x.expect("a") }
        fn b(x: Option<u8>) -> u8 { x.expect("b") }
    }
}
fn top() -> ! { unreachable!() }
impl<T> Tr for crate::W<T> { fn c() { std::process::exit(2) } }'

note() { echo "FAIL  $1"; failures=$((failures + 1)); }

# hit <lint> <file> <line> <source text> [column]: one clippy diagnostic.
hit() {
  jq -cn --arg lint "clippy::$1" --arg file "$2" --argjson line "$3" --arg text "    $4" \
    --argjson col "${5:-5}" \
    '{reason: "compiler-message", message: {level: "warning", code: {code: $lint},
      spans: [{is_primary: true, file_name: $file, line_start: $line, column_start: $col,
               text: [{text: $text}]}]}}'
}

# expect <name> <exit> <tree> [gate args]; CLIPPY_JSON='' runs real clippy.
expect() {
  local name="$1" want="$2" tree="$3" status=0
  shift 3
  PANIC_SITES_ROOT="$tree" PANIC_SITES_CLIPPY_JSON="${CLIPPY_JSON-$tree/clippy.json}" \
    bash "$GATE" "$@" >"$tree/out" 2>&1 || status=$?
  if [[ $status -ne $want ]]; then
    note "$name — expected exit $want, gate exit $status"
    sed 's/^/        /' "$tree/out"
  else
    echo "ok    $name"
  fi
}

# says <name> <tree> <text>: the last run's output holds <text>.
says() {
  if grep -qF -- "$3" "$2/out"; then echo "ok    $1"; else note "$1 — output lacks: $3"; fi
}

# tree <name> <baseline lines> <clippy JSON lines>: a tree; echoes its path.
tree() {
  local dir="$TMP/$1"
  mkdir -p "$dir/scripts" "$dir/src"
  printf '%s\n' "$RUST" > "$dir/$A"
  printf '%s\n' "$RUST" > "$dir/$B"
  printf '# header\n%s\n' "$2" > "$dir/scripts/panic-sites-baseline.txt"
  printf '%s\n%s\n' "$3" "$DONE" > "$dir/clippy.json"
  echo "$dir"
}

# --- check mode: clippy's sites must equal the baseline --------------------

a1="expect_used${T}$A${T}m::S::a${T}x.expect(\"a\")"
b1="expect_used${T}$A${T}m::S::b${T}x.expect(\"b\")"
expect same_sites 0 "$(tree same "$a1" "$(hit expect_used $A 4 'x.expect("a")')")"
t="$(tree shift "$a1" "$(hit expect_used $A 5 'x.expect("a")')")"
printf '\n%s\n' "$RUST" > "$t/$A"
expect line_shift_is_no_change 0 "$t"
expect new_site 1 "$(tree new "$a1" "$(hit expect_used $A 4 'x.expect("a")')
$(hit unreachable $A 8 'unreachable!()')")"
expect duplicate_of_listed_site 1 "$(tree dup "$a1" "$(hit expect_used $A 4 'x.expect("a")')
$(hit expect_used $A 4 'x.expect("a")' 40)")"
expect one_site_in_two_targets_counts_once 0 "$(tree twice "$a1" "$(hit expect_used $A 4 'x.expect("a")')
$(hit expect_used $A 4 'x.expect("a")')")"
t="$(tree removed "$a1" '')"
expect removed_site_still_listed 1 "$t"
says removed_site_says_shrink "$t" 'run --generate; the baseline must shrink in this PR'
expect same_text_other_fn 1 "$(tree otherfn "$a1" "$(hit expect_used $A 5 'x.expect("a")')")"
expect same_total_other_fn 1 "$(tree swapfn "$a1" "$(hit expect_used $A 5 'x.expect("b")')")"
expect same_total_other_file 1 "$(tree swapfile "$a1" "$(hit expect_used $B 4 'x.expect("a")')")"
t="$(tree deny "$a1" "$(hit expect_used $A 4 'x.expect("a")')
$(hit unwrap_used $A 5 'x.unwrap()')")"
expect denied_lint 1 "$t"
says denied_lint_named "$t" "unwrap_used  $A:5"
t="$(tree broken '' '')"
printf '{"reason":"build-finished","success":false}\n' > "$t/clippy.json"
expect build_failure_is_no_pass 2 "$t"
expect unreadable_json_is_no_pass 2 "$(tree garbled '' '{"reason":')"
expect three_field_baseline_is_malformed 2 "$(tree malformed "expect_used${T}$A${T}x.expect(\"a\")" '')"
t="$(tree generate '' "$(hit expect_used $A 4 'x.expect("a")')
$(hit unreachable $A 8 'unreachable!()')
$(hit exit $A 9 'impl<T> Tr for crate::W<T> { fn c() { std::process::exit(2) } }' 40)
$(hit allow_attributes_without_reason $A 2 'struct S;')")"
expect generate 0 "$t" --generate
for want in "$a1" "unreachable${T}$A${T}top${T}" "exit${T}$A${T}W::c${T}" "allow_attributes_without_reason${T}$A${T}m${T}"; do
  if grep -qF -- "$want" "$t/scripts/panic-sites-baseline.txt"; then
    echo "ok    item_path ${want//$T/ }"
  else
    note "item_path — baseline lacks: ${want//$T/ }"
  fi
done
expect generated_baseline_checks 0 "$t"

# --- base-ref mode: the baseline file against the base's copy --------------

# base_case <name> <exit> <base baseline lines> <head baseline lines>
base_case() {
  local dir="$TMP/base_$1"
  mkdir -p "$dir/scripts"
  git -C "$dir" init -q
  printf '# header\n%s\n' "$3" > "$dir/scripts/panic-sites-baseline.txt"
  git -C "$dir" add -A
  git -C "$dir" -c user.name=t -c user.email=t@t commit -qm base
  printf '# header\n%s\n' "$4" > "$dir/scripts/panic-sites-baseline.txt"
  expect "base_ref_$1" "$2" "$dir" --base-ref HEAD
}

a1e="expect_used${T}$A${T}m::S::a${T}x.expect(\"edited\")"
c1="expect_used${T}$B${T}m::S::a${T}x.expect(\"a\")"
u1="unreachable${T}$A${T}m::S::a${T}unreachable!()"
base_case unchanged 0 "$a1" "$a1"
base_case removed_only 0 "$a1
$c1" "$c1"
base_case new_site 1 "$a1" "$a1
$b1"
base_case duplicate_added 1 "$a1" "$a1
$a1"
GITHUB_STEP_SUMMARY="$TMP/summary.md" base_case same_fn_edit 0 "$a1" "$a1e"
says same_fn_edit_is_moved "$TMP/base_same_fn_edit" 'moved, review'
if grep -qF 'moved, review' "$TMP/summary.md" 2>/dev/null; then
  echo "ok    same_fn_edit_in_job_summary"
else
  note "same_fn_edit_in_job_summary"
fi
base_case remove_fn_a_add_fn_b 1 "$a1" "$b1"
base_case other_file_swap 1 "$a1" "$c1"
base_case other_lint_swap 1 "$a1" "$u1"
base_case same_total_new_site 1 "$a1
$c1" "$a1
$b1"

t="$TMP/base_missing"
mkdir -p "$t/scripts"
git -C "$t" init -q
git -C "$t" -c user.name=t -c user.email=t@t commit -q --allow-empty -m base
printf '%s\n' "$a1" > "$t/scripts/panic-sites-baseline.txt"
expect base_ref_without_baseline 0 "$t" --base-ref HEAD
expect base_ref_unknown 2 "$t" --base-ref no-such-ref

# --- real clippy on a one-crate workspace -----------------------------------

crate="$TMP/crate"
mkdir -p "$crate/src" "$crate/scripts"
cp "$ROOT/rust-toolchain.toml" "$crate/"
printf '[package]\nname = "fixture"\nversion = "0.1.0"\nedition = "2024"\n\n[workspace]\n' > "$crate/Cargo.toml"
printf 'version = 4\n\n[[package]]\nname = "fixture"\nversion = "0.1.0"\n' > "$crate/Cargo.lock"
printf '# <production|excluded> <crate>/<feature>\n' > "$crate/scripts/panic-sites-features.txt"
printf '# header\n' > "$crate/scripts/panic-sites-baseline.txt"
printf '%s\n' '#[expect(clippy::expect_used, reason = "fixture")]' \
  'pub fn expected(x: Option<u8>) -> u8 {' '    x.expect("x")' '}' > "$crate/src/lib.rs"
export CARGO_TARGET_DIR="$TMP/target"
CLIPPY_JSON='' expect expect_attr_does_not_hide 1 "$crate"
says expect_attr_site_listed "$crate" "expect_used${T}src/lib.rs${T}expected${T}"
printf '%s\n' '#[allow(clippy::unwrap_used)]' 'pub fn allowed(x: Option<u8>) -> u8 {' \
  '    x.unwrap()' '}' > "$crate/src/lib.rs"
CLIPPY_JSON='' expect allow_attr_does_not_hide_a_denied_lint 1 "$crate"
says allow_attr_unwrap_named "$crate" 'unwrap_used  src/lib.rs:3'
printf '\n[features]\nextra = []\n' >> "$crate/Cargo.toml"
CLIPPY_JSON='' expect unlisted_feature 1 "$crate"
says unlisted_feature_named "$crate" 'fixture/extra'
printf 'excluded fixture/extra\nproduction fixture/gone\n' >> "$crate/scripts/panic-sites-features.txt"
CLIPPY_JSON='' expect stale_feature 1 "$crate"

if [[ $failures -gt 0 ]]; then
  echo "test_check_panic_sites: $failures control(s) failed"
  exit 1
fi
echo "test_check_panic_sites: all controls passed"
