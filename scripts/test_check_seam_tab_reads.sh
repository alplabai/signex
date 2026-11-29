#!/usr/bin/env bash
#
# Controls for scripts/check_seam_tab_reads.sh (#2326 D11): a new use of
# `tabs` / `active_tab` in a seam module fails, a removed one fails until the
# baseline is lowered, test code and other modules are left alone, and a
# broken baseline or tree fails.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_seam_tab_reads.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0
STATE="crates/signex-app/src/app/state"

# baseline <sheet_change> <document_load>
baseline() {
  printf '%s\n' "# what: a. evidence: b. principle: c.
sheet_change $1
# what: a. evidence: b. principle: c.
document_load $2"
}
ONE='impl DocumentState {
    fn f(&self) -> usize { self.tabs.len() }
}'

# run_case <name> <expected exit> <baseline text> <file under app/state> <body> [<output regex>]
run_case() {
  local name="$1" expect="$2" tree="$TMP/$1" status=0 out
  mkdir -p "$tree/scripts" "$tree/$STATE/sheet_change" "$tree/$STATE/document_load" "$tree/$STATE/$(dirname "$4")"
  printf '%s\n' "$ONE" > "$tree/$STATE/document_load/mod.rs"
  printf '%s\n' "$3" > "$tree/scripts/seam-tab-reads-baseline.txt"
  printf '%s\n' "$5" >> "$tree/$STATE/$4"
  out="$(SEAM_TAB_READS_ROOT="$tree" bash "$GATE" 2>&1)" || status=$?
  if [[ $status -ne $expect ]]; then
    echo "FAIL  $name — expected exit $expect, gate exit $status"
    failures=$((failures + 1))
  elif [[ -n "${6:-}" ]] && ! grep -Eq "$6" <<<"$out"; then
    echo "FAIL  $name — exit $status, but the output does not match /$6/"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}
in_fn() { printf 'impl DocumentState {\n    fn g(&mut self) {\n        %s\n    }\n}' "$1"; }

# The fixture's one use, at its baseline, passes.
run_case at_baseline 0 "$(baseline 0 1)" sheet_change/mod.rs 'fn g() {}'
# Uses the count leaves alone.
run_case comment_only 0 "$(baseline 0 1)" sheet_change/run.rs "// self.tabs and self.active_tab in prose.
$(in_fn 'let _ = 1;')"
run_case cfg_test_mod 0 "$(baseline 0 1)" sheet_change/run.rs "fn h() {}
#[cfg(test)]
mod tests { $(in_fn 'let _ = self.tabs.len();') }"
run_case tests_file 0 "$(baseline 0 1)" sheet_change/run_tests.rs "$(in_fn 'let _ = self.tabs.len();')"
run_case tests_rs 0 "$(baseline 0 1)" document_load/tests.rs "$(in_fn 'let _ = self.active_tab;')"
run_case other_module 0 "$(baseline 0 1)" dirty.rs "$(in_fn 'let _ = (self.tabs.len(), self.active_tab);')"
run_case other_names 0 "$(baseline 0 1)" sheet_change/run.rs "$(in_fn 'let _ = (self.tab_count, self.active_tabs, tabs.len());')"
# A new use in either seam fails.
run_case new_read 1 "$(baseline 0 1)" sheet_change/run.rs "$(in_fn 'let _ = self.tabs.len();')" "sheet_change uses tabs / active_tab 1 times, above its baseline 0"
run_case new_active_tab 1 "$(baseline 0 1)" document_load/open.rs "$(in_fn 'let i = self.active_tab;')" "document_load uses tabs / active_tab 2 times, above"
run_case new_write 1 "$(baseline 0 1)" sheet_change/run.rs "$(in_fn 'self.active_tab = 0;')" "above its baseline 0"
run_case split_read 1 "$(baseline 0 1)" sheet_change/run.rs "$(in_fn 'let _ = self
            .tabs
            .len();')" "above its baseline 0"
run_case through_document_state 1 "$(baseline 0 1)" sheet_change/run.rs "$(in_fn 'let _ = app.document_state.tabs.len();')" "above its baseline 0"
run_case destructure 1 "$(baseline 0 1)" sheet_change/run.rs "$(in_fn 'let Self { tabs, .. } = self;')" "above its baseline 0"
run_case destructure_renamed 1 "$(baseline 0 1)" sheet_change/run.rs "$(in_fn 'let Self { active_tab: i, .. } = self;')" "above its baseline 0"
# A call of a tab reader, one level deep (review #9): `f` of the fixture reads
# `self.tabs`, wherever its `impl DocumentState` lives.
run_case reader_call 1 "$(baseline 0 1)" sheet_change/run.rs "$(in_fn 'let _ = self.f();')" "sheet_change uses tabs / active_tab 1 times, above its baseline 0"
run_case reader_call_path 1 "$(baseline 0 1)" sheet_change/run.rs "$(in_fn 'let _ = DocumentState::f(self);')" "sheet_change uses tabs / active_tab 1 times, above its baseline 0"
run_case non_reader_call 0 "$(baseline 0 1)" sheet_change/run.rs "$(in_fn 'let _ = self.peek(); let _ = self.document_saves.f2();')"
run_case reader_in_tests 0 "$(baseline 0 1)" sheet_change/run.rs "$(in_fn 'let _ = self.helper();')
#[cfg(test)]
mod tests {
    impl DocumentState { fn helper(&self) -> usize { self.tabs.len() } }
}"
# A removed use fails until the baseline is lowered.
run_case below_baseline 1 "$(baseline 0 2)" sheet_change/mod.rs 'fn g() {}' "document_load uses tabs / active_tab 1 times, below its baseline 2"
# The baseline file.
run_case no_line 1 "# what: a. evidence: b. principle: c.
sheet_change 0" sheet_change/mod.rs 'fn g() {}' "has no line for document_load"
run_case no_why 1 "sheet_change 0
# what: a. evidence: b. principle: c.
document_load 1" sheet_change/mod.rs 'fn g() {}' "needs a comment block"
run_case why_incomplete 1 "# what: a. evidence: b.
sheet_change 0
# what: a. evidence: b. principle: c.
document_load 1" sheet_change/mod.rs 'fn g() {}' "needs a comment block"
run_case unknown_module 1 "$(baseline 0 1)
# what: a. evidence: b. principle: c.
projector 0" sheet_change/mod.rs 'fn g() {}' "no seam module"
run_case bad_count 1 "# what: a. evidence: b. principle: c.
sheet_change many
# what: a. evidence: b. principle: c.
document_load 1" sheet_change/mod.rs 'fn g() {}' "is not"

# Shrink-only against a base commit (--no-growth): the base commit holds
# <base baseline>, the work tree <baseline>; the tree has one use in
# document_load and <uses> in sheet_change, so only the comparison can fail.
# growth_case <name> <expected exit> <base baseline or -> <baseline> <sheet_change uses> [<ref>] [<output regex>]
growth_case() {
  local name="$1" expect="$2" tree="$TMP/$1" status=0 out i
  mkdir -p "$tree/scripts" "$tree/$STATE/sheet_change" "$tree/$STATE/document_load"
  printf '%s\n' "$ONE" > "$tree/$STATE/document_load/mod.rs"
  for ((i = 0; i < $5; i++)); do printf '%s\n' "$ONE" >>"$tree/$STATE/sheet_change/mod.rs"; done
  touch "$tree/$STATE/sheet_change/mod.rs"
  git -C "$tree" init -q
  if [[ "$3" != - ]]; then printf '%s\n' "$3" > "$tree/scripts/seam-tab-reads-baseline.txt"; fi
  git -C "$tree" add -A
  git -C "$tree" -c user.name=t -c user.email=t@example.invalid commit -q -m base
  printf '%s\n' "$4" > "$tree/scripts/seam-tab-reads-baseline.txt"
  out="$(SEAM_TAB_READS_ROOT="$tree" bash "$GATE" --no-growth "${6:-HEAD}" 2>&1)" || status=$?
  if [[ $status -ne $expect ]]; then
    echo "FAIL  $name — expected exit $expect, gate exit $status"
    failures=$((failures + 1))
  elif [[ -n "${7:-}" ]] && ! grep -Eq "$7" <<<"$out"; then
    echo "FAIL  $name — exit $status, but the output does not match /$7/"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}
URL="https://github.com/alplabai/signex/issues/2326#issuecomment-1"
approve() { printf '%s\n%s\n' "# what: a. evidence: b. principle: c." "approved raise $1 $URL"; }
growth_case growth_raised 1 "$(baseline 0 1)" "$(baseline 1 1)" 1 HEAD "sheet_change baseline grew from 0 in HEAD to 1"
growth_case growth_raised_approved 0 "$(baseline 0 1)" "$(baseline 1 1)
$(approve sheet_change:1)" 1
growth_case growth_raised_other_count 1 "$(baseline 0 1)" "$(baseline 2 1)
$(approve sheet_change:1)" 2 HEAD "sheet_change baseline grew from 0 in HEAD to 2"
growth_case growth_approved_stale 1 "$(baseline 1 1)" "$(baseline 1 1)
$(approve sheet_change:1)" 1 HEAD "approved raise sheet_change:1 .*names no raise against HEAD"
growth_case growth_approved_from_ref 1 "$(baseline 1 1)
$(approve sheet_change:2)" "$(baseline 2 1)
$(approve sheet_change:2)" 2 HEAD "sheet_change baseline grew from 1 in HEAD to 2"
growth_case growth_approved_bad_url 1 "$(baseline 0 1)" "$(baseline 1 1)
# what: a. evidence: b. principle: c.
approved raise sheet_change:1 https://example.com/1" 1 HEAD "needs an issue or comment URL"
growth_case growth_lowered 0 "$(baseline 2 1)" "$(baseline 1 1)" 1
growth_case growth_unchanged 0 "$(baseline 1 1)" "$(baseline 1 1)" 1
growth_case growth_bad_ref 1 "$(baseline 1 1)" "$(baseline 1 1)" 1 no-such-ref "is no commit here"
growth_case growth_base_without_guard 0 - "$(baseline 1 1)" 1 HEAD "nothing to compare"

# A broken tree is an error, never a pass.
for missing in baseline sheet_change document_load; do
  tree="$TMP/no_$missing" status=0
  mkdir -p "$tree/scripts" "$tree/$STATE/sheet_change" "$tree/$STATE/document_load"
  baseline 0 0 > "$tree/scripts/seam-tab-reads-baseline.txt"
  if [[ "$missing" == baseline ]]; then rm "$tree/scripts/seam-tab-reads-baseline.txt"; else rmdir "$tree/$STATE/$missing"; fi
  SEAM_TAB_READS_ROOT="$tree" bash "$GATE" >/dev/null 2>&1 || status=$?
  if [[ $status -ne 2 ]]; then
    echo "FAIL  no_$missing — expected exit 2, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    no_$missing"
  fi
done

if [[ $failures -ne 0 ]]; then
  echo "check_seam_tab_reads controls: $failures case(s) failed"
  exit 1
fi
echo "check_seam_tab_reads controls: OK"
