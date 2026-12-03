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
  if ! (cd "$TMP/$1" && IO_CENSUS_ROOT="$TMP/$1" bash "$GATE" --report) 2>/dev/null | grep -xF "$2" >/dev/null; then
    echo "FAIL  $1 — --report has no line: $2"
    failures=$((failures + 1))
  fi
}
case_one top_level_key 0 "$LIB" 'static T: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(|| std::time::Instant::now());' 'demo clock 1'
reported top_level_key 'demo src/lib.rs::<top> clock 1'
case_one inner_fn_key 0 "$LIB" 'fn f() { fn g() { std::fs::read("a"); } }' 'demo file 1'
reported inner_fn_key 'demo src/lib.rs::g file 1'
reported moved_to_other_fn_passes 'demo src/lib.rs::g file 1'
case_one bad_baseline_line 1 "$LIB" 'fn f() {}' 'demo f file 1'
case_one qualified_helper_caller 0 "$LIB" 'fn f(p: &Path) { signex_engine::Engine::open(p); }' 'demo helper 1'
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
}' 'demo file 1'

# ---- callers of IO functions (helpers), one level.
case_one caller_of_private_io_fn 0 "$LIB" 'fn read_it() { std::fs::read("a"); }
pub fn load() { read_it(); }
fn user() { load(); }' 'demo file 1
demo helper 1'
# A caller of a caller is not counted: `user` calls `load`, which holds only a
# helper hit, so a total of 2 helper calls is too high (a notice).
case_one caller_of_caller_not_counted 0 "$LIB" 'fn read_it() { std::fs::read("a"); }
pub fn load() { read_it(); }
fn user() { load(); }' 'demo file 1
demo helper 2'
said caller_of_caller_not_counted 'demo helper (listed 2, found 1)'
case_one caller_not_on_baseline 1 "$LIB" 'fn read_it() { std::fs::read("a"); }
pub fn load() { read_it(); }' 'demo file 1'
case_one recursion_not_a_caller 0 "$LIB" 'fn walk(n: u32) { std::fs::read("a"); if n > 0 { walk(n - 1); } }' 'demo file 1'
# Another crate's calls count only when it declares the IO fn's crate as a
# dependency and the fn is pub.
t="$(tree caller_in_other_crate)"
put "$t" "$LIB" 'pub fn load_prefs() { std::fs::read("a"); }'
put "$t" crates/other/src/lib.rs 'fn user() { demo::load_prefs(); }'
put "$t" crates/other/Cargo.toml '[package]
name = "other"

[dependencies]
serde = "1"
demo = { path = "../demo" }

[dev-dependencies]
tempfile = "3"'
printf '%s\n' 'demo file 1' 'other helper 1' > "$t/scripts/io-census-baseline.txt"
expect caller_in_other_crate 0 "$t"
reported caller_in_other_crate 'other src/lib.rs::user helper 1'
# The other dependency spellings: `x.workspace = true`, a target table, a
# `[dependencies.x]` table, a `package = ".."` rename.
for spelling in 'demo.workspace = true' "[target.'cfg(unix)'.dependencies]
demo = { workspace = true }" '[dependencies.demo]
workspace = true' 'renamed = { package = "demo", path = "../demo" }'; do
  case "$spelling" in \[*) toml="$spelling" ;; *) toml="[dependencies]
$spelling" ;; esac
  put "$t" crates/other/Cargo.toml "$toml"
  if ! (cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE" --report) 2>/dev/null | grep -xF 'other src/lib.rs::user helper 1' >/dev/null; then
    echo "FAIL  caller_in_other_crate — not counted with: $spelling"
    failures=$((failures + 1))
  fi
done
# A dev-dependency is no dependency of production code.
put "$t" crates/other/Cargo.toml '[dev-dependencies]
demo = { path = "../demo" }'
expect caller_in_crate_without_dependency 0 "$t"
said caller_in_crate_without_dependency 'other helper (listed 1, found 0)'
# A private IO fn is not reachable from another crate.
t="$(tree caller_of_private_fn_in_other_crate)"
put "$t" "$LIB" 'fn load_prefs() { std::fs::read("a"); }'
put "$t" crates/other/src/lib.rs 'fn user() { demo::load_prefs(); }'
put "$t" crates/other/Cargo.toml '[dependencies]
demo = { path = "../demo" }'
printf '%s\n' 'demo file 1' > "$t/scripts/io-census-baseline.txt"
expect caller_of_private_fn_in_other_crate 0 "$t"
# A same-named fn in a crate that does not depend on the IO fn's crate: its
# calls are not counted (the review's `resolve` in a binary crate).
t="$(tree same_name_unrelated_crate)"
put "$t" crates/cli/src/lib.rs 'pub fn resolve() { std::fs::read("a"); }'
put "$t" "$LIB" 'fn resolve() -> u32 { 1 }
fn user() { resolve(); }'
printf '%s\n' 'cli file 1' > "$t/scripts/io-census-baseline.txt"
printf '%s\n' 'ambiguous resolve' > "$t/scripts/io-census/helpers.txt"
expect same_name_unrelated_crate 0 "$t"
# ..and counted (guessed) once the crate depends on it.
put "$t" crates/demo/Cargo.toml '[dependencies]
cli = { path = "../cli" }'
expect same_name_dependent_crate 1 "$t"
said same_name_dependent_crate 'demo helper (listed 0, found 1)'
t="$(tree ambiguous_io_fn_unlisted)"
put "$t" "$LIB" 'pub fn open() { std::fs::read("a"); }
fn user() { open(); }'
put "$t" crates/other/src/lib.rs 'pub fn open() {}'
printf '%s\n' 'demo file 1' 'demo helper 1' > "$t/scripts/io-census-baseline.txt"
expect ambiguous_io_fn_unlisted 1 "$t"
said ambiguous_io_fn_unlisted 'helpers.txt does not match'
printf '%s\n' 'ambiguous open' > "$t/scripts/io-census/helpers.txt"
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
# --hits-all and --base-run (the --no-growth base run) fail the same way,
# but not on a helpers.txt that does not match.
expect hits_all_with_suppression 1 "$t" --hits-all
expect base_run_with_suppression 1 "$t" --base-run
t="$(tree hits_all_with_bad_shell_own)"
put "$t" "$LIB" 'fn f() {}'
printf '%s\n' "$APP/keymap" > "$t/scripts/io-census/shell-own.txt"
expect hits_all_with_bad_shell_own 1 "$t" --hits-all
expect base_run_with_bad_shell_own 1 "$t" --base-run
t="$(tree hits_all_with_stale_helpers)"
put "$t" "$LIB" 'fn f() { std::fs::read("a"); }'
printf '%s\n' 'ambiguous gone' > "$t/scripts/io-census/helpers.txt"
expect hits_all_with_stale_helpers 0 "$t" --hits-all
expect base_run_with_stale_helpers 0 "$t" --base-run
# --base-run prints the totals and the watched lines.
said base_run_with_stale_helpers 'T demo file 1'
said base_run_with_stale_helpers $'W\tcrates/demo/src/lib.rs\t1\tfile'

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
  if ! (cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE" --report) 2>/dev/null | grep -xF "signex-app src/$p::core_$(basename "$p" .rs) file 1" >/dev/null; then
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
# commit_base <tree>: generate the baseline and helpers.txt, commit as the base.
commit_base() {
  rm -f "$1/scripts/io-census-baseline.txt"
  (cd "$1" && IO_CENSUS_ROOT="$1" bash "$GATE" --generate) >/dev/null 2>&1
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
# adapter folder whose package has another name (which fails on its own too).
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
expect adapter_package_renamed 1 "$t"
said adapter_package_renamed 'demo -> signex-io-fs'
said adapter_package_renamed 'crates/signex-io-fs: [package] name is fsio'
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
# An adapter may depend on a shared signex-io-* building block unlisted.
t="$(tree adapter_on_shared_block)"
put "$t" "$LIB" 'fn f() {}'
put "$t" crates/signex-io-common/src/lib.rs 'pub fn helper() {}'
put "$t" crates/signex-io-fs/src/lib.rs "$ADAPTER_FS"
put "$t" crates/signex-io-fs/Cargo.toml '[dependencies]
signex-io-common = { path = "../signex-io-common" }'
expect adapter_on_shared_block 0 "$t"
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
said adapter_common_names 'notice — new signex-io-* crates against HEAD'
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
# (PR1 merged) dropped one of two guessed `resolve` calls without lowering
# `demo helper 2`; PR2 adds a new caller and fails, naming it.
t="$(tree slack_spent)"
put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn a() { resolve(1); }
fn b() { resolve(2); }'
put "$t" crates/demo/src/theme.rs 'pub fn resolve(x: u32) -> u32 { x }'
commit_base "$t"
put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn a() { resolve(1); }'
git -C "$t" -c user.name=t -c user.email=t@t commit -qam 'PR1: drop a caller, baseline kept'
expect slack_left_is_a_notice 0 "$t" --no-growth HEAD~1
said slack_left_is_a_notice 'demo helper (listed 2, found 1)'
put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn a() { resolve(1); }
fn c() { resolve(3); }'
expect slack_spent 1 "$t" --no-growth HEAD
said slack_spent 'demo helper (1 on HEAD, 2 now)'
said slack_spent 'demo src/lib.rs::c helper (0 in the base, 1 now)'
# The documented limit (io-census.md, "Rules"): renaming an IO function
# changes the text of its call lines, so each fails the edit rule; the
# totals do not change. #3484 renames the non-IO fns instead.
t="$(pair_repo io_fn_renamed_fails 'pub fn save_prefs() { std::fs::write("a", ""); }
fn f() {
    save_prefs();
}')"
put "$t" "$LIB" 'pub fn write_prefs() { std::fs::write("a", ""); }
fn f() {
    write_prefs();
}'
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

# ---- a fn that takes an IO function's name may not hide its callers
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
printf '%s\n' 'demo file 1' 'demo helper 2' > "$t/scripts/io-census-baseline.txt"
printf '%s\n' 'ambiguous io_fn' > "$t/scripts/io-census/helpers.txt"
expect shared_name_listed 0 "$t"
# A new non-IO fn with a name helpers.txt already lists changes nothing.
t="$(tree listed_name_new_fn)"
put "$t" "$LIB" 'pub fn open() { std::fs::read("a"); }
mod other { pub fn open() {} }
fn user() { open(); }'
commit_base "$t"
put "$t" "$LIB" 'pub fn open() { std::fs::read("a"); }
mod other { pub fn open() {} }
fn user() { open(); }
pub struct Z;
impl Z { pub fn open(&self) {} }'
expect listed_name_new_fn 0 "$t" --no-growth HEAD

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
(cd "$t" && GIT_CONFIG_COUNT=2 GIT_CONFIG_KEY_0=diff.noprefix GIT_CONFIG_VALUE_0=true \
  GIT_CONFIG_KEY_1=diff.mnemonicPrefix GIT_CONFIG_VALUE_1=true \
  IO_CENSUS_ROOT="$t" bash "$GATE" --no-growth HEAD) > "$TMP/no_growth_noprefix_config.out" 2>&1 || status=$?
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
if ! (cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE" --report) 2>/dev/null | grep -xF 'demo src/lib.rs::heading helper? 1' >/dev/null; then
  echo "FAIL  guessed_line_edit_passes — heading is not a helper? call"
  failures=$((failures + 1))
fi
put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn heading() { resolve(2); }'
expect guessed_line_edit_passes 0 "$t" --no-growth HEAD
# The documented limit (io-census.md, "Guessed tier", until #3484): guessed
# calls are not watched, so x dropping `io_fn()` while a new y calls the
# shared `resolve` passes under an equal helper total (w keeps `resolve` in
# the base helpers.txt, so the gained-name check does not decide this case).
t="$(tree guessed_swap_limit)"
put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
pub fn io_fn() { std::fs::read("b"); }
fn w() { resolve(0); }
fn x() {
    io_fn();
}'
put "$t" crates/demo/src/theme.rs 'pub fn resolve(x: u32) -> u32 { x }'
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
expect guessed_swap_limit 0 "$t" --no-growth HEAD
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
t="$(pair_repo helper_multi_line_edited 'pub fn with_retry(p: &str) { std::fs::read(p); }
fn f() {
    with_retry(
        "/tmp/scratch",
    );
}')"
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
# Guessed calls are not watched: one moved to a new fn while braces move
# around it passes.
t="$(tree guessed_one_hunk_move)"
put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn heading() {
    resolve(1);
}'
put "$t" crates/demo/src/theme.rs 'pub fn resolve(x: u32) -> u32 { x }'
commit_base "$t"
put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn heading() {
}
fn new_caller() {
    resolve(1);
}'
expect guessed_one_hunk_move 0 "$t" --no-growth HEAD
# A pure rename of a fn that holds a guessed call passes (ren3).
t="$(tree ren3)"
put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn heading() {
    resolve(1);
}'
put "$t" crates/demo/src/theme.rs 'pub fn resolve(x: u32) -> u32 { x }'
commit_base "$t"
put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn title() {
    resolve(1);
}'
expect ren3 0 "$t" --no-growth HEAD
# A fn moved unchanged to another file passes, with its guessed call.
t="$(tree guessed_fn_moved_file)"
put "$t" "$LIB" 'mod theme;
mod other;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn heading() {
    resolve(1);
}'
put "$t" crates/demo/src/theme.rs 'pub fn resolve(x: u32) -> u32 { x }'
put "$t" crates/demo/src/other.rs 'pub fn keep() {}'
commit_base "$t"
put "$t" "$LIB" 'mod theme;
mod other;
pub fn resolve(p: u32) { std::fs::read("a"); }'
put "$t" crates/demo/src/other.rs 'pub fn keep() {}
fn heading() {
    resolve(1);
}'
expect guessed_fn_moved_file 0 "$t" --no-growth HEAD
# The base run skips the helpers.txt comparison: a rules change that alters
# the shared names (here, a base helpers.txt from other rules) does not stop
# --no-growth.
t="$(tree base_helpers_from_other_rules)"
put "$t" "$LIB" 'fn f() {
    let x = 1;
    std::fs::read("a");
}'
commit_base "$t"
printf '%s\n' 'ambiguous gone' > "$t/scripts/io-census/helpers.txt"
git -C "$t" -c user.name=t -c user.email=t@t commit -qam 'old rules'
: > "$t/scripts/io-census/helpers.txt"
put "$t" "$LIB" 'fn f() {
    let x = 2;
    std::fs::read("a");
}'
expect base_helpers_from_other_rules 0 "$t" --no-growth HEAD
t="$(shared_tree guessed_site_new_fails)"
put "$t" "$LIB" 'mod theme;
pub fn resolve(p: u32) { std::fs::read("a"); }
fn heading() { resolve(1); }
fn footer() { resolve(3); }'
expect guessed_site_new_fails 1 "$t" --no-growth HEAD
said guessed_site_new_fails 'more helper calls'
if grep -qiE '(behind|through) a port' "$TMP/guessed_site_new_fails.out"; then
  echo "FAIL  guessed_site_new_fails — a helper growth message mentions a port"
  failures=$((failures + 1))
fi
# Resolving a shared name passes: renaming theme::resolve turns heading's
# guessed call certain, and the helper total stays.
t="$(shared_tree shared_name_resolved_passes)"
put "$t" crates/demo/src/theme.rs 'pub fn shade(x: u32) -> u32 { x }'
(cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE" --generate) >/dev/null 2>&1 || true
expect shared_name_resolved_passes 0 "$t" --no-growth HEAD
# A call through the IO fn's module or type is certain, also for a shared
# name and an inline module; a bare call stays guessed.
t="$(tree qualified_shared_call_certain)"
put "$t" "$LIB" 'mod a { pub fn resolve() { std::fs::read("a"); } }
mod b { pub fn resolve() {} }
fn heading() { a::resolve(); }
fn footer() { resolve(); }'
printf '%s\n' 'demo file 1' 'demo helper 2' > "$t/scripts/io-census-baseline.txt"
printf '%s\n' 'ambiguous resolve' > "$t/scripts/io-census/helpers.txt"
expect qualified_shared_call_certain 0 "$t"
reported qualified_shared_call_certain 'demo src/lib.rs::heading helper 1'
reported qualified_shared_call_certain 'demo src/lib.rs::footer helper? 1'
# A certain line keeps the edit rule.
t="$(tree certain_line_edit_fails)"
put "$t" "$LIB" 'pub fn load(p: u32) { std::fs::read("a"); }
fn heading() { load(1); }'
commit_base "$t"
put "$t" "$LIB" 'pub fn load(p: u32) { std::fs::read("a"); }
fn heading() { load(2); }'
expect certain_line_edit_fails 1 "$t" --no-growth HEAD
said certain_line_edit_fails 'adds or edits IO lines'
# A certain call that leaves through an uncounted shape (a generic call)
# lowers the total; the edited fn is named for review.
t="$(tree certain_call_left_notice)"
put "$t" "$LIB" 'pub fn load(p: u32) { std::fs::read("a"); }
fn heading() { load(1); }'
commit_base "$t"
put "$t" "$LIB" 'pub fn load(p: u32) { std::fs::read("a"); }
fn heading() { load::<u8>(1); }'
(cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE" --generate) >/dev/null 2>&1 || true
expect certain_call_left_notice 0 "$t" --no-growth HEAD
said certain_call_left_notice 'src/lib.rs::heading'

# ---- launch hits in test code are keyed by their test fn
case_one launch_test_fn_keys 1 "$APP/app/menu.rs" '#[cfg(test)]
mod tests {
    fn a() { rfd::FileDialog::new(); }
    fn b() { rfd::FileDialog::new(); }
}'
reported launch_test_fn_keys 'signex-app src/app/menu.rs::a launch 1'
reported launch_test_fn_keys 'signex-app src/app/menu.rs::b launch 1'

# ---- CODEOWNERS covers the census files
for p in /scripts/check_io_census.sh /scripts/io-census-baseline.txt /scripts/io-census/ /scripts/io-census/adapter-users.txt \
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
