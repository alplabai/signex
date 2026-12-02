#!/usr/bin/env bash
#
# Controls for scripts/check_io_census.sh: each shape the census must catch
# fails it and each shape it must leave alone passes, on small fixture trees.
# The cases marked "domain IO" and "native side effects" are the checks of the
# two gates the census replaced (check_domain_io.sh, check_io_ports.sh).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_io_census.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0
LIB=crates/demo/src/lib.rs
APP=crates/signex-app/src

# tree <name>: a fixture with one shell-own folder and an empty baseline.
tree() {
  local t="$TMP/$1"
  mkdir -p "$t/scripts/io-census" "$t/crates/demo/src" "$t/$APP/keymap" "$t/$APP/io_ports"
  printf '%s\n' '# what: keymap files' '# evidence: fixture' '# principle: shell-own' "$APP/keymap" \
    > "$t/scripts/io-census/shell-own.txt"
  : > "$t/scripts/io-census-baseline.txt"
  printf '%s\n' "$t"
}

# put <tree> <file> <body>
put() { mkdir -p "$(dirname "$1/$2")"; printf '%s\n' "$3" > "$1/$2"; }

# expect <name> <exit> <tree> [gate args...]
expect() {
  local name="$1" want="$2" t="$3" status=0
  shift 3
  (cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE" "$@") >"$TMP/$name.out" 2>&1 || status=$?
  if [[ $status -ne $want ]]; then
    echo "FAIL  $name — expected exit $want, gate exit $status"
    sed 's/^/      /' "$TMP/$name.out"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# case_one <name> <exit> <file> <body> [baseline line]
case_one() {
  local t
  t="$(tree "$1")"
  put "$t" "$3" "$4"
  [[ -n "${5:-}" ]] && printf '%s\n' "$5" > "$t/scripts/io-census-baseline.txt"
  expect "$1" "$2" "$t"
}

# ---- the ratchet
case_one clean 0 "$LIB" 'fn f() -> u32 { 1 }'
case_one new_fs_call 1 "$LIB" 'fn f() { std::fs::read("a"); }'
case_one listed_exact 0 "$LIB" 'fn f() { std::fs::read("a"); }' 'demo src/lib.rs::f file 1'
case_one raised_count 1 "$LIB" 'fn f() { std::fs::read("a"); std::fs::write("b", ""); }' 'demo src/lib.rs::f file 1'
case_one lower_count 1 "$LIB" 'fn f() { std::fs::read("a"); }' 'demo src/lib.rs::f file 2'
case_one stale_line 1 "$LIB" 'fn f() {}' 'demo src/lib.rs::f file 1'
case_one moved_to_other_fn 1 "$LIB" 'fn g() { std::fs::read("a"); }' 'demo src/lib.rs::f file 1'
case_one top_level_key 0 "$LIB" 'static T: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(|| std::time::Instant::now());' 'demo src/lib.rs::<top> clock 1'
case_one inner_fn_key 0 "$LIB" 'fn f() { fn g() { std::fs::read("a"); } }' 'demo src/lib.rs::g file 1'
case_one bad_baseline_line 1 "$LIB" 'fn f() {}' 'demo f file 1'
case_one qualified_helper_caller 0 "$LIB" 'fn f(p: &Path) { signex_engine::Engine::open(p); }' 'demo src/lib.rs::f helper 1'
case_one fn_pointer_fs 1 "$LIB" 'fn f(p: Option<&Path>) { p.map_or(Ok(()), fs::create_dir_all); }'
case_one suppression 1 "$LIB" 'fn f() {
    // ast-grep-ignore: io-file
    std::fs::read("a");
}'
case_one bare_suppression 1 "$LIB" 'fn f() {
    // ast-grep-ignore
    std::fs::read("a");
}'

# ---- test code passes
case_one test_mod 0 "$LIB" '#[cfg(test)]
mod tests { fn f() { std::fs::read("a"); } }'
case_one test_fn 0 "$LIB" '#[test]
fn f() { std::fs::read("a"); }'
case_one test_feature 0 "$LIB" '#[cfg(any(test, feature = "test-support"))]
fn f() { std::fs::read("a"); }'
# A file's name alone marks nothing: only a test module's file is test code.
case_one test_name_alone_counts 1 crates/demo/src/a/tests.rs 'fn f() { std::fs::read("a"); }'
t="$(tree tests_util_declared_plainly)"
put "$t" "$LIB" 'mod tests_util;'
put "$t" crates/demo/src/tests_util.rs 'pub fn f() { std::fs::read("a"); }'
expect tests_util_declared_plainly 1 "$t"
t="$(tree test_mod_with_path)"
put "$t" "$LIB" '#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;'
put "$t" crates/demo/src/lib_tests.rs 'fn f() { std::fs::read("a"); }'
expect test_mod_with_path 0 "$t"
t="$(tree module_of_a_test_module)"
put "$t" "$LIB" '#[cfg(test)]
mod tests;'
put "$t" crates/demo/src/tests.rs 'mod helpers;
#[path = "more_tests.rs"]
mod more;'
put "$t" crates/demo/src/tests/helpers.rs 'pub fn f() { std::fs::read("a"); }'
put "$t" crates/demo/src/more_tests.rs 'pub fn g() { std::fs::read("b"); }'
expect module_of_a_test_module 0 "$t"
t="$(tree outline_test_mod)"
put "$t" "$LIB" '#[cfg(test)]
mod fixtures;'
put "$t" crates/demo/src/fixtures.rs 'pub fn f() { std::fs::read("a"); }'
expect outline_test_mod 0 "$t"
t="$(tree outline_mod_not_test)"
put "$t" "$LIB" 'mod fixtures;'
put "$t" crates/demo/src/fixtures.rs 'pub fn f() { std::fs::read("a"); }'
expect outline_mod_not_test 1 "$t"

# ---- shell-own paths
case_one shell_own_path 0 "$APP/keymap/storage.rs" 'fn f() { std::fs::read("a"); }'
case_one beside_shell_own 1 "$APP/keymapper.rs" 'fn f() { std::fs::read("a"); }'
t="$(tree shell_own_without_reason)"
printf '%s\n' "$APP/keymap" > "$t/scripts/io-census/shell-own.txt"
expect shell_own_without_reason 1 "$t"
t="$(tree shell_own_missing_path)"
printf '%s\n' '# what: x' '# evidence: x' '# principle: x' "$APP/gone" >> "$t/scripts/io-census/shell-own.txt"
expect shell_own_missing_path 1 "$t"

# ---- domain IO (the checks of check_domain_io.sh)
for c in 'read_to_string("a")' 'std::fs::write("a", "")' 'fs::read_dir("a")' 'fs::metadata("a")' \
         'std::fs::File::open("a")' 'File::create("a")' 'OpenOptions::new()' 'Path::new("a").exists()' \
         'p.is_file()' 'p.canonicalize()' 'std::time::Instant::now()' 'SystemTime::now()' \
         'chrono::Utc::now()' 'Local::now()' 'uuid::Uuid::now_v7()' 'Uuid::new_v4()' \
         'reqwest::blocking::get("u")'; do
  name="domain_$(printf '%s' "$c" | tr -c 'A-Za-z0-9' '_')"
  case_one "$name" 1 crates/signex-types/src/a.rs "fn f(p: &Path) { $c; }"
done
case_one domain_blocking_client_call 1 crates/signex-library/src/a.rs 'use reqwest::blocking::Client;
fn f(c: &Client) { c.post("u").send(); }'
# Shapes the type-resolved half (check_domain_io.sh) found the census missing.
case_one domain_clock_as_value 0 crates/signex-library/src/a.rs 'fn f(t: Option<DateTime<Utc>>) { t.unwrap_or_else(Utc::now); }' 'signex-library src/a.rs::f clock 1'
case_one domain_open_options_open 0 crates/signex-library/src/a.rs 'fn f() { fs::OpenOptions::new().read(true).open("a"); }' 'signex-library src/a.rs::f file 2'
case_one domain_client_request 0 crates/signex-library/src/a.rs 'use reqwest::blocking::Client;
fn f(&self) { self.client.post(url); }' 'signex-library src/a.rs::f network 1'
case_one domain_io_in_macro 0 crates/signex-library/src/a.rs 'fn f() { format!("{} {:?}", Uuid::now_v7().simple(), fs::read("a")); }' 'signex-library src/a.rs::f file 1
signex-library src/a.rs::f random 1'
case_one domain_engine_fs 1 crates/signex-engine/src/b.rs 'fn f() { std::fs::read("a"); }'
case_one domain_comment 0 crates/signex-types/src/a.rs '// std::fs::read("a") in a comment
fn f() {}'

# ---- native side effects (the checks of check_io_ports.sh)
case_one launch_rfd 1 "$APP/app/menu.rs" 'fn f() { rfd::AsyncFileDialog::new(); }'
case_one launch_webbrowser 1 "$APP/about.rs" 'fn f() { webbrowser::open("x"); }'
case_one launch_xdg_open 1 "$APP/opener.rs" 'fn f() { Command::new("xdg-open"); }'
case_one launch_other_crate 1 "$LIB" 'fn f() { rfd::FileDialog::new(); }'
case_one launch_use 1 "$APP/app/menu.rs" 'use rfd::FileDialog;'
case_one launch_in_test 1 "$APP/app/menu.rs" '#[cfg(test)]
mod tests { fn f() { rfd::FileDialog::new(); } }'
case_one launch_in_shell_own 1 "$APP/keymap/x.rs" 'fn f() { webbrowser::open("x"); }'
case_one launch_in_adapter 0 "$APP/io_ports/native.rs" 'fn f() { rfd::AsyncFileDialog::new(); webbrowser::open("x"); Command::new("open"); }'
case_one launch_doc_comment 0 "$APP/app/menu.rs" '/// Runs `rfd::AsyncFileDialog` behind the picker.
fn f() {}'
# Inside a macro's arguments, which the old grep gate saw too.
case_one launch_in_vec_macro 1 "$APP/app/menu.rs" 'fn f() { vec![rfd::FileDialog::new()]; }'
case_one launch_in_select_macro 1 "$APP/app/menu.rs" 'async fn f() { tokio::select! { x = rfd::AsyncFileDialog::new().pick_file() => {} } }'
case_one launch_browser_macro_in_test 1 "$APP/app/menu.rs" '#[cfg(test)]
mod tests { fn f() { vec![webbrowser::open("x")]; } }'
case_one launch_open_macro_in_test 1 "$APP/app/menu.rs" '#[cfg(test)]
mod tests { fn f() { vec![std::process::Command::new("open")]; } }'
case_one launch_macro_in_adapter 0 "$APP/io_ports/native.rs" 'fn f() { vec![rfd::FileDialog::new(), Command::new("xdg-open")]; }'

# ---- suppressions: every spelling ast-grep honours fails; only
# `ast-grep-ignore: <id>, ..` naming no io- rule passes.
# said <case> <text>: the case's output names <text>.
said() {
  if ! grep -qF "$2" "$TMP/$1.out"; then
    echo "FAIL  $1 — output does not say: $2"
    failures=$((failures + 1))
  fi
}
n=0
for c in '// ast-grep-ignore:io-file' '//ast-grep-ignore' '/* ast-grep-ignore */' \
         '// ast-grep-ignore: no-raw-spawn,io-file' '//  ast-grep-ignore :  io-file' \
         '/// ast-grep-ignore' '// ast-grep-ignore:' '    std::fs::read("b"); // ast-grep-ignore'; do
  n=$((n + 1))
  case_one "suppression_spelling_$n" 1 "$LIB" "fn f() {
    $c
    std::fs::read(\"a\");
}"
  said "suppression_spelling_$n" 'ast-grep-ignore comment would hide'
done
case_one suppression_nospace 1 "$LIB" 'fn f() {
    // ast-grep-ignore:io-file
    std::fs::read("a");
}'
said suppression_nospace 'ast-grep-ignore comment would hide'
case_one suppression_other_rule 0 "$LIB" 'fn f() {
    // ast-grep-ignore: no-raw-spawn (a reason)
    std::fs::read("a");
}' 'demo src/lib.rs::f file 1'

# ---- callers of IO functions (helpers), one level.
case_one caller_of_private_io_fn 0 "$LIB" 'fn read_it() { std::fs::read("a"); }
pub fn load() { read_it(); }
fn user() { load(); }' 'demo src/lib.rs::read_it file 1
demo src/lib.rs::load helper 1'
# A caller of a caller is not counted: `user` calls `load`, which holds only a
# helper hit, so a `user` line is stale.
case_one caller_of_caller_not_counted 1 "$LIB" 'fn read_it() { std::fs::read("a"); }
pub fn load() { read_it(); }
fn user() { load(); }' 'demo src/lib.rs::read_it file 1
demo src/lib.rs::load helper 1
demo src/lib.rs::user helper 1'
said caller_of_caller_not_counted 'demo src/lib.rs::user helper'
case_one caller_not_on_baseline 1 "$LIB" 'fn read_it() { std::fs::read("a"); }
pub fn load() { read_it(); }' 'demo src/lib.rs::read_it file 1'
case_one recursion_not_a_caller 0 "$LIB" 'fn walk(n: u32) { std::fs::read("a"); if n > 0 { walk(n - 1); } }' 'demo src/lib.rs::walk file 1'
t="$(tree caller_in_other_crate)"
put "$t" "$LIB" 'pub fn load_prefs() { std::fs::read("a"); }'
put "$t" crates/other/src/lib.rs 'fn user() { demo::load_prefs(); }'
printf '%s\n' 'demo src/lib.rs::load_prefs file 1' 'other src/lib.rs::user helper 1' > "$t/scripts/io-census-baseline.txt"
expect caller_in_other_crate 0 "$t"
t="$(tree ambiguous_io_fn_unlisted)"
put "$t" "$LIB" 'pub fn open() { std::fs::read("a"); }
fn user() { open(); }'
put "$t" crates/other/src/lib.rs 'pub fn open() {}'
printf '%s\n' 'demo src/lib.rs::open file 1' 'demo src/lib.rs::user helper? 1' > "$t/scripts/io-census-baseline.txt"
expect ambiguous_io_fn_unlisted 1 "$t"
said ambiguous_io_fn_unlisted 'helpers.txt does not match'
printf '%s\n' 'ambiguous open 2 definitions' > "$t/scripts/io-census/helpers.txt"
expect ambiguous_io_fn_listed 0 "$t"

# ---- --hits fails when the census itself fails
t="$(tree hits_with_bad_shell_own)"
put "$t" "$LIB" 'fn f() {}'
printf '%s\n' "$APP/keymap" > "$t/scripts/io-census/shell-own.txt"
expect hits_with_bad_shell_own 1 "$t" --hits
t="$(tree hits_with_suppression)"
put "$t" "$LIB" 'fn f() {
    // ast-grep-ignore
    std::fs::read("a");
}'
expect hits_with_suppression 1 "$t" --hits

# ---- core-scope files in the real shell-own list stay counted (ADR-0006
# boundary test): each gets one fs call in a copy of the list's tree.
t="$(tree real_shell_own_list)"
cp "$ROOT/scripts/io-census/shell-own.txt" "$t/scripts/io-census/shell-own.txt"
while IFS= read -r p; do
  case "$p" in
    *.rs) put "$t" "$p" 'fn shell() {}' ;;
    *) mkdir -p "$t/$p" ;;
  esac
done < <(grep -vE '^[[:space:]]*(#|$)' "$ROOT/scripts/io-census/shell-own.txt")
base=""
for p in fonts/erc.rs fonts/library_origins.rs fonts/agent_modes.rs fonts/extension_prefs.rs \
         fonts/component_class.rs fonts/setup_profiles.rs fonts/mod.rs fonts/prefs_file.rs fonts/misc.rs fonts/catalog.rs \
         panels/components_panel/global_prefs.rs; do
  put "$t" "$APP/$p" "fn core_$(basename "$p" .rs)() { std::fs::read(\"a\"); }"
done
put "$t" crates/signex-cli/src/agent_log.rs 'fn journal() { std::fs::read("a"); }'
expect real_shell_own_list_counts_core_scope 1 "$t"
for p in fonts/erc.rs fonts/library_origins.rs fonts/agent_modes.rs fonts/extension_prefs.rs \
         fonts/component_class.rs fonts/setup_profiles.rs fonts/mod.rs fonts/prefs_file.rs fonts/misc.rs fonts/catalog.rs \
         panels/components_panel/global_prefs.rs; do
  base="${base}signex-app src/$p::core_$(basename "$p" .rs) file 1"$'\n'
done
printf '%s%s\n' "$base" 'signex-cli src/agent_log.rs::journal file 1' > "$t/scripts/io-census-baseline.txt"
expect real_shell_own_list_baselined 0 "$t"

# ---- --generate only shrinks
t="$(tree generate_shrinks)"
put "$t" "$LIB" 'fn f() { std::fs::read("a"); }'
printf '%s\n' 'demo src/lib.rs::f file 3' 'demo src/lib.rs::gone clock 1' > "$t/scripts/io-census-baseline.txt"
expect generate_shrinks 0 "$t" --generate
expect generate_shrinks_then_passes 0 "$t"
t="$(tree generate_refuses_growth)"
put "$t" "$LIB" 'fn f() { std::fs::read("a"); std::fs::read("b"); }'
printf '%s\n' 'demo src/lib.rs::f file 1' > "$t/scripts/io-census-baseline.txt"
expect generate_refuses_growth 1 "$t" --generate
if ! grep -q 'file 1$' "$t/scripts/io-census-baseline.txt"; then
  echo "FAIL  generate_refuses_growth — the baseline was rewritten"
  failures=$((failures + 1))
fi

# ---- --no-growth <ref>: the baseline only shrinks, an edited baselined line fails
repo() {
  local t
  t="$(tree "$1")"
  put "$t" "$LIB" 'fn f() {
    let x = 1;
    std::fs::read("a");
}'
  printf '%s\n' 'demo src/lib.rs::f file 1' > "$t/scripts/io-census-baseline.txt"
  git -C "$t" init -q
  git -C "$t" -c user.name=t -c user.email=t@t add -A
  git -C "$t" -c user.name=t -c user.email=t@t commit -qm base
  printf '%s\n' "$t"
}
t="$(repo no_growth_unchanged)"
expect no_growth_unchanged 0 "$t" --no-growth HEAD
t="$(repo no_growth_baseline_added)"
put "$t" "$LIB" 'fn f() {
    let x = 1;
    std::fs::read("a");
}
fn g() { std::fs::read("b"); }'
printf '%s\n' 'demo src/lib.rs::f file 1' 'demo src/lib.rs::g file 1' > "$t/scripts/io-census-baseline.txt"
expect no_growth_baseline_added 1 "$t" --no-growth HEAD
t="$(repo no_growth_line_edited)"
put "$t" "$LIB" 'fn f() {
    let x = 1;
    std::fs::read("b");
}'
expect no_growth_line_edited 1 "$t" --no-growth HEAD
t="$(repo no_growth_fn_edited_is_notice)"
put "$t" "$LIB" 'fn f() {
    let x = 2;
    std::fs::read("a");
}'
expect no_growth_fn_edited_is_notice 0 "$t" --no-growth HEAD
if ! grep -q 'notice' "$TMP/no_growth_fn_edited_is_notice.out"; then
  echo "FAIL  no_growth_fn_edited_is_notice — no notice printed"
  failures=$((failures + 1))
fi
t="$(repo no_growth_bad_ref)"
expect no_growth_bad_ref 1 "$t" --no-growth no-such-ref

# ---- a fn that takes an IO function's name may not hide its callers
# commit_base <tree>: generate the baseline and helpers.txt, commit as the base.
commit_base() {
  rm -f "$1/scripts/io-census-baseline.txt"
  (cd "$1" && IO_CENSUS_ROOT="$1" bash "$GATE" --generate) >/dev/null 2>&1
  git -C "$1" init -q
  git -C "$1" -c user.name=t -c user.email=t@t add -A
  git -C "$1" -c user.name=t -c user.email=t@t commit -qm base
}
t="$(tree shared_name_repro)"
put "$t" "$LIB" 'pub fn io_fn() { std::fs::read("a"); }
fn c() { io_fn(); }'
commit_base "$t"
put "$t" "$LIB" 'pub fn io_fn() { std::fs::read("a"); }
fn c() { io_fn(); }
mod other { pub fn io_fn() {} }
fn d() { io_fn(); io_fn(); }'
(cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE" --generate) >/dev/null 2>&1 || true
expect shared_name_repro 1 "$t" --no-growth HEAD
# The same with a method on another receiver, which the census cannot count:
# only the helpers.txt growth catches it, after --generate shrank the baseline.
t="$(tree shared_name_method)"
put "$t" "$LIB" 'pub struct S;
impl S { pub fn io_m(&self) { std::fs::read("a"); } }
fn c(s: &S) { s.io_m(); }'
commit_base "$t"
put "$t" "$LIB" 'pub struct S;
impl S { pub fn io_m(&self) { std::fs::read("a"); } }
fn c(s: &S) { s.io_m(); }
pub struct T;
impl T { pub fn io_m(&self) {} }'
(cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE" --generate) >/dev/null 2>&1 || true
expect shared_name_method 1 "$t" --no-growth HEAD
said shared_name_method 'gained names'
# A bare call of a shared name still counts (an over-count, not a hole).
t="$(tree shared_name_listed)"
put "$t" "$LIB" 'pub fn io_fn() { std::fs::read("a"); }
mod other { pub fn io_fn() {} }
fn d() { io_fn(); io_fn(); }'
printf '%s\n' 'demo src/lib.rs::io_fn file 1' 'demo src/lib.rs::d helper? 2' > "$t/scripts/io-census-baseline.txt"
printf '%s\n' 'ambiguous io_fn 2 definitions' > "$t/scripts/io-census/helpers.txt"
expect shared_name_listed 0 "$t"

# ---- a file a production `mod` reaches is production, also when a test
# module names it through #[path]
t="$(tree path_double_inclusion)"
put "$t" "$LIB" 'mod prod;
#[cfg(test)]
#[path = "prod.rs"]
mod t;'
put "$t" crates/demo/src/prod.rs 'pub fn f() { std::fs::read("a"); }'
expect path_double_inclusion 1 "$t"
said path_double_inclusion 'demo src/prod.rs::f file'

# ---- guessed tier (helper?): calls of a shared IO name
# shared_tree <name>: `resolve` is an IO fn in lib.rs and a theme fn in
# theme.rs; heading() calls the shared name. Base committed.
shared_tree() {
  local t
  t="$(tree "$1")"
  put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn heading() { resolve(1); }'
  put "$t" crates/demo/src/theme.rs 'pub fn resolve(x: u32) -> u32 { x }'
  commit_base "$t"
  printf '%s\n' "$t"
}
t="$(shared_tree guessed_line_edit_passes)"
if ! grep -qF 'heading helper? 1' "$t/scripts/io-census-baseline.txt"; then
  echo "FAIL  guessed_line_edit_passes — heading is not a helper? line"
  failures=$((failures + 1))
fi
put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn heading() { resolve(2); }'
expect guessed_line_edit_passes 0 "$t" --no-growth HEAD
t="$(shared_tree guessed_site_new_fails)"
put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn heading() { resolve(1); }
fn footer() { resolve(3); }'
expect guessed_site_new_fails 1 "$t" --no-growth HEAD
said guessed_site_new_fails 'helper?, maybe not IO'
if grep -q 'footer.*do it through a port' "$TMP/guessed_site_new_fails.out"; then
  echo "FAIL  guessed_site_new_fails — a guessed line is sent to a port"
  failures=$((failures + 1))
fi
# A certain line keeps the edit rule.
t="$(tree certain_line_edit_fails)"
put "$t" "$LIB" 'pub fn load(p: u32) { std::fs::read("a"); }
fn heading() { load(1); }'
commit_base "$t"
put "$t" "$LIB" 'pub fn load(p: u32) { std::fs::read("a"); }
fn heading() { load(2); }'
expect certain_line_edit_fails 1 "$t" --no-growth HEAD
said certain_line_edit_fails 'edits baselined IO lines'

# ---- launch hits in test code are keyed by their test fn
t="$(tree launch_test_fn_keys)"
put "$t" "$APP/app/menu.rs" '#[cfg(test)]
mod tests {
    fn a() { rfd::FileDialog::new(); }
    fn b() { rfd::FileDialog::new(); }
}'
rm -f "$t/scripts/io-census-baseline.txt"
(cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE" --generate) >/dev/null 2>&1 || true
for k in 'src/app/menu.rs::a launch 1' 'src/app/menu.rs::b launch 1'; do
  if ! grep -qF "$k" "$t/scripts/io-census-baseline.txt" 2>/dev/null; then
    echo "FAIL  launch_test_fn_keys — no baseline line $k"
    failures=$((failures + 1))
  fi
done
echo "ok    launch_test_fn_keys (checked)"

# ---- CODEOWNERS covers the census files
for p in /scripts/check_io_census.sh /scripts/io-census-baseline.txt /scripts/io-census/; do
  if ! grep -qE "^${p//./\\.}[[:space:]]" "$ROOT/.github/CODEOWNERS"; then
    echo "FAIL  codeowners — $p has no owner line"
    failures=$((failures + 1))
  fi
done
echo "ok    codeowners (checked)"

# ---- a tree with nothing to scan is an error, never a pass
mkdir -p "$TMP/no_crates"
expect no_crates 2 "$TMP/no_crates"

if [[ $failures -ne 0 ]]; then
  echo "check_io_census controls: $failures case(s) failed"
  exit 1
fi
echo "check_io_census controls: OK"
