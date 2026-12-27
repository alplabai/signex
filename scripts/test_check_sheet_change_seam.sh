#!/usr/bin/env bash
#
# Controls for scripts/check_sheet_change_seam.sh (#2326 M5/M6, issue #2704):
# each shape the guard must catch fails it, and each shape it must leave alone
# passes.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_sheet_change_seam.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0
APP="crates/signex-app/src/app"

CORE_OK='pub(crate) fn settle_sheet_at(&mut self) -> Vec<u8> { Vec::new() }
pub(super) fn warning_notice() {}
pub(self) fn self_only() {}
fn private_step() {}'
LIST_OK='# the exception
handlers/editing_commands/sheet_on.rs after_sheet_change'
WRAPPER='impl Signex {
    fn after_sheet_change(&mut self) { let _ = self.document_state.settle_sheet_at(); }
}'
CALL='fn f(app: &mut Signex) { let _ = app.document_state.settle_sheet_at(); }'
# No entry function (`cksum` of an empty list); the entry cases below set one.
ENTRIES='# none'
ENTRIES_MAX=0
ENTRIES_CKSUM=3515105045

# run_case <name> <expected: fail|pass> <core mod.rs> <allowlist> <sheet_on.rs> [<file under app> <body>]
# The trees allow one wrapper, the one LIST_OK names (its `cksum` below).
run_case() {
  local name="$1" expect="$2" tree="$TMP/$1" status=0
  mkdir -p "$tree/$APP/state/sheet_change" "$tree/$APP/handlers/editing_commands" "$tree/scripts"
  printf '%s\n' "$3" > "$tree/$APP/state/sheet_change/mod.rs"
  printf '%s\n' "$4" > "$tree/scripts/sheet-change-wrappers.txt"
  printf '%s\n' "$5" > "$tree/$APP/handlers/editing_commands/sheet_on.rs"
  printf '%s\n' "$ENTRIES" > "$tree/scripts/sheet-change-entries.txt"
  if [[ $# -ge 7 ]]; then
    mkdir -p "$tree/$APP/$(dirname "$6")"
    printf '%s\n' "$7" > "$tree/$APP/$6"
  fi
  SHEET_CHANGE_SEAM_MAX=1 SHEET_CHANGE_SEAM_CKSUM=2413533166 SHEET_CHANGE_SEAM_ROOT="$tree" \
    SHEET_CHANGE_SEAM_ENTRIES_MAX="$ENTRIES_MAX" SHEET_CHANGE_SEAM_ENTRIES_CKSUM="$ENTRIES_CKSUM" \
    bash "$GATE" >/dev/null 2>&1 || status=$?
  if [[ "$expect" == fail && $status -ne 1 ]] || [[ "$expect" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $expect, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

run_case listed_wrapper pass "$CORE_OK" "$LIST_OK" "$WRAPPER"
# Positive control: one extra caller outside the wrappers goes red.
run_case extra_caller fail "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/net_colors.rs "$CALL"
run_case other_fn_in_wrapper_file fail "$CORE_OK" "$LIST_OK" "$WRAPPER
$CALL"
run_case multi_line fail "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/net_colors.rs 'fn f(app: &mut Signex) {
    let _ = app
        .document_state
        .settle_sheet_at();
}'
run_case by_path fail "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/net_colors.rs 'fn f() { sheet_change::settle_sheet_at(); }'
# Calls inside macro token trees.
run_case in_vec_macro fail "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/dock/sheet_variables.rs 'impl Signex {
    fn f(&mut self, p: PathBuf) {
        let _e = vec![self.document_state.settle_sheet_at(&p, DocumentPatch::NONE, ChangeCause::Edit)];
    }
}'
run_case in_assert_macro fail "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/net_colors.rs 'fn f(s: &mut DocumentState) { assert!(s.settle_sheet_at().is_empty()); }'
run_case macro_in_wrapper pass "$CORE_OK" "$LIST_OK" 'impl Signex {
    fn after_sheet_change(&mut self) { let _ = vec![self.document_state.settle_sheet_at()]; }
}'
# A core function named as a value, or imported, counts as a use.
run_case path_as_value fail "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/net_colors.rs 'fn f(v: Vec<DocumentState>) { let _ = v.into_iter().map(DocumentState::settle_sheet_at); }'
run_case bare_value fail "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/net_colors.rs 'fn f() { let g = settle_sheet_at; }'
run_case import fail "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/net_colors.rs 'use crate::app::state::sheet_change::settle_sheet_at;'
run_case field_of_that_name pass "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/net_colors.rs 'fn f(s: &S) -> u8 { s.settle_sheet_at }'
# No trait and no trait impl in the core module.
run_case trait_in_core fail "$CORE_OK
pub(crate) trait Reach { fn reach(&mut self) { let _ = self.settle_sheet_at(); } }" "$LIST_OK" "$WRAPPER"
run_case trait_impl_in_core fail "$CORE_OK
impl Reach for DocumentState { fn reach(&mut self) {} }" "$LIST_OK" "$WRAPPER"
run_case generic_trait_impl_in_core fail "$CORE_OK
impl From<u8> for SheetEdit { fn from(_: u8) -> Self { todo!() } }" "$LIST_OK" "$WRAPPER"
run_case inherent_impl_in_core pass "$CORE_OK
impl DocumentState { fn helper(&self) {} }" "$LIST_OK" "$WRAPPER"
# No macro_rules!: its body can expand to a trait impl the rule above does not
# see (#2708). Calling a macro stays allowed.
run_case macro_rules_in_core fail "$CORE_OK"'
macro_rules! reach { ($t:ty) => { impl Reach for $t { fn reach(&mut self) { let _ = self.settle_sheet_at(); } } }; }
reach!(DocumentState);' "$LIST_OK" "$WRAPPER"
run_case macro_call_in_core pass "$CORE_OK
fn bytes() -> Vec<u8> { vec![1] }" "$LIST_OK" "$WRAPPER"
# Any pub(...) but pub(self) counts as visible.
run_case pub_in_path fail "$CORE_OK
pub(in crate::app) fn probe_hidden() {}" "$LIST_OK" "$WRAPPER" handlers/net_colors.rs 'fn f() { probe_hidden(); }'
run_case pub_super fail "$CORE_OK" "$LIST_OK" "$WRAPPER" state/other.rs 'fn f() { warning_notice(); }'
run_case pub_self pass "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/net_colors.rs 'fn f() { self_only(); private_step(); }'
# The name set is pinned: swapping the one wrapper for another fails, even
# with the count unchanged and the call inside the new wrapper.
run_case list_swaps_a_name fail "$CORE_OK" 'handlers/editing_commands/sheet_on.rs other_fn' 'impl Signex {
    fn other_fn(&mut self) { let _ = self.document_state.settle_sheet_at(); }
}'
# Shrink-only: a line beyond MAX_WRAPPERS fails, even with a caller behind it.
run_case list_grows fail "$CORE_OK" "$LIST_OK
handlers/net_colors.rs f" "$WRAPPER" handlers/net_colors.rs "$CALL"
run_case list_below_max fail "$CORE_OK" '# empty' 'fn g() {}'
run_case stale_line fail "$CORE_OK" 'mutation_gateway.rs finish_schematic_mutation' "$WRAPPER"
run_case same_suffix pass "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/net_colors.rs 'fn f(v: &mut View) { v.resettle_sheet_at(); }'
run_case tests_file pass "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/net_colors_tests.rs "$CALL"
run_case tests_dir pass "$CORE_OK" "$LIST_OK" "$WRAPPER" edit_tail_seam_tests/dirty.rs "$CALL"
run_case cfg_test_mod pass "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/net_colors.rs "fn g() {}
#[cfg(test)]
mod tests { $CALL }"
run_case core_calls_itself pass "$CORE_OK
fn inner(s: &mut DocumentState) { let _ = s.settle_sheet_at(); }" "$LIST_OK" "$WRAPPER"
run_case core_logs fail "$CORE_OK
fn log() { crate::diagnostics::log_info(\"x\"); }" "$LIST_OK" "$WRAPPER"
run_case core_uses_diagnostics fail "use crate::diagnostics;
$CORE_OK" "$LIST_OK" "$WRAPPER"
run_case core_reads_ui_state fail "$CORE_OK
fn f(app: &Signex) { let _ = &app.ui_state; }" "$LIST_OK" "$WRAPPER"
run_case core_reads_panel_ctx fail "$CORE_OK
fn f(s: &DocumentState) { let _ = &s.panel_ctx; }" "$LIST_OK" "$WRAPPER"
run_case core_reads_window_panel_ctx fail "$CORE_OK
fn f(s: &Signex) { let _ = s.window_panel_ctx(); }" "$LIST_OK" "$WRAPPER"
run_case core_reads_interaction fail "$CORE_OK
fn f(s: &Signex) { let _ = &s.interaction_state; }" "$LIST_OK" "$WRAPPER"
run_case core_logs_through_projector fail "$CORE_OK
fn f(n: &Notice) { crate::app::projector::log_notice(n); }" "$LIST_OK" "$WRAPPER"
run_case core_tracing fail "$CORE_OK
fn f() { tracing::warn!(\"x\"); }" "$LIST_OK" "$WRAPPER"
run_case core_comment_only pass "// ui_state, panel_ctx and crate::diagnostics are named in prose only.
$CORE_OK" "$LIST_OK" "$WRAPPER"

# The entry functions of the shared edit path (ADR-0006 command inventory,
# question 14). The three it asks for: a permitted core call passes, an
# unregistered caller fails, a direct shell call fails.
CORE_OP="$CORE_OK
impl DocumentState { pub(crate) fn begin_step(&mut self) -> bool { true } }"
RUN='fn run_entry(app: &mut Signex) { let _ = app.document_state.begin_step(); }'
ENTRIES='handlers/run.rs run_entry begin_step'
ENTRIES_MAX=1
ENTRIES_CKSUM=1692385316
run_case entry_permitted_core_call pass "$CORE_OP" "$LIST_OK" "$WRAPPER" handlers/run.rs "$RUN"
run_case entry_unregistered_caller fail "$CORE_OP" "$LIST_OK" "$WRAPPER" handlers/run.rs "$RUN
fn run_other(app: &mut Signex) { let _ = app.document_state.begin_step(); }"
run_case entry_direct_shell_call fail "$CORE_OP" "$LIST_OK" "$WRAPPER
fn update(app: &mut Signex) { app.document_state.begin_step(); }" handlers/run.rs "$RUN"
# The pair is narrow: a wrapper may not use the operation, nor the entry
# another core function.
run_case entry_op_in_wrapper fail "$CORE_OP" "$LIST_OK" 'impl Signex {
    fn after_sheet_change(&mut self) { let _ = self.document_state.settle_sheet_at(); let _ = self.document_state.begin_step(); }
}' handlers/run.rs "$RUN"
run_case entry_calls_other_core_fn fail "$CORE_OP" "$LIST_OK" "$WRAPPER" handlers/run.rs \
  'fn run_entry(app: &mut Signex) { let _ = app.document_state.begin_step(); let _ = app.document_state.settle_sheet_at(); }'
# A line that is out of date fails.
run_case entry_no_longer_calls fail "$CORE_OP" "$LIST_OK" "$WRAPPER" handlers/run.rs 'fn run_entry() {}'
run_case entry_op_gone fail "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/run.rs "$RUN"
run_case entry_gone fail "$CORE_OP" "$LIST_OK" "$WRAPPER"
# `-`: no operation yet. The function must exist and call no core half.
ENTRIES='handlers/run.rs run_entry -'
run_case entry_waits pass "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/run.rs 'fn run_entry() {}'
run_case entry_waits_but_calls fail "$CORE_OP" "$LIST_OK" "$WRAPPER" handlers/run.rs "$RUN"
run_case entry_waits_and_is_gone fail "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/run.rs 'fn renamed() {}'
# Closed: no added, swapped or silently removed name, and no line without its
# operation column.
ENTRIES='handlers/run.rs run_entry -
handlers/run.rs run_other -'
run_case entry_list_grows fail "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/run.rs 'fn run_entry() {}
fn run_other() {}'
ENTRIES='handlers/run.rs run_other -'
run_case entry_list_swaps_a_name fail "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/run.rs 'fn run_other() {}'
ENTRIES='# empty'
run_case entry_list_below_max fail "$CORE_OK" "$LIST_OK" "$WRAPPER"
ENTRIES='handlers/run.rs run_entry'
run_case entry_without_operation fail "$CORE_OK" "$LIST_OK" "$WRAPPER" handlers/run.rs 'fn run_entry() {}'
# One function may name several operations, and two may share one.
ENTRIES='handlers/other.rs run_other begin_step
handlers/run.rs run_entry begin_step,finish_step'
ENTRIES_MAX=2
ENTRIES_CKSUM=3422107930
CORE_OPS="$CORE_OP
impl DocumentState { pub(crate) fn finish_step(&mut self) {} }"
mkdir -p "$TMP/entries_share_an_op/$APP/handlers"
printf '%s\n' 'fn run_other(s: &mut DocumentState) { s.begin_step(); }' > "$TMP/entries_share_an_op/$APP/handlers/other.rs"
run_case entries_share_an_op pass "$CORE_OPS" "$LIST_OK" "$WRAPPER" handlers/run.rs \
  'fn run_entry(s: &mut DocumentState) { s.begin_step(); s.finish_step(); }'

# The registered handlers of the core (question 14): the command table of
# state/commands/ gives a function its call, not the folder and not the name.
ENTRIES='handlers/run.rs run_entry run_edit_commands'
ENTRIES_MAX=1
ENTRIES_CKSUM=1692385316
CORE_RUN="$CORE_OK
impl DocumentState { pub(crate) fn run_edit_commands(&mut self) {} }"
TABLE='pub(crate) const CORE_COMMANDS: &[(&str, CoreHandler)] =
    &[("bind_lane", DocumentState::plan_bind)];'
HANDLER='impl DocumentState { fn plan_bind(&mut self) { self.run_edit_commands(); } }'
# handler_case <name> <expected> <state/commands/lanes.rs> [<file under app> <body>]
handler_case() {
  local at="$TMP/$1/$APP"
  mkdir -p "$at/state/commands" "$at/handlers"
  printf '%s\n' "$TABLE" > "$at/state/commands/mod.rs"
  printf '%s\n' "$3" > "$at/state/commands/lanes.rs"
  printf '%s\n' 'fn run_entry(s: &mut DocumentState) { s.run_edit_commands(); }' > "$at/handlers/run.rs"
  run_case "$1" "$2" "$CORE_RUN" "$LIST_OK" "$WRAPPER" "${@:4}"
}
handler_case handler_permitted_core_call pass "$HANDLER"
handler_case handler_that_only_plans pass 'impl DocumentState { fn plan_bind(&self) {} }'
handler_case handler_unregistered_caller fail "$HANDLER
impl DocumentState { fn plan_other(&mut self) { self.run_edit_commands(); } }"
handler_case handler_direct_shell_call fail "$HANDLER" handlers/net_colors.rs \
  'fn f(app: &mut Signex) { app.document_state.run_edit_commands(); }'
handler_case handler_name_in_the_shell fail "$HANDLER" handlers/net_colors.rs \
  'fn plan_bind(app: &mut Signex) { app.document_state.run_edit_commands(); }'
handler_case handler_calls_other_core_fn fail \
  'impl DocumentState { fn plan_bind(&mut self) { let _ = self.settle_sheet_at(); } }'
# Each handler is one function there, and every entry names one that can be read.
handler_case handler_name_in_another_file fail "$HANDLER" state/commands/other.rs \
  'fn plan_bind(s: &mut DocumentState) { s.run_edit_commands(); }'
TABLE='pub(crate) const CORE_COMMANDS: &[(&str, CoreHandler)] =
    &[("bind_lane", DocumentState::plan_bind), ("tie_lane", DocumentState::plan_bind)];'
handler_case handler_under_two_ids pass "$HANDLER"
TABLE='pub(crate) const CORE_COMMANDS: &[(&str, CoreHandler)] =
    &[("bind_lane", wrap(DocumentState::plan_bind))];'
handler_case handler_wrapped_in_the_table fail \
  'impl DocumentState { fn plan_bind(&self) {} }'

# A tree without the core module is an error, never a pass.
mkdir -p "$TMP/no_core/$APP" "$TMP/no_core/scripts"
printf '%s\n' "$LIST_OK" > "$TMP/no_core/scripts/sheet-change-wrappers.txt"
printf '%s\n' "$ENTRIES" > "$TMP/no_core/scripts/sheet-change-entries.txt"
status=0
SHEET_CHANGE_SEAM_ROOT="$TMP/no_core" bash "$GATE" >/dev/null 2>&1 || status=$?
if [[ $status -ne 2 ]]; then
  echo "FAIL  no_core — expected exit 2, gate exit $status"
  failures=$((failures + 1))
else
  echo "ok    no_core"
fi

if [[ $failures -ne 0 ]]; then
  echo "check_sheet_change_seam controls: $failures case(s) failed"
  exit 1
fi
echo "check_sheet_change_seam controls: OK"
