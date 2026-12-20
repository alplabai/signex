#!/usr/bin/env bash
#
# Text scale ratchet (#4084): the Text size preference reaches a view only
# through the live `TextScale` passed to it as an argument, so the ways a
# view can still bypass it may only shrink. Counted per file, by grep over
# the production sources of crates/signex-app/src, crates/signex-widgets/src
# and crates/chrome-catalog/src, and compared with
# scripts/text-scale-baseline.txt:
#
#   raw_size             a `.size(` call whose argument starts with a number
#                        literal: `.size(11)`, `.size(12.5)`.
#   default_scale_const  a `const` item whose line reads `TypeScale::DEFAULT`,
#                        `Spacing::DEFAULT` or `TextScale::DEFAULT`: the
#                        per-file `const TS: TypeScale = TypeScale::DEFAULT;`,
#                        and a length computed from the default scale.
#   scale_derived_const  any other `const` item whose line reads `TS.<step>`
#                        or `SP.<step>`: a length frozen at the default size.
#                        A threaded view turns it into a function of the scale.
#   default_scale_read   each `TypeScale::DEFAULT`, `Spacing::DEFAULT` or
#                        `TextScale::DEFAULT` on a line that is not a `const`
#                        item: the default scale read inline.
#   scale_const_use      each `TS.<step>` or `SP.<step>`, on any line: a read
#                        of a default-scale const, the file's own or one
#                        imported from a parent with `use super::{TS, SP}`.
#
# `TypeScale::default()`, `Spacing::default()` and `TextScale::default()`
# have no baseline: any call in production code fails. A view that has no
# scale yet reads the per-file const (counted above) until its slice
# threads it.
#
# Not counted: test files (`tests/`, `tests.rs`, `*_tests.rs`), comment lines,
# and an inline `#[cfg(test)] mod x {` block (it closes the file, so the rest
# of the file is test code). Known blind spots: a const or call split over
# several lines is read per line, so a `const X: f32 =` whose `TS.` is on the
# next line is a use, not a derived const; a literal reached through a
# `const` is not a raw size; a const renamed from `TS` / `SP` is not seen.
#
# A count above its baseline fails (new debt) and prints the new hits; a
# count below its baseline also fails, so the baseline is lowered in the same
# PR that pays the debt and the slack cannot be spent later.
#
# Usage:
#   scripts/check_text_scale.sh                   # check (CI); exit 1 on drift
#   scripts/check_text_scale.sh --no-growth <ref> # also: no count above <ref>'s baseline
#   scripts/check_text_scale.sh --generate        # rewrite the baseline from the tree
#
# `--no-growth <ref>` stops a PR that raises the baseline with its debt: it
# compares every count with the baseline as committed at <ref> (CI: the
# branch the change lands on). Under a key <ref>'s baseline covers (its
# `# keys:` line, or any count it has), a file it does not list counts 0, so
# a new file's hits, an existing file's first hit and a renamed file's hits
# are all growth: a renamed file fails until it is clean, as in the plain
# check. Only a key <ref>'s baseline does not cover at all (a key added
# since) is not compared; with no baseline at <ref> the comparison is skipped.
#
# TEXT_SCALE_ROOT=<dir> measures another tree (used by the controls script).
#
set -euo pipefail

ROOT="${TEXT_SCALE_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
BASELINE_REL=scripts/text-scale-baseline.txt
BASELINE="$ROOT/$BASELINE_REL"
SRCS=(crates/signex-app/src crates/signex-widgets/src crates/chrome-catalog/src)
# The counted keys, as the baseline's `# keys:` line lists them.
KEYS="raw_size default_scale_const scale_derived_const default_scale_read scale_const_use"

cd "$ROOT"

MODE=check
REF=""
case "${1:-}" in
  --generate) MODE=generate ;;
  --no-growth)
    REF="${2:-}"
    [[ -n "$REF" ]] || { echo "Text scale ratchet: --no-growth needs a git ref."; exit 2; }
    ;;
  "") ;;
  *) echo "Text scale ratchet: unknown argument '$1'."; exit 2 ;;
esac

# The counted files: production sources of the UI crates.
counted_files() {
  local dir
  for dir in "${SRCS[@]}"; do
    [[ -d "$dir" ]] || continue
    find "$dir" -type f -name '*.rs' -not -path '*/target/*' \
      -not -path '*/tests/*' -not -name 'tests.rs' -not -name '*_tests.rs'
  done | sort
}

# Every hit as `<key><TAB><path>:<line>:<text>`, once per occurrence for the
# per-read keys. awk reads each file up to its inline test module, as
# scripts/check_style_ratchet.sh does; the /dev/null operand keeps awk from
# reading stdin when no file is counted, and awk strips CRs so Git Bash agrees
# with CI.
hits() {
  counted_files | tr '\n' '\0' | xargs -0 awk '
    # Print `key` once for every match of `re` in `s`.
    function each(s, re, key) {
      while (match(s, re)) {
        print key "\t" at
        s = substr(s, RSTART + RLENGTH)
      }
    }
    FNR == 1 { skip = 0; pending = 0 }
    skip { next }
    {
      line = $0
      sub(/\r$/, "", line)
      if (pending) {
        if (line ~ /^[[:space:]]*#\[/) { next }
        pending = 0
        if (line ~ /^[[:space:]]*(pub(\([^)]*\))?[[:space:]]+)?mod[[:space:]]+[A-Za-z0-9_]+[[:space:]]*\{/) {
          skip = 1
          next
        }
      }
      if (line ~ /^[[:space:]]*#\[cfg\(test\)\][[:space:]]*mod[[:space:]]+[A-Za-z0-9_]+[[:space:]]*\{/) {
        skip = 1
        next
      }
      if (line ~ /^[[:space:]]*#\[cfg\(test\)\]/) { pending = 1; next }
      if (line ~ /^[[:space:]]*\/\//) { next }
      at = FILENAME ":" FNR ":" line
      default_re = "(TypeScale|Spacing|TextScale)::DEFAULT"
      if (line ~ /\.size\([[:space:]]*[0-9]/) { print "raw_size\t" at }
      if (line ~ /(^|[^A-Za-z0-9_])const[[:space:]]+[A-Za-z_][A-Za-z0-9_]*[[:space:]]*:/) {
        if (line ~ default_re) {
          print "default_scale_const\t" at
        } else if (line ~ /(^|[^A-Za-z0-9_.])(TS|SP)\.[a-z]/) {
          print "scale_derived_const\t" at
        }
      } else {
        each(line, default_re, "default_scale_read")
      }
      each(line, "(^|[^A-Za-z0-9_.])(TS|SP)\\.[a-z]", "scale_const_use")
      if (line ~ /(TypeScale|Spacing|TextScale)::default\(\)/) { print "default_call\t" at }
    }
  ' /dev/null || true
}

# `<key> <path> <count>` for every counted key and file, sorted.
counts() {
  awk -F '\t' '$1 != "default_call" {
    path = $2
    sub(/:[0-9]+:.*$/, "", path)
    n[$1 " " path]++
  }
  END { for (k in n) print k, n[k] }' | LC_ALL=C sort
}

# The `<key> <path> <count>` lines of a baseline on stdin, comments dropped.
baseline_lines() {
  { grep -vE '^[[:space:]]*(#|$)' || true; } | tr -d '\r' | LC_ALL=C sort
}

ALL_HITS="$(hits)"
NOW="$(printf '%s\n' "$ALL_HITS" | { grep . || true; } | counts)"

if [[ "$MODE" == generate ]]; then
  {
    echo "# Text scale ratchet baseline (scripts/check_text_scale.sh, #4084). Counts may only go down."
    echo "# Regenerate with: bash scripts/check_text_scale.sh --generate"
    echo "# <key> <file> <count>"
    # Read by --no-growth: the keys this baseline covers, a key paid down
    # to zero everywhere included.
    echo "# keys: $KEYS"
    printf '%s\n' "$NOW" | { grep . || true; }
  } > "$BASELINE.tmp"
  mv "$BASELINE.tmp" "$BASELINE"
  echo "Wrote $BASELINE_REL"
  exit 0
fi

if [[ ! -f "$BASELINE" ]]; then
  echo "Text scale ratchet: $BASELINE_REL is missing; run with --generate."
  exit 1
fi

# The hits of `key` in `path`, indented, for a failure message.
show_hits() {
  printf '%s\n' "$ALL_HITS" | { grep -F "$1	$2:" || true; } | cut -f2- | sed 's/^/    /'
}

# Join two count maps on `<key> <path>`: `<key> <path> <a> <b>` where they
# differ; a path missing from a map counts 0. With `known` set (a
# space-separated key list), a key outside it is skipped: a key added after
# the first map was written.
differing() {
  awk -v known="$3" '
    BEGIN { n = split(known, ks, " "); for (i = 1; i <= n; i++) is_known[ks[i]] = 1 }
    # One stream, each line tagged with its map: an empty map stays empty.
    $1 == "A" { a[$2 " " $3] = $4; seen[$2 " " $3] = 1; next }
    $1 == "B" { b[$2 " " $3] = $4; seen[$2 " " $3] = 1 }
    END {
      for (k in seen) {
        split(k, parts, " ")
        if (n && !(parts[1] in is_known)) continue
        x = (k in a) ? a[k] : 0
        y = (k in b) ? b[k] : 0
        if (x != y) print k, x, y
      }
    }
  ' <({
    printf '%s\n' "$1" | { grep . || true; } | sed 's/^/A /'
    printf '%s\n' "$2" | { grep . || true; } | sed 's/^/B /'
  }) | LC_ALL=C sort
}

fail=0

calls="$(printf '%s\n' "$ALL_HITS" | { grep -E '^default_call	' || true; })"
if [[ -n "$calls" ]]; then
  echo "Text scale ratchet: TypeScale/Spacing/TextScale::default() in production code."
  echo "  Pass the live TextScale in as an argument instead. Hits:"
  printf '%s\n' "$calls" | cut -f2- | sed 's/^/    /'
  fail=1
fi

BASE="$(baseline_lines < "$BASELINE")"
while read -r key path base now; do
  [[ -n "${key:-}" ]] || continue
  if (( now > base )); then
    echo "Text scale ratchet: '$key' in $path grew from $base to $now. Hits:"
    show_hits "$key" "$path"
    echo "  Take the sizes from the TextScale the view is given (#4084) instead."
  else
    echo "Text scale ratchet: '$key' in $path fell from $base to $now. Lock in the gain:"
    echo "  bash scripts/check_text_scale.sh --generate, then commit the baseline."
  fi
  fail=1
done <<< "$(differing "$BASE" "$NOW" "")"

if [[ -n "$REF" ]]; then
  if ref_text="$(git show "$REF:$BASELINE_REL" 2>/dev/null)"; then
    REF_BASE="$(printf '%s\n' "$ref_text" | baseline_lines)"
    # The keys <ref>'s baseline covers: its `# keys:` line and every key it
    # has a count for. A file missing under one of them counts 0 there.
    REF_KEYS="$({
      printf '%s\n' "$ref_text" | tr -d '\r' |
        sed -n 's/^#[[:space:]]*keys:[[:space:]]*//p' | tr ' ' '\n'
      printf '%s\n' "$REF_BASE" | cut -d' ' -f1
    } | { grep . || true; } | LC_ALL=C sort -u | tr '\n' ' ')"
    while read -r key path base now; do
      [[ -n "${key:-}" ]] || continue
      if (( now > base )); then
        echo "Text scale ratchet: '$key' in $path is $now, above $base in $REF's baseline. Hits:"
        show_hits "$key" "$path"
        echo "  The baseline may only go down: raising it does not pay the debt."
        fail=1
      fi
    done <<< "$(differing "$REF_BASE" "$NOW" "${REF_KEYS:- }")"
  else
    echo "Text scale ratchet: $REF has no $BASELINE_REL; the no-growth comparison is skipped."
  fi
fi

if (( fail )); then
  exit 1
fi
echo "Text scale ratchet: OK — counts match $BASELINE_REL."
