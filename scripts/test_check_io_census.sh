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
  # A file, so git keeps the shell-own folder in the base tree it archives.
  : > "$t/$APP/keymap/.keep"
  printf '%s\n' '# what: keymap files' '# evidence: fixture' '# principle: shell-own' "$APP/keymap" \
    > "$t/scripts/io-census/shell-own.txt"
  : > "$t/scripts/io-census-baseline.txt"
  # gate writes the tree's dylint.toml (default_roles) unless a case writes
  # its own (own_roles).
  : > "$t/.census-default-roles"
  printf '%s\n' "$t"
}
# default_roles <tree>: dylint.toml declaring the fixtures' adapter crate
# (signex_io_fs) and io-block crate (signex_io_common), by name, that the tree
# has (dylint.toml is the one list, and a declared name with no crate fails).
default_roles() {
  local adapters="" blocks=""
  [[ -d "$1/crates/signex-io-fs" ]] && adapters='"signex_io_fs"'
  [[ -d "$1/crates/signex-io-common" ]] && blocks='"signex_io_common"'
  printf '%s\n' '[signex_arch.roles]' "adapter = [$adapters]" "io-block = [$blocks]" > "$1/dylint.toml"
}
# own_roles <tree> <adapter list> [io-block list]: the case's own dylint.toml.
own_roles() {
  rm -f "$1/.census-default-roles"
  printf '%s\n' '[signex_arch.roles]' "adapter = [$2]" "io-block = [${3:-}]" > "$1/dylint.toml"
}

# put <tree> <file> <body>
put() { mkdir -p "$(dirname "$1/$2")"; printf '%s\n' "$3" > "$1/$2"; }

# The census counts helper calls from the io_call_sites lint's facts
# (scripts/io-census/collect_facts.sh). The controls run no lint: a case
# states its calls, as the lint resolves them, one per line of
# <tree>/.census-calls:
#   <site file> <line> <end line> <col> <callee file> <callee line> <name> [<trait fn of a dyn call> [unresolved]]
# and an impl fact as `impl <trait fn> <impl file> <impl line> <name>`.
# commit_base keeps the base's calls in .census-base-calls.
# calls <tree> <rows>: set the tree's calls.
calls() { printf '%s\n' "$2" > "$1/.census-calls"; }
# facts_of <root> <calls file> <out> [shell-own list [only]]: the facts
# collect_facts.sh would write for <root>, with every run (each OS and the
# cell worker) covered; with [shell-own list], the names under it join the
# names under <root>'s own list (CI collects --no-growth facts so), or with
# [only] replace them.
facts_of() {
  local key names=""
  key="$(IO_CENSUS_ROOT="$1" bash "$GATE" --tree-key 2>/dev/null)"
  [[ -n "${5:-}" ]] || names="$(cd "$1" && IO_CENSUS_ROOT="$1" bash "$GATE" --io-names 2>/dev/null || true)"
  if [[ -n "${4:-}" ]]; then
    names+=$'\n'"$(cd "$1" && IO_CENSUS_ROOT="$1" IO_CENSUS_SHELL_OWN="$4" bash "$GATE" --io-names 2>/dev/null || true)"
    names="$(printf '%s\n' "$names" | sort -u)"
  fi
  {
    for os in linux macos windows; do
      runs='["workspace"]'
      [[ "$os" == linux ]] && runs='["workspace","cell-worker"]'
      printf '{"fact":"meta","os":"%s","tree":"%s","runs":%s}\n' "$os" "$key" "$runs"
    done
    printf '%s\n' "$names" | jq -cR 'select(. != "") | {fact: "name", name: .}'
    if [[ -f "$2" ]]; then
      jq -cR 'split(" ") | select(length >= 5)
        | if .[0] == "impl" then {fact: "impl", trait_fn: .[1], impl_file: .[2], impl_line: (.[3] | tonumber), name: .[4]}
          else {fact: "call", file: .[0], line: (.[1] | tonumber), end: (.[2] | tonumber), col: (.[3] | tonumber),
                callee_file: .[4], callee_line: (.[5] | tonumber), name: .[6], dyn: (length > 7), callee: (.[7] // .[6]),
                unresolved: (.[8] == "unresolved")} end' "$2"
    fi
  } > "$3"
}
# gate <tree> [gate args...]: the census on <tree> with its facts, and with
# `--no-growth <ref>` the facts of <ref>'s tree from .census-base-calls.
gate() {
  local t="$1" ref="" prev="" a
  shift
  for a in "$@"; do [[ "$prev" == --no-growth ]] && ref="$a"; prev="$a"; done
  if [[ -f "$t/.census-default-roles" ]]; then default_roles "$t"; fi
  local head_list=""
  if [[ -n "$ref" ]] && git -C "$t" rev-parse -q --verify "$ref^{commit}" >/dev/null 2>&1; then
    rm -rf "$t/.census-base-tree"
    mkdir "$t/.census-base-tree"
    # The files the census unpacks for its base run.
    (cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE" --unpack-tree "$ref" "$t/.census-base-tree" >/dev/null 2>&1)
    # The base's names under its own list and this tree's, as CI collects
    # them; BASE_OWN_NAMES=1: under the base's own list only;
    # BASE_HEAD_NAMES_ONLY=1: under this tree's list only.
    local list="$t/scripts/io-census/shell-own.txt"
    [[ -n "${BASE_OWN_NAMES:-}" ]] && list=""
    facts_of "$t/.census-base-tree" "$t/.census-base-calls" "$t/.census-base-facts.jsonl" "$list" "${BASE_HEAD_NAMES_ONLY:-}"
    # This tree's names under its own list and the base's, as CI collects
    # them; HEAD_OWN_NAMES=1: under its own list only.
    [[ -f "$t/.census-base-tree/scripts/io-census/shell-own.txt" && -z "${HEAD_OWN_NAMES:-}" ]] && head_list="$t/.census-base-tree/scripts/io-census/shell-own.txt"
  fi
  facts_of "$t" "$t/.census-calls" "$t/.census-facts.jsonl" "$head_list"
  # NO_BASE_FACTS=1: the base has no lint facts (as in PR CI, which lints
  # the head only).
  local base_facts="$t/.census-base-facts.jsonl"
  [[ -n "${NO_BASE_FACTS:-}" ]] && base_facts=""
  (cd "$t" && IO_CENSUS_ROOT="$t" IO_CENSUS_FACTS="$t/.census-facts.jsonl" \
    IO_CENSUS_BASE_FACTS="$base_facts" bash "$GATE" "$@")
}

# expect <name> <exit> <tree> [gate args...]
expect() {
  local name="$1" want="$2" t="$3" status=0
  shift 3
  gate "$t" "$@" >"$TMP/$name.out" 2>&1 || status=$?
  if [[ $status -ne $want ]]; then
    echo "FAIL  $name — expected exit $want, gate exit $status"
    sed 's/^/      /' "$TMP/$name.out"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# case_one <name> <exit> <file> <body> [baseline line] [calls]
case_one() {
  local t
  t="$(tree "$1")"
  put "$t" "$3" "$4"
  [[ -n "${5:-}" ]] && printf '%s\n' "$5" > "$t/scripts/io-census-baseline.txt"
  [[ -n "${6:-}" ]] && calls "$t" "$6"
  expect "$1" "$2" "$t"
}

# ---- the ratchet
case_one clean 0 "$LIB" 'fn f() -> u32 { 1 }'
case_one new_fs_call 1 "$LIB" 'fn f() { std::fs::read("a"); }'
case_one listed_exact 0 "$LIB" 'fn f() { std::fs::read("a"); }' 'demo file 1'
case_one raised_count 1 "$LIB" 'fn f() { std::fs::read("a"); std::fs::write("b", ""); }' 'demo file 1'
# A total above the tree is a notice, not a failure (two queued changes that
# each lower one total must not eject each other).
case_one lower_count 0 "$LIB" 'fn f() { std::fs::read("a"); }' 'demo file 2'
case_one stale_line 0 "$LIB" 'fn f() {}' 'demo file 1'
# The gated baseline is per crate and kind, so the fn holding the IO does not
# matter to it; --report names the fn.
case_one moved_to_other_fn_passes 0 "$LIB" 'fn g() { std::fs::read("a"); }' 'demo file 1'
# reported <case> <line>: --report on the case's tree prints <line>.
reported() {
  if ! (gate "$TMP/$1" --report) 2>/dev/null | grep -xF "$2" >/dev/null; then
    echo "FAIL  $1 — --report has no line: $2"
    failures=$((failures + 1))
  fi
}
# not_reported <case> <fn key>: --report on the case's tree names no hit in <fn key>.
not_reported() {
  if (gate "$TMP/$1" --report) 2>/dev/null | grep -F "$2 " >/dev/null; then
    echo "FAIL  $1 — --report counts: $2"
    failures=$((failures + 1))
  fi
}
case_one top_level_key 0 "$LIB" 'static T: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(|| std::time::Instant::now());' 'demo clock 1'
reported top_level_key 'demo src/lib.rs::<top> clock 1'
case_one inner_fn_key 0 "$LIB" 'fn f() { fn g() { std::fs::read("a"); } }' 'demo file 1'
reported inner_fn_key 'demo src/lib.rs::g file 1'
reported moved_to_other_fn_passes 'demo src/lib.rs::g file 1'
case_one bad_baseline_line 1 "$LIB" 'fn f() {}' 'demo f file 1'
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

# ---- a #[path] belongs to the outline module right after it, through other
# attributes and comments, and to no module declared later
PLAT='#[cfg(unix)]
#[path = "unix.rs"]
mod imp;
#[cfg(windows)]
#[path = "windows.rs"]
mod imp;'
# plat_tree <name> <plat/mod.rs body after PLAT>: lib.rs declares plat; each
# platform file holds production IO.
plat_tree() {
  local t
  t="$(tree "$1")"
  put "$t" "$LIB" 'mod plat;'
  put "$t" crates/demo/src/plat/mod.rs "$PLAT
$2"
  put "$t" crates/demo/src/plat/unix.rs 'pub fn u() { std::fs::read("u"); }'
  put "$t" crates/demo/src/plat/windows.rs 'pub fn w() { std::fs::read("w"); }'
  printf '%s\n' "$t"
}
t="$(plat_tree path_consecutive_platform_mods '#[cfg(test)]
mod tests;
#[cfg(all(test, unix))]
mod tests_unix;')"
put "$t" crates/demo/src/plat/tests.rs 'fn t() { std::fs::read("t"); }'
put "$t" crates/demo/src/plat/tests_unix.rs 'fn tu() { std::fs::read("tu"); }'
printf '%s\n' 'demo file 2' > "$t/scripts/io-census-baseline.txt"
expect path_consecutive_platform_mods 0 "$t"
reported path_consecutive_platform_mods 'demo src/plat/unix.rs::u file 1'
reported path_consecutive_platform_mods 'demo src/plat/windows.rs::w file 1'
not_reported path_consecutive_platform_mods 'demo src/plat/tests.rs::t'
not_reported path_consecutive_platform_mods 'demo src/plat/tests_unix.rs::tu'
# An independent test module and a production module after the pair: the
# test module's file is test code, the production module's file is counted.
t="$(plat_tree path_then_independent_modules '#[cfg(test)]
mod tests;
mod prod;')"
put "$t" crates/demo/src/plat/tests.rs 'fn t() { std::fs::read("t"); }'
put "$t" crates/demo/src/plat/prod.rs 'pub fn p() { std::fs::read("p"); }'
printf '%s\n' 'demo file 2' > "$t/scripts/io-census-baseline.txt"
expect path_then_independent_modules 1 "$t"
reported path_then_independent_modules 'demo src/plat/prod.rs::p file 1'
not_reported path_then_independent_modules 'demo src/plat/tests.rs::t'
# Negative control: a production module right after a test #[path] module is
# production, and the test module's file stays test code.
t="$(tree path_prod_after_test_path)"
put "$t" "$LIB" '#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
mod prod;'
put "$t" crates/demo/src/lib_tests.rs 'fn t() { std::fs::read("t"); }'
put "$t" crates/demo/src/prod.rs 'pub fn p() { std::fs::read("p"); }'
expect path_prod_after_test_path 1 "$t"
reported path_prod_after_test_path 'demo src/prod.rs::p file 1'
not_reported path_prod_after_test_path 'demo src/lib_tests.rs::t'
# Comments and other attributes between a #[path] and its module, and before
# the next module.
t="$(tree path_with_comments_and_attributes)"
put "$t" "$LIB" '#[cfg(test)]
// the fixtures live beside the module
#[allow(dead_code)]
/* one more */
#[path = "fixture_impl.rs"]
#[cfg_attr(test, allow(unused))]
mod fixtures;
#[cfg(test)]
/// The unit tests.
#[allow(clippy::all)]
mod tests;'
put "$t" crates/demo/src/fixture_impl.rs 'pub fn f() { std::fs::read("f"); }'
put "$t" crates/demo/src/tests.rs 'fn t() { std::fs::read("t"); }'
expect path_with_comments_and_attributes 0 "$t"
# One file reached by a production and a test module, in either order, is
# production.
for order in prod_first test_first; do
  t="$(tree "path_same_file_$order")"
  prod_decl='#[path = "shared_impl.rs"]
mod imp;'
  test_decl='#[cfg(test)]
#[path = "shared_impl.rs"]
mod imp_in_tests;'
  if [[ "$order" == prod_first ]]; then
    put "$t" "$LIB" "$prod_decl
$test_decl"
  else
    put "$t" "$LIB" "$test_decl
$prod_decl"
  fi
  put "$t" crates/demo/src/shared_impl.rs 'pub fn s() { std::fs::read("s"); }'
  expect "path_same_file_$order" 1 "$t"
  reported "path_same_file_$order" 'demo src/shared_impl.rs::s file 1'
done
# Test modules nested under a test module, with #[path] modules on each level.
t="$(tree path_nested_test_modules)"
put "$t" "$LIB" '#[cfg(unix)]
#[path = "sys_unix.rs"]
mod sys;
#[cfg(test)]
mod tests;'
put "$t" crates/demo/src/sys_unix.rs 'pub fn s() {}'
put "$t" crates/demo/src/tests.rs '#[cfg(unix)]
#[path = "unix_cases.rs"]
mod unix_cases;
mod helpers;'
put "$t" crates/demo/src/unix_cases.rs 'fn u() { std::fs::read("u"); }'
put "$t" crates/demo/src/tests/helpers.rs 'mod deep;
fn h() { std::fs::read("h"); }'
put "$t" crates/demo/src/tests/helpers/deep.rs 'fn d() { std::fs::read("d"); }'
expect path_nested_test_modules 0 "$t"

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
case_one domain_clock_as_value 0 crates/signex-library/src/a.rs 'fn f(t: Option<DateTime<Utc>>) { t.unwrap_or_else(Utc::now); }' 'signex-library clock 1'
case_one domain_open_options_open 0 crates/signex-library/src/a.rs 'fn f() { fs::OpenOptions::new().read(true).open("a"); }' 'signex-library file 2'
case_one domain_client_request 0 crates/signex-library/src/a.rs 'use reqwest::blocking::Client;
fn f(&self) { self.client.post(url); }' 'signex-library network 1'
case_one domain_io_in_macro 0 crates/signex-library/src/a.rs 'fn f() { format!("{} {:?}", Uuid::now_v7().simple(), fs::read("a")); }' 'signex-library file 1
signex-library random 1'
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
  if ! grep -qF -- "$2" "$TMP/$1.out"; then
    echo "FAIL  $1 — output does not say: $2"
    failures=$((failures + 1))
  fi
}
# said_lines <case> <lines>: the case's output holds <lines>, in a row (grep
# -F reads a multi-line pattern as one pattern per line).
# An unanchored substring match: it relies on the block's fixed leading indentation.
said_lines() {
  if [[ "$(<"$TMP/$1.out")" != *"$2"* ]]; then
    echo "FAIL  $1 — output does not say, in a row:"
    printf '%s\n' "$2"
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
}' 'demo file 1'

# ---- callers of IO functions (helpers), one level, from the lint's facts.
CALLER='fn read_it() { std::fs::read("a"); }
pub fn load() { read_it(); }
fn user() { load(); }'
CALLER_FACTS="$LIB 2 2 17 $LIB 1 read_it
$LIB 3 3 13 $LIB 2 load"
case_one caller_of_private_io_fn 0 "$LIB" "$CALLER" 'demo file 1
demo helper 1' "$CALLER_FACTS"
reported caller_of_private_io_fn 'demo src/lib.rs::load helper 1'
# A caller of a caller is not counted: `user` calls `load`, which holds only a
# helper hit, so a total of 2 helper calls is too high (a notice).
case_one caller_of_caller_not_counted 0 "$LIB" "$CALLER" 'demo file 1
demo helper 2' "$CALLER_FACTS"
said caller_of_caller_not_counted 'demo helper (listed 2, found 1)'
case_one caller_not_on_baseline 1 "$LIB" "$CALLER" 'demo file 1' "$CALLER_FACTS"
case_one recursion_not_a_caller 0 "$LIB" 'fn walk(n: u32) { std::fs::read("a"); if n > 0 { walk(n - 1); } }' 'demo file 1' \
  "$LIB 1 1 52 $LIB 1 walk"
# A call in another crate counts as the lint resolved it.
t="$(tree caller_in_other_crate)"
put "$t" "$LIB" 'pub fn load_prefs() { std::fs::read("a"); }'
put "$t" crates/other/src/lib.rs 'fn user() { demo::load_prefs(); }'
calls "$t" "crates/other/src/lib.rs 1 1 13 $LIB 1 load_prefs"
printf '%s\n' 'demo file 1' 'other helper 1' > "$t/scripts/io-census-baseline.txt"
expect caller_in_other_crate 0 "$t"
reported caller_in_other_crate 'other src/lib.rs::user helper 1'
# Same name, other fn: only the call the lint resolved to the IO fn counts
# (the guessed tier the name-based census had, #3484).
t="$(tree same_name_non_io_not_counted)"
put "$t" "$LIB" 'mod confine;
mod other;
fn user() { confine::resolve(); other::resolve(); }'
put "$t" crates/demo/src/confine.rs 'pub fn resolve() { std::fs::read("a"); }'
put "$t" crates/demo/src/other.rs 'pub fn resolve() {}'
calls "$t" "$LIB 3 3 13 crates/demo/src/confine.rs 1 resolve
$LIB 3 3 34 crates/demo/src/other.rs 1 resolve"
printf '%s\n' 'demo file 1' 'demo helper 1' > "$t/scripts/io-census-baseline.txt"
expect same_name_non_io_not_counted 0 "$t"
reported same_name_non_io_not_counted 'demo src/lib.rs::user helper 1'
# A trait method call that statically lands on an IO impl counts (concrete
# receiver or `<Io as Runner>::run`). A `dyn` or generic call is a port call,
# not the caller's IO, even when an impl does IO: that IO counts in the impl
# (decided 2026-12-05, #3484). The call on the pure impl does not count.
t="$(tree trait_impl_and_dyn)"
put "$t" "$LIB" 'pub trait Runner { fn run(&self); }
pub struct Io;
impl Runner for Io { fn run(&self) { std::fs::read("a"); } }
pub struct Pure;
impl Runner for Pure { fn run(&self) {} }
fn on_io(x: &Io) { x.run(); }
fn on_pure(x: &Pure) { x.run(); }
fn on_dyn(x: &dyn Runner) { x.run(); }
fn on_generic<R: Runner>(x: &R) { x.run(); }
fn on_qualified(x: &Io) { <Io as Runner>::run(x); }'
calls "$t" "impl demo::Runner::run $LIB 3 run
impl demo::Runner::run $LIB 5 run
$LIB 6 6 20 $LIB 3 run
$LIB 7 7 24 $LIB 5 run
$LIB 8 8 29 $LIB 1 run demo::Runner::run
$LIB 9 9 35 $LIB 1 run demo::Runner::run
$LIB 10 10 27 $LIB 3 run"
printf '%s\n' 'demo file 1' 'demo helper 2' > "$t/scripts/io-census-baseline.txt"
expect trait_impl_and_dyn 0 "$t"
reported trait_impl_and_dyn 'demo src/lib.rs::on_io helper 1'
reported trait_impl_and_dyn 'demo src/lib.rs::on_qualified helper 1'
not_reported trait_impl_and_dyn 'demo src/lib.rs::on_dyn'
not_reported trait_impl_and_dyn 'demo src/lib.rs::on_generic'
not_reported trait_impl_and_dyn 'demo src/lib.rs::on_pure'
# A `dyn` call of a trait method whose own default body does IO counts (the
# body is shared code, not a port impl), also with no impl that overrides it.
t="$(tree trait_default_body_dyn)"
put "$t" "$LIB" 'pub trait Store { fn save(&self) { std::fs::write("a", ""); } }
pub struct S;
impl Store for S {}
fn on_dyn(x: &dyn Store) { x.save(); }'
calls "$t" "$LIB 4 4 29 $LIB 1 save demo::Store::save"
printf '%s\n' 'demo file 1' 'demo helper 1' > "$t/scripts/io-census-baseline.txt"
expect trait_default_body_dyn 0 "$t"
reported trait_default_body_dyn 'demo src/lib.rs::on_dyn helper 1'
# The IO default body stays shared code when an impl overrides it with a
# pure fn: the dyn call still counts.
t="$(tree default_body_io_impl_pure)"
put "$t" "$LIB" 'pub trait Store { fn save(&self) { std::fs::write("a", ""); } }
pub struct P;
impl Store for P { fn save(&self) {} }
fn on_dyn(x: &dyn Store) { x.save(); }'
calls "$t" "impl demo::Store::save $LIB 3 save
$LIB 4 4 29 $LIB 1 save demo::Store::save"
printf '%s\n' 'demo file 1' 'demo helper 1' > "$t/scripts/io-census-baseline.txt"
expect default_body_io_impl_pure 0 "$t"
reported default_body_io_impl_pure 'demo src/lib.rs::on_dyn helper 1'
# A pure default body with an impl overriding it with IO: the dyn call is a
# port call, not counted; the impl's own IO is.
t="$(tree default_body_pure_impl_io)"
put "$t" "$LIB" 'pub trait Store { fn save(&self) {} }
pub struct Io;
impl Store for Io { fn save(&self) { std::fs::write("a", ""); } }
fn on_dyn(x: &dyn Store) { x.save(); }'
calls "$t" "impl demo::Store::save $LIB 3 save
$LIB 4 4 29 $LIB 1 save demo::Store::save"
printf '%s\n' 'demo file 1' > "$t/scripts/io-census-baseline.txt"
expect default_body_pure_impl_io 0 "$t"
reported default_body_pure_impl_io 'demo src/lib.rs::save file 1'
not_reported default_body_pure_impl_io 'demo src/lib.rs::on_dyn'
# A trait method call on a concrete receiver the lint could not resolve
# (`unresolved`) is no port call: it counts when an impl is IO.
t="$(tree unresolved_static_call)"
put "$t" "$LIB" 'pub trait Runner { fn run(&self); }
pub struct Io;
impl Runner for Io { fn run(&self) { std::fs::read("a"); } }
fn on_io(x: &Io) { x.run(); }
fn on_dyn(x: &dyn Runner) { x.run(); }'
calls "$t" "impl demo::Runner::run $LIB 3 run
$LIB 4 4 20 $LIB 1 run demo::Runner::run unresolved
$LIB 5 5 29 $LIB 1 run demo::Runner::run"
printf '%s\n' 'demo file 1' 'demo helper 1' > "$t/scripts/io-census-baseline.txt"
expect unresolved_static_call 0 "$t"
reported unresolved_static_call 'demo src/lib.rs::on_io helper 1'
not_reported unresolved_static_call 'demo src/lib.rs::on_dyn'
# A call in test code, a shell-own path or a declared adapter crate is no
# helper hit.
t="$(tree caller_out_of_scope)"
put "$t" "$LIB" 'pub fn load() { std::fs::read("a"); }
#[cfg(test)]
mod tests { fn t() { crate::load(); } }'
put "$t" "$APP/keymap/x.rs" 'fn k() { demo::load(); }'
put "$t" crates/signex-io-fs/src/lib.rs 'fn a() { demo::load(); }'
calls "$t" "$LIB 3 3 22 $LIB 1 load
$APP/keymap/x.rs 1 1 10 $LIB 1 load
crates/signex-io-fs/src/lib.rs 1 1 10 $LIB 1 load"
printf '%s\n' 'demo file 1' > "$t/scripts/io-census-baseline.txt"
expect caller_out_of_scope 0 "$t"
# The lib and the test build report one call twice: counted once.
case_one duplicate_fact_counted_once 0 "$LIB" "$CALLER" 'demo file 1
demo helper 1' "$CALLER_FACTS
$LIB 2 2 17 $LIB 1 read_it"

# ---- the facts: missing, from another tree, or without a name stop the
# census (no fall back to names); a partial set is a notice, and --generate
# refuses it.
t="$(tree facts_missing)"
put "$t" "$LIB" 'fn f() { std::fs::read("a"); }'
printf '%s\n' 'demo file 1' > "$t/scripts/io-census-baseline.txt"
status=0
(cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE") > "$TMP/facts_missing.out" 2>&1 || status=$?
if [[ $status -ne 2 ]] || ! grep -q 'no lint facts' "$TMP/facts_missing.out"; then
  echo "FAIL  facts_missing — expected exit 2 naming the missing facts, gate exit $status"
  failures=$((failures + 1))
else
  echo "ok    facts_missing"
fi
# run_with_facts <name> <exit> <tree> <facts file> <text> [gate args..]: the
# census with a hand-made facts file; its output must say <text>.
run_with_facts() {
  local name="$1" want="$2" t="$3" facts="$4" text="$5" status=0
  shift 5
  (cd "$t" && IO_CENSUS_ROOT="$t" IO_CENSUS_FACTS="$facts" bash "$GATE" "$@") > "$TMP/$name.out" 2>&1 || status=$?
  if [[ $status -ne $want ]] || ! grep -qF -- "$text" "$TMP/$name.out"; then
    echo "FAIL  $name — expected exit $want saying: $text; gate exit $status"
    sed 's/^/      /' "$TMP/$name.out"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}
facts_of "$t" /dev/null "$TMP/facts_stale.jsonl"
put "$t" "$LIB" 'fn f() { std::fs::read("b"); }'
run_with_facts facts_stale 2 "$t" "$TMP/facts_stale.jsonl" 'come from another tree'
facts_of "$t" /dev/null "$TMP/facts_names.jsonl"
grep -v '"fact":"name"' "$TMP/facts_names.jsonl" > "$TMP/facts_no_names.jsonl"
run_with_facts facts_without_names 2 "$t" "$TMP/facts_no_names.jsonl" 'collected without these IO function names'
grep -v '"os":"windows"' "$TMP/facts_names.jsonl" > "$TMP/facts_partial.jsonl"
run_with_facts facts_partial_notice 0 "$t" "$TMP/facts_partial.jsonl" 'lack these runs: windows/workspace'
run_with_facts facts_partial_generate 2 "$t" "$TMP/facts_partial.jsonl" '--generate needs the lint facts of every run' --generate
git -C "$t" init -q
git -C "$t" -c user.name=t -c user.email=t@t add -A
git -C "$t" -c user.name=t -c user.email=t@t commit -qm base
run_with_facts facts_partial_no_growth 2 "$t" "$TMP/facts_partial.jsonl" '--no-growth needs the lint facts of the runs in IO_CENSUS_REQUIRED_RUNS' --no-growth HEAD
# The tree key covers the manifests and the lint config too: facts of a tree
# with another Cargo.toml are stale.
facts_of "$t" /dev/null "$TMP/facts_manifest.jsonl"
put "$t" crates/demo/Cargo.toml '[features]
extra = []'
run_with_facts facts_stale_manifest 2 "$t" "$TMP/facts_manifest.jsonl" 'come from another tree'
facts_of "$t" /dev/null "$TMP/facts_config.jsonl"
printf '%s\n' '# another policy' >> "$t/dylint.toml"
run_with_facts facts_stale_config 2 "$t" "$TMP/facts_config.jsonl" 'come from another tree'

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
# --hits-all and --base-run (the --no-growth base run) fail the same way.
expect hits_all_with_suppression 1 "$t" --hits-all
expect base_run_with_suppression 1 "$t" --base-run
t="$(tree hits_all_with_bad_shell_own)"
put "$t" "$LIB" 'fn f() {}'
printf '%s\n' "$APP/keymap" > "$t/scripts/io-census/shell-own.txt"
expect hits_all_with_bad_shell_own 1 "$t" --hits-all
expect base_run_with_bad_shell_own 1 "$t" --base-run
t="$(tree base_run_prints)"
put "$t" "$LIB" 'fn f() { std::fs::read("a"); }'
expect hits_all_prints 0 "$t" --hits-all
expect base_run_prints 0 "$t" --base-run
# --base-run prints the totals and the watched lines.
said base_run_prints 'T demo file 1'
said base_run_prints $'W\tcrates/demo/src/lib.rs\t1\tfile'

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
for p in fonts/erc.rs fonts/library_origins.rs fonts/agent_modes.rs fonts/extension_prefs.rs \
         fonts/component_class.rs fonts/setup_profiles.rs fonts/mod.rs fonts/prefs_file.rs fonts/misc.rs fonts/catalog.rs \
         panels/components_panel/global_prefs.rs; do
  put "$t" "$APP/$p" "fn core_$(basename "$p" .rs)() { std::fs::read(\"a\"); }"
done
put "$t" crates/signex-cli/src/agent_log.rs 'fn journal() { std::fs::read("a"); }'
expect real_shell_own_list_counts_core_scope 1 "$t"
printf '%s\n' 'signex-app file 11' 'signex-cli file 1' > "$t/scripts/io-census-baseline.txt"
expect real_shell_own_list_baselined 0 "$t"
for p in fonts/erc.rs fonts/library_origins.rs fonts/agent_modes.rs fonts/extension_prefs.rs \
         fonts/component_class.rs fonts/setup_profiles.rs fonts/mod.rs fonts/prefs_file.rs fonts/misc.rs fonts/catalog.rs \
         panels/components_panel/global_prefs.rs; do
  if ! (gate "$t" --report) 2>/dev/null | grep -xF "signex-app src/$p::core_$(basename "$p" .rs) file 1" >/dev/null; then
    echo "FAIL  real_shell_own_list — $p is not counted"
    failures=$((failures + 1))
  fi
done

# ---- --generate only shrinks
t="$(tree generate_shrinks)"
put "$t" "$LIB" 'fn f() { std::fs::read("a"); }'
printf '%s\n' 'demo file 3' 'demo clock 1' > "$t/scripts/io-census-baseline.txt"
expect generate_shrinks 0 "$t" --generate
expect generate_shrinks_then_passes 0 "$t"
t="$(tree generate_refuses_growth)"
put "$t" "$LIB" 'fn f() { std::fs::read("a"); std::fs::read("b"); }'
printf '%s\n' 'demo file 1' > "$t/scripts/io-census-baseline.txt"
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
  printf '%s\n' 'demo file 1' > "$t/scripts/io-census-baseline.txt"
  git -C "$t" init -q
  git -C "$t" -c user.name=t -c user.email=t@t add -A
  git -C "$t" -c user.name=t -c user.email=t@t commit -qm base
  printf '%s\n' "$t"
}
# commit_base <tree>: generate the baseline, commit as the base, and keep the
# tree's calls as the base's.
commit_base() {
  rm -f "$1/scripts/io-census-baseline.txt"
  (gate "$1" --generate) >/dev/null 2>&1
  if [[ -f "$1/.census-calls" ]]; then cp "$1/.census-calls" "$1/.census-base-calls"; else rm -f "$1/.census-base-calls"; fi
  git -C "$1" init -q
  git -C "$1" -c user.name=t -c user.email=t@t add -A
  git -C "$1" -c user.name=t -c user.email=t@t commit -qm base
}
# pair_repo <name> <base lib.rs>: committed base with its generated baseline.
pair_repo() {
  local t
  t="$(tree "$1")"
  put "$t" "$LIB" "$2"
  commit_base "$t"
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
printf '%s\n' 'demo file 2' > "$t/scripts/io-census-baseline.txt"
expect no_growth_baseline_added 1 "$t" --no-growth HEAD
said no_growth_baseline_added 'grew against HEAD'
said no_growth_baseline_added 'adds or edits IO lines'
# An edit to an existing IO line fails on the diff, the total unchanged.
t="$(repo no_growth_line_edited)"
put "$t" "$LIB" 'fn f() {
    let x = 1;
    std::fs::read("b");
}'
expect no_growth_line_edited 1 "$t" --no-growth HEAD
said no_growth_line_edited 'src/lib.rs:3  file'
# An edit elsewhere in a fn with IO passes.
t="$(repo no_growth_other_line_edited)"
put "$t" "$LIB" 'fn f() {
    let x = 2;
    std::fs::read("a");
}'
expect no_growth_other_line_edited 0 "$t" --no-growth HEAD
# Renaming the fn that holds the IO passes.
t="$(repo no_growth_fn_renamed)"
put "$t" "$LIB" 'fn read_settings() {
    let x = 1;
    std::fs::read("a");
}'
expect no_growth_fn_renamed 0 "$t" --no-growth HEAD
# Moving the IO call to another fn in the crate passes (git pairs the line).
t="$(repo no_growth_call_moved)"
put "$t" "$LIB" 'fn f() {
    let x = 1;
}
fn g() {
    std::fs::read("a");
}'
expect no_growth_call_moved 0 "$t" --no-growth HEAD
# Lowering a total without lowering the baseline is a notice (the merge
# queue: a second change that lowers the same total must not be ejected),
# and the fns edited in that crate are named for review.
t="$(repo no_growth_total_not_lowered)"
put "$t" "$LIB" 'fn f() {
    let x = 1;
}'
expect no_growth_total_not_lowered 0 "$t" --no-growth HEAD
said no_growth_total_not_lowered 'notice — no IO left for these totals'
said no_growth_total_not_lowered 'demo file (listed 1, found 0)'
said no_growth_total_not_lowered 'crates/demo/src/lib.rs::f'
# The growth message names the fn whose count rose.
said no_growth_baseline_added 'demo src/lib.rs::g file (0 in the base, 1 now)'
# Direct IO inside a signex-io-* crate is not counted (ADR-0006: that is where
# core-scope IO goes)..
case_one io_crate_exempt 0 crates/signex-io-fs/src/lib.rs 'pub fn read() { std::fs::read("a"); }'
# ..and no other crate may depend on one unless adapter-users.txt lists it
# (ADR-0006: only configurators name an adapter crate), whatever it calls: a
# pub wrapper of a private IO fn, a trait method, or nothing.
ADAPTER_FS='fn raw() { std::fs::read("a"); }
pub fn go() { raw(); }
pub struct Store;
impl Port for Store { fn load(&self) {} }'
n=0
for toml in '[dependencies]
signex-io-fs = { path = "../signex-io-fs" }' "[target.'cfg(unix)'.dependencies]
signex-io-fs.workspace = true" '[dependencies.signex-io-fs]
path = "../signex-io-fs"' '[build-dependencies]
fs = { package = "signex-io-fs", path = "../signex-io-fs" }'; do
  n=$((n + 1))
  t="$(tree "adapter_dependency_$n")"
  put "$t" "$LIB" 'fn f(s: &signex_io_fs::Store) { signex_io_fs::go(); signex_io_fs::Store::load(s); }'
  put "$t" crates/signex-io-fs/src/lib.rs "$ADAPTER_FS"
  put "$t" crates/demo/Cargo.toml "$toml"
  expect "adapter_dependency_$n" 1 "$t"
  said "adapter_dependency_$n" 'demo -> signex-io-fs'
done
# Edges found by resolved path: a root [workspace.dependencies] rename, and an
# adapter declared by its package's crate name (`fsio`) in another folder.
t="$(tree adapter_workspace_rename)"
put "$t" "$LIB" 'fn f() { fs::go(); }'
put "$t" crates/signex-io-fs/src/lib.rs "$ADAPTER_FS"
put "$t" Cargo.toml '[workspace.dependencies]
fs = { package = "signex-io-fs", path = "crates/signex-io-fs" }'
put "$t" crates/demo/Cargo.toml '[dependencies]
fs.workspace = true'
expect adapter_workspace_rename 1 "$t"
said adapter_workspace_rename 'demo -> signex-io-fs'
t="$(tree adapter_package_renamed)"
put "$t" "$LIB" 'fn f() { fsio::go(); }'
put "$t" crates/signex-io-fs/src/lib.rs "$ADAPTER_FS"
put "$t" crates/signex-io-fs/Cargo.toml '[package]
name = "fsio"'
put "$t" crates/demo/Cargo.toml '[dependencies]
fsio = { path = "../signex-io-fs" }'
own_roles "$t" '"fsio"'
expect adapter_package_renamed 1 "$t"
said adapter_package_renamed 'demo -> signex-io-fs'
# Only the declared list makes an adapter: a crate named like one but not
# declared is counted (its IO, its callers) and others may depend on it; a
# pattern entry in the list fails.
t="$(tree undeclared_io_named_crate_counted)"
put "$t" crates/signex-io-x/src/lib.rs 'pub fn read() { std::fs::read("a"); }'
put "$t" crates/demo/Cargo.toml '[dependencies]
signex-io-x = { path = "../signex-io-x" }'
put "$t" "$LIB" 'fn f() { signex_io_x::read(); }'
calls "$t" "$LIB 1 1 10 crates/signex-io-x/src/lib.rs 1 read"
expect undeclared_io_named_crate_counted 1 "$t"
said undeclared_io_named_crate_counted 'signex-io-x file (listed 0, found 1)'
said undeclared_io_named_crate_counted 'demo helper (listed 0, found 1)'
printf '%s\n' 'signex-io-x file 1' 'demo helper 1' > "$t/scripts/io-census-baseline.txt"
expect undeclared_io_named_crate_baselined 0 "$t"
own_roles "$t" '"signex_io_x"'
expect declared_adapter_exempt 1 "$t"
said declared_adapter_exempt 'demo -> signex-io-x'
said declared_adapter_exempt 'no IO left for these totals'
own_roles "$t" '"signex_io_*"'
expect adapter_pattern_rejected 1 "$t"
said adapter_pattern_rejected 'declares an adapter by a pattern'
# A declared name with no crate fails: a later crate of that name would leave
# the census unreviewed.
own_roles "$t" '"signex_io_x", "signex_io_nope"'
expect unmatched_adapter_entry_fails 1 "$t"
said unmatched_adapter_entry_fails 'do not exist under crates/; delete or correct them: signex_io_nope'
# Declaring a crate the base already has (undeclared there) would take its IO
# out of the census without a port: it fails under --no-growth. A crate new
# in this change may be declared.
t="$(tree existing_crate_newly_declared_adapter_fails)"
put "$t" crates/tool/src/lib.rs 'pub fn read() { std::fs::read("a"); }'
own_roles "$t" ''
printf '%s\n' 'tool file 1' > "$t/scripts/io-census-baseline.txt"
commit_base "$t"
own_roles "$t" '"tool"'
expect existing_crate_newly_declared_adapter_fails 1 "$t" --no-growth HEAD
said existing_crate_newly_declared_adapter_fails 'crates that HEAD already has, undeclared'
said existing_crate_newly_declared_adapter_fails '    tool'
t="$(tree new_crate_declared_adapter_passes)"
own_roles "$t" ''
commit_base "$t"
put "$t" crates/signex-io-new/src/lib.rs 'pub fn read() { std::fs::read("a"); }'
own_roles "$t" '"signex_io_new"'
git -C "$t" add -A
expect new_crate_declared_adapter_passes 0 "$t" --no-growth HEAD
said new_crate_declared_adapter_passes 'adapter crates new against HEAD'
# The same crate under a new package name is no new crate: renaming the
# package in place and then declaring it fails, and so does any change that
# declares a new adapter while an undeclared crate of the base is gone (the
# folder and the package renamed, whatever the files' content).
t="$(tree package_renamed_in_place_then_declared_fails)"
put "$t" crates/tool/src/lib.rs 'pub fn read() { std::fs::read("a"); }'
put "$t" crates/tool/Cargo.toml '[package]
name = "tool"'
own_roles "$t" ''
printf '%s\n' 'tool file 1' > "$t/scripts/io-census-baseline.txt"
commit_base "$t"
put "$t" crates/tool/Cargo.toml '[package]
name = "signex-io-tool"'
own_roles "$t" '"signex_io_tool"'
git -C "$t" add -A
expect package_renamed_in_place_then_declared_fails 1 "$t" --no-growth HEAD
said package_renamed_in_place_then_declared_fails 'crates/tool (the base has this folder as an undeclared crate)'
# The whole crate renamed, folder and package, with its file padded past
# git's rename similarity: still caught, since the base crate is gone.
t="$(tree padded_whole_crate_rename_fails)"
put "$t" crates/tool/src/lib.rs 'pub fn read() { std::fs::read("a"); }
pub fn write() { std::fs::write("a", "b"); }'
put "$t" crates/tool/Cargo.toml '[package]
name = "tool"'
own_roles "$t" ''
printf '%s\n' 'tool file 2' > "$t/scripts/io-census-baseline.txt"
commit_base "$t"
git -C "$t" mv crates/tool crates/signex-io-tool
put "$t" crates/signex-io-tool/Cargo.toml '[package]
name = "signex-io-tool"'
padding=""
for n in $(seq 1 40); do padding+="// padding line $n"$'\n'; done
put "$t" crates/signex-io-tool/src/lib.rs "${padding}pub fn read() { std::fs::read(\"a\"); }
pub fn write() { std::fs::write(\"a\", \"b\"); }"
own_roles "$t" '"signex_io_tool"'
git -C "$t" add -A
expect padded_whole_crate_rename_fails 1 "$t" --no-growth HEAD
said padded_whole_crate_rename_fails 'crates/tool (an undeclared crate of the base, gone while an adapter is declared)'
said padded_whole_crate_rename_fails 'tool (2 in the base, 0 now)'
# A file left in the old folder does not keep the crate: a crate is its
# manifest.
t="$(tree whole_crate_rename_with_leftover_file_fails)"
put "$t" crates/tool/src/lib.rs 'pub fn read() { std::fs::read("a"); }'
put "$t" crates/tool/Cargo.toml '[package]
name = "tool"'
own_roles "$t" ''
printf '%s\n' 'tool file 1' > "$t/scripts/io-census-baseline.txt"
commit_base "$t"
git -C "$t" mv crates/tool crates/signex-io-tool
put "$t" crates/signex-io-tool/Cargo.toml '[package]
name = "signex-io-tool"'
put "$t" crates/tool/README.md 'moved'
own_roles "$t" '"signex_io_tool"'
git -C "$t" add -A
expect whole_crate_rename_with_leftover_file_fails 1 "$t" --no-growth HEAD
said whole_crate_rename_with_leftover_file_fails 'crates/tool (an undeclared crate of the base, gone while an adapter is declared)'
# An honest migration (ADR-0006): one module moved into a new adapter crate,
# the source crate stays.
t="$(tree honest_module_moved_into_new_adapter_passes)"
put "$t" crates/app/src/lib.rs 'mod io;
pub fn run() {}'
put "$t" crates/app/src/io.rs 'pub fn read() { std::fs::read("a"); }'
own_roles "$t" ''
commit_base "$t"
mkdir -p "$t/crates/signex-io-fs/src"
git -C "$t" mv crates/app/src/io.rs crates/signex-io-fs/src/lib.rs
put "$t" crates/app/src/lib.rs 'pub fn run() {}'
own_roles "$t" '"signex_io_fs"'
git -C "$t" add -A
expect honest_module_moved_into_new_adapter_passes 0 "$t" --no-growth HEAD
said honest_module_moved_into_new_adapter_passes 'adapter crates new against HEAD'
# A listed configurator file passes; another file of its crate that names
# the adapter fails, and so does a renamed adapter dependency.
t="$(tree adapter_user_listed)"
put "$t" crates/demo/src/main.rs '// Wires signex_io_fs in.
fn main() { signex_io_fs::go(); }'
put "$t" crates/signex-io-fs/src/lib.rs "$ADAPTER_FS"
put "$t" crates/demo/Cargo.toml '[dependencies]
signex-io-fs = { path = "../signex-io-fs" }'
printf '%s\n' '# configurators' 'crates/demo/src/main.rs' > "$t/scripts/io-census/adapter-users.txt"
expect adapter_user_listed 0 "$t"
put "$t" crates/demo/src/wiring.rs '// signex_io_fs in a comment is fine.
use signex_io_fs::Store;'
expect adapter_token_outside_listed_file 1 "$t"
said adapter_token_outside_listed_file 'crates/demo/src/wiring.rs:2'
# The name is read as syntax: a URL with `//` before it on the line does not
# hide it..
put "$t" crates/demo/src/wiring.rs 'pub fn f() { g("http://x", signex_io_fs::load()); }'
expect adapter_name_after_url 1 "$t"
said adapter_name_after_url 'crates/demo/src/wiring.rs:1'
# ..and a block comment or a string is no name.
put "$t" crates/demo/src/wiring.rs '/* see signex_io_fs */
pub fn f() -> &'"'"'static str { "signex_io_fs" }'
expect adapter_name_in_comment_or_string 0 "$t"
# A leading `::` roots the path at the crate name, which is still a name.
put "$t" crates/demo/src/wiring.rs 'pub fn f() { ::signex_io_fs::load(); }'
expect adapter_leading_colon_call 1 "$t"
said adapter_leading_colon_call 'crates/demo/src/wiring.rs:1'
put "$t" crates/demo/src/wiring.rs 'use ::signex_io_fs::load;'
expect adapter_leading_colon_use 1 "$t"
said adapter_leading_colon_use 'crates/demo/src/wiring.rs:1'
put "$t" crates/demo/src/wiring.rs 'use ::signex_io_fs::{load, save};'
expect adapter_leading_colon_use_list 1 "$t"
said adapter_leading_colon_use_list 'crates/demo/src/wiring.rs:1'
# A raw identifier (`r#`) names the same crate.
put "$t" crates/demo/src/wiring.rs 'use r#signex_io_fs::load;
pub fn f() { r#signex_io_fs::load(); }
pub fn g() { ::r#signex_io_fs::load(); }'
expect adapter_raw_ident 1 "$t"
said adapter_raw_ident 'crates/demo/src/wiring.rs:1'
said adapter_raw_ident 'crates/demo/src/wiring.rs:2'
said adapter_raw_ident 'crates/demo/src/wiring.rs:3'
rm "$t/crates/demo/src/wiring.rs"
# A listed file may not re-export the adapter (it would hand it to files
# that are not listed).
put "$t" crates/demo/src/main.rs 'pub use signex_io_fs as io;
fn main() { signex_io_fs::go(); }'
expect adapter_reexport 1 "$t"
said adapter_reexport 'crates/demo/src/main.rs:1  pub use'
put "$t" crates/demo/src/main.rs 'pub use r#signex_io_fs::load;
fn main() { signex_io_fs::go(); }'
expect adapter_raw_ident_reexport 1 "$t"
said adapter_raw_ident_reexport 'crates/demo/src/main.rs:1  pub use'
put "$t" crates/demo/src/main.rs 'fn main() { signex_io_fs::go(); }'
put "$t" crates/demo/Cargo.toml '[dependencies]
fs = { package = "signex-io-fs", path = "../signex-io-fs" }'
expect adapter_listed_renamed 1 "$t"
said adapter_listed_renamed 'renamed to `fs`'
printf '%s\n' 'crates/demo/src/gone.rs' > "$t/scripts/io-census/adapter-users.txt"
expect adapter_users_missing_file 1 "$t"
said adapter_users_missing_file 'lists crates/demo/src/gone.rs, which is not a file'
t="$(tree adapter_dev_dependency)"
put "$t" "$LIB" 'fn f() {}
#[cfg(test)]
mod tests { fn t() { signex_io_fs::load(); } }'
put "$t" crates/signex-io-fs/src/lib.rs "$ADAPTER_FS"
put "$t" crates/demo/Cargo.toml '[dev-dependencies]
signex-io-fs = { path = "../signex-io-fs" }'
expect adapter_dev_dependency 0 "$t"
# An adapter may depend on, and name, a shared io-block crate unlisted; the
# io-block crate's own IO is out of the census, as an adapter's is (decided
# 2026-12-16, Hakan).
t="$(tree adapter_on_shared_block)"
put "$t" "$LIB" 'fn f() {}'
put "$t" crates/signex-io-common/src/lib.rs 'pub fn helper() { std::fs::read("a"); }'
put "$t" crates/signex-io-fs/src/lib.rs "$ADAPTER_FS
fn h() { signex_io_common::helper(); }"
put "$t" crates/signex-io-fs/Cargo.toml '[dependencies]
signex-io-common = { path = "../signex-io-common" }'
expect adapter_on_shared_block 0 "$t"
# An adapter never depends on another adapter: shared code goes in an
# io-block crate. This closes the census's old documented limit.
t="$(tree adapter_on_adapter)"
put "$t" "$LIB" 'fn f() {}'
put "$t" crates/signex-io-x/src/lib.rs 'pub fn helper() {}'
put "$t" crates/signex-io-fs/src/lib.rs "$ADAPTER_FS"
put "$t" crates/signex-io-fs/Cargo.toml '[dependencies]
signex-io-x = { path = "../signex-io-x" }'
own_roles "$t" '"signex_io_fs", "signex_io_x"'
expect adapter_on_adapter 1 "$t"
said adapter_on_adapter 'signex-io-fs -> signex-io-x: an adapter on another adapter'
put "$t" crates/signex-io-fs/Cargo.toml '[build-dependencies]
signex-io-x = { path = "../signex-io-x" }'
expect adapter_build_dep_on_adapter 1 "$t"
said adapter_build_dep_on_adapter 'signex-io-fs -> signex-io-x (build): an adapter on another adapter'
put "$t" crates/signex-io-fs/Cargo.toml '[dev-dependencies]
signex-io-x = { path = "../signex-io-x" }'
expect adapter_dev_dep_on_adapter 1 "$t"
said adapter_dev_dep_on_adapter 'signex-io-fs -> signex-io-x (dev): an adapter on another adapter'
# Only an adapter depends on an io-block crate: not an unlisted crate, not a
# listed configurator, not another io-block crate.
t="$(tree io_block_on_unlisted_crate)"
put "$t" "$LIB" 'fn f() {}'
put "$t" crates/signex-io-common/src/lib.rs 'pub fn helper() {}'
put "$t" crates/demo/Cargo.toml '[dependencies]
signex-io-common = { path = "../signex-io-common" }'
expect io_block_on_unlisted_crate 1 "$t"
said io_block_on_unlisted_crate 'demo -> signex-io-common: only an adapter crate depends on an io-block crate'
put "$t" crates/demo/src/main.rs 'fn main() {}'
printf '%s\n' 'crates/demo/src/main.rs' > "$t/scripts/io-census/adapter-users.txt"
expect io_block_on_configurator 1 "$t"
said io_block_on_configurator 'demo -> signex-io-common: only an adapter crate depends on an io-block crate'
t="$(tree io_block_on_io_block)"
put "$t" "$LIB" 'fn f() {}'
put "$t" crates/signex-io-base/src/lib.rs 'pub fn helper() {}'
put "$t" crates/signex-io-common/src/lib.rs 'pub fn helper() {}'
put "$t" crates/signex-io-common/Cargo.toml '[dependencies]
signex-io-base = { path = "../signex-io-base" }'
own_roles "$t" '' '"signex_io_common", "signex_io_base"'
expect io_block_on_io_block 1 "$t"
said io_block_on_io_block 'signex-io-common -> signex-io-base: only an adapter crate depends on an io-block crate'
# A dev-dependency on an io-block crate from a non-adapter fails too (no
# exemption was decided); an adapter's dev-dependency on one passes.
t="$(tree app_dev_dep_on_io_block)"
put "$t" "$LIB" 'fn f() {}'
put "$t" crates/signex-io-common/src/lib.rs 'pub fn helper() {}'
put "$t" crates/demo/Cargo.toml '[dev-dependencies]
signex-io-common = { path = "../signex-io-common" }'
expect app_dev_dep_on_io_block 1 "$t"
said app_dev_dep_on_io_block 'demo -> signex-io-common (dev): only an adapter crate depends on an io-block crate'
t="$(tree adapter_dev_dep_on_io_block)"
put "$t" "$LIB" 'fn f() {}'
put "$t" crates/signex-io-common/src/lib.rs 'pub fn helper() {}'
put "$t" crates/signex-io-fs/src/lib.rs "$ADAPTER_FS"
put "$t" crates/signex-io-fs/Cargo.toml '[dev-dependencies]
signex-io-common = { path = "../signex-io-common" }'
expect adapter_dev_dep_on_io_block 0 "$t"
# A listed file inside an io-block crate makes it no configurator: its edge
# to an adapter still fails.
t="$(tree configurator_line_inside_io_block)"
put "$t" "$LIB" 'fn f() {}'
put "$t" crates/signex-io-fs/src/lib.rs "$ADAPTER_FS"
put "$t" crates/signex-io-common/src/lib.rs 'pub fn helper() {}'
put "$t" crates/signex-io-common/Cargo.toml '[dependencies]
signex-io-fs = { path = "../signex-io-fs" }'
printf '%s\n' 'crates/signex-io-common/src/lib.rs' > "$t/scripts/io-census/adapter-users.txt"
expect configurator_line_inside_io_block 1 "$t"
said configurator_line_inside_io_block 'signex-io-common -> signex-io-fs: no file of signex-io-common is listed'
# An adapter that re-exports an io-block crate hands it to its configurators
# (`signex_io_fs::signex_io_common::..`): it fails, `pub extern crate` too.
t="$(tree adapter_reexports_io_block)"
put "$t" "$LIB" 'fn f() {}'
put "$t" crates/signex-io-common/src/lib.rs 'pub fn helper() {}'
put "$t" crates/signex-io-fs/src/lib.rs "$ADAPTER_FS
pub use signex_io_common;"
put "$t" crates/signex-io-fs/Cargo.toml '[dependencies]
signex-io-common = { path = "../signex-io-common" }'
put "$t" crates/demo/src/main.rs 'fn main() { signex_io_fs::signex_io_common::helper(); }'
put "$t" crates/demo/Cargo.toml '[dependencies]
signex-io-fs = { path = "../signex-io-fs" }'
printf '%s\n' 'crates/demo/src/main.rs' > "$t/scripts/io-census/adapter-users.txt"
expect adapter_reexports_io_block 1 "$t"
said adapter_reexports_io_block 'names an io-block crate, or a file re-exports one'
said adapter_reexports_io_block 'crates/signex-io-fs/src/lib.rs:5  pub use'
put "$t" crates/signex-io-fs/src/lib.rs "$ADAPTER_FS
pub extern crate signex_io_common;"
expect adapter_extern_crate_io_block 1 "$t"
said adapter_extern_crate_io_block 'crates/signex-io-fs/src/lib.rs:5  pub use'
put "$t" crates/signex-io-fs/src/lib.rs "$ADAPTER_FS
pub use signex_io_common::helper;"
expect adapter_reexports_io_block_item 1 "$t"
said adapter_reexports_io_block_item 'crates/signex-io-fs/src/lib.rs:5  pub use'
# A crate-private alias cannot leave the adapter: no re-export.
put "$t" crates/demo/src/main.rs 'fn main() {}'
put "$t" crates/signex-io-fs/src/lib.rs "$ADAPTER_FS
pub(crate) use signex_io_common as blk;
pub(super) use signex_io_common::helper;"
expect adapter_crate_private_io_block_alias_passes 0 "$t"
# An io-block crate's name outside the adapter crates fails, in a listed
# configurator file too.
t="$(tree io_block_name_in_listed_file)"
put "$t" "$LIB" 'fn f() {}'
put "$t" crates/signex-io-common/src/lib.rs 'pub fn helper() {}'
put "$t" crates/demo/src/main.rs 'fn main() { signex_io_common::helper(); }'
printf '%s\n' 'crates/demo/src/main.rs' > "$t/scripts/io-census/adapter-users.txt"
expect io_block_name_in_listed_file 1 "$t"
said io_block_name_in_listed_file 'names an io-block crate'
said io_block_name_in_listed_file 'crates/demo/src/main.rs:1'
# An io-block entry by pattern, or naming no crate, fails as an adapter one does.
own_roles "$t" '' '"signex_io_*"'
expect io_block_pattern_rejected 1 "$t"
said io_block_pattern_rejected 'declares an io-block by a pattern'
own_roles "$t" '' '"signex_io_common", "signex_io_nope"'
expect unmatched_io_block_entry_fails 1 "$t"
said unmatched_io_block_entry_fails 'declares io-block crates that do not exist under crates/; delete or correct them: signex_io_nope'
# Declaring a crate the base already has as io-block takes its IO out of the
# census without a port, as declaring it an adapter would: it fails.
t="$(tree existing_crate_newly_declared_io_block_fails)"
put "$t" crates/tool/src/lib.rs 'pub fn read() { std::fs::read("a"); }'
own_roles "$t" ''
printf '%s\n' 'tool file 1' > "$t/scripts/io-census-baseline.txt"
commit_base "$t"
own_roles "$t" '' '"tool"'
expect existing_crate_newly_declared_io_block_fails 1 "$t" --no-growth HEAD
said existing_crate_newly_declared_io_block_fails 'crates that HEAD already has, undeclared'
said existing_crate_newly_declared_io_block_fails '    tool'
# An adapter crate's common fn names (`new`) do not join the shared-name list:
# its fns are out of the census.
t="$(tree adapter_common_names)"
put "$t" "$LIB" 'pub struct Doc;
impl Doc { pub fn new() -> Doc { Doc } }
fn f() { let d = Doc::new(); let v: Vec<u8> = Vec::new(); std::fs::read("a"); }'
commit_base "$t"
put "$t" crates/signex-io-fs/src/lib.rs 'pub struct FsStore;
impl FsStore { pub fn new() -> FsStore { FsStore } fn raw(&self) { std::fs::read("a"); } }'
expect adapter_common_names 0 "$t" --no-growth HEAD
# A new adapter crate against the base is shown for review.
said adapter_common_names 'notice — adapter crates new against HEAD'
said adapter_common_names '    crates/signex-io-fs'
# A site moved into the adapter crate with no new direct caller passes.
t="$(repo no_growth_moved_to_io_crate)"
put "$t" "$LIB" 'fn f() {
    let x = 1;
}'
put "$t" crates/signex-io-fs/src/lib.rs 'pub fn read(p: &str) {
    std::fs::read(p);
}'
expect no_growth_moved_to_io_crate 0 "$t" --no-growth HEAD
said no_growth_moved_to_io_crate 'demo file (listed 1, found 0)'
# Slack a shrink left in the baseline is no room for new calls: the base
# (PR1 merged) dropped one of two `resolve` calls without lowering
# `demo helper 2`; PR2 adds a new caller and fails, naming it.
t="$(tree slack_spent)"
put "$t" "$LIB" 'pub fn resolve(p: u32) { std::fs::read("a"); }
fn a() { resolve(1); }
fn b() { resolve(2); }'
calls "$t" "$LIB 2 2 10 $LIB 1 resolve
$LIB 3 3 10 $LIB 1 resolve"
commit_base "$t"
put "$t" "$LIB" 'pub fn resolve(p: u32) { std::fs::read("a"); }
fn a() { resolve(1); }'
calls "$t" "$LIB 2 2 10 $LIB 1 resolve"
git -C "$t" -c user.name=t -c user.email=t@t commit -qam 'PR1: drop a caller, baseline kept'
expect slack_left_is_a_notice 0 "$t" --no-growth HEAD~1
said slack_left_is_a_notice 'demo helper (listed 2, found 1)'
cp "$t/.census-calls" "$t/.census-base-calls"
put "$t" "$LIB" 'pub fn resolve(p: u32) { std::fs::read("a"); }
fn a() { resolve(1); }
fn c() { resolve(3); }'
calls "$t" "$LIB 2 2 10 $LIB 1 resolve
$LIB 3 3 10 $LIB 1 resolve"
expect slack_spent 1 "$t" --no-growth HEAD
said slack_spent 'demo helper (1 on HEAD, 2 now)'
said slack_spent 'demo src/lib.rs::c helper (0 in the base, 1 now)'
# The documented limit (io-census.md, "Rules"): renaming an IO function
# changes the text of its call lines, so each fails the edit rule; the
# totals do not change.
t="$(tree io_fn_renamed_fails)"
put "$t" "$LIB" 'pub fn save_prefs() { std::fs::write("a", ""); }
fn f() {
    save_prefs();
}'
calls "$t" "$LIB 3 3 5 $LIB 1 save_prefs"
commit_base "$t"
put "$t" "$LIB" 'pub fn write_prefs() { std::fs::write("a", ""); }
fn f() {
    write_prefs();
}'
calls "$t" "$LIB 3 3 5 $LIB 1 write_prefs"
expect io_fn_renamed_fails 1 "$t" --no-growth HEAD
said io_fn_renamed_fails 'src/lib.rs:3  helper'
# When the base run fails, its output is printed.
t="$(repo no_growth_base_run_fails)"
put "$t" "$LIB" 'fn f() {
    // ast-grep-ignore
    std::fs::read("a");
}'
git -C "$t" -c user.name=t -c user.email=t@t commit -qam 'suppressed'
put "$t" "$LIB" 'fn f() {
    std::fs::read("a");
}'
expect no_growth_base_run_fails 2 "$t" --no-growth HEAD
said no_growth_base_run_fails "the census could not run on HEAD's tree"
said no_growth_base_run_fails '    IO census: FAIL — an ast-grep-ignore comment would hide'
# A change to the shell-own list against the base is shown for review.
t="$(repo no_growth_shell_own_changed)"
printf '%s\n' '' '# what: x' '# evidence: x' '# principle: x' "$APP/io_ports" >> "$t/scripts/io-census/shell-own.txt"
expect no_growth_shell_own_changed 0 "$t" --no-growth HEAD
said no_growth_shell_own_changed 'notice — this change edits the census scope or rules'
said no_growth_shell_own_changed "shell-own path added: $APP/io_ports"
# The base is counted with this change's shell-own list (#3999): IO the base
# already had, counted once its path leaves the list, is no growth; a new IO
# line beside it still is. The base's baseline lines have slack above its
# counts, as trunk's had.
# scope_repo <name>: base with $APP/io_ports/project.rs (one read) shell-own,
# a counted read and a call of project.rs's load in $APP/app.rs, and
# `signex-app file 3` and `signex-app helper 1` on its baseline.
scope_repo() {
  local t
  t="$(tree "$1")"
  put "$t" "$APP/app.rs" 'fn f() { std::fs::read("a"); }
fn g() { load(); }'
  put "$t" "$APP/io_ports/project.rs" 'pub fn load() { std::fs::read("p"); }'
  calls "$t" "$APP/app.rs 2 2 10 $APP/io_ports/project.rs 1 load"
  cp "$t/.census-calls" "$t/.census-base-calls"
  printf '%s\n' '' '# what: x' '# evidence: x' '# principle: x' "$APP/io_ports/project.rs" >> "$t/scripts/io-census/shell-own.txt"
  printf '%s\n' 'signex-app file 3' 'signex-app helper 1' > "$t/scripts/io-census-baseline.txt"
  git -C "$t" init -q
  git -C "$t" -c user.name=t -c user.email=t@t add -A
  git -C "$t" -c user.name=t -c user.email=t@t commit -qm base
  # The head: project.rs leaves the shell-own list.
  printf '%s\n' '# what: keymap files' '# evidence: fixture' '# principle: shell-own' "$APP/keymap" \
    > "$t/scripts/io-census/shell-own.txt"
  printf '%s\n' "$t"
}
t="$(scope_repo no_growth_scope_move_passes)"
expect no_growth_scope_move_passes 0 "$t" --no-growth HEAD
said no_growth_scope_move_passes "shell-own path removed: $APP/io_ports/project.rs"
# Base facts collected under the base's own list lack load's calls: the
# census stops rather than undercount the base.
t="$(scope_repo no_growth_scope_move_base_names_stale)"
BASE_OWN_NAMES=1 expect no_growth_scope_move_base_names_stale 2 "$t" --no-growth HEAD
said no_growth_scope_move_base_names_stale 'collected without these IO function names, so their calls are missing: load'
t="$(scope_repo no_growth_scope_move_with_new_io_fails)"
put "$t" "$APP/io_ports/project.rs" 'pub fn load() { std::fs::read("p"); }
pub fn save() { std::fs::write("p", ""); }'
expect no_growth_scope_move_with_new_io_fails 1 "$t" --no-growth HEAD
said no_growth_scope_move_with_new_io_fails 'signex-app file (2 on HEAD, 3 now)'
said no_growth_scope_move_with_new_io_fails 'src/io_ports/project.rs::save file (0 in the base, 1 now)'
said no_growth_scope_move_with_new_io_fails 'src/io_ports/project.rs:2  file'
# A path that joins the list hides IO there: the notice names each joined
# path with the sites and counts it takes out of the count, of the base and
# of this change (new IO in it shows only there), and the calls into it from
# elsewhere.
# join_repo <name> [base baseline]: base with a counted
# $APP/io_ports/project.rs (one read) that $APP/app.rs's g calls, baseline
# `signex-app file 2` and `signex-app helper 1` unless given; the head lists
# project.rs as shell-own.
join_repo() {
  local t
  t="$(tree "$1")"
  put "$t" "$APP/app.rs" 'fn f() { std::fs::read("a"); }
fn g() { load(); }'
  put "$t" "$APP/io_ports/project.rs" 'pub fn load() { std::fs::read("p"); }'
  calls "$t" "$APP/app.rs 2 2 10 $APP/io_ports/project.rs 1 load"
  cp "$t/.census-calls" "$t/.census-base-calls"
  printf '%s\n' "${2:-signex-app file 2
signex-app helper 1}" > "$t/scripts/io-census-baseline.txt"
  git -C "$t" init -q
  git -C "$t" -c user.name=t -c user.email=t@t add -A
  git -C "$t" -c user.name=t -c user.email=t@t commit -qm base
  printf '%s\n' '' '# what: x' '# evidence: x' '# principle: x' "$APP/io_ports/project.rs" >> "$t/scripts/io-census/shell-own.txt"
  printf '%s\n' "$t"
}
t="$(join_repo no_growth_scope_join_names_io)"
expect no_growth_scope_join_names_io 0 "$t" --no-growth HEAD
said_lines no_growth_scope_join_names_io "    shell-own path joined: $APP/io_ports/project.rs, out of the count:
      of HEAD: 1 site(s) (file 1):
        $APP/io_ports/project.rs:1  load  file
      of this change: 1 site(s) (file 1):
        $APP/io_ports/project.rs:1  load  file
    calls into the joined paths from elsewhere, also out of the count:
      of HEAD: 1 site(s) (helper 1):
        $APP/app.rs:2  g  helper
      of this change: 1 site(s) (helper 1):
        $APP/app.rs:2  g  helper"
# The join's negative delta leaves the lines above the tree: named, a notice.
said_lines no_growth_scope_join_names_io "    signex-app file: baseline line 2, could drop to 1
    signex-app helper: baseline line 1, could drop to 0"
# A joined file that gains IO in this change: the new site shows on this
# change's side.
t="$(join_repo no_growth_scope_join_new_io_named)"
put "$t" "$APP/io_ports/project.rs" 'pub fn load() { std::fs::read("p"); }
pub fn save() { std::fs::write("p", ""); }'
expect no_growth_scope_join_new_io_named 0 "$t" --no-growth HEAD
said_lines no_growth_scope_join_new_io_named "      of HEAD: 1 site(s) (file 1):
        $APP/io_ports/project.rs:1  load  file
      of this change: 2 site(s) (file 2):
        $APP/io_ports/project.rs:1  load  file
        $APP/io_ports/project.rs:2  save  file"
# A new IO file listed as shell-own in the same change: nothing of the base,
# its IO on this change's side.
t="$(repo no_growth_scope_join_new_file_named)"
put "$t" "$APP/io_ports/foo.rs" 'pub fn save() { std::fs::write("p", ""); }'
printf '%s\n' '' '# what: x' '# evidence: x' '# principle: x' "$APP/io_ports/foo.rs" >> "$t/scripts/io-census/shell-own.txt"
expect no_growth_scope_join_new_file_named 0 "$t" --no-growth HEAD
said_lines no_growth_scope_join_new_file_named "    shell-own path joined: $APP/io_ports/foo.rs, out of the count:
      of HEAD: none
      of this change: 1 site(s) (file 1):
        $APP/io_ports/foo.rs:1  save  file"
# Base facts without the names under the base's own list: the joined IO
# cannot be listed, and the gate fails.
t="$(join_repo no_growth_scope_join_unlisted_fails)"
BASE_HEAD_NAMES_ONLY=1 expect no_growth_scope_join_unlisted_fails 1 "$t" --no-growth HEAD
said no_growth_scope_join_unlisted_fails 'the IO the joined shell-own paths take out of the count could not be listed'
said no_growth_scope_join_unlisted_fails 'collected without these IO function names, so their calls are missing: load'
# The same on this change's side: head facts without the base-list names
# (CI when the base's list cannot be read).
t="$(join_repo no_growth_scope_join_head_unlisted_fails)"
HEAD_OWN_NAMES=1 expect no_growth_scope_join_head_unlisted_fails 1 "$t" --no-growth HEAD
said no_growth_scope_join_head_unlisted_fails 'the IO the joined shell-own paths take out of the count could not be listed'
said no_growth_scope_join_head_unlisted_fails 'collected without these IO function names, so their calls are missing: load'
# The scope delta (#3999): with shell-own.txt changed, each base line and
# cap moves by the base tree counted under this change's list less under its
# own. A rise raises the line and the cap by exactly that; the slack between
# a line and the tree is not handed out; a fall lowers the cap.
# delta_repo <name> <base baseline> <head baseline> [extra base list path]:
# base with app.rs's read and g's call of project.rs's load, project.rs
# (one read) shell-own; the head drops project.rs from the list (delta:
# file +1, helper +1). [extra base list path] joins the base's list too.
delta_repo() {
  local t
  t="$(tree "$1")"
  put "$t" "$APP/app.rs" 'fn f() { std::fs::read("a"); }
fn g() { load(); }'
  put "$t" "$APP/io_ports/project.rs" 'pub fn load() { std::fs::read("p"); }'
  calls "$t" "$APP/app.rs 2 2 10 $APP/io_ports/project.rs 1 load"
  cp "$t/.census-calls" "$t/.census-base-calls"
  printf '%s\n' '' '# what: x' '# evidence: x' '# principle: x' "$APP/io_ports/project.rs" >> "$t/scripts/io-census/shell-own.txt"
  [[ -z "${4:-}" ]] || printf '%s\n' '' '# what: x' '# evidence: x' '# principle: x' "$4" >> "$t/scripts/io-census/shell-own.txt"
  printf '%s\n' "$2" > "$t/scripts/io-census-baseline.txt"
  git -C "$t" init -q
  git -C "$t" -c user.name=t -c user.email=t@t add -A
  git -C "$t" -c user.name=t -c user.email=t@t commit -qm base
  printf '%s\n' '# what: keymap files' '# evidence: fixture' '# principle: shell-own' "$APP/keymap" \
    > "$t/scripts/io-census/shell-own.txt"
  printf '%s\n' "$3" > "$t/scripts/io-census-baseline.txt"
  printf '%s\n' "$t"
}
t="$(delta_repo scope_delta_line_raised_passes 'signex-app file 1' $'signex-app file 2\nsignex-app helper 1')"
expect scope_delta_line_raised_passes 0 "$t" --no-growth HEAD
said scope_delta_line_raised_passes '    signex-app file +1'
said scope_delta_line_raised_passes '    signex-app helper +1'
t="$(delta_repo scope_delta_line_past_delta_fails 'signex-app file 1' $'signex-app file 3\nsignex-app helper 1')"
expect scope_delta_line_past_delta_fails 1 "$t" --no-growth HEAD
said scope_delta_line_past_delta_fails 'signex-app file (2 in the base, 3 now)'
t="$(delta_repo scope_delta_with_new_io_fails 'signex-app file 1' $'signex-app file 2\nsignex-app helper 1')"
put "$t" "$APP/io_ports/project.rs" 'pub fn load() { std::fs::read("p"); }
pub fn save() { std::fs::write("p", ""); }'
expect scope_delta_with_new_io_fails 1 "$t" --no-growth HEAD
said scope_delta_with_new_io_fails 'signex-app file (2 on HEAD, 3 now)'
# Line 5 over a tree of 1: the cap is min(5, 1) + 1 = 2, not 5 + 1.
t="$(delta_repo scope_delta_slack_not_handed_out 'signex-app file 5' $'signex-app file 5\nsignex-app helper 1')"
put "$t" "$APP/io_ports/project.rs" 'pub fn load() { std::fs::read("p"); }
pub fn save() { std::fs::write("p", ""); }'
expect scope_delta_slack_not_handed_out 1 "$t" --no-growth HEAD
said scope_delta_slack_not_handed_out 'signex-app file (2 on HEAD, 3 now)'
# A base line under its own tree (line 1, tree 2 by f's and k's reads): the
# cap is min(1, 2) + 1 = 2, not the recount under this change's list (3),
# so the head's 3 fails on the cap with no new IO. (It also exceeds its own
# line 2, the most the line check allows: 1 + 1.)
t="$(tree scope_delta_recount_not_the_cap)"
put "$t" "$APP/app.rs" 'fn f() { std::fs::read("a"); }
fn g() { load(); }
fn k() { std::fs::read("c"); }'
put "$t" "$APP/io_ports/project.rs" 'pub fn load() { std::fs::read("p"); }'
calls "$t" "$APP/app.rs 2 2 10 $APP/io_ports/project.rs 1 load"
cp "$t/.census-calls" "$t/.census-base-calls"
printf '%s\n' '' '# what: x' '# evidence: x' '# principle: x' "$APP/io_ports/project.rs" >> "$t/scripts/io-census/shell-own.txt"
printf '%s\n' 'signex-app file 1' > "$t/scripts/io-census-baseline.txt"
git -C "$t" init -q
git -C "$t" -c user.name=t -c user.email=t@t add -A
git -C "$t" -c user.name=t -c user.email=t@t commit -qm base
printf '%s\n' '# what: keymap files' '# evidence: fixture' '# principle: shell-own' "$APP/keymap" \
  > "$t/scripts/io-census/shell-own.txt"
printf '%s\n' 'signex-app file 2' 'signex-app helper 1' > "$t/scripts/io-census-baseline.txt"
expect scope_delta_recount_not_the_cap 1 "$t" --no-growth HEAD
said scope_delta_recount_not_the_cap 'signex-app file (2 on HEAD, 3 now)'
# Fail closed: a base the census cannot count under its own list (here its
# list names a path it lacks) fails the gate and moves nothing; without the
# failure the totals would pass (lines 2 and 1, base under this change's list
# 2 and 1, found 2 and 1).
t="$(delta_repo scope_delta_own_count_fails_closed $'signex-app file 2\nsignex-app helper 1' $'signex-app file 2\nsignex-app helper 1' "$APP/gone.rs")"
expect scope_delta_own_count_fails_closed 1 "$t" --no-growth HEAD
said scope_delta_own_count_fails_closed "could not be counted under its own"
# A path joins the list (delta file -1, helper -1) on a base whose line 3
# sits over its own tree of 2: the cap falls to min(3, 2) - 1 = 1, so a new
# read in app.rs fails. Rules out a line + delta cap (3 - 1 = 2, which would
# pass); on a base whose line is at or over its own count a negative delta
# gives the same cap as min(line, the base under this change's list).
t="$(join_repo scope_delta_negative_lowers_cap $'signex-app file 3\nsignex-app helper 1')"
put "$t" "$APP/app.rs" 'fn f() { std::fs::read("a"); }
fn g() { load(); }
fn h() { std::fs::read("b"); }'
expect scope_delta_negative_lowers_cap 1 "$t" --no-growth HEAD
said scope_delta_negative_lowers_cap '    signex-app file -1'
said scope_delta_negative_lowers_cap 'signex-app file (1 on HEAD, 2 now)'
# The leftover cannot be spent one change later: the join has landed (base
# line file 2 over a base tree of 1), and a change with no scope edit that
# adds one IO site fails on the cap, min(2, 1) = 1.
t="$(join_repo no_growth_leftover_line_not_spent)"
git -C "$t" -c user.name=t -c user.email=t@t commit -qam 'join landed, baseline kept'
put "$t" "$APP/app.rs" 'fn f() { std::fs::read("a"); }
fn g() { load(); }
fn h() { std::fs::read("b"); }'
expect no_growth_leftover_line_not_spent 1 "$t" --no-growth HEAD
said no_growth_leftover_line_not_spent 'signex-app file (1 on HEAD, 2 now)'
if grep -qF 'scope delta' "$TMP/no_growth_leftover_line_not_spent.out"; then
  echo "FAIL  no_growth_leftover_line_not_spent — a scope delta with no scope edit"
  failures=$((failures + 1))
fi
# A path this change adds to the list need not exist on the base.
t="$(repo no_growth_scope_new_path_passes)"
put "$t" "$APP/io_ports/picker.rs" 'pub fn pick() {}'
printf '%s\n' '' '# what: x' '# evidence: x' '# principle: x' "$APP/io_ports/picker.rs" >> "$t/scripts/io-census/shell-own.txt"
expect no_growth_scope_new_path_passes 0 "$t" --no-growth HEAD
# A `++ x` line inside a string reads `+++ x` in the diff; it is no file
# header, so the IO line below it is still watched.
t="$(pair_repo diff_header_in_hunk 'fn f() {
    let s = "
";
    std::fs::read("a");
}')"
put "$t" "$LIB" 'fn f() {
    let s = "
++ x
";
    std::fs::read("b");
}'
expect diff_header_in_hunk 1 "$t" --no-growth HEAD
said diff_header_in_hunk 'src/lib.rs:5  file'
t="$(repo no_growth_bad_ref)"
expect no_growth_bad_ref 1 "$t" --no-growth no-such-ref

# ---- a method call on any receiver counts once the lint resolves it (the
# name-based census could not see `s.io_m()`); adding one is growth and an
# edited IO line.
t="$(tree method_on_receiver)"
put "$t" "$LIB" 'pub struct S;
impl S { pub fn io_m(&self) { std::fs::read("a"); } }
fn c(s: &S) { s.io_m(); }'
calls "$t" "$LIB 3 3 15 $LIB 2 io_m"
commit_base "$t"
put "$t" "$LIB" 'pub struct S;
impl S { pub fn io_m(&self) { std::fs::read("a"); } }
fn c(s: &S) { s.io_m(); }
pub struct T;
impl T { pub fn io_m(&self) {} }
fn d(s: &S, t: &T) { s.io_m(); t.io_m(); }'
calls "$t" "$LIB 3 3 15 $LIB 2 io_m
$LIB 6 6 22 $LIB 2 io_m
$LIB 6 6 32 $LIB 5 io_m"
expect method_on_receiver 1 "$t" --no-growth HEAD
said method_on_receiver 'demo helper (1 on HEAD, 2 now)'
said method_on_receiver 'src/lib.rs:6  helper'

# ---- the edit rule's moves pair 1:1 with removed lines that held a certain
# hit in the base
# One removed `read("a")` cannot excuse two copies (in b and d); the totals
# stay equal because `read("z")` goes too.
t="$(pair_repo pair_two_copies 'fn a() {
    std::fs::read("a");
}
fn p() {
    std::fs::read("z");
}')"
put "$t" "$LIB" 'fn a() {
}
fn b() {
    std::fs::read("a");
}
fn d() {
    std::fs::read("a");
}'
expect pair_two_copies 1 "$t" --no-growth HEAD
said pair_two_copies 'adds or edits IO lines'
# A removed test-code `read("a")` does not excuse the same line in
# production; `read("z")` goes so the totals stay equal.
t="$(pair_repo pair_test_line_reused 'fn a() {
}
fn p() {
    std::fs::read("z");
}
#[cfg(test)]
mod tests {
    fn t() {
        std::fs::read("a");
    }
}')"
put "$t" "$LIB" 'fn a() {
    std::fs::read("a");
}
#[cfg(test)]
mod tests {
}'
expect pair_test_line_reused 1 "$t" --no-growth HEAD
said pair_test_line_reused 'adds or edits IO lines'
# Moving an IO call into a nested block (indentation only) passes.
t="$(repo no_growth_call_reindented)"
put "$t" "$LIB" 'fn f() {
    let x = 1;
    if x > 0 {
        std::fs::read("a");
    }
}'
expect no_growth_call_reindented 0 "$t" --no-growth HEAD
# A whitespace change inside the line (a string literal included) is an edit.
t="$(repo no_growth_string_space_edited)"
put "$t" "$LIB" 'fn f() {
    let x = 1;
    std::fs::read("a ");
}'
expect no_growth_string_space_edited 1 "$t" --no-growth HEAD
said no_growth_string_space_edited 'adds or edits IO lines'
# A user git config that drops or changes the diff prefixes does not switch
# the rule off.
t="$(repo no_growth_noprefix_config)"
put "$t" "$LIB" 'fn f() {
    let x = 1;
    std::fs::read("b");
}'
status=0
(GIT_CONFIG_COUNT=2 GIT_CONFIG_KEY_0=diff.noprefix GIT_CONFIG_VALUE_0=true \
  GIT_CONFIG_KEY_1=diff.mnemonicPrefix GIT_CONFIG_VALUE_1=true \
  gate "$t" --no-growth HEAD) > "$TMP/no_growth_noprefix_config.out" 2>&1 || status=$?
if [[ $status -ne 1 ]]; then
  echo "FAIL  no_growth_noprefix_config — expected exit 1, gate exit $status"
  failures=$((failures + 1))
else
  echo "ok    no_growth_noprefix_config"
fi
said no_growth_noprefix_config 'src/lib.rs:3  file'

# ---- a file a production `mod` reaches is production, also when a test
# module names it through #[path]
t="$(tree path_double_inclusion)"
put "$t" "$LIB" 'mod prod;
#[cfg(test)]
#[path = "prod.rs"]
mod t;'
put "$t" crates/demo/src/prod.rs 'pub fn f() { std::fs::read("a"); }'
expect path_double_inclusion 1 "$t"
reported path_double_inclusion 'demo src/prod.rs::f file 1'

# ---- helper calls of a name another fn shares are watched like any other
# (the name-based census left them unwatched, #3484): `resolve` is an IO fn
# in lib.rs and a theme fn in theme.rs.
# shared_tree <name>: heading() calls the IO `resolve`. Base committed.
SHARED='mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn heading() { resolve(1); }'
shared_tree() {
  local t
  t="$(tree "$1")"
  put "$t" "$LIB" "$SHARED"
  put "$t" crates/demo/src/theme.rs 'pub fn resolve(x: u32) -> u32 { x }'
  calls "$t" "$LIB 3 3 16 $LIB 2 resolve"
  commit_base "$t"
  printf '%s\n' "$t"
}
t="$(shared_tree shared_name_line_edit_fails)"
put "$t" "$LIB" "${SHARED/resolve(1)/resolve(2)}"
expect shared_name_line_edit_fails 1 "$t" --no-growth HEAD
said shared_name_line_edit_fails 'src/lib.rs:3  helper'
# x drops `io_fn()` while a new y calls the IO `resolve`: the totals stay
# equal, and the new call line fails the edit rule.
t="$(tree swap_of_helper_calls_fails)"
put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
pub fn io_fn() { std::fs::read("b"); }
fn w() { resolve(0); }
fn x() {
    io_fn();
}'
put "$t" crates/demo/src/theme.rs 'pub fn resolve(x: u32) -> u32 { x }'
calls "$t" "$LIB 4 4 10 $LIB 2 resolve
$LIB 6 6 5 $LIB 3 io_fn"
commit_base "$t"
put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
pub fn io_fn() { std::fs::read("b"); }
fn w() { resolve(0); }
fn x() {
}
fn y(p: u32) {
    resolve(p);
}'
calls "$t" "$LIB 4 4 10 $LIB 2 resolve
$LIB 8 8 5 $LIB 2 resolve"
expect swap_of_helper_calls_fails 1 "$t" --no-growth HEAD
said swap_of_helper_calls_fails 'src/lib.rs:8  helper'
# The theme fn's calls are not the IO fn's: a new one changes nothing.
t="$(shared_tree shared_name_other_fn_call_passes)"
put "$t" "$LIB" "$SHARED
fn footer() -> u32 { theme::resolve(3) }"
calls "$t" "$LIB 3 3 16 $LIB 2 resolve
$LIB 4 4 22 crates/demo/src/theme.rs 1 resolve"
expect shared_name_other_fn_call_passes 0 "$t" --no-growth HEAD
# The edit rule watches a multi-line call's every line.
t="$(pair_repo multi_line_call_edited 'fn f(temp: &str) {
    let x = 1;
    std::fs::remove_dir_all(
        temp,
    );
}')"
put "$t" "$LIB" 'fn f(project: &str) {
    let x = 1;
    std::fs::remove_dir_all(
        project,
    );
}'
expect multi_line_call_edited 1 "$t" --no-growth HEAD
said multi_line_call_edited 'src/lib.rs:4  file'
# ..but not the body of a closure it holds.
t="$(pair_repo closure_body_edited 'fn f() {
    std::thread::spawn(move || {
        let x = 1;
    });
}')"
put "$t" "$LIB" 'fn f() {
    std::thread::spawn(move || {
        let x = 2;
    });
}'
expect closure_body_edited 0 "$t" --no-growth HEAD
# A helper call covers its whole call: editing an argument line fails.
t="$(tree helper_multi_line_edited)"
put "$t" "$LIB" 'pub fn with_retry(p: &str) { std::fs::read(p); }
fn f() {
    with_retry(
        "/tmp/scratch",
    );
}'
calls "$t" "$LIB 3 5 5 $LIB 1 with_retry"
commit_base "$t"
put "$t" "$LIB" 'pub fn with_retry(p: &str) { std::fs::read(p); }
fn f() {
    with_retry(
        "/home/user/project",
    );
}'
expect helper_multi_line_edited 1 "$t" --no-growth HEAD
said helper_multi_line_edited 'src/lib.rs:4  helper'
# A call with a closure argument: its own lines are watched, the closure body
# is not.
FS_MAP='fn f(rows: Vec<u32>) {
    std::fs::write(
        "/tmp/a",
        rows.iter().map(|r| {
            r + 1
        }).count().to_string(),
    );
}'
t="$(pair_repo closure_arg_path_edited "$FS_MAP")"
put "$t" "$LIB" "${FS_MAP/\/tmp\/a/\/home\/a}"
expect closure_arg_path_edited 1 "$t" --no-growth HEAD
said closure_arg_path_edited 'src/lib.rs:3  file'
t="$(pair_repo closure_arg_body_edited "$FS_MAP")"
put "$t" "$LIB" "${FS_MAP/r + 1/r + 2}"
expect closure_arg_body_edited 0 "$t" --no-growth HEAD
# A helper call moved into a line of other text is an edit; moved as its own
# line, with braces moving around it, it passes.
t="$(shared_tree helper_call_moved_into_other_line)"
put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn heading() {
}
fn new_caller() { resolve(1); }'
calls "$t" "$LIB 5 5 19 $LIB 2 resolve"
expect helper_call_moved_into_other_line 1 "$t" --no-growth HEAD
said helper_call_moved_into_other_line 'src/lib.rs:5  helper'
t="$(tree helper_line_moved)"
put "$t" "$LIB" 'pub fn resolve(p: u32) { std::fs::read("a"); }
fn heading() {
    resolve(1);
}'
calls "$t" "$LIB 3 3 5 $LIB 1 resolve"
commit_base "$t"
put "$t" "$LIB" 'pub fn resolve(p: u32) { std::fs::read("a"); }
fn heading() {
}
fn new_caller() {
    resolve(1);
}'
calls "$t" "$LIB 5 5 5 $LIB 1 resolve"
expect helper_line_moved 0 "$t" --no-growth HEAD
# A pure rename of a fn that holds a helper call passes (ren3).
t="$(tree ren3)"
put "$t" "$LIB" 'pub fn resolve(p: u32) { std::fs::read("a"); }
fn heading() {
    resolve(1);
}'
calls "$t" "$LIB 3 3 5 $LIB 1 resolve"
commit_base "$t"
put "$t" "$LIB" 'pub fn resolve(p: u32) { std::fs::read("a"); }
fn title() {
    resolve(1);
}'
expect ren3 0 "$t" --no-growth HEAD
# A fn moved unchanged to another file passes, with its helper call.
t="$(tree helper_fn_moved_file)"
put "$t" "$LIB" 'mod other;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn heading() {
    resolve(1);
}'
put "$t" crates/demo/src/other.rs 'pub fn keep() {}'
calls "$t" "$LIB 4 4 5 $LIB 2 resolve"
commit_base "$t"
put "$t" "$LIB" 'mod other;
pub fn resolve(p: u32) { std::fs::read("a"); }'
put "$t" crates/demo/src/other.rs 'pub fn keep() {}
fn heading() {
    crate::resolve(1);
}'
calls "$t" "crates/demo/src/other.rs 3 3 5 $LIB 2 resolve"
expect helper_fn_moved_file 1 "$t" --no-growth HEAD
put "$t" crates/demo/src/other.rs 'use crate::resolve;
pub fn keep() {}
fn heading() {
    resolve(1);
}'
calls "$t" "crates/demo/src/other.rs 4 4 5 $LIB 2 resolve"
expect helper_fn_moved_file_same_text 0 "$t" --no-growth HEAD
t="$(shared_tree helper_site_new_fails)"
put "$t" "$LIB" "$SHARED
fn footer() { resolve(3); }"
calls "$t" "$LIB 3 3 16 $LIB 2 resolve
$LIB 4 4 15 $LIB 2 resolve"
expect helper_site_new_fails 1 "$t" --no-growth HEAD
said helper_site_new_fails 'more helper calls'
# A call that leaves through a shape the lint does not report lowers the
# total; the edited fn is named for review.
t="$(tree call_left_notice)"
put "$t" "$LIB" 'pub fn load(p: u32) { std::fs::read("a"); }
fn heading() { load(1); }'
calls "$t" "$LIB 2 2 16 $LIB 1 load"
commit_base "$t"
put "$t" "$LIB" 'pub fn load(p: u32) { std::fs::read("a"); }
fn heading() { let f = &load; f(1); }'
calls "$t" ""
expect call_left_notice 0 "$t" --no-growth HEAD
said call_left_notice 'src/lib.rs::heading'

# ---- an `impl Signex` body moved into a free fn of its module (#3969): the
# moved lines pair with `self`/`Self` read as `app`/`Signex`, and the
# method left as `name(self, ..)` is no edit when `name` is the same file's
# free fn and its watched lines all moved. Nothing else is.
MOVE_BASE='pub struct Signex;
impl Signex {
    pub fn clicked(&mut self, at: u32) {
        std::fs::read(self.name(at));
    }
    pub fn name(&self, at: u32) -> String { at.to_string() }
}'
MOVE_HEAD='pub struct Signex;
impl Signex {
    pub fn name(&self, at: u32) -> String { at.to_string() }
}
fn clicked(app: &mut Signex, at: u32) {
    std::fs::read(app.name(at));
}'
t="$(pair_repo self_to_app_move_passes "$MOVE_BASE")"
put "$t" "$LIB" "$MOVE_HEAD"
expect self_to_app_move_passes 0 "$t" --no-growth HEAD
t="$(pair_repo self_type_to_signex_move_passes "${MOVE_BASE/self.name(at)/Self::name(self, at)}")"
put "$t" "$LIB" "${MOVE_HEAD/app.name(at)/Signex::name(app, at)}"
expect self_type_to_signex_move_passes 0 "$t" --no-growth HEAD
t="$(pair_repo self_to_app_move_extra_arg_fails "$MOVE_BASE")"
put "$t" "$LIB" "${MOVE_HEAD/app.name(at)/app.name(at, 1)}"
expect self_to_app_move_extra_arg_fails 1 "$t" --no-growth HEAD
said self_to_app_move_extra_arg_fails 'src/lib.rs:6  file'
t="$(pair_repo self_to_app_move_other_callee_fails "$MOVE_BASE")"
put "$t" "$LIB" "${MOVE_HEAD/app.name(at)/app.title(at)}"
expect self_to_app_move_other_callee_fails 1 "$t" --no-growth HEAD
said self_to_app_move_other_callee_fails 'src/lib.rs:6  file'
# Whole words only: `selfish` is no `self`.
t="$(pair_repo self_inside_a_word_kept "${MOVE_BASE/self.name(at)/selfish(at)}")"
put "$t" "$LIB" "${MOVE_HEAD/app.name(at)/appish(at)}"
expect self_inside_a_word_kept 1 "$t" --no-growth HEAD
said self_inside_a_word_kept 'src/lib.rs:6  file'
# The forwarders. The base's `caller` calls the IO method; in the head the
# method forwards, so the helper total stays 1. `spare` gives the extra-IO
# cases room in the file total, so only the edit rule can fail them.
FWD_BASE='pub struct Signex;
impl Signex {
    pub fn clicked(&mut self, at: u32) {
        std::fs::read(self.name(at));
    }
    pub fn name(&self, at: u32) -> String { at.to_string() }
}
fn caller(s: &mut Signex) { s.clicked(1); }
fn spare() { std::fs::read("z"); }'
FWD_HEAD='pub struct Signex;
impl Signex {
    pub fn clicked(&mut self, at: u32) {
        clicked(self, at)
    }
    pub fn name(&self, at: u32) -> String { at.to_string() }
}
fn caller(s: &mut Signex) { s.clicked(1); }
fn spare() { std::fs::read("z"); }
fn clicked(app: &mut Signex, at: u32) {
    std::fs::read(app.name(at));
}'
# fwd_repo <name>: FWD_BASE committed with its caller's helper call.
fwd_repo() {
  local t
  t="$(tree "$1")"
  put "$t" "$LIB" "$FWD_BASE"
  calls "$t" "$LIB 8 8 29 $LIB 3 clicked"
  commit_base "$t"
  printf '%s\n' "$t"
}
t="$(fwd_repo forwarder_same_file_passes)"
put "$t" "$LIB" "$FWD_HEAD"
calls "$t" "$LIB 4 4 9 $LIB 10 clicked
$LIB 8 8 29 $LIB 3 clicked"
expect forwarder_same_file_passes 0 "$t" --no-growth HEAD
t="$(fwd_repo forwarder_into_edited_fn_fails)"
put "$t" "$LIB" "${FWD_HEAD/app.name(at)/app.name(at + 1)}"
calls "$t" "$LIB 4 4 9 $LIB 10 clicked
$LIB 8 8 29 $LIB 3 clicked"
expect forwarder_into_edited_fn_fails 1 "$t" --no-growth HEAD
said forwarder_into_edited_fn_fails 'src/lib.rs:11  file'
said forwarder_into_edited_fn_fails 'src/lib.rs:4  helper'
t="$(fwd_repo forwarder_other_file_fails)"
put "$t" "$LIB" "mod other;
use other::clicked;
${FWD_HEAD%%
fn clicked*}"
put "$t" crates/demo/src/other.rs 'use crate::Signex;
pub fn clicked(app: &mut Signex, at: u32) {
    std::fs::read(app.name(at));
}'
calls "$t" "$LIB 6 6 9 crates/demo/src/other.rs 2 clicked
$LIB 10 10 29 $LIB 5 clicked"
expect forwarder_other_file_fails 1 "$t" --no-growth HEAD
said forwarder_other_file_fails 'src/lib.rs:6  helper'
# fwd_extra_head <body line> [<free fn parameter>]: the method's body is
# <body line>; caller and spare are gone, so the totals match the base's.
fwd_extra_head() {
  printf '%s\n' 'pub struct Signex;
impl Signex {
    pub fn clicked(&mut self, at: u32) {' "        $1" '    }
    pub fn name(&self, at: u32) -> String { at.to_string() }
}' "fn clicked(app: &mut Signex, ${2:-at: u32}) {" '    std::fs::read(app.name(at));
}'
}
t="$(fwd_repo forwarder_then_io_fails)"
put "$t" "$LIB" "$(fwd_extra_head 'clicked(self, at); std::fs::read("x");')"
calls "$t" "$LIB 4 4 9 $LIB 8 clicked"
expect forwarder_then_io_fails 1 "$t" --no-growth HEAD
said forwarder_then_io_fails 'adds or edits IO lines'
said forwarder_then_io_fails 'src/lib.rs:4  file'
t="$(fwd_repo forwarder_io_arg_fails)"
put "$t" "$LIB" "$(fwd_extra_head 'clicked(self, std::fs::read("x"))')"
calls "$t" "$LIB 4 4 9 $LIB 8 clicked"
expect forwarder_io_arg_fails 1 "$t" --no-growth HEAD
said forwarder_io_arg_fails 'adds or edits IO lines'
said forwarder_io_arg_fails 'src/lib.rs:4  file'
# The method-body ratchet's forwarder shape, `self` first: tuple arguments
# pass, `.into()` does not.
t="$(fwd_repo forwarder_tuple_arg_passes)"
put "$t" "$LIB" "$(fwd_extra_head 'clicked(self, (at, at))' '(at, _b): (u32, u32)')"
calls "$t" "$LIB 4 4 9 $LIB 8 clicked"
expect forwarder_tuple_arg_passes 0 "$t" --no-growth HEAD
# Array arguments of plain names pass, as in the ratchet; an indexed one does not.
t="$(fwd_repo forwarder_array_arg_passes)"
put "$t" "$LIB" "$(fwd_extra_head 'clicked(self, [at, at])' '[at, _b]: [u32; 2]')"
calls "$t" "$LIB 4 4 9 $LIB 8 clicked"
expect forwarder_array_arg_passes 0 "$t" --no-growth HEAD
t="$(fwd_repo forwarder_indexed_arg_fails)"
put "$t" "$LIB" "$(fwd_extra_head 'clicked(self, xs[0])' 'xs: [u32; 2]')"
calls "$t" "$LIB 4 4 9 $LIB 8 clicked"
expect forwarder_indexed_arg_fails 1 "$t" --no-growth HEAD
t="$(fwd_repo forwarder_into_fails)"
put "$t" "$LIB" "$(fwd_extra_head 'clicked(self, at).into()')"
calls "$t" "$LIB 4 4 9 $LIB 8 clicked"
expect forwarder_into_fails 1 "$t" --no-growth HEAD
said forwarder_into_fails 'src/lib.rs:4  helper'
# The census takes the forwarder regex from the ratchet as the same text.
re_ratchet="$(grep -o 'test("[^"]*")' "$ROOT/scripts/check_signex_impl_bodies.sh" | grep -F 'A-Za-z0-9_,' | head -n 1)"
if [[ -n "$re_ratchet" ]] && grep -qF -- "$re_ratchet" "$GATE"; then
  echo "ok    forwarder_regex_is_the_ratchets"
else
  echo "FAIL  forwarder_regex_is_the_ratchets — the census forwarder regex is not scripts/check_signex_impl_bodies.sh's"; failures=$((failures + 1))
fi
# not_said <case> <text>: the case's output does not name <text>.
not_said() {
  if grep -qF -- "$2" "$TMP/$1.out"; then
    echo "FAIL  $1 — output says: $2"
    failures=$((failures + 1))
  fi
}
# A forwarder needs moved lines in its free fn: a new method forwarding to
# an unchanged free fn is a new IO path. `old` gives the helper total room.
t="$(tree forwarder_to_unchanged_fn_fails)"
put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    pub fn name(&self) -> u32 { 1 }
}
fn save(app: &mut Signex) {
    std::fs::read(app.name().to_string());
}
fn old(s: &mut Signex) { save(s); }'
calls "$t" "$LIB 8 8 26 $LIB 5 save"
commit_base "$t"
put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    pub fn name(&self) -> u32 { 1 }
    pub fn save(&mut self) {
        save(self)
    }
}
fn save(app: &mut Signex) {
    std::fs::read(app.name().to_string());
}
fn old(s: &mut Signex) { let _ = s; }'
calls "$t" "$LIB 5 5 9 $LIB 8 save"
expect forwarder_to_unchanged_fn_fails 1 "$t" --no-growth HEAD
said forwarder_to_unchanged_fn_fails 'src/lib.rs:5  helper'
# One forwarder per moved fn, named as the base method it came from. The
# base's `other` gives the helper total room for the second one.
FWD2_BASE="$FWD_BASE"
FWD2_BASE="${FWD2_BASE%%
fn spare*}
fn other(s: &mut Signex) { s.clicked(2); }"
# fwd2_repo <name>: FWD2_BASE committed with both callers' helper calls.
fwd2_repo() {
  local t
  t="$(tree "$1")"
  put "$t" "$LIB" "$FWD2_BASE"
  calls "$t" "$LIB 8 8 29 $LIB 3 clicked
$LIB 9 9 28 $LIB 3 clicked"
  commit_base "$t"
  printf '%s\n' "$t"
}
t="$(fwd2_repo forwarder_new_method_name_fails)"
put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    pub fn clicked(&mut self, at: u32) {
        clicked(self, at)
    }
    pub fn clicked_again(&mut self, at: u32) {
        clicked(self, at)
    }
    pub fn name(&self, at: u32) -> String { at.to_string() }
}
fn caller(s: &mut Signex) { s.clicked(1); }
fn clicked(app: &mut Signex, at: u32) {
    std::fs::read(app.name(at));
}'
calls "$t" "$LIB 4 4 9 $LIB 12 clicked
$LIB 7 7 9 $LIB 12 clicked
$LIB 11 11 29 $LIB 3 clicked"
expect forwarder_new_method_name_fails 1 "$t" --no-growth HEAD
said forwarder_new_method_name_fails 'src/lib.rs:7  helper'
not_said forwarder_new_method_name_fails 'src/lib.rs:4  '
t="$(fwd2_repo second_forwarder_to_same_fn_fails)"
put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    pub fn clicked(&mut self, at: u32) {
        clicked(self, at)
    }
    pub fn name(&self, at: u32) -> String { at.to_string() }
}
impl Signex {
    pub fn clicked(&mut self, at: u32) {
        clicked(self, at)
    }
}
fn caller(s: &mut Signex) { s.clicked(1); }
fn clicked(app: &mut Signex, at: u32) {
    std::fs::read(app.name(at));
}'
calls "$t" "$LIB 4 4 9 $LIB 14 clicked
$LIB 10 10 9 $LIB 14 clicked
$LIB 13 13 29 $LIB 3 clicked"
expect second_forwarder_to_same_fn_fails 1 "$t" --no-growth HEAD
said second_forwarder_to_same_fn_fails 'src/lib.rs:10  helper'
not_said second_forwarder_to_same_fn_fails 'src/lib.rs:4  '
# The forwarder's free fn holds the body of the base method of its name,
# not another method's.
t="$(tree forwarder_body_from_other_method_fails)"
put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    pub fn clicked(&mut self, at: u32) {
        std::fs::read(self.name(at));
    }
    pub fn name(&self, at: u32) -> String { at.to_string() }
    pub fn pressed(&mut self, at: u32) {
    }
}
fn caller(s: &mut Signex) { s.clicked(1); }'
calls "$t" "$LIB 10 10 29 $LIB 3 clicked"
commit_base "$t"
put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    pub fn name(&self, at: u32) -> String { at.to_string() }
    pub fn pressed(&mut self, at: u32) {
        pressed(self, at)
    }
}
fn caller(s: &mut Signex) { s.pressed(1); }
fn pressed(app: &mut Signex, at: u32) {
    std::fs::read(app.name(at));
}'
calls "$t" "$LIB 5 5 9 $LIB 9 pressed
$LIB 8 8 29 $LIB 4 pressed"
expect forwarder_body_from_other_method_fails 1 "$t" --no-growth HEAD
said forwarder_body_from_other_method_fails 'src/lib.rs:5  helper'
# Two moved methods sharing an IO line, their free fns in the other order:
# each moved line pairs in its own method, not the first identical one.
TWIN_BASE='pub struct Signex;
impl Signex {
    pub fn opened(&mut self) {
        std::fs::read("same");
    }
    pub fn closed(&mut self) {
        std::fs::read("same");
    }
}
fn caller(s: &mut Signex) { s.opened(); }
fn other(s: &mut Signex) { s.closed(); }
fn spare() { std::fs::read("z"); }'
TWIN_HEAD='pub struct Signex;
impl Signex {
    pub fn opened(&mut self) {
        opened(self)
    }
    pub fn closed(&mut self) {
        closed(self)
    }
}
fn caller(s: &mut Signex) { s.opened(); }
fn other(s: &mut Signex) { s.closed(); }'
# twin_repo <name>: TWIN_BASE committed with both callers' helper calls.
twin_repo() {
  local t
  t="$(tree "$1")"
  put "$t" "$LIB" "$TWIN_BASE"
  calls "$t" "$LIB 10 10 29 $LIB 3 opened
$LIB 11 11 28 $LIB 6 closed"
  commit_base "$t"
  printf '%s\n' "$t"
}
t="$(twin_repo forwarders_with_shared_line_pass)"
put "$t" "$LIB" "$TWIN_HEAD
fn spare() { std::fs::read(\"z\"); }
fn closed(app: &mut Signex) {
    std::fs::read(\"same\");
}
fn opened(app: &mut Signex) {
    std::fs::read(\"same\");
}"
calls "$t" "$LIB 4 4 9 $LIB 16 opened
$LIB 7 7 9 $LIB 13 closed
$LIB 10 10 29 $LIB 3 opened
$LIB 11 11 28 $LIB 6 closed"
expect forwarders_with_shared_line_pass 0 "$t" --no-growth HEAD
# The same, with a new IO line in one free fn (spare gone, so the file
# total stays): the edit rule still fails it.
t="$(twin_repo forwarders_with_shared_line_new_io_fails)"
put "$t" "$LIB" "$TWIN_HEAD
fn closed(app: &mut Signex) {
    std::fs::read(\"same\");
}
fn opened(app: &mut Signex) {
    std::fs::read(\"same\");
    std::fs::read(\"same\");
}"
calls "$t" "$LIB 4 4 9 $LIB 15 opened
$LIB 7 7 9 $LIB 12 closed
$LIB 10 10 29 $LIB 3 opened
$LIB 11 11 28 $LIB 6 closed"
expect forwarders_with_shared_line_new_io_fails 1 "$t" --no-growth HEAD
said forwarders_with_shared_line_new_io_fails 'src/lib.rs:17  file'
said forwarders_with_shared_line_new_io_fails 'src/lib.rs:4  helper'
not_said forwarders_with_shared_line_new_io_fails 'src/lib.rs:7  '
# The same for a run: each method holds one statement over 3 lines that its
# free fn joins on one line, which no single line equals, so only the run
# pass can pair it.
RUN3='std::fs::read("same")
            .map(|b| b.len())
            .unwrap_or(0);'
RUN1='std::fs::read("same").map(|b| b.len()).unwrap_or(0);'
# twin_run_repo <name>: TWIN_BASE with the run in both methods, committed.
twin_run_repo() {
  local t
  t="$(tree "$1")"
  put "$t" "$LIB" "${TWIN_BASE//std::fs::read(\"same\");/$RUN3}"
  calls "$t" "$LIB 14 14 29 $LIB 3 opened
$LIB 15 15 28 $LIB 8 closed"
  commit_base "$t"
  printf '%s\n' "$t"
}
t="$(twin_run_repo forwarders_with_shared_run_pass)"
put "$t" "$LIB" "$TWIN_HEAD
fn spare() { std::fs::read(\"z\"); }
fn closed(app: &mut Signex) {
    $RUN1
}
fn opened(app: &mut Signex) {
    $RUN1
}"
calls "$t" "$LIB 4 4 9 $LIB 16 opened
$LIB 7 7 9 $LIB 13 closed
$LIB 10 10 29 $LIB 3 opened
$LIB 11 11 28 $LIB 6 closed"
expect forwarders_with_shared_run_pass 0 "$t" --no-growth HEAD
t="$(twin_run_repo forwarders_with_shared_run_new_io_fails)"
put "$t" "$LIB" "$TWIN_HEAD
fn closed(app: &mut Signex) {
    $RUN1
}
fn opened(app: &mut Signex) {
    $RUN1
    $RUN1
}"
calls "$t" "$LIB 4 4 9 $LIB 15 opened
$LIB 7 7 9 $LIB 12 closed
$LIB 10 10 29 $LIB 3 opened
$LIB 11 11 28 $LIB 6 closed"
expect forwarders_with_shared_run_new_io_fails 1 "$t" --no-growth HEAD
said forwarders_with_shared_run_new_io_fails 'src/lib.rs:17  file'
said forwarders_with_shared_run_new_io_fails 'src/lib.rs:4  helper'
not_said forwarders_with_shared_run_new_io_fails 'src/lib.rs:7  '
not_said forwarders_with_shared_run_new_io_fails 'src/lib.rs:16  '
# A moved line whose own partner is a run pairs with that run, not with an
# identical single line of a deleted fn (`legacy`, the line indented
# deeper so git does not keep it in place).
t="$(tree forwarder_run_before_other_line_passes)"
put "$t" "$LIB" "pub struct Signex;
impl Signex {
    pub fn opened(&mut self) {
        $RUN3
    }
}
fn caller(s: &mut Signex) { s.opened(); }
fn legacy() {
    if true {
        $RUN1
    }
}"
calls "$t" "$LIB 9 9 29 $LIB 3 opened"
commit_base "$t"
put "$t" "$LIB" "pub struct Signex;
impl Signex {
    pub fn opened(&mut self) {
        opened(self)
    }
}
fn caller(s: &mut Signex) { s.opened(); }
fn opened(app: &mut Signex) {
    $RUN1
}"
calls "$t" "$LIB 4 4 9 $LIB 8 opened
$LIB 7 7 29 $LIB 3 opened"
expect forwarder_run_before_other_line_passes 0 "$t" --no-growth HEAD
# Own-method pairing only for a free fn some forwarder calls: `opened` here
# has none, so its `read(app)` must not take the method's `read(self)`
# (which `shut` keeps) before the plain pairing gives it `other`'s line.
t="$(pair_repo home_needs_forwarder_passes 'pub struct Signex;
impl Signex {
    pub fn opened(&mut self) {
        std::fs::read(self);
    }
}
fn other(app: &str) {
    std::fs::read(app);
}')"
put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    pub fn shut(&mut self) {
        if true {
            std::fs::read(self);
        }
    }
}
fn opened(app: &str) {
    if true {
        std::fs::read(app);
    }
}'
expect home_needs_forwarder_passes 0 "$t" --no-growth HEAD
# Own-method pairing only for the outermost fn: a fn `closed` nested in
# `tidy` gets none, so it cannot take the moved `closed` body's line.
# (tidy's base line sits deeper so git does not keep it in place.)
t="$(tree home_is_outermost_fn_passes)"
put "$t" "$LIB" "${TWIN_BASE%%
fn spare*}"'
fn tidy() {
    if true {
        if true {
            std::fs::read("same");
        }
    }
}'
calls "$t" "$LIB 10 10 29 $LIB 3 opened
$LIB 11 11 28 $LIB 6 closed"
commit_base "$t"
put "$t" "$LIB" "$TWIN_HEAD"'
fn tidy() {
    fn closed() {
        std::fs::read("same");
    }
}
fn closed(app: &mut Signex) {
    std::fs::read("same");
}
fn opened(app: &mut Signex) {
    std::fs::read("same");
}'
calls "$t" "$LIB 4 4 9 $LIB 20 opened
$LIB 7 7 9 $LIB 17 closed
$LIB 10 10 29 $LIB 3 opened
$LIB 11 11 28 $LIB 6 closed"
expect home_is_outermost_fn_passes 0 "$t" --no-growth HEAD
# An own run lies wholly in its home fn on the added side too (the run
# window, #4042 review). The run `}` (end of free fn `opened`) + `closed`'s
# head + its write matches the base method closed's nested-fn line, before
# `closed`'s own line pairs alone; taking it would leave tidy's identical
# moved line no partner. run_window_case <name> <lines between the two free
# fns>: with `fn spare` there, the run starts at the `}` of a fn that is no
# home, so the window refuses lines in no home as well as another home's.
run_window_case() {
  local t between="$2" at=14
  [[ -n "$between" ]] && at=$((14 + $(printf '%s\n' "$between" | wc -l)))
  t="$(tree "$1")"
  put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    pub fn opened(&mut self) {
        std::fs::read(self);
    }
    pub fn closed(&mut self) {
        std::fs::write(self,
            1);
        {
        } fn closed(app: &mut Signex) { std::fs::write(app, 1);
        }
    }
}
fn caller(s: &mut Signex) { s.opened(); s.closed(); }'
  calls "$t" "$LIB 14 14 29 $LIB 3 opened
$LIB 14 14 41 $LIB 6 closed"
  commit_base "$t"
  put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    pub fn opened(&mut self) {
        opened(self)
    }
    pub fn closed(&mut self) {
        closed(self)
    }
}
fn caller(s: &mut Signex) { s.opened(); s.closed(); }
fn opened(app: &mut Signex) {
    std::fs::read(app);
}'"${between:+
$between}"'
fn closed(app: &mut Signex) {
    std::fs::write(app, 1);
}
fn tidy() {
    {
    } fn closed(app: &mut Signex) { std::fs::write(app, 1);
    }
}'
  calls "$t" "$LIB 4 4 9 $LIB 11 opened
$LIB 7 7 9 $LIB $at closed
$LIB 10 10 29 $LIB 3 opened
$LIB 10 10 41 $LIB 6 closed"
  expect "$1" 0 "$t" --no-growth HEAD
}
run_window_case own_run_stays_in_home_fn_passes ''
run_window_case own_run_window_from_plain_fn_passes 'fn spare() {
    let _ = 1;
}'
# The `self` reading goes one way, removed to added, and only in code.
t="$(pair_repo self_app_swap_fails 'pub struct Signex;
impl Signex {
    pub fn f(&self, app: &str) {
        std::fs::copy(app, self);
    }
}')"
put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    pub fn f(&self, app: &str) {
        std::fs::copy(self, app);
    }
}'
expect self_app_swap_fails 1 "$t" --no-growth HEAD
said self_app_swap_fails 'src/lib.rs:4  file'
t="$(pair_repo app_to_self_reverse_fails 'pub struct Signex;
fn f(app: &str) {
    std::fs::read(app);
}')"
put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    fn f(&self) {
        std::fs::read(self);
    }
}'
expect app_to_self_reverse_fails 1 "$t" --no-growth HEAD
said app_to_self_reverse_fails 'src/lib.rs:4  file'
QS='"self"'; QA='"app"'
t="$(pair_repo self_in_a_string_kept "${MOVE_BASE/self.name(at)/$QS}")"
put "$t" "$LIB" "${MOVE_HEAD/app.name(at)/$QA}"
expect self_in_a_string_kept 1 "$t" --no-growth HEAD
said self_in_a_string_kept 'src/lib.rs:6  file'
t="$(pair_repo self_in_a_comment_kept "${MOVE_BASE/self.name(at));/self.name(at)); // self}")"
put "$t" "$LIB" "${MOVE_HEAD/app.name(at));/app.name(at)); // app}"
expect self_in_a_comment_kept 1 "$t" --no-growth HEAD
said self_in_a_comment_kept 'src/lib.rs:6  file'

# ---- runs: a moved statement rustfmt joins or splits (up to 4 lines) is a
# move when its tokens are the same; whitespace inside a literal counts.
RUN_SPLIT='fn f(b: u32) {
    let x =
        std::fs::write("a", b);
}'
RUN_JOINED='fn f(b: u32) {
    let x = std::fs::write("a", b);
}'
t="$(pair_repo run_join_passes "$RUN_SPLIT")"
put "$t" "$LIB" "$RUN_JOINED"
expect run_join_passes 0 "$t" --no-growth HEAD
t="$(pair_repo run_split_passes "$RUN_JOINED")"
put "$t" "$LIB" "$RUN_SPLIT"
expect run_split_passes 0 "$t" --no-growth HEAD
t="$(pair_repo run_join_extra_arg_fails "$RUN_SPLIT")"
put "$t" "$LIB" "${RUN_JOINED/b);/b, 1);}"
expect run_join_extra_arg_fails 1 "$t" --no-growth HEAD
said run_join_extra_arg_fails 'src/lib.rs:2  file'
t="$(pair_repo run_join_dropped_arg_fails "$RUN_SPLIT")"
put "$t" "$LIB" "${RUN_JOINED/, b);/);}"
expect run_join_dropped_arg_fails 1 "$t" --no-growth HEAD
said run_join_dropped_arg_fails 'src/lib.rs:2  file'
t="$(pair_repo run_join_string_space_fails "$RUN_SPLIT")"
put "$t" "$LIB" "${RUN_JOINED/\"a\"/\"a \"}"
expect run_join_string_space_fails 1 "$t" --no-growth HEAD
said run_join_string_space_fails 'src/lib.rs:2  file'
# A run pairs only with removed lines that held the same hits in the base: a
# call that was no IO there (another `use`) joined into an IO call fails.
t="$(tree run_unwatched_base_fails)"
put "$t" "$LIB" 'mod theme { pub fn resolve(x: u32) -> u32 { x } }
mod confine { pub fn resolve(x: u32) { std::fs::read("a"); } }
use theme::resolve;
fn w() {
    let x =
        resolve(0);
}
fn y() { confine::resolve(9); }'
calls "$t" "$LIB 6 6 9 $LIB 1 resolve
$LIB 8 8 10 $LIB 2 resolve"
commit_base "$t"
put "$t" "$LIB" 'mod theme { pub fn resolve(x: u32) -> u32 { x } }
mod confine { pub fn resolve(x: u32) { std::fs::read("a"); } }
use confine::resolve;
fn w() {
    let x = resolve(0);
}
fn y() {}'
calls "$t" "$LIB 5 5 13 $LIB 2 resolve"
expect run_unwatched_base_fails 1 "$t" --no-growth HEAD
said run_unwatched_base_fails 'src/lib.rs:5  helper'
# Whitespace is dropped only beside a non-word character: `mut f` is not
# `mutf`, on one line or joined from two.
t="$(pair_repo token_merge_fails 'fn f(p: &str) {
    let mut f = std::fs::File::create(p);
}')"
put "$t" "$LIB" 'fn f(p: &str) {
    let mutf = std::fs::File::create(p);
}'
expect token_merge_fails 1 "$t" --no-growth HEAD
said token_merge_fails 'src/lib.rs:2  file'
TOKEN_SPLIT='fn f(p: &str) {
    let mut
        f = std::fs::File::create(p);
}'
t="$(pair_repo token_run_join_passes "$TOKEN_SPLIT")"
put "$t" "$LIB" 'fn f(p: &str) {
    let mut f = std::fs::File::create(p);
}'
expect token_run_join_passes 0 "$t" --no-growth HEAD
t="$(pair_repo token_run_merge_fails "$TOKEN_SPLIT")"
put "$t" "$LIB" 'fn f(p: &str) {
    let mutf = std::fs::File::create(p);
}'
expect token_run_merge_fails 1 "$t" --no-growth HEAD
said token_run_merge_fails 'src/lib.rs:2  file'
# A trailing comma before `]` or `}` is no token for a run, nor before `)`
# when the group has another comma; `(p,)` to `(p)` stays an edit.
t="$(pair_repo trailing_comma_join_passes 'fn f(b: u32) {
    std::fs::write(
        "a",
        b,
    );
}')"
put "$t" "$LIB" 'fn f(b: u32) {
    std::fs::write("a", b);
}'
expect trailing_comma_join_passes 0 "$t" --no-growth HEAD
t="$(pair_repo single_trailing_comma_fails 'fn f(p: &str) {
    std::fs::read(
        p,
    );
}')"
put "$t" "$LIB" 'fn f(p: &str) {
    std::fs::read(p);
}'
expect single_trailing_comma_fails 1 "$t" --no-growth HEAD
said single_trailing_comma_fails 'src/lib.rs:2  file'
t="$(pair_repo bracket_trailing_comma_passes 'fn f() {
    std::fs::write("a", [1, 2,]);
}')"
put "$t" "$LIB" 'fn f() {
    std::fs::write("a", [1, 2]);
}'
expect bracket_trailing_comma_passes 0 "$t" --no-growth HEAD
# Two operator characters keep their space: `& &` (and of a reference) is
# not `&&`, on one line or joined from two.
t="$(pair_repo punct_merge_fails 'fn f(a: bool, p: &str) -> bool {
    a & &std::fs::remove_file(p).is_ok()
}')"
put "$t" "$LIB" 'fn f(a: bool, p: &str) -> bool {
    a && std::fs::remove_file(p).is_ok()
}'
expect punct_merge_fails 1 "$t" --no-growth HEAD
said punct_merge_fails 'src/lib.rs:2  file'
t="$(pair_repo punct_run_merge_fails 'fn f(a: bool, p: &str) -> bool {
    a &
        &std::fs::remove_file(p).is_ok()
}')"
put "$t" "$LIB" 'fn f(a: bool, p: &str) -> bool {
    a && std::fs::remove_file(p).is_ok()
}'
expect punct_run_merge_fails 1 "$t" --no-growth HEAD
said punct_run_merge_fails 'src/lib.rs:2  file'
# A group holding `<` or `|` never drops its `,)`: the commas of generics
# or closure parameters are not the group's own.
t="$(pair_repo tuple_generic_comma_fails 'fn f() {
    std::fs::write("p", format!("{:?}", (g::<A, B>(1),)));
}')"
put "$t" "$LIB" 'fn f() {
    std::fs::write("p", format!("{:?}", (g::<A, B>(1))));
}'
expect tuple_generic_comma_fails 1 "$t" --no-growth HEAD
said tuple_generic_comma_fails 'src/lib.rs:2  file'
t="$(pair_repo tuple_closure_comma_fails 'fn f() {
    std::fs::write("p", format!("{:?}", (|a, b| a + b,).0(1, 2)));
}')"
put "$t" "$LIB" 'fn f() {
    std::fs::write("p", format!("{:?}", (|a, b| a + b).0(1, 2)));
}'
expect tuple_closure_comma_fails 1 "$t" --no-growth HEAD
said tuple_closure_comma_fails 'src/lib.rs:2  file'
# A `)` closing a group opened before the run keeps its comma: here the
# `(` and the generic's `<` sit on the unchanged first line.
t="$(pair_repo depth0_tuple_comma_fails 'fn f() {
    std::fs::write("p", format!("{:?}", (g::<A,
        B, C>(1),
    )));
}')"
put "$t" "$LIB" 'fn f() {
    std::fs::write("p", format!("{:?}", (g::<A,
        B, C>(1))));
}'
expect depth0_tuple_comma_fails 1 "$t" --no-growth HEAD
said depth0_tuple_comma_fails 'src/lib.rs:3  file'

# ---- a line inside a multi-line string or raw string pairs only as the
# same bytes, indentation included; its first line (code, then the open
# literal) may re-indent and take the `self` reading in its code.
ML_BASE='fn f() {
    std::fs::write("p", "one
two  three
/srv/self/data
");
}'
t="$(pair_repo ml_string_space_fails "$ML_BASE")"
put "$t" "$LIB" "${ML_BASE/two  three/two three}"
expect ml_string_space_fails 1 "$t" --no-growth HEAD
said ml_string_space_fails 'src/lib.rs:3  file'
t="$(pair_repo ml_string_self_fails "$ML_BASE")"
put "$t" "$LIB" "${ML_BASE/self\/data/app\/data}"
expect ml_string_self_fails 1 "$t" --no-growth HEAD
said ml_string_self_fails 'src/lib.rs:4  file'
t="$(pair_repo ml_string_reindented_fails "$ML_BASE")"
put "$t" "$LIB" "${ML_BASE/
two  three/
    two  three}"
expect ml_string_reindented_fails 1 "$t" --no-growth HEAD
said ml_string_reindented_fails 'src/lib.rs:3  file'
t="$(pair_repo ml_raw_string_space_fails 'fn f() {
    std::fs::write("p", r#"a
x  y
"#);
}')"
put "$t" "$LIB" 'fn f() {
    std::fs::write("p", r#"a
xy
"#);
}'
expect ml_raw_string_space_fails 1 "$t" --no-growth HEAD
said ml_raw_string_space_fails 'src/lib.rs:3  file'
# A body moved into a free fn with its multi-line string unchanged passes.
t="$(pair_repo ml_string_in_moved_body_passes 'pub struct Signex;
impl Signex {
    pub fn clicked(&mut self) {
        std::fs::write(self.name(), "one
two
");
    }
    pub fn name(&self) -> String { String::new() }
}')"
put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    pub fn name(&self) -> String { String::new() }
}
fn clicked(app: &mut Signex) {
    std::fs::write(app.name(), "one
two
");
}'
expect ml_string_in_moved_body_passes 0 "$t" --no-growth HEAD
# ---- a forwarder into a free fn the base already had, whose IO stays,
# fails: the fn is no moved body.
t="$(tree forwarder_into_existing_fn_fails)"
put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    pub fn clicked(&mut self, at: u32) {
        std::fs::read(self.name(at));
    }
    pub fn name(&self, at: u32) -> String { at.to_string() }
}
fn caller(s: &mut Signex) { s.clicked(1); }
fn clicked(app: &mut Signex, at: u32) {
    std::fs::write(app.name(at), "");
}'
calls "$t" "$LIB 8 8 29 $LIB 3 clicked"
commit_base "$t"
put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    pub fn clicked(&mut self, at: u32) {
        clicked(self, at)
    }
    pub fn name(&self, at: u32) -> String { at.to_string() }
}
fn caller(s: &mut Signex) { s.clicked(1); }
fn clicked(app: &mut Signex, at: u32) {
    std::fs::read(app.name(at));
    std::fs::write(app.name(at), "");
}'
calls "$t" "$LIB 4 4 9 $LIB 9 clicked
$LIB 8 8 29 $LIB 3 clicked"
expect forwarder_into_existing_fn_fails 1 "$t" --no-growth HEAD
said forwarder_into_existing_fn_fails 'src/lib.rs:4  helper'

# ---- a pure forwarder is transparent (#4050): a call of the method counts
# as a call of the IO fn it forwards to, its own call is watched but not
# counted. The base (FWD2_BASE) has two callers of the IO method `clicked`.
PURE_HEAD='pub struct Signex;
impl Signex {
    pub fn clicked(&mut self, at: u32) {
        clicked(self, at)
    }
    pub fn name(&self, at: u32) -> String { at.to_string() }
}
fn caller(s: &mut Signex) { s.clicked(1); }
fn other(s: &mut Signex) { s.clicked(2); }
fn clicked(app: &mut Signex, at: u32) {
    std::fs::read(app.name(at));
}'
PURE_CALLS="$LIB 4 4 9 $LIB 10 clicked
$LIB 8 8 29 $LIB 3 clicked
$LIB 9 9 28 $LIB 3 clicked"
# The move keeps the totals: two helper calls, as in the base, no shrink.
t="$(fwd2_repo pure_forwarder_keeps_totals)"
put "$t" "$LIB" "$PURE_HEAD"
calls "$t" "$PURE_CALLS"
expect pure_forwarder_keeps_totals 0 "$t" --no-growth HEAD
not_said pure_forwarder_keeps_totals 'less IO than listed'
expect pure_forwarder_totals 0 "$t" --base-run
said pure_forwarder_totals 'T demo helper 2'
# Every call watched in the base is watched after the move; the forwarder's
# own call is watched too.
expect pure_forwarder_callers_watched 0 "$t" --hits-all
for l in 8 9 4; do said pure_forwarder_callers_watched "$LIB"$'\t'"$l"$'\thelper\tclicked'; done
said pure_forwarder_callers_watched "$LIB"$'\t11\tfile'
# A new caller of the moved method grows the helper total and is an edited
# IO line.
t="$(fwd2_repo pure_forwarder_new_caller_fails)"
put "$t" "$LIB" "$PURE_HEAD
fn third(s: &mut Signex) { s.clicked(3); }"
calls "$t" "$PURE_CALLS
$LIB 13 13 28 $LIB 3 clicked"
expect pure_forwarder_new_caller_fails 1 "$t" --no-growth HEAD
said pure_forwarder_new_caller_fails 'more helper calls than HEAD held'
said pure_forwarder_new_caller_fails 'src/lib.rs:13  helper'
# The edit rule alone: the new caller takes the place of a removed one, so
# the total stays.
t="$(fwd2_repo pure_forwarder_new_caller_edit_fails)"
put "$t" "$LIB" "${PURE_HEAD%%
fn other*}
fn third(s: &mut Signex) { s.clicked(3); }
fn ${PURE_HEAD##*
fn }"
calls "$t" "$PURE_CALLS"
expect pure_forwarder_new_caller_edit_fails 1 "$t" --no-growth HEAD
said pure_forwarder_new_caller_edit_fails 'src/lib.rs:9  helper'
not_said pure_forwarder_new_caller_edit_fails 'more helper calls'
# A forwarder to a fn without IO makes no helper call.
t="$(tree forwarder_to_plain_fn_passes)"
put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    pub fn tidy(&mut self) {
        tidy(self)
    }
}
fn caller(s: &mut Signex) { s.tidy(); }
fn tidy(app: &mut Signex) { let _ = app; }'
calls "$t" "$LIB 4 4 9 $LIB 8 tidy
$LIB 7 7 29 $LIB 3 tidy"
expect forwarder_to_plain_fn_passes 0 "$t"
# Two fns named `clicked` stay apart: other.rs's forwarder goes to its own
# `clicked` without IO, and `user` calls both; neither counts.
t="$(fwd2_repo pure_forwarder_same_name_apart)"
put "$t" "$LIB" "$PURE_HEAD
mod other;"
put "$t" crates/demo/src/other.rs 'use crate::Signex;
impl Signex {
    pub fn clicked(&mut self) {
        clicked(self)
    }
}
fn clicked(app: &mut Signex) { let _ = app; }
fn user(s: &mut Signex) { s.clicked(); clicked(s); }'
calls "$t" "$PURE_CALLS
crates/demo/src/other.rs 4 4 9 crates/demo/src/other.rs 7 clicked
crates/demo/src/other.rs 8 8 27 crates/demo/src/other.rs 3 clicked
crates/demo/src/other.rs 8 8 40 crates/demo/src/other.rs 7 clicked"
expect pure_forwarder_same_name_apart 0 "$t" --base-run
said pure_forwarder_same_name_apart 'T demo helper 2'
# A forwarder's one call site may land on several IO fns (cfg-split, the
# OS runs merged): it stands for each, as a direct call would, so its
# caller counts twice and a new caller grows the total.
CFG_HEAD='pub struct Signex;
impl Signex {
    pub fn clicked(&mut self) {
        clicked(self)
    }
}
fn caller(s: &mut Signex) { s.clicked(); }
#[cfg(unix)]
fn clicked(app: &mut Signex) { std::fs::read("u"); }
#[cfg(windows)]
fn clicked(app: &mut Signex) { std::fs::read("w"); }'
CFG_CALLS="$LIB 4 4 9 $LIB 9 clicked
$LIB 4 4 9 $LIB 11 clicked
$LIB 7 7 29 $LIB 3 clicked"
t="$(tree pure_forwarder_cfg_split_new_caller_fails)"
put "$t" "$LIB" "$CFG_HEAD"
calls "$t" "$CFG_CALLS"
expect pure_forwarder_cfg_split_totals 0 "$t" --base-run
said pure_forwarder_cfg_split_totals 'T demo helper 2'
commit_base "$t"
put "$t" "$LIB" "$CFG_HEAD
fn third(s: &mut Signex) { s.clicked(); }"
calls "$t" "$CFG_CALLS
$LIB 12 12 28 $LIB 3 clicked"
expect pure_forwarder_cfg_split_new_caller_fails 1 "$t" --no-growth HEAD
said pure_forwarder_cfg_split_new_caller_fails 'more helper calls than HEAD held'
# Per fn: the one caller line is a helper call of both `clicked` fns, and
# the forwarder's own call counts for neither (a link to each).
reported pure_forwarder_cfg_split_new_caller_fails 'demo src/lib.rs::caller helper 2'
not_reported pure_forwarder_cfg_split_new_caller_fails 'demo src/lib.rs::clicked helper'
# A link is matched by whole IO fn id: the forwarder in lib.rs holds one call
# site that lands on a13.rs's IO fn (id 13, its link) and, in these facts,
# also on a03.rs's forwarder, which stands for a03.rs's IO fn (id 3). That
# second row is a helper call, not a link, though "3" is inside " 13 ".
# Ids follow the sorted IO fn list, so a01..a13 hold ids 1..13.
t="$(tree forwarder_link_by_whole_id)"
put "$t" "$LIB" 'pub struct Signex;
impl Signex {
    pub fn clicked(&mut self) {
        clicked(self)
    }
}'
for i in 01 02 04 05 06 07 08 09 10 11 12; do put "$t" "crates/demo/src/a$i.rs" "fn io$i() { std::fs::read(\"p\"); }"; done
put "$t" crates/demo/src/a03.rs 'use crate::Signex;
impl Signex {
    pub fn clicked(&mut self) {
        clicked(self)
    }
}
fn clicked(app: &mut Signex) { std::fs::read("t3"); }'
put "$t" crates/demo/src/a13.rs 'use crate::Signex;
fn clicked(app: &mut Signex) { std::fs::read("t13"); }'
calls "$t" "$LIB 4 4 9 crates/demo/src/a13.rs 2 clicked
$LIB 4 4 9 crates/demo/src/a03.rs 3 clicked
crates/demo/src/a03.rs 4 4 9 crates/demo/src/a03.rs 7 clicked"
expect forwarder_link_by_whole_id 0 "$t" --base-run
said forwarder_link_by_whole_id 'T demo helper 1'
# Two call sites in a forwarder (facts the shape check cannot see) make it
# no pure forwarder: both are plain helper calls, its caller counts nothing.
t="$(tree forwarder_two_sites_not_transparent)"
put "$t" "$LIB" "${CFG_HEAD%%
#\[cfg(unix)\]*}
fn clicked(app: &mut Signex) { std::fs::read(\"u\"); }"
calls "$t" "$LIB 4 4 9 $LIB 8 clicked
$LIB 4 4 20 $LIB 8 clicked
$LIB 7 7 29 $LIB 3 clicked"
expect forwarder_two_sites_not_transparent 0 "$t" --base-run
said forwarder_two_sites_not_transparent 'T demo helper 2'

# ---- --no-growth needs the base's facts: without them it stops (exit 2),
# never matching the base's calls by text instead.
t="$(shared_tree no_base_facts_exits_2)"
put "$t" "$LIB" "${SHARED/resolve(1)/resolve(2)}"
NO_BASE_FACTS=1 expect no_base_facts_exits_2 2 "$t" --no-growth HEAD
said no_base_facts_exits_2 '--no-growth needs IO_CENSUS_BASE_FACTS'
# Why: a line of the same text can be a non-IO call in the base and an IO
# call in the head (another `use` in scope). Swapped for an IO call the change
# removes, the totals stay equal; with the base's facts the added line is no
# move (the removed one held no hit), so it fails.
t="$(tree same_text_swap_into_io_fails)"
put "$t" "$LIB" 'mod theme { pub fn resolve(x: u32) -> u32 { x } }
mod confine { pub fn resolve(x: u32) { std::fs::read("a"); } }
mod a { use crate::theme::resolve; fn w() {
    resolve(0);
} }
mod b { use crate::confine::resolve; fn v() {
} }
fn x() { confine::resolve(9); }'
calls "$t" "$LIB 4 4 5 $LIB 1 resolve
$LIB 8 8 10 $LIB 2 resolve"
commit_base "$t"
put "$t" "$LIB" 'mod theme { pub fn resolve(x: u32) -> u32 { x } }
mod confine { pub fn resolve(x: u32) { std::fs::read("a"); } }
mod a { use crate::theme::resolve; fn w() {
} }
mod b { use crate::confine::resolve; fn v() {
    resolve(0);
} }
fn x() {}'
calls "$t" "$LIB 6 6 5 $LIB 2 resolve"
expect same_text_swap_into_io_fails 1 "$t" --no-growth HEAD
said same_text_swap_into_io_fails 'src/lib.rs:6  helper'
# With the base's facts the cap is the base's own count: a call line that
# stays as it is but resolves to an IO function after a `use` changed does
# not spend slack a shrink left in the helper total.
t="$(tree resolution_change_into_slack)"
put "$t" "$LIB" 'mod theme { pub fn resolve(x: u32) -> u32 { x } }
mod confine { pub fn resolve(x: u32) { std::fs::read("a"); } }
use theme::resolve;
fn a() { confine::resolve(1); }
fn b() { confine::resolve(2); }
fn w() { resolve(0); }'
calls "$t" "$LIB 4 4 10 $LIB 2 resolve
$LIB 5 5 10 $LIB 2 resolve
$LIB 6 6 10 $LIB 1 resolve"
commit_base "$t"
put "$t" "$LIB" 'mod theme { pub fn resolve(x: u32) -> u32 { x } }
mod confine { pub fn resolve(x: u32) { std::fs::read("a"); } }
use theme::resolve;
fn a() { confine::resolve(1); }
fn w() { resolve(0); }'
calls "$t" "$LIB 4 4 10 $LIB 2 resolve
$LIB 5 5 10 $LIB 1 resolve"
git -C "$t" -c user.name=t -c user.email=t@t commit -qam 'PR1: drop a caller, baseline kept'
cp "$t/.census-calls" "$t/.census-base-calls"
put "$t" "$LIB" 'mod theme { pub fn resolve(x: u32) -> u32 { x } }
mod confine { pub fn resolve(x: u32) { std::fs::read("a"); } }
use confine::resolve;
fn a() { confine::resolve(1); }
fn w() { resolve(0); }'
calls "$t" "$LIB 4 4 10 $LIB 2 resolve
$LIB 5 5 10 $LIB 2 resolve"
expect resolution_change_into_slack_with_base_facts_fails 1 "$t" --no-growth HEAD
said resolution_change_into_slack_with_base_facts_fails 'demo helper (1 on HEAD, 2 now)'
# Linux-only facts pass --no-growth when IO_CENSUS_REQUIRED_RUNS names the
# Linux runs (PR CI), and fail without it.
t="$(repo required_runs_linux_only)"
facts_of "$t" /dev/null "$TMP/required_runs.jsonl"
grep -vE '"os":"(macos|windows)"' "$TMP/required_runs.jsonl" > "$TMP/required_runs_linux.jsonl"
status=0
(cd "$t" && IO_CENSUS_ROOT="$t" IO_CENSUS_FACTS="$TMP/required_runs_linux.jsonl" IO_CENSUS_BASE_FACTS="$TMP/required_runs_linux.jsonl" \
  IO_CENSUS_REQUIRED_RUNS="linux/workspace linux/cell-worker" bash "$GATE" --no-growth HEAD) > "$TMP/required_runs.out" 2>&1 || status=$?
if [[ $status -ne 0 ]]; then
  echo "FAIL  required_runs_linux_only — expected exit 0, gate exit $status"; sed 's/^/      /' "$TMP/required_runs.out"; failures=$((failures + 1))
else
  echo "ok    required_runs_linux_only"
fi
run_with_facts required_runs_default_all 2 "$t" "$TMP/required_runs_linux.jsonl" 'missing: macos/workspace windows/workspace' --no-growth HEAD

# ---- downloaded facts are used only when they carry their commit's tree
# key (scripts/io-census/verify_facts.sh, which CI runs on trunk's
# artifact): a forged or mismatched file is refused, never trusted.
VERIFY="$ROOT/scripts/io-census/verify_facts.sh"
t="$(repo forged_facts)"
facts_of "$t" /dev/null "$TMP/forged_ok.jsonl"
# verified <name> <want exit> <facts> <commit> [--same-rules-as <rev>]
verified() {
  local status=0
  (cd "$t" && bash "$VERIFY" "${@:3}") > "$TMP/$1.out" 2>&1 || status=$?
  if [[ $status -ne $2 ]]; then
    echo "FAIL  $1 — expected exit $2, verify_facts exit $status"; sed 's/^/      /' "$TMP/$1.out"; failures=$((failures + 1))
  else
    echo "ok    $1"
  fi
}
verified facts_of_the_commit_accepted 0 "$TMP/forged_ok.jsonl" HEAD
jq -c 'if .fact == "meta" then .tree = "0000000000000000000000000000000000000000" else . end' "$TMP/forged_ok.jsonl" > "$TMP/forged_key.jsonl"
verified forged_tree_key_refused 1 "$TMP/forged_key.jsonl" HEAD
{ cat "$TMP/forged_ok.jsonl"; printf '%s\n' '{"fact":"meta","os":"linux","tree":"bad","runs":["workspace"]}'; } > "$TMP/forged_extra.jsonl"
verified forged_extra_run_refused 1 "$TMP/forged_extra.jsonl" HEAD
put "$t" "$LIB" 'fn f() { std::fs::read("other"); }'
git -C "$t" -c user.name=t -c user.email=t@t commit -qam other
verified facts_of_another_commit_refused 1 "$TMP/forged_ok.jsonl" HEAD
verified facts_of_the_parent_accepted 0 "$TMP/forged_ok.jsonl" HEAD~1
grep -v '"fact":"meta"' "$TMP/forged_ok.jsonl" > "$TMP/forged_nometa.jsonl"
verified facts_without_run_refused 1 "$TMP/forged_nometa.jsonl" HEAD~1
# Facts collected under other census rules do not stand in for the base's in
# a change that edits the rules (CI then lints the base with the head's).
verified facts_under_the_same_rules_accepted 0 "$TMP/forged_ok.jsonl" HEAD~1 --same-rules-as HEAD
printf '%s\n' '# a rules change' >> "$t/scripts/io-census/shell-own.txt"
git -C "$t" -c user.name=t -c user.email=t@t commit -qam rules
verified facts_under_other_rules_refused 1 "$TMP/forged_ok.jsonl" HEAD~2 --same-rules-as HEAD
# A change that edits the rules, with the base's facts collected under its
# own (the head's) rules, runs: no exit 2.
put "$t" "$LIB" 'fn f() { std::fs::read("other"); }
fn g() {}'
expect rules_change_with_base_facts_runs 0 "$t" --no-growth HEAD

# ---- the keys cover what a crate's build reads: every crate file (not only
# src/**/*.rs) and the files outside crates/ its build.rs names, so a change
# there relints the crate (collect_facts.sh --reuse) and the facts' tree key
# moves; the unpacked base holds those files too.
t="$(repo build_inputs)"
put "$t" crates/demo/build.rs 'fn main() { println!("cargo:rerun-if-changed=../../assets/logo.png"); }'
put "$t" assets/logo.png 'logo 1'
git -C "$t" -c user.name=t -c user.email=t@t add -A
git -C "$t" -c user.name=t -c user.email=t@t commit -qm build
key_of() { (cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE" --crate-keys 2>/dev/null) | awk -F'\t' -v c="$1" '$1 == c { print $2 }'; }
tree_of() { (cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE" --tree-key 2>/dev/null); }
demo0="$(key_of demo)"; global0="$(key_of @global)"; tree0="$(tree_of)"
facts_of "$t" /dev/null "$TMP/build_inputs.jsonl"
verified build_input_unpacked_with_the_base 0 "$TMP/build_inputs.jsonl" HEAD
put "$t" assets/logo.png 'logo 2'
demo1="$(key_of demo)"; tree1="$(tree_of)"
put "$t" crates/demo/build.rs 'fn main() { println!("cargo:rerun-if-changed=../../assets/logo.png"); println!("cargo:rustc-cfg=x"); }'
demo2="$(key_of demo)"
same_global="$(key_of @global)"
if [[ "$demo0" != "$demo1" && "$demo1" != "$demo2" && "$tree0" != "$tree1" && "$global0" == "$same_global" ]]; then
  echo "ok    build_inputs_move_the_crate_key"
else
  echo "FAIL  build_inputs_move_the_crate_key — demo $demo0 $demo1 $demo2, tree $tree0 $tree1, global $global0 $same_global"; failures=$((failures + 1))
fi
# An unpacked tree (--unpack-tree) gives the same --crate-keys, @global
# included, and the same --tree-key as its checkout.
t="$(repo unpacked_keys)"
put "$t" vendor/lib/src/lib.rs 'pub fn v() {}'
put "$t" rust-toolchain.toml '[toolchain]'
put "$t" .cargo/config.toml '[build]'
put "$t" dylint.toml '[signex_arch.roles]'
rm -f "$t/.census-default-roles"
git -C "$t" -c user.name=t -c user.email=t@t add -A
git -C "$t" -c user.name=t -c user.email=t@t commit -qm inputs
mkdir "$TMP/unpacked_keys_tree"
(cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE" --unpack-tree HEAD "$TMP/unpacked_keys_tree" >/dev/null 2>&1)
keys_checkout="$(cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE" --crate-keys 2>/dev/null; IO_CENSUS_ROOT="$t" bash "$GATE" --tree-key 2>/dev/null)"
keys_unpacked="$(IO_CENSUS_ROOT="$TMP/unpacked_keys_tree" bash "$GATE" --crate-keys 2>/dev/null; IO_CENSUS_ROOT="$TMP/unpacked_keys_tree" bash "$GATE" --tree-key 2>/dev/null)"
if [[ -n "$keys_checkout" && "$keys_checkout" == "$keys_unpacked" ]] && grep -q '^@global' <<<"$keys_checkout"; then
  echo "ok    unpacked_tree_keys_match_the_checkout"
else
  echo "FAIL  unpacked_tree_keys_match_the_checkout"; diff <(printf '%s\n' "$keys_checkout") <(printf '%s\n' "$keys_unpacked") | sed 's/^/      /'; failures=$((failures + 1))
fi

# ---- launch hits in test code are keyed by their test fn
case_one launch_test_fn_keys 1 "$APP/app/menu.rs" '#[cfg(test)]
mod tests {
    fn a() { rfd::FileDialog::new(); }
    fn b() { rfd::FileDialog::new(); }
}'
reported launch_test_fn_keys 'signex-app src/app/menu.rs::a launch 1'
reported launch_test_fn_keys 'signex-app src/app/menu.rs::b launch 1'

# ---- CODEOWNERS covers the census files
for p in /scripts/check_io_census.sh /scripts/io-census-baseline.txt /scripts/io-census/ /scripts/io-census/adapter-users.txt /tools/dylint/ /dylint.toml \
         /scripts/check_domain_io.sh /scripts/test_check_domain_io.sh; do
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
