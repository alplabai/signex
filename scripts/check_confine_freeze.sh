#!/usr/bin/env bash
#
# Confine freeze (decided 2026-12-17, Hakan; docs/architecture/confine-freeze.md).
# The app's `confined_fs` and `handle_fs` are frozen copies of the mechanisms
# in `signex-io-platform-fs` until their last caller moves behind a port.
# Every site that names them outside the frozen files is a line of
# scripts/confine-freeze-baseline.txt, `<count> <file>`, and the baseline only
# shrinks:
#
#   - a file whose count is above its line, or that has no line, fails (a new
#     call site);
#   - a file whose count is below its line, or a line whose file names them no
#     more, fails too: lower or delete the line in the same change, so the
#     slack cannot be spent later;
#   - every line sits under a comment block with `what:`, `evidence:` and
#     `principle:`;
#   - with `--no-growth <ref>`, a baseline total above <ref>'s fails, so the
#     baseline cannot grow with the code; sites moved between files (a file
#     renamed or split) keep the total and pass. An unknown <ref> fails.
#
# A site is an identifier (or type name) read as syntax by ast-grep, so
# comments and strings do not count; test code counts too:
#   - `read_file_in`, `write_file_in`, `confined_fs` or `handle_fs` in any
#     Rust file under crates/;
#   - a crate-visible app wrapper built on them (APP_WRAPPERS below) in any
#     file of signex-app;
#   - a private wrapper (FILE_WRAPPERS below) in its own file.
# The frozen files themselves (crates/signex-app/src/app/document_ids/confined_fs/
# and crates/signex-app/src/app/handle_fs.rs) are not counted.
# Blind spots, caught in review (docs/architecture/confine-freeze.md):
#   - a `use .. as` alias counts once, at the `use`, and its later uses do not;
#   - wrappers count as far as they are named here, two levels deep: a
#     function that calls a second-level wrapper (`scan_notebooks`, the
#     notebook and measurement jobs) is not a wrapper itself, so a new caller
#     of that function is not counted;
#   - a new wrapper needs a new frozen-item site, which fails; but an
#     existing wrapper's body may change to call another frozen item
#     without a new site (moving a call between functions keeps the count);
#   - a name is read, not a path: another function spelled like a wrapper
#     (`write_bytes` of `SavedProject`) counts too, and its lines say so;
#     only a name reached through `ptr::` (`std::ptr::write_bytes`) is not
#     counted.
# A FILE_WRAPPERS file that no longer exists fails, naming the line to fix.
# When the last caller moves behind a port, this script, its controls, its CI
# steps and the baseline go with the frozen files.
#
# Usage: scripts/check_confine_freeze.sh [--no-growth <ref>]
# CONFINE_FREEZE_ROOT=<dir> checks another tree (the controls).

set -euo pipefail

ROOT="${CONFINE_FREEZE_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
BASELINE_REL=scripts/confine-freeze-baseline.txt
FROZEN_RE='^crates/signex-app/src/app/(document_ids/confined_fs/|handle_fs\.rs$)'
cd "$ROOT"

growth_ref=""
if [[ "${1:-}" == "--no-growth" ]]; then
  growth_ref="${2:?--no-growth needs a git ref}"
  # An unknown base would compare with nothing and pass.
  if ! git rev-parse --verify --quiet "$growth_ref^{commit}" >/dev/null; then
    echo "Confine freeze: FAIL — '$growth_ref' is not a commit; --no-growth needs a base to compare with."
    exit 1
  fi
elif [[ $# -gt 0 ]]; then
  echo "usage: $0 [--no-growth <ref>]" >&2
  exit 2
fi

# The frozen copies' own entry points, counted in every crate.
FROZEN_NAMES='read_file_in|write_file_in|confined_fs|handle_fs'
# The app's wrappers built on them that code outside their file can call,
# counted across signex-app (they are crate-visible): each new caller of a
# wrapper is a new user of the frozen copies.
#   read_notebook_file  notebook_project/refusal.rs, over read_file_in
#   read_confined       project_sheets.rs, over read_file_in
#   write_cache         notebook_cells/results.rs, over write_file_in
#   write_bytes         notebook_measurements/job.rs, over write_file_in
#   SignexDir           agent/journal/safe_fs.rs, the journals' folder over handle_fs
# and the crate-visible wrappers of those wrappers (the second level):
#   read_library_sheet                     device_sheet/library_read.rs, over read_confined
#   assemble_project_sheets_confined_from  project_sheets.rs, over read_confined
#   read_cells_on_disk                     notebook_cells/results.rs, over cache_bytes
#   read_notebook_files                    handlers/annotations/read.rs, over read_notebook_file
APP_WRAPPERS='read_notebook_file|read_confined|write_cache|write_bytes|SignexDir|read_library_sheet|assemble_project_sheets_confined_from|read_cells_on_disk|read_notebook_files'
# The wrappers private to their file, counted in that file only (no other
# file can call them, and their names are common elsewhere).
FILE_WRAPPERS=(
  'cache_bytes crates/signex-app/src/app/notebook_cells/results.rs'
  'write_report crates/signex-app/src/app/notebook_generate/job.rs'
  'write_or_hand crates/signex-app/src/app/notebook_measurements/job.rs'
  'read_board_notes crates/signex-app/src/app/handlers/annotations/placed.rs'
  'write_export_task crates/signex-app/src/app/handlers/menu/export/write.rs'
  'read_notebook_texts crates/signex-app/src/app/handlers/annotations/read.rs'
)

# rule <names regex>: an ast-grep rule matching an identifier or a type
# name spelled exactly as one of the names, except a name reached through
# `ptr::` (the standard library's `std::ptr::write_bytes`).
rule() {
  printf '%s\n' 'id: confine-freeze-site' 'language: rust' 'severity: info' 'message: site' \
    'rule:' '  any:' \
    '    - all:' \
    "        - { kind: identifier, regex: \"^(r#)?($1)\$\" }" \
    '        - not:' \
    '            inside:' \
    '              kind: scoped_identifier' \
    '              stopBy: neighbor' \
    "              regex: \"(^|::)ptr::[A-Za-z_][A-Za-z0-9_]*\$\"" \
    "    - { kind: type_identifier, regex: \"^($1)\$\" }"
}

# sites <names regex> <path>: the file of each site under <path>, one per line.
sites() {
  [[ -e "$2" ]] || return 0
  ast-grep scan --inline-rules "$(rule "$1")" --json=stream "$2" | jq -r '.file'
}

# `<count> <file>` per file that names a frozen item, outside the frozen files.
found="$(
  {
    sites "$FROZEN_NAMES" crates
    sites "$APP_WRAPPERS" crates/signex-app/src
    for entry in "${FILE_WRAPPERS[@]}"; do sites "${entry%% *}" "${entry#* }"; done
  } | tr -d '\r' | tr '\\' '/' | { grep -vE "$FROZEN_RE" || true; } |
    sort | uniq -c | awk '{ print $1, $2 }'
)"

fail=0
[[ -f "$BASELINE_REL" ]] || { echo "Confine freeze: $BASELINE_REL is missing."; exit 1; }
for entry in "${FILE_WRAPPERS[@]}"; do
  if [[ ! -e "${entry#* }" ]]; then
    echo "Confine freeze: FILE_WRAPPERS names '${entry#* }' (for ${entry%% *}), which no longer exists; fix that line in this script."
    fail=1
  fi
done

# baseline_lines <file>: `<count> <file>` per entry line; with a second
# argument `check`, also the entries whose comment block lacks a field.
baseline_lines() {
  tr -d '\r' < "$1" | awk -v check="${2:-}" '
    /^[[:space:]]*#/ { block = block $0 "\n"; next }
    /^[[:space:]]*$/ { next }
    {
      if (check == "check") {
        if (block !~ /what:/ || block !~ /evidence:/ || block !~ /principle:/) print "    " $2
      } else print $1, $2
      block = ""
    }'
}

base="$(baseline_lines "$BASELINE_REL")"
unjustified="$(baseline_lines "$BASELINE_REL" check)"
if [[ -n "$unjustified" ]]; then
  echo "Confine freeze: these lines lack a comment block with what:, evidence: and principle::"
  printf '%s\n' "$unjustified"
  fail=1
fi

# Compare the counts found with the baseline, file by file.
drift="$(awk '
  FNR == 1 { part++ }
  part == 1 && NF == 2 { want[$2] = $1; next }
  part == 2 && NF == 2 { have[$2] = $1; next }
  END {
    for (f in have) {
      if (!(f in want)) print "new", f, 0, have[f]
      else if (have[f] > want[f]) print "grew", f, want[f], have[f]
      else if (have[f] < want[f]) print "shrank", f, want[f], have[f]
    }
    for (f in want) if (!(f in have)) print "shrank", f, want[f], 0
  }' <(printf '\n%s\n' "$base") <(printf '\n%s\n' "$found") | sort)"
if grep -qE '^(new|grew) ' <<<"$drift"; then
  echo "Confine freeze: new call sites of the frozen confined_fs / handle_fs; use signex-io-platform-fs through a port instead (decided 2026-12-17, Hakan):"
  awk '$1 == "new" || $1 == "grew" { print "    " $2 " (" $3 " on the baseline, " $4 " now)" }' <<<"$drift"
  fail=1
fi
if grep -q '^shrank ' <<<"$drift"; then
  echo "Confine freeze: call sites went away; lower or delete their lines in $BASELINE_REL in this change:"
  awk '$1 == "shrank" { print "    " $2 " (" $3 " on the baseline, " $4 " now)" }' <<<"$drift"
  fail=1
fi

if [[ -n "$growth_ref" ]]; then
  if ref_baseline="$(git show "$growth_ref:$BASELINE_REL" 2>/dev/null)"; then
    # The total, not each line: sites moved to another file (a rename or a
    # split) keep the total; only more sites in all fail.
    had="$(baseline_lines /dev/stdin <<<"$ref_baseline" | awk '{ n += $1 } END { print n + 0 }')"
    now="$(awk '{ n += $1 } END { print n + 0 }' <<<"$base")"
    if (( now > had )); then
      echo "Confine freeze: $BASELINE_REL grew against $growth_ref ($had sites there, $now now); the baseline only shrinks."
      fail=1
    fi
  else
    echo "Confine freeze: notice — $growth_ref has no $BASELINE_REL (the change that adds it); nothing to compare."
  fi
fi

(( fail )) && exit 1
total="$(awk '{ n += $1 } END { print n + 0 }' <<<"$found")"
files="$(grep -c . <<<"$found" || true)"
echo "Confine freeze: OK — $total sites in $files files match $BASELINE_REL${growth_ref:+, which did not grow against $growth_ref}."
