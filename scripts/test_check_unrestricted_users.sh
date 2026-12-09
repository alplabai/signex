#!/usr/bin/env bash
#
# Controls for scripts/check_unrestricted_users.sh: each shape the guard must
# catch fails it, and each shape it must leave alone passes.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_unrestricted_users.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0

LISTED=crates/signex-app/src/app/bootstrap/new.rs

# run_case <name> <expected: fail|pass> <relative file> <body>
run_case() {
  local name="$1" expect="$2" file="$3" body="$4" tree status
  tree="$TMP/$name"
  mkdir -p "$tree/scripts" "$tree/$(dirname "$file")"
  printf '# why\n%s  # the configurator\n' "$LISTED" > "$tree/scripts/unrestricted-users.txt"
  printf '%s\n' "$body" > "$tree/$file"
  status=0
  UNRESTRICTED_ROOT="$tree" bash "$GATE" >/dev/null 2>&1 || status=$?
  if [[ "$expect" == fail && $status -ne 1 ]] || [[ "$expect" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $expect, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

APP=crates/signex-app/src
CALL='fn f() { let (m, p) = signex_commands::admission::unrestricted(); }'
run_case unlisted_call fail "$APP/app/agent/handler.rs" "$CALL"
run_case unlisted_cli fail crates/signex-cli/src/session.rs "$CALL"
run_case unlisted_import fail "$APP/headless.rs" 'use signex_commands::admission::unrestricted;'
run_case named_as_value fail "$APP/headless.rs" 'fn f() { let make = unrestricted; }'
run_case after_code_comment fail "$APP/headless.rs" 'fn f() { unrestricted(); } // why'
run_case default_id_in_app fail "$APP/app/agent/handler.rs" 'fn f() { let p = ActorId::default_local(); }'
run_case default_id_in_vocabulary fail crates/signex-commands/src/admission/subject.rs 'fn f() { ActorId::default_local() }'
run_case wrapper_in_admission fail crates/signex-commands/src/admission/subject.rs 'pub fn local() -> (Membership, ActorId) { super::unrestricted() }'
run_case call_in_admission_mod fail crates/signex-commands/src/admission/mod.rs 'pub fn local() -> (Membership, ActorId) { unrestricted() }'
run_case default_impl_for_actor fail crates/signex-io/src/scope.rs 'impl Default for ActorId { fn default() -> Self { Self::default_local() } }'
run_case default_impl_elsewhere fail "$APP/app/state/mod.rs" 'impl std::default::Default for signex_io::ActorId { fn default() -> Self { todo!() } }'
run_case default_derive_for_actor fail crates/signex-io/src/scope.rs '#[derive(Debug, Clone, Default)]
pub struct ActorId {'
run_case default_id_reused_in_scope fail crates/signex-io/src/scope.rs 'fn local() -> ActorId { ActorId::default_local() }'
run_case listed_call pass "$LISTED" "$CALL"
run_case vocabulary_definition pass crates/signex-commands/src/admission/ceiling.rs 'pub fn unrestricted() -> (Membership, ActorId) { let p = ActorId::default_local(); }'
run_case vocabulary_reexport pass crates/signex-commands/src/admission/mod.rs 'pub use ceiling::{Ceiling, unrestricted};'
run_case default_id_definition pass crates/signex-io/src/scope.rs '#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActorId {
    id: Actor,
}
impl ActorId {
    pub fn default_local() -> Self { todo!() }
}'
run_case tests_file pass "$APP/app/core/ports/admission/tests.rs" "$CALL"
run_case named_tests_file pass "$APP/app/agent/permission_tests.rs" 'fn f() { ActorId::default_local(); }'
run_case tests_folder pass crates/signex-app/tests/boot.rs "$CALL"
run_case doc_comment pass "$APP/app/agent/handler.rs" '/// Built with `unrestricted()` and `ActorId::default_local()`.'
run_case longer_word pass "$APP/app/agent/handler.rs" 'fn is_unrestricted_mode() -> bool { unrestricted_flag && default_locale() }'

# A tree with no list file is an error, never a pass.
mkdir -p "$TMP/no_list/crates"
status=0
UNRESTRICTED_ROOT="$TMP/no_list" bash "$GATE" >/dev/null 2>&1 || status=$?
if [[ $status -ne 2 ]]; then
  echo "FAIL  no_list — expected exit 2, gate exit $status"
  failures=$((failures + 1))
else
  echo "ok    no_list"
fi

if [[ $failures -ne 0 ]]; then
  echo "$failures control(s) failed"
  exit 1
fi
echo "All unrestricted guard controls passed."
