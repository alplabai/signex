#!/usr/bin/env bash
#
# Controls for scripts/check_wrapper_call_sites.sh (ADR-0006 "Consequences",
# #2704): a new call of a counted wrapper or of one of its forms fails, a
# removed one fails until the baseline is lowered, comments, test code, calls
# inside the wrapper set are left alone, the 5b/5c load wrappers are bounded
# by their own baseline and kept out of the slice 6 total, nothing raises a
# baseline, and a broken baseline or tree fails.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_wrapper_call_sites.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0
SRC="crates/signex-app/src/app"
WRAPPERS="apply_engine_commands_reporting apply_engine_command_recording finish_schematic_mutation apply_engine_step mark_active_document_dirty execute_on_sheet step_sheet_on after_sheet_change refuse_if_read_only_at apply_loaded_schematic attach_parked_schematic_tab sync_visible_document_from_active_tab clear_schematic_ui_state"
IO_WRAPPERS="open_schematic_tab restore_loaded install_reloaded_schematic"

# baseline [<wrapper>=<count>..]: every wrapper at 0 but those named.
baseline() {
  local w n
  for w in $WRAPPERS; do
    n=0
    for kv in "$@"; do [[ "${kv%%=*}" == "$w" ]] && n="${kv#*=}"; done
    printf '# what: a. evidence: b. principle: c.\n%s %s\n' "$w" "$n"
  done
}
# io_baseline [<wrapper>=<count>..]: the same for the 5b/5c file.
io_baseline() {
  local w n
  for w in $IO_WRAPPERS; do
    n=0
    for kv in "$@"; do [[ "${kv%%=*}" == "$w" ]] && n="${kv#*=}"; done
    printf '# what: a. evidence: b. principle: c.\n%s %s\n' "$w" "$n"
  done
}
IO_ZERO="$(io_baseline)"
# The fixture's one counted call: `apply_engine_command` toward
# `apply_engine_command_recording`.
ONE='fn one(app: &mut Signex) { app.apply_engine_command(c(), true, true); }'

# run_case <name> <expected exit> <baseline text> <file under app/> <body> [<output regex>]
run_case() {
  local name="$1" expect="$2" tree="$TMP/$1" status=0 out
  mkdir -p "$tree/scripts" "$tree/$SRC/$(dirname "$4")"
  printf '%s\n' "$ONE" > "$tree/$SRC/one.rs"
  printf '%s\n' "$3" > "$tree/scripts/wrapper-call-sites-baseline.txt"
  printf '%s\n' "${IO_TEXT:-$IO_ZERO}" > "$tree/scripts/wrapper-call-sites-io-baseline.txt"
  printf '%s\n' "$5" >> "$tree/$SRC/$4"
  out="$(WRAPPER_CALL_SITES_ROOT="$tree" bash "$GATE" 2>&1)" || status=$?
  if [[ $status -ne $expect ]]; then
    echo "FAIL  $name — expected exit $expect, gate exit $status"
    sed 's/^/        /' <<<"$out"
    failures=$((failures + 1))
  elif [[ -n "${6:-}" ]] && ! grep -Eq "$6" <<<"$out"; then
    echo "FAIL  $name — exit $status, but the output does not match /$6/"
    sed 's/^/        /' <<<"$out"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}
in_fn() { printf 'fn g(app: &mut Signex) {\n    %s\n}' "$1"; }
BASE="$(baseline apply_engine_command_recording=1)"

# The fixture's one call, at its baseline, passes.
run_case at_baseline 0 "$BASE" two.rs 'fn g() {}'
# What the count leaves alone.
run_case comment_only 0 "$BASE" two.rs "// app.apply_engine_command(c, true, true) in prose.
/* app.after_sheet_change(p, x); */
$(in_fn 'let _ = 1;')"
run_case cfg_test_item 0 "$BASE" two.rs "fn h() {}
#[cfg(test)]
mod tests { $(in_fn 'app.apply_engine_command(c(), true, true);') }"
run_case cfg_test_fn 0 "$BASE" two.rs "#[cfg(test)]
$(in_fn 'app.after_sheet_change(p, x);')"
run_case tests_file 0 "$BASE" two_tests.rs "$(in_fn 'app.apply_engine_commands(v, true, true);')"
run_case tests_rs 0 "$BASE" deep/tests.rs "$(in_fn 'app.mark_active_document_dirty();')"
run_case tests_dir 0 "$BASE" tests/run.rs "$(in_fn 'app.execute_on_sheet(p, c);')"
run_case cfg_test_mod_file 0 "$BASE" two.rs "#[cfg(test)]
mod driver;
fn h() {}"
# (the declared module's file holds a call; it is test code)
tree_mod="$TMP/cfg_test_mod_file"
mkdir -p "$tree_mod/$SRC/two"
printf '%s\n' "$(in_fn 'app.apply_loaded_schematic(None, true, true, true);')" > "$tree_mod/$SRC/two/driver.rs"
if WRAPPER_CALL_SITES_ROOT="$tree_mod" bash "$GATE" >/dev/null 2>&1; then
  echo "ok    cfg_test_mod_file_with_call"
else
  echo "FAIL  cfg_test_mod_file_with_call — a call in a #[cfg(test)] mod file was counted"
  failures=$((failures + 1))
fi
run_case inside_set 0 "$BASE" gateway.rs "impl Signex {
    fn apply_engine_command(&mut self, c: C) -> bool { self.apply_engine_command_checked(c, true, true) }
    fn restore_loaded(&mut self) { self.apply_loaded_schematic(None, true, false, true); self.mark_active_document_dirty(); }
}"
run_case inside_set_noticing_forms 0 "$BASE" gateway.rs "impl Signex {
    fn apply_engine_commands_noticing(&mut self, v: V) { apply_engine_commands_reporting(self, v, true, true) }
    fn apply_engine_command_noticing(&mut self, c: C) { self.apply_engine_command_recording(c, true, true); }
}"
# The 5b/5c load wrappers: bounded by their own baseline, apart from the
# slice 6 total (one counted call there, three here).
IO_CALLS='app.open_schematic_tab(p, t, s); app.open_schematic_tab_behind(p, t, s); app.restore_loaded(l); app.install_reloaded_schematic(i, p, s, c, b);'
IO_TEXT="$(io_baseline open_schematic_tab=2 restore_loaded=1 install_reloaded_schematic=1)" \
  run_case io_wrappers_apart 0 "$BASE" two.rs "$(in_fn "$IO_CALLS")" "not in that total: 4, match"
IO_TEXT="$(io_baseline restore_loaded=1)" \
  run_case io_not_in_total 0 "$BASE" two.rs "$(in_fn 'app.restore_loaded(l);')" "OK — 1 call sites, counts match"
run_case io_new_call 1 "$BASE" two.rs "$(in_fn 'app.open_schematic_tab(p, t, s);')" "open_schematic_tab has 1 call sites, above its baseline 0"
run_case io_new_behind_call 1 "$BASE" two.rs "$(in_fn 'app.open_schematic_tab_behind(p, t, s);')" "open_schematic_tab has 1 call sites, above its baseline 0"
IO_TEXT="$(io_baseline restore_loaded=1)" \
  run_case io_below_baseline 1 "$BASE" two.rs 'fn g() {}' "restore_loaded has 0 call sites, below its baseline 1"
run_case io_calls_inside_set 0 "$BASE" gateway.rs 'impl Signex { fn restore_loaded(&mut self) { self.open_schematic_tab(p, t, s); self.open_schematic_tab_behind(p, t, s); } }'
run_case other_names 0 "$BASE" two.rs "$(in_fn 'app.apply_engine_command_x(c); my_after_sheet_change(p); let f = Signex::after_sheet_change;')"
# A new call fails, counted toward the wrapper its form ends in.
run_case new_method_call 1 "$BASE" two.rs "$(in_fn 'app.after_sheet_change(p, x);')" "after_sheet_change has 1 call sites, above its baseline 0"
run_case new_form_call 1 "$BASE" two.rs "$(in_fn 'app.apply_engine_command_reporting(c, true, true);')" "apply_engine_command_recording has 2 call sites, above its baseline 1"
run_case new_noticing_form 1 "$BASE" two.rs "$(in_fn 'app.apply_engine_command_noticing(c, true, true);')" "apply_engine_command_recording has 2 call sites, above its baseline 1"
run_case new_batch_noticing_form 1 "$BASE" two.rs "$(in_fn 'app.apply_engine_commands_noticing(v, true, true);')" "apply_engine_commands_reporting has 1 call sites, above its baseline 0"
run_case new_behind_form 1 "$BASE" two.rs "$(in_fn 'app.attach_parked_schematic_tab_behind(p, t);')" "attach_parked_schematic_tab has 1 call sites, above its baseline 0"
run_case new_path_call 1 "$BASE" two.rs "$(in_fn 'Signex::refuse_if_active_read_only(app);')" "refuse_if_read_only_at has 1 call sites, above its baseline 0"
run_case new_free_call 1 "$BASE" two.rs "$(in_fn 'clear_schematic_ui_state(app);')" "clear_schematic_ui_state has 1 call sites, above its baseline 0"
run_case new_split_call 1 "$BASE" two.rs "$(in_fn 'app
        .apply_engine_undo(true);')" "apply_engine_step has 1 call sites, above its baseline 0"
run_case new_nested_call 1 "$BASE" two.rs "$(in_fn 'app.finish_schematic_mutation(app.apply_engine_commands(v, true, true), None, true, true);')" "finish_schematic_mutation has 1 call sites, above"
# The callee is the name node of the syntax tree, so the shape of the call's
# text changes no count. The first two are the review's pair: each runs alone
# against a zero baseline and must report exactly one call.
ONE_DIRTY="mark_active_document_dirty has 1 call sites, above its baseline 0"
run_case callee_plain 1 "$BASE" two.rs "$(in_fn 'app.mark_active_document_dirty();')" "$ONE_DIRTY"
run_case callee_comment_before_args 1 "$BASE" two.rs "$(in_fn 'app.mark_active_document_dirty /* keep draft */ ();')" "$ONE_DIRTY"
run_case callee_both_lines 1 "$BASE" two.rs "$(in_fn 'app.mark_active_document_dirty();
    app.mark_active_document_dirty /* keep draft */ ();')" "mark_active_document_dirty has 2 call sites, above its baseline 0"
run_case callee_line_comment_break 1 "$BASE" two.rs "$(in_fn 'app
        .mark_active_document_dirty // keep draft
        ();')" "$ONE_DIRTY"
run_case callee_break_before_args 1 "$BASE" two.rs "$(in_fn 'mark_active_document_dirty
        (app);')" "$ONE_DIRTY"
run_case callee_turbofish_method 1 "$BASE" two.rs "$(in_fn 'app.mark_active_document_dirty::<T>();')" "$ONE_DIRTY"
run_case callee_turbofish_path 1 "$BASE" two.rs "$(in_fn 'Signex::mark_active_document_dirty::<T>(app);')" "$ONE_DIRTY"
run_case callee_turbofish_generic_type 1 "$BASE" two.rs "$(in_fn 'Signex::<T>::mark_active_document_dirty(app);')" "$ONE_DIRTY"
run_case callee_turbofish_plain 1 "$BASE" two.rs "$(in_fn 'mark_active_document_dirty::<T>(app);')" "$ONE_DIRTY"
# A counted name inside the call's arguments is another call, or none: the
# raw string, the string and the comment below are no calls, and the callee of
# each call is credited to its own wrapper.
run_case callee_raw_string_argument 0 "$(baseline apply_engine_command_recording=1 finish_schematic_mutation=1)" two.rs "$(in_fn 'app.finish_schematic_mutation(r#"after_sheet_change("#, "execute_on_sheet(", /* step_sheet_on( */ None);')"
run_case callee_chained 0 "$(baseline apply_engine_command_recording=2 after_sheet_change=1)" two.rs "$(in_fn 'app.apply_engine_command(c, true, true).after_sheet_change(p, x);')"
run_case callee_field_value 0 "$BASE" two.rs "$(in_fn 'let f = app.after_sheet_change; let g = Signex::<T>::after_sheet_change;')"
# The module of `#[cfg(test)] mod name;` is read from the name node: a comment
# between `mod` and the name, a visibility and a raw name change nothing.
mod_case() {
  local name="$1" decl="$2" file="$3" tree="$TMP/$1"
  run_case "$name" 0 "$BASE" two.rs "$decl
fn h() {}"
  mkdir -p "$tree/$SRC/two"
  printf '%s\n' "$(in_fn 'app.apply_loaded_schematic(None, true, true, true);')" > "$tree/$SRC/two/$file"
  if WRAPPER_CALL_SITES_ROOT="$tree" bash "$GATE" >/dev/null 2>&1; then
    echo "ok    ${name}_with_call"
  else
    echo "FAIL  ${name}_with_call — a call in the file of $decl was counted"
    failures=$((failures + 1))
  fi
}
mod_case cfg_test_mod_comment '#[cfg(test)]
mod /* the driver */ driver;' driver.rs
mod_case cfg_test_mod_visibility '#[cfg(test)]
pub(crate) mod driver;' driver.rs
mod_case cfg_test_mod_raw_name '#[cfg(test)]
mod r#async;' async.rs
# A removed call fails until the baseline is lowered.
run_case below_baseline 1 "$(baseline apply_engine_command_recording=2)" two.rs 'fn g() {}' "apply_engine_command_recording has 1 call sites, below its baseline 2"
# The baseline file.
run_case no_line 1 "# what: a. evidence: b. principle: c.
apply_engine_command_recording 1" two.rs 'fn g() {}' "has no line for apply_engine_commands_reporting"
run_case no_why 1 "apply_engine_command_recording 1
$(baseline | tail -n +1)" two.rs 'fn g() {}' "needs a comment block"
run_case unknown_wrapper 1 "$BASE
# what: a. evidence: b. principle: c.
open_schematic_tab 5" two.rs 'fn g() {}' "no counted wrapper"
run_case bad_count 1 "$(baseline apply_engine_command_recording=many)" two.rs 'fn g() {}' "is not"

# Shrink-only against a base commit (--no-growth): the base commit holds
# <base baseline>, the work tree <baseline>; the tree has <n> counted calls, so
# only the comparison can fail.
# growth_case <name> <expected exit> <base baseline or -> <baseline> <n> [<ref>] [<output regex>]
growth_case() {
  local name="$1" expect="$2" tree="$TMP/$1" status=0 out i
  mkdir -p "$tree/scripts" "$tree/$SRC"
  : > "$tree/$SRC/one.rs"
  for ((i = 0; i < $5; i++)); do printf 'fn one%s(app: &mut Signex) { app.apply_engine_command(c(), true, true); }\n' "$i" >> "$tree/$SRC/one.rs"; done
  for ((i = 0; i < ${IO_N:-0}; i++)); do printf 'fn io%s(app: &mut Signex) { app.restore_loaded(l); }\n' "$i" >> "$tree/$SRC/one.rs"; done
  git -C "$tree" init -q
  if [[ "$3" != - ]]; then
    printf '%s\n' "$3" > "$tree/scripts/wrapper-call-sites-baseline.txt"
    printf '%s\n' "${IO_BASE:-$IO_ZERO}" > "$tree/scripts/wrapper-call-sites-io-baseline.txt"
  fi
  git -C "$tree" add -A
  git -C "$tree" -c user.name=t -c user.email=t@example.invalid commit -q -m base
  printf '%s\n' "$4" > "$tree/scripts/wrapper-call-sites-baseline.txt"
  printf '%s\n' "${IO_NOW:-$IO_ZERO}" > "$tree/scripts/wrapper-call-sites-io-baseline.txt"
  out="$(WRAPPER_CALL_SITES_ROOT="$tree" bash "$GATE" --no-growth "${6:-HEAD}" 2>&1)" || status=$?
  if [[ $status -ne $expect ]]; then
    echo "FAIL  $name — expected exit $expect, gate exit $status"
    sed 's/^/        /' <<<"$out"
    failures=$((failures + 1))
  elif [[ -n "${7:-}" ]] && ! grep -Eq "$7" <<<"$out"; then
    echo "FAIL  $name — exit $status, but the output does not match /$7/"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}
R1="$(baseline apply_engine_command_recording=1)"
R2="$(baseline apply_engine_command_recording=2)"
growth_case growth_raised 1 "$R1" "$R2" 2 HEAD "apply_engine_command_recording baseline grew from 1 in HEAD to 2"
# Nothing raises a baseline: an approval line is no baseline line at all.
growth_case growth_no_raise_line 1 "$R1" "$R2
# what: a. evidence: b. principle: c.
approved raise apply_engine_command_recording:2 https://github.com/alplabai/signex/issues/1" 2 HEAD "is not .<wrapper> <count>."
# The 5b/5c baseline only shrinks too.
IO_BASE="$(io_baseline restore_loaded=1)" IO_NOW="$(io_baseline restore_loaded=2)" IO_N=2 \
  growth_case growth_io_raised 1 "$R1" "$R1" 1 HEAD "restore_loaded baseline grew from 1 in HEAD to 2"
IO_BASE="$(io_baseline restore_loaded=2)" IO_NOW="$(io_baseline restore_loaded=1)" IO_N=1 \
  growth_case growth_io_lowered 0 "$R1" "$R1" 1
growth_case growth_lowered 0 "$R2" "$R1" 1
growth_case growth_unchanged 0 "$R1" "$R1" 1
growth_case growth_bad_ref 1 "$R1" "$R1" 1 no-such-ref "is no commit here"
growth_case growth_base_without_guard 0 - "$R1" 1 HEAD "nothing to compare"
# A base that has the guard and the main baseline but no 5b/5c file fails.
growth_base_no_io() {
  local tree="$TMP/growth_base_no_io" status=0 out
  mkdir -p "$tree/scripts" "$tree/$SRC"
  printf 'fn one(app: &mut Signex) { app.apply_engine_command(c(), true, true); }\n' > "$tree/$SRC/one.rs"
  : > "$tree/scripts/check_wrapper_call_sites.sh"
  printf '%s\n' "$R1" > "$tree/scripts/wrapper-call-sites-baseline.txt"
  git -C "$tree" init -q
  git -C "$tree" add -A
  git -C "$tree" -c user.name=t -c user.email=t@example.invalid commit -q -m base
  printf '%s\n' "$IO_ZERO" > "$tree/scripts/wrapper-call-sites-io-baseline.txt"
  out="$(WRAPPER_CALL_SITES_ROOT="$tree" bash "$GATE" --no-growth HEAD 2>&1)" || status=$?
  if [[ $status -eq 1 ]] && grep -q "has the guard but no scripts/wrapper-call-sites-io-baseline.txt" <<<"$out"; then
    echo "ok    growth_base_no_io"
  else
    echo "FAIL  growth_base_no_io — expected exit 1 with the missing-file message, gate exit $status"
    sed 's/^/        /' <<<"$out"
    failures=$((failures + 1))
  fi
}
growth_base_no_io

# A broken tree is an error, never a pass.
for missing in baseline io_baseline crates; do
  tree="$TMP/no_$missing" status=0
  mkdir -p "$tree/scripts" "$tree/$SRC"
  baseline > "$tree/scripts/wrapper-call-sites-baseline.txt"
  printf '%s\n' "$IO_ZERO" > "$tree/scripts/wrapper-call-sites-io-baseline.txt"
  case "$missing" in
    baseline) rm "$tree/scripts/wrapper-call-sites-baseline.txt" ;;
    io_baseline) rm "$tree/scripts/wrapper-call-sites-io-baseline.txt" ;;
    *) rm -r "$tree/crates" ;;
  esac
  WRAPPER_CALL_SITES_ROOT="$tree" bash "$GATE" >/dev/null 2>&1 || status=$?
  if [[ $status -ne 2 ]]; then
    echo "FAIL  no_$missing — expected exit 2, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    no_$missing"
  fi
done

if [[ $failures -ne 0 ]]; then
  echo "check_wrapper_call_sites controls: $failures case(s) failed"
  exit 1
fi
echo "check_wrapper_call_sites controls: OK"
