#!/usr/bin/env bash
#
# Raw-scrollable ratchet (#3473, #3480). Every scrollable dock-panel body goes
# through one kit path, `kit::pane_scroll` (or `panels::panel_scrollable`,
# which is the same scroller with the bar styled from the iced theme): it
# always keeps the panel's side inset and the scrollbar's room at the right,
# so no control runs under the bar and nothing moves when the bar appears
# (Caner, 2026-12-03). A bare `scrollable(` or `Scrollable::new` under
# crates/signex-app/src/panels/ skips that, so this script counts them and
# compares the count with the checked-in scripts/raw-scrollable-baseline.txt.
# The count may only fall: a higher count fails, and so does a lower one until
# the same change lowers the baseline (`--generate`).
#
# What counts: `scrollable(` not preceded by an identifier character or `.`
# (so `panel_scrollable(` and a method `next.scrollable(` do not count, a path
# `iced::widget::scrollable(` does), `Scrollable::new` and
# `Scrollable::with_direction`, and the same calls through an import alias
# (`use iced::widget::scrollable as sc;` makes `sc(` count). Not counted:
# comment lines, `tests/` directories, `tests.rs` and `*_tests.rs` files, the
# one item under a `#[cfg(test)]` (a `mod x_tests;`, a `use`, a function), and
# an inline `#[cfg(test)] mod x {`, which closes the file, so everything from
# it on is test code (as in check_style_ratchet.sh). What is left raw
# on purpose is an inner sideways scroller or a scroller with a hidden bar
# that is kept in step with a body scroller.
#
# Usage:
#   scripts/check_raw_scrollable.sh              # check (CI); exit 1 on drift
#   scripts/check_raw_scrollable.sh --generate   # rewrite the baseline from the tree
#
# RAW_SCROLLABLE_ROOT=<dir> measures another tree (used by the controls).
#
set -euo pipefail

ROOT="${RAW_SCROLLABLE_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
BASELINE="$ROOT/scripts/raw-scrollable-baseline.txt"
KEY=raw_scrollable
CALL='(^|[^[:alnum:]_.])scrollable\(|Scrollable::(new|with_direction)'

cd "$ROOT"

# Production sources under the panels directory.
list_files() {
  local dir=crates/signex-app/src/panels
  [[ -d "$dir" ]] || return 0
  find "$dir" -type f -name '*.rs' -not -path '*/tests/*' -not -name 'tests.rs' \
    -not -name '*_tests.rs' | sort
}

# `file:line` of every call site, one per line. awk reads each file twice: the
# first pass collects the names `scrollable`/`Scrollable` are imported as, the
# second counts calls. A `#[cfg(test)]` (with any further attributes) skips the
# one item under it, braces counted, unless that item is `mod x {`: an inline
# test module closes the file (clippy::items_after_test_module), so it ends the
# read. A field or variant under the attribute ends at its `,`, and a `}` that
# closes the enclosing struct or enum ends the skip and is read as usual.
# Braces inside strings are not told apart. tr strips CRs so Git Bash agrees
# with CI.
hits() {
  list_files | while IFS= read -r file; do
    CALL="$CALL" NAME="$file" LC_ALL=C awk '
      NR == FNR {
        line = $0
        while (match(line, /(^|[^[:alnum:]_])(scrollable|Scrollable)[[:space:]]+as[[:space:]]+[A-Za-z_][A-Za-z0-9_]*/)) {
          alias = substr(line, RSTART, RLENGTH)
          line = substr(line, RSTART + RLENGTH)
          sub(/.*[[:space:]]as[[:space:]]+/, "", alias)
          if (alias != "_") {
            pat = pat "|(^|[^[:alnum:]_.])" alias "\\(|(^|[^[:alnum:]_])" alias "::(new|with_direction)"
          }
        }
        next
      }
      FNR == 1 { pat = ENVIRON["CALL"] pat; pending = 0; initem = 0 }
      {
        line = $0
        sub(/\r$/, "", line)
        if (!initem && line ~ /^[[:space:]]*#\[cfg\(test\)\]/) {
          sub(/^[[:space:]]*#\[cfg\(test\)\][[:space:]]*/, "", line)
          pending = 1
          if (line == "") { next }
        }
        if (pending) {
          if (line ~ /^[[:space:]]*#\[/ || line ~ /^[[:space:]]*(\/\/.*)?$/) { next }
          pending = 0
          if (line ~ /^[[:space:]]*(pub(\([^)]*\))?[[:space:]]+)?mod[[:space:]]+[A-Za-z0-9_]+[[:space:]]*\{/) { exit }
          initem = 1; depth = 0; opened = 0; first = 1
        }
        if (initem) {
          probe = line
          o = gsub(/\{/, "{", probe)
          c = gsub(/\}/, "}", probe)
          if (depth + o - c < 0) {
            # The `}` of the enclosing struct or enum: the attribute was on
            # its last field, so the skip ends and this line is read.
            initem = 0
          } else {
            depth += o - c
            if (o > 0) { opened = 1 }
            # `,` ends the item only on its first line (a field or variant),
            # not inside a function signature that runs over several lines.
            if ((opened && depth <= 0) || (!opened && line ~ /;[[:space:]]*$/) ||
                (first && !opened && line ~ /,[[:space:]]*$/)) { initem = 0 }
            first = 0
            next
          }
        }
        if (line ~ /^[[:space:]]*\/\//) { next }
        if (line ~ pat) { print ENVIRON["NAME"] ":" FNR }
      }
    ' "$file" "$file"
  done | tr -d '\r'
}

count() { hits | grep -c . || true; }

if [[ "${1:-}" == "--generate" ]]; then
  {
    echo "# Raw-scrollable baseline (scripts/check_raw_scrollable.sh). The count may only fall (lower it with --generate in the same change)."
    echo "# Regenerate with: bash scripts/check_raw_scrollable.sh --generate"
    echo "$KEY=$(count)"
  } > "$BASELINE.tmp"
  mv "$BASELINE.tmp" "$BASELINE"
  echo "Wrote ${BASELINE#"$ROOT"/}"
  exit 0
fi

if [[ ! -f "$BASELINE" ]]; then
  echo "Raw-scrollable ratchet: ${BASELINE#"$ROOT"/} is missing; run with --generate."
  exit 1
fi

base="$({ grep -E "^$KEY=" "$BASELINE" || true; } | tail -n 1 | cut -d= -f2 | tr -d '\r ')"
if ! [[ "$base" =~ ^[0-9]+$ ]]; then
  echo "Raw-scrollable ratchet: no numeric baseline for '$KEY' in ${BASELINE#"$ROOT"/}."
  exit 1
fi

now="$(count)"
if (( now > base )); then
  echo "Raw-scrollable ratchet: raw scrollable call sites grew from $base to $now:"
  hits | sed 's/^/  /'
  echo "  A dock panel body scrolls in crate::kit::pane_scroll (or panels::panel_scrollable):"
  echo "  it keeps the side inset and the scrollbar's room at the right."
  exit 1
fi
if (( now < base )); then
  echo "Raw-scrollable ratchet: count $now is below the baseline $base: run"
  echo "  scripts/check_raw_scrollable.sh --generate and commit the baseline."
  exit 1
fi
echo "Raw-scrollable ratchet: OK — $now raw scrollable call sites (baseline $base)."
