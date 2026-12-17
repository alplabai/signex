#!/usr/bin/env bash
#
# Controls for scripts/check_test_mod_cfg.sh (#2708): each shape the guard must
# catch fails it, and each shape it must leave alone passes.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_test_mod_cfg.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0
SRC="crates/demo/src"

# run_case <name> <expected: fail|pass> <file under the tree> <body> [<file> <body> ..]
#
# Every tree has crates/demo/src/lib.rs. A fail case must name its first file
# in the output, so a crash of the gate does not count as a catch.
run_case() {
  local name="$1" expect="$2" tree="$TMP/$1" status=0 out want="$3"
  shift 2
  mkdir -p "$tree/$SRC"
  printf '%s\n' 'pub mod run;' > "$tree/$SRC/lib.rs"
  while (( $# >= 2 )); do
    mkdir -p "$tree/$(dirname "$1")"
    printf '%s\n' "$2" > "$tree/$1"
    shift 2
  done
  out="$(TEST_MOD_CFG_ROOT="$tree" bash "$GATE" 2>&1)" || status=$?
  [[ "$expect" == pass ]] && want="Test-module guard: OK"
  if [[ "$expect" == fail && $status -ne 1 ]] || [[ "$expect" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $expect, gate exit $status"
    printf '%s\n' "$out" | sed 's/^/        /'
    failures=$((failures + 1))
  elif [[ "$out" != *"$want"* ]]; then
    echo "FAIL  $name — output lacks '$want'"
    printf '%s\n' "$out" | sed 's/^/        /'
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# --- must pass --------------------------------------------------------------

run_case cfg_test pass "$SRC/run.rs" '#[cfg(test)]
mod tests;'
run_case cfg_test_with_doc_comment_and_path pass "$SRC/run.rs" '#[cfg(test)]
// The cases for run().
#[path = "run_cases_tests.rs"]
pub(crate) mod cases;'
run_case cfg_all_test_unix pass "$SRC/run.rs" '#[cfg(all(test, unix))]
pub(crate) mod run_tests;'
run_case cfg_all_unix_test_multi_line pass "$SRC/run.rs" '#[cfg(all(
    debug_assertions,
    test,
))]
mod toolbar_tests;'
# The repro of #3854: `test` is a top-level operand of `all`, the others may
# nest.
run_case cfg_all_test_not_feature pass "$SRC/run.rs" '#[cfg(all(test, not(feature = "x")))]
mod run_tests;'
# The form the FAIL hint names.
run_case cfg_all_test_not_windows_hint_form pass "$SRC/run.rs" '#[cfg(all(test, not(windows)))]
mod x_tests;'
run_case cfg_all_nested_then_test pass "$SRC/run.rs" '#[cfg(all(not(windows), any(unix, wasm), test))]
mod run_tests;'
run_case cfg_any_internal_tests pass "$SRC/run.rs" '#[cfg(any(test, feature = "__internal_tests"))]
mod tests_support;'
run_case inside_a_test_mod pass "$SRC/run.rs" '#[cfg(test)]
mod checks {
    mod bypass_tests;
}'
run_case inside_a_test_fn pass "$SRC/run.rs" '#[cfg(test)]
fn probe() {
    mod inner_tests {}
}'
# A file with a test name is reached only through a checked mod.
run_case mod_lines_in_a_test_file pass "$SRC/run.rs" '#[cfg(test)]
mod tests;' "$SRC/run/tests/mod.rs" 'mod helpers;
mod more_tests;'
run_case names_that_only_end_in_tests pass "$SRC/run.rs" 'mod contests;
mod latests {}' "$SRC/other.rs" 'pub mod attests;'
# Integration tests are not under src/.
run_case integration_tests_folder pass "crates/demo/tests/main.rs" 'mod flow_tests;'
# The other names a path guard skips (#3853): check_engine_ids.sh skips
# `test_support.rs`, check_command_entry.sh skips `test_adapter/`.
run_case test_support_and_test_adapter_under_cfg pass "$SRC/run.rs" '#[cfg(test)]
pub(crate) mod test_support;
#[cfg(any(test, feature = "__internal_tests"))]
pub mod test_adapter;'
run_case binary_with_a_plain_name pass "$SRC/bin/probe.rs" 'fn main() {}' "$SRC/bin/tool/main.rs" 'fn main() {}'
# #3882: a cfg_attr path, an include! or a macro mod with a plain name, or
# under a test cfg, stays allowed.
run_case cfg_attr_path_plain_name pass "$SRC/run.rs" '#[cfg_attr(windows, path = "run_win.rs")]
mod platform;'
run_case cfg_attr_path_under_test_cfg pass "$SRC/run.rs" '#[cfg(test)]
#[cfg_attr(unix, path = "run_tests.rs")]
mod cases;'
run_case include_plain_name pass "$SRC/run.rs" 'include!("command_ids.rs");'
run_case include_under_a_test_mod pass "$SRC/run.rs" '#[cfg(test)]
mod checks {
    include!("checks_tests.rs");
}'
run_case include_in_a_test_fn pass "$SRC/run.rs" '#[cfg(test)]
fn probe() {
    include!("probe_tests.rs");
}'
run_case macro_mod_plain_name pass "$SRC/run.rs" 'macro_rules! decl {
    () => {
        mod contests;
        fn run_tests() {}
    };
}'
run_case macro_mod_under_test_cfg pass "$SRC/run.rs" '#[cfg(test)]
macro_rules! decl {
    () => {
        mod run_tests;
    };
}'
run_case skipped_name_in_a_message pass "$SRC/run.rs" 'fn hint() {
    println!("rename run_tests.rs");
}'

# --- must fail --------------------------------------------------------------

# The repro of #2708: a production file named like a test file.
run_case bypass_tests_without_cfg fail "$SRC/run.rs" 'mod bypass_tests;'
run_case tests_folder_without_cfg fail "$SRC/run.rs" 'pub(crate) mod tests;'
run_case tests_prefix_without_cfg fail "$SRC/run.rs" 'mod tests_support;'
run_case inline_tests_mod_without_cfg fail "$SRC/run.rs" 'mod tests {
    mod inner;
}'
run_case path_to_a_tests_file fail "$SRC/run.rs" '#[path = "probe_tests.rs"]
mod probe;'
run_case path_into_a_tests_folder fail "$SRC/run.rs" '#[path = "tests/probe.rs"]
mod probe;'
run_case path_into_a_named_tests_folder fail "$SRC/run.rs" '#[path = "../dock_tests/probe.rs"]
mod probe;'
run_case cfg_not_test fail "$SRC/run.rs" '#[cfg(not(test))]
mod tests;'
run_case cfg_unix_only fail "$SRC/run.rs" '#[cfg(unix)]
mod run_tests;'
run_case cfg_any_test_other_feature fail "$SRC/run.rs" '#[cfg(any(test, feature = "probe"))]
mod run_tests;'
run_case cfg_all_not_test fail "$SRC/run.rs" '#[cfg(all(unix, not(test)))]
mod run_tests;'
# `test` only inside a nested operand, or not as a bare operand (#3854).
run_case cfg_any_test_unix fail "$SRC/run.rs" '#[cfg(any(test, unix))]
mod run_tests;'
run_case cfg_all_any_test fail "$SRC/run.rs" '#[cfg(all(any(test, unix), windows))]
mod run_tests;'
run_case cfg_all_not_list_with_test fail "$SRC/run.rs" '#[cfg(all(unix, not(windows, test, wasm)))]
mod run_tests;'
run_case cfg_all_test_key_value fail "$SRC/run.rs" '#[cfg(all(unix, test = "1"))]
mod run_tests;'
run_case cfg_all_test_call fail "$SRC/run.rs" '#[cfg(all(unix, test(x)))]
mod run_tests;'
run_case cfg_all_path_test fail "$SRC/run.rs" '#[cfg(all(unix, x::test))]
mod run_tests;'
run_case cfg_all_feature_test fail "$SRC/run.rs" '#[cfg(all(unix, feature = "test"))]
mod run_tests;'
run_case cfg_attr_all_test fail "$SRC/run.rs" '#[cfg_attr(all(test, unix), path = "run_tests.rs")]
mod run_tests;'
run_case cfg_lookalike_attribute fail "$SRC/run.rs" '#[gate_cfg(all(test, unix))]
mod run_tests;'
run_case cfg_all_with_a_second_predicate fail "$SRC/run.rs" '#[cfg(all(test, unix), windows)]
mod run_tests;'
run_case cfg_all_testing fail "$SRC/run.rs" '#[cfg(all(unix, testing))]
mod run_tests;'
run_case cfg_test_in_a_comment fail "$SRC/run.rs" '// #[cfg(test)]
mod run_tests;'
run_case cfg_test_on_the_item_above fail "$SRC/run.rs" '#[cfg(test)]
fn helper() {}
mod run_tests;'
run_case inside_a_production_mod fail "$SRC/run.rs" 'mod dock {
    mod bypass_tests;
}'
run_case binary_named_like_a_test fail "$SRC/bin/probe_tests.rs" 'fn main() {}'
run_case binary_in_a_tests_folder fail "$SRC/bin/tests/main.rs" 'fn main() {}'
# The repro of #3853: the names other path guards skip.
run_case test_support_without_cfg fail "$SRC/run.rs" 'pub(crate) mod test_support;'
run_case test_adapter_without_cfg fail "$SRC/run.rs" 'pub mod test_adapter;'
run_case path_to_a_test_support_file fail "$SRC/run.rs" '#[path = "helpers/test_support.rs"]
mod helpers;'
run_case path_into_a_test_adapter_folder fail "$SRC/run.rs" '#[path = "test_adapter/board.rs"]
mod board;'
run_case binary_named_test_support fail "$SRC/bin/test_support.rs" 'fn main() {}'
run_case binary_in_a_test_adapter_folder fail "$SRC/bin/test_adapter/main.rs" 'fn main() {}'
# The repro of #3882: a skipped file loaded through cfg_attr, include! or a
# macro.
run_case cfg_attr_path_to_test_support fail "$SRC/run.rs" '#[cfg_attr(unix, path = "test_support.rs")]
mod helpers;'
run_case cfg_attr_path_to_a_tests_file fail "$SRC/run.rs" '#[cfg_attr(unix, path = "x_tests.rs")]
mod x;'
run_case cfg_attr_path_multi_line fail "$SRC/run.rs" '#[cfg_attr(
    all(unix, feature = "path"),
    path = "probe/tests/mod.rs"
)]
mod probe;'
run_case cfg_attr_path_into_a_test_adapter_folder fail "$SRC/run.rs" '#[cfg_attr(windows, path = "test_adapter/board.rs")]
mod board;'
run_case include_a_tests_file fail "$SRC/run.rs" 'include!("x_tests.rs");'
run_case include_a_test_support_file fail "$SRC/run.rs" 'pub fn probe() {
    std::include!("helpers/test_support.rs");
}'
run_case include_through_concat fail "$SRC/run.rs" 'include!(concat!(env!("OUT_DIR"), "/gen_tests.rs"));'
run_case include_cfg_unix_only fail "$SRC/run.rs" '#[cfg(unix)]
mod checks {
    include!("checks_tests.rs");
}'
run_case macro_declares_a_tests_mod fail "$SRC/run.rs" 'macro_rules! decl {
    () => {
        mod x_tests;
    };
}
decl!();'
run_case macro_invocation_declares_a_tests_mod fail "$SRC/run.rs" 'cfg_if::cfg_if! {
    if #[cfg(unix)] {
        mod /* unix */ run_tests;
    }
}'
run_case macro_path_to_a_tests_file fail "$SRC/run.rs" 'macro_rules! decl {
    () => {
        #[path = "probe_tests.rs"]
        mod probe;
    };
}'
run_case macro_include_of_a_tests_file fail "$SRC/run.rs" 'macro_rules! decl {
    () => {
        include!("probe_tests.rs");
    };
}'

if (( failures )); then
  echo "test_check_test_mod_cfg: $failures control(s) failed"
  exit 1
fi
echo "test_check_test_mod_cfg: all controls passed"
