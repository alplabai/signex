#!/usr/bin/env bash
#
# Controls for scripts/check_ambient_origin.sh: each shape the gate must
# catch fails it, and each shape it must leave alone passes.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_ambient_origin.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0

# run_case <name> <expected: fail|pass> <file under crates> <body> <baseline>
#          [<second file under crates> <its body>]
run_case() {
  local name="$1" expect="$2" file="$3" body="$4" baseline="$5" tree status
  tree="$TMP/$name"
  mkdir -p "$tree/crates/$(dirname "$file")" "$tree/scripts"
  printf '%s\n' "$body" > "$tree/crates/$file"
  if [[ $# -ge 7 ]]; then
    mkdir -p "$tree/crates/$(dirname "$6")"
    printf '%s\n' "$7" > "$tree/crates/$6"
  fi
  printf '%s\n' "$baseline" > "$tree/scripts/ambient-origin-baseline.txt"
  status=0
  AMBIENT_ORIGIN_ROOT="$tree" bash "$GATE" >/dev/null 2>&1 || status=$?
  if [[ "$expect" == fail && $status -ne 1 ]] || [[ "$expect" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $expect, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

APP=signex-app/src/app
run_case origin_read fail "$APP/ui.rs" 'fn f(app: &Signex) -> bool { app.agent.origin.is_agent() }' 0
run_case origin_write fail "$APP/ui.rs" 'fn f(&mut self) { self.agent.origin = Origin::Person; }' 0
run_case serving_read fail "$APP/ui.rs" 'fn f(&self) -> bool { self.agent.serving }' 0
run_case other_crate fail signex-cli/src/run.rs 'fn f(app: &Signex) -> bool { app.agent.serving }' 0
run_case at_baseline pass "$APP/ui.rs" 'fn f(&self) -> bool { self.agent.serving }' 1
run_case below_baseline fail "$APP/ui.rs" 'fn f() {}' 1
run_case other_field pass "$APP/ui.rs" 'fn f(&self) -> bool { self.agent.journals_on }' 0
run_case test_mod pass "$APP/ui.rs" 'fn f() {}
#[cfg(test)]
// why
mod tests { fn t(app: &Signex) -> bool { app.agent.serving } }' 0
run_case test_fn pass "$APP/ui.rs" '#[cfg(test)]
fn t(app: &Signex) -> bool { app.agent.serving }' 0
run_case tests_file pass "$APP/save_tests.rs" 'fn t(app: &Signex) -> bool { app.agent.serving }' 0
run_case tests_dir pass "$APP/agent/tests/client.rs" 'fn t(app: &Signex) -> bool { app.agent.serving }' 0
run_case suffixed_tests_dir pass "$APP/dispatch/window_action_tests/undo.rs" 'fn t(app: &Signex) -> bool { app.agent.serving }' 0
run_case tests_named_prod_dir fail "$APP/dispatch/contests/x.rs" 'fn f(app: &Signex) -> bool { app.agent.serving }' 0
# A file an outline `#[cfg(test)] mod x;` declares is test code, whatever its
# name; the same declaration without the attribute is production.
run_case outline_test_mod pass "$APP/notebook/mod.rs" '#[cfg(test)]
mod tests_confine;' 0 \
  "$APP/notebook/tests_confine.rs" 'fn t(app: &Signex) -> bool { app.agent.serving }'
run_case outline_prod_mod fail "$APP/notebook/mod.rs" 'mod confine;' 0 \
  "$APP/notebook/confine.rs" 'fn f(app: &Signex) -> bool { app.agent.serving }'
# A #[path] belongs to the module right after it only: the modules after a
# Unix and Windows pair keep their own files.
PLAT='#[cfg(unix)]
#[path = "unix.rs"]
mod imp;
#[cfg(windows)]
#[path = "windows.rs"]
mod imp;'
run_case path_pair_then_test_mod pass "$APP/confined/mod.rs" "$PLAT
#[cfg(all(test, unix))]
mod tests_unix;" 0 \
  "$APP/confined/tests_unix.rs" 'fn t(app: &Signex) -> bool { app.agent.serving }'
run_case path_pair_then_prod_mod fail "$APP/confined/mod.rs" "$PLAT
#[cfg(test)]
mod tests;
mod prod;" 0 \
  "$APP/confined/prod.rs" 'fn f(app: &Signex) -> bool { app.agent.serving }'
# A test-module map of about 1.5 MB, over every argv cap (Linux: 128 KiB per
# argument; macOS: 1 MiB in all): the gate must hand it to jq as a file.
pad="$(printf '%0480d' 0)"
many=""
for i in $(seq 1 3000); do many+="#[cfg(test)]"$'\n'"mod t${i}_${pad};"$'\n'; done
run_case big_test_mod_map pass "$APP/ui.rs" 'fn f(&self) -> bool { self.agent.serving }' 1 \
  "$APP/many/mod.rs" "$many"
# The helpers that read or swap the origin for their caller count at the call.
run_case agent_peer_call fail "$APP/ui.rs" 'fn f(&self) -> AgentPeer { self.agent_peer() }' 0
run_case with_origin_call fail "$APP/ui.rs" 'fn f(&mut self) { self.with_origin(Origin::Person, |app| app.run()); }' 0

# A tree without the sources is an error, never a pass.
mkdir -p "$TMP/no_src/scripts"
echo 0 > "$TMP/no_src/scripts/ambient-origin-baseline.txt"
status=0
AMBIENT_ORIGIN_ROOT="$TMP/no_src" bash "$GATE" >/dev/null 2>&1 || status=$?
if [[ $status -ne 2 ]]; then
  echo "FAIL  no_src — expected exit 2, gate exit $status"
  failures=$((failures + 1))
else
  echo "ok    no_src"
fi

if [[ $failures -ne 0 ]]; then
  echo "check_ambient_origin controls: $failures case(s) failed"
  exit 1
fi
echo "check_ambient_origin controls: OK"
