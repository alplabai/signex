#!/usr/bin/env bash
#
# Controls for scripts/check_io_contract_deps.sh (#3657): each dependency kind
# off the allowlist fails it (normal, optional, build, target-specific, and a
# renamed one), and dev-dependencies and allowed crates pass. Runs the gate on
# hand-written `cargo metadata` JSON, so no cargo is needed.
#
# Usage: scripts/test_check_io_contract_deps.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_io_contract_deps.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

failures=0

# dep <name> [<kind JSON>] [<extra fields JSON>]: one entry of a package's
# `dependencies`, shaped as `cargo metadata --format-version 1` prints it.
dep() {
  local extra="${3:-}"
  [[ -n "$extra" ]] || extra='{}'
  jq -nc --arg n "$1" --argjson k "${2:-null}" --argjson x "$extra" \
    '{name: $n, source: "registry+https://github.com/rust-lang/crates.io-index",
      req: "^1", kind: $k, rename: null, optional: false,
      uses_default_features: true, features: [], target: null} + $x'
}

ALLOWED="$(dep serde), $(dep sha2)"
OTHER='{"name": "signex-types", "dependencies": [{"name": "uuid", "kind": null}]}'

# run_case <name> <expected: fail|pass> <packages JSON array> [message]
#
# A fail case must print `message`, so a crash of the gate does not count as a
# catch; a pass case must print the OK line.
run_case() {
  local name="$1" expect="$2" want="${4:-}" status=0 out
  jq -c '{packages: ., workspace_members: [], resolve: null, version: 1}' <<<"$3" > "$TMP/$name.json"
  out="$(IO_CONTRACT_DEPS_METADATA="$TMP/$name.json" bash "$GATE" 2>&1)" || status=$?
  [[ "$expect" == pass ]] && want="signex-io deps: OK"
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

io() { printf '{"name": "signex-io", "dependencies": [%s]}' "$1"; }

# --- must pass --------------------------------------------------------------

run_case allowed_only pass "[$(io "$ALLOWED"), $OTHER]"
run_case no_dependencies pass "[$(io '')]"
run_case dev_dependency_is_exempt pass "[$(io "$ALLOWED, $(dep uuid '"dev"'), $(dep tempfile '"dev"' '{"target": "cfg(unix)"}')")]"
run_case allowed_crate_renamed pass "[$(io "$(dep serde null '{"rename": "serde_crate"}'), $(dep sha2)")]"
run_case allowed_crate_optional_and_for_a_target pass \
  "[$(io "$(dep serde null '{"optional": true}'), $(dep sha2 null '{"target": "cfg(windows)"}')")]"

# --- must fail --------------------------------------------------------------

run_case normal_dependency fail "[$(io "$ALLOWED, $(dep uuid)")]" 'uuid (normal)'
run_case optional_dependency fail "[$(io "$ALLOWED, $(dep uuid null '{"optional": true}')")]" 'uuid (normal)'
run_case build_dependency fail "[$(io "$ALLOWED, $(dep cc '"build"')")]" 'cc (build)'
run_case target_specific_dependency fail \
  "[$(io "$ALLOWED, $(dep windows-sys null '{"target": "cfg(windows)"}')")]" 'windows-sys (normal)'
run_case target_specific_build_dependency fail \
  "[$(io "$ALLOWED, $(dep cc '"build"' '{"target": "cfg(unix)"}')")]" 'cc (build)'
# The alias reads like an allowed crate; the package is what counts.
run_case renamed_dependency fail "[$(io "$(dep uuid null '{"rename": "serde"}'), $(dep sha2)")]" 'uuid (normal)'
run_case renamed_off_list_dependency fail "[$(io "$ALLOWED, $(dep uuid null '{"rename": "ids"}')")]" 'uuid (normal)'
run_case both_normal_and_dev fail "[$(io "$ALLOWED, $(dep uuid '"dev"'), $(dep uuid)")]" 'uuid (normal)'
run_case crate_missing fail "[$OTHER]" 'crate signex-io not found'
run_case crate_twice fail "[$(io "$ALLOWED"), $(io "$ALLOWED")]" 'crate signex-io not found'

if (( failures )); then
  echo "test_check_io_contract_deps: $failures control(s) failed"
  exit 1
fi
echo "test_check_io_contract_deps: all controls passed"
