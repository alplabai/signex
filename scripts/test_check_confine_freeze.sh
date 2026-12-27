#!/usr/bin/env bash
#
# Controls for scripts/check_confine_freeze.sh: each shape the guard claims to
# catch must fail it, and each shape it must leave alone must pass. A guard
# that is never shown a violation can go dead and still say "OK".
#
# Usage: scripts/test_check_confine_freeze.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_confine_freeze.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

failures=0

# put <tree> <relative path> <body>
put() {
  mkdir -p "$(dirname "$1/$2")"
  printf '%s\n' "$3" > "$1/$2"
}

JUSTIFIED='# what: a caller.
# evidence: it reads a file.
# principle: temporary freeze.'

# new_tree <name> — the frozen copies, one caller with two sites, and a
# baseline that matches; echoes its path.
new_tree() {
  local tree="$TMP/$1"
  put "$tree" crates/signex-app/src/app/handle_fs.rs 'pub(crate) fn openat() { handle_fs(); }'
  put "$tree" crates/signex-app/src/app/document_ids/confined_fs/mod.rs 'pub(crate) fn read_file_in() { read_file_in(); }'
  put "$tree" crates/signex-app/src/app/caller.rs 'use super::document_ids::read_file_in;
fn f() { read_file_in(); }'
  put "$tree" scripts/confine-freeze-baseline.txt "$JUSTIFIED
2 crates/signex-app/src/app/caller.rs"
  # The files FILE_WRAPPERS names, which the gate requires to exist.
  local file
  for file in notebook_cells/results.rs notebook_generate/job.rs notebook_measurements/job.rs \
    handlers/annotations/placed.rs handlers/menu/export/write.rs handlers/annotations/read.rs; do
    put "$tree" "crates/signex-app/src/app/$file" ''
  done
  echo "$tree"
}

# commit <tree> — make the tree a repository whose HEAD is the current state.
commit() {
  git -C "$1" init -q
  git -C "$1" add -A
  git -C "$1" -c user.name=control -c user.email=control@invalid commit -qm base
}

# expect <name> <fail|pass> <tree> [gate args]
expect() {
  local name="$1" want="$2" tree="$3" status=0
  shift 3
  CONFINE_FREEZE_ROOT="$tree" bash "$GATE" "$@" >/dev/null 2>&1 || status=$?
  if [[ "$want" == fail && $status -ne 1 ]] || [[ "$want" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $want, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# --- positive controls: the guard must flag these ------------------------

t="$(new_tree new_call_in_listed_file)"
put "$t" crates/signex-app/src/app/caller.rs 'use super::document_ids::read_file_in;
fn f() { read_file_in(); write_file_in(); }'
expect new_call_in_listed_file fail "$t"

t="$(new_tree new_call_in_new_file)"
put "$t" crates/signex-app/src/app/other.rs 'fn g() { crate::app::handle_fs::openat(); }'
expect new_call_in_new_file fail "$t"

t="$(new_tree new_call_in_another_crate)"
put "$t" crates/signex-cli/src/x.rs 'fn g() { write_file_in(); }'
expect new_call_in_another_crate fail "$t"

# A new caller of a wrapper built on the frozen copies (review of PR 3,
# finding 5: `notebook_project::refusal::read_notebook_file`).
t="$(new_tree new_wrapper_caller)"
put "$t" crates/signex-app/src/app/other.rs 'fn g() { crate::app::notebook_project::refusal::read_notebook_file(None, p); }'
expect new_wrapper_caller fail "$t"

# A new caller of a second-level wrapper (delta review of PR 3, B).
t="$(new_tree new_second_level_wrapper_caller)"
put "$t" crates/signex-app/src/app/other.rs 'fn g() { crate::app::handlers::annotations::read_notebook_files(dir, None); }'
expect new_second_level_wrapper_caller fail "$t"

t="$(new_tree new_wrapper_type_use)"
put "$t" crates/signex-app/src/app/other.rs 'fn g(dir: &read_confined) {}'
expect new_wrapper_type_use fail "$t"

# A new call of a private wrapper in its own file.
t="$(new_tree new_private_wrapper_call)"
put "$t" crates/signex-app/src/app/notebook_generate/job.rs 'fn g() { write_report(); }'
expect new_private_wrapper_call fail "$t"

t="$(new_tree removed_call_with_stale_line)"
put "$t" crates/signex-app/src/app/caller.rs 'use super::document_ids::read_file_in;'
expect removed_call_with_stale_line fail "$t"

t="$(new_tree caller_gone_with_stale_line)"
rm "$t/crates/signex-app/src/app/caller.rs"
expect caller_gone_with_stale_line fail "$t"

t="$(new_tree line_without_justification)"
put "$t" scripts/confine-freeze-baseline.txt '# what: a caller.
2 crates/signex-app/src/app/caller.rs'
expect line_without_justification fail "$t"

t="$(new_tree baseline_missing)"
rm "$t/scripts/confine-freeze-baseline.txt"
expect baseline_missing fail "$t"

# The baseline grows against the base: a new line and its new call site.
t="$(new_tree baseline_grows_new_line)"
commit "$t"
put "$t" crates/signex-app/src/app/other.rs 'fn g() { write_file_in(); }'
put "$t" scripts/confine-freeze-baseline.txt "$JUSTIFIED
2 crates/signex-app/src/app/caller.rs
$JUSTIFIED
1 crates/signex-app/src/app/other.rs"
expect baseline_grows_new_line fail "$t" --no-growth HEAD

# The baseline grows against the base: a higher count on a listed file.
t="$(new_tree baseline_grows_count)"
commit "$t"
put "$t" crates/signex-app/src/app/caller.rs 'use super::document_ids::read_file_in;
fn f() { read_file_in(); read_file_in(); }'
put "$t" scripts/confine-freeze-baseline.txt "$JUSTIFIED
3 crates/signex-app/src/app/caller.rs"
expect baseline_grows_count fail "$t" --no-growth HEAD

# The baseline grows in total while a file is renamed: the move does not
# hide the new site (review of PR #4041, item 4).
t="$(new_tree baseline_grows_across_a_rename)"
commit "$t"
rm "$t/crates/signex-app/src/app/caller.rs"
put "$t" crates/signex-app/src/app/renamed.rs 'use super::document_ids::read_file_in;
fn f() { read_file_in(); write_file_in(); }'
put "$t" scripts/confine-freeze-baseline.txt "$JUSTIFIED
3 crates/signex-app/src/app/renamed.rs"
expect baseline_grows_across_a_rename fail "$t" --no-growth HEAD

# A base that is not a commit compares with nothing (item 12).
t="$(new_tree no_growth_against_an_unknown_base)"
commit "$t"
expect no_growth_against_an_unknown_base fail "$t" --no-growth no-such-base

# A private wrapper's file that no longer exists is a stale line here.
t="$(new_tree file_wrapper_file_gone)"
rm "$t/crates/signex-app/src/app/notebook_generate/job.rs"
expect file_wrapper_file_gone fail "$t"

# --- negative controls: the guard must leave these alone -----------------

t="$(new_tree clean)"
expect clean pass "$t"

t="$(new_tree frozen_files_not_counted)"
put "$t" crates/signex-app/src/app/document_ids/confined_fs/unix.rs 'fn x() { write_file_in(); read_file_in(); }'
expect frozen_files_not_counted pass "$t"

t="$(new_tree comments_and_strings_not_counted)"
put "$t" crates/signex-app/src/app/docs.rs '// read_file_in is frozen
fn f() { let _ = "write_file_in"; }'
expect comments_and_strings_not_counted pass "$t"

# A private wrapper's name in another file is another function.
t="$(new_tree private_wrapper_name_elsewhere_not_counted)"
put "$t" crates/signex-app/src/altium_import.rs 'fn write_report() {} fn h() { write_report(); }'
expect private_wrapper_name_elsewhere_not_counted pass "$t"

# A crate-visible wrapper's name outside signex-app cannot be the wrapper.
t="$(new_tree wrapper_name_in_another_crate_not_counted)"
put "$t" crates/signex-cli/src/x.rs 'fn write_bytes() {}'
expect wrapper_name_in_another_crate_not_counted pass "$t"

t="$(new_tree similar_names_not_counted)"
put "$t" crates/signex-app/src/app/near.rs 'fn read_file_inside() {} fn my_handle_fs() {}'
expect similar_names_not_counted pass "$t"

# A caller moves behind a port and its line goes in the same change.
t="$(new_tree baseline_shrinks)"
commit "$t"
rm "$t/crates/signex-app/src/app/caller.rs"
put "$t" scripts/confine-freeze-baseline.txt '# The last caller moved behind a port.'
expect baseline_shrinks pass "$t" --no-growth HEAD

# A file renamed with its sites: the baseline line moves, the total stays
# (item 4).
t="$(new_tree file_renamed_keeps_the_total)"
commit "$t"
mv "$t/crates/signex-app/src/app/caller.rs" "$t/crates/signex-app/src/app/renamed.rs"
put "$t" scripts/confine-freeze-baseline.txt "$JUSTIFIED
2 crates/signex-app/src/app/renamed.rs"
expect file_renamed_keeps_the_total pass "$t" --no-growth HEAD

# A file split in two: each half gets a line, the total stays (item 4).
t="$(new_tree file_split_keeps_the_total)"
commit "$t"
put "$t" crates/signex-app/src/app/caller.rs 'fn f() { read_file_in(); }'
put "$t" crates/signex-app/src/app/caller_two.rs 'fn g() { read_file_in(); }'
put "$t" scripts/confine-freeze-baseline.txt "$JUSTIFIED
1 crates/signex-app/src/app/caller.rs
$JUSTIFIED
1 crates/signex-app/src/app/caller_two.rs"
expect file_split_keeps_the_total pass "$t" --no-growth HEAD

# The standard library's `ptr::write_bytes` is not the wrapper.
t="$(new_tree std_ptr_write_bytes_not_counted)"
put "$t" crates/signex-app/src/app/raw.rs 'fn z(p: *mut u8) { unsafe { std::ptr::write_bytes(p, 0, 1); core::ptr::write_bytes(p, 0, 1); ptr::write_bytes(p, 0, 1); } }'
expect std_ptr_write_bytes_not_counted pass "$t"

t="$(new_tree unchanged_against_base)"
commit "$t"
expect unchanged_against_base pass "$t" --no-growth HEAD

# The change that adds the baseline: the base has none.
t="$(new_tree base_without_baseline)"
mv "$t/scripts/confine-freeze-baseline.txt" "$TMP/baseline.txt"
commit "$t"
mv "$TMP/baseline.txt" "$t/scripts/confine-freeze-baseline.txt"
expect base_without_baseline pass "$t" --no-growth HEAD

if (( failures )); then
  echo "$failures control(s) failed."
  exit 1
fi
echo "All confine freeze controls passed."
