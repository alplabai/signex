#!/usr/bin/env bash
#
# Controls for scripts/check_port_field_writes.sh: each shape the gate must
# catch fails it, and each shape it must leave alone passes.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_port_field_writes.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0

# run_case <name> <expected: fail|pass> <file under crates> <body> <baseline>
run_case() {
  local name="$1" expect="$2" file="$3" body="$4" baseline="$5" tree status
  tree="$TMP/$name"
  mkdir -p "$tree/crates/$(dirname "$file")" "$tree/scripts"
  printf '%s\n' "$body" > "$tree/crates/$file"
  printf '%s\n' "$baseline" > "$tree/scripts/port-field-writes-baseline.txt"
  status=0
  PORT_FIELD_WRITES_ROOT="$tree" bash "$GATE" >/dev/null 2>&1 || status=$?
  if [[ "$expect" == fail && $status -ne 1 ]] || [[ "$expect" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $expect, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

APP=signex-app/src/app
run_case field_write fail "$APP/x_tests.rs" 'fn t(app: &mut Signex) { app.ui_state.io.clock = Clock::Fixed(noon); }' 0
run_case field_borrow fail "$APP/x_tests.rs" 'fn t(app: &mut Signex) { let bin = &mut app.ui_state.io.bin; }' 0
run_case production_write fail "$APP/ui.rs" 'fn f(&mut self) { self.ui_state.io.opener = Opener::Refuse; }' 0
run_case at_baseline pass "$APP/x_tests.rs" 'fn t(app: &mut Signex) { app.ui_state.io.clock = Clock::Fixed(noon); }' 1
run_case below_baseline fail "$APP/x_tests.rs" 'fn t() {}' 1
run_case read_only pass "$APP/ui.rs" 'fn f(&self) -> bool { self.ui_state.io.opener == Opener::Refuse }' 0
run_case other_field pass "$APP/ui.rs" 'fn f(&mut self) { self.job.ios = Vec::new(); }' 0
run_case configurator pass signex-app/src/headless.rs 'fn f(&mut self) { self.ui_state.io.opener = Opener::Refuse; }' 0
run_case negative_control pass signex-app/tests/headless_entry.rs 'fn t(app: &mut Signex) { app.ui_state.io.opener = Opener::Native; }' 0

# A tree without the sources is an error, never a pass.
mkdir -p "$TMP/no_src/scripts"
echo 0 > "$TMP/no_src/scripts/port-field-writes-baseline.txt"
status=0
PORT_FIELD_WRITES_ROOT="$TMP/no_src" bash "$GATE" >/dev/null 2>&1 || status=$?
if [[ $status -ne 2 ]]; then
  echo "FAIL  no_src — expected exit 2, gate exit $status"
  failures=$((failures + 1))
else
  echo "ok    no_src"
fi

if [[ $failures -ne 0 ]]; then
  echo "check_port_field_writes controls: $failures case(s) failed"
  exit 1
fi
echo "check_port_field_writes controls: OK"
