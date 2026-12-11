#!/usr/bin/env bash
#
# Controls for scripts/check_domain_io.sh, the type-resolved half of the IO
# census: canned clippy JSON against canned census hits, so each rule is
# watched failing and passing without a build.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_domain_io.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0

# hit <file> <line> <method> [column]: one clippy disallowed_methods message.
hit() {
  # shellcheck disable=SC2016 # the backticks are clippy's, not a command
  printf '{"reason":"compiler-message","message":{"code":{"code":"clippy::disallowed_methods"},"message":"use of a disallowed method `%s`","spans":[{"is_primary":true,"file_name":"%s","line_start":%s,"column_start":%s}]}}\n' "$3" "$1" "$2" "${4:-5}"
}

# run_case <name> <expected exit> <census hits, `file<TAB>line<TAB>kind<TAB>end line` rows> <clippy JSON lines>
run_case() {
  local name="$1" expect="$2" hits="$3" json="$4" status=0
  printf '%s\n' "$hits" > "$TMP/$name.hits"
  printf '%s\n' "$json" > "$TMP/$name.json"
  DOMAIN_IO_CENSUS_HITS="$TMP/$name.hits" DOMAIN_IO_CLIPPY_JSON="$TMP/$name.json" \
    bash "$GATE" >/dev/null 2>&1 || status=$?
  if [[ $status -ne $expect ]]; then
    echo "FAIL  $name — expected exit $expect, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

A=crates/signex-types/src/a.rs
T=$'\t'

run_case clean 0 '' '{"reason":"build-finished","success":true}'
run_case counted_by_census 0 "$A${T}1${T}file${T}1" "$(hit $A 1 std::fs::read)"
run_case renamed_import_unseen 1 '' "$(hit $A 1 std::fs::read)"
run_case other_line_unseen 1 "$A${T}2${T}file${T}2" "$(hit $A 1 std::fs::read)"
run_case two_kinds_one_line 0 "$A${T}1${T}file${T}1
$A${T}1${T}clock${T}1" "$(hit $A 1 std::fs::read; hit $A 1 std::time::Instant::now 30)"
run_case uncounted_kind_on_the_line 1 "$A${T}1${T}file${T}1" "$(hit $A 1 std::fs::read; hit $A 1 std::time::Instant::now 30)"
run_case second_call_on_the_line 1 "$A${T}1${T}file${T}1" "$(hit $A 1 std::fs::read; hit $A 1 std::fs::read 30)"
run_case each_kind_mapped 0 "$A${T}1${T}file${T}1
$A${T}2${T}clock${T}2
$A${T}3${T}random${T}3
$A${T}4${T}network${T}4" "$(hit $A 1 std::path::Path::exists; hit $A 2 chrono::Utc::now; hit $A 3 uuid::Uuid::now_v7; hit $A 4 reqwest::blocking::Client::post)"
# `use std::fs as f;` then `std::thread::spawn(move || { f::read(..) })`: the
# read sits inside the counted thread call, which must not count it.
run_case renamed_read_inside_thread_span 1 "$A${T}1${T}thread${T}3" "$(hit $A 2 std::fs::read)"
run_case innermost_leaves_outer_free 0 "$A${T}1${T}file${T}3
$A${T}2${T}file${T}2" "$(hit $A 2 std::fs::read; hit $A 3 std::fs::write)"
run_case each_census_hit_counts_once 1 "$A${T}1${T}file${T}3
$A${T}2${T}file${T}2" "$(hit $A 2 std::fs::read; hit $A 2 std::fs::write 30; hit $A 2 std::fs::read 50)"
run_case method_on_a_later_line 0 "$A${T}3${T}file${T}4" "$(hit $A 4 std::path::Path::canonicalize)"
run_case after_the_census_hit 1 "$A${T}3${T}file${T}4" "$(hit $A 5 std::path::Path::canonicalize)"
run_case census_only_hit 0 "$A${T}7${T}process${T}7" '{"reason":"build-finished","success":true}'

# A shell-own path is the census's to leave out, so its calls are not unseen;
# a file whose path only starts like it still is, and so is every call when
# the file lists no path.
printf '# what: x\n# evidence: x\n# principle: x\ncrates/signex-types/src/own\n' > "$TMP/shell-own.txt"
export DOMAIN_IO_SHELL_OWN="$TMP/shell-own.txt"
run_case shell_own_left_out 0 '' "$(hit crates/signex-types/src/own/a.rs 1 std::fs::read)"
run_case beside_shell_own_unseen 1 '' "$(hit crates/signex-types/src/own_not/a.rs 1 std::fs::read)"
: > "$TMP/shell-own.txt"
run_case empty_shell_own_unseen 1 '' "$(hit crates/signex-types/src/own/a.rs 1 std::fs::read)"
# A list that is missing, or is a folder, is an error, even with no hit to check.
rm "$TMP/shell-own.txt"
run_case missing_shell_own 2 '' "$(hit crates/signex-types/src/own/a.rs 1 std::fs::read)"
run_case missing_shell_own_no_hits 2 '' '{"reason":"build-finished","success":true}'
mkdir "$TMP/shell-own.txt"
run_case shell_own_is_a_folder 2 '' "$(hit crates/signex-types/src/own/a.rs 1 std::fs::read)"
unset DOMAIN_IO_SHELL_OWN

# A clippy run that fails (here: no output at all) is an error, never a pass.
status=0
DOMAIN_IO_CENSUS_HITS=/dev/null DOMAIN_IO_CLIPPY_JSON="$TMP/missing.json" bash "$GATE" >/dev/null 2>&1 || status=$?
if [[ $status -ne 2 ]]; then
  echo "FAIL  clippy_error — expected exit 2, gate exit $status"
  failures=$((failures + 1))
else
  echo "ok    clippy_error"
fi

if [[ $failures -ne 0 ]]; then
  echo "$failures control(s) failed"
  exit 1
fi
echo "All domain IO gate controls passed."
