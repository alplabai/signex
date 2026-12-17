#!/usr/bin/env bash
#
# Controls for scripts/check_panic_sites.sh. Canned clippy JSON over small
# Rust files (the enclosing items and macro bodies come from ast-grep),
# baseline edits against a base commit, and real clippy runs on a one-crate
# workspace for the rules only a compiler can show (#[allow] and #[expect]
# hide nothing, a local macro body is read, an unlisted feature fails). A
# gate never shown a violation can go dead and still say "OK".
#
# Usage: scripts/test_check_panic_sites.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_panic_sites.sh"
TMP="$(cd "$(mktemp -d)" && pwd -P)"
trap 'rm -rf "$TMP"' EXIT
failures=0
T=$'\t'
A=src/a.rs
B=src/b.rs
DONE='{"reason":"build-finished","success":true}'
# Items by line: 4 m::<S>::a, 5 m::<S>::b, 8 top, 9 <crate::W<T> as Tr>::c,
# 10/11 <X as std::fmt::Debug|Display>::fmt, 12/13 <X as From<A|B>>::from,
# 14/15 <W<u8|u16>>::g, 16/18 attributes on a/b, 20-24 chain, 25 TABLE,
# 26 the #[tokio::main] attribute on main.
RUST='mod m {
    struct S;
    impl S {
        fn a(x: Option<u8>) -> u8 { x.expect("a") }
        fn b(x: Option<u8>) -> u8 { x.expect("b") }
    }
}
fn top() -> ! { unreachable!() }
impl<T> Tr for crate::W<T> { fn c() { std::process::exit(2) } }
impl std::fmt::Debug for X { fn fmt(&self) { x.expect("d") } }
impl std::fmt::Display for X { fn fmt(&self) { x.expect("d") } }
impl From<A> for X { fn from(a: A) -> Self { a.expect("f") } }
impl From<B> for X { fn from(b: B) -> Self { b.expect("f") } }
impl W<u8> { fn g() { x.expect("g") } }
impl W<u16> { fn g() { x.expect("g") } }
#[allow(dead_code)]
fn a() {}
#[allow(dead_code)]
fn b() {}
fn chain(x: Option<Option<u8>>) -> u8 {
    x
        .flatten()
        .expect("a")
}
static TABLE: LazyLock<u8> = LazyLock::new(|| x.expect("t"));
#[tokio::main]
async fn main() {
    run().await
}'
# Production macros (lines 1-4) and test-only ones (5-10).
# shellcheck disable=SC2016 # $e is a macro fragment, not a shell variable
MACROS='macro_rules! boom { () => { panic!("boom") } }
macro_rules! unw { ($e:expr) => { $e.unwrap() } }
macro_rules! exp2 { ($e:expr) => { $e.expect("two") } }
macro_rules! nope { ($e:expr) => { Option::unwrap($e) } }
#[cfg(test)]
mod tests {
    macro_rules! hidden { () => { panic!("t") } }
}
#[cfg(test)]
macro_rules! hidden2 { () => { todo!() } }'

note() { echo "FAIL  $1"; failures=$((failures + 1)); }

# hit <lint> <file> <first line> <last line> <text of the last line> [column]
hit() {
  jq -cn --arg lint "clippy::$1" --arg file "$2" --argjson first "$3" --argjson last "$4" \
    --arg text "    $5" --argjson col "${6:-5}" \
    '{reason: "compiler-message", message: {level: "warning", code: {code: $lint},
      spans: [{is_primary: true, file_name: $file, line_start: $first, line_end: $last,
               column_start: $col,
               text: (if $last > $first then [{text: "    x"}, {text: $text}] else [{text: $text}] end)}]}}'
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

# listed <name> <tree> <line>: the tree's baseline holds <line>.
listed() {
  if grep -qF -- "$3" "$2/scripts/panic-sites-baseline.txt"; then
    echo "ok    $1"
  else
    note "$1 — baseline lacks: ${3//$T/ | }"
  fi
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

# moved_from <name> <line a> <line b> <lint> <text>: the baseline generated
# from a site at line a must fail a check that finds it at line b.
moved_from() {
  local t
  t="$(tree "$1" '' "$(hit "$4" $A "$2" "$2" "$5")")"
  expect "$1_generate" 0 "$t" --generate
  printf '%s\n%s\n' "$(hit "$4" $A "$3" "$3" "$5")" "$DONE" > "$t/clippy.json"
  expect "$1" 1 "$t"
}

# --- check mode: clippy's sites must equal the baseline --------------------

a1="expect_used${T}$A${T}m::<S>::a${T}x.expect(\"a\")"
b1="expect_used${T}$A${T}m::<S>::b${T}x.expect(\"b\")"
expect same_sites 0 "$(tree same "$a1" "$(hit expect_used $A 4 4 'x.expect("a")')")"
t="$(tree shift "$a1" "$(hit expect_used $A 5 5 'x.expect("a")')")"
printf '\n%s\n' "$RUST" > "$t/$A"
expect line_shift_is_no_change 0 "$t"
expect new_site 1 "$(tree new "$a1" "$(hit expect_used $A 4 4 'x.expect("a")')
$(hit unreachable $A 8 8 'unreachable!()')")"
expect duplicate_of_listed_site 1 "$(tree dup "$a1" "$(hit expect_used $A 4 4 'x.expect("a")')
$(hit expect_used $A 4 4 'x.expect("a")' 40)")"
expect one_site_in_two_targets_counts_once 0 "$(tree twice "$a1" "$(hit expect_used $A 4 4 'x.expect("a")')
$(hit expect_used $A 4 4 'x.expect("a")')")"
t="$(tree removed "$a1" '')"
expect removed_site_still_listed 1 "$t"
says removed_site_says_shrink "$t" 'run --generate; the baseline must shrink in this PR'
expect same_text_other_fn 1 "$(tree otherfn "$a1" "$(hit expect_used $A 5 5 'x.expect("a")')")"
expect same_total_other_fn 1 "$(tree swapfn "$a1" "$(hit expect_used $A 5 5 'x.expect("b")')")"
expect same_total_other_file 1 "$(tree swapfile "$a1" "$(hit expect_used $B 4 4 'x.expect("a")')")"
moved_from debug_to_display 10 11 expect_used 'x.expect("d")'
moved_from from_a_to_from_b 12 13 expect_used 'a.expect("f")'
moved_from w_u8_to_w_u16 14 15 expect_used 'x.expect("g")'
moved_from allow_fn_a_to_fn_b 16 18 allow_attributes_without_reason '#[allow(dead_code)]'
t="$(tree deny "$a1" "$(hit expect_used $A 4 4 'x.expect("a")')
$(hit unwrap_used $A 5 5 'x.unwrap()')")"
expect denied_lint 1 "$t"
says denied_lint_named "$t" "unwrap_used  $A:5"
t="$(tree broken '' '')"
printf '{"reason":"build-finished","success":false}\n' > "$t/clippy.json"
expect build_failure_is_no_pass 2 "$t"
expect unreadable_json_is_no_pass 2 "$(tree garbled '' '{"reason":')"
expect three_field_baseline_is_malformed 2 "$(tree malformed "expect_used${T}$A${T}x.expect(\"a\")" '')"

# --- item paths and site lines ---------------------------------------------

tokio="$(jq -cn --arg file "$A" '{reason: "compiler-message", message: {level: "warning",
  code: {code: "clippy::expect_used"}, spans: [{is_primary: true,
  file_name: "/registry/tokio-macros/src/entry.rs", line_start: 1, line_end: 1, column_start: 1,
  text: [{text: "Ok(())"}], expansion: {macro_decl_name: "#[tokio::main]",
  span: {file_name: $file, line_start: 26, line_end: 26, column_start: 1, text: [{text: "#[tokio::main]"}]}}}]}}')"
t="$(tree generate '' "$(hit expect_used $A 4 4 'x.expect("a")')
$(hit unreachable $A 8 8 'unreachable!()')
$(hit exit $A 9 9 'impl<T> Tr for crate::W<T> { fn c() { std::process::exit(2) } }' 40)
$(hit expect_used $A 10 10 'impl std::fmt::Debug for X { fn fmt(&self) { x.expect("d") } }' 40)
$(hit expect_used $A 13 13 'impl From<B> for X { fn from(b: B) -> Self { b.expect("f") } }' 40)
$(hit expect_used $A 15 15 'impl W<u16> { fn g() { x.expect("g") } }' 20)
$(hit allow_attributes_without_reason $A 18 18 '#[allow(dead_code)]')
$(hit expect_used $A 21 23 '.expect("a")')
$(hit expect_used $A 25 25 'static TABLE: LazyLock<u8> = LazyLock::new(|| x.expect("t"));' 40)
$tokio")"
expect generate 0 "$t" --generate
listed item_nested_inherent_impl "$t" "$a1"
listed item_fn "$t" "unreachable${T}$A${T}top${T}"
listed item_trait_impl_keeps_generics "$t" "exit${T}$A${T}<crate::W<T> as Tr>::c${T}"
listed item_debug_impl "$t" "expect_used${T}$A${T}<X as std::fmt::Debug>::fmt${T}"
listed item_from_b_impl "$t" "expect_used${T}$A${T}<X as From<B>>::from${T}"
listed item_w_u16_impl "$t" "expect_used${T}$A${T}<W<u16>>::g${T}"
listed attribute_keyed_by_decorated_fn "$t" "allow_attributes_without_reason${T}$A${T}b${T}#[allow(dead_code)]"
listed chain_keyed_by_whole_span "$t" "expect_used${T}$A${T}chain${T}x.expect(\"a\")"
listed static_initialiser_named "$t" "expect_used${T}$A${T}TABLE${T}"
listed expansion_named_by_macro "$t" "expect_used${T}$A${T}main${T}expansion of #[tokio::main]"
expect generated_baseline_checks 0 "$t"

# --- macro_rules! bodies ----------------------------------------------------

# macro_tree <name> <macro file body>: a tree whose production build compiled
# src/mac.rs (an artifact with its dep-info file); echoes its path.
macro_tree() {
  local dir="$TMP/$1"
  mkdir -p "$dir/scripts" "$dir/src" "$dir/deps"
  printf '%s\n' "$2" > "$dir/src/mac.rs"
  printf '# header\n' > "$dir/scripts/panic-sites-baseline.txt"
  printf '%s: src/mac.rs\n\nsrc/mac.rs:\n' "$dir/deps/fixture-1.d" > "$dir/deps/fixture-1.d"
  jq -cn --arg manifest "$dir/Cargo.toml" --arg rmeta "$dir/deps/libfixture-1.rmeta" \
    '{reason: "compiler-artifact", manifest_path: $manifest, target: {kind: ["lib"]}, filenames: [$rmeta]}' \
    > "$dir/clippy.json"
  printf '%s\n' "$DONE" >> "$dir/clippy.json"
  echo "$dir"
}

t="$(macro_tree macros "$MACROS")"
expect macro_deny_shapes 1 "$t"
says macro_boom "$t" 'panic  src/mac.rs:1'
says macro_unw "$t" 'unwrap_used  src/mac.rs:2'
says macro_nope "$t" 'unwrap_used  src/mac.rs:4'
if grep -qE 'src/mac\.rs:(7|10)' "$t/out"; then note "macro_cfg_test_not_reported"; else echo "ok    macro_cfg_test_not_reported"; fi
t="$(macro_tree macro_ratchet "$(sed -n '3p;5,10p' <<<"$MACROS")")"
expect macro_exp2_is_new 1 "$t"
expect macro_exp2_generate 0 "$t" --generate
listed macro_exp2_site "$t" "expect_used${T}src/mac.rs${T}exp2!${T}"
expect macro_test_only_not_listed 0 "$t"
t="$(macro_tree macro_missing_depinfo "$MACROS")"
rm "$t/deps/fixture-1.d"
expect missing_depinfo_is_no_pass 2 "$t"
# A turbofish nested more than one level deep is a known blind spot
# (docs/architecture/panic-sites.md): pinned as not reported, so a change is noticed.
# shellcheck disable=SC2016 # $e is a macro fragment
t="$(macro_tree macro_deep_turbofish 'macro_rules! deep { ($e:expr) => { Option::<Vec<Vec<u8>>>::unwrap($e) } }')"
expect macro_deep_turbofish_blind_spot_pinned 0 "$t"
# A real run whose dep-info names no workspace file must not pass on nothing.
t="$(tree no_sources '' '')"
PANIC_SITES_REQUIRE_SOURCES=1 expect no_compiled_sources_is_no_pass 2 "$t"

# An attribute with a trailing comment holding a `[` (attr fixture, verbatim).
t="$TMP/attr"
mkdir -p "$t/scripts" "$t/src"
printf '%s\n' '#[allow(clippy::too_many_arguments)] // see [1' 'fn one() {}' 'fn two() {}' \
  '#[allow(clippy::too_many_arguments)]' 'fn three() {}' > "$t/src/a.rs"
printf '# header\n' > "$t/scripts/panic-sites-baseline.txt"
printf '%s\n' \
  '{"reason":"compiler-message","message":{"level":"warning","code":{"code":"clippy::allow_attributes_without_reason"},"spans":[{"is_primary":true,"file_name":"src/a.rs","line_start":1,"line_end":1,"column_start":1,"text":[{"text":"#[allow(clippy::too_many_arguments)] // see [1"}]}]}}' \
  '{"reason":"compiler-message","message":{"level":"warning","code":{"code":"clippy::allow_attributes_without_reason"},"spans":[{"is_primary":true,"file_name":"src/a.rs","line_start":4,"line_end":4,"column_start":1,"text":[{"text":"#[allow(clippy::too_many_arguments)]"}]}]}}' \
  "$DONE" > "$t/clippy.json"
expect attr_comment_bracket_generate 0 "$t" --generate
listed attr_comment_bracket_keyed_one "$t" "allow_attributes_without_reason${T}src/a.rs${T}one${T}"
listed attr_plain_keyed_three "$t" "allow_attributes_without_reason${T}src/a.rs${T}three${T}"

# Brackets inside comments and string literals of attributes (attr2 fixture,
# verbatim): `#[doc = "x [ y"]` under `#[allow(dead_code)]` keeps it on `four`.
t="$TMP/attr2"
mkdir -p "$t/scripts" "$t/src"
printf '%s\n' '#[allow(clippy::too_many_arguments)] // see [1' 'fn one() {}' '#[doc = "a ] b"]' \
  '#[allow(clippy::too_many_arguments)]' 'fn two() {}' '#[allow(clippy::too_many_arguments)] /* [ */' \
  'fn three() {}' '#[allow(dead_code)]' '#[doc = "x [ y"]' 'fn four() {}' > "$t/src/a.rs"
printf '# header\n' > "$t/scripts/panic-sites-baseline.txt"
printf '%s\n' \
  '{"reason":"compiler-message","message":{"level":"warning","code":{"code":"clippy::allow_attributes_without_reason"},"spans":[{"is_primary":true,"file_name":"src/a.rs","line_start":1,"line_end":1,"column_start":1,"text":[{"text":"#[allow(clippy::too_many_arguments)] // see [1"}]}]}}' \
  '{"reason":"compiler-message","message":{"level":"warning","code":{"code":"clippy::allow_attributes_without_reason"},"spans":[{"is_primary":true,"file_name":"src/a.rs","line_start":4,"line_end":4,"column_start":1,"text":[{"text":"#[allow(clippy::too_many_arguments)]"}]}]}}' \
  '{"reason":"compiler-message","message":{"level":"warning","code":{"code":"clippy::allow_attributes_without_reason"},"spans":[{"is_primary":true,"file_name":"src/a.rs","line_start":6,"line_end":6,"column_start":1,"text":[{"text":"#[allow(clippy::too_many_arguments)] /* [ */"}]}]}}' \
  '{"reason":"compiler-message","message":{"level":"warning","code":{"code":"clippy::allow_attributes_without_reason"},"spans":[{"is_primary":true,"file_name":"src/a.rs","line_start":8,"line_end":8,"column_start":1,"text":[{"text":"#[allow(dead_code)]"}]}]}}' \
  "$DONE" > "$t/clippy.json"
expect attr2_generate 0 "$t" --generate
listed attr2_string_bracket_keyed_four "$t" "allow_attributes_without_reason${T}src/a.rs${T}four${T}#[allow(dead_code)]"
listed attr2_comment_bracket_keyed_one "$t" "allow_attributes_without_reason${T}src/a.rs${T}one${T}"
listed attr2_keyed_two "$t" "allow_attributes_without_reason${T}src/a.rs${T}two${T}"
listed attr2_block_comment_keyed_three "$t" "allow_attributes_without_reason${T}src/a.rs${T}three${T}"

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

a1e="expect_used${T}$A${T}m::<S>::a${T}x.expect(\"edited\")"
c1="expect_used${T}$B${T}m::<S>::a${T}x.expect(\"a\")"
u1="unreachable${T}$A${T}m::<S>::a${T}unreachable!()"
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

# A multi-line chain whose `.expect("a")` becomes `.expect("b")`: generated,
# committed, regenerated; the base-ref run must name it a move.
t="$(tree chain_edit '' "$(hit expect_used $A 21 23 '.expect("a")')")"
expect chain_edit_generate 0 "$t" --generate
git -C "$t" init -q
git -C "$t" add -A
git -C "$t" -c user.name=t -c user.email=t@t commit -qm base
printf '%s\n%s\n' "$(hit expect_used $A 21 23 '.expect("b")')" "$DONE" > "$t/clippy.json"
expect chain_edit_regenerate 0 "$t" --generate
expect chain_edit_base_ref 0 "$t" --base-ref HEAD
says chain_edit_is_moved "$t" 'moved, review'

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
if [[ -s "$CARGO_TARGET_DIR/panic-sites-clippy.json" ]]; then
  echo "ok    clippy_json_kept"
else
  note "clippy_json_kept — no $CARGO_TARGET_DIR/panic-sites-clippy.json"
fi
printf '%s\n' '#[allow(clippy::unwrap_used)]' 'pub fn allowed(x: Option<u8>) -> u8 {' \
  '    x.unwrap()' '}' > "$crate/src/lib.rs"
CLIPPY_JSON='' expect allow_attr_does_not_hide_a_denied_lint 1 "$crate"
says allow_attr_unwrap_named "$crate" 'unwrap_used  src/lib.rs:3'
printf '%s\n' 'macro_rules! boom { () => { panic!("boom") } }' 'pub fn quiet() {}' > "$crate/src/lib.rs"
CLIPPY_JSON='' expect real_macro_body_caught 1 "$crate"
says real_macro_body_named "$crate" 'panic  src/lib.rs:1'
printf '%s\n' 'pub fn quiet() {}' > "$crate/src/lib.rs"
printf '\n[features]\nextra = []\n' >> "$crate/Cargo.toml"
CLIPPY_JSON='' expect unlisted_feature 1 "$crate"
says unlisted_feature_named "$crate" 'fixture/extra'
printf 'excluded fixture/extra\nproduction fixture/gone\n' >> "$crate/scripts/panic-sites-features.txt"
CLIPPY_JSON='' expect stale_feature 1 "$crate"

# real_crate <name> <lib.rs>: a one-crate workspace with no features and an
# empty baseline; echoes its path.
real_crate() {
  local dir="$TMP/$1"
  mkdir -p "$dir/src" "$dir/scripts"
  cp "$crate/rust-toolchain.toml" "$crate/Cargo.lock" "$dir/"
  printf '[package]\nname = "fixture"\nversion = "0.1.0"\nedition = "2024"\n\n[workspace]\n' > "$dir/Cargo.toml"
  printf '# <production|excluded> <crate>/<feature>\n' > "$dir/scripts/panic-sites-features.txt"
  printf '# header\n' > "$dir/scripts/panic-sites-baseline.txt"
  printf '%s\n' "$2" > "$dir/src/lib.rs"
  echo "$dir"
}

# Macro bodies spelled to dodge a plain match (fx3 fixture, verbatim): m1
# turbofish, m3 split call, m4 `panic !`, m6 `$e .expect (`, m7 in a module
# whose doc attribute merely mentions cfg(test). m2 passes the method in as a
# token, which no static scan sees: pinned as not reported.
# shellcheck disable=SC2016 # $e and $m are macro fragments
FX3='use std::process::exit;
#[cfg(test)]
fn helper() {}
macro_rules! m1 { ($e:expr) => { Option::<u8>::unwrap($e) } }
macro_rules! m2 { ($e:expr, $m:ident) => { $e.$m() } }
macro_rules! m3 { ($e:expr) => { $e.unwrap(
) } }
macro_rules! m4 { () => { panic !("x") } }
macro_rules! m5 { () => { exit(1) } }
macro_rules! m6 { ($e:expr) => { $e .expect ("x") } }
#[doc = "not cfg(test) code"]
mod prod {
    macro_rules! m7 { ($e:expr) => { $e.unwrap() } }
    pub fn p(x: Option<u8>) -> u8 { m7!(x) }
}
pub fn a(x: Option<u8>) -> u8 { m1!(x) }
pub fn b(x: Option<u8>) -> u8 { m2!(x, unwrap) }
pub fn c(x: Option<u8>) -> u8 { m3!(x) }
pub fn d() { m4!() }
pub fn e() { m5!() }
pub fn f(x: Option<u8>) -> u8 { m6!(x) }'
t="$(real_crate fx3 "$FX3")"
CLIPPY_JSON='' expect fx3_bypasses_fail 1 "$t"
says fx3_m1_turbofish "$t" 'unwrap_used  src/lib.rs:4'
says fx3_m3_split_call "$t" 'unwrap_used  src/lib.rs:6'
says fx3_m4_space_before_bang "$t" 'panic  src/lib.rs:8'
says fx3_m7_doc_mentions_cfg_test "$t" 'unwrap_used  src/lib.rs:13'
if grep -qF 'src/lib.rs:5' "$t/out"; then
  note "fx3_m2_method_token_blind_spot_pinned — m2 is now reported; update docs/architecture/panic-sites.md"
else
  echo "ok    fx3_m2_method_token_blind_spot_pinned"
fi
t="$(real_crate fx3_ratchet "$(sed -e '4d;6,8d;11,16d;18,19d' <<<"$FX3")")"
CLIPPY_JSON='' expect fx3_m6_generate 0 "$t" --generate
listed fx3_m6_spaced_expect "$t" "expect_used${T}src/lib.rs${T}m6!${T}"

# Multi-line calls whose message changes (fx4 fixture, verbatim, is the
# edited side): the base-ref run must name both a move.
FX4_BEFORE='pub fn r(k: u8) -> u8 {
    match k {
        0 => 1,
        _ => unreachable!(
            "the original claim {}", k
        ),
    }
}
pub fn e(x: Option<u8>) -> u8 {
    x.expect(
        "the original invariant",
    )
}'
FX4='pub fn r(k: u8) -> u8 {
    match k {
        0 => 1,
        _ => unreachable!(
            "a totally different claim {}", k
        ),
    }
}
pub fn e(x: Option<u8>) -> u8 {
    x.expect(
        "a different invariant",
    )
}'
t="$(real_crate fx4 "$FX4_BEFORE")"
CLIPPY_JSON='' expect fx4_generate 0 "$t" --generate
git -C "$t" init -q
git -C "$t" add -A
git -C "$t" -c user.name=t -c user.email=t@t commit -qm base
printf '%s\n' "$FX4" > "$t/src/lib.rs"
CLIPPY_JSON='' expect fx4_regenerate 0 "$t" --generate
expect fx4_base_ref 0 "$t" --base-ref HEAD
says fx4_unreachable_message_moved "$t" "unreachable${T}src/lib.rs${T}r${T}_ => unreachable!(\"a totally different claim {}\", k),"
says fx4_expect_message_moved "$t" "expect_used${T}src/lib.rs${T}e${T}x.expect(\"a different invariant\",)"

# A rustfmt rewrap of the same tokens is no change (fx5 fixture, verbatim,
# then `w` joined onto one line).
FX5="$FX4
pub fn w(x: Option<Option<u8>>) -> u8 {
    x
        .flatten()
        .expect(\"rewrap me\")
}"
t="$(real_crate fx5 "$FX5")"
CLIPPY_JSON='' expect fx5_generate 0 "$t" --generate
printf '%s\n' "$FX4" 'pub fn w(x: Option<Option<u8>>) -> u8 {' '    x.flatten().expect("rewrap me")' '}' > "$t/src/lib.rs"
CLIPPY_JSON='' expect fx5_rewrap_is_no_change 0 "$t"

# A `//` inside a string literal of a macro body is no comment (fx7 and fx8
# fixtures, verbatim): u1's unwrap fails, e1's expect is recorded.
# shellcheck disable=SC2016 # $e is a macro fragment
FX7="$(sed -n '1,15p' <<<"$FX3")"'
macro_rules! u1 { ($e:expr) => { $e.get("https://a").copied().unwrap() } }
macro_rules! u2 { ($e:expr) => { Option::<Vec<Vec<u8>>>::unwrap($e) } }
#[cfg( test )]
macro_rules! t1 { () => { todo!() } }
#[cfg(all(test))]
macro_rules! t2 { () => { todo!() } }
#[ cfg ( test ) ]
macro_rules! t3 { () => { todo!() } }
#[cfg(test)]
mod tests { macro_rules! t4 { () => { todo!() } } }
'"$(sed -n '16,21p' <<<"$FX3")"'
pub fn g(x: std::collections::HashMap<&str, u8>) -> u8 { u1!(x) }
pub fn h(x: Option<Vec<Vec<u8>>>) -> Vec<Vec<u8>> { u2!(x) }'
t="$(real_crate fx7 "$FX7")"
CLIPPY_JSON='' expect fx7_fails 1 "$t"
says fx7_u1_url_in_string "$t" 'unwrap_used  src/lib.rs:16'
# shellcheck disable=SC2016 # $e is a macro fragment
FX8='use std::process::exit;
macro_rules! m5 { () => { exit(1) } }
macro_rules! m6 { ($e:expr) => { $e .expect ("x") } }
macro_rules! e1 { ($e:expr) => { $e.get("https://a").copied().expect("hidden") } }
pub fn e() { m5!() }
pub fn f(x: Option<u8>) -> u8 { m6!(x) }
pub fn g(x: std::collections::HashMap<&str, u8>) -> u8 { e1!(x) }'
t="$(real_crate fx8 "$FX8")"
CLIPPY_JSON='' expect fx8_generate 0 "$t" --generate
listed fx8_e1_url_in_string "$t" "expect_used${T}src/lib.rs${T}e1!${T}.expect(\"hidden\")"

if [[ $failures -gt 0 ]]; then
  echo "test_check_panic_sites: $failures control(s) failed"
  exit 1
fi
echo "test_check_panic_sites: all controls passed"
